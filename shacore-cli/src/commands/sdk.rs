//! `shacore sdk`: generates a typed client SDK from the OpenAPI spec that
//! `shacore build` produces (see [`crate::generator`]).

use anyhow::{bail, Context, Result};
use std::path::Path;

/// Run `shacore sdk`.
///
/// Without `--spec`, builds the current package, introspects it (exactly
/// like `shacore build`, which also refreshes `openapi.json`) and
/// generates the client from the result. With `--spec`, reads that file
/// and touches nothing else, so it works on a machine that cannot build
/// the service.
///
/// Writes `<out>/client.ts` (TypeScript is the only language so far).
///
/// # Errors
///
/// Fails on an unsupported language, an unreadable or invalid spec, a
/// failed build, or an unwritable output directory.
pub fn run(lang: &str, out: &Path, spec: Option<&Path>) -> Result<()> {
    if !matches!(lang.to_ascii_lowercase().as_str(), "typescript" | "ts") {
        bail!("unsupported SDK language `{lang}`: only `typescript` is implemented");
    }

    let spec_value: serde_json::Value = match spec {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            serde_json::from_str(&text)
                .with_context(|| format!("{} is not valid JSON", path.display()))?
        }
        None => crate::generator::build_manifests()?,
    };

    let code = crate::sdk_ts::generate(&spec_value)?;
    std::fs::create_dir_all(out).with_context(|| format!("failed to create {}", out.display()))?;
    let file = out.join("client.ts");
    std::fs::write(&file, code).with_context(|| format!("failed to write {}", file.display()))?;
    println!("Wrote TypeScript client to {}", file.display());
    Ok(())
}
