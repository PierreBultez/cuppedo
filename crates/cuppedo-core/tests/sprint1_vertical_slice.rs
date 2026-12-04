//! Sprint 1 PostgreSQL 18+ integration & concurrency verification suite (`T1`–`T7`).
//!
//! Every business operation runs under the least-privilege runtime role **`cuppedo_app`**
//! via a dedicated pool configured with `SET ROLE cuppedo_app` on every connection.

use std::str::FromStr;
use std::sync::Arc;

use cuppedo_core::{
    ConfirmBankTransferInput, DEMO_PRODUCT_SLUG, ExpireOrderOutcome, OrderAxes, PlaceOrderInput,
    add_cart_item, cancel_order, confirm_bank_transfer, expire_unpaid_order,
    get_admin_order_detail, get_storefront_bootstrap, install_demo_data, place_order,
    place_order_at, resolve_storefront_path, seed_baseline,
};
use cuppedo_payment_bank_transfer::BankTransferProvider;
use cuppedo_types::{
    Address, CuppedoError, CurrencyCode, FulfillmentStatus, Money, OrderStatus, PaymentStatus,
};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use time::macros::datetime;
use tokio::sync::Barrier;
use uuid::Uuid;

async fn connect_as_cuppedo_app(migrator_pool: &PgPool) -> PgPool {
    let connect_options = (*migrator_pool.connect_options()).clone();
    PgPoolOptions::new()
        .max_connections(32)
        .after_connect(|conn, _meta| {
            Box::pin(async move {
                sqlx::query("SET ROLE cuppedo_app").execute(conn).await?;
                Ok(())
            })
        })
        .connect_with(connect_options)
        .await
        .expect("failed to build cuppedo_app pool")
}

fn sample_address() -> Address {
    Address {
        first_name: "Camille".to_owned(),
        last_name: "Laurent".to_owned(),
        company: Some("Atelier Laurent SAS".to_owned()),
        street_line1: "24 rue des Martyrs".to_owned(),
        street_line2: None,
        city: "Paris".to_owned(),
        region: Some("Île-de-France".to_owned()),
        postcode: "75009".to_owned(),
        country_code: "FR".to_owned(),
        phone: Some("+33142000000".to_owned()),
    }
}

fn make_checkout_input(cart_token: String, expected_amount: &str) -> PlaceOrderInput {
    PlaceOrderInput {
        cart_token,
        customer_email: "camille@example.invalid".to_owned(),
        customer_first_name: "Camille".to_owned(),
        customer_last_name: "Laurent".to_owned(),
        billing_address: sample_address(),
        shipping_address: Some(sample_address()),
        buyer_company_name: Some("Atelier Laurent SAS".to_owned()),
        buyer_siren: Some("123456789".to_owned()),
        buyer_vat_number: Some("FR12123456789".to_owned()),
        payment_provider_code: "bank_transfer".to_owned(),
        terms_accepted: true,
        terms_version: "v1.0-fr".to_owned(),
        expected_grand_total: Money::new(
            Decimal::from_str(expected_amount).unwrap(),
            CurrencyCode::EUR,
        ),
    }
}

