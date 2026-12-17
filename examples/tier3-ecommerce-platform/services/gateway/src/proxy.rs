//! Forwarding requests to the internal services.
//!
//! Security rules enforced here, each one explained where it is applied:
//!  1. only paths that match the allowlist are forwarded;
//!  2. dot-segments and encoded slashes in the path are refused, so a path
//!     cannot "walk out" of an allowed prefix (e.g. into `/internal`);
//!  3. only a few request headers are passed on (no `Host`, no `X-Forwarded-*`
//!     that a client could forge);
//!  4. only a few response headers come back;
//!  5. bodies are size-limited and redirects are never followed.

use crate::config::RouteRule;
use shacore::api::axum::body::{to_bytes, Body};
use shacore::api::axum::extract::{Extension, Request};
use shacore::api::axum::http::{header, HeaderName, Method};
use shacore::api::axum::response::{IntoResponse, Response};
use shacore::api::error::ApiError;
use shacore::clients::ServiceClient;
use std::sync::Arc;

// One shared client per internal service. Addresses come from the
// environment (SHACORE_SERVICE_<NAME>_URL).
static ACCOUNTS: ServiceClient = ServiceClient::new("accounts");
static CATALOG: ServiceClient = ServiceClient::new("catalog");
static ORDERS: ServiceClient = ServiceClient::new("orders");
static DASHBOARD: ServiceClient = ServiceClient::new("dashboard");

/// Headers copied from the browser's request to the service.
const FORWARD_REQUEST: [HeaderName; 5] = [
    header::AUTHORIZATION,
    header::COOKIE,
    header::CONTENT_TYPE,
    header::ACCEPT,
    header::ACCEPT_LANGUAGE,
];

/// Headers copied from the service's answer back to the browser.
const FORWARD_RESPONSE: [HeaderName; 3] =
    [header::CONTENT_TYPE, header::CACHE_CONTROL, header::ETAG];

/// The routing table, ready to use.
pub struct Table {
    routes: Vec<(String, &'static ServiceClient)>,
    max_body: usize,
}

impl Table {
    pub fn build(rules: &[RouteRule], max_body: usize) -> shacore::Result<Arc<Self>> {
        let mut routes = Vec::new();
        for r in rules {
            if !r.prefix.starts_with('/') || r.prefix.len() < 2 || r.prefix.ends_with('/') {
                shacore::anyhow::bail!("route prefix '{}' must look like /name", r.prefix);
            }
            if is_internal(&r.prefix) {
                shacore::anyhow::bail!("route prefix '{}' would expose internal routes", r.prefix);
            }
            let client: &'static ServiceClient = match r.service.as_str() {
                "accounts" => &ACCOUNTS,
                "catalog" => &CATALOG,
                "orders" => &ORDERS,
                "dashboard" => &DASHBOARD,
                other => {
                    shacore::anyhow::bail!("route {} points at unknown service '{other}'", r.prefix)
                }
            };
            routes.push((r.prefix.clone(), client));
        }
        Ok(Arc::new(Self { routes, max_body }))
    }

    /// Fail fast if a service address is missing or malformed.
    pub fn check_services(&self) -> shacore::Result<()> {
        for (_, c) in &self.routes {
            c.check().map_err(|e| shacore::anyhow::anyhow!("{e}"))?;
        }
        Ok(())
    }

    fn find(&self, path: &str) -> Option<&'static ServiceClient> {
        self.routes
            .iter()
            .find(|(prefix, _)| {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|r| r.starts_with('/'))
            })
            .map(|(_, c)| *c)
    }
}

/// Is this (a prefix of) an internal path?
fn is_internal(path: &str) -> bool {
    path == "/internal" || path.starts_with("/internal/")
}

/// Refuse paths that could be used to escape an allowed prefix.
///
/// `ServiceClient` already rejects literal `..`, backslashes and control
/// characters. This adds the ENCODED forms (`%2e`, `%2f`, `%5c`), because a
/// URL library may decode them into a dot-segment before sending.
pub fn is_safe_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    path.starts_with('/')
        && !path.starts_with("//")
        && !lower.contains("%2e")
        && !lower.contains("%2f")
        && !lower.contains("%5c")
        && !lower.contains("%00")
        && !path.contains('\\')
        && !path.contains('#')
        && !path
            .split('?')
            .next()
            .unwrap_or("")
            .split('/')
            .any(|s| s == "." || s == "..")
}

