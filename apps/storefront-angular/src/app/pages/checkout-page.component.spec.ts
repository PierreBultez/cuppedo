import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { CheckoutPageComponent } from './checkout-page.component';

describe('CheckoutPageComponent (Art. L221-14)', () => {
  let httpMock: HttpTestingController;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [CheckoutPageComponent],
      providers: [provideRouter([]), provideHttpClient(), provideHttpClientTesting()],
    }).compileComponents();
    httpMock = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    httpMock.verify();
  });

  it('renders exact French legal submit button wording and requires CGV acceptance', async () => {
    const fixture = TestBed.createComponent(CheckoutPageComponent);
    fixture.detectChanges();

    const cartReq = httpMock.expectOne('/api/store/v1/cart');
    cartReq.flush({
      cart_token: 'tok-1',
      cart: {
        id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c',
        channel_id: 'c1',
        store_id: 's1',
        status: 'active',
        currency_code: 'EUR',
        currency_minor_units: 2,
        is_vat_exempt: false,
        items: [
          {
            id: 'i1',
            product_id: 'p1',
            sku: 'CUP-HOODIE-001',
            product_name: 'Hoodie Essentiel Cuppedo — Noir',
            slug: 'hoodie-essentiel-cuppedo-noir',
            qty: '1',
            custom_options: {},
            unit_price_excl_tax: { amount: '74.92', currency: 'EUR' },
            unit_price_incl_tax: { amount: '89.90', currency: 'EUR' },
            tax_rate_percent: '20.00',
            row_discount_amount: { amount: '0.00', currency: 'EUR' },
            row_tax_amount: { amount: '14.98', currency: 'EUR' },
            row_total_excl_tax: { amount: '74.92', currency: 'EUR' },
            row_total_incl_tax: { amount: '89.90', currency: 'EUR' },
          },
        ],
        subtotal_excl_tax: { amount: '74.92', currency: 'EUR' },
        subtotal_incl_tax: { amount: '89.90', currency: 'EUR' },
        discount_amount: { amount: '0.00', currency: 'EUR' },
        shipping_excl_tax: { amount: '0.00', currency: 'EUR' },
        shipping_incl_tax: { amount: '0.00', currency: 'EUR' },
        tax_amount: { amount: '14.98', currency: 'EUR' },
        grand_total: { amount: '89.90', currency: 'EUR' },
        grand_total_display: '89.90',
        tax_breakdown: [],
        expires_at: '2026-12-31T00:00:00Z',
      },
    });

    await fixture.whenStable();
    fixture.detectChanges();

    const submitBtn = fixture.nativeElement.querySelector(
      'button[type="submit"]',
    ) as HTMLButtonElement | null;
    expect(submitBtn).not.toBeNull();
    expect(submitBtn?.textContent?.trim()).toBe('Commande avec obligation de paiement');
    expect(submitBtn?.disabled).toBe(true);
  });
});
