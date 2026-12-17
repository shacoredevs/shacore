//! Routes are private unless declared `public`, and `roles = [...]`
//! restricts a private route to some callers. Uses the REAL macros.

use shacore::api::auth::{AuthData, Identity};
use shacore::api::axum::body::Body;
use shacore::api::axum::http::{Request, StatusCode};
use shacore::api::error::ApiError;
use shacore::api::extract::Header;
use shacore::prelude::Context;
use tower::util::ServiceExt;

shacore::api::header_name!(Token, "X-Token");

#[derive(Clone)]
struct User {
    name: String,
    role: String,
}

impl Identity for User {
    fn roles(&self) -> Vec<String> {
        vec![self.role.clone()]
    }
}

/// "alice-token" is a customer, "root-token" an admin; anything else fails.
#[shacore::auth]
async fn authenticate(token: Option<Header<Token>>) -> Result<User, ApiError> {
    match token.as_ref().map(|t| t.value()) {
        Some("alice-token") => Ok(User {
            name: "alice".into(),
            role: "customer".into(),
        }),
        Some("root-token") => Ok(User {
            name: "root".into(),
            role: "admin".into(),
        }),
        _ => Err(ApiError::unauthenticated("bad token")),
    }
}

#[shacore::api(method = GET, path = "/public", public)]
async fn open() -> &'static str {
    "open"
}

/// Forgot to say `public`, and the handler never mentions auth at all:
/// it must still be closed.
#[shacore::api(method = GET, path = "/forgot-to-protect")]
async fn private_without_extractor() -> &'static str {
    "secret"
}

#[shacore::api(method = GET, path = "/me")]
async fn me(AuthData(u): AuthData<User>) -> String {
    u.name
}

#[shacore::api(method = GET, path = "/admin", roles = ["admin"])]
async fn admin_only() -> &'static str {
    "admin area"
}

/// Public, but personalises the answer when the caller is signed in.
#[shacore::api(method = GET, path = "/maybe", public)]
async fn maybe(who: Option<AuthData<User>>) -> String {
    who.map(|AuthData(u)| u.name)
        .unwrap_or_else(|| "anonymous".into())
}

async fn call(path: &str, token: Option<&str>) -> (StatusCode, String) {
    let app = shacore::api::router::build(Context::new("private-by-default-test"));
    let mut req = Request::builder().uri(path);
    if let Some(t) = token {
        req = req.header("X-Token", t);
    }
    let resp = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = resp.status();
    let body = shacore::api::axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

#[tokio::test]
async fn public_routes_need_no_credentials() {
    assert_eq!(call("/public", None).await, (StatusCode::OK, "open".into()));
    assert_eq!(call("/maybe", None).await.1, "anonymous");
    assert_eq!(call("/maybe", Some("alice-token")).await.1, "alice");
}

#[tokio::test]
async fn a_route_without_the_public_flag_is_closed_even_if_its_handler_ignores_auth() {
    let (status, body) = call("/forgot-to-protect", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("unauthenticated"), "{body}");
    assert!(!body.contains("secret"));
    assert_eq!(
        call("/forgot-to-protect", Some("wrong")).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call("/forgot-to-protect", Some("alice-token")).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn auth_data_reaches_the_handler() {
    assert_eq!(
        call("/me", Some("alice-token")).await,
        (StatusCode::OK, "alice".into())
    );
    assert_eq!(call("/me", None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn roles_separate_401_from_403() {
    assert_eq!(call("/admin", None).await.0, StatusCode::UNAUTHORIZED);
    let (status, body) = call("/admin", Some("alice-token")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body.contains("permission_denied"), "{body}");
    assert!(!body.contains("admin area"));
    assert_eq!(
        call("/admin", Some("root-token")).await,
        (StatusCode::OK, "admin area".into())
    );
}

#[test]
fn the_api_spec_documents_auth_and_roles() {
    let spec = shacore::api::openapi::build_spec_for("t", "1");
    let p = &spec["paths"];
    assert!(p["/public"]["get"].get("security").is_none());
    assert!(p["/forgot-to-protect"]["get"]["security"].is_array());
    assert!(p["/forgot-to-protect"]["get"]["responses"]["401"].is_object());
    assert_eq!(
        p["/admin"]["get"]["x-shacore-roles"],
        serde_json::json!(["admin"])
    );
    assert!(p["/admin"]["get"]["responses"]["403"].is_object());
    assert!(p["/maybe"]["get"]["security"].is_array()); // optional auth
}
