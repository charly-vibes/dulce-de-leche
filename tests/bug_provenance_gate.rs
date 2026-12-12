//! Integration tests for the new-bug provenance family (DDL-c0a9.2) of
//! `ddl gates close-evidence --staged`: every bug CREATED in this commit
//! (absent from the parent commit's export; an absent parent file makes
//! every staged bug new) must carry `found_by` and `escaped_from`
//! metadata; pre-existing bugs are never back-filled. Both families scan
//! the same staged blob — the DDL-myoo close semantics are asserted
//! unchanged in tests/close_evidence_gate.rs.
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

/// One bug record line; `metadata` omitted when `None` (the key absent).
fn bug_line(
    (id, title, status, metadata): (&str, &str, &str, Option<serde_json::Value>),
) -> String {
    let mut record = serde_json::json!({
        "_type": "issue", "id": id, "title": title,
        "status": status, "issue_type": "bug",
    });
    if let Some(meta) = metadata {
        record["metadata"] = meta;
    }
    record.to_string()
}

/// One non-bug record line (issue_type passed through) without metadata.
fn task_line((id, title, status): (&str, &str, &str)) -> String {
    serde_json::json!({
        "_type": "issue", "id": id, "title": title,
        "status": status, "issue_type": "task",
    })
    .to_string()
}

/// Stage `jsonl` as `.beads/issues.jsonl` (index + working tree).
fn write_staged(repo: &Path, jsonl: &str) {
    std::fs::create_dir_all(repo.join(".beads")).unwrap_or_else(|e| panic!(".beads dir: {e}"));
    std::fs::write(repo.join(".beads/issues.jsonl"), jsonl)
        .unwrap_or_else(|e| panic!("issues.jsonl write: {e}"));
    git(repo, &["add", "-f", ".beads/issues.jsonl"]);
}

/// Fixture repo with one base commit: the open task DDL-a2 (escape
/// target), the CLOSED task DDL-c1 (a legacy close — never re-checked,
/// and a valid `escaped_from` reference), and the pre-existing bug
/// DDL-old without metadata.
fn fixture_repo() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n",
            task_line(("DDL-a2", "the gate this bug escaped", "open")),
            task_line(("DDL-c1", "the closed escape target", "closed")),
            bug_line(("DDL-old", "an old bug", "open", None)),
        ),
    );
    git(&repo, &["commit", "-q", "-m", "base: tickets and old bug"]);
    (temp, repo)
}

/// The staged export most tests build on: the base records plus the
/// newly created bug DDL-b1 (`metadata` None = the key is absent).
fn staged_with_new_bug(repo: &Path, metadata: Option<serde_json::Value>) {
    write_staged(
        repo,
        &format!(
            "{}\n{}\n{}\n{}\n",
            task_line(("DDL-a2", "the gate this bug escaped", "open")),
            task_line(("DDL-c1", "the closed escape target", "closed")),
            bug_line(("DDL-old", "an old bug", "open", None)),
            bug_line(("DDL-b1", "frobnicator drops nulls", "open", metadata)),
        ),
    );
}

/// The `data.bug_provenance` object of the single JSON envelope.
fn provenance(out: &std::process::Output) -> serde_json::Value {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let envelope = serde_json::from_str::<serde_json::Value>(stdout.trim())
        .unwrap_or_else(|e| panic!("one JSON envelope on stdout, got {e}: {stdout}"));
    let provenance = &envelope["data"]["bug_provenance"];
    assert!(
        provenance.is_object(),
        "bug_provenance object in data: {stdout}"
    );
    provenance.clone()
}

/// The first provenance offender of a failing run.
fn first_offender(out: &std::process::Output) -> serde_json::Value {
    provenance(out)["offenders"]
        .as_array()
        .unwrap_or_else(|| panic!("offenders array"))[0]
        .clone()
}