async fn insert_test_product(
    pool: &PgPool,
    seeded: &cuppedo_core::SeedSummary,
    sku: &str,
    slug: &str,
    price_ttc: &str,
    stock_qty: i64,
) -> Uuid {
    let attribute_set_id = seeded.default_attribute_set_id;
    let channel_id = seeded.channel_id;
    let store_id = seeded.store_id;
    let tax_class_id: Uuid =
        sqlx::query_scalar("SELECT id FROM tax_classes WHERE code = 'product_standard'")
            .fetch_one(pool)
            .await
            .expect("product_standard tax class");

    let product_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO products (sku, product_type, attribute_set_id, tax_class_id, status, visibility)
        VALUES ($1, 'simple', $2, $3, 'active', 'catalog_search')
        RETURNING id
        "#,
    )
    .bind(sku)
    .bind(attribute_set_id)
    .bind(tax_class_id)
    .fetch_one(pool)
    .await
    .expect("insert product");

    sqlx::query(
        "INSERT INTO product_channels (product_id, channel_id, is_enabled) VALUES ($1, $2, TRUE)",
    )
    .bind(product_id)
    .bind(channel_id)
    .execute(pool)
    .await
    .expect("product_channels");

    sqlx::query(
        "INSERT INTO product_translations (product_id, store_id, name, slug) VALUES ($1, $2, $3, $4)",
    )
    .bind(product_id)
    .bind(store_id)
    .bind(format!("Product {sku}"))
    .bind(slug)
    .execute(pool)
    .await
    .expect("product_translations");

    let price = Decimal::from_str(price_ttc).unwrap();
    sqlx::query(
        r#"
        INSERT INTO product_prices (product_id, channel_id, min_qty, currency_code, tax_included, price, valid_period)
        VALUES ($1, $2, 1, 'EUR', TRUE, $3, tstzrange(now() - interval '1 hour', NULL, '[)'))
        "#,
    )
    .bind(product_id)
    .bind(channel_id)
    .bind(price)
    .execute(pool)
    .await
    .expect("product_prices");

    sqlx::query(
        r#"
        INSERT INTO inventory_items (product_id, source_code, quantity, reserved_qty, manage_stock, allow_backorder)
        VALUES ($1, 'default', $2, 0, TRUE, FALSE)
        "#,
    )
    .bind(product_id)
    .bind(Decimal::from(stock_qty))
    .execute(pool)
    .await
    .expect("inventory_items");

    sqlx::query(
        "INSERT INTO route_aliases (store_id, path, target_type, target_id, http_status) VALUES ($1, $2, 'product', $3, 200)",
    )
    .bind(store_id)
    .bind(slug)
    .bind(product_id)
    .execute(pool)
    .await
    .expect("route_aliases");

    product_id
}

#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn demo_install_and_bootstrap_resolve_vertical_slice_under_cuppedo_app(pool: PgPool) {
    let report = install_demo_data(&pool).await.expect("demo install");
    let app_pool = connect_as_cuppedo_app(&pool).await;

    let bootstrap = get_storefront_bootstrap(&app_pool, None)
        .await
        .expect("bootstrap");
    assert_eq!(bootstrap.featured_products.len(), 1);
    assert_eq!(bootstrap.featured_products[0].id, report.demo_product_id);
    assert_eq!(bootstrap.featured_products[0].price_display, "89.90");

    let resolved = resolve_storefront_path(&app_pool, DEMO_PRODUCT_SLUG, None)
        .await
        .expect("resolve demo product");
    match resolved {
        cuppedo_core::ResolvedStorefrontRoute::Product { product, .. } => {
            assert_eq!(product.id, report.demo_product_id);
            assert_eq!(product.price_display, "89.90");
            assert!(product.in_stock);
        }
        other => panic!("expected Product route, got {other:?}"),
    }
}

/// T1: Last-Unit Stock Contention (20 parallel PlaceOrder tasks on quantity = 1 -> 1 win, 19 out_of_stock).
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t1_last_unit_stock_contention_zero_overselling(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id =
        insert_test_product(&pool, &seeded, "LAST-UNIT-1", "last-unit-1", "49.90", 1).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = Arc::new(BankTransferProvider::default());

    let n = 20;
    let mut tokens = Vec::with_capacity(n);
    for _ in 0..n {
        let cart = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
            .await
            .expect("add to cart");
        tokens.push(cart.cart_token);
    }

    let barrier = Arc::new(Barrier::new(n));
    let mut handles = Vec::with_capacity(n);
    for token in tokens {
        let p = app_pool.clone();
        let prov = Arc::clone(&provider);
        let b = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            b.wait().await;
            let input = make_checkout_input(token, "49.90");
            place_order(&p, &input, prov.as_ref()).await
        }));
    }

    let mut wins = 0;
    let mut out_of_stock = 0;
    for h in handles {
        match h.await.expect("join") {
            Ok(_) => wins += 1,
            Err(CuppedoError::ConflictDetail { code, .. }) if code == "out_of_stock" => {
                out_of_stock += 1;
            }
            Err(other) => panic!("unexpected error during T1 contention: {other:?}"),
        }
    }

    assert_eq!(wins, 1, "exactly 1 order must win the last unit");
    assert_eq!(out_of_stock, n - 1, "all 19 losers must get out_of_stock");

    let (qty, reserved): (Decimal, Decimal) = sqlx::query_as(
        "SELECT quantity, reserved_qty FROM inventory_items WHERE product_id = $1 AND source_code = 'default'",
    )
    .bind(product_id)
    .fetch_one(&app_pool)
    .await
    .expect("fetch stock");
    assert_eq!(qty, Decimal::ONE);
    assert_eq!(reserved, Decimal::ONE);

    let ledger_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM inventory_reservations WHERE product_id = $1 AND reason = 'order_placed'",
    )
    .bind(product_id)
    .fetch_one(&app_pool)
    .await
    .expect("ledger count");
    assert_eq!(ledger_count, 1);
}