/// Handle every request that reaches the gateway.
pub async fn forward(Extension(table): Extension<Arc<Table>>, req: Request) -> Response {
    match forward_inner(&table, req).await {
        Ok(resp) => resp,
        Err(e) => e.into_response(),
    }
}

async fn forward_inner(table: &Table, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let path = parts.uri.path();

    // 1 + 2: allowlist and path safety. Both answer 404, so a caller learns
    // nothing about which internal paths exist.
    let not_found = || ApiError::not_found("no such route");
    if !is_safe_path(path) || is_internal(path) {
        return Err(not_found());
    }
    let client = table.find(path).ok_or_else(not_found)?;

    // Only the verbs a REST API uses. (CORS preflight `OPTIONS` is answered
    // by the CORS layer before it gets here.)
    if !matches!(
        parts.method,
        Method::GET | Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) {
        return Err(ApiError::new(
            shacore::api::error::ErrCode::InvalidArgument,
            "method not allowed",
        ));
    }

    // 5: read the body, but never more than the limit.
    let bytes = to_bytes(body, table.max_body)
        .await
        .map_err(|_| ApiError::invalid_argument("request body is too large"))?;

    let target = match parts.uri.query() {
        Some(q) => format!("{path}?{q}"),
        None => path.to_string(),
    };
    let mut up = client.request(parts.method.clone(), &target);
    // 3: pass on only the allowed headers.
    for name in &FORWARD_REQUEST {
        if let Some(v) = parts.headers.get(name) {
            up = up.header(name, v);
        }
    }
    if !bytes.is_empty() {
        up = up.body(bytes);
    }

    let resp = up.send().await.map_err(|e| {
        shacore::core::log::error!(error = %e, "upstream unreachable");
        ApiError::unavailable("service temporarily unavailable")
    })?;

    let mut out = Response::builder().status(resp.status());
    // 4: pass back only the allowed headers, plus every Set-Cookie (there
    // can be several, e.g. the session cookie).
    for name in &FORWARD_RESPONSE {
        if let Some(v) = resp.headers().get(name) {
            out = out.header(name, v);
        }
    }
    for v in resp.headers().get_all(header::SET_COOKIE) {
        out = out.header(header::SET_COOKIE, v);
    }
    let body = resp.bytes().await.map_err(|e| {
        shacore::core::log::error!(error = %e, "upstream body failed");
        ApiError::unavailable("service temporarily unavailable")
    })?;
    out.body(Body::from(body))
        .map_err(|_| ApiError::internal("could not build the response"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(p: &str, s: &str) -> RouteRule {
        RouteRule {
            prefix: p.into(),
            service: s.into(),
        }
    }

    #[test]
    fn prefixes_match_whole_segments_only() {
        let t = Table::build(&[rule("/orders", "orders")], 1024).unwrap();
        assert!(t.find("/orders").is_some());
        assert!(t.find("/orders/7").is_some());
        assert!(t.find("/orders-secret").is_none());
        assert!(t.find("/order").is_none());
    }

    #[test]
    fn bad_tables_are_refused() {
        assert!(Table::build(&[rule("/x", "nope")], 1).is_err());
        assert!(Table::build(&[rule("orders", "orders")], 1).is_err());
        assert!(Table::build(&[rule("/internal", "orders")], 1).is_err());
        assert!(Table::build(&[rule("/orders/", "orders")], 1).is_err());
    }

    #[test]
    fn path_tricks_are_refused() {
        for bad in [
            "//evil.com/x",
            "/products/../internal/x",
            "/products/%2e%2e/internal",
            "/products/%2E%2E/internal",
            "/products%2finternal",
            "/products\\x",
            "/products/%00",
        ] {
            assert!(!is_safe_path(bad), "{bad}");
        }
        for good in [
            "/products",
            "/products/7",
            "/products?kind=a%20b",
            "/orders/3/cancel",
        ] {
            assert!(is_safe_path(good), "{good}");
        }
    }
}
