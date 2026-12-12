//! Integration tests for the help-snapshot drift gate (DDL-c0a9.18,
//! EGRP G11 / FM-05): generation idempotency in a fixture checkout,
//! fresh/stale/missing verdicts through the real CLI, the hook-exact
//! index-over-HEAD read, and config-only arming of the pre-commit entry.

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

const SNAP_REL: &str = "docs/snapshots/ddl-help.txt";
const STALE_MSG: &str = "help snapshot stale — run ddl gates help-snapshot --update";
const MISSING_MSG: &str = "help snapshot missing — run ddl gates help-snapshot --update";
const FRESH_MSG: &str = "help snapshot fresh";

/// Single unwrap site for fixture steps: failures panic with context.
fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    r.expect("fixture step failed")
}

fn ddl_cmd(temp: &tempfile::TempDir) -> Command {
    let mut cmd = Command::cargo_bin("ddl").expect("ddl binary builds");
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    cmd.timeout(CMD_TIMEOUT);
    cmd
}

/// git in the fixture, with a forced empty local hooks dir so a host
/// global `core.hooksPath` can never fire inside the fixture commit.
fn git(root: &Path, args: &[&str]) {
    ok(std::fs::create_dir_all(root.join(".githooks")));
    let out = std::process::Command::new("git")
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            root.join(".githooks").display()
        ))
        // Hermetic commit identity: CI runners carry no global git config
        // (the host machine's identity must never leak into fixtures).
        .arg("-c")
        .arg("user.name=ddl-help-snapshot-test")
        .arg("-c")
        .arg("user.email=ddl-help-snapshot-test@localhost")
        .args(args)
        .current_dir(root)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn commit_all(root: &Path, msg: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", msg]);
}

/// A minimal committed fixture checkout — the snapshot the gate diffs
/// against lives in THIS repo, not the test crate's own tree.
fn fixture_repo() -> tempfile::TempDir {
    let temp = ok(tempfile::tempdir());
    git(temp.path(), &["init", "-q"]);
    ok(std::fs::write(temp.path().join("README.md"), "fixture\n"));
    commit_all(temp.path(), "init");
    temp
}

fn update_snapshot(temp: &tempfile::TempDir) {
    ddl_cmd(temp)
        .args(["--human", "gates", "help-snapshot", "--update"])
        .assert()
        .success();
}

