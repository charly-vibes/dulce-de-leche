//! Integration tests for the `ddl migrate` undo path — restoring configs
//! that phase 1 symlinked (relocate-tool-state-into-dot-ddl task 4.9: the
//! symlink farm is deleted, the undo stays).
//!
//! Tests cover:
//! - DDL-0yp: `migrated_tools` detects phase-1 symlinks regardless of
//!   relative/absolute targets and single-file vs directory configs
//! - DDL-6zn.7: `unmigrate_all` (bulk `--undo`) is non-destructive — the
//!   `.ddl/` backing store survives verbatim
//!
//! Rationale: phase-1 layouts are set up by hand now — nothing in ddl
//! creates symlinks anymore, so every fixture builds the farm it restores.

use serial_test::serial;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

use dulce_de_leche::dot_ddl::DdlDir;

/// Helper: create a temp dir with a `.ddl/` directory and return both.
fn setup_ddl_dir() -> (TempDir, DdlDir) {
    let tmp = TempDir::new().expect("create temp dir");
    let ddl_dir = DdlDir::create_at(tmp.path().join(".ddl").as_path()).expect("create .ddl dir");
    (tmp, ddl_dir)
}

/// Helper: change to a temp dir, run a closure, then restore the original CWD.
/// Uses a drop guard to restore CWD even on panic.
/// Needed because `migrated_tools()` constructs paths from CWD-relative LEGACY_CONFIGS.
fn with_cwd(dir: &Path, f: impl FnOnce()) {
    struct CwdGuard(std::path::PathBuf);
    impl Drop for CwdGuard {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }
    let original = std::env::current_dir().expect("read current dir");
    let _guard = CwdGuard(original);
    std::env::set_current_dir(dir).expect("set current dir");
    f();
}

/// Simulate a phase-1 directory migration by hand: the config lives under
/// `.ddl/<dir>/`, the legacy path is a symlink to it. Returns the absolute
/// legacy path — WITHOUT resolving the symlink, the shape `unmigrate_all`
/// reports (its canonicalize runs on the real file after the restore).
fn hand_symlink_dir(
    ddl_dir: &DdlDir,
    dir: &str,
    legacy_name: &str,
    files: &[(&str, &str)],
) -> PathBuf {
    let tool_dir = ddl_dir.tool_path(dir);
    std::fs::create_dir_all(&tool_dir).expect("create .ddl/<dir> dir");
    for (name, content) in files {
        std::fs::write(tool_dir.join(name), content).expect("write config file");
    }
    let legacy = PathBuf::from(legacy_name);
    #[cfg(unix)]
    std::os::unix::fs::symlink(&tool_dir, &legacy).expect("symlink legacy dir");
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(&tool_dir, &legacy).expect("symlink legacy dir");
    std::path::absolute(&legacy).expect("absolute legacy dir")
}

/// Simulate a phase-1 single-file migration by hand: the config lives at
/// `.ddl/<dir>/<legacy-name>`, the legacy path is a symlink to that file.
/// Returns the absolute legacy path without resolving the symlink.
fn hand_symlink_single_file(
    ddl_dir: &DdlDir,
    dir: &str,
    legacy_name: &str,
    content: &str,
) -> PathBuf {
    let tool_dir = ddl_dir.tool_path(dir);
    std::fs::create_dir_all(&tool_dir).expect("create .ddl/<dir> dir");
    std::fs::write(tool_dir.join(legacy_name), content).expect("write config file");
    let legacy = PathBuf::from(legacy_name);
    #[cfg(unix)]
    std::os::unix::fs::symlink(tool_dir.join(legacy_name), &legacy).expect("symlink legacy file");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(tool_dir.join(legacy_name), &legacy)
        .expect("symlink legacy file");
    std::path::absolute(&legacy).expect("absolute legacy file")
}

// ===== DDL-0yp: Normalize migration paths for symlink detection =====

#[test]
#[serial]
fn test_migrated_tools_detects_relative_symlinks() {
    let (tmp, ddl_dir) = setup_ddl_dir();
    let mut detected = false;

    // Change to the temp dir so that CWD-relative LEGACY_CONFIGS paths resolve
    with_cwd(tmp.path(), || {
        // A phase-1 layout by hand: .wai -> .ddl/wai
        hand_symlink_dir(&ddl_dir, "wai", ".wai", &[("config.toml", "key = true")]);

        // Reconstruct DdlDir from the same .ddl/
        let ddl_dir2 = DdlDir::create_at(Path::new(".ddl")).expect("recreate DdlDir");

        // migrated_tools should detect the symlink regardless of relative/absolute
        let migrated = dulce_de_leche::dot_ddl::migrated_tools(&ddl_dir2);
        let wai = migrated.iter().find(|(name, _)| name == "wai");
        detected = wai.is_some();
    });
    assert!(
        detected,
        "migrated_tools should detect wai even with relative symlink target"
    );
}

