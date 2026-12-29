//! Integration tests for doctor's relocation-state repo checks (openspec
//! change `relocate-tool-state-into-dot-ddl`): task 2.3's committed-state
//! ignore check (`ddl doctor` fails when a root or global ignore rule
//! hides committed `.ddl/` state, naming the rule, its file, and the fix)
//! and tasks 5.1–5.3's root-clean check (`ddl.repo.root-clean` warns on
//! relocatable legacy paths and a leftover pins file, reports below-floor
//! tools informationally, fails on tracked state at both locations and on
//! machine-local state left behind, and extends the DDL-sl9 hooksPath
//! check with `ddl migrate --local` as the relocation fix).

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// Git with hook env stripped and an empty local hooks dir, so the fixture
/// commit runs no hooks (doctor_repo_checks.rs pattern).
fn git(root: &Path, args: &[&str]) {
    let hooks_dir = root.join(".githooks");
    std::fs::create_dir_all(&hooks_dir).unwrap();
    let out = std::process::Command::new("git")
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks_dir.display()))
        // Hermetic identity: the helper strips the global config env, so
        // git falls back to $HOME/.gitconfig — absent on a fresh CI
        // runner, where every fixture commit died with "Author identity
        // unknown" (caught on CI).
        .arg("-c")
        .arg("user.name=fixture")
        .arg("-c")
        .arg("user.email=fixture@example.com")
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_CONFIG_SYSTEM")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A git repo with committed `.ddl/beads/issues.jsonl` (the spec's example
/// of committed state) and an isolated global git config (user identity;
/// `global_ignore_rule` adds a `core.excludesFile` pin with that rule).
/// Returns the temp repo and the stand-in global config dir — the latter
/// must outlive the doctor run.
fn fixture(global_ignore_rule: Option<&str>) -> (tempfile::TempDir, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let global_dir = tempfile::tempdir().unwrap();
    let mut config = "[user]\n\tname = fixture\n\temail = fixture@example.com\n".to_string();
    if let Some(rule) = global_ignore_rule {
        let ignore_file = global_dir.path().join("ignore");
        std::fs::write(&ignore_file, format!("{rule}\n")).unwrap();
        config.push_str(&format!(
            "[core]\n\texcludesFile = {}\n",
            ignore_file.display()
        ));
    }
    std::fs::write(global_dir.path().join("config"), &config).unwrap();

    std::fs::create_dir_all(temp.path().join(".ddl/beads")).unwrap();
    std::fs::write(
        temp.path().join(".ddl/beads/issues.jsonl"),
        "{\"id\":\"x\"}\n",
    )
    .unwrap();
    git(temp.path(), &["init", "-q"]);
    git(temp.path(), &["add", ".ddl/beads/issues.jsonl"]);
    git(temp.path(), &["commit", "-q", "-m", "committed ddl state"]);
    (temp, global_dir)
}

fn ddl_doctor(root: &Path, global_dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    // Isolated machine home: repo-scope doctor must not see the running
    // machine's real ~/.ddl — a CI runner that just provisioned tools has
    // a different store/shims/lock state than a dev machine, and those
    // findings leaked into repo-scope assertions (caught on CI). The
    // fixture-owned `global_dir` tempdir outlives the command.
    cmd.current_dir(root)
        .env("DDL_HOME", global_dir.join("ddl-home"))
        .env("GIT_CONFIG_GLOBAL", global_dir.join("config"))
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .args(["doctor", "--json"])
        .timeout(CMD_TIMEOUT);
    cmd
}

