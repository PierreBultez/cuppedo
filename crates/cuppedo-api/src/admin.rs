//! Minimal Sprint 1 Admin Order API (`/api/admin/v1/*`) — strictly restricted to loopback (`127.0.0.1` / `::1`)
//! until full Admin Authentication & PostgreSQL sessions land in Sprint 2.

use std::collections::BTreeMap;
use std::net::SocketAddr;

use axum::Json;
use axum::body::Body;
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use cuppedo_core::{
    AdminOrderListFilter, ConfirmBankTransferInput, cancel_order, confirm_bank_transfer,
    get_admin_order_detail, list_admin_orders,
};
use cuppedo_types::{CuppedoError, FulfillmentStatus, OrderStatus, PaymentStatus, ProblemDetails};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::dto::{
    AdminOrderDetailDto, AdminOrderListResponseDto, CancelOrderRequestDto,
    ConfirmBankTransferRequestDto,
};
use crate::{ApiError, AppState};

/// Sprint 1 mandatory security middleware: rejects EVERY request to `/api/admin/v1/*`
/// whose peer socket address is missing or is not a loopback address (`127.0.0.1` / `::1`).
///
/// Replaced in Sprint 2 by full Admin Auth (`Argon2id` + PostgreSQL sessions + CSRF).
pub async fn require_loopback_peer(request: Request<Body>, next: Next) -> Response {
    let is_loopback = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|ConnectInfo(addr)| addr.ip().is_loopback());

    if !is_loopback {
        let path = request.uri().path().to_owned();
        let problem = ProblemDetails::new("admin_loopback_only", "Forbidden", 403)
            .with_detail(
                "Admin API is restricted to loopback clients (127.0.0.1 / ::1) during Sprint 1 until full Admin authentication is enabled in Sprint 2.",
            )
            .with_instance(path);
        return ApiError::from_problem(problem).into_response();
    }

    next.run(request).await
}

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
        (status = 403, description = "Loopback-only access guard", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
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
        (status = 403, description = "Loopback-only access guard", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn get_order(
    State(state): State<AppState>,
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
        (status = 403, description = "Loopback-only access guard", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Order already canceled or invalid state", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 422, description = "Received amount or timestamp invalid", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_confirm_bank_transfer(
    State(state): State<AppState>,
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
        admin_id: None,
    };

    let detail = confirm_bank_transfer(&state.db, id, &input)
        .await
        .map_err(|err| {
            ApiError::from(err)
                .with_instance(format!("/api/admin/v1/orders/{id}/confirm-bank-transfer"))
        })?;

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
        (status = 403, description = "Loopback-only access guard", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 404, description = "Order not found", body = ProblemDetails, content_type = "application/problem+json"),
        (status = 409, description = "Order is not cancelable", body = ProblemDetails, content_type = "application/problem+json"),
    )
)]
pub async fn post_cancel_order(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    body: Option<Json<CancelOrderRequestDto>>,
) -> Result<Json<AdminOrderDetailDto>, ApiError> {
    let reason = body.and_then(|Json(b)| b.reason);
    let detail = cancel_order(&state.db, id, reason.as_deref(), None)
        .await
        .map_err(|err| {
            ApiError::from(err).with_instance(format!("/api/admin/v1/orders/{id}/cancel"))
        })?;

    Ok(Json(detail.into()))
}
