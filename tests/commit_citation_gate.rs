//! Integration tests for the standalone commit-citation gate (DDL-c0a9.1).
//!
//! `ddl gates commit-citation <msg-file>` emulates the git commit-msg hook
//! invocation ({1} = message file): a temp repo with a `.beads/issues.jsonl`
//! fixture must reject `feat: x` (exit 1) and accept `feat(DDL-xxxx): x`.
//! `--json` emits the standard gate envelope (info on stdout for pass,
//! error on stderr for fail, so stdout keeps exactly one JSON document).

mod common;
use assert_cmd::Command;
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — the gate is a single file read plus one scan.
const CMD_TIMEOUT: Duration = Duration::from_secs(20);

/// Unwrap a Result with a labelled panic instead of `.unwrap()`.
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|e| panic!("{what} failed: {e}"))
}

/// Unwrap an Option with a labelled panic instead of `.expect()`.
fn some<T>(value: Option<T>, what: &str) -> T {
    value.unwrap_or_else(|| panic!("{what} missing"))
}

/// A temp git repo whose tracked beads store knows DDL-c0a9 (open),
/// DDL-q3ci (closed) and a foreign GT-abc123 import.
fn gate_repo() -> (Command, tempfile::TempDir) {
    let temp = ok(tempfile::tempdir(), "tempdir");
    let repo = temp.path().join("repo");
    ok(std::fs::create_dir_all(repo.join(".beads")), "mkdir .beads");
    write_beads_store(&repo);
    let git_init = ok(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo)
            .status(),
        "spawn git init",
    );
    assert!(git_init.success(), "git init failed in {}", repo.display());
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(&repo).timeout(CMD_TIMEOUT);
    (cmd, temp)
}

/// Write the fixture `.beads/issues.jsonl` the gate verifies citations against.
fn write_beads_store(repo: &Path) {
    ok(
        std::fs::write(
            repo.join(".beads/issues.jsonl"),
            concat!(
                r#"{"_type":"issue","id":"DDL-c0a9","title":"EGRP epic","status":"open"}"#,
                "\n",
                r#"{"_type":"issue","id":"DDL-q3ci","title":"contract bundle channel","status":"closed"}"#,
                "\n",
                r#"{"_type":"issue","id":"GT-abc123","title":"foreign-imported ticket","status":"open"}"#,
                "\n",
            ),
        ),
        "write issues.jsonl",
    );
}

/// Write the commit message file git would pass as {1}.
fn msg_file(dir: &Path, content: &str) -> String {
    let path = dir.join("COMMIT_EDITMSG");
    ok(std::fs::write(&path, content), "write commit msg");
    path.display().to_string()
}

