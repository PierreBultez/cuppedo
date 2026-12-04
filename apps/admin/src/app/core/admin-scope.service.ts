import { computed, inject, Service, signal } from '@angular/core';
import {
  type AdminScopeChannelDto,
  CuppedoAPIService,
  type GetAdminConfigValuesParams,
  type ScopeLevel,
} from '@cuppedo/sdk-angular';
import { firstValueFrom } from 'rxjs';

export interface SelectedAdminScope {
  readonly key: string;
  readonly scopeType: ScopeLevel;
  readonly scopeId: string | null;
  readonly label: string;
}

const GLOBAL_SCOPE: SelectedAdminScope = {
  key: 'global',
  scopeType: 'global',
  scopeId: null,
  label: 'Global (tous canaux & boutiques)',
};

@Service()
export class AdminScopeService {
  private readonly api = inject(CuppedoAPIService);

  private readonly _channels = signal<readonly AdminScopeChannelDto[]>([]);
  private readonly _loaded = signal(false);
  private readonly _selectedKey = signal<string>('global');

  readonly channels = this._channels.asReadonly();
  readonly loaded = this._loaded.asReadonly();

  readonly options = computed<readonly SelectedAdminScope[]>(() => {
    const items: SelectedAdminScope[] = [GLOBAL_SCOPE];
    for (const channel of this._channels()) {
      items.push({
        key: `channel:${channel.id}`,
        scopeType: 'channel',
        scopeId: channel.id,
        label: `Canal · ${channel.name} (${channel.code})`,
      });
      for (const store of channel.stores) {
        items.push({
          key: `store:${store.id}`,
          scopeType: 'store',
          scopeId: store.id,
          label: `↳ Boutique · ${store.name} (${store.locale})`,
        });
      }
    }
    return items;
  });

  readonly selectedScope = computed<SelectedAdminScope>(() => {
    const currentKey = this._selectedKey();
    return this.options().find((opt) => opt.key === currentKey) ?? GLOBAL_SCOPE;
  });

  readonly configQueryParams = computed<GetAdminConfigValuesParams>(() => {
    const scope = this.selectedScope();
    return scope.scopeId
      ? { scope_type: scope.scopeType, scope_id: scope.scopeId }
      : { scope_type: scope.scopeType };
  });

  async loadScopes(force = false): Promise<void> {
    if (this._loaded() && !force) {
      return;
    }
    try {
      const res = await firstValueFrom(this.api.listAdminScopes());
      this._channels.set(res.channels);
      this._loaded.set(true);
    } catch {
      this._channels.set([]);
    }
  }

  selectScopeKey(key: string): void {
    this._selectedKey.set(key);
  }

  reset(): void {
    this._channels.set([]);
    this._loaded.set(false);
    this._selectedKey.set('global');
  }
}