#[test]
#[serial]
fn test_migrated_tools_detects_single_file_symlinks() {
    let (tmp, ddl_dir) = setup_ddl_dir();
    let mut detected = false;

    with_cwd(tmp.path(), || {
        // A phase-1 single-file layout by hand:
        // .pretender.toml -> .ddl/pretender/.pretender.toml
        hand_symlink_single_file(
            &ddl_dir,
            "pretender",
            ".pretender.toml",
            r#"theme = "dark""#,
        );

        // Reconstruct DdlDir
        let ddl_dir2 = DdlDir::create_at(Path::new(".ddl")).expect("recreate DdlDir");

        // migrated_tools should detect the single-file symlink
        let migrated = dulce_de_leche::dot_ddl::migrated_tools(&ddl_dir2);
        let pretender = migrated.iter().find(|(name, _)| name == "pretender");
        detected = pretender.is_some();
    });
    assert!(
        detected,
        "migrated_tools should detect single-file config symlink"
    );
}

#[test]
fn test_migrated_tools_empty_when_none_migrated() {
    let (_tmp, ddl_dir) = setup_ddl_dir();

    // No legacy configs exist, so nothing should be detected
    let migrated = dulce_de_leche::dot_ddl::migrated_tools(&ddl_dir);
    assert!(
        migrated.is_empty(),
        "no migrated tools should be detected when none exist"
    );
}

// ===== DDL-6zn.7: unmigrate_all (bulk --undo) is non-destructive =====

#[test]
#[serial]
fn test_unmigrate_all_preserves_state_json_verbatim() {
    let (tmp, ddl_dir) = setup_ddl_dir();
    let mut restored_len = 0usize;

    // migrated_tools() resolves LEGACY_CONFIGS relative to CWD
    with_cwd(tmp.path(), || {
        // A phase-1 layout by hand: wai (directory config) and pretender
        // (single-file config)
        let wai_path = hand_symlink_dir(&ddl_dir, "wai", ".wai", &[("config.toml", "key = true")]);
        let pretender_path = hand_symlink_single_file(
            &ddl_dir,
            "pretender",
            ".pretender.toml",
            r#"theme = "light""#,
        );

        // Write a custom state.json into the wai tool dir — this is what
        // unmigrate_all must NOT delete
        let state_path = ddl_dir.tool_path("wai").join("state.json");
        let state_content = r#"{"plugins":["core","flow"],"last_sync":"2026-02-14T10:00:00Z"}"#;
        std::fs::write(&state_path, state_content).expect("write state.json");

        // Run the bulk undo
        let restored = ddl_dir.unmigrate_all().expect("unmigrate_all");
        restored_len = restored.len();
        assert!(restored.contains(&("wai".to_string(), wai_path.clone())));
        assert!(restored.contains(&("pretender".to_string(), pretender_path.clone())));

        // state.json must survive verbatim
        assert!(
            state_path.exists(),
            "state.json should not be deleted by unmigrate_all"
        );
        let content = std::fs::read_to_string(&state_path).expect("read state.json");
        assert_eq!(
            content, state_content,
            "state.json content must be preserved verbatim"
        );

        // Legacy configs restored correctly
        assert!(wai_path.is_dir(), "wai legacy dir restored");
        assert!(pretender_path.is_file(), "pretender legacy file restored");
    });
    assert_eq!(restored_len, 2, "both tools should be restored");
}

#[test]
#[serial]
fn test_unmigrate_all_skips_state_json_when_restoring() {
    let (tmp, ddl_dir) = setup_ddl_dir();
    let mut restored_len = 0usize;

    with_cwd(tmp.path(), || {
        // A phase-1 layout by hand; the legacy dir's state.json was
        // symlinked in, so the restore must copy the UPDATED .ddl side.
        let wai_path = hand_symlink_dir(
            &ddl_dir,
            "wai",
            ".wai",
            &[
                ("config.toml", "key = true"),
                ("state.json", r#"{"plugins":["core"]}"#),
            ],
        );

        // Overwrite state.json in the .ddl side to simulate an update since migration
        let state_path = ddl_dir.tool_path("wai").join("state.json");
        let updated = r#"{"plugins":["core","flow"]}"#;
        std::fs::write(&state_path, updated).expect("update state.json in .ddl side");

        let restored = ddl_dir.unmigrate_all().expect("unmigrate_all");
        restored_len = restored.len();

        // The .ddl side must still hold its copy — unmigrate_all only restores
        // the symlink, it does not touch the backing store.
        assert!(
            state_path.exists(),
            "state.json in .ddl/<tool>/ must survive unmigrate_all"
        );
        let content = std::fs::read_to_string(&state_path).expect("read state.json");
        assert_eq!(content, updated, "state.json unchanged in .ddl side");

        // Legacy dir restored with its updated content (via copy restore)
        let legacy_state = wai_path.join("state.json");
        let legacy_content =
            std::fs::read_to_string(&legacy_state).expect("read legacy state.json");
        assert_eq!(
            legacy_content, updated,
            "legacy path sees updated state.json"
        );
    });
    assert_eq!(restored_len, 1);
}
