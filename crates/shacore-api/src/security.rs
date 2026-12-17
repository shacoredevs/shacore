//! Secure-by-default HTTP hardening: security headers, request-size
//! limits, request timeouts, panic containment, request IDs and CORS.
//!
//! [`crate::engine::serve`] applies [`SecurityConfig::default()`] (or
//! whatever [`SecurityConfig::from_env`] reads) to every service
//! automatically — you get the protections below with no code at all, and
//! opt *out* explicitly rather than remembering to opt in.
//!
//! | Protection | Default | Env var |
//! | --- | --- | --- |
//! | Max request body | 2 MiB (`413` beyond it) | `SHACORE_MAX_BODY_BYTES` |
//! | Request timeout | 30 s (`504` beyond it) | `SHACORE_REQUEST_TIMEOUT_SECS` (`0` disables) |
//! | `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, `Referrer-Policy: no-referrer`, a restrictive `Content-Security-Policy`, `Permissions-Policy` | on | `SHACORE_SECURITY_HEADERS=0` disables |
//! | `Strict-Transport-Security` | **off** (only correct behind HTTPS) | `SHACORE_HSTS=1` |
//! | Panic containment (a panicking handler yields a JSON `500`, never a dropped connection or a leaked message) | on | — |
//! | `X-Request-Id` generated if absent, echoed on the response | on | — |
//! | CORS | **off** (same-origin only) | `SHACORE_CORS_ORIGINS` (comma list, or `*`) |
//! | Access log (one structured line per request, see [`crate::accesslog`]) | on | `SHACORE_ACCESS_LOG=0` disables |
//!
//! Rate limiting lives in [`crate::ratelimit`] and metrics in
//! [`crate::metrics`]; both are configured on the same [`SecurityConfig`].
//!
//! # Examples
//!
//! ```
//! use shacore_api::security::SecurityConfig;
//!
//! let cfg = SecurityConfig::default()
//!     .max_body_bytes(512 * 1024)
//!     .cors_origins(["https://app.example.com"]);
//! assert!(cfg.validate().is_ok());
//! ```

use std::any::Any;
use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Router;
use shacore_core::error::ShacoreError;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::error::ApiError;
use crate::ratelimit::RateLimitConfig;

const DEFAULT_CSP: &str = "default-src 'none'; frame-ancestors 'none'";

/// Which cross-origin callers may use the API from a browser.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CorsPolicy {
    /// No CORS headers at all: browsers enforce same-origin. The default.
    #[default]
    Disabled,
    /// Any origin (`*`). Never combined with credentials.
    AnyOrigin,
    /// Exactly these origins, e.g. `https://app.example.com`.
    Origins(Vec<String>),
}

/// Everything [`apply`] needs. Build with [`Default`], the builder
/// methods, or [`SecurityConfig::from_env`]; check with
/// [`SecurityConfig::validate`] (the engine does this at startup and
/// refuses to boot on a bad config).
#[derive(Debug, Clone)]
pub struct SecurityConfig {
    /// Largest accepted request body, in bytes.
    pub max_body_bytes: usize,
    /// Per-request deadline; `None` disables it.
    pub request_timeout: Option<Duration>,
    /// Send the baseline security headers.
    pub security_headers: bool,
    /// `Content-Security-Policy` value; `None` omits the header.
    pub content_security_policy: Option<String>,
    /// Send `Strict-Transport-Security` (only enable when served over HTTPS).
    pub hsts: bool,
    /// Cross-origin policy.
    pub cors: CorsPolicy,
    /// Allow credentials (cookies / `Authorization`) on CORS requests.
    /// Requires an explicit origin list — never `*`.
    pub cors_allow_credentials: bool,
    /// Per-client rate limit; `None` disables it.
    pub rate_limit: Option<RateLimitConfig>,
    /// How many reverse proxies sit in front of the service and append to
    /// `X-Forwarded-For`. `0` (the default) means *never* trust that
    /// header, so a client cannot dodge the rate limit by spoofing it.
    pub trusted_proxy_hops: usize,
    /// Serve Prometheus metrics at `/metrics`.
    pub metrics: bool,
    /// Bearer token required for `/metrics`; `None` leaves it open (fine
    /// when only an internal network can reach it).
    pub metrics_token: Option<String>,
    /// Log one structured line per request (see [`crate::accesslog`]).
    /// On by default; `SHACORE_ACCESS_LOG=0` turns it off.
    pub access_log: bool,
    /// CSRF protection for cookie-authenticated APIs (see [`crate::csrf`]);
    /// `None` (the default) leaves it off.
    pub csrf: Option<crate::csrf::CsrfConfig>,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: 2 * 1024 * 1024,
            request_timeout: Some(Duration::from_secs(30)),
            security_headers: true,
            content_security_policy: Some(DEFAULT_CSP.to_string()),
            hsts: false,
            cors: CorsPolicy::Disabled,
            cors_allow_credentials: false,
            rate_limit: None,
            trusted_proxy_hops: 0,
            metrics: false,
            metrics_token: None,
            access_log: true,
            csrf: None,
        }
    }
}

