import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { ProductPageComponent } from './product-page.component';

describe('ProductPageComponent', () => {
  let httpMock: HttpTestingController;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [ProductPageComponent],
      providers: [provideRouter([]), provideHttpClient(), provideHttpClientTesting()],
    }).compileComponents();
    httpMock = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    httpMock.verify();
  });

  it('shows boolean stock availability without exposing exact inventory quantity', async () => {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'hoodie-essentiel-cuppedo-noir');
    fixture.detectChanges();

    httpMock
      .expectOne('/api/store/v1/resolve?path=hoodie-essentiel-cuppedo-noir')
      .flush({
        kind: 'product',
        http_status: 200,
        canonical_path: 'hoodie-essentiel-cuppedo-noir',
        product: {
          id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b99',
          sku: 'CUP-HOODIE-001',
          product_type: 'simple',
          name: 'Hoodie Essentiel Cuppedo — Noir',
          slug: 'hoodie-essentiel-cuppedo-noir',
          path: 'hoodie-essentiel-cuppedo-noir',
          price: { amount: '89.90', currency: 'EUR' },
          price_display: '89.90',
          tax_included: true,
          tax_rate_percent: '20.00',
          in_stock: true,
          manage_stock: true,
          allow_backorder: false,
          is_withdrawal_excluded: false,
        },
      });

    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).toContain('Hoodie Essentiel Cuppedo — Noir');
    expect(text).toContain('En stock');
    expect(text).not.toContain('disponibles');
  });

  it('displays Omnibus strikethrough reference price, discount badge, and unit price', async () => {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'chaussure-toile-ete-ecru');
    fixture.detectChanges();

    httpMock
      .expectOne('/api/store/v1/resolve?path=chaussure-toile-ete-ecru')
      .flush({
        kind: 'product',
        http_status: 200,
        canonical_path: 'chaussure-toile-ete-ecru',
        product: {
          id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b02',
          sku: 'CUP-SHOE-002',
          product_type: 'simple',
          name: 'Chaussure Toile Été — Écru',
          slug: 'chaussure-toile-ete-ecru',
          path: 'chaussure-toile-ete-ecru',
          price: { amount: '59.90', currency: 'EUR' },
          price_display: '59.90',
          tax_included: true,
          tax_rate_percent: '20.00',
          in_stock: true,
          manage_stock: true,
          allow_backorder: false,
          is_withdrawal_excluded: false,
          omnibus: {
            current_price: { amount: '59.90', currency: 'EUR' },
            current_price_display: '59.90',
            is_on_sale: true,
            reference_price: { amount: '79.90', currency: 'EUR' },
            reference_price_display: '79.90',
            show_discount_badge: true,
            discount_percent: 25,
          },
          unit_price: {
            unit_measure: 'L',
            unit_quantity: '0.500',
            unit_price: { amount: '29.80', currency: 'EUR' },
            unit_price_display: '29.80 €/L',
          },
        },
      });

    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).toContain('59.90 EUR');
    expect(text).toContain('79.90 EUR');
    expect(text).toContain('-25%');
    expect(text).toContain('29.80 €/L');
  });
});
