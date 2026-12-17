//! Describing *where* a bucket lives and *how to authenticate to it*.
//!
//! A [`StorageConfig`] is plain data: build one in code, or read it from
//! the environment with [`StorageConfig::from_env`]. Turning it into a
//! working [`Bucket`](crate::Bucket) is [`Bucket::from_config`].
//!
//! # Credentials
//!
//! Each cloud has the same three ways in:
//!
//! | | S3 | GCS | Azure |
//! |---|---|---|---|
//! | **Ambient** (default; nothing to configure in code) | AWS default chain: `AWS_*` variables, EKS/ECS roles, instance profile | `GOOGLE_APPLICATION_CREDENTIALS`, metadata server | `AZURE_*` variables, managed identity |
//! | **Explicit** | access key id + secret (+ session token) | service-account key JSON or file path | account access key or SAS token |
//! | **Anonymous** | public buckets | public buckets | public containers |
//!
//! **Prefer ambient credentials in production** (IAM roles / workload
//! identity): there is no long-lived secret to leak or rotate. Explicit
//! credentials exist for CI, local development and platforms without
//! workload identity.
//!
//! # Safety properties
//!
//! - Secrets are held in [`Secret`], whose `Debug` is `[redacted]`.
//! - Validation and error messages name the *setting*, never its value.
//! - [`StorageConfig::validate`] rejects template placeholders such as
//!   `REPLACE_ME`, so an unfilled `.env`/Kubernetes secret stops startup
//!   with a clear message instead of failing later with a cloud `403`.
//! - A plain-`http` endpoint is refused unless `allow_http` is set
//!   explicitly (credentials would otherwise cross the network in the clear).
//!
//! # Environment variables
//!
//! | Variable | Meaning |
//! |---|---|
//! | `SHACORE_STORAGE` | `memory`, `local`, `s3`, `gcs` or `azure` (required for [`StorageConfig::from_env`]) |
//! | `SHACORE_STORAGE_LOCAL_ROOT` | local directory (default `uploads`) |
//! | `SHACORE_STORAGE_BUCKET` | bucket (S3/GCS) or container (Azure) name |
//! | `SHACORE_STORAGE_REGION` | S3 region |
//! | `SHACORE_STORAGE_ENDPOINT` | custom endpoint (MinIO, R2, Azurite, ...) |
//! | `SHACORE_STORAGE_ALLOW_HTTP` | `1` to permit an `http://` endpoint |
//! | `SHACORE_STORAGE_ACCESS_KEY_ID` / `SHACORE_STORAGE_SECRET_ACCESS_KEY` / `SHACORE_STORAGE_SESSION_TOKEN` | explicit S3 credentials |
//! | `SHACORE_STORAGE_ANONYMOUS` | `1` for unauthenticated access (any cloud) |
//! | `SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_KEY` / `SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH` | explicit GCS credentials |
//! | `SHACORE_STORAGE_AZURE_ACCOUNT` | Azure storage account name |
//! | `SHACORE_STORAGE_AZURE_ACCESS_KEY` / `SHACORE_STORAGE_AZURE_SAS_TOKEN` | explicit Azure credentials |

use std::path::PathBuf;

use shacore_core::error::ShacoreError;

use crate::secret::Secret;

/// How to authenticate to S3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum S3Credentials {
    /// The AWS default chain (`AWS_*` variables, container/instance roles,
    /// web identity). The right choice on AWS.
    Ambient,
    /// A fixed access key.
    Static {
        /// The access key id (not secret, but an identifier).
        access_key_id: String,
        /// The secret access key.
        secret_access_key: Secret,
        /// Session token for temporary credentials.
        session_token: Option<Secret>,
    },
    /// Unsigned requests, for public buckets.
    Anonymous,
}

/// An S3 (or S3-compatible: MinIO, R2, Ceph) bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3Config {
    /// Bucket name.
    pub bucket: String,
    /// Region (`us-east-1` if unset).
    pub region: Option<String>,
    /// Custom endpoint for S3-compatible services.
    pub endpoint: Option<String>,
    /// Permit an `http://` endpoint (local MinIO). Off by default.
    pub allow_http: bool,
    /// How to authenticate.
    pub credentials: S3Credentials,
}

