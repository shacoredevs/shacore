//! User data shapes and rules.

use shop_common::store::{JsonStore, Record, StoreError};

/// The roles a person can have.
pub const ROLES: [&str; 3] = ["admin", "manager", "customer"];

/// A user as STORED. It holds the password hash, so it is never sent to a
/// client: handlers convert it to a [`UserView`] first.
#[shacore::model(no_schema)]
#[derive(Clone, Debug)]
pub struct User {
    pub id: u32,
    pub email: String,
    pub name: String,
    pub role: String,
    pub password_hash: String,
    /// Only used by the sample seed file: a demo password that is hashed on
    /// first start and then removed. Never ship real passwords like this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_password: Option<String>,
}

impl Record for User {
    fn id(&self) -> u32 {
        self.id
    }
}

/// The safe-to-share view of a user (no password hash).
#[shacore::model]
#[derive(Clone, Debug)]
pub struct UserView {
    pub id: u32,
    pub email: String,
    pub name: String,
    pub role: String,
}

impl From<&User> for UserView {
    fn from(u: &User) -> Self {
        Self {
            id: u.id,
            email: u.email.clone(),
            name: u.name.clone(),
            role: u.role.clone(),
        }
    }
}

/// Body of `POST /auth/register`.
#[shacore::model]
#[derive(Debug)]
pub struct Register {
    pub email: String,
    pub name: String,
    pub password: String,
}

/// Body of `POST /auth/login`.
#[shacore::model]
#[derive(Debug)]
pub struct Login {
    pub email: String,
    pub password: String,
}

/// Answer of `POST /auth/login`.
#[shacore::model]
#[derive(Debug)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: u64,
    pub user: UserView,
}

/// Body of `PATCH /users/:id/role`.
#[shacore::model]
#[derive(Debug)]
pub struct ChangeRole {
    pub role: String,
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
pub fn bootstrap_passwords(store: &JsonStore<User>) -> shacore::Result<()> {
    store
        .transact(|all| -> Result<(), StoreError> {
            for u in all.iter_mut() {
                if let Some(pw) = u.initial_password.take() {
                    u.password_hash =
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
            clean_email("  Cora@Example.COM ").unwrap(),
            "cora@example.com"
        );
        for bad in ["", "no-at", "a@b", "@x.com", "a b@x.com", "a@.com"] {
            assert!(clean_email(bad).is_err(), "{bad}");
        }
        assert!(check_password("short").is_err());
        assert!(check_password("long enough").is_ok());
        assert!(check_password(&"x".repeat(129)).is_err());
    }
}
