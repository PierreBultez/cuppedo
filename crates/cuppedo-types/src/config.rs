use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::ScopeLevel;

/// Supported declarative field types rendered automatically in the Angular v22 Admin UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConfigFieldType {
    Text,
    Textarea,
    Secret,
    Integer,
    Decimal,
    Boolean,
    Select,
    MultiSelect,
    JsonTable,
}

/// Option entry for `Select` or `MultiSelect` declarative configuration fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct ConfigSelectOption {
    pub value: String,
    pub label: String,
}

/// Declarative definition of a single configuration setting field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConfigFieldSchema {
    /// Dot-separated setting path within the module (e.g. `instructions` or `sandbox_mode`).
    pub path: String,
    /// Human-readable label shown in the Admin settings form.
    pub label: String,
    /// Optional help text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Widget and validation type.
    pub field_type: ConfigFieldType,
    /// Whether the setting is mandatory when the module is enabled.
    #[serde(default)]
    pub required: bool,
    /// Optional default value (never populated for `Secret` fields).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<serde_json::Value>,
    /// Allowed options for `Select` / `MultiSelect` fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<ConfigSelectOption>,
}

/// Declarative configuration section exposed by a Rust module via `cuppedo-ext`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ConfigSectionSchema {
    /// Stable module identifier (e.g. `bank_transfer`, `stripe`, `shipping_standard`).
    pub module_id: String,
    /// Section identifier within the module.
    pub section_id: String,
    /// Human-readable section title.
    pub label: String,
    /// Optional section description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Minimum/target scope level at which the section can be configured.
    pub scope_level: ScopeLevel,
    /// Ordered list of declarative configuration fields.
    pub fields: Vec<ConfigFieldSchema>,
}
