//! Structured logging macros, so a service needs no direct `tracing`
//! dependency.
//!
//! These *are* the [`tracing`] macros, re-exported. Pass context as
//! `key = value` fields before the message; they become queryable fields
//! in JSON logs (`SHACORE_ENV=production`) instead of text to grep:
//!
//! ```
//! use shacore_core::log;
//!
//! let order_id = 42;
//! log::info!(order_id, "order placed");
//! log::warn!(order_id, retries = 3, "payment slow");
//! log::error!(error = %"card declined", order_id, "payment failed");
//! ```
//!
//! Field syntax: `name = value` records the value with `Debug`-free
//! primitives, `name = %value` uses `Display`, `name = ?value` uses
//! `Debug`, and a bare `name` records the variable of that name.
//!
//! **Never log secrets or personal data** (tokens, passwords, full request
//! bodies). The framework's own access log already omits query strings and
//! client IPs for this reason.
//!
//! Spans group the lines of one unit of work; every event inside inherits
//! their fields: see `span!`.

pub use tracing::{debug, error, info, span, trace, warn, Level, Span};
