//! Integration tests for the commit-citation gate's WIRING (DDL-c0a9.13).
//!
//! `ddl init --gates` installs the `ddl-commit-citation` entry inside a
//! managed commit-msg block (idempotently), and the rendered hook command —
//! parsed back out of lefthook.yml, `{1}` substituted like lefthook does —
//! rejects `feat: x` and accepts `feat(DDL-c0a9): x`. Fixture patterns
//! (manifest seed, stubbed `incitaciones`) follow
//! tests/beads_onclose_gate.rs and tests/gates_command.rs.

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — init with --no-install and one gate read.
const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Unwrap a Result with a labelled panic instead of `.unwrap()`.
fn ok<T, E: std::fmt::Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|e| panic!("{what} failed: {e}"))
}

/// Prepend a stub `incitaciones` so init's skill-install step never hits
/// the network (same hermeticity pattern as tests/gates_command.rs).
fn stub_incitaciones_on_path(cmd: &mut Command, temp: &Path) {
    let bin_dir = temp.join("stub-bin");
    ok(std::fs::create_dir_all(&bin_dir), "mkdir stub-bin");
    let stub = bin_dir.join("incitaciones");
    ok(std::fs::write(&stub, "#!/bin/sh\nexit 0\n"), "write stub");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ok(
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)),
            "chmod stub",
        );
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir.to_path_buf()];
    paths.extend(std::env::split_paths(&inherited));
    if let Ok(joined) = std::env::join_paths(&paths) {
        cmd.env("PATH", joined);
    }
}

/// Seed the manifest so `ddl init --gates` skips the tool-init cascade and
/// goes straight to gates wiring (same shape as tests/beads_onclose_gate.rs).
fn seed_manifest(repo: &Path) {
    let ddl = repo.join(".ddl");
    ok(std::fs::create_dir_all(&ddl), "mkdir .ddl");
    ok(
        std::fs::write(
            ddl.join("manifest.json"),
            r#"{"ddl_version":"0.12.0","migration_state":"none","tools":{},"inited":["bd","dont","ah","pretender","testaruda","vampiro","openspec","specodelic","incitaciones"]}"#,
        ),
        "write manifest",
    );
}

/// A git repo that already carries the fixture beads store plus the init
/// skip-manifest, ready for `ddl init --gates`.
fn init_repo() -> (Command, tempfile::TempDir) {
    let temp = ok(tempfile::tempdir(), "tempdir");
    let repo = temp.path().join("repo");
    ok(std::fs::create_dir_all(repo.join(".beads")), "mkdir .beads");
    write_beads_store(&repo);
    seed_manifest(&repo);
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
    stub_incitaciones_on_path(&mut cmd, temp.path());
    (cmd, temp)
}

/// Run `ddl init --yes --no-install --gates` in the fixture repo.
fn run_gates_init(cmd: &mut Command) {
    cmd.args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
}

/// The `run:` line inside the managed commit-msg block, read back from
/// lefthook.yml — the exact command lefthook will execute.
fn managed_commit_msg_run(repo: &Path) -> String {
    let yml = ok(
        std::fs::read_to_string(repo.join("lefthook.yml")),
        "read lefthook.yml",
    );
    let start = yml
        .find("# ddl:managed:start (commit-msg)")
        .unwrap_or_else(|| panic!("commit-msg managed block missing: {yml}"));
    let end = yml[start..]
        .find("# ddl:managed:end (commit-msg)")
        .unwrap_or_else(|| panic!("commit-msg end marker missing"));
    let span = &yml[start..start + end];
    span.lines()
        .find(|l| l.trim_start().starts_with("run:"))
        .unwrap_or_else(|| panic!("no run: entry in commit-msg span: {span}"))
        .trim()
        .trim_start_matches("run: ")
        .to_string()
}

