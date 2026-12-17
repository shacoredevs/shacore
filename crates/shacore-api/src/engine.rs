//! The HTTP server engine: binds a TCP listener and serves the router
//! built by [`crate::router::build`], wrapped around a
//! [`Context`](shacore_core::context::Context), with graceful shutdown on
//! `SIGINT`/`SIGTERM`.

use axum::Router;
use shacore_core::context::Context;
use shacore_core::error::ShacoreError;

/// Bind `addr` and serve the application's router until a shutdown signal
/// (Ctrl-C, or `SIGTERM` on Unix — what Kubernetes sends during a pod
/// termination) is received, then drain in-flight requests before
/// returning.
///
/// Equivalent to `serve_with(ctx, addr, |router| router)` — see
/// [`serve_with`] if you need to add anything to the router (static file
/// serving, extra middleware) before it starts.
///
/// # Introspection mode
///
/// If the `SHACORE_INTROSPECT` environment variable is set (to any
/// value), this instead prints the current OpenAPI spec as JSON to
/// stdout and exits immediately — no port is bound, no server starts.
/// This is what powers `shacore-cli`'s `build`/`sdk` commands: they run
/// the compiled service binary with this variable set and capture
/// stdout, rather than requiring any special code in the service itself.
///
/// # Errors
///
/// Returns [`ShacoreError::Internal`] if the address can't be bound (e.g.
/// it's already in use) or if the server exits with an I/O error.
///
/// # Examples
///
/// ```no_run
/// use shacore_core::context::Context;
/// use shacore_api::engine;
///
/// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
/// let ctx = Context::new("my-service");
/// let addr = "0.0.0.0:8080".parse()?;
/// engine::serve(ctx, addr).await?;
/// # Ok(())
/// # }
/// ```
pub async fn serve(ctx: Context, addr: std::net::SocketAddr) -> Result<(), ShacoreError> {
    serve_with(ctx, addr, |router| router).await
}

/// Like [`serve`], but `extend` gets a chance to add to the router
/// (static file serving, extra middleware, anything that takes an
/// `axum::Router` and returns one) before it starts serving.
///
/// This exists because [`crate::router::build`] is otherwise the only
/// thing constructing the router, with no seam for a service to extend
/// it — [`serve`] alone couldn't support, for example, serving a
/// directory of static files alongside the auto-registered routes.
///
/// # Examples
///
/// ```no_run
/// use shacore_core::context::Context;
/// use shacore_api::engine;
/// use tower_http::services::ServeDir;
///
/// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
/// let ctx = Context::new("my-service");
/// let addr = "0.0.0.0:8080".parse()?;
/// engine::serve_with(ctx, addr, |router| {
///     router.nest_service("/static", ServeDir::new("public"))
/// })
/// .await?;
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Same as [`serve`].
pub async fn serve_with<F>(
    ctx: Context,
    addr: std::net::SocketAddr,
    extend: F,
) -> Result<(), ShacoreError>
where
    F: FnOnce(Router) -> Router,
{
    // Security configuration comes from `SHACORE_*` env vars (secure
    // defaults when none are set). Parsed *before* anything else so a bad
    // value stops the boot instead of silently weakening protection.
    let security = if std::env::var_os("SHACORE_INTROSPECT").is_some() {
        crate::security::SecurityConfig::default()
    } else {
        crate::security::SecurityConfig::from_env()?
    };
    serve_with_security(ctx, addr, security, extend).await
}

