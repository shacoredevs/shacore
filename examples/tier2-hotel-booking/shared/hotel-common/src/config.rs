//! The `[security]` table that every service has in `config/default.toml`.

use shacore::api::ratelimit::RateLimitConfig;
use shacore::api::security::SecurityConfig;

/// Mirrors the `[security]` table of a service's TOML file.
/// `#[shacore::model(no_schema)]` lets it be read from TOML; `no_schema`
/// because configuration is not part of the public API description.
#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct SecuritySettings {
    /// Websites whose pages may call this API from a browser (CORS).
    pub cors_origins: Vec<String>,
    /// Largest request body accepted, in bytes.
    pub max_body_bytes: usize,
    /// Requests allowed per client per minute before HTTP 429.
    pub rate_limit_per_minute: u32,
}

impl SecuritySettings {
    /// Convert into the engine's `SecurityConfig`. Secure defaults (security
    /// headers, request timeout, panic safety) stay switched on.
    pub fn to_config(&self) -> SecurityConfig {
        let mut cfg = SecurityConfig::default()
            .max_body_bytes(self.max_body_bytes)
            .rate_limit(RateLimitConfig::per_minute(self.rate_limit_per_minute));
        if !self.cors_origins.is_empty() {
            cfg = cfg.cors_origins(self.cors_origins.clone());
        }
        cfg
    }
}
