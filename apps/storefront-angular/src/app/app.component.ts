import { Component, inject } from '@angular/core';
import { RouterLink, RouterOutlet } from '@angular/router';
import { getStorefrontBootstrapResource } from '@gelyan/sdk-angular';

import { SearchBarComponent } from './components/search-bar.component';
import { CartStateService } from './core/cart-state.service';

@Component({
  selector: 'gelyan-root',
  imports: [RouterLink, RouterOutlet, SearchBarComponent],
  template: `
    @if ((bootstrap.hasValue() ? bootstrap.value() : undefined)?.demo_mode) {
      <div
        role="status"
        class="bg-amber-950 px-4 py-2 text-center text-sm font-medium text-amber-100"
      >
        Mode Démonstration Gelyan — Boutique fictive (aucun débit réel, aucun e-mail externe envoyé).
      </div>
    }

    <header class="border-b border-stone-200 bg-white">
      <div class="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-4 px-4 py-4">
        <a routerLink="/" class="text-xl font-bold tracking-tight text-stone-900">
          {{ (bootstrap.hasValue() ? bootstrap.value() : undefined)?.store_name ?? 'Gelyan' }}
        </a>

        <gelyan-search-bar class="order-3 w-full md:order-2 md:w-80" />

        <nav
          aria-label="Navigation principale"
          class="order-2 flex items-center gap-6 text-sm font-medium md:order-3"
        >
          <a routerLink="/" class="text-stone-700 hover:text-stone-950">Catalogue</a>
          <a
            routerLink="/cart"
            class="inline-flex items-center gap-2 rounded-lg bg-stone-900 px-3.5 py-2 text-white hover:bg-stone-800"
          >
            <span>Panier</span>
            @if (cartState.itemCount() > 0) {
              <span
                class="rounded-full bg-white px-2 py-0.5 text-xs font-semibold text-stone-900"
              >
                {{ cartState.itemCount() }}
              </span>
            }
          </a>
        </nav>
      </div>
    </header>

    <main class="mx-auto max-w-5xl px-4 py-8">
      <router-outlet />
    </main>

    <footer class="mt-16 border-t border-stone-200 bg-white">
      <div class="mx-auto max-w-5xl px-4 py-6 text-xs text-stone-600">
        <p class="font-medium text-stone-800">
          {{ (bootstrap.hasValue() ? bootstrap.value() : undefined)?.legal_entity_name ?? 'Gelyan' }}
        </p>
        <p class="mt-1">
          Garantie légale de conformité de 2 ans (art. L217-3 et suivants du Code de la consommation)
          et garantie des vices cachés (art. 1641 du Code civil). Droit de rétractation de 14 jours.
        </p>
      </div>
    </footer>
  `,
})
export class AppComponent {
  protected readonly bootstrap = getStorefrontBootstrapResource();
  protected readonly cartState = inject(CartStateService);
}
