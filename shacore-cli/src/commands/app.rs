//! `shacore app create`: scaffolds a new shacore app (a new microservices
//! workspace) or, run from inside an existing shacore workspace, a new
//! service added to it.
//!
//! See `CLI_DESIGN.md` at the workspace root for why `clone`/`init`/`link`
//! (Encore's other three `app` subcommands) aren't implemented here —
//! they all need `shacore-cloud` to be a real, working control plane
//! first, which it isn't yet.

use anyhow::{bail, Context as _};
use std::fs;
use std::path::{Path, PathBuf};
use toml_edit::{value, Array, DocumentMut};

/// Run `shacore app create <name> [--llm-rules <tool>]`.
///
/// If run from inside an existing shacore workspace (detected by walking
/// up from the current directory for a `Cargo.toml` containing a
/// `[workspace]` table), scaffolds a new service at `services/<name>/`
/// and registers it in that workspace's `members`. Otherwise, scaffolds
/// an entirely new workspace at `./<name>/`, containing a first service
/// of the same name — the exact shape documented as "Shape 2" in
/// `PROJECT_STRUCTURES.md`.
///
/// # Errors
///
/// Returns an error if `name` isn't a valid crate-name-shaped identifier,
/// if the target directory/service already exists, or if any file write
/// fails.
///
/// # A note on confidence
///
/// The `toml_edit` calls in [`ensure_workspace_shacore_dependency`] and
/// [`add_workspace_member`] below are the least-verified code in this
/// function — I'm confident in the general shape (`toml_edit`'s indexing
/// API auto-creates intermediate tables on assignment) but haven't
/// compiled this against a real crate registry. If `cargo build -p
/// shacore-cli` fails, those two functions are the first place to look.
pub fn create(name: &str, llm_rules: Option<&str>) -> anyhow::Result<()> {
    validate_name(name)?;

    let workspace_root = match find_workspace_root() {
        Some(root) => {
            create_service_in_existing_workspace(&root, name)?;
            root
        }
        None => create_new_workspace(name)?,
    };

    if let Some(tool) = llm_rules {
        write_llm_rules(&workspace_root, tool)?;
    }

    Ok(())
}

/// A valid service name (see `shacore_core::naming`): lowercase letters,
/// digits and single hyphens, starting with a letter. The app name doubles
/// as its first service's name and directory, so the same rule applies;
/// rejecting it here keeps `shacore check` green on a fresh scaffold.
fn validate_name(name: &str) -> anyhow::Result<()> {
    if shacore_core::naming::is_valid_service_name(name) {
        return Ok(());
    }
    match shacore_core::naming::suggest_service_name(name) {
        Some(good) => bail!(
            "app/service name `{name}` is not valid: use lowercase letters, digits and single \
             hyphens (did you mean `{good}`?)"
        ),
        None => bail!(
            "app/service name `{name}` is not valid: use lowercase letters, digits and single \
             hyphens, starting with a letter, at most 63 characters"
        ),
    }
}

