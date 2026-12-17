//! Typed, per-environment **application** configuration.
//!
//! [`crate::config::Config`] covers what the framework itself needs (bind
//! address, log level, environment). This module is for *your* settings:
//! page sizes, feature flags, upstream URLs, job intervals. You describe
//! them as a plain `serde` struct and [`load`](crate::appconfig::load) fills it from, lowest to
//! highest precedence:
//!
//! 1. `config/default.toml`: values shared by every environment.
//! 2. `config/<environment>.toml`: overrides for `development`,
//!    `staging` or `production`, chosen by `SHACORE_ENV`.
//! 3. Environment variables `APP_<KEY>`, with `__` for nesting
//!    (`APP_JOBS__INTERVAL_SECS=60` sets `jobs.interval_secs`).
//!
//! Every file is optional; a missing one is skipped, a *malformed* one is an
//! error. Use `#[serde(default)]` for settings with sensible defaults and
//! leave the rest required: a missing required setting fails startup with a
//! message naming it, instead of failing later in a request.
//!
//! ```
//! use shacore_core::appconfig::Loader;
//!
//! #[derive(serde::Deserialize)]
//! struct AppConfig {
//!     #[serde(default = "default_page_size")]
//!     page_size: u32,
//! }
//! fn default_page_size() -> u32 { 50 }
//!
//! // No files, no APP_* variables: the serde defaults apply.
//! let cfg: AppConfig = Loader::new().dir("/nonexistent").load().unwrap();
//! assert_eq!(cfg.page_size, 50);
//! ```
//!
//! # Secrets
//!
//! Do **not** put secrets in the TOML files: they are committed and baked
//! into images. Pass them as environment variables from your secret manager
//! (`APP_DATABASE__PASSWORD`, or the framework's own `SHACORE_JWT_SECRET`).
//!
//! # Errors never echo values
//!
//! A value that fails to parse is reported by *key and expected type only*,
//! never by its content, because a mistyped secret must not end up in logs.
//! The environment name is validated before it is used in a file path, so
//! `SHACORE_ENV=../../etc/x` cannot make the loader read arbitrary files.

use std::path::{Path, PathBuf};

use figment::providers::{Env, Format, Toml};
use figment::Figment;
use serde::de::DeserializeOwned;

use crate::config::Environment;
use crate::error::ShacoreError;

/// Builder for loading a typed configuration. [`load`] uses the defaults.
#[derive(Debug, Clone)]
pub struct Loader {
    dir: PathBuf,
    prefix: String,
    environment: Option<String>,
}

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}

impl Loader {
    /// Defaults: directory `config`, variable prefix `APP_`, environment
    /// from `SHACORE_ENV`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            dir: PathBuf::from("config"),
            prefix: "APP_".to_string(),
            environment: None,
        }
    }

    /// Directory holding `default.toml` and `<environment>.toml`.
    #[must_use]
    pub fn dir(mut self, dir: impl AsRef<Path>) -> Self {
        self.dir = dir.as_ref().to_path_buf();
        self
    }

    /// Environment-variable prefix (default `APP_`).
    #[must_use]
    pub fn env_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// Choose the environment explicitly instead of reading `SHACORE_ENV`.
    #[must_use]
    pub fn environment(mut self, name: impl Into<String>) -> Self {
        self.environment = Some(name.into());
        self
    }

    /// Load and deserialize the configuration.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] if a file is malformed, a required setting is
    /// missing, a value has the wrong type, or the environment name is not a
    /// plain `[a-z0-9_-]` word. Messages name keys and sources, never values.
    pub fn load<T: DeserializeOwned>(&self) -> Result<T, ShacoreError> {
        let env_name = match &self.environment {
            Some(n) => n.clone(),
            None => Environment::parse(std::env::var("SHACORE_ENV").ok().as_deref())
                .as_str()
                .to_string(),
        };
        if env_name.is_empty()
            || !env_name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        {
            return Err(ShacoreError::Config(format!(
                "invalid environment name `{env_name}`: use lowercase letters, digits, `-` or `_`"
            )));
        }

        Figment::new()
            .merge(Toml::file(self.dir.join("default.toml")))
            .merge(Toml::file(self.dir.join(format!("{env_name}.toml"))))
            .merge(Env::prefixed(&self.prefix).split("__"))
            .extract()
            .map_err(|e| ShacoreError::Config(describe(&e)))
    }
}

/// Load `T` with the default [`Loader`] (`config/`, `APP_`, `SHACORE_ENV`).
///
/// # Errors
///
/// See [`Loader::load`].
pub fn load<T: DeserializeOwned>() -> Result<T, ShacoreError> {
    Loader::new().load()
}

/// Render a figment error without ever including a configuration *value*.
fn describe(err: &figment::Error) -> String {
    use figment::error::Kind;
    let mut parts = Vec::new();
    for e in err.clone() {
        let key = if e.path.is_empty() {
            None
        } else {
            Some(e.path.join("."))
        };
        let at = key.as_deref().map_or(String::new(), |k| format!(" `{k}`"));
        let what = match &e.kind {
            Kind::MissingField(name) => format!("missing required setting `{name}`"),
            Kind::InvalidType(_, expected) | Kind::InvalidValue(_, expected) => {
                format!("invalid value for setting{at} (expected {expected})")
            }
            Kind::UnknownField(name, _) => format!("unknown setting `{name}`"),
            Kind::UnknownVariant(_, allowed) => {
                format!(
                    "invalid value for setting{at} (expected one of: {})",
                    allowed.join(", ")
                )
            }
            Kind::InvalidLength(_, expected) => {
                format!("invalid length for setting{at} (expected {expected})")
            }
            Kind::DuplicateField(name) => format!("duplicate setting `{name}`"),
            Kind::Unsupported(_) => format!("unsupported value for setting{at}"),
            // Custom messages and parse errors may quote the offending input.
            _ => format!("invalid configuration{at}"),
        };
        match &e.metadata {
            Some(m) => parts.push(format!("{what} (from {})", m.name)),
            None => parts.push(what),
        }
    }
    parts.join("; ")
}

