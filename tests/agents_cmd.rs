//! Integration tests for `ddl agents status`, `ddl agents remove`, and
//! `ddl agents sync --global` (openspec add-agent-doc-stubs tasks 2.1,
//! 2.2, 3.1–3.3).
//!
//! Semantics under test:
//! - `status`: current / stale / missing / captured verdicts against the
//!   resolved tool's `agents-doc` hash, a not-installed annotation when
//!   the binary cannot run, and `--json` emitting the same outcomes as
//!   the human report (spec § Guide Stub Currency)
//! - `remove`: ddl-installed stubs deleted and listed, captured guides
//!   retained (spec § Guide Stub Removal)
//! - `sync --global`: `<tool>-guide` stubs into every discovered agent
//!   directory, foreign same-name refusal without `--force` and
//!   restamping with it, `--dry-run` writing nothing (spec § Global
//!   Skill Stubs), and `ddl init` staying project-scoped
//!
//! Fixtures: a scratch `wai` on PATH implements the `agents-doc` print
//! contract (the tests/agent_docs.rs fixture pattern); guides are written
//! through the real renderer so the footer sha is exactly what `status`
//! re-hashes. `HOME` is sandboxed per test so genesis machine-scope
//! discovery and the DDL-uu8 global-skill policy stay hermetic.

mod common;

use std::path::PathBuf;

use assert_cmd::Command;
use dulce_de_leche::agent_docs::{Guide, write_guide};
use predicates::prelude::*;

const WAI_DOC: &str = "# wai\n\nWorkflow tooling lines.\n";
const WAI_VERSION: &str = "wai 0.9.3";

struct Fixture {
    temp: tempfile::TempDir,
    repo: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let home = temp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        Self { temp, repo, home }
    }

    fn ddl_cmd(&self) -> Command {
        let mut cmd = Command::cargo_bin("ddl").unwrap();
        common::clean_git_env(&mut cmd);
        common::clean_ddl_env_assert(&mut cmd);
        cmd.env("HOME", &self.home);
        cmd.current_dir(&self.repo);
        cmd
    }

    /// Put the `wai` fixture on the command's PATH.
    fn with_wai(&self, cmd: &mut Command) {
        let bin = self.wai_bin_dir();
        let inherited = std::env::var_os("PATH").unwrap_or_default();
        let mut paths = vec![bin];
        paths.extend(std::env::split_paths(&inherited));
        cmd.env("PATH", std::env::join_paths(paths).unwrap());
    }

    fn wai_bin_dir(&self) -> PathBuf {
        let bin = self.temp.path().join("bin");
        if !bin.exists() {
            std::fs::create_dir_all(&bin).unwrap();
            let stub = bin.join("wai");
            std::fs::write(
                &stub,
                format!(
                    "#!/bin/sh\ncase \"$1\" in\n  agents-doc) printf '%s\\n' '{WAI_DOC}' ;;\n  \
                     --version) echo '{WAI_VERSION}' ;;\n  *) exit 0 ;;\nesac\n"
                ),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
        bin
    }

    /// Write `wai`'s project guide through the real renderer from
    /// `output` (so the stamped sha is the true hash of that output).
    fn write_wai_guide_from(&self, output: &str) {
        let guide = Guide::from_agents_doc("wai", output, "0.9.3");
        write_guide(&self.agents_dir(), &guide).unwrap();
    }

    fn write_wai_guide(&self) {
        self.write_wai_guide_from(WAI_DOC);
    }

    fn agents_dir(&self) -> PathBuf {
        self.repo.join(".ddl").join("agents")
    }

    fn json(&self, out: &[u8]) -> serde_json::Value {
        serde_json::from_slice(out).expect("stdout must be a JSON envelope")
    }
}

/// The `tools` rows of a status envelope, keyed by tool name.
fn verdicts(envelope: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    envelope["data"]["tools"]
        .as_array()
        .expect("status envelope carries tools")
        .iter()
        .map(|row| (row["tool"].as_str().unwrap().to_string(), row.clone()))
        .collect()
}

// ===================== status_ (task 2.1) =====================

#[test]
fn status_current_stub_reports_current() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "status", "--json"]);
    let out = cmd.assert().success().get_output().stdout.clone();
    let rows = verdicts(&fx.json(&out));
    let wai = &rows["wai"];
    assert_eq!(wai["verdict"], "current", "matching hash must be current");
    assert_eq!(wai["version"], "wai 0.9.3");
}

#[test]
fn status_stale_stub_reports_stale() {
    let fx = Fixture::new();
    // The stub is stamped from a different output than the binary prints.
    fx.write_wai_guide_from("# wai\n\nOld body the binary no longer prints.\n");
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "status", "--json"]);
    let out = cmd.assert().success().get_output().stdout.clone();
    let rows = verdicts(&fx.json(&out));
    assert_eq!(rows["wai"]["verdict"], "stale");
}

