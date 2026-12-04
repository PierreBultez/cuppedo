import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { CheckoutPageComponent } from './checkout-page.component';

function makeCart(
  destinationCountry: string,
  grandTotal: string,
  taxAmount: string,
  exemptionMention?: string,
) {
  return {
    cart_token: 'tok-1',
    cart: {
      id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b9c',
      channel_id: 'c1',
      store_id: 's1',
      status: 'active',
      currency_code: 'EUR',
      currency_minor_units: 2,
      destination_country: destinationCountry,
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
          unit_price_incl_tax: { amount: grandTotal, currency: 'EUR' },
          tax_rate_percent: taxAmount === '0.00' ? '0.00' : '20.00',
          row_discount_amount: { amount: '0.00', currency: 'EUR' },
          row_tax_amount: { amount: taxAmount, currency: 'EUR' },
          row_total_excl_tax: { amount: '74.92', currency: 'EUR' },
          row_total_incl_tax: { amount: grandTotal, currency: 'EUR' },
        },
      ],
      subtotal_excl_tax: { amount: '74.92', currency: 'EUR' },
      subtotal_incl_tax: { amount: grandTotal, currency: 'EUR' },
      discount_amount: { amount: '0.00', currency: 'EUR' },
      shipping_excl_tax: { amount: '0.00', currency: 'EUR' },
      shipping_incl_tax: { amount: '0.00', currency: 'EUR' },
      tax_amount: { amount: taxAmount, currency: 'EUR' },
      grand_total: { amount: grandTotal, currency: 'EUR' },
      grand_total_display: grandTotal,
      tax_breakdown: exemptionMention
        ? [
            {
              vat_category_code: 'G',
              rate: '0.0000',
              name: 'Exportation hors UE / DOM',
              taxable_amount: '74.92',
              vat_amount: '0.00',
              gross_total: '74.92',
              exemption_reason_code: 'VATEX-EU-G',
              exemption_mention: exemptionMention,
            },
          ]
        : [],
      expires_at: '2026-12-31T00:00:00Z',
    },
  };
}

const BOOTSTRAP_RESPONSE = {
  store_id: 's1',
  store_code: 'default_fr',
  store_name: 'Boutique France',
  locale: 'fr-FR',
  channel_id: 'c1',
  channel_code: 'default',
  currency_code: 'EUR',
  currency_symbol: '€',
  currency_minor_units: 2,
  default_country: 'FR',
  default_tax_included: true,
  legal_entity_name: 'Cuppedo',
  is_vat_exempt: false,
  demo_mode: true,
  featured_products: [],
  countries: [
    { code: 'FR', name_fr: 'France', name_en: 'France', is_eu_vat_territory: true },
    { code: 'GP', name_fr: 'Guadeloupe', name_en: 'Guadeloupe', is_eu_vat_territory: false },
    { code: 'US', name_fr: 'États-Unis', name_en: 'United States', is_eu_vat_territory: false },
  ],
};

describe('CheckoutPageComponent (Art. L221-14 & DOM/export destination)', () => {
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

  it('renders country select dropdown, exact French legal submit button wording, and requires CGV acceptance', async () => {
    const fixture = TestBed.createComponent(CheckoutPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/store/v1/bootstrap').flush(BOOTSTRAP_RESPONSE);
    httpMock.expectOne('/api/store/v1/cart').flush(makeCart('FR', '89.90', '14.98'));

    await fixture.whenStable();
    fixture.detectChanges();

    const countrySelect = fixture.nativeElement.querySelector(
      'select#country',
    ) as HTMLSelectElement | null;
    expect(countrySelect).not.toBeNull();
    expect(countrySelect?.options.length).toBe(3);

    const submitBtn = fixture.nativeElement.querySelector(
      'button[type="submit"]',
    ) as HTMLButtonElement | null;
    expect(submitBtn).not.toBeNull();
    expect(submitBtn?.textContent?.trim()).toBe('Commande avec obligation de paiement');
    expect(submitBtn?.disabled).toBe(true);
  });

  it('recalculates cart via PATCH /cart/destination when selecting DOM destination GP', async () => {
    const fixture = TestBed.createComponent(CheckoutPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/store/v1/bootstrap').flush(BOOTSTRAP_RESPONSE);
    httpMock.expectOne('/api/store/v1/cart').flush(makeCart('FR', '89.90', '14.98'));

    await fixture.whenStable();
    fixture.detectChanges();

    const countrySelect = fixture.nativeElement.querySelector(
      'select#country',
    ) as HTMLSelectElement;
    countrySelect.value = 'GP';
    countrySelect.dispatchEvent(new Event('change'));
    countrySelect.dispatchEvent(new Event('input'));
    fixture.detectChanges();
    await Promise.resolve();

    const destReq = httpMock.expectOne('/api/store/v1/cart/destination');
    expect(destReq.request.method).toBe('PATCH');
    expect(destReq.request.body).toEqual({ country_code: 'GP', postcode: undefined });
    destReq.flush(
      makeCart('GP', '74.92', '0.00', 'Exonération de TVA, art. 262 I du CGI'),
    );

    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).toContain('74.92 EUR');
    expect(text).toContain('Exonération de TVA, art. 262 I du CGI');
  });
});
