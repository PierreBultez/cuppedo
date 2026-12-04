import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { OrderDetailPageComponent } from './order-detail-page.component';

describe('OrderDetailPageComponent', () => {
  let httpMock: HttpTestingController;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [OrderDetailPageComponent],
      providers: [provideRouter([]), provideHttpClient(), provideHttpClientTesting()],
    }).compileComponents();
    httpMock = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    httpMock.verify();
  });

  it('shows Bank Transfer confirmation & Cancel actions for pending orders', async () => {
    const fixture = TestBed.createComponent(OrderDetailPageComponent);
    fixture.componentRef.setInput('id', '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c');
    fixture.detectChanges();

    const req = httpMock.expectOne('/api/admin/v1/orders/0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c');
    req.flush({
      id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c',
      order_number: 'ORD-2026-000001',
      is_guest_order: true,
      customer_email: 'alice@example.invalid',
      customer_first_name: 'Alice',
      customer_last_name: 'Martin',
      order_status: 'pending',
      payment_status: 'pending',
      fulfillment_status: 'unfulfilled',
      terms_accepted_at: '2026-06-01T10:00:00Z',
      terms_version: 'v1.0-fr',
      retention_until: '2037-01-01T00:00:00Z',
      currency_code: 'EUR',
      billing_address_snapshot: { city: 'Paris' },
      contract_snapshot: { terms_version: 'v1.0-fr' },
      tax_breakdown_snapshot: [],
      subtotal_excl_tax: { amount: '74.92', currency: 'EUR' },
      subtotal_incl_tax: { amount: '89.90', currency: 'EUR' },
      discount_amount: { amount: '0.00', currency: 'EUR' },
      shipping_excl_tax: { amount: '0.00', currency: 'EUR' },
      shipping_incl_tax: { amount: '0.00', currency: 'EUR' },
      tax_amount: { amount: '14.98', currency: 'EUR' },
      grand_total: { amount: '89.90', currency: 'EUR' },
      grand_total_display: '89.90',
      total_paid: { amount: '0.00', currency: 'EUR' },
      total_refunded: { amount: '0.00', currency: 'EUR' },
      items: [],
      payments: [],
      history: [],
      created_at: '2026-06-01T10:00:00Z',
      updated_at: '2026-06-01T10:00:00Z',
    });

    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).toContain('ORD-2026-000001');
    expect(text).toContain('Confirmer le virement bancaire');
    expect(text).toContain('Annuler la commande');
  });
});
