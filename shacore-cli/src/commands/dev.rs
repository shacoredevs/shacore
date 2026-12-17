//! `shacore dev`: brings up local infra only (Postgres, Redis, etc. via
//! `docker compose up -d`) — see [`crate::dev_server`]. Does not build or
//! run any service; for that, use `shacore run`. See `CLI_DESIGN.md` at
//! the workspace root for why these are deliberately two separate
//! commands rather than one, unlike Encore's combined `run`.

use anyhow::Result;

/// Run the `shacore dev` subcommand: bring up local infra only.
pub fn run() -> Result<()> {
    crate::dev_server::start()
}
