//! Environment-driven configuration for shacore services.
//!
//! This is the "Config" primitive named in the workspace's original
//! architecture doc alongside Context/Telemetry — deliberately scoped to
//! what belongs in a *shared kernel*: how to bind, how loud to log, and
//! which deployment environment this is. Deliberately NOT here: database
//! connection pools or secret-manager handles. Those are domain-specific
//! infrastructure, not kernel concerns — see the note on
//! `ContextInner` in `context.rs` for where that line is drawn and why.

use crate::error::ShacoreError;
use std::net::SocketAddr;

/// Which deployment environment a service believes it's running in.
///
/// Read from `SHACORE_ENV`; defaults to [`Environment::Development`] if
/// unset or unrecognized, since "assume the safest, most verbose,
/// least-production-like default" is the right failure mode for
/// environment detection specifically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Environment {
    /// Local development. The default when `SHACORE_ENV` is unset.
    Development,
    /// A pre-production environment (staging, QA, preview deploys).
    Staging,
    /// A production environment serving real traffic.
    Production,
}

impl Environment {
    /// Parse a `SHACORE_ENV` value (`production`/`prod`, `staging`; anything
    /// else, including unset, is [`Environment::Development`]).
    #[must_use]
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("production") | Some("prod") => Environment::Production,
            Some("staging") => Environment::Staging,
            _ => Environment::Development,
        }
    }

    /// The canonical lowercase name (`development`, `staging`,
    /// `production`), used e.g. to pick `config/<name>.toml`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Environment::Development => "development",
            Environment::Staging => "staging",
            Environment::Production => "production",
        }
    }
}

/// Environment-driven configuration, loaded once at startup and stored on
/// [`crate::context::Context`].
#[derive(Debug, Clone)]
pub struct Config {
    /// The address to bind the HTTP listener to. Read from
    /// `SHACORE_BIND_ADDR`; defaults to `0.0.0.0:8080`.
    pub bind_addr: SocketAddr,

    /// The log verbosity filter string, in `tracing_subscriber::EnvFilter`
    /// syntax. Read from `RUST_LOG`; defaults to `"info"`. Note this is
    /// informational on `Config` — [`crate::telemetry::init`] reads
    /// `RUST_LOG` itself directly rather than through this field, so the
    /// two can't drift out of sync.
    pub log_level: String,

    /// Which deployment environment this is. Read from `SHACORE_ENV`.
    pub environment: Environment,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Config`] if `SHACORE_BIND_ADDR` is set but
    /// isn't a valid socket address.
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::parse(
            std::env::var("SHACORE_BIND_ADDR").ok(),
            std::env::var("RUST_LOG").ok(),
            std::env::var("SHACORE_ENV").ok(),
        )
    }

    /// The actual parsing logic, taking plain `Option<String>` inputs
    /// rather than reading the environment directly.
    ///
    /// Split out from [`Config::from_env`] specifically so tests can
    /// exercise every branch deterministically without mutating the real
    /// process environment — `std::env::set_var` in parallel test threads
    /// is a real source of flaky tests, so this crate doesn't do that
    /// anywhere, including in its own test suite.
    fn parse(
        bind_addr: Option<String>,
        log_level: Option<String>,
        environment: Option<String>,
    ) -> Result<Self, ShacoreError> {
        let bind_addr = bind_addr
            .unwrap_or_else(|| "0.0.0.0:8080".to_string())
            .parse()
            .map_err(|e| ShacoreError::Config(format!("invalid SHACORE_BIND_ADDR: {e}")))?;

        let log_level = log_level.unwrap_or_else(|| "info".to_string());

        let environment = Environment::parse(environment.as_deref());

        Ok(Config {
            bind_addr,
            log_level,
            environment,
        })
    }
}

impl Default for Config {
    /// The same defaults [`Config::from_env`] falls back to when no
    /// environment variables are set: bind `0.0.0.0:8080`, log at `info`,
    /// assume [`Environment::Development`].
    fn default() -> Self {
        Self::parse(None, None, None).expect("hardcoded defaults are always valid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_documented_values() {
        let config = Config::default();
        assert_eq!(config.bind_addr.to_string(), "0.0.0.0:8080");
        assert_eq!(config.log_level, "info");
        assert_eq!(config.environment, Environment::Development);
    }

    #[test]
    fn valid_bind_addr_is_parsed() {
        let config = Config::parse(Some("127.0.0.1:3000".into()), None, None).unwrap();
        assert_eq!(config.bind_addr.to_string(), "127.0.0.1:3000");
    }

    #[test]
    fn invalid_bind_addr_is_a_config_error_not_a_panic() {
        let err = Config::parse(Some("not-an-address".into()), None, None).unwrap_err();
        assert!(matches!(err, ShacoreError::Config(_)));
    }

    #[test]
    fn environment_strings_map_correctly() {
        assert_eq!(
            Config::parse(None, None, Some("production".into()))
                .unwrap()
                .environment,
            Environment::Production
        );
        assert_eq!(
            Config::parse(None, None, Some("prod".into()))
                .unwrap()
                .environment,
            Environment::Production
        );
        assert_eq!(
            Config::parse(None, None, Some("staging".into()))
                .unwrap()
                .environment,
            Environment::Staging
        );
        assert_eq!(
            Config::parse(None, None, Some("something-unrecognized".into()))
                .unwrap()
                .environment,
            Environment::Development
        );
    }
}
