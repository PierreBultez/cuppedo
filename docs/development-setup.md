# Cuppedo — Native Development Setup (Zero Docker)

Cuppedo runs **100% natively** without Docker.

## 1. Required Native Tools

- **Rust**: `1.94+` (`rustup`, `rustfmt`, `clippy`)
- **Cargo tools**: `cargo-deny` (`cargo install --locked cargo-deny`), `sqlx-cli` (`cargo install --locked sqlx-cli --no-default-features --features postgres,rustls,sqlx-toml`)
- **PostgreSQL**: `18+` (with `ltree`, `pg_trgm`, and `btree_gist` — bundled in standard `postgresql-18`)
- **Meilisearch Community Edition** (MIT, native Rust binary — required starting Sprint 3; never use the Enterprise binary)
- **Node.js**: `22+` and `npm` (for Orval 8 SDK generation, TypeScript `~6.0`, Angular v22 SSR storefront & Material Admin)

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

## 3. Configure `.env`, Migrate & Install Demo Vertical Slice

```bash
cp .env.example .env
# Edit .env with your local PostgreSQL passwords

cargo run -p cuppedo-cli -- migrate

# Either seed a clean empty store:
cargo run -p cuppedo-cli -- seed

# Or install the Sprint 1 demo product fixture (strictly refuses non-empty databases):
cargo run -p cuppedo-cli -- demo install
```

## 4. Run the End-to-End Vertical Slice Locally

1. **Install npm workspaces & build generated SDKs**:
   ```bash
   npm install
   npm run sdk:build
   ```
2. **Start the native Rust HTTP server** (binds two isolated listeners: Storefront on `CUPPEDO_BIND_ADDR=127.0.0.1:8080` and loopback-only Admin on `CUPPEDO_ADMIN_BIND_ADDR=127.0.0.1:8081`):
   ```bash
   # Demo mode supplies synthetic bank transfer coordinates for local testing:
   CUPPEDO_DEMO_MODE=true cargo run -p cuppedo-server
   ```
   > **Note**: Outside `CUPPEDO_DEMO_MODE=true`, `cuppedo-server` refuses to start if Bank Transfer is enabled without explicit `CUPPEDO_BANK_TRANSFER_ACCOUNT_HOLDER`, `CUPPEDO_BANK_TRANSFER_IBAN`, and `CUPPEDO_BANK_TRANSFER_BIC` environment variables, and refuses non-loopback `CUPPEDO_ADMIN_BIND_ADDR` addresses during Sprint 1.
3. **Start the Angular v22 SSR Storefront** (`http://127.0.0.1:4200`, proxies `/api/store/v1/*` to `127.0.0.1:8080`):
   ```bash
   # Dev server with /api proxy:
   npm run start:storefront

   # Or run the compiled production Node SSR server (with allowedHosts + HTTP_TRANSFER_CACHE_ORIGIN_MAP):
   npm run build:storefront
   CUPPEDO_API_INTERNAL_URL=http://127.0.0.1:8080 \
     CUPPEDO_PUBLIC_ORIGIN=http://127.0.0.1:4200 \
     NG_ALLOWED_HOSTS=localhost,127.0.0.1,[::1] \
     node dist/storefront-angular/server/server.mjs
   ```
4. **Start the Angular v22 Admin Back-Office** (`http://127.0.0.1:4201`, proxies `/api` to the dedicated Admin listener `127.0.0.1:8081`):
   ```bash
   npm run start:admin
   ```

## 5. Refresh `sqlx` Offline Metadata (After Modifying SQL Queries)

`crates/cuppedo-core/sqlx.toml` uses `CUPPEDO_CORE_DATABASE_URL` so downstream builds with `DATABASE_URL` set always compile against committed `.sqlx/` metadata:

```bash
(cd crates/cuppedo-core && \
  CUPPEDO_CORE_DATABASE_URL="postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432/cuppedo" \
  cargo sqlx prepare -- --all-targets)
```

## 6. Run Full Local Verification

```bash
DATABASE_URL="postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432/cuppedo" \
  ./scripts/check-all.sh
```
