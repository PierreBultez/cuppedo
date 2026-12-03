use cuppedo_core::{install_demo_data, seed_baseline};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn migrations_create_dedicated_core_table_and_exclude_future_sprint_tables(pool: PgPool) {
    // Verify dedicated migration table `_sqlx_migrations_core` exists and has Migration 1 recorded.
    let applied: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations_core WHERE success = TRUE")
            .fetch_one(&pool)
            .await
            .expect("should query _sqlx_migrations_core");
    assert_eq!(applied, 1);

    // Verify future sprint / P1 tables were NOT prematurely created in Sprint 0.
    let forbidden_tables = [
        "admin_users",
        "sessions",
        "config_values",
        "product_categories",
        "product_media",
        "webhook_events",
        "payment_refunds",
        "invoices",
        "invoice_items",
        "credit_memos",
        "credit_memo_items",
        "shipments",
        "withdrawal_requests",
    ];

    for table in forbidden_tables {
        let exists: bool = sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
            .bind(format!("public.{table}"))
            .fetch_one(&pool)
            .await
            .expect("to_regclass query failed");
        assert!(
            !exists,
            "table `{table}` must NOT exist in Sprint 0/1 migration"
        );
    }
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn seed_baseline_is_idempotent_and_distinguishes_eu_vat_territory(pool: PgPool) {
    let first = seed_baseline(&pool).await.expect("first seed must succeed");
    let second = seed_baseline(&pool)
        .await
        .expect("second seed must be idempotent");

    assert_eq!(first.legal_entity_id, second.legal_entity_id);
    assert_eq!(first.channel_id, second.channel_id);
    assert_eq!(first.store_id, second.store_id);
    assert_eq!(first.root_category_id, second.root_category_id);
    assert_eq!(
        first.default_attribute_set_id,
        second.default_attribute_set_id
    );

    // Verify FR is EU VAT territory while French DOM (GP, RE) are EU members excluded from EU VAT territory.
    let (fr_eu, fr_vat): (bool, bool) =
        sqlx::query_as("SELECT eu_member, is_eu_vat_territory FROM countries WHERE code = 'FR'")
            .fetch_one(&pool)
            .await
            .expect("FR country must exist");
    assert!(fr_eu && fr_vat);

    let (re_eu, re_vat): (bool, bool) =
        sqlx::query_as("SELECT eu_member, is_eu_vat_territory FROM countries WHERE code = 'RE'")
            .fetch_one(&pool)
            .await
            .expect("RE country must exist");
    assert!(re_eu && !re_vat);

    // Verify exact counts did not double on second seed run.
    let tax_rule_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM tax_rules")
        .fetch_one(&pool)
        .await
        .expect("tax_rules count");
    assert_eq!(tax_rule_count, 5);

    let group_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM customer_groups")
        .fetch_one(&pool)
        .await
        .expect("customer_groups count");
    assert_eq!(group_count, 4);
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn cuppedo_app_role_has_least_privilege_and_can_read_migrations_table(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed must succeed");

    // Create a minimal product and order as migrator first so we can test append-only revocations as cuppedo_app.
    let product_tax_class_id: Uuid =
        sqlx::query_scalar("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(&pool)
            .await
            .expect("tax class");

    let product_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO products (sku, attribute_set_id, tax_class_id, status)
        VALUES ('TEST-PRIV-001', $1, $2, 'active')
        RETURNING id
        "#,
    )
    .bind(seeded.default_attribute_set_id)
    .bind(product_tax_class_id)
    .fetch_one(&pool)
    .await
    .expect("insert product");

    let mut tx = pool.begin().await.expect("begin tx");
    sqlx::query("SET LOCAL ROLE cuppedo_app")
        .execute(&mut *tx)
        .await
        .expect("SET LOCAL ROLE cuppedo_app must succeed in dev/CI");

    // 1. cuppedo_app MUST be able to read `_sqlx_migrations_core` (granted in Migration 1 via GRANT SELECT ON ALL TABLES).
    let migration_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations_core")
        .fetch_one(&mut *tx)
        .await
        .expect("cuppedo_app must be allowed to SELECT from _sqlx_migrations_core");
    assert_eq!(migration_count, 1);

    // 2. cuppedo_app CAN insert into append-only price_history...
    let history_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO price_history (product_id, channel_id, currency_code, tax_included, effective_price)
        VALUES ($1, $2, 'EUR', TRUE, 49.90)
        RETURNING id
        "#,
    )
    .bind(product_id)
    .bind(seeded.channel_id)
    .fetch_one(&mut *tx)
    .await
    .expect("cuppedo_app can INSERT into price_history");

    // 3. ...but MUST NOT be able to UPDATE or DELETE from append-only price_history.
    sqlx::query("SAVEPOINT sp_update_price_history")
        .execute(&mut *tx)
        .await
        .expect("savepoint");
    let update_res = sqlx::query("UPDATE price_history SET effective_price = 10.00 WHERE id = $1")
        .bind(history_id)
        .execute(&mut *tx)
        .await;
    assert!(
        update_res.is_err(),
        "cuppedo_app must NOT be able to UPDATE price_history"
    );
    sqlx::query("ROLLBACK TO SAVEPOINT sp_update_price_history")
        .execute(&mut *tx)
        .await
        .expect("rollback savepoint");

    sqlx::query("SAVEPOINT sp_delete_price_history")
        .execute(&mut *tx)
        .await
        .expect("savepoint");
    let delete_res = sqlx::query("DELETE FROM price_history WHERE id = $1")
        .bind(history_id)
        .execute(&mut *tx)
        .await;
    assert!(
        delete_res.is_err(),
        "cuppedo_app must NOT be able to DELETE from price_history"
    );
    sqlx::query("ROLLBACK TO SAVEPOINT sp_delete_price_history")
        .execute(&mut *tx)
        .await
        .expect("rollback savepoint");

    // 4. cuppedo_app MUST NOT be able to TRUNCATE tables.
    sqlx::query("SAVEPOINT sp_truncate_carts")
        .execute(&mut *tx)
        .await
        .expect("savepoint");
    let truncate_res = sqlx::query("TRUNCATE TABLE carts").execute(&mut *tx).await;
    assert!(
        truncate_res.is_err(),
        "cuppedo_app must NOT be able to TRUNCATE carts"
    );
    sqlx::query("ROLLBACK TO SAVEPOINT sp_truncate_carts")
        .execute(&mut *tx)
        .await
        .expect("rollback savepoint");

    tx.commit().await.expect("commit");
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn cart_items_sha256_hash_handles_options_larger_than_4kb_and_deduplicates(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_tax_class_id: Uuid =
        sqlx::query_scalar("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(&pool)
            .await
            .expect("tax class");

    let product_id: Uuid = sqlx::query_scalar(
        "INSERT INTO products (sku, attribute_set_id, tax_class_id, status) VALUES ('LARGE-OPT-1', $1, $2, 'active') RETURNING id",
    )
    .bind(seeded.default_attribute_set_id)
    .bind(product_tax_class_id)
    .fetch_one(&pool)
    .await
    .expect("product");

    let cart_id: Uuid = sqlx::query_scalar(
        "INSERT INTO carts (channel_id, store_id, currency_code, expires_at) VALUES ($1, $2, 'EUR', now() + interval '1 day') RETURNING id",
    )
    .bind(seeded.channel_id)
    .bind(seeded.store_id)
    .fetch_one(&pool)
    .await
    .expect("cart");

    // Build a > 4 KB JSONB payload (far above PostgreSQL's 2.7 KB B-Tree tuple limit).
    let long_engraving = "A".repeat(4_500);
    let large_options = json!({
        "engraving_text": long_engraving,
        "gift_wrap": true,
    });

    let hash_bytes: Vec<u8> = sqlx::query_scalar(
        r#"
        INSERT INTO cart_items (cart_id, product_id, qty, custom_options, custom_options_hash)
        VALUES ($1, $2, 1, $3, ''::bytea)
        RETURNING custom_options_hash
        "#,
    )
    .bind(cart_id)
    .bind(product_id)
    .bind(&large_options)
    .fetch_one(&pool)
    .await
    .expect("inserting >4KB custom_options must succeed via SHA-256 trigger");
    assert_eq!(hash_bytes.len(), 32, "SHA-256 hash must be 32 bytes");

    // Duplicate insert with identical >4KB custom_options must hit the UNIQUE constraint.
    let dup = sqlx::query(
        r#"
        INSERT INTO cart_items (cart_id, product_id, qty, custom_options, custom_options_hash)
        VALUES ($1, $2, 1, $3, ''::bytea)
        "#,
    )
    .bind(cart_id)
    .bind(product_id)
    .bind(&large_options)
    .execute(&pool)
    .await;
    assert!(
        dup.is_err(),
        "duplicate (cart_id, product_id, custom_options_hash) must be rejected"
    );
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn orders_triggers_stamp_fiscal_year_retention_and_enforce_gdpr_guards(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");

    let (order_id, created_at, retention_until): (
        Uuid,
        time::OffsetDateTime,
        time::OffsetDateTime,
    ) = sqlx::query_as(
        r#"
            INSERT INTO orders (
                order_number, legal_entity_id, channel_id, store_id,
                customer_email, customer_first_name, customer_last_name,
                terms_accepted_at, terms_version, retention_until, contract_snapshot,
                currency_code, base_currency_code, billing_address_snapshot,
                subtotal_excl_tax, subtotal_incl_tax, tax_amount, grand_total
            )
            VALUES (
                'ORD-2026-000001', $1, $2, $3,
                'alice@example.invalid', 'Alice', 'Martin',
                now(), 'v1.0', now(), '{"cgv": "v1.0"}'::jsonb,
                'EUR', 'EUR', '{"city": "Paris"}'::jsonb,
                100.00, 120.00, 20.00, 120.00
            )
            RETURNING id, created_at, retention_until
            "#,
    )
    .bind(seeded.legal_entity_id)
    .bind(seeded.channel_id)
    .bind(seeded.store_id)
    .fetch_one(&pool)
    .await
    .expect("insert order must auto-compute statutory fiscal-year-end retention_until");

    // Retention must be at least 10 years after created_at (actually fiscal year-end + 10y).
    assert!(
        retention_until >= created_at + time::Duration::days(3650),
        "retention_until ({retention_until}) must be >= 10 years after created_at ({created_at})"
    );

    // 1. Physical DELETE on orders must be blocked.
    let del_res = sqlx::query("DELETE FROM orders WHERE id = $1")
        .bind(order_id)
        .execute(&pool)
        .await;
    assert!(
        del_res.is_err(),
        "physical DELETE on orders must be blocked"
    );

    // 2. Shortening retention_until must be blocked.
    let shorten_res = sqlx::query(
        "UPDATE orders SET retention_until = retention_until - interval '1 day' WHERE id = $1",
    )
    .bind(order_id)
    .execute(&pool)
    .await;
    assert!(
        shorten_res.is_err(),
        "shortening orders.retention_until must be blocked"
    );

    // 3. Premature anonymization before retention_until must be blocked (even if all PII fields are scrubbed).
    let premature_anon = sqlx::query(
        r#"
        UPDATE orders
        SET anonymized_at = now(),
            contract_snapshot = '{"anonymized": true}'::jsonb,
            customer_email = 'anonymized@invalid',
            customer_first_name = 'ANONYMIZED',
            customer_last_name = 'ANONYMIZED',
            billing_address_snapshot = '{"anonymized": true}'::jsonb
        WHERE id = $1
        "#,
    )
    .bind(order_id)
    .execute(&pool)
    .await;
    assert!(
        premature_anon.is_err(),
        "anonymizing an order before retention_until must be blocked"
    );

    // 4. Redacting order_status_history comments before order anonymization must be blocked.
    sqlx::query(
        r#"
        INSERT INTO order_status_history (order_id, order_status, payment_status, fulfillment_status, comment)
        VALUES ($1, 'pending', 'pending', 'unfulfilled', 'Customer phone: 0600000000')
        "#,
    )
    .bind(order_id)
    .execute(&pool)
    .await
    .expect("insert history row");

    let redact_early = sqlx::query("SELECT redact_order_history_comments($1)")
        .bind(order_id)
        .execute(&pool)
        .await;
    assert!(
        redact_early.is_err(),
        "redact_order_history_comments must fail before parent order is anonymized"
    );
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn demo_install_succeeds_on_empty_db_and_refuses_non_empty_db(pool: PgPool) {
    let report = install_demo_data(&pool)
        .await
        .expect("demo install must succeed on an empty database");
    assert_eq!(report.demo_stage, "sprint0_skeleton");

    // Insert a product so the database is no longer empty.
    let product_tax_class_id: Uuid =
        sqlx::query_scalar("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(&pool)
            .await
            .expect("tax class");

    sqlx::query(
        "INSERT INTO products (sku, attribute_set_id, tax_class_id, status) VALUES ('PROD-001', $1, $2, 'draft')",
    )
    .bind(report.baseline.default_attribute_set_id)
    .bind(product_tax_class_id)
    .execute(&pool)
    .await
    .expect("insert product");

    let second = install_demo_data(&pool).await;
    assert!(
        second.is_err(),
        "demo install MUST refuse a non-empty database"
    );
}
