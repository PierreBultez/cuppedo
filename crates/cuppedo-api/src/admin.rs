//! Sprint 2 Admin HTTP API (`/api/admin/v1/*`):
//! - Session-based Admin authentication (`POST /auth/login`, `POST /auth/logout`, `GET /auth/me`)
//! - Anti-CSRF custom header enforcement (`X-Cuppedo-Client`) on all mutations
//! - Multi-scope listing (`GET /scopes`) and declarative module configuration (`GET /config/schema`,
//!   `GET /config/values`, `PUT /config/values`)
//! - Authenticated order management recording `order_status_history.created_by_admin_id`

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use cuppedo_core::{
    AdminOrderListFilter, CONFIG_WRITE_ROLES, ConfigValueUpdate, ConfirmBankTransferInput,
    authenticate_admin, can_write_config, cancel_order, confirm_bank_transfer,
    get_admin_order_detail, list_admin_orders, list_admin_scopes, revoke_admin_session,
};
use cuppedo_types::{
    CuppedoError, FulfillmentStatus, OrderStatus, PaymentStatus, ProblemDetails, Scope, ScopeLevel,
};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::dto::{
    AdminAuthResponseDto, AdminConfigSchemaResponseDto, AdminConfigValuesResponseDto,
    AdminLoginRequestDto, AdminOrderDetailDto, AdminOrderListResponseDto, AdminScopesResponseDto,
    CancelOrderRequestDto, ConfirmBankTransferRequestDto, UpdateAdminConfigValuesRequestDto,
    format_rfc3339,
};
use crate::security::{
    AuthenticatedAdmin, OptionalPeerAddr, build_clear_session_cookie, build_session_set_cookie,
    client_ip_from_request,
};
use crate::{ApiError, AppState};

// ============================================================================
// Admin Authentication Endpoints
// ============================================================================

/// Authenticate an Admin user with case-insensitive email & Argon2id password,
/// issuing an `HttpOnly; SameSite=Lax` PostgreSQL-backed session cookie.
#[utoipa::path(
    post,
    path = "/api/admin/v1/auth/login",
    operation_id = "loginAdmin",
    tag = "admin",
    request_body = AdminLoginRequestDto,
    responses(
        (status = 200, description = "Authenticated admin session established", body = AdminAuthResponseDto),
        (status = 401, description = "Invalid credentials", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Missing X-Cuppedo-Client anti-CSRF header", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 429, description = "Account locked or IP rate-limited", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_login(
    State(state): State<AppState>,
    OptionalPeerAddr(peer_addr): OptionalPeerAddr,
    headers: HeaderMap,
    Json(body): Json<AdminLoginRequestDto>,
) -> Result<Response, ApiError> {
    let client_ip = client_ip_from_request(peer_addr, &headers, &state.trusted_proxies);
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());

    let result = authenticate_admin(
        &state.db,
        &body.email,
        &body.password,
        client_ip,
        user_agent,
        state.session_ttl_hours,
    )
    .await
    .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/auth/login"))?;

    let max_age_secs = state.session_ttl_hours.saturating_mul(3600);
    let cookie = build_session_set_cookie(&result.session_token, max_age_secs, state.cookie_secure)
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/auth/login"))?;

    let payload = AdminAuthResponseDto {
        admin: result.admin.into(),
        session_expires_at: format_rfc3339(result.expires_at),
    };

    let mut response = (StatusCode::OK, Json(payload)).into_response();
    response.headers_mut().insert(header::SET_COOKIE, cookie);
    Ok(response)
}

/// Revoke the active Admin session in PostgreSQL and clear the session cookie.
#[utoipa::path(
    post,
    path = "/api/admin/v1/auth/logout",
    operation_id = "logoutAdmin",
    tag = "admin",
    responses(
        (status = 204, description = "Session revoked and cookie cleared"),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Missing X-Cuppedo-Client anti-CSRF header", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_logout(
    State(state): State<AppState>,
    auth: AuthenticatedAdmin,
) -> Result<Response, ApiError> {
    let _ = revoke_admin_session(&state.db, &auth.raw_token)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/auth/logout"))?;

    let clear_cookie = build_clear_session_cookie(state.cookie_secure)
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/auth/logout"))?;

    let mut response = StatusCode::NO_CONTENT.into_response();
    response
        .headers_mut()
        .insert(header::SET_COOKIE, clear_cookie);
    Ok(response)
}

