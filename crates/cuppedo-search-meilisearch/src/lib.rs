#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

//! Native **Meilisearch Community Edition** (MIT) search adapter for Cuppedo.
//!
//! Uses 1 index per store (`cuppedo_products_<store_code>`), storing integer `price_minor`
//! for range filtering/sorting and pre-formatted `price_display` (`Money::display()`).
//! Full indexing and faceted queries are activated in Sprint 3 and P1.4.

use async_trait::async_trait;
use cuppedo_ext::{CuppedoModule, SearchDocument, SearchEngine, SearchQuery, SearchResults};
use cuppedo_types::{
    ConfigFieldSchema, ConfigFieldType, ConfigSectionSchema, CuppedoError, ScopeLevel,
};
use uuid::Uuid;

/// Configuration for connecting to a native Meilisearch Community Edition daemon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeilisearchConfig {
    pub base_url: String,
    pub api_key: Option<String>,
}

/// Meilisearch Community Edition search adapter implementing [`SearchEngine`] and [`CuppedoModule`].
#[derive(Debug, Clone)]
pub struct MeilisearchEngine {
    config: MeilisearchConfig,
    http: reqwest::Client,
}

impl MeilisearchEngine {
    /// Create a new Meilisearch adapter instance.
    #[must_use]
    pub fn new(config: MeilisearchConfig) -> Self {
        Self {
            config,
            http: reqwest::Client::new(),
        }
    }

    /// Return the configured Meilisearch base URL.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.config.base_url
    }

    /// Canonical per-store index name (`cuppedo_products_<store_code>`).
    #[must_use]
    pub fn index_name(store_code: &str) -> String {
        let sanitized: String = store_code
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        format!("cuppedo_products_{sanitized}")
    }
}

impl CuppedoModule for MeilisearchEngine {
    fn id(&self) -> &'static str {
        "search_meilisearch"
    }

    fn name(&self) -> &'static str {
        "Meilisearch Community Edition"
    }

    fn version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    fn config_sections(&self) -> Vec<ConfigSectionSchema> {
        vec![ConfigSectionSchema {
            module_id: self.id().to_owned(),
            section_id: "connection".to_owned(),
            label: "Meilisearch Connection".to_owned(),
            description: Some(
                "Connection settings for native Meilisearch Community Edition (MIT).".to_owned(),
            ),
            scope_level: ScopeLevel::Global,
            fields: vec![
                ConfigFieldSchema {
                    path: "base_url".to_owned(),
                    label: "Base URL".to_owned(),
                    description: Some("Local or internal Meilisearch HTTP endpoint.".to_owned()),
                    field_type: ConfigFieldType::Text,
                    required: true,
                    default_value: Some(serde_json::json!("http://127.0.0.1:7700")),
                    options: Vec::new(),
                    min: None,
                    max: None,
                },
                ConfigFieldSchema {
                    path: "api_key".to_owned(),
                    label: "API Key".to_owned(),
                    description: Some("Optional Meilisearch master/admin key.".to_owned()),
                    field_type: ConfigFieldType::Secret,
                    required: false,
                    default_value: None,
                    options: Vec::new(),
                    min: None,
                    max: None,
                },
            ],
        }]
    }
}

#[async_trait]
impl SearchEngine for MeilisearchEngine {
    async fn upsert_documents(
        &self,
        store_code: &str,
        documents: &[SearchDocument],
    ) -> Result<(), CuppedoError> {
        if documents.is_empty() {
            return Ok(());
        }
        let index = Self::index_name(store_code);
        let url = format!(
            "{}/indexes/{index}/documents?primaryKey=product_id",
            self.config.base_url.trim_end_matches('/')
        );
        let mut req = self.http.post(url).json(documents);
        if let Some(key) = &self.config.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch request failed: {err}"),
            })?;
        if !resp.status().is_success() {
            return Err(CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch upsert returned HTTP {}", resp.status()),
            });
        }
        Ok(())
    }

    async fn delete_documents(
        &self,
        store_code: &str,
        product_ids: &[Uuid],
    ) -> Result<(), CuppedoError> {
        if product_ids.is_empty() {
            return Ok(());
        }
        let index = Self::index_name(store_code);
        let url = format!(
            "{}/indexes/{index}/documents/delete-batch",
            self.config.base_url.trim_end_matches('/')
        );
        let mut req = self.http.post(url).json(product_ids);
        if let Some(key) = &self.config.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch delete request failed: {err}"),
            })?;
        if !resp.status().is_success() {
            return Err(CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch delete returned HTTP {}", resp.status()),
            });
        }
        Ok(())
    }

    async fn search(&self, query: &SearchQuery) -> Result<SearchResults, CuppedoError> {
        let index = Self::index_name(&query.store_code);
        let url = format!(
            "{}/indexes/{index}/search",
            self.config.base_url.trim_end_matches('/')
        );
        let body = serde_json::json!({
            "q": query.query,
            "limit": query.limit,
            "offset": query.offset,
        });
        let mut req = self.http.post(url).json(&body);
        if let Some(key) = &self.config.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req
            .send()
            .await
            .map_err(|err| CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch search failed: {err}"),
            })?;
        if !resp.status().is_success() {
            return Err(CuppedoError::ServiceUnavailable {
                message: format!("Meilisearch search returned HTTP {}", resp.status()),
            });
        }
        resp.json::<SearchResults>()
            .await
            .map_err(|err| CuppedoError::Internal {
                message: format!("failed to decode Meilisearch response: {err}"),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_canonical_per_store_index_name() {
        assert_eq!(
            MeilisearchEngine::index_name("default_fr"),
            "cuppedo_products_default_fr"
        );
        assert_eq!(
            MeilisearchEngine::index_name("FR.Main"),
            "cuppedo_products_fr_main"
        );
    }
}
