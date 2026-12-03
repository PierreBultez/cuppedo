#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Core Cuppedo domain services, PostgreSQL 18+ migrations, and idempotent baseline seeding.
//!
//! Strictly zero Axum / HTTP framework dependencies.

pub mod db;
pub mod demo;
pub mod seed;

pub use db::{MIGRATOR, check_database_readiness, connect_pool, run_migrations};
pub use demo::{DemoInstallReport, install_demo_data};
pub use seed::{SeedSummary, seed_baseline};
