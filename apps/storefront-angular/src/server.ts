import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { extname, join, resolve, sep } from 'node:path';

import {
  AngularNodeAppEngine,
  createNodeRequestHandler,
  isMainModule,
  writeResponseToNodeResponse,
} from '@angular/ssr/node';

import type { SsrRequestContext } from './app/core/api-origin';
import { buildForwardedFor } from './app/core/forwarded-for';

const browserDistFolder = resolve(import.meta.dirname, '../browser');
const internalApiOrigin = (
  process.env['CUPPEDO_API_INTERNAL_URL'] ?? 'http://127.0.0.1:8080'
).replace(/\/+$/, '');
const MAX_PROXY_BODY_BYTES = 1_048_576; // 1 MiB cap for proxied storefront API payloads

/**
 * When `true`, this SSR server sits behind a trusted reverse proxy (nginx, Caddy, load balancer)
 * and the incoming `X-Forwarded-For` chain is preserved, with the direct peer appended.
 * When `false` (default: SSR is the public edge), any client-supplied `X-Forwarded-For` is
 * discarded and replaced by the real TCP peer address so shoppers can never spoof their IP.
 */
const trustIncomingForwardedFor = ['1', 'true', 'yes'].includes(
  (process.env['CUPPEDO_SSR_TRUST_FORWARDED_FOR'] ?? '').trim().toLowerCase(),
);

function forwardedForOf(req: IncomingMessage): string | undefined {
  return buildForwardedFor(
    req.headers['x-forwarded-for'],
    req.socket.remoteAddress,
    trustIncomingForwardedFor,
  );
}

const allowedHosts = (process.env['NG_ALLOWED_HOSTS'] ?? 'localhost,127.0.0.1,[::1]')
  .split(',')
  .map((host) => host.trim())
  .filter((host) => host.length > 0);

const angularApp = new AngularNodeAppEngine({ allowedHosts });

const MIME_TYPES: Record<string, string> = {
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.html': 'text/html; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.webp': 'image/webp',
  '.avif': 'image/avif',
  '.ico': 'image/x-icon',
  '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8',
};

function containsPathTraversal(rawPath: string): boolean {
  const pathOnly = rawPath.split('?')[0] ?? '/';
  // Reject raw or percent-encoded dot-segments and backslashes before URL normalization.
  if (
    pathOnly.includes('\\') ||
    /(?:^|\/)\.\.(?:\/|$)/.test(pathOnly) ||
    /%2e/i.test(pathOnly) ||
    /%2f/i.test(pathOnly) ||
    /%5c/i.test(pathOnly)
  ) {
    return true;
  }
  return false;
}

function tryServeStaticAsset(
  req: IncomingMessage,
  res: ServerResponse,
  normalizedPathname: string,
): boolean {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    return false;
  }
  if (normalizedPathname === '/' || normalizedPathname.endsWith('/')) {
    return false;
  }
  const candidate = resolve(join(browserDistFolder, normalizedPathname));
  const safePrefix = browserDistFolder.endsWith(sep) ? browserDistFolder : `${browserDistFolder}${sep}`;
  if (!candidate.startsWith(safePrefix) || !existsSync(candidate)) {
    return false;
  }
  const stat = statSync(candidate);
  if (!stat.isFile()) {
    return false;
  }
  const ext = extname(candidate).toLowerCase();
  res.writeHead(200, {
    'content-type': MIME_TYPES[ext] ?? 'application/octet-stream',
    'content-length': stat.size,
    'cache-control': normalizedPathname.includes('-')
      ? 'public, max-age=31536000, immutable'
      : 'public, max-age=3600',
  });
  if (req.method === 'HEAD') {
    res.end();
  } else {
    createReadStream(candidate).pipe(res);
  }
  return true;
}

