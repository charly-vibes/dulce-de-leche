//! Integration tests for the doctor environment check (`ddl.repo.env`,
//! DDL-5e98.1.10, openspec change `add-tool-environments`): a lock entry
//! missing from the store fails naming the tool, the version and `ddl sync`;
//! a clean environment passes while listing `Unverified-build` entries; a
//! managed tool installed from a local checkout (per `cargo install --list`)
//! warns; an ignore rule hiding `.ddl/tools.lock` fails (dot-ddl §
//! Environment Files); and fleet-lockstep divergence warns undeclared and
//! reports declared divergences informationally, never changing doctor's
//! exit code.

mod common;

use assert_cmd::Command;
use dulce_de_leche::platform::{Arch, Os};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// A digest-shaped sha256 fixture (64 hex chars).
const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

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

struct Fixture {
    repo: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
}

/// A git repo, a fresh ddl home (its store starts empty) and a bin dir for
/// stub executables — all temp dirs, so no test leaks into the machine's
/// real store or cargo state. A quiet `cargo` stub leads PATH: the doctor's
/// `cargo install --list` probe must read fixture output, never the
/// machine's real install state (which may carry local checkouts).
fn fixture() -> Fixture {
    let repo = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    stub_cargo_install_list(bin.path(), "");
    Fixture { repo, home, bin }
}

/// The lock's target key for the machine the test runs on (the `tools.lock`
/// naming, e.g. `linux-amd64`).
fn target_key() -> String {
    let os = Os::from_os_str(std::env::consts::OS).unwrap();
    let arch = Arch::from_arch_str(std::env::consts::ARCH).unwrap();
    format!("{}-{}", os.as_str(), arch.as_str())
}

/// The six release target keys, so a fixture lock carries an entry for
/// whichever target the machine resolves.
fn release_target_keys() -> [String; 6] {
    let mut keys = Vec::new();
    for os in ["darwin", "linux", "windows"] {
        for arch in ["amd64", "arm64"] {
            keys.push(format!("{os}-{arch}"));
        }
    }
    keys.try_into().unwrap()
}

/// What one tool's lock entry records per target: a verified release digest
/// or the install method of a cargo/npm-built entry (no cross-machine
/// sha256 — design D3).
enum LockSource {
    Release(&'static str),
    Method(&'static str),
}

/// `.ddl/tools.lock` pinning each tool on every release target —
/// platform-neutral, so the machine's target entry always exists.
fn write_lock(root: &Path, tools: &[(&str, &str, LockSource)]) {
    let mut text = "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n".to_string();
    for (tool, version, source) in tools {
        text.push_str(&format!("\n[tools.{tool}]\nversion = \"{version}\"\n"));
        for target in release_target_keys() {
            text.push_str(&format!("\n[tools.{tool}.targets.{target}]\n"));
            text.push_str(&format!(
                "source = \"https://example.invalid/{tool}_{version}_{target}.tar.gz\"\n"
            ));
            match source {
                LockSource::Release(sha256) => {
                    text.push_str(&format!("sha256 = \"{sha256}\"\n"));
                }
                LockSource::Method(method) => {
                    text.push_str(&format!("method = \"{method}\"\n"));
                }
            }
        }
    }
    std::fs::create_dir_all(root.join(".ddl")).unwrap();
    std::fs::write(root.join(".ddl/tools.lock"), text).unwrap();
}

/// Materialize a store entry the way the store writes it: `identity.json`
/// beside `bin/`, carrying the verified archive digest — or, for a
/// cargo/npm entry, no digest, the install method and the
/// `Unverified-build` label.
fn install_entry(home: &Path, tool: &str, version: &str, source: &LockSource) {
    let entry = home
        .join("store")
        .join(tool)
        .join(version)
        .join(target_key());
    std::fs::create_dir_all(entry.join("bin")).unwrap();
    let mut identity = serde_json::json!({
        "tool": tool,
        "version": version,
        "target": target_key(),
        "source": format!("https://example.invalid/{tool}.tar.gz"),
        "verification": dulce_de_leche::store::UNVERIFIED_BUILD,
    });
    match source {
        LockSource::Release(sha256) => {
            identity["sha256"] = serde_json::json!(sha256);
            identity["verification"] = serde_json::json!("verified");
        }
        LockSource::Method(method) => {
            identity["method"] = serde_json::json!(method);
        }
    }
    std::fs::write(
        entry.join("identity.json"),
        serde_json::to_string_pretty(&identity).unwrap(),
    )
    .unwrap();
}

fn ddl_doctor(fixture: &Fixture) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        [fixture.bin.path().to_path_buf()]
            .into_iter()
            .chain(std::env::split_paths(&inherited)),
    )
    .unwrap();
    cmd.current_dir(fixture.repo.path())
        .env("DDL_HOME", fixture.home.path())
        .env("PATH", path)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .args(["doctor", "--json"])
        .timeout(CMD_TIMEOUT);
    cmd
}

