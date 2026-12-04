import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { PLATFORM_ID, RESPONSE_INIT } from '@angular/core';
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

  function baseProduct(overrides: Record<string, unknown> = {}): Record<string, unknown> {
    return {
      id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b03',
      sku: 'CUP-TEST-001',
      product_type: 'simple',
      name: 'Produit test',
      slug: 'produit-test',
      path: 'produit-test',
      price: { amount: '85.00', currency: 'EUR' },
      price_display: '85.00',
      tax_included: true,
      tax_rate_percent: '20.00',
      in_stock: true,
      manage_stock: true,
      allow_backorder: false,
      is_withdrawal_excluded: false,
      ...overrides,
    };
  }

  async function renderProduct(product: Record<string, unknown>): Promise<string> {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'produit-test');
    fixture.detectChanges();
    httpMock.expectOne('/api/store/v1/resolve?path=produit-test').flush({
      kind: 'product',
      http_status: 200,
      canonical_path: 'produit-test',
      product,
    });
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture.nativeElement.textContent as string;
  }

  it('shows the degressive price table and the unit price for the selected quantity', async () => {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'produit-test');
    fixture.detectChanges();
    httpMock.expectOne('/api/store/v1/resolve?path=produit-test').flush({
      kind: 'product',
      http_status: 200,
      canonical_path: 'produit-test',
      product: baseProduct({
        price: { amount: '100.00', currency: 'EUR' },
        price_display: '100.00',
        tier_prices: [
          { min_qty: '5', unit_price: { amount: '90.00', currency: 'EUR' }, unit_price_display: '90.00' },
          { min_qty: '10', unit_price: { amount: '80.00', currency: 'EUR' }, unit_price_display: '80.00' },
        ],
      }),
    });
    await fixture.whenStable();
    fixture.detectChanges();

    const root = fixture.nativeElement as HTMLElement;
    const rows = Array.from(root.querySelectorAll('[data-testid="tier-prices"] tbody tr')).map(
      (tr) => tr.textContent?.replace(/\s+/g, ' ').trim(),
    );
    expect(rows).toEqual(['1 à 4 100.00 EUR', '5 à 9 90.00 EUR', '10 et plus 80.00 EUR']);
    const unitLine = () =>
      root.querySelector('[data-testid="qty-unit-price"]')?.textContent?.replace(/\s+/g, ' ') ?? '';
    expect(unitLine()).toContain('Prix unitaire pour 1 : 100.00 EUR TTC');
    expect(unitLine()).toContain('Dès 5 unités : 90.00 EUR');

    const qtyInput = root.querySelector('#product-qty') as HTMLInputElement;
    for (const [qty, expected] of [
      ['5', '90.00'],
      ['12', '80.00'],
    ] as const) {
      qtyInput.value = qty;
      qtyInput.dispatchEvent(new Event('input'));
      fixture.detectChanges();
      expect(unitLine()).toContain(`Prix unitaire pour ${qty} : ${expected} EUR`);
      const current = root.querySelector('[data-testid="tier-prices"] tr[aria-current="true"]');
      expect(current?.textContent).toContain(expected);
    }
    expect(unitLine()).not.toContain('Dès');
  });

  it('shows no degressive pricing block when the product has no quantity breaks', async () => {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'produit-test');
    fixture.detectChanges();
    httpMock.expectOne('/api/store/v1/resolve?path=produit-test').flush({
      kind: 'product',
      http_status: 200,
      canonical_path: 'produit-test',
      product: baseProduct({ tier_prices: [] }),
    });
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="tier-prices"]')).toBeNull();
    expect(root.querySelector('[data-testid="qty-unit-price"]')).toBeNull();
  });

  it('suppresses strikethrough and badge when Omnibus flags a fake discount', async () => {
    const text = await renderProduct(
      baseProduct({
        omnibus: {
          current_price: { amount: '85.00', currency: 'EUR' },
          current_price_display: '85.00',
          is_on_sale: true,
          reference_price: { amount: '80.00', currency: 'EUR' },
          reference_price_display: '80.00',
          show_discount_badge: false,
          discount_percent: null,
          compliance_warning: 'Badge promotionnel masqué',
        },
      }),
    );
    expect(text).toContain('85.00 EUR');
    expect(text).not.toContain('80.00');
    expect(text).not.toMatch(/-\d+%/);
    expect(text).not.toContain('Prix antérieur');
    expect(text).not.toContain('Badge promotionnel masqué');
  });

  it('shows the GPSR manufacturer and EU responsible person with their electronic addresses', async () => {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', 'produit-test');
    fixture.detectChanges();
    httpMock.expectOne('/api/store/v1/resolve?path=produit-test').flush({
      kind: 'product',
      http_status: 200,
      canonical_path: 'produit-test',
      product: baseProduct({
        gpsr_manufacturer: {
          name: 'Atelier Nord',
          address: '1 rue des Tisserands, 59000 Lille',
          email: 'securite@atelier-nord.test',
        },
        gpsr_eu_responsible: {
          name: 'Rep UE SRL',
          address: 'Rue Haute 1, 1000 Bruxelles',
          url: 'javascript:alert(1)',
        },
      }),
    });
    await fixture.whenStable();
    fixture.detectChanges();

    const root = fixture.nativeElement as HTMLElement;
    const mfr = root.querySelector('[data-testid="gpsr-manufacturer"]');
    expect(mfr?.textContent).toContain('Atelier Nord');
    expect(mfr?.querySelector('a')?.getAttribute('href')).toBe(
      'mailto:securite@atelier-nord.test',
    );
    const eu = root.querySelector('[data-testid="gpsr-eu-responsible"]');
    expect(eu?.textContent).toContain('Rep UE SRL');
    expect(eu?.textContent).toContain('Bruxelles');
    // Never render a non-http(s) URL stored in GPSR JSON as a link.
    expect(eu?.querySelector('a')).toBeNull();
  });
});

