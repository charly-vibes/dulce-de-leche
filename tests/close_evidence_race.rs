//! Integration tests: the close-evidence gate's ordering invariant
//! (DDL-c0a9.12) — under lefthook `parallel: true` the gate must see the
//! POST-export index.
//!
//! bd's pre-commit hook re-exports `.beads/issues.jsonl`, but lefthook's
//! `priority` only orders commands when `parallel: false` or `piped: true`
//! (lefthook docs) — under `parallel: true` every command races. The
//! shipped entry therefore re-exports the tracked export itself before
//! scanning; these tests race a deliberately late `bd` entry against the
//! gate: a staged default close is still caught, an evidenced close still
//! passes, and the gate still scans when bd is absent. bd-dependent tests
//! probe `bd --version` first (tests/beads_onclose_gate.rs pattern); the
//! lefthook run probes `lefthook --version`. Init wiring lives in
//! tests/wire_close_evidence.rs. Failure results unwrap via
//! `unwrap_or_else(panic!)` — stay under the pretender unwraps ceiling.

mod common;

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(60);

const TICKET_METADATA: &str = r#"{"lane":"afk","estimate_minutes":15}"#;

/// Passes bd's 20-char floor, fails the evidence classifier.
const EVIDENCE_FREE_REASON: &str = "wrapped up this probe ticket for now, no verification";