#[test]
fn hook_invocation_rejects_feat_without_citation() {
    let (mut cmd, temp) = gate_repo();
    let msg = msg_file(temp.path(), "feat: x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str()])
        .assert()
        .failure()
        .get_output()
        .clone();
    assert_eq!(out.status.code(), Some(1), "the gate exits 1 on FAIL");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(stderr.contains("no known ticket id"), "stderr: {stderr}");
    assert!(stderr.contains("Refs"), "stderr lists the forms: {stderr}");
}

#[test]
fn hook_invocation_accepts_scoped_citation() {
    let (mut cmd, temp) = gate_repo();
    let msg = msg_file(temp.path(), "feat(DDL-c0a9): x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str()])
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(stdout.contains("DDL-c0a9"), "stdout: {stdout}");
}

/// The bug layout of DDL-3jm9.1: a tracked legacy store plus an EMPTY
/// `.ddl/beads/` directory must still resolve to the legacy store.
#[test]
fn empty_relocated_dir_does_not_shadow_legacy_store() {
    let (mut cmd, temp) = gate_repo();
    let repo = temp.path().join("repo");
    ok(
        std::fs::create_dir_all(repo.join(".ddl/beads")),
        "mkdir empty .ddl/beads",
    );
    // A known id still cites against the legacy store.
    let msg = msg_file(temp.path(), "feat(DDL-c0a9): x\n");
    cmd.args(["gates", "commit-citation", msg.as_str()])
        .assert()
        .success();
    // An unknown id is still rejected with the usual message. Fresh
    // command: assert_cmd args accumulate on reuse.
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(&repo).timeout(CMD_TIMEOUT);
    let msg = msg_file(temp.path(), "feat: x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str()])
        .assert()
        .failure()
        .get_output()
        .clone();
    assert_eq!(out.status.code(), Some(1), "the gate exits 1 on FAIL");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(stderr.contains("no known ticket id"), "stderr: {stderr}");
}

#[test]
fn refs_trailer_and_exempt_kinds_pass() {
    // Fresh command per invocation: assert_cmd args accumulate on reuse,
    // and a second msg-file arg is a clap usage error (exit 2).
    let (mut cmd, temp) = gate_repo();
    let trailer = msg_file(temp.path(), "feat: x\n\nRefs: DDL-q3ci\n");
    let out = cmd
        .args(["gates", "commit-citation", trailer.as_str()])
        .assert()
        .success()
        .get_output()
        .clone();
    assert_eq!(out.status.code(), Some(0), "Refs: trailer cites DDL-q3ci");
    let (mut cmd, temp) = gate_repo();
    let chore = msg_file(temp.path(), "chore: x\n");
    cmd.args(["gates", "commit-citation", chore.as_str()])
        .assert()
        .success();
}

#[test]
fn foreign_known_prefix_passes_and_unknown_fails() {
    // Fresh command per invocation: assert_cmd args accumulate on reuse,
    // and a second msg-file arg is a clap usage error (exit 2).
    let (mut cmd, temp) = gate_repo();
    let known = msg_file(temp.path(), "fix(GT-abc123): x\n");
    cmd.args(["gates", "commit-citation", known.as_str()])
        .assert()
        .success();
    let (mut cmd, temp) = gate_repo();
    let unknown = msg_file(temp.path(), "fix(GT-zzz999): x\n");
    let out = cmd
        .args(["gates", "commit-citation", unknown.as_str()])
        .assert()
        .failure()
        .get_output()
        .clone();
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn unknown_id_lists_nearest_existing_ids() {
    let (mut cmd, temp) = gate_repo();
    let msg = msg_file(temp.path(), "feat(DDL-c0a8): x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str(), "--human"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(stderr.contains("DDL-c0a9"), "stderr: {stderr}");
    assert!(stderr.contains("nearest ids"), "stderr: {stderr}");
}

#[test]
fn json_envelope_on_pass() {
    let (mut cmd, temp) = gate_repo();
    let msg = msg_file(temp.path(), "feat(DDL-c0a9): x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str(), "--json"])
        .assert()
        .success()
        .get_output()
        .clone();
    let envelope: Value = ok(serde_json::from_slice(&out.stdout), "parse envelope");
    assert_eq!(envelope["envelope_version"], Value::String("0.1".into()));
    assert_eq!(
        envelope["data"]["gate"],
        Value::String("commit-citation".into())
    );
    assert_eq!(envelope["data"]["status"], Value::String("pass".into()));
    assert_eq!(
        envelope["data"]["citations"][0],
        Value::String("DDL-c0a9".into())
    );
}

#[test]
fn json_envelope_on_fail_is_an_error_envelope_on_stderr() {
    let (mut cmd, temp) = gate_repo();
    let msg = msg_file(temp.path(), "feat(DDL-c0a8): x\n");
    let out = cmd
        .args(["gates", "commit-citation", msg.as_str(), "--json"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let envelope: Value = ok(serde_json::from_slice(&out.stderr), "parse error envelope");
    assert_eq!(envelope["ok"], Value::Bool(false));
    let message = some(envelope["data"]["message"].as_str(), "report JSON message");
    let report: Value = ok(serde_json::from_str(message), "parse embedded report");
    assert_eq!(
        report["gate"],
        Value::String("commit-citation".into()),
        "the standard error envelope embeds the gate report"
    );
    assert_eq!(report["status"], Value::String("fail".into()));
    let suggestions = some(report["suggestions"].as_array(), "suggestions on fail");
    assert!(suggestions.contains(&Value::String("DDL-c0a9".into())));
}

/// DDL-2zi8: citations resolve against a store relocated to `.ddl/beads/`.
#[test]
fn relocated_store_resolves_citations() {
    let (mut cmd, temp) = gate_repo();
    let repo = temp.path().join("repo");
    ok(std::fs::create_dir_all(repo.join(".ddl")), "mkdir .ddl");
    ok(
        std::fs::rename(repo.join(".beads"), repo.join(".ddl/beads")),
        "relocate store",
    );
    let msg = msg_file(temp.path(), "feat(gates): x (DDL-c0a9)\n");
    cmd.args(["gates", "commit-citation", &msg])
        .assert()
        .success();
}

#[test]
fn missing_store_fails_closed() {
    let temp = ok(tempfile::tempdir(), "tempdir");
    let repo = temp.path().join("bare");
    ok(std::fs::create_dir_all(&repo), "mkdir bare repo");
    let msg = temp.path().join("COMMIT_EDITMSG");
    ok(std::fs::write(&msg, "feat: x\n"), "write commit msg");
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(&repo).timeout(CMD_TIMEOUT);
    let out = cmd
        .args([
            "gates",
            "commit-citation",
            msg.display().to_string().as_str(),
        ])
        .assert()
        .failure()
        .get_output()
        .clone();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(stderr.contains("not found"), "stderr: {stderr}");
}
