import { provideHttpClient, withFetch, withInterceptors } from '@angular/common/http';
import {
  type ApplicationConfig,
  inject,
  provideAppInitializer,
  provideBrowserGlobalErrorListeners,
} from '@angular/core';
import { provideRouter, Router, withComponentInputBinding } from '@angular/router';
import {
  ADMIN_NAV_ROUTES,
  type AdminNavRouteExtension,
  flattenAdminExtensions,
} from '@cuppedo/admin-sdk';

import { routes } from './app.routes';
import { adminAuthGuard } from './core/admin-auth.guard';
import { adminHttpInterceptor } from './core/admin-http.interceptor';

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideRouter(routes, withComponentInputBinding()),
    provideHttpClient(withFetch(), withInterceptors([adminHttpInterceptor])),
    provideAppInitializer(() => {
      const navGroups = inject(ADMIN_NAV_ROUTES, { optional: true }) as
        | readonly (readonly AdminNavRouteExtension[])[]
        | null;
      const customRoutes = flattenAdminExtensions(navGroups);
      if (customRoutes.length === 0) {
        return;
      }
      const router = inject(Router);
      const wildcard = router.config.filter((r) => r.path === '**');
      const base = router.config.filter((r) => r.path !== '**');
      const guardedExtRoutes = customRoutes.map((ext) => ({
        ...ext.route,
        canActivate: [adminAuthGuard, ...(ext.route.canActivate ?? [])],
      }));
      router.resetConfig([...base, ...guardedExtRoutes, ...wildcard]);
    }),
  ],
};
