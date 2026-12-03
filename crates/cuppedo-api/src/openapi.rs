use cuppedo_types::{
    ConfigFieldSchema, ConfigFieldType, ConfigSectionSchema, ConfigSelectOption, CuppedoError,
    CurrencyCode, Money, ProblemDetails, Scope, ScopeLevel,
};
use utoipa::OpenApi;

use crate::health::{self, HealthResponse};

/// Cuppedo OpenAPI 3.1 specification generated at compile time via `utoipa` 6.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Cuppedo API",
        description = "Cuppedo open-source e-commerce engine REST API (Sprint 0 foundation).",
        license(name = "MIT OR Apache-2.0")
    ),
    paths(
        health::get_health,
    ),
    components(
        schemas(
            HealthResponse,
            Money,
            CurrencyCode,
            ProblemDetails,
            Scope,
            ScopeLevel,
            ConfigSectionSchema,
            ConfigFieldSchema,
            ConfigFieldType,
            ConfigSelectOption,
        )
    ),
    tags(
        (name = "system", description = "Liveness, readiness, and service diagnostics")
    )
)]
pub struct ApiDoc;

/// Render the OpenAPI 3.1 specification as pretty-printed JSON.
pub fn openapi_json() -> Result<String, CuppedoError> {
    ApiDoc::openapi()
        .to_pretty_json()
        .map_err(|err| CuppedoError::Internal {
            message: format!("failed to serialize OpenAPI JSON: {err}"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_declares_money_amount_strictly_as_string_and_exposes_health() {
        let json_str = openapi_json().expect("openapi_json must succeed");
        let doc: serde_json::Value = serde_json::from_str(&json_str).expect("valid JSON");

        assert_eq!(
            doc["info"]["version"],
            serde_json::json!(env!("CARGO_PKG_VERSION"))
        );
        assert!(doc["paths"]["/health"]["get"].is_object());
        assert_eq!(
            doc["components"]["schemas"]["Money"]["properties"]["amount"]["type"],
            serde_json::json!("string")
        );
        assert_eq!(
            doc["components"]["schemas"]["ProblemDetails"]["allOf"][1]["properties"]["type"]["example"],
            serde_json::json!("urn:cuppedo:error:not_found")
        );
    }
}
