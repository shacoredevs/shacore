//! Shacore Application Context.
//!
//! [`Context`] is the request/task-scoped handle
//! to shared runtime state: configuration, connection pools, the tracer,
//! and the shutdown signal. It's designed to be created once at service
//! startup and cloned cheaply (it's an [`Arc`] internally)
//! into every handler, background task, and background job that needs
//! access to shared state.

use crate::config::Config;
use crate::error::ShacoreError;
use std::sync::Arc;
use tokio::sync::watch;

/// A cheap-to-clone handle to a shacore service's shared runtime state.
///
/// `Context` wraps its actual state in an [`Arc`], so calling
/// [`Context::clone`] is a reference-count bump, not a deep copy — pass it
/// by value into async tasks, request handlers, and background jobs
/// freely.
///
/// # Examples
///
/// ```
/// use shacore_core::context::Context;
///
/// let ctx = Context::new("my-service");
/// assert_eq!(ctx.app_name(), "my-service");
///
/// // Cloning is cheap; both handles point at the same inner state.
/// let ctx2 = ctx.clone();
/// assert_eq!(ctx.app_name(), ctx2.app_name());
/// ```
#[derive(Clone)]
pub struct Context {
    /// Shared, reference-counted application state. Kept private so the
    /// internal shape can grow (config, DB pools, secret handles) without
    /// breaking callers who only ever interact with `Context` through its
    /// public methods.
    inner: Arc<ContextInner>,
}

/// The actual state shared by every clone of a [`Context`].
///
/// Not `pub` — this is an implementation detail of `Context`, not part of
/// the public API. Adding a field here is not a breaking change as long
/// as `Context`'s own public methods stay stable.
struct ContextInner {
    /// The human-readable name of the running service, used in logs,
    /// traces, and telemetry resource attributes.
    app_name: String,

    /// Environment-driven configuration (bind address, log level,
    /// deployment environment). See [`Config`] for what's in scope here
    /// and, just as importantly, what's deliberately not: database
    /// connection pools and secret-manager handles are NOT part of
    /// `Config` or `ContextInner`. Those are domain-specific
    /// infrastructure concerns, not shared-kernel concerns — pooling a
    /// Postgres connection means depending on a Postgres driver, which
    /// has no business being a transitive dependency of every shacore
    /// service regardless of whether it touches a database. That
    /// belongs in `shacore-api` (or a future dedicated `shacore-db`
    /// crate) as its own `Context`-extension type, not bolted onto the
    /// kernel everything depends on.
    config: Config,

    /// The sending half of the shutdown signal. Held here (not just the
    /// receiver) so `Context::trigger_shutdown` can fire it from *any*
    /// clone of this `Context`, not just the one that created it.
    shutdown_tx: watch::Sender<bool>,

    /// The receiving half of the shutdown signal. `watch::Receiver` is
    /// itself cheaply cloneable, so `wait_for_shutdown` clones it fresh
    /// per call rather than needing `&mut self`.
    shutdown_rx: watch::Receiver<bool>,
}

impl Context {
    /// Create a new [`Context`] for a service with the given name, using
    /// [`Config::default`] rather than reading the environment.
    ///
    /// This is the simple, infallible constructor — good for examples,
    /// tests, and quick starts. Real services that want `SHACORE_*`
    /// environment variables respected should use [`Context::from_env`]
    /// instead.
    ///
    /// `app_name` shows up in logs, distributed traces, and telemetry
    /// resource attributes — pick something that uniquely identifies this
    /// service among everything else emitting telemetry in your
    /// environment (e.g. `"checkout-api"`, not `"api"`).
    pub fn new(app_name: impl Into<String>) -> Self {
        Self::with_config(app_name, Config::default())
    }

    /// Create a new [`Context`], loading [`Config`] from the environment
    /// (`SHACORE_BIND_ADDR`, `SHACORE_ENV`; see [`Config::from_env`]).
    ///
    /// # Errors
    ///
    /// Returns [`ShacoreError::Config`] if an environment variable is set
    /// but invalid (e.g. `SHACORE_BIND_ADDR` isn't a parseable address).
    pub fn from_env(app_name: impl Into<String>) -> Result<Self, ShacoreError> {
        Ok(Self::with_config(app_name, Config::from_env()?))
    }

