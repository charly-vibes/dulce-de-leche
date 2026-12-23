//! Integration tests for `ddl gates standard` (DDL-khio) and the dead-hook
//! half of `ddl.repo.hooks-path`: a repo enrolls with its debt, new gaps
//! fail, fixed gaps must leave the file, and a declared hook without a
//! live shim is reported.

mod common;

use std::path::Path;

fn ddl(dir: &Path, args: &[&str]) -> (i32, serde_json::Value) {
    let mut cmd = assert_cmd::Command::cargo_bin("ddl").expect("ddl builds");
    common::clean_git_env(&mut cmd);
    let out = cmd.current_dir(dir).args(args).output().expect("ddl runs");
    let json = serde_json::from_slice(&out.stdout).unwrap_or(serde_json::Value::Null);
    (out.status.code().expect("exit code"), json)
}

fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

/// A bare repo: it has plenty of gaps against the standard. The local
/// hooksPath shields it from the developer's global one.
fn repo_in(parent: &Path, name: &str) -> std::path::PathBuf {
    let root = parent.join(name);
    std::fs::create_dir_all(&root).expect("repo dir");
    git(&root, &["init", "-q"]);
    git(&root, &["config", "core.hooksPath", ".git/hooks"]);
    root
}

fn problems(json: &serde_json::Value) -> Vec<(String, String)> {
    json["data"]["report"]["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .map(|p| {
            let field = |k: &str| p[k].as_str().expect("string field").to_string();
            (field("kind"), field("check"))
        })
        .collect()
}

const GATE: &[&str] = &["gates", "standard", "--json"];
const ADOPT: &[&str] = &[
    "gates", "standard", "--adopt", "--reason", "baseline", "--json",
];

#[test]
fn adopt_then_ratchet() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo_in(temp.path(), "r");
    std::fs::write(root.join("LICENSE"), "MIT License\n").expect("license");

    let (code, before) = ddl(&root, GATE);
    assert_eq!(code, 1, "an unenrolled repo with gaps fails: {before}");
    let gaps = problems(&before);
    assert!(gaps.contains(&("gap".into(), "ddl.repo.changelog".into())));
    for local in ["env", "path", "hooks-path", "beads-export", "status-fresh"] {
        assert!(
            !gaps.iter().any(|(_, c)| c == &format!("ddl.repo.{local}")),
            "machine-local {local} must not decide a committed gate"
        );
    }

    assert_eq!(ddl(&root, ADOPT).0, 0);
    assert_eq!(ddl(&root, GATE).0, 0, "adopted debt passes");

    std::fs::remove_file(root.join("LICENSE")).expect("rm license");
    let (code, new_gap) = ddl(&root, GATE);
    assert_eq!(code, 1);
    assert_eq!(
        problems(&new_gap),
        [("gap".to_string(), "ddl.repo.license".to_string())]
    );

    std::fs::write(root.join("LICENSE"), "MIT License\n").expect("license");
    std::fs::write(root.join("CHANGELOG.md"), "# Changelog\n").expect("changelog");
    let (code, fixed) = ddl(&root, GATE);
    assert_eq!(code, 1, "a fixed gap must leave the file");
    assert_eq!(
        problems(&fixed),
        [("stale".to_string(), "ddl.repo.changelog".to_string())]
    );
}

#[test]
fn malformed_acceptances_and_bad_adopt_dates_fail_closed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo_in(temp.path(), "r");
    let far = [ADOPT, &["--until", "2999-01-01"]].concat();
    assert_ne!(ddl(&root, &far).0, 0);
    assert!(!root.join(".ddl/standard.toml").exists(), "nothing written");

    std::fs::create_dir_all(root.join(".ddl")).expect(".ddl");
    std::fs::write(
        root.join(".ddl/standard.toml"),
        "[[accept]]\ncheck = \"ddl.repo.license\"\nreason = \"no expiry\"\n",
    )
    .expect("standard.toml");
    assert_ne!(ddl(&root, GATE).0, 0, "an acceptance needs an expiry");
}

