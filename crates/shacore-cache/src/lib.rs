//! # shacore-cache
//!
//! shacore's cache primitive: [`Cache`], a key-value store with optional
//! per-entry expiry — the analog of `encore.dev/storage/cache`.
//!
//! Unlike [`shacore-sqldb`](https://docs.rs/shacore-sqldb), which is
//! deliberately Postgres-specific (SQL dialect is backend-specific, so a
//! provider-agnostic abstraction would be dishonest), a cache's contract —
//! "remember these bytes under this key, maybe until this time, and tell
//! me later whether they're still there" — genuinely is the same
//! operation across backends. So [`Cache`] offers two:
//!
//! - [`Cache::redis`] / [`Cache::from_env`] — a real Redis connection via
//!   the `redis` crate's auto-reconnecting `ConnectionManager`, for
//!   production and anywhere you want the cache actually shared across
//!   service instances.
//! - [`Cache::in_memory`] — a plain `HashMap` behind a mutex, for local
//!   development and tests that shouldn't need a real Redis instance
//!   running to pass. Expiry is honored (checked lazily, on each read) but
//!   nothing is shared between separate `Cache::in_memory()` calls or
//!   processes — it's a cache, not a source of truth, so that limitation
//!   is fine for what this backend is for.
//!
//! Every operation after construction (`get`, `set`, `set_with_ttl`,
//! `delete`, `exists`) behaves identically regardless of which backend is
//! underneath, matching [`shacore-storage`](https://docs.rs/shacore-storage)'s
//! own `Bucket` design.
//!
//! A cache miss is modeled as `Ok(None)` from [`Cache::get`], not an
//! error — unlike [`shacore-storage`](https://docs.rs/shacore-storage)'s
//! `Bucket::download`, where a missing key usually signals a real
//! problem. For a cache, "not there (yet, or anymore)" is an expected,
//! routine outcome of normal operation, not a failure.
#![deny(missing_docs)]

mod cache;

pub use cache::Cache;

// Re-exported so callers who need to drop down to raw Redis commands (a
// Lua script, a data structure this crate doesn't wrap, cluster-specific
// APIs) can do so without adding `redis` as a second, version-drift-prone
// dependency of their own — same reasoning as `shacore-sqldb`'s `pub use
// sqlx`.
pub use redis;
