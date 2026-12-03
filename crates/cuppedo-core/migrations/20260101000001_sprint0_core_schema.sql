-- ============================================================================
-- Cuppedo Core — Migration 1 (Sprint 0 / Sprint 1 Scope ONLY)
-- Strictly aligned with docs/04-data-model.md §8 (32 Sprint 0/1 tables).
--
-- Excluded by design (added in later sprints after their specs):
--   - Sprint 2: admin_users, sessions, config_values, FK order_status_history.created_by_admin_id
--   - Sprint 3: product_categories, product_media
--   - Sprint 4: webhook_events, payment_refunds
--   - P1: product_variant_axes, customer_addresses, shipments*, invoices*, credit_memos*,
--         withdrawal_requests, sales_rules*, cms_pages*, admin_audit_logs
-- ============================================================================

CREATE EXTENSION IF NOT EXISTS ltree;
CREATE EXTENSION IF NOT EXISTS pg_trgm;    -- Fast Admin substring matching (SKU, order numbers, emails)
CREATE EXTENSION IF NOT EXISTS btree_gist; -- Required for PostgreSQL 18 WITHOUT OVERLAPS on scalar + range

-- Per-database role privileges INSIDE Migration 1 (applies to production AND #[sqlx::test] DBs)
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cuppedo_app') THEN
        GRANT USAGE ON SCHEMA public TO cuppedo_app;
        -- Covers pre-existing tables created by sqlx BEFORE Migration 1 runs (e.g., _sqlx_migrations_core)
        GRANT SELECT ON ALL TABLES IN SCHEMA public TO cuppedo_app;
        ALTER DEFAULT PRIVILEGES IN SCHEMA public
            GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO cuppedo_app;
        ALTER DEFAULT PRIVILEGES IN SCHEMA public
            GRANT USAGE, SELECT ON SEQUENCES TO cuppedo_app;
    END IF;
END $$;

-- ============================================================================
-- Domain A — Reference Data, Legal Entities, Multi-Scope & Sequences
-- ============================================================================

-- ISO 3166-1 Countries (distinguishes EU political membership from EU VAT Directive territory — excludes French DOM)
CREATE TABLE countries (
    code                CHAR(2) PRIMARY KEY,
    name_i18n           JSONB NOT NULL DEFAULT '{}'::jsonb,
    eu_member           BOOLEAN NOT NULL DEFAULT FALSE,
    is_eu_vat_territory BOOLEAN NOT NULL DEFAULT FALSE,
    is_active           BOOLEAN NOT NULL DEFAULT TRUE
);

-- ISO 4217 Currencies (with minor_units for rounding & Meilisearch price_minor)
CREATE TABLE currencies (
    code        CHAR(3) PRIMARY KEY,
    name        TEXT NOT NULL,
    symbol      TEXT NOT NULL,
    minor_units SMALLINT NOT NULL DEFAULT 2 CHECK (minor_units BETWEEN 0 AND 4),
    is_active   BOOLEAN NOT NULL DEFAULT TRUE
);

-- Legal Entities (French/EU accounting, fiscal year-end for Art. L123-22 retention, Art. 293 B VAT exemption)
CREATE TABLE legal_entities (
    id                    UUID PRIMARY KEY DEFAULT uuidv7(),
    code                  TEXT NOT NULL UNIQUE,
    legal_name            TEXT NOT NULL,
    siren                 TEXT NULL,
    siret                 TEXT NULL,
    vat_number            TEXT NULL,
    timezone              TEXT NOT NULL DEFAULT 'Europe/Paris',
    fiscal_year_end_month SMALLINT NOT NULL DEFAULT 12 CHECK (fiscal_year_end_month BETWEEN 1 AND 12),
    fiscal_year_end_day   SMALLINT NOT NULL DEFAULT 31 CHECK (fiscal_year_end_day BETWEEN 1 AND 31),
    is_vat_exempt         BOOLEAN NOT NULL DEFAULT FALSE,
    vat_exemption_mention TEXT NULL,
    legal_address         JSONB NOT NULL DEFAULT '{}'::jsonb,
    contact_email         TEXT NOT NULL,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        (fiscal_year_end_month = 2 AND fiscal_year_end_day <= 29)
        OR (fiscal_year_end_month IN (4, 6, 9, 11) AND fiscal_year_end_day <= 30)
        OR (fiscal_year_end_month IN (1, 3, 5, 7, 8, 10, 12) AND fiscal_year_end_day <= 31)
    ),
    CHECK (NOT is_vat_exempt OR NULLIF(BTRIM(vat_exemption_mention), '') IS NOT NULL)
);

-- Validate IANA timezone on write so an invalid timezone can never break order creation later
CREATE OR REPLACE FUNCTION validate_legal_entity_timezone() RETURNS TRIGGER AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = NEW.timezone) THEN
        RAISE EXCEPTION 'Invalid IANA timezone on legal_entities: %', NEW.timezone;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_legal_entities_validate_timezone
    BEFORE INSERT OR UPDATE OF timezone ON legal_entities
    FOR EACH ROW EXECUTE FUNCTION validate_legal_entity_timezone();

-- Deterministic, session-timezone-independent SQL helper for statutory 10-year retention (Art. L123-22):
-- Computes 10 years from the closing of the legal entity's fiscal year containing p_doc_timestamp
-- (always >= UTC timestamp + 10 years, safe across leap years and pg_restore in any server timezone).
CREATE OR REPLACE FUNCTION compute_statutory_retention_until(
    p_legal_entity_id UUID,
    p_doc_timestamp   TIMESTAMPTZ
) RETURNS TIMESTAMPTZ AS $$
DECLARE
    v_tz            TEXT;
    v_fy_month      SMALLINT;
    v_fy_day        SMALLINT;
    v_local_date    DATE;
    v_yr            INT;
    v_last_day      INT;
    v_candidate_end DATE;
    v_fy_end_year   INT;
    v_target_year   INT;
    v_target_day    INT;
    v_fy_plus_10y   TIMESTAMPTZ;
    v_utc_plus_10y  TIMESTAMPTZ;
