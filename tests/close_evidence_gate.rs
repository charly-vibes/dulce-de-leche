//! Integration tests for `ddl gates close-evidence --staged` (DDL-myoo).
//!
//! Acceptance: in a temp git repo whose staged `.beads/issues.jsonl`
//! newly closes three tickets — one default "Closed", one citing a
//! resolving commit SHA (the base commit itself), one with a
//! "`cargo test` green" clause — the gate exits 1 and lists exactly one
//! offender. Plus the all-evidence PASS case, the legacy-close case, and
//! the first-commit case (no HEAD: every staged close is checked).
//!
//! Failure results are unwrapped via `unwrap_or_else(panic!)` — this
//! file must stay under the pretender unwraps ceiling for test files.

mod common;

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// `ddl` in the fixture repo, hook-env stripped like every git-spawning
/// test child.
fn ddl_cmd(repo: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("ddl binary builds: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(repo).timeout(CMD_TIMEOUT);
    cmd
}

/// Run git in the fixture repo, asserting success, returning trimmed stdout.
fn git(repo: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap_or_else(|e| panic!("git {args:?} runs: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// One issues.jsonl record line (`close_reason` key omitted when `None`).
fn issue_line((id, title, status, close_reason): (&str, &str, &str, Option<&str>)) -> String {
    let mut record = serde_json::json!({
        "_type": "issue",
        "id": id,
        "title": title,
        "status": status,
        "issue_type": "task",
    });
    if let Some(reason) = close_reason {
        record["close_reason"] = serde_json::json!(reason);
    }
    record.to_string()
}

/// Stage `jsonl` as `.beads/issues.jsonl` (index + working tree).
fn write_staged(repo: &Path, jsonl: &str) {
    std::fs::create_dir_all(repo.join(".beads")).unwrap_or_else(|e| panic!(".beads dir: {e}"));
    std::fs::write(repo.join(".beads/issues.jsonl"), jsonl)
        .unwrap_or_else(|e| panic!("issues.jsonl write: {e}"));
    // -f: a global core.excludesFile with `.beads/` (common on bd hosts)
    // would otherwise refuse the add; bd's own hook force-adds too.
    git(repo, &["add", "-f", ".beads/issues.jsonl"]);
}

/// Fixture repo with one base commit staging three OPEN tickets; returns
/// (temp dir, repo root, base commit sha).
fn fixture_repo() -> (tempfile::TempDir, PathBuf, String) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line(("DDL-a1", "fix the frobnicator", "open", None)),
            issue_line(("DDL-a2", "port the parser", "open", None)),
            issue_line(("DDL-a3", "write the docs", "open", None)),
        ),
    );
    git(&repo, &["commit", "-q", "-m", "base: open tickets"]);
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    (temp, repo, sha)
}

/// Parse the single JSON envelope on stdout.
fn envelope(out: &std::process::Output) -> serde_json::Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(stdout.trim()).unwrap_or_else(|e| {
        panic!("one JSON envelope on stdout, got {e}: {stdout}");
    })
}

/// The three staged closes under test: a default "Closed", a resolving
/// SHA citation, and a verification clause.
fn mixed_closes(base_sha: &str) -> String {
    format!(
        "{}\n{}\n{}\n",
        issue_line(("DDL-a1", "fix the frobnicator", "closed", Some("Closed"))),
        issue_line((
            "DDL-a2",
            "port the parser",
            "closed",
            Some(&format!("landed in {base_sha}; parser port")),
        )),
        issue_line((
            "DDL-a3",
            "write the docs",
            "closed",
            Some("`cargo test` green"),
        )),
    )
}

/// The bug layout of DDL-3jm9.1: a tracked legacy store plus an EMPTY
/// `.ddl/beads/` directory must still resolve to the legacy store, so a
/// staged close in `.beads/issues.jsonl` is still scanned.
#[test]
fn empty_relocated_dir_does_not_shadow_legacy_store() {
    let (_temp, repo, _base_sha) = fixture_repo();
    std::fs::create_dir_all(repo.join(".ddl/beads"))
        .unwrap_or_else(|e| panic!("empty .ddl/beads dir: {e}"));
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line(("DDL-a1", "fix the frobnicator", "closed", Some("done"))),
            issue_line(("DDL-a2", "port the parser", "open", None)),
            issue_line(("DDL-a3", "write the docs", "open", None)),
        ),
    );
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let envelope = envelope(&out);
    assert_eq!(envelope["data"]["ok"], serde_json::json!(false));
    let offenders = envelope["data"]["offenders"]
        .as_array()
        .unwrap_or_else(|| panic!("offenders array"));
    assert_eq!(offenders.len(), 1, "exactly one offender");
    assert_eq!(offenders[0]["id"], serde_json::json!("DDL-a1"));
}

