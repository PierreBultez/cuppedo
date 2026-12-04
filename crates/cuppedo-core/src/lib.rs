#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Core Cuppedo domain services, PostgreSQL 18+ migrations, declarative config engine,
//! Admin authentication, and `SKIP LOCKED` async worker.
//!
//! Strictly zero Axum / HTTP framework dependencies.

pub mod auth;
pub mod cart;
pub mod catalog;
pub mod config;
pub mod db;
pub mod demo;
pub mod hooks;
pub mod orders;
pub mod seed;
pub mod tax;
pub mod worker;

pub use auth::{
    ALLOWED_ADMIN_ROLES, AdminLoginResult, AdminUserView, AuthenticatedAdminSession,
    CONFIG_WRITE_ROLES, CreateAdminInput, DEFAULT_ADMIN_SESSION_TTL_HOURS,
    LOCKOUT_DURATION_MINUTES, MAX_FAILED_LOGIN_ATTEMPTS, MIN_ADMIN_PASSWORD_LEN,
    authenticate_admin, can_write_config, create_admin_user, hash_password, revoke_admin_session,
    verify_admin_session, verify_password, verify_password_off_runtime,
};
pub use cart::{
    CartItemView, CartView, CartWithToken, add_cart_item, add_cart_item_with_hooks,
    create_guest_cart, generate_opaque_token, get_guest_cart, get_guest_cart_with_hooks,
    hash_opaque_token, remove_cart_item, remove_cart_item_with_hooks, update_cart_destination,
    update_cart_destination_with_hooks, update_cart_item, update_cart_item_with_hooks,
};
pub use catalog::{
    ResolvedStorefrontRoute, StorefrontBootstrap, StorefrontCountry, StorefrontProductDetail,
    StorefrontProductSummary, get_storefront_bootstrap, normalize_route_path,
    resolve_storefront_path,
};
pub use config::{
    AdminScopeChannel, AdminScopeStore, ConfigService, ConfigValueSource, ConfigValueUpdate,
    MasterKey, ResolvedConfigEntry, list_admin_scopes,
};
pub use db::{MIGRATOR, check_database_readiness, connect_pool, run_migrations};
pub use demo::{DEMO_PRODUCT_SKU, DEMO_PRODUCT_SLUG, DemoInstallReport, install_demo_data};
pub use orders::{
    AdminOrderDetail, AdminOrderItemView, AdminOrderListFilter, AdminOrderPaymentView,
    AdminOrderStatusHistoryView, AdminOrderSummary, ConfirmBankTransferInput, ExpireOrderOutcome,
    OrderAxes, PaymentSettlementEvent, PlaceOrderInput, PlaceOrderOutput, cancel_order,
    confirm_bank_transfer, expire_unpaid_order, format_sequence_number, get_admin_order_detail,
    list_admin_orders, place_order, place_order_with_hooks,
};
pub use seed::{SeedSummary, seed_baseline};
pub use tax::{
    AllocationEntry, CalculatedLine, CalculationLineInput, CalculationShippingInput,
    CartCalculationInput, CartCalculationOutput, EuCrossBorderPricingPolicy, ResolvedTaxRate,
    SellerTaxProfile, TaxBreakdownEntry, VatTerritory, allocate_largest_remainder,
    calculate_cart_totals, resolve_tax_rate_with_short_circuits, resolve_vat_territory,
};
pub use worker::{
    AsyncJobHandler, AsyncWorker, ClaimedAsyncJob, ExpireSweepReport, HousekeepingReport,
    JOB_TYPE_EXPIRE_UNPAID_SWEEP, WorkerConfig, WorkerStepOutcome, claim_next_job, complete_job,
    compute_backoff_seconds, enqueue_async_job, fail_job, purge_housekeeping,
    sweep_expired_unpaid_orders,
};
