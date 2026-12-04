import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';

import { AdminAuthService } from '../core/admin-auth.service';
import { AdminScopeService } from '../core/admin-scope.service';
import { SettingsPageComponent } from './settings-page.component';

const MOCK_SCHEMA = {
  sections: [
    {
      module_id: 'bank_transfer',
      section_id: 'settings',
      label: 'Bank Transfer',
      description: 'Offline SEPA/wire bank transfer.',
      scope_level: 'channel',
      fields: [
        {
          path: 'enabled',
          label: 'Enabled',
          field_type: 'boolean',
          required: false,
          default_value: true,
        },
        {
          path: 'expiration_days',
          label: 'Expiration Window (Days)',
          field_type: 'integer',
          required: true,
          default_value: 7,
          min: 1,
          max: 30,
        },
      ],
    },
    {
      module_id: 'search_meilisearch',
      section_id: 'connection',
      label: 'Meilisearch Connection',
      description: 'Native Meilisearch Community Edition.',
      scope_level: 'global',
      fields: [
        {
          path: 'base_url',
          label: 'Base URL',
          field_type: 'text',
          required: true,
          default_value: 'http://127.0.0.1:7700',
        },
        {
          path: 'api_key',
          label: 'API Key',
          field_type: 'secret',
          required: false,
        },
      ],
    },
  ],
};