BEGIN
    SELECT timezone, fiscal_year_end_month, fiscal_year_end_day
      INTO v_tz, v_fy_month, v_fy_day
      FROM legal_entities
     WHERE id = p_legal_entity_id;

    IF v_tz IS NULL THEN
        RAISE EXCEPTION 'Legal entity % not found', p_legal_entity_id;
    END IF;

    v_local_date := (p_doc_timestamp AT TIME ZONE v_tz)::date;
    v_yr := EXTRACT(YEAR FROM v_local_date)::int;

    v_last_day := EXTRACT(DAY FROM (make_date(v_yr, v_fy_month, 1) + interval '1 month' - interval '1 day'))::int;
    v_candidate_end := make_date(v_yr, v_fy_month, LEAST(v_fy_day, v_last_day));

    IF v_local_date > v_candidate_end THEN
        v_fy_end_year := v_yr + 1;
    ELSE
        v_fy_end_year := v_yr;
    END IF;

    v_target_year := v_fy_end_year + 10;
    v_last_day := EXTRACT(DAY FROM (make_date(v_target_year, v_fy_month, 1) + interval '1 month' - interval '1 day'))::int;
    v_target_day := LEAST(v_fy_day, v_last_day);

    v_fy_plus_10y := ((make_date(v_target_year, v_fy_month, v_target_day) + 1)::timestamp AT TIME ZONE v_tz);
    v_utc_plus_10y := (p_doc_timestamp AT TIME ZONE 'UTC' + interval '10 years') AT TIME ZONE 'UTC';

    RETURN GREATEST(v_fy_plus_10y, v_utc_plus_10y);
END;
$$ LANGUAGE plpgsql STABLE;

