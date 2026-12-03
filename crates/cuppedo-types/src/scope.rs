use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Configuration or domain scope level in Cuppedo's 2-level hierarchy (`Channel -> Store`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ScopeLevel {
    Global,
    Channel,
    Store,
}

/// Concrete scope selector identifying either global scope, a specific channel, or a specific store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(tag = "scope_type", content = "scope_id", rename_all = "snake_case")]
pub enum Scope {
    Global,
    Channel(Uuid),
    Store(Uuid),
}

impl Scope {
    /// Return the corresponding [`ScopeLevel`].
    #[must_use]
    pub const fn level(self) -> ScopeLevel {
        match self {
            Self::Global => ScopeLevel::Global,
            Self::Channel(_) => ScopeLevel::Channel,
            Self::Store(_) => ScopeLevel::Store,
        }
    }

    /// Return the underlying UUID if not global.
    #[must_use]
    pub const fn id(self) -> Option<Uuid> {
        match self {
            Self::Global => None,
            Self::Channel(id) | Self::Store(id) => Some(id),
        }
    }
}