/// Walk up from the current directory looking for a `Cargo.toml`
/// containing a `[workspace]` table. Returns the directory containing
/// that file, or `None` if no such ancestor exists (i.e. we're not
/// inside any Cargo workspace at all).
fn find_workspace_root() -> Option<PathBuf> {
    let mut dir = std::env::current_dir().ok()?;
    loop {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file() {
            if let Ok(content) = fs::read_to_string(&candidate) {
                if let Ok(doc) = content.parse::<DocumentMut>() {
                    if doc.contains_key("workspace") {
                        return Some(dir);
                    }
                }
            }
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Scaffold an entirely new workspace at `./<name>/`: root `Cargo.toml`
/// with `[workspace]`, a starter `docker-compose.yml`, and a first
/// service at `services/<name>/`. Returns the new workspace root path.
fn create_new_workspace(name: &str) -> anyhow::Result<PathBuf> {
    let root = PathBuf::from(name);
    if root.exists() {
        bail!("directory `{name}` already exists");
    }

    fs::create_dir_all(root.join("services").join(name).join("src"))
        .context("failed to create directory structure")?;

    fs::write(root.join("Cargo.toml"), workspace_root_cargo_toml())
        .context("failed to write workspace Cargo.toml")?;
    fs::write(
        root.join("docker-compose.yml"),
        docker_compose_template(name),
    )
    .context("failed to write docker-compose.yml")?;

    write_service(&root.join("services").join(name), name, true)?;

    println!("Created new shacore app `{name}` at ./{name}");
    println!();
    println!("Next steps:");
    println!("  cd {name}");
    println!("  shacore dev   # bring up local infra (Postgres, Redis)");
    println!("  shacore run   # build and run every service");

    Ok(root)
}

/// Scaffold a new service at `services/<name>/` inside an already-existing
/// shacore workspace, and register it in that workspace's `members`.
fn create_service_in_existing_workspace(workspace_root: &Path, name: &str) -> anyhow::Result<()> {
    let service_dir = workspace_root.join("services").join(name);
    if service_dir.exists() {
        bail!(
            "service `{name}` already exists at {}",
            service_dir.display()
        );
    }

    fs::create_dir_all(service_dir.join("src")).context("failed to create service directory")?;
    write_service(&service_dir, name, true)?;

    let workspace_cargo_toml = workspace_root.join("Cargo.toml");
    ensure_workspace_shacore_dependency(&workspace_cargo_toml)?;
    add_workspace_member(&workspace_cargo_toml, &format!("services/{name}"))?;

    println!("Created service `{name}` at services/{name}");
    println!("Added `services/{name}` to workspace members");

    Ok(())
}

/// Write a service's `Cargo.toml` and `src/main.rs` at `dir`, in the same
/// shape as `examples/mvp-api-service` elsewhere in this repo — that
/// example is the literal template this generates.
fn write_service(dir: &Path, name: &str, use_workspace_dep: bool) -> anyhow::Result<()> {
    let shacore_dep = if use_workspace_dep {
        "shacore = { workspace = true }".to_string()
    } else {
        "shacore = { version = \"0.1\", features = [\"api\"] }".to_string()
    };

    let cargo_toml = format!(
        "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
         [dependencies]\n{shacore_dep}\n"
    );
    fs::write(dir.join("Cargo.toml"), cargo_toml)
        .with_context(|| format!("failed to write {}/Cargo.toml", dir.display()))?;

    let main_rs = format!(
        "//! `{name}` — scaffolded by `shacore app create`.\n\
         use shacore::prelude::*;\n\n\
         #[shacore::api(method = GET, path = \"/hello\", public)]\n\
         async fn hello() -> &'static str {{\n    \"Hello from {name}!\"\n}}\n\n\
         #[shacore::main]\n\
         async fn main() -> shacore::Result<()> {{\n\
         \u{20}   shacore::core::telemetry::init(\"{name}\")?;\n\
         \u{20}   let ctx = Context::from_env(\"{name}\")?;\n\
         \u{20}   shacore::api::engine::serve(ctx.clone(), ctx.config().bind_addr).await?;\n\
         \u{20}   Ok(())\n\
         }}\n"
    );
    fs::write(dir.join("src").join("main.rs"), main_rs)
        .with_context(|| format!("failed to write {}/src/main.rs", dir.display()))?;

    Ok(())
}

/// The root `Cargo.toml` for a brand-new workspace.
fn workspace_root_cargo_toml() -> String {
    "[workspace]\nresolver = \"2\"\nmembers = [\"services/*\"]\n\n\
     [workspace.dependencies]\nshacore = { version = \"0.1\", features = [\"api\"] }\n"
        .to_string()
}

/// A starter `docker-compose.yml` for a new app: Postgres + Redis, named
/// after the app so multiple shacore apps' containers on one machine
/// don't collide.
fn docker_compose_template(name: &str) -> String {
    format!(
        "# Local dev infra for the `{name}` app. Run `shacore dev` to bring\n\
         # this up, or `docker compose up -d` directly.\nservices:\n\
         \u{20} postgres:\n    image: postgres:16-alpine\n    environment:\n\
         \u{20}     POSTGRES_USER: {name}\n      POSTGRES_PASSWORD: {name}\n\
         \u{20}     POSTGRES_DB: {name}_dev\n    ports:\n      - \"5432:5432\"\n\n\
         \u{20} redis:\n    image: redis:7-alpine\n    ports:\n      - \"6379:6379\"\n"
    )
}

/// Ensure the workspace's `[workspace.dependencies]` has a `shacore`
/// entry, adding a default one (`version = "0.1", features = ["api"]`)
/// if it's missing — needed when adding a service to a workspace that
/// predates its first shacore service.
fn ensure_workspace_shacore_dependency(path: &Path) -> anyhow::Result<()> {
    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut doc = content
        .parse::<DocumentMut>()
        .with_context(|| format!("failed to parse {}", path.display()))?;

    if doc["workspace"]["dependencies"]["shacore"].is_none() {
        doc["workspace"]["dependencies"]["shacore"]["version"] = value("0.1");
        let mut features = Array::new();
        features.push("api");
        doc["workspace"]["dependencies"]["shacore"]["features"] = value(features);
    }

    fs::write(path, doc.to_string())
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

/// Add `member` to the workspace's `members` array, if it isn't already
/// present.
fn add_workspace_member(path: &Path, member: &str) -> anyhow::Result<()> {
    let content =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut doc = content
        .parse::<DocumentMut>()
        .with_context(|| format!("failed to parse {}", path.display()))?;

    let members = doc["workspace"]["members"]
        .as_array_mut()
        .context("workspace Cargo.toml has no [workspace] members array to add to")?;

    let already_present = members.iter().any(|m| m.as_str() == Some(member));
    if !already_present {
        members.push(member);
    }

    fs::write(path, doc.to_string())
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

/// Write a starter LLM assistant rules file at the workspace root.
///
/// Only `cursor` and `claudecode` are supported — both have an
/// unambiguous, well-established target file (`.cursorrules`,
/// `CLAUDE.md`). `vscode` and `zed` are deliberately left out rather than
/// guessed at: neither has as clear a single-file convention, and
/// writing to the wrong place is worse than not writing anything.
fn write_llm_rules(root: &Path, tool: &str) -> anyhow::Result<()> {
    let filename = match tool {
        "cursor" => ".cursorrules",
        "claudecode" => "CLAUDE.md",
        other => bail!(
            "unsupported --llm-rules tool `{other}`; shacore currently supports \
             \"cursor\" or \"claudecode\" (see CLI_DESIGN.md for why vscode/zed aren't yet)"
        ),
    };

    fs::write(root.join(filename), LLM_RULES_TEMPLATE)
        .with_context(|| format!("failed to write {filename}"))?;
    println!("Wrote {filename}");
    Ok(())
}

/// Starter conventions written into whichever file [`write_llm_rules`]
/// targets. Deliberately short — a pointer to the real docs, not a
/// duplicate of them.
const LLM_RULES_TEMPLATE: &str = "\
# shacore project conventions

- Depend on the `shacore` facade crate, never `shacore-api`/`shacore-macro`
  directly — macro-generated code relies on paths that only resolve
  through the facade.
- Define routes with `#[shacore::api(method = GET, path = \"/...\")]` on an async fn; don't
  hand-write `.route(...)` calls. Routes are **private by default** (callers must be
  authenticated, see `#[shacore::auth]`); add `public` to let anyone call a route.
- Start `main` with `#[shacore::main]`, and use `#[shacore::model]` on request/response types:
  the app then needs only the `shacore` dependency (no tokio, serde or anyhow).
- Read config from `Context::from_env(...)`, not a hardcoded address —
  `shacore run` relies on this to assign each service its own port.
- See PROJECT_STRUCTURES.md at the workspace root for the two supported
  project shapes (single service, microservices workspace).
";
