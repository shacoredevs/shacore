//! Login tokens, roles and the session cookie.
//!
//! How sign-in works in this app:
//!   1. A shopper calls `POST /auth/login` (through the gateway).
//!   2. `accounts` checks the password and answers with a signed token (JWT)
//!      in the body AND in an `HttpOnly` cookie called `shop_session`.
//!   3. Later calls prove who they are in EITHER way:
//!        * browsers: the cookie is sent automatically (so CSRF protection
//!          at the gateway matters!)
//!        * scripts/mobile apps: `Authorization: Bearer <token>`
//!   4. Every service verifies the token with the SAME secret
//!      (`SHACORE_JWT_SECRET`); none needs to call `accounts` per request.
//!
//! There is also a fourth kind of caller: another service. It mints a
//! short-lived token with the role `service` (see [`service_token`]) for the
//! routes under `/internal/`, which the gateway never forwards.

use shacore::api::auth::Identity;
use shacore::api::error::ApiError;
use shacore::api::jwt::{bearer_token, JwtConfig};
use std::sync::OnceLock;
use std::time::Duration;

pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_MANAGER: &str = "manager";
pub const ROLE_CUSTOMER: &str = "customer";
/// Used only between services, never given to a person.
pub const ROLE_SERVICE: &str = "service";

/// Name of the session cookie.
pub const SESSION_COOKIE: &str = "shop_session";

/// Extra data stored inside the token next to the user id.
#[shacore::model(no_schema)]
#[derive(Clone, Debug)]
pub struct RoleClaim {
    pub role: String,
}

/// The authenticated caller, as handlers see it.
#[derive(Clone, Debug)]
pub struct CurrentUser {
    pub id: u32,
    pub role: String,
}

impl CurrentUser {
    /// Admins and managers.
    pub fn is_staff(&self) -> bool {
        self.role == ROLE_ADMIN || self.role == ROLE_MANAGER
    }
}

/// Tells shacore the caller's roles, so `roles = ["admin"]` works.
impl Identity for CurrentUser {
    fn roles(&self) -> Vec<String> {
        vec![self.role.clone()]
    }
}

/// Created once at start-up (a `static`, because `#[shacore::auth]`
/// functions cannot receive application state).
static JWT: OnceLock<JwtConfig> = OnceLock::new();

/// How long a login stays valid.
const TOKEN_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Read `SHACORE_JWT_SECRET` (at least 32 bytes). Call once from `main`.
/// A missing or short secret stops the service from starting.
pub fn init_jwt_from_env() -> shacore::Result<()> {
    let jwt = JwtConfig::from_env()?.issuer("shop").ttl(TOKEN_LIFETIME);
    let _ = JWT.set(jwt);
    Ok(())
}

/// Seconds a freshly issued login token is valid for.
pub const fn token_lifetime_secs() -> u64 {
    TOKEN_LIFETIME.as_secs()
}

/// Create a token for `user_id` with `role`.
pub fn issue_token(user_id: u32, role: &str) -> Result<String, ApiError> {
    let jwt = JWT
        .get()
        .ok_or_else(|| ApiError::failed_precondition("token signing is not configured"))?;
    Ok(jwt.issue_with(&user_id.to_string(), &RoleClaim { role: role.into() })?)
}

/// A token one service shows to another (role `service`).
pub fn service_token() -> Result<String, ApiError> {
    issue_token(0, ROLE_SERVICE)
}

/// Check a token and return the caller.
fn verify(token: &str) -> Result<CurrentUser, ApiError> {
    let jwt = JWT
        .get()
        .ok_or_else(|| ApiError::unauthenticated("authentication is not configured"))?;
    // Deliberately vague: never tell a caller WHY a token was refused.
    let v = jwt
        .verify_as::<RoleClaim>(token)
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    let id = v
        .sub
        .parse::<u32>()
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    Ok(CurrentUser {
        id,
        role: v.extra.role,
    })
}

