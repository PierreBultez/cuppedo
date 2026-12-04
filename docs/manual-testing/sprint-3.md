# Sprint 3 — Local Manual Test Walkthrough

Covers the Sprint 3 engineering deliverables on branch `sprint/3-catalog-search`: hybrid JSONB catalog (`attribute_definitions`, `attribute_options`, `attribute_sets`), simple products (draft deletion freeing SKU, archival, GPSR, unit pricing, Art. L221-28), dated promotions (`WITHOUT OVERLAPS`) + direct 30-day Omnibus pricing, `ltree` categories (`a_lock_tree`) + automatic 301 redirects on slug rename and category move, lossy WebP media upload & drag-and-drop reordering, native **Meilisearch Community Edition** (MIT) indexing & storefront instant search bar, enriched `demo install`, and one-command `npm run dev`.

> **Note**: Every command below is standalone and copy-pasteable from the repository root (no shell variables exported from earlier steps). Keep Terminal A running for steps 3–12, and run commands in Terminal B.

1. **Check out the branch and run the full automated Definition of Done gate** (Terminal B):
   ```bash
   git checkout sprint/3-catalog-search && git pull --ff-only && DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ✅ Ends with `ALL DEFINITION-OF-DONE CHECKS PASSED.` (also builds `dist/admin` and `dist/storefront-angular` and passes SSR 301 + axe WCAG 2.1 AA smoke checks).

2. **Start the entire native stack with a fresh dev database, Meilisearch CE, and indexed demo catalog** (Terminal A — keep open):
   ```bash
   npm run dev -- --fresh
   ```
   ✅ Starts `[search]` (Meilisearch CE on `127.0.0.1:7700`), indexes `gelyan_dev`, starts `[api]` (`127.0.0.1:8090`) and `[store]` (`127.0.0.1:4200`), and prints the Storefront, Admin (`owner@gelyan.local` / `ops@gelyan.local`), and Search URLs. *(If `meilisearch` is not yet installed, see `docs/development-setup.md §2b`.)*

3. **Verify Meilisearch CE health and typo-tolerant / accent-insensitive / SKU search via the Storefront API** (Terminal B):
   ```bash
   curl -s http://127.0.0.1:7700/health && echo
   curl -s 'http://127.0.0.1:4200/api/store/v1/search?q=chausure&limit=5' | python3 -c 'import sys,json; d=json.load(sys.stdin); print([(h["sku"], h["name"], h["price_display"], h["price_minor"]) for h in d["hits"]])'
   curl -s 'http://127.0.0.1:4200/api/store/v1/search?q=ete&limit=5' | python3 -c 'import sys,json; d=json.load(sys.stdin); print([h["sku"] for h in d["hits"]])'
   curl -s 'http://127.0.0.1:4200/api/store/v1/search?q=KPG-BOOK-003&limit=5' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d["hits"][0]["sku"], d["hits"][0]["price_display"])'
   ```
   ✅ Prints `{"status":"available"}`, then `[('KPG-SHOE-002', "Chaussure Toile d'Été — Écru", '79.00', 7900)]`, `['KPG-SHOE-002', 'KPG-BOOK-003']`, and `KPG-BOOK-003 18.00`. In the browser at `http://127.0.0.1:4200/`, typing `chausure` or `ete` into the header search bar shows instant hits with a single accessible clear `×` button.

4. **Verify cookieless `/resolve` for Omnibus 30-day pricing, unit pricing, Art. L221-28, and hierarchical categories** (Terminal B + browser):
   ```bash
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=chaussure-toile-ete-ecru' | python3 -c 'import sys,json; p=json.load(sys.stdin)["product"]; print(p["sku"], p["price_display"], p["omnibus"]["reference_price_display"], p["omnibus"]["discount_percent"], p["omnibus"]["show_discount_badge"])'
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=lessive-delicate-bio-500ml' | python3 -c 'import sys,json; p=json.load(sys.stdin)["product"]; print(p["sku"], p["unit_price"]["unit_price_display"], p["is_withdrawal_excluded"])'
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=vetements/chaussures' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d["kind"], d["category"]["name"], len(d["category"]["products"]))'
   ```
   ✅ Prints `KPG-SHOE-002 79.00 100.00 21 True`, `KPG-CARE-004 22.00 EUR / l True`, and `category Chaussures 1`. Open `http://127.0.0.1:4200/p/chaussure-toile-ete-ecru`, `http://127.0.0.1:4200/p/lessive-delicate-bio-500ml`, and `http://127.0.0.1:4200/c/vetements/chaussures` to confirm the strikethrough Omnibus reference price, unit price, Art. L221-28 warning, GPSR manufacturer block, and category listing render cleanly.

