//! Integration tests for the phase-2 relocation `ddl migrate` (openspec
//! change `relocate-tool-state-into-dot-ddl`, tasks 4.1–4.9).
//!
//! Purpose: one reviewable git commit moves every eligible tool's tracked
//! state into `.ddl/<tool>/` with `git mv`, machine-local state with a
//! filesystem rename, re-points `core.hooksPath` before that commit, and
//! refuses or skips — with reasons — everything it must not touch.
//!
//! Responsibilities: cover the spec scenarios *Tracked state relocated*,
//! *Dirty tree refused*, *Tool below its relocation floor* (unbound — no
//! dot-ddl scenario), *Non-relocatable tool reported*, *Content stays
//! visible*, *Legacy pins file retired*, *Re-run is a no-op*, *Revert
//! restores the layout*, *Machine-local state moved with it*, *Beads hooks
//! path rewritten*, *Relocation commit fails*, and *Other clone completes
//! the move*, plus the hard-coded-path reference listing (task 4.8, no
//! spec scenario — unbound deliberately).
//!
//! DDL-0p6t adds the tracked-scope guard: a run whose migration scope
//! holds git-tracked paths refuses before anything moves or is written,
//! and `--force` proceeds with a prominent warning — so the tracked-state
//! scenarios here run with `--force`, and every scenario that moves only
//! untracked state stays force-less. DDL-abwi reshapes the pins decision:
//! the legacy file is removed whenever a declaration exists, announced,
//! without --force (exempt from the guard).
//!
//! Rationale: the tickets bind these tests in espectacular by function
//! name, so each name starts with its ticket's Meter filter prefix
//! (`tracked_ refuse_ skip_ legacy_pins_ idempotent_ revert_ references_
//! local_state_ hooks_ rollback_ second_clone_`).

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::process::Command as StdCommand;
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// A `ddl` command at `root`: hook-exported git env stripped, global git
/// config pointed at an empty stand-in (host hooksPath and identity never
/// leak into fixture commits), commit identity from the environment.
fn ddl_cmd(root: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    // The invoking shell's BEADS_DIR/DDL_* (this repo exports
    // BEADS_DIR=.ddl/beads for bd) must not redirect the migration's
    // state resolution away from the fixture.
    common::clean_ddl_env_assert(&mut cmd);
    cmd.env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com");
    cmd.current_dir(root).timeout(CMD_TIMEOUT);
    cmd
}

/// Git with an isolated hooks dir, stripped hook env and a hermetic global
/// config, so fixture setup commits run no hooks (doctor_root.rs pattern).
fn git(root: &Path, args: &[&str]) {
    let hooks_dir = root.join(".githooks");
    std::fs::create_dir_all(&hooks_dir).unwrap();
    let out = StdCommand::new("git")
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks_dir.display()))
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Commit everything under `root` (setup helper).
fn commit_all(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

/// A git repo with a committed `.ddl/` (manifest + `tools.lock` pinning
/// `pins`) so the relocation's clean-tree gate starts green.
fn repo_fixture(pins: &[(&str, &str)]) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir_all(root.join(".ddl")).unwrap();
    std::fs::write(
        root.join(".ddl/manifest.json"),
        r#"{"ddl_version":"0.13.0","migration_state":"none","tools":{}}"#,
    )
    .unwrap();
    let mut lock = "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n".to_string();
    for (tool, version) in pins {
        lock.push_str(&format!("\n[tools.{tool}]\nversion = \"{version}\"\n"));
    }
    std::fs::write(root.join(".ddl/tools.lock"), lock).unwrap();
    git(root, &["init", "-q"]);
    commit_all(root, "fixture: committed .ddl state");
    temp
}

/// Tracked legacy state at `dir` (one committed file inside).
fn tracked_legacy(root: &Path, dir: &str, file: &str, contents: &str) {
    let path = root.join(dir);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join(file), contents).unwrap();
    commit_all(root, &format!("fixture: track {dir}"));
}

/// Output of one `ddl migrate` run: combined stdout and stderr (reports
/// print to stdout, refusals and hook output surface on stderr) plus the
/// exit status.
struct MigrateRun {
    output: String,
    success: bool,
}

/// Run `ddl migrate` at `root` with `extra` arguments (e.g. `&["--force"]`).
fn run_migrate(root: &Path, extra: &[&str]) -> MigrateRun {
    let out = ddl_cmd(root)
        .args(["--human", "migrate"])
        .args(extra)
        .assert()
        .get_output()
        .clone();
    MigrateRun {
        output: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        success: out.status.success(),
    }
}

