//! Integration tests for the `ddl migrate` command (DDL-6zn.7 + task 4.9).
//!
//! Purpose: `--undo` must clear all manifest residue (`migration_state`
//! back to `none`) and restore configs that phase 1 symlinked, so users
//! can then relocate natively — the forward path no longer creates
//! symlinks (relocate-tool-state-into-dot-ddl REMOVED requirement).
//!
//! Responsibilities: undo residue clearing, phase-1 layout restore, and
//! the no-symlink invariant of the restore. The relocation scenarios live
//! in `tests/migrate_relocate.rs`.
//!
//! Rationale: the two forward-migration tests that pinned the phase-1
//! symlink farm were deleted with the farm (task 4.9); the undo tests
//! hand-build the phase-1 layouts they restore.
mod common;

use assert_cmd::Command;
use std::time::Duration;

/// Timeout for each test.
const CMD_TIMEOUT: Duration = Duration::from_secs(10);

/// Helper: a `ddl` command rooted at a fresh temp dir with a `.ddl/` manifest.
fn ddl_cmd() -> (Command, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let manifest_dir = temp.path().join(".ddl");
    std::fs::create_dir_all(&manifest_dir).unwrap();
    let manifest = serde_json::json!({
        "ddl_version": "0.7.0",
        "migration_state": "none",
        "tools": {}
    });
    std::fs::write(
        manifest_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    cmd.timeout(CMD_TIMEOUT);
    (cmd, temp)
}

// ===== gh#30 residue: --undo must clear manifest migration_state =====

#[test]
fn test_migrate_undo_resets_migration_state_in_manifest() {
    let (mut cmd, temp) = ddl_cmd();

    // Simulate a migrated repo: .ddl/wai holds the config, .wai is the symlink
    let tool_dir = temp.path().join(".ddl/wai");
    std::fs::create_dir_all(&tool_dir).unwrap();
    std::fs::write(tool_dir.join("config.toml"), "key = true").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(".ddl/wai", temp.path().join(".wai")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(".ddl/wai", temp.path().join(".wai")).unwrap();

    let manifest_path = temp.path().join(".ddl/manifest.json");
    let manifest = serde_json::json!({
        "ddl_version": "0.7.0",
        "migration_state": "phase1",
        "tools": {}
    });
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();

    cmd.arg("migrate").arg("--undo");
    cmd.assert().success();

    // Residue check: migration_state must be back to none
    let after = std::fs::read_to_string(&manifest_path).unwrap();
    assert!(
        after.contains("\"none\""),
        "migration_state must reset to none after --undo, got: {after}"
    );
    assert!(
        !after.contains("phase1"),
        "no phase1 residue may remain in the manifest, got: {after}"
    );

    // And the legacy config is a real dir again
    assert!(temp.path().join(".wai/config.toml").exists());
}

// ===== relocation era (relocate-tool-state-into-dot-ddl 4.9): --undo
// restores configs that phase 1 symlinked, so users can then relocate
// natively. The forward path no longer creates symlinks. =====

/// A phase-1 migrated repo (`.ddl/wai/` holds the config, `.wai` is the
/// symlink) restores to a real legacy dir on `ddl migrate --undo`, and the
/// undo leaves no symlink behind.
#[test]
fn undo_restores_phase1_symlinked_configs_without_symlinks() {
    let (mut cmd, temp) = ddl_cmd();

    // A phase-1 layout, set up by hand (the farm no longer builds it):
    // real config under .ddl/wai/, symlink at the legacy path.
    let tool_dir = temp.path().join(".ddl/wai");
    std::fs::create_dir_all(&tool_dir).unwrap();
    std::fs::write(tool_dir.join("config.toml"), "key = true").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(".ddl/wai", temp.path().join(".wai")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(".ddl/wai", temp.path().join(".wai")).unwrap();

    cmd.arg("migrate").arg("--undo");
    cmd.assert().success();

    // The legacy path is a real directory with the config in it again.
    let legacy = temp.path().join(".wai");
    assert!(
        legacy.is_dir() && legacy.join("config.toml").is_file(),
        "--undo must restore the phase-1 symlink as a real config dir"
    );
    let meta = std::fs::symlink_metadata(&legacy).unwrap();
    assert!(
        !meta.file_type().is_symlink(),
        ".wai must not stay a symlink after --undo"
    );
    // Backing store left untouched (DDL-6zn.7 copy-back contract).
    assert!(
        tool_dir.join("config.toml").is_file(),
        "the .ddl/wai backing store must stay for lossless re-linking"
    );
}
