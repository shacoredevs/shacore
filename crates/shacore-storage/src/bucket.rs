//! [`Bucket`](crate::bucket::Bucket): a thin, provider-agnostic wrapper
//! around [`object_store::ObjectStore`](object_store::ObjectStore).

use crate::config::StorageConfig;
use bytes::Bytes;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt, PutPayload};
use shacore_core::error::ShacoreError;
use std::sync::Arc;

/// A provider-agnostic handle to an object storage bucket.
///
/// Construction picks the backend ([`Bucket::in_memory`],
/// [`Bucket::local`], [`Bucket::from_config`] / [`Bucket::from_env`] for
/// S3, GCS and Azure with credentials, or [`Bucket::new`] with your own
/// `object_store::ObjectStore`), but every operation after that (`upload`, `download`, `delete`, `exists`)
/// is identical regardless of which backend is underneath.
///
/// Cheaply cloneable — `Bucket` is a thin wrapper around an
/// `Arc<dyn ObjectStore>`.
#[derive(Clone)]
pub struct Bucket {
    store: Arc<dyn ObjectStore>,
    /// Credential strings to scrub from any error text before it leaves
    /// this type (a failing request URL can contain a SAS signature).
    redact: Arc<[String]>,
}

impl Bucket {
    /// Wrap an already-constructed `object_store::ObjectStore` as a
    /// `Bucket`: the escape hatch for a provider or credential scheme
    /// [`StorageConfig`] doesn't cover.
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self {
            store,
            redact: Arc::from(Vec::new()),
        }
    }

    /// Build a bucket from a [`StorageConfig`]: local, in-memory, or a cloud
    /// provider with the credentials the config carries.
    ///
    /// Nothing touches the network here (clients connect lazily); call
    /// [`Bucket::check_access`] at startup to find out *now* whether the
    /// credentials and bucket actually work.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Config`] if the config is invalid, or names a cloud
    /// provider whose Cargo feature (`s3`, `gcs`, `azure`) is not enabled.
    pub fn from_config(config: &StorageConfig) -> Result<Self, ShacoreError> {
        config.validate()?;
        let store = crate::cloud::build(config)?;
        Ok(Self {
            store,
            redact: Arc::from(config.secrets()),
        })
    }

    /// [`Bucket::from_config`] with the config read from `SHACORE_STORAGE*`
    /// environment variables (see [`crate::config`] for the list).
    ///
    /// # Errors
    ///
    /// See [`StorageConfig::from_env`] and [`Bucket::from_config`].
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::from_config(&StorageConfig::from_env()?)
    }

    /// Verify that the bucket is reachable and the credentials are accepted,
    /// by asking for an object that should not exist: "not found" proves the
    /// request was authenticated and authorized, while `403`, a DNS failure
    /// or a bad bucket name is an error. Call it once at startup (or from a
    /// readiness probe) so a bad credential fails fast instead of on the
    /// first upload.
    ///
    /// Needs read permission on the bucket. A write-only credential will
    /// report failure here even though uploads work.
    ///
    /// # Errors
    ///
    /// [`ShacoreError::Infra`] (credentials scrubbed) if the check fails.
    pub async fn check_access(&self) -> Result<(), ShacoreError> {
        let path = Path::from(".shacore-access-check");
        match self.store.head(&path).await {
            Ok(_) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(self.infra(format!("storage access check failed: {e}"))),
        }
    }

    /// An `Infra` error with every known secret scrubbed from the text.
    fn infra(&self, msg: String) -> ShacoreError {
        ShacoreError::Infra(crate::cloud::scrub(&msg, &self.redact))
    }

    /// A bucket backed by an in-memory store. For tests — data doesn't
    /// survive past the `Bucket`'s own lifetime, and isn't shared
    /// between separate `Bucket::in_memory()` calls.
    pub fn in_memory() -> Self {
        Self::new(Arc::new(object_store::memory::InMemory::new()))
    }

    /// A bucket backed by the local filesystem, rooted at `root`. Useful
    /// for local development and tests that need data to actually
    /// persist to disk (unlike [`Bucket::in_memory`]).
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if `root` can't be used as a
    /// storage root (e.g. it doesn't exist and can't be created, or
    /// isn't a directory).
    pub fn local(root: impl AsRef<std::path::Path>) -> Result<Self, ShacoreError> {
        let root = root.as_ref();
        // `object_store::local::LocalFileSystem::new_with_prefix` requires
        // `root` to already exist (it canonicalizes the path, which fails
        // on a missing directory) — it does NOT create it, despite that
        // being the more convenient behavior for exactly the local-dev use
        // case this constructor exists for. This bug was caught during a
        // real end-to-end run of `examples/mvp-api-service` (a fresh
        // checkout has no `./uploads` directory yet) rather than by this
        // crate's own test suite, which happened to only ever call
        // `Bucket::local` against a `tempfile::tempdir()` — already
        // created by the time `local()` sees it, masking the gap.
        std::fs::create_dir_all(root).map_err(|e| {
            ShacoreError::Infra(format!(
                "failed to create local storage root `{}`: {e}",
                root.display()
            ))
        })?;
        let store = object_store::local::LocalFileSystem::new_with_prefix(root)
            .map_err(|e| ShacoreError::Infra(format!("failed to open local storage root: {e}")))?;
        Ok(Self::new(Arc::new(store)))
    }

    /// Upload `data` to `key`, overwriting anything already there.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store rejects
    /// the write (permissions, network failure against a real cloud
    /// backend, disk full, etc.).
    ///
    /// # Examples
    ///
    /// ```
    /// # let rt = tokio::runtime::Runtime::new().unwrap();
    /// # rt.block_on(async {
    /// use shacore_storage::Bucket;
    ///
    /// let bucket = Bucket::in_memory();
    /// bucket.upload("hello.txt", "hello world").await.unwrap();
    /// let data = bucket.download("hello.txt").await.unwrap();
    /// assert_eq!(&data[..], b"hello world");
    /// # });
    /// ```
    pub async fn upload(&self, key: &str, data: impl Into<Bytes>) -> Result<(), ShacoreError> {
        let path = Path::from(key);
        self.store
            .put(&path, PutPayload::from(data.into()))
            .await
            .map_err(|e| self.infra(format!("upload failed for `{key}`: {e}")))?;
        Ok(())
    }

    /// Download the full contents of `key` into memory.
    ///
    /// For large objects where buffering the whole thing in memory isn't
    /// appropriate, streaming download is a real, separate feature not
    /// built here yet — see the crate-level docs.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if `key` doesn't exist or the
    /// underlying store fails to read it.
    pub async fn download(&self, key: &str) -> Result<Bytes, ShacoreError> {
        let path = Path::from(key);
        let result = self
            .store
            .get(&path)
            .await
            .map_err(|e| self.infra(format!("download failed for `{key}`: {e}")))?;
        result
            .bytes()
            .await
            .map_err(|e| self.infra(format!("failed to read body for `{key}`: {e}")))
    }

    /// Delete `key`. Deleting a key that doesn't exist is *not* an
    /// error — matches `object_store`'s own delete semantics (idempotent
    /// delete), which is usually what callers actually want.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails for
    /// a reason other than "already doesn't exist".
    pub async fn delete(&self, key: &str) -> Result<(), ShacoreError> {
        let path = Path::from(key);
        match self.store.delete(&path).await {
            Ok(()) => Ok(()),
            Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(self.infra(format!("delete failed for `{key}`: {e}"))),
        }
    }

    /// Check whether `key` exists.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails for
    /// a reason other than "doesn't exist" (a real network/permissions
    /// failure, as opposed to a clean "not found" answer).
    pub async fn exists(&self, key: &str) -> Result<bool, ShacoreError> {
        let path = Path::from(key);
        match self.store.head(&path).await {
            Ok(_) => Ok(true),
            Err(object_store::Error::NotFound { .. }) => Ok(false),
            Err(e) => Err(self.infra(format!("exists check failed for `{key}`: {e}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `object_store` already strips most credentials from its errors; this
    /// proves our own scrubbing layer is wired into every error path, using
    /// a "secret" that deliberately appears in the error text (the key).
    #[tokio::test]
    async fn configured_secrets_are_scrubbed_from_every_error_path() {
        let bucket = Bucket {
            store: Arc::new(object_store::memory::InMemory::new()),
            redact: Arc::from(vec!["needle-secret".to_string()]),
        };
        let key = "dir/needle-secret.txt";
        let e = bucket.download(key).await.unwrap_err().to_string();
        assert!(!e.contains("needle-secret"), "{e}");
        assert!(e.contains("[redacted]"), "{e}");
        let bad = bucket.upload("", "x").await;
        if let Err(e) = bad {
            assert!(!e.to_string().contains("needle-secret"));
        }
    }

    #[tokio::test]
    async fn round_trips_data_through_memory_backend() {
        let bucket = Bucket::in_memory();
        bucket.upload("hello.txt", "hello world").await.unwrap();
        let data = bucket.download("hello.txt").await.unwrap();
        assert_eq!(&data[..], b"hello world");
    }

    #[tokio::test]
    async fn exists_reflects_upload_and_delete() {
        let bucket = Bucket::in_memory();
        assert!(!bucket.exists("k").await.unwrap());

        bucket.upload("k", "x").await.unwrap();
        assert!(bucket.exists("k").await.unwrap());

        bucket.delete("k").await.unwrap();
        assert!(!bucket.exists("k").await.unwrap());
    }

    #[tokio::test]
    async fn deleting_a_missing_key_is_not_an_error() {
        let bucket = Bucket::in_memory();
        bucket
            .delete("never-existed")
            .await
            .expect("delete of a missing key should be idempotent, not an error");
    }

    #[tokio::test]
    async fn download_of_missing_key_errors() {
        let bucket = Bucket::in_memory();
        let result = bucket.download("nope").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn upload_overwrites_existing_key() {
        let bucket = Bucket::in_memory();
        bucket.upload("k", "first").await.unwrap();
        bucket.upload("k", "second").await.unwrap();
        let data = bucket.download("k").await.unwrap();
        assert_eq!(&data[..], b"second");
    }

    /// Security regression: a hostile key (typically a client-supplied
    /// upload filename) must never read or write outside the bucket root.
    #[tokio::test]
    async fn local_backend_cannot_escape_its_root_via_dot_dot_keys() {
        let outer = tempfile::tempdir().unwrap();
        let root = outer.path().join("bucket");
        let bucket = Bucket::local(&root).unwrap();
        std::fs::write(outer.path().join("secret.txt"), "top secret").unwrap();

        for hostile in [
            "../escape.txt",
            "a/../../escape.txt",
            "/abs/../../escape.txt",
            "..%2Fescape.txt",
        ] {
            // Either refused or safely contained inside the root — never outside it.
            let _ = bucket.upload(hostile, "pwned").await;
            assert!(
                !outer.path().join("escape.txt").exists(),
                "key {hostile:?} wrote outside the bucket root"
            );
        }
        for hostile in ["../secret.txt", "a/../../secret.txt"] {
            if let Ok(data) = bucket.download(hostile).await {
                assert_ne!(
                    &data[..],
                    b"top secret",
                    "key {hostile:?} read outside the bucket root"
                );
            }
        }
    }

    #[tokio::test]
    async fn local_filesystem_backend_round_trips_via_tempdir() {
        let dir = tempfile::tempdir().expect("failed to create tempdir for test");
        let bucket = Bucket::local(dir.path()).expect("failed to open local bucket");

        bucket.upload("a/b/c.txt", "nested").await.unwrap();
        let data = bucket.download("a/b/c.txt").await.unwrap();
        assert_eq!(&data[..], b"nested");

        assert!(bucket.exists("a/b/c.txt").await.unwrap());
        bucket.delete("a/b/c.txt").await.unwrap();
        assert!(!bucket.exists("a/b/c.txt").await.unwrap());
    }

    #[tokio::test]
    async fn local_creates_a_missing_root_directory() {
        // Regression test for the bug described in `Bucket::local`'s own
        // source comment: a root that doesn't exist yet (here, a nested
        // path under a tempdir that was never explicitly created) must
        // still work, not fail with "no such file or directory."
        let dir = tempfile::tempdir().expect("failed to create tempdir for test");
        let nested_root = dir.path().join("does/not/exist/yet");
        assert!(!nested_root.exists());

        let bucket = Bucket::local(&nested_root).expect("Bucket::local should create the root");
        assert!(nested_root.is_dir());

        bucket.upload("k", "hello").await.unwrap();
        assert_eq!(&bucket.download("k").await.unwrap()[..], b"hello");
    }
}
