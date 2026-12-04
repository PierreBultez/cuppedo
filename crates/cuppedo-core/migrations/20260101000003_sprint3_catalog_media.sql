-- Cuppedo Sprint 3 Migration — Hybrid Catalog Links & Product Media
--
-- Scope (strictly Sprint 3 per docs/04-data-model.md §8 & docs/05-roadmap-and-sprints.md):
--   - `product_categories`: product-to-category assignments with deterministic display ordering
--   - `product_media`: product gallery / main / thumbnail media records backed by `MediaStorage`
--
-- Zero Sprint 4/P1 tables (`webhook_events`, `payment_refunds`, `invoices`, `credit_memos`,
-- `shipments`, `withdrawal_requests`, etc.).
-- Least-privilege runtime DML grants for `cuppedo_app` are inherited automatically from
-- Migration 1's `ALTER DEFAULT PRIVILEGES`.

-- ============================================================================
-- Domain B (Sprint 3) — Product-Category Links & Product Media
-- ============================================================================

CREATE TABLE product_categories (
    product_id  UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    category_id UUID NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    position    INT NOT NULL DEFAULT 0,
    PRIMARY KEY (product_id, category_id)
);

CREATE INDEX idx_product_categories_category ON product_categories (category_id, position);

CREATE TABLE product_media (
    id          UUID PRIMARY KEY DEFAULT uuidv7(),
    product_id  UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    storage_key TEXT NOT NULL,
    mime_type   TEXT NOT NULL,
    alt_i18n    JSONB NOT NULL DEFAULT '{}'::jsonb,
    role        TEXT NOT NULL DEFAULT 'gallery' CHECK (role IN ('main', 'gallery', 'thumbnail')),
    position    INT NOT NULL DEFAULT 0,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_product_media_product ON product_media (product_id, position);