/// The repo-scope findings under `data.repo.checks` (doctor_command.rs
/// parsing contract).
fn repo_checks(cmd: &mut Command) -> Vec<serde_json::Value> {
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: serde_json::Value = serde_json::from_slice(&out).unwrap();
    envelope["data"]["repo"]["checks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn ddl_ignore_findings(repo: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    repo.iter()
        .filter(|i| i["check"] == "ddl.repo.ddl-ignore")
        .collect()
}

/// dot-ddl / Root rule hides committed state: a root `.gitignore` rule
/// matching committed `.ddl/` state fails the doctor — `--strict` exits
/// non-zero, and the finding names the rule, its file, and the fix.
#[test]
fn ignore_root_rule_hiding_committed_ddl_state_fails() {
    let (temp, global_dir) = fixture(None);
    std::fs::write(temp.path().join(".gitignore"), ".ddl/beads/\n").unwrap();

    let out = ddl_doctor(temp.path(), global_dir.path())
        .args(["--strict"])
        .assert()
        .failure();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.get_output().stdout),
        String::from_utf8_lossy(&out.get_output().stderr)
    );
    assert!(
        text.contains(".ddl/beads/"),
        "doctor must name the offending rule, got:\n{text}"
    );
    assert!(
        text.contains(".gitignore"),
        "doctor must name the rule's file, got:\n{text}"
    );
    assert!(
        text.contains(".ddl/.gitignore"),
        "doctor must point the fix at the ddl-owned .ddl/.gitignore, got:\n{text}"
    );

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = ddl_ignore_findings(&repo);
    assert_eq!(findings.len(), 1, "one fail finding expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
}

/// dot-ddl / Root rule hides committed state (global variant): a global
/// excludesFile rule matching committed `.ddl/` state fails too, naming
/// the global file.
#[test]
fn ignore_global_rule_hiding_committed_ddl_state_fails() {
    let (temp, global_dir) = fixture(Some(".ddl/beads/"));

    let out = ddl_doctor(temp.path(), global_dir.path())
        .args(["--strict"])
        .assert()
        .failure();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.get_output().stdout),
        String::from_utf8_lossy(&out.get_output().stderr)
    );
    assert!(
        text.contains(".ddl/beads/"),
        "doctor must name the offending rule, got:\n{text}"
    );
    assert!(
        text.contains("ignore"),
        "doctor must name the rule's file (the global excludes file), got:\n{text}"
    );
}

/// Control: with no hiding rule the check does not fire — it targets
/// rules, not the mere existence of committed `.ddl/` state.
#[test]
fn ignore_no_rule_leaves_committed_ddl_state_clean() {
    let (temp, global_dir) = fixture(None);
    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = ddl_ignore_findings(&repo);
    assert!(
        findings.iter().all(|f| f["level"] != "fail"),
        "no rule present — the check must not fail, got: {findings:?}"
    );
}

// ── Root-clean relocation check (tasks 5.1–5.3) ─────────────────────────

/// `.ddl/tools.lock` pinning `pins` — the doctor reads LOCKED versions from
/// the lock (design D3), never PATH. The fleet floors are the unreleased
/// `999.0.0`, so a fixture lock at `1000.0.0` models "locked version meets
/// its floor" without touching the registry.
fn write_tools_lock(root: &Path, pins: &[(&str, &str)]) {
    let mut text = "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n".to_string();
    for (tool, version) in pins {
        text.push_str(&format!("\n[tools.{tool}]\nversion = \"{version}\"\n"));
    }
    std::fs::create_dir_all(root.join(".ddl")).unwrap();
    std::fs::write(root.join(".ddl/tools.lock"), text).unwrap();
}

/// Create `dir`, write `file` inside, commit it — tracked state at a path
/// (hookless commit via the shared `git` helper).
fn tracked_dir(root: &Path, dir: &str, file: &str, contents: &str) {
    let dir_path = root.join(dir);
    std::fs::create_dir_all(&dir_path).unwrap();
    std::fs::write(dir_path.join(file), contents).unwrap();
    git(root, &["add", dir]);
    git(root, &["commit", "-q", "-m", &format!("track {dir}")]);
}

fn root_clean_findings(repo: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    repo.iter()
        .filter(|i| i["check"] == "ddl.repo.root-clean")
        .collect()
}

fn hooks_path_findings(repo: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    repo.iter()
        .filter(|i| i["check"] == "ddl.repo.hooks-path")
        .collect()
}

/// `ddl doctor --json --strict` as (exit ok?, repo findings) — the JSON
/// report is always emitted before --strict enforcement exits non-zero.
fn strict_repo(root: &Path, global_dir: &Path) -> (bool, Vec<serde_json::Value>) {
    let out = ddl_doctor(root, global_dir)
        .args(["--strict"])
        .assert()
        .get_output()
        .clone();
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    (
        out.status.code() == Some(0),
        envelope["data"]["repo"]["checks"]
            .as_array()
            .cloned()
            .unwrap_or_default(),
    )
}

