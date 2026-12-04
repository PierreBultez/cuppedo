#!/usr/bin/env node
/**
 * Cuppedo Sprint 1 — Automated SSR Hydration & HTTP_TRANSFER_CACHE_ORIGIN_MAP Smoke Test
 *
 * Proves end-to-end against the real compiled Angular v22 SSR server (`dist/storefront-angular/server/server.mjs`):
 *   1. `allowedHosts` rejects forged Host headers (`400 Bad Request`).
 *   2. SSR fetches `/api/store/v1/bootstrap` & `/api/store/v1/resolve` from the internal API origin
 *      (without cookies / `X-Cart-Token`) and remaps cache keys via `HTTP_TRANSFER_CACHE_ORIGIN_MAP`
 *      to the public storefront origin inside `<script id="ng-state">`.
 *   3. Client hydration in a real DOM environment (`happy-dom` Browser executing the built browser bundles)
 *      reuses the TransferState cache and performs ZERO duplicate `/api/store/v1/resolve` network calls.
 */

import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createServer, request as httpRequest } from 'node:http';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';

import { Browser } from 'happy-dom';

const ROOT = process.cwd();
const SSR_ENTRY = resolve(ROOT, 'dist/storefront-angular/server/server.mjs');
const AXE_SOURCE = readFileSync(resolve(ROOT, 'node_modules/axe-core/axe.min.js'), 'utf8');

if (!existsSync(SSR_ENTRY)) {
  console.error(`ERROR: ${SSR_ENTRY} not found. Run \`npm run build:storefront\` first.`);
  process.exit(1);
}

const DEMO_SLUG = 'hoodie-essentiel-cuppedo-noir';

const BOOTSTRAP_PAYLOAD = {
  store_id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b01',
  store_code: 'default_fr',
  store_name: 'Boutique France',
  locale: 'fr-FR',
  channel_id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b02',
  channel_code: 'default',
  currency_code: 'EUR',
  currency_symbol: '€',
  currency_minor_units: 2,
  default_country: 'FR',
  default_tax_included: true,
  legal_entity_name: 'Default Legal Entity',
  is_vat_exempt: false,
  demo_mode: true,
  featured_products: [
    {
      id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b99',
      sku: 'CUP-HOODIE-001',
      name: 'Hoodie Essentiel Cuppedo — Noir',
      slug: DEMO_SLUG,
      path: DEMO_SLUG,
      short_description: 'Coton biologique épais 420 g/m².',
      price: { amount: '89.90', currency: 'EUR' },
      price_display: '89.90',
      tax_included: true,
      in_stock: true,
    },
  ],
  countries: [
    { code: 'FR', name_fr: 'France', name_en: 'France', is_eu_vat_territory: true },
    { code: 'GP', name_fr: 'Guadeloupe', name_en: 'Guadeloupe', is_eu_vat_territory: false },
  ],
};

const RESOLVE_PAYLOAD = {
  kind: 'product',
  http_status: 200,
  canonical_path: DEMO_SLUG,
  product: {
    id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b99',
    sku: 'CUP-HOODIE-001',
    product_type: 'simple',
    name: 'Hoodie Essentiel Cuppedo — Noir',
    slug: DEMO_SLUG,
    path: DEMO_SLUG,
    short_description: 'Coton biologique épais 420 g/m².',
    description: 'Molleton 100 % coton biologique non brossé.',
    price: { amount: '89.90', currency: 'EUR' },
    price_display: '89.90',
    tax_included: true,
    tax_rate_percent: '20.00',
    in_stock: true,
    manage_stock: true,
    allow_backorder: false,
    is_withdrawal_excluded: false,
  },
};

function listenEphemeral(server) {
  return new Promise((resolvePromise, rejectPromise) => {
    server.once('error', rejectPromise);
    server.listen(0, '127.0.0.1', () => {
      const addr = server.address();
      if (!addr || typeof addr === 'string') {
        rejectPromise(new Error('failed to determine ephemeral port'));
        return;
      }
      resolvePromise(addr.port);
    });
  });
}

async function waitForServer(url, timeoutMs = 10_000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(url);
      if (res.status < 500) {
        return;
      }
    } catch {
      // retry
    }
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

