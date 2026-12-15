//! Integration tests: the DDL-12ar silent-skip guard — the `ddl-gate-stamp`
//! pre-commit entry and the `ddl-gate-guard` post-commit entry wired into the
//! managed lefthook blocks by `ddl init --gates`.
//!
//! Acceptance pinned here:
//! - emission: `ddl init --gates` writes the post-commit managed block and
//!   the stamp entry (last in the pre-commit span); a second run is
//!   byte-identical (idempotent)
//! - a commit through the chain (stamp script run before `git commit`)
//!   leaves `<git-dir>/ddl/gate-run` matching HEAD, and the guard stays
//!   silent — including root commits and `--amend`
//! - a simulated skip (stamp not run → marker absent/stale for HEAD) makes
//!   the guard print the LOUD `GATE-FREE COMMIT` warning and append to
//!   `<git-dir>/ddl/gate-warn.log`, while still exiting 0 (post-commit can
//!   never fail the landed commit)
//! - a merge commit (git never runs pre-commit for merges) is named as the
//!   known bypass
//!
//! The scripts are exercised directly (`sh`), not through lefthook — per
//! DDL-12ar the fixture must not run the gates themselves, only the
//! emitted hook code paths.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use dulce_de_leche::gates::{DEFAULT_GATE_STAMP, DEFAULT_POST_COMMIT_GUARD, POST_COMMIT_BLOCK};

const CMD_TIMEOUT: Duration = Duration::from_secs(60);

fn opt<T>(value: Option<T>, what: &str) -> T {
    value.unwrap_or_else(|| panic!("{what}"))
}

