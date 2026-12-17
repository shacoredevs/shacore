//! Regression test for a real bug found while building
//! `examples/mvp-api-service`: an earlier version of
//! `#[shacore::auth]`'s generated middleware short-circuited *every*
//! request on auth failure, not just the ones that actually asked for
//! auth via `AuthData<T>`. That broke every unauthenticated route in a
//! service the moment `#[shacore::auth]` was used anywhere in it.
//!
//! It slipped past `crates/shacore-api/src/auth.rs`'s own unit tests
//! because those tests exercise a hand-written `fake_auth_middleware`
//! stand-in (written that way specifically to isolate "is the runtime
//! logic broken" from "is the macro's generated code broken" — see that
//! module's test comments) — and the stand-in had quietly drifted from
//! what `#[shacore::auth]` actually generated. Testing a hand-rolled
//! equivalent of macro-generated code is only as good as how faithfully
//! it tracks the real thing.
//!
//! This file closes that gap by using the REAL macros, through the real
//! `shacore` facade (a dev-dependency of this crate — see this crate's
//! own `Cargo.toml` for why that's a supported, ordinary pattern despite
//! looking circular at a glance), and driving the actual built router
//! with real HTTP requests via `tower::ServiceExt::oneshot`. If
//! `#[shacore::auth]`'s generated code regresses again, this is the test
//! that should catch it — not a hand-written stand-in.
//!
//! Each `tests/*.rs` file compiles as its own separate binary, so the
//! `inventory`-collected routes and auth handler declared below can't
//! collide with any other test file's or example's registrations, even
//! though `inventory` registration is otherwise process-wide.

use shacore::api::auth::AuthData;
use shacore::api::axum::body::Body;
use shacore::api::axum::http::{Request, StatusCode};
use shacore::api::error::ApiError;
use shacore::prelude::Context;
use tower::util::ServiceExt;

/// A route that does NOT require authentication — no `AuthData<T>`
/// parameter at all.
#[shacore::api(method = GET, path = "/open", public)]
async fn open_route() -> &'static str {
    "open"
}

/// A route that DOES require authentication.
#[shacore::api(method = GET, path = "/protected")]
async fn protected_route(AuthData(user): AuthData<TestUser>) -> String {
    format!("hello, {}", user.name)
}

#[derive(Clone)]
struct TestUser {
    name: String,
}

/// Succeeds only for the exact header value `"let-me-in"` — anything
/// else (including no header at all) fails, exercising both the
/// "extractor itself failed" and "annotated fn returned Err" paths
/// through the generated middleware.
#[shacore::auth]
async fn authenticate(
    token: Option<shacore::api::extract::Header<AuthToken>>,
) -> Result<TestUser, ApiError> {
    // `Header<T>` needs a concrete header name; declared inline here
    // since no other test in this file needs it.
    match token {
        Some(t) if t.value() == "let-me-in" => Ok(TestUser {
            name: "alice".to_string(),
        }),
        _ => Err(ApiError::unauthenticated("bad or missing token")),
    }
}

shacore::api::header_name!(AuthToken, "X-Auth-Token");

fn test_router() -> shacore::api::axum::Router {
    shacore::api::router::build(Context::new("auth-does-not-leak-test"))
}

#[tokio::test]
async fn open_route_works_with_no_auth_header_at_all() {
    let response = test_router()
        .oneshot(Request::builder().uri("/open").body(Body::empty()).unwrap())
        .await
        .unwrap();

    // This is the exact assertion that would have failed under the old,
    // buggy codegen: the auth middleware used to short-circuit this
    // request with a 401 even though `/open` never asked for auth data.
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "a route with no AuthData<T> parameter must not be affected by an \
         unrelated #[shacore::auth] handler failing auth for this request"
    );
}

#[tokio::test]
async fn protected_route_rejects_when_auth_fails() {
    let response = test_router()
        .oneshot(
            Request::builder()
                .uri("/protected")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn protected_route_succeeds_when_auth_passes() {
    let response = test_router()
        .oneshot(
            Request::builder()
                .uri("/protected")
                .header("X-Auth-Token", "let-me-in")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}
