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

@Service()
export class CartStateService {
  private readonly api = inject(CuppedoAPIService);
  private readonly platformId = inject(PLATFORM_ID);

  private readonly cartSignal = signal<CartDto | null>(null);
  private readonly loadingSignal = signal(false);
  private readonly lastOrderSignal = signal<PlaceOrderResponseDto | null>(null);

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

  async placeOrder(payload: PlaceOrderRequestDto): Promise<PlaceOrderResponseDto> {
    this.loadingSignal.set(true);
    try {
      const response = await firstValueFrom(this.api.placeOrder(payload));
      this.lastOrderSignal.set(response);
      this.cartSignal.set(null);
      if (isPlatformBrowser(this.platformId)) {
        clearStoredCartToken();
      }
      return response;
    } finally {
      this.loadingSignal.set(false);
    }
  }

  private applyCartResponse(response: CartResponseDto): CartDto {
    if (isPlatformBrowser(this.platformId) && response.cart_token) {
      writeStoredCartToken(response.cart_token);
    }
    this.cartSignal.set(response.cart);
    return response.cart;
  }
}