/// `git` in `repo` (hermetic global config), asserting success, returning
/// trimmed stdout.
fn git(repo: &Path, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    common::with_hermetic_git_env(&mut cmd);
    let out = cmd
        .args(args)
        .current_dir(repo)
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@test")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@test")
        .output()
        .unwrap_or_else(|e| panic!("git {args:?} runs: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// Run one of the emitted hook scripts with `sh` in `repo`; returns
/// (success, stderr).
fn sh(repo: &Path, script_path: &Path) -> (bool, String) {
    let mut cmd = std::process::Command::new("sh");
    common::with_hermetic_git_env(&mut cmd);
    let out = cmd
        .arg(script_path)
        .current_dir(repo)
        .output()
        .unwrap_or_else(|e| panic!("sh {} runs: {e}", script_path.display()));
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

/// A bare git repo fixture: `<temp>/repo` plus `<temp>/scripts` for the
/// emitted hook scripts. Returns (temp, repo, scripts dir).
fn fixture_repo() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap_or_else(|e| panic!("repo dir: {e}"));
    let scripts = temp.path().join("scripts");
    std::fs::create_dir(&scripts).unwrap_or_else(|e| panic!("scripts dir: {e}"));
    git(&repo, &["init", "-q"]);
    let stamp = scripts.join("stamp.sh");
    std::fs::write(&stamp, DEFAULT_GATE_STAMP).unwrap_or_else(|e| panic!("stamp write: {e}"));
    let guard = scripts.join("guard.sh");
    std::fs::write(&guard, DEFAULT_POST_COMMIT_GUARD)
        .unwrap_or_else(|e| panic!("guard write: {e}"));
    (temp, repo, scripts)
}

/// One "commit through the chain": run the stamp script (the managed
/// pre-commit tail), then commit. Returns the new HEAD.
fn chained_commit(repo: &Path, scripts: &Path, msg: &str) -> String {
    let (ok, err) = sh(repo, &scripts.join("stamp.sh"));
    assert!(ok, "stamp script must succeed: {err}");
    git(repo, &["commit", "--allow-empty", "-m", msg]);
    git(repo, &["rev-parse", "HEAD"])
}

/// One "simulated skip": commit WITHOUT running the stamp.
fn skipped_commit(repo: &Path, msg: &str) -> String {
    git(repo, &["commit", "--allow-empty", "-m", msg]);
    git(repo, &["rev-parse", "HEAD"])
}

fn marker(repo: &Path) -> String {
    let git_dir = git(repo, &["rev-parse", "--absolute-git-dir"]);
    // The stamp writes `timestamp HEAD` with a trailing newline (echo);
    // consumers `read -r` it, so trim here instead of asserting the byte.
    std::fs::read_to_string(Path::new(&git_dir).join("ddl/gate-run"))
        .unwrap_or_else(|e| panic!("marker readable: {e}"))
        .trim_end()
        .to_string()
}

fn warn_log(repo: &Path) -> Option<String> {
    let git_dir = git(repo, &["rev-parse", "--absolute-git-dir"]);
    std::fs::read_to_string(Path::new(&git_dir).join("ddl/gate-warn.log")).ok()
}

// ── emission ─────────────────────────────────────────────────────────────

/// Prepend a stub `incitaciones` so init's skill-install step never hits
/// the network (tests/wire_close_evidence.rs pattern).
fn stub_incitaciones_on_path(cmd: &mut assert_cmd::Command, temp: &Path) {
    let bin_dir = temp.join("stub-bin");
    std::fs::create_dir_all(&bin_dir).unwrap_or_else(|e| panic!("stub bin dir: {e}"));
    let stub = bin_dir.join("incitaciones");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap_or_else(|e| panic!("stub write: {e}"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755))
            .unwrap_or_else(|e| panic!("stub chmod: {e}"));
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    let joined = std::env::join_paths(paths);
    cmd.env("PATH", joined.unwrap_or_else(|e| panic!("join PATH: {e}")));
}

/// Seed the manifest trick (tests/wire_close_evidence.rs): every cascade
/// candidate is inited, so `ddl init --gates` goes straight to wiring.
fn seed_inited_manifest(repo: &Path) {
    std::fs::create_dir_all(repo.join(".ddl")).unwrap_or_else(|e| panic!(".ddl dir: {e}"));
    std::fs::write(
        repo.join(".ddl/manifest.json"),
        r#"{"ddl_version":"0.12.0","migration_state":"none","tools":{},"inited":["bd","dont","ah","pretender","testaruda","vampiro","openspec","specodelic","incitaciones"]}"#,
    )
    .unwrap_or_else(|e| panic!("manifest write: {e}"));
}

fn init_gates(temp: &Path, repo: &Path) {
    let mut cmd =
        assert_cmd::Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("ddl builds: {e}"));
    common::clean_git_env(&mut cmd);
    common::with_hermetic_git_env_assert(&mut cmd);
    stub_incitaciones_on_path(&mut cmd, temp);
    cmd.current_dir(repo)
        .timeout(CMD_TIMEOUT)
        .args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
}

fn read(repo: &Path, rel: &str) -> String {
    std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// `ddl init --gates` emits the post-commit guard block and the stamp
/// entry, and re-runs stay byte-identical (the wiring is idempotent).
#[test]
fn init_gates_emits_post_commit_guard_and_stamp_idempotently() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().join("repo");
    std::fs::create_dir(&repo).unwrap_or_else(|e| panic!("repo dir: {e}"));
    git(&repo, &["init", "-q"]);
    seed_inited_manifest(&repo);
    init_gates(temp.path(), &repo);

    let yml = read(&repo, "lefthook.yml");
    assert!(
        yml.contains(POST_COMMIT_BLOCK),
        "the emitted post-commit managed block must match the shipped constant:\n{yml}"
    );
    assert!(
        yml.contains("post-commit:\n  commands:\n"),
        "the post-commit hook section must exist: {yml}"
    );
    assert!(
        yml.contains("HEAD@{1}") && yml.contains("gate-warn.log"),
        "the guard script must verify the reflog and log warnings: {yml}"
    );
    // The stamp entry is the managed pre-commit span's LAST command.
    let span_end = yml
        .find("    # ddl:managed:end (pre-commit)")
        .unwrap_or_else(|| panic!("pre-commit end marker: {yml}"));
    let stamp = yml
        .find("    ddl-gate-stamp:")
        .unwrap_or_else(|| panic!("stamp entry emitted: {yml}"));
    let close_evidence = yml
        .find("ddl-close-evidence")
        .unwrap_or_else(|| panic!("close-evidence emitted: {yml}"));
    assert!(
        close_evidence < stamp && stamp < span_end,
        "stamp runs after the gates, inside the managed span"
    );
    assert_eq!(
        yml.matches("# ddl:managed:start (").count(),
        4,
        "four managed blocks: pre-commit, pre-push, commit-msg, post-commit: {yml}"
    );

    // Idempotency: a second `ddl init --gates` leaves the file untouched.
    let before = read(&repo, "lefthook.yml");
    init_gates(temp.path(), &repo);
    assert_eq!(
        read(&repo, "lefthook.yml"),
        before,
        "re-run must be byte-identical (no duplicate blocks)"
    );
}

// ── chained commits leave a marker matching HEAD ────────────────────────

#[test]
fn chained_commit_leaves_marker_matching_head_and_guard_stays_silent() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    chained_commit(&repo, &scripts, "second through the chain");

    // The marker records the pre-commit HEAD — the parent of the new
    // commit (the literal `timestamp HEAD` pair the ticket asks for).
    assert_eq!(
        marker(&repo).split_once(' ').map(|(_, h)| h.to_string()),
        Some(git(&repo, &["rev-parse", "HEAD~1"])),
        "marker HEAD must match the new commit's parent"
    );
    assert_eq!(git(&repo, &["rev-list", "--count", "HEAD"]), "2");

    // The guard verifies both commits silently and writes no log.
    for _ in 0..2 {
        let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
        assert!(ok, "guard exits 0 (non-fatal advisory)");
        assert!(
            !err.contains("GATE-FREE COMMIT"),
            "chained commits must not warn: {err}"
        );
    }
    assert!(
        warn_log(&repo).is_none(),
        "no gate-guard log without a detected skip"
    );
}

