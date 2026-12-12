//! Integration tests for `ddl init --gates`.
//!
//! Acceptance (DDL-6zn.2): `ddl init -y --gates` in a fresh repo yields
//! lefthook hard gates (managed blocks INSIDE `commands:`), tool-data
//! .gitignore entries, beads no-db stamping — idempotent on re-run.

mod common;
use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — init with --no-install should be instant.
const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Prepend a stub `incitaciones` executable to the child's PATH so init's
/// skill-install step runs the stub instead of a real `npx --yes` network
/// install (CI hermeticity — see tests/init_noninteractive.rs).
fn stub_incitaciones_on_path(cmd: &mut Command, temp: &tempfile::TempDir) {
    let bin_dir = temp.path().join("stub-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let stub = bin_dir.join("incitaciones");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    cmd.env("PATH", std::env::join_paths(paths).unwrap());
}

fn ddl_cmd() -> (Command, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    stub_incitaciones_on_path(&mut cmd, &temp);
    (cmd, temp)
}

fn read(temp: &Path, rel: &str) -> String {
    std::fs::read_to_string(temp.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

#[test]
fn help_advertises_gates_flag() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.arg("init").arg("--help");
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .success()
        .stdout(predicates::str::contains("--gates"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("--gates"),
        "output should contain expected text"
    );
}

#[test]
fn gates_wires_lefthook_gitignore_and_beads_in_fresh_repo() {
    let (mut cmd, temp) = ddl_cmd();
    cmd.args(["init", "--yes", "--no-install", "--gates"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();

    // lefthook.yml: both hooks, managed blocks inside commands:
    let lefthook = read(temp.path(), "lefthook.yml");
    assert!(lefthook.contains("# ddl:managed:start (pre-commit)"));
    assert!(lefthook.contains("# ddl:managed:start (pre-push)"));
    assert!(lefthook.contains("run: ah check"));
    // DDL-sl9: the pre-commit gate must scan the files the commit contains.
    // `--diff-only` diffs the *unstaged* tree, which is empty at pre-commit
    // time (everything is already staged), so it silently checked nothing.
    // `--staged` has the semantics the hook context needs, and it keeps
    // DDL-3fd's intent (a commit that does not touch files carrying
    // pre-existing violations is not blocked).
    assert!(lefthook.contains("run: pretender check --staged --mode gate"));
    assert!(!lefthook.contains("pretender check --diff-only --mode gate"));
    // DDL-3fd: spk lint targets the specs corpus and tolerates exit 2
    // (nothing-to-lint) — plain-openspec repos without specodelic frontmatter
    // must not be blocked until they adopt the dual format.
    assert!(lefthook.contains("run: spk lint openspec/specs || test $? -eq 2"));
    // ...but a real violation exit (≠ 0/2) still gates: the template must
    // keep the || rescue scoped to exit 2 only.
    assert!(!lefthook.contains("spk lint openspec/specs || true"));
    // DDL-c0a9.12: the close-evidence gate is armed by default, invoking the
    // shipped gate verb; the command re-exports the tracked beads export
    // itself, so the scan sees the post-export index even under lefthook
    // `parallel: true` (no ordering guarantee there).
    assert!(lefthook.contains("    ddl-close-evidence:\n      run: |\n"));
    assert!(lefthook.contains("        ddl gates close-evidence --staged"));
    assert!(lefthook.contains("        if bd export -o .beads/issues.jsonl 2>/dev/null; then"));
    for line in lefthook.lines() {
        if line.contains("ddl-ah-check")
            || line.contains("ddl-pretender-gate")
            || line.contains("ddl-close-evidence:")
        {
            assert!(
                line.starts_with("    "),
                "managed entry not inside commands:: {line:?}"
            );
        }
    }

    // .gitignore: tool data dirs
    let gitignore = read(temp.path(), ".gitignore");
    assert!(gitignore.contains(".testaruda/"));
    assert!(gitignore.contains(".pretender/"));

    // beads: no-db stamped, ticket-schema validation span armed with the
    // close gate (DDL-c0a9.21)
    let beads = read(temp.path(), ".beads/config.yaml");
    assert!(beads.contains("no-db: true"));
    assert!(beads.contains("on-close: error"));
}

#[test]
fn gates_is_idempotent_on_rerun() {
    let (mut cmd, temp) = ddl_cmd();
    cmd.args(["init", "--yes", "--no-install", "--gates"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();

    let lefthook_before = read(temp.path(), "lefthook.yml");
    let gitignore_before = read(temp.path(), ".gitignore");

    let (mut cmd2, _temp2) = ddl_cmd();
    cmd2.current_dir(temp.path());
    stub_incitaciones_on_path(&mut cmd2, &temp);
    cmd2.args(["init", "--yes", "--no-install", "--gates"]);
    cmd2.timeout(CMD_TIMEOUT);
    cmd2.assert().success();

    assert_eq!(
        read(temp.path(), "lefthook.yml"),
        lefthook_before,
        "lefthook.yml must be byte-identical on re-run (no duplicate blocks)"
    );
    assert_eq!(
        read(temp.path(), ".gitignore"),
        gitignore_before,
        ".gitignore must not gain duplicate entries on re-run"
    );
    assert_eq!(
        lefthook_before
            .matches("# ddl:managed:start (pre-commit)")
            .count(),
        1
    );
}
