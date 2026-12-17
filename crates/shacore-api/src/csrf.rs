//! CSRF protection (cross-site request forgery).
//!
//! # The attack in one paragraph
//!
//! A browser attaches your cookies to *every* request to your site, even
//! one triggered by a different website. If a user is logged in with a
//! cookie, a hostile page can make their browser send
//! `POST https://shop.example/orders/cancel-all` and the cookie rides along.
//!
//! # Do I need this?
//!
//! * API called with an `Authorization: Bearer ...` header (mobile apps,
//!   single-page apps that keep the token in memory): **no**. Browsers never
//!   add that header on their own, so the attack does not work. Requests
//!   with a bearer token are exempt here.
//! * API that authenticates with **cookies**: **yes**. Turn this on.
//!
//! # How it works (signed double-submit cookie)
//!
//! 1. On a safe request (`GET`, `HEAD`, `OPTIONS`, `TRACE`) the server sets a
//!    cookie holding a token and also returns it in the `X-CSRF-Token`
//!    response header.
//! 2. Your front-end copies the token into an `X-CSRF-Token` **request**
//!    header on every `POST`/`PUT`/`PATCH`/`DELETE`.
//! 3. The server accepts the request only if header and cookie match **and**
//!    the token carries a valid signature made with the server's secret.
//!    A hostile site can make the browser *send* the cookie but cannot
//!    *read* it, so it cannot fill in the header. The signature stops
//!    "cookie tossing" (an attacker planting their own cookie from a sibling
//!    sub-domain), because they cannot sign a token.
//! 4. If the request carries an `Origin` header it must be one of the
//!    allowed origins (defence in depth, and it also blocks "login CSRF").
//!
//! A state-changing request with no cookies at all and no bearer token is
//! let through: there is no ambient credential to abuse, and a private
//! route will reject it for lack of authentication anyway.
//!
//! Turn it on with [`SecurityConfig::csrf`](crate::security::SecurityConfig::csrf)
//! or the `SHACORE_CSRF_SECRET` environment variable.

use axum::extract::Request;
use axum::http::{header, HeaderName, HeaderValue, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use shacore_core::error::ShacoreError;
use std::sync::Arc;

use crate::error::ApiError;
use crate::security::constant_time_eq;

/// Header the client sends the token in, and the server returns it in.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Shortest accepted secret, in bytes.
pub const MIN_SECRET_BYTES: usize = 32;

/// CSRF settings. Build with [`CsrfConfig::new`] or [`CsrfConfig::from_lookup`].
#[derive(Clone)]
pub struct CsrfConfig {
    secret: Vec<u8>,
    /// Name of the cookie holding the token.
    pub cookie_name: String,
    /// Origins allowed to make state-changing requests, e.g.
    /// `https://shop.example`. Empty: the `Origin` must match the request's
    /// own `Host` instead.
    pub allowed_origins: Vec<String>,
    /// Add the `Secure` attribute to the cookie (leave `true` unless you
    /// are developing over plain `http://localhost`).
    pub secure: bool,
}

impl std::fmt::Debug for CsrfConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CsrfConfig")
            .field("secret", &"[redacted]")
            .field("cookie_name", &self.cookie_name)
            .field("allowed_origins", &self.allowed_origins)
            .field("secure", &self.secure)
            .finish()
    }
}

impl CsrfConfig {
    /// New configuration signing tokens with `secret` (at least
    /// [`MIN_SECRET_BYTES`] bytes of randomness; keep it out of source
    /// control).
    ///
    /// # Errors
    /// The secret is too short.
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, ShacoreError> {
        let secret = secret.as_ref();
        if secret.len() < MIN_SECRET_BYTES {
            return Err(ShacoreError::Config(format!(
                "the CSRF secret must be at least {MIN_SECRET_BYTES} bytes"
            )));
        }
        Ok(Self {
            secret: secret.to_vec(),
            cookie_name: "shacore_csrf".into(),
            allowed_origins: Vec::new(),
            secure: true,
        })
    }