impl SecurityConfig {
    /// Turn on CSRF protection (see [`crate::csrf`]).
    pub fn csrf(mut self, cfg: crate::csrf::CsrfConfig) -> Self {
        self.csrf = Some(cfg);
        self
    }

    /// Set [`max_body_bytes`](Self::max_body_bytes).
    #[must_use]
    pub fn max_body_bytes(mut self, n: usize) -> Self {
        self.max_body_bytes = n;
        self
    }

    /// Set the request timeout.
    #[must_use]
    pub fn request_timeout(mut self, d: Duration) -> Self {
        self.request_timeout = Some(d);
        self
    }

    /// Allow exactly these origins.
    #[must_use]
    pub fn cors_origins<I, S>(mut self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.cors = CorsPolicy::Origins(origins.into_iter().map(Into::into).collect());
        self
    }

    /// Enable rate limiting.
    #[must_use]
    pub fn rate_limit(mut self, cfg: RateLimitConfig) -> Self {
        self.rate_limit = Some(cfg);
        self
    }

    /// Replace (or with `None`, remove) the `Content-Security-Policy`.
    /// Needed if the same service also serves HTML pages.
    #[must_use]
    pub fn content_security_policy(mut self, csp: Option<&str>) -> Self {
        self.content_security_policy = csp.map(str::to_string);
        self
    }

    /// Turn the per-request access log on or off.
    #[must_use]
    pub fn access_log(mut self, on: bool) -> Self {
        self.access_log = on;
        self
    }

    /// Enable `/metrics`, optionally protected by a bearer token.
    #[must_use]
    pub fn metrics(mut self, token: Option<&str>) -> Self {
        self.metrics = true;
        self.metrics_token = token.map(str::to_string);
        self
    }

