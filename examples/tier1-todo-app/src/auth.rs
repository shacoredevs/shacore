//! Who is calling? (authentication)
//!
//! Every route in shacore is PRIVATE by default. For a private route to
//! work, the app must say how to recognise a caller. That is the job of the
//! one function marked `#[shacore::auth]`.
//!
//! This todo app uses the simplest scheme there is: callers send a secret
//! "API key" in the `X-API-Key` header, and we compare it with the key we
//! were started with.

use shacore::api::error::ApiError;
use shacore::api::extract::Header;
use shacore::api::security::constant_time_eq;
use std::sync::OnceLock;

// Declares a header called `X-API-Key` that handlers/auth functions can ask for.
shacore::api::header_name!(ApiKey, "X-API-Key");

/// The key we expect. A `static` because the auth function below is a plain
/// function that cannot receive our own state; `OnceLock` means "set once at
/// start-up, read-only afterwards".
static EXPECTED_KEY: OnceLock<String> = OnceLock::new();

/// The caller's identity. This simple app has only one kind of caller, so it
/// carries no data. (A real app would put the user id and roles here, see the
/// Tier 2 and Tier 3 examples.)
#[derive(Clone, Debug)]
pub struct Owner;

/// Read the key from the environment. Called once from `main`.
pub fn init_from_env() -> shacore::Result<()> {
    let key = std::env::var("TODO_API_KEY")
        .map_err(|_| shacore::anyhow::anyhow!("set TODO_API_KEY (see .env.example)"))?;
    if key.len() < 16 || key.starts_with("REPLACE_ME") {
        shacore::anyhow::bail!(
            "TODO_API_KEY is a placeholder or too short: use a long random value"
        );
    }
    let _ = EXPECTED_KEY.set(key);
    Ok(())
}

/// shacore calls this on every request. If it returns `Ok`, the caller is
/// authenticated. If it returns `Err`, the caller is anonymous, and every
/// private route answers `401 Unauthorized` for them.
#[shacore::auth]
async fn authenticate(key: Option<Header<ApiKey>>) -> Result<Owner, ApiError> {
    let (Some(sent), Some(expected)) = (key, EXPECTED_KEY.get()) else {
        return Err(ApiError::unauthenticated("missing API key"));
    };
    // `constant_time_eq` takes the same time whether the first or the last
    // character is wrong, so an attacker cannot guess the key bit by bit.
    if constant_time_eq(sent.value().as_bytes(), expected.as_bytes()) {
        Ok(Owner)
    } else {
        // Deliberately vague: never tell a caller why they were refused.
        Err(ApiError::unauthenticated("invalid API key"))
    }
}
