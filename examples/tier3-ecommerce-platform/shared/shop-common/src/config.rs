//! The `[security]` table that every service has in `config/default.toml`.

use shacore::api::csrf::CsrfConfig;
use shacore::api::ratelimit::RateLimitConfig;
use shacore::api::security::SecurityConfig;

fn no() -> bool {
    false
}

/// Mirrors the `[security]` table of a service's TOML file.
#[shacore::model(no_schema)]
#[derive(Debug, Clone)]
pub struct SecuritySettings {
    /// Websites whose pages may call this API from a browser (CORS).
    pub cors_origins: Vec<String>,
    /// Largest request body accepted, in bytes.
    pub max_body_bytes: usize,
    /// Requests allowed per client per minute before HTTP 429.
    pub rate_limit_per_minute: u32,
    /// Turn on CSRF protection. Only the gateway (the browser-facing edge)
    /// needs it: the other services are internal.
    #[serde(default = "no")]
    pub csrf: bool,
}

impl SecuritySettings {
    /// Convert into the engine's `SecurityConfig`. Secure defaults (security
    /// headers, request timeout, panic safety) stay switched on.
    ///
    /// When `csrf = true` the secret MUST come from the environment
    /// (`SHACORE_CSRF_SECRET`, at least 32 bytes); if it is missing the
    /// service refuses to start rather than run unprotected.
    pub fn to_config(&self) -> shacore::Result<SecurityConfig> {
        let mut cfg = SecurityConfig::default()
            .max_body_bytes(self.max_body_bytes)
            .rate_limit(RateLimitConfig::per_minute(self.rate_limit_per_minute));
        if !self.cors_origins.is_empty() {
            cfg = cfg.cors_origins(self.cors_origins.clone());
        }
        if self.csrf {
            let csrf =
                CsrfConfig::from_lookup(&|k: &str| std::env::var(k).ok())?.ok_or_else(|| {
                    shacore::anyhow::anyhow!("csrf = true but SHACORE_CSRF_SECRET is not set")
                })?;
            // Browsers must send one of our own sites as the Origin.
            let csrf = if std::env::var("SHACORE_CSRF_ORIGINS").is_ok() {
                csrf
            } else {
                csrf.allowed_origins(self.cors_origins.clone())
            };
            cfg = cfg.csrf(csrf);
        }
        Ok(cfg)
    }
}