    /// Read the config from `SHACORE_*` environment variables (see the
    /// module table), starting from the defaults.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] for an unparsable value or an invalid
    /// combination — a typo'd limit must stop the boot, not silently fall
    /// back to something weaker.
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// Like [`from_env`](Self::from_env) with an injectable lookup, so
    /// tests never touch the process environment.
    ///
    /// # Errors
    /// See [`from_env`](Self::from_env).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ShacoreError> {
        fn num<T: std::str::FromStr>(
            get: &impl Fn(&str) -> Option<String>,
            key: &str,
        ) -> Result<Option<T>, ShacoreError> {
            match get(key) {
                None => Ok(None),
                Some(v) if v.trim().is_empty() => Ok(None),
                Some(v) => v.trim().parse::<T>().map(Some).map_err(|_| {
                    ShacoreError::Config(format!("{key}={v:?} is not a valid number"))
                }),
            }
        }
        let flag = |key: &str| {
            get(key).map(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            })
        };

        let mut cfg = Self::default();
        if let Some(n) = num::<usize>(&get, "SHACORE_MAX_BODY_BYTES")? {
            cfg.max_body_bytes = n;
        }
        if let Some(s) = num::<u64>(&get, "SHACORE_REQUEST_TIMEOUT_SECS")? {
            cfg.request_timeout = (s > 0).then(|| Duration::from_secs(s));
        }
        if let Some(b) = flag("SHACORE_SECURITY_HEADERS") {
            cfg.security_headers = b;
        }
        if let Some(b) = flag("SHACORE_HSTS") {
            cfg.hsts = b;
        }
        if let Some(raw) = get("SHACORE_CORS_ORIGINS") {
            let raw = raw.trim();
            cfg.cors = if raw.is_empty() {
                CorsPolicy::Disabled
            } else if raw == "*" {
                CorsPolicy::AnyOrigin
            } else {
                CorsPolicy::Origins(
                    raw.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                )
            };
        }
        if let Some(b) = flag("SHACORE_CORS_CREDENTIALS") {
            cfg.cors_allow_credentials = b;
        }
        if let Some(n) = num::<usize>(&get, "SHACORE_TRUST_PROXY_HOPS")? {
            cfg.trusted_proxy_hops = n;
        }
        if let Some(per_min) = num::<u32>(&get, "SHACORE_RATE_LIMIT_PER_MINUTE")? {
            if per_min > 0 {
                let burst = num::<u32>(&get, "SHACORE_RATE_LIMIT_BURST")?.unwrap_or(per_min);
                cfg.rate_limit = Some(RateLimitConfig::per_minute(per_min).burst(burst));
            }
        }
        if let Some(b) = flag("SHACORE_ACCESS_LOG") {
            cfg.access_log = b;
        }
        // CSRF: enabled by SHACORE_CSRF_SECRET. With no explicit origin list it
        // trusts the same origins as CORS.
        cfg.csrf = crate::csrf::CsrfConfig::from_lookup(&get)?;
        if let (Some(c), CorsPolicy::Origins(list)) = (cfg.csrf.as_mut(), &cfg.cors) {
            if c.allowed_origins.is_empty() {
                c.allowed_origins = list.clone();
            }
        }
        if flag("SHACORE_METRICS").unwrap_or(false) {
            cfg.metrics = true;
            cfg.metrics_token = get("SHACORE_METRICS_TOKEN").filter(|t| !t.is_empty());
        }
        cfg.validate()?;
        Ok(cfg)
    }

    /// Reject configurations that would be unsafe or meaningless.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] describing the first problem found.
    pub fn validate(&self) -> Result<(), ShacoreError> {
        if self.max_body_bytes == 0 {
            return Err(ShacoreError::Config("max_body_bytes must be > 0".into()));
        }
        if self.cors_allow_credentials && self.cors == CorsPolicy::AnyOrigin {
            return Err(ShacoreError::Config(
                "CORS: credentials cannot be combined with origin `*` — list the \
                 allowed origins explicitly"
                    .into(),
            ));
        }
        if let CorsPolicy::Origins(list) = &self.cors {
            if list.is_empty() {
                return Err(ShacoreError::Config("CORS: empty origin list".into()));
            }
            for o in list {
                if o == "*"
                    || o.ends_with('/')
                    || !(o.starts_with("http://") || o.starts_with("https://"))
                {
                    return Err(ShacoreError::Config(format!(
                        "CORS: invalid origin {o:?} — use scheme://host[:port] with no \
                         path or trailing slash"
                    )));
                }
                HeaderValue::from_str(o)
                    .map_err(|_| ShacoreError::Config(format!("CORS: invalid origin {o:?}")))?;
            }
        }
        if let Some(csp) = &self.content_security_policy {
            HeaderValue::from_str(csp)
                .map_err(|_| ShacoreError::Config("invalid Content-Security-Policy".into()))?;
        }
        if let Some(rl) = &self.rate_limit {
            rl.validate()?;
        }
        Ok(())
    }
}

/// Compare two secrets (API keys, tokens) in constant time, so response
/// timing can't be used to guess them byte by byte. Use this instead of
/// `==` for anything an attacker is trying to guess.
#[must_use]
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    a.ct_eq(b).into()
}

