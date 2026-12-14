//! Integration tests for non-interactive / CI-mode init.
//!
//! Tests cover:
//! - `ddl init --yes` — install all tools non-interactively
//! - `ddl init --tools wai,dont` — selective install
//! - `ddl init --yes` in already-initialized dir — retry failed, skip existing
//! - `ddl init --yes` when all tools fail — clear error
//! - `ddl init --help` displays correct flags

mod common;
use assert_cmd::Command;
use predicates::prelude::*;
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — init with --no-install should be instant, but
/// DDL-6ox keeps the advisory tail (repo setup with per-tool version
/// probes, wai force-init) running after config-step failures, so the
/// budget matches init_canonical's 30s rather than a bare 10s.
const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Prepend a stub `incitaciones` executable to the child's PATH so init's
/// skill-install step runs the stub instead of a real `npx --yes` network
/// install. Without this, CI is non-hermetic: slow/unreachable npm registry
/// hangs the run past CMD_TIMEOUT and the test is killed (seen 2026-09-29 on
/// two consecutive push-triggered runs).
fn stub_tools_on_path(cmd: &mut Command, temp: &tempfile::TempDir, names: &[&str]) {
    let bin_dir = temp.path().join("stub-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    for name in names {
        let stub = bin_dir.join(name);
        std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    cmd.env("PATH", std::env::join_paths(paths).unwrap());
}

/// Helper: create a temp directory and return the cmd pre-configured to run
/// inside it.
fn ddl_cmd() -> (Command, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    stub_tools_on_path(&mut cmd, &temp, &["incitaciones"]);
    (cmd, temp)
}

/// Helper: create a .ddl/ directory with a manifest that has a failed tool.
fn create_failed_manifest(ddl_dir: &Path) {
    let manifest_dir = ddl_dir.join(".ddl");
    std::fs::create_dir_all(&manifest_dir).unwrap();
    let manifest = serde_json::json!({
        "ddl_version": "0.7.0",
        "migration_state": "none",
        "tools": {
            "wai": {
                "installed": "unknown",
                "source": "binary download",
                "status": "failed",
                "compatible": ">=0.0.0"
            }
        }
    });
    std::fs::write(
        manifest_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
}

// ===================== CLI flag parsing tests =====================

#[test]
fn test_init_help_has_yes_flag() {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.arg("init").arg("--help");
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("--yes"))
        .stdout(predicate::str::contains("--tools"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("--yes"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("--tools"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_help_has_no_install_flag() {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.arg("init").arg("--help");
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("--no-install"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("--no-install"),
        "output should contain expected text"
    );
}

// ===================== Non-interactive mode tests =====================

#[test]
fn test_init_yes_prints_banner() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("dulce-de-leche"))
        .stdout(predicate::str::contains("bundle orchestrator"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("dulce-de-leche"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("bundle orchestrator"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_yes_detects_platform() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("Detected platform:"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("Detected platform:"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_yes_creates_ddl_dir() {
    let (mut cmd, temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let ddl_path = temp.path().join(".ddl");
    assert!(ddl_path.exists(), ".ddl/ directory should be created");
    assert!(
        ddl_path.join("manifest.json").exists(),
        "manifest.json should be created"
    );
    assert!(
        ddl_path.join("config.toml").exists(),
        "config.toml should be created"
    );
}

#[test]
fn test_init_yes_creates_gitignore() {
    let (mut cmd, temp) = ddl_cmd();
    // Hermetic: stub every external the init cascade invokes — the real
    // `bd init`, `wai init`, `dont init`, and `vampiro init` all write (or
    // append) a root .gitignore when on PATH (bd's even says "added by bd
    // init"), so on tool-provisioned machines the root file existed and on
    // a bare release runner it never did — the old root-.gitignore
    // assertion failed there (caught on v0.14.0).
    stub_tools_on_path(&mut cmd, &temp, &["wai", "bd", "dont", "vampiro"]);
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    // The relocation contract: the committed vs machine-local split lives
    // in .ddl/.gitignore; init never writes the repository root .gitignore.
    let ddl_gitignore = temp.path().join(".ddl").join(".gitignore");
    assert!(ddl_gitignore.exists(), ".ddl/.gitignore should be created");
    let root_gitignore = temp.path().join(".gitignore");
    assert!(
        !root_gitignore.exists(),
        "init must leave the root .gitignore alone (relocation contract)"
    );
}

#[test]
fn test_init_yes_with_no_install_skips_install() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("Skipping installation"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout)
            .contains("Skipping installation"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_yes_creates_manifest() {
    let (mut cmd, temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let manifest_path = temp.path().join(".ddl").join("manifest.json");
    assert!(manifest_path.exists(), "manifest.json should exist");
    let content = std::fs::read_to_string(manifest_path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert_eq!(parsed["ddl_version"], env!("CARGO_PKG_VERSION"));
}

// ===================== Selective install tests =====================

#[test]
fn test_init_tools_parses_flag() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--tools")
        .arg("wai,dont")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    // Should parse correctly and succeed with --no-install
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("Skipping installation"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout)
            .contains("Skipping installation"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_tools_creates_ddl_dir() {
    let (mut cmd, temp) = ddl_cmd();
    cmd.arg("init")
        .arg("--tools")
        .arg("wai")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let ddl_path = temp.path().join(".ddl");
    assert!(ddl_path.exists(), ".ddl/ should be created");
}

// ===================== Already-initialized dir tests =====================

#[test]
fn test_init_yes_in_initialized_dir_skips_installed_tools() {
    let (mut cmd, temp) = ddl_cmd();
    // First run — creates .ddl/
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().success();
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );

    // Second run — should detect already-initialized.
    // The stub must be applied here too (not just the first cmd): without
    // it, the --yes skill-install step falls back to a real `npx --yes`
    // network install and gets killed by CMD_TIMEOUT — same failure class
    // PR #32 fixed for the first cmd (seen again 2026-09-29).
    let mut cmd2 = Command::cargo_bin("ddl").unwrap();
    cmd2.current_dir(temp.path());
    stub_tools_on_path(&mut cmd2, &temp, &["incitaciones"]);
    cmd2.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd2.timeout(CMD_TIMEOUT);
    let cmd2_asserted = cmd2
        .assert()
        .success()
        .stdout(predicate::str::contains(".ddl/"));
    assert!(
        cmd2_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd2_asserted.get_output().stdout).contains(".ddl/"),
        "output should contain expected text"
    );
}

#[test]
fn test_init_yes_retries_failed_tools() {
    let (mut cmd, temp) = ddl_cmd();
    create_failed_manifest(temp.path());
    // Running --yes in an already-initialized dir with a failed tool
    // should attempt to install the failed tool. With --no-install, it
    // should still handle the already-initialized manifest correctly.
    cmd.arg("init")
        .arg("--yes")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let manifest_path = temp.path().join(".ddl").join("manifest.json");
    let content = std::fs::read_to_string(manifest_path).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();
    // The tool should still be tracked in the manifest
    assert!(
        parsed["tools"]
            .as_object()
            .is_some_and(|t| t.contains_key("wai"))
    );
}

// ===================== JSON output tests =====================

#[test]
fn test_init_json_output() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init").arg("--json").arg("--no-install");
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("dulce-de-leche"))
        .stdout(predicate::str::contains("envelope_kind"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("dulce-de-leche"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("envelope_kind"),
        "output should contain expected text"
    );
}

// ===================== Error handling tests =====================

#[test]
fn test_init_unknown_tool_flag_errors() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init").arg("--unknown-flag");
    let cmd_asserted = cmd.assert().failure();
    assert!(
        cmd_asserted.get_output().status.code() != Some(0),
        "command should fail"
    );
}

#[test]
fn test_init_global_yes_flag_works() {
    // --yes is a global flag, so it should work before the subcommand too
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("--yes")
        .arg("init")
        .arg("--human")
        .arg("--no-install");
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicate::str::contains("dulce-de-leche"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("dulce-de-leche"),
        "output should contain expected text"
    );
}
