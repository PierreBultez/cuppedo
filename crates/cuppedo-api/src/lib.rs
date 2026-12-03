#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Axum HTTP layer, RFC 9457 error responses, `ApiModuleExtension`, and `utoipa` 6 OpenAPI contract.

pub mod error;
pub mod health;
pub mod openapi;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderName, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use sqlx::PgPool;
use tower_http::request_id::{
    MakeRequestId, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

pub use error::ApiError;
pub use health::HealthResponse;
pub use openapi::{ApiDoc, openapi_json};

/// Shared runtime state injected into Axum route handlers.
#[derive(Debug, Clone)]
pub struct AppState {
    pub db: PgPool,
    pub demo_mode: bool,
    pub version: &'static str,
}

impl AppState {
    #[must_use]
    pub fn new(db: PgPool, demo_mode: bool) -> Self {
        Self {
            db,
            demo_mode,
            version: env!("CARGO_PKG_VERSION"),
        }
    }
}

/// Thin optional Axum HTTP extension trait for modules that mount custom routes
/// (e.g. `/api/webhooks/v1/stripe` in Sprint 4).
///
/// Domain crates that do not expose custom HTTP routes implement only `cuppedo-ext` traits
/// and remain strictly free of Axum dependencies.
pub trait ApiModuleExtension: Send + Sync {
    /// Stable module identifier matching `CuppedoModule::id()`.
    fn module_id(&self) -> &'static str;

    /// Mount module-specific routes onto the Cuppedo Axum router.
    fn routes(&self) -> Router<AppState>;
}

#[derive(Debug, Clone, Copy, Default)]
struct MakeUuidV7RequestId;

impl MakeRequestId for MakeUuidV7RequestId {
    fn make_request_id<B>(&mut self, _request: &Request<B>) -> Option<RequestId> {
        let id = Uuid::now_v7().to_string();
        id.parse().ok().map(RequestId::new)
    }
}

/// Validate client-supplied `x-request-id` tokens before propagation or logging.
///
/// Only accepts `1..=128` ASCII characters in `[A-Za-z0-9._-]`. Any invalid or overly long
/// header is stripped so [`SetRequestIdLayer`] replaces it with a fresh server-generated UUIDv7.
fn is_valid_request_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

async fn sanitize_request_id(mut request: Request<Body>, next: Next) -> Response {
    let x_request_id = HeaderName::from_static("x-request-id");
    let invalid = request
        .headers()
        .get(&x_request_id)
        .is_some_and(|val| !val.to_str().is_ok_and(is_valid_request_id));
    if invalid {
        request.headers_mut().remove(&x_request_id);
    }
    next.run(request).await
}

/// Build the Cuppedo HTTP router with request-ID validation/propagation, structured tracing spans,
/// and RFC 9457 fallback handling.
pub fn build_router(state: AppState) -> Router {
    build_router_with_extensions(state, &[])
}

/// Build the Cuppedo HTTP router and mount optional [`ApiModuleExtension`] sub-routers.
pub fn build_router_with_extensions(
    state: AppState,
    extensions: &[&dyn ApiModuleExtension],
) -> Router {
    let x_request_id = HeaderName::from_static("x-request-id");

    let mut router = Router::new()
        .route("/health", get(health::get_health))
        .fallback(error::not_found_fallback);

    for ext in extensions {
        router = router.merge(ext.routes());
    }

    router
        .layer(PropagateRequestIdLayer::new(x_request_id.clone()))
        .layer(
            TraceLayer::new_for_http().make_span_with(move |request: &Request<_>| {
                let request_id = request
                    .headers()
                    .get("x-request-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("missing");
                tracing::info_span!(
                    "http_request",
                    method = %request.method(),
                    uri = %request.uri().path(),
                    request_id = %request_id,
                )
            }),
        )
        .layer(SetRequestIdLayer::new(x_request_id, MakeUuidV7RequestId))
        .layer(middleware::from_fn(sanitize_request_id))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_id_validator_accepts_safe_tokens_and_rejects_untrusted_values() {
        assert!(is_valid_request_id("0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c"));
        assert!(is_valid_request_id("req_123.abc-XYZ"));
        assert!(!is_valid_request_id(""));
        assert!(!is_valid_request_id("has space"));
        assert!(!is_valid_request_id("inject\"json"));
        assert!(!is_valid_request_id(&"a".repeat(129)));
    }
}
