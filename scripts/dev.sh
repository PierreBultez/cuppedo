#!/usr/bin/env bash
# Cuppedo local dev/test runner — one command for the whole stack (100% native, zero Docker).
#
#   npm run dev                 # build + start Meilisearch CE, API/worker (+ /admin) and SSR storefront
#   npm run dev -- --fresh      # same, but drop & recreate dev DB, Meilisearch data, and local media
#   npm run dev -- --no-build   # skip the Rust/Angular builds (reuse target/ and dist/)
#
# On first run (or with --fresh) the database is created, migrated, filled with the demo
# fixture, indexed in Meilisearch CE, and seeded with two Admin accounts. Ctrl+C stops everything.
#
# Overridable environment variables (defaults are the local dev values from
# scripts/provision-postgres-dev.sql — never use this script in production):
#   CUPPEDO_DEV_DB            database name                     (cuppedo_dev)
#   CUPPEDO_DEV_API_PORT      cuppedo-server port (API + /admin) (8090)
#   CUPPEDO_DEV_STORE_PORT    SSR storefront port                (4200)
#   CUPPEDO_DEV_SEARCH_PORT   Meilisearch CE port                (7700)
#   CUPPEDO_DEV_PG            host:port of PostgreSQL            (127.0.0.1:5432)
#   CUPPEDO_DEV_MIGRATOR_PASSWORD / CUPPEDO_DEV_APP_PASSWORD
#   CUPPEDO_DEV_SWEEP_SECS    unpaid-order expiration sweep      (5)
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Ensure user-local binaries (e.g. ~/.local/bin/meilisearch) are discoverable.
if [[ -d "${HOME}/.local/bin" && ":${PATH}:" != *":${HOME}/.local/bin:"* ]]; then
  export PATH="${HOME}/.local/bin:${PATH}"
fi

FRESH=false
BUILD=true
for arg in "$@"; do
  case "$arg" in
    --fresh) FRESH=true ;;
    --no-build) BUILD=false ;;
    -h | --help)
      sed -n '2,19p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown option: $arg (use --fresh, --no-build or --help)" >&2
      exit 2
      ;;
  esac
done

DB="${CUPPEDO_DEV_DB:-cuppedo_dev}"
API_PORT="${CUPPEDO_DEV_API_PORT:-8090}"
STORE_PORT="${CUPPEDO_DEV_STORE_PORT:-4200}"
SEARCH_PORT="${CUPPEDO_DEV_SEARCH_PORT:-7700}"
PG="${CUPPEDO_DEV_PG:-127.0.0.1:5432}"
MIG_PW="${CUPPEDO_DEV_MIGRATOR_PASSWORD:-cuppedo_migrator_dev}"
APP_PW="${CUPPEDO_DEV_APP_PASSWORD:-cuppedo_app_dev}"
SWEEP_SECS="${CUPPEDO_DEV_SWEEP_SECS:-5}"

MIG_ROOT="postgres://cuppedo_migrator:${MIG_PW}@${PG}"
MIG_URL="${MIG_ROOT}/${DB}"
APP_URL="postgres://cuppedo_app:${APP_PW}@${PG}/${DB}"
# Fixed, test-only keys so encrypted settings & Meilisearch dev indexes survive restarts.
DEV_MASTER_KEY="00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
DEV_SEARCH_KEY="${CUPPEDO_DEV_SEARCH_KEY:-cuppedo_dev_meilisearch_master_key_32chars}"
DEV_STATE_DIR=".cuppedo-dev"
MEDIA_DIR="${DEV_STATE_DIR}/media"
MEILI_DATA_DIR="${DEV_STATE_DIR}/meilisearch"
OWNER_EMAIL="owner@cuppedo.local"
OWNER_PASSWORD='OwnerPassword!2026'
OPS_EMAIL="ops@cuppedo.local"
OPS_PASSWORD='OperatorPassword!2026'

if [[ ! "$DB" =~ ^[a-z_][a-z0-9_]*$ ]]; then
  echo "CUPPEDO_DEV_DB must be a plain lowercase identifier (got '$DB')." >&2
  exit 2
fi

