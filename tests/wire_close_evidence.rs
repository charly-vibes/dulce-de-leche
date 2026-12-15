//! Integration tests: the `ddl-close-evidence` entry wired into the
//! managed pre-commit block (DDL-c0a9.12, slice 2 of DDL-myoo) — the
//! `ddl init --gates` side.
//!
//! Acceptance pinned here:
//! - `ddl init --gates` installs the entry; a second run reports the
//!   lefthook wiring unchanged (idempotent)
//! - `gates.close_evidence = ""` in `.ddl/config.toml` omits the entry,
//!   and the doctor agrees (no `ddl.repo.gates` finding)
//!
//! The ordering invariant (the gate must see the post-export index under
//! lefthook `parallel: true`) lives in tests/close_evidence_race.rs —
//! these files are split to stay under the pretender per-file ceilings.
//!
//! Failure results are unwrapped via `unwrap_or_else(panic!)` — this file
//! must stay under the pretender unwraps ceiling for test files.

mod common;

use assert_cmd::Command;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// `ddl` in `repo`, hook-env stripped.
fn ddl_cmd(repo: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("ddl binary builds: {e}"));
    common::clean_git_env(&mut cmd);
    common::clean_ddl_env_assert(&mut cmd);
    common::with_hermetic_git_env_assert(&mut cmd);
    cmd.current_dir(repo).timeout(CMD_TIMEOUT);
    cmd
}

/// Prepend a stub `incitaciones` so init's skill-install step never hits
/// the network (same hermeticity pattern as tests/gates_command.rs).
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

