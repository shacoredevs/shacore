//! JSON Web Tokens (HS256) for stateless bearer authentication.
//!
//! Typical flow: a login route checks credentials ([`crate::password`]),
//! calls [`JwtConfig::issue`], and returns the token; your
//! `#[shacore::auth]` handler pulls the `Authorization: Bearer …` header
//! (see [`bearer_token`]) and calls [`JwtConfig::verify`].
//!
//! What this module enforces so you don't have to remember to:
//!
//! * **Only HS256 is accepted.** A token claiming `alg: none`, or any
//!   other algorithm, is rejected (the classic algorithm-confusion attack).
//! * `exp` is **required**; tokens without an expiry are invalid.
//! * The secret must be at least 32 bytes ([`MIN_SECRET_BYTES`]).
//! * If you configure an issuer/audience they are checked on verify.
//! * Failures never say *why* to the client — map every [`JwtError`] to
//!   a plain `401`.
//!
//! JWTs are signed, **not encrypted**: anyone holding a token can read its
//! claims. Don't put secrets in them, and keep lifetimes short.
//!
//! # Examples
//!
//! ```
//! use shacore_api::jwt::JwtConfig;
//!
//! let jwt = JwtConfig::hs256("a-secret-that-is-at-least-32-bytes-long!!").unwrap();
//! let token = jwt.issue("user-42").unwrap();
//! let claims = jwt.verify(&token).unwrap();
//! assert_eq!(claims.sub, "user-42");
//! ```

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use shacore_core::error::ShacoreError;

/// Shortest accepted HS256 secret (256 bits).
pub const MIN_SECRET_BYTES: usize = 32;

/// Why a token was refused. Log it; never show it to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JwtError {
    /// Past its `exp`.
    Expired,
    /// Malformed, wrong signature/algorithm/issuer/audience, or missing `exp`.
    Invalid,
}

impl std::fmt::Display for JwtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Expired => f.write_str("token expired"),
            Self::Invalid => f.write_str("token invalid"),
        }
    }
}
impl std::error::Error for JwtError {}

#[derive(Serialize, Deserialize)]
struct Envelope<T> {
    sub: String,
    exp: u64,
    iat: u64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    iss: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    aud: Option<String>,
    #[serde(flatten)]
    extra: T,
}

/// The verified contents of a token.
#[derive(Debug, Clone, PartialEq)]
pub struct Verified<T> {
    /// The subject (`sub`) — typically a user ID.
    pub sub: String,
    /// Expiry, seconds since the Unix epoch.
    pub exp: u64,
    /// Your own additional claims.
    pub extra: T,
}

/// Issues and verifies tokens. Build with [`JwtConfig::hs256`] or
/// [`JwtConfig::from_env`].
#[derive(Clone)]
pub struct JwtConfig {
    secret: Vec<u8>,
    issuer: Option<String>,
    audience: Option<String>,
    ttl: Duration,
    leeway_secs: u64,
}

impl std::fmt::Debug for JwtConfig {
    // Never print the secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("JwtConfig")
            .field("secret", &"<redacted>")
            .field("issuer", &self.issuer)
            .field("audience", &self.audience)
            .field("ttl", &self.ttl)
            .finish()
    }
}

impl JwtConfig {
    /// HS256 with the given secret, a 1-hour lifetime and 30 s clock leeway.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] if the secret is under [`MIN_SECRET_BYTES`].
    pub fn hs256(secret: impl AsRef<[u8]>) -> Result<Self, ShacoreError> {
        let secret = secret.as_ref();
        if secret.len() < MIN_SECRET_BYTES {
            return Err(ShacoreError::Config(format!(
                "JWT secret must be at least {MIN_SECRET_BYTES} bytes (got {})",
                secret.len()
            )));
        }
        Ok(Self {
            secret: secret.to_vec(),
            issuer: None,
            audience: None,
            ttl: Duration::from_secs(3600),
            leeway_secs: 30,
        })
    }

