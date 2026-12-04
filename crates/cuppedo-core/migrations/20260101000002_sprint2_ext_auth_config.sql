-- Cuppedo Sprint 2 Core Schema (PostgreSQL 18+)
-- Executed by `cuppedo_migrator` into `_sqlx_migrations_core`.
-- Strictly scoped to Sprint 2 deliverables (docs/04-data-model.md §8 & docs/05-roadmap-and-sprints.md):
--   - `admin_users`
--   - `sessions`
--   - `config_values`
--   - FK `order_status_history.created_by_admin_id -> admin_users(id) ON DELETE SET NULL`
--   - Explicit least-privilege grants / revokes for `cuppedo_app`
-- Zero Sprint 3/4/P1 tables (`product_categories`, `product_media`, `webhook_events`, `payment_refunds`, `invoices`, etc.).

-- ============================================================================
-- Domain A — Declarative Module Configuration (Store -> Channel -> Global -> Rust default)
-- ============================================================================

CREATE TABLE config_values (
    id              UUID PRIMARY KEY DEFAULT uuidv7(),
    scope_type      TEXT NOT NULL CHECK (scope_type IN ('global', 'channel', 'store')),
    scope_id        UUID NULL,
    module_id       TEXT NOT NULL,
    path            TEXT NOT NULL,
    value_json      JSONB NULL,
    is_secret       BOOLEAN NOT NULL DEFAULT FALSE,
    encrypted_value BYTEA NULL,                 -- AES-256-GCM ciphertext when is_secret = TRUE
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((scope_type = 'global' AND scope_id IS NULL) OR (scope_type <> 'global' AND scope_id IS NOT NULL)),
    CHECK ((is_secret = FALSE AND encrypted_value IS NULL) OR (is_secret = TRUE AND value_json IS NULL))
);

CREATE UNIQUE INDEX idx_config_values_unique_scope
    ON config_values (
        scope_type,
        COALESCE(scope_id, '00000000-0000-0000-0000-000000000000'::uuid),
        module_id,
        path
    );

CREATE INDEX idx_config_values_module ON config_values (module_id, path);

-- ============================================================================
-- Domain C — Admin Users (case-insensitive email, Argon2id, brute-force lockout)
-- ============================================================================

CREATE TABLE admin_users (
    id                    UUID PRIMARY KEY DEFAULT uuidv7(),
    email                 TEXT NOT NULL,
    password_hash         TEXT NOT NULL,        -- Argon2id PHC string
    first_name            TEXT NOT NULL,
    last_name             TEXT NOT NULL,
    role_code             TEXT NOT NULL DEFAULT 'super_admin',
    is_active             BOOLEAN NOT NULL DEFAULT TRUE,
    totp_secret_encrypted BYTEA NULL,           -- Reserved for P1.6 TOTP 2FA
    failed_login_attempts INT NOT NULL DEFAULT 0 CHECK (failed_login_attempts >= 0),
    locked_until          TIMESTAMPTZ NULL,
    last_login_at         TIMESTAMPTZ NULL,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_admin_users_email_lower ON admin_users (LOWER(email));

-- Wire Sprint 1 order_status_history.created_by_admin_id FK now that admin_users exists
ALTER TABLE order_status_history
    ADD CONSTRAINT fk_order_status_history_admin
    FOREIGN KEY (created_by_admin_id) REFERENCES admin_users(id) ON DELETE SET NULL;

-- ============================================================================
-- Domain E — Server Sessions (Admin & Customers, SHA-256 hashed opaque tokens)
-- ============================================================================

CREATE TABLE sessions (
    id           UUID PRIMARY KEY DEFAULT uuidv7(),
    token_hash   BYTEA NOT NULL UNIQUE,         -- SHA-256 of opaque session token
    subject_type TEXT NOT NULL CHECK (subject_type IN ('admin', 'customer')),
    subject_id   UUID NOT NULL,
    ip_address   INET NULL,
    user_agent   TEXT NULL,
    expires_at   TIMESTAMPTZ NOT NULL,
    revoked_at   TIMESTAMPTZ NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_sessions_subject ON sessions (subject_type, subject_id) WHERE revoked_at IS NULL;
CREATE INDEX idx_sessions_expires ON sessions (expires_at) WHERE revoked_at IS NULL;

-- ============================================================================
-- Least-privilege runtime grants for `cuppedo_app` (identical in prod & #[sqlx::test])
-- ============================================================================

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'cuppedo_app') THEN
        GRANT SELECT, INSERT, UPDATE, DELETE ON admin_users, sessions, config_values TO cuppedo_app;
        REVOKE TRUNCATE, REFERENCES, TRIGGER ON admin_users, sessions, config_values FROM cuppedo_app;
    END IF;
END $$;