/// Assert a passing run: `checked` new bugs, zero offenders.
fn assert_pass(out: &std::process::Output, checked: usize) {
    let p = provenance(out);
    assert_eq!(p["checked"], serde_json::json!(checked));
    assert_eq!(p["offenders"], serde_json::json!([]));
}

/// Run the staged gate over the fixture's standard staged export.
fn run_json(repo: &Path) -> std::process::Output {
    ddl_cmd(repo)
        .args(["gates", "close-evidence", "--staged", "--json"])
        .assert()
        .get_output()
        .clone()
}

#[test]
fn new_bug_with_both_fields_passes() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "gate", "escaped_from": "none"})),
    );
    let out = run_json(&repo);
    assert!(out.status.success(), "gate must exit 0");
    assert_pass(&out, 1);
}

#[test]
fn escaped_from_unknown_passes() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "human", "escaped_from": "unknown"})),
    );
    let out = run_json(&repo);
    assert!(out.status.success(), "gate must exit 0");
    assert_pass(&out, 1);
}

#[test]
fn escaped_from_closed_ticket_passes() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "canary", "escaped_from": "DDL-c1"})),
    );
    let out = run_json(&repo);
    assert!(out.status.success(), "gate must exit 0");
    // The legacy close stays out of the DDL-myoo family…
    let stdout = String::from_utf8_lossy(&out.stdout);
    let envelope: serde_json::Value =
        serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("envelope: {e}"));
    assert_eq!(envelope["data"]["checked"], serde_json::json!(0));
    // …and the provenance family passes on the CLOSED reference.
    assert_pass(&out, 1);
}

#[test]
fn missing_found_by_is_missing_provenance() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(&repo, Some(serde_json::json!({"escaped_from": "none"})));
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    let offender = first_offender(&out);
    assert_eq!(offender["id"], serde_json::json!("DDL-b1"));
    assert_eq!(offender["field"], serde_json::json!("found_by"));
    assert_eq!(offender["verdict"], serde_json::json!("missing_provenance"));
    assert_eq!(offender["value"], serde_json::json!(""));
    let reason = offender["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("reason"));
    assert!(
        reason.contains("DDL-b1") && reason.contains("found_by"),
        "{reason}"
    );
}

#[test]
fn bad_found_by_enum_is_invalid_provenance() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "dog", "escaped_from": "none"})),
    );
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    let offender = first_offender(&out);
    assert_eq!(offender["field"], serde_json::json!("found_by"));
    assert_eq!(offender["verdict"], serde_json::json!("invalid_provenance"));
    assert_eq!(offender["value"], serde_json::json!("dog"));
    let hint = offender["hint"].as_str().unwrap_or_else(|| panic!("hint"));
    assert!(
        hint.contains("bd update DDL-b1 --set-metadata found_by="),
        "{hint}"
    );
}

#[test]
fn escaped_from_open_ticket_is_invalid_provenance() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "agent", "escaped_from": "DDL-a2"})),
    );
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    let offender = first_offender(&out);
    assert_eq!(offender["field"], serde_json::json!("escaped_from"));
    assert_eq!(offender["verdict"], serde_json::json!("invalid_provenance"));
    let reason = offender["reason"]
        .as_str()
        .unwrap_or_else(|| panic!("reason"));
    assert!(
        reason.contains("DDL-a2") && reason.contains("CLOSED"),
        "{reason}"
    );
}

#[test]
fn escaped_from_absent_ticket_is_invalid_provenance() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(
        &repo,
        Some(serde_json::json!({"found_by": "review", "escaped_from": "DDL-zz9"})),
    );
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: absent ids fail closed");
    let offender = first_offender(&out);
    assert_eq!(offender["field"], serde_json::json!("escaped_from"));
    assert_eq!(offender["verdict"], serde_json::json!("invalid_provenance"));
    assert_eq!(offender["value"], serde_json::json!("DDL-zz9"));
}

