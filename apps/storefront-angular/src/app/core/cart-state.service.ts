import { isPlatformBrowser } from '@angular/common';
import { PLATFORM_ID, Service, computed, inject, signal } from '@angular/core';
import {
  type CartDto,
  type CartResponseDto,
  CuppedoAPIService,
  type PlaceOrderRequestDto,
  type PlaceOrderResponseDto,
} from '@cuppedo/sdk-angular';
import { firstValueFrom } from 'rxjs';

import { clearStoredCartToken, writeStoredCartToken } from './api-origin';

const LAST_ORDER_STORAGE_KEY = 'cuppedo_last_order_confirmation';

function browserSessionStorage(): Storage | null {
  try {
    if (
      typeof window !== 'undefined' &&
      window.sessionStorage &&
      typeof window.sessionStorage.getItem === 'function'
    ) {
      return window.sessionStorage;
    }
  } catch {
    return null;
  }
  return null;
}

function readStoredLastOrder(): PlaceOrderResponseDto | null {
  const storage = browserSessionStorage();
  if (!storage) {
    return null;
  }
  try {
    const raw = storage.getItem(LAST_ORDER_STORAGE_KEY);
    if (!raw) {
      return null;
    }
    const parsed: unknown = JSON.parse(raw);
    if (parsed && typeof parsed === 'object' && 'order_number' in parsed && 'order_id' in parsed) {
      return parsed as PlaceOrderResponseDto;
    }
  } catch {
    return null;
  }
  return null;
}

function writeStoredLastOrder(order: PlaceOrderResponseDto): void {
  const storage = browserSessionStorage();
  if (!storage) {
    return;
  }
  try {
    storage.setItem(LAST_ORDER_STORAGE_KEY, JSON.stringify(order));
  } catch {
    // Ignore quota / privacy-mode storage errors; in-memory signal remains authoritative.
  }
}

@Service()
export class CartStateService {
  private readonly api = inject(CuppedoAPIService);
  private readonly platformId = inject(PLATFORM_ID);

  private readonly cartSignal = signal<CartDto | null>(null);
  private readonly loadingSignal = signal(false);
  private readonly lastOrderSignal = signal<PlaceOrderResponseDto | null>(
    isPlatformBrowser(this.platformId) ? readStoredLastOrder() : null,
  );

  readonly cart = this.cartSignal.asReadonly();
  readonly loading = this.loadingSignal.asReadonly();
  readonly lastOrder = this.lastOrderSignal.asReadonly();
  readonly itemCount = computed(() => {
    const current = this.cartSignal();
    if (!current) {
      return 0;
    }
    return current.items.reduce((acc, item) => acc + Number.parseInt(item.qty, 10), 0);
  });

  async loadCart(): Promise<CartDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(this.api.getCart());
      return this.applyCartResponse(response);
    } finally {
      this.loadingSignal.set(false);
    }
  }

  async addItem(productId: string, qty: number): Promise<CartDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(
        this.api.addCartItem({
          product_id: productId,
          qty: String(qty),
        }),
      );
      return this.applyCartResponse(response);
    } finally {
      this.loadingSignal.set(false);
    }
  }

  async updateItemQty(itemId: string, qty: number): Promise<CartDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(
        this.api.updateCartItem(itemId, { qty: String(qty) }),
      );
      return this.applyCartResponse(response);
    } finally {
      this.loadingSignal.set(false);
    }
  }

  async removeItem(itemId: string): Promise<CartDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(this.api.removeCartItem(itemId));
      return this.applyCartResponse(response);
    } finally {
      this.loadingSignal.set(false);
    }
  }

  async updateDestination(countryCode: string, postcode?: string): Promise<CartDto> {
    this.loadingSignal.set(true);
    try {
      const trimmedPostcode = postcode?.trim();
      const response = await firstValueFrom(
        this.api.updateCartDestination({
          country_code: countryCode.trim().toUpperCase(),
          postcode: trimmedPostcode ? trimmedPostcode : undefined,
        }),
      );
      return this.applyCartResponse(response);
    } finally {
      this.loadingSignal.set(false);
    }
  }

  async placeOrder(payload: PlaceOrderRequestDto): Promise<PlaceOrderResponseDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(this.api.placeOrder(payload));
      this.lastOrderSignal.set(response);
      this.cartSignal.set(null);
      if (isPlatformBrowser(this.platformId)) {
        writeStoredLastOrder(response);
        clearStoredCartToken();
      }
      return response;
    } finally {
      this.loadingSignal.set(false);
    }
  }

  private applyCartResponse(response: CartResponseDto): CartDto {
    if (isPlatformBrowser(this.platformId) && typeof response.cart_token === 'string' && response.cart_token.length > 0) {
      writeStoredCartToken(response.cart_token);
    }
    this.cartSignal.set(response.cart);
    return response.cart;
  }
}
