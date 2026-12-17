//! Choosing a cache: Redis when it is configured, memory otherwise.

use shacore_cache::Cache;

/// Connect to Redis if `REDIS_URL` (or `<NAME>_REDIS_URL`) is set, otherwise
/// use a cache that lives inside this process.
///
/// In-memory is perfect for a laptop but each service replica would then
/// have its own private cache, so production should set `REDIS_URL`.
/// A Redis URL may contain a password: it is read from the environment and
/// never logged.
pub async fn connect(name: &str) -> shacore::Result<Cache> {
    let key = format!("{}_REDIS_URL", name.to_uppercase());
    if std::env::var(&key).is_ok() || std::env::var("REDIS_URL").is_ok() {
        shacore::core::log::info!(cache = name, "using the Redis cache");
        Ok(Cache::from_env(name).await?)
    } else {
        shacore::core::log::warn!(
            cache = name,
            "REDIS_URL not set: using a private in-memory cache"
        );
        Ok(Cache::in_memory())
    }
}
