//! dulce-de-leche#154: `ddl doctor` raises notifications when architecture
//! enforcement needs change — tiered mode, undeclared boundaries, missing
//! layout, stale pins — and stays silent when enforcement is live.

mod common;

use assert_cmd::Command;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command as StdCommand;

fn git(dir: &Path, args: &[&str]) {
    let out = StdCommand::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn ddl_cmd() -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd
}

fn fixture(pretender_toml: &str, pins: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init"]);
    let ddl = root.join(".ddl");
    std::fs::create_dir_all(&ddl).unwrap();
    std::fs::write(
        ddl.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "ddl_version": "0.3.0",
            "migration_state": "none",
            "tools": {},
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(root.join("pretender.toml"), pretender_toml).unwrap();
    if let Some(pins) = pins {
        std::fs::write(root.join("versions.ddl.toml"), pins).unwrap();
    }
    dir
}

/// Enforcement items from a `ddl doctor --json` run in `dir`.
fn enforcement_items(dir: &Path) -> Vec<String> {
    let out = ddl_cmd()
        .arg("doctor")
        .arg("--json")
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "doctor failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let value: Value = serde_json::from_str(stdout.trim()).expect("doctor --json must emit JSON");
    // Repo checks render flat: {"check": id, "detail", "fix", "level"}.
    let checks = value
        .pointer("/data/repo/checks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    checks
        .iter()
        .filter(|c| c["check"].as_str() == Some("ddl.repo.enforcement"))
        // Genesis renders an empty result as a pass entry ("no issues
        // found") — that is silence, not a notification.
        .filter(|c| c["level"].as_str() != Some("pass"))
        .map(|c| {
            format!(
                "{} | fix: {}",
                c["detail"].as_str().unwrap_or_default(),
                c["fix"].as_str().unwrap_or_default()
            )
        })
        .collect()
}

const FULLY_ENFORCED: &str = "\
[pretender]
mode = \"gate\"

[[boundaries]]
from = \"src/features/*\"
may_use = [\"src/core/**\"]
";

#[test]
fn tiered_mode_without_boundaries_and_stale_pins_raises_notifications() {
    let dir = fixture(
        "[pretender]\nmode = \"tiered\"\n",
        Some("testaruda = \"0.5.11\"\npretender = \"0.12.0\"\n"),
    );
    let items = enforcement_items(dir.path());
    let joined = items.join("\n");
    assert!(joined.contains("boundary enforcement inactive"), "{joined}");
    assert!(joined.contains("`tiered`"), "{joined}");
    assert!(joined.contains("no [[boundaries]] table"), "{joined}");
    assert!(
        joined.contains("pins predate boundary enforcement"),
        "{joined}"
    );
    assert!(
        joined.contains("pretender 0.12.0 (enforcement needs 0.15.0)"),
        "{joined}"
    );
    assert!(
        joined.contains("testaruda 0.5.11 (enforcement needs 0.5.12)"),
        "{joined}"
    );
}

#[test]
fn fully_enforced_repo_is_silent() {
    let dir = fixture(FULLY_ENFORCED, Some("pretender = \"0.15.0\"\n"));
    std::fs::create_dir_all(dir.path().join("src/features")).unwrap();
    std::fs::create_dir_all(dir.path().join("src/core")).unwrap();
    assert!(
        enforcement_items(dir.path()).is_empty(),
        "a live setup must not raise notifications"
    );
}

#[test]
fn boundaries_without_layout_raises_scaffold_notification() {
    let dir = fixture(FULLY_ENFORCED, None);
    let items = enforcement_items(dir.path());
    let joined = items.join("\n");
    assert!(
        joined.contains("features/core layout is missing"),
        "{joined}"
    );
    assert!(
        !joined.contains("boundary enforcement inactive"),
        "{joined}"
    );
}

#[test]
fn malformed_pretender_toml_raises_and_names_the_refusal() {
    let dir = fixture("[pretender\nmode = \"tiered\"\n", None);
    let items = enforcement_items(dir.path());
    let joined = items.join("\n");
    assert!(joined.contains("malformed"), "{joined}");
    assert!(joined.contains("refuses to overwrite"), "{joined}");
}
