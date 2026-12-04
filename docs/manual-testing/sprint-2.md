# Sprint 2 — Local Manual Test Walkthrough

Covers PR #7: Admin auth (Argon2id, sessions, CSRF, lockout), multi-scope config with AES-256-GCM
secrets, roles, `SKIP LOCKED` worker + unpaid-order expiration, static `/admin`, trusted-proxy rate
limiting through the SSR storefront, and the review fixes (commit `045d06c`).

All commands run from the repository root, in **one** terminal session unless stated otherwise.

## 0. Prerequisites & automated gate

```bash
git checkout sprint/2-ext-auth-worker && git pull --ff-only
```

```bash
DATABASE_URL="postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432/cuppedo" ./scripts/check-all.sh
```

Expected: ends with `ALL DEFINITION-OF-DONE CHECKS PASSED.` (also builds `dist/` used below).

## 1. Disposable environment

Define connection URLs for a throwaway database (`cuppedo_manual`). The defaults are the dev
passwords created by `scripts/provision-postgres-dev.sql`; adapt them if you provisioned other
passwords. Do NOT derive them from `.env` — a copied `.env.example` still holds `CHANGE_ME_…`
placeholders.

```bash
export PG_MIGRATOR="postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432"
export PG_APP="postgres://cuppedo_app:cuppedo_app_dev@127.0.0.1:5432"
export MIG_URL="$PG_MIGRATOR/cuppedo_manual" APP_URL="$PG_APP/cuppedo_manual"
psql "$PG_MIGRATOR/cuppedo" -Atc 'SELECT current_user'
```

Expected: `cuppedo_migrator`.

Create the database, migrate, install the demo fixture and two Admin accounts:

```bash
psql "$PG_MIGRATOR/cuppedo" -c 'DROP DATABASE IF EXISTS cuppedo_manual' -c 'CREATE DATABASE cuppedo_manual'
cargo run -q -p cuppedo-cli -- --database-url "$MIG_URL" migrate
cargo run -q -p cuppedo-cli -- --database-url "$MIG_URL" demo install
CUPPEDO_ADMIN_PASSWORD='OwnerPassword!2026' cargo run -q -p cuppedo-cli -- --database-url "$MIG_URL" admin create --email owner@cuppedo.local --role super_admin
CUPPEDO_ADMIN_PASSWORD='OperatorPassword!2026' cargo run -q -p cuppedo-cli -- --database-url "$MIG_URL" admin create --email ops@cuppedo.local --first-name Ops --last-name Desk --role operator
```

Expected: `Migrations applied cleanly`, a JSON demo report, then two JSON admin records.

## 2. Start services

Terminal A — API + worker (demo mode, 5-second expiration sweep, readable logs):

```bash
DATABASE_URL="postgres://cuppedo_app:cuppedo_app_dev@127.0.0.1:5432/cuppedo_manual" CUPPEDO_MASTER_KEY=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff CUPPEDO_DEMO_MODE=true CUPPEDO_BIND_ADDR=127.0.0.1:8090 CUPPEDO_EXPIRY_SWEEP_SECS=5 CUPPEDO_LOG_FORMAT=pretty cargo run -p cuppedo-server
```

Terminal B — production SSR storefront:

```bash
CUPPEDO_API_INTERNAL_URL=http://127.0.0.1:8090 CUPPEDO_PUBLIC_ORIGIN=http://127.0.0.1:4200 PORT=4200 node dist/storefront-angular/server/server.mjs
```

Back in the first terminal:

```bash
export B=http://127.0.0.1:8090/api/admin/v1 JAR=/tmp/cuppedo-owner.cookies OPS_JAR=/tmp/cuppedo-ops.cookies
```

> The master key above is a fixed **test-only** value so encrypted secrets saved in S4 remain
> readable after a restart; any value from `.env` (including the `CHANGE_ME_…` placeholder, which
> is rejected even in demo mode) is overridden.
>
> Note: `cuppedo-server` also loads `.env` for variables not set on the command line, so `.env`
> values such as `CUPPEDO_BANK_TRANSFER_IBAN` override demo defaults. The demo safety texts checked
> in scenario 4 are not set in `.env`, so they still apply.

## 3. Scenarios

### S1 — Admin login, CSRF and session cookie (API)

```bash
curl -s -o /dev/null -w '%{http_code}\n' -H 'Content-Type: application/json' -d '{"email":"owner@cuppedo.local","password":"OwnerPassword!2026"}' $B/auth/login
curl -s -i -c $JAR -H 'Content-Type: application/json' -H 'X-Cuppedo-Client: manual-test' -d '{"email":"OWNER@cuppedo.local","password":"OwnerPassword!2026"}' $B/auth/login | grep -i -E '^HTTP|set-cookie'
curl -s -b $JAR $B/auth/me
```