#[test]
fn status_missing_and_captured_verdicts() {
    let fx = Fixture::new();
    // `dont` gets a captured guide (no live source); `wai` gets none.
    let captured = Guide::from_captured("dont", "captured block body", Some("1.2.3"));
    write_guide(&fx.agents_dir(), &captured).unwrap();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "status", "--json"]);
    let out = cmd.assert().success().get_output().stdout.clone();
    let rows = verdicts(&fx.json(&out));
    assert_eq!(rows["dont"]["verdict"], "captured");
    assert_eq!(rows["dont"]["version"], "1.2.3");
    assert_eq!(rows["wai"]["verdict"], "missing");
}

#[test]
fn status_not_installed_when_binary_missing() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    // No `wai` on PATH, and none at HOME/.ddl/bin — the binary cannot run.
    // PATH is pinned to an empty dir: the fleet now installs real
    // contract-implementing binaries (e.g. cargo bin), which would make
    // the verdict "stale" instead of "not-installed".
    let no_wai_path = fx.temp.path().join("no-wai-bin");
    std::fs::create_dir_all(&no_wai_path).unwrap();
    let mut cmd = fx.ddl_cmd();
    cmd.env("PATH", &no_wai_path);
    cmd.args(["agents", "status", "--json"]);
    let out = cmd.assert().success().get_output().stdout.clone();
    let rows = verdicts(&fx.json(&out));
    let wai = &rows["wai"];
    assert_eq!(wai["verdict"], "not-installed");
    // The not-installed annotation carries the stamped state.
    assert_eq!(wai["version"], "0.9.3");
    // And the human output names no fix that requires the binary.
    let mut human = fx.ddl_cmd();
    human.env("PATH", &no_wai_path);
    human.args(["agents", "status", "--human"]);
    let output = human.assert().success().get_output().clone();
    let text = String::from_utf8_lossy(&output.stdout);
    let wai_line = text
        .lines()
        .find(|l| l.contains("wai") && l.contains("cannot be run"))
        .expect("not-installed annotation printed");
    assert!(
        !wai_line.contains("run wai"),
        "no fix hint may require the missing binary: {wai_line}"
    );
}

#[test]
fn status_json_matches_human_outcomes() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    let captured = Guide::from_captured("dont", "captured block body", None);
    write_guide(&fx.agents_dir(), &captured).unwrap();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "status", "--json"]);
    let out = cmd.assert().success().get_output().stdout.clone();
    let rows = verdicts(&fx.json(&out));

    let mut human = fx.ddl_cmd();
    fx.with_wai(&mut human);
    human.args(["agents", "status", "--human"]);
    let output = human.assert().success().get_output().clone();
    let text = String::from_utf8_lossy(&output.stdout);
    for (tool, row) in &rows {
        let verdict = row["verdict"].as_str().unwrap().replace('-', " ");
        let _ = tool;
        assert!(
            text.contains(&verdict),
            "human output must carry verdict `{verdict}` like json does:\n{text}"
        );
    }
}

// ===================== remove_ (task 2.2) =====================

/// Seed one global stub via the real `sync --global` path, for a single
/// agent dir in the sandboxed HOME.
fn seed_global_stub(fx: &Fixture, dir_name: &str) -> PathBuf {
    let skills = fx.home.join(dir_name).join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.env("DDL_ALLOW_GLOBAL_SKILL", "1");
    cmd.args(["agents", "sync", "--global", "--human"]);
    cmd.assert().success();
    skills.join("wai-guide.md")
}

#[test]
fn remove_owned_stubs_removed_and_listed() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    let global = seed_global_stub(&fx, ".claude");
    assert!(global.exists(), "seed must have installed the global stub");

    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "remove", "--human"]);
    let output = cmd.assert().success().get_output().clone();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("wai-guide.md"),
        "removal lists the deleted global stub:\n{text}"
    );
    assert!(
        text.contains(".ddl/agents/wai.md"),
        "removal lists the deleted project stub:\n{text}"
    );
    assert!(
        !fx.agents_dir().join("wai.md").exists(),
        "project stub gone"
    );
    assert!(!global.exists(), "global stub gone");

    // Second run: nothing left to remove.
    let mut again = fx.ddl_cmd();
    again.args(["agents", "remove", "--json"]);
    let out = again.assert().success().get_output().stdout.clone();
    let envelope = fx.json(&out);
    assert_eq!(envelope["data"]["removed"].as_array().unwrap().len(), 0);
}

