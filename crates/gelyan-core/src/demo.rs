use gelyan_types::GelyanError;
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::seed::{SeedSummary, seed_baseline};

/// Canonical demo product SKU seeded in Sprint 1 (preserved for vertical-slice compatibility).
pub const DEMO_PRODUCT_SKU: &str = "KPG-HOODIE-001";
/// Canonical demo product route path resolved via cookieless `GET /api/store/v1/resolve`.
pub const DEMO_PRODUCT_SLUG: &str = "hoodie-essentiel-kopang-noir";

/// Sprint 3 demo shoe SKU (20% VAT, active promo with > 30 days base price history, French search test).
pub const DEMO_SHOE_SKU: &str = "KPG-SHOE-002";
pub const DEMO_SHOE_SLUG: &str = "chaussure-toile-ete-ecru";

/// Sprint 3 demo lookbook SKU (5.5% reduced French VAT book).
pub const DEMO_LOOKBOOK_SKU: &str = "KPG-BOOK-003";
pub const DEMO_LOOKBOOK_SLUG: &str = "lookbook-printemps-ete-edition-imprimee";

/// Sprint 3 demo liquid detergent SKU (20% VAT, 500 ml unit pricing, Art. L221-28 hygiene exclusion,
/// isolated past promo demonstrating direct Omnibus 30-day lowest price).
pub const DEMO_SOAP_SKU: &str = "KPG-CARE-004";
pub const DEMO_SOAP_SLUG: &str = "lessive-delicate-bio-500ml";

/// Report returned by `gelyan-cli demo install` (Sprint 3 enriched catalog fixture).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemoInstallReport {
    pub baseline: SeedSummary,
    pub demo_stage: &'static str,
    pub demo_product_id: Uuid,
    pub demo_product_sku: &'static str,
    pub demo_product_path: &'static str,
    pub attributes_created: usize,
    pub categories_created: usize,
    pub products_created: usize,
}

/// Strictly refuses any database that already contains catalog, customer, cart, or order records.
///
/// This protects immutable accounting tables and real document sequences from accidental demo installation.
pub async fn ensure_database_empty_for_demo(pool: &PgPool) -> Result<(), GelyanError> {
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
    .map_err(|err| GelyanError::Internal {
        message: format!("failed to verify empty database before demo install: {err}"),
    })?;

    if existing_rows > 0 {
        return Err(GelyanError::Conflict {
            code: "demo_requires_empty_database".to_owned(),
            message: format!(
                "refusing to run `demo install` on a non-empty database ({existing_rows} existing catalog/order/customer/cart/sequence records found)"
            ),
        });
    }

    Ok(())
}