/// Return the currently authenticated Admin user profile and session expiration.
#[utoipa::path(
    get,
    path = "/api/admin/v1/auth/me",
    operation_id = "getAdminMe",
    tag = "admin",
    responses(
        (status = 200, description = "Current authenticated Admin profile", body = AdminAuthResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn get_me(auth: AuthenticatedAdmin) -> Json<AdminAuthResponseDto> {
    Json(AdminAuthResponseDto {
        admin: auth.session.admin.into(),
        session_expires_at: format_rfc3339(auth.session.expires_at),
    })
}

// ============================================================================
// Admin Scopes & Declarative Config Endpoints
// ============================================================================

/// List all commercial channels and their stores for the Admin scope selector.
#[utoipa::path(
    get,
    path = "/api/admin/v1/scopes",
    operation_id = "listAdminScopes",
    tag = "admin",
    responses(
        (status = 200, description = "Channels and nested stores", body = AdminScopesResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn list_scopes(
    State(state): State<AppState>,
    _auth: AuthenticatedAdmin,
) -> Result<Json<AdminScopesResponseDto>, ApiError> {
    let channels = list_admin_scopes(&state.db)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/scopes"))?;
    Ok(Json(AdminScopesResponseDto {
        channels: channels.into_iter().map(Into::into).collect(),
    }))
}

/// Return all registered declarative `ConfigSectionSchema` definitions across Rust modules.
#[utoipa::path(
    get,
    path = "/api/admin/v1/config/schema",
    operation_id = "getAdminConfigSchema",
    tag = "admin",
    responses(
        (status = 200, description = "Declarative module configuration schemas", body = AdminConfigSchemaResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn get_config_schema(
    State(state): State<AppState>,
    _auth: AuthenticatedAdmin,
) -> Json<AdminConfigSchemaResponseDto> {
    Json(AdminConfigSchemaResponseDto {
        sections: state.config_service.schemas().to_vec(),
    })
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct GetConfigValuesQuery {
    /// Target scope level (`global`, `channel`, or `store`). Defaults to `global`.
    pub scope_type: Option<ScopeLevel>,
    /// Target channel or store UUID (required when `scope_type` is `channel` or `store`).
    pub scope_id: Option<Uuid>,
}

fn resolve_scope_params(
    scope_type: ScopeLevel,
    scope_id: Option<Uuid>,
) -> Result<Scope, CuppedoError> {
    match (scope_type, scope_id) {
        (ScopeLevel::Global, None) => Ok(Scope::Global),
        (ScopeLevel::Global, Some(_)) => {
            let mut fields = BTreeMap::new();
            fields.insert(
                "scope_id".to_owned(),
                vec!["scope_id must be omitted when scope_type is global".to_owned()],
            );
            Err(CuppedoError::Validation {
                code: "invalid_scope".to_owned(),
                message: "scope_id must be null for global scope".to_owned(),
                fields,
            })
        }
        (ScopeLevel::Channel, Some(id)) => Ok(Scope::Channel(id)),
        (ScopeLevel::Store, Some(id)) => Ok(Scope::Store(id)),
        (ScopeLevel::Channel | ScopeLevel::Store, None) => {
            let mut fields = BTreeMap::new();
            fields.insert(
                "scope_id".to_owned(),
                vec!["scope_id is required for channel or store scope".to_owned()],
            );
            Err(CuppedoError::Validation {
                code: "invalid_scope".to_owned(),
                message: "scope_id is required when scope_type is channel or store".to_owned(),
                fields,
            })
        }
    }
}

/// Resolve effective configuration values for a target scope (`Store -> Channel -> Global -> default`).
///
/// Secret fields are NEVER returned in plaintext (`value` is omitted, `secret_configured` is boolean).
#[utoipa::path(
    get,
    path = "/api/admin/v1/config/values",
    operation_id = "getAdminConfigValues",
    tag = "admin",
    params(GetConfigValuesQuery),
    responses(
        (status = 200, description = "Resolved multi-scope configuration values with inheritance metadata", body = AdminConfigValuesResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Target channel or store not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Invalid scope parameters", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn get_config_values(
    State(state): State<AppState>,
    _auth: AuthenticatedAdmin,
    Query(query): Query<GetConfigValuesQuery>,
) -> Result<Json<AdminConfigValuesResponseDto>, ApiError> {
    let scope_type = query.scope_type.unwrap_or(ScopeLevel::Global);
    let scope = resolve_scope_params(scope_type, query.scope_id)
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/config/values"))?;

    let values = state
        .config_service
        .get_resolved_values(scope)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/config/values"))?;

    Ok(Json(AdminConfigValuesResponseDto {
        scope_type: scope.level(),
        scope_id: scope.id(),
        values: values.into_iter().map(Into::into).collect(),
    }))
}

/// Validate and persist configuration overrides for a target scope (encrypting `Secret` fields with `AES-256-GCM`).
#[utoipa::path(
    put,
    path = "/api/admin/v1/config/values",
    operation_id = "updateAdminConfigValues",
    tag = "admin",
    request_body = UpdateAdminConfigValuesRequestDto,
    responses(
        (status = 200, description = "Updated resolved multi-scope configuration values", body = AdminConfigValuesResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Missing X-Cuppedo-Client anti-CSRF header, or role not allowed to change configuration", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Target channel or store not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Schema validation error", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn put_config_values(
    State(state): State<AppState>,
    auth: AuthenticatedAdmin,
    Json(body): Json<UpdateAdminConfigValuesRequestDto>,
) -> Result<Json<AdminConfigValuesResponseDto>, ApiError> {
    let admin = &auth.session.admin;
    if !can_write_config(&admin.role_code) {
        tracing::warn!(
            target: "cuppedo::audit",
            admin_id = %admin.id,
            role = %admin.role_code,
            "config update rejected: role is read-only for configuration"
        );
        return Err(ApiError::from(CuppedoError::ForbiddenCode {
            code: "insufficient_role".to_owned(),
            message: format!(
                "role '{}' cannot change configuration (requires one of: {})",
                admin.role_code,
                CONFIG_WRITE_ROLES.join(", ")
            ),
        })
        .with_instance("/api/admin/v1/config/values"));
    }

    let scope = resolve_scope_params(body.scope_type, body.scope_id)
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/config/values"))?;

    let updates: Vec<ConfigValueUpdate> = body.updates.into_iter().map(Into::into).collect();
    let values = state
        .config_service
        .update_values(scope, &updates)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/config/values"))?;

    // Audit trail: WHO changed WHICH fields at WHICH scope (never the values: secrets and IBANs
    // must not leak into logs).
    let changed_fields: Vec<String> = updates
        .iter()
        .map(|u| {
            format!(
                "{}.{}{}",
                u.module_id,
                u.path,
                if u.inherit {
                    " (reset to inherited)"
                } else {
                    ""
                }
            )
        })
        .collect();
    tracing::info!(
        target: "cuppedo::audit",
        admin_id = %admin.id,
        scope_type = %scope.scope_type(),
        scope_id = ?scope.id(),
        fields = ?changed_fields,
        "admin configuration updated"
    );

    Ok(Json(AdminConfigValuesResponseDto {
        scope_type: scope.level(),
        scope_id: scope.id(),
        values: values.into_iter().map(Into::into).collect(),
    }))
}

// ============================================================================
// Admin Order Endpoints (Authenticated + Audit Trail)
// ============================================================================

#[derive(Debug, Deserialize, IntoParams)]
pub struct ListAdminOrdersQuery {
    pub order_status: Option<OrderStatus>,
    pub payment_status: Option<PaymentStatus>,
    pub fulfillment_status: Option<FulfillmentStatus>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

/// List orders across the 3 orthogonal lifecycle axes (`order_status`, `payment_status`, `fulfillment_status`).
#[utoipa::path(
    get,
    path = "/api/admin/v1/orders",
    operation_id = "listAdminOrders",
    tag = "admin",
    params(ListAdminOrdersQuery),
    responses(
        (status = 200, description = "Paginated list of orders", body = AdminOrderListResponseDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
    _auth: AuthenticatedAdmin,
    Query(query): Query<ListAdminOrdersQuery>,
) -> Result<Json<AdminOrderListResponseDto>, ApiError> {
    let filter = AdminOrderListFilter {
        order_status: query.order_status,
        payment_status: query.payment_status,
        fulfillment_status: query.fulfillment_status,
        limit: query.limit.unwrap_or(50),
        offset: query.offset.unwrap_or(0),
    };

    let (orders, total) = list_admin_orders(&state.db, &filter)
        .await
        .map_err(|err| ApiError::from(err).with_instance("/api/admin/v1/orders"))?;

    Ok(Json(AdminOrderListResponseDto {
        items: orders.into_iter().map(Into::into).collect(),
        total,
    }))
}

/// Fetch detailed order snapshot, line items, payment attempts, and audit history.
#[utoipa::path(
    get,
    path = "/api/admin/v1/orders/{id}",
    operation_id = "getAdminOrder",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "Order UUID")
    ),
    responses(
        (status = 200, description = "Full order detail", body = AdminOrderDetailDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn get_order(
    State(state): State<AppState>,
    _auth: AuthenticatedAdmin,
    Path(id): Path<Uuid>,
) -> Result<Json<AdminOrderDetailDto>, ApiError> {
    let detail = get_admin_order_detail(&state.db, id)
        .await
        .map_err(|err| ApiError::from(err).with_instance(format!("/api/admin/v1/orders/{id}")))?;
    Ok(Json(detail.into()))
}

/// Manually confirm receipt of a Bank Transfer for an unpaid pending order.
#[utoipa::path(
    post,
    path = "/api/admin/v1/orders/{id}/confirm-bank-transfer",
    operation_id = "confirmAdminBankTransfer",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "Order UUID")
    ),
    request_body = ConfirmBankTransferRequestDto,
    responses(
        (status = 200, description = "Order confirmed and marked paid", body = AdminOrderDetailDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Missing X-Cuppedo-Client anti-CSRF header", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Order already canceled or invalid state", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Received amount or timestamp invalid", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_confirm_bank_transfer(
    State(state): State<AppState>,
    auth: AuthenticatedAdmin,
    Path(id): Path<Uuid>,
    Json(body): Json<ConfirmBankTransferRequestDto>,
) -> Result<Json<AdminOrderDetailDto>, ApiError> {
    let received_at = match body
        .received_at
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => {
            let parsed = OffsetDateTime::parse(raw, &Rfc3339).map_err(|_| {
                let mut fields = BTreeMap::new();
                fields.insert(
                    "received_at".to_owned(),
                    vec!["must be a valid RFC 3339 timestamp".to_owned()],
                );
                ApiError::from(CuppedoError::Validation {
                    code: "validation_failed".to_owned(),
                    message: "invalid received_at timestamp".to_owned(),
                    fields,
                })
            })?;
            Some(parsed)
        }
        None => None,
    };

    let input = ConfirmBankTransferInput {
        received_amount: body.received_amount,
        bank_reference: body.bank_reference,
        received_at,
        comment: body.comment,
        admin_id: Some(auth.session.admin.id),
    };

    let detail = confirm_bank_transfer(&state.db, id, &input)
        .await
        .map_err(|err| {
            ApiError::from(err)
                .with_instance(format!("/api/admin/v1/orders/{id}/confirm-bank-transfer"))
        })?;
    tracing::info!(
        target: "cuppedo::audit",
        admin_id = %auth.session.admin.id,
        order_id = %id,
        "admin confirmed bank transfer"
    );

    Ok(Json(detail.into()))
}

/// Cancel an unpaid pending order and release its reserved stock in ascending `product_id` order.
#[utoipa::path(
    post,
    path = "/api/admin/v1/orders/{id}/cancel",
    operation_id = "cancelAdminOrder",
    tag = "admin",
    params(
        ("id" = Uuid, Path, description = "Order UUID")
    ),
    request_body = CancelOrderRequestDto,
    responses(
        (status = 200, description = "Order canceled and stock released", body = AdminOrderDetailDto),
        (status = 401, description = "Authentication required", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 403, description = "Missing X-Cuppedo-Client anti-CSRF header", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Order is not cancelable", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_cancel_order(
    State(state): State<AppState>,
    auth: AuthenticatedAdmin,
    Path(id): Path<Uuid>,
    body: Option<Json<CancelOrderRequestDto>>,
) -> Result<Json<AdminOrderDetailDto>, ApiError> {
    let reason = body.and_then(|Json(b)| b.reason);
    let detail = cancel_order(
        &state.db,
        id,
        reason.as_deref(),
        Some(auth.session.admin.id),
    )
    .await
    .map_err(|err| {
        ApiError::from(err).with_instance(format!("/api/admin/v1/orders/{id}/cancel"))
    })?;
    tracing::info!(
        target: "cuppedo::audit",
        admin_id = %auth.session.admin.id,
        order_id = %id,
        "admin canceled order"
    );

    Ok(Json(detail.into()))
}
