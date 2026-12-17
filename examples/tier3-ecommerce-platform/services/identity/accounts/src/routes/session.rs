//! Sign-up, sign-in, sign-out and "who am I?".

use crate::models::{check_password, clean_email, Login, Register, TokenResponse, User, UserView};
use shacore::api::auth::AuthData;
use shacore::api::axum::extract::Extension;
use shacore::api::axum::http::{header::SET_COOKIE, StatusCode};
use shacore::api::axum::Json;
use shacore::api::error::ApiError;
use shacore::api::password;
use shop_common::auth::{
    clear_session_cookie, issue_token, session_cookie, token_lifetime_secs, CurrentUser,
    ROLE_CUSTOMER,
};
use shop_common::store::JsonStore;

#[shacore::service(name = "session")]
pub mod api {
    use super::*;

    /// Create a customer account. The role is ALWAYS `customer`: callers
    /// cannot pick their own role (an admin can change it later).
    #[shacore::api(method = POST, path = "/auth/register", public, status = 201)]
    pub async fn register(
        Extension(users): Extension<JsonStore<User>>,
        Json(body): Json<Register>,
    ) -> Result<(StatusCode, Json<UserView>), ApiError> {
        let email = clean_email(&body.email).map_err(ApiError::invalid_argument)?;
        check_password(&body.password).map_err(ApiError::invalid_argument)?;
        let name = body.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(ApiError::invalid_argument("name must be 1-100 characters"));
        }
        // Hashing is deliberately slow: do it on a blocking thread so other
        // requests are not held up.
        let pw = body.password;
        let hash = shacore::tokio::task::spawn_blocking(move || password::hash(&pw))
            .await
            .map_err(|e| ApiError::internal(format!("hash task failed: {e}")))??;
        let view = users.transact(|all| {
            if all.iter().any(|u| u.email == email) {
                return Err(ApiError::already_exists("that email is already registered"));
            }
            let u = User {
                id: JsonStore::next_id(all),
                email,
                name,
                role: ROLE_CUSTOMER.into(),
                password_hash: hash,
                initial_password: None,
            };
            let view = UserView::from(&u);
            all.push(u);
            Ok(view)
        })?;
        Ok((StatusCode::CREATED, Json(view)))
    }

    /// Check email + password. Answers with a token (for scripts and apps)
    /// AND sets the `shop_session` cookie (for browsers).
    ///
    /// Safety details worth copying into your own login route:
    /// * the same `401` for "no such account" and "wrong password";
    /// * `burn_time` makes the unknown-account path take as long as a real
    ///   check, so response time does not reveal which emails exist;
    /// * the per-minute rate limit slows down password guessing.
    #[shacore::api(method = POST, path = "/auth/login", public)]
    pub async fn login(
        Extension(users): Extension<JsonStore<User>>,
        Json(body): Json<Login>,
    ) -> Result<
        (
            [(shacore::api::axum::http::HeaderName, String); 1],
            Json<TokenResponse>,
        ),
        ApiError,
    > {
        let email = body.email.trim().to_lowercase();
        let found = users.find(|u| u.email == email).into_iter().next();
        let pw = body.password;
        let stored = found.clone();
        let ok = shacore::tokio::task::spawn_blocking(move || match stored {
            Some(u) => password::verify(&pw, &u.password_hash),
            None => {
                password::burn_time(&pw);
                false
            }
        })
        .await
        .map_err(|e| ApiError::internal(format!("login task failed: {e}")))?;
        match (ok, found) {
            (true, Some(u)) => {
                let token = issue_token(u.id, &u.role)?;
                let cookie = session_cookie(&token);
                Ok((
                    [(SET_COOKIE, cookie)],
                    Json(TokenResponse {
                        access_token: token,
                        token_type: "Bearer".into(),
                        expires_in: token_lifetime_secs(),
                        user: UserView::from(&u),
                    }),
                ))
            }
            _ => Err(ApiError::unauthenticated("invalid email or password")),
        }
    }

    /// End the browser session by expiring the cookie. Public because it is
    /// harmless: it only clears a cookie. (Tokens already issued stay valid
    /// until they expire: they are not stored anywhere to revoke.)
    #[shacore::api(method = POST, path = "/auth/logout", public)]
    pub async fn logout() -> (
        [(shacore::api::axum::http::HeaderName, String); 1],
        StatusCode,
    ) {
        (
            [(SET_COOKIE, clear_session_cookie())],
            StatusCode::NO_CONTENT,
        )
    }

    /// The signed-in user's own profile. `AuthData<CurrentUser>` hands the
    /// handler the identity that `#[shacore::auth]` found.
    #[shacore::api(method = GET, path = "/auth/me")]
    pub async fn me(
        AuthData(user): AuthData<CurrentUser>,
        Extension(users): Extension<JsonStore<User>>,
    ) -> Result<Json<UserView>, ApiError> {
        users
            .get(user.id)
            .map(|u| Json(UserView::from(&u)))
            .ok_or_else(|| ApiError::not_found("account no longer exists"))
    }
}
