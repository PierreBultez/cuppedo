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

impl ScopeLevel {
    /// Return the canonical snake_case database representation (`"global"`, `"channel"`, `"store"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Channel => "channel",
            Self::Store => "store",
        }
    }

    /// Parse a canonical scope level string.
    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "global" => Some(Self::Global),
            "channel" => Some(Self::Channel),
            "store" => Some(Self::Store),
            _ => None,
        }
    }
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

    /// Return the canonical database scope type string.
    #[must_use]
    pub const fn scope_type(self) -> &'static str {
        self.level().as_str()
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
