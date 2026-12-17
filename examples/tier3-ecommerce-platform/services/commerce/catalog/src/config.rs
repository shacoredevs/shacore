//! Settings of the `catalog` service (see config/default.toml).

use shop_common::config::SecuritySettings;

#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub data_dir: String,
    pub uploads_dir: String,
    pub cache_ttl_secs: u64,
    pub security: SecuritySettings,
}
