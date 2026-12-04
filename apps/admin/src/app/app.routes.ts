import { type Routes } from '@angular/router';

export const routes: Routes = [
  {
    path: '',
    pathMatch: 'full',
    redirectTo: 'orders',
  },
  {
    path: 'orders',
    loadComponent: () =>
      import('./pages/orders-list-page.component').then((m) => m.OrdersListPageComponent),
  },
  {
    path: 'orders/:id',
    loadComponent: () =>
      import('./pages/order-detail-page.component').then((m) => m.OrderDetailPageComponent),
  },
  {
    path: '**',
    redirectTo: 'orders',
  },
];
