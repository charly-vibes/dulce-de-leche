//! Integration tests for doctor's committed-state ignore check (openspec
//! change `relocate-tool-state-into-dot-ddl`, task 2.3): `ddl doctor`
//! fails when a root or global ignore rule hides committed `.ddl/` state,
//! naming the offending rule, its file, and the fix.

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
    cmd.current_dir(root)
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
