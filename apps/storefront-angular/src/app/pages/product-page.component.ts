import { isPlatformBrowser, isPlatformServer } from '@angular/common';
import {
  Component,
  computed,
  effect,
  inject,
  input,
  PLATFORM_ID,
  RESPONSE_INIT,
  signal,
} from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { resolveStorefrontPathResource } from '@cuppedo/sdk-angular';

import { CartStateService } from '../core/cart-state.service';

@Component({
  selector: 'cup-product-page',
  imports: [RouterLink],
  template: `
    <nav aria-label="Fil d'Ariane" class="mb-6 text-sm text-stone-600">
      <a routerLink="/" class="hover:underline">Accueil</a>
      <span aria-hidden="true" class="mx-2">/</span>
      <span class="text-stone-900">{{ resolved.value()?.product?.name ?? path() }}</span>
    </nav>

    @if (resolved.isLoading()) {
      <p role="status" class="text-sm text-stone-500">Chargement de la fiche produit…</p>
    } @else if (resolved.error()) {
      <div
        role="alert"
        class="rounded-lg border border-red-200 bg-red-50 p-4 text-sm text-red-900"
      >
        Produit introuvable pour le chemin « {{ path() }} ».
      </div>
    } @else if (resolved.value()?.product; as product) {
      <article class="rounded-2xl border border-stone-200 bg-white p-8 shadow-xs">
        <div class="flex flex-col gap-8 md:flex-row md:justify-between">
          <div class="max-w-2xl flex-1">
            @if (product.media && product.media.length > 0) {
              <div class="mb-6 grid grid-cols-1 gap-3 sm:grid-cols-2">
                @for (item of product.media; track item.id) {
                  <img
                    [src]="item.url"
                    [alt]="altTextFor(item.alt_i18n, product.name)"
                    class="max-h-80 w-full rounded-xl border border-stone-200 object-cover"
                  />
                }
              </div>
            }

            <p class="text-xs font-semibold uppercase tracking-wider text-stone-500">
              SKU {{ product.sku }}
            </p>
            <h1 class="mt-1 text-3xl font-bold tracking-tight text-stone-950">
              {{ product.name }}
            </h1>
            @if (product.short_description) {
              <p class="mt-3 text-base text-stone-700">{{ product.short_description }}</p>
            }
            @if (product.description) {
              <p class="mt-4 text-sm leading-relaxed text-stone-600">{{ product.description }}</p>
            }

            @if (product.is_withdrawal_excluded && product.withdrawal_exclusion_reason) {
              <p
                class="mt-4 rounded-lg border border-amber-200 bg-amber-50 p-3 text-xs text-amber-950"
              >
                Exception au droit de rétractation (art. L221-28) :
                {{ product.withdrawal_exclusion_reason }}
              </p>
            }

            @if (product.gpsr_manufacturer) {
              <div class="mt-6 rounded-lg border border-stone-200 bg-stone-50 p-4 text-xs text-stone-700">
                <p class="font-semibold text-stone-900">Sécurité produit (GPSR — Règl. UE 2023/988)</p>
                <p class="mt-1">
                  Fabricant : {{ $any(product.gpsr_manufacturer).name }} —
                  {{ $any(product.gpsr_manufacturer).address }}
                </p>
                @if (product.gpsr_safety_warnings_i18n && $any(product.gpsr_safety_warnings_i18n).fr) {
                  <p class="mt-1 text-stone-600">
                    Consignes : {{ $any(product.gpsr_safety_warnings_i18n).fr }}
                  </p>
                }
              </div>
            }
          </div>

          <aside
            class="flex w-full flex-col gap-4 rounded-xl border border-stone-200 bg-stone-50 p-6 md:w-80"
          >
            <div>
              <div class="flex flex-wrap items-baseline gap-2">
                <p class="text-2xl font-bold text-stone-950">
                  {{ product.price_display }} {{ product.price.currency }}
                </p>
                @if (
                  product.omnibus?.show_discount_badge &&
                  product.omnibus?.reference_price_display
                ) {
                  <span
                    class="text-sm text-stone-500 line-through"
                    title="Prix le plus bas des 30 derniers jours (directive Omnibus)"
                  >
                    {{ product.omnibus?.reference_price_display }} {{ product.price.currency }}
                  </span>
                  @if (product.omnibus?.discount_percent) {
                    <span
                      class="rounded bg-emerald-100 px-2 py-0.5 text-xs font-semibold text-emerald-900"
                    >
                      -{{ product.omnibus?.discount_percent }}%
                    </span>
                  }
                }
              </div>

              @if (
                product.omnibus?.show_discount_badge &&
                product.omnibus?.reference_price_display
              ) {
                <p class="mt-1 text-xs text-stone-600">
                  Prix antérieur (30 j.) : {{ product.omnibus?.reference_price_display }}
                  {{ product.price.currency }}
                </p>
              }

              @if (product.unit_price) {
                <p class="mt-1 text-xs font-medium text-stone-700">
                  Soit {{ product.unit_price.unit_price_display }}
                </p>
              }

              <p class="mt-1 text-xs text-stone-600">
                {{ product.tax_included ? 'Prix TTC' : 'Prix HT' }} (TVA {{ product.tax_rate_percent }} %)
              </p>
              <p class="mt-2 text-sm font-medium text-emerald-800">
                @if (product.in_stock) {
                  En stock
                } @else {
                  Actuellement indisponible
                }
              </p>
            </div>

            <div class="flex items-center gap-3">
              <label for="product-qty" class="text-sm font-medium text-stone-700">Quantité</label>
              <input
                id="product-qty"
                type="number"
                min="1"
                max="99"
                [value]="qty()"
                (input)="onQtyInput($event)"
                class="w-20 rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-sm text-stone-900"
              />
            </div>

            <button
              type="button"
              [disabled]="!product.in_stock || adding()"
              (click)="addToCart(product.id)"
              class="w-full rounded-lg bg-stone-900 px-4 py-3 text-sm font-semibold text-white hover:bg-stone-800 disabled:cursor-not-allowed disabled:bg-stone-400"
            >
              {{ adding() ? 'Ajout en cours…' : 'Ajouter au panier' }}
            </button>

            @if (feedback()) {
              <p role="status" aria-live="polite" class="text-xs font-medium text-emerald-800">
                {{ feedback() }}
              </p>
            }
            @if (errorMsg()) {
              <p role="alert" class="text-xs font-medium text-red-700">
                {{ errorMsg() }}
              </p>
            }
          </aside>
        </div>
      </article>
    }
  `,
})
export class ProductPageComponent {
  readonly path = input.required<string>();