/// Run `git` in `repo`, asserting success, returning trimmed stdout.
fn git(repo: &Path, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new("git");
    common::with_hermetic_git_env(&mut cmd);
    let out = cmd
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

/// Seed the manifest trick (tests/beads_onclose_gate.rs): record every
/// cascade candidate as inited so `ddl init --gates` skips the tool-init
/// phase and goes straight to wiring.
fn seed_inited_manifest(repo: &Path) {
    std::fs::create_dir_all(repo.join(".ddl")).unwrap_or_else(|e| panic!(".ddl dir: {e}"));
    std::fs::write(
        repo.join(".ddl/manifest.json"),
        r#"{"ddl_version":"0.12.0","migration_state":"none","tools":{},"inited":["bd","dont","ah","pretender","testaruda","vampiro","openspec","specodelic","incitaciones"]}"#,
    )
    .unwrap_or_else(|e| panic!("manifest write: {e}"));
}

/// Run `ddl init --yes --no-install --gates` in `repo` (hermetic skill
/// stub), asserting success.
fn init_gates(temp: &Path, repo: &Path) {
    let mut cmd = ddl_cmd(repo);
    stub_incitaciones_on_path(&mut cmd, temp);
    cmd.args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
}

fn read(repo: &Path, rel: &str) -> String {
    std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// The managed pre-commit span of a wired lefthook.yml: the text between the
/// hook-specific marker pair (4-space command indent). Panics when either
/// marker is missing — a wired file always carries the block.
fn managed_pre_commit_block(yml: &str) -> String {
    let start = yml
        .find("    # ddl:managed:start (pre-commit)")
        .unwrap_or_else(|| panic!("managed pre-commit block missing: {yml}"));
    let end = yml[start..]
        .find("    # ddl:managed:end (pre-commit)")
        .unwrap_or_else(|| panic!("managed pre-commit end marker missing: {yml}"))
        + start;
    yml[start..end].to_string()
}

/// A git repo wired by `ddl init --gates` (no bd required), with one open
/// ticket committed in the tracked export; returns (temp, repo).
fn wired_repo_with_open_ticket() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    common::strip_local_hooks_path(&repo);
    std::fs::create_dir_all(repo.join(".beads")).unwrap_or_else(|e| panic!(".beads dir: {e}"));
    std::fs::write(
        repo.join(".beads/issues.jsonl"),
        issue_line(("DDL-a1", "fix the frobnicator", "open", None)),
    )
    .unwrap_or_else(|e| panic!("issues.jsonl write: {e}"));
    seed_inited_manifest(&repo);
    // -f: a global core.excludesFile with `.beads/` (common on bd hosts)
    // would otherwise refuse the add; bd's own hook force-adds too.
    // Commit BEFORE init_gates: `ddl init` cascades into tool inits
    // (e.g. `wai init`) that make their own setup commit — staging after
    // init risks that commit consuming the fixture's staged export.
    git(&repo, &["add", "-f", ".beads/issues.jsonl"]);
    git(&repo, &["commit", "-q", "-m", "base: open ticket"]);
    init_gates(temp.path(), &repo);
    (temp, repo)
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

#[test]
fn init_installs_the_close_evidence_entry_idempotently() {
    let (temp, repo) = wired_repo_with_open_ticket();

    let wired = read(&repo, "lefthook.yml");
    assert!(
        wired.contains("    ddl-close-evidence:\n      run: |\n"),
        "wired lefthook.yml must carry the entry: {wired}"
    );
    assert!(
        wired.contains("        ddl gates close-evidence --staged\n"),
        "the entry must invoke the shipped gate verb: {wired}"
    );
    // Canonical ordering: the managed block sits after the `bd` entry, so
    // sequential mode runs the gate after bd's export; the self-export
    // covers the `parallel: true` case (see tests/close_evidence_race.rs).
    let bd_entry = wired
        .find("run: bd hooks run pre-commit")
        .unwrap_or_else(|| panic!("bd entry in {wired}"));
    let block = wired
        .find("# ddl:managed:start (pre-commit)")
        .unwrap_or_else(|| panic!("managed block in {wired}"));
    assert!(
        bd_entry < block,
        "managed block must follow the bd entry: {wired}"
    );

    // Second run: Unchanged — the report says so and the file is
    // byte-identical (no duplicate blocks).
    let before = read(&repo, "lefthook.yml");
    let mut cmd = ddl_cmd(&repo);
    stub_incitaciones_on_path(&mut cmd, temp.path());
    let out = cmd
        .args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success()
        .get_output()
        .clone();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        // Merged init now reports the wiring via the combined gates summary
        // ("gates wired: lefthook unchanged, …") rather than a per-file line.
        stdout.contains("lefthook unchanged"),
        "second init must report the lefthook wiring unchanged: {stdout}"
    );
    assert_eq!(
        read(&repo, "lefthook.yml"),
        before,
        "rerun must be byte-identical"
    );
    assert_eq!(
        before.matches("    ddl-close-evidence:").count(),
        1,
        "exactly one entry — no duplicates"
    );
}

#[test]
fn config_empty_string_omits_the_entry() {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let repo = temp.path().to_path_buf();
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "test@test"]);
    git(&repo, &["config", "user.name", "test"]);
    seed_inited_manifest(&repo);
    std::fs::write(
        repo.join(".ddl/config.toml"),
        "[gates]\nclose_evidence = \"\"\n",
    )
    .unwrap_or_else(|e| panic!("config write: {e}"));

    init_gates(temp.path(), &repo);
    let wired = read(&repo, "lefthook.yml");
    // Assert on the managed block span only: the template's ordering header
    // legitimately mentions `ddl-close-evidence`, so a whole-file grep
    // cannot prove omission.
    let block = managed_pre_commit_block(&wired);
    assert!(
        !block.contains("ddl-close-evidence"),
        "Some(\"\") must omit the entry from the managed block: {block}"
    );
    assert!(
        wired.contains("    ddl-ah-check:"),
        "the other entries stay armed: {wired}"
    );

    // The doctor agrees: a repo-owned opt-out is not a gates finding.
    let out = ddl_cmd(&repo)
        .args(["doctor", "--json"])
        .assert()
        .success()
        .get_output()
        .clone();
    let envelope: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("valid JSON envelope: {e}"));
    let checks = envelope["data"]["repo"]["checks"]
        .as_array()
        .unwrap_or_else(|| panic!("repo.checks array"));
    let findings: Vec<_> = checks
        .iter()
        .filter(|c| c["check"] == "ddl.repo.gates" && c["level"] != "pass")
        .collect();
    assert!(
        findings.is_empty(),
        "a config-omitted entry is repo-owned, not drift: {findings:?}"
    );
}