5. **Authenticate `super_admin` and `operator` and verify Option A catalog schema RBAC** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'owner login: %{http_code}\n' -c /tmp/gelyan-s3-owner.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"owner@gelyan.local","password":"OwnerPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   curl -s -o /dev/null -w 'ops login: %{http_code}\n' -c /tmp/gelyan-s3-ops.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"ops@gelyan.local","password":"OperatorPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   curl -s -w '\nops create attr: HTTP %{http_code}\n' -b /tmp/gelyan-s3-ops.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"code":"edition_test","data_type":"text","label_i18n":{"fr":"Edition"}}' http://127.0.0.1:8090/api/admin/v1/attributes
   curl -s -o /dev/null -w 'owner create attr: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"code":"edition_test","data_type":"text","label_i18n":{"fr":"Edition"}}' http://127.0.0.1:8090/api/admin/v1/attributes
   ```
   ✅ Both logins return `200`; `operator` receives `403` with `urn:gelyan:error:insufficient_role`; `super_admin` succeeds with `201`.

6. **Verify strict JSONB attribute validation, draft deletion freeing SKU, and active-product deletion protection** (Terminal B):
   ```bash
   curl -s -w '\ninvalid attr: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
     -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('sku','KPG-INVALID-ATTR','attribute_set_id',(SELECT id FROM attribute_sets WHERE code='default'),'tax_class_id',(SELECT id FROM tax_classes WHERE code='product_standard'),'status','draft','attributes',json_build_object('color','violet_inexistant'))")" \
     http://127.0.0.1:8090/api/admin/v1/products
   ( set -e
     ID=$(curl -s -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
       -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('sku','KPG-TEST-DRAFT-1','attribute_set_id',(SELECT id FROM attribute_sets WHERE code='default'),'tax_class_id',(SELECT id FROM tax_classes WHERE code='product_standard'),'status','draft','attributes',json_build_object('color','noir'))")" \
       http://127.0.0.1:8090/api/admin/v1/products | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')
     curl -s -o /dev/null -w "delete draft: HTTP %{http_code}\n" -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/${ID}"
     ID2=$(curl -s -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
       -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('sku','KPG-TEST-DRAFT-1','attribute_set_id',(SELECT id FROM attribute_sets WHERE code='default'),'tax_class_id',(SELECT id FROM tax_classes WHERE code='product_standard'),'status','draft')")" \
       http://127.0.0.1:8090/api/admin/v1/products | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')
     echo "reused freed SKU: ${ID2}"
     curl -s -o /dev/null -w "cleanup draft2: HTTP %{http_code}\n" -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/${ID2}"
   )
   curl -s -w '\nactive delete: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' \
     "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")"
   ```
   ✅ Invalid option code returns `422` (`urn:gelyan:error:invalid_product_attributes`); deleting the draft returns `204` and lets `KPG-TEST-DRAFT-1` be reused immediately; attempting to delete active `KPG-HOODIE-001` returns `409` (`urn:gelyan:error:product_not_deletable`).

7. **Verify `'infinity'` upper-bound rejection and `WITHOUT OVERLAPS` promotion guard** (Terminal B):
   ```bash
   curl -s -w '\ninfinity bound: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
     -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','price','79.00','valid_to','infinity')")" \
     "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/prices"
   curl -s -w '\noverlap promo: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
     -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','promotional_price','69.00','valid_to',(SELECT to_char(upper(valid_period) AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') FROM product_promotions WHERE product_id=(SELECT id FROM products WHERE sku='KPG-SHOE-002') ORDER BY lower(valid_period) DESC LIMIT 1))")" \
     "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-SHOE-002'")/promotions"
   ```
   ✅ `'infinity'` returns `422` (`urn:gelyan:error:invalid_valid_period`), and overlapping a dated promotion on `KPG-SHOE-002` returns `409` (`urn:gelyan:error:promotion_overlap`).

8. **Verify automatic HTTP 301 redirect through Angular SSR when renaming a product slug** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'rename slug: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X PATCH -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
     -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('translations',json_build_array(json_build_object('store_id',(SELECT id FROM stores WHERE code='default_fr'),'name','Lookbook Printemps-Été — Édition Collector','slug','lookbook-printemps-ete-collector')))")" \
     "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-BOOK-003'")"
   curl -s -I 'http://127.0.0.1:4200/p/lookbook-printemps-ete-edition-imprimee' | grep -i -E '^HTTP|^location:'
   ```
   ✅ Returns `rename slug: HTTP 200`, then `HTTP/1.1 301 Moved Permanently` with `location: /p/lookbook-printemps-ete-collector` (no `Set-Cookie`).