/// Run the gate in `temp` expecting success with the fresh message.
fn gate_fresh(temp: &tempfile::TempDir) {
    let stdout = ddl_cmd(temp)
        .args(["--human", "gates", "help-snapshot"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert!(
        String::from_utf8_lossy(&stdout).contains(FRESH_MSG),
        "expected the fresh pass line in gate output"
    );
}

/// Run the gate in `temp` expecting failure naming the fix `message`.
fn gate_fail(temp: &tempfile::TempDir, message: &str) {
    let stdout = ddl_cmd(temp)
        .args(["--human", "gates", "help-snapshot"])
        .assert()
        .failure()
        .get_output()
        .stdout
        .clone();
    assert!(
        String::from_utf8_lossy(&stdout).contains(message),
        "expected `{message}` in gate output"
    );
}

fn snapshot_text(root: &Path) -> String {
    ok(std::fs::read_to_string(root.join(SNAP_REL)))
}

/// Generation writes the header plus one section per command; a second
/// generation is byte-equal (FM-05 idempotency).
#[test]
fn update_writes_deterministic_snapshot() {
    let temp = fixture_repo();
    let root = temp.path();

    update_snapshot(&temp);
    let first = snapshot_text(root);
    assert!(first.starts_with("# ddl --help snapshot"), "header");
    assert!(first.contains("$ ddl --help"), "root section");
    assert!(
        first.contains("$ ddl gates help-snapshot --help"),
        "every subcommand section, including the new one"
    );

    update_snapshot(&temp);
    assert_eq!(snapshot_text(root), first, "generation must be identical");
}

/// The gate judges the snapshot the commit will carry — the index
/// version when staged, the HEAD version once committed. The JSON
/// envelope carries verdict + ok with no nulls.
#[test]
fn gate_passes_when_snapshot_is_staged_or_committed() {
    let temp = fixture_repo();

    update_snapshot(&temp);
    git(temp.path(), &["add", SNAP_REL]);
    gate_fresh(&temp);

    commit_all(temp.path(), "snapshot");
    gate_fresh(&temp);

    let doc: serde_json::Value = ok(serde_json::from_slice(
        &ddl_cmd(&temp)
            .args(["gates", "help-snapshot", "--json"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    ));
    assert_eq!(doc["data"]["verdict"], "fresh");
    assert_eq!(doc["data"]["ok"], true);
}

#[test]
fn gate_blocks_when_snapshot_is_missing() {
    let temp = fixture_repo();
    gate_fail(&temp, MISSING_MSG);
    assert!(
        !temp.path().join(SNAP_REL).exists(),
        "the gate must never write the snapshot"
    );
}

/// After committing a fresh snapshot, editing the snapshot text simulates
/// an ArgGroup change: the gate must fail on the staged blob and again on
/// the committed one — hook-exact, never a working-tree peek.
#[test]
fn gate_blocks_drifted_snapshot_in_stage_and_commit() {
    let temp = fixture_repo();
    let root = temp.path();

    update_snapshot(&temp);
    commit_all(root, "snapshot");
    let drifted = snapshot_text(root).replacen("Usage:", "UsageChanged:", 1);
    assert_ne!(drifted, snapshot_text(root), "edit must change the text");
    ok(std::fs::write(root.join(SNAP_REL), drifted));

    git(root, &["add", SNAP_REL]);
    gate_fail(&temp, STALE_MSG);

    commit_all(root, "drifted snapshot");
    gate_fail(&temp, STALE_MSG);
}

#[test]
fn stale_verdict_reaches_the_json_envelope() {
    let temp = fixture_repo();
    update_snapshot(&temp);
    commit_all(temp.path(), "snapshot");
    ok(std::fs::write(
        temp.path().join(SNAP_REL),
        "drifted content\n",
    ));
    git(temp.path(), &["add", SNAP_REL]);
    let doc: serde_json::Value = ok(serde_json::from_slice(
        &ddl_cmd(&temp)
            .args(["gates", "help-snapshot", "--json"])
            .assert()
            .failure()
            .get_output()
            .stdout
            .clone(),
    ));
    assert_eq!(doc["data"]["verdict"], "stale");
    assert_eq!(doc["data"]["ok"], false);
}

#[test]
fn regenerate_fix_restores_a_fresh_state() {
    let temp = fixture_repo();
    update_snapshot(&temp);
    commit_all(temp.path(), "snapshot");
    ok(std::fs::write(
        temp.path().join(SNAP_REL),
        "drifted content\n",
    ));
    git(temp.path(), &["add", SNAP_REL]);
    gate_fail(&temp, STALE_MSG);

    // The fix the drift message names is real: --update rewrites the file
    // with the canonical dump, not the drifted text.
    update_snapshot(&temp);
    assert_ne!(
        snapshot_text(temp.path()),
        "drifted content\n",
        "--update must regenerate, not keep the drifted text"
    );
    git(temp.path(), &["add", SNAP_REL]);
    gate_fresh(&temp);
}

/// A `.ddl/config.toml` `gates.help_snapshot` override arms the
/// pre-commit entry; without config the entry stays omitted while the
/// canonical template keeps its commented-out mention.
#[test]
fn init_gates_arms_help_snapshot_only_via_config() {
    let temp = fixture_repo();
    ok(std::fs::create_dir_all(temp.path().join(".ddl")));
    ok(std::fs::write(
        temp.path().join(".ddl/config.toml"),
        "[gates]\nhelp_snapshot = \"ddl gates help-snapshot\"\n",
    ));
    ddl_cmd(&temp)
        .args(["--human", "init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
    let yml = ok(std::fs::read_to_string(temp.path().join("lefthook.yml")));
    assert!(
        yml.contains("ddl-help-snapshot:"),
        "armed config must wire the entry:\n{yml}"
    );
    assert!(yml.contains("run: ddl gates help-snapshot"));

    let bare = fixture_repo();
    ddl_cmd(&bare)
        .args(["--human", "init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
    let yml = ok(std::fs::read_to_string(bare.path().join("lefthook.yml")));
    assert!(
        !yml.contains("ddl-help-snapshot"),
        "empty default must omit the entry:\n{yml}"
    );
    assert!(yml.contains("gates.help_snapshot"));
}
