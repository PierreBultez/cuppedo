#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Core Cuppedo domain services, PostgreSQL 18+ migrations, and idempotent baseline seeding.
//!
//! Strictly zero Axum / HTTP framework dependencies.

pub mod cart;
pub mod catalog;
pub mod db;
pub mod demo;
pub mod orders;
pub mod seed;
pub mod tax;

pub use cart::{
    CartItemView, CartView, CartWithToken, add_cart_item, create_guest_cart, generate_opaque_token,
    get_guest_cart, hash_opaque_token, remove_cart_item, update_cart_destination, update_cart_item,
};
pub use catalog::{
    ResolvedStorefrontRoute, StorefrontBootstrap, StorefrontCountry, StorefrontProductDetail,
    StorefrontProductSummary, get_storefront_bootstrap, normalize_route_path,
    resolve_storefront_path,
};
pub use db::{MIGRATOR, check_database_readiness, connect_pool, run_migrations};
pub use demo::{DEMO_PRODUCT_SKU, DEMO_PRODUCT_SLUG, DemoInstallReport, install_demo_data};
pub use orders::{
    AdminOrderDetail, AdminOrderItemView, AdminOrderListFilter, AdminOrderPaymentView,
    AdminOrderStatusHistoryView, AdminOrderSummary, ConfirmBankTransferInput, ExpireOrderOutcome,
    OrderAxes, PaymentSettlementEvent, PlaceOrderInput, PlaceOrderOutput, cancel_order,
    confirm_bank_transfer, expire_unpaid_order, format_sequence_number, get_admin_order_detail,
    list_admin_orders, place_order,
};
pub use seed::{SeedSummary, seed_baseline};
pub use tax::{
    AllocationEntry, CalculatedLine, CalculationLineInput, CalculationShippingInput,
    CartCalculationInput, CartCalculationOutput, EuCrossBorderPricingPolicy, ResolvedTaxRate,
    SellerTaxProfile, TaxBreakdownEntry, VatTerritory, allocate_largest_remainder,
    calculate_cart_totals, resolve_tax_rate_with_short_circuits, resolve_vat_territory,
};
