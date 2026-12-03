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

echo "==> 2. Checking Rust formatting"
cargo fmt --all -- --check

echo "==> 3. Running Clippy guardrails"
SQLX_OFFLINE=true cargo clippy --workspace --all-targets -- -D warnings

echo "==> 4. Running cargo-deny (licenses, advisories, bans)"
cargo deny check licenses advisories bans

echo "==> 5. Running Rust unit, proptest, and PostgreSQL 18 #[sqlx::test] suite"
if [[ -z "${DATABASE_URL:-}" && -n "${MIGRATOR_DATABASE_URL:-}" ]]; then
  export DATABASE_URL="${MIGRATOR_DATABASE_URL}"
fi
if [[ -z "${DATABASE_URL:-}" ]]; then
  echo "ERROR: Set DATABASE_URL (as cuppedo_migrator) before running #[sqlx::test]." >&2
  exit 1
fi
cargo test --workspace

echo "==> 6. Exporting OpenAPI 3.1 & regenerating Orval 8 SDKs"
SQLX_OFFLINE=true cargo run -p cuppedo-cli -- openapi export --output openapi.json
npm run sdk:generate

echo "==> 7. Auditing npm licenses (runtime vs dev/build)"
npm run audit:licenses

echo "==> 8. Compiling SDK packages strictly under TypeScript ~6.0"
npm run sdk:build

echo "ALL SPRINT 0 DEFINITION-OF-DONE CHECKS PASSED."