/// dot-ddl / Relocation Migration / *Tracked state relocated*: a tracked
/// `.wai/` whose locked version meets its floor moves to `.ddl/wai/` in
/// ONE commit — history preserved (`git log --follow`), no tracked file
/// deleted (the DDL-0p6t guarantee), tree clean afterwards.
#[test]
fn tracked_state_relocated_in_one_commit_history_preserved() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        run.output.contains("⚠ --force: relocating"),
        "a run over tracked migration scope must announce the override, got:\n{}",
        run.output
    );

    assert!(
        root.join(".ddl/wai/resources.toml").is_file(),
        "tracked state must live at .ddl/wai/ after the run"
    );
    assert!(
        !root.join(".wai").exists(),
        "the legacy root path must be gone"
    );
    assert_eq!(
        porcelain(root),
        "",
        "the relocation commit must leave the tree clean"
    );

    // Exactly one new commit, with the binding message.
    let subject = git_out(root, &["log", "--format=%s", "-n", "2"]);
    assert!(
        subject.starts_with("chore(ddl): relocate tool state into .ddl/"),
        "the relocation commit message is binding, got:\n{subject}"
    );

    // History preserved: --follow reaches the pre-move commit.
    let followed = git_out(
        root,
        &[
            "log",
            "--follow",
            "--format=%s",
            "--",
            ".ddl/wai/resources.toml",
        ],
    );
    assert!(
        followed.contains("fixture: track .wai"),
        "git log --follow must show pre-move history, got:\n{followed}"
    );

    // No tracked file deleted: the relocation diff adds nothing and
    // deletes nothing — pure renames (D4).
    let name_status = git_out(root, &["show", "--name-status", "--format=", "HEAD"]);
    assert!(
        !name_status.lines().any(|l| l.starts_with('D')),
        "the relocation commit must delete no tracked file, got:\n{name_status}"
    );
    assert!(
        name_status.lines().any(|l| l.starts_with('R')),
        "the relocation diff must be detected as renames, got:\n{name_status}"
    );
}

/// dot-ddl / Relocation Migration / *Dirty tree refused*: a non-empty
/// `git status --porcelain` exits 1 and moves nothing.
#[test]
fn refuse_dirty_tree_without_moving_anything() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    std::fs::write(root.join("scratch.txt"), "uncommitted\n").unwrap();

    let run = run_migrate(root, &[]);
    assert!(!run.success, "a dirty tree must refuse: {}", run.output);
    assert!(
        root.join(".wai/resources.toml").is_file(),
        "nothing may move on a dirty tree"
    );
    assert!(
        !root.join(".ddl/wai").exists(),
        "no destination may be created on a dirty tree"
    );
    assert_eq!(
        git_out(root, &["rev-list", "--count", "HEAD"]),
        "2\n",
        "a refused run must create no commit"
    );
}

/// Relocation Migration / *Tool below its relocation floor* (task 4.2; no
/// dot-ddl scenario of its own — unbound deliberately): a locked version
/// below the registry floor is skipped with the floor named.
#[test]
fn skip_tool_below_floor_names_floor() {
    let temp = repo_fixture(&[("vampiro", "0.1.0")]);
    let root = temp.path();
    tracked_legacy(root, ".vampiro", "ledger.toml", "entries = []\n");

    let run = run_migrate(root, &[]);
    assert!(
        run.success,
        "a below-floor skip is not an error: {}",
        run.output
    );
    assert!(
        root.join(".vampiro/ledger.toml").is_file(),
        "a below-floor tool must stay at its legacy path"
    );
    assert!(
        !root.join(".ddl/vampiro").exists(),
        "no destination may be created for a below-floor tool"
    );
    assert!(
        run.output.contains("999.0.0"),
        "the skip must name the floor version, got:\n{}",
        run.output
    );
}

/// dot-ddl / Root Artifact Policy / *Non-relocatable tool reported*:
/// lefthook.yml is reported with its reason and never moved.
#[test]
fn skip_non_relocatable_reported_with_reason() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    std::fs::write(root.join("lefthook.yml"), "pre-commit:\n  commands:\n").unwrap();
    commit_all(root, "fixture: track lefthook.yml");

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        root.join("lefthook.yml").is_file(),
        "a non-relocatable tool's config must stay at the root"
    );
    assert!(
        !root.join(".ddl/lefthook").exists(),
        "no destination may be created for a non-relocatable tool"
    );
    assert!(
        run.output.contains("lefthook"),
        "the skip must name lefthook, got:\n{}",
        run.output
    );
    assert!(
        run.output.contains("fixed repository-root location"),
        "the skip must carry the registry reason, got:\n{}",
        run.output
    );
}

/// dot-ddl / Root Artifact Policy / *Content stays visible*: openspec/ and
/// BRIEF.md remain at the repository root — ddl relocates tool state only.
#[test]
fn skip_content_stays_visible_at_root() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    std::fs::create_dir_all(root.join("openspec/specs")).unwrap();
    std::fs::write(root.join("openspec/specs/x.md"), "# spec\n").unwrap();
    std::fs::write(root.join("BRIEF.md"), "# brief\n").unwrap();
    commit_all(root, "fixture: track content artifacts");

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        root.join("openspec/specs/x.md").is_file(),
        "openspec/ must stay at the root"
    );
    assert!(
        root.join("BRIEF.md").is_file(),
        "BRIEF.md must stay at the root"
    );
}

