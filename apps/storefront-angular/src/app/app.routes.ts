import { type Routes } from '@angular/router';

export const routes: Routes = [
  {
    path: '',
    loadComponent: () => import('./pages/home.component').then((m) => m.HomeComponent),
  },
  {
    path: 'p/:path',
    loadComponent: () =>
      import('./pages/product-page.component').then((m) => m.ProductPageComponent),
  },
  {
    path: 'c',
    children: [
      {
        path: '**',
        loadComponent: () =>
          import('./pages/category-page.component').then((m) => m.CategoryPageComponent),
      },
    ],
  },
  {
    path: 'cart',
    loadComponent: () => import('./pages/cart-page.component').then((m) => m.CartPageComponent),
  },
  {
    path: 'checkout',
    loadComponent: () =>
      import('./pages/checkout-page.component').then((m) => m.CheckoutPageComponent),
  },
  {
    path: 'order-confirmation',
    loadComponent: () =>
      import('./pages/order-confirmation-page.component').then(
        (m) => m.OrderConfirmationPageComponent,
      ),
  },
  {
    path: '**',
    redirectTo: '',
  },
];