/// health / Relocatable legacy path: `.wai/` at the root while wai's locked
/// version meets its floor warns, naming `.wai/` and `ddl migrate`, and the
/// finding does not change doctor's exit code (plain run stays green).
#[test]
fn clean_relocatable_legacy_path_warns() {
    let (temp, global_dir) = fixture(None);
    tracked_dir(temp.path(), ".wai", "plan.md", "# plan\n");
    write_tools_lock(temp.path(), &[("wai", "1000.0.0")]);

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "one warn expected: {findings:?}");
    assert_eq!(findings[0]["level"], "warn");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(detail.contains(".wai/"), "names the legacy path: {detail}");
    assert!(detail.contains("ddl migrate"), "names the fix: {detail}");
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains("ddl migrate"),
        "fix must name ddl migrate: {findings:?}"
    );
}

/// health / Tool below floor: `.vampiro/` with vampiro's locked version
/// below its relocation floor is informational only — advisory renders
/// pass-level (DDL-c0a9.22), naming the floor version.
#[test]
fn clean_tool_below_floor_reports_informational() {
    let (temp, global_dir) = fixture(None);
    tracked_dir(temp.path(), ".vampiro", "config.toml", "x = 1\n");
    write_tools_lock(temp.path(), &[("vampiro", "0.9.0")]);

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "one informational finding: {findings:?}");
    assert_eq!(
        findings[0]["level"], "pass",
        "below floor is advisory, never a warn: {findings:?}"
    );
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(".vampiro/"),
        "names the legacy path: {detail}"
    );
    assert!(
        detail.contains("999.0.0"),
        "names the floor version: {detail}"
    );
}

/// health / Legacy pins file: `versions.ddl.toml` beside `.ddl/tools.toml`
/// warns, naming `versions.ddl.toml` and `ddl migrate`.
#[test]
fn clean_legacy_pins_file_warns() {
    let (temp, global_dir) = fixture(None);
    std::fs::write(
        temp.path().join("versions.ddl.toml"),
        "[tools]\nwai = \"1.2.3\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join(".ddl/tools.toml"),
        "[tools]\nwai = \"1.2.3\"\n",
    )
    .unwrap();

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "one warn expected: {findings:?}");
    assert_eq!(findings[0]["level"], "warn");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("versions.ddl.toml"),
        "names the pins file: {detail}"
    );
    assert!(detail.contains("ddl migrate"), "names the fix: {detail}");
}

/// health / Merged session ritual: when the merged DDL block carries the
/// session-close ritual (heading + the relocation state's export command)
/// and no standalone span exists, the session-close check passes — the
/// progressive-agent-docs render folds the ritual into the merged block
/// and removes the standalone span (DDL-9kz.1 + agent-docs merge).
#[test]
fn merged_session_ritual_satisfies_session_close_check() {
    let (temp, global_dir) = fixture(None);
    std::fs::create_dir_all(temp.path().join(".ddl/beads")).unwrap();
    std::fs::write(
        temp.path().join("AGENTS.md"),
        "# Repo\n\n\
         <!-- DDL:START -->\n\
         ## Session-close protocol (every harness, every session)\n\n\
         4. Export the tracker: \
         `bd export -o .ddl/beads/issues.jsonl && git add .ddl/beads/issues.jsonl && git commit`\n\
         <!-- DDL:END -->\n",
    )
    .unwrap();

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let blocks = repo
        .iter()
        .filter(|i| i["check"] == "ddl.repo.blocks")
        .collect::<Vec<_>>();
    assert_eq!(blocks.len(), 1, "the check always renders: {blocks:?}");
    let detail = blocks[0]["detail"].as_str().unwrap_or("");
    assert!(
        !detail.contains("session-close protocol block"),
        "the merged ritual satisfies the check: {detail}"
    );
}

