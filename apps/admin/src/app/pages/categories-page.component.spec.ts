import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { AdminAuthService } from '../core/admin-auth.service';
import { AdminScopeService } from '../core/admin-scope.service';
import { CategoriesPageComponent } from './categories-page.component';

describe('CategoriesPageComponent', () => {
  let httpMock: HttpTestingController;

  const storeId = '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b10';
  const rootId = '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b20';
  const childId = '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b21';

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [CategoriesPageComponent],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        {
          provide: AdminAuthService,
          useValue: {
            admin: signal({ role_code: 'operator' }).asReadonly(),
            canWriteCatalogSchema: () => false,
          },
        },
        {
          provide: AdminScopeService,
          useValue: {
            allStores: signal([
              {
                id: storeId,
                channel_id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b09',
                code: 'default_fr',
                name: 'Boutique France',
                locale: 'fr-FR',
                is_default: true,
                is_active: true,
              },
            ]).asReadonly(),
            activeStore: signal({
              id: storeId,
              channel_id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b09',
              code: 'default_fr',
              name: 'Boutique France',
              locale: 'fr-FR',
              is_default: true,
              is_active: true,
            }).asReadonly(),
          },
        },
      ],
    }).compileComponents();
    httpMock = TestBed.inject(HttpTestingController);
  });

  afterEach(() => {
    httpMock.verify();
  });

  it('sends only dirty fields on category PATCH and disables store root select for operator', async () => {
    const fixture = TestBed.createComponent(CategoriesPageComponent);
    fixture.detectChanges();

    httpMock.expectOne(`/api/admin/v1/categories/tree?store_id=${storeId}`).flush({
      store_id: storeId,
      root_category_id: rootId,
      roots: [
        {
          id: rootId,
          parent_id: null,
          ltree_path: '0193c9d18f5a7a329b1c4d5e6f7a8b20',
          depth: 0,
          position: 0,
          is_active: true,
          include_in_menu: true,
          is_store_root: true,
          name: 'Catalogue',
          slug: 'catalogue',
          canonical_path: null,
          product_count: 0,
          children: [
            {
              id: childId,
              parent_id: rootId,
              ltree_path: '0193c9d18f5a7a329b1c4d5e6f7a8b20.0193c9d18f5a7a329b1c4d5e6f7a8b21',
              depth: 1,
              position: 0,
              is_active: true,
              include_in_menu: true,
              is_store_root: false,
              name: 'Chaussures',
              slug: 'chaussures',
              canonical_path: 'chaussures',
              product_count: 1,
              children: [],
            },
          ],
        },
      ],
    });

    await fixture.whenStable();
    fixture.detectChanges();

    const rootSelect: HTMLSelectElement = fixture.nativeElement.querySelector('#store-root-select');
    expect(rootSelect.disabled).toBe(true);

    // Edit only the name of the selected root category
    const nameInput: HTMLInputElement = fixture.nativeElement.querySelector('#edit-cat-name');
    nameInput.value = 'Catalogue Principal';
    nameInput.dispatchEvent(new Event('input'));
    fixture.detectChanges();

    const forms = fixture.nativeElement.querySelectorAll('form');
    const editForm = forms[1] as HTMLFormElement;
    editForm.dispatchEvent(new Event('submit'));

    const patchReq = httpMock.expectOne(`/api/admin/v1/categories/${rootId}`);
    expect(patchReq.request.method).toBe('PATCH');
    expect(patchReq.request.body).toEqual({
      store_id: storeId,
      name: 'Catalogue Principal',
    });
    patchReq.flush({
      id: rootId,
      parent_id: null,
      ltree_path: '0193c9d18f5a7a329b1c4d5e6f7a8b20',
      depth: 0,
      position: 0,
      is_active: true,
      include_in_menu: true,
      name: 'Catalogue Principal',
      slug: 'catalogue',
      canonical_path: null,
    });

    await Promise.resolve();
    httpMock.expectOne(`/api/admin/v1/categories/tree?store_id=${storeId}`).flush({
      store_id: storeId,
      root_category_id: rootId,
      roots: [],
    });
    await fixture.whenStable();
  });
});