    /// Create a new [`Context`] with an explicit, already-constructed
    /// [`Config`] — the constructor [`Context::new`] and
    /// [`Context::from_env`] both delegate to.
    pub fn with_config(app_name: impl Into<String>, config: Config) -> Self {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        Self {
            inner: Arc::new(ContextInner {
                app_name: app_name.into(),
                config,
                shutdown_tx,
                shutdown_rx,
            }),
        }
    }

    /// The service name this context was created with.
    pub fn app_name(&self) -> &str {
        &self.inner.app_name
    }

    /// This context's configuration.
    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    /// Signal every clone of this `Context` that the service should begin
    /// shutting down.
    ///
    /// Idempotent — calling this more than once (e.g. both a signal
    /// handler and an internal health check decide to shut down) is safe;
    /// later calls are no-ops once the signal is already set.
    ///
    /// # Examples
    ///
    /// ```
    /// # use shacore_core::context::Context;
    /// # let rt = tokio::runtime::Runtime::new().unwrap();
    /// # rt.block_on(async {
    /// let ctx = Context::new("my-service");
    /// ctx.trigger_shutdown();
    /// ctx.wait_for_shutdown().await; // resolves immediately
    /// # });
    /// ```
    pub fn trigger_shutdown(&self) {
        // A `send` error here only happens if every receiver has been
        // dropped, which can't occur while `self` (which holds one) is
        // still alive — safe to ignore.
        let _ = self.inner.shutdown_tx.send(true);
    }

    /// Returns a future that resolves once [`Context::trigger_shutdown`]
    /// has been called on any clone of this `Context`.
    ///
    /// Takes `&self` but returns an owned, `'static` future — it captures
    /// a *clone* of the shutdown receiver, not a reference to `self`.
    /// This is deliberate, not incidental: a naive `async fn
    /// wait_for_shutdown(&self)` implicitly borrows `self` for the
    /// entire future's lifetime, which fails to compile at its one real
    /// call site — `axum::serve(..).with_graceful_shutdown(...)` in
    /// `shacore_api::engine::serve` requires exactly `Future<Output = ()>
    /// + Send + 'static`, and a `Context`-borrowing future can't satisfy
    /// that no matter how `serve` is written around it.
    ///
    /// # Examples
    ///
    /// ```
    /// # use shacore_core::context::Context;
    /// # let rt = tokio::runtime::Runtime::new().unwrap();
    /// # rt.block_on(async {
    /// let ctx = Context::new("my-service");
    /// ctx.trigger_shutdown();
    /// ctx.wait_for_shutdown().await; // resolves immediately
    /// # });
    /// ```
    pub fn wait_for_shutdown(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut rx = self.inner.shutdown_rx.clone();
        async move {
            // `changed()` only errors if the sender was dropped, which
            // can't happen while this same `Context`'s `Arc` keeps it
            // alive elsewhere — safe to ignore.
            let _ = rx.changed().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_round_trips() {
        let ctx = Context::new("my-service");
        assert_eq!(ctx.app_name(), "my-service");
    }

    #[test]
    fn clones_share_the_same_underlying_state() {
        let ctx = Context::new("svc");
        let clone = ctx.clone();
        assert_eq!(ctx.app_name(), clone.app_name());
    }

    #[tokio::test]
    async fn shutdown_triggered_on_one_clone_is_visible_on_another() {
        let ctx = Context::new("svc");
        let clone = ctx.clone();

        // Trigger on the original...
        ctx.trigger_shutdown();
        // ...and the clone sees it too, since they share state.
        clone.wait_for_shutdown().await;
    }

    #[tokio::test]
    async fn trigger_shutdown_is_idempotent() {
        let ctx = Context::new("svc");
        ctx.trigger_shutdown();
        ctx.trigger_shutdown();
        ctx.wait_for_shutdown().await;
    }
}
