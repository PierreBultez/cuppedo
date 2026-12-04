import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { PLATFORM_ID, RESPONSE_INIT } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { ActivatedRoute, provideRouter, UrlSegment } from '@angular/router';
import { of } from 'rxjs';

import { CategoryPageComponent } from './category-page.component';

function setupServerRender(segments: string[]): { responseInit: ResponseInit } {
  const responseInit: ResponseInit = {};
  TestBed.configureTestingModule({
    imports: [CategoryPageComponent],
    providers: [
      provideRouter([]),
      provideHttpClient(),
      provideHttpClientTesting(),
      { provide: PLATFORM_ID, useValue: 'server' },
      { provide: RESPONSE_INIT, useValue: responseInit },
      {
        provide: ActivatedRoute,
        useValue: { url: of(segments.map((s) => new UrlSegment(s, {}))) },
      },
    ],
  });
  return { responseInit };
}

describe('CategoryPageComponent (SSR statuses)', () => {
  afterEach(() => {
    TestBed.inject(HttpTestingController).verify();
  });

  async function render(segments: string[], flush: (mock: HttpTestingController) => void) {
    const fixture = TestBed.createComponent(CategoryPageComponent);
    fixture.detectChanges();
    flush(TestBed.inject(HttpTestingController));
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  it('answers a real 404 (not a soft-404 200) for an unknown category path', async () => {
    const { responseInit } = setupServerRender(['inconnue']);
    const fixture = await render(['inconnue'], (mock) =>
      mock
        .expectOne('/api/store/v1/resolve?path=inconnue')
        .flush(
          { type: 'urn:cuppedo:error:not_found', title: 'Not Found', status: 404 },
          { status: 404, statusText: 'Not Found' },
        ),
    );
    expect(responseInit.status).toBe(404);
    expect(fixture.nativeElement.textContent).toContain('Catégorie introuvable');
  });

  it('redirects a moved category with 301 + Location on the /c/ prefix', async () => {
    const { responseInit } = setupServerRender(['vetements', 'chaussures']);
    await render(['vetements', 'chaussures'], (mock) =>
      mock.expectOne('/api/store/v1/resolve?path=vetements/chaussures').flush({
        kind: 'redirect',
        http_status: 301,
        redirect_to: 'editions/vetements/chaussures',
        redirect_target_type: 'category',
      }),
    );
    expect(responseInit.status).toBe(301);
    expect((responseInit.headers as Record<string, string>)['Location']).toBe(
      '/c/editions/vetements/chaussures',
    );
  });

  it('sends a product path reached through /c/ to its canonical /p/ page', async () => {
    const { responseInit } = setupServerRender(['hoodie']);
    await render(['hoodie'], (mock) =>
      mock.expectOne('/api/store/v1/resolve?path=hoodie').flush({
        kind: 'product',
        http_status: 200,
        canonical_path: 'hoodie',
        product: null,
      }),
    );
    expect(responseInit.status).toBe(301);
    expect((responseInit.headers as Record<string, string>)['Location']).toBe('/p/hoodie');
  });
});