impl S3Config {
    /// A bucket using ambient credentials in the default region.
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            region: None,
            endpoint: None,
            allow_http: false,
            credentials: S3Credentials::Ambient,
        }
    }
}

/// How to authenticate to Google Cloud Storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GcsCredentials {
    /// Application Default Credentials (`GOOGLE_APPLICATION_CREDENTIALS`,
    /// workload identity, metadata server).
    Ambient,
    /// The contents of a service-account key JSON file.
    ServiceAccountKey(Secret),
    /// Path to a service-account key JSON file.
    ServiceAccountPath(PathBuf),
    /// Unsigned requests, for public buckets.
    Anonymous,
}

/// A Google Cloud Storage bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcsConfig {
    /// Bucket name.
    pub bucket: String,
    /// How to authenticate.
    pub credentials: GcsCredentials,
}

impl GcsConfig {
    /// A bucket using ambient credentials.
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            bucket: bucket.into(),
            credentials: GcsCredentials::Ambient,
        }
    }
}

/// How to authenticate to Azure Blob Storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AzureCredentials {
    /// `AZURE_*` variables, workload identity or managed identity.
    Ambient,
    /// The storage account access key.
    AccessKey(Secret),
    /// A SAS token (the query string, e.g. `sv=...&sig=...`).
    SasToken(Secret),
    /// Unsigned requests, for public containers.
    Anonymous,
}

/// An Azure Blob Storage container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AzureConfig {
    /// Storage account name.
    pub account: String,
    /// Container name.
    pub container: String,
    /// Custom endpoint (Azurite, sovereign clouds).
    pub endpoint: Option<String>,
    /// Permit an `http://` endpoint (local Azurite). Off by default.
    pub allow_http: bool,
    /// How to authenticate.
    pub credentials: AzureCredentials,
}

impl AzureConfig {
    /// A container using ambient credentials.
    pub fn new(account: impl Into<String>, container: impl Into<String>) -> Self {
        Self {
            account: account.into(),
            container: container.into(),
            endpoint: None,
            allow_http: false,
            credentials: AzureCredentials::Ambient,
        }
    }
}

/// Where a [`Bucket`](crate::Bucket) stores its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageConfig {
    /// Process memory (tests).
    Memory,
    /// A directory on local disk (development).
    Local {
        /// Root directory; created if missing.
        root: PathBuf,
    },
    /// Amazon S3 or an S3-compatible service. Needs the `s3` feature.
    S3(S3Config),
    /// Google Cloud Storage. Needs the `gcs` feature.
    Gcs(GcsConfig),
    /// Azure Blob Storage. Needs the `azure` feature.
    Azure(AzureConfig),
}

fn cfg_err(msg: impl Into<String>) -> ShacoreError {
    ShacoreError::Config(msg.into())
}

fn check_name(what: &str, name: &str) -> Result<(), ShacoreError> {
    if name.trim().is_empty() {
        return Err(cfg_err(format!("{what} name must not be empty")));
    }
    if name.contains('/') || name.chars().any(char::is_whitespace) || name.len() > 255 {
        return Err(cfg_err(format!(
            "invalid {what} name `{name}`: no slashes or whitespace, at most 255 characters"
        )));
    }
    Ok(())
}

fn check_endpoint(endpoint: &Option<String>, allow_http: bool) -> Result<(), ShacoreError> {
    let Some(e) = endpoint else { return Ok(()) };
    if e.starts_with("https://") {
        Ok(())
    } else if e.starts_with("http://") {
        if allow_http {
            Ok(())
        } else {
            Err(cfg_err(
                "endpoint uses plain http:// but allow_http is off: credentials would be sent \
                 unencrypted. Use https://, or set allow_http only for local development",
            ))
        }
    } else {
        Err(cfg_err(
            "endpoint must start with https:// (or http:// with allow_http)",
        ))
    }
}

fn check_secret(setting: &str, s: &Secret) -> Result<(), ShacoreError> {
    if s.is_blank() {
        return Err(cfg_err(format!("{setting} is empty")));
    }
    if s.looks_like_placeholder() {
        return Err(cfg_err(format!(
            "{setting} still holds a placeholder value: set the real credential"
        )));
    }
    Ok(())
}

