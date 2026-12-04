use cuppedo_types::{
    Address, ConfigFieldSchema, ConfigFieldType, ConfigSectionSchema, ConfigSelectOption,
    CuppedoError, CurrencyCode, FulfillmentStatus, Money, OrderPaymentStatus, OrderStatus,
    PaymentStatus, ProblemDetails, Scope, ScopeLevel, VatCategoryCode,
};
use utoipa::OpenApi;

use crate::admin;
use crate::dto::{
    AddCartItemRequestDto, AdminAuthResponseDto, AdminConfigSchemaResponseDto,
    AdminConfigValuesResponseDto, AdminLoginRequestDto, AdminOrderDetailDto, AdminOrderItemDto,
    AdminOrderListResponseDto, AdminOrderPaymentDto, AdminOrderStatusHistoryDto,
    AdminOrderSummaryDto, AdminScopeChannelDto, AdminScopeStoreDto, AdminScopesResponseDto,
    AdminUserDto, BankTransferInstructionsDto, CancelOrderRequestDto, CartDto, CartItemDto,
    CartResponseDto, ConfigValueSourceDto, ConfigValueUpdateDto, ConfirmBankTransferRequestDto,
    PlaceOrderRequestDto, PlaceOrderResponseDto, ResolveRouteResponseDto, ResolvedConfigEntryDto,
    StorefrontBootstrapDto, StorefrontCountryDto, StorefrontProductDetailDto,
    StorefrontProductSummaryDto, TaxBreakdownEntryDto, UpdateAdminConfigValuesRequestDto,
    UpdateCartDestinationRequestDto, UpdateCartItemRequestDto,
};
use crate::health::{self, HealthResponse};
use crate::storefront;

/// Cuppedo OpenAPI 3.1 specification generated at compile time via `utoipa` 6.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Cuppedo API",
        description = "Cuppedo open-source e-commerce engine REST API (Storefront, Admin Auth, Multi-Scope Declarative Config, and Orders).",
        license(name = "MIT OR Apache-2.0")
    ),
    paths(
        health::get_health,
        storefront::get_bootstrap,
        storefront::resolve_path,
        storefront::get_cart,
        storefront::patch_cart_destination,
        storefront::post_cart_item,
        storefront::patch_cart_item,
        storefront::delete_cart_item,
        storefront::post_place_order,
        admin::post_login,
        admin::post_logout,
        admin::get_me,
        admin::list_scopes,
        admin::get_config_schema,
        admin::get_config_values,
        admin::put_config_values,
        admin::list_orders,
        admin::get_order,
        admin::post_confirm_bank_transfer,
        admin::post_cancel_order,
    ),
    components(
        schemas(
            HealthResponse,
            Money,
            CurrencyCode,
            Address,
            OrderStatus,
            PaymentStatus,
            FulfillmentStatus,
            OrderPaymentStatus,
            VatCategoryCode,
            ProblemDetails,
            Scope,
            ScopeLevel,
            ConfigSectionSchema,
            ConfigFieldSchema,
            ConfigFieldType,
            ConfigSelectOption,
            StorefrontBootstrapDto,
            StorefrontCountryDto,
            StorefrontProductSummaryDto,
            StorefrontProductDetailDto,
            ResolveRouteResponseDto,
            TaxBreakdownEntryDto,
            CartItemDto,
            CartDto,
            CartResponseDto,
            UpdateCartDestinationRequestDto,
            AddCartItemRequestDto,
            UpdateCartItemRequestDto,
            PlaceOrderRequestDto,
            BankTransferInstructionsDto,
            PlaceOrderResponseDto,
            AdminLoginRequestDto,
            AdminUserDto,
            AdminAuthResponseDto,
            AdminScopeStoreDto,
            AdminScopeChannelDto,
            AdminScopesResponseDto,
            AdminConfigSchemaResponseDto,
            ConfigValueSourceDto,
            ResolvedConfigEntryDto,
            AdminConfigValuesResponseDto,
            ConfigValueUpdateDto,
            UpdateAdminConfigValuesRequestDto,
            AdminOrderSummaryDto,
            AdminOrderListResponseDto,
            AdminOrderItemDto,
            AdminOrderPaymentDto,
            AdminOrderStatusHistoryDto,
            AdminOrderDetailDto,
            ConfirmBankTransferRequestDto,
            CancelOrderRequestDto,
        )
    ),
    tags(
        (name = "system", description = "Liveness, readiness, and service diagnostics"),
        (name = "storefront", description = "Cookieless storefront discovery, guest cart, and checkout"),
        (name = "admin", description = "Authenticated back-office API (Argon2id sessions, CSRF guard, multi-scope config, and orders)")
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
    fn openapi_declares_money_amount_strictly_as_string_and_exposes_sprint2_paths() {
        let json_str = openapi_json().expect("openapi_json must succeed");
        let doc: serde_json::Value = serde_json::from_str(&json_str).expect("valid JSON");

        assert_eq!(
            doc["info"]["version"],
            serde_json::json!(env!("CARGO_PKG_VERSION"))
        );
        assert!(doc["paths"]["/health"]["get"].is_object());
        assert!(doc["paths"]["/api/store/v1/bootstrap"]["get"].is_object());
        assert!(doc["paths"]["/api/store/v1/resolve"]["get"].is_object());
        assert!(doc["paths"]["/api/store/v1/cart"]["get"].is_object());
        assert!(doc["paths"]["/api/store/v1/cart/destination"]["patch"].is_object());
        assert!(doc["paths"]["/api/store/v1/cart/items"]["post"].is_object());
        assert!(doc["paths"]["/api/store/v1/checkout/place-order"]["post"].is_object());
        assert!(doc["paths"]["/api/admin/v1/auth/login"]["post"].is_object());
        assert!(doc["paths"]["/api/admin/v1/auth/logout"]["post"].is_object());
        assert!(doc["paths"]["/api/admin/v1/auth/me"]["get"].is_object());
        assert!(doc["paths"]["/api/admin/v1/scopes"]["get"].is_object());
        assert!(doc["paths"]["/api/admin/v1/config/schema"]["get"].is_object());
        assert!(doc["paths"]["/api/admin/v1/config/values"]["get"].is_object());
        assert!(doc["paths"]["/api/admin/v1/config/values"]["put"].is_object());
        assert!(doc["paths"]["/api/admin/v1/orders"]["get"].is_object());
        assert!(doc["paths"]["/api/admin/v1/orders/{id}"]["get"].is_object());
        assert!(
            doc["paths"]["/api/admin/v1/orders/{id}/confirm-bank-transfer"]["post"].is_object()
        );
        assert!(doc["paths"]["/api/admin/v1/orders/{id}/cancel"]["post"].is_object());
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
