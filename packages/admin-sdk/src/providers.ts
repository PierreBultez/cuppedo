import { type EnvironmentProviders, makeEnvironmentProviders, type Provider } from '@angular/core';

import {
  ADMIN_NAV_ROUTES,
  ADMIN_WIDGETS,
  type AdminDetailTabExtension,
  type AdminNavRouteExtension,
  type AdminTableColumnExtension,
  type AdminWidgetExtension,
  ORDER_DETAIL_TABS,
  PRODUCT_DETAIL_TABS,
  TABLE_EXTRA_COLUMNS,
} from './tokens';

/**
 * Bundled descriptor registering multiple compiled Admin UI extensions in one provider call.
 */
export interface AdminExtensionConfig {
  readonly navRoutes?: readonly AdminNavRouteExtension[];
  readonly orderDetailTabs?: readonly AdminDetailTabExtension[];
  readonly productDetailTabs?: readonly AdminDetailTabExtension[];
  readonly tableExtraColumns?: readonly AdminTableColumnExtension[];
  readonly widgets?: readonly AdminWidgetExtension[];
}

/** Provide one or more custom Admin navigation routes via `ADMIN_NAV_ROUTES`. */
export function provideAdminNavRoutes(
  ...entries: readonly AdminNavRouteExtension[]
): EnvironmentProviders {
  return makeEnvironmentProviders([
    {
      provide: ADMIN_NAV_ROUTES,
      useValue: entries,
      multi: true,
    },
  ]);
}

/** Provide one or more custom Order Detail tabs via `ORDER_DETAIL_TABS`. */
export function provideOrderDetailTabs(
  ...tabs: readonly AdminDetailTabExtension[]
): EnvironmentProviders {
  return makeEnvironmentProviders([
    {
      provide: ORDER_DETAIL_TABS,
      useValue: tabs,
      multi: true,
    },
  ]);
}

/** Provide one or more custom Product Detail tabs via `PRODUCT_DETAIL_TABS`. */
export function provideProductDetailTabs(
  ...tabs: readonly AdminDetailTabExtension[]
): EnvironmentProviders {
  return makeEnvironmentProviders([
    {
      provide: PRODUCT_DETAIL_TABS,
      useValue: tabs,
      multi: true,
    },
  ]);
}

/** Provide one or more extra Admin table columns via `TABLE_EXTRA_COLUMNS`. */
export function provideTableExtraColumns(
  ...columns: readonly AdminTableColumnExtension[]
): EnvironmentProviders {
  return makeEnvironmentProviders([
    {
      provide: TABLE_EXTRA_COLUMNS,
      useValue: columns,
      multi: true,
    },
  ]);
}

/** Provide one or more custom Admin widgets via `ADMIN_WIDGETS`. */
export function provideAdminWidgets(
  ...widgets: readonly AdminWidgetExtension[]
): EnvironmentProviders {
  return makeEnvironmentProviders([
    {
      provide: ADMIN_WIDGETS,
      useValue: widgets,
      multi: true,
    },
  ]);
}

/** Register a complete bundle of Admin UI extensions in `appConfig.providers`. */
export function provideAdminExtension(config: AdminExtensionConfig): EnvironmentProviders {
  const providers: Provider[] = [];

  if (config.navRoutes?.length) {
    providers.push({ provide: ADMIN_NAV_ROUTES, useValue: config.navRoutes, multi: true });
  }
  if (config.orderDetailTabs?.length) {
    providers.push({ provide: ORDER_DETAIL_TABS, useValue: config.orderDetailTabs, multi: true });
  }
  if (config.productDetailTabs?.length) {
    providers.push({
      provide: PRODUCT_DETAIL_TABS,
      useValue: config.productDetailTabs,
      multi: true,
    });
  }
  if (config.tableExtraColumns?.length) {
    providers.push({
      provide: TABLE_EXTRA_COLUMNS,
      useValue: config.tableExtraColumns,
      multi: true,
    });
  }
  if (config.widgets?.length) {
    providers.push({ provide: ADMIN_WIDGETS, useValue: config.widgets, multi: true });
  }

  return makeEnvironmentProviders(providers);
}

/** Flatten and deterministically sort multi-injected extension arrays. */
export function flattenAdminExtensions<T extends { readonly order?: number }>(
  groups: readonly (readonly T[])[] | null | undefined,
): readonly T[] {
  if (!groups || groups.length === 0) {
    return [];
  }
  return groups
    .flat()
    .slice()
    .sort((a, b) => (a.order ?? 100) - (b.order ?? 100));
}
