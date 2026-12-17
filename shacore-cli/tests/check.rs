//! End-to-end tests of `shacore check` and the scaffolder, driving the real
//! binary and real `cargo metadata` on throw-away projects.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn shacore(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_shacore"))
        .args(args)
        .current_dir(dir)
        .env("RUST_LOG", "off")
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// Write a service package at `dir` (relative to `root`).
fn package(root: &Path, dir: &str, name: &str, extra_deps: &str) {
    let d = root.join(dir);
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(
        d.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [dependencies]\nshacore = \"0.1\"\n{extra_deps}"
        ),
    )
    .unwrap();
    fs::write(d.join("src/main.rs"), "fn main() {}\n").unwrap();
}

fn workspace(root: &Path, members: &[&str]) {
    let list = members
        .iter()
        .map(|m| format!("\"{m}\""))
        .collect::<Vec<_>>()
        .join(", ");
    fs::write(
        root.join("Cargo.toml"),
        format!("[workspace]\nresolver = \"2\"\nmembers = [{list}]\n"),
    )
    .unwrap();
}

#[test]
fn tier1_single_service_passes() {
    let t = tempfile::tempdir().unwrap();
    package(t.path(), "", "my-app", "");
    let o = shacore(t.path(), &["check"]);
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn tier2_one_directory_per_service_passes() {
    let t = tempfile::tempdir().unwrap();
    workspace(t.path(), &["services/*"]);
    package(t.path(), "services/orders", "orders", "");
    package(t.path(), "services/billing", "billing", "");
    let o = shacore(t.path(), &["check"]);
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn tier3_grouped_services_pass() {
    let t = tempfile::tempdir().unwrap();
    workspace(t.path(), &["services/commerce/*", "services/notifications"]);
    package(t.path(), "services/commerce/orders", "orders", "");
    package(t.path(), "services/commerce/payments", "payments", "");
    package(t.path(), "services/notifications", "notifications", "");
    let o = shacore(t.path(), &["check"]);
    assert!(o.status.success(), "{}", text(&o));
}

#[test]
fn violations_fail_with_the_rule_name() {
    let t = tempfile::tempdir().unwrap();
    workspace(t.path(), &["services/*", "crates/*"]);
    package(t.path(), "services/user_events", "user_events", "");
    package(t.path(), "crates/stray", "stray", "shacore-api = \"0.1\"\n");
    let o = shacore(t.path(), &["check"]);
    assert!(!o.status.success());
    let out = text(&o);
    assert!(out.contains("error[service-name]"), "{out}");
    assert!(out.contains("user-events"), "{out}");
    assert!(out.contains("error[layout]"), "{out}");
    assert!(out.contains("error[facade-only]"), "{out}");
}

#[test]
fn a_fresh_scaffold_passes_its_own_check_and_bad_names_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let o = shacore(t.path(), &["app", "create", "my-shop"]);
    assert!(o.status.success(), "{}", text(&o));
    let app = t.path().join("my-shop");
    let o = shacore(&app, &["check"]);
    assert!(o.status.success(), "{}", text(&o));

    // Growing the app: a second service is added under services/ and the
    // check still passes.
    let o = shacore(&app, &["app", "create", "billing"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = shacore(&app, &["check"]);
    assert!(o.status.success(), "{}", text(&o));

    let o = shacore(t.path(), &["app", "create", "My_Shop"]);
    assert!(!o.status.success());
    assert!(text(&o).contains("my-shop"), "{}", text(&o));
}
