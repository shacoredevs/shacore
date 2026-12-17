//! Auth handler registration and the [`AuthData`](crate::auth::AuthData)
//! extractor.
//!
//! # Design: simplified relative to Encore's model, deliberately
//!
//! Encore conditionally invokes the auth handler only when specific
//! request fields (declared by the handler's params type) are present,
//! and separately tracks an `auth: true` flag per endpoint. This module
//! does neither: the registered auth handler runs on *every* request,
//! and whether a given endpoint requires authentication is expressed by
//! its own handler signature instead — take
//! [`AuthData<T>`](crate::auth::AuthData) as
//! a parameter for "required" (missing auth data rejects with
//! [`ApiError::unauthenticated`](crate::error::ApiError::unauthenticated)),
//! or `Option<AuthData<T>>` (via axum's
//! own blanket `FromRequestParts` impl for `Option`) for "optional".
//! This is more idiomatic Rust than replicating Encore's exact
//! mechanism — the requirement is visible in the type signature, not a
//! separate out-of-band flag — but it is a real behavior difference,
//! not just a naming one.

use crate::error::ApiError;
use axum::async_trait;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;

/// Registered by `#[shacore::auth]`; applying `apply` onto a [`Router`]
/// wraps it with the generated auth middleware.
///
/// At most one should ever be registered — [`crate::router::build`]
/// panics at startup if it finds more than one, the same
/// fail-loud-at-startup pattern already used for duplicate routes.
///
/// [`Router`]: axum::Router
pub struct AuthHandlerMeta {
    /// Wraps a router with the generated auth middleware layer.
    pub apply: fn(axum::Router) -> axum::Router,
}

inventory::collect!(AuthHandlerMeta);

/// Extracts previously-resolved auth data of type `T`, inserted into
/// request extensions by the registered `#[shacore::auth]` handler.
///
/// # Examples
///
/// ```
/// use shacore_api::auth::AuthData;
///
/// #[derive(Clone)]
/// struct User { id: u64 }
///
/// // Required — missing auth data rejects with ApiError::unauthenticated.
/// async fn protected(AuthData(user): AuthData<User>) -> String {
///     format!("hello, user {}", user.id)
/// }
///
/// // Optional — via axum's own blanket `Option<T: FromRequestParts>` impl.
/// async fn maybe_protected(auth: Option<AuthData<User>>) -> String {
///     match auth {
///         Some(AuthData(user)) => format!("hello, user {}", user.id),
///         None => "hello, anonymous".to_string(),
///     }
/// }
/// ```
pub struct AuthData<T>(pub T);

#[async_trait]
impl<T, S> FromRequestParts<S> for AuthData<T>
where
    T: Clone + Send + Sync + 'static,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<T>()
            .cloned()
            .map(AuthData)
            .ok_or_else(|| ApiError::unauthenticated("this endpoint requires authentication"))
    }
}

/// Optional trait for the value your `#[shacore::auth]` function returns.
///
/// Implement it to say which **roles** the caller has; routes declared with
/// `roles = ["admin"]` then only let callers through whose roles overlap.
/// If your auth type does not implement it, the caller simply has no
/// roles (so any route that lists roles is closed to them).
pub trait Identity {
    /// The caller's roles, e.g. `["customer"]` or `["admin", "support"]`.
    fn roles(&self) -> Vec<String>;
}

/// What the generated auth middleware leaves in the request once the
/// caller is authenticated. Private routes check for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Principal {
    roles: Vec<String>,
}

impl Principal {
    /// An authenticated caller with the given roles.
    pub fn new(roles: Vec<String>) -> Self {
        Self { roles }
    }
    /// The caller's roles.
    pub fn roles(&self) -> &[String] {
        &self.roles
    }
}

/// Autoref-specialisation probe used by generated code: picks
/// [`Identity::roles`] when the auth type implements it, and "no roles"
/// otherwise. Not part of the stable API.
#[doc(hidden)]
pub struct Probe<'a, T>(pub &'a T);

/// First choice of the probe: the type implements [`Identity`].
#[doc(hidden)]
pub trait ViaIdentity {
    fn roles_of(&self) -> Vec<String>;
}
impl<T: Identity> ViaIdentity for Probe<'_, T> {
    fn roles_of(&self) -> Vec<String> {
        self.0.roles()
    }
}

/// Fallback of the probe: no roles.
#[doc(hidden)]
pub trait ViaNone {
    fn roles_of(&self) -> Vec<String> {
        Vec::new()
    }
}
impl<T> ViaNone for &Probe<'_, T> {}