/// T2: Crossed Multi-Product Orders (25 [A, B] + 25 [B, A] concurrent -> 0 deadlocks, 50 orders).
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t2_crossed_multi_product_orders_zero_deadlocks(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let prod_a = insert_test_product(&pool, &seeded, "CROSS-A", "cross-a", "20.00", 100).await;
    let prod_b = insert_test_product(&pool, &seeded, "CROSS-B", "cross-b", "30.00", 100).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = Arc::new(BankTransferProvider::default());

    let n = 50;
    let mut tokens = Vec::with_capacity(n);
    for i in 0..n {
        let (first, second) = if i % 2 == 0 {
            (prod_a, prod_b)
        } else {
            (prod_b, prod_a)
        };
        let c1 = add_cart_item(&app_pool, None, None, first, Decimal::ONE, json!({}))
            .await
            .expect("add first");
        let c2 = add_cart_item(
            &app_pool,
            Some(&c1.cart_token),
            None,
            second,
            Decimal::ONE,
            json!({}),
        )
        .await
        .expect("add second");
        tokens.push(c2.cart_token);
    }

    let barrier = Arc::new(Barrier::new(n));
    let mut handles = Vec::with_capacity(n);
    for token in tokens {
        let p = app_pool.clone();
        let prov = Arc::clone(&provider);
        let b = Arc::clone(&barrier);
        handles.push(tokio::spawn(async move {
            b.wait().await;
            let input = make_checkout_input(token, "50.00");
            place_order(&p, &input, prov.as_ref()).await
        }));
    }

    for h in handles {
        h.await
            .expect("join")
            .expect("every crossed multi-product order must succeed with 0 deadlocks");
    }

    for pid in [prod_a, prod_b] {
        let reserved: Decimal = sqlx::query_scalar(
            "SELECT reserved_qty FROM inventory_items WHERE product_id = $1 AND source_code = 'default'",
        )
        .bind(pid)
        .fetch_one(&app_pool)
        .await
        .expect("reserved");
        assert_eq!(reserved, Decimal::from(50));
    }
}

/// T3: Double-click cart add (> 4 KB custom_options) & double-click checkout.
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t3_double_click_cart_add_over_4kb_and_double_click_checkout(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id =
        insert_test_product(&pool, &seeded, "DBL-CLICK-1", "dbl-click-1", "25.00", 10).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = Arc::new(BankTransferProvider::default());

    let initial = cuppedo_core::create_guest_cart(&app_pool, None)
        .await
        .expect("create cart");
    let large_opts = json!({
        "monogram": "X".repeat(5_000),
        "gift_box": true
    });

    // (a) Concurrent double-click add_cart_item with identical 5 KB custom_options
    let b_add = Arc::new(Barrier::new(2));
    let mut add_handles = Vec::new();
    for _ in 0..2 {
        let p = app_pool.clone();
        let tok = initial.cart_token.clone();
        let opts = large_opts.clone();
        let b = Arc::clone(&b_add);
        add_handles.push(tokio::spawn(async move {
            b.wait().await;
            add_cart_item(&p, Some(&tok), None, product_id, Decimal::ONE, opts).await
        }));
    }
    for h in add_handles {
        h.await.expect("join").expect("add_cart_item must succeed");
    }

    let (item_count, total_qty): (i64, Decimal) =
        sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(qty), 0) FROM cart_items WHERE cart_id = $1")
            .bind(initial.cart.id)
            .fetch_one(&app_pool)
            .await
            .expect("cart_items count");
    assert_eq!(item_count, 1, "must deduplicate into 1 cart_items row");
    assert_eq!(total_qty, Decimal::from(2));

    // (b) Concurrent double-click checkout on the exact same cart_token
    let b_order = Arc::new(Barrier::new(2));
    let mut order_handles = Vec::new();
    for _ in 0..2 {
        let p = app_pool.clone();
        let prov = Arc::clone(&provider);
        let tok = initial.cart_token.clone();
        let b = Arc::clone(&b_order);
        order_handles.push(tokio::spawn(async move {
            b.wait().await;
            let input = make_checkout_input(tok, "50.00");
            place_order(&p, &input, prov.as_ref()).await
        }));
    }

    let mut wins = 0;
    let mut already_converted = 0;
    for h in order_handles {
        match h.await.expect("join") {
            Ok(_) => wins += 1,
            Err(CuppedoError::Conflict { code, .. }) if code == "cart_already_converted" => {
                already_converted += 1;
            }
            Err(other) => panic!("unexpected checkout error: {other:?}"),
        }
    }
    assert_eq!(wins, 1);
    assert_eq!(already_converted, 1);

    let reserved: Decimal = sqlx::query_scalar(
        "SELECT reserved_qty FROM inventory_items WHERE product_id = $1 AND source_code = 'default'",
    )
    .bind(product_id)
    .fetch_one(&app_pool)
    .await
    .expect("reserved");
    assert_eq!(reserved, Decimal::from(2));
}