  private readonly cartState = inject(CartStateService);
  private readonly router = inject(Router);
  private readonly platformId = inject(PLATFORM_ID);
  private readonly responseInit = inject(RESPONSE_INIT, { optional: true });

  protected readonly resolveParams = computed(() => ({ path: this.path() }));
  protected readonly resolved = resolveStorefrontPathResource(this.resolveParams);

  protected readonly qty = signal(1);
  protected readonly adding = signal(false);
  protected readonly feedback = signal<string | null>(null);
  protected readonly errorMsg = signal<string | null>(null);

  constructor() {
    effect(() => {
      const value = this.resolved.value();
      if (value?.kind === 'redirect' && value.redirect_to) {
        const target = `/p/${value.redirect_to.replace(/^\/+/, '')}`;
        if (isPlatformServer(this.platformId) && this.responseInit) {
          this.responseInit.status = value.http_status === 302 ? 302 : 301;
          this.responseInit.headers = {
            ...(this.responseInit.headers as Record<string, string> | undefined),
            Location: target,
          };
        } else if (isPlatformBrowser(this.platformId)) {
          void this.router.navigateByUrl(target, { replaceUrl: true });
        }
      }
    });
  }

  protected altTextFor(altI18n: unknown, fallback: string): string {
    if (altI18n && typeof altI18n === 'object') {
      const obj = altI18n as Record<string, unknown>;
      if (typeof obj['fr'] === 'string' && obj['fr'].trim().length > 0) {
        return obj['fr'];
      }
      if (typeof obj['en'] === 'string' && obj['en'].trim().length > 0) {
        return obj['en'];
      }
    }
    return fallback;
  }

  protected onQtyInput(event: Event): void {
    const raw = (event.target as HTMLInputElement).value;
    const parsed = Number.parseInt(raw, 10);
    this.qty.set(Number.isFinite(parsed) && parsed >= 1 ? parsed : 1);
  }

  protected async addToCart(productId: string): Promise<void> {
    this.adding.set(true);
    this.errorMsg.set(null);
    this.feedback.set(null);
    try {
      await this.cartState.addItem(productId, this.qty());
      this.feedback.set('Produit ajouté au panier.');
      await this.router.navigate(['/cart']);
    } catch {
      this.errorMsg.set("Impossible d'ajouter ce produit au panier.");
    } finally {
      this.adding.set(false);
    }
  }
}
