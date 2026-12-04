import { InjectionToken, type Type } from '@angular/core';
import type { Route } from '@angular/router';

/**
 * Custom navigation entry + Angular route contributed by a compiled Admin extension module.
 */
export interface AdminNavRouteExtension {
  /** Stable identifier matching the backend `CuppedoModule::id()` or extension namespace. */
  readonly id: string;
  /** Label displayed in the Admin navigation bar. */
  readonly label: string;
  /** Relative router link path (e.g. `'/loyalty'` or `'loyalty'`). */
  readonly path: string;
  /** Optional sort priority (lower numbers appear first). */
  readonly order?: number;
  /** Standalone Angular Route definition registered under the authenticated Admin shell. */
  readonly route: Route;
}

/**
 * Custom tab or panel contributed on an Admin entity detail screen (e.g. Order or Product detail),
 * receiving the entity record (including `extension_data`) as component inputs.
 */
export interface AdminDetailTabExtension {
  /** Stable tab identifier. */
  readonly id: string;
  /** Human-readable tab label. */
  readonly label: string;
  /** Standalone Angular component rendered when this tab/panel is active. */
  readonly component: Type<unknown>;
  /** Optional sort priority (lower numbers appear first). */
  readonly order?: number;
}

/**
 * Identifier of supported Admin data tables that accept extra extension columns.
 */
export type AdminExtensibleTableId = 'orders' | 'products' | 'customers';

/**
 * Custom extra column contributed to an Admin table (e.g. reading `extension_data`).
 */
export interface AdminTableColumnExtension<TRow = Record<string, unknown>> {
  /** Target table identifier (`'orders'`, `'products'`, `'customers'`). */
  readonly table: AdminExtensibleTableId;
  /** Unique column key appended to Material `matColumnDef`. */
  readonly columnId: string;
  /** Header label displayed in the table header cell. */
  readonly header: string;
  /** Pure text extractor formatting the cell value for a given row. */
  readonly cell: (row: TRow) => string;
  /** Optional sort priority. */
  readonly order?: number;
}

/**
 * Custom standalone widget card contributed to Admin overview/detail surfaces.
 */
export interface AdminWidgetExtension {
  readonly id: string;
  readonly title: string;
  readonly slot: 'dashboard' | 'order_sidebar' | 'settings_header';
  readonly component: Type<unknown>;
  readonly order?: number;
}

/**
 * Standalone multi-provider token registering custom Admin navigation entries and routes.
 */
export const ADMIN_NAV_ROUTES = new InjectionToken<readonly AdminNavRouteExtension[]>(
  'CUPPEDO_ADMIN_NAV_ROUTES',
);

/**
 * Standalone multi-provider token registering custom tabs on the Admin Order Detail page.
 */
export const ORDER_DETAIL_TABS = new InjectionToken<readonly AdminDetailTabExtension[]>(
  'CUPPEDO_ORDER_DETAIL_TABS',
);

/**
 * Standalone multi-provider token registering custom tabs on the Admin Product Detail page.
 */
export const PRODUCT_DETAIL_TABS = new InjectionToken<readonly AdminDetailTabExtension[]>(
  'CUPPEDO_PRODUCT_DETAIL_TABS',
);

/**
 * Standalone multi-provider token registering extra columns on Admin data tables.
 */
export const TABLE_EXTRA_COLUMNS = new InjectionToken<readonly AdminTableColumnExtension[]>(
  'CUPPEDO_TABLE_EXTRA_COLUMNS',
);

/**
 * Standalone multi-provider token registering custom standalone widget cards.
 */
export const ADMIN_WIDGETS = new InjectionToken<readonly AdminWidgetExtension[]>(
  'CUPPEDO_ADMIN_WIDGETS',
);