/// T4: Price Drift Rejection (`409 urn:cuppedo:error:price_changed`, 0 stock locked, 0 sequence consumed).
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t4_price_drift_rejected_without_touching_stock_or_sequences(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id = insert_test_product(
        &pool,
        &seeded,
        "PRICE-DRIFT-1",
        "price-drift-1",
        "19.99",
        10,
    )
    .await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = BankTransferProvider::default();

    let cart = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
        .await
        .expect("add to cart");
    assert_eq!(cart.cart.grand_total_display, "19.99");

    // Admin updates catalog price to 24.99 EUR before shopper submits checkout.
    sqlx::query(
        "UPDATE product_prices SET price = 24.99, updated_at = now() WHERE product_id = $1",
    )
    .bind(product_id)
    .execute(&pool)
    .await
    .expect("update price");

    let input = make_checkout_input(cart.cart_token, "19.99");
    let err = place_order(&app_pool, &input, &provider)
        .await
        .expect_err("price drift must return 409 price_changed");

    match err {
        CuppedoError::ConflictDetail {
            code, extensions, ..
        } => {
            assert_eq!(code, "price_changed");
            assert_eq!(
                extensions.get("expected_grand_total"),
                Some(&json!("19.99"))
            );
            assert_eq!(
                extensions.get("recalculated_grand_total"),
                Some(&json!("24.99"))
            );
        }
        other => panic!("expected ConflictDetail(price_changed), got {other:?}"),
    }

    let order_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM orders")
        .fetch_one(&app_pool)
        .await
        .expect("order count");
    assert_eq!(order_count, 0);

    let reserved: Decimal = sqlx::query_scalar(
        "SELECT reserved_qty FROM inventory_items WHERE product_id = $1 AND source_code = 'default'",
    )
    .bind(product_id)
    .fetch_one(&app_pool)
    .await
    .expect("reserved");
    assert_eq!(reserved, Decimal::ZERO);

    let seq_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sequences")
        .fetch_one(&app_pool)
        .await
        .expect("seq count");
    assert_eq!(seq_count, 0, "0 sequence values must be consumed");
}

/// T5: Jan 1st Timezone Rollover (`Europe/Paris`, `jiff`): ORD-2026-000001 -> ORD-2027-000001.
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t5_jan_first_paris_rollover_creates_new_annual_sequence(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id = insert_test_product(&pool, &seeded, "JAN1-SKU", "jan1-sku", "39.90", 10).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = BankTransferProvider::default();

    let cart1 = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
        .await
        .expect("cart 1");
    let order1 = place_order_at(
        &app_pool,
        &make_checkout_input(cart1.cart_token, "39.90"),
        &provider,
        datetime!(2026-12-31 22:59:59 UTC), // 23:59:59+01:00 Europe/Paris -> 2026
    )
    .await
    .expect("order 1");
    assert_eq!(order1.order_number, "ORD-2026-000001");

    let cart2 = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
        .await
        .expect("cart 2");
    let order2 = place_order_at(
        &app_pool,
        &make_checkout_input(cart2.cart_token, "39.90"),
        &provider,
        datetime!(2026-12-31 23:00:01 UTC), // 00:00:01+01:00 Europe/Paris -> 2027
    )
    .await
    .expect("order 2");
    assert_eq!(order2.order_number, "ORD-2027-000001");

    // Verify fiscal-year-end retention helper for the exact two rollover timestamps.
    let ret_2026: time::OffsetDateTime =
        sqlx::query_scalar("SELECT compute_statutory_retention_until($1, $2)")
            .bind(seeded.legal_entity_id)
            .bind(datetime!(2026-12-31 22:59:59 UTC))
            .fetch_one(&app_pool)
            .await
            .expect("ret 2026");
    let ret_2027: time::OffsetDateTime =
        sqlx::query_scalar("SELECT compute_statutory_retention_until($1, $2)")
            .bind(seeded.legal_entity_id)
            .bind(datetime!(2026-12-31 23:00:01 UTC))
            .fetch_one(&app_pool)
            .await
            .expect("ret 2027");
    assert_eq!(ret_2026, datetime!(2036-12-31 23:00:00 UTC));
    assert_eq!(ret_2027, datetime!(2037-12-31 23:00:00 UTC));
}

