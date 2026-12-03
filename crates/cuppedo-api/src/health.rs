use axum::Json;
use axum::extract::State;
use cuppedo_types::ProblemDetails;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{ApiError, AppState};

/// Service liveness and PostgreSQL readiness payload returned by `GET /health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HealthResponse {
    /// Overall service liveness status (`"ok"`).
    #[schema(example = "ok")]
    pub status: String,
    /// PostgreSQL readiness check status (`"ok"`).
    #[schema(example = "ok")]
    pub database: String,
    /// Running Cuppedo server version.
    #[schema(example = "0.1.0")]
    pub version: String,
    /// Whether Demo Mode is enabled.
    pub demo_mode: bool,
    /// Current server UTC timestamp (RFC 3339).
    #[serde(with = "time::serde::rfc3339")]
    pub timestamp: OffsetDateTime,
}

/// Liveness and PostgreSQL readiness probe.
#[utoipa::path(
    get,
    path = "/health",
    operation_id = "getHealth",
    tag = "system",
    responses(
        (status = 200, description = "Service is live and PostgreSQL is ready", body = HealthResponse),
        (status = 503, description = "PostgreSQL readiness probe failed", body = ProblemDetails, content_type = "application/problem+json")
    )
)]
pub async fn get_health(State(state): State<AppState>) -> Result<Json<HealthResponse>, ApiError> {
    cuppedo_core::check_database_readiness(&state.db)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/health"))?;

    Ok(Json(HealthResponse {
        status: "ok".to_owned(),
        database: "ok".to_owned(),
        version: state.version.to_owned(),
        demo_mode: state.demo_mode,
        timestamp: OffsetDateTime::now_utc(),
    }))
}