async function proxyApiRequest(
  req: IncomingMessage,
  res: ServerResponse,
  normalizedPathAndSearch: string,
): Promise<void> {
  const contentLengthHeader = req.headers['content-length'];
  if (typeof contentLengthHeader === 'string') {
    const declaredLength = Number.parseInt(contentLengthHeader, 10);
    if (Number.isFinite(declaredLength) && declaredLength > MAX_PROXY_BODY_BYTES) {
      res.writeHead(413, { 'content-type': 'application/problem+json' });
      res.end(
        JSON.stringify({
          type: 'urn:cuppedo:error:payload_too_large',
          title: 'Payload Too Large',
          status: 413,
          detail: `request body exceeds ${MAX_PROXY_BODY_BYTES} byte limit`,
        }),
      );
      return;
    }
  }

  const targetUrl = `${internalApiOrigin}${normalizedPathAndSearch}`;
  const chunks: Buffer[] = [];
  let totalBytes = 0;
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    for await (const chunk of req) {
      const buf = typeof chunk === 'string' ? Buffer.from(chunk) : chunk;
      totalBytes += buf.length;
      if (totalBytes > MAX_PROXY_BODY_BYTES) {
        res.writeHead(413, { 'content-type': 'application/problem+json' });
        res.end(
          JSON.stringify({
            type: 'urn:cuppedo:error:payload_too_large',
            title: 'Payload Too Large',
            status: 413,
            detail: `request body exceeds ${MAX_PROXY_BODY_BYTES} byte limit`,
          }),
        );
        return;
      }
      chunks.push(buf);
    }
  }

  const forwardHeaders = new Headers();
  for (const [key, value] of Object.entries(req.headers)) {
    if (
      value === undefined ||
      key === 'host' ||
      key === 'connection' ||
      key === 'content-length' ||
      key === 'x-forwarded-for' ||
      key === 'forwarded' ||
      key === 'x-real-ip'
    ) {
      continue;
    }
    forwardHeaders.set(key, Array.isArray(value) ? value.join(', ') : value);
  }
  const forwardedFor = forwardedForOf(req);
  if (forwardedFor) {
    forwardHeaders.set('x-forwarded-for', forwardedFor);
  }

  const upstream = await fetch(targetUrl, {
    method: req.method ?? 'GET',
    headers: forwardHeaders,
    body: chunks.length > 0 ? Buffer.concat(chunks) : undefined,
  });

  const responseHeaders: Record<string, string> = {};
  upstream.headers.forEach((value, key) => {
    if (key !== 'transfer-encoding' && key !== 'connection') {
      responseHeaders[key] = value;
    }
  });

  res.writeHead(upstream.status, responseHeaders);
  const bodyBuf = Buffer.from(await upstream.arrayBuffer());
  res.end(bodyBuf);
}

async function handleNodeRequest(req: IncomingMessage, res: ServerResponse): Promise<void> {
  const rawUrl = req.url ?? '/';

  if (containsPathTraversal(rawUrl)) {
    res.writeHead(400, { 'content-type': 'application/problem+json' });
    res.end(
      JSON.stringify({
        type: 'urn:cuppedo:error:invalid_path',
        title: 'Bad Request',
        status: 400,
        detail: 'path traversal sequences are forbidden',
      }),
    );
    return;
  }

  let parsedUrl: URL;
  try {
    parsedUrl = new URL(rawUrl, 'http://cuppedo.local');
  } catch {
    res.writeHead(400, { 'content-type': 'text/plain; charset=utf-8' });
    res.end('Bad Request');
    return;
  }

  const normalizedPathname = parsedUrl.pathname;

  // Defense-in-depth: never route or proxy `/api/admin/*` through the public Storefront SSR server.
  if (normalizedPathname === '/api/admin' || normalizedPathname.startsWith('/api/admin/')) {
    res.writeHead(404, { 'content-type': 'application/problem+json' });
    res.end(
      JSON.stringify({
        type: 'urn:cuppedo:error:not_found',
        title: 'Not Found',
        status: 404,
        detail: 'admin API is not exposed on the storefront server',
      }),
    );
    return;
  }

  // Same-origin proxy strictly for normalized Storefront API paths, public `/media/*`, and `/health`.
  if (
    normalizedPathname.startsWith('/api/store/v1/') ||
    normalizedPathname === '/health' ||
    ((req.method === 'GET' || req.method === 'HEAD') && normalizedPathname.startsWith('/media/'))
  ) {
    await proxyApiRequest(req, res, `${normalizedPathname}${parsedUrl.search}`);
    return;
  }

  if (tryServeStaticAsset(req, res, normalizedPathname)) {
    return;
  }

  const response = await angularApp.handle(req, {
    clientForwardedFor: forwardedForOf(req),
  } satisfies SsrRequestContext);
  if (response) {
    await writeResponseToNodeResponse(response, res);
    return;
  }

  res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
  res.end('Not Found');
}

export const reqHandler = createNodeRequestHandler(async (req, res, next) => {
  try {
    await handleNodeRequest(req, res);
  } catch (err) {
    next(err);
  }
});

if (isMainModule(import.meta.url)) {
  const port = Number(process.env['PORT'] ?? 4200);
  const host = process.env['HOST'] ?? '127.0.0.1';
  const server = createServer((req, res) => {
    handleNodeRequest(req, res).catch((err) => {
      console.error('SSR server error:', err);
      if (!res.headersSent) {
        res.writeHead(500, { 'content-type': 'text/plain; charset=utf-8' });
      }
      res.end('Internal Server Error');
    });
  });

  server.listen(port, host, () => {
    console.log(
      `Cuppedo Angular v22 SSR server listening on http://${host}:${port} (internal API: ${internalApiOrigin})`,
    );
  });
}