/// T6: Concurrent Cancel + Expiration Worker releases `reserved_qty` EXACTLY ONCE.
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t6_concurrent_cancel_and_expiry_releases_stock_exactly_once(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id =
        insert_test_product(&pool, &seeded, "CANCEL-EXP-1", "cancel-exp-1", "10.00", 10).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = BankTransferProvider::default();

    let cart = add_cart_item(
        &app_pool,
        None,
        None,
        product_id,
        Decimal::from(3),
        json!({}),
    )
    .await
    .expect("add 3 units");
    let placed = place_order(
        &app_pool,
        &make_checkout_input(cart.cart_token, "30.00"),
        &provider,
    )
    .await
    .expect("place order");

    // Simulate elapsed expiry timestamp so both cancel_order and expire_unpaid_order are eligible.
    sqlx::query("UPDATE orders SET expires_at = now() - interval '1 minute' WHERE id = $1")
        .bind(placed.order_id)
        .execute(&app_pool)
        .await
        .expect("backdate expires_at");

    let barrier = Arc::new(Barrier::new(2));
    let p_cancel = app_pool.clone();
    let p_expire = app_pool.clone();
    let b1 = Arc::clone(&barrier);
    let b2 = Arc::clone(&barrier);
    let oid = placed.order_id;

    let h_cancel = tokio::spawn(async move {
        b1.wait().await;
        cancel_order(&p_cancel, oid, Some("Admin cancel race"), None).await
    });
    let h_expire = tokio::spawn(async move {
        b2.wait().await;
        expire_unpaid_order(&p_expire, oid).await
    });

    let res_cancel = h_cancel.await.expect("join cancel");
    let res_expire = h_expire.await.expect("join expire");

    let cancel_won = res_cancel.is_ok();
    let expire_won = matches!(res_expire, Ok(ExpireOrderOutcome::Expired));
    assert_ne!(
        cancel_won, expire_won,
        "exactly ONE of cancel_order or expire_unpaid_order must win (cancel={cancel_won}, expire={expire_won})"
    );

    if !cancel_won {
        assert!(matches!(
            res_cancel,
            Err(CuppedoError::Conflict { ref code, .. }) if code == "order_not_cancelable"
        ));
    }

    let detail = get_admin_order_detail(&app_pool, oid)
        .await
        .expect("detail");
    assert_eq!(detail.order_status, OrderStatus::Canceled);

    let reserved: Decimal = sqlx::query_scalar(
        "SELECT reserved_qty FROM inventory_items WHERE product_id = $1 AND source_code = 'default'",
    )
    .bind(product_id)
    .fetch_one(&app_pool)
    .await
    .expect("reserved");
    assert_eq!(
        reserved,
        Decimal::ZERO,
        "reserved_qty must return cleanly to 0 (released exactly once)"
    );

    let neg_rows: Vec<Decimal> = sqlx::query_scalar(
        "SELECT qty_delta FROM inventory_reservations WHERE order_id = $1 AND qty_delta < 0",
    )
    .bind(oid)
    .fetch_all(&app_pool)
    .await
    .expect("neg reservations");
    assert_eq!(neg_rows, vec![Decimal::from(-3)]);
}

