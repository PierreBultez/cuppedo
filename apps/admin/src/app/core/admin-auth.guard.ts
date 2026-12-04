import { inject } from '@angular/core';
import { type CanActivateFn, Router } from '@angular/router';

import { AdminAuthService } from './admin-auth.service';

/** Protects authenticated Admin routes, redirecting unauthenticated sessions to `/login`. */
export const adminAuthGuard: CanActivateFn = async () => {
  const auth = inject(AdminAuthService);
  const router = inject(Router);
  const authenticated = await auth.ensureSession();
  return authenticated ? true : router.createUrlTree(['/login']);
};

/** Prevents already-authenticated Admins from staying on `/login`. */
export const adminGuestGuard: CanActivateFn = async () => {
  const auth = inject(AdminAuthService);
  const router = inject(Router);
  const authenticated = await auth.ensureSession();
  return authenticated ? router.createUrlTree(['/orders']) : true;
};
