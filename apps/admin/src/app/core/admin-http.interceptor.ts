import { HttpErrorResponse, type HttpInterceptorFn } from '@angular/common/http';
import { inject } from '@angular/core';
import { Router } from '@angular/router';
import { catchError, throwError } from 'rxjs';

import { AdminAuthService } from './admin-auth.service';

/** Anti-CSRF header required on all mutating `/api/admin/v1/*` requests. */
export const GELYAN_CSRF_HEADER = 'X-Gelyan-Client';
export const GELYAN_ADMIN_CLIENT_ID = 'gelyan-admin';

/**
 * Attaches `withCredentials: true` and the mandatory `X-Gelyan-Client` anti-CSRF header
 * to every `/api/admin/` request, redirecting to `/login` if an active session expires (`401`).
 */
export const adminHttpInterceptor: HttpInterceptorFn = (req, next) => {
  if (!req.url.startsWith('/api/admin/')) {
    return next(req);
  }

  const auth = inject(AdminAuthService);
  const router = inject(Router);

  const cloned = req.clone({
    withCredentials: true,
    setHeaders: req.headers.has(GELYAN_CSRF_HEADER)
      ? {}
      : { [GELYAN_CSRF_HEADER]: GELYAN_ADMIN_CLIENT_ID },
  });

  return next(cloned).pipe(
    catchError((err: unknown) => {
      if (
        err instanceof HttpErrorResponse &&
        err.status === 401 &&
        !req.url.endsWith('/auth/login') &&
        !req.url.endsWith('/auth/me')
      ) {
        auth.clearSession();
        void router.navigate(['/login']);
      }
      return throwError(() => err);
    }),
  );
};
