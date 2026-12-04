import { type Routes } from '@angular/router';

import { adminAuthGuard, adminGuestGuard } from './core/admin-auth.guard';

export const routes: Routes = [
  {
    path: '',
    pathMatch: 'full',
    redirectTo: 'orders',
  },
  {
    path: 'login',
    canActivate: [adminGuestGuard],
    loadComponent: () =>
      import('./pages/login-page.component').then((m) => m.LoginPageComponent),
  },
  {
    path: 'orders',
    canActivate: [adminAuthGuard],
    loadComponent: () =>
      import('./pages/orders-list-page.component').then((m) => m.OrdersListPageComponent),
  },
  {
    path: 'orders/:id',
    canActivate: [adminAuthGuard],
    loadComponent: () =>
      import('./pages/order-detail-page.component').then((m) => m.OrderDetailPageComponent),
  },
  {
    path: 'settings',
    canActivate: [adminAuthGuard],
    loadComponent: () =>
      import('./pages/settings-page.component').then((m) => m.SettingsPageComponent),
  },
  {
    path: '**',
    redirectTo: 'orders',
  },
];