bold() { printf '\033[1m%s\033[0m\n' "$*"; }
step() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mWARN:\033[0m %s\n' "$*"; }
fail() {
  printf '\033[1;31mERROR:\033[0m %s\n' "$*" >&2
  exit 1
}

port_in_use() { ss -ltnH "sport = :$1" 2>/dev/null | grep -q .; }

HAS_MEILISEARCH=false
if command -v meilisearch >/dev/null 2>&1; then
  HAS_MEILISEARCH=true
fi

# --- 1. Preflight -------------------------------------------------------------------------
step "Checking PostgreSQL and ports"
psql "${MIG_ROOT}/postgres" -Atqc 'SELECT 1' >/dev/null 2>&1 ||
  fail "cannot connect as cuppedo_migrator on ${PG}. Run once: sudo -u postgres psql -f scripts/provision-postgres-dev.sql"
for port in "$API_PORT" "$STORE_PORT"; do
  port_in_use "$port" && fail "port ${port} is already in use (stop that process or override CUPPEDO_DEV_API_PORT / CUPPEDO_DEV_STORE_PORT)"
done
if $HAS_MEILISEARCH && port_in_use "$SEARCH_PORT"; then
  fail "port ${SEARCH_PORT} is already in use (stop the existing Meilisearch instance or override CUPPEDO_DEV_SEARCH_PORT)"
fi

# --- 2. Builds ----------------------------------------------------------------------------
if $BUILD; then
  step "Building cuppedo-server and cuppedo-cli"
  cargo build -q -p cuppedo-server -p cuppedo-cli
  step "Building Angular Admin (/admin) and SSR storefront"
  npm run -s build:admin >/dev/null
  npm run -s build:storefront >/dev/null
fi
for f in target/debug/cuppedo-server target/debug/cuppedo-cli dist/admin/browser/index.html dist/storefront-angular/server/server.mjs; do
  [[ -e "$f" ]] || fail "missing build output '$f' (run without --no-build)"
done
CLI=(target/debug/cuppedo-cli --database-url "$MIG_URL")

# --- 3. Database & local dev state --------------------------------------------------------
db_exists=$(psql "${MIG_ROOT}/postgres" -Atqc "SELECT 1 FROM pg_database WHERE datname = '${DB}'")
if $FRESH; then
  if [[ "$db_exists" == "1" ]]; then
    step "Dropping database ${DB} (--fresh)"
    psql "${MIG_ROOT}/postgres" -qc "DROP DATABASE ${DB} WITH (FORCE)"
    db_exists=""
  fi
  rm -rf "$MEILI_DATA_DIR" "$MEDIA_DIR"
fi
mkdir -p "$MEDIA_DIR"

if [[ "$db_exists" != "1" ]]; then
  step "Creating database ${DB} with demo data and Admin accounts"
  psql "${MIG_ROOT}/postgres" -qc "CREATE DATABASE ${DB}"
  "${CLI[@]}" migrate >/dev/null
  "${CLI[@]}" demo install >/dev/null
else
  step "Reusing database ${DB} (applying pending migrations)"
  "${CLI[@]}" migrate >/dev/null
fi
CUPPEDO_ADMIN_PASSWORD="$OWNER_PASSWORD" "${CLI[@]}" admin create --email "$OWNER_EMAIL" \
  --role super_admin --if-not-exists >/dev/null
CUPPEDO_ADMIN_PASSWORD="$OPS_PASSWORD" "${CLI[@]}" admin create --email "$OPS_EMAIL" \
  --first-name Ops --last-name Desk --role operator --if-not-exists >/dev/null

# --- 4. Services --------------------------------------------------------------------------
PIDS=()
cleanup() {
  trap - INT TERM EXIT
  echo
  step "Stopping services"
  for pid in "${PIDS[@]}"; do kill "$pid" 2>/dev/null || true; done
  wait 2>/dev/null || true
}
trap cleanup INT TERM EXIT

# Runs a command in the background with every output line prefixed by a coloured label.
run_prefixed() {
  local label="$1" color="$2"
  shift 2
  "$@" > >(sed -u "s/^/\x1b[${color}m[${label}]\x1b[0m /") 2>&1 &
  PIDS+=("$!")
}

step "Starting services"
MEILI_ENV=()
if $HAS_MEILISEARCH; then
  mkdir -p "$MEILI_DATA_DIR"
  run_prefixed search 33 \
    meilisearch \
    --http-addr "127.0.0.1:${SEARCH_PORT}" \
    --master-key "$DEV_SEARCH_KEY" \
    --db-path "$MEILI_DATA_DIR" \
    --env development \
    --no-analytics

  for _ in $(seq 60); do
    curl -sf -o /dev/null "http://127.0.0.1:${SEARCH_PORT}/health" && break
    sleep 0.25
  done
  curl -sf -o /dev/null "http://127.0.0.1:${SEARCH_PORT}/health" ||
    fail "Meilisearch CE did not become healthy (see [search] logs above)"

  step "Indexing ${DB} catalog into Meilisearch CE"
  MEILISEARCH_URL="http://127.0.0.1:${SEARCH_PORT}" \
    MEILISEARCH_API_KEY="$DEV_SEARCH_KEY" \
    "${CLI[@]}" search reindex >/dev/null

  MEILI_ENV=(
    "MEILISEARCH_URL=http://127.0.0.1:${SEARCH_PORT}"
    "MEILISEARCH_API_KEY=${DEV_SEARCH_KEY}"
  )
else
  warn "meilisearch binary not found in PATH — the API still targets Meilisearch at MEILISEARCH_URL: storefront search answers 503 and search.* jobs retry then dead-letter."
  warn "Install native Meilisearch CE (MIT, zero Docker): see docs/development-setup.md"
fi

run_prefixed api 36 env \
  DATABASE_URL="$APP_URL" \
  CUPPEDO_MASTER_KEY="$DEV_MASTER_KEY" \
  CUPPEDO_DEMO_MODE=true \
  CUPPEDO_BIND_ADDR="127.0.0.1:${API_PORT}" \
  CUPPEDO_ADMIN_STATIC_DIR=dist/admin/browser \
  CUPPEDO_MEDIA_DIR="$MEDIA_DIR" \
  CUPPEDO_EXPIRY_SWEEP_SECS="$SWEEP_SECS" \
  CUPPEDO_LOG_FORMAT=pretty \
  ${MEILI_ENV[@]+"${MEILI_ENV[@]}"} \
  target/debug/cuppedo-server

for _ in $(seq 60); do
  curl -sf -o /dev/null "http://127.0.0.1:${API_PORT}/health" && break
  sleep 0.5
done
curl -sf -o /dev/null "http://127.0.0.1:${API_PORT}/health" || fail "cuppedo-server did not become healthy (see [api] logs above)"

run_prefixed store 35 env \
  CUPPEDO_API_INTERNAL_URL="http://127.0.0.1:${API_PORT}" \
  CUPPEDO_PUBLIC_ORIGIN="http://127.0.0.1:${STORE_PORT}" \
  PORT="$STORE_PORT" \
  node dist/storefront-angular/server/server.mjs

for _ in $(seq 60); do
  port_in_use "$STORE_PORT" && break
  sleep 0.5
done

echo
bold "Cuppedo is running — Ctrl+C to stop everything"
cat <<EOF
  Storefront   http://127.0.0.1:${STORE_PORT}/
  Product      http://127.0.0.1:${STORE_PORT}/p/chaussure-toile-ete-ecru
  Category     http://127.0.0.1:${STORE_PORT}/c/vetements/chaussures
  Admin        http://127.0.0.1:${API_PORT}/admin/
                 ${OWNER_EMAIL} / ${OWNER_PASSWORD}   (super_admin)
                 ${OPS_EMAIL} / ${OPS_PASSWORD}  (operator: catalog R/W, schema & settings R/O)
  Admin API    http://127.0.0.1:${API_PORT}/api/admin/v1
EOF
if $HAS_MEILISEARCH; then
  echo "  Search       http://127.0.0.1:${SEARCH_PORT} (Meilisearch CE, indexed)"
else
  echo "  Search       disabled (install Meilisearch CE — see docs/development-setup.md)"
fi
cat <<EOF
  Database     psql "${MIG_URL}"
  Reset        npm run dev -- --fresh

EOF

# Stop everything as soon as one service exits.
wait -n
fail "a service stopped unexpectedly (see logs above)"
