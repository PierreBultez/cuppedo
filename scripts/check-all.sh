#!/usr/bin/env bash
set -euo pipefail

# Cuppedo Local Definition-of-Done Verification Script (100% Native, Zero Docker)

echo "==> 1. Verifying zero-Axum crate boundaries (cuppedo-ext, cuppedo-core)"
if cargo tree -p cuppedo-ext | grep -q "axum"; then
  echo "ERROR: cuppedo-ext must NEVER depend on axum" >&2
  exit 1
fi
if cargo tree -p cuppedo-core | grep -q "axum"; then
  echo "ERROR: cuppedo-core must NEVER depend on axum" >&2
  exit 1
fi

echo "==> 2. Guarding against raw precision format specifiers ({:.N}, {name:.N}, {0:.N} truncation trap)"
if grep -rnE '\{[^}]*:[^}]*\.[0-9]+[^}]*\}' crates/*/src/ | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//'; then
  echo "ERROR: Raw precision format specifier detected; use Money::display() instead." >&2
  exit 1
fi

echo "==> 3. Checking Rust formatting"
cargo fmt --all -- --check

echo "==> 4. Running Clippy guardrails"
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings

echo "==> 5. Running cargo-deny (licenses, advisories, bans)"
cargo deny check licenses advisories bans

echo "==> 6. Verifying sqlx offline metadata & running PostgreSQL 18 #[sqlx::test] suite"
if [[ -z "${DATABASE_URL:-}" && -n "${MIGRATOR_DATABASE_URL:-}" ]]; then
  export DATABASE_URL="${MIGRATOR_DATABASE_URL}"
fi
if [[ -z "${DATABASE_URL:-}" ]]; then
  echo "ERROR: Set DATABASE_URL (as cuppedo_migrator) before running #[sqlx::test]." >&2
  exit 1
fi
if command -v cargo-sqlx >/dev/null 2>&1; then
  (cd crates/cuppedo-core && CUPPEDO_CORE_DATABASE_URL="${DATABASE_URL}" sqlx migrate run && CUPPEDO_CORE_DATABASE_URL="${DATABASE_URL}" cargo sqlx prepare --check -- --all-targets)
fi
cargo test --workspace

echo "==> 7. Exporting OpenAPI 3.1 & regenerating Orval 8 SDKs"
SQLX_OFFLINE=true cargo run -p cuppedo-cli -- openapi export --output openapi.json
npm run sdk:generate

echo "==> 8. Auditing npm licenses (runtime vs dev/build)"
npm run audit:licenses

echo "==> 9. Compiling SDK packages strictly under TypeScript ~6.0"
npm run sdk:build

echo "ALL DEFINITION-OF-DONE CHECKS PASSED."
