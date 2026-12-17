//! One structured log line per request.
//!
//! Emitted on the `shacore::access` target with `method`, `route`,
//! `status`, `latency_ms` and `request_id` fields. Deliberately *not*
//! logged: the query string and headers (tokens and PII live there), the
//! request body, and the client IP.
//!
//! `route` is the matched route *pattern* (`/widgets/:id`), not the raw
//! path, so identifiers in URLs don't leak into logs and the field stays
//! low-cardinality for aggregation. 5xx responses log at `error`, health
//! and metrics probes at `debug` (orchestrators hit them every few seconds
//! and they would drown real traffic), everything else at `info`.
//! Filter with `RUST_LOG`, e.g. `RUST_LOG=info,shacore::access=warn`.
//!
//! The access log sees the final status, including `429`s from the rate
//! limiter, `504`s from the timeout and `500`s from contained panics.

use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::middleware::Next;
use axum::response::Response;

const QUIET_ROUTES: [&str; 3] = ["/healthz", "/readyz", "/metrics"];

pub(crate) async fn middleware(req: Request, next: Next) -> Response {
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_string(), |p| p.as_str().to_string());
    let method = req.method().clone();
    let request_id = req
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-")
        .to_string();
    let start = Instant::now();

    let resp = next.run(req).await;

    let status = resp.status().as_u16();
    let latency_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    macro_rules! emit {
        ($lvl:ident) => {
            tracing::$lvl!(
                target: "shacore::access",
                method = %method,
                route = %route,
                status,
                latency_ms,
                request_id = %request_id,
                "request"
            )
        };
    }
    if QUIET_ROUTES.contains(&route.as_str()) {
        emit!(debug);
    } else if status >= 500 {
        emit!(error);
    } else {
        emit!(info);
    }
    resp
}

#[cfg(test)]
mod tests {
    use crate::security::{apply, SecurityConfig};
    use axum::body::Body;
    use axum::http::Request;
    use axum::routing::get;
    use axum::Router;
    use std::io::Write;
    use std::sync::{Arc, Mutex};
    use tower::util::ServiceExt;

    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);
    impl Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Buf {
        type Writer = Buf;
        fn make_writer(&'a self) -> Buf {
            self.clone()
        }
    }

    fn app(cfg: &SecurityConfig) -> Router {
        let r = Router::new()
            .route("/items/:id", get(|| async { "ok" }))
            .route("/healthz", get(|| async { "ok" }))
            .route(
                "/boom",
                get(|| async {
                    if true {
                        panic!("secret-in-panic");
                    }
                    "unreachable"
                }),
            );
        apply(r, cfg).unwrap()
    }

    async fn run(cfg: SecurityConfig, uris: &[&str]) -> String {
        let buf = Buf::default();
        let sub = tracing_subscriber::fmt()
            .with_writer(buf.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .finish();
        let _g = tracing::subscriber::set_default(sub);
        let app = app(&cfg);
        for uri in uris {
            let _ = app
                .clone()
                .oneshot(Request::get(*uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
        }
        let out = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        out
    }

    #[tokio::test]
    async fn logs_route_pattern_status_latency_and_request_id_but_no_query_or_raw_path() {
        let out = run(
            SecurityConfig::default(),
            &["/items/12345?token=SECRET_TOKEN_VALUE"],
        )
        .await;
        assert!(out.contains("shacore::access"), "{out}");
        assert!(out.contains("route=/items/:id"), "{out}");
        assert!(out.contains("status=200"), "{out}");
        assert!(out.contains("method=GET"), "{out}");
        assert!(out.contains("latency_ms="), "{out}");
        assert!(out.contains("request_id="), "{out}");
        assert!(!out.contains("12345"), "raw path id leaked: {out}");
        assert!(!out.contains("SECRET_TOKEN_VALUE"), "query leaked: {out}");
    }

    #[tokio::test]
    async fn contained_panic_is_logged_as_a_500_without_the_panic_text_in_the_access_line() {
        let out = run(SecurityConfig::default(), &["/boom"]).await;
        let line = out
            .lines()
            .find(|l| l.contains("shacore::access"))
            .expect("access line");
        assert!(
            line.contains("status=500") && line.contains("ERROR"),
            "{line}"
        );
        assert!(!line.contains("secret-in-panic"));
    }

    #[tokio::test]
    async fn probes_log_at_debug_only_and_can_be_disabled() {
        let out = run(SecurityConfig::default(), &["/healthz"]).await;
        let line = out.lines().find(|l| l.contains("shacore::access")).unwrap();
        assert!(line.contains("DEBUG"), "{line}");
        let off = run(SecurityConfig::default().access_log(false), &["/items/1"]).await;
        assert!(!off.contains("shacore::access"), "{off}");
    }

    #[test]
    fn env_flag_controls_it() {
        let cfg = SecurityConfig::from_lookup(|k| (k == "SHACORE_ACCESS_LOG").then(|| "0".into()))
            .unwrap();
        assert!(!cfg.access_log);
        assert!(SecurityConfig::default().access_log);
    }
}
