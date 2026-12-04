#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Axum HTTP layer, RFC 9457 error responses, `ApiModuleExtension`, and `utoipa` 6 OpenAPI contract.

pub mod admin;
pub mod dto;
pub mod error;
pub mod health;
pub mod openapi;
pub mod storefront;

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderName, Request};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, patch, post};
use cuppedo_ext::PaymentProvider;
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
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub demo_mode: bool,
    pub version: &'static str,
    pub payment_provider: Arc<dyn PaymentProvider>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("demo_mode", &self.demo_mode)
            .field("version", &self.version)
            .field("payment_provider", &self.payment_provider.code())
            .finish_non_exhaustive()
    }
}

impl AppState {
    #[must_use]
    pub fn with_payment_provider(
        db: PgPool,
        demo_mode: bool,
        payment_provider: Arc<dyn PaymentProvider>,
    ) -> Self {
        Self {
            db,
            demo_mode,
            version: env!("CARGO_PKG_VERSION"),
            payment_provider,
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

/// Build the public Storefront HTTP router (`/health` + `/api/store/v1/*`).
///
/// Security boundary: NEVER mounts `/api/admin/v1/*` so even a misconfigured or traversed
/// reverse proxy forwarding to the Storefront listener cannot reach Admin endpoints.
pub fn build_storefront_router(state: AppState) -> Router {
    build_storefront_router_with_extensions(state, &[])
}

/// Build the public Storefront HTTP router and mount optional [`ApiModuleExtension`] sub-routers.
pub fn build_storefront_router_with_extensions(
    state: AppState,
    extensions: &[&dyn ApiModuleExtension],
) -> Router {
    let storefront_routes = Router::new()
        .route("/bootstrap", get(storefront::get_bootstrap))
        .route("/resolve", get(storefront::resolve_path))
        .route("/cart", get(storefront::get_cart))
        .route(
            "/cart/destination",
            patch(storefront::patch_cart_destination),
        )
        .route("/cart/items", post(storefront::post_cart_item))
        .route(
            "/cart/items/{item_id}",
            patch(storefront::patch_cart_item).delete(storefront::delete_cart_item),
        )
        .route("/checkout/place-order", post(storefront::post_place_order));

    let mut router = Router::new()
        .route("/health", get(health::get_health))
        .nest("/api/store/v1", storefront_routes)
        .fallback(error::not_found_fallback);

    for ext in extensions {
        router = router.merge(ext.routes());
    }

    apply_common_layers(router, state)
}

/// Build the dedicated Admin HTTP router (`/health` + loopback-guarded `/api/admin/v1/*`).
///
/// Bound to a separate loopback listener (`CUPPEDO_ADMIN_BIND_ADDR`, default `127.0.0.1:8081`).
pub fn build_admin_router(state: AppState) -> Router {
    let admin_routes = Router::new()
        .route("/orders", get(admin::list_orders))
        .route("/orders/{id}", get(admin::get_order))
        .route(
            "/orders/{id}/confirm-bank-transfer",
            post(admin::post_confirm_bank_transfer),
        )
        .route("/orders/{id}/cancel", post(admin::post_cancel_order))
        .route_layer(middleware::from_fn(admin::require_loopback_peer));

    let router = Router::new()
        .route("/health", get(health::get_health))
        .nest("/api/admin/v1", admin_routes)
        .fallback(error::not_found_fallback);

    apply_common_layers(router, state)
}

fn apply_common_layers(router: Router<AppState>, state: AppState) -> Router {
    let x_request_id = HeaderName::from_static("x-request-id");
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
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

    use axum::body::to_bytes;
    use axum::extract::ConnectInfo;
    use axum::http::StatusCode;
    use cuppedo_types::ProblemDetails;
    use tower::ServiceExt;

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

    #[tokio::test]
    async fn admin_loopback_middleware_blocks_remote_ips_and_missing_peer_info() {
        let app = Router::new()
            .route("/api/admin/v1/orders", get(|| async { StatusCode::OK }))
            .route_layer(middleware::from_fn(admin::require_loopback_peer));

        // 1. Missing ConnectInfo -> 403
        let req_missing = Request::builder()
            .uri("/api/admin/v1/orders")
            .body(Body::empty())
            .unwrap();
        let resp_missing = app.clone().oneshot(req_missing).await.unwrap();
        assert_eq!(resp_missing.status(), StatusCode::FORBIDDEN);
        let bytes = to_bytes(resp_missing.into_body(), 16 * 1024).await.unwrap();
        let problem: ProblemDetails = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            problem.problem_type,
            "urn:cuppedo:error:admin_loopback_only"
        );

        // 2. External public IPv4 -> 403
        let mut req_remote = Request::builder()
            .uri("/api/admin/v1/orders")
            .body(Body::empty())
            .unwrap();
        req_remote
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(
                IpAddr::V4(Ipv4Addr::new(203, 0, 113, 10)),
                54321,
            )));
        let resp_remote = app.clone().oneshot(req_remote).await.unwrap();
        assert_eq!(resp_remote.status(), StatusCode::FORBIDDEN);

        // 3. IPv4 loopback 127.0.0.1 -> 200
        let mut req_v4 = Request::builder()
            .uri("/api/admin/v1/orders")
            .body(Body::empty())
            .unwrap();
        req_v4.extensions_mut().insert(ConnectInfo(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            54321,
        )));
        let resp_v4 = app.clone().oneshot(req_v4).await.unwrap();
        assert_eq!(resp_v4.status(), StatusCode::OK);

        // 4. IPv6 loopback ::1 -> 200
        let mut req_v6 = Request::builder()
            .uri("/api/admin/v1/orders")
            .body(Body::empty())
            .unwrap();
        req_v6.extensions_mut().insert(ConnectInfo(SocketAddr::new(
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            54321,
        )));
        let resp_v6 = app.oneshot(req_v6).await.unwrap();
        assert_eq!(resp_v6.status(), StatusCode::OK);
    }
}