9. **Verify `ltree` category move updates descendant paths and emits automatic 301 redirects for descendants** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'move category: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' \
     -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('store_id',(SELECT id FROM stores WHERE code='default_fr'),'new_parent_id',(SELECT category_id FROM category_translations WHERE slug='editions-livres' LIMIT 1),'new_position',0)")" \
     "http://127.0.0.1:8090/api/admin/v1/categories/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT category_id FROM category_translations WHERE slug='vetements' LIMIT 1")/move"
   curl -s -I 'http://127.0.0.1:4200/c/vetements/chaussures' | grep -i -E '^HTTP|^location:'
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -c "SELECT path, target_type, redirect_to, http_status, is_system_managed FROM route_aliases WHERE http_status = 301 ORDER BY path"
   ```
   ✅ Returns `move category: HTTP 200`, then `HTTP/1.1 301 Moved Permanently` with `location: /c/editions-livres/vetements/chaussures`, and `psql` shows `is_system_managed = t` 301 entries for `vetements`, `vetements/chaussures`, `vetements/hauts-hoodies`, and the renamed product slug.

10. **Verify lossy WebP media upload (`MediaStorage` + `LocalMediaStorage`) and storefront `/media/*` serving** (Terminal B):
    ```bash
    python3 -c 'import zlib,struct; raw=b"".join(b"\x00"+b"\xff\x00\x00\xff"*4 for _ in range(4)); chunk=lambda t,d: struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d)&0xffffffff); png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",4,4,8,6,0,0,0))+chunk(b"IDAT",zlib.compress(raw))+chunk(b"IEND",b""); open("/tmp/gelyan-s3-test.png","wb").write(png)'
    curl -s -b /tmp/gelyan-s3-owner.cookies -X POST -H 'X-Gelyan-Client: manual-test' -F 'file=@/tmp/gelyan-s3-test.png' -F 'role=main' -F 'alt_fr=Aperçu Hoodie' \
      "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/media" && echo
    curl -s -I "http://127.0.0.1:4200$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT '/media/' || storage_key FROM product_media ORDER BY created_at DESC LIMIT 1")" | grep -i -E '^HTTP|^content-type:'
    curl -s "http://127.0.0.1:4200$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT '/media/' || storage_key FROM product_media ORDER BY created_at DESC LIMIT 1")" | head -c 16 | od -An -tc
    ```
    ✅ Returns JSON with `"mime_type":"image/webp"`, `HTTP/1.1 200 OK` + `content-type: image/webp` through the SSR proxy, and the binary header starts with `RIFF....WEBPVP8 ` (true lossy WebP).

11. **Verify `gelyan-cli search reindex` against Meilisearch CE** (Terminal B):
    ```bash
    MEILISEARCH_URL=http://127.0.0.1:7700 MEILISEARCH_API_KEY=gelyan_dev_meilisearch_master_key_32chars \
      target/debug/gelyan-cli --database-url 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' search reindex
    ```
    ✅ Outputs JSON for `store_code: "default_fr"` with `documents_indexed: 4`, `searchable_attributes` (including synced `attributes.*`), and `filterable_attributes` (`price_minor`, `in_stock`, `category_ids`, `attributes.color`, `attributes.season`).

12. **Visual & Role Check in the Admin Back-Office** (browser):
    - Open `http://127.0.0.1:8090/admin/` and log in as `owner@gelyan.local` / `OwnerPassword!2026`.
    - Visit **Produits**, open `KPG-SHOE-002` (inspect all 4 tabs: Général & Attributs with `Standard Rate Goods` / `Écru naturel` / `Été`, Prix/Promos & Omnibus `-21%`, GPSR/L221-28 & Stock, Médias WebP + drag & drop), open `KPG-CARE-004` (Tab 2 shows `ml` + `500` + `22.00 EUR / l`).
    - Visit **Catégories** (`MatTree` + CDK drag & drop + dirty-only editor) and **Attributs** (definitions with swatches + attribute sets).
    - Log out and log in as `ops@gelyan.local` / `OperatorPassword!2026`.
    ✅ As `operator`, **Attributs** displays the amber read-only banner with all schema inputs/buttons disabled, **Catégories** disables the store root selector (`stores.root_category_id`) while keeping category editing enabled, and **Produits** remains fully editable.

13. **Stop the stack and clean up temporary test files**:
    - Press `Ctrl+C` in Terminal A (stops `[store]`, `[api]`, and `[search]` Meilisearch CE cleanly), then run:
    ```bash
    rm -f /tmp/gelyan-s3-owner.cookies /tmp/gelyan-s3-ops.cookies /tmp/gelyan-s3-test.png
    ```
    ✅ All three local processes exit cleanly (ports `4200`, `8090`, `7700` are released) and temporary files are removed.

## Retest after fix (PR #11 review — Omnibus evidence, scheduled re-indexing, categories, media)

Fixes covered: Omnibus reference no longer leaks a stale pre-window `price_history` row; started price/promotion periods on published products are kept as Omnibus evidence (running → ended now, past → `409`); scheduled periods enqueue delayed search re-syncs at each boundary; `price_history` records the effective price (also on archived → active); category deletion re-indexes linked products; category aliases stay inside their store tree; EXIF orientation applied to uploads; draft deletion removes media blobs. The category, multi-store and EXIF fixes are covered by the automated tests in step R1 (`crates/gelyan-core/tests/sprint3_review_fixes.rs`, `media::tests::applies_exif_orientation_before_encoding`).

R1. **Rerun the full gate** (Terminal B):
   ```bash
   git checkout sprint/3-catalog-search && git pull --ff-only && DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ✅ Ends with `ALL DEFINITION-OF-DONE CHECKS PASSED.`

R2. **Start a fresh stack** (Terminal A — keep open):
   ```bash
   npm run dev -- --fresh
   ```
   ✅ Same summary as step 2.

R3. **Log in as `super_admin`** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'owner login: %{http_code}\n' -c /tmp/gelyan-s3-owner.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"owner@gelyan.local","password":"OwnerPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   ```
   ✅ `owner login: 200`.

R4. **A past promotion on a published product cannot be deleted** (Terminal B):
   ```bash
   curl -s -w '\npast promo delete: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-CARE-004'")/promotions/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT pr.id FROM product_promotions pr JOIN products p ON p.id=pr.product_id WHERE p.sku='KPG-CARE-004' AND upper(pr.valid_period) < now()")"
   ```
   ✅ Problem JSON with `"type":"urn:gelyan:error:promotion_period_locked"`, then `past promo delete: HTTP 409`.

R5. **A scheduled promotion enqueues one delayed search job at its start and one at its end, and can still be deleted** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'create future promo: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels LIMIT 1),'currency_code','EUR','tax_included',true,'promotional_price','15.00','valid_from',to_char((now()+interval '20 days') AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),'valid_to',to_char((now()+interval '25 days') AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/promotions"
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -c "SELECT job_type, run_at::date - now()::date AS in_days FROM async_jobs WHERE status='pending' AND run_at > now() ORDER BY run_at"
   curl -s -o /dev/null -w 'future promo delete: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/promotions/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT pr.id FROM product_promotions pr JOIN products p ON p.id=pr.product_id WHERE p.sku='KPG-HOODIE-001' AND lower(pr.valid_period) > now()")"
   ```
   ✅ `create future promo: HTTP 201`, two `search.upsert_product` rows with `in_days` = `20` and `25`, then `future promo delete: HTTP 204`.

R6. **Ending a running promotion keeps it as evidence** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'running promo end: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-CARE-004'")/promotions/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT pr.id FROM product_promotions pr JOIN products p ON p.id=pr.product_id WHERE p.sku='KPG-CARE-004' AND pr.valid_period @> now()")"
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -c "SELECT p.sku, pr.promotional_price, upper(pr.valid_period) <= now() AS ended FROM product_promotions pr JOIN products p ON p.id=pr.product_id ORDER BY p.sku, lower(pr.valid_period)"
   ```
   ✅ `running promo end: HTTP 204`; the table still lists both `KPG-CARE-004` rows (`12.0000` and `11.0000`, `ended = t`) and `KPG-SHOE-002 | 79.0000 | f`.

R7. **Deleting a draft product removes its uploaded media files** (Terminal B):
   ```bash
   python3 -c 'import zlib,struct; raw=b"".join(b"\x00"+b"\xff\x00\x00\xff"*4 for _ in range(4)); chunk=lambda t,d: struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d)&0xffffffff); png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",4,4,8,6,0,0,0))+chunk(b"IDAT",zlib.compress(raw))+chunk(b"IEND",b""); open("/tmp/gelyan-s3-test.png","wb").write(png)'
   ( set -e
     ID=$(curl -s -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('sku','KPG-TEST-MEDIA-DRAFT','attribute_set_id',(SELECT id FROM attribute_sets WHERE code='default'),'tax_class_id',(SELECT id FROM tax_classes WHERE code='product_standard'),'status','draft')")" http://127.0.0.1:8090/api/admin/v1/products | python3 -c 'import sys,json; print(json.load(sys.stdin)["id"])')
     curl -s -o /dev/null -w "upload: HTTP %{http_code}\n" -b /tmp/gelyan-s3-owner.cookies -X POST -H 'X-Gelyan-Client: manual-test' -F 'file=@/tmp/gelyan-s3-test.png' -F 'role=main' "http://127.0.0.1:8090/api/admin/v1/products/${ID}/media"
     echo "files before delete: $(ls .gelyan-dev/media/products/${ID} | wc -l)"
     curl -s -o /dev/null -w "delete draft: HTTP %{http_code}\n" -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/${ID}"
     echo "files after delete: $(ls .gelyan-dev/media/products/${ID} 2>/dev/null | wc -l)"
   )
   ```
   ✅ `upload: HTTP 201`, `files before delete: 1`, `delete draft: HTTP 204`, `files after delete: 0`.

R8. **Admin UI shows the evidence rule** (browser):
   - Open `http://127.0.0.1:8090/admin/`, log in as `owner@gelyan.local` / `OwnerPassword!2026`, open **Produits** → `KPG-SHOE-002` → tab **Prix, Promos & Omnibus**.
   ✅ The running `79.00` promotion shows a **Terminer maintenant** button, and the open-ended base price row shows **Prix en vigueur — saisissez un nouveau prix ci-dessous pour le remplacer** (since round 3, the charged base price is replaced, never ended). Open `KPG-CARE-004`: both ended promotions show **Conservé (preuve Omnibus)** with no button.

R9. **Stop and clean up**: press `Ctrl+C` in Terminal A, then run:
   ```bash
   rm -f /tmp/gelyan-s3-owner.cookies /tmp/gelyan-s3-test.png
   ```
   ✅ All processes exit and the temporary files are removed.

## Retest after fix — round 2 (full-branch review: Omnibus backdating, checkout deadlock, uploads, storefront routing, admin)

Fixes covered: published products reject price/promotion periods starting in the past (`422 period_starts_in_past`, promotions default to "now"); Admin product saves use `FOR NO KEY UPDATE` (no deadlock with PlaceOrder); media uploads accept real photos up to 10 MiB (Axum's 2 MB default lifted on that route, `422 media_too_large` above); `search.delete_product` jobs are state-based; category moves reject unknown parents / parents outside the store tree (`422`); attribute definitions, options and set items still used by products cannot be removed (`409 attribute_in_use`); GPSR parties require an e-mail or URL and the storefront shows the EU responsible person; `/resolve` redirects carry `redirect_target_type`, the SSR storefront answers real `404`s and `301`s cross-type URLs to their canonical page; category pages are sorted by merchandising position; Admin: channel checkboxes reflect `is_enabled` and can be unchecked, category drag & drop targets the node under the pointer, destructive actions ask for confirmation, no `swatch` media role. The deadlock, the stale delete job and the category ordering are covered by the automated tests of step R10 (`crates/gelyan-core/tests/sprint3_review_round2.rs`, `crates/gelyan-api/tests/sprint3_http_review_round2.rs`, Vitest specs).

R10. **Rerun the full gate** (Terminal B):
   ```bash
   git checkout sprint/3-catalog-search && git pull --ff-only && DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ✅ Ends with `ALL DEFINITION-OF-DONE CHECKS PASSED.` (includes `sprint3_review_round2` — 9 tests, among them the PlaceOrder/Admin lock test that reproduced `deadlock detected` before the fix — `sprint3_http_review_round2` — 3 tests — and the new Vitest specs).

R11. **Start a fresh stack** (Terminal A — keep open):
   ```bash
   npm run dev -- --fresh
   ```
   ✅ Same summary as step 2.

R12. **Log in as `super_admin`** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'owner login: %{http_code}\n' -c /tmp/gelyan-s3-owner.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"owner@gelyan.local","password":"OwnerPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   ```
   ✅ `owner login: 200`.

R13. **A published product refuses a promotion and a price that "already started"** (Terminal B):
   ```bash
   curl -s -w '\nbackdated promo: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','promotional_price','69.00','valid_from',to_char((now()-interval '2 days') AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/promotions"
   curl -s -w '\nbackdated price: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','price','120.00','valid_from',to_char((now()-interval '40 days') AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/prices"
   ```
   ✅ Both print a problem JSON with `"type":"urn:gelyan:error:period_starts_in_past"`, then `backdated promo: HTTP 422` and `backdated price: HTTP 422`.

R14. **A promotion without `valid_from` starts now and Omnibus uses the price customers really paid** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'promo starting now: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','promotional_price','79.90','valid_to',to_char((now()+interval '3 days') AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'))")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/promotions"
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=hoodie-essentiel-kopang-noir' | python3 -c 'import sys,json; p=json.load(sys.stdin)["product"]; o=p["omnibus"]; print(p["price_display"], o["reference_price_display"], o["discount_percent"], o["show_discount_badge"])'
   ```
   ✅ `promo starting now: HTTP 201`, then `79.90 89.90 11 True`.

R15. **Real photos above 2 MB upload; files above 10 MiB get a clean 422** (Terminal B):
   ```bash
   python3 -c 'import os,zlib,struct; w=h=1100; raw=b"".join(b"\x00"+os.urandom(w*3) for _ in range(h)); chunk=lambda t,d: struct.pack(">I",len(d))+t+d+struct.pack(">I",zlib.crc32(t+d)&0xffffffff); open("/tmp/gelyan-s3-photo.png","wb").write(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",w,h,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(raw))+chunk(b"IEND",b"")); open("/tmp/gelyan-s3-huge.bin","wb").write(b"\x00"*(12*1024*1024))'
   curl -s -o /dev/null -w 'upload 3.6 MB photo: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'X-Gelyan-Client: manual-test' -F 'file=@/tmp/gelyan-s3-photo.png' -F 'role=gallery' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/media"
   curl -s -w '\nupload 12 MB file: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'X-Gelyan-Client: manual-test' -F 'file=@/tmp/gelyan-s3-huge.bin' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/media"
   ```
   ✅ `upload 3.6 MB photo: HTTP 201`, then a problem JSON with `"type":"urn:gelyan:error:media_too_large"` and `upload 12 MB file: HTTP 422`.

R16. **GPSR requires an electronic address; the storefront shows the EU responsible person** (Terminal B):
   ```bash
   curl -s -w '\ngpsr without e-mail: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X PATCH -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"gpsr_manufacturer":{"name":"Atelier Nord","address":"1 rue des Tisserands, 59000 Lille"}}' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")"
   curl -s 'http://127.0.0.1:4200/p/hoodie-essentiel-kopang-noir' | grep -o "Personne responsable dans l'UE[^<]*" | head -1
   ```
   ✅ Problem JSON whose `errors.gpsr_manufacturer` mentions `electronic address`, `gpsr without e-mail: HTTP 422`, then `Personne responsable dans l'UE : Atelier Kopang Demo SAS (UE) — 12 rue de la République, 69002 Lyon, France`.

R17. **Attributes and options still used by products cannot be deleted** (Terminal B):
   ```bash
   curl -s -w '\ndelete used attribute: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/attributes/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM attribute_definitions WHERE code='color'")"
   curl -s -w '\ndelete used option: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/attributes/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT ad.id || '/options/' || ao.id FROM attribute_options ao JOIN attribute_definitions ad ON ad.id=ao.attribute_id WHERE ad.code='color' AND ao.code='noir'")"
   ```
   ✅ Problem JSON `"type":"urn:gelyan:error:attribute_in_use"` (`attribute 'color' still has values on 2 product(s)…`) with `HTTP 409`, then the same type (`option 'noir' … still selected on 1 product(s)`) with `HTTP 409`.

R18. **Moving a category under an unknown parent is a 422, not a 500** (Terminal B):
   ```bash
   curl -s -w '\nmove under unknown parent: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('store_id',(SELECT id FROM stores WHERE code='default_fr'),'new_parent_id','00000000-0000-7000-8000-000000000000','new_position',0)")" "http://127.0.0.1:8090/api/admin/v1/categories/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT category_id FROM category_translations WHERE slug='chaussures' LIMIT 1")/move"
   ```
   ✅ Problem JSON with `"errors":{"new_parent_id":["unknown parent category or store"]}` and `move under unknown parent: HTTP 422`.

R19. **SSR storefront: cross-type URLs 301 to their canonical page, unknown paths are real 404s** (Terminal B):
   ```bash
   curl -s -I 'http://127.0.0.1:4200/p/vetements' | grep -i -E '^HTTP|^location:'
   curl -s -I 'http://127.0.0.1:4200/c/hoodie-essentiel-kopang-noir' | grep -i -E '^HTTP|^location:'
   curl -s -I 'http://127.0.0.1:4200/p/produit-inexistant' | grep -i -E '^HTTP'
   curl -s -I 'http://127.0.0.1:4200/c/rayon-inexistant' | grep -i -E '^HTTP'
   ```
   ✅ `301` + `location: /c/vetements`, `301` + `location: /p/hoodie-essentiel-kopang-noir`, then `HTTP/1.1 404 Not Found` twice.

R20. **A moved category reached through an old product-style URL lands on `/c/`** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'move category: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('store_id',(SELECT id FROM stores WHERE code='default_fr'),'new_parent_id',(SELECT category_id FROM category_translations WHERE slug='editions-livres' LIMIT 1),'new_position',0)")" "http://127.0.0.1:8090/api/admin/v1/categories/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT category_id FROM category_translations WHERE slug='vetements' LIMIT 1")/move"
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=vetements' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d["kind"], d["http_status"], d["redirect_to"], d["redirect_target_type"])'
   curl -s -I 'http://127.0.0.1:4200/p/vetements' | grep -i -E '^HTTP|^location:'
   ```
   ✅ `move category: HTTP 200`, `redirect 301 editions-livres/vetements category`, then `301` + `location: /c/editions-livres/vetements`.

R21. **Admin back-office** (browser): open `http://127.0.0.1:8090/admin/`, log in as `owner@gelyan.local` / `OwnerPassword!2026`.
   - **Produits** → `KPG-HOODIE-001`, tab **Général** → card **Canaux de vente**: only the channels the product is enabled on are checked; uncheck one, **Enregistrer** — after reload it stays unchecked.
   - Tab **Prix, Promos & Omnibus**: the promotion « Début » field is empty (placeholder `maintenant`); **Terminer maintenant** on a running period opens a confirmation dialog — **Annuler** changes nothing.
   - Tab **Médias**: the role list offers `main`, `gallery`, `thumbnail` only.
   - **Catégories**: drag « Chaussures » and release it ON another category (upwards or downwards): a dialog « Déplacer « Chaussures » sous « … » ? » names the category under the pointer; **Annuler** changes nothing. Changing the « Racine de la boutique » select also asks for confirmation and snaps back on **Annuler**.
   - **Attributs**: **Supprimer** on an attribute asks for confirmation; confirming on `color` shows `attribute 'color' still has values on 2 product(s)…`.
   ✅ Every destructive or URL-rewriting action asks first, and nothing happens on **Annuler**.

R22. **Stop and clean up**: press `Ctrl+C` in Terminal A, then run:
   ```bash
   rm -f /tmp/gelyan-s3-owner.cookies /tmp/gelyan-s3-photo.png /tmp/gelyan-s3-huge.bin
   ```
   ✅ All processes exit and the temporary files are removed.

## Retest after fix — round 3 (owner feedback: base price, media upload UX, category drag & drop)

Fixes covered: the base price currently charged on a published product can no longer be ended or deleted on its own (`409 running_base_price_required`) — a new price replaces it and closes it automatically (kept as Omnibus evidence); the Admin shows it as « Prix en vigueur » and the form reads « Nouveau prix … Appliquer ce prix ». Media tab: visible drop zone (click or drag), uploads start on selection, live progress bar then « Conversion en WebP… », inline errors, multiple files, and deleting a media no longer discards unsaved form edits. Categories: live drop-target highlighting while dragging (green « Déposer ici », red « Impossible ici » with the reason), a drag preview that follows the pointer and a hint banner. Covered by `running_base_price_of_a_live_product_cannot_be_ended_only_replaced` (core) and the Vitest specs `product-edit-page.component.spec.ts` / `categories-page.component.spec.ts`.

R23. **Rerun the full gate, then restart a fresh stack** (Terminal B, then Terminal A — stop any running `npm run dev` first so the new server binary is used):
   ```bash
   DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ```bash
   npm run dev -- --fresh
   ```
   ✅ `ALL DEFINITION-OF-DONE CHECKS PASSED.`, then the usual « Gelyan is running » summary.

R24. **The charged base price cannot be ended; a new price replaces it** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'owner login: %{http_code}
' -c /tmp/gelyan-s3-owner.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"owner@gelyan.local","password":"OwnerPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   ```
   ```bash
   curl -s -w '\nend charged base price: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X DELETE -H 'X-Gelyan-Client: manual-test' "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/prices/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT pp.id FROM product_prices pp JOIN products p ON p.id=pp.product_id WHERE p.sku='KPG-HOODIE-001' AND pp.valid_period @> now()")"
   ```
   ```bash
   curl -s -o /dev/null -w 'replace base price: HTTP %{http_code}\n' -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','price','84.90')")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/prices"
   ```
   ```bash
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -c "SELECT pp.price, upper_inf(pp.valid_period) AS in_force FROM product_prices pp JOIN products p ON p.id=pp.product_id WHERE p.sku='KPG-HOODIE-001' ORDER BY lower(pp.valid_period)"
   ```
   ✅ `owner login: 200`; problem JSON `"type":"urn:gelyan:error:running_base_price_required"` with `end charged base price: HTTP 409`; `replace base price: HTTP 201`; the table lists `89.9000 | f` then `84.9000 | t`.

R25. **Admin back-office** (browser, `http://127.0.0.1:8090/admin/`, `owner@gelyan.local` / `OwnerPassword!2026`):
   - **Produits** → `KPG-HOODIE-001` → **Prix, Promos & Omnibus**: the price in force shows « Prix en vigueur — saisissez un nouveau prix ci-dessous pour le remplacer » (no button); the form says « Nouveau prix (EUR TTC) » / « Appliquer ce prix ».
   - **Médias**: a dashed zone « Glissez vos images ici ou cliquez pour les choisir ». Drop (or pick) one or more photos: each appears immediately with its preview, « Envoi… N % » and a progress bar, then « Conversion en WebP… », then joins the gallery. A non-image or corrupted file shows its error in place with a « Retirer » button.
   - **Catégories**: grab « Chaussures » by ⋮⋮. The banner turns dark and explains the gesture; a card follows the pointer; hovering another category turns it green with « Déposer ici », hovering the current parent or a sub-category turns it red with « Impossible ici » and the reason in the banner. Releasing on a green category opens the move confirmation.
   ✅ The price can only be replaced, uploads are visible from start to finish, and drag & drop shows where the category will land before releasing.

R26. **Stop and clean up**: press `Ctrl+C` in Terminal A, then run:
   ```bash
   rm -f /tmp/gelyan-s3-owner.cookies
   ```
   ✅ All processes exit and the temporary file is removed.


## Retest after fix — round 4 (owner feedback: degressive / quantity pricing)

Fixes covered: the Admin « Prix, Promos & Omnibus » tab separates « Prix de base » (single-unit price, no quantity field) from a new « Tarifs dégressifs (prix par quantité) » card (« Dès N unités : X EUR / unité », integer quantity ≥ 2, breaks that are not cheaper than the price in force are flagged « Sans effet »); price/promotion changes no longer discard unsaved form edits. Storefront: `/resolve` exposes `tier_prices` (unit price the cart really charges from each quantity, a cheaper running promotion still wins) and the product page shows a « Prix dégressifs » table plus « Prix unitaire pour N » that follows the quantity selector. Cart: among all reached breaks the lowest unit price now wins (before, a higher break entered above a lower one made buying more cost more per unit). Covered by `tier_prices_shown_on_the_product_page_match_what_the_cart_charges` (core, reproduces the old `95.00` charge at qty 20), `catalog::tier_price_tests`, and the Vitest specs.

R27. **Rerun the gate, then restart a fresh stack** (Terminal B, then Terminal A — stop any running `npm run dev` first):
   ```bash
   DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ```bash
   npm run dev -- --fresh
   ```
   ✅ `ALL DEFINITION-OF-DONE CHECKS PASSED.`, then « Gelyan is running ».

R28. **Create three quantity breaks on the hoodie (89.90)** (Terminal B):
   ```bash
   curl -s -o /dev/null -w 'owner login: %{http_code}\n' -c /tmp/gelyan-s3-owner.cookies -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d '{"email":"owner@gelyan.local","password":"OwnerPassword!2026"}' http://127.0.0.1:8090/api/admin/v1/auth/login
   ```
   ```bash
   for t in "3 84.90" "6 79.90" "10 85.00"; do set -- $t; curl -s -o /dev/null -w "tier from $1 at $2: HTTP %{http_code}\n" -b /tmp/gelyan-s3-owner.cookies -X POST -H 'Content-Type: application/json' -H 'X-Gelyan-Client: manual-test' -d "$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT json_build_object('channel_id',(SELECT id FROM channels WHERE code='default'),'currency_code','EUR','min_qty','$1','price','$2')")" "http://127.0.0.1:8090/api/admin/v1/products/$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")/prices"; done
   ```
   ✅ `owner login: 200`, then `tier from 3 at 84.90: HTTP 201`, `tier from 6 at 79.90: HTTP 201`, `tier from 10 at 85.00: HTTP 201`.

R29. **The product API advertises only the breaks that apply; the cart charges the same unit price** (Terminal B):
   ```bash
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=hoodie-essentiel-kopang-noir' | python3 -c 'import sys,json; p=json.load(sys.stdin)["product"]; print(p["price_display"], [(t["min_qty"], t["unit_price_display"]) for t in p["tier_prices"]])'
   ```
   ```bash
   curl -s -H 'Content-Type: application/json' -d "{\"product_id\":\"$(psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atqc "SELECT id FROM products WHERE sku='KPG-HOODIE-001'")\",\"qty\":\"10\"}" http://127.0.0.1:4200/api/store/v1/cart/items | python3 -c 'import sys,json; d=json.load(sys.stdin); i=d["cart"]["items"][0]; print(i["qty"], i["unit_price_incl_tax"]["amount"], i["row_total_incl_tax"]["amount"])'
   ```
   ✅ `89.90 [('3', '84.90'), ('6', '79.90')]` (the 10+ break at 85.00 is never cheaper, so it is neither charged nor shown), then `10 79.90 799.00`.

R30. **Storefront product page** (browser): open `http://127.0.0.1:4200/p/hoodie-essentiel-kopang-noir`.
   ✅ Under the quantity field: « Prix unitaire pour 1 : 89.90 EUR TTC — Dès 3 unités : 84.90 EUR l'unité » and a « Prix dégressifs » table (`1 à 2 · 89.90`, `3 à 5 · 84.90`, `6 et plus · 79.90`). Typing `4` then `7` in « Quantité » updates the line (`84.90`, then `79.90`) and highlights the matching row.

R31. **Admin** (browser, `http://127.0.0.1:8090/admin/`, `owner@gelyan.local` / `OwnerPassword!2026`) → **Produits** → `KPG-HOODIE-001` → **Prix, Promos & Omnibus**.
   ✅ « Prix de base » lists only the single-unit price (form: one price field, « Appliquer ce prix »). « Tarifs dégressifs (prix par quantité) » lists « Dès 3 unités : 84.90 EUR », « Dès 6 unités : 79.90 EUR », « Dès 10 unités : 85.00 EUR » — the last one flagged « Sans effet : pas moins cher que le prix en vigueur » — each with « Terminer maintenant » (confirmation « Terminer le palier « dès N unités » maintenant ? »). « Ajouter ce palier » stays disabled for a quantity of `1` or `2.5`. Edit the product name in « Général & Attributs » without saving, add a price: the edited name is still there.

R32. **Stop and clean up**: press `Ctrl+C` in Terminal A, then run:
   ```bash
   rm -f /tmp/gelyan-s3-owner.cookies
   ```
   ✅ All processes exit and the temporary file is removed.

## Retest after fix — round 5 (demo content rebranded to Kopang)

Change covered: the demo storefront content now uses the validated demo brand **Kopang** (fictional Nordic, Viking-inspired apparel brand and default theme name) instead of the engine name. Demo SKUs move from `GLY-` to `KPG-` (`KPG-HOODIE-001`, `KPG-SHOE-002`, `KPG-BOOK-003`, `KPG-CARE-004`), the hoodie becomes « Hoodie Essentiel Kopang — Noir » at `hoodie-essentiel-kopang-noir`, meta titles end with « Boutique Démo Kopang », GPSR parties are « Atelier Kopang Demo SAS » (`*@kopang-demo.invalid`), the demo bank transfer holder is « Kopang Demo SAS (NE PAS PAYER) » with BIC `KPNGFR00XXX`, and the storefront `<title>`, demo banner and fallbacks read Kopang. Gelyan stays the engine name everywhere else (crates, packages, env vars, `urn:gelyan:*`, admin accounts). Earlier sections of this walkthrough already use the new SKUs and slug.

R33. **Rerun the gate, then restart a fresh stack** (Terminal B, then Terminal A — stop any running `npm run dev` first):
   ```bash
   DATABASE_URL="postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan" ./scripts/check-all.sh
   ```
   ```bash
   npm run dev -- --fresh
   ```
   ✅ `ALL DEFINITION-OF-DONE CHECKS PASSED.`, then « Gelyan is running » (the engine name stays in the runner).

R34. **Home page shows Kopang in the title, the demo banner and the products** (Terminal B):
   ```bash
   curl -s http://127.0.0.1:4200/ | grep -o -E '<title>[^<]*</title>|Mode Démonstration [A-Za-z]+|Hoodie Essentiel [A-Za-z]+ — Noir' | sort -u
   ```
   ✅ Exactly three lines: `<title>Kopang — Boutique</title>`, `Hoodie Essentiel Kopang — Noir`, `Mode Démonstration Kopang`.

R35. **New hoodie slug and SKU resolve; the old slug is gone** (Terminal B):
   ```bash
   curl -s 'http://127.0.0.1:4200/api/store/v1/resolve?path=hoodie-essentiel-kopang-noir' | python3 -c 'import sys,json; p=json.load(sys.stdin)["product"]; print(p["sku"], "|", p["name"], "|", p["path"])'
   ```
   ```bash
   curl -s -o /dev/null -w 'old slug: HTTP %{http_code}\n' 'http://127.0.0.1:4200/p/hoodie-essentiel-gelyan-noir'
   ```
   ✅ `KPG-HOODIE-001 | Hoodie Essentiel Kopang — Noir | hoodie-essentiel-kopang-noir`, then `old slug: HTTP 404` (a fresh demo install has no alias for the old slug).

R36. **SKU search uses the `KPG-` prefix** (Terminal B):
   ```bash
   curl -s 'http://127.0.0.1:4200/api/store/v1/search?q=KPG-BOOK-003&limit=5' | python3 -c 'import sys,json; d=json.load(sys.stdin); print(d["hits"][0]["sku"])'
   ```
   ✅ `KPG-BOOK-003`.

R37. **GPSR responsible person is the Kopang demo workshop** (Terminal B):
   ```bash
   curl -s 'http://127.0.0.1:4200/p/hoodie-essentiel-kopang-noir' | grep -o "Personne responsable dans l'UE[^<]*" | head -1
   ```
   ✅ `Personne responsable dans l'UE : Atelier Kopang Demo SAS (UE) — 12 rue de la République, 69002 Lyon, France`.

R38. **No demo catalogue row still carries the engine name** (Terminal B):
   ```bash
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atc "SELECT string_agg(sku, ' ' ORDER BY sku) FROM products"
   ```
   ```bash
   psql 'postgres://gelyan_migrator:gelyan_migrator_dev@127.0.0.1:5432/gelyan_dev' -Atc "SELECT count(*) FROM product_translations WHERE name ILIKE '%gelyan%' OR description ILIKE '%gelyan%' OR meta_title ILIKE '%gelyan%'"
   ```
   ✅ `KPG-BOOK-003 KPG-CARE-004 KPG-HOODIE-001 KPG-SHOE-002`, then `0`.

R39. **Browser check**: open `http://127.0.0.1:4200/`.
   ✅ The tab title is « Kopang — Boutique », the amber banner reads « Mode Démonstration Kopang — Boutique fictive… », and the grid lists « Hoodie Essentiel Kopang — Noir ». In the admin (`http://127.0.0.1:8090/admin/`, `owner@gelyan.local` / `OwnerPassword!2026`) → **Produits**, all four SKUs start with `KPG-` and the search field placeholder reads « ex: KPG-HOODIE-001 ou chaussure… ».

R40. **Stop**: press `Ctrl+C` in Terminal A.
   ✅ All processes exit.
