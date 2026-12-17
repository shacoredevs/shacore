//! Unified error handling for shacore.
//!
//! Domain crates ([`shacore-api`](https://docs.rs/shacore-api),
//! [`shacore-cli`](https://docs.rs/shacore-cli), etc.) generally should
//! define their own, more specific error enums internally, and convert
//! into [`ShacoreError`] only at their *public*
//! boundary — the function
//! signatures a consumer of that crate actually calls. Leaking an
//! internal error type across a crate boundary makes it a de-facto part
//! of the public API, which then can't change without a semver break.

use thiserror::Error;

/// The unified error type returned from shacore's public APIs.
///
/// Each variant corresponds to a broad category of failure rather than a
/// specific cause — the human-readable message carries the specifics.
/// This keeps the enum stable (adding detail to a message isn't a
/// breaking change; adding a new variant is) while still letting callers
/// `match` on the *category* of failure when they need to.
#[derive(Debug, Error)]
pub enum ShacoreError {
    /// Something in the service's configuration (environment variables,
    /// config file, CLI flags) was missing, malformed, or contradictory.
    #[error("configuration error: {0}")]
    Config(String),

    /// A failure provisioning or communicating with infrastructure
    /// (database, cache, cloud provider API, container orchestrator).
    #[error("infrastructure provisioning error: {0}")]
    Infra(String),

    /// A failure that doesn't fit `Config` or `Infra` — a bug, an
    /// unexpected invariant violation, or a wrapped error from a
    /// lower-level dependency that doesn't warrant its own variant yet.
    #[error("internal error: {0}")]
    Internal(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_messages_are_stable() {
        // These exact strings are relied on by anything that greps logs
        // or asserts on error output (including the doctest examples
        // elsewhere in the workspace) — a change here is a breaking
        // change to log-message format, not just an internal refactor.
        assert_eq!(
            ShacoreError::Config("bad PORT".into()).to_string(),
            "configuration error: bad PORT"
        );
        assert_eq!(
            ShacoreError::Infra("db unreachable".into()).to_string(),
            "infrastructure provisioning error: db unreachable"
        );
        assert_eq!(
            ShacoreError::Internal("unreachable state".into()).to_string(),
            "internal error: unreachable state"
        );
    }
}
