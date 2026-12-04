export {
  ADMIN_NAV_ROUTES,
  ADMIN_WIDGETS,
  ORDER_DETAIL_TABS,
  PRODUCT_DETAIL_TABS,
  TABLE_EXTRA_COLUMNS,
  type AdminDetailTabExtension,
  type AdminExtensibleTableId,
  type AdminNavRouteExtension,
  type AdminTableColumnExtension,
  type AdminWidgetExtension,
} from './tokens';

export {
  type AdminExtensionConfig,
  flattenAdminExtensions,
  provideAdminExtension,
  provideAdminNavRoutes,
  provideAdminWidgets,
  provideOrderDetailTabs,
  provideProductDetailTabs,
  provideTableExtraColumns,
} from './providers';
