//! # shacore-sqldb
//!
//! shacore's SQL database primitive: [`Database`], a
//! connection handle over [`sqlx::PgPool`] with
//! environment-driven configuration — the analog of
//! `encore.dev/storage/sqldb`.
//!
//! # Deliberately Postgres-specific, unlike `shacore-storage`
//!
//! `shacore-storage`'s `Bucket` is provider-agnostic (S3/GCS/Azure/local
//! disk/memory) because `object_store` makes that genuinely free —
//! object operations (put/get/delete) don't differ across providers.
//! SQL databases are a different story: Encore's own `sqldb` primitive
//! is Postgres-specific, and the query *text* itself is
//! dialect-dependent (placeholder syntax, types, functions) even between
//! Postgres and SQLite, so pretending this crate is "provider-agnostic"
//! the way `Bucket` is would be dishonest — a connection abstraction
//! doesn't make your actual SQL portable. This crate matches Encore's
//! own scope instead: Postgres, specifically.
//!
//! # Current status
//!
//! `publish = false`. [`Database::connect`]/[`Database::from_env`]'s
//! actual connection and query behavior is **not** covered by this
//! crate's own automated test suite — doing so requires a real Postgres
//! instance, which this environment doesn't have. What *is* tested: the
//! environment-variable resolution logic (deterministic, no real
//! connection needed). A `#[ignore]`-gated integration test exists for
//! when you do have a real Postgres available — see
//! [`database`]'s module docs for how to run it.
//!
//! Migrations aren't wrapped by this crate — `sqlx::migrate!` (a
//! compile-time macro needing a literal path in *your* crate, which
//! can't be baked into a shared library crate like this one) is
//! re-exported via [`sqlx`] so you call it directly:
//! `sqlx::migrate!("./migrations").run(db.pool()).await?`.

#![deny(missing_docs)]

/// [`Database`]: the Postgres connection handle.
pub mod database;

/// Re-exported at the crate root for convenience:
/// `shacore_sqldb::Database` instead of `shacore_sqldb::database::Database`.
pub use database::{Database, PoolOptions};

/// Re-export of `sqlx`, so migrations (`sqlx::migrate!`) and raw query
/// building (`sqlx::query!`, `sqlx::query_as`) work without adding
/// `sqlx` as your own separate dependency — same "shouldn't need extra
/// dependencies" reasoning as every other re-export across shacore.
pub use sqlx;