describe('SettingsPageComponent (Declarative Signal Forms renderer)', () => {
  let httpMock: HttpTestingController;
  let scopeService: AdminScopeService;
  const adminSignal = signal<{ role_code: string } | null>({ role_code: 'super_admin' });

  beforeEach(async () => {
    adminSignal.set({ role_code: 'super_admin' });
    await TestBed.configureTestingModule({
      imports: [SettingsPageComponent],
      providers: [
        provideRouter([]),
        provideHttpClient(),
        provideHttpClientTesting(),
        { provide: AdminAuthService, useValue: { admin: adminSignal } },
      ],
    }).compileComponents();

    httpMock = TestBed.inject(HttpTestingController);
    scopeService = TestBed.inject(AdminScopeService);
  });

  afterEach(() => {
    httpMock.verify();
  });

  it('renders declarative module schemas, masks secrets, and submits PUT /config/values', async () => {
    const fixture = TestBed.createComponent(SettingsPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/config/schema').flush(MOCK_SCHEMA);
    httpMock.expectOne('/api/admin/v1/config/values?scope_type=global').flush({
      scope_type: 'global',
      values: [
        {
          module_id: 'bank_transfer',
          path: 'enabled',
          field_type: 'boolean',
          value: true,
          is_secret: false,
          secret_configured: false,
          source: 'default',
          is_inherited: true,
        },
        {
          module_id: 'bank_transfer',
          path: 'expiration_days',
          field_type: 'integer',
          value: 7,
          is_secret: false,
          secret_configured: false,
          source: 'default',
          is_inherited: true,
        },
        {
          module_id: 'search_meilisearch',
          path: 'base_url',
          field_type: 'text',
          value: 'http://127.0.0.1:7700',
          is_secret: false,
          secret_configured: false,
          source: 'global',
          is_inherited: false,
        },
        {
          module_id: 'search_meilisearch',
          path: 'api_key',
          field_type: 'secret',
          is_secret: true,
          secret_configured: true,
          source: 'global',
          is_inherited: false,
        },
      ],
    });

    await fixture.whenStable();
    fixture.detectChanges();

    const el = fixture.nativeElement as HTMLElement;
    expect(el.textContent).toContain('Bank Transfer');
    expect(el.textContent).toContain('Meilisearch Connection');

    const secretBadge = el.querySelector('[data-testid="secret-badge-search_meilisearch-api_key"]');
    expect(secretBadge?.textContent?.trim()).toBe('Secret configuré');

    const secretInput = el.querySelector(
      '#cfg-search_meilisearch\\:\\:api_key',
    ) as HTMLInputElement | null;
    expect(secretInput).not.toBeNull();
    expect(secretInput?.type).toBe('password');
    expect(secretInput?.value).toBe('');

    // Change expiration_days to 14 while leaving api_key empty (should preserve existing secret)
    const expInput = el.querySelector(
      '#cfg-bank_transfer\\:\\:expiration_days',
    ) as HTMLInputElement;
    expInput.value = '14';
    expInput.dispatchEvent(new Event('input'));
    fixture.detectChanges();

    const formEl = el.querySelector('form') as HTMLFormElement;
    formEl.dispatchEvent(new Event('submit'));
    fixture.detectChanges();

    const putReq = httpMock.expectOne('/api/admin/v1/config/values');
    expect(putReq.request.method).toBe('PUT');
    expect(putReq.request.body.scope_type).toBe('global');

    const updates = putReq.request.body.updates as Array<{
      module_id: string;
      path: string;
      value?: unknown;
    }>;
    const expUpdate = updates.find(
      (u) => u.module_id === 'bank_transfer' && u.path === 'expiration_days',
    );
    expect(expUpdate?.value).toBe(14);

    // Untouched fields (defaults or global values) MUST NOT be persisted on save.
    expect(updates).toHaveLength(1);

    // Unchanged empty secret MUST NOT be sent in updates payload!
    const secretUpdate = updates.find(
      (u) => u.module_id === 'search_meilisearch' && u.path === 'api_key',
    );
    expect(secretUpdate).toBeUndefined();

    putReq.flush({ scope_type: 'global', values: [] });
    await Promise.resolve();
    fixture.detectChanges();
    // Flush reload triggered after save
    httpMock.expectOne('/api/admin/v1/config/values?scope_type=global').flush({
      scope_type: 'global',
      values: [],
    });

    await fixture.whenStable();
    fixture.detectChanges();
    expect(el.textContent).toContain('Paramètres enregistrés');
  });

  it('reloads config values on scope switch and marks global-only sections read-only on channel scope', async () => {
    const channelId = '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b02';
    const loadPromise = scopeService.loadScopes();
    httpMock.expectOne('/api/admin/v1/scopes').flush({
      channels: [
        {
          id: channelId,
          code: 'default',
          name: 'Canal France',
          base_currency: 'EUR',
          default_country: 'FR',
          is_active: true,
          stores: [],
        },
      ],
    });
    await loadPromise;

    scopeService.selectScopeKey(`channel:${channelId}`);

    const fixture = TestBed.createComponent(SettingsPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/config/schema').flush(MOCK_SCHEMA);
    httpMock
      .expectOne(`/api/admin/v1/config/values?scope_type=channel&scope_id=${channelId}`)
      .flush({
        scope_type: 'channel',
        scope_id: channelId,
        values: [
          {
            module_id: 'bank_transfer',
            path: 'expiration_days',
            field_type: 'integer',
            value: 7,
            is_secret: false,
            secret_configured: false,
            source: 'global',
            is_inherited: true,
          },
          {
            module_id: 'search_meilisearch',
            path: 'base_url',
            field_type: 'text',
            value: 'http://127.0.0.1:7700',
            is_secret: false,
            secret_configured: false,
            source: 'global',
            is_inherited: true,
          },
        ],
      });

    await fixture.whenStable();
    fixture.detectChanges();

    const el = fixture.nativeElement as HTMLElement;
    expect(el.textContent).toContain('Lecture seule sur le scope channel');
    const sourceBadge = el.querySelector('[data-testid="source-bank_transfer-expiration_days"]');
    expect(sourceBadge?.textContent?.trim()).toBe('Hérité de Global');
  });
  it('renders configuration read-only for the operator role', async () => {
    adminSignal.set({ role_code: 'operator' });
    const fixture = TestBed.createComponent(SettingsPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/config/schema').flush(MOCK_SCHEMA);
    httpMock
      .expectOne('/api/admin/v1/config/values?scope_type=global')
      .flush({ scope_type: 'global', values: [] });
    await fixture.whenStable();
    fixture.detectChanges();

    const el: HTMLElement = fixture.nativeElement;
    expect(el.querySelector('[data-testid="settings-read-only"]')).not.toBeNull();
    const submit = el.querySelector<HTMLButtonElement>('button[type="submit"]');
    expect(submit?.disabled).toBe(true);
    const expInput = el.querySelector<HTMLInputElement>('#cfg-bank_transfer\\:\\:expiration_days');
    expect(expInput?.disabled).toBe(true);
    const enabledInput = el.querySelector<HTMLInputElement>('#cfg-bank_transfer\\:\\:enabled');
    expect(enabledInput?.disabled).toBe(true);
  });

  it('does not call the API when nothing changed', async () => {
    const fixture = TestBed.createComponent(SettingsPageComponent);
    fixture.detectChanges();

    httpMock.expectOne('/api/admin/v1/config/schema').flush(MOCK_SCHEMA);
    httpMock
      .expectOne('/api/admin/v1/config/values?scope_type=global')
      .flush({ scope_type: 'global', values: [] });
    await fixture.whenStable();
    fixture.detectChanges();

    const el: HTMLElement = fixture.nativeElement;
    (el.querySelector('form') as HTMLFormElement).dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();

    httpMock.expectNone('/api/admin/v1/config/values');
    expect(el.textContent).toContain('Aucune modification à enregistrer');
  });

  it('on a channel scope only sends the overridden field, never resets for inherited ones', async () => {
    const channelId = '0193c9d1-8f5a-7a32-9b1c-4d5e6f7a8b02';
    const loadPromise = scopeService.loadScopes();
    httpMock.expectOne('/api/admin/v1/scopes').flush({
      channels: [
        {
          id: channelId,
          code: 'default',
          name: 'Canal France',
          base_currency: 'EUR',
          default_country: 'FR',
          is_active: true,
          stores: [],
        },
      ],
    });
    await loadPromise;
    scopeService.selectScopeKey(`channel:${channelId}`);

    const fixture = TestBed.createComponent(SettingsPageComponent);
    fixture.detectChanges();
    httpMock.expectOne('/api/admin/v1/config/schema').flush(MOCK_SCHEMA);
    httpMock
      .expectOne(`/api/admin/v1/config/values?scope_type=channel&scope_id=${channelId}`)
      .flush({
        scope_type: 'channel',
        scope_id: channelId,
        values: [
          {
            module_id: 'bank_transfer',
            path: 'enabled',
            field_type: 'boolean',
            value: true,
            is_secret: false,
            secret_configured: false,
            source: 'global',
            is_inherited: true,
          },
          {
            module_id: 'bank_transfer',
            path: 'expiration_days',
            field_type: 'integer',
            value: 7,
            is_secret: false,
            secret_configured: false,
            source: 'global',
            is_inherited: true,
          },
        ],
      });
    await fixture.whenStable();
    fixture.detectChanges();

    const el: HTMLElement = fixture.nativeElement;
    const inherit = el.querySelector<HTMLInputElement>(
      '[data-testid="inherit-bank_transfer-expiration_days"]',
    ) as HTMLInputElement;
    inherit.click();
    fixture.detectChanges();
    const expInput = el.querySelector(
      '#cfg-bank_transfer\\:\\:expiration_days',
    ) as HTMLInputElement;
    expInput.value = '10';
    expInput.dispatchEvent(new Event('input'));
    fixture.detectChanges();

    (el.querySelector('form') as HTMLFormElement).dispatchEvent(new Event('submit'));
    fixture.detectChanges();

    const putReq = httpMock.expectOne('/api/admin/v1/config/values');
    expect(putReq.request.body.updates).toEqual([
      { module_id: 'bank_transfer', path: 'expiration_days', value: 10, inherit: false },
    ]);
    putReq.flush({ scope_type: 'channel', values: [] });
    await Promise.resolve();
    fixture.detectChanges();
    httpMock
      .expectOne(`/api/admin/v1/config/values?scope_type=channel&scope_id=${channelId}`)
      .flush({ scope_type: 'channel', scope_id: channelId, values: [] });
  });
});
