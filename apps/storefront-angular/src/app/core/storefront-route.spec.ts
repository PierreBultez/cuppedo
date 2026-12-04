import { HttpErrorResponse } from '@angular/common/http';

import {
  redirectForResolvedRoute,
  statusForResolveError,
  storefrontUrlFor,
} from './storefront-route';

describe('storefront route helpers', () => {
  it('builds page URLs from the entity kind', () => {
    expect(storefrontUrlFor('product', 'hoodie')).toBe('/p/hoodie');
    expect(storefrontUrlFor('category', '/vetements/chaussures')).toBe('/c/vetements/chaussures');
    expect(storefrontUrlFor('cms_page', 'cgv')).toBeNull();
  });

  it('follows redirects with the prefix of the TARGET entity, not of the current page', () => {
    // A moved category reached through a product URL must land on /c/...
    expect(
      redirectForResolvedRoute(
        {
          kind: 'redirect',
          http_status: 301,
          redirect_to: 'editions/vetements',
          redirect_target_type: 'category',
        },
        'product',
      ),
    ).toEqual({ status: 301, location: '/c/editions/vetements' });

    expect(
      redirectForResolvedRoute(
        {
          kind: 'redirect',
          http_status: 302,
          redirect_to: 'nouveau-hoodie',
          redirect_target_type: 'product',
        },
        'category',
      ),
    ).toEqual({ status: 302, location: '/p/nouveau-hoodie' });
  });

  it('falls back to the page kind for redirects without a target type (older APIs)', () => {
    expect(
      redirectForResolvedRoute(
        { kind: 'redirect', http_status: 301, redirect_to: 'nouveau-slug' },
        'product',
      ),
    ).toEqual({ status: 301, location: '/p/nouveau-slug' });
  });

  it('canonicalizes cross-type URLs instead of rendering a blank 200 page', () => {
    expect(
      redirectForResolvedRoute(
        { kind: 'category', http_status: 200, canonical_path: 'vetements' },
        'product',
      ),
    ).toEqual({ status: 301, location: '/c/vetements' });
    expect(
      redirectForResolvedRoute(
        { kind: 'product', http_status: 200, canonical_path: 'hoodie' },
        'category',
      ),
    ).toEqual({ status: 301, location: '/p/hoodie' });
    expect(
      redirectForResolvedRoute(
        { kind: 'product', http_status: 200, canonical_path: 'hoodie' },
        'product',
      ),
    ).toBeNull();
  });

  it('maps resolve failures to real HTTP statuses', () => {
    expect(statusForResolveError(new HttpErrorResponse({ status: 404 }))).toBe(404);
    expect(statusForResolveError(new HttpErrorResponse({ status: 503 }))).toBe(503);
    expect(statusForResolveError(new Error('network'))).toBe(503);
  });
});