Expected: `403` without `X-Cuppedo-Client`; then `200` with an upper-case email and a
`cuppedo_admin_session=…; Path=/api/admin; HttpOnly; SameSite=Lax` cookie; `/auth/me` returns
`owner@cuppedo.local`. Terminal A logs `admin login succeeded` on target `cuppedo::audit`.

### S2 — Admin UI login & brute-force lockout (browser)

1. Open `http://127.0.0.1:8090/admin/` → redirected to the login screen.
2. Enter `owner@cuppedo.local` with a wrong password **5 times** → always the same generic message
   ("Identifiants invalides ou compte temporairement verrouillé…").
3. Enter the **correct** password → still refused (account locked for 15 min, same message).
4. Unlock, then log in with the correct password → orders list:

```bash
psql "$MIG_URL" -c "UPDATE admin_users SET locked_until = NULL, failed_login_attempts = 0 WHERE lower(email) = 'owner@cuppedo.local'"
```

### S3 — Anti-clickjacking headers on `/admin`

```bash
curl -s -I http://127.0.0.1:8090/admin/ | grep -i -E '^HTTP|x-frame-options|content-security-policy|x-content-type'
```

Expected: `200`, `x-frame-options: DENY`, `content-security-policy: frame-ancestors 'none'`, `x-content-type-options: nosniff`.

### S4 — Settings renderer, scope inheritance & demo safety (browser)

The active scope is chosen in the **top-right of the blue header bar**: a small drop-down next to
your name, showing `Global (tous canaux & boutiques)` by default (before PR #9 the bar rendered
white and the drop-down was invisible). It lists the global scope, each
channel (`Canal · <name> (<code>)`) and its stores (`↳ Boutique · …`).

1. Admin → **Paramètres**, scope **Global**: the Bank Transfer section shows source `default`
   values mirroring the startup config — title `Virement bancaire (Démo)` and instructions starting
   with `MODE DÉMONSTRATION`.
2. In the header drop-down, select `Canal · … (default)`. The Bank Transfer fields now show
   `Hérité de Global` or `Valeur par défaut` badges and a **« Hériter du parent »** checkbox (checked). For *Customer
   Instructions*: uncheck « Hériter du parent », replace the text with
   `TEST canal FR — indiquez la référence de commande.` and click **Enregistrer les paramètres (channel)** → the field's
   source badge becomes `Surchargé (Canal)`; Terminal A logs `admin configuration updated`
   with the field name only (never the value). The Meilisearch section is read-only here (global-only).
3. Switch the drop-down back to **Global**. Meilisearch section: type an API key in the secret field
   and save → badge `Secret configuré`, the field stays empty (never echoed back). Check it is
   encrypted at rest:

```bash
psql "$MIG_URL" -c "SELECT scope_type, module_id, path, is_secret, value_json, length(encrypted_value) FROM config_values ORDER BY scope_type, module_id, path"
```

