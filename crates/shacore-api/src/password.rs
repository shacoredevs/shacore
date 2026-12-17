//! Password hashing with Argon2id.
//!
//! Never store a password, or a fast hash of one (MD5/SHA-*): store the
//! string [`hash`] returns. It is a self-describing PHC string
//! (`$argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>`) holding the algorithm,
//! parameters and a fresh random salt, so you can raise the cost later and
//! still verify old hashes.
//!
//! Defaults are the OWASP-recommended Argon2id settings (19 MiB memory,
//! 2 iterations, 1 lane). Hashing deliberately takes tens of milliseconds
//! and that much memory: run it inside
//! `tokio::task::spawn_blocking` in an async handler, and rate-limit
//! login routes (see [`crate::ratelimit`]).
//!
//! # Examples
//!
//! ```
//! use shacore_api::password;
//!
//! let stored = password::hash("correct horse battery staple").unwrap();
//! assert!(password::verify("correct horse battery staple", &stored));
//! assert!(!password::verify("wrong", &stored));
//! ```

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use shacore_core::error::ShacoreError;

/// Passwords longer than this are rejected before hashing, so an attacker
/// can't make the server chew through megabytes per login attempt.
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// Hash `password` with a fresh random salt.
///
/// # Errors
/// [`ShacoreError::Internal`] if the password exceeds
/// [`MAX_PASSWORD_BYTES`] or the OS random source fails.
pub fn hash(password: &str) -> Result<String, ShacoreError> {
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ShacoreError::Internal(format!(
            "password longer than {MAX_PASSWORD_BYTES} bytes"
        )));
    }
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| ShacoreError::Internal(format!("password hashing failed: {e}")))
}

/// Check `password` against a stored hash from [`hash`]. Comparison is
/// constant-time. A malformed or oversized input simply yields `false`.
#[must_use]
pub fn verify(password: &str, stored_hash: &str) -> bool {
    if password.len() > MAX_PASSWORD_BYTES {
        return false;
    }
    Argon2::default()
        .verify_password(password.as_bytes(), stored_hash)
        .is_ok()
}

/// Spend roughly the time of a real [`verify`]. Call it when the login
/// *username* doesn't exist, so response time doesn't reveal which
/// usernames are registered.
pub fn burn_time(password: &str) {
    // A real hash of an unrelated string, computed once, so the cost
    // matches a genuine verification (a malformed constant would fail to
    // parse instantly and burn no time at all).
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let dummy = DUMMY.get_or_init(|| hash("shacore-dummy-password").unwrap_or_default());
    let _ = verify(password, dummy);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_wrong_password() {
        let h = hash("hunter42-but-longer").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify("hunter42-but-longer", &h));
        assert!(!verify("hunter43-but-longer", &h));
    }

    #[test]
    fn salts_are_unique_per_hash() {
        assert_ne!(hash("same").unwrap(), hash("same").unwrap());
    }

    #[test]
    fn garbage_hash_is_false_not_a_panic() {
        assert!(!verify("x", "not a hash"));
        assert!(!verify("x", ""));
    }

    #[test]
    fn oversized_password_rejected_everywhere() {
        let big = "a".repeat(MAX_PASSWORD_BYTES + 1);
        assert!(hash(&big).is_err());
        let h = hash("ok").unwrap();
        assert!(!verify(&big, &h));
    }

    #[test]
    fn burn_time_really_does_the_work() {
        burn_time("warm-up"); // initialises the dummy hash
        let t = std::time::Instant::now();
        burn_time("anything");
        // Not a flaky wall-clock threshold: a parse-failure shortcut
        // would take microseconds, real Argon2 takes milliseconds.
        assert!(t.elapsed() > std::time::Duration::from_micros(500));
    }
}