#[cfg(test)]
// figment's `Jail` API fixes the (large) error type of these closures.
#[allow(clippy::result_large_err)]
mod tests {
    use super::*;
    use figment::Jail;

    #[derive(Debug, serde::Deserialize, PartialEq)]
    struct Jobs {
        #[serde(default = "thirty")]
        interval_secs: u64,
    }
    fn thirty() -> u64 {
        30
    }
    #[derive(Debug, serde::Deserialize, PartialEq)]
    struct App {
        name: String,
        #[serde(default)]
        page_size: Option<u32>,
        jobs: Jobs,
    }

    fn file(jail: &mut Jail, name: &str, body: &str) -> Result<(), figment::Error> {
        let _ = jail.create_dir("config"); // already there on the second call
        jail.create_file(format!("config/{name}"), body)?;
        Ok(())
    }

    fn loader(jail: &Jail, env: &str) -> Loader {
        Loader::new()
            .dir(jail.directory().join("config"))
            .environment(env)
    }

    #[test]
    fn layers_override_in_order_file_then_env_file_then_env_vars() {
        Jail::expect_with(|jail| {
            file(
                jail,
                "default.toml",
                "name = \"base\"\npage_size = 10\n[jobs]\ninterval_secs = 5\n",
            )?;
            file(jail, "production.toml", "page_size = 100\n")?;
            let prod: App = loader(jail, "production")
                .load()
                .map_err(|e| e.to_string())?;
            assert_eq!(prod.name, "base"); // from default.toml
            assert_eq!(prod.page_size, Some(100)); // production.toml wins
            assert_eq!(prod.jobs.interval_secs, 5);
            let dev: App = loader(jail, "development")
                .load()
                .map_err(|e| e.to_string())?;
            assert_eq!(dev.page_size, Some(10)); // no development.toml

            jail.set_env("APP_PAGE_SIZE", "7");
            jail.set_env("APP_JOBS__INTERVAL_SECS", "60");
            let over: App = loader(jail, "production")
                .load()
                .map_err(|e| e.to_string())?;
            assert_eq!(over.page_size, Some(7)); // env var beats both files
            assert_eq!(over.jobs.interval_secs, 60); // `__` nests
            Ok(())
        });
    }

    #[test]
    fn missing_required_setting_names_the_key() {
        Jail::expect_with(|jail| {
            file(jail, "default.toml", "[jobs]\n")?;
            let err = loader(jail, "development")
                .load::<App>()
                .unwrap_err()
                .to_string();
            assert!(err.contains("missing required setting `name`"), "{err}");
            Ok(())
        });
    }

    #[test]
    fn wrong_type_error_never_contains_the_value() {
        Jail::expect_with(|jail| {
            file(jail, "default.toml", "name = \"x\"\n[jobs]\n")?;
            jail.set_env("APP_PAGE_SIZE", "hunter2-super-secret");
            let err = loader(jail, "development")
                .load::<App>()
                .unwrap_err()
                .to_string();
            assert!(err.contains("page_size"), "{err}");
            assert!(!err.contains("hunter2"), "value leaked: {err}");
            Ok(())
        });
    }

    #[test]
    fn malformed_file_is_an_error_not_silently_ignored() {
        Jail::expect_with(|jail| {
            file(jail, "default.toml", "name = = broken")?;
            let err = loader(jail, "development").load::<App>().unwrap_err();
            assert!(matches!(err, ShacoreError::Config(_)));
            Ok(())
        });
    }

    #[test]
    fn missing_directory_is_fine_when_everything_has_a_default() {
        #[derive(serde::Deserialize)]
        struct Only {
            #[serde(default = "thirty")]
            n: u64,
        }
        Jail::expect_with(|jail| {
            let c: Only = Loader::new()
                .dir(jail.directory().join("no-such-dir"))
                .environment("development")
                .load()
                .map_err(|e| e.to_string())?;
            assert_eq!(c.n, 30);
            Ok(())
        });
    }

    #[test]
    fn environment_name_cannot_traverse_paths() {
        for bad in ["../../etc/passwd", "a/b", "", "Prod", "x.y"] {
            let err = Loader::new().environment(bad).load::<App>().unwrap_err();
            assert!(
                matches!(&err, ShacoreError::Config(m) if m.contains("invalid environment name")),
                "{bad}: {err}"
            );
        }
    }

    #[test]
    fn shacore_env_picks_the_file_and_custom_prefix_works() {
        Jail::expect_with(|jail| {
            file(jail, "default.toml", "name = \"base\"\n[jobs]\n")?;
            file(jail, "staging.toml", "name = \"staging-name\"\n")?;
            jail.set_env("SHACORE_ENV", "staging");
            jail.set_env("MYAPP_PAGE_SIZE", "3");
            let c: App = Loader::new()
                .dir(jail.directory().join("config"))
                .env_prefix("MYAPP_")
                .load()
                .map_err(|e| e.to_string())?;
            assert_eq!(c.name, "staging-name");
            assert_eq!(c.page_size, Some(3));
            Ok(())
        });
    }
}
