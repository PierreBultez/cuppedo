use cuppedo_types::CuppedoError;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::seed::{SeedSummary, seed_baseline};

/// Canonical demo product SKU seeded in Sprint 1 for the end-to-end vertical slice.
pub const DEMO_PRODUCT_SKU: &str = "CUP-HOODIE-001";
/// Canonical demo product route path resolved via cookieless `GET /api/store/v1/resolve`.
pub const DEMO_PRODUCT_SLUG: &str = "hoodie-essentiel-cuppedo-noir";

/// Report returned by `cuppedo-cli demo install` (Sprint 1 vertical slice fixture).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemoInstallReport {
    pub baseline: SeedSummary,
    pub demo_stage: &'static str,
    pub demo_product_id: Uuid,
    pub demo_product_sku: &'static str,
    pub demo_product_path: &'static str,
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

/// Install Cuppedo demo store baseline + Sprint 1 initial demo product fixture.
///
/// Enforces the strict empty-database guard first, applies the baseline seed, and inserts
/// one active demo product with channel assignment, French localization, TTC EUR price,
/// initial `price_history`, warehouse stock (`inventory_items`), and canonical `route_aliases`.
pub async fn install_demo_data(pool: &PgPool) -> Result<DemoInstallReport, CuppedoError> {
    ensure_database_empty_for_demo(pool).await?;
    let baseline = seed_baseline(pool).await?;

    let mut tx = pool.begin().await.map_err(db_err)?;

    let product_tax_class_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;

    let gpsr_manufacturer = json!({
        "name": "Atelier Cuppedo Demo SAS",
        "address": "12 rue de la République, 69002 Lyon, France",
        "email": "gpsr@cuppedo-demo.invalid",
        "url": "https://cuppedo-demo.invalid/gpsr"
    });
    let gpsr_eu_responsible = json!({
        "name": "Atelier Cuppedo Demo SAS (UE)",
        "address": "12 rue de la République, 69002 Lyon, France",
        "email": "compliance@cuppedo-demo.invalid"
    });
    let gpsr_warnings = json!({
        "fr": "Laver sur l'envers à 30 °C. Ne pas sécher en tambour.",
        "en": "Wash inside out at 30 °C. Do not tumble dry."
    });
    let unit_qty = Decimal::ONE;

    let demo_product_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO products (
            sku, product_type, attribute_set_id, tax_class_id,
            status, visibility, weight_grams,
            unit_measure, unit_quantity,
            is_withdrawal_excluded,
            gpsr_manufacturer, gpsr_eu_responsible, gpsr_safety_warnings_i18n,
            attributes
        )
        VALUES (
            $1, 'simple', $2, $3,
            'active', 'catalog_search', 580,
            'piece', $4,
            FALSE,
            $5, $6, $7,
            '{"composition": "100% coton biologique 420 g/m²", "color": "Noir profond"}'::jsonb
        )
        RETURNING id
        "#,
        DEMO_PRODUCT_SKU,
        baseline.default_attribute_set_id,
        product_tax_class_id,
        unit_qty,
        gpsr_manufacturer,
        gpsr_eu_responsible,
        gpsr_warnings,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_channels (product_id, channel_id, is_enabled)
        VALUES ($1, $2, TRUE)
        "#,
        demo_product_id,
        baseline.channel_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_translations (
            product_id, store_id, name, slug,
            short_description, description, meta_title, meta_description
        )
        VALUES (
            $1, $2,
            'Hoodie Essentiel Cuppedo — Noir',
            $3,
            'Coton biologique épais 420 g/m², coupe droite structurée, fabriqué au Portugal.',
            'Conçu pour durer, le Hoodie Essentiel Cuppedo associe un molleton 100 % coton biologique non brossé (420 g/m²) à des finitions bords-côtes renforcées. Garantie légale de conformité 2 ans et droit de rétractation légal de 14 jours.',
            'Hoodie Essentiel Cuppedo — Noir | Boutique Démo Cuppedo',
            'Hoodie en coton biologique 420 g/m², prix TTC EUR avec calcul TVA EN 16931.'
        )
        "#,
        demo_product_id,
        baseline.store_id,
        DEMO_PRODUCT_SLUG,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let demo_price = Decimal::new(8990, 2); // 89.90 EUR TTC (20% FR VAT)
    sqlx::query!(
        r#"
        INSERT INTO product_prices (
            product_id, channel_id, customer_group_id, min_qty,
            currency_code, tax_included, price, valid_period
        )
        VALUES (
            $1, $2, NULL, 1,
            'EUR', TRUE, $3, tstzrange(now() - interval '1 hour', NULL, '[)')
        )
        "#,
        demo_product_id,
        baseline.channel_id,
        demo_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    // Record initial price_history because the demo product is inserted as 'active'.
    sqlx::query!(
        r#"
        INSERT INTO price_history (
            product_id, channel_id, currency_code, tax_included, effective_price
        )
        VALUES ($1, $2, 'EUR', TRUE, $3)
        "#,
        demo_product_id,
        baseline.channel_id,
        demo_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let initial_stock = Decimal::from(25);
    sqlx::query!(
        r#"
        INSERT INTO inventory_items (
            product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder
        )
        VALUES ($1, 'default', $2, 0, TRUE, FALSE)
        "#,
        demo_product_id,
        initial_stock,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO route_aliases (
            store_id, path, target_type, target_id, http_status, is_system_managed
        )
        VALUES ($1, $2, 'product', $3, 200, TRUE)
        "#,
        baseline.store_id,
        DEMO_PRODUCT_SLUG,
        demo_product_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    Ok(DemoInstallReport {
        baseline,
        demo_stage: "sprint1_vertical_slice",
        demo_product_id,
        demo_product_sku: DEMO_PRODUCT_SKU,
        demo_product_path: DEMO_PRODUCT_SLUG,
    })
}

fn db_err(err: sqlx::Error) -> CuppedoError {
    CuppedoError::Internal {
        message: format!("database error during demo install: {err}"),
    }
}
