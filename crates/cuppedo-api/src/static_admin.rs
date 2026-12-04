//! Safe static file + SPA fallback router serving the compiled Angular v22 Admin UI
//! (`dist/admin/browser`) under `/admin` and `/admin/*` without ever touching `/api/*`
//! or allowing path traversal outside the configured directory.

use std::path::{Component, Path, PathBuf};

use axum::Router;
use axum::extract::Path as AxumPath;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use cuppedo_types::CuppedoError;

use crate::{ApiError, AppState};

/// Build an Axum sub-router serving compiled static Admin assets under `/admin/*`
/// with SPA fallback to `index.html`.
///
/// Security invariants:
/// - Rejects any path containing `..`, `\`, NUL bytes, or root prefixes.
/// - Canonicalizes candidate file paths and verifies `starts_with(canonical_root)`.
/// - Never serves files when `index.html` is absent (returns RFC 9457 404).
pub fn build_static_admin_router(static_dir: PathBuf) -> Router<AppState> {
    let canonical_root = std::fs::canonicalize(&static_dir).unwrap_or(static_dir);
    let root_index = canonical_root.clone();
    let root_wildcard = canonical_root;

    Router::new()
        .route("/admin", get(|| async { Redirect::permanent("/admin/") }))
        .route(
            "/admin/",
            get(move || {
                let root = root_index.clone();
                async move { serve_admin_index(&root).await }
            }),
        )
        .route(
            "/admin/{*path}",
            get(move |AxumPath(rel_path): AxumPath<String>| {
                let root = root_wildcard.clone();
                async move { serve_admin_path(&root, &rel_path).await }
            }),
        )
}

async fn serve_admin_index(root: &Path) -> Response {
    let index_path = root.join("index.html");
    match tokio::fs::read(&index_path).await {
        Ok(bytes) => {
            let mut resp = (StatusCode::OK, bytes).into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            );
            resp.headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            resp
        }
        Err(_) => ApiError::from(CuppedoError::NotFound {
            resource: "admin bundle index.html (run `npm run build:admin`)".to_owned(),
        })
        .with_instance("/admin/")
        .into_response(),
    }
}

async fn serve_admin_path(root: &Path, rel_path: &str) -> Response {
    if rel_path.contains('\0')
        || rel_path.contains('\\')
        || rel_path.contains("..")
        || rel_path.starts_with('/')
    {
        return ApiError::from(CuppedoError::ForbiddenCode {
            code: "invalid_path".to_owned(),
            message: "path traversal is forbidden".to_owned(),
        })
        .with_instance(format!("/admin/{rel_path}"))
        .into_response();
    }

    let mut clean_rel = PathBuf::new();
    for component in Path::new(rel_path).components() {
        match component {
            Component::Normal(part) => clean_rel.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return ApiError::from(CuppedoError::ForbiddenCode {
                    code: "invalid_path".to_owned(),
                    message: "path traversal is forbidden".to_owned(),
                })
                .with_instance(format!("/admin/{rel_path}"))
                .into_response();
            }
        }
    }

    let candidate = root.join(&clean_rel);
    if let Ok(canon_root) = tokio::fs::canonicalize(root).await
        && let Ok(canon_file) = tokio::fs::canonicalize(&candidate).await
        && canon_file.starts_with(&canon_root)
        && let Ok(meta) = tokio::fs::metadata(&canon_file).await
        && meta.is_file()
        && let Ok(bytes) = tokio::fs::read(&canon_file).await
    {
        let mime = content_type_for_path(&canon_file);
        let cache = if rel_path.ends_with(".html") {
            "no-cache"
        } else {
            "public, max-age=31536000, immutable"
        };
        let mut resp = (StatusCode::OK, bytes).into_response();
        resp.headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        return resp;
    }

    // Missing static file with an explicit asset extension -> 404 (avoid returning HTML for missing .js/.css).
    if has_asset_extension(&clean_rel) {
        return ApiError::from(CuppedoError::NotFound {
            resource: format!("admin asset /admin/{rel_path}"),
        })
        .with_instance(format!("/admin/{rel_path}"))
        .into_response();
    }

    // Client-side Angular SPA route (e.g. `/admin/orders`, `/admin/settings`, `/admin/login`).
    serve_admin_index(root).await
}

fn has_asset_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "js" | "mjs"
                    | "css"
                    | "map"
                    | "json"
                    | "svg"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "webp"
                    | "avif"
                    | "ico"
                    | "woff"
                    | "woff2"
                    | "ttf"
                    | "txt"
            )
        })
}

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