/// Install the Kopang demo store (Gelyan reference storefront) baseline + Sprint 3 enriched catalog fixture:
/// - Typed attributes (`composition`, `color` with swatches, `season`, translatable `care_instructions`)
///   linked to the `default` attribute set;
/// - Hierarchical `ltree` categories (`vetements`, `vetements/hauts-hoodies`, `vetements/chaussures`,
///   `editions-livres`, `entretien`) with canonical `route_aliases`;
/// - Multi-rate products (20% standard VAT & 5.5% reduced VAT), > 30-day pricing history,
///   active promotions for direct Omnibus verification, unit pricing (`€/l`, `€/pièce`), GPSR metadata,
///   and an Art. L221-28 withdrawal-excluded product.
pub async fn install_demo_data(pool: &PgPool) -> Result<DemoInstallReport, GelyanError> {
    ensure_database_empty_for_demo(pool).await?;
    let baseline = seed_baseline(pool).await?;

    let mut tx = pool.begin().await.map_err(db_err)?;

    let std_tax_class_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;

    let reduced_5_5_tax_class_id: Uuid =
        sqlx::query_scalar!("SELECT id FROM tax_classes WHERE code = 'product_reduced_5_5'")
            .fetch_one(&mut *tx)
            .await
            .map_err(db_err)?;

    // ------------------------------------------------------------------------
    // 1. Typed Attributes & Options attached to `default` attribute set
    // ------------------------------------------------------------------------
    let attr_composition_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO attribute_definitions (
            code, label_i18n, data_type, is_translatable,
            is_filterable, is_searchable, is_variant_axis, is_required, sort_order
        )
        VALUES (
            'composition', '{"fr": "Composition", "en": "Composition"}'::jsonb, 'text', FALSE,
            FALSE, TRUE, FALSE, FALSE, 10
        )
        ON CONFLICT (code) DO UPDATE SET label_i18n = EXCLUDED.label_i18n
        RETURNING id
        "#
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let attr_color_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO attribute_definitions (
            code, label_i18n, data_type, is_translatable,
            is_filterable, is_searchable, is_variant_axis, is_required, sort_order
        )
        VALUES (
            'color', '{"fr": "Couleur", "en": "Color"}'::jsonb, 'select', FALSE,
            TRUE, TRUE, TRUE, FALSE, 20
        )
        ON CONFLICT (code) DO UPDATE SET label_i18n = EXCLUDED.label_i18n
        RETURNING id
        "#
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let color_options = [
        ("noir", "Noir profond", "Deep Black", "#171717", 10),
        ("ecru", "Écru naturel", "Natural Ecru", "#F3ECE1", 20),
        ("bleu-nuit", "Bleu nuit", "Midnight Blue", "#1E3A5F", 30),
        ("vert-foret", "Vert forêt", "Forest Green", "#1F4D3A", 40),
    ];
    for (code, fr, en, hex, order) in color_options {
        let label = json!({ "fr": fr, "en": en });
        sqlx::query!(
            r#"
            INSERT INTO attribute_options (attribute_id, code, label_i18n, swatch_type, swatch_value, sort_order)
            VALUES ($1, $2, $3, 'color', $4, $5)
            ON CONFLICT (attribute_id, code) DO NOTHING
            "#,
            attr_color_id,
            code,
            label,
            hex,
            order,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    let attr_season_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO attribute_definitions (
            code, label_i18n, data_type, is_translatable,
            is_filterable, is_searchable, is_variant_axis, is_required, sort_order
        )
        VALUES (
            'season', '{"fr": "Saison", "en": "Season"}'::jsonb, 'select', FALSE,
            TRUE, TRUE, FALSE, FALSE, 30
        )
        ON CONFLICT (code) DO UPDATE SET label_i18n = EXCLUDED.label_i18n
        RETURNING id
        "#
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let season_options = [
        ("ete", "Été", "Summer", 10),
        ("hiver", "Hiver", "Winter", 20),
        ("toute-saison", "Toute saison", "All Season", 30),
    ];
    for (code, fr, en, order) in season_options {
        let label = json!({ "fr": fr, "en": en });
        sqlx::query!(
            r#"
            INSERT INTO attribute_options (attribute_id, code, label_i18n, swatch_type, swatch_value, sort_order)
            VALUES ($1, $2, $3, 'text', NULL, $4)
            ON CONFLICT (attribute_id, code) DO NOTHING
            "#,
            attr_season_id,
            code,
            label,
            order,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    let attr_care_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO attribute_definitions (
            code, label_i18n, data_type, is_translatable,
            is_filterable, is_searchable, is_variant_axis, is_required, sort_order
        )
        VALUES (
            'care_instructions', '{"fr": "Conseils d''entretien", "en": "Care Instructions"}'::jsonb, 'text', TRUE,
            FALSE, TRUE, FALSE, FALSE, 40
        )
        ON CONFLICT (code) DO UPDATE SET label_i18n = EXCLUDED.label_i18n
        RETURNING id
        "#
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let set_links = [
        (attr_composition_id, "general", 10),
        (attr_color_id, "general", 20),
        (attr_season_id, "general", 30),
        (attr_care_id, "details", 40),
    ];
    for (attr_id, group_name, sort_order) in set_links {
        sqlx::query!(
            r#"
            INSERT INTO attribute_set_items (attribute_set_id, attribute_id, group_name, sort_order)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (attribute_set_id, attribute_id) DO NOTHING
            "#,
            baseline.default_attribute_set_id,
            attr_id,
            group_name,
            sort_order,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    // ------------------------------------------------------------------------
    // 2. Hierarchical `ltree` Categories under store root + `route_aliases`
    // ------------------------------------------------------------------------
    let cat_vetements_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO categories (parent_id, path, position, is_active, include_in_menu)
        VALUES ($1, 'c_placeholder'::ltree, 0, TRUE, TRUE)
        RETURNING id
        "#,
        baseline.root_category_id,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let cat_hoodies_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO categories (parent_id, path, position, is_active, include_in_menu)
        VALUES ($1, 'c_placeholder'::ltree, 0, TRUE, TRUE)
        RETURNING id
        "#,
        cat_vetements_id,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let cat_chaussures_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO categories (parent_id, path, position, is_active, include_in_menu)
        VALUES ($1, 'c_placeholder'::ltree, 1, TRUE, TRUE)
        RETURNING id
        "#,
        cat_vetements_id,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let cat_editions_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO categories (parent_id, path, position, is_active, include_in_menu)
        VALUES ($1, 'c_placeholder'::ltree, 1, TRUE, TRUE)
        RETURNING id
        "#,
        baseline.root_category_id,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let cat_entretien_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO categories (parent_id, path, position, is_active, include_in_menu)
        VALUES ($1, 'c_placeholder'::ltree, 2, TRUE, TRUE)
        RETURNING id
        "#,
        baseline.root_category_id,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    let demo_categories = [
        (
            cat_vetements_id,
            "Vêtements",
            "vetements",
            "vetements",
            "Essentiels textiles conçus en Europe.",
        ),
        (
            cat_hoodies_id,
            "Hauts & Hoodies",
            "hauts-hoodies",
            "vetements/hauts-hoodies",
            "Molletons lourds en coton biologique.",
        ),
        (
            cat_chaussures_id,
            "Chaussures",
            "chaussures",
            "vetements/chaussures",
            "Chaussures légères en toile et semelle caoutchouc naturel.",
        ),
        (
            cat_editions_id,
            "Éditions & Livres",
            "editions-livres",
            "editions-livres",
            "Lookbooks imprimés et éditions papier (TVA réduite 5,5 %).",
        ),
        (
            cat_entretien_id,
            "Entretien textile",
            "entretien",
            "entretien",
            "Produits d'entretien doux pour fibres naturelles.",
        ),
    ];

    for (cat_id, name, slug, canonical_path, desc) in demo_categories {
        sqlx::query!(
            r#"
            INSERT INTO category_translations (category_id, store_id, name, slug, description)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            cat_id,
            baseline.store_id,
            name,
            slug,
            desc,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

        sqlx::query!(
            r#"
            INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status, is_system_managed)
            VALUES ($1, $2, 'category', $3, 200, TRUE)
            "#,
            baseline.store_id,
            canonical_path,
            cat_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }

    // Shared GPSR demo metadata
    let gpsr_manufacturer = json!({
        "name": "Atelier Kopang Demo SAS",
        "address": "12 rue de la République, 69002 Lyon, France",
        "email": "gpsr@kopang-demo.invalid",
        "url": "https://kopang-demo.invalid/gpsr"
    });
    let gpsr_eu_responsible = json!({
        "name": "Atelier Kopang Demo SAS (UE)",
        "address": "12 rue de la République, 69002 Lyon, France",
        "email": "compliance@kopang-demo.invalid"
    });
    let gpsr_warnings_textile = json!({
        "fr": "Laver sur l'envers à 30 °C. Ne pas sécher en tambour.",
        "en": "Wash inside out at 30 °C. Do not tumble dry."
    });

    // ------------------------------------------------------------------------
    // 3. Product 1 (Sprint 1 canonical): Hoodie Essentiel — Noir (20% VAT, 89.90 €)
    // ------------------------------------------------------------------------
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
            '{"composition": "100% coton biologique 420 g/m²", "color": "noir", "season": "toute-saison"}'::jsonb
        )
        RETURNING id
        "#,
        DEMO_PRODUCT_SKU,
        baseline.default_attribute_set_id,
        std_tax_class_id,
        Decimal::ONE,
        gpsr_manufacturer,
        gpsr_eu_responsible,
        gpsr_warnings_textile,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_channels (product_id, channel_id, is_enabled) VALUES ($1, $2, TRUE)",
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
            short_description, description, meta_title, meta_description, attributes_i18n
        )
        VALUES (
            $1, $2,
            'Hoodie Essentiel Kopang — Noir',
            $3,
            'Coton biologique épais 420 g/m², coupe droite structurée, fabriqué au Portugal.',
            'Conçu pour durer, le Hoodie Essentiel Kopang associe un molleton 100 % coton biologique non brossé (420 g/m²) à des finitions bords-côtes renforcées. Garantie légale de conformité 2 ans et droit de rétractation légal de 14 jours.',
            'Hoodie Essentiel Kopang — Noir | Boutique Démo Kopang',
            'Hoodie en coton biologique 420 g/m², prix TTC EUR avec calcul TVA EN 16931.',
            '{"care_instructions": "Lavage délicat 30 °C sur l''envers"}'::jsonb
        )
        "#,
        demo_product_id,
        baseline.store_id,
        DEMO_PRODUCT_SLUG,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_categories (product_id, category_id, position) VALUES ($1, $2, 0)",
        demo_product_id,
        cat_hoodies_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let hoodie_price = Decimal::new(8990, 2);
    sqlx::query!(
        r#"
        INSERT INTO product_prices (
            product_id, channel_id, customer_group_id, min_qty,
            currency_code, tax_included, price, valid_period
        )
        VALUES ($1, $2, NULL, 1, 'EUR', TRUE, $3, tstzrange(now() - interval '45 days', NULL, '[)'))
        "#,
        demo_product_id,
        baseline.channel_id,
        hoodie_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO price_history (product_id, channel_id, currency_code, tax_included, effective_price, recorded_at)
        VALUES ($1, $2, 'EUR', TRUE, $3, now() - interval '45 days')
        "#,
        demo_product_id,
        baseline.channel_id,
        hoodie_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO inventory_items (product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder) VALUES ($1, 'default', $2, 0, TRUE, FALSE)",
        demo_product_id,
        Decimal::from(25),
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status, is_system_managed) VALUES ($1, $2, 'product', $3, 200, TRUE)",
        baseline.store_id,
        DEMO_PRODUCT_SLUG,
        demo_product_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    // ------------------------------------------------------------------------
    // 4. Product 2: Chaussure Toile d'Été — Écru (20% VAT, > 30d history 100 €, active promo 79 €)
    // ------------------------------------------------------------------------
    let shoe_id: Uuid = sqlx::query_scalar!(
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
            'active', 'catalog_search', 640,
            'piece', $4,
            FALSE,
            $5, $6, $7,
            '{"composition": "Toile coton recyclé et semelle caoutchouc naturel", "color": "ecru", "season": "ete"}'::jsonb
        )
        RETURNING id
        "#,
        DEMO_SHOE_SKU,
        baseline.default_attribute_set_id,
        std_tax_class_id,
        Decimal::ONE,
        gpsr_manufacturer,
        gpsr_eu_responsible,
        json!({ "fr": "Nettoyer avec une brosse douce humide.", "en": "Clean with a soft damp brush." }),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_channels (product_id, channel_id, is_enabled) VALUES ($1, $2, TRUE)",
        shoe_id,
        baseline.channel_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_translations (
            product_id, store_id, name, slug,
            short_description, description, meta_title, meta_description, attributes_i18n
        )
        VALUES (
            $1, $2,
            'Chaussure Toile d''Été — Écru',
            $3,
            'Toile respirante en coton recyclé, idéale pour l''été, semelle vulcanisée.',
            'Chaussure basse légère pensée pour les beaux jours. Historique de prix > 30 jours à 100,00 € TTC permettant une annonce de réduction conforme à la directive Omnibus.',
            'Chaussure Toile d''Été — Écru | Boutique Démo Kopang',
            'Chaussure en toile écru pour l''été, promotion conforme Omnibus 30 jours.',
            '{"care_instructions": "Brossage à sec ou savon de Marseille"}'::jsonb
        )
        "#,
        shoe_id,
        baseline.store_id,
        DEMO_SHOE_SLUG,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_categories (product_id, category_id, position) VALUES ($1, $2, 0)",
        shoe_id,
        cat_chaussures_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let shoe_base = Decimal::new(10000, 2); // 100.00 EUR
    let shoe_promo = Decimal::new(7900, 2); // 79.00 EUR (-21% vs 100.00 EUR Omnibus)
    sqlx::query!(
        r#"
        INSERT INTO product_prices (
            product_id, channel_id, customer_group_id, min_qty,
            currency_code, tax_included, price, valid_period
        )
        VALUES ($1, $2, NULL, 1, 'EUR', TRUE, $3, tstzrange(now() - interval '60 days', NULL, '[)'))
        "#,
        shoe_id,
        baseline.channel_id,
        shoe_base,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_promotions (
            product_id, channel_id, customer_group_id,
            currency_code, tax_included, promotional_price, valid_period
        )
        VALUES ($1, $2, NULL, 'EUR', TRUE, $3, tstzrange(now() - interval '2 days', now() + interval '14 days', '[)'))
        "#,
        shoe_id,
        baseline.channel_id,
        shoe_promo,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO price_history (product_id, channel_id, currency_code, tax_included, effective_price, recorded_at)
        VALUES
            ($1, $2, 'EUR', TRUE, $3, now() - interval '45 days'),
            ($1, $2, 'EUR', TRUE, $4, now() - interval '2 days')
        "#,
        shoe_id,
        baseline.channel_id,
        shoe_base,
        shoe_promo,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO inventory_items (product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder) VALUES ($1, 'default', $2, 0, TRUE, FALSE)",
        shoe_id,
        Decimal::from(18),
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status, is_system_managed) VALUES ($1, $2, 'product', $3, 200, TRUE)",
        baseline.store_id,
        DEMO_SHOE_SLUG,
        shoe_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    // ------------------------------------------------------------------------
    // 5. Product 3: Lookbook Printemps-Été (5.5% reduced VAT book, 18.00 €)
    // ------------------------------------------------------------------------
    let book_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO products (
            sku, product_type, attribute_set_id, tax_class_id,
            status, visibility, weight_grams,
            unit_measure, unit_quantity,
            is_withdrawal_excluded,
            gpsr_manufacturer, gpsr_eu_responsible,
            attributes
        )
        VALUES (
            $1, 'simple', $2, $3,
            'active', 'catalog_search', 420,
            'piece', $4,
            FALSE,
            $5, $6,
            '{"composition": "Papier FSC 170 g/m², 96 pages", "season": "ete"}'::jsonb
        )
        RETURNING id
        "#,
        DEMO_LOOKBOOK_SKU,
        baseline.default_attribute_set_id,
        reduced_5_5_tax_class_id,
        Decimal::ONE,
        gpsr_manufacturer,
        gpsr_eu_responsible,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_channels (product_id, channel_id, is_enabled) VALUES ($1, $2, TRUE)",
        book_id,
        baseline.channel_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_translations (
            product_id, store_id, name, slug,
            short_description, description, meta_title, meta_description, attributes_i18n
        )
        VALUES (
            $1, $2,
            'Lookbook Printemps-Été — Édition Imprimée',
            $3,
            'Livre photographique relié 96 pages (TVA réduite 5,5 % livre).',
            'Édition imprimée en France sur papier FSC, soumise au taux réduit de TVA 5,5 % applicable au livre pour valider les paniers multi-taux EN 16931.',
            'Lookbook Printemps-Été — Édition Imprimée | Boutique Démo Kopang',
            'Livre photo 96 pages à TVA réduite 5,5 %.',
            '{"care_instructions": "Conserver à l''abri de l''humidité"}'::jsonb
        )
        "#,
        book_id,
        baseline.store_id,
        DEMO_LOOKBOOK_SLUG,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_categories (product_id, category_id, position) VALUES ($1, $2, 0)",
        book_id,
        cat_editions_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let book_price = Decimal::new(1800, 2);
    sqlx::query!(
        r#"
        INSERT INTO product_prices (
            product_id, channel_id, customer_group_id, min_qty,
            currency_code, tax_included, price, valid_period
        )
        VALUES ($1, $2, NULL, 1, 'EUR', TRUE, $3, tstzrange(now() - interval '40 days', NULL, '[)'))
        "#,
        book_id,
        baseline.channel_id,
        book_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO price_history (product_id, channel_id, currency_code, tax_included, effective_price, recorded_at)
        VALUES ($1, $2, 'EUR', TRUE, $3, now() - interval '40 days')
        "#,
        book_id,
        baseline.channel_id,
        book_price,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO inventory_items (product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder) VALUES ($1, 'default', $2, 0, TRUE, FALSE)",
        book_id,
        Decimal::from(40),
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status, is_system_managed) VALUES ($1, $2, 'product', $3, 200, TRUE)",
        baseline.store_id,
        DEMO_LOOKBOOK_SLUG,
        book_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    // ------------------------------------------------------------------------
    // 6. Product 4: Lessive Délicate Bio 500 ml (unit pricing €/l, Art. L221-28 exclusion,
    //    isolated past promo 12.00 € inside last 30 days + active promo 11.00 € -> Omnibus P_ref = 12.00 €)
    // ------------------------------------------------------------------------
    let soap_id: Uuid = sqlx::query_scalar!(
        r#"
        INSERT INTO products (
            sku, product_type, attribute_set_id, tax_class_id,
            status, visibility, weight_grams,
            unit_measure, unit_quantity,
            is_withdrawal_excluded, withdrawal_exclusion_reason,
            gpsr_manufacturer, gpsr_eu_responsible, gpsr_safety_warnings_i18n,
            attributes
        )
        VALUES (
            $1, 'simple', $2, $3,
            'active', 'catalog_search', 540,
            'ml', $4,
            TRUE, 'Bien scellé ne pouvant être renvoyé pour des raisons d''hygiène une fois descellé (art. L221-28 5° du Code de la consommation).',
            $5, $6, $7,
            '{"composition": "Tensioactifs végétaux doux sans parfum de synthèse", "season": "toute-saison"}'::jsonb
        )
        RETURNING id
        "#,
        DEMO_SOAP_SKU,
        baseline.default_attribute_set_id,
        std_tax_class_id,
        Decimal::from(500),
        gpsr_manufacturer,
        gpsr_eu_responsible,
        json!({ "fr": "Tenir hors de portée des enfants. En cas de contact avec les yeux, rincer abondamment." }),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_channels (product_id, channel_id, is_enabled) VALUES ($1, $2, TRUE)",
        soap_id,
        baseline.channel_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_translations (
            product_id, store_id, name, slug,
            short_description, description, meta_title, meta_description, attributes_i18n
        )
        VALUES (
            $1, $2,
            'Lessive Délicate Bio 500 ml',
            $3,
            'Flacon 500 ml (prix unitaire au litre affiché), formule biodégradable.',
            'Lessive concentrée pour coton biologique et fibres délicates. Démontre le prix à l''unité (€/l), la mention d''exclusion de rétractation art. L221-28 et le calcul Omnibus direct sur une promotion antérieure.',
            'Lessive Délicate Bio 500 ml | Boutique Démo Kopang',
            'Lessive bio 500 ml avec affichage prix au litre et conformité Omnibus.',
            '{"care_instructions": "30 ml par lavage en machine à 30 °C"}'::jsonb
        )
        "#,
        soap_id,
        baseline.store_id,
        DEMO_SOAP_SLUG,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO product_categories (product_id, category_id, position) VALUES ($1, $2, 0)",
        soap_id,
        cat_entretien_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    let soap_base = Decimal::new(1450, 2); // 14.50 EUR
    let soap_past_promo = Decimal::new(1200, 2); // 12.00 EUR (20 to 15 days ago)
    let soap_active_promo = Decimal::new(1100, 2); // 11.00 EUR (-8% vs 12.00 EUR Omnibus, NOT vs 14.50 EUR)
    sqlx::query!(
        r#"
        INSERT INTO product_prices (
            product_id, channel_id, customer_group_id, min_qty,
            currency_code, tax_included, price, valid_period
        )
        VALUES ($1, $2, NULL, 1, 'EUR', TRUE, $3, tstzrange(now() - interval '60 days', NULL, '[)'))
        "#,
        soap_id,
        baseline.channel_id,
        soap_base,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        r#"
        INSERT INTO product_promotions (
            product_id, channel_id, customer_group_id,
            currency_code, tax_included, promotional_price, valid_period
        )
        VALUES
            ($1, $2, NULL, 'EUR', TRUE, $3, tstzrange(now() - interval '20 days', now() - interval '15 days', '[)')),
            ($1, $2, NULL, 'EUR', TRUE, $4, tstzrange(now() - interval '1 day', now() + interval '7 days', '[)'))
        "#,
        soap_id,
        baseline.channel_id,
        soap_past_promo,
        soap_active_promo,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    // Deliberately omit `soap_past_promo` from `price_history` to demonstrate direct Omnibus
    // evaluation over `product_prices` + `product_promotions` even without worker ticks!
    sqlx::query!(
        r#"
        INSERT INTO price_history (product_id, channel_id, currency_code, tax_included, effective_price, recorded_at)
        VALUES
            ($1, $2, 'EUR', TRUE, $3, now() - interval '50 days'),
            ($1, $2, 'EUR', TRUE, $4, now() - interval '1 day')
        "#,
        soap_id,
        baseline.channel_id,
        soap_base,
        soap_active_promo,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO inventory_items (product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder) VALUES ($1, 'default', $2, 0, TRUE, FALSE)",
        soap_id,
        Decimal::from(30),
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    sqlx::query!(
        "INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status, is_system_managed) VALUES ($1, $2, 'product', $3, 200, TRUE)",
        baseline.store_id,
        DEMO_SOAP_SLUG,
        soap_id,
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;

    tx.commit().await.map_err(db_err)?;

    Ok(DemoInstallReport {
        baseline,
        demo_stage: "sprint3_catalog_omnibus_search",
        demo_product_id,
        demo_product_sku: DEMO_PRODUCT_SKU,
        demo_product_path: DEMO_PRODUCT_SLUG,
        attributes_created: 4,
        categories_created: 5,
        products_created: 4,
    })
}

fn db_err(err: sqlx::Error) -> GelyanError {
    GelyanError::Internal {
        message: format!("database error during demo install: {err}"),
    }
}