#[test]
fn staged_close_without_evidence_fails_with_exactly_one_offender() {
    let (_temp, repo, base_sha) = fixture_repo();
    // DDL-a1: bd's default reason. DDL-a2: resolves the repo's own
    // commit. DDL-a3: verification clause.
    write_staged(&repo, &mixed_closes(&base_sha));
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .failure() // exit 1: exactly one offender
        .get_output()
        .clone();
    let envelope = envelope(&out);
    assert_eq!(envelope["data"]["ok"], serde_json::json!(false));
    assert_eq!(envelope["data"]["checked"], serde_json::json!(3));
    let offenders = envelope["data"]["offenders"]
        .as_array()
        .unwrap_or_else(|| panic!("offenders array"));
    assert_eq!(
        offenders.len(),
        1,
        "exactly one offender: {}",
        serde_json::to_string(&offenders).unwrap_or_default()
    );
    assert_eq!(offenders[0]["id"], serde_json::json!("DDL-a1"));
    assert_eq!(
        offenders[0]["title"],
        serde_json::json!("fix the frobnicator")
    );
    assert_eq!(offenders[0]["gap"], serde_json::json!("default_closed"));
    assert_eq!(offenders[0]["reason"], serde_json::json!("Closed"));
    let hint = offenders[0]["hint"]
        .as_str()
        .unwrap_or_else(|| panic!("hint string"));
    assert!(hint.contains("bd reopen DDL-a1"), "{hint}");
    assert!(hint.contains("bd close DDL-a1 -r"), "{hint}");
}

#[test]
fn human_output_lists_the_offender_and_fix_hint() {
    let (_temp, repo, base_sha) = fixture_repo();
    write_staged(&repo, &mixed_closes(&base_sha));
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--human"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        stdout.contains("✗ DDL-a1 — fix the frobnicator"),
        "{stdout}"
    );
    assert!(
        stdout.contains("bd reopen DDL-a1 && bd close DDL-a1 -r"),
        "{stdout}"
    );
    // The evidenced tickets are not offenders: no ✗ rows for them.
    assert!(!stdout.contains("✗ DDL-a2"), "{stdout}");
    assert!(!stdout.contains("✗ DDL-a3"), "{stdout}");
}

#[test]
fn fully_evidenced_staged_closes_pass() {
    let (_temp, repo, base_sha) = fixture_repo();
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line((
                "DDL-a1",
                "fix the frobnicator",
                "closed",
                Some(&format!("frobnicator negated in {base_sha}")),
            )),
            issue_line((
                "DDL-a2",
                "port the parser",
                "closed",
                Some("`just ci` → pass"),
            )),
            issue_line((
                "DDL-a3",
                "write the docs",
                "closed",
                Some("`cargo test docs` exit 0"),
            )),
        ),
    );
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .success()
        .get_output()
        .clone();
    let envelope = envelope(&out);
    assert_eq!(envelope["data"]["ok"], serde_json::json!(true));
    assert_eq!(envelope["data"]["checked"], serde_json::json!(3));
    assert_eq!(
        envelope["data"]["offenders"]
            .as_array()
            .unwrap_or_else(|| panic!("offenders array"))
            .len(),
        0
    );
}