let resolveCalls = 0;
let bootstrapCalls = 0;
let adminCalls = 0;

// 1. Start internal API origin (distinct port from SSR server to prove HTTP_TRANSFER_CACHE_ORIGIN_MAP).
const apiServer = createServer((req, res) => {
  const url = new URL(req.url ?? '/', 'http://127.0.0.1');

  if (url.pathname.startsWith('/api/admin')) {
    adminCalls += 1;
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ leaked: true }));
    return;
  }

  // Verify cookieless & tokenless public storefront requests.
  if (url.pathname === '/api/store/v1/bootstrap' || url.pathname === '/api/store/v1/resolve') {
    assert.equal(req.headers['cookie'], undefined, 'public SSR endpoint must NOT receive Cookie');
    assert.equal(
      req.headers['x-cart-token'],
      undefined,
      'public SSR endpoint must NOT receive X-Cart-Token',
    );
  }

  if (url.pathname === '/api/store/v1/bootstrap') {
    bootstrapCalls += 1;
    res.writeHead(200, {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'public, max-age=60',
    });
    res.end(JSON.stringify(BOOTSTRAP_PAYLOAD));
    return;
  }

  if (url.pathname === '/api/store/v1/resolve') {
    resolveCalls += 1;
    const requestedPath = url.searchParams.get('path') ?? '';
    if (requestedPath === 'ancien-hoodie-slug') {
      res.writeHead(200, {
        'content-type': 'application/json; charset=utf-8',
        'cache-control': 'public, max-age=60',
      });
      res.end(
        JSON.stringify({
          kind: 'redirect',
          http_status: 301,
          redirect_to: DEMO_SLUG,
        }),
      );
      return;
    }
    if (requestedPath === 'vetements/anciennes-chaussures') {
      res.writeHead(200, {
        'content-type': 'application/json; charset=utf-8',
        'cache-control': 'public, max-age=60',
      });
      res.end(
        JSON.stringify({
          kind: 'redirect',
          http_status: 301,
          redirect_to: 'vetements/chaussures',
        }),
      );
      return;
    }
    res.writeHead(200, {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'public, max-age=60',
    });
    res.end(JSON.stringify(RESOLVE_PAYLOAD));
    return;
  }

  if (url.pathname === '/health') {
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ status: 'ok' }));
    return;
  }

  res.writeHead(404, { 'content-type': 'application/json' });
  res.end(JSON.stringify({ type: 'urn:cuppedo:error:not_found', status: 404 }));
});

const apiPort = await listenEphemeral(apiServer);

// Reserve a free ephemeral port for SSR server.
const probe = createServer();
const ssrPort = await listenEphemeral(probe);
await new Promise((r) => probe.close(r));

const internalApiOrigin = `http://127.0.0.1:${apiPort}`;
const publicSsrOrigin = `http://127.0.0.1:${ssrPort}`;

const ssrProc = spawn(process.execPath, [SSR_ENTRY], {
  env: {
    ...process.env,
    HOST: '127.0.0.1',
    PORT: String(ssrPort),
    CUPPEDO_API_INTERNAL_URL: internalApiOrigin,
    CUPPEDO_PUBLIC_ORIGIN: publicSsrOrigin,
    NG_ALLOWED_HOSTS: 'localhost,127.0.0.1,[::1]',
  },
  stdio: ['ignore', 'pipe', 'pipe'],
});

let ssrLogs = '';
ssrProc.stdout.on('data', (d) => {
  ssrLogs += d.toString();
});
ssrProc.stderr.on('data', (d) => {
  ssrLogs += d.toString();
});