/// Wrap `router` in the protections described by `cfg`. Called by the
/// engine after your own `extend` closure, so static files and any
/// routes you add are covered too.
///
/// Layer order, outermost first: request-id → panic containment →
/// security headers → CORS → body limit → timeout → (your routes).
///
/// # Errors
/// [`ShacoreError::Config`] if `cfg` fails [`SecurityConfig::validate`].
pub fn apply(router: Router, cfg: &SecurityConfig) -> Result<Router, ShacoreError> {
    cfg.validate()?;
    let mut r = router;

    // Registered before any layer so the whole stack below covers it.
    let metrics = cfg
        .metrics
        .then(|| std::sync::Arc::new(crate::metrics::Metrics::new()));
    if let Some(m) = &metrics {
        let (hm, token) = (m.clone(), cfg.metrics_token.clone());
        r = r.route(
            "/metrics",
            axum::routing::get(move |req: Request| {
                crate::metrics::handler(hm.clone(), token.clone(), req)
            }),
        );
    }

    if let Some(timeout) = cfg.request_timeout {
        r = r.layer(axum::middleware::from_fn(
            move |req: Request, next: Next| async move {
                match tokio::time::timeout(timeout, next.run(req)).await {
                    Ok(resp) => resp,
                    Err(_) => ApiError::deadline_exceeded("request timed out").into_response(),
                }
            },
        ));
    }

    if let Some(csrf) = &cfg.csrf {
        let csrf = std::sync::Arc::new(csrf.clone());
        r = r.layer(axum::middleware::from_fn(
            move |req: Request, next: Next| crate::csrf::middleware(csrf.clone(), req, next),
        ));
    }

    if let Some(rl) = &cfg.rate_limit {
        let limiter = std::sync::Arc::new(crate::ratelimit::RateLimiter::new(rl.clone()));
        let hops = cfg.trusted_proxy_hops;
        r = r.layer(axum::middleware::from_fn(
            move |req: Request, next: Next| {
                crate::ratelimit::middleware(limiter.clone(), hops, req, next)
            },
        ));
    }

    // Both limits: the tower layer rejects oversize bodies (413); axum's
    // own `DefaultBodyLimit` (2 MB) would otherwise silently cap a
    // *raised* limit for the `Bytes`/`Json`/`Multipart` extractors.
    r = r
        .layer(axum::extract::DefaultBodyLimit::max(cfg.max_body_bytes))
        .layer(RequestBodyLimitLayer::new(cfg.max_body_bytes));

    match &cfg.cors {
        CorsPolicy::Disabled => {}
        policy => {
            use axum::http::Method;
            let mut cors = CorsLayer::new()
                .allow_methods([
                    Method::GET,
                    Method::POST,
                    Method::PUT,
                    Method::PATCH,
                    Method::DELETE,
                    Method::OPTIONS,
                ])
                .allow_headers([
                    header::CONTENT_TYPE,
                    header::AUTHORIZATION,
                    header::ACCEPT,
                    HeaderName::from_static(crate::csrf::CSRF_HEADER),
                ])
                .expose_headers([HeaderName::from_static(crate::csrf::CSRF_HEADER)])
                .max_age(Duration::from_secs(600));
            cors = match policy {
                CorsPolicy::AnyOrigin => cors.allow_origin(AllowOrigin::any()),
                CorsPolicy::Origins(list) => cors.allow_origin(AllowOrigin::list(
                    list.iter().filter_map(|o| HeaderValue::from_str(o).ok()),
                )),
                CorsPolicy::Disabled => cors,
            };
            if cfg.cors_allow_credentials {
                cors = cors.allow_credentials(true);
            }
            r = r.layer(cors);
        }
    }

    if cfg.security_headers {
        let mut headers: Vec<(HeaderName, HeaderValue)> = vec![
            (
                header::X_CONTENT_TYPE_OPTIONS,
                HeaderValue::from_static("nosniff"),
            ),
            (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
            (
                header::REFERRER_POLICY,
                HeaderValue::from_static("no-referrer"),
            ),
            (
                HeaderName::from_static("permissions-policy"),
                HeaderValue::from_static("camera=(), microphone=(), geolocation=()"),
            ),
        ];
        if let Some(csp) = &cfg.content_security_policy {
            if let Ok(v) = HeaderValue::from_str(csp) {
                headers.push((header::CONTENT_SECURITY_POLICY, v));
            }
        }
        if cfg.hsts {
            headers.push((
                header::STRICT_TRANSPORT_SECURITY,
                HeaderValue::from_static("max-age=31536000; includeSubDomains"),
            ));
        }
        for (name, value) in headers {
            // `if_not_present`: a handler that sets its own value wins.
            r = r.layer(SetResponseHeaderLayer::if_not_present(name, value));
        }
    }

    r = r.layer(CatchPanicLayer::custom(panic_response));

    if let Some(m) = metrics {
        // Outside panic containment so a contained panic is counted as a 500.
        r = r.layer(axum::middleware::from_fn(
            move |req: Request, next: Next| crate::metrics::middleware(m.clone(), req, next),
        ));
    }

    if cfg.access_log {
        // Outside panic containment and the metrics layer, inside the
        // request-id layers (so the id is available to log).
        r = r.layer(axum::middleware::from_fn(crate::accesslog::middleware));
    }

    let x_request_id = HeaderName::from_static("x-request-id");
    r = r
        .layer(PropagateRequestIdLayer::new(x_request_id.clone()))
        .layer(SetRequestIdLayer::new(x_request_id, MakeRequestUuid));

    Ok(r)
}

/// Turn a handler panic into a generic JSON 500. The panic payload is
/// logged, never sent to the client.
fn panic_response(err: Box<dyn Any + Send + 'static>) -> Response<Body> {
    let detail = err
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| err.downcast_ref::<&str>().copied())
        .unwrap_or("non-string panic payload");
    tracing::error!(panic = %detail, "handler panicked");
    let mut resp = ApiError::internal("internal server error").into_response();
    *resp.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request as HttpRequest;
    use axum::routing::{get, post};
    use tower::util::ServiceExt;

    async fn send(app: Router, req: HttpRequest<Body>) -> Response {
        app.oneshot(req).await.unwrap()
    }

    fn app(cfg: &SecurityConfig) -> Router {
        let r = Router::new()
            .route("/ok", get(|| async { "ok" }))
            .route(
                "/echo",
                post(|body: axum::body::Bytes| async move { body.len().to_string() }),
            )
            .route(
                "/boom",
                get(|| async {
                    panic!("secret internal detail");
                    #[allow(unreachable_code)]
                    "x"
                }),
            )
            .route(
                "/slow",
                get(|| async {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    "late"
                }),
            );
        apply(r, cfg).unwrap()
    }

    fn get_req(uri: &str) -> HttpRequest<Body> {
        HttpRequest::builder().uri(uri).body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn security_headers_present_by_default() {
        let resp = send(app(&SecurityConfig::default()), get_req("/ok")).await;
        let h = resp.headers();
        assert_eq!(h["x-content-type-options"], "nosniff");
        assert_eq!(h["x-frame-options"], "DENY");
        assert_eq!(h["referrer-policy"], "no-referrer");
        assert!(h["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("default-src 'none'"));
        assert!(
            h.get("strict-transport-security").is_none(),
            "HSTS must be opt-in"
        );
    }

    #[tokio::test]
    async fn hsts_only_when_enabled() {
        let cfg = SecurityConfig {
            hsts: true,
            ..Default::default()
        };
        let resp = send(app(&cfg), get_req("/ok")).await;
        assert!(resp.headers()["strict-transport-security"]
            .to_str()
            .unwrap()
            .contains("max-age"));
    }

    #[tokio::test]
    async fn headers_can_be_disabled() {
        let cfg = SecurityConfig {
            security_headers: false,
            ..Default::default()
        };
        let resp = send(app(&cfg), get_req("/ok")).await;
        assert!(resp.headers().get("x-frame-options").is_none());
    }

    #[tokio::test]
    async fn oversize_body_is_413_and_small_body_passes() {
        let cfg = SecurityConfig::default().max_body_bytes(16);
        let small = HttpRequest::post("/echo")
            .body(Body::from("0123456789"))
            .unwrap();
        assert_eq!(send(app(&cfg), small).await.status(), StatusCode::OK);
        let big = HttpRequest::post("/echo")
            .body(Body::from(vec![b'a'; 64]))
            .unwrap();
        assert_eq!(
            send(app(&cfg), big).await.status(),
            StatusCode::PAYLOAD_TOO_LARGE
        );
    }

    #[tokio::test]
    async fn raised_limit_beats_axums_2mb_default() {
        let cfg = SecurityConfig::default().max_body_bytes(4 * 1024 * 1024);
        let req = HttpRequest::post("/echo")
            .body(Body::from(vec![b'a'; 3 * 1024 * 1024]))
            .unwrap();
        assert_eq!(send(app(&cfg), req).await.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn slow_handler_times_out_with_json_504() {
        let cfg = SecurityConfig::default().request_timeout(Duration::from_millis(50));
        let resp = send(app(&cfg), get_req("/slow")).await;
        assert_eq!(resp.status(), StatusCode::GATEWAY_TIMEOUT);
        let body = axum::body::to_bytes(resp.into_body(), 4096).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains("deadline_exceeded"));
    }

    #[tokio::test]
    async fn panic_becomes_generic_500_without_leaking() {
        let resp = send(app(&SecurityConfig::default()), get_req("/boom")).await;
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = axum::body::to_bytes(resp.into_body(), 4096).await.unwrap();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("internal"));
        assert!(
            !text.contains("secret internal detail"),
            "panic message leaked: {text}"
        );
    }

    #[tokio::test]
    async fn request_id_generated_and_client_id_preserved() {
        let resp = send(app(&SecurityConfig::default()), get_req("/ok")).await;
        assert!(!resp.headers()["x-request-id"].is_empty());
        let req = HttpRequest::get("/ok")
            .header("x-request-id", "abc-123")
            .body(Body::empty())
            .unwrap();
        let resp = send(app(&SecurityConfig::default()), req).await;
        assert_eq!(resp.headers()["x-request-id"], "abc-123");
    }

    #[tokio::test]
    async fn cors_disabled_by_default() {
        let req = HttpRequest::get("/ok")
            .header("origin", "https://evil.example")
            .body(Body::empty())
            .unwrap();
        let resp = send(app(&SecurityConfig::default()), req).await;
        assert!(resp.headers().get("access-control-allow-origin").is_none());
    }

    #[tokio::test]
    async fn cors_allows_listed_origin_only() {
        let cfg = SecurityConfig::default().cors_origins(["https://app.example.com"]);
        let ok = HttpRequest::get("/ok")
            .header("origin", "https://app.example.com")
            .body(Body::empty())
            .unwrap();
        let resp = send(app(&cfg), ok).await;
        assert_eq!(
            resp.headers()["access-control-allow-origin"],
            "https://app.example.com"
        );
        let bad = HttpRequest::get("/ok")
            .header("origin", "https://evil.example")
            .body(Body::empty())
            .unwrap();
        let resp = send(app(&cfg), bad).await;
        assert!(resp.headers().get("access-control-allow-origin").is_none());
    }

    #[tokio::test]
    async fn cors_preflight_is_answered() {
        let cfg = SecurityConfig::default().cors_origins(["https://app.example.com"]);
        let req = HttpRequest::builder()
            .method("OPTIONS")
            .uri("/echo")
            .header("origin", "https://app.example.com")
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .body(Body::empty())
            .unwrap();
        let resp = send(app(&cfg), req).await;
        assert!(resp.status().is_success());
        assert!(resp.headers()["access-control-allow-methods"]
            .to_str()
            .unwrap()
            .contains("POST"));
    }

    #[test]
    fn validate_rejects_wildcard_with_credentials() {
        let cfg = SecurityConfig {
            cors: CorsPolicy::AnyOrigin,
            cors_allow_credentials: true,
            ..Default::default()
        };
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn validate_rejects_malformed_origins() {
        for bad in ["*", "app.example.com", "https://app.example.com/"] {
            let cfg = SecurityConfig::default().cors_origins([bad]);
            assert!(cfg.validate().is_err(), "{bad} should be rejected");
        }
    }

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn from_lookup_defaults_are_the_secure_defaults() {
        let cfg = SecurityConfig::from_lookup(env(&[])).unwrap();
        assert_eq!(cfg.max_body_bytes, 2 * 1024 * 1024);
        assert_eq!(cfg.request_timeout, Some(Duration::from_secs(30)));
        assert_eq!(cfg.cors, CorsPolicy::Disabled);
        assert!(cfg.rate_limit.is_none() && !cfg.metrics && cfg.trusted_proxy_hops == 0);
    }

    #[test]
    fn from_lookup_reads_every_variable() {
        let cfg = SecurityConfig::from_lookup(env(&[
            ("SHACORE_MAX_BODY_BYTES", "1024"),
            ("SHACORE_REQUEST_TIMEOUT_SECS", "0"),
            (
                "SHACORE_CORS_ORIGINS",
                "https://a.example, https://b.example",
            ),
            ("SHACORE_HSTS", "true"),
            ("SHACORE_TRUST_PROXY_HOPS", "1"),
            ("SHACORE_RATE_LIMIT_PER_MINUTE", "120"),
            ("SHACORE_METRICS", "1"),
            ("SHACORE_METRICS_TOKEN", "tok"),
        ]))
        .unwrap();
        assert_eq!(cfg.max_body_bytes, 1024);
        assert_eq!(cfg.request_timeout, None);
        assert_eq!(
            cfg.cors,
            CorsPolicy::Origins(vec!["https://a.example".into(), "https://b.example".into()])
        );
        assert!(cfg.hsts && cfg.metrics && cfg.rate_limit.is_some());
        assert_eq!(cfg.trusted_proxy_hops, 1);
        assert_eq!(cfg.metrics_token.as_deref(), Some("tok"));
    }

    #[test]
    fn from_lookup_fails_loudly_on_garbage() {
        let err =
            SecurityConfig::from_lookup(env(&[("SHACORE_MAX_BODY_BYTES", "lots")])).unwrap_err();
        assert!(matches!(err, ShacoreError::Config(m) if m.contains("SHACORE_MAX_BODY_BYTES")));
        assert!(SecurityConfig::from_lookup(env(&[
            ("SHACORE_CORS_ORIGINS", "*"),
            ("SHACORE_CORS_CREDENTIALS", "1"),
        ]))
        .is_err());
    }
}