-- Commercial Channels
CREATE TABLE channels (
    id                   UUID PRIMARY KEY DEFAULT uuidv7(),
    legal_entity_id      UUID NOT NULL REFERENCES legal_entities(id) ON DELETE RESTRICT,
    code                 TEXT NOT NULL UNIQUE,
    name                 TEXT NOT NULL,
    base_currency        CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    default_country      CHAR(2) NOT NULL REFERENCES countries(code) ON DELETE RESTRICT,
    default_tax_included BOOLEAN NOT NULL DEFAULT TRUE,
    is_active            BOOLEAN NOT NULL DEFAULT TRUE,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_channels_legal_entity ON channels (legal_entity_id);
CREATE INDEX idx_channels_base_currency ON channels (base_currency);
CREATE INDEX idx_channels_default_country ON channels (default_country);

-- Public Stores (root_category_id FK added after categories table)
CREATE TABLE stores (
    id               UUID PRIMARY KEY DEFAULT uuidv7(),
    channel_id       UUID NOT NULL REFERENCES channels(id) ON DELETE RESTRICT,
    root_category_id UUID NULL,
    code             TEXT NOT NULL UNIQUE,
    name             TEXT NOT NULL,
    locale           TEXT NOT NULL DEFAULT 'fr-FR',
    base_url         TEXT NOT NULL,
    is_default       BOOLEAN NOT NULL DEFAULT FALSE,
    is_active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_stores_channel ON stores (channel_id);
CREATE UNIQUE INDEX idx_stores_default_per_channel
    ON stores (channel_id)
    WHERE is_default = TRUE;

-- Accounting & Operational Sequences (per legal entity & fiscal year)
CREATE TABLE sequences (
    id              UUID PRIMARY KEY DEFAULT uuidv7(),
    legal_entity_id UUID NOT NULL REFERENCES legal_entities(id) ON DELETE RESTRICT,
    entity_type     TEXT NOT NULL CHECK (entity_type IN ('order', 'invoice', 'shipment', 'credit_memo')),
    fiscal_year     SMALLINT NOT NULL,
    prefix          TEXT NOT NULL DEFAULT '',
    suffix          TEXT NOT NULL DEFAULT '',
    pad_length      INT NOT NULL DEFAULT 6 CHECK (pad_length BETWEEN 1 AND 16),
    current_value   BIGINT NOT NULL DEFAULT 0 CHECK (current_value >= 0),
    UNIQUE (legal_entity_id, entity_type, fiscal_year)
);

-- ============================================================================
-- Domain B — Categories, Attributes, Taxes, Hybrid Catalog, Promotions & Routing
-- ============================================================================

-- Categories (full-UUID ltree labels + trigger-synchronized sibling slug uniqueness)
CREATE TABLE categories (
    id              UUID PRIMARY KEY DEFAULT uuidv7(),
    parent_id       UUID NULL REFERENCES categories(id) ON DELETE RESTRICT,
    path            LTREE NOT NULL,
    position        INT NOT NULL DEFAULT 0,
    is_active       BOOLEAN NOT NULL DEFAULT TRUE,
    include_in_menu BOOLEAN NOT NULL DEFAULT TRUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_categories_parent ON categories (parent_id);
CREATE INDEX idx_categories_path_gist ON categories USING GIST (path);

ALTER TABLE stores
    ADD CONSTRAINT fk_stores_root_category
    FOREIGN KEY (root_category_id) REFERENCES categories(id) ON DELETE RESTRICT;
CREATE INDEX idx_stores_root_category ON stores (root_category_id);

CREATE TABLE category_translations (
    category_id        UUID NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    store_id           UUID NOT NULL REFERENCES stores(id) ON DELETE CASCADE,
    parent_category_id UUID NULL REFERENCES categories(id) ON DELETE RESTRICT,
    name               TEXT NOT NULL,
    slug               TEXT NOT NULL,
    description        TEXT NULL,
    meta_title         TEXT NULL,
    meta_description   TEXT NULL,
    PRIMARY KEY (category_id, store_id)
);

CREATE INDEX idx_category_translations_store ON category_translations (store_id);
CREATE INDEX idx_category_translations_parent ON category_translations (parent_category_id);
CREATE UNIQUE INDEX idx_category_translations_sibling_slug
    ON category_translations (
        store_id,
        COALESCE(parent_category_id, '00000000-0000-0000-0000-000000000000'::uuid),
        slug
    );

CREATE OR REPLACE FUNCTION sync_category_translation_parent() RETURNS TRIGGER AS $$
BEGIN
    SELECT parent_id INTO NEW.parent_category_id
    FROM categories
    WHERE id = NEW.category_id;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_category_translations_sync_parent
    BEFORE INSERT OR UPDATE ON category_translations
    FOR EACH ROW EXECUTE FUNCTION sync_category_translation_parent();

-- Serialize concurrent category tree writes so two simultaneous moves can NEVER form a cycle.
CREATE OR REPLACE FUNCTION lock_category_tree() RETURNS TRIGGER AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(hashtext('categories_tree'));
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER a_lock_tree
    BEFORE INSERT OR UPDATE OF parent_id ON categories
    FOR EACH STATEMENT EXECUTE FUNCTION lock_category_tree();

CREATE OR REPLACE FUNCTION compute_category_path_and_check_cycle() RETURNS TRIGGER AS $$
DECLARE
    self_label      LTREE;
    new_parent_path LTREE;
BEGIN
    self_label := text2ltree('c_' || replace(NEW.id::text, '-', ''));

    IF NEW.parent_id IS NULL THEN
        NEW.path := self_label;
    ELSE
        IF NEW.parent_id = NEW.id THEN
            RAISE EXCEPTION 'Category % cannot be its own parent', NEW.id;
        END IF;

        SELECT path INTO new_parent_path FROM categories WHERE id = NEW.parent_id;
        IF new_parent_path IS NULL THEN
            RAISE EXCEPTION 'Parent category % does not exist', NEW.parent_id;
        END IF;

        IF TG_OP = 'UPDATE' AND new_parent_path <@ OLD.path THEN
            RAISE EXCEPTION 'Cannot move category % under its own descendant % (cycle detected)', NEW.id, NEW.parent_id;
        END IF;

        NEW.path := new_parent_path || self_label;
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_categories_compute_path
    BEFORE INSERT OR UPDATE OF parent_id ON categories
    FOR EACH ROW EXECUTE FUNCTION compute_category_path_and_check_cycle();

CREATE OR REPLACE FUNCTION propagate_category_parent_change() RETURNS TRIGGER AS $$
BEGIN
    IF NEW.path IS DISTINCT FROM OLD.path THEN
        UPDATE categories
        SET path = NEW.path || subpath(path, nlevel(OLD.path)),
            updated_at = now()
        WHERE path <@ OLD.path
          AND id <> NEW.id;
    END IF;

    IF NEW.parent_id IS DISTINCT FROM OLD.parent_id THEN
        UPDATE category_translations
        SET parent_category_id = NEW.parent_id
        WHERE category_id = NEW.id;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_categories_propagate_parent
    AFTER UPDATE OF parent_id ON categories
    FOR EACH ROW EXECUTE FUNCTION propagate_category_parent_change();

-- Typed Attribute Registry & Normalized Options
CREATE TABLE attribute_definitions (
    id              UUID PRIMARY KEY DEFAULT uuidv7(),
    code            TEXT NOT NULL UNIQUE,
    label_i18n      JSONB NOT NULL DEFAULT '{}'::jsonb,
    data_type       TEXT NOT NULL CHECK (data_type IN ('text', 'integer', 'decimal', 'boolean', 'select', 'multiselect', 'date')),
    is_translatable BOOLEAN NOT NULL DEFAULT FALSE,
    is_filterable   BOOLEAN NOT NULL DEFAULT FALSE,
    is_searchable   BOOLEAN NOT NULL DEFAULT FALSE,
    is_variant_axis BOOLEAN NOT NULL DEFAULT FALSE,
    is_required     BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order      INT NOT NULL DEFAULT 0,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE attribute_options (
    id           UUID PRIMARY KEY DEFAULT uuidv7(),
    attribute_id UUID NOT NULL REFERENCES attribute_definitions(id) ON DELETE CASCADE,
    code         TEXT NOT NULL,
    label_i18n   JSONB NOT NULL DEFAULT '{}'::jsonb,
    swatch_type  TEXT NOT NULL DEFAULT 'text' CHECK (swatch_type IN ('text', 'color', 'image')),
    swatch_value TEXT NULL,
    sort_order   INT NOT NULL DEFAULT 0,
    UNIQUE (attribute_id, code)
);

CREATE TABLE attribute_sets (
    id         UUID PRIMARY KEY DEFAULT uuidv7(),
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE attribute_set_items (
    attribute_set_id UUID NOT NULL REFERENCES attribute_sets(id) ON DELETE CASCADE,
    attribute_id     UUID NOT NULL REFERENCES attribute_definitions(id) ON DELETE CASCADE,
    group_name       TEXT NOT NULL DEFAULT 'general',
    sort_order       INT NOT NULL DEFAULT 0,
    PRIMARY KEY (attribute_set_id, attribute_id)
);

CREATE INDEX idx_attribute_set_items_attr ON attribute_set_items (attribute_id);

-- Tax Classes, Customer Groups & Temporal EN 16931 Tax Rules
CREATE TABLE tax_classes (
    id         UUID PRIMARY KEY DEFAULT uuidv7(),
    code       TEXT NOT NULL UNIQUE,
    name       TEXT NOT NULL,
    class_type TEXT NOT NULL CHECK (class_type IN ('product', 'customer'))
);

CREATE TABLE customer_groups (
    id           UUID PRIMARY KEY DEFAULT uuidv7(),
    code         TEXT NOT NULL UNIQUE,
    name         TEXT NOT NULL,
    tax_class_id UUID NOT NULL REFERENCES tax_classes(id) ON DELETE RESTRICT
);

CREATE INDEX idx_customer_groups_tax_class ON customer_groups (tax_class_id);

CREATE TABLE tax_rules (
    id                    UUID PRIMARY KEY DEFAULT uuidv7(),
    product_tax_class_id  UUID NOT NULL REFERENCES tax_classes(id) ON DELETE RESTRICT,
    customer_tax_class_id UUID NOT NULL REFERENCES tax_classes(id) ON DELETE RESTRICT,
    country_code          CHAR(2) NOT NULL REFERENCES countries(code) ON DELETE RESTRICT,
    region_code           TEXT NOT NULL DEFAULT '',
    postcode_pattern      TEXT NOT NULL DEFAULT '',
    rate                  NUMERIC(7, 4) NOT NULL CHECK (rate >= 0),
    name                  TEXT NOT NULL,
    priority              INT NOT NULL DEFAULT 0,
    valid_period          TSTZRANGE NOT NULL DEFAULT tstzrange(now(), NULL, '[)'),
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        NOT isempty(valid_period)
        AND NOT lower_inf(valid_period)
        AND lower(valid_period) <> '-infinity'::timestamptz
        AND lower(valid_period) <> 'infinity'::timestamptz
        AND (upper_inf(valid_period) OR (upper(valid_period) <> 'infinity'::timestamptz AND upper(valid_period) <> '-infinity'::timestamptz))
    ),
    UNIQUE (
        product_tax_class_id,
        customer_tax_class_id,
        country_code,
        region_code,
        postcode_pattern,
        valid_period WITHOUT OVERLAPS
    )
);

CREATE INDEX idx_tax_rules_customer_class ON tax_rules (customer_tax_class_id);
CREATE INDEX idx_tax_rules_country ON tax_rules (country_code);
CREATE INDEX idx_tax_rules_lookup ON tax_rules (product_tax_class_id, customer_tax_class_id, country_code);

-- Products (Hybrid Columns + Global JSONB + GPSR + Unit Pricing + Art. L221-28 Withdrawal Exclusion)
CREATE TABLE products (
    id                          UUID PRIMARY KEY DEFAULT uuidv7(),
    sku                         TEXT NOT NULL UNIQUE,
    product_type                TEXT NOT NULL DEFAULT 'simple' CHECK (product_type ~ '^[a-z][a-z0-9_]{0,63}$'),
    parent_id                   UUID NULL REFERENCES products(id) ON DELETE SET NULL,
    attribute_set_id            UUID NOT NULL REFERENCES attribute_sets(id) ON DELETE RESTRICT,
    tax_class_id                UUID NOT NULL REFERENCES tax_classes(id) ON DELETE RESTRICT,
    status                      TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'active', 'archived')),
    visibility                  TEXT NOT NULL DEFAULT 'catalog_search'
                                CHECK (visibility IN ('catalog_search', 'catalog', 'search', 'not_visible')),
    weight_grams                INT NULL CHECK (weight_grams >= 0),
    unit_measure                TEXT NULL,
    unit_quantity               NUMERIC(12, 4) NULL CHECK (unit_quantity IS NULL OR unit_quantity > 0),
    is_withdrawal_excluded      BOOLEAN NOT NULL DEFAULT FALSE,
    withdrawal_exclusion_reason TEXT NULL,
    gpsr_manufacturer           JSONB NULL,
    gpsr_eu_responsible         JSONB NULL,
    gpsr_safety_warnings_i18n   JSONB NULL,
    attributes                  JSONB NOT NULL DEFAULT '{}'::jsonb,
    extension_data              JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((unit_measure IS NULL) = (unit_quantity IS NULL)),
    CHECK (NOT is_withdrawal_excluded OR NULLIF(BTRIM(withdrawal_exclusion_reason), '') IS NOT NULL)
);

CREATE INDEX idx_products_parent ON products (parent_id);
CREATE INDEX idx_products_attribute_set ON products (attribute_set_id);
CREATE INDEX idx_products_tax_class ON products (tax_class_id);
CREATE INDEX idx_products_status_visibility ON products (status, visibility);
CREATE INDEX idx_products_attributes_gin ON products USING GIN (attributes jsonb_path_ops);

-- Product-to-Channel Assignment
CREATE TABLE product_channels (
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    channel_id UUID NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    is_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (product_id, channel_id)
);

CREATE INDEX idx_product_channels_channel ON product_channels (channel_id);

-- Localized Product Content & Translatable Attributes
CREATE TABLE product_translations (
    product_id        UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    store_id          UUID NOT NULL REFERENCES stores(id) ON DELETE CASCADE,
    name              TEXT NOT NULL,
    slug              TEXT NOT NULL,
    short_description TEXT NULL,
    description       TEXT NULL,
    meta_title        TEXT NULL,
    meta_description  TEXT NULL,
    attributes_i18n   JSONB NOT NULL DEFAULT '{}'::jsonb,
    PRIMARY KEY (product_id, store_id),
    UNIQUE (store_id, slug)
);

CREATE INDEX idx_product_translations_store ON product_translations (store_id);

-- Base & Tier Prices (open-ended NULL upper bound; dated promotions live in product_promotions)
CREATE TABLE product_prices (
    id                UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id        UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    channel_id        UUID NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    customer_group_id UUID NULL REFERENCES customer_groups(id) ON DELETE CASCADE,
    group_scope_key   UUID GENERATED ALWAYS AS (
                          COALESCE(customer_group_id, '00000000-0000-0000-0000-000000000000'::uuid)
                      ) STORED,
    min_qty           NUMERIC(16, 4) NOT NULL DEFAULT 1 CHECK (min_qty > 0),
    currency_code     CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    tax_included      BOOLEAN NOT NULL,
    price             NUMERIC(19, 4) NOT NULL CHECK (price >= 0),
    valid_period      TSTZRANGE NOT NULL DEFAULT tstzrange(now(), NULL, '[)'),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        NOT isempty(valid_period)
        AND NOT lower_inf(valid_period)
        AND lower(valid_period) <> '-infinity'::timestamptz
        AND lower(valid_period) <> 'infinity'::timestamptz
        AND (upper_inf(valid_period) OR (upper(valid_period) <> 'infinity'::timestamptz AND upper(valid_period) <> '-infinity'::timestamptz))
    ),
    UNIQUE (product_id, channel_id, group_scope_key, currency_code, min_qty, valid_period WITHOUT OVERLAPS)
);

CREATE INDEX idx_product_prices_channel ON product_prices (channel_id);
CREATE INDEX idx_product_prices_currency ON product_prices (currency_code);
CREATE INDEX idx_product_prices_group ON product_prices (customer_group_id);

-- Separate Dated Product Promotions (does NOT collide with open-ended base prices)
CREATE TABLE product_promotions (
    id                UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id        UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    channel_id        UUID NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    customer_group_id UUID NULL REFERENCES customer_groups(id) ON DELETE CASCADE,
    group_scope_key   UUID GENERATED ALWAYS AS (
                          COALESCE(customer_group_id, '00000000-0000-0000-0000-000000000000'::uuid)
                      ) STORED,
    currency_code     CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    tax_included      BOOLEAN NOT NULL,
    promotional_price NUMERIC(19, 4) NOT NULL CHECK (promotional_price >= 0),
    valid_period      TSTZRANGE NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        NOT isempty(valid_period)
        AND NOT lower_inf(valid_period)
        AND lower(valid_period) <> '-infinity'::timestamptz
        AND lower(valid_period) <> 'infinity'::timestamptz
        AND (upper_inf(valid_period) OR (upper(valid_period) <> 'infinity'::timestamptz AND upper(valid_period) <> '-infinity'::timestamptz))
    ),
    UNIQUE (product_id, channel_id, group_scope_key, currency_code, valid_period WITHOUT OVERLAPS)
);

