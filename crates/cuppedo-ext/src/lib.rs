#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Stable, zero-Axum extension contracts for Cuppedo modules.
//!
//! Domain crates (payment providers, shipping carriers, search engines, media storage,
//! email transports, e-invoicing connectors) implement traits from this crate without
//! coupling to Axum or any HTTP framework.

use async_trait::async_trait;
use cuppedo_types::{ConfigSectionSchema, CuppedoError, Money};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Core descriptor implemented by every Cuppedo module crate.
pub trait CuppedoModule: Send + Sync {
    /// Stable snake_case identifier (e.g. `bank_transfer`, `search_meilisearch`).
    fn id(&self) -> &'static str;

    /// Human-readable display name.
    fn name(&self) -> &'static str;

    /// Semantic version of the module.
    fn version(&self) -> &'static str;

    /// Declarative configuration sections automatically rendered in the Admin UI.
    fn config_sections(&self) -> Vec<ConfigSectionSchema> {
        Vec::new()
    }
}

/// Context passed to a [`PaymentProvider`] during Phase 2 of `PlaceOrder`
/// (always executed strictly outside any SQL transaction).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentInitiationContext {
    pub order_id: Uuid,
    pub order_number: String,
    pub attempt_number: i32,
    pub grand_total: Money,
    pub currency_minor_units: u32,
}

/// Offline wire-transfer instructions displayed to the shopper after placing an order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BankTransferInstructions {
    pub account_holder: String,
    pub bank_name: String,
    pub iban: String,
    pub bic: String,
    /// Mandatory wire reference (`order_number`, e.g. `ORD-2026-000001`).
    pub reference: String,
    /// Formatted amount string produced via `Money::display_with_minor_units()`.
    pub amount_display: String,
    /// ISO 4217 currency code.
    pub currency: String,
    /// Human-readable payment instructions shown on confirmation.
    pub instructions: String,
}

/// Outcome returned by [`PaymentProvider::initiate_payment`] during Phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentInitiationResult {
    /// Optional external transaction/session identifier (e.g. Stripe `cs_...`).
    pub provider_transaction_id: Option<String>,
    /// Optional hosted redirect URL (Stripe Checkout Sessions in Sprint 4).
    pub redirect_url: Option<String>,
    /// Optional bank transfer instructions (Bank Transfer in Sprint 1).
    pub bank_transfer_instructions: Option<BankTransferInstructions>,
    /// Structured provider metadata persisted on `order_payments.metadata`.
    pub metadata: serde_json::Value,
}

/// Payment provider extension trait (implemented by `cuppedo-payment-*` crates).
#[async_trait]
pub trait PaymentProvider: Send + Sync {
    /// Stable provider code stored in `order_payments.provider_code`.
    fn code(&self) -> &'static str;

    /// Human-readable payment method title.
    fn title(&self) -> &str;

    /// Whether the payment provider is currently enabled.
    fn is_enabled(&self) -> bool {
        true
    }

    /// Default order expiration window in seconds applied during Phase 1 (`orders.expires_at`).
    fn order_expiration_seconds(&self) -> i64;

    /// Execute Phase 2 payment initiation outside any SQL transaction.
    ///
    /// Bank Transfer performs zero external HTTP calls and never marks an order paid;
    /// Stripe creates a Checkout Session with per-attempt idempotency (Sprint 4).
    async fn initiate_payment(
        &self,
        ctx: &PaymentInitiationContext,
    ) -> Result<PaymentInitiationResult, CuppedoError>;
}

/// Out-of-home pick-up point / relay location descriptor (French/EU relay delivery, P1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickupPoint {
    pub id: String,
    pub carrier_code: String,
    pub name: String,
    pub street_line1: String,
    pub city: String,
    pub postcode: String,
    pub country_code: String,
}

/// Shipping carrier extension trait (implemented by `cuppedo-shipping-*` crates).
#[async_trait]
pub trait ShippingCarrier: Send + Sync {
    /// Stable carrier code stored in `carts` / `orders`.
    fn code(&self) -> &'static str;

    /// Human-readable carrier name.
    fn title(&self) -> &'static str;

    /// Whether this carrier supports out-of-home pick-up points / relays.
    fn supports_pickup_points(&self) -> bool {
        false
    }
}