/// The check generated for every **private** route (any route not marked
/// `public`). `required_roles` empty means "any authenticated caller".
///
/// * no authenticated caller -> `401` (`unauthenticated`)
/// * authenticated but none of the required roles -> `403`
///   (`permission_denied`)
#[doc(hidden)]
pub async fn guard(
    required_roles: &'static [&'static str],
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(principal) = req.extensions().get::<Principal>() else {
        return ApiError::unauthenticated("authentication required").into_response();
    };
    if !required_roles.is_empty()
        && !principal
            .roles()
            .iter()
            .any(|r| required_roles.contains(&r.as_str()))
    {
        return ApiError::permission_denied("you do not have permission to do this")
            .into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrCode;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use axum::middleware::{from_fn, Next};
    use axum::response::Response;
    use axum::routing::get;
    use axum::Router;
    use tower::util::ServiceExt;

    #[derive(Clone)]
    struct TestUser {
        name: String,
    }

    /// A hand-written stand-in for what `#[shacore::auth]` generates —
    /// exercises the exact same runtime mechanism (`AuthData`'s
    /// extractor, extension insertion, middleware layering) without
    /// depending on the proc-macro compiling correctly, so a failure
    /// here specifically isolates a bug in this module's runtime logic
    /// from a bug in the macro's generated code.
    async fn fake_auth_middleware(req: Request<Body>, next: Next) -> Response {
        let (mut parts, body) = req.into_parts();
        let authorized = parts.headers.get("Authorization").is_some();
        if authorized {
            parts.extensions.insert(TestUser {
                name: "alice".to_string(),
            });
        }
        let req = Request::from_parts(parts, body);
        next.run(req).await
    }

    async fn requires_auth(AuthData(user): AuthData<TestUser>) -> String {
        format!("hello, {}", user.name)
    }

    async fn auth_optional(auth: Option<AuthData<TestUser>>) -> String {
        match auth {
            Some(AuthData(user)) => format!("hello, {}", user.name),
            None => "hello, anonymous".to_string(),
        }
    }

    fn test_router() -> Router {
        Router::new()
            .route("/protected", get(requires_auth))
            .route("/optional", get(auth_optional))
            .layer(from_fn(fake_auth_middleware))
    }

    #[tokio::test]
    async fn protected_route_succeeds_with_auth_header() {
        let response = test_router()
            .oneshot(
                Request::builder()
                    .uri("/protected")
                    .header("Authorization", "Bearer test")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&body[..], b"hello, alice");
    }

    #[tokio::test]
    async fn protected_route_rejects_without_auth_header() {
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
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["code"], ErrCode::Unauthenticated.as_str());
    }

    #[tokio::test]
    async fn optional_route_works_both_with_and_without_auth() {
        let with_auth = test_router()
            .oneshot(
                Request::builder()
                    .uri("/optional")
                    .header("Authorization", "Bearer test")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(with_auth.status(), StatusCode::OK);

        let without_auth = test_router()
            .oneshot(
                Request::builder()
                    .uri("/optional")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(without_auth.status(), StatusCode::OK);
        let body = axum::body::to_bytes(without_auth.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&body[..], b"hello, anonymous");
    }

    #[tokio::test]
    async fn guard_enforces_authentication_and_roles() {
        use axum::middleware::from_fn;

        async fn who(req: Request<Body>, next: Next) -> Response {
            // Test stand-in for the generated auth middleware.
            let (mut parts, body) = req.into_parts();
            if let Some(role) = parts.headers.get("x-role").and_then(|v| v.to_str().ok()) {
                parts
                    .extensions
                    .insert(Principal::new(vec![role.to_string()]));
            }
            next.run(Request::from_parts(parts, body)).await
        }
        async fn any_user(req: Request<Body>, next: Next) -> Response {
            guard(&[], req, next).await
        }
        async fn admin_only(req: Request<Body>, next: Next) -> Response {
            guard(&["admin", "root"], req, next).await
        }
        let app = Router::new()
            .route("/any", get(|| async { "ok" }).layer(from_fn(any_user)))
            .route("/admin", get(|| async { "ok" }).layer(from_fn(admin_only)))
            .layer(from_fn(who));
        let status = |path: &'static str, role: Option<&'static str>| {
            let app = app.clone();
            async move {
                let mut b = Request::builder().uri(path);
                if let Some(r) = role {
                    b = b.header("x-role", r);
                }
                app.oneshot(b.body(Body::empty()).unwrap())
                    .await
                    .unwrap()
                    .status()
            }
        };
        assert_eq!(status("/any", None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(status("/any", Some("customer")).await, StatusCode::OK);
        assert_eq!(status("/admin", None).await, StatusCode::UNAUTHORIZED);
        assert_eq!(
            status("/admin", Some("customer")).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(status("/admin", Some("root")).await, StatusCode::OK);
    }

    #[test]
    // The extra `&` is the autoref-specialisation trick the generated code relies on.
    #[allow(clippy::needless_borrow)]
    fn probe_uses_identity_when_implemented_and_no_roles_otherwise() {
        struct WithRoles;
        impl Identity for WithRoles {
            fn roles(&self) -> Vec<String> {
                vec!["admin".into()]
            }
        }
        struct Plain;
        let a = WithRoles;
        let b = Plain;
        assert_eq!((&Probe(&a)).roles_of(), vec!["admin".to_string()]);
        assert!((&Probe(&b)).roles_of().is_empty());
    }
}