#[test]
fn enrolling_arms_the_pre_push_hook() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo_in(temp.path(), "r");
    let armed = || dulce_de_leche::gates::GateCommands::for_repo(&root).standard;
    assert_eq!(armed(), "");
    ddl(&root, ADOPT);
    let commands = dulce_de_leche::gates::GateCommands::for_repo(&root);
    assert!(
        dulce_de_leche::gates::render_pre_push_block(&commands)
            .contains("    ddl-standard:\n      run: ddl gates standard\n")
    );
}

#[test]
fn fleet_reports_unenrolled_repos_and_dead_hooks() {
    let temp = tempfile::tempdir().expect("tempdir");
    let enrolled = repo_in(temp.path(), "enrolled");
    repo_in(temp.path(), "forgotten");
    let dead = repo_in(temp.path(), "dead");
    std::fs::create_dir_all(temp.path().join("not-a-repo")).expect("dir");
    let config = "pre-push:\n  commands:\n    bd:\n      run: bd hooks run pre-push\n";
    std::fs::write(dead.join("lefthook.yml"), config).expect("lefthook.yml");
    for root in [&enrolled, &dead] {
        assert_eq!(ddl(root, ADOPT).0, 0);
    }

    let dir = temp.path().to_str().expect("utf-8 path");
    let (code, json) = ddl(
        temp.path(),
        &["gates", "standard", "--fleet", dir, "--json"],
    );
    assert_eq!(code, 1);
    let rows = json["data"]["fleet"].as_array().expect("fleet rows");
    let row = |name: &str| {
        rows.iter()
            .find(|r| r["repo"] == name)
            .unwrap_or_else(|| panic!("row {name}: {rows:?}"))
    };
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(row("enrolled")["ok"], true);
    assert_eq!(row("forgotten")["enrolled"], false);
    assert_eq!(row("forgotten")["ok"], false);
    assert_eq!(row("dead")["ok"], false);
    let detail = row("dead")["dead_hooks"][0].as_str().expect("detail");
    assert!(detail.contains("pre-push"), "{detail}");

    let only_good = [
        "gates",
        "standard",
        "--fleet",
        dir,
        "--exclude",
        "forgotten",
        "--exclude",
        "dead",
    ];
    assert_eq!(ddl(temp.path(), &only_good).0, 0);
}

/// The documented enrollment order (docs/standardization.md §9): adopt,
/// `ddl init --gates`, adopt again. Init fixes freshly accepted gaps
/// (wiring, gitignore), which makes their acceptances stale, so the first
/// gate after init fails until a second adopt clears the stale entries.
#[test]
fn documented_order_ends_green() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo_in(temp.path(), "r");

    let mut adopt_cmd = assert_cmd::Command::cargo_bin("ddl").expect("ddl builds");
    common::clean_git_env(&mut adopt_cmd);
    let adopt_out = adopt_cmd
        .current_dir(&root)
        .args(["gates", "standard", "--adopt", "--reason", "r", "--human"])
        .output()
        .expect("ddl runs");
    assert_eq!(adopt_out.status.code(), Some(0), "enroll passes");
    assert!(
        String::from_utf8_lossy(&adopt_out.stdout).contains("run `ddl init --gates`"),
        "the adopt hint names init as the next step"
    );

    // Init's skill-install step must run a stub, not a real `npx` network
    // install (gates_command.rs pattern).
    let stub_dir = temp.path().join("stub-bin");
    std::fs::create_dir_all(&stub_dir).expect("stub dir");
    let stub = stub_dir.join("incitaciones");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").expect("stub script");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    }
    let mut init_cmd = assert_cmd::Command::cargo_bin("ddl").expect("ddl builds");
    common::clean_git_env(&mut init_cmd);
    let mut path = vec![stub_dir];
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let init_out = init_cmd
        .env("PATH", std::env::join_paths(path).expect("PATH"))
        .current_dir(&root)
        .args(["init", "--gates", "--no-install", "--yes"])
        .output()
        .expect("ddl runs");
    assert_eq!(init_out.status.code(), Some(0), "init arms the gate");

    assert_eq!(
        ddl(&root, &["gates", "standard", "--human"]).0,
        1,
        "init fixed accepted gaps, so their entries are stale"
    );
    assert_eq!(
        ddl(
            &root,
            &["gates", "standard", "--adopt", "--reason", "r", "--human"]
        )
        .0,
        0,
        "the second adopt accepts the gaps init fixed"
    );
    assert_eq!(
        ddl(&root, &["gates", "standard", "--human"]).0,
        0,
        "the documented order ends green"
    );
}