/// The repo-scope findings under `data.repo.checks` (doctor_command.rs
/// parsing contract).
fn repo_checks(cmd: &mut Command) -> Vec<Value> {
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value = serde_json::from_slice(&out).unwrap();
    envelope["data"]["repo"]["checks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// The `ddl.repo.env` findings of one doctor run (owned — the run's output
/// dies with the statement).
fn env_findings(cmd: &mut Command) -> Vec<Value> {
    repo_checks(cmd)
        .into_iter()
        .filter(|i| i["check"] == "ddl.repo.env")
        .collect()
}

/// The `ddl.repo.ddl-ignore` findings of one doctor run.
fn ignore_findings(cmd: &mut Command) -> Vec<Value> {
    repo_checks(cmd)
        .into_iter()
        .filter(|i| i["check"] == "ddl.repo.ddl-ignore")
        .collect()
}

/// Stub `cargo` whose `install --list` prints `listing` (empty: a machine
/// with no cargo-managed installs). The checkout test writes the listing
/// shape `cargo install --list` prints: one managed tool installed from a
/// local checkout (`wai-cli` builds the `wai` binary) and one registry
/// install, which must not be flagged.
fn stub_cargo_install_list(bin: &Path, listing: &str) {
    let cargo = bin.join("cargo");
    std::fs::write(&cargo, format!("#!/bin/sh\ncase \"$1 $2\" in\n  \"install --list\") printf '%s' '{listing}' ;;\nesac\nexit 0\n"))
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

const CHECKOUT_LISTING: &str =
    "wai-cli v2026.11.17 (/home/dev/wai-checkout):\n    wai\npretender v0.12.0:\n    pretender\n";

/// health / Lock entry missing from store: `.ddl/tools.lock` names a version
/// absent from the store — doctor reports a failure naming the tool, the
/// version and `ddl sync`, and `--strict` exits non-zero.
#[test]
fn store_lock_entry_missing_from_store_fails() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "2026.11.17", LockSource::Release(SHA))],
    );

    let findings = env_findings(&mut ddl_doctor(&f));
    assert_eq!(findings.len(), 1, "one fail finding expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("wai") && detail.contains("2026.11.17"),
        "the failure names the tool and the locked version: {detail}"
    );
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains("ddl sync"),
        "the failure suggests ddl sync: {findings:?}"
    );

    ddl_doctor(&f).args(["--strict"]).assert().failure();
}

/// health / Self row satisfied by the running binary: the lock may name
/// ddl, but ddl's own install guard refuses self store-writes (resolve.rs
/// self-name message) — the store can never hold ddl. The env check
/// treats the running binary as the row's proof: no fail finding when the
/// running version matches the lock (found blocking DDL-5e98.1.13's
/// canary meter).
#[test]
fn self_row_satisfied_by_running_binary() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("ddl", "0.14.0", LockSource::Release(SHA))],
    );

    let findings = env_findings(&mut ddl_doctor(&f));
    assert!(
        findings.iter().all(|i| i["level"] != "fail"),
        "the self row must not fail on a missing store entry: {findings:?}"
    );
}

/// health / Self row version mismatch: a lock naming a ddl version other
/// than the running binary's gets an advisory naming both versions, never
/// a store-missing failure.
#[test]
fn self_row_mismatch_is_advisory() {
    let f = fixture();
    write_lock(f.repo.path(), &[("ddl", "0.9.0", LockSource::Release(SHA))]);

    let findings = env_findings(&mut ddl_doctor(&f));
    assert!(
        findings.iter().all(|i| i["level"] != "fail"),
        "the self row must not fail: {findings:?}"
    );
    assert!(
        findings.iter().any(|i| i["level"] != "fail"
            && i["detail"]
                .as_str()
                .is_some_and(|d| d.contains("running ddl"))),
        "the mismatch names the running ddl without failing: {findings:?}"
    );
}