#[test]
fn legacy_closes_are_never_rechecked() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    // Base commit: DDL-a1 already closed badly (legacy), the rest open.
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line(("DDL-a1", "fix the frobnicator", "closed", Some("Closed"))),
            issue_line(("DDL-a2", "port the parser", "open", None)),
            issue_line(("DDL-a3", "write the docs", "open", None)),
        ),
    );
    git(
        &repo,
        &["commit", "-q", "-m", "base: legacy close already in"],
    );
    let base_sha = git(&repo, &["rev-parse", "HEAD"]);
    // Staged: a1 stays closed untouched; a2 newly closes WITH evidence —
    // only a2's transition is judged.
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line(("DDL-a1", "fix the frobnicator", "closed", Some("Closed"))),
            issue_line((
                "DDL-a2",
                "port the parser",
                "closed",
                Some(&format!("landed in {base_sha}; parser port")),
            )),
            issue_line(("DDL-a3", "write the docs", "open", None)),
        ),
    );
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .success() // legacy close out of scope; the new close has evidence
        .get_output()
        .clone();
    let envelope = envelope(&out);
    assert_eq!(envelope["data"]["checked"], serde_json::json!(1));
    assert_eq!(
        envelope["data"]["offenders"]
            .as_array()
            .unwrap_or_else(|| panic!("offenders array"))
            .len(),
        0
    );
}

#[test]
fn first_commit_checks_every_staged_close() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    // No HEAD yet: both closes in the initial commit are judged — the
    // vague one fails, the evidenced one passes.
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line(("DDL-b1", "seed the tracker", "closed", Some("done"))),
            issue_line((
                "DDL-b2",
                "bootstrap export",
                "closed",
                Some("`just ci` green")
            )),
            issue_line(("DDL-b3", "triage queue", "open", None)),
        ),
    );
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let envelope = envelope(&out);
    assert_eq!(envelope["data"]["checked"], serde_json::json!(2));
    let offenders = envelope["data"]["offenders"]
        .as_array()
        .unwrap_or_else(|| panic!("offenders array"));
    assert_eq!(offenders.len(), 1);
    assert_eq!(offenders[0]["id"], serde_json::json!("DDL-b1"));
    assert_eq!(offenders[0]["gap"], serde_json::json!("vague_only"));

    // Fix the close and restage: the same first-commit gate now passes
    // (task tickets pass on hard evidence, not narrative).
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            issue_line((
                "DDL-b1",
                "seed the tracker",
                "closed",
                Some("`bd export -o .beads/issues.jsonl` exit 0"),
            )),
            issue_line((
                "DDL-b2",
                "bootstrap export",
                "closed",
                Some("`just ci` green")
            )),
            issue_line(("DDL-b3", "triage queue", "open", None)),
        ),
    );
    ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .success();
}

/// DDL-2zi8: a store relocated to `.ddl/beads/` is the store the gate
/// scans; and the commit that relocates it re-checks no historical close.
#[test]
fn relocated_store_is_gated_and_the_move_is_not_a_mass_close() {
    let (_temp, repo, _sha) = fixture_repo();
    let legacy = format!(
        "{}\n",
        issue_line(("DDL-old", "ancient", "closed", Some("done")))
    );
    write_staged(&repo, &legacy);
    git(&repo, &["commit", "-q", "-m", "legacy close"]);

    std::fs::create_dir_all(repo.join(".ddl")).unwrap_or_else(|e| panic!(".ddl dir: {e}"));
    git(&repo, &["mv", ".beads", ".ddl/beads"]);
    ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged"])
        .assert()
        .success();
    git(&repo, &["commit", "-q", "-m", "relocate"]);

    let store = repo.join(".ddl/beads/issues.jsonl");
    let vague = issue_line(("DDL-new", "fresh", "closed", Some("done")));
    std::fs::write(&store, format!("{legacy}{vague}\n"))
        .unwrap_or_else(|e| panic!("relocated store write: {e}"));
    git(&repo, &["add", "-f", ".ddl/beads/issues.jsonl"]);
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .code(1)
        .get_output()
        .clone();
    let offenders = envelope(&out)["data"]["offenders"].clone();
    assert_eq!(offenders.as_array().map(Vec::len), Some(1), "{offenders}");
    assert_eq!(offenders[0]["id"], "DDL-new");
}

#[test]
fn close_evidence_requires_the_staged_flag() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("--staged"), "{stderr}");
}

#[test]
fn close_evidence_outside_a_git_repo_is_an_error() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    // No git init here — the gate refuses instead of silently passing.
    let out = ddl_cmd(temp.path())
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("not inside a git repository"), "{stderr}");
}
