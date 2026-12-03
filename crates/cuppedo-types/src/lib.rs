#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod config;
pub mod error;
pub mod money;
pub mod scope;
pub mod time_utils;

pub use config::{ConfigFieldSchema, ConfigFieldType, ConfigSectionSchema, ConfigSelectOption};
pub use error::{CuppedoError, ProblemDetails};
pub use money::{CurrencyCode, CurrencyCodeError, Money, round_currency};
pub use scope::{Scope, ScopeLevel};
pub use time_utils::{TimeError, calendar_year_in_timezone};
