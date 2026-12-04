//! Public read-only media serving (`GET /media/{*key}`) backed by `cuppedo_ext::MediaStorage`.

use axum::extract::{Path, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use cuppedo_core::validate_storage_key;
use cuppedo_types::CuppedoError;

use crate::{ApiError, AppState};

fn content_type_for_key(key: &str) -> &'static str {
    let lower = key.to_ascii_lowercase();
    if lower.ends_with(".webp") {
        "image/webp"
    } else if lower.ends_with(".avif") {
        "image/avif"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".gif") {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}

/// Serve a stored product media blob from [`cuppedo_ext::MediaStorage`].
pub async fn get_media_blob(
    State(state): State<AppState>,
    Path(raw_key): Path<String>,
) -> Result<Response, ApiError> {
    let key = raw_key.trim_start_matches('/');
    validate_storage_key(key)
        .map_err(|err| ApiError::from(err).with_instance(format!("/media/{key}")))?;

    let storage = state.registry.media_storage().ok_or_else(|| {
        ApiError::from(CuppedoError::NotFound {
            resource: format!("media '{key}'"),
        })
        .with_instance(format!("/media/{key}"))
    })?;

    let bytes = storage
        .get(key)
        .await
        .map_err(|err| ApiError::from(err).with_instance(format!("/media/{key}")))?
        .ok_or_else(|| {
            ApiError::from(CuppedoError::NotFound {
                resource: format!("media '{key}'"),
            })
            .with_instance(format!("/media/{key}"))
        })?;

    let mut resp = (StatusCode::OK, bytes).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type_for_key(key)),
    );
    resp.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    Ok(resp)
}
