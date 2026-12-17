//! End-to-end check of the production hardening stack using the REAL
//! macros and the REAL router: `router::build` + `security::apply` with
//! everything switched on, exercised with real requests via `oneshot`.
//!
//! The unit tests in `security.rs`/`ratelimit.rs`/`metrics.rs` prove each
//! layer alone on a toy router; this proves they still hold when stacked
//! on the actual auto-registered router, and that the layers interact
//! correctly (e.g. a contained panic is still *counted*, a 429 still
//! carries security headers).

use shacore::api::axum::body::{to_bytes, Body};
use shacore::api::axum::extract::ConnectInfo;
use shacore::api::axum::http::{Request, StatusCode};
use shacore::api::axum::Router;
use shacore::api::error::ApiError;
use shacore::api::ratelimit::RateLimitConfig;
use shacore::api::security::{apply, SecurityConfig};
use shacore::prelude::Context;
use std::net::SocketAddr;
use tower::util::ServiceExt;

#[shacore::api(method = GET, path = "/ok", public)]
async fn ok() -> &'static str {
    "ok"
}

#[shacore::api(method = GET, path = "/boom", public)]
async fn boom() -> Result<&'static str, ApiError> {
    if true {
        panic!("db password is hunter2");
    }
    Ok("unreachable")
}

#[shacore::api(method = GET, path = "/fail", public)]
async fn fail() -> Result<&'static str, ApiError> {
    Err(ApiError::internal("connection to 10.0.0.5:5432 refused"))
}

#[shacore::api(method = GET, path = "/item/:id", public)]
async fn item() -> &'static str {
    "item"
}

fn app(cfg: SecurityConfig) -> Router {
    apply(shacore::api::router::build(Context::new("test")), &cfg).unwrap()
}

fn req(uri: &str, peer: &str) -> Request<Body> {
    let mut r = Request::get(uri).body(Body::empty()).unwrap();
    r.extensions_mut().insert(ConnectInfo(
        format!("{peer}:9999").parse::<SocketAddr>().unwrap(),
    ));
    r
}

async fn text(resp: shacore::api::axum::response::Response) -> String {
    String::from_utf8_lossy(&to_bytes(resp.into_body(), usize::MAX).await.unwrap()).into_owned()
}

#[tokio::test]
async fn panics_and_internal_errors_leak_nothing_and_are_counted() {
    let app = app(SecurityConfig::default().metrics(None));

    let r = app.clone().oneshot(req("/boom", "1.1.1.1")).await.unwrap();
    assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = text(r).await;
    assert!(!body.contains("hunter2"), "panic text leaked: {body}");

    let r = app.clone().oneshot(req("/fail", "1.1.1.1")).await.unwrap();
    assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = text(r).await;
    assert!(
        !body.contains("10.0.0.5"),
        "internal error text leaked: {body}"
    );

    let metrics = text(app.oneshot(req("/metrics", "1.1.1.1")).await.unwrap()).await;
    assert!(
        metrics.contains(r#"route="/boom",status="500"} 1"#),
        "{metrics}"
    );
    assert!(
        metrics.contains(r#"route="/fail",status="500"} 1"#),
        "{metrics}"
    );
}

#[tokio::test]
async fn metrics_labels_use_templates_and_unknown_paths_collapse() {
    let app = app(SecurityConfig::default().metrics(None));
    for id in 0..5 {
        app.clone()
            .oneshot(req(&format!("/item/{id}"), "1.1.1.1"))
            .await
            .unwrap();
        app.clone()
            .oneshot(req(&format!("/random-{id}"), "1.1.1.1"))
            .await
            .unwrap();
    }
    let metrics = text(app.oneshot(req("/metrics", "1.1.1.1")).await.unwrap()).await;
    assert!(
        metrics.contains(r#"route="/item/:id",status="200"} 5"#),
        "{metrics}"
    );
    assert!(
        metrics.contains(r#"route="unmatched",status="404"} 5"#),
        "{metrics}"
    );
    assert!(
        !metrics.contains("random-"),
        "raw paths must never become label values"
    );
}

#[tokio::test]
async fn rate_limited_responses_still_carry_security_headers_and_probes_are_exempt() {
    let app = app(SecurityConfig::default().rate_limit(RateLimitConfig::per_minute(60).burst(2)));
    for _ in 0..2 {
        assert_eq!(
            app.clone()
                .oneshot(req("/ok", "2.2.2.2"))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
    let r = app.clone().oneshot(req("/ok", "2.2.2.2")).await.unwrap();
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(r.headers().get("retry-after").is_some());
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    assert!(r.headers().get("x-request-id").is_some());
    // another client is unaffected
    assert_eq!(
        app.clone()
            .oneshot(req("/ok", "3.3.3.3"))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    // probes are never throttled
    for _ in 0..10 {
        assert_eq!(
            app.clone()
                .oneshot(req("/healthz", "2.2.2.2"))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
    }
}

#[tokio::test]
async fn spoofed_forwarded_for_cannot_evade_the_limit_by_default() {
    let app = app(SecurityConfig::default().rate_limit(RateLimitConfig::per_minute(60).burst(1)));
    let spoof = |ip: &str| {
        let mut r = req("/ok", "4.4.4.4");
        r.headers_mut()
            .insert("x-forwarded-for", ip.parse().unwrap());
        r
    };
    assert_eq!(
        app.clone()
            .oneshot(spoof("9.9.9.1"))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    // same peer, different spoofed header → still the same bucket
    assert_eq!(
        app.clone()
            .oneshot(spoof("9.9.9.2"))
            .await
            .unwrap()
            .status(),
        StatusCode::TOO_MANY_REQUESTS
    );
}

#[tokio::test]
async fn metrics_endpoint_is_absent_unless_enabled_and_gated_by_token() {
    let off = app(SecurityConfig::default());
    assert_eq!(
        off.oneshot(req("/metrics", "1.1.1.1"))
            .await
            .unwrap()
            .status(),
        StatusCode::NOT_FOUND
    );

    let on = app(SecurityConfig::default().metrics(Some("tok")));
    assert_eq!(
        on.clone()
            .oneshot(req("/metrics", "1.1.1.1"))
            .await
            .unwrap()
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let mut ok = req("/metrics", "1.1.1.1");
    ok.headers_mut()
        .insert("authorization", "Bearer tok".parse().unwrap());
    assert_eq!(on.oneshot(ok).await.unwrap().status(), StatusCode::OK);
}