#[test]
fn bug_without_metadata_misses_both_fields() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(&repo, None);
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    let p = provenance(&out);
    assert_eq!(p["checked"], serde_json::json!(1));
    let offenders = p["offenders"]
        .as_array()
        .unwrap_or_else(|| panic!("offenders array"));
    assert_eq!(offenders.len(), 2, "one offender per offending field");
    assert_eq!(offenders[0]["field"], serde_json::json!("found_by"));
    assert_eq!(offenders[1]["field"], serde_json::json!("escaped_from"));
}

#[test]
fn pre_existing_bug_is_never_back_filled() {
    let (_temp, repo) = fixture_repo();
    // DDL-old existed in the base commit; even bogus metadata is not
    // this commit's business — the bug is skipped without inspection.
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n",
            task_line(("DDL-a2", "the gate this bug escaped", "open")),
            bug_line((
                "DDL-old",
                "an old bug",
                "open",
                Some(serde_json::json!({"found_by": "dog", "escaped_from": "irc"})),
            )),
        ),
    );
    let out = run_json(&repo);
    assert!(out.status.success(), "gate must exit 0");
    assert_pass(&out, 0);
}

#[test]
fn first_commit_makes_every_bug_new() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    // No parent commit: no parent export — every staged bug counts as
    // created in this commit.
    write_staged(
        &repo,
        &format!(
            "{}\n",
            bug_line(("DDL-b1", "seed the tracker", "open", None)),
        ),
    );
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    assert_eq!(provenance(&out)["checked"], serde_json::json!(1));
    assert_eq!(
        first_offender(&out)["verdict"],
        serde_json::json!("missing_provenance")
    );
}

#[test]
fn human_output_names_the_bug_field_and_fix() {
    let (_temp, repo) = fixture_repo();
    staged_with_new_bug(&repo, Some(serde_json::json!({"escaped_from": "none"})));
    let out = ddl_cmd(&repo)
        .args(["gates", "close-evidence", "--staged", "--human"])
        .assert()
        .failure()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        stdout.contains("✗ DDL-b1 — frobnicator drops nulls"),
        "{stdout}"
    );
    assert!(
        stdout.contains("found_by: <absent> (required provenance field absent)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("bd update DDL-b1 --set-metadata found_by="),
        "{stdout}"
    );
    // The close family has nothing to say here.
    assert!(stdout.contains("0 offending close(s)"), "{stdout}");
}

#[test]
fn families_are_independent_over_the_same_blob() {
    let (_temp, repo) = fixture_repo();
    // A task newly closed WITHOUT evidence plus a new bug WITHOUT
    // metadata: both families report, the commit stays blocked.
    write_staged(
        &repo,
        &format!(
            "{}\n{}\n{}\n{}\n",
            task_line(("DDL-a2", "the gate this bug escaped", "closed")),
            task_line(("DDL-c1", "the closed escape target", "closed")),
            bug_line(("DDL-old", "an old bug", "open", None)),
            bug_line(("DDL-b1", "frobnicator drops nulls", "open", None)),
        ),
    );
    let out = run_json(&repo);
    assert!(!out.status.success(), "exit 1: the commit is blocked");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let envelope: serde_json::Value =
        serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("envelope: {e}"));
    assert_eq!(envelope["data"]["ok"], serde_json::json!(false));
    // Close family: DDL-a2 newly closed without evidence (DDL-c1 legacy).
    assert_eq!(envelope["data"]["checked"], serde_json::json!(1));
    assert_eq!(
        envelope["data"]["offenders"][0]["id"],
        serde_json::json!("DDL-a2")
    );
    // Provenance family: DDL-b1 missing both fields.
    let p = provenance(&out);
    assert_eq!(p["checked"], serde_json::json!(1));
    assert_eq!(
        p["offenders"]
            .as_array()
            .unwrap_or_else(|| panic!("offenders array"))
            .len(),
        2
    );
}
