//! Dynamic router: auto-registers every `#[shacore::api]`-annotated
//! fn discovered at compile time via `inventory`, no manual `.route()`
//! wiring.

use axum::{routing::get, Router};
use shacore_core::context::Context;
use std::collections::HashSet;
use tower_http::trace::TraceLayer;

/// Metadata for one auto-registered route.
///
/// You should never construct this by hand — it's emitted by the
/// `#[shacore::api]` macro via `inventory::submit!` alongside the
/// function it annotates. See that macro's documentation
/// (`shacore_macro::api`, re-exported as `shacore::api`) for
/// the attribute syntax that produces one of these.
pub struct RouteMeta {
    /// The HTTP method this route responds to, e.g. `"GET"`.
    pub method: &'static str,

    /// The URL path this route is mounted at, e.g. `"/hello/:name"`.
    pub path: &'static str,

    /// Attaches this one route onto a [`Router`], returning the router
    /// with the route added. A plain function pointer (not a generic or
    /// boxed closure) so that `#[shacore::api]`'s generated code
    /// doesn't need `shacore-macro` itself to depend on `axum` — see the
    /// macro's own docs for why that separation matters.
    pub register: fn(Router) -> Router,

    /// `module_path!()` of the handler, used to find the enclosing
    /// `#[shacore::service]` for OpenAPI tags.
    pub module: &'static str,

    /// What the handler's signature says about its inputs and outputs;
    /// feeds [`crate::openapi::build_spec`].
    pub doc: crate::openapi::OperationDoc,

    /// `true` when the route was declared `public`: anyone may call it.
    /// Every other route is **private** and rejects unauthenticated
    /// callers (the generated `register` function adds the check).
    pub public: bool,
}

inventory::collect!(RouteMeta);

/// Build the application's Axum [`Router`], wired with the given
/// [`Context`] so handlers can access shared runtime state.
///
/// Always includes `/healthz` and `/readyz` regardless of how many
/// `#[shacore::api]` routes the application defines, then attaches
/// every [`RouteMeta`] registered anywhere in the dependency graph via
/// `inventory` — routes defined in the binary crate itself, or in any
/// library crate it depends on, all show up here automatically. Every
/// request is wrapped in [`tower_http::trace::TraceLayer`], so a request
/// arriving and its response leaving are both logged via `tracing`
/// without any handler needing to do it manually.
///
/// # Panics
///
/// Panics at startup if two routes claim the same `(method, path)` pair —
/// including a `#[shacore::api]` route colliding with the built-in
/// `/healthz`/`/readyz`. This is deliberately a hard failure, not a
/// last-registration-wins silent override: a route silently shadowing
/// `/healthz` would mean Kubernetes' liveness probe hits *your* handler
/// instead of the real health check, which fails in a much more
/// confusing way at 3am than a panic at startup does. Route order from
/// `inventory` is otherwise unspecified/build-dependent, so this check
/// also protects against two unrelated `#[shacore::api]` functions
/// silently colliding with each other.
///
/// Also panics if more than one `#[shacore::auth]` handler is
/// registered anywhere in the dependency graph — same
/// fail-loud-at-startup philosophy, applied to a case where "last one
/// wins" would silently and confusingly change which auth logic runs.
pub fn build(_ctx: Context) -> Router {
    let mut seen: HashSet<(&'static str, &'static str)> = HashSet::new();
    // Reserve the built-in health-check routes up front so a colliding
    // user-defined endpoint is caught by the same check below, rather
    // than silently shadowing them.
    seen.insert(("GET", "/healthz"));
    seen.insert(("GET", "/readyz"));

    let mut router = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz));

    for route in inventory::iter::<RouteMeta> {
        if !seen.insert((route.method, route.path)) {
            panic!(
                "shacore: duplicate route registered: {} {} — two \
                 `#[shacore::api]` functions (or one of them and a \
                 built-in health check) claim the same method and path",
                route.method, route.path
            );
        }
        router = (route.register)(router);
    }

    // Fail closed: private routes (the default) are only safe if something
    // can authenticate callers. Refuse to start rather than silently serve
    // them to everyone.
    let has_auth = inventory::iter::<crate::auth::AuthHandlerMeta>()
        .next()
        .is_some();
    if !has_auth {
        let private: Vec<String> = inventory::iter::<RouteMeta>
            .into_iter()
            .filter(|r| !r.public)
            .map(|r| format!("{} {}", r.method, r.path))
            .collect();
        if !private.is_empty() {
            panic!(
                "shacore: these routes are private (the default) but the application has no \
                 `#[shacore::auth]` function to authenticate callers: {}. Add an auth \
                 function, or mark a route `public` (e.g. \
                 `#[shacore::api(method = GET, path = \"/x\", public)]`) if anyone may call it.",
                private.join(", ")
            );
        }
    }

    // Apply the auth middleware, if one is registered. See
    // `crate::auth` for the runtime mechanism and the deliberate
    // simplifications relative to Encore's auth model. Applied *before*
    // the outer `TraceLayer` below, so tracing wraps auth failures too
    // (every request gets logged regardless of auth outcome), while auth
    // itself still runs ahead of the actual route handler.
    let auth_handlers: Vec<&crate::auth::AuthHandlerMeta> =
        inventory::iter::<crate::auth::AuthHandlerMeta>().collect();
    if auth_handlers.len() > 1 {
        panic!(
            "shacore: {} `#[shacore::auth]` handlers are registered; only one is \
             allowed per application",
            auth_handlers.len()
        );
    }
    if let Some(auth) = auth_handlers.first() {
        router = (auth.apply)(router);
    }

    router.layer(TraceLayer::new_for_http())
}

/// Liveness probe: process is up and able to handle a request at all.
async fn healthz() -> &'static str {
    "ok"
}

/// Readiness probe: process is up *and* ready to serve traffic (DB pool
/// connected, caches warm, etc.). Currently identical to `/healthz` since
/// `Context` doesn't yet track dependency readiness — revisit once
/// `shacore-core::context` grows a real connection-pool/dependency model.
async fn readyz() -> &'static str {
    "ok"
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::util::ServiceExt;

    #[tokio::test]
    async fn healthz_responds_ok() {
        let router = build(Context::new("test"));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/healthz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn readyz_responds_ok() {
        let router = build(Context::new("test"));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/readyz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn unregistered_path_is_404_not_a_panic() {
        let router = build(Context::new("test"));
        let response = router
            .oneshot(
                Request::builder()
                    .uri("/this-route-does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
