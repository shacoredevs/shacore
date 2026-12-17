//! `shacore deploy` / `shacore auth`: talks to shacore-cloud's control
//! plane for provisioning and authentication.

use anyhow::Result;

/// Run the `shacore deploy` subcommand: package and ship the current
/// build to a configured cloud environment.
///
/// # Current status
///
/// Not yet implemented. See `k8s/overlays/*` and
/// `.github/workflows/deploy.yml` at the workspace root for the current
/// (manual, `kustomize`-based) stand-in for what this command is meant to
/// eventually automate.
pub fn deploy() -> Result<()> {
    // TODO: package OCI image, call shacore-cloud provisioning API
    Ok(())
}

/// Run the `shacore auth` subcommand: authenticate this machine against
/// shacore cloud's control plane.
///
/// # Current status
///
/// Not yet implemented.
pub fn auth() -> Result<()> {
    // TODO: OAuth device-code flow against shacore cloud
    Ok(())
}
