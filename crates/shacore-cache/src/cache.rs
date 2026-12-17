//! [`Cache`](crate::cache::Cache): a key-value cache with optional
//! per-entry expiry, backed by either a real Redis connection or an
//! in-memory store.

use bytes::Bytes;
use redis::aio::ConnectionManager;
use redis::AsyncCommands;
use shacore_core::error::ShacoreError;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A key-value cache, backed by Redis or an in-memory store.
///
/// Cheaply cloneable — both backends are wrapped in `Arc` (Redis's
/// `ConnectionManager` is itself designed to be cloned cheaply and shares
/// its underlying connection across clones; the in-memory backend shares
/// its `HashMap` the same way).
#[derive(Clone)]
pub struct Cache {
    backend: Backend,
}

#[derive(Clone)]
enum Backend {
    Redis(ConnectionManager),
    Memory(Arc<Mutex<HashMap<String, Entry>>>),
}

#[derive(Clone)]
struct Entry {
    value: Bytes,
    expires_at: Option<Instant>,
}

impl Entry {
    fn is_expired(&self) -> bool {
        matches!(self.expires_at, Some(at) if Instant::now() >= at)
    }
}

impl Cache {
    /// Connect to Redis using a connection URL
    /// (`redis://[:password@]host[:port][/db]`).
    ///
    /// Uses Redis's own `ConnectionManager`, which reconnects
    /// automatically on a dropped connection — callers don't need to
    /// retry connection failures themselves, only real command errors.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if `url` can't be parsed as a Redis
    /// connection string, or if the initial connection attempt fails.
    pub async fn redis(url: &str) -> Result<Self, ShacoreError> {
        let client = redis::Client::open(url)
            .map_err(|e| ShacoreError::Infra(format!("invalid redis URL: {e}")))?;
        let manager = ConnectionManager::new(client)
            .await
            .map_err(|e| ShacoreError::Infra(format!("failed to connect to redis: {e}")))?;
        Ok(Self {
            backend: Backend::Redis(manager),
        })
    }

    /// Connect to Redis using a URL read from the environment.
    ///
    /// Looks for `{NAME}_REDIS_URL` first (`NAME` uppercased — e.g.
    /// `Cache::from_env("sessions")` looks for `SESSIONS_REDIS_URL`),
    /// falling back to a plain `REDIS_URL` if that's not set — the same
    /// naming convention as
    /// [`Database::from_env`](https://docs.rs/shacore-sqldb/latest/shacore_sqldb/struct.Database.html#method.from_env),
    /// so one service can hold more than one named cache without the
    /// environment variables colliding.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Config`] if neither environment variable is
    /// set, or [`ShacoreError::Infra`] if the URL is set but connecting
    /// fails.
    pub async fn from_env(name: &str) -> Result<Self, ShacoreError> {
        let env_key = format!("{}_REDIS_URL", name.to_uppercase());
        let url = resolve_url(
            &env_key,
            std::env::var(&env_key).ok(),
            std::env::var("REDIS_URL").ok(),
        )?;
        Self::redis(&url).await
    }

    /// A cache backed by an in-memory store. For local development and
    /// tests — nothing here is shared between separate
    /// `Cache::in_memory()` calls, or persists past this `Cache`'s own
    /// lifetime.
    pub fn in_memory() -> Self {
        Self {
            backend: Backend::Memory(Arc::new(Mutex::new(HashMap::new()))),
        }
    }

    /// Store `value` under `key`, with no expiry — it stays until
    /// explicitly [`deleted`](Cache::delete) or evicted by the backend
    /// (Redis's own memory-pressure eviction policy, if configured; the
    /// in-memory backend never evicts on its own).
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store rejects the
    /// write.
    pub async fn set(&self, key: &str, value: impl Into<Bytes>) -> Result<(), ShacoreError> {
        self.set_inner(key, value.into(), None).await
    }

    /// Store `value` under `key`, expiring automatically after `ttl`.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store rejects the
    /// write.
    ///
    /// # Examples
    ///
    /// ```
    /// # let rt = tokio::runtime::Runtime::new().unwrap();
    /// # rt.block_on(async {
    /// use shacore_cache::Cache;
    /// use std::time::Duration;
    ///
    /// let cache = Cache::in_memory();
    /// cache.set_with_ttl("session:abc", "user-42", Duration::from_secs(60)).await.unwrap();
    /// assert_eq!(cache.get("session:abc").await.unwrap().unwrap(), "user-42");
    /// # });
    /// ```
    pub async fn set_with_ttl(
        &self,
        key: &str,
        value: impl Into<Bytes>,
        ttl: Duration,
    ) -> Result<(), ShacoreError> {
        self.set_inner(key, value.into(), Some(ttl)).await
    }

