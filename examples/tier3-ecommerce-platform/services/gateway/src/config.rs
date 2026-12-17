//! Settings of the gateway (see config/default.toml).

use shop_common::config::SecuritySettings;

/// One line of the routing table.
#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct RouteRule {
    /// Path prefix, e.g. "/orders" (matches "/orders" and "/orders/7").
    pub prefix: String,
    /// Which service gets it: accounts, catalog, orders or dashboard.
    pub service: String,
}

#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub security: SecuritySettings,
    pub routes: Vec<RouteRule>,
}
