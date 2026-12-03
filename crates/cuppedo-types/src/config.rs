use std::collections::BTreeMap;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{CuppedoError, ScopeLevel};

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

impl ConfigFieldSchema {
    /// Validate invariants of a declarative configuration field definition.
    ///
    /// Enforces:
    /// - `Secret` fields MUST NOT declare a `default_value`.
    /// - `Decimal` fields MUST encode `default_value` strictly as a JSON string parseable by
    ///   [`rust_decimal::Decimal`] (never a JSON floating-point number).
    pub fn validate(&self) -> Result<(), CuppedoError> {
        let Some(default_value) = &self.default_value else {
            return Ok(());
        };

        match self.field_type {
            ConfigFieldType::Secret => {
                let mut fields = BTreeMap::new();
                fields.insert(
                    self.path.clone(),
                    vec!["Secret fields must not define a default_value".to_owned()],
                );
                return Err(CuppedoError::Validation {
                    code: "invalid_config_schema".to_owned(),
                    message: format!(
                        "secret config field '{}' cannot have a default value",
                        self.path
                    ),
                    fields,
                });
            }
            ConfigFieldType::Decimal => match default_value.as_str() {
                Some(raw) if Decimal::from_str(raw).is_ok() => {}
                _ => {
                    let mut fields = BTreeMap::new();
                    fields.insert(
                        self.path.clone(),
                        vec![
                            "Decimal default_value must be a base-10 string (never a JSON number)"
                                .to_owned(),
                        ],
                    );
                    return Err(CuppedoError::Validation {
                        code: "invalid_config_schema".to_owned(),
                        message: format!(
                            "decimal config field '{}' must encode default_value as a decimal string",
                            self.path
                        ),
                        fields,
                    });
                }
            },
            _ => {}
        }

        Ok(())
    }
}

impl ConfigSectionSchema {
    /// Validate all fields in this configuration section.
    pub fn validate(&self) -> Result<(), CuppedoError> {
        for field in &self.fields {
            field.validate()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal_field(default_value: Option<serde_json::Value>) -> ConfigFieldSchema {
        ConfigFieldSchema {
            path: "free_shipping_threshold".to_owned(),
            label: "Free Shipping Threshold".to_owned(),
            description: None,
            field_type: ConfigFieldType::Decimal,
            required: false,
            default_value,
            options: Vec::new(),
        }
    }

    #[test]
    fn decimal_field_accepts_decimal_string_and_rejects_json_numbers() {
        assert!(
            decimal_field(Some(serde_json::json!("49.99")))
                .validate()
                .is_ok()
        );
        assert!(decimal_field(None).validate().is_ok());
        assert!(
            decimal_field(Some(serde_json::json!(49.99)))
                .validate()
                .is_err()
        );
        assert!(
            decimal_field(Some(serde_json::json!(50)))
                .validate()
                .is_err()
        );
        assert!(
            decimal_field(Some(serde_json::json!("not-a-decimal")))
                .validate()
                .is_err()
        );
    }

    #[test]
    fn secret_field_rejects_default_value() {
        let field = ConfigFieldSchema {
            path: "api_key".to_owned(),
            label: "API Key".to_owned(),
            description: None,
            field_type: ConfigFieldType::Secret,
            required: true,
            default_value: Some(serde_json::json!("hardcoded")),
            options: Vec::new(),
        };
        assert!(field.validate().is_err());
    }
}