    /// Read `SHACORE_CSRF_SECRET` (required) and the optional
    /// `SHACORE_CSRF_ORIGINS` (comma-separated) and `SHACORE_CSRF_INSECURE_COOKIE=1`
    /// (development only). `Ok(None)` when no secret is set.
    ///
    /// # Errors
    /// The secret is set but too short.
    pub fn from_lookup(
        get: &impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, ShacoreError> {
        let Some(secret) = get("SHACORE_CSRF_SECRET").filter(|s| !s.trim().is_empty()) else {
            return Ok(None);
        };
        let mut cfg = Self::new(secret.trim())?;
        if let Some(list) = get("SHACORE_CSRF_ORIGINS") {
            cfg.allowed_origins = list
                .split(',')
                .map(|o| o.trim().trim_end_matches('/').to_string())
                .filter(|o| !o.is_empty())
                .collect();
        }
        if get("SHACORE_CSRF_INSECURE_COOKIE").is_some_and(|v| v.trim() == "1") {
            cfg.secure = false;
        }
        Ok(Some(cfg))
    }

    /// Set the allowed origins (builder style).
    pub fn allowed_origins<I, S>(mut self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.allowed_origins = origins
            .into_iter()
            .map(|o| o.into().trim_end_matches('/').to_string())
            .collect();
        self
    }

    /// Set the cookie's `Secure` attribute (builder style).
    pub fn secure(mut self, on: bool) -> Self {
        self.secure = on;
        self
    }

    fn mac(&self, data: &[u8]) -> Vec<u8> {
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.secret)
            .expect("HMAC accepts keys of any length");
        m.update(data);
        m.finalize().into_bytes().to_vec()
    }

