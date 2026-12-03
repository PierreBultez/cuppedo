use cuppedo_types::CuppedoError;
use serde::Serialize;
use sqlx::PgPool;

use crate::seed::{SeedSummary, seed_baseline};

/// Report returned by `cuppedo-cli demo install` (Sprint 0 skeleton; enriched in Sprints 1, 3, and P1.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemoInstallReport {
    pub baseline: SeedSummary,
    pub demo_stage: &'static str,
}

/// Strictly refuses any database that already contains catalog, customer, cart, or order records.
///
/// This protects immutable accounting tables and real document sequences from accidental demo installation.
pub async fn ensure_database_empty_for_demo(pool: &PgPool) -> Result<(), CuppedoError> {
    let existing_rows: i64 = sqlx::query_scalar!(
        r#"
        SELECT (
            (SELECT COUNT(*) FROM products)
            + (SELECT COUNT(*) FROM orders)
            + (SELECT COUNT(*) FROM customers)
            + (SELECT COUNT(*) FROM carts)
            + (SELECT COUNT(*) FROM sequences)
        ) AS "total!"
        "#
    )
    .fetch_one(pool)
    .await
    .map_err(|err| CuppedoError::Internal {
        message: format!("failed to verify empty database before demo install: {err}"),
    })?;

    if existing_rows > 0 {
        return Err(CuppedoError::Conflict {
            code: "demo_requires_empty_database".to_owned(),
            message: format!(
                "refusing to run `demo install` on a non-empty database ({existing_rows} existing catalog/order/customer/cart/sequence records found)"
            ),
        });
    }

    Ok(())
}

/// Install Cuppedo demo store baseline (Sprint 0 skeleton).
///
/// Enforces the strict empty-database guard first, then applies the baseline seed.
/// Demo products, categories, and CC0 media are added incrementally in Sprints 1, 3, and P1.5.
pub async fn install_demo_data(pool: &PgPool) -> Result<DemoInstallReport, CuppedoError> {
    ensure_database_empty_for_demo(pool).await?;
    let baseline = seed_baseline(pool).await?;

    Ok(DemoInstallReport {
        baseline,
        demo_stage: "sprint0_skeleton",
    })
}