/// health / Clean environment: every lock entry is stored, the recorded
/// sha256 matches, so the check passes — and the cargo/npm-built entry is
/// listed as `Unverified-build` without failing the check.
#[test]
fn store_clean_environment_lists_unverified_builds_without_failing() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[
            ("wai", "2026.11.17", LockSource::Release(SHA)),
            ("openspec", "2.1.0", LockSource::Method("npm install")),
        ],
    );
    install_entry(
        f.home.path(),
        "wai",
        "2026.11.17",
        &LockSource::Release(SHA),
    );
    install_entry(
        f.home.path(),
        "openspec",
        "2.1.0",
        &LockSource::Method("npm install"),
    );

    let findings = env_findings(&mut ddl_doctor(&f));
    assert!(
        findings
            .iter()
            .all(|f| f["level"] != "warn" && f["level"] != "fail"),
        "a clean environment must not warn or fail: {findings:?}"
    );
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("Unverified-build")
            && detail.contains("openspec")
            && detail.contains("2.1.0"),
        "the npm-built entry is listed, naming the tool and version: {detail}"
    );
}

/// health / Local-checkout install detected: `cargo install --list` reports
/// a managed tool installed from a local path — doctor warns naming the
/// tool and the path, suggesting a `[dev]` override plus `cargo uninstall`.
#[test]
fn checkout_local_checkout_install_detected_warns() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "2026.11.17", LockSource::Release(SHA))],
    );
    install_entry(
        f.home.path(),
        "wai",
        "2026.11.17",
        &LockSource::Release(SHA),
    );
    stub_cargo_install_list(f.bin.path(), CHECKOUT_LISTING);

    let findings = env_findings(&mut ddl_doctor(&f));
    assert_eq!(findings.len(), 1, "one warn expected: {findings:?}");
    assert_eq!(findings[0]["level"], "warn");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("wai") && detail.contains("/home/dev/wai-checkout"),
        "the warning names the tool and the checkout path: {detail}"
    );
    let fix = findings[0]["fix"].as_str().unwrap_or("");
    assert!(
        fix.contains("[dev]") && fix.contains("cargo uninstall wai-cli"),
        "the fix names the [dev] override and the uninstall: {findings:?}"
    );
    assert!(
        !detail.contains("pretender"),
        "a registry install (no local path) is never flagged: {detail}"
    );
}

/// dot-ddl / Ignore rule hides the lock: a root ignore rule matching
/// `.ddl/tools.lock` fails doctor, naming the rule and its file, pointing
/// the fix at the ddl-owned `.ddl/.gitignore`.
#[test]
fn ignore_rule_hiding_the_lock_fails() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "2026.11.17", LockSource::Release(SHA))],
    );
    std::fs::write(f.repo.path().join(".gitignore"), ".ddl/tools.lock\n").unwrap();

    let findings = ignore_findings(&mut ddl_doctor(&f));
    assert_eq!(findings.len(), 1, "one fail finding expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(".ddl/tools.lock"),
        "the failure names the lock: {detail}"
    );
    assert!(
        detail.contains(".gitignore"),
        "the failure names the rule's file: {detail}"
    );
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains(".ddl/.gitignore"),
        "the fix points at the ddl-owned .ddl/.gitignore: {findings:?}"
    );

    ddl_doctor(&f).args(["--strict"]).assert().failure();
}

/// Control: with no hiding rule the lock stays addable and the ignore check
/// does not fire — it targets rules, not the mere existence of the lock.
#[test]
fn ignore_lock_without_a_rule_stays_clean() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "2026.11.17", LockSource::Release(SHA))],
    );
    let findings = ignore_findings(&mut ddl_doctor(&f));
    assert!(
        findings.iter().all(|f| f["level"] != "fail"),
        "no rule present — the check must not fail, got: {findings:?}"
    );
}