/// Indexed catalog document for store-scoped search engines (e.g. Meilisearch CE).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchDocument {
    pub product_id: Uuid,
    pub sku: String,
    pub name: String,
    pub slug: String,
    /// Integer minor units for deterministic range filtering and sorting.
    pub price_minor: i64,
    /// Pre-formatted commercial price string produced by `Money::display()`.
    pub price_display: String,
    /// ISO 4217 currency code.
    pub currency: String,
    /// Flattened filterable & searchable attributes.
    pub attributes: serde_json::Value,
}

/// Storefront search request parameters.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SearchQuery {
    pub store_code: String,
    pub query: String,
    pub limit: usize,
    pub offset: usize,
}

/// Storefront search response payload.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SearchResults {
    pub hits: Vec<SearchDocument>,
    pub estimated_total_hits: usize,
}

/// Search engine extension trait (`cuppedo-search-meilisearch` in P0/P1, optional OpenSearch in P2).
#[async_trait]
pub trait SearchEngine: Send + Sync {
    /// Index or update a batch of documents for a specific store code.
    async fn upsert_documents(
        &self,
        store_code: &str,
        documents: &[SearchDocument],
    ) -> Result<(), CuppedoError>;

    /// Delete documents by product ID from a store index.
    async fn delete_documents(
        &self,
        store_code: &str,
        product_ids: &[Uuid],
    ) -> Result<(), CuppedoError>;

    /// Execute a storefront search query.
    async fn search(&self, query: &SearchQuery) -> Result<SearchResults, CuppedoError>;
}

/// No-op [`SearchEngine`] test double for unit and integration tests without a live Meilisearch daemon.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSearchEngine;

#[async_trait]
impl SearchEngine for NoopSearchEngine {
    async fn upsert_documents(
        &self,
        _store_code: &str,
        _documents: &[SearchDocument],
    ) -> Result<(), CuppedoError> {
        Ok(())
    }

    async fn delete_documents(
        &self,
        _store_code: &str,
        _product_ids: &[Uuid],
    ) -> Result<(), CuppedoError> {
        Ok(())
    }

    async fn search(&self, _query: &SearchQuery) -> Result<SearchResults, CuppedoError> {
        Ok(SearchResults::default())
    }
}

/// Binary media storage trait (local disk in P0, S3/R2 in P2).
#[async_trait]
pub trait MediaStorage: Send + Sync {
    async fn put(
        &self,
        storage_key: &str,
        bytes: Vec<u8>,
        mime_type: &str,
    ) -> Result<(), CuppedoError>;
    async fn delete(&self, storage_key: &str) -> Result<(), CuppedoError>;
}

/// Transactional email message payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailMessage {
    pub to: String,
    pub subject: String,
    pub text_body: String,
    pub html_body: Option<String>,
}

/// Transactional email transport trait (`lettre` in P1; suppressed in Demo Mode).
#[async_trait]
pub trait EmailTransport: Send + Sync {
    async fn send(&self, message: &EmailMessage) -> Result<(), CuppedoError>;
}

/// E-invoicing PA / PDP connector trait (DGFiP v3.2 / AFNOR XP Z12-013 target).
#[async_trait]
pub trait EInvoicingProvider: Send + Sync {
    fn code(&self) -> &'static str;
}

/// Lifecycle hook invoked during cart recalculation (wired in Sprint 2).
#[async_trait]
pub trait CartHook: Send + Sync {
    fn id(&self) -> &'static str;
}

/// Lifecycle hook invoked during checkout validation (wired in Sprint 2).
#[async_trait]
pub trait CheckoutHook: Send + Sync {
    fn id(&self) -> &'static str;
}

/// Subscriber invoked on domain order events (wired in Sprint 2).
#[async_trait]
pub trait OrderEventSubscriber: Send + Sync {
    fn id(&self) -> &'static str;
}

/// Helper converting [`Money`] into `(price_minor, price_display)` for search indexing.
#[must_use]
pub fn money_to_search_price(money: Money, minor_units: u32) -> Option<(i64, String)> {
    let minor = money.to_minor_units(minor_units)?;
    let display = money.display_with_minor_units(minor_units);
    Some((minor, display))
}