CREATE INDEX idx_product_promotions_channel ON product_promotions (channel_id);
CREATE INDEX idx_product_promotions_currency ON product_promotions (currency_code);
CREATE INDEX idx_product_promotions_group ON product_promotions (customer_group_id);

-- Append-only Price History (EU Omnibus audit — REVOKE UPDATE/DELETE/TRUNCATE for cuppedo_app)
CREATE TABLE price_history (
    id              UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    channel_id      UUID NOT NULL REFERENCES channels(id) ON DELETE RESTRICT,
    currency_code   CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    tax_included    BOOLEAN NOT NULL,
    effective_price NUMERIC(19, 4) NOT NULL CHECK (effective_price >= 0),
    recorded_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_price_history_lookup
    ON price_history (product_id, channel_id, currency_code, recorded_at DESC);
CREATE INDEX idx_price_history_channel ON price_history (channel_id);
CREATE INDEX idx_price_history_currency ON price_history (currency_code);

-- Clean Room URL Routing & Redirect Table (backs cookieless GET /api/store/v1/resolve)
CREATE TABLE route_aliases (
    id                UUID PRIMARY KEY DEFAULT uuidv7(),
    store_id          UUID NOT NULL REFERENCES stores(id) ON DELETE CASCADE,
    path              TEXT NOT NULL,
    target_type       TEXT NOT NULL CHECK (target_type ~ '^[a-z][a-z0-9_]{0,63}$'),
    target_id         UUID NULL,
    redirect_to       TEXT NULL,
    http_status       SMALLINT NOT NULL DEFAULT 200 CHECK (http_status IN (200, 301, 302)),
    is_system_managed BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (store_id, path)
);

CREATE INDEX idx_route_aliases_target ON route_aliases (target_type, target_id);

-- ============================================================================
-- Domain C — Warehouse Stock & Customers
-- ============================================================================

-- Warehouse Stock (conditional atomic reserved_qty; ALWAYS lock in ascending product_id order)
CREATE TABLE inventory_items (
    id                  UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id          UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    source_code         TEXT NOT NULL DEFAULT 'default',
    quantity            NUMERIC(16, 4) NOT NULL DEFAULT 0,
    reserved_qty        NUMERIC(16, 4) NOT NULL DEFAULT 0 CHECK (reserved_qty >= 0),
    manage_stock        BOOLEAN NOT NULL DEFAULT TRUE,
    allow_backorder     BOOLEAN NOT NULL DEFAULT FALSE,
    low_stock_threshold NUMERIC(16, 4) NULL,
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (NOT manage_stock OR allow_backorder OR reserved_qty <= quantity),
    UNIQUE (product_id, source_code)
);

-- Customers (full channel_id index + case-insensitive email + optional B2B buyer SIREN/VAT + Tier-1 GDPR)
CREATE TABLE customers (
    id            UUID PRIMARY KEY DEFAULT uuidv7(),
    channel_id    UUID NOT NULL REFERENCES channels(id) ON DELETE RESTRICT,
    group_id      UUID NOT NULL REFERENCES customer_groups(id) ON DELETE RESTRICT,
    email         TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    first_name    TEXT NOT NULL,
    last_name     TEXT NOT NULL,
    phone         TEXT NULL,
    company_name  TEXT NULL,
    siren         TEXT NULL,
    vat_number    TEXT NULL,
    is_active     BOOLEAN NOT NULL DEFAULT TRUE,
    anonymized_at TIMESTAMPTZ NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_customers_channel ON customers (channel_id);
CREATE INDEX idx_customers_group ON customers (group_id);
CREATE UNIQUE INDEX idx_customers_channel_email_lower
    ON customers (channel_id, LOWER(email))
    WHERE anonymized_at IS NULL;

-- ============================================================================
-- Domain D — Carts & Orthogonal 3-Axis Orders
-- ============================================================================

CREATE TABLE carts (
    id                    UUID PRIMARY KEY DEFAULT uuidv7(),
    channel_id            UUID NOT NULL REFERENCES channels(id) ON DELETE RESTRICT,
    store_id              UUID NOT NULL REFERENCES stores(id) ON DELETE RESTRICT,
    customer_id           UUID NULL REFERENCES customers(id) ON DELETE SET NULL,
    guest_token_hash      BYTEA NULL UNIQUE,
    currency_code         CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    status                TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'converted', 'abandoned')),
    customer_email        TEXT NULL,
    billing_address       JSONB NULL,
    shipping_address      JSONB NULL,
    pickup_point_snapshot JSONB NULL,
    shipping_carrier_code TEXT NULL,
    shipping_method_code  TEXT NULL,
    coupon_code           TEXT NULL,
    subtotal_excl_tax     NUMERIC(19, 4) NOT NULL DEFAULT 0,
    subtotal_incl_tax     NUMERIC(19, 4) NOT NULL DEFAULT 0,
    discount_amount       NUMERIC(19, 4) NOT NULL DEFAULT 0,
    shipping_excl_tax     NUMERIC(19, 4) NOT NULL DEFAULT 0,
    shipping_incl_tax     NUMERIC(19, 4) NOT NULL DEFAULT 0,
    tax_amount            NUMERIC(19, 4) NOT NULL DEFAULT 0,
    grand_total           NUMERIC(19, 4) NOT NULL DEFAULT 0,
    extension_data        JSONB NOT NULL DEFAULT '{}'::jsonb,
    expires_at            TIMESTAMPTZ NOT NULL,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_carts_channel ON carts (channel_id);
CREATE INDEX idx_carts_store ON carts (store_id);
CREATE INDEX idx_carts_currency ON carts (currency_code);
CREATE INDEX idx_carts_customer ON carts (customer_id);
CREATE INDEX idx_carts_customer_active ON carts (customer_id) WHERE status = 'active';

-- Cart Items (SHA-256 hash avoids PostgreSQL's 2.7 KB B-Tree index limit on large custom_options)
CREATE TABLE cart_items (
    id                  UUID PRIMARY KEY DEFAULT uuidv7(),
    cart_id             UUID NOT NULL REFERENCES carts(id) ON DELETE CASCADE,
    product_id          UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    qty                 NUMERIC(16, 4) NOT NULL CHECK (qty > 0),
    custom_options      JSONB NOT NULL DEFAULT '{}'::jsonb,
    custom_options_hash BYTEA NOT NULL,
    unit_price_excl_tax NUMERIC(19, 4) NOT NULL DEFAULT 0,
    unit_price_incl_tax NUMERIC(19, 4) NOT NULL DEFAULT 0,
    tax_rate            NUMERIC(7, 4) NOT NULL DEFAULT 0,
    row_tax_amount      NUMERIC(19, 4) NOT NULL DEFAULT 0,
    row_discount_amount NUMERIC(19, 4) NOT NULL DEFAULT 0,
    row_total_excl_tax  NUMERIC(19, 4) NOT NULL DEFAULT 0,
    row_total_incl_tax  NUMERIC(19, 4) NOT NULL DEFAULT 0,
    extension_data      JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (cart_id, product_id, custom_options_hash)
);

CREATE OR REPLACE FUNCTION compute_cart_item_options_hash() RETURNS TRIGGER AS $$
BEGIN
    NEW.custom_options_hash := sha256(convert_to(NEW.custom_options::text, 'UTF8'));
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_cart_items_hash_options
    BEFORE INSERT OR UPDATE OF custom_options, custom_options_hash ON cart_items
    FOR EACH ROW EXECUTE FUNCTION compute_cart_item_options_hash();

CREATE INDEX idx_cart_items_product ON cart_items (product_id);

-- Orders — 3 Orthogonal Axes + SQL-Computed 10-Year Fiscal-Year-End Retention + Full PII Coupled Anonymization
CREATE TABLE orders (
    id                        UUID PRIMARY KEY DEFAULT uuidv7(),
    order_number              TEXT NOT NULL,
    legal_entity_id           UUID NOT NULL REFERENCES legal_entities(id) ON DELETE RESTRICT,
    channel_id                UUID NOT NULL REFERENCES channels(id) ON DELETE RESTRICT,
    store_id                  UUID NOT NULL REFERENCES stores(id) ON DELETE RESTRICT,
    cart_id                   UUID NULL REFERENCES carts(id) ON DELETE SET NULL,
    customer_id               UUID NULL REFERENCES customers(id) ON DELETE SET NULL,
    is_guest_order            BOOLEAN NOT NULL DEFAULT TRUE,
    tracking_token_hash       BYTEA NULL UNIQUE,
    customer_email            TEXT NOT NULL,
    customer_first_name       TEXT NOT NULL,
    customer_last_name        TEXT NOT NULL,
    buyer_company_name        TEXT NULL,
    buyer_siren               TEXT NULL,
    buyer_vat_number          TEXT NULL,

    -- Three orthogonal lifecycle axes
    order_status              TEXT NOT NULL DEFAULT 'pending'
                              CHECK (order_status IN ('draft', 'pending', 'confirmed', 'completed', 'canceled', 'on_hold')),
    payment_status            TEXT NOT NULL DEFAULT 'pending'
                              CHECK (payment_status IN ('unpaid', 'pending', 'authorized', 'paid', 'partially_refunded', 'refunded', 'failed')),
    fulfillment_status        TEXT NOT NULL DEFAULT 'unfulfilled'
                              CHECK (fulfillment_status IN ('unfulfilled', 'partially_shipped', 'shipped', 'delivered', 'returned')),
    expires_at                TIMESTAMPTZ NULL,

    -- Legal acceptance, frozen contract snapshot & SQL-computed statutory retention
    terms_accepted_at         TIMESTAMPTZ NOT NULL,
    terms_version             TEXT NOT NULL,
    retention_until           TIMESTAMPTZ NOT NULL,
    contract_snapshot         JSONB NOT NULL,

    currency_code             CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    base_currency_code        CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    currency_rate             NUMERIC(12, 6) NOT NULL DEFAULT 1.000000,

    billing_address_snapshot  JSONB NOT NULL,
    shipping_address_snapshot JSONB NULL,
    pickup_point_snapshot     JSONB NULL,
    shipping_carrier_code     TEXT NULL,
    shipping_method_code      TEXT NULL,
    shipping_description      TEXT NULL,
    coupon_code               TEXT NULL,
    tax_breakdown_snapshot    JSONB NOT NULL DEFAULT '[]'::jsonb,

    subtotal_excl_tax         NUMERIC(19, 4) NOT NULL,
    subtotal_incl_tax         NUMERIC(19, 4) NOT NULL,
    discount_amount           NUMERIC(19, 4) NOT NULL DEFAULT 0,
    shipping_excl_tax         NUMERIC(19, 4) NOT NULL DEFAULT 0,
    shipping_incl_tax         NUMERIC(19, 4) NOT NULL DEFAULT 0,
    tax_amount                NUMERIC(19, 4) NOT NULL,
    grand_total               NUMERIC(19, 4) NOT NULL CHECK (grand_total >= 0),
    total_paid                NUMERIC(19, 4) NOT NULL DEFAULT 0,
    total_refunded            NUMERIC(19, 4) NOT NULL DEFAULT 0,

    extension_data            JSONB NOT NULL DEFAULT '{}'::jsonb,
    anonymized_at             TIMESTAMPTZ NULL,
    created_at                TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (retention_until >= (created_at AT TIME ZONE 'UTC' + interval '10 years') AT TIME ZONE 'UTC'),
    UNIQUE (legal_entity_id, order_number)
);

CREATE OR REPLACE FUNCTION stamp_order_retention() RETURNS TRIGGER AS $$
DECLARE
    v_min_retention TIMESTAMPTZ;
BEGIN
    NEW.created_at := now();
    v_min_retention := compute_statutory_retention_until(NEW.legal_entity_id, NEW.created_at);
    IF NEW.retention_until IS NULL OR NEW.retention_until < v_min_retention THEN
        NEW.retention_until := v_min_retention;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_orders_stamp_retention
    BEFORE INSERT ON orders
    FOR EACH ROW EXECUTE FUNCTION stamp_order_retention();

CREATE OR REPLACE FUNCTION enforce_order_retention_and_gdpr() RETURNS TRIGGER AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'Orders cannot be physically deleted; use GDPR anonymization after retention_until';
    END IF;

    IF NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'Order created_at is immutable';
    END IF;

    IF NEW.retention_until < OLD.retention_until THEN
        RAISE EXCEPTION 'Order retention_until cannot be shortened (may only be extended on deferred delivery)';
    END IF;

    IF OLD.anonymized_at IS NOT NULL AND (
        NEW.anonymized_at IS DISTINCT FROM OLD.anonymized_at
        OR NEW.contract_snapshot IS DISTINCT FROM OLD.contract_snapshot
        OR NEW.customer_email IS DISTINCT FROM OLD.customer_email
        OR NEW.customer_first_name IS DISTINCT FROM OLD.customer_first_name
        OR NEW.customer_last_name IS DISTINCT FROM OLD.customer_last_name
        OR NEW.billing_address_snapshot IS DISTINCT FROM OLD.billing_address_snapshot
        OR NEW.shipping_address_snapshot IS DISTINCT FROM OLD.shipping_address_snapshot
        OR NEW.pickup_point_snapshot IS DISTINCT FROM OLD.pickup_point_snapshot
        OR NEW.buyer_company_name IS DISTINCT FROM OLD.buyer_company_name
        OR NEW.buyer_siren IS DISTINCT FROM OLD.buyer_siren
        OR NEW.buyer_vat_number IS DISTINCT FROM OLD.buyer_vat_number
        OR NEW.tracking_token_hash IS DISTINCT FROM OLD.tracking_token_hash
        OR NEW.extension_data IS DISTINCT FROM OLD.extension_data
    ) THEN
        RAISE EXCEPTION 'Order % is already anonymized and its PII placeholders cannot be altered', OLD.id;
    END IF;

    IF NEW.anonymized_at IS DISTINCT FROM OLD.anonymized_at
       OR NEW.contract_snapshot IS DISTINCT FROM OLD.contract_snapshot THEN
        IF NEW.anonymized_at IS NULL
           OR NEW.contract_snapshot IS DISTINCT FROM '{"anonymized": true}'::jsonb
           OR NEW.customer_email IS DISTINCT FROM 'anonymized@invalid'
           OR NEW.customer_first_name IS DISTINCT FROM 'ANONYMIZED'
           OR NEW.customer_last_name IS DISTINCT FROM 'ANONYMIZED'
           OR NEW.billing_address_snapshot IS DISTINCT FROM '{"anonymized": true}'::jsonb
           OR (OLD.shipping_address_snapshot IS NOT NULL AND NEW.shipping_address_snapshot IS DISTINCT FROM '{"anonymized": true}'::jsonb)
           OR (OLD.shipping_address_snapshot IS NULL AND NEW.shipping_address_snapshot IS NOT NULL)
           OR NEW.pickup_point_snapshot IS NOT NULL
           OR NEW.buyer_company_name IS NOT NULL
           OR NEW.buyer_siren IS NOT NULL
           OR NEW.buyer_vat_number IS NOT NULL
           OR NEW.tracking_token_hash IS NOT NULL
           OR NEW.extension_data IS DISTINCT FROM '{}'::jsonb THEN
            RAISE EXCEPTION 'Order anonymization must atomically scrub ALL PII columns and contract_snapshot together';
        END IF;
        IF now() < OLD.retention_until THEN
            RAISE EXCEPTION 'Cannot anonymize order % before statutory retention_until (%)', OLD.id, OLD.retention_until;
        END IF;
    END IF;

    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_orders_retention_guard
    BEFORE UPDATE OR DELETE ON orders
    FOR EACH ROW EXECUTE FUNCTION enforce_order_retention_and_gdpr();

CREATE UNIQUE INDEX idx_orders_cart_non_canceled
    ON orders (cart_id)
    WHERE cart_id IS NOT NULL AND order_status <> 'canceled';

CREATE INDEX idx_orders_cart ON orders (cart_id);
CREATE INDEX idx_orders_channel_created ON orders (channel_id, created_at DESC);
CREATE INDEX idx_orders_store ON orders (store_id);
CREATE INDEX idx_orders_customer ON orders (customer_id);
CREATE INDEX idx_orders_currency ON orders (currency_code);
CREATE INDEX idx_orders_base_currency ON orders (base_currency_code);
CREATE INDEX idx_orders_axes ON orders (order_status, payment_status, fulfillment_status);
CREATE INDEX idx_orders_unpaid_expiry
    ON orders (expires_at)
    WHERE order_status = 'pending' AND payment_status IN ('unpaid', 'pending', 'failed') AND expires_at IS NOT NULL;

-- Inventory Reservation Audit Ledger (inserted AFTER orders; ON DELETE RESTRICT preserves audit trail)
CREATE TABLE inventory_reservations (
    id          UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id  UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    source_code TEXT NOT NULL DEFAULT 'default',
    order_id    UUID NULL REFERENCES orders(id) ON DELETE RESTRICT,
    qty_delta   NUMERIC(16, 4) NOT NULL,
    reason      TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_inventory_reservations_stock ON inventory_reservations (product_id, source_code);
CREATE INDEX idx_inventory_reservations_order ON inventory_reservations (order_id);

-- Order Items (strict quantity invariants)
CREATE TABLE order_items (
    id                  UUID PRIMARY KEY DEFAULT uuidv7(),
    order_id            UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    parent_item_id      UUID NULL REFERENCES order_items(id) ON DELETE RESTRICT,
    product_id          UUID NULL REFERENCES products(id) ON DELETE SET NULL,
    product_type        TEXT NOT NULL,
    sku                 TEXT NOT NULL,
    product_name        TEXT NOT NULL,
    attributes_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,

    qty_ordered         NUMERIC(16, 4) NOT NULL CHECK (qty_ordered > 0),
    qty_invoiced        NUMERIC(16, 4) NOT NULL DEFAULT 0 CHECK (qty_invoiced >= 0),
    qty_shipped         NUMERIC(16, 4) NOT NULL DEFAULT 0 CHECK (qty_shipped >= 0),
    qty_refunded        NUMERIC(16, 4) NOT NULL DEFAULT 0 CHECK (qty_refunded >= 0),
    qty_canceled        NUMERIC(16, 4) NOT NULL DEFAULT 0 CHECK (qty_canceled >= 0),

    unit_price_excl_tax NUMERIC(19, 4) NOT NULL,
    unit_price_incl_tax NUMERIC(19, 4) NOT NULL,
    tax_rate            NUMERIC(7, 4) NOT NULL,
    row_tax_amount      NUMERIC(19, 4) NOT NULL,
    row_discount_amount NUMERIC(19, 4) NOT NULL DEFAULT 0,
    row_total_excl_tax  NUMERIC(19, 4) NOT NULL,
    row_total_incl_tax  NUMERIC(19, 4) NOT NULL,
    extension_data      JSONB NOT NULL DEFAULT '{}'::jsonb,

    CHECK (qty_invoiced <= qty_ordered),
    CHECK (qty_shipped <= qty_ordered),
    CHECK (qty_refunded <= qty_invoiced),
    CHECK (qty_canceled <= qty_ordered - qty_invoiced),
    CHECK (qty_shipped + qty_canceled <= qty_ordered)
);

CREATE INDEX idx_order_items_order ON order_items (order_id);
CREATE INDEX idx_order_items_parent ON order_items (parent_item_id);
CREATE INDEX idx_order_items_product ON order_items (product_id);

-- Order Payments (per-attempt idempotency backing + anti-double-payment partial unique index)
CREATE TABLE order_payments (
    id                      UUID PRIMARY KEY DEFAULT uuidv7(),
    order_id                UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    attempt_number          INT NOT NULL DEFAULT 1 CHECK (attempt_number >= 1),
    provider_code           TEXT NOT NULL,
    method_title            TEXT NOT NULL,
    provider_transaction_id TEXT NULL,
    currency_code           CHAR(3) NOT NULL REFERENCES currencies(code) ON DELETE RESTRICT,
    amount_authorized       NUMERIC(19, 4) NOT NULL DEFAULT 0,
    amount_captured         NUMERIC(19, 4) NOT NULL DEFAULT 0,
    amount_refunded         NUMERIC(19, 4) NOT NULL DEFAULT 0,
    status                  TEXT NOT NULL CHECK (status IN ('pending', 'authorized', 'captured', 'partially_refunded', 'refunded', 'failed', 'voided')),
    metadata                JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (order_id, attempt_number)
);

CREATE INDEX idx_order_payments_currency ON order_payments (currency_code);
CREATE UNIQUE INDEX idx_order_payments_provider_tx
    ON order_payments (provider_code, provider_transaction_id)
    WHERE provider_transaction_id IS NOT NULL;
CREATE UNIQUE INDEX idx_order_payments_single_pending
    ON order_payments (order_id)
    WHERE status = 'pending';

-- Atomically scrub child PII columns (order_items.attributes_snapshot/extension_data & order_payments.metadata)
-- whenever an order transitions to anonymized after statutory retention_until.
CREATE OR REPLACE FUNCTION scrub_order_children_on_anonymization() RETURNS TRIGGER AS $$
BEGIN
    IF OLD.anonymized_at IS NULL AND NEW.anonymized_at IS NOT NULL THEN
        UPDATE order_items
           SET attributes_snapshot = '{}'::jsonb,
               extension_data = '{}'::jsonb
         WHERE order_id = NEW.id;

        UPDATE order_payments
           SET metadata = '{}'::jsonb,
               updated_at = now()
         WHERE order_id = NEW.id;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trg_orders_scrub_children_on_anonymize
    AFTER UPDATE OF anonymized_at ON orders
    FOR EACH ROW EXECUTE FUNCTION scrub_order_children_on_anonymization();

-- Order Status History (append-only for cuppedo_app; created_by_admin_id FK added in Sprint 2)
CREATE TABLE order_status_history (
    id                   UUID PRIMARY KEY DEFAULT uuidv7(),
    order_id             UUID NOT NULL REFERENCES orders(id) ON DELETE RESTRICT,
    order_status         TEXT NOT NULL
                         CHECK (order_status IN ('draft', 'pending', 'confirmed', 'completed', 'canceled', 'on_hold')),
    payment_status       TEXT NOT NULL
                         CHECK (payment_status IN ('unpaid', 'pending', 'authorized', 'paid', 'partially_refunded', 'refunded', 'failed')),
    fulfillment_status   TEXT NOT NULL
                         CHECK (fulfillment_status IN ('unfulfilled', 'partially_shipped', 'shipped', 'delivered', 'returned')),
    comment              TEXT NULL,
    comment_redacted_at  TIMESTAMPTZ NULL,
    is_customer_notified BOOLEAN NOT NULL DEFAULT FALSE,
    created_by_admin_id  UUID NULL, -- FK -> admin_users(id) added in Sprint 2
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_order_history_order ON order_status_history (order_id, created_at);
CREATE INDEX idx_order_history_admin ON order_status_history (created_by_admin_id);

-- Controlled GDPR redaction for historical comments: callable by cuppedo_app ONLY after parent order is anonymized
CREATE OR REPLACE FUNCTION redact_order_history_comments(p_order_id UUID)
RETURNS INTEGER
LANGUAGE plpgsql
SECURITY DEFINER
SET search_path = public, pg_temp
AS $$
DECLARE
    v_anonymized_at TIMESTAMPTZ;
    v_updated       INTEGER;
BEGIN
    SELECT anonymized_at INTO v_anonymized_at FROM orders WHERE id = p_order_id;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'Order % not found', p_order_id;
    END IF;
    IF v_anonymized_at IS NULL THEN
        RAISE EXCEPTION 'Cannot redact order_status_history comments before parent order % is anonymized', p_order_id;
    END IF;

    UPDATE order_status_history
       SET comment = '[REDACTED - GDPR]',
           comment_redacted_at = now()
     WHERE order_id = p_order_id
       AND comment IS NOT NULL
       AND comment_redacted_at IS NULL;

    GET DIAGNOSTICS v_updated = ROW_COUNT;
    RETURN v_updated;
END;
$$;

REVOKE EXECUTE ON FUNCTION redact_order_history_comments(UUID) FROM PUBLIC;

-- Lock append-only audit ledgers against runtime UPDATE / DELETE / TRUNCATE
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cuppedo_app') THEN
        REVOKE UPDATE, DELETE, TRUNCATE ON price_history, inventory_reservations, order_status_history FROM cuppedo_app;
        GRANT EXECUTE ON FUNCTION redact_order_history_comments(UUID) TO cuppedo_app;
    END IF;
END $$;

-- ============================================================================
-- Domain E — Transactional Job Outbox & Async Queue (worker online in Sprint 2)
-- ============================================================================

CREATE TABLE async_jobs (
    id           UUID PRIMARY KEY DEFAULT uuidv7(),
    queue        TEXT NOT NULL DEFAULT 'default',
    job_type     TEXT NOT NULL,
    payload      JSONB NOT NULL,
    status       TEXT NOT NULL DEFAULT 'pending'
                 CHECK (status IN ('pending', 'processing', 'completed', 'failed', 'dead')),
    attempts     INT NOT NULL DEFAULT 0,
    max_attempts INT NOT NULL DEFAULT 5,
    run_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    locked_at    TIMESTAMPTZ NULL,
    last_error   TEXT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_async_jobs_poll ON async_jobs (queue, run_at) WHERE status = 'pending';