/// T7: Bank Transfer confirmation (rejects mismatched amount & rejects late wire on canceled order with 409).
#[sqlx::test(migrator = "cuppedo_core::MIGRATOR")]
async fn t7_bank_transfer_confirmation_and_canceled_order_rejection(pool: PgPool) {
    let seeded = seed_baseline(&pool).await.expect("seed");
    let product_id =
        insert_test_product(&pool, &seeded, "WIRE-SKU-1", "wire-sku-1", "89.90", 10).await;

    let app_pool = connect_as_cuppedo_app(&pool).await;
    let provider = BankTransferProvider::default();

    // (a) Happy path + mismatch guard
    let cart1 = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
        .await
        .expect("cart 1");
    let order1 = place_order(
        &app_pool,
        &make_checkout_input(cart1.cart_token, "89.90"),
        &provider,
    )
    .await
    .expect("place order 1");

    assert_eq!(order1.order_status, OrderStatus::Pending);
    assert_eq!(order1.payment_status, PaymentStatus::Pending);
    assert_eq!(order1.fulfillment_status, FulfillmentStatus::Unfulfilled);
    assert!(order1.expires_at.is_some());
    assert!(order1.bank_transfer_instructions.is_some());

    // Unpaid pending order must NOT be shippable.
    let axes = OrderAxes {
        order_status: order1.order_status,
        payment_status: order1.payment_status,
        fulfillment_status: order1.fulfillment_status,
    };
    assert!(!axes.can_create_shipment());

    // Mismatched wire amount -> 422 amount_mismatch
    let bad_confirm = confirm_bank_transfer(
        &app_pool,
        order1.order_id,
        &ConfirmBankTransferInput {
            received_amount: Money::new(Decimal::from_str("80.00").unwrap(), CurrencyCode::EUR),
            bank_reference: Some("VIR-PARTIAL".to_owned()),
            received_at: None,
            comment: None,
            admin_id: None,
        },
    )
    .await
    .expect_err("mismatched wire amount must be rejected");
    assert!(matches!(
        bad_confirm,
        CuppedoError::Validation { ref code, .. } if code == "amount_mismatch"
    ));

    // Exact wire amount -> confirmed / paid / unfulfilled, expires_at cleared
    let confirmed = confirm_bank_transfer(
        &app_pool,
        order1.order_id,
        &ConfirmBankTransferInput {
            received_amount: Money::new(Decimal::from_str("89.90").unwrap(), CurrencyCode::EUR),
            bank_reference: Some("SEPA-2026-00042".to_owned()),
            received_at: None,
            comment: Some("Wire matched on bank statement".to_owned()),
            admin_id: None,
        },
    )
    .await
    .expect("exact wire confirmation must succeed");

    assert_eq!(confirmed.order_status, OrderStatus::Confirmed);
    assert_eq!(confirmed.payment_status, PaymentStatus::Paid);
    assert_eq!(confirmed.fulfillment_status, FulfillmentStatus::Unfulfilled);
    assert!(confirmed.expires_at.is_none());
    assert_eq!(confirmed.total_paid.display(), "89.90");
    assert_eq!(confirmed.history.len(), 2);

    // (b) Late wire on an already-canceled order -> strictly 409 order_already_canceled
    let cart2 = add_cart_item(&app_pool, None, None, product_id, Decimal::ONE, json!({}))
        .await
        .expect("cart 2");
    let order2 = place_order(
        &app_pool,
        &make_checkout_input(cart2.cart_token, "89.90"),
        &provider,
    )
    .await
    .expect("place order 2");

    cancel_order(&app_pool, order2.order_id, Some("Expired"), None)
        .await
        .expect("cancel order 2");

    let late_err = confirm_bank_transfer(
        &app_pool,
        order2.order_id,
        &ConfirmBankTransferInput {
            received_amount: Money::new(Decimal::from_str("89.90").unwrap(), CurrencyCode::EUR),
            bank_reference: Some("SEPA-DAY8-LATE".to_owned()),
            received_at: None,
            comment: None,
            admin_id: None,
        },
    )
    .await
    .expect_err("confirming a canceled order must fail with 409 order_already_canceled");

    assert!(matches!(
        late_err,
        CuppedoError::Conflict { ref code, .. } if code == "order_already_canceled"
    ));

    let still_canceled = get_admin_order_detail(&app_pool, order2.order_id)
        .await
        .expect("detail 2");
    assert_eq!(still_canceled.order_status, OrderStatus::Canceled);
    assert_eq!(still_canceled.payment_status, PaymentStatus::Pending);
}
