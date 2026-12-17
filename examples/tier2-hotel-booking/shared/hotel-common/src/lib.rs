//! Code that more than one hotel service needs.
//!
//! A shared crate follows the rule from SHACORE_APP_STRUCTURE.md: it holds
//! **types and helpers only**. It has no routes, no `main` and no data of its
//! own. Each service still owns its own data files and its own routes.
//!
//! * [`store`]  a tiny JSON-file database used by every service
//! * [`auth`]   login tokens (JWT) and the roles of a caller
//! * [`config`] the `[security]` settings every service reads from its TOML file

pub mod auth;
pub mod config;
pub mod store;
