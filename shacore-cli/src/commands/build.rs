//! `shacore build`: runs the AST/macro introspection pipeline (see
//! [`crate::generator`]) to produce an OpenAPI spec, then compiles the
//! release binary.

use anyhow::Result;

/// Run the `shacore build` subcommand: generate an OpenAPI spec, then
/// build.
///
/// # Current status
///
/// Generates the spec (see [`crate::generator::build_manifests`]) but
/// does not yet also run a separate `cargo build --release` afterward —
/// the debug build `build_manifests` already produces as a side effect
/// of introspection is what gets used today. Add the release-build step
/// once that distinction actually matters for a real deployment.
pub fn run() -> Result<()> {
    crate::generator::build_manifests().map(|_| ())
}
