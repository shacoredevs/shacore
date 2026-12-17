//! Code that more than one shop service needs.
//!
//! A shared crate holds **types and helpers only**: no routes, no `main`, no
//! data of its own (see SHACORE_APP_STRUCTURE.md).
//!
//! * [`store`]  a tiny JSON-file database used by every service
//! * [`auth`]   login tokens (JWT), roles, the session cookie
//! * [`cache`]  Redis-or-memory cache selection
//! * [`config`] the `[security]` settings every service reads from TOML

pub mod auth;
pub mod cache;
pub mod config;
pub mod store;
