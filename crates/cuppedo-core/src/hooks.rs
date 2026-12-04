//! Guarded execution of module lifecycle hooks (`CartHook`, `CheckoutHook`).
//!
//! Hooks run while a cart row lock and a pooled connection are held, so they MUST be pure
//! in-memory logic. Two runtime guards enforce the contract:
//! - a hard [`HOOK_TIMEOUT`] (a slow hook fails the request instead of stalling the lock), and
//! - namespacing: a hook may only write `extension_data[<hook id>]`.

use std::future::Future;
use std::time::Duration;

use cuppedo_types::CuppedoError;

/// Maximum wall-clock time a single hook invocation may take.
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(2);

/// Await a hook future under [`HOOK_TIMEOUT`].
pub(crate) async fn run_hook<F>(hook_id: &str, fut: F) -> Result<(), CuppedoError>
where
    F: Future<Output = Result<(), CuppedoError>>,
{
    match tokio::time::timeout(HOOK_TIMEOUT, fut).await {
        Ok(result) => result,
        Err(_) => {
            tracing::error!(
                hook_id,
                timeout_ms = HOOK_TIMEOUT.as_millis() as u64,
                "module hook timed out"
            );
            Err(CuppedoError::ServiceUnavailable {
                message: format!(
                    "hook '{hook_id}' exceeded {} ms; hooks must not perform external I/O",
                    HOOK_TIMEOUT.as_millis()
                ),
            })
        }
    }
}

/// Reject any change a hook made outside its own `extension_data[<hook id>]` namespace.
pub(crate) fn ensure_namespaced(
    hook_id: &str,
    before: &serde_json::Value,
    after: &serde_json::Value,
) -> Result<(), CuppedoError> {
    let empty = serde_json::Map::new();
    let before_map = before.as_object().unwrap_or(&empty);
    let Some(after_map) = after.as_object() else {
        return Err(namespace_violation(hook_id));
    };

    let foreign_changed = before_map
        .keys()
        .chain(after_map.keys())
        .filter(|key| key.as_str() != hook_id)
        .any(|key| before_map.get(key) != after_map.get(key));

    if foreign_changed {
        return Err(namespace_violation(hook_id));
    }
    Ok(())
}

fn namespace_violation(hook_id: &str) -> CuppedoError {
    tracing::error!(
        hook_id,
        "module hook wrote outside its extension_data namespace"
    );
    CuppedoError::Internal {
        message: format!(
            "hook '{hook_id}' modified extension_data outside its own '{hook_id}' namespace"
        ),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hooks_may_only_write_their_own_namespace() {
        let before = json!({ "erp": { "synced": true } });
        assert!(
            ensure_namespaced(
                "loyalty",
                &before,
                &json!({ "erp": { "synced": true }, "loyalty": 3 })
            )
            .is_ok()
        );
        assert!(
            ensure_namespaced(
                "loyalty",
                &before,
                &json!({ "erp": { "synced": false }, "loyalty": 3 })
            )
            .is_err()
        );
        assert!(ensure_namespaced("loyalty", &before, &json!({ "loyalty": 3 })).is_err());
        assert!(ensure_namespaced("loyalty", &before, &json!("overwritten")).is_err());
    }

    #[tokio::test]
    async fn slow_hooks_time_out() {
        let res = run_hook("slow", async {
            tokio::time::sleep(HOOK_TIMEOUT + Duration::from_millis(200)).await;
            Ok(())
        })
        .await;
        assert!(matches!(res, Err(CuppedoError::ServiceUnavailable { .. })));
    }
}