/// Find the value of cookie `name` in a `Cookie:` header.
fn cookie_value<'a>(header: &'a str, name: &str) -> Option<&'a str> {
    header.split(';').find_map(|part| {
        let (k, v) = part.trim().split_once('=')?;
        (k == name && !v.is_empty()).then_some(v)
    })
}

/// Recognise the caller from the two headers. A bearer token wins when both
/// are present. Used by each service's `#[shacore::auth]` function.
pub fn user_from_headers(
    authorization: Option<&str>,
    cookie: Option<&str>,
) -> Result<CurrentUser, ApiError> {
    if let Some(h) = authorization {
        let token = bearer_token(h)
            .ok_or_else(|| ApiError::unauthenticated("expected `Authorization: Bearer <token>`"))?;
        return verify(token);
    }
    if let Some(c) = cookie {
        if let Some(token) = cookie_value(c, SESSION_COOKIE) {
            return verify(token);
        }
    }
    Err(ApiError::unauthenticated("please sign in"))
}

/// The two headers that can carry a login, read from the request.
/// `#[shacore::auth]` functions take exactly ONE extractor, so this small
/// type collects both the `Authorization` header and the `Cookie` header.
/// It never rejects a request: "no credentials" is decided later, in
/// [`Credentials::user`], which answers 401.
pub struct Credentials {
    authorization: Option<String>,
    cookie: Option<String>,
}

impl Credentials {
    /// Turn the headers into the caller (or a 401).
    pub fn user(&self) -> Result<CurrentUser, ApiError> {
        user_from_headers(self.authorization.as_deref(), self.cookie.as_deref())
    }
}

#[shacore::api::axum::async_trait]
impl<S: Send + Sync> shacore::api::axum::extract::FromRequestParts<S> for Credentials {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut shacore::api::axum::http::request::Parts,
        _state: &S,
    ) -> Result<Self, Self::Rejection> {
        let get = |name: &str| {
            parts
                .headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned)
        };
        Ok(Self {
            authorization: get("authorization"),
            cookie: get("cookie"),
        })
    }
}

/// The `Set-Cookie` value that starts a browser session.
///
/// * `HttpOnly`: JavaScript on the page cannot read it (limits XSS damage).
/// * `SameSite=Strict`: browsers do not send it on cross-site requests.
/// * `Secure`: only over HTTPS. Switch off ONLY for local http testing with
///   `SHACORE_CSRF_INSECURE_COOKIE=1` (same switch as the CSRF cookie).
pub fn session_cookie(token: &str) -> String {
    let secure = if std::env::var("SHACORE_CSRF_INSECURE_COOKIE").is_ok_and(|v| v.trim() == "1") {
        ""
    } else {
        "; Secure"
    };
    format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{secure}",
        TOKEN_LIFETIME.as_secs()
    )
}

/// The `Set-Cookie` value that ends a browser session.
pub fn clear_session_cookie() -> String {
    format!("{SESSION_COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_right_cookie() {
        assert_eq!(
            cookie_value("a=1; shop_session=tok; b=2", SESSION_COOKIE),
            Some("tok")
        );
        assert_eq!(cookie_value("a=1; xshop_session=tok", SESSION_COOKIE), None);
        assert_eq!(cookie_value("shop_session=", SESSION_COOKIE), None);
    }

    #[test]
    fn staff_means_admin_or_manager() {
        let u = |r: &str| CurrentUser {
            id: 1,
            role: r.into(),
        };
        assert!(u(ROLE_ADMIN).is_staff() && u(ROLE_MANAGER).is_staff());
        assert!(!u(ROLE_CUSTOMER).is_staff() && !u(ROLE_SERVICE).is_staff());
    }

    #[test]
    fn no_credentials_is_unauthenticated() {
        assert!(user_from_headers(None, None).is_err());
        assert!(user_from_headers(None, Some("other=1")).is_err());
    }
}
