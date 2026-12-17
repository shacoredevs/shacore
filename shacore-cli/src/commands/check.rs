//! `shacore check`: verifies that an application follows the layout rules
//! of `SHACORE_APP_STRUCTURE.md`.
//!
//! The source of truth is Cargo itself: the command runs
//! `cargo metadata --no-deps` and analyses the workspace packages, so it
//! understands globs in `members`, path overrides and everything else Cargo
//! does, without a second manifest format of its own.
//!
//! What is a *service*? A workspace package that has a binary target and
//! depends on any shacore crate, or that opts in explicitly with
//! `[package.metadata.shacore] service = "<name>"`. The service name is that
//! metadata value when present, otherwise the package name.
//!
//! The analysis (`analyze`) is a pure function over the metadata JSON so
//! it can be tested without running Cargo.

use anyhow::{bail, Context as _};
use serde_json::Value;
use shacore_core::naming::{is_valid_service_name, suggest_service_name};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Crates an application must reach only through the `shacore` facade.
const FACADE_ONLY: &[&str] = &["shacore-api", "shacore-macro", "shacore-core"];

/// How serious a [`Finding`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The layout breaks a rule; `shacore check` fails.
    Error,
    /// Worth fixing, but does not fail the check.
    Warning,
}

/// One problem found in the application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Error or warning.
    pub severity: Severity,
    /// Stable rule identifier, documented in `SHACORE_APP_STRUCTURE.md`.
    pub rule: &'static str,
    /// Human-readable explanation, including how to fix it.
    pub message: String,
}

impl Finding {
    fn error(rule: &'static str, message: String) -> Self {
        Self {
            severity: Severity::Error,
            rule,
            message,
        }
    }
    fn warn(rule: &'static str, message: String) -> Self {
        Self {
            severity: Severity::Warning,
            rule,
            message,
        }
    }
}

/// A discovered service.
struct Service {
    name: String,
    package: String,
    /// Directory relative to the application root, with `/` separators
    /// (`""` for the root itself).
    rel_dir: String,
}