describe('ProductPageComponent (SSR statuses)', () => {
  let httpMock: HttpTestingController;
  let responseInit: ResponseInit;

  beforeEach(async () => {
    responseInit = {};
    await TestBed.configureTestingModule({
      imports: [ProductPageComponent],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        { provide: PLATFORM_ID, useValue: 'server' },
        { provide: RESPONSE_INIT, useValue: responseInit },
      ],
    }).compileComponents();
    httpMock = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    httpMock.verify();
  });

  async function render(path: string, body: object, status = 200): Promise<void> {
    const fixture = TestBed.createComponent(ProductPageComponent);
    fixture.componentRef.setInput('path', path);
    fixture.detectChanges();
    httpMock
      .expectOne(`/api/store/v1/resolve?path=${path}`)
      .flush(body, { status, statusText: status === 200 ? 'OK' : 'Not Found' });
    await fixture.whenStable();
    fixture.detectChanges();
  }

  it('answers a real 404 for an unknown product path', async () => {
    await render(
      'inconnu',
      { type: 'urn:cuppedo:error:not_found', title: 'Not Found', status: 404 },
      404,
    );
    expect(responseInit.status).toBe(404);
  });

  it('redirects to /c/ when the old slug now points to a category', async () => {
    await render('ancienne-rubrique', {
      kind: 'redirect',
      http_status: 301,
      redirect_to: 'vetements/nouvelle-rubrique',
      redirect_target_type: 'category',
    });
    expect(responseInit.status).toBe(301);
    expect((responseInit.headers as Record<string, string>)['Location']).toBe(
      '/c/vetements/nouvelle-rubrique',
    );
  });

  it('sends a category path reached through /p/ to its canonical /c/ page', async () => {
    await render('vetements', {
      kind: 'category',
      http_status: 200,
      canonical_path: 'vetements',
      category: null,
    });
    expect(responseInit.status).toBe(301);
    expect((responseInit.headers as Record<string, string>)['Location']).toBe('/c/vetements');
  });
});