impl StorageConfig {
    /// Check the configuration for mistakes that would otherwise surface as
    /// an opaque cloud error on the first request.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] naming the offending setting (never its value).
    pub fn validate(&self) -> Result<(), ShacoreError> {
        match self {
            StorageConfig::Memory => Ok(()),
            StorageConfig::Local { root } => {
                if root.as_os_str().is_empty() {
                    Err(cfg_err("local storage root must not be empty"))
                } else {
                    Ok(())
                }
            }
            StorageConfig::S3(c) => {
                check_name("bucket", &c.bucket)?;
                check_endpoint(&c.endpoint, c.allow_http)?;
                if let S3Credentials::Static {
                    access_key_id,
                    secret_access_key,
                    session_token,
                } = &c.credentials
                {
                    if access_key_id.trim().is_empty() {
                        return Err(cfg_err("S3 access key id is empty"));
                    }
                    if Secret::new(access_key_id.as_str()).looks_like_placeholder() {
                        return Err(cfg_err(
                            "S3 access key id still holds a placeholder value: set the real credential",
                        ));
                    }
                    check_secret("S3 secret access key", secret_access_key)?;
                    if let Some(t) = session_token {
                        check_secret("S3 session token", t)?;
                    }
                }
                Ok(())
            }
            StorageConfig::Gcs(c) => {
                check_name("bucket", &c.bucket)?;
                match &c.credentials {
                    GcsCredentials::ServiceAccountKey(k) => {
                        check_secret("GCS service account key", k)
                    }
                    GcsCredentials::ServiceAccountPath(p) if p.as_os_str().is_empty() => {
                        Err(cfg_err("GCS service account path is empty"))
                    }
                    _ => Ok(()),
                }
            }
            StorageConfig::Azure(c) => {
                check_name("storage account", &c.account)?;
                check_name("container", &c.container)?;
                check_endpoint(&c.endpoint, c.allow_http)?;
                match &c.credentials {
                    AzureCredentials::AccessKey(k) => check_secret("Azure access key", k),
                    AzureCredentials::SasToken(t) => {
                        check_secret("Azure SAS token", t)?;
                        if sas_pairs(t).is_empty() {
                            return Err(cfg_err(
                                "Azure SAS token is not a query string (expected `sv=...&sig=...`)",
                            ));
                        }
                        Ok(())
                    }
                    _ => Ok(()),
                }
            }
        }
    }

    /// Read the configuration from `SHACORE_STORAGE*` variables.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] if `SHACORE_STORAGE` is unset or unknown, a
    /// required setting is missing, only half of a credential pair is set,
    /// or [`validate`](Self::validate) fails. Messages name variables only.
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// [`from_env`](Self::from_env) with an injectable variable source, so
    /// tests need not touch the process environment.
    ///
    /// # Errors
    ///
    /// See [`from_env`](Self::from_env).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ShacoreError> {
        let var = |k: &str| get(k).filter(|v| !v.trim().is_empty());
        let flag = |k: &str| {
            var(k).is_some_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
        };
        let required = |k: &str| var(k).ok_or_else(|| cfg_err(format!("{k} is not set")));

        let kind = var("SHACORE_STORAGE").ok_or_else(|| {
            cfg_err("SHACORE_STORAGE is not set (expected memory, local, s3, gcs or azure)")
        })?;
        let anonymous = flag("SHACORE_STORAGE_ANONYMOUS");