/// dot-ddl / Relocation Migration / *Legacy pins file retired* (DDL-abwi):
/// once a `.ddl/tools.toml` declaration exists nothing reads the legacy
/// `versions.ddl.toml`, so migrate removes it — `git rm`-ed when tracked,
/// WITHOUT --force (the removal is announced and exempt from the
/// DDL-0p6t guard), and names any pins that differed from the declaration.
#[test]
fn legacy_pins_removed_once_declaration_exists_without_force() {
    // Matching pins: removed, `git rm` inside the relocation commit.
    let temp = repo_fixture(&[]);
    let root = temp.path();
    std::fs::write(root.join(".ddl/tools.toml"), "[tools]\nwai = \"999.0.0\"\n").unwrap();
    std::fs::write(
        root.join("versions.ddl.toml"),
        "[tools]\nwai = \"999.0.0\"\n",
    )
    .unwrap();
    commit_all(root, "fixture: track declaration and pins");

    let run = run_migrate(root, &[]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        !root.join("versions.ddl.toml").exists(),
        "a legacy pins file beside a declaration must be removed"
    );
    assert!(
        run.output.contains("removed versions.ddl.toml"),
        "the removal must be announced, got:\n{}",
        run.output
    );
    let name_status = git_out(root, &["show", "--name-status", "--format=", "HEAD"]);
    assert!(
        name_status
            .lines()
            .any(|l| l.starts_with('D') && l.contains("versions.ddl.toml")),
        "the pins file must be git rm-ed in the relocation commit, got:\n{name_status}"
    );

    // Differing pins: still removed, and the differing tool is named —
    // the declaration is authoritative (the legacy file is unread).
    let temp2 = repo_fixture(&[]);
    let root2 = temp2.path();
    std::fs::write(
        root2.join(".ddl/tools.toml"),
        "[tools]\nwai = \"999.0.0\"\n",
    )
    .unwrap();
    std::fs::write(
        root2.join("versions.ddl.toml"),
        "[tools]\nwai = \"2026.11.17\"\n",
    )
    .unwrap();
    commit_all(root2, "fixture: track declaration and pins");

    let run2 = run_migrate(root2, &[]);
    assert!(run2.success, "migrate must succeed: {}", run2.output);
    assert!(
        !root2.join("versions.ddl.toml").exists(),
        "a differing legacy pins file is removed too — the declaration is authoritative"
    );
    assert!(
        run2.output.contains("its legacy pins differed for: wai"),
        "the differing tool must be named, got:\n{}",
        run2.output
    );
}

/// dot-ddl / Relocation Migration / *Self pins source is kept*: a repo that
/// compiles ddl itself (Cargo.toml package `dulce-de-leche`) embeds
/// `versions.ddl.toml` at build time (`src/manifest.rs` include_str!), so
/// migrate keeps the file even beside a declaration — retiring it broke
/// `cargo build` in ddl's own repository.
#[test]
fn self_source_repo_keeps_versions_pins() {
    let temp = repo_fixture(&[]);
    let root = temp.path();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"dulce-de-leche\"\n",
    )
    .unwrap();
    std::fs::write(root.join(".ddl/tools.toml"), "[tools]\nwai = \"999.0.0\"\n").unwrap();
    std::fs::write(
        root.join("versions.ddl.toml"),
        "[tools]\nwai = \"2026.11.17\"\n",
    )
    .unwrap();
    commit_all(root, "fixture: self repo with declaration and pins");

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        root.join("versions.ddl.toml").is_file(),
        "the self source repo keeps its build-time pins file"
    );
    assert!(
        run.output.contains("kept versions.ddl.toml"),
        "the keep must be announced with the build-time reason, got:\n{}",
        run.output
    );
}

/// dot-ddl / Relocation Migration / *Re-run is a no-op*: a second run
/// reports nothing to relocate and creates no commit.
#[test]
fn idempotent_second_run_creates_no_commit() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    let first = run_migrate(root, &["--force"]);
    assert!(first.success, "first run must succeed: {}", first.output);
    let head_after_first = git_out(root, &["rev-parse", "HEAD"]);

    // The re-run plans no tools (the legacy dir is gone), so the guard
    // stays quiet without --force.
    let second = run_migrate(root, &[]);
    assert!(second.success, "second run must succeed: {}", second.output);
    assert_eq!(
        git_out(root, &["rev-parse", "HEAD"]),
        head_after_first,
        "the re-run must create no commit"
    );
    assert!(
        second.output.contains("Nothing to relocate"),
        "the re-run must report that there is nothing to relocate, got:\n{}",
        second.output
    );
    assert_eq!(porcelain(root), "", "the re-run must leave the tree clean");
}