fn bd_available() -> bool {
    Command::new("bd")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn lefthook_available() -> bool {
    Command::new("lefthook")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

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

fn bd(repo: &Path, args: &[&str]) {
    let out = std::process::Command::new("bd")
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap_or_else(|e| panic!("bd {args:?} runs: {e}"));
    assert!(
        out.status.success(),
        "bd {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Manifest trick: cascade candidates marked inited (bd_onclose pattern).
fn seed_inited_manifest(repo: &Path) {
    std::fs::create_dir_all(repo.join(".ddl")).unwrap_or_else(|e| panic!(".ddl dir: {e}"));
    std::fs::write(
        repo.join(".ddl/manifest.json"),
        r#"{"ddl_version":"0.12.0","migration_state":"none","tools":{},"inited":["bd","dont","ah","pretender","testaruda","vampiro","openspec","specodelic","incitaciones"]}"#,
    )
    .unwrap_or_else(|e| panic!("manifest write: {e}"));
}

/// Prepend a stub `incitaciones` so init's skill-install step never
/// hits the network (tests/gates_command.rs pattern).
fn stub_incitaciones_on_path(cmd: &mut Command, temp: &Path) {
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

/// Run `ddl init --yes --no-install --gates` in `repo`, asserting success.
fn init_gates(temp: &Path, repo: &Path) {
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("ddl binary builds: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(repo).timeout(CMD_TIMEOUT);
    stub_incitaciones_on_path(&mut cmd, temp);
    cmd.args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
}

fn read(repo: &Path, rel: &str) -> String {
    std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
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

fn ddl_bin_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ddl"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| panic!("bin target has a parent dir"))
}

/// PATH for running the rendered entry by hand: the fresh `ddl` first (a
/// host install may predate the gate verb), then the system PATH.
fn entry_path() -> std::ffi::OsString {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    std::env::join_paths(std::iter::once(ddl_bin_dir()).chain(std::env::split_paths(&inherited)))
        .unwrap_or_else(|e| panic!("join PATH: {e}"))
}

/// PATH with `bd` masked (ddl bin dir + core system dirs), so the
/// gate's `bd export` guard sees no bd binary.
fn entry_path_without_bd() -> std::ffi::OsString {
    std::env::join_paths([
        ddl_bin_dir(),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ])
    .unwrap_or_else(|e| panic!("join PATH: {e}"))
}

/// A beads repo (real `bd`, no-db) wired by `ddl init --gates`, with two
/// open tickets committed in the tracked export; returns (temp, repo,
/// one ticket id, base commit sha).
fn wired_beads_repo() -> (tempfile::TempDir, PathBuf, String, String) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    std::fs::create_dir_all(repo.join(".beads")).unwrap_or_else(|e| panic!(".beads dir: {e}"));
    std::fs::write(repo.join(".beads/config.yaml"), "no-db: true\n")
        .unwrap_or_else(|e| panic!("beads config write: {e}"));
    bd(&repo, &["init", "-q"]);
    common::pin_local_hooks_path(&repo); // after bd init: it sets .beads/hooks
    seed_inited_manifest(&repo);
    init_gates(temp.path(), &repo);
    let id = |title: &str| {
        let out = std::process::Command::new("bd")
            .args(["create", title, "--metadata", TICKET_METADATA, "--json"])
            .current_dir(&repo)
            .output()
            .unwrap_or_else(|e| panic!("bd create runs: {e}"));
        assert!(
            out.status.success(),
            "bd create failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let created: serde_json::Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("bd create --json payload: {e}"));
        created["id"]
            .as_str()
            .unwrap_or_else(|| panic!("bd create --json carries id"))
            .to_string()
    };
    let id1 = id("race probe one");
    id("race probe two");
    bd(&repo, &["export", "-o", ".beads/issues.jsonl"]);
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);
    git(&repo, &["commit", "-q", "-m", "base: open tickets"]);
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    (temp, repo, id1, sha)
}

/// Parallel-race shape: `parallel: true`, bd entry delayed past the gate
/// (mimicking bd's pre-commit export landing late).
fn parallelize_with_late_bd(yml: &str) -> String {
    let parallelized = yml.replacen(
        "pre-commit:\n  commands:\n",
        "pre-commit:\n  parallel: true\n  commands:\n",
        1,
    );
    assert_ne!(
        parallelized, yml,
        "wired yml must carry the pre-commit section"
    );
    let late_bd = parallelized.replace(
        "    bd:\n      run: bd hooks run pre-commit\n",
        "    bd:\n      run: sleep 5 && bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl\n",
    );
    assert_ne!(late_bd, parallelized, "bd entry must be rewired");
    late_bd
}

/// Run the close-evidence entry as rendered, with `path_env` as PATH.
fn run_close_evidence_entry(repo: &Path, path_env: &std::ffi::OsStr) -> std::process::Output {
    let script = dulce_de_leche::gates::GateCommands::for_repo(repo).close_evidence;
    assert!(
        !script.is_empty(),
        "the default wiring must arm the close-evidence entry"
    );
    std::process::Command::new("sh")
        .arg("-c")
        .arg(&script)
        .current_dir(repo)
        .env("PATH", path_env)
        .output()
        .unwrap_or_else(|e| panic!("close-evidence entry runs: {e}"))
}

fn combined_output(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn spawn_late_bd_entry(repo: &Path) -> std::process::Child {
    std::process::Command::new("sh")
        .arg("-c")
        .arg("sleep 5 && bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl")
        .current_dir(repo)
        .spawn()
        .unwrap_or_else(|e| panic!("late bd entry spawns: {e}"))
}

#[test]
fn late_bd_export_under_parallel_still_catches_a_default_close() {
    if !bd_available() {
        eprintln!("skipping: bd not found on PATH (the race fixture exports through real bd)");
        return;
    }
    let (_temp, repo, id1, _sha) = wired_beads_repo();

    // The parallel-race wiring: the bd entry's export lands ~5s late.
    std::fs::write(
        repo.join("lefthook.yml"),
        parallelize_with_late_bd(&read(&repo, "lefthook.yml")),
    )
    .unwrap_or_else(|e| panic!("lefthook write: {e}"));
    // Default-quality close, staged export still stale: the classic
    // pre-export index state when the gate runs before bd's entry.
    bd(&repo, &["close", &id1, "-r", EVIDENCE_FREE_REASON]);
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);

    // The gate may run before the bd entry's export lands (lefthook gives
    // no ordering under parallel), so it must carry its own refresh.
    let mut late_bd = spawn_late_bd_entry(&repo);
    let out = run_close_evidence_entry(&repo, &entry_path());

    let combined = combined_output(&out);
    assert!(
        !out.status.success(),
        "a staged default close must be caught even when the bd entry has not exported yet:\n{combined}"
    );
    assert!(
        combined.contains(id1.as_str()) && combined.contains("commit blocked"),
        "the failure must name the offender and block the commit:\n{combined}"
    );
    let _ = late_bd.wait();
}

#[test]
fn late_bd_export_under_parallel_passes_an_evidenced_close() {
    if !bd_available() {
        eprintln!("skipping: bd not found on PATH (the race fixture exports through real bd)");
        return;
    }
    let (_temp, repo, id1, sha) = wired_beads_repo();
    std::fs::write(
        repo.join("lefthook.yml"),
        parallelize_with_late_bd(&read(&repo, "lefthook.yml")),
    )
    .unwrap_or_else(|e| panic!("lefthook write: {e}"));

    // Same race, with a resolving SHA: the refresh lands it in the index
    bd(
        &repo,
        &[
            "close",
            &id1,
            "-r",
            &format!("landed in {sha}; the probe is complete"),
        ],
    );
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);

    let mut late_bd = spawn_late_bd_entry(&repo);
    let out = run_close_evidence_entry(&repo, &entry_path());
    assert!(
        out.status.success(),
        "an evidenced close must pass: {}",
        combined_output(&out)
    );
    let _ = late_bd.wait();
}

#[test]
fn gate_still_scans_when_bd_is_absent() {
    // The gate never depends on bd being installed: no export happens, and
    // the staged export is gated as-is (what the commit carries is exactly
    // what the commit gates).
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    common::pin_local_hooks_path(&repo);
    std::fs::create_dir_all(repo.join(".beads")).unwrap_or_else(|e| panic!(".beads dir: {e}"));
    std::fs::write(
        repo.join(".beads/issues.jsonl"),
        issue_line(("DDL-a1", "fix the frobnicator", "open", None)),
    )
    .unwrap_or_else(|e| panic!("issues.jsonl write: {e}"));
    seed_inited_manifest(&repo);
    init_gates(temp.path(), &repo);
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);
    git(&repo, &["commit", "-q", "-m", "base: open ticket"]);

    std::fs::write(
        repo.join(".beads/issues.jsonl"),
        issue_line(("DDL-a1", "fix the frobnicator", "closed", Some("Closed"))),
    )
    .unwrap_or_else(|e| panic!("issues.jsonl write: {e}"));
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);

    let out = run_close_evidence_entry(&repo, &entry_path_without_bd());
    let combined = combined_output(&out);
    assert!(
        !out.status.success(),
        "a staged default close must fail the gate without bd too:\n{combined}"
    );
    assert!(
        combined.contains("DDL-a1") && combined.contains("commit blocked"),
        "the failure must name the offender and block the commit:\n{combined}"
    );
}

#[test]
fn lefthook_parallel_run_blocks_a_default_close() {
    if !bd_available() || !lefthook_available() {
        eprintln!("skipping: bd/lefthook not found on PATH (end-to-end parallel probe)");
        return;
    }
    let (_temp, repo, id1, _sha) = wired_beads_repo();
    std::fs::write(
        repo.join("lefthook.yml"),
        parallelize_with_late_bd(&read(&repo, "lefthook.yml")),
    )
    .unwrap_or_else(|e| panic!("lefthook write: {e}"));

    bd(&repo, &["close", &id1, "-r", EVIDENCE_FREE_REASON]);
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);

    // Under lefthook's parallel scheduling the gate may scan before bd's
    // export lands — the gate's own refresh keeps the verdict honest.
    let out = std::process::Command::new("lefthook")
        .args(["run", "pre-commit"])
        .current_dir(&repo)
        .env("PATH", entry_path())
        .output()
        .unwrap_or_else(|e| panic!("lefthook run runs: {e}"));
    let combined = combined_output(&out);
    assert!(
        !out.status.success(),
        "lefthook parallel run must block a default close:\n{combined}"
    );
    assert!(
        combined.contains("close-evidence"),
        "the blocking must come from the close-evidence gate:\n{combined}"
    );
}
