//! # shacore-core
//!
//! The shared kernel of the shacore workspace.
//!
//! Every other shacore crate depends on this one, directly or
//! transitively, and this crate depends on nothing else internal to the
//! workspace. That asymmetry is load-bearing: it's what makes the
//! workspace a directed acyclic dependency graph instead of a tangle.
//! If you're about to add `use shacore_<domain>::...` inside this crate,
//! stop — that would create a cycle and break every downstream build.
//!
//! Three things live here:
//! - [`context`] — the request/task-scoped [`Context`](context::Context)
//!   handle to shared runtime state.
//! - [`config`] — environment-driven [`Config`](config::Config) (bind
//!   address, log level, deployment environment).
//! - [`error`] — the unified [`ShacoreError`](error::ShacoreError) type
//!   that every domain crate should convert into at its public boundary.
//! - [`telemetry`] — tracing/OpenTelemetry initialization shared by every
//!   shacore service.

#![deny(missing_docs)]

/// Application context: the request/task-scoped handle to shared runtime
/// state (configuration, connection pools, the tracer, shutdown signal).
pub mod runtime;

pub mod context;

/// Environment-driven configuration (bind address, log level, deployment
/// environment).
pub mod config;

/// Typed, per-environment application configuration (`config/*.toml` plus
/// `APP_*` environment variables).
pub mod appconfig;

/// Structured logging macros (re-exported `tracing`).
pub mod log;

/// Unified error handling shared across every shacore crate.
/// Naming rules (service names) shared by the CLI and the runtime.
pub mod naming;

pub mod error;

/// OpenTelemetry / `tracing` initialization.
pub mod telemetry;

/// Re-export of [`tokio`], the async runtime shacore runs on.
///
/// Applications depend only on the `shacore` crate, so anything they need
/// from the async ecosystem is reached through it: `shacore::tokio::spawn`,
/// `shacore::tokio::sync::Mutex`, `shacore::tokio::time::sleep`, ...
pub use tokio;

/// Re-export of [`anyhow`], for application-level error handling
/// (`shacore::anyhow::Result`, `shacore::anyhow::bail!`). `main` functions
/// usually return [`Result`].
pub use anyhow;

/// Re-export of [`serde`]. Derive macros need the crate path spelled out
/// (`#[serde(crate = "shacore::serde")]`) when `serde` is not a direct
/// dependency; the `#[shacore::model]` attribute does that for you.
pub use serde;

/// Re-export of [`serde_json`], for reading and writing JSON by hand
/// (`shacore::serde_json::from_str`, `shacore::serde_json::json!`).
pub use serde_json;

/// A `Result` whose error defaults to [`anyhow::Error`]: the usual return
/// type of an application's `main`.
pub type Result<T, E = anyhow::Error> = std::result::Result<T, E>;
