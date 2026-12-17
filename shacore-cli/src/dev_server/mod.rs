//! Local emulators for `shacore dev`: brings up the Docker Compose stack
//! (Postgres, Redis, etc.) declared for the current app/workspace.

use anyhow::{bail, Context};
use std::process::Command;

/// Bring up local infra via `docker compose up -d`, using
/// `docker-compose.yml` in the current directory.
///
/// If no `docker-compose.yml` exists in the current directory, this is a
/// no-op (not an error) — not every service needs local infra, and
/// `shacore run` calls this unconditionally before starting services, so
/// it needs to be safe to call from a directory that doesn't have one.
///
/// # Errors
///
/// Returns an error if `docker` isn't on `PATH`, or if `docker compose
/// up -d` itself exits non-zero.
pub fn start() -> anyhow::Result<()> {
    if !std::path::Path::new("docker-compose.yml").exists() {
        println!("No docker-compose.yml in the current directory — skipping infra bring-up.");
        return Ok(());
    }

    println!("Bringing up local infra (docker compose up -d)...");
    let status = Command::new("docker")
        .args(["compose", "up", "-d"])
        .status()
        .context("failed to run `docker compose` — is Docker installed and on your PATH?")?;

    if !status.success() {
        bail!("`docker compose up -d` failed; see output above");
    }

    println!("Infra is up.");
    Ok(())
}
