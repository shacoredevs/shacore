//! Turning a [`StorageConfig`] into an `object_store` implementation.
//!
//! Cloud providers sit behind Cargo features (`s3`, `gcs`, `azure`); asking
//! for one that is not compiled in is a clear configuration error rather
//! than a silent fallback.

use std::sync::Arc;

use object_store::ObjectStore;
use shacore_core::error::ShacoreError;

use crate::config::StorageConfig;

#[cfg(not(all(feature = "s3", feature = "gcs", feature = "azure")))]
fn missing_feature(provider: &str, feature: &str) -> ShacoreError {
    ShacoreError::Config(format!(
        "{provider} storage is configured but shacore-storage was built without the `{feature}` feature"
    ))
}

/// Replace every known secret in `text` with `[redacted]`.
pub(crate) fn scrub(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for s in secrets {
        if !s.is_empty() {
            out = out.replace(s.as_str(), "[redacted]");
        }
    }
    out
}

pub(crate) fn build(config: &StorageConfig) -> Result<Arc<dyn ObjectStore>, ShacoreError> {
    #[cfg(any(feature = "s3", feature = "gcs", feature = "azure"))]
    let secrets = config.secrets();
    #[cfg(any(feature = "s3", feature = "gcs", feature = "azure"))]
    let fail = |what: &str, e: object_store::Error| {
        ShacoreError::Config(format!(
            "failed to configure {what} storage: {}",
            scrub(&e.to_string(), &secrets)
        ))
    };
    match config {
        StorageConfig::Memory => Ok(Arc::new(object_store::memory::InMemory::new())),
        StorageConfig::Local { root } => {
            std::fs::create_dir_all(root).map_err(|e| {
                ShacoreError::Infra(format!(
                    "failed to create local storage root `{}`: {e}",
                    root.display()
                ))
            })?;
            let store =
                object_store::local::LocalFileSystem::new_with_prefix(root).map_err(|e| {
                    ShacoreError::Infra(format!("failed to open local storage root: {e}"))
                })?;
            Ok(Arc::new(store))
        }
        #[cfg(feature = "s3")]
        StorageConfig::S3(c) => {
            use crate::config::S3Credentials;
            use object_store::aws::AmazonS3Builder;
            let mut b = match c.credentials {
                S3Credentials::Ambient => AmazonS3Builder::from_env(),
                _ => AmazonS3Builder::new(),
            };
            b = b.with_bucket_name(&c.bucket).with_allow_http(c.allow_http);
            if let Some(r) = &c.region {
                b = b.with_region(r);
            }
            if let Some(e) = &c.endpoint {
                b = b.with_endpoint(e);
            }
            match &c.credentials {
                S3Credentials::Ambient => {}
                S3Credentials::Anonymous => b = b.with_skip_signature(true),
                S3Credentials::Static {
                    access_key_id,
                    secret_access_key,
                    session_token,
                } => {
                    b = b
                        .with_access_key_id(access_key_id)
                        .with_secret_access_key(secret_access_key.expose());
                    if let Some(t) = session_token {
                        b = b.with_token(t.expose());
                    }
                }
            }
            Ok(Arc::new(b.build().map_err(|e| fail("S3", e))?))
        }
        #[cfg(not(feature = "s3"))]
        StorageConfig::S3(_) => Err(missing_feature("S3", "s3")),
        #[cfg(feature = "gcs")]
        StorageConfig::Gcs(c) => {
            use crate::config::GcsCredentials;
            use object_store::gcp::GoogleCloudStorageBuilder;
            let mut b = match c.credentials {
                GcsCredentials::Ambient => GoogleCloudStorageBuilder::from_env(),
                _ => GoogleCloudStorageBuilder::new(),
            };
            b = b.with_bucket_name(&c.bucket);
            match &c.credentials {
                GcsCredentials::Ambient => {}
                GcsCredentials::Anonymous => b = b.with_skip_signature(true),
                GcsCredentials::ServiceAccountKey(k) => b = b.with_service_account_key(k.expose()),
                GcsCredentials::ServiceAccountPath(p) => {
                    b = b.with_service_account_path(p.to_string_lossy())
                }
            }
            Ok(Arc::new(b.build().map_err(|e| fail("GCS", e))?))
        }
        #[cfg(not(feature = "gcs"))]
        StorageConfig::Gcs(_) => Err(missing_feature("GCS", "gcs")),
        #[cfg(feature = "azure")]
        StorageConfig::Azure(c) => {
            use crate::config::{sas_pairs, AzureCredentials};
            use object_store::azure::MicrosoftAzureBuilder;
            let mut b = match c.credentials {
                AzureCredentials::Ambient => MicrosoftAzureBuilder::from_env(),
                _ => MicrosoftAzureBuilder::new(),
            };
            b = b
                .with_account(&c.account)
                .with_container_name(&c.container)
                .with_allow_http(c.allow_http);
            if let Some(e) = &c.endpoint {
                b = b.with_endpoint(e.clone());
            }
            match &c.credentials {
                AzureCredentials::Ambient => {}
                AzureCredentials::Anonymous => b = b.with_skip_signature(true),
                AzureCredentials::AccessKey(k) => b = b.with_access_key(k.expose()),
                AzureCredentials::SasToken(t) => b = b.with_sas_authorization(sas_pairs(t)),
            }
            Ok(Arc::new(b.build().map_err(|e| fail("Azure", e))?))
        }
        #[cfg(not(feature = "azure"))]
        StorageConfig::Azure(_) => Err(missing_feature("Azure", "azure")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_replaces_every_occurrence_and_ignores_empty_secrets() {
        let s = scrub(
            "GET /b?sig=SECRETSIG failed; token SECRETSIG again",
            &["SECRETSIG".into(), String::new()],
        );
        assert!(!s.contains("SECRETSIG"));
        assert_eq!(s.matches("[redacted]").count(), 2);
    }

    #[cfg(not(feature = "s3"))]
    #[test]
    fn a_provider_that_is_not_compiled_in_is_a_clear_error() {
        let e = build(&StorageConfig::S3(crate::config::S3Config::new("b")))
            .err()
            .unwrap();
        assert!(e.to_string().contains("`s3` feature"));
    }
}
