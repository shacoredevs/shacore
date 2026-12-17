//! OpenAPI generation engine, and the underlying "build the workspace and
//! find its binaries" mechanism shared with `shacore run`.
//!
//! Consumes the compile-time metadata registered by `shacore-macro`
//! (`#[shacore::api]`) via `inventory` — but since that registry
//! only exists at runtime inside the compiled service binary, this works
//! by building the binary and running it in "introspection mode" (see
//! `shacore_api::engine::serve`'s docs) rather than by statically
//! analyzing source code.

use anyhow::{bail, Context};
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

/// Run `cargo build --message-format=json [extra_args]` and collect every
/// binary executable path reported in its `compiler-artifact` messages.
///
/// Uses Cargo's own stable, documented JSON message protocol rather than
/// a third-party crate (e.g. `cargo_metadata`), specifically to avoid
/// depending on an API surface that could shift between versions — see
/// this crate's own notes elsewhere on preferring stable interfaces over
/// convenient dependencies when code can't be routinely compile-verified.
fn build_and_collect_executables(extra_args: &[&str]) -> anyhow::Result<Vec<String>> {
    let mut child = Command::new("cargo")
        .arg("build")
        .arg("--message-format=json")
        .args(extra_args)
        .stdout(Stdio::piped())
        .spawn()
        .context("failed to spawn `cargo build` — is `cargo` on your PATH?")?;

    let stdout = child
        .stdout
        .take()
        .expect("child process spawned with Stdio::piped() always has a stdout handle");
    let reader = BufReader::new(stdout);

    let mut executables = Vec::new();
    for line in reader.lines() {
        let line = line.context("failed to read `cargo build` output")?;

        // Cargo's JSON message stream is JSON-lines, but not every line
        // is guaranteed parseable JSON in every Cargo version/context —
        // skip anything that doesn't parse rather than treating it as
        // fatal.
        let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };

        if message.get("reason").and_then(|r| r.as_str()) == Some("compiler-artifact") {
            if let Some(exe) = message.get("executable").and_then(|e| e.as_str()) {
                executables.push(exe.to_string());
            }
        }
    }

    let status = child.wait().context("`cargo build` did not exit cleanly")?;
    if !status.success() {
        bail!("`cargo build` failed; fix the build error above");
    }

    Ok(executables)
}

/// Build the current package and generate an OpenAPI spec from its
/// registered `#[shacore::api]` routes, writing it to
/// `openapi.json` in the current directory.
///
/// # How this works
///
/// 1. Builds the current package and finds its binary via
///    [`build_and_collect_executables`].
/// 2. Runs that binary with `SHACORE_INTROSPECT=1` set, which (per
///    `shacore_api::engine::serve`) makes it print its OpenAPI spec to
///    stdout and exit immediately instead of actually starting a server.
/// 3. Writes that output to `openapi.json`.
///
/// # Current scope
///
/// Operates on the current package only — see
/// [`discover_workspace_binaries`] for the workspace-wide equivalent used
/// by `shacore run`, and `PROJECT_STRUCTURES.md`/`CLI_DESIGN.md` at the
/// workspace root for why generating one spec per service (rather than
/// one for the whole workspace) is the deliberate scope here.
///
/// If the current package defines more than one `[[bin]]` target, the
/// *last* one reported by `cargo build` is used — there's no
/// disambiguation flag yet. Fine for the common one-binary-per-service
/// case; revisit if that ever causes real confusion.
///
/// # Errors
///
/// Returns an error if `cargo build` fails, if the package produces no
/// binary target at all, or if running the built binary in introspection
/// mode fails or exits non-zero (which includes the duplicate-route
/// panic from `shacore_api::router::build` — a route misconfiguration
/// that would panic at real service startup fails `shacore build` too,
/// deliberately, rather than silently emitting a spec for routes that
/// could never actually serve).
pub fn build_manifests() -> anyhow::Result<serde_json::Value> {
    println!("Building service binary...");
    let executables = build_and_collect_executables(&[])?;

    let executable = executables.into_iter().last().context(
        "cargo build produced no binary target — `shacore build` requires the current \
         package to have a `[[bin]]` target (a service binary), not just a library",
    )?;

    println!("Introspecting registered routes...");
    let output = Command::new(&executable)
        .env("SHACORE_INTROSPECT", "1")
        // Logs go to stdout by default and would corrupt the JSON.
        .env("RUST_LOG", "off")
        .env(
            "SHACORE_SERVICE_NAME",
            std::path::Path::new(&executable)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
        .output()
        .with_context(|| format!("failed to run {executable}"))?;

    if !output.status.success() {
        bail!(
            "introspection run of {executable} failed:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let spec = parse_spec_output(&output.stdout)
        .with_context(|| format!("{executable} did not print an OpenAPI document"))?;

    let spec_path = "openapi.json";
    std::fs::write(spec_path, serde_json::to_string_pretty(&spec)?)
        .with_context(|| format!("failed to write {spec_path}"))?;

    println!("Wrote OpenAPI spec to {spec_path}");
    Ok(spec)
}

/// Build every package in the current Cargo workspace and return the
/// path to each binary executable produced. Used by `shacore run`.
///
/// # Current scope
///
/// Returns *every* binary target in the workspace — it does not (yet)
/// filter down to only packages that actually depend on `shacore`. See
/// `CLI_DESIGN.md`'s notes on `shacore run` for why that's a stated,
/// deliberate limitation rather than an oversight.
pub fn discover_workspace_binaries() -> anyhow::Result<Vec<String>> {
    println!("Building workspace...");
    build_and_collect_executables(&["--workspace"])
}

/// Parse introspection output. Tolerates log lines before the JSON (a
/// service that logs to stdout before reaching its introspection hook):
/// the document starts at the first line that is exactly `{`.
fn parse_spec_output(stdout: &[u8]) -> anyhow::Result<serde_json::Value> {
    let text = String::from_utf8_lossy(stdout);
    let start = if text.starts_with('{') {
        0
    } else {
        text.find("\n{\n")
            .map(|i| i + 1)
            .context("no JSON object found in output")?
    };
    let value: serde_json::Value = serde_json::from_str(&text[start..])?;
    anyhow::ensure!(
        value.get("paths").is_some(),
        "output is JSON but not an OpenAPI document"
    );
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::parse_spec_output;

    #[test]
    fn parses_clean_and_log_prefixed_output() {
        let clean = br#"{"openapi":"3.0.3","paths":{}}"#;
        assert!(parse_spec_output(clean).is_ok());
        let noisy = b"INFO telemetry initialized\n{\n  \"paths\": {}\n}\n";
        assert!(parse_spec_output(noisy).is_ok());
        assert!(parse_spec_output(b"no json here").is_err());
        assert!(parse_spec_output(b"{\"x\":1}").is_err());
    }
}
