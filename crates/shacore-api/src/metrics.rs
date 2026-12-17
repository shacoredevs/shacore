//! Prometheus metrics, with no extra dependencies: request counts,
//! latency histograms and an in-flight gauge, served at `GET /metrics` in
//! the Prometheus text exposition format.
//!
//! Opt in with [`crate::security::SecurityConfig::metrics`] or
//! `SHACORE_METRICS=1`. Set `SHACORE_METRICS_TOKEN` to require
//! `Authorization: Bearer <token>` (compared in constant time); without a
//! token the endpoint is open, which is only appropriate when it is
//! reachable solely from your cluster network.
//!
//! | Metric | Type | Labels |
//! | --- | --- | --- |
//! | `http_requests_total` | counter | `method`, `route`, `status` |
//! | `http_request_duration_seconds` | histogram | `method`, `route` |
//! | `http_requests_in_flight` | gauge | — |
//!
//! `route` is the **route template** (`/widgets/:id`), never the raw path,
//! so label cardinality stays bounded no matter what clients request;
//! anything that matched no route is recorded as `unmatched`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::{header, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use subtle::ConstantTimeEq;

const BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

#[derive(Default)]
struct Hist {
    counts: [u64; BUCKETS.len()],
    sum: f64,
    count: u64,
}

#[derive(Default)]
struct Inner {
    requests: BTreeMap<(String, String, u16), u64>,
    durations: BTreeMap<(String, String), Hist>,
}

/// Collected metrics. Cheap to clone-share via `Arc`.
#[derive(Default)]
pub struct Metrics {
    inner: Mutex<Inner>,
    in_flight: AtomicI64,
}

impl Metrics {
    /// A fresh, empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record one finished request.
    pub fn observe(&self, method: &str, route: &str, status: u16, seconds: f64) {
        let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        *g.requests
            .entry((method.into(), route.into(), status))
            .or_insert(0) += 1;
        let h = g
            .durations
            .entry((method.into(), route.into()))
            .or_default();
        for (i, le) in BUCKETS.iter().enumerate() {
            if seconds <= *le {
                h.counts[i] += 1;
            }
        }
        h.sum += seconds;
        h.count += 1;
    }

    /// Render the Prometheus text format.
    #[must_use]
    pub fn render(&self) -> String {
        let g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let mut out = String::new();
        out.push_str(
            "# HELP http_requests_total Total HTTP requests.\n# TYPE http_requests_total counter\n",
        );
        for ((m, r, s), n) in &g.requests {
            let _ = writeln!(
                out,
                "http_requests_total{{method=\"{}\",route=\"{}\",status=\"{s}\"}} {n}",
                esc(m),
                esc(r)
            );
        }
        out.push_str("# HELP http_request_duration_seconds HTTP request latency.\n# TYPE http_request_duration_seconds histogram\n");
        for ((m, r), h) in &g.durations {
            let (m, r) = (esc(m), esc(r));
            for (i, le) in BUCKETS.iter().enumerate() {
                let _ = writeln!(out, "http_request_duration_seconds_bucket{{method=\"{m}\",route=\"{r}\",le=\"{le}\"}} {}", h.counts[i]);
            }
            let _ = writeln!(out, "http_request_duration_seconds_bucket{{method=\"{m}\",route=\"{r}\",le=\"+Inf\"}} {}", h.count);
            let _ = writeln!(
                out,
                "http_request_duration_seconds_sum{{method=\"{m}\",route=\"{r}\"}} {}",
                h.sum
            );
            let _ = writeln!(
                out,
                "http_request_duration_seconds_count{{method=\"{m}\",route=\"{r}\"}} {}",
                h.count
            );
        }
        out.push_str("# HELP http_requests_in_flight Requests currently being served.\n# TYPE http_requests_in_flight gauge\n");
        let _ = writeln!(
            out,
            "http_requests_in_flight {}",
            self.in_flight.load(Ordering::Relaxed)
        );
        out
    }
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Decrements the in-flight gauge even if the request future is dropped
/// (client disconnect, timeout).
struct InFlight<'a>(&'a AtomicI64);
impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(crate) async fn middleware(m: Arc<Metrics>, req: Request, next: Next) -> Response {
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_string(), |p| p.as_str().to_string());
    if route == "/metrics" {
        return next.run(req).await;
    }
    let method = req.method().as_str().to_string();
    m.in_flight.fetch_add(1, Ordering::Relaxed);
    let _guard = InFlight(&m.in_flight);
    let start = Instant::now();
    let resp = next.run(req).await;
    m.observe(
        &method,
        &route,
        resp.status().as_u16(),
        start.elapsed().as_secs_f64(),
    );
    resp
}

