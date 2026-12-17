//! Login tokens and roles.
//!
//! How sign-in works in this app:
//!   1. A guest calls `POST /login` on the `guests` service with email+password.
//!   2. `guests` checks the password and answers with a signed token (a JWT).
//!   3. The guest sends that token on later calls:
//!        `Authorization: Bearer <token>`
//!   4. Every service can check the token's signature with the SAME secret
//!      (`SHACORE_JWT_SECRET`), so no service has to call `guests` per request.
//!
//! The token says who the caller is (`sub` = user id) and their role.

use shacore::api::auth::Identity;
use shacore::api::error::ApiError;
use shacore::api::jwt::{bearer_token, JwtConfig};
use std::sync::OnceLock;
use std::time::Duration;

/// An ordinary hotel guest.
pub const ROLE_GUEST: &str = "guest";
/// A hotel employee: may manage rooms and see every booking.
pub const ROLE_STAFF: &str = "staff";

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
    pub fn is_staff(&self) -> bool {
        self.role == ROLE_STAFF
    }
}

/// Implementing `Identity` tells shacore what roles the caller has, so a route
/// declared `roles = ["staff"]` only lets staff through (everyone else: 403).
impl Identity for CurrentUser {
    fn roles(&self) -> Vec<String> {
        vec![self.role.clone()]
    }
}

/// The token signer/verifier, created once at start-up. A `static` because
/// `#[shacore::auth]` functions cannot receive application state.
static JWT: OnceLock<JwtConfig> = OnceLock::new();

/// How long a login stays valid.
const TOKEN_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// Read `SHACORE_JWT_SECRET` (at least 32 bytes) and prepare the signer.
/// Call once from `main`. Fails if the secret is missing or too short, so a
/// misconfigured service never starts.
pub fn init_jwt_from_env() -> shacore::Result<()> {
    let jwt = JwtConfig::from_env()?.issuer("hotel").ttl(TOKEN_LIFETIME);
    let _ = JWT.set(jwt);
    Ok(())
}

/// Seconds a freshly issued token is valid for.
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

/// Turn the value of an `Authorization` header into the caller, or `401`.
/// Used by each service's `#[shacore::auth]` function.
pub fn user_from_authorization(header: Option<&str>) -> Result<CurrentUser, ApiError> {
    let jwt = JWT
        .get()
        .ok_or_else(|| ApiError::unauthenticated("authentication is not configured"))?;
    let header = header.ok_or_else(|| ApiError::unauthenticated("missing Authorization header"))?;
    let token = bearer_token(header)
        .ok_or_else(|| ApiError::unauthenticated("expected `Authorization: Bearer <token>`"))?;
    // Deliberately vague: never tell a caller WHY a token was refused.
    let verified = jwt
        .verify_as::<RoleClaim>(token)
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    let id = verified
        .sub
        .parse::<u32>()
        .map_err(|_| ApiError::unauthenticated("invalid or expired token"))?;
    Ok(CurrentUser {
        id,
        role: verified.extra.role,
    })
}
