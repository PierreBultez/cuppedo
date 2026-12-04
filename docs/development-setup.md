# Cuppedo — Native Development Setup (Zero Docker)

Cuppedo runs **100% natively** without Docker.

## 1. Required Native Tools

- **Rust**: `1.94+` (`rustup`, `rustfmt`, `clippy`)
- **Cargo tools**: `cargo-deny` (`cargo install --locked cargo-deny`), `sqlx-cli` (`cargo install --locked sqlx-cli --no-default-features --features postgres,rustls,sqlx-toml`)
- **PostgreSQL**: `18+` (with `ltree`, `pg_trgm`, and `btree_gist` — bundled in standard `postgresql-18`)
- **Meilisearch Community Edition** (MIT, native Rust binary — required starting Sprint 3; never use the Enterprise binary)
- **Node.js**: `22+` and `npm` (for Orval 8 SDK generation, TypeScript `~6.0`, `@cuppedo/admin-sdk`, Angular v22 SSR storefront & Material Admin). CI installs with **npm 10** (Node 22): if you use npm 11+ locally, resync the lockfile with `npm run lock:sync` after changing dependencies (`./scripts/check-all.sh` verifies it via `npm run lock:check`).

## 1b. One-Command Local Stack (`npm run dev`)

Once PostgreSQL is provisioned (§2) and `npm install` has run, a single command builds and starts
everything needed to try Cuppedo locally (the equivalent of Laravel's `composer run dev`):

```bash
npm run dev               # build, then start Meilisearch CE (7700), API + worker + /admin (8090) and SSR storefront (4200)
npm run dev -- --fresh    # same, after dropping & recreating dev DB, Meilisearch data, and local media
npm run dev -- --no-build # restart quickly without rebuilding
```

- It uses its own database `cuppedo_dev` (created on first run with the enriched demo fixture and two
  Admin accounts printed at startup: `super_admin` and `operator`), local dev media under
  `.cuppedo-dev/media`, and Meilisearch CE state under `.cuppedo-dev/meilisearch`; your `cuppedo`
  database and `.env` are never touched.
- If `meilisearch` is installed (see §2b), `npm run dev` starts Meilisearch CE automatically on
  `127.0.0.1:7700` with a dev master key, runs `cuppedo-cli search reindex` against `cuppedo_dev`,
  and prefixes its logs with `[search]`. If missing, it prints a clear warning pointing here and
  falls back to `NoopSearchEngine`.
- Logs from all services are interleaved with `[search]` / `[api]` / `[store]` prefixes; **Ctrl+C
  stops everything** (including Meilisearch CE). Ports, database name and passwords are overridable
  (`npm run dev -- --help`).
- The Admin is served by `cuppedo-server` itself at `http://127.0.0.1:8090/admin/`. The hot-reload
  dev servers (`npm run start:admin` on 4201, `npm run start:storefront`) proxy `/api` (and `/media`
  on storefront) to `127.0.0.1:8090` / `8080` and are only useful while editing Angular code.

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

Per-database privileges (`GRANT USAGE`, `GRANT SELECT ON ALL TABLES` including `_sqlx_migrations_core`, `ALTER DEFAULT PRIVILEGES`, and least-privilege `GRANT`/`REVOKE` rules) are applied automatically inside SQL migrations, ensuring production databases and ephemeral `#[sqlx::test]` databases behave identically.

## 2b. Install Native Meilisearch Community Edition (MIT, Zero Docker)

Cuppedo integrates exclusively with **Meilisearch Community Edition** (MIT; `heed` storage engine under OpenLDAP Public License — **never** download `meilisearch-enterprise-*` assets, which are BUSL-1.1 / proprietary).

Tested version: **`v1.59.0`** (Linux `x86_64`).

```bash
mkdir -p ~/.local/bin
curl -fL "https://github.com/meilisearch/meilisearch/releases/download/v1.59.0/meilisearch-linux-amd64" \
  -o ~/.local/bin/meilisearch
chmod +x ~/.local/bin/meilisearch
~/.local/bin/meilisearch --version
# Expected: meilisearch 1.59.0
```

Make sure `~/.local/bin` is on your `PATH` (note: `scripts/dev.sh` also prepends `~/.local/bin` automatically). To verify standalone operation on `127.0.0.1:7700`:

```bash
meilisearch \
  --http-addr 127.0.0.1:7700 \
  --master-key cuppedo_dev_meilisearch_master_key_32chars \
  --db-path /tmp/cuppedo-meilisearch-test \
  --env development \
  --no-analytics
# In another terminal:
curl -s http://127.0.0.1:7700/health
# Expected: {"status":"available"}
```

To upgrade later, stop Meilisearch, re-download the newer `meilisearch-linux-amd64` Community Edition release asset into `~/.local/bin/meilisearch`, and run a full reindex:

```bash
MEILISEARCH_URL=http://127.0.0.1:7700 \
  MEILISEARCH_API_KEY=cuppedo_dev_meilisearch_master_key_32chars \
  cargo run -p cuppedo-cli -- search reindex
```

## 3. Configure `.env`, Migrate, Create Admin Account & Seed

```bash
cp .env.example .env
# Edit .env with your local PostgreSQL passwords and generate a 32-byte master key:
#   openssl rand -hex 32   -> set CUPPEDO_MASTER_KEY

cargo run -p cuppedo-cli -- migrate

# Either seed a clean empty store:
cargo run -p cuppedo-cli -- seed

# Or install the demo product fixture (strictly refuses non-empty databases):
cargo run -p cuppedo-cli -- demo install

# Create an initial Admin account (Argon2id, case-insensitive email; min 12-char password):
CUPPEDO_ADMIN_PASSWORD="ChangeMeStrongPassword!2026" \
  cargo run -p cuppedo-cli -- admin create \
    --email admin@cuppedo.local \
    --first-name Admin \
    --last-name Cuppedo \
    --role super_admin \
    --if-not-exists
```

> **Roles (Option A, until P2 fine-grained RBAC)**:
> - `super_admin` and `admin`: full access across orders, catalog, catalog schema, and module configuration.
> - `operator`: **read/write** on day-to-day operations — orders (list, view, confirm bank transfer, cancel) and operational catalog entities (**products, prices, promotions, inventory, media, categories**) — and **read-only** on catalog schema (**`attribute_definitions`, `attribute_options`, `attribute_sets`, `stores.root_category_id`**) and module configuration (`/settings`). Forbidden mutations return `403 urn:cuppedo:error:insufficient_role` and are greyed out in the Admin UI.
> - Logins, configuration changes (field names only, never secret values), catalog mutations, bank-transfer confirmations, and cancellations are logged on the `cuppedo::audit` tracing target.

## 4. Run Cuppedo Locally

1. **Install npm workspaces & build SDKs (`@cuppedo/sdk-core`, `@cuppedo/sdk-angular`, `@cuppedo/admin-sdk`)**:
   ```bash
   npm install
   npm run sdk:build
   ```
2. **Build the Angular v22 Admin SPA** (optional — allows `cuppedo-server` to serve `/admin/` directly from `dist/admin/browser`):
   ```bash
   npm run build:admin
   ```
3. **Start the native Rust HTTP server + `SKIP LOCKED` async worker** (`CUPPEDO_BIND_ADDR=127.0.0.1:8080`, serves `/health`, `/api/store/v1/*`, authenticated `/api/admin/v1/*`, and static `/admin/*`):
   ```bash
   # Demo mode supplies synthetic bank transfer coordinates and ephemeral master key if unset:
   CUPPEDO_DEMO_MODE=true cargo run -p cuppedo-server
   ```
   > **Security Notes**:
   > - Outside `CUPPEDO_DEMO_MODE=true`, `cuppedo-server` requires a valid 32-byte `CUPPEDO_MASTER_KEY` and refuses to start if Bank Transfer is enabled without explicit `CUPPEDO_BANK_TRANSFER_ACCOUNT_HOLDER`, `CUPPEDO_BANK_TRANSFER_IBAN`, and `CUPPEDO_BANK_TRANSFER_BIC` values.
   > - All `/api/admin/v1/*` mutations require the `X-Cuppedo-Client` anti-CSRF header, authenticated endpoints require the `HttpOnly; SameSite=Lax` PostgreSQL session cookie, and `X-Forwarded-For` is honored **only** when the peer IP matches `CUPPEDO_TRUSTED_PROXIES`.
   > - Set `CUPPEDO_WORKER_ENABLED=false` if running a separate worker instance.
4. **Start the Angular v22 SSR Storefront** (`http://127.0.0.1:4200`, proxies `/api/store/v1/*` to `127.0.0.1:8080` and blocks `/api/admin/*`):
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
5. **Access Admin Back-Office**:
   - Production static SPA served directly by `cuppedo-server`: `http://127.0.0.1:8080/admin/`
   - Live dev server with HMR (`http://127.0.0.1:4201`, proxies `/api` to `127.0.0.1:8080`):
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
