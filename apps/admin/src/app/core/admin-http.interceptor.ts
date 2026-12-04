import { HttpErrorResponse, type HttpInterceptorFn } from '@angular/common/http';
import { inject } from '@angular/core';
import { Router } from '@angular/router';
import { catchError, throwError } from 'rxjs';

import { AdminAuthService } from './admin-auth.service';

/** Anti-CSRF header required on all mutating `/api/admin/v1/*` requests. */
export const CUPPEDO_CSRF_HEADER = 'X-Cuppedo-Client';
export const CUPPEDO_ADMIN_CLIENT_ID = 'cuppedo-admin';

/**
 * Attaches `withCredentials: true` and the mandatory `X-Cuppedo-Client` anti-CSRF header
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
    setHeaders: req.headers.has(CUPPEDO_CSRF_HEADER)
      ? {}
      : { [CUPPEDO_CSRF_HEADER]: CUPPEDO_ADMIN_CLIENT_ID },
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