    async fn set_inner(
        &self,
        key: &str,
        value: Bytes,
        ttl: Option<Duration>,
    ) -> Result<(), ShacoreError> {
        match &self.backend {
            Backend::Redis(manager) => {
                let mut conn = manager.clone();
                let result: Result<(), redis::RedisError> = match ttl {
                    Some(ttl) => conn.set_ex(key, value.to_vec(), ttl.as_secs().max(1)).await,
                    None => conn.set(key, value.to_vec()).await,
                };
                result
                    .map_err(|e| ShacoreError::Infra(format!("cache set failed for `{key}`: {e}")))
            }
            Backend::Memory(store) => {
                let mut store = store
                    .lock()
                    .expect("in-memory cache mutex poisoned by an earlier panic");
                store.insert(
                    key.to_string(),
                    Entry {
                        value,
                        expires_at: ttl.map(|ttl| Instant::now() + ttl),
                    },
                );
                Ok(())
            }
        }
    }

    /// Atomically store `value` under `key` for `ttl` **only if the key is
    /// not already present**. Returns `true` if this call stored it, `false`
    /// if someone else already holds the key.
    ///
    /// This is the building block for lightweight distributed locks and
    /// "do this once across all replicas" guards: the first caller wins and
    /// the entry vanishes by itself after `ttl`, so a crashed holder can't
    /// block everyone forever. On Redis it is a single `SET key value NX PX`,
    /// which is atomic across processes; on the in-memory backend it is
    /// atomic within the process only.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails.
    ///
    /// # Examples
    ///
    /// ```
    /// # let rt = tokio::runtime::Runtime::new().unwrap();
    /// # rt.block_on(async {
    /// use shacore_cache::Cache;
    /// use std::time::Duration;
    ///
    /// let cache = Cache::in_memory();
    /// assert!(cache.set_if_absent("lock:job", "replica-1", Duration::from_secs(30)).await.unwrap());
    /// assert!(!cache.set_if_absent("lock:job", "replica-2", Duration::from_secs(30)).await.unwrap());
    /// # });
    /// ```
    pub async fn set_if_absent(
        &self,
        key: &str,
        value: impl Into<Bytes>,
        ttl: Duration,
    ) -> Result<bool, ShacoreError> {
        let value = value.into();
        match &self.backend {
            Backend::Redis(manager) => {
                let mut conn = manager.clone();
                let reply: Option<String> = redis::cmd("SET")
                    .arg(key)
                    .arg(value.to_vec())
                    .arg("NX")
                    .arg("PX")
                    .arg(u64::try_from(ttl.as_millis().max(1)).unwrap_or(u64::MAX))
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| {
                        ShacoreError::Infra(format!("cache set_if_absent failed for `{key}`: {e}"))
                    })?;
                Ok(reply.is_some())
            }
            Backend::Memory(store) => {
                let mut store = store
                    .lock()
                    .expect("in-memory cache mutex poisoned by an earlier panic");
                let now = Instant::now();
                if let Some(existing) = store.get(key) {
                    if existing.expires_at.is_none_or(|t| t > now) {
                        return Ok(false);
                    }
                }
                store.insert(
                    key.to_string(),
                    Entry {
                        value,
                        expires_at: Some(now + ttl),
                    },
                );
                Ok(true)
            }
        }
    }

    /// Fetch the value stored under `key`, or `None` if it isn't present
    /// (never seen, deleted, or expired) — a cache miss is a routine,
    /// expected outcome, not an error.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails for a
    /// reason other than "key not present" (a real connection failure, as
    /// opposed to a clean miss).
    pub async fn get(&self, key: &str) -> Result<Option<Bytes>, ShacoreError> {
        match &self.backend {
            Backend::Redis(manager) => {
                let mut conn = manager.clone();
                let result: Option<Vec<u8>> = conn.get(key).await.map_err(|e| {
                    ShacoreError::Infra(format!("cache get failed for `{key}`: {e}"))
                })?;
                Ok(result.map(Bytes::from))
            }
            Backend::Memory(store) => {
                let mut store = store
                    .lock()
                    .expect("in-memory cache mutex poisoned by an earlier panic");
                match store.get(key) {
                    Some(entry) if entry.is_expired() => {
                        store.remove(key);
                        Ok(None)
                    }
                    Some(entry) => Ok(Some(entry.value.clone())),
                    None => Ok(None),
                }
            }
        }
    }

    /// Remove `key`. Removing a key that isn't present is *not* an error —
    /// the same idempotent-delete reasoning as
    /// [`Bucket::delete`](https://docs.rs/shacore-storage/latest/shacore_storage/struct.Bucket.html#method.delete):
    /// it's usually what callers actually want.
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails for a
    /// reason other than "already not present".
    pub async fn delete(&self, key: &str) -> Result<(), ShacoreError> {
        match &self.backend {
            Backend::Redis(manager) => {
                let mut conn = manager.clone();
                let _: i64 = conn.del(key).await.map_err(|e| {
                    ShacoreError::Infra(format!("cache delete failed for `{key}`: {e}"))
                })?;
                Ok(())
            }
            Backend::Memory(store) => {
                let mut store = store
                    .lock()
                    .expect("in-memory cache mutex poisoned by an earlier panic");
                store.remove(key);
                Ok(())
            }
        }
    }

    /// Check whether `key` is present (and not expired).
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Infra`] if the underlying store fails.
    pub async fn exists(&self, key: &str) -> Result<bool, ShacoreError> {
        Ok(self.get(key).await?.is_some())
    }
}

/// The actual env-var resolution logic behind [`Cache::from_env`], split
/// out the same way as `shacore_sqldb::database::resolve_url` and
/// `shacore_core::config::Config`'s equivalent — deterministic tests for
/// every branch, no real environment mutation, no real connection needed.
fn resolve_url(
    env_key: &str,
    named_url: Option<String>,
    generic_url: Option<String>,
) -> Result<String, ShacoreError> {
    named_url.or(generic_url).ok_or_else(|| {
        ShacoreError::Config(format!("no redis URL found: set {env_key} or REDIS_URL"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn round_trips_data_through_memory_backend() {
        let cache = Cache::in_memory();
        cache.set("k", "hello").await.unwrap();
        assert_eq!(cache.get("k").await.unwrap().unwrap(), "hello");
    }

    #[tokio::test]
    async fn set_if_absent_first_caller_wins_then_expires() {
        let cache = Cache::in_memory();
        let ttl = Duration::from_millis(60);
        assert!(cache.set_if_absent("l", "a", ttl).await.unwrap());
        assert!(!cache.set_if_absent("l", "b", ttl).await.unwrap());
        assert_eq!(
            cache.get("l").await.unwrap().unwrap(),
            "a",
            "loser must not overwrite"
        );
        tokio::time::sleep(Duration::from_millis(90)).await;
        assert!(
            cache.set_if_absent("l", "c", ttl).await.unwrap(),
            "free again after ttl"
        );
    }

    #[tokio::test]
    async fn set_if_absent_is_atomic_under_contention() {
        let cache = Cache::in_memory();
        let mut handles = vec![];
        for i in 0..32 {
            let c = cache.clone();
            handles.push(tokio::spawn(async move {
                c.set_if_absent("race", format!("{i}"), Duration::from_secs(5))
                    .await
                    .unwrap()
            }));
        }
        let mut winners = 0;
        for h in handles {
            if h.await.unwrap() {
                winners += 1;
            }
        }
        assert_eq!(winners, 1);
    }

    #[tokio::test]
    async fn missing_key_is_none_not_an_error() {
        let cache = Cache::in_memory();
        assert_eq!(cache.get("nope").await.unwrap(), None);
    }

    #[tokio::test]
    async fn exists_reflects_set_and_delete() {
        let cache = Cache::in_memory();
        assert!(!cache.exists("k").await.unwrap());

        cache.set("k", "x").await.unwrap();
        assert!(cache.exists("k").await.unwrap());

        cache.delete("k").await.unwrap();
        assert!(!cache.exists("k").await.unwrap());
    }

    #[tokio::test]
    async fn deleting_a_missing_key_is_not_an_error() {
        let cache = Cache::in_memory();
        cache
            .delete("never-existed")
            .await
            .expect("delete of a missing key should be idempotent, not an error");
    }

    #[tokio::test]
    async fn set_overwrites_existing_key() {
        let cache = Cache::in_memory();
        cache.set("k", "first").await.unwrap();
        cache.set("k", "second").await.unwrap();
        assert_eq!(cache.get("k").await.unwrap().unwrap(), "second");
    }

    #[tokio::test]
    async fn ttl_expiry_is_honored_on_the_memory_backend() {
        let cache = Cache::in_memory();
        cache
            .set_with_ttl("k", "soon-gone", Duration::from_millis(20))
            .await
            .unwrap();
        assert_eq!(cache.get("k").await.unwrap().unwrap(), "soon-gone");

        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(cache.get("k").await.unwrap(), None);
    }

    #[tokio::test]
    async fn entries_without_a_ttl_never_expire_on_the_memory_backend() {
        let cache = Cache::in_memory();
        cache.set("k", "forever").await.unwrap();
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(cache.get("k").await.unwrap().unwrap(), "forever");
    }

    #[test]
    fn resolve_url_prefers_named_url_over_generic() {
        let url = resolve_url(
            "SESSIONS_REDIS_URL",
            Some("redis://named".to_string()),
            Some("redis://generic".to_string()),
        )
        .unwrap();
        assert_eq!(url, "redis://named");
    }

    #[test]
    fn resolve_url_falls_back_to_generic_url_when_named_is_unset() {
        let url = resolve_url(
            "SESSIONS_REDIS_URL",
            None,
            Some("redis://generic".to_string()),
        )
        .unwrap();
        assert_eq!(url, "redis://generic");
    }

    #[test]
    fn resolve_url_errors_clearly_when_neither_is_set() {
        let err = resolve_url("SESSIONS_REDIS_URL", None, None).unwrap_err();
        match err {
            ShacoreError::Config(msg) => {
                assert!(msg.contains("SESSIONS_REDIS_URL"));
                assert!(msg.contains("REDIS_URL"));
            }
            other => panic!("expected ShacoreError::Config, got {other:?}"),
        }
    }

    /// Requires a real Redis instance — not run by default. To run:
    ///
    /// ```text
    /// docker run -d -p 6379:6379 redis:7-alpine
    /// REDIS_URL=redis://localhost:6379 cargo test -p shacore-cache -- --ignored
    /// ```
    ///
    /// (The workspace root `docker-compose.yml` already brings up a Redis
    /// container on port 6379 if you'd rather use that than the bare
    /// `docker run` above.)
    #[tokio::test]
    #[ignore = "requires a real Redis instance; see this test's own doc comment"]
    async fn round_trips_through_a_real_redis_instance() {
        let cache = Cache::from_env("test")
            .await
            .expect("failed to connect — is REDIS_URL set and Redis reachable?");

        cache
            .set("shacore-cache-test-key", "real-redis")
            .await
            .unwrap();
        assert_eq!(
            cache.get("shacore-cache-test-key").await.unwrap().unwrap(),
            "real-redis"
        );
        cache.delete("shacore-cache-test-key").await.unwrap();
    }

    /// Cross-process atomicity of `set_if_absent` against real Redis: two
    /// independent connections race for the same key.
    #[tokio::test]
    #[ignore = "requires a real Redis instance; REDIS_URL must be set"]
    async fn set_if_absent_is_exclusive_across_connections_on_real_redis() {
        let a = Cache::from_env("test")
            .await
            .expect("REDIS_URL must be set");
        let b = Cache::from_env("test")
            .await
            .expect("REDIS_URL must be set");
        let key = format!("shacore-lock-test-{}", std::process::id());
        let ttl = Duration::from_millis(400);
        assert!(a.set_if_absent(&key, "a", ttl).await.unwrap());
        assert!(!b.set_if_absent(&key, "b", ttl).await.unwrap());
        assert_eq!(b.get(&key).await.unwrap().unwrap(), "a");
        tokio::time::sleep(Duration::from_millis(600)).await;
        assert!(
            b.set_if_absent(&key, "b", ttl).await.unwrap(),
            "expired by Redis itself"
        );
        b.delete(&key).await.unwrap();
    }
}
