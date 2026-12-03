# Cuppedo — Native Development Setup (Zero Docker)

Cuppedo runs **100% natively** without Docker.

## 1. Required Native Tools

- **Rust**: `1.94+` (`rustup`, `rustfmt`, `clippy`)
- **Cargo tools**: `cargo-deny` (`cargo install --locked cargo-deny`), `sqlx-cli` (`cargo install --locked sqlx-cli --no-default-features --features postgres,rustls,sqlx-toml`)
- **PostgreSQL**: `18+` (with `ltree`, `pg_trgm`, and `btree_gist` — bundled in standard `postgresql-18`)
- **Meilisearch Community Edition** (MIT, native Rust binary — required starting Sprint 3; never use the Enterprise binary)
- **Node.js**: `22+` and `npm` (for Orval 8 SDK generation, TypeScript `~6.0`, and Angular v22 in Sprint 1+)

## 2. Provision Native PostgreSQL 18+

### Production Cluster (Least Privilege)

Run once as `postgres` with strong passwords:

```bash
sudo -u postgres psql \
  -v migrator_password="'<STRONG_MIGRATOR_PASSWORD>'" \
  -v app_password="'<STRONG_APP_PASSWORD>'" \
  -f scripts/provision-postgres.sql
```

### Local Development / CI Cluster (Enables `#[sqlx::test]`)

Run once as `postgres` (**never** run this script in production):

```bash
sudo -u postgres psql -f scripts/provision-postgres-dev.sql
```

Per-database privileges (`GRANT USAGE`, `GRANT SELECT ON ALL TABLES` including `_sqlx_migrations_core`, `ALTER DEFAULT PRIVILEGES`, and `REVOKE UPDATE, DELETE, TRUNCATE` on append-only ledgers) are applied automatically inside **Migration 1**, ensuring production databases and ephemeral `#[sqlx::test]` databases behave identically.

## 3. Configure `.env`, Migrate & Seed

```bash
cp .env.example .env
# Edit .env with your local PostgreSQL passwords

cargo run -p cuppedo-cli -- migrate
cargo run -p cuppedo-cli -- seed
```

## 4. Refresh `sqlx` Offline Metadata (After Modifying SQL Queries)

`crates/cuppedo-core/sqlx.toml` uses `CUPPEDO_CORE_DATABASE_URL` so downstream builds with `DATABASE_URL` set always compile against committed `.sqlx/` metadata:

```bash
CUPPEDO_CORE_DATABASE_URL="postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432/cuppedo" \
  cargo sqlx prepare --workspace -- --all-targets
```

## 5. Run Full Local Verification

```bash
./scripts/check-all.sh
```