/// A linked worktree (`.git` is a file) is named as skipped, never judged:
/// it changes neither the fleet rows nor the exit code.
#[test]
fn fleet_reports_skipped_checkouts() {
    let temp = tempfile::tempdir().expect("tempdir");
    let fleet_dir = temp.path().join("fleet");
    std::fs::create_dir_all(&fleet_dir).expect("fleet dir");

    let enrolled = repo_in(&fleet_dir, "enrolled");
    assert_eq!(ddl(&enrolled, ADOPT).0, 0);

    // The base repo stays outside the fleet dir; only its linked worktree
    // is inside, so the worktree is the only `.git`-is-a-file entry.
    let base = repo_in(temp.path(), "base");
    git(&base, &["config", "user.email", "t@t"]);
    git(&base, &["config", "user.name", "t"]);
    std::fs::write(base.join("f.txt"), "x\n").expect("file");
    git(&base, &["add", "f.txt"]);
    git(&base, &["commit", "-q", "-m", "seed"]);
    git(
        &base,
        &[
            "worktree",
            "add",
            "--detach",
            fleet_dir.join("linked").to_str().expect("utf-8 path"),
        ],
    );

    let dir = fleet_dir.to_str().expect("utf-8 path");
    let (code, json) = ddl(
        temp.path(),
        &["gates", "standard", "--fleet", dir, "--json"],
    );
    assert_eq!(code, 0, "a skipped checkout cannot fail the fleet: {json}");
    assert_eq!(json["data"]["repos"], 1, "only the repo is judged");
    assert_eq!(json["data"]["failing"], 0);
    let rows = json["data"]["fleet"].as_array().expect("fleet rows");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["repo"], "enrolled");
    assert_eq!(rows[0]["ok"], true);
    assert_eq!(
        json["data"]["skipped"],
        serde_json::json!(["linked"]),
        "the linked checkout is named as skipped"
    );

    let mut human = assert_cmd::Command::cargo_bin("ddl").expect("ddl builds");
    common::clean_git_env(&mut human);
    let human_out = human
        .current_dir(temp.path())
        .args(["gates", "standard", "--fleet", dir])
        .output()
        .expect("ddl runs");
    assert_eq!(human_out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&human_out.stdout);
    assert!(stdout.contains("skipped"), "{stdout}");
}

/// A bd-only shim, a non-executable shim and a missing shim are all dead;
/// an executable lefthook shim is live.
#[cfg(unix)]
#[test]
fn hooks_path_check_requires_live_lefthook_shims() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().expect("tempdir");
    let root = repo_in(temp.path(), "r");
    std::fs::write(
        root.join("lefthook.yml"),
        "pre-commit:\n  commands:\npre-push:\n  commands:\ncommit-msg:\n  commands:\npost-commit:\n  commands:\noutput:\n  - failure\n",
    )
    .expect("lefthook.yml");
    let shim = |name: &str, body: &str, mode: u32| {
        let path = root.join(".git/hooks").join(name);
        std::fs::create_dir_all(root.join(".git/hooks")).expect("hooks dir");
        std::fs::write(&path, body).expect("shim");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).expect("chmod");
    };
    shim("pre-commit", "#!/bin/sh\nlefthook run pre-commit\n", 0o755);
    shim("pre-push", "#!/bin/sh\nbd hooks run pre-push\n", 0o755);
    shim("commit-msg", "#!/bin/sh\nlefthook run commit-msg\n", 0o644);

    let finding = || {
        let (_, json) = ddl(&root, &["doctor", "--json"]);
        json["data"]["repo"]["checks"]
            .as_array()
            .expect("repo checks")
            .iter()
            .find(|c| c["check"] == "ddl.repo.hooks-path")
            .expect("hooks-path entry")
            .clone()
    };
    let dead = finding();
    assert_eq!(dead["level"], "warn");
    let detail = dead["detail"].as_str().expect("detail");
    assert!(
        detail.contains("pre-push, commit-msg, post-commit"),
        "{detail}"
    );
    for hook in ["pre-push", "commit-msg", "post-commit"] {
        shim(hook, "#!/bin/sh\nlefthook run it\n", 0o755);
    }
    assert_eq!(finding()["level"], "pass");
}