/// A PATH front for a doctor/init child: `front` directories lead, then
/// the fixture's stub-cargo bin, then the inherited PATH.
fn path_with_front(fixture_bin: &Path, front: &[PathBuf]) -> std::ffi::OsString {
    std::env::join_paths(
        front
            .iter()
            .cloned()
            .chain([fixture_bin.to_path_buf()])
            .chain(std::env::split_paths(
                &std::env::var_os("PATH").unwrap_or_default(),
            )),
    )
    .unwrap()
}

/// A doctor run with `front` directories leading PATH (the shadowing
/// fixtures control PATH order; the env stubs stay behind).
fn ddl_doctor_path(f: &Fixture, front: &[PathBuf], home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(f.repo.path())
        .env("DDL_HOME", f.home.path())
        .env("PATH", path_with_front(f.bin.path(), front))
        .env("SHELL", "/bin/bash")
        .env("HOME", home)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .args(["doctor", "--json"])
        .timeout(CMD_TIMEOUT);
    cmd
}

/// The `ddl.repo.path` findings of one doctor run.
fn path_findings(cmd: &mut Command) -> Vec<Value> {
    repo_checks(cmd)
        .into_iter()
        .filter(|i| i["check"] == "ddl.repo.path")
        .collect()
}

/// health / Shadowing directory ahead of shims: a PATH directory holding a
/// managed tool binary ahead of the shims directory fails doctor, naming
/// both directories and the line to add to the shell profile.
#[test]
fn path_shadowing_directory_ahead_of_shims_fails_naming_both_directories() {
    let f = fixture();
    let shadow = tempfile::tempdir().unwrap();
    let stub = shadow.path().join("pretender");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = tempfile::tempdir().unwrap();
    let shims = f.home.path().join("shims");
    std::fs::create_dir_all(&shims).unwrap();
    let front = [shadow.path().to_path_buf(), shims.clone()];

    let findings = path_findings(&mut ddl_doctor_path(&f, &front, home.path()));
    assert_eq!(findings.len(), 1, "one fail finding expected: {findings:?}");
    assert_eq!(findings[0]["level"], "fail");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains(shadow.path().to_str().unwrap())
            && detail.contains(shims.to_str().unwrap()),
        "the failure names both directories: {detail}"
    );
    let fix = findings[0]["fix"].as_str().unwrap_or("");
    let expected = format!("export PATH=\"{}:$PATH\"", shims.display());
    assert!(
        fix.contains(&expected),
        "the fix carries the exact PATH line: {fix}"
    );

    ddl_doctor_path(&f, &front, home.path())
        .args(["--strict"])
        .assert()
        .failure();
}

/// Control: with the shims directory leading every tool directory on PATH
/// the precedence check stays silent — it targets shadowing, not the mere
/// presence of managed binaries.
#[test]
fn path_shims_leading_every_tool_directory_stays_quiet() {
    let f = fixture();
    let shadow = tempfile::tempdir().unwrap();
    let stub = shadow.path().join("pretender");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let home = tempfile::tempdir().unwrap();
    let shims = f.home.path().join("shims");
    std::fs::create_dir_all(&shims).unwrap();
    let front = [shims.clone(), shadow.path().to_path_buf()];

    let findings = path_findings(&mut ddl_doctor_path(&f, &front, home.path()));
    assert!(
        findings.iter().all(|i| i["level"] != "fail"),
        "shims first — the check must not fail, got: {findings:?}"
    );
}