    /// Build from `SHACORE_JWT_SECRET` (required), `SHACORE_JWT_ISSUER`,
    /// `SHACORE_JWT_AUDIENCE` and `SHACORE_JWT_TTL_SECS`.
    ///
    /// # Errors
    /// [`ShacoreError::Config`] if the secret is missing/short or the TTL
    /// isn't a positive number.
    pub fn from_env() -> Result<Self, ShacoreError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// [`from_env`](Self::from_env) with an injectable lookup.
    ///
    /// # Errors
    /// See [`from_env`](Self::from_env).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ShacoreError> {
        let secret = get("SHACORE_JWT_SECRET")
            .ok_or_else(|| ShacoreError::Config("SHACORE_JWT_SECRET is not set".into()))?;
        let mut cfg = Self::hs256(secret)?;
        cfg.issuer = get("SHACORE_JWT_ISSUER").filter(|s| !s.is_empty());
        cfg.audience = get("SHACORE_JWT_AUDIENCE").filter(|s| !s.is_empty());
        if let Some(t) = get("SHACORE_JWT_TTL_SECS") {
            let secs: u64 = t.trim().parse().ok().filter(|s| *s > 0).ok_or_else(|| {
                ShacoreError::Config(format!(
                    "SHACORE_JWT_TTL_SECS={t:?} must be a positive integer"
                ))
            })?;
            cfg.ttl = Duration::from_secs(secs);
        }
        Ok(cfg)
    }

    /// Require/stamp this issuer (`iss`).
    #[must_use]
    pub fn issuer(mut self, iss: impl Into<String>) -> Self {
        self.issuer = Some(iss.into());
        self
    }

    /// Require/stamp this audience (`aud`).
    #[must_use]
    pub fn audience(mut self, aud: impl Into<String>) -> Self {
        self.audience = Some(aud.into());
        self
    }

    /// Token lifetime.
    #[must_use]
    pub fn ttl(mut self, ttl: Duration) -> Self {
        self.ttl = ttl;
        self
    }

    /// Clock-skew tolerance when checking `exp`, in seconds.
    #[must_use]
    pub fn leeway_secs(mut self, secs: u64) -> Self {
        self.leeway_secs = secs;
        self
    }

    /// Issue a token for `sub` with no extra claims.
    ///
    /// # Errors
    /// [`ShacoreError::Internal`] on a signing failure.
    pub fn issue(&self, sub: &str) -> Result<String, ShacoreError> {
        self.issue_with(sub, &serde_json::Map::new())
    }

    /// Issue a token carrying extra claims. `extra` must serialize to a
    /// JSON object (a struct or map); its fields are merged next to `sub`
    /// and `exp`, and must not reuse those reserved names.
    ///
    /// # Errors
    /// [`ShacoreError::Internal`] on a signing failure.
    pub fn issue_with<T: Serialize>(&self, sub: &str, extra: &T) -> Result<String, ShacoreError> {
        self.issue_at(sub, extra, now_secs())
    }

    pub(crate) fn issue_at<T: Serialize>(
        &self,
        sub: &str,
        extra: &T,
        now: u64,
    ) -> Result<String, ShacoreError> {
        let claims = Envelope {
            sub: sub.to_string(),
            exp: now + self.ttl.as_secs(),
            iat: now,
            iss: self.issuer.clone(),
            aud: self.audience.clone(),
            extra,
        };
        let key = EncodingKey::from_secret(&self.secret)
            .map_err(|e| ShacoreError::Internal(format!("jwt key: {e}")))?;
        jsonwebtoken::encode(&Header::new(Algorithm::HS256), &claims, &key)
            .map_err(|e| ShacoreError::Internal(format!("jwt signing failed: {e}")))
    }

    /// Verify a token, discarding extra claims.
    ///
    /// # Errors
    /// [`JwtError`] — map to `401` without detail.
    pub fn verify(
        &self,
        token: &str,
    ) -> Result<Verified<serde_json::Map<String, serde_json::Value>>, JwtError> {
        self.verify_as(token)
    }

    /// Verify a token and deserialize its extra claims as `T`.
    ///
    /// # Errors
    /// [`JwtError`] — map to `401` without detail.
    pub fn verify_as<T: DeserializeOwned>(&self, token: &str) -> Result<Verified<T>, JwtError> {
        let mut v = Validation::new(Algorithm::HS256);
        v.leeway = self.leeway_secs;
        v.set_required_spec_claims(&["exp", "sub"]);
        if let Some(i) = &self.issuer {
            v.set_issuer(&[i]);
        }
        match &self.audience {
            Some(a) => v.set_audience(&[a]),
            None => v.validate_aud = false,
        }
        let key = DecodingKey::from_secret(&self.secret).map_err(|_| JwtError::Invalid)?;
        let data =
            jsonwebtoken::decode::<Envelope<T>>(token, &key, &v).map_err(|e| match e.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => JwtError::Expired,
                _ => JwtError::Invalid,
            })?;
        Ok(Verified {
            sub: data.claims.sub,
            exp: data.claims.exp,
            extra: data.claims.extra,
        })
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Extract the token from an `Authorization` header value. Matches the
/// `Bearer` scheme case-insensitively; returns `None` for anything else
/// (including an empty token).
#[must_use]
pub fn bearer_token(header_value: &str) -> Option<&str> {
    let (scheme, rest) = header_value.trim().split_once(' ')?;
    let token = rest.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef-test-secret";

    fn cfg() -> JwtConfig {
        JwtConfig::hs256(SECRET).unwrap()
    }

    #[test]
    fn round_trip_with_extra_claims() {
        #[derive(Serialize, Deserialize, PartialEq, Debug)]
        struct Extra {
            role: String,
        }
        let t = cfg()
            .issue_with(
                "u1",
                &Extra {
                    role: "admin".into(),
                },
            )
            .unwrap();
        let v = cfg().verify_as::<Extra>(&t).unwrap();
        assert_eq!(v.sub, "u1");
        assert_eq!(
            v.extra,
            Extra {
                role: "admin".into()
            }
        );
    }

    #[test]
    fn short_secret_rejected() {
        assert!(JwtConfig::hs256("too-short").is_err());
    }

    #[test]
    fn wrong_secret_rejected() {
        let t = cfg().issue("u1").unwrap();
        let other = JwtConfig::hs256("another-secret-another-secret-another!").unwrap();
        assert_eq!(other.verify(&t).unwrap_err(), JwtError::Invalid);
    }

    #[test]
    fn expired_token_rejected_beyond_leeway() {
        let c = cfg().ttl(Duration::from_secs(60)).leeway_secs(0);
        let t = c
            .issue_at("u1", &serde_json::Map::new(), now_secs() - 120)
            .unwrap();
        assert_eq!(c.verify(&t).unwrap_err(), JwtError::Expired);
    }

    #[test]
    fn tampered_payload_rejected() {
        let t = cfg().issue("u1").unwrap();
        let mut parts: Vec<String> = t.split('.').map(str::to_string).collect();
        // swap in a payload for a different subject, keep the old signature
        let forged = cfg().issue("admin").unwrap();
        parts[1] = forged.split('.').nth(1).unwrap().to_string();
        assert_eq!(
            cfg().verify(&parts.join(".")).unwrap_err(),
            JwtError::Invalid
        );
    }

    #[test]
    fn alg_none_token_rejected() {
        use base64::Engine as _;
        let b = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let header = b.encode(br#"{"alg":"none","typ":"JWT"}"#);
        let payload = b.encode(format!(
            r#"{{"sub":"admin","exp":{},"iat":0}}"#,
            now_secs() + 3600
        ));
        assert!(cfg().verify(&format!("{header}.{payload}.")).is_err());
    }

    #[test]
    fn issuer_and_audience_are_enforced() {
        let a = cfg().issuer("svc-a").audience("web");
        let t = a.issue("u1").unwrap();
        assert!(a.verify(&t).is_ok());
        assert!(cfg().issuer("svc-b").audience("web").verify(&t).is_err());
        assert!(cfg().issuer("svc-a").audience("mobile").verify(&t).is_err());
    }

    #[test]
    fn garbage_is_invalid() {
        assert_eq!(cfg().verify("not.a.jwt").unwrap_err(), JwtError::Invalid);
        assert_eq!(cfg().verify("").unwrap_err(), JwtError::Invalid);
    }

    #[test]
    fn bearer_parsing() {
        assert_eq!(bearer_token("Bearer abc"), Some("abc"));
        assert_eq!(bearer_token("bearer abc"), Some("abc"));
        assert_eq!(bearer_token("Basic abc"), None);
        assert_eq!(bearer_token("Bearer "), None);
        assert_eq!(bearer_token("abc"), None);
    }

    #[test]
    fn from_lookup_requires_secret_and_validates_ttl() {
        assert!(JwtConfig::from_lookup(|_| None).is_err());
        let env = |k: &str| match k {
            "SHACORE_JWT_SECRET" => Some(SECRET.to_string()),
            "SHACORE_JWT_TTL_SECS" => Some("0".to_string()),
            _ => None,
        };
        assert!(JwtConfig::from_lookup(env).is_err());
    }

    #[test]
    fn debug_never_prints_the_secret() {
        assert!(!format!("{:?}", cfg()).contains("0123456789"));
    }
}
