//! # shacore
//!
//! **The Rust-native engine for the agentic and cloud era.** `shacore` is the public
//! facade crate for the shacore workspace. Today it is a secure, high-level backend
//! framework in the spirit of encore.dev's "infrastructure-from-code" model, built on
//! compile-time macro introspection instead of external static analysis. It is designed to
//! grow into a foundation for AI and agents, cloud engineering and operations, embedded
//! systems, robotics and IoT, game engines, and quantum-classical computing. See
//! `ABOUT_SHACOREDEV.md` in the repository root for the mission, values and roadmap.
//!
//! This crate itself contains almost no logic. Its entire job is to be the
//! single, stable dependency a consumer adds to their `Cargo.toml`, with
//! every domain (web API, AI/agents, quantum computing, networking, game
//! servers, IoT, cloud provisioning) re-exported behind an explicit,
//! independently-versionable Cargo feature flag. This is the "domain
//! inversion" half of the architecture described in the workspace's
//! design docs: every domain crate depends *inward* on [`shacore_core`],
//! never on each other, and never on this facade — so enabling one domain
//! never pulls the others in transitively.
//!
//! # Quickstart
//!
//! ```no_run
//! use shacore::prelude::*;
//!
//! # #[cfg(feature = "api")]
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let ctx = Context::new("my-service");
//! let addr = "0.0.0.0:8080".parse()?;
//! shacore::api::engine::serve(ctx, addr).await?;
//! # Ok(())
//! # }
//! ```
//!
//! Enable the domains you need in `Cargo.toml`:
//!
//! ```toml
//! [dependencies]
//! shacore = { version = "0.1", features = ["api"] }
//! ```
//!
//! # Available features
//!
//! - `api` — HTTP services via `shacore_api` (Axum/Hyper-based web engine,
//!   auto-registered routes, OpenAPI generation), re-exported as `crate::api`
//!   once this feature is enabled. (Not a doc-link here on purpose — this
//!   paragraph is rendered even when building docs with `api` disabled, and
//!   `crate::api` doesn't exist in that build.)
//! - `full` — every domain feature currently published (today: just `api`;
//!   will grow as `corexx`/`ai`/`net`/`game`/`iot`/`cloud` each
//!   independently reach a publishable state).
//!
//! Domains not yet listed above (quantum computing, AI/agents, low-latency
//! networking, game servers, IoT, cloud provisioning) exist as crates in
//! the workspace already, but are intentionally excluded from this
//! facade's dependency graph until each is independently documented,
//! tested, and published — see the workspace root `CLOUD.md` and each
//! crate's own `publish` field in `Cargo.toml`.

#![deny(missing_docs)]

/// The shared kernel: application
/// [`Context`](shacore_core::context::Context), unified error handling
/// ([`ShacoreError`](shacore_core::error::ShacoreError)), and telemetry
/// initialization. Every shacore crate is built on top of this one;
/// re-exported here under the `core` name so consumers don't need
/// `shacore-core` as a direct dependency of their own.
pub use shacore_core as core;

// Everything an application commonly needs, reachable through this one
// crate so its Cargo.toml lists only `shacore`.
pub use shacore_core::{anyhow, serde, serde_json, tokio, Result};

pub use shacore_macro::{main, test};

/// `#[shacore::model]`: derive JSON (de)serialisation and API-schema support
/// for a type in one attribute. Needs the `api` feature.
#[cfg(feature = "api")]
pub use shacore_macro::model;

/// Marks an async function as a managed, auto-registered HTTP route. See
/// [`shacore_macro::api`] for the full attribute syntax.
///
/// Gated behind the `api` feature, along with [`service`] and
/// [`auth`] — all three generate code referencing `::shacore::api::
/// axum::...`, which only exists when `api` is enabled. Without this
/// gate, using one of these macros without the `api` feature would fail
/// with a confusing error deep inside *generated* code ("can't find
/// `shacore::api`") rather than a clear "no macro named `api`" at
/// the actual point of the mistake.
#[cfg(feature = "api")]
pub use shacore_macro::api;

/// Marks a module as a service boundary for the router's auto-registration.
/// See [`shacore_macro::service`] for details. See [`macro@api`] for
/// why this is gated behind the `api` feature.
#[cfg(feature = "api")]
pub use shacore_macro::service;

/// Registers an async function as the application's auth handler. See
/// [`shacore_macro::auth`] for the full contract. See [`macro@api`] for
/// why this is gated behind the `api` feature.
#[cfg(feature = "api")]
pub use shacore_macro::auth;

/// Web services & HTTP engine (Axum/Hyper wrapper, dynamic router, OpenAPI
/// spec generation). Only present when the `api` feature is enabled.
///
/// Re-exports [`axum`](shacore_api::axum) and
/// [`inventory`](shacore_api::inventory) (see those modules in
/// `shacore-api`'s own docs) so that code generated by
/// `#[shacore::api]` has a stable path to reference regardless of
/// whether the crate it's invoked in depends on those crates directly —
/// see the crate-level docs on [`macro@api`] for why this matters.
#[cfg(feature = "api")]
pub use shacore_api as api;

/// Typed HTTP clients for calling other services of the same application.
/// See [`shacore_api::clients`]. Only present when the `api` feature is
/// enabled.
#[cfg(feature = "api")]
pub use shacore_api::clients;

/// Convenience re-export bundle for the common case:
/// `use shacore::prelude::*;` pulls in [`Context`](shacore_core::context::Context),
/// [`ShacoreError`](shacore_core::error::ShacoreError), and both attribute
/// macros in one line, without needing to know which underlying crate each
/// one actually lives in.
pub mod prelude {
    /// Application context: the request/task-scoped handle to shared
    /// runtime state. Re-exported from [`shacore_core::context::Context`].
    pub use shacore_core::context::Context;

    /// Unified error type for shacore services. Re-exported from
    /// [`shacore_core::error::ShacoreError`].
    pub use shacore_core::error::ShacoreError;

    /// Route-registration attribute macro. Re-exported from
    /// [`shacore_macro::api`]. Gated behind the `api` feature — see
    /// the crate-root re-export of the same macro for why.
    #[cfg(feature = "api")]
    pub use shacore_macro::api;

    /// Service-boundary attribute macro. Re-exported from
    /// [`shacore_macro::service`]. Gated behind the `api` feature —
    /// see the crate-root re-export of the same macro for why.
    #[cfg(feature = "api")]
    pub use shacore_macro::service;

    /// Auth handler attribute macro. Re-exported from
    /// [`shacore_macro::auth`]. Gated behind the `api` feature — see the
    /// crate-root re-export of the same macro for why.
    #[cfg(feature = "api")]
    pub use shacore_macro::auth;
}
