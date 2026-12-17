//! Sign-up and sign-in. Both are `public`: nobody has a token yet.

use crate::models::{
    check_password, clean_email, Guest, GuestView, Login, Register, TokenResponse,
};
use hotel_common::auth::{issue_token, token_lifetime_secs, ROLE_GUEST};
use hotel_common::store::JsonStore;
use shacore::api::axum::extract::Extension;
use shacore::api::axum::http::StatusCode;
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shacore::api::password;

#[shacore::service(name = "accounts")]
pub mod api {
    use super::*;

    /// Create a guest account. The role is ALWAYS `guest`: callers cannot
    /// pick their own role.
    #[shacore::api(method = POST, path = "/register", public, status = 201)]
    pub async fn register(
        Extension(guests): Extension<JsonStore<Guest>>,
        Json(body): Json<Register>,
    ) -> Result<(StatusCode, Json<GuestView>), ApiError> {
        let email = clean_email(&body.email).map_err(ApiError::invalid_argument)?;
        check_password(&body.password).map_err(ApiError::invalid_argument)?;
        let name = body.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(ApiError::invalid_argument("name must be 1-100 characters"));
        }
        // Hashing is deliberately slow, so run it on a blocking thread rather
        // than stalling the async runtime that serves other requests.
        let pw = body.password;
        let hash = shacore::tokio::task::spawn_blocking(move || password::hash(&pw))
            .await
            .map_err(|e| ApiError::internal(format!("hash task failed: {e}")))??;
        let view = guests.transact(|all| {
            if all.iter().any(|g| g.email == email) {
                return Err(ApiError::already_exists("that email is already registered"));
            }
            let g = Guest {
                id: JsonStore::next_id(all),
                email,
                name,
                role: ROLE_GUEST.into(),
                password_hash: hash,
                initial_password: None,
            };
            let view = GuestView::from(&g);
            all.push(g);
            Ok(view)
        })?;
        Ok((StatusCode::CREATED, Json(view)))
    }

    /// Check email + password and return a token for later calls.
    ///
    /// Safety details worth copying into your own login route:
    /// * the same `401` for "no such account" and "wrong password";
    /// * `burn_time` makes the unknown-account path take as long as a real
    ///   check, so response time does not reveal which emails exist;
    /// * the per-minute rate limit in `config/*.toml` slows password guessing.
    #[shacore::api(method = POST, path = "/login", public)]
    pub async fn login(
        Extension(guests): Extension<JsonStore<Guest>>,
        Json(body): Json<Login>,
    ) -> Result<Json<TokenResponse>, ApiError> {
        let email = body.email.trim().to_lowercase();
        let found = guests.find(|g| g.email == email).into_iter().next();
        let pw = body.password;
        let stored = found.clone();
        let ok = shacore::tokio::task::spawn_blocking(move || match stored {
            Some(g) => password::verify(&pw, &g.password_hash),
            None => {
                password::burn_time(&pw);
                false
            }
        })
        .await
        .map_err(|e| ApiError::internal(format!("login task failed: {e}")))?;
        match (ok, found) {
            (true, Some(g)) => Ok(Json(TokenResponse {
                access_token: issue_token(g.id, &g.role)?,
                token_type: "Bearer".into(),
                expires_in: token_lifetime_secs(),
            })),
            _ => Err(ApiError::unauthenticated("invalid email or password")),
        }
    }
}