try {
  await waitForServer(`${publicSsrOrigin}/health`);

  // 2. Verify allowedHosts protection against Host-header injection (using node:http so Host is sent verbatim).
  const forgedStatus = await new Promise((resolveStatus, rejectReq) => {
    const req = httpRequest(
      {
        host: '127.0.0.1',
        port: ssrPort,
        path: '/',
        method: 'GET',
        headers: { Host: 'evil.example.invalid' },
      },
      (res) => {
        res.resume();
        resolveStatus(res.statusCode ?? 0);
      },
    );
    req.on('error', rejectReq);
    req.end();
  });
  assert.equal(
    forgedStatus,
    400,
    `expected 400 Bad Request for disallowed Host header, got ${forgedStatus}`,
  );
  console.log('✓ allowedHosts rejects forged Host header with HTTP 400');

  // 2b. Security regression: path traversal via SSR proxy MUST NEVER reach /api/admin/v1/*
  for (const attackPath of [
    '/api/store/v1/../../admin/v1/orders',
    '/api/store/v1/%2e%2e/%2e%2e/admin/v1/orders',
    '/api/admin/v1/orders',
  ]) {
    const attackStatus = await new Promise((resolveStatus, rejectReq) => {
      const req = httpRequest(
        {
          host: '127.0.0.1',
          port: ssrPort,
          path: attackPath,
          method: 'GET',
        },
        (res) => {
          res.resume();
          resolveStatus(res.statusCode ?? 0);
        },
      );
      req.on('error', rejectReq);
      req.end();
    });
    assert.ok(
      attackStatus === 400 || attackStatus === 404,
      `expected 400/404 for ${attackPath}, got ${attackStatus}`,
    );
  }
  assert.equal(adminCalls, 0, 'SSR proxy MUST NEVER forward any request to /api/admin/*');
  console.log('✓ SSR proxy blocks path traversal and /api/admin/* access (0 leaked calls)');

  // 2c. Body size cap: > 1 MiB proxied POST returns 413 Payload Too Large
  const oversizedStatus = await new Promise((resolveStatus, rejectReq) => {
    const req = httpRequest(
      {
        host: '127.0.0.1',
        port: ssrPort,
        path: '/api/store/v1/cart/items',
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'content-length': String(2 * 1024 * 1024),
        },
      },
      (res) => {
        res.resume();
        resolveStatus(res.statusCode ?? 0);
      },
    );
    req.on('error', () => resolveStatus(413));
    req.write('{}');
    req.end();
  });
  assert.equal(oversizedStatus, 413, `expected 413 Payload Too Large, got ${oversizedStatus}`);
  console.log('✓ SSR proxy enforces 1 MiB request body cap (HTTP 413)');

  // 3. Direct SSR fetch of product page — verify HTML content & HTTP_TRANSFER_CACHE_ORIGIN_MAP remapping.
  resolveCalls = 0;
  bootstrapCalls = 0;

  const productUrl = `${publicSsrOrigin}/p/${DEMO_SLUG}`;
  const ssrRes = await fetch(productUrl);
  assert.equal(ssrRes.status, 200, `SSR product page returned HTTP ${ssrRes.status}`);
  assert.equal(ssrRes.headers.get('set-cookie'), null, 'SSR product page must not set cookies');

  const html = await ssrRes.text();
  assert.ok(
    html.includes('Hoodie Essentiel Cuppedo — Noir'),
    'SSR HTML must contain server-rendered product title',
  );
  assert.ok(html.includes('89.90'), 'SSR HTML must contain server-rendered product price');

  const ngStateMatch = html.match(/<script id="ng-state" type="application\/json">([\s\S]*?)<\/script>/);
  assert.ok(ngStateMatch, 'SSR HTML must embed Angular TransferState (<script id="ng-state">)');

  const ngStateRaw = ngStateMatch[1];
  const ngStateJson = JSON.parse(ngStateRaw);
  const transferKeys = Object.keys(ngStateJson);
  console.log('  TransferState keys:', transferKeys);

  assert.ok(
    !ngStateRaw.includes(`127.0.0.1:${apiPort}`),
    'TransferState MUST NOT leak internal SSR API origin (HTTP_TRANSFER_CACHE_ORIGIN_MAP must remap it)',
  );
  assert.equal(resolveCalls, 1, 'SSR render must call /resolve exactly once');
  assert.equal(bootstrapCalls, 1, 'SSR render must call /bootstrap exactly once');
  console.log('✓ SSR rendered product page & remapped TransferState keys via HTTP_TRANSFER_CACHE_ORIGIN_MAP');

  // 3b. Verify SSR returns real HTTP 301 + Location for renamed product slug and moved category path.
  const prodRedirectRes = await fetch(`${publicSsrOrigin}/p/ancien-hoodie-slug`, {
    redirect: 'manual',
  });
  assert.equal(
    prodRedirectRes.status,
    301,
    `expected HTTP 301 for renamed product slug, got ${prodRedirectRes.status}`,
  );
  assert.equal(
    prodRedirectRes.headers.get('location'),
    `/p/${DEMO_SLUG}`,
    'expected Location header for product 301 redirect',
  );
  const catRedirectRes = await fetch(`${publicSsrOrigin}/c/vetements/anciennes-chaussures`, {
    redirect: 'manual',
  });
  assert.equal(
    catRedirectRes.status,
    301,
    `expected HTTP 301 for moved category path, got ${catRedirectRes.status}`,
  );
  assert.equal(
    catRedirectRes.headers.get('location'),
    '/c/vetements/chaussures',
    'expected Location header for category 301 redirect',
  );
  console.log('✓ SSR serves HTTP 301 + Location for renamed product slugs and moved categories');

  // 4. Full client hydration in happy-dom Browser executing the compiled Angular v22 client bundles.
  resolveCalls = 0;
  bootstrapCalls = 0;

  const browser = new Browser({
    settings: {
      disableJavaScriptEvaluation: false,
      disableJavaScriptFileLoading: false,
      disableCSSFileLoading: true,
    },
  });
  const page = browser.newPage();
  const clientRequests = [];
  const origFetch = page.mainFrame.window.fetch.bind(page.mainFrame.window);
  page.mainFrame.window.fetch = (input, init) => {
    const reqUrl = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    clientRequests.push(reqUrl);
    return origFetch(input, init);
  };

  await page.goto(productUrl);
  await page.waitUntilComplete();
  // Give Angular microtasks / hydration stability a brief settle window.
  await new Promise((r) => setTimeout(r, 400));

  const hydratedText = page.mainFrame.document.body?.textContent ?? '';
  assert.ok(
    hydratedText.includes('Hoodie Essentiel Cuppedo — Noir'),
    'Hydrated DOM must keep rendered product title',
  );

  const clientResolveRequests = clientRequests.filter((u) => u.includes('/api/store/v1/resolve'));
  const clientBootstrapRequests = clientRequests.filter((u) => u.includes('/api/store/v1/bootstrap'));

  assert.equal(
    clientResolveRequests.length,
    0,
    `Expected ZERO client /resolve calls on hydration, got: ${JSON.stringify(clientResolveRequests)}`,
  );
  assert.equal(
    clientBootstrapRequests.length,
    0,
    `Expected ZERO client /bootstrap calls on hydration, got: ${JSON.stringify(clientBootstrapRequests)}`,
  );
  assert.equal(
    resolveCalls,
    1,
    `Expected exactly 1 total /resolve call (SSR only, 0 client duplicate), got ${resolveCalls}`,
  );
  assert.equal(
    bootstrapCalls,
    1,
    `Expected exactly 1 total /bootstrap call (SSR only, 0 client duplicate), got ${bootstrapCalls}`,
  );

  // 5. Run axe-core WCAG 2.1 AA accessibility audit on the hydrated storefront DOM.
  page.mainFrame.window.eval(AXE_SOURCE);
  const axeResult = await page.mainFrame.window.axe.run(page.mainFrame.document, {
    runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] },
    rules: {
      // Stylesheets are disabled in headless happy-dom smoke mode; color-contrast requires CSS layout.
      'color-contrast': { enabled: false },
    },
  });
  const violations = axeResult.violations ?? [];
  assert.equal(
    violations.length,
    0,
    `WCAG 2.1 AA axe-core violations found: ${JSON.stringify(
      violations.map((v) => ({ id: v.id, impact: v.impact, help: v.help, nodes: v.nodes.length })),
      null,
      2,
    )}`,
  );
  console.log('✓ axe-core WCAG 2.1 AA audit passed with 0 violations on hydrated SSR storefront');

  await browser.close();
  console.log('✓ Client hydration completed with ZERO duplicate /resolve and /bootstrap network calls');
  console.log('ALL SSR HYDRATION SMOKE CHECKS PASSED.');
} catch (err) {
  console.error('SSR hydration smoke test failed:', err);
  if (ssrLogs) {
    console.error('--- SSR server logs ---\n' + ssrLogs);
  }
  process.exitCode = 1;
} finally {
  ssrProc.kill('SIGTERM');
  await new Promise((r) => apiServer.close(r));
}
