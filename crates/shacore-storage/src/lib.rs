//! # shacore-storage
//!
//! Provider-agnostic object storage for shacore services: a [`Bucket`]
//! wrapping [`object_store::ObjectStore`], so the same application code
//! runs against S3, GCS, Azure Blob, local disk, or an in-memory store,
//! switchable by configuration rather than code changes — the same idea
//! as `encore.dev/storage/objects`'s provider-agnostic `Bucket`.
//!
//! # Cloud providers and credentials
//!
//! S3 (and S3-compatible services), Google Cloud Storage and Azure Blob are
//! behind the `s3`, `gcs` and `azure` Cargo features. Describe the target
//! and credentials with a [`StorageConfig`] (see [`config`] for the full
//! table of options and environment variables), then:
//!
//! ```no_run
//! # async fn demo() -> Result<(), shacore_core::error::ShacoreError> {
//! use shacore_storage::Bucket;
//!
//! // Reads SHACORE_STORAGE=s3|gcs|azure|local|memory and friends.
//! let bucket = Bucket::from_env()?;
//! bucket.check_access().await?; // fail at startup, not on the first upload
//! bucket.upload("report.pdf", "...").await?;
//! # Ok(()) }
//! ```
//!
//! Prefer ambient credentials (IAM roles, workload identity) in production;
//! explicit keys are for CI, local development and platforms without them.
//! Secrets are held in [`Secret`] (redacted `Debug`) and scrubbed from error
//! messages.
//!
//! # Current status
//!
//! `publish = false`. Local, in-memory, configuration, credential handling,
//! request signing and error scrubbing are tested without any cloud account
//! (the cloud tests use dummy credentials against a local fake endpoint).
//! **No request has been made to real S3, GCS or Azure**, and GCS
//! authentication and Azure managed identity have not been exercised at all.
//! Listing objects, streaming transfers and signed URLs are not implemented:
//! upload / download / delete / exists / `check_access` is the whole surface.

#![deny(missing_docs)]

/// [`Bucket`]: the provider-agnostic object storage handle.
pub mod bucket;

/// Where a bucket lives and how to authenticate to it.
pub mod config;

/// Turning a config into a store; cloud providers behind Cargo features.
mod cloud;

/// A string that never prints itself.
pub mod secret;

pub use config::{
    AzureConfig, AzureCredentials, GcsConfig, GcsCredentials, S3Config, S3Credentials,
    StorageConfig,
};
pub use secret::Secret;

/// Re-exported at the crate root for convenience:
/// `shacore_storage::Bucket` instead of `shacore_storage::bucket::Bucket`.
pub use bucket::Bucket;