/// dot-ddl / Relocation Migration / *Revert restores the layout*: `git
/// revert` on the relocation commit plus the `core.hooksPath` reset ddl
/// printed puts every tool back on its legacy path.
#[test]
fn revert_restores_legacy_layout() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    // bd relocated too: tracked export plus an ignored per-machine dir.
    let beads = root.join(".beads");
    std::fs::create_dir_all(beads.join("hooks")).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{\"id\":\"ddl-1\"}\n").unwrap();
    std::fs::create_dir_all(beads.join("embeddeddolt")).unwrap();
    std::fs::write(beads.join("embeddeddolt/db"), "dolt\n").unwrap();
    std::fs::write(root.join(".gitignore"), "# data\n.beads/embeddeddolt/\n").unwrap();
    commit_all(root, "fixture: track beads export");
    git(root, &["config", "core.hooksPath", ".beads/hooks"]);

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(root.join(".ddl/wai/resources.toml").is_file());
    assert!(root.join(".ddl/beads/issues.jsonl").is_file());
    assert!(
        root.join(".ddl/beads/embeddeddolt/db").is_file(),
        "ignored machine-local state must move with the tool"
    );

    // The printed revert recipe names the commit-undo and the hooksPath.
    assert!(
        run.output.contains("git revert"),
        "the recipe must name git revert, got:\n{}",
        run.output
    );
    assert!(
        run.output
            .contains("git config core.hooksPath .beads/hooks"),
        "the recipe must print the hooksPath reset, got:\n{}",
        run.output
    );

    git(root, &["revert", "--no-edit", "HEAD"]);
    git(root, &["config", "core.hooksPath", ".beads/hooks"]);

    assert!(
        root.join(".wai/resources.toml").is_file(),
        "revert must put wai's tracked state back at the legacy path"
    );
    assert!(
        root.join(".beads/issues.jsonl").is_file(),
        "revert must put bd's tracked export back at the legacy path"
    );
    let hooks = git_out(root, &["config", "--get", "core.hooksPath"]);
    assert_eq!(hooks, ".beads/hooks\n", "the reset must restore hooksPath");
}

/// Task 4.8 (design Risks — hard-coded legacy paths; no spec scenario,
/// unbound deliberately): tracked text files mentioning moved legacy paths
/// are LISTED, not rewritten.
#[test]
fn references_listed_not_rewritten() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    let beads = root.join(".beads");
    std::fs::create_dir_all(&beads).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{}\n").unwrap();
    commit_all(root, "fixture: track beads export");
    std::fs::write(
        root.join("README.md"),
        "# docs\nThe pipeline state lives in .wai/resources.toml.\n",
    )
    .unwrap();
    std::fs::write(
        root.join("justfile"),
        "hooks:\n    git config core.hooksPath .beads/hooks\n",
    )
    .unwrap();
    commit_all(root, "fixture: track referencing docs");

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);
    assert!(
        root.join(".ddl/wai/resources.toml").is_file(),
        "the relocation itself must still happen"
    );
    assert!(
        run.output.contains("README.md"),
        "the referencing tracked file must be listed, got:\n{}",
        run.output
    );
    assert!(
        run.output.contains("justfile"),
        "the referencing tracked file must be listed, got:\n{}",
        run.output
    );
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    assert!(
        readme.contains(".wai/resources.toml"),
        "references must not be rewritten, got:\n{readme}"
    );
}