#[test]
fn init_wires_commit_msg_block_idempotently() {
    let (mut cmd, temp) = init_repo();
    run_gates_init(&mut cmd);
    let repo = temp.path().join("repo");
    let yml = ok(
        std::fs::read_to_string(repo.join("lefthook.yml")),
        "read lefthook.yml",
    );
    assert!(
        yml.contains("# ddl:managed:start (commit-msg)")
            && yml.contains("run: ddl gates commit-citation {1}"),
        "the managed commit-msg block must carry the citation gate: {yml}"
    );
    // WHY: a managed span glued outside `commands:` is the espectacular
    // mangle class.
    let block_start = yml.find("# ddl:managed:start (commit-msg)").unwrap();
    assert!(
        yml[..block_start].contains("commit-msg:")
            && yml[..block_start].rfind("commands:").is_some(),
        "managed block must live inside commit-msg commands:: {yml}"
    );

    // Second run: byte-identical wiring (Unchanged, no duplicate blocks).
    let before = ok(
        std::fs::read_to_string(repo.join("lefthook.yml")),
        "read lefthook.yml",
    );
    let (mut cmd2, _temp2) = init_repo();
    cmd2.current_dir(&repo);
    run_gates_init(&mut cmd2);
    let after = ok(
        std::fs::read_to_string(repo.join("lefthook.yml")),
        "read lefthook.yml",
    );
    assert_eq!(
        after, before,
        "re-run must be byte-identical (no duplicate blocks)"
    );
    assert_eq!(
        after.matches("# ddl:managed:start (commit-msg)").count(),
        1,
        "exactly one commit-msg managed block after re-run"
    );
}

#[test]
fn managed_block_command_rejects_and_accepts_through_the_hook_path() {
    let (mut cmd, temp) = init_repo();
    run_gates_init(&mut cmd);
    let repo = temp.path().join("repo");

    // Execute the rendered hook command, not just the verb: parse the run
    // line back out of lefthook.yml and substitute {1} as lefthook would.
    let run = managed_commit_msg_run(&repo);
    assert_eq!(run, "ddl gates commit-citation {1}", "shipped rendering");

    // `feat: x` — no citation → the hook fails the commit (exit 1).
    let out = invoke_rendered(
        &repo,
        &hook_command(&run, &write_msg(temp.path(), "feat: x\n")),
    )
    .failure()
    .get_output()
    .clone();
    assert_eq!(out.status.code(), Some(1), "the hook must exit 1 on FAIL");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(stderr.contains("no known ticket id"), "stderr: {stderr}");

    // `feat(DDL-c0a9): x` — cites a known id → the hook passes (exit 0).
    invoke_rendered(
        &repo,
        &hook_command(&run, &write_msg(temp.path(), "feat(DDL-c0a9): x\n")),
    )
    .success();
}

/// Write the fixture `.beads/issues.jsonl` the gate verifies citations
/// against (same fixture as tests/commit_citation_gate.rs).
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

/// Write `content` to the commit-msg file and return its path string —
/// the value git/lefthook passes as `{1}`.
fn write_msg(temp: &Path, content: &str) -> String {
    let msg = temp.join("COMMIT_EDITMSG");
    ok(std::fs::write(&msg, content), "write commit msg");
    msg.display().to_string()
}

/// Substitute the message-file path for `{1}` in the rendered hook
/// command — exactly the interpolation lefthook performs.
fn hook_command(run: &str, msg_path: &str) -> String {
    run.replace("{1}", msg_path)
}

/// Execute the rendered command line from the repo, as lefthook would.
fn invoke_rendered(repo: &Path, rendered: &str) -> assert_cmd::assert::Assert {
    let mut parts = rendered.split_whitespace();
    let program = parts.next().expect("run line has a program");
    let mut invoke =
        Command::cargo_bin(program).unwrap_or_else(|e| panic!("cargo bin {program}: {e}"));
    common::clean_git_env(&mut invoke);
    invoke.current_dir(repo).timeout(CMD_TIMEOUT);
    invoke.args(parts.collect::<Vec<_>>()).assert()
}