#[test]
fn root_commit_through_the_chain_stays_silent() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    assert_eq!(
        marker(&repo).split_once(' ').map(|(_, h)| h.to_string()),
        Some("none".to_string()),
        "pre-commit HEAD is unborn for the root commit"
    );
    let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
    assert!(ok);
    assert!(
        !err.contains("GATE-FREE COMMIT"),
        "root chained passes: {err}"
    );
}

#[test]
fn amend_through_the_chain_stays_silent() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    let head = chained_commit(&repo, &scripts, "to be amended");
    // `--amend` runs pre-commit: the stamp records the commit being
    // amended (still HEAD at pre-commit time), and the guard matches it
    // against HEAD@{1} — the value HEAD held before the amend's ref update.
    let (ok, err) = sh(&repo, &scripts.join("stamp.sh"));
    assert!(ok, "stamp runs for the amend: {err}");
    assert_eq!(
        marker(&repo).split_once(' ').map(|(_, h)| h.to_string()),
        Some(head),
        "amend stamp records the amended commit"
    );
    git(
        &repo,
        &[
            "commit",
            "--amend",
            "--allow-empty",
            "-m",
            "amended through the chain",
        ],
    );
    let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
    assert!(ok);
    assert!(!err.contains("GATE-FREE COMMIT"), "amend passes: {err}");
}

// ── simulated skips produce the loud warning ────────────────────────────

#[test]
fn skipped_commit_produces_loud_stale_warning_and_log_entry() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    chained_commit(&repo, &scripts, "second through the chain");

    // Skip: no stamp runs before this commit — the marker is stale for the
    // new HEAD (the DDL-c0a9.2 observed failure mode).
    let skipped = skipped_commit(&repo, "gate-free commit");
    let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
    assert!(ok, "post-commit must never fail the landed commit: {err}");
    assert!(
        err.contains("ddl-gate-guard: GATE-FREE COMMIT"),
        "the warning is loud and names the guard: {err}"
    );
    assert!(
        err.contains("STALE") && err.contains("skip") && err.contains(&skipped),
        "the warning names the failure mode, the skip causes, and the commit: {err}"
    );
    assert!(
        err.contains("cannot undo"),
        "the warning states post-commit's advisory nature: {err}"
    );
    let log = opt(warn_log(&repo), "the warning was logged");
    assert!(
        log.lines().count() == 1 && log.contains("ddl-gate-guard:") && log.contains(&skipped),
        "one log line naming the gate-free commit: {log}"
    );
}

#[test]
fn absent_marker_produces_the_absent_warning() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    let git_dir = git(&repo, &["rev-parse", "--absolute-git-dir"]);
    std::fs::remove_file(Path::new(&git_dir).join("ddl/gate-run"))
        .unwrap_or_else(|e| panic!("marker removal: {e}"));
    skipped_commit(&repo, "gate-free commit, chain never ran");
    let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
    assert!(ok);
    assert!(
        err.contains("GATE-FREE COMMIT") && err.contains("ABSENT"),
        "absent marker is the loudest failure mode: {err}"
    );
}

/// A merge commit bypasses pre-commit by git's own design; the guard names
/// that failure mode instead of a generic stale-marker complaint.
#[test]
fn merge_bypass_is_named_by_the_guard() {
    let (_t, repo, scripts) = fixture_repo();
    chained_commit(&repo, &scripts, "root through the chain");
    let main_branch = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    git(&repo, &["checkout", "-q", "-b", "side"]);
    chained_commit(&repo, &scripts, "side commit through the chain");
    git(&repo, &["checkout", "-q", main_branch.as_str()]);
    chained_commit(&repo, &scripts, "main commit through the chain");
    // git does not run pre-commit (or the stamp) for merges.
    git(
        &repo,
        &["merge", "--no-ff", "-q", "-m", "merge side", "side"],
    );
    let (ok, err) = sh(&repo, &scripts.join("guard.sh"));
    assert!(ok);
    assert!(
        err.contains("GATE-FREE COMMIT") && err.contains("MERGE commit"),
        "the merge bypass is named as the known git behavior: {err}"
    );
}
