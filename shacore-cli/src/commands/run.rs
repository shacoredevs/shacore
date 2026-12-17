//! `shacore run`: builds every service in the workspace and runs them all
//! concurrently, with each service's stdout/stderr prefixed by its own
//! binary name — see `CLI_DESIGN.md` for the full design rationale,
//! including why this is split from `shacore dev` rather than merging
//! infra bring-up and service running into one step the way Encore's
//! `run` does.

use anyhow::{bail, Context};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

/// Base port the first discovered service binds to; each subsequent
/// service gets `BASE_PORT + index`.
///
/// This only works because `Context::from_env` already reads
/// `SHACORE_BIND_ADDR` from the environment, which this function injects
/// per child process — no new mechanism in `shacore-core` was needed for
/// per-service port assignment, just services actually using
/// `Context::from_env` instead of a hardcoded address (both reference
/// examples in this repo were updated to do this alongside this change).
const BASE_PORT: u16 = 8080;

/// Run the `shacore run` subcommand.
///
/// # Errors
///
/// Returns an error if infra bring-up fails, if `cargo build --workspace`
/// fails, or if the workspace produces no binary targets at all.
pub async fn run() -> anyhow::Result<()> {
    // `run` = `dev`'s infra bring-up + every service. See CLI_DESIGN.md
    // for why these stay two separate commands rather than one.
    crate::dev_server::start()?;

    let executables = crate::generator::discover_workspace_binaries()?;
    if executables.is_empty() {
        bail!("no binary targets found in this workspace — nothing to run");
    }

    println!("Starting {} service(s)...", executables.len());

    let mut children: Vec<(String, Child)> = Vec::new();

    for (i, exe) in executables.iter().enumerate() {
        let name = service_name(exe);
        let addr = format!("0.0.0.0:{}", BASE_PORT + i as u16);

        let mut child = Command::new(exe)
            .env("SHACORE_BIND_ADDR", &addr)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .with_context(|| format!("failed to start {exe}"))?;

        println!("  {name} -> http://{addr}");

        spawn_log_forwarder(child.stdout.take(), name.clone());
        spawn_log_forwarder(child.stderr.take(), name.clone());

        children.push((name, child));
    }

    // Wait for whichever comes first: Ctrl-C, or every child exiting on
    // its own (e.g. all of them hit an early error). Either way, make
    // sure nothing's left running before this function returns.
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            println!("\nShutting down all services...");
        }
        _ = wait_for_all(&mut children) => {}
    }

    for (name, mut child) in children {
        let _ = child.start_kill();
        let _ = child.wait().await;
        println!("{name} stopped");
    }

    Ok(())
}

/// Spawn a task that reads a child process's output stream line-by-line
/// and prints each line prefixed with `[name]`, so several services'
/// logs stay distinguishable when interleaved in one terminal.
fn spawn_log_forwarder<R>(stream: Option<R>, name: String)
where
    R: AsyncRead + Unpin + Send + 'static,
{
    let Some(stream) = stream else { return };
    tokio::spawn(async move {
        let mut lines = BufReader::new(stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            println!("[{name}] {line}");
        }
    });
}

/// Resolves once every child in `children` has exited on its own — the
/// "no Ctrl-C needed" branch of `run`'s `tokio::select!`.
async fn wait_for_all(children: &mut [(String, Child)]) {
    for (_, child) in children.iter_mut() {
        let _ = child.wait().await;
    }
}

/// Derive a short, human-readable service name from an executable's path
/// — e.g. `/path/to/target/debug/users-service` -> `"users-service"`.
fn service_name(executable_path: &str) -> String {
    std::path::Path::new(executable_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(executable_path)
        .to_string()
}
