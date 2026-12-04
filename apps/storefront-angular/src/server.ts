import { createReadStream, existsSync, statSync } from 'node:fs';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { extname, join, resolve } from 'node:path';

import {
  AngularNodeAppEngine,
  createNodeRequestHandler,
  isMainModule,
  writeResponseToNodeResponse,
} from '@angular/ssr/node';

const browserDistFolder = resolve(import.meta.dirname, '../browser');
const internalApiOrigin = (
  process.env['CUPPEDO_API_INTERNAL_URL'] ?? 'http://127.0.0.1:8080'
).replace(/\/+$/, '');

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

function tryServeStaticAsset(req: IncomingMessage, res: ServerResponse): boolean {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    return false;
  }
  const urlPath = (req.url ?? '/').split('?')[0] ?? '/';
  if (urlPath === '/' || urlPath.endsWith('/')) {
    return false;
  }
  const candidate = resolve(join(browserDistFolder, urlPath));
  if (!candidate.startsWith(browserDistFolder) || !existsSync(candidate)) {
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
    'cache-control': urlPath.includes('-') ? 'public, max-age=31536000, immutable' : 'public, max-age=3600',
  });
  if (req.method === 'HEAD') {
    res.end();
  } else {
    createReadStream(candidate).pipe(res);
  }
  return true;
}

async function proxyApiRequest(req: IncomingMessage, res: ServerResponse): Promise<void> {
  const targetUrl = `${internalApiOrigin}${req.url ?? '/'}`;
  const chunks: Buffer[] = [];
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    for await (const chunk of req) {
      chunks.push(typeof chunk === 'string' ? Buffer.from(chunk) : chunk);
    }
  }

  const forwardHeaders = new Headers();
  for (const [key, value] of Object.entries(req.headers)) {
    if (
      value === undefined ||
      key === 'host' ||
      key === 'connection' ||
      key === 'content-length'
    ) {
      continue;
    }
    forwardHeaders.set(key, Array.isArray(value) ? value.join(', ') : value);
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

  // Same-origin proxy for storefront API calls (never forwards /api/admin/v1).
  if (rawUrl.startsWith('/api/store/v1/') || rawUrl === '/health') {
    await proxyApiRequest(req, res);
    return;
  }

  if (tryServeStaticAsset(req, res)) {
    return;
  }

  const response = await angularApp.handle(req);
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