/// Like [`serve_with`], but with an explicit
/// [`SecurityConfig`](crate::security::SecurityConfig) instead of reading
/// the environment — use this to configure CORS origins, rate limits or
/// a CSP in code.
///
/// # Errors
///
/// [`ShacoreError::Config`] if `security` is invalid, otherwise as
/// [`serve`].
pub async fn serve_with_security<F>(
    ctx: Context,
    addr: std::net::SocketAddr,
    security: crate::security::SecurityConfig,
    extend: F,
) -> Result<(), ShacoreError>
where
    F: FnOnce(Router) -> Router,
{
    // Introspection mode: print the OpenAPI spec and exit, without
    // binding a port or starting the server. Lives here — inside the
    // function every service already calls, `extend` or not — rather
    // than requiring every service's own `main.rs` to check for this, so
    // introspection works automatically for every service with no extra
    // code to remember. This is what `shacore-cli`'s `build`/`sdk`
    // commands invoke under the hood; see
    // `shacore-cli/src/generator/mod.rs`. Deliberately runs *before*
    // `extend` — introspection describes the auto-registered API
    // surface, not whatever a service bolts on for static files/etc.
    introspect_if_requested(&ctx)?;

    // Hardening wraps the router *after* `extend`, so anything the
    // service bolts on (static files, extra routes) is covered too.
    let app = crate::security::apply(extend(crate::router::build(ctx.clone())), &security)?;

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| ShacoreError::Internal(e.to_string()))?;

    // Spawn a task that waits for an OS shutdown signal and, once it
    // arrives, flips `ctx`'s shutdown watch — which `with_graceful_shutdown`
    // below is waiting on. Spawned rather than awaited inline so the
    // listener above starts accepting connections immediately regardless
    // of which arrives first.
    tokio::spawn(wait_for_os_signal_then_trigger(ctx.clone()));

    tracing::info!(%addr, "listening");

    // `ConnectInfo` gives the rate limiter the real peer address.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(ctx.wait_for_shutdown())
    .await
    .map_err(|e| ShacoreError::Internal(e.to_string()))
}

/// Wait for Ctrl-C or, on Unix, `SIGTERM` — whichever comes first — then
/// call [`Context::trigger_shutdown`]. `SIGTERM` specifically matters for
/// Kubernetes: it's what a pod receives on termination, before the grace
/// period expires and it gets `SIGKILL`ed.
async fn wait_for_os_signal_then_trigger(ctx: Context) {
    let ctrl_c = async {
        // `ctrl_c()` only errors if installing the handler itself fails
        // (e.g. no such facility on the platform); nothing useful to do
        // but stop waiting on this branch.
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(e) => {
                tracing::warn!(error = %e, "failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => tracing::info!("received Ctrl-C, shutting down"),
        _ = terminate => tracing::info!("received SIGTERM, shutting down"),
    }

    ctx.trigger_shutdown();
}

/// If `SHACORE_INTROSPECT` is set, print the OpenAPI spec as JSON to
/// stdout and exit the process; otherwise do nothing.
///
/// [`serve`]/[`serve_with`] call this automatically, but only once the
/// server is starting, which is *after* your `main` has connected to its
/// database and cache. Call it yourself right after creating the
/// [`Context`] so `shacore build` / `shacore sdk` can generate a spec on a
/// machine with no infrastructure (a CI runner, say):
///
/// ```no_run
/// # use shacore_core::context::Context;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let ctx = Context::from_env("my-service")?;
/// shacore_api::engine::introspect_if_requested(&ctx)?; // exits when introspecting
/// // ... connect to Postgres, Redis, etc. ...
/// # Ok(()) }
/// ```
///
/// Also builds the router first, so a duplicate-route misconfiguration
/// fails introspection just as it would fail a real start.
///
/// # Errors
///
/// [`ShacoreError::Internal`] if the spec cannot be serialised.
pub fn introspect_if_requested(ctx: &Context) -> Result<(), ShacoreError> {
    if std::env::var_os("SHACORE_INTROSPECT").is_none() {
        return Ok(());
    }
    let _ = crate::router::build(ctx.clone());
    let spec = crate::openapi::build_spec();
    let json = serde_json::to_string_pretty(&spec)
        .map_err(|e| ShacoreError::Internal(format!("failed to serialize OpenAPI spec: {e}")))?;
    println!("{json}");
    std::process::exit(0);
}