/// Handler for `GET /metrics`, optionally gated by a bearer token.
pub(crate) async fn handler(m: Arc<Metrics>, token: Option<String>, req: Request) -> Response {
    if let Some(expected) = token {
        let presented = req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        // Constant-time, and the length is compared inside `ct_eq` too.
        let ok: bool = presented.as_bytes().ct_eq(expected.as_bytes()).into();
        if !ok {
            return crate::error::ApiError::unauthenticated("metrics token required")
                .into_response();
        }
    }
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        m.render(),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use axum::routing::get;
    use axum::Router;
    use tower::util::ServiceExt;

    #[test]
    fn render_has_counter_histogram_and_gauge() {
        let m = Metrics::new();
        m.observe("GET", "/a/:id", 200, 0.03);
        m.observe("GET", "/a/:id", 200, 3.0);
        let t = m.render();
        assert!(t.contains("http_requests_total{method=\"GET\",route=\"/a/:id\",status=\"200\"} 2"));
        assert!(t.contains("le=\"0.05\"} 1"));
        assert!(t.contains("le=\"5\"} 2"));
        assert!(t.contains("le=\"+Inf\"} 2"));
        assert!(
            t.contains("http_request_duration_seconds_count{method=\"GET\",route=\"/a/:id\"} 2")
        );
        assert!(t.contains("http_requests_in_flight 0"));
    }

    fn app(token: Option<&str>) -> (Router, Arc<Metrics>) {
        let m = Arc::new(Metrics::new());
        let (mm, hm, tok) = (m.clone(), m.clone(), token.map(str::to_string));
        let app = Router::new()
            .route("/w/:id", get(|| async { "w" }))
            .route(
                "/metrics",
                get(move |req: Request| handler(hm.clone(), tok.clone(), req)),
            )
            .layer(axum::middleware::from_fn(
                move |req: Request, next: Next| middleware(mm.clone(), req, next),
            ));
        (app, m)
    }

    #[tokio::test]
    async fn labels_use_the_route_template_not_the_raw_path() {
        let (app, m) = app(None);
        for id in ["1", "2", "3"] {
            let r = HttpRequest::get(format!("/w/{id}"))
                .body(Body::empty())
                .unwrap();
            app.clone().oneshot(r).await.unwrap();
        }
        let r = HttpRequest::get("/nope-1").body(Body::empty()).unwrap();
        app.clone().oneshot(r).await.unwrap();
        let t = m.render();
        assert!(t.contains("route=\"/w/:id\",status=\"200\"} 3"), "{t}");
        assert!(t.contains("route=\"unmatched\",status=\"404\"} 1"), "{t}");
        assert!(!t.contains("/w/1"));
    }

    #[tokio::test]
    async fn token_is_enforced_when_configured() {
        let (app, _) = app(Some("s3cret"));
        let no = HttpRequest::get("/metrics").body(Body::empty()).unwrap();
        assert_eq!(
            app.clone().oneshot(no).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let bad = HttpRequest::get("/metrics")
            .header("authorization", "Bearer nope")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(bad).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let ok = HttpRequest::get("/metrics")
            .header("authorization", "Bearer s3cret")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            app.clone().oneshot(ok).await.unwrap().status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn open_when_no_token_configured() {
        let (app, _) = app(None);
        let r = HttpRequest::get("/metrics").body(Body::empty()).unwrap();
        let resp = app.oneshot(r).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers()["content-type"]
            .to_str()
            .unwrap()
            .starts_with("text/plain"));
    }
}
