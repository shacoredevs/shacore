//! The service's own settings, read from `config/*.toml`.
//!
//! shacore reads `config/default.toml`, then `config/<SHACORE_ENV>.toml`,
//! then environment variables named `APP_...` (later ones win). The result
//! is filled into the struct below. If a value has the wrong type, the app
//! refuses to start and tells you which key is wrong.

use shacore::api::ratelimit::RateLimitConfig;
use shacore::api::security::SecurityConfig;

/// `#[shacore::model(no_schema)]` makes the struct readable from TOML (and
/// writable back out). `no_schema` means "do not describe it in the API
/// docs": this struct is configuration, not part of the API.
#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Folder holding `todos.json`.
    pub data_dir: String,
    /// The `[security]` table of the TOML file.
    pub security: SecuritySettings,
}

/// The `[security]` table.
#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct SecuritySettings {
    pub cors_origins: Vec<String>,
    pub max_body_bytes: usize,
    pub rate_limit_per_minute: u32,
}

impl AppConfig {
    /// Turn the settings into shacore's `SecurityConfig`, which the engine
    /// uses to switch on CORS, request limits and rate limiting. Secure
    /// defaults (security headers, request timeout, panic safety) stay on.
    pub fn security(&self) -> SecurityConfig {
        let s = &self.security;
        let mut cfg = SecurityConfig::default()
            .max_body_bytes(s.max_body_bytes)
            .rate_limit(RateLimitConfig::per_minute(s.rate_limit_per_minute));
        if !s.cors_origins.is_empty() {
            cfg = cfg.cors_origins(s.cors_origins.clone());
        }
        cfg
    }
}