        let cfg = match kind.trim().to_ascii_lowercase().as_str() {
            "memory" => StorageConfig::Memory,
            "local" => StorageConfig::Local {
                root: PathBuf::from(
                    var("SHACORE_STORAGE_LOCAL_ROOT").unwrap_or_else(|| "uploads".to_string()),
                ),
            },
            "s3" => {
                let key_id = var("SHACORE_STORAGE_ACCESS_KEY_ID");
                let secret = var("SHACORE_STORAGE_SECRET_ACCESS_KEY");
                let token = var("SHACORE_STORAGE_SESSION_TOKEN");
                let credentials = match (anonymous, key_id, secret) {
                    (true, None, None) => S3Credentials::Anonymous,
                    (true, _, _) => {
                        return Err(cfg_err(
                            "SHACORE_STORAGE_ANONYMOUS conflicts with explicit credentials",
                        ))
                    }
                    (false, Some(id), Some(sec)) => S3Credentials::Static {
                        access_key_id: id,
                        secret_access_key: Secret::new(sec),
                        session_token: token.map(Secret::new),
                    },
                    (false, None, None) => {
                        if token.is_some() {
                            return Err(cfg_err(
                                "SHACORE_STORAGE_SESSION_TOKEN needs SHACORE_STORAGE_ACCESS_KEY_ID \
                                 and SHACORE_STORAGE_SECRET_ACCESS_KEY",
                            ));
                        }
                        S3Credentials::Ambient
                    }
                    (false, Some(_), None) => {
                        return Err(cfg_err(
                            "SHACORE_STORAGE_ACCESS_KEY_ID is set but SHACORE_STORAGE_SECRET_ACCESS_KEY is not",
                        ))
                    }
                    (false, None, Some(_)) => {
                        return Err(cfg_err(
                            "SHACORE_STORAGE_SECRET_ACCESS_KEY is set but SHACORE_STORAGE_ACCESS_KEY_ID is not",
                        ))
                    }
                };
                StorageConfig::S3(S3Config {
                    bucket: required("SHACORE_STORAGE_BUCKET")?,
                    region: var("SHACORE_STORAGE_REGION"),
                    endpoint: var("SHACORE_STORAGE_ENDPOINT"),
                    allow_http: flag("SHACORE_STORAGE_ALLOW_HTTP"),
                    credentials,
                })
            }
            "gcs" => {
                let key = var("SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_KEY");
                let path = var("SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH");
                let credentials = match (anonymous, key, path) {
                    (true, None, None) => GcsCredentials::Anonymous,
                    (true, _, _) => {
                        return Err(cfg_err(
                            "SHACORE_STORAGE_ANONYMOUS conflicts with explicit credentials",
                        ))
                    }
                    (false, Some(k), None) => GcsCredentials::ServiceAccountKey(Secret::new(k)),
                    (false, None, Some(p)) => GcsCredentials::ServiceAccountPath(PathBuf::from(p)),
                    (false, None, None) => GcsCredentials::Ambient,
                    (false, Some(_), Some(_)) => {
                        return Err(cfg_err(
                            "set only one of SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_KEY and \
                             SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH",
                        ))
                    }
                };
                StorageConfig::Gcs(GcsConfig {
                    bucket: required("SHACORE_STORAGE_BUCKET")?,
                    credentials,
                })
            }
            "azure" => {
                let key = var("SHACORE_STORAGE_AZURE_ACCESS_KEY");
                let sas = var("SHACORE_STORAGE_AZURE_SAS_TOKEN");
                let credentials = match (anonymous, key, sas) {
                    (true, None, None) => AzureCredentials::Anonymous,
                    (true, _, _) => {
                        return Err(cfg_err(
                            "SHACORE_STORAGE_ANONYMOUS conflicts with explicit credentials",
                        ))
                    }
                    (false, Some(k), None) => AzureCredentials::AccessKey(Secret::new(k)),
                    (false, None, Some(t)) => AzureCredentials::SasToken(Secret::new(t)),
                    (false, None, None) => AzureCredentials::Ambient,
                    (false, Some(_), Some(_)) => {
                        return Err(cfg_err(
                            "set only one of SHACORE_STORAGE_AZURE_ACCESS_KEY and \
                             SHACORE_STORAGE_AZURE_SAS_TOKEN",
                        ))
                    }
                };
                StorageConfig::Azure(AzureConfig {
                    account: required("SHACORE_STORAGE_AZURE_ACCOUNT")?,
                    container: required("SHACORE_STORAGE_BUCKET")?,
                    endpoint: var("SHACORE_STORAGE_ENDPOINT"),
                    allow_http: flag("SHACORE_STORAGE_ALLOW_HTTP"),
                    credentials,
                })
            }
            _ => {
                return Err(cfg_err(
                    "SHACORE_STORAGE must be one of: memory, local, s3, gcs, azure",
                ))
            }
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Every secret string in this configuration (for scrubbing error text).
    pub(crate) fn secrets(&self) -> Vec<String> {
        let mut out = Vec::new();
        match self {
            StorageConfig::S3(c) => {
                if let S3Credentials::Static {
                    secret_access_key,
                    session_token,
                    ..
                } = &c.credentials
                {
                    out.push(secret_access_key.expose().to_string());
                    if let Some(t) = session_token {
                        out.push(t.expose().to_string());
                    }
                }
            }
            StorageConfig::Gcs(c) => {
                if let GcsCredentials::ServiceAccountKey(k) = &c.credentials {
                    out.push(k.expose().to_string());
                }
            }
            StorageConfig::Azure(c) => match &c.credentials {
                AzureCredentials::AccessKey(k) => out.push(k.expose().to_string()),
                AzureCredentials::SasToken(t) => {
                    out.push(t.expose().to_string());
                    out.extend(sas_pairs(t).into_iter().map(|(_, v)| v));
                }
                _ => {}
            },
            _ => {}
        }
        out.retain(|s| s.len() >= 4);
        out
    }
}

/// Parse a SAS token (`sv=...&sig=...`, optionally with a leading `?`).
pub(crate) fn sas_pairs(token: &Secret) -> Vec<(String, String)> {
    token
        .expose()
        .trim()
        .trim_start_matches('?')
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .filter(|(k, _)| !k.is_empty())
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn unset_or_unknown_kind_is_an_error() {
        assert!(StorageConfig::from_lookup(env(&[]))
            .unwrap_err()
            .to_string()
            .contains("SHACORE_STORAGE is not set"));
        assert!(StorageConfig::from_lookup(env(&[("SHACORE_STORAGE", "ftp")])).is_err());
    }

    #[test]
    fn memory_and_local_need_nothing_else() {
        assert_eq!(
            StorageConfig::from_lookup(env(&[("SHACORE_STORAGE", "memory")])).unwrap(),
            StorageConfig::Memory
        );
        let c = StorageConfig::from_lookup(env(&[("SHACORE_STORAGE", "local")])).unwrap();
        assert_eq!(
            c,
            StorageConfig::Local {
                root: "uploads".into()
            }
        );
    }

    #[test]
    fn s3_ambient_explicit_anonymous_and_half_pairs() {
        let base = [
            ("SHACORE_STORAGE", "s3"),
            ("SHACORE_STORAGE_BUCKET", "my-bucket"),
        ];
        let c = StorageConfig::from_lookup(env(&base)).unwrap();
        assert!(matches!(&c, StorageConfig::S3(s) if s.credentials == S3Credentials::Ambient));

        let mut explicit = base.to_vec();
        explicit.extend([
            ("SHACORE_STORAGE_ACCESS_KEY_ID", "AKIATESTONLY"),
            (
                "SHACORE_STORAGE_SECRET_ACCESS_KEY",
                "dummy-secret-for-tests",
            ),
            ("SHACORE_STORAGE_REGION", "eu-west-1"),
        ]);
        let StorageConfig::S3(s) = StorageConfig::from_lookup(env(&explicit)).unwrap() else {
            panic!()
        };
        assert_eq!(s.region.as_deref(), Some("eu-west-1"));
        assert!(matches!(s.credentials, S3Credentials::Static { .. }));

        let mut anon = base.to_vec();
        anon.push(("SHACORE_STORAGE_ANONYMOUS", "1"));
        assert!(matches!(StorageConfig::from_lookup(env(&anon)).unwrap(),
            StorageConfig::S3(s) if s.credentials == S3Credentials::Anonymous));

        let mut half = base.to_vec();
        half.push(("SHACORE_STORAGE_ACCESS_KEY_ID", "AKIATESTONLY"));
        let msg = StorageConfig::from_lookup(env(&half))
            .unwrap_err()
            .to_string();
        assert!(msg.contains("SHACORE_STORAGE_SECRET_ACCESS_KEY"), "{msg}");

        let mut conflict = base.to_vec();
        conflict.extend([
            ("SHACORE_STORAGE_ANONYMOUS", "1"),
            ("SHACORE_STORAGE_ACCESS_KEY_ID", "A"),
            (
                "SHACORE_STORAGE_SECRET_ACCESS_KEY",
                "dummy-secret-for-tests",
            ),
        ]);
        assert!(StorageConfig::from_lookup(env(&conflict)).is_err());
        assert!(
            StorageConfig::from_lookup(env(&[("SHACORE_STORAGE", "s3")]))
                .unwrap_err()
                .to_string()
                .contains("SHACORE_STORAGE_BUCKET")
        );
    }

    #[test]
    fn placeholders_are_rejected_without_echoing_anything_secret() {
        let e = env(&[
            ("SHACORE_STORAGE", "s3"),
            ("SHACORE_STORAGE_BUCKET", "b"),
            ("SHACORE_STORAGE_ACCESS_KEY_ID", "AKIATESTONLY"),
            ("SHACORE_STORAGE_SECRET_ACCESS_KEY", "REPLACE_ME"),
        ]);
        let msg = StorageConfig::from_lookup(e).unwrap_err().to_string();
        assert!(
            msg.contains("secret access key") && msg.contains("placeholder"),
            "{msg}"
        );
    }

    #[test]
    fn plain_http_endpoints_need_an_explicit_opt_in() {
        let mut c = S3Config::new("b");
        c.endpoint = Some("http://localhost:9000".into());
        assert!(StorageConfig::S3(c.clone())
            .validate()
            .unwrap_err()
            .to_string()
            .contains("allow_http"));
        c.allow_http = true;
        assert!(StorageConfig::S3(c.clone()).validate().is_ok());
        c.endpoint = Some("ftp://x".into());
        assert!(StorageConfig::S3(c).validate().is_err());
    }

    #[test]
    fn bucket_names_are_checked() {
        for bad in ["", "a/b", "has space"] {
            assert!(
                StorageConfig::S3(S3Config::new(bad)).validate().is_err(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn gcs_and_azure_env_parsing() {
        let g = StorageConfig::from_lookup(env(&[
            ("SHACORE_STORAGE", "gcs"),
            ("SHACORE_STORAGE_BUCKET", "b"),
            ("SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH", "/etc/sa.json"),
        ]))
        .unwrap();
        assert!(
            matches!(g, StorageConfig::Gcs(c) if c.credentials == GcsCredentials::ServiceAccountPath("/etc/sa.json".into()))
        );

        let both = StorageConfig::from_lookup(env(&[
            ("SHACORE_STORAGE", "gcs"),
            ("SHACORE_STORAGE_BUCKET", "b"),
            ("SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_PATH", "/x"),
            ("SHACORE_STORAGE_GCS_SERVICE_ACCOUNT_KEY", "{\"k\":1}"),
        ]));
        assert!(both.is_err());

        let a = StorageConfig::from_lookup(env(&[
            ("SHACORE_STORAGE", "azure"),
            ("SHACORE_STORAGE_BUCKET", "container"),
            ("SHACORE_STORAGE_AZURE_ACCOUNT", "acct"),
            (
                "SHACORE_STORAGE_AZURE_SAS_TOKEN",
                "sv=2022&sig=abcdef123456",
            ),
        ]))
        .unwrap();
        assert!(
            matches!(a, StorageConfig::Azure(c) if matches!(c.credentials, AzureCredentials::SasToken(_)))
        );

        let bad_sas = StorageConfig::from_lookup(env(&[
            ("SHACORE_STORAGE", "azure"),
            ("SHACORE_STORAGE_BUCKET", "c"),
            ("SHACORE_STORAGE_AZURE_ACCOUNT", "acct"),
            ("SHACORE_STORAGE_AZURE_SAS_TOKEN", "notaquerystring"),
        ]));
        assert!(bad_sas.unwrap_err().to_string().contains("SAS token"));
    }

    #[test]
    fn debug_output_of_a_full_config_contains_no_secret() {
        let c = StorageConfig::S3(S3Config {
            credentials: S3Credentials::Static {
                access_key_id: "AKIATESTONLY".into(),
                secret_access_key: Secret::new("dummy-secret-for-tests"),
                session_token: Some(Secret::new("dummy-session-token")),
            },
            ..S3Config::new("b")
        });
        let dbg = format!("{c:?} {c:#?}");
        assert!(
            !dbg.contains("dummy-secret") && !dbg.contains("dummy-session"),
            "{dbg}"
        );
    }

    #[test]
    fn sas_values_are_collected_for_scrubbing() {
        let c = StorageConfig::Azure(AzureConfig {
            credentials: AzureCredentials::SasToken(Secret::new(
                "?sv=2022-11-02&sig=SIGNATUREVALUE",
            )),
            ..AzureConfig::new("a", "c")
        });
        let s = c.secrets();
        assert!(s.iter().any(|x| x == "SIGNATUREVALUE"), "{s:?}");
    }
}
