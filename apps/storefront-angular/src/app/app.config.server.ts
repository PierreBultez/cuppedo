import { HTTP_TRANSFER_CACHE_ORIGIN_MAP } from '@angular/common/http';
import { type ApplicationConfig, REQUEST, inject, mergeApplicationConfig } from '@angular/core';
import { provideServerRendering, withRoutes } from '@angular/ssr';

import { appConfig } from './app.config';
import { serverRoutes } from './app.routes.server';
import { API_ORIGIN } from './core/api-origin';

const internalApiOrigin = (
  process.env['CUPPEDO_API_INTERNAL_URL'] ?? 'http://127.0.0.1:8080'
).replace(/\/+$/, '');

const fallbackPublicOrigin = (
  process.env['CUPPEDO_PUBLIC_ORIGIN'] ?? 'http://127.0.0.1:4200'
).replace(/\/+$/, '');

const serverConfig: ApplicationConfig = {
  providers: [
    provideServerRendering(withRoutes(serverRoutes)),
    {
      provide: API_ORIGIN,
      useValue: internalApiOrigin,
    },
    // Provided EXCLUSIVELY in app.config.server.ts per Angular v22 SSR specification:
    // maps the internal SSR loopback API origin to the public browser origin so HTTP Transfer Cache
    // hits on client hydration with zero duplicate `/resolve` or `/bootstrap` network calls.
    {
      provide: HTTP_TRANSFER_CACHE_ORIGIN_MAP,
      useFactory: () => {
        const request = inject(REQUEST, { optional: true });
        const publicOrigin = request ? new URL(request.url).origin : fallbackPublicOrigin;
        return {
          [internalApiOrigin]: publicOrigin,
        };
      },
    },
  ],
};

export const config = mergeApplicationConfig(appConfig, serverConfig);
