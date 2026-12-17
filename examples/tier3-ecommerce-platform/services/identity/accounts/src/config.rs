//! Settings of the `accounts` service (see config/default.toml).

use shop_common::config::SecuritySettings;

#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Folder with the JSON data files.
    pub data_dir: String,
    /// The `[security]` table.
    pub security: SecuritySettings,
}