/// Run `shacore check [path]`.
pub fn run(path: Option<&Path>) -> anyhow::Result<()> {
    let dir = path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let manifest = dir.join("Cargo.toml");
    let out = Command::new("cargo")
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .context("failed to run `cargo metadata` (is cargo installed?)")?;
    if !out.status.success() {
        bail!(
            "`cargo metadata` failed for {}:\n{}",
            manifest.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let meta: Value = serde_json::from_slice(&out.stdout).context("unreadable cargo metadata")?;

    let findings = analyze(&meta);
    let (mut errors, mut warnings) = (0, 0);
    for f in &findings {
        match f.severity {
            Severity::Error => {
                errors += 1;
                eprintln!("error[{}]: {}", f.rule, f.message);
            }
            Severity::Warning => {
                warnings += 1;
                eprintln!("warning[{}]: {}", f.rule, f.message);
            }
        }
    }
    if errors > 0 {
        bail!("{errors} error(s), {warnings} warning(s): the app does not follow SHACORE_APP_STRUCTURE.md");
    }
    println!("ok: layout follows SHACORE_APP_STRUCTURE.md ({warnings} warning(s))");
    Ok(())
}

/// Analyse `cargo metadata --no-deps` output against the structure rules.
pub fn analyze(meta: &Value) -> Vec<Finding> {
    let mut findings = Vec::new();
    let root = meta["workspace_root"].as_str().unwrap_or("");
    let members: Vec<&str> = meta["workspace_members"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut services: Vec<Service> = Vec::new();

    for pkg in meta["packages"].as_array().into_iter().flatten() {
        // `workspace_members` ids and package ids use the same strings.
        if !members.is_empty() && !pkg["id"].as_str().is_some_and(|id| members.contains(&id)) {
            continue;
        }
        let pname = pkg["name"].as_str().unwrap_or("?");
        let deps: Vec<&str> = pkg["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| d["name"].as_str())
            .collect();
        let explicit = pkg["metadata"]["shacore"]["service"].as_str();
        let has_bin = pkg["targets"].as_array().into_iter().flatten().any(|t| {
            t["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "bin"))
        });
        let uses_shacore = deps
            .iter()
            .any(|d| *d == "shacore" || d.starts_with("shacore-"));
        let is_service = explicit.is_some() || (has_bin && uses_shacore);

        // facade-only applies to every package of the app, library or not.
        for bad in FACADE_ONLY {
            if deps.contains(bad) {
                findings.push(Finding::error(
                    "facade-only",
                    format!(
                        "package `{pname}` depends on `{bad}` directly; depend on the `shacore` \
                         facade instead (its macros generate code that only resolves through it)"
                    ),
                ));
            }
        }

        if !is_service {
            continue;
        }

        let name = explicit.unwrap_or(pname).to_string();
        let manifest = pkg["manifest_path"].as_str().unwrap_or("");
        let dir = Path::new(manifest).parent().unwrap_or(Path::new(""));
        let rel = dir
            .strip_prefix(root)
            .unwrap_or(dir)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        services.push(Service {
            name,
            package: pname.to_string(),
            rel_dir: rel,
        });
    }

    if services.is_empty() {
        findings.push(Finding::warn(
            "no-services",
            "no service found: a service is a binary package that depends on `shacore`".into(),
        ));
        return findings;
    }

    // service-name
    for s in &services {
        if !is_valid_service_name(&s.name) {
            let hint = suggest_service_name(&s.name)
                .map(|n| format!(" (did you mean `{n}`?)"))
                .unwrap_or_default();
            findings.push(Finding::error(
                "service-name",
                format!(
                    "service `{}` (package `{}`) is not a valid name: use lowercase letters, \
                     digits and single hyphens, starting with a letter{hint}. Set \
                     `[package.metadata.shacore] service = \"...\"` to name it independently of \
                     the package",
                    s.name, s.package
                ),
            ));
        }
    }

    // duplicate-service
    let mut seen: BTreeMap<&str, &Service> = BTreeMap::new();
    for s in &services {
        if let Some(first) = seen.insert(&s.name, s) {
            findings.push(Finding::error(
                "duplicate-service",
                format!(
                    "service name `{}` is used by both package `{}` and package `{}`",
                    s.name, first.package, s.package
                ),
            ));
        }
    }

    // nested-service
    for a in &services {
        for b in &services {
            if std::ptr::eq(a, b) {
                continue;
            }
            let inside = a.rel_dir.is_empty() && !b.rel_dir.is_empty()
                || !a.rel_dir.is_empty() && b.rel_dir.starts_with(&format!("{}/", a.rel_dir));
            if inside {
                findings.push(Finding::error(
                    "nested-service",
                    format!(
                        "service `{}` lives inside the directory of service `{}`; services cannot \
                         be nested (group related services in a plain directory instead)",
                        b.name, a.name
                    ),
                ));
            }
        }
    }

    // layout + dir-name
    let multiple = services.len() > 1;
    for s in &services {
        let parts: Vec<&str> = if s.rel_dir.is_empty() {
            vec![]
        } else {
            s.rel_dir.split('/').collect()
        };
        match parts.as_slice() {
            [] => {
                if multiple {
                    findings.push(Finding::error(
                        "layout",
                        format!(
                            "service `{}` is at the application root but the app has {} services; \
                             move each service to `services/<name>/`",
                            s.name,
                            services.len()
                        ),
                    ));
                }
            }
            ["services", dir] => dir_name_check(s, dir, &mut findings),
            ["services", group, dir] => {
                if !is_valid_service_name(group) {
                    findings.push(Finding::error(
                        "layout",
                        format!(
                            "group directory `{group}` of service `{}` must be a valid name \
                             (lowercase letters, digits, single hyphens)",
                            s.name
                        ),
                    ));
                }
                dir_name_check(s, dir, &mut findings);
            }
            _ => findings.push(Finding::error(
                "layout",
                format!(
                    "service `{}` is at `{}`; services belong at `services/<name>/` or, in a \
                     grouped app, `services/<group>/<name>/` (or at the root if it is the only one)",
                    s.name, s.rel_dir
                ),
            )),
        }
    }

    findings
}

fn dir_name_check(s: &Service, dir: &str, findings: &mut Vec<Finding>) {
    if dir != s.name {
        findings.push(Finding::warn(
            "dir-name",
            format!(
                "service `{}` is in directory `{dir}`; name the directory after the service",
                s.name
            ),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `(name, dir_rel_to_root, deps, has_bin, service_override)`
    type Pkg<'a> = (&'a str, &'a str, &'a [&'a str], bool, Option<&'a str>);

    /// Build metadata JSON for packages `(name, dir_rel_to_root, deps, bin, service_override)`.
    fn meta(pkgs: &[Pkg]) -> Value {
        let root = "/app";
        let packages: Vec<Value> = pkgs
            .iter()
            .map(|(name, dir, deps, bin, svc)| {
                let path = if dir.is_empty() {
                    format!("{root}/Cargo.toml")
                } else {
                    format!("{root}/{dir}/Cargo.toml")
                };
                json!({
                    "name": name,
                    "id": format!("{name} 0.1.0 (path+file://{path})"),
                    "manifest_path": path,
                    "dependencies": deps.iter().map(|d| json!({"name": d})).collect::<Vec<_>>(),
                    "targets": [{"kind": [if *bin {"bin"} else {"lib"}]}],
                    "metadata": svc.map(|s| json!({"shacore": {"service": s}})).unwrap_or(Value::Null),
                })
            })
            .collect();
        let ids: Vec<Value> = packages.iter().map(|p| p["id"].clone()).collect();
        json!({"workspace_root": root, "workspace_members": ids, "packages": packages})
    }

    fn rules(f: &[Finding], sev: Severity) -> Vec<&'static str> {
        f.iter()
            .filter(|f| f.severity == sev)
            .map(|f| f.rule)
            .collect()
    }

    #[test]
    fn tier1_single_service_at_the_root_is_clean() {
        let m = meta(&[("my-app", "", &["shacore", "tokio"], true, None)]);
        assert!(analyze(&m).is_empty(), "{:?}", analyze(&m));
    }

    #[test]
    fn tier2_one_directory_per_service_is_clean() {
        let m = meta(&[
            ("orders", "services/orders", &["shacore"], true, None),
            ("billing", "services/billing", &["shacore"], true, None),
            ("shared-types", "shared/types", &["serde"], false, None),
        ]);
        assert!(analyze(&m).is_empty(), "{:?}", analyze(&m));
    }

    #[test]
    fn tier3_grouped_services_are_clean() {
        let m = meta(&[
            (
                "orders",
                "services/commerce/orders",
                &["shacore"],
                true,
                None,
            ),
            (
                "payments",
                "services/commerce/payments",
                &["shacore"],
                true,
                None,
            ),
            ("users", "services/identity/users", &["shacore"], true, None),
            (
                "notifications",
                "services/notifications",
                &["shacore"],
                true,
                None,
            ),
        ]);
        assert!(analyze(&m).is_empty(), "{:?}", analyze(&m));
    }

    #[test]
    fn invalid_names_get_a_suggestion_and_the_override_is_honoured() {
        let m = meta(&[("user_events", "", &["shacore"], true, None)]);
        let f = analyze(&m);
        assert_eq!(rules(&f, Severity::Error), ["service-name"]);
        assert!(f[0].message.contains("user-events"), "{}", f[0].message);

        let m = meta(&[("user_events", "", &["shacore"], true, Some("user-events"))]);
        assert!(analyze(&m).is_empty());
    }

    #[test]
    fn duplicates_are_rejected() {
        let m = meta(&[
            ("a1", "services/a", &["shacore"], true, Some("same")),
            ("a2", "services/b", &["shacore"], true, Some("same")),
        ]);
        let f = analyze(&m);
        assert!(rules(&f, Severity::Error).contains(&"duplicate-service"));
    }

    #[test]
    fn nested_services_are_rejected() {
        let m = meta(&[
            ("outer", "services/outer", &["shacore"], true, None),
            ("inner", "services/outer/inner", &["shacore"], true, None),
        ]);
        let f = analyze(&m);
        assert!(rules(&f, Severity::Error).contains(&"nested-service"));
    }

    #[test]
    fn a_root_service_next_to_others_is_a_layout_error() {
        let m = meta(&[
            ("root-svc", "", &["shacore"], true, None),
            ("other", "services/other", &["shacore"], true, None),
        ]);
        let f = analyze(&m);
        let errs = rules(&f, Severity::Error);
        assert!(errs.contains(&"layout"), "{errs:?}");
        assert!(errs.contains(&"nested-service"), "{errs:?}");
    }

    #[test]
    fn stray_locations_and_deep_nesting_are_layout_errors() {
        for dir in ["crates/orders", "services/a/b/orders", "orders"] {
            let m = meta(&[
                ("orders", dir, &["shacore"], true, None),
                ("other", "services/other", &["shacore"], true, None),
            ]);
            assert!(
                rules(&analyze(&m), Severity::Error).contains(&"layout"),
                "{dir}"
            );
        }
    }

    #[test]
    fn directory_should_match_the_service_name() {
        let m = meta(&[("orders", "services/order-svc", &["shacore"], true, None)]);
        let f = analyze(&m);
        assert!(rules(&f, Severity::Error).is_empty());
        assert_eq!(rules(&f, Severity::Warning), ["dir-name"]);
    }

    #[test]
    fn internal_crates_must_come_through_the_facade() {
        let m = meta(&[
            (
                "orders",
                "services/orders",
                &["shacore", "shacore-api"],
                true,
                None,
            ),
            ("lib", "shared/lib", &["shacore-macro"], false, None),
        ]);
        let f = analyze(&m);
        assert_eq!(
            rules(&f, Severity::Error)
                .iter()
                .filter(|r| **r == "facade-only")
                .count(),
            2
        );
    }

    #[test]
    fn an_app_without_services_only_warns() {
        let m = meta(&[("lib", "", &["serde"], false, None)]);
        let f = analyze(&m);
        assert_eq!(rules(&f, Severity::Warning), ["no-services"]);
        assert!(rules(&f, Severity::Error).is_empty());
    }
}