/// dot-ddl / Relocation Migration / *Machine-local state moved with it*:
/// the ignored, live bd database moves in the same run and the tool keeps
/// listing the same issues (via the shim contract: BEADS_DIR=.ddl/beads).
#[test]
fn local_state_moves_with_tracked_state() {
    let temp = repo_fixture(&[]);
    let root = temp.path();
    let beads = root.join(".beads");
    std::fs::create_dir_all(beads.join("embeddeddolt")).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{\"id\":\"ddl-1\"}\n").unwrap();
    std::fs::write(beads.join("embeddeddolt/db"), "dolt\n").unwrap();
    std::fs::write(root.join(".gitignore"), "# data\n.beads/embeddeddolt/\n").unwrap();
    commit_all(root, "fixture: track beads export");

    // The fake `bd` resolves its store the way the shim leaves it for an
    // env-only tool: BEADS_DIR when set, else the legacy root path.
    let fake_bin = tempfile::tempdir().unwrap();
    std::fs::write(
        fake_bin.path().join("bd"),
        "#!/usr/bin/env sh\ndir=\"${BEADS_DIR:-.beads}\"\ncat \"$dir/issues.jsonl\"\n",
    )
    .unwrap();
    let make_bd_executable = StdCommand::new("chmod")
        .args(["+x", &fake_bin.path().join("bd").to_string_lossy()])
        .status()
        .unwrap();
    assert!(make_bd_executable.success());

    let bd_ready = |beads_dir: Option<&str>| {
        let mut cmd = StdCommand::new(fake_bin.path().join("bd"));
        cmd.arg("ready").current_dir(root);
        // The unset case must stay unset: a shell-exported BEADS_DIR
        // would stand in for the legacy-path fallback under test.
        for var in ["BEADS_DIR", "BEADS_DB"] {
            cmd.env_remove(var);
        }
        if let Some(dir) = beads_dir {
            cmd.env("BEADS_DIR", dir);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let before = bd_ready(None);

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);

    assert!(
        root.join(".ddl/beads/issues.jsonl").is_file(),
        "the tracked export must move"
    );
    assert!(
        root.join(".ddl/beads/embeddeddolt/db").is_file(),
        "the ignored live database must move in the same run"
    );
    assert!(
        !root.join(".beads").exists(),
        "the legacy path must be gone — nothing left behind"
    );
    assert_eq!(
        porcelain(root),
        "",
        "the ignored database must stay ignored at its new location"
    );

    // After the relocation the shim injects BEADS_DIR=.ddl/beads; the same
    // issues list comes out.
    let after = bd_ready(Some(".ddl/beads"));
    assert_eq!(
        before, after,
        "bd must list the same issues before and after"
    );
}

/// dot-ddl / Relocation Migration / *Beads hooks path rewritten*:
/// `core.hooksPath` is re-pointed after the moves and before the commit,
/// so the relocation commit itself runs the hooks from their new
/// location — and every later commit keeps running them.
#[test]
fn hooks_path_rewritten_and_commit_runs_moved_hooks() {
    let temp = repo_fixture(&[]);
    let root = temp.path();
    let beads = root.join(".beads");
    std::fs::create_dir_all(beads.join("hooks")).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{}\n").unwrap();
    // The hook stamps every run into a file at the repo root (git runs
    // hooks with the worktree root as cwd).
    std::fs::write(
        beads.join("hooks/pre-commit"),
        "#!/usr/bin/env sh\nprintf 'ran\\n' >> hook-runs.log\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            beads.join("hooks/pre-commit"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    commit_all(root, "fixture: track beads hooks");
    git(root, &["config", "core.hooksPath", ".beads/hooks"]);

    let run = run_migrate(root, &["--force"]);
    assert!(run.success, "migrate must succeed: {}", run.output);

    let hooks = git_out(root, &["config", "--get", "core.hooksPath"]);
    assert_eq!(
        hooks, ".ddl/beads/hooks\n",
        "core.hooksPath must point at the relocated hooks"
    );
    assert!(
        root.join("hook-runs.log").is_file(),
        "the relocation commit itself must have run the moved hooks"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("hook-runs.log")).unwrap(),
        "ran\n",
        "the relocation commit ran the hooks exactly once"
    );

    // Every later commit runs the same hooks. Plain git (no hooks-path
    // override) so the repo-local core.hooksPath the migration set is
    // what serves the commit; the global config stays hermetic.
    let later = StdCommand::new("git")
        .args(["commit", "--allow-empty", "-q", "-m", "later"])
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.com")
        .env("GIT_COMMITTER_NAME", "fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.com")
        .output()
        .unwrap();
    assert!(
        later.status.success(),
        "later commit failed: {}",
        String::from_utf8_lossy(&later.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("hook-runs.log")).unwrap(),
        "ran\nran\n",
        "later commits must keep running the hooks"
    );
}

/// dot-ddl / Relocation Migration / *Relocation commit fails*: a hook
/// rejecting the commit rolls back the hooksPath, every move and the tree;
/// ddl exits 1 and prints the hook output.
#[test]
fn rollback_on_commit_failure_restores_everything() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    let beads = root.join(".beads");
    std::fs::create_dir_all(beads.join("hooks")).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{}\n").unwrap();
    std::fs::create_dir_all(beads.join("embeddeddolt")).unwrap();
    std::fs::write(beads.join("embeddeddolt/db"), "dolt\n").unwrap();
    std::fs::write(
        beads.join("hooks/pre-commit"),
        "#!/usr/bin/env sh\necho 'hook says no' >&2\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            beads.join("hooks/pre-commit"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    std::fs::write(root.join(".gitignore"), "# data\n.beads/embeddeddolt/\n").unwrap();
    std::fs::write(root.join(".ddl/tools.toml"), "[tools]\nwai = \"999.0.0\"\n").unwrap();
    std::fs::write(
        root.join("versions.ddl.toml"),
        "[tools]\nwai = \"999.0.0\"\n",
    )
    .unwrap();
    commit_all(root, "fixture: track everything");
    git(root, &["config", "core.hooksPath", ".beads/hooks"]);

    let run = run_migrate(root, &["--force"]);
    assert!(!run.success, "a rejected relocation commit must exit 1");

    let text = run.output;
    assert!(
        text.contains("hook says no"),
        "the hook output must be printed, got:\n{text}"
    );
    assert!(
        root.join(".wai/resources.toml").is_file(),
        "the tracked move must roll back"
    );
    assert!(
        root.join(".beads/issues.jsonl").is_file(),
        "the tracked move must roll back"
    );
    assert!(
        root.join(".beads/embeddeddolt/db").is_file(),
        "the machine-local move must roll back"
    );
    assert!(
        !root.join(".ddl/wai").exists() && !root.join(".ddl/beads").exists(),
        "no destination residue may survive the rollback"
    );
    assert!(
        root.join("versions.ddl.toml").is_file(),
        "the retired pins file must be restored"
    );
    let hooks = git_out(root, &["config", "--get", "core.hooksPath"]);
    assert_eq!(hooks, ".beads/hooks\n", "core.hooksPath must be restored");
    assert_eq!(
        porcelain(root),
        "",
        "the tree must be exactly as before the run"
    );
    assert_eq!(
        git_out(root, &["rev-list", "--count", "HEAD"]),
        "3\n",
        "a failed relocation creates no commit"
    );
}

/// dot-ddl / Relocation Migration / *Other clone completes the move*:
/// `ddl migrate --local` in a clone that pulled the relocation commit
/// moves its untracked machine-local state, re-points `core.hooksPath`,
/// creates no commit, and refuses per tool on a conflicting destination.
/// Before the move, bd in the clone lists the same issues (shim contract:
/// `BEADS_DIR=.ddl/beads`, which the pulled commit already tracks).
#[test]
fn second_clone_local_completes_the_move() {
    let origin_temp = repo_fixture(&[]);
    let origin = origin_temp.path();
    let beads = origin.join(".beads");
    std::fs::create_dir_all(beads.join("hooks")).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{\"id\":\"ddl-1\"}\n").unwrap();
    // A tracked hook keeps the hooks dir alive across the clone.
    std::fs::write(
        beads.join("hooks/pre-commit"),
        "#!/usr/bin/env sh\nexit 0\n",
    )
    .unwrap();
    std::fs::write(origin.join(".gitignore"), "# data\n.beads/embeddeddolt/\n").unwrap();
    commit_all(origin, "fixture: track beads export");
    git(origin, &["config", "core.hooksPath", ".beads/hooks"]);
    let relocated = run_migrate(origin, &["--force"]);
    assert!(relocated.success, "origin relocation must succeed");

    // Clone B pulls the relocation commit; its per-machine state is a
    // fresh untracked database plus the stale hooksPath (the
    // pre-relocation `just hooks` recipe set it per clone).
    let clone_temp = tempfile::tempdir().unwrap();
    let clone_root = clone_temp.path().join("clone");
    git(
        origin,
        &[
            "clone",
            "-q",
            origin.to_string_lossy().as_ref(),
            clone_root.to_string_lossy().as_ref(),
        ],
    );
    let clone = clone_root.clone();
    std::fs::create_dir_all(clone.join(".beads/embeddeddolt")).unwrap();
    std::fs::write(clone.join(".beads/embeddeddolt/db"), "clone dolt\n").unwrap();
    git(&clone, &["config", "core.hooksPath", ".beads/hooks"]);
    let issues_before = std::fs::read_to_string(clone.join(".ddl/beads/issues.jsonl")).unwrap();

    let head_before = git_out(&clone, &["rev-parse", "HEAD"]);
    let out = ddl_cmd(&clone)
        .args(["--human", "migrate", "--local"])
        .assert()
        .get_output()
        .clone();
    assert!(
        out.status.success(),
        "--local must succeed: {}",
        String::from_utf8_lossy(&out.stdout)
    );

    assert!(
        clone.join(".ddl/beads/embeddeddolt/db").is_file(),
        "--local must move the machine-local state into .ddl/beads/"
    );
    assert!(
        !clone.join(".beads").exists(),
        "the legacy path must be gone after --local"
    );
    let hooks = git_out(&clone, &["config", "--get", "core.hooksPath"]);
    assert_eq!(
        hooks, ".ddl/beads/hooks\n",
        "--local must set core.hooksPath to the relocated hooks"
    );
    assert_eq!(
        git_out(&clone, &["rev-parse", "HEAD"]),
        head_before,
        "--local must create no commit"
    );
    assert_eq!(porcelain(&clone), "", "--local must leave the clone clean");
    assert_eq!(
        std::fs::read_to_string(clone.join(".ddl/beads/issues.jsonl")).unwrap(),
        issues_before,
        "bd in clone B lists the same issues before and after"
    );

    // The conflict branch: a destination path that already exists refuses
    // the move for that tool and names the conflicting path.
    let clone2_temp = tempfile::tempdir().unwrap();
    let clone2_root = clone2_temp.path().join("clone");
    git(
        origin,
        &[
            "clone",
            "-q",
            origin.to_string_lossy().as_ref(),
            clone2_root.to_string_lossy().as_ref(),
        ],
    );
    let clone2 = clone2_root.clone();
    std::fs::create_dir_all(clone2.join(".beads")).unwrap();
    std::fs::write(clone2.join(".beads/db"), "clashing\n").unwrap();
    std::fs::write(clone2.join(".ddl/beads/db"), "already here\n").unwrap();
    let out2 = ddl_cmd(&clone2)
        .args(["--human", "migrate", "--local"])
        .assert()
        .get_output()
        .clone();
    assert!(
        !out2.status.success(),
        "--local must refuse a conflicting destination: {}",
        String::from_utf8_lossy(&out2.stdout)
    );
    let text2 = format!(
        "{}{}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );
    assert!(
        text2.contains(".ddl/beads/db"),
        "the refusal must name the conflicting path, got:\n{text2}"
    );
    assert!(
        clone2.join(".beads/db").is_file(),
        "nothing may move for the refused tool"
    );
}

/// `git status --porcelain` at `root` (empty string when clean).
fn porcelain(root: &Path) -> String {
    git_out(root, &["status", "--porcelain"])
}

/// A stub `podras` that writes a fixed relocated render pair into the
/// process working directory, plus the directory holding it.
fn podras_stub() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("podras");
    std::fs::write(
        &bin,
        "#!/bin/sh\nprintf '# brief\\n\\nfresh relocated render\\n' > BRIEF.md\nprintf '{\"fresh\":true}\\n' > BRIEF.json\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (dir, bin)
}

/// Relocation defect found in dogfood (DDL-5e98.3.7): the relocation flips
/// `bd_relocated`, so podras's fresh render switches to the relocated
/// ritual — a relocation commit carrying the stale render pair is rejected
/// by the brief-drift gate. migrate refreshes the committed render pair
/// from the moved state and stages it into the same commit.
#[test]
fn relocation_commit_carries_refreshed_brief_render() {
    let temp = repo_fixture(&[("bd", "1.3.4")]);
    let root = temp.path();
    tracked_legacy(root, ".beads", "issues.jsonl", "issues\n");
    std::fs::write(
        root.join("BRIEF.md"),
        "# brief\n\nlegacy render with `git add -f`\n",
    )
    .unwrap();
    std::fs::write(root.join("BRIEF.json"), r#"{"fresh":false}"#).unwrap();
    commit_all(root, "fixture: brief renders");

    let (stub_dir, _bin) = podras_stub();
    let widened_path = format!(
        "{}:{}",
        stub_dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = ddl_cmd(root)
        .env("PATH", &widened_path)
        .args(["migrate", "--force"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "migrate must succeed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let committed = git_out(root, &["show", "HEAD:BRIEF.md"]);
    assert!(
        committed.contains("fresh relocated render"),
        "the relocation commit must carry the refreshed render: {committed:?}"
    );
    assert_eq!(
        porcelain(root),
        "",
        "the relocation commit must leave the tree clean"
    );
}

/// Without podras the refresh is an advisory skip, matching the gate: the
/// relocation commit still lands (with the stale renders it found).
#[test]
fn brief_refresh_is_advisory_without_podras() {
    let temp = repo_fixture(&[("bd", "1.3.4")]);
    let root = temp.path();
    tracked_legacy(root, ".beads", "issues.jsonl", "issues\n");
    std::fs::write(root.join("BRIEF.md"), "# brief\n\nlegacy render\n").unwrap();
    std::fs::write(root.join("BRIEF.json"), r#"{"fresh":false}"#).unwrap();
    commit_all(root, "fixture: brief renders");

    let out = ddl_cmd(root)
        .env("PODRAS_BIN", "/nonexistent/podras")
        .args(["migrate", "--force"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "migrate must succeed without podras: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let committed = git_out(root, &["show", "HEAD:BRIEF.md"]);
    assert!(
        committed.contains("legacy render"),
        "the advisory skip must keep the found renders: {committed:?}"
    );
    assert_eq!(porcelain(root), "", "the tree must stay clean");
}

/// DDL-0p6t: git-tracked paths under the migration scope refuse the run
/// before anything is written or moved — the refusal names the tracked
/// blast radius and the --force override, git status stays clean, no
/// commit lands. With --force the run proceeds and announces the override
/// prominently; the move stays one clean rename commit.
#[test]
fn refuse_tracked_scope_names_blast_radius_force_announces_override() {
    let temp = repo_fixture(&[("wai", "999.0.0")]);
    let root = temp.path();
    tracked_legacy(root, ".wai", "resources.toml", "shared = true\n");
    tracked_legacy(root, ".beads", "issues.jsonl", "{}\n");

    let refused = run_migrate(root, &[]);
    assert!(
        !refused.success,
        "tracked paths under the migration scope must refuse: {}",
        refused.output
    );
    assert!(
        refused
            .output
            .contains("git-tracked path(s) under the migration scope"),
        "the refusal must name the tracked blast radius, got:\n{}",
        refused.output
    );
    assert!(
        refused.output.contains(".wai/resources.toml")
            && refused.output.contains(".beads/issues.jsonl"),
        "the refusal must list the tracked paths, got:\n{}",
        refused.output
    );
    assert!(
        refused.output.contains("--force"),
        "the refusal must name the override, got:\n{}",
        refused.output
    );
    assert_eq!(
        porcelain(root),
        "",
        "a refused run must leave git status clean"
    );
    assert!(
        root.join(".wai/resources.toml").is_file() && root.join(".beads/issues.jsonl").is_file(),
        "nothing may move on a refusal"
    );
    assert!(
        !root.join(".ddl/wai").exists() && !root.join(".ddl/beads").exists(),
        "no destination may be created on a refusal"
    );
    assert_eq!(
        git_out(root, &["rev-list", "--count", "HEAD"]),
        "3\n",
        "a refusal creates no commit"
    );

    // --force proceeds, announces the override, and the move stays one
    // clean rename commit.
    let forced = run_migrate(root, &["--force"]);
    assert!(
        forced.success,
        "migrate --force must proceed: {}",
        forced.output
    );
    assert!(
        forced
            .output
            .contains("⚠ --force: relocating 2 git-tracked path(s)"),
        "the forced run must announce the override prominently, got:\n{}",
        forced.output
    );
    assert!(root.join(".ddl/wai/resources.toml").is_file());
    assert!(root.join(".ddl/beads/issues.jsonl").is_file());
    assert_eq!(
        porcelain(root),
        "",
        "the forced relocation must leave the tree clean"
    );
}

/// DDL-0p6t on the clone path: `ddl migrate --local` refuses when a
/// tracked file appeared under a legacy dir after the relocation commit
/// (the filesystem rename would orphan the tracked path in git), and
/// --force moves it as a staged rename instead. Untracked leftovers — the
/// normal clone state — stay force-less (second_clone covers that flow).
#[test]
fn local_state_tracked_leftovers_refused_without_force() {
    let origin_temp = repo_fixture(&[]);
    let origin = origin_temp.path();
    let beads = origin.join(".beads");
    std::fs::create_dir_all(&beads).unwrap();
    std::fs::write(beads.join("issues.jsonl"), "{\"id\":\"ddl-1\"}\n").unwrap();
    commit_all(origin, "fixture: track beads export");
    let relocated = run_migrate(origin, &["--force"]);
    assert!(relocated.success, "origin relocation must succeed");

    let clone_temp = tempfile::tempdir().unwrap();
    let clone_root = clone_temp.path().join("clone");
    git(
        origin,
        &[
            "clone",
            "-q",
            origin.to_string_lossy().as_ref(),
            clone_root.to_string_lossy().as_ref(),
        ],
    );
    let clone = clone_root.clone();
    // A tracked file committed under the legacy path AFTER the relocation
    // commit: --local's filesystem rename would orphan it in git.
    std::fs::create_dir_all(clone.join(".beads")).unwrap();
    std::fs::write(clone.join(".beads/extra.json"), "{}\n").unwrap();
    commit_all(&clone, "clone: track a new legacy file");

    let out = ddl_cmd(&clone)
        .args(["--human", "migrate", "--local"])
        .assert()
        .get_output()
        .clone();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !out.status.success(),
        "--local must refuse tracked leftovers: {text}"
    );
    assert!(
        text.contains(".beads/extra.json") && text.contains("--force"),
        "the refusal must name the tracked leftover and the override, got:\n{text}"
    );
    assert!(
        clone.join(".beads/extra.json").is_file(),
        "nothing may move for a refused run"
    );
    assert_eq!(
        porcelain(&clone),
        "",
        "the refusal must leave the clone clean"
    );

    let forced = ddl_cmd(&clone)
        .args(["--human", "migrate", "--local", "--force"])
        .assert()
        .get_output()
        .clone();
    assert!(
        forced.status.success(),
        "--local --force must proceed: {}",
        String::from_utf8_lossy(&forced.stdout)
    );
    assert!(
        clone.join(".ddl/beads/extra.json").is_file(),
        "the forced --local must move the tracked leftover"
    );
    assert!(
        !clone.join(".beads").exists(),
        "the legacy path must be gone after the forced --local"
    );
    let status = porcelain(&clone);
    assert!(
        status
            .lines()
            .any(|l| l.starts_with('R') && l.contains(".beads/extra.json")),
        "the forced --local must stage the tracked move as a rename, got:\n{status}"
    );
}

/// Git output at `root` as a lossy string.
fn git_out(root: &Path, args: &[&str]) -> String {
    let out = StdCommand::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}
