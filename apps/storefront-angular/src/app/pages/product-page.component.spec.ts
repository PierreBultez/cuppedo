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
});