/// health / Init offers the profile line: `ddl init --yes` appends the
/// exact PATH line for the detected shell idempotently — one fixture per
/// shell (bash, zsh, fish, PowerShell).
#[test]
fn path_init_appends_the_profile_line_idempotently_for_every_shell() {
    /// The POSIX `export PATH=` line (bash and zsh share it).
    fn export_line(shims: &Path) -> String {
        format!("export PATH=\"{}:$PATH\"", shims.display())
    }
    struct ShellFixture {
        env_shell: &'static str,
        profile: &'static str,
        line_of: fn(&Path) -> String,
    }
    let shells = [
        ShellFixture {
            env_shell: "/bin/bash",
            profile: ".bashrc",
            line_of: export_line,
        },
        ShellFixture {
            env_shell: "/usr/bin/zsh",
            profile: ".zshrc",
            line_of: export_line,
        },
        ShellFixture {
            env_shell: "/usr/bin/fish",
            profile: ".config/fish/config.fish",
            line_of: |shims: &Path| format!("fish_add_path --prepend \"{}\"", shims.display()),
        },
        ShellFixture {
            env_shell: "/usr/bin/pwsh",
            profile: "Documents/PowerShell/Microsoft.PowerShell_profile.ps1",
            line_of: |shims: &Path| format!("$env:PATH = \"{};$env:PATH\"", shims.display()),
        },
    ];
    for sh in &shells {
        let home = tempfile::tempdir().unwrap();
        let cwd = tempfile::tempdir().unwrap();
        let ddl_home = home.path().join(".ddl-home");
        let shims = ddl_home.join("shims");
        std::fs::create_dir_all(&shims).unwrap();

        let run_init = |home: &Path, cwd: &Path| {
            let mut cmd = Command::cargo_bin("ddl").unwrap();
            common::clean_git_env(&mut cmd);
            cmd.current_dir(cwd)
                .env("DDL_HOME", &ddl_home)
                .env("SHELL", sh.env_shell)
                .env("HOME", home)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_SYSTEM", "/dev/null")
                .args([
                    "init",
                    "--human",
                    "--yes",
                    "--no-install",
                    "--tools",
                    "kaya",
                ])
                .timeout(CMD_TIMEOUT);
            cmd.output().unwrap()
        };
        let profile = home.path().join(sh.profile);
        let expected = (sh.line_of)(&shims);

        let first = run_init(home.path(), cwd.path());
        let stdout = String::from_utf8_lossy(&first.stdout);
        assert!(
            stdout.contains(&expected),
            "{}: init must print the exact PATH line, got: {stdout}",
            sh.env_shell
        );
        let text = std::fs::read_to_string(&profile).unwrap_or_default();
        assert_eq!(
            text.matches(&expected).count(),
            1,
            "{}: --yes appends the line to the profile once, got: {text}",
            sh.env_shell
        );

        run_init(home.path(), cwd.path());
        let text = std::fs::read_to_string(&profile).unwrap_or_default();
        assert_eq!(
            text.matches(&expected).count(),
            1,
            "{}: re-running init must stay idempotent, got: {text}",
            sh.env_shell
        );
    }
}

/// version-management / health Divergence reported (undeclared): the
/// repository lock differs from the fleet pins without a `[diverge]`
/// declaration — doctor warns naming the tool, both versions and
/// `ddl upgrade <tool>`, and the warning does not change doctor's exit code.
#[test]
fn diverge_undeclared_divergence_warns_naming_the_upgrade() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "999.9.9", LockSource::Release(SHA))],
    );
    install_entry(f.home.path(), "wai", "999.9.9", &LockSource::Release(SHA));

    let findings = env_findings(&mut ddl_doctor(&f));
    assert_eq!(findings.len(), 1, "one warn expected: {findings:?}");
    assert_eq!(findings[0]["level"], "warn");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("wai") && detail.contains("999.9.9") && detail.contains("2026.11.17"),
        "the warning names the tool, the locked version and the fleet pin: \
         {detail}"
    );
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains("ddl upgrade wai"),
        "the warning names the upgrade: {findings:?}"
    );
}

/// version-management / health Divergence reported (declared): a `[diverge]`
/// entry in `.ddl/tools.toml` turns the divergence informational, carrying
/// the recorded reason.
#[test]
fn diverge_declared_divergence_is_informational_with_the_reason() {
    let f = fixture();
    write_lock(
        f.repo.path(),
        &[("wai", "999.9.9", LockSource::Release(SHA))],
    );
    install_entry(f.home.path(), "wai", "999.9.9", &LockSource::Release(SHA));
    std::fs::write(
        f.repo.path().join(".ddl/tools.toml"),
        "[diverge]\nwai = \"canary pending DDL-xyz\"\n",
    )
    .unwrap();

    let findings = env_findings(&mut ddl_doctor(&f));
    assert_eq!(findings.len(), 1, "one advisory expected: {findings:?}");
    assert_eq!(
        findings[0]["level"], "pass",
        "a declared divergence is informational (advisory renders \
         pass-level): {findings:?}"
    );
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("canary pending DDL-xyz") && detail.contains("999.9.9"),
        "the advisory carries the recorded reason: {detail}"
    );
}
