//! Guest data shapes and rules.

use hotel_common::store::{JsonStore, Record, StoreError};

/// A guest as STORED. It holds the password hash, so it is never sent to a
/// client: handlers convert it to a [`GuestView`] first.
#[shacore::model(no_schema)]
#[derive(Clone, Debug)]
pub struct Guest {
    pub id: u32,
    pub email: String,
    pub name: String,
    pub role: String,
    pub password_hash: String,
    /// Only used by the sample seed file: a demo password that is hashed on
    /// first start and then removed. Real deployments create staff accounts
    /// another way (see README).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_password: Option<String>,
}

impl Record for Guest {
    fn id(&self) -> u32 {
        self.id
    }
}

/// The safe-to-share view of a guest (no password hash).
#[shacore::model]
#[derive(Clone, Debug)]
pub struct GuestView {
    pub id: u32,
    pub email: String,
    pub name: String,
    pub role: String,
}

impl From<&Guest> for GuestView {
    fn from(g: &Guest) -> Self {
        Self {
            id: g.id,
            email: g.email.clone(),
            name: g.name.clone(),
            role: g.role.clone(),
        }
    }
}

/// Body of `POST /register`.
#[shacore::model]
#[derive(Debug)]
pub struct Register {
    pub email: String,
    pub name: String,
    pub password: String,
}

/// Body of `POST /login`.
#[shacore::model]
#[derive(Debug)]
pub struct Login {
    pub email: String,
    pub password: String,
}

/// Answer of `POST /login`.
#[shacore::model]
#[derive(Debug)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: u64,
}

/// Lower-case and check an email address. Deliberately simple: the only real
/// proof an address works is sending a message to it.
pub fn clean_email(raw: &str) -> Result<String, String> {
    let e = raw.trim().to_lowercase();
    let ok = e.len() <= 254
        && !e.contains(char::is_whitespace)
        && e.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        });
    if ok {
        Ok(e)
    } else {
        Err("email address looks invalid".into())
    }
}

/// Passwords: long enough to resist guessing, short enough to hash quickly.
pub fn check_password(p: &str) -> Result<(), String> {
    if p.chars().count() < 8 {
        return Err("password must be at least 8 characters".into());
    }
    if p.len() > 128 {
        return Err("password must be at most 128 bytes".into());
    }
    Ok(())
}

/// Replace every `initial_password` in the seed data by a real hash.
pub fn bootstrap_passwords(store: &JsonStore<Guest>) -> shacore::Result<()> {
    store
        .transact(|all| -> Result<(), StoreError> {
            for g in all.iter_mut() {
                if let Some(pw) = g.initial_password.take() {
                    g.password_hash =
                        shacore::api::password::hash(&pw).map_err(|e| StoreError(e.to_string()))?;
                }
            }
            Ok(())
        })
        .map_err(|e| shacore::anyhow::anyhow!(e.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_and_password_rules() {
        assert_eq!(
            clean_email("  Ada@Example.COM ").unwrap(),
            "ada@example.com"
        );
        for bad in ["", "no-at", "a@b", "@x.com", "a b@x.com", "a@.com"] {
            assert!(clean_email(bad).is_err(), "{bad}");
        }
        assert!(check_password("short").is_err());
        assert!(check_password("long enough").is_ok());
        assert!(check_password(&"x".repeat(129)).is_err());
    }
}