#[test]
fn remove_captured_guide_survives() {
    let fx = Fixture::new();
    let captured = Guide::from_captured("dont", "captured block body", None);
    write_guide(&fx.agents_dir(), &captured).unwrap();

    let mut cmd = fx.ddl_cmd();
    cmd.args(["agents", "remove", "--human"]);
    let output = cmd.assert().success().get_output().clone();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("captured guide") && text.contains("retained"),
        "captured guide reported retained:\n{text}"
    );
    let on_disk = std::fs::read_to_string(fx.agents_dir().join("dont.md")).unwrap();
    assert!(on_disk.contains("captured block body"), "guide untouched");
}

// ===================== global_ (tasks 3.1) =====================

#[test]
fn global_sync_writes_tool_prefixed_stubs() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    // Two known agent dirs exist; both must receive the stub.
    std::fs::create_dir_all(fx.home.join(".claude")).unwrap();
    std::fs::create_dir_all(fx.home.join(".cursor")).unwrap();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.env("DDL_ALLOW_GLOBAL_SKILL", "1");
    cmd.args(["agents", "sync", "--global", "--human"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("installed wai-guide"));
    for dir in [".claude", ".cursor"] {
        let stub = fx.home.join(dir).join("skills").join("wai-guide.md");
        let text = std::fs::read_to_string(&stub).unwrap_or_else(|e| panic!("stub in {dir}: {e}"));
        assert!(text.contains("tool: wai"), "frontmatter names the tool");
        assert!(
            text.contains("installed_by: ddl"),
            "ownership stamp names ddl"
        );
        assert!(
            text.contains("`wai agents-doc`"),
            "pointer prose names the print command"
        );
    }
}

#[test]
fn global_foreign_same_name_refused_then_force_replaces() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    let skills = fx.home.join(".claude").join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    let stub = skills.join("wai-guide.md");
    std::fs::write(&stub, "# mine\n\nA foreign file with the same name.\n").unwrap();

    // Without --force: skipped as foreign, file untouched.
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.env("DDL_ALLOW_GLOBAL_SKILL", "1");
    cmd.args(["agents", "sync", "--global", "--human"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("is not ddl's"));
    assert_eq!(
        std::fs::read_to_string(&stub).unwrap(),
        "# mine\n\nA foreign file with the same name.\n",
        "foreign file must not be replaced without --force"
    );

    // With --force: replaced and restamped as ddl's.
    let mut forced = fx.ddl_cmd();
    fx.with_wai(&mut forced);
    forced.env("DDL_ALLOW_GLOBAL_SKILL", "1");
    forced.args(["agents", "sync", "--global", "--force", "--human"]);
    forced.assert().success();
    let text = std::fs::read_to_string(&stub).unwrap();
    assert!(text.contains("installed_by: ddl"), "restamped: {text}");
}

// ===================== dryrun_ (task 3.2) =====================

#[test]
fn dryrun_global_writes_nothing() {
    let fx = Fixture::new();
    fx.write_wai_guide();
    std::fs::create_dir_all(fx.home.join(".claude")).unwrap();
    let mut cmd = fx.ddl_cmd();
    fx.with_wai(&mut cmd);
    cmd.args(["agents", "sync", "--global", "--dry-run", "--human"]);
    cmd.assert()
        .success()
        .stdout(predicate::str::contains("would install"));
    assert!(
        !fx.home.join(".claude").join("skills").exists(),
        "dry run must not create skill directories"
    );
}

// ===================== init stays project-scoped (task 3.3) =====================

#[test]
fn init_never_writes_global_skill_dirs() {
    let fx = Fixture::new();
    // A known agent dir in the sandboxed HOME: init must not write into it.
    std::fs::create_dir_all(fx.home.join(".claude")).unwrap();
    let mut cmd = fx.ddl_cmd();
    let bin = fx.temp.path().join("stub-bin");
    std::fs::create_dir_all(&bin).unwrap();
    // `wai init` succeeds silently; the cascade then runs project-scope
    // agents sync (which needs no global grant).
    for (name, body) in [
        (
            "wai",
            format!(
                "#!/bin/sh\ncase \"$1\" in\n  agents-doc) printf '%s\\n' '{WAI_DOC}' \
             ;;\n  --version) echo '{WAI_VERSION}' ;;\n  *) exit 0 ;;\nesac\n"
            ),
        ),
        // The skill installer must stay hermetic too.
        ("incitaciones", "#!/bin/sh\nexit 0\n".to_string()),
    ] {
        let stub = bin.join(name);
        std::fs::write(&stub, body).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin];
    paths.extend(std::env::split_paths(&inherited));
    cmd.env("PATH", std::env::join_paths(paths).unwrap());
    cmd.args(["init", "--tools", "wai", "--no-install", "--human"]);
    cmd.timeout(std::time::Duration::from_secs(120));
    cmd.assert().success();
    assert!(
        !fx.home.join(".claude").join("skills").exists(),
        "init runs project-scope sync only — no global skill directories written"
    );
}