    /// Create a fresh, signed token.
    fn issue(&self) -> String {
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).expect("the operating system's random source failed");
        let raw = hex(&raw);
        let sig = hex(&self.mac(raw.as_bytes()));
        format!("{raw}.{sig}")
    }

    /// Whether `token` was signed with our secret.
    fn is_valid(&self, token: &str) -> bool {
        let Some((raw, sig)) = token.split_once('.') else {
            return false;
        };
        if raw.len() != 64 {
            return false;
        }
        constant_time_eq(hex(&self.mac(raw.as_bytes())).as_bytes(), sig.as_bytes())
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// Read a cookie's value from the request's `Cookie` headers.
fn cookie_value(req: &Request, name: &str) -> Option<String> {
    req.headers()
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

fn is_safe_method(m: &Method) -> bool {
    matches!(
        *m,
        Method::GET | Method::HEAD | Method::OPTIONS | Method::TRACE
    )
}

fn origin_allowed(cfg: &CsrfConfig, req: &Request) -> bool {
    let Some(origin) = req.headers().get(header::ORIGIN) else {
        return true; // not a browser cross-origin request
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    let origin = origin.trim_end_matches('/');
    if !cfg.allowed_origins.is_empty() {
        return cfg.allowed_origins.iter().any(|o| o == origin);
    }
    // No list configured: the origin's host must be the host asked for.
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    origin
        .split_once("://")
        .is_some_and(|(_, h)| !host.is_empty() && h == host)
}

fn deny(message: &str) -> Response {
    ApiError::permission_denied(message).into_response()
}

/// The middleware. Installed by [`crate::security::apply`].
pub async fn middleware(cfg: Arc<CsrfConfig>, req: Request, next: Next) -> Response {
    if !is_safe_method(req.method()) {
        let bearer = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.len() > 7 && v[..7].eq_ignore_ascii_case("bearer "));
        if !bearer {
            if !origin_allowed(&cfg, &req) {
                return deny("request origin is not allowed");
            }
            if req.headers().contains_key(header::COOKIE) {
                let cookie = cookie_value(&req, &cfg.cookie_name);
                let sent = req
                    .headers()
                    .get(CSRF_HEADER)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned);
                let ok = match (&cookie, &sent) {
                    (Some(c), Some(h)) => {
                        constant_time_eq(c.as_bytes(), h.as_bytes()) && cfg.is_valid(c)
                    }
                    _ => false,
                };
                if !ok {
                    return deny("CSRF token missing or invalid");
                }
            }
        }
        return next.run(req).await;
    }

    // Safe request: make sure the caller has a valid token, and hand it back.
    let existing = cookie_value(&req, &cfg.cookie_name).filter(|t| cfg.is_valid(t));
    let mut resp = next.run(req).await;
    let (token, fresh) = match existing {
        Some(t) => (t, false),
        None => (cfg.issue(), true),
    };
    if let Ok(v) = HeaderValue::from_str(&token) {
        resp.headers_mut()
            .insert(HeaderName::from_static(CSRF_HEADER), v);
    }
    if fresh {
        let cookie = format!(
            "{}={}; Path=/; SameSite=Strict{}",
            cfg.cookie_name,
            token,
            if cfg.secure { "; Secure" } else { "" }
        );
        if let Ok(v) = HeaderValue::from_str(&cookie) {
            resp.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::StatusCode;
    use axum::routing::{get, post};
    use axum::Router;
    use tower::util::ServiceExt;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn app(cfg: CsrfConfig) -> Router {
        let cfg = Arc::new(cfg);
        Router::new()
            .route("/", get(|| async { "page" }).post(|| async { "done" }))
            .route("/x", post(|| async { "done" }))
            .layer(axum::middleware::from_fn(
                move |req: Request, next: Next| middleware(cfg.clone(), req, next),
            ))
    }

    fn cfg() -> CsrfConfig {
        CsrfConfig::new(SECRET).unwrap()
    }

    async fn send(app: &Router, req: axum::http::request::Builder) -> Response {
        app.clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    /// Fetch a page and return `(token, set_cookie_header)`.
    async fn token(app: &Router) -> (String, String) {
        let r = send(app, Request::builder().uri("/")).await;
        assert_eq!(r.status(), StatusCode::OK);
        let t = r.headers()[CSRF_HEADER].to_str().unwrap().to_string();
        let c = r.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .to_string();
        (t, c)
    }

    #[tokio::test]
    async fn safe_requests_get_a_signed_token_in_cookie_and_header() {
        let a = app(cfg());
        let (t, c) = token(&a).await;
        assert!(c.starts_with(&format!("shacore_csrf={t}")), "{c}");
        assert!(c.contains("SameSite=Strict") && c.contains("Secure"), "{c}");
        assert!(
            !c.contains("HttpOnly"),
            "the front-end must be able to read it"
        );
        assert!(cfg().is_valid(&t));
        // A request that already has a valid cookie is not given another.
        let r = send(
            &a,
            Request::builder()
                .uri("/")
                .header("cookie", format!("shacore_csrf={t}")),
        )
        .await;
        assert!(r.headers().get(header::SET_COOKIE).is_none());
        assert_eq!(r.headers()[CSRF_HEADER], t.as_str());
    }

    #[tokio::test]
    async fn cookie_without_matching_header_is_forbidden() {
        let a = app(cfg());
        let (t, _) = token(&a).await;
        let cookie = format!("shacore_csrf={t}");
        // no header
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", &cookie),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        // wrong header
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", &cookie)
                .header(CSRF_HEADER, "nope"),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        // matching header: allowed
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", &cookie)
                .header(CSRF_HEADER, &t),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn an_attacker_chosen_cookie_is_rejected_even_when_header_matches() {
        let a = app(cfg());
        let forged = format!("{}.{}", "a".repeat(64), "b".repeat(64));
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", format!("shacore_csrf={forged}"))
                .header(CSRF_HEADER, &forged),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
        // a token signed with a different secret is also rejected
        let other = CsrfConfig::new("ffffffffffffffffffffffffffffffff")
            .unwrap()
            .issue();
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", format!("shacore_csrf={other}"))
                .header(CSRF_HEADER, &other),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn requests_with_no_ambient_credentials_pass() {
        let a = app(cfg());
        let r = send(&a, Request::builder().method("POST").uri("/x")).await;
        assert_eq!(r.status(), StatusCode::OK, "no cookies: nothing to forge");
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", "other=1")
                .header("authorization", "Bearer abc"),
        )
        .await;
        assert_eq!(
            r.status(),
            StatusCode::OK,
            "bearer tokens are not CSRF-able"
        );
        // ...but a cookie without a bearer token must carry the CSRF token.
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("cookie", "session=1"),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn origin_is_checked() {
        let a = app(cfg().allowed_origins(["https://shop.example/"]));
        let post = |o: &'static str| {
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("origin", o)
        };
        assert_eq!(
            send(&a, post("https://shop.example")).await.status(),
            StatusCode::OK
        );
        assert_eq!(
            send(&a, post("https://evil.example")).await.status(),
            StatusCode::FORBIDDEN
        );

        // No list: origin must match the Host.
        let a = app(cfg());
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("host", "api.test")
                .header("origin", "https://api.test"),
        )
        .await;
        assert_eq!(r.status(), StatusCode::OK);
        let r = send(
            &a,
            Request::builder()
                .method("POST")
                .uri("/x")
                .header("host", "api.test")
                .header("origin", "https://evil.test"),
        )
        .await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn configuration_rules() {
        assert!(CsrfConfig::new("short").is_err());
        let none = |_: &str| None;
        assert!(CsrfConfig::from_lookup(&none).unwrap().is_none());
        let get = |k: &str| match k {
            "SHACORE_CSRF_SECRET" => Some(SECRET.to_string()),
            "SHACORE_CSRF_ORIGINS" => Some("https://a.test/, https://b.test".to_string()),
            _ => None,
        };
        let c = CsrfConfig::from_lookup(&get).unwrap().unwrap();
        assert_eq!(c.allowed_origins, ["https://a.test", "https://b.test"]);
        let short = |k: &str| (k == "SHACORE_CSRF_SECRET").then(|| "tiny".to_string());
        assert!(CsrfConfig::from_lookup(&short).is_err());
        assert!(!format!("{c:?}").contains(SECRET));
    }
}
