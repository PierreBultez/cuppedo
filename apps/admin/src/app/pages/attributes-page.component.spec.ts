import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { AdminAuthService } from '../core/admin-auth.service';
import { AttributesPageComponent } from './attributes-page.component';

describe('AttributesPageComponent', () => {
  let httpMock: HttpTestingController;

  function configureWithRole(roleCode: 'super_admin' | 'operator') {
    const adminSig = signal({
      id: '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b01',
      email: roleCode === 'operator' ? 'ops@cuppedo.local' : 'owner@cuppedo.local',
      first_name: 'Test',
      last_name: 'Admin',
      role_code: roleCode,
      locale: 'fr-FR',
    });

    return TestBed.configureTestingModule({
      imports: [AttributesPageComponent],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        {
          provide: AdminAuthService,
          useValue: {
            admin: adminSig.asReadonly(),
            isAuthenticated: () => true,
            canWriteCatalogSchema: () => roleCode !== 'operator',
          },
        },
      ],
    }).compileComponents();
  }

  afterEach(() => {
    httpMock.verify();
  });

  it('shows Option A read-only banner and disables schema controls for operator', async () => {
    await configureWithRole('operator');
    httpMock = TestBed.inject(HttpTestingController);

    const fixture = TestBed.createComponent(AttributesPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/attributes').flush({ items: [] });
    httpMock.expectOne('/api/admin/v1/attribute-sets').flush({ items: [] });
    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).toContain('Mode lecture seule');
    const codeInput: HTMLInputElement = fixture.nativeElement.querySelector('#new-attr-code');
    expect(codeInput.disabled).toBe(true);
  });

  it('enables attribute creation controls for super_admin', async () => {
    await configureWithRole('super_admin');
    httpMock = TestBed.inject(HttpTestingController);

    const fixture = TestBed.createComponent(AttributesPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/attributes').flush({ items: [] });
    httpMock.expectOne('/api/admin/v1/attribute-sets').flush({ items: [] });
    await fixture.whenStable();
    fixture.detectChanges();

    const text = fixture.nativeElement.textContent as string;
    expect(text).not.toContain('Mode lecture seule');
    const codeInput: HTMLInputElement = fixture.nativeElement.querySelector('#new-attr-code');
    expect(codeInput.disabled).toBe(false);
  });
});