Expected: exactly **two** rows — the `global` secret row (`is_secret = t`, `value_json` empty,
binary length > 28) and the `channel` row for `bank_transfer / instructions_i18n`. Untouched fields
are never persisted (PR #9), and Terminal A's audit lines list only the changed field, with no
`(reset to inherited)` entries. Saving again without changes shows « Aucune modification à
enregistrer ».

### S5 — Operator is read-only on configuration

```bash
curl -s -o /dev/null -w '%{http_code}\n' -c $OPS_JAR -H 'Content-Type: application/json' -H 'X-Cuppedo-Client: manual-test' -d '{"email":"ops@cuppedo.local","password":"OperatorPassword!2026"}' $B/auth/login
curl -s -b $OPS_JAR -X PUT -H 'Content-Type: application/json' -H 'X-Cuppedo-Client: manual-test' -d '{"scope_type":"global","updates":[{"module_id":"bank_transfer","path":"iban","value":"FR7630001007941234567890185"}]}' $B/config/values
```

Expected: `200`, then `403` with `urn:cuppedo:error:insufficient_role`. In the browser (private
window), log in as `ops@cuppedo.local` → **Paramètres** shows the "Lecture seule : votre rôle (operator)…" note and the
save button is disabled; every input and « Hériter du parent » checkbox is greyed out (PR #9);
orders remain fully usable.

### S6 — Checkout uses the live channel config, admin confirmation is audited (browser)

1. Open `http://127.0.0.1:4200/p/hoodie-essentiel-cuppedo-noir`, add to cart, checkout (France),
   accept the terms, submit **« Commande avec obligation de paiement »**.
2. Confirmation page shows the wire instructions `TEST canal FR — …` (channel override from S4),
   the IBAN/BIC and the reference `ORD-<year>-000001`.
3. Admin → order detail → enter the exact amount `89.90` → **Confirmer le virement bancaire** →
   `confirmed / paid / unfulfilled`; the history row records your admin account.

### S7 — Worker expires unpaid orders and releases stock

1. Place a second order in the storefront (S6 step 1) and note its number, e.g. `ORD-<year>-000002`.
2. Force its expiration date into the past:

```bash
psql "$MIG_URL" -c "UPDATE orders SET expires_at = now() - interval '1 minute' WHERE order_number LIKE 'ORD-%-000002'"
psql "$MIG_URL" -c "SELECT reserved_qty FROM inventory_items"
```

3. Wait ~5 seconds, then:

```bash
psql "$MIG_URL" -c "SELECT order_number, order_status, payment_status FROM orders ORDER BY order_number"
psql "$MIG_URL" -c "SELECT reserved_qty FROM inventory_items"
psql "$MIG_URL" -c "SELECT job_type, status, attempts FROM async_jobs ORDER BY created_at"
```

Expected: order 2 is `canceled`, `reserved_qty` decreased by 1, an `order.expired` job exists and
outbox jobs reach `completed`; Terminal A logs `expired unpaid order and released reserved stock`.

### S8 — Logout revokes the session

```bash
curl -s -o /dev/null -w '%{http_code}\n' -b $JAR -X POST -H 'X-Cuppedo-Client: manual-test' $B/auth/logout
curl -s -o /dev/null -w '%{http_code}\n' -b $JAR $B/auth/me
```

Expected: `204`, then `401` (the server-side session is revoked even though the old cookie is replayed).

### S9 — Rate limiting through the SSR proxy (run LAST: blocks 127.0.0.1 for ~1 minute)

```bash
for i in $(seq 305); do curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:4200/api/store/v1/cart; done | sort | uniq -c
curl -s -o /dev/null -w '%{http_code}\n' -H 'X-Forwarded-For: 203.0.113.77' http://127.0.0.1:4200/api/store/v1/cart
curl -s -o /dev/null -w '%{http_code}\n' --interface 127.0.0.2 http://127.0.0.1:4200/api/store/v1/cart
```

Expected: about `300 200` then `429` (a few fewer `200` if the storefront was used during the
last minute, e.g. `298 200` + `7 429`); the forged `X-Forwarded-For` is still `429` (no spoofing); a
different client IP (`127.0.0.2`) gets `200` (shoppers no longer share one bucket).

## Retest after fix (`045d06c` — PR #7 review findings)

| Finding | Scenario |
| :--- | :--- |
| SSR proxy shared rate-limit bucket / spoofable `X-Forwarded-For` | S9 |
| Schema defaults overriding startup config (demo safety texts, env expiration) | S4 step 1, S6 step 2 |
| Lockfile not installable by CI's npm 10 | §0 (`check-all.sh` step 6b) |
| Lockout revealing account existence; Argon2 outside transactions | S2 |
| Operator able to change the IBAN; audit trail | S5, S4 step 2 logs |
| Anti-clickjacking headers on `/admin` | S3 |
| Expiration sweep robustness / stuck jobs / housekeeping | S7 (+ automated `sprint2_review_regressions`) |

### Retest after fix (PR #9 — admin settings UI)

| Finding | Scenario |
| :--- | :--- |
| Header invisible (white on white) and serif fonts: Material 3 theme tokens | S4 intro (scope drop-down visible) |
| Saving on Global froze untouched defaults as explicit rows; noisy `reset to inherited` on channel saves | S4 steps 2–3 (row count + audit fields) |
| Operator inputs editable although saving is forbidden | S5 browser part |

## 4. Cleanup

Stop terminals A and B (`Ctrl+C`; the worker drains cleanly), then (explicit URL on purpose:
`$PG_MIGRATOR` is gone in a new shell and `.env` URLs may still hold placeholders):

```bash
psql "postgres://cuppedo_migrator:cuppedo_migrator_dev@127.0.0.1:5432/cuppedo" -c 'DROP DATABASE IF EXISTS cuppedo_manual'
rm -f /tmp/cuppedo-owner.cookies /tmp/cuppedo-ops.cookies
```