/// health / Self source repo: `versions.ddl.toml` beside `.ddl/tools.toml`
/// in a repo whose Cargo.toml declares the `dulce-de-leche` package does
/// NOT warn — `src/manifest.rs` embeds the pins via include_str! at build
/// time, so the file is required, never legacy.
#[test]
fn clean_self_source_repo_pins_do_not_warn() {
    let (temp, global_dir) = fixture(None);
    std::fs::write(
        temp.path().join("Cargo.toml"),
        "[package]\nname = \"dulce-de-leche\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join("versions.ddl.toml"),
        "[tools]\nwai = \"1.2.3\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join(".ddl/tools.toml"),
        "[tools]\nwai = \"1.2.3\"\n",
    )
    .unwrap();

    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = root_clean_findings(&repo);
    assert_eq!(
        findings.len(),
        1,
        "exactly the pass-level entry: {findings:?}"
    );
    assert_eq!(
        findings[0]["level"], "pass",
        "self source pins are not legacy: {findings:?}"
    );
}

/// health / Clean root: no legacy state, no leftover pins file — the
/// root-clean check passes (exactly one pass-level entry).
#[test]
fn clean_root_passes() {
    let (temp, global_dir) = fixture(None);
    let repo = repo_checks(&mut ddl_doctor(temp.path(), global_dir.path()));
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "the check always renders: {findings:?}");
    assert_eq!(
        findings[0]["level"], "pass",
        "clean root passes: {findings:?}"
    );
}

/// dot-ddl / Both locations present: tracked state at BOTH `.wai/` and
/// `.ddl/wai/` fails (design D5 — ddl does not merge), naming both paths.
#[test]
fn both_locations_present_fails() {
    let (temp, global_dir) = fixture(None);
    tracked_dir(temp.path(), ".wai", "plan.md", "# plan\n");
    tracked_dir(temp.path(), ".ddl/wai", "plan.md", "# plan\n");

    let (ok, repo) = strict_repo(temp.path(), global_dir.path());
    assert!(!ok, "tracked state at both locations must fail --strict");
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "one fail expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(detail.contains(".wai/"), "names the legacy path: {detail}");
    assert!(
        detail.contains(".ddl/wai/"),
        "names the .ddl/ side: {detail}"
    );
}

/// dot-ddl / Machine-local state left behind: `.ddl/beads/` tracked while
/// `.beads/` holds only untracked files fails, naming the left-behind
/// paths and `ddl migrate --local` (the clone's unfinished move).
#[test]
fn leftover_local_state_fails_naming_migrate_local() {
    let (temp, global_dir) = fixture(None);
    std::fs::create_dir_all(temp.path().join(".beads/embeddeddolt")).unwrap();
    std::fs::write(temp.path().join(".beads/embeddeddolt/db"), "dolt\n").unwrap();
    std::fs::write(temp.path().join(".beads/config.yaml"), "mode: no-db\n").unwrap();

    let (ok, repo) = strict_repo(temp.path(), global_dir.path());
    assert!(!ok, "left-behind machine-local state must fail --strict");
    let findings = root_clean_findings(&repo);
    assert_eq!(findings.len(), 1, "one fail expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(".beads/"),
        "names the left-behind path: {detail}"
    );
    assert!(
        detail.contains("embeddeddolt"),
        "names the leftover: {detail}"
    );
    assert!(
        detail.contains("ddl migrate --local"),
        "names the fix command: {detail}"
    );
    assert_eq!(findings[0]["fix"], "ddl migrate --local");
}

/// Task 5.3, DDL-sl9 check extended: a `core.hooksPath` at a missing
/// directory under a legacy state path fails naming `ddl migrate --local` —
/// the clone that pulled the relocation commit still points at the old
/// hooks location.
#[test]
fn hooks_path_missing_legacy_dir_fails_naming_migrate_local() {
    let (temp, global_dir) = fixture(None);
    git(temp.path(), &["config", "core.hooksPath", ".beads/hooks"]);

    let (ok, repo) = strict_repo(temp.path(), global_dir.path());
    assert!(!ok, "a hooksPath pointing nowhere must fail --strict");
    let findings = hooks_path_findings(&repo);
    assert_eq!(findings.len(), 1, "one fail expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(".beads/hooks"),
        "names the stale path: {detail}"
    );
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains("ddl migrate --local"),
        "fix must name ddl migrate --local: {findings:?}"
    );
}
