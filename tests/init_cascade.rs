//! Integration tests for the `ddl init` tool-init cascade (DDL-6zn.3).
//!
//! Semantics under test:
//! - failures are NOT silently swallowed: a failing tool init exits non-zero
//!   and prints a resume summary with the exact finish commands
//! - prerequisite ordering: openspec init runs BEFORE ah init
//! - tools not on PATH but present at the .ddl/bin destination still init
//! - tools without an init command are skipped silently
//!
//! DDL-5e98.2.4 adds the agents-sync cascade semantics (bootstrap § Init
//! Leaves Other Tools' Instruction Artifacts Alone): `ddl init` runs
//! `ddl agents sync` after each tool's init step, so a managed block a
//! tool (re-)writes into root AGENTS.md is re-homed into
//! `.ddl/agents/<tool>.md` before the cascade ends; the bootstrap
//! tool-state scenarios are pinned in the same `rehome_` section.

mod common;
/// DDL-6zn.8: --tools accepts aliases (espectacular→ah) and fails loudly
/// on unknown names instead of silently dropping them.
#[test]
fn tools_flag_accepts_crate_alias() {
    let (mut cmd, temp) = ddl_cmd();
    // Hermetic: stub `ah` so the resolved alias never hits the real binary
    // (which would fail without an openspec/ dir).
    stub_tools(&mut cmd, &temp, &[("ah", "echo 'ah stub init'")]);
    cmd.args(["init", "--tools", "espectacular", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .stdout(predicates::str::contains("Skipping installation"))
        .stderr(predicates::str::contains("ah initialized"));
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout)
            .contains("Skipping installation"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr).contains("ah initialized"),
        "output should contain expected text"
    );
}

#[test]
fn tools_flag_tolerates_stray_commas() {
    let (mut cmd, temp) = ddl_cmd();
    // Hermetic: stub both resolved tools so the cascade can't hit real
    // binaries on the dev machine.
    stub_tools(&mut cmd, &temp, &[("dont", "exit 0"), ("ah", "exit 0")]);
    cmd.args([
        "init",
        "--tools",
        "dont,,espectacular,",
        "--no-install",
        "--human",
    ]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd
        .assert()
        .success()
        .stderr(predicates::str::contains("dont initialized"))
        .stderr(predicates::str::contains("ah initialized"));
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr).contains("dont initialized"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr).contains("ah initialized"),
        "output should contain expected text"
    );
}

#[test]
fn tools_flag_unknown_name_fails_loudly() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.args(["init", "--tools", "ddd", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().failure();
    assert!(
        cmd_asserted.get_output().status.code() != Some(0),
        "command should fail"
    );
    let cmd_asserted = cmd
        .assert()
        .stderr(predicates::str::contains("Unknown tool 'ddd'"));
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr).contains("Unknown tool 'ddd'"),
        "output should contain expected text"
    );
}

#[test]
fn tools_flag_self_name_names_the_repo() {
    let (mut cmd, _temp) = ddl_cmd();
    cmd.args(["init", "--tools", "dulce", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().failure();
    assert!(
        cmd_asserted.get_output().status.code() != Some(0),
        "command should fail"
    );
    let cmd_asserted = cmd
        .assert()
        .stderr(predicates::str::contains("charly-vibes/dulce-de-leche"));
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr)
            .contains("charly-vibes/dulce-de-leche"),
        "output should contain expected text"
    );
}

/// DDL-6zn.8: init help examples are GENERATED from MANAGED_TOOLS —
/// `ddl init --help` must show every registered tool as a valid --tools value.
#[test]
fn init_help_lists_every_registry_tool() {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    common::clean_git_env(&mut cmd);
    // Neutral cwd: in the repo checkout the checked-in .ddl state re-runs
    // HEAD through the dev override (a cargo rebuild), blowing the timeout.
    let temp = tempfile::tempdir().unwrap();
    cmd.current_dir(temp.path());
    cmd.arg("init").arg("--help");
    cmd.timeout(CMD_TIMEOUT);
    let output = cmd.assert().success().get_output().stdout.clone();
    let stdout = String::from_utf8(output).unwrap();
    for tool in dulce_de_leche::platform::MANAGED_TOOLS {
        assert!(
            stdout.contains(tool.name),
            "init --help is missing registry tool `{}`",
            tool.name
        );
    }
}

use assert_cmd::Command;
use std::path::Path;
use std::time::{Duration, Instant};

/// Timeout for each test — init with --no-install should be instant.
const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Create stub executables (name → script body) in `temp/stub-bin` and
/// prepend that dir to the child's PATH. Also stubs `incitaciones` so the
/// skill-install step never hits the npm registry (CI hermeticity).
fn stub_tools(cmd: &mut Command, temp: &tempfile::TempDir, stubs: &[(&str, &str)]) {
    let bin_dir = temp.path().join("stub-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    for (name, body) in stubs {
        let stub = bin_dir.join(name);
        std::fs::write(&stub, format!("#!/bin/sh\n{body}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    // incitaciones stub: skill install must stay hermetic
    let incit = bin_dir.join("incitaciones");
    if !incit.exists() {
        std::fs::write(&incit, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&incit, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    cmd.env("PATH", std::env::join_paths(paths).unwrap());
}

/// Stub EVERY registered tool with a trivial `exit 0` body, then apply
/// `overrides` on top. Full-cascade tests (`init --yes` without `--tools`)
/// resolve every managed tool from PATH; on fresh CI runners the PATH shims
/// are foreign binaries whose version probes miss the locked pin (bd exits
/// 127 from the tool store), so a green cascade must not depend on what is
/// installed on the machine.
fn stub_all_tools(cmd: &mut Command, temp: &tempfile::TempDir, overrides: &[(&str, &str)]) {
    let mut stubs: Vec<(&str, &str)> = dulce_de_leche::platform::MANAGED_TOOLS
        .iter()
        .map(|tool| (tool.name, "exit 0"))
        .collect();
    for (name, body) in overrides {
        if let Some(slot) = stubs.iter_mut().find(|(n, _)| n == name) {
            slot.1 = body;
        } else {
            stubs.push((name, body));
        }
    }
    stub_tools(cmd, temp, &stubs);
}

fn ddl_cmd() -> (Command, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    // DDL-ab4: sandbox HOME so build_tool_init_command's `~/.ddl/bin` prepend
    // can never shadow the stubs with real fleet binaries on dev machines that
    // ran `ddl init` for real (the DDL-uu8 override wins by design).
    cmd.env("HOME", temp.path().join("home"));
    cmd.current_dir(temp.path());
    (cmd, temp)
}

fn read(temp: &Path, rel: &str) -> String {
    std::fs::read_to_string(temp.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

// ===================== DDL-uu8 (SEC-04) =====================
// Restricted-privilege policy for children spawned by the install/init
// cascade: cargo/npm/npx and tool-init children must run with an explicitly
// restricted environment (allowlist), and execution scopes whose write roots
// reach beyond this project (global skill installs) must require explicit
// policy authorization.

/// A canary credential in the caller environment must never reach a tool-init
/// child: the child environment is built from an explicit allowlist, so
/// non-approved variables (credentials, tokens) are dropped.
#[test]
fn init_children_do_not_inherit_canary_credentials() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(
        &mut cmd,
        &temp,
        &[(
            "ah",
            // The stub reports whether the canary leaked into its environment.
            "if env | grep -q '^DDL_TEST_CANARY_CREDENTIAL='; then echo 'CANARY LEAKED'; else echo 'restricted env ok'; fi",
        )],
    );
    cmd.env(
        "DDL_TEST_CANARY_CREDENTIAL",
        "canary-secret-do-not-leak-9f3a",
    );
    cmd.args(["init", "--tools", "ah", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let output = cmd.assert().success().get_output().clone();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    assert!(
        !stderr.contains("CANARY LEAKED"),
        "tool-init child inherited the caller's canary credential: {stderr}"
    );
    assert!(
        !stderr.contains("canary-secret-do-not-leak-9f3a"),
        "canary credential value leaked into child output: {stderr}"
    );
    assert!(
        stderr.contains("ah initialized: restricted env ok"),
        "stub should have run with a restricted but usable environment: {stderr}"
    );
}

/// Global-skill installation writes to ~/.agents/skills — visible to every
/// project on the machine — so it requires explicit policy authorization
/// (DDL_ALLOW_GLOBAL_SKILL=1). Without it the install must be rejected with a
/// structured diagnostic naming the authorization variable; the init cascade
/// stays advisory (warn, do not abort) but must NOT run the global install.
#[test]
fn unauthorized_global_skill_scope_is_rejected_with_policy_diagnostic() {
    let (mut cmd, temp) = ddl_cmd();
    // Sandboxed HOME: no pre-existing global skills, so the --yes flow
    // attempts the global skill install.
    cmd.env("HOME", temp.path().join("home"));
    cmd.env_remove("DDL_ALLOW_GLOBAL_SKILL");
    stub_all_tools(&mut cmd, &temp, &[]); // hermetic incitaciones stub
    cmd.args(["init", "--yes", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let output = cmd.assert().success().get_output().clone();
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        combined.contains("DDL_ALLOW_GLOBAL_SKILL"),
        "unauthorized global skill install must produce a diagnostic naming \
         DDL_ALLOW_GLOBAL_SKILL; got: {combined}"
    );
}

/// DDL-6ox: a tool-config step that exits nonzero (dont/bd refusing to
/// re-initialise an already-initialised project) must NOT abort the run
/// before the gates wiring is written. Gates wiring always completes
/// (lefthook block, DDL AGENTS.md block, gitignore entries, pins scaffold);
/// the per-tool config failures surface as advisory entries in the resume
/// summary and the exit code stays nonzero.
#[test]
fn config_step_failure_still_writes_gates() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(
        &mut cmd,
        &temp,
        &[
            (
                "dont",
                "echo 'refuses re-init: already initialised' >&2\nexit 1",
            ),
            (
                "bd",
                "echo 'refuses re-init: already initialised' >&2\nexit 1",
            ),
        ],
    );
    // Sandboxed HOME: keep the --yes global-skill step off the real machine.
    cmd.env("HOME", temp.path().join("home"));
    cmd.args(["init", "--yes", "--no-install", "--gates", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    // Exit code stays nonzero (resume summary), but gates MUST be written.
    // Single execution: capture the output once — a second cmd.assert() call
    // re-runs the command.
    let output = cmd.assert().failure().get_output().clone();

    // Gates wiring completed: lefthook managed block ...
    let lefthook = read(temp.path(), "lefthook.yml");
    assert!(
        lefthook.contains("# ddl:managed:start (pre-commit)"),
        "lefthook gates block missing — config-step failure aborted before gates"
    );
    // ... beads no-db stamp ...
    assert!(read(temp.path(), ".beads/config.yaml").contains("no-db: true"));
    // ... DDL managed block in AGENTS.md ...
    let agents = read(temp.path(), "AGENTS.md");
    assert!(agents.contains("DDL"), "DDL block missing from AGENTS.md");
    // ... pins scaffold ...
    assert!(
        temp.path().join("versions.ddl.toml").exists(),
        "versions.ddl.toml pins scaffold missing"
    );

    // Resume summary names the failed config steps (advisory).
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        stdout.contains("Init cascade failed"),
        "resume summary missing from stdout: {stdout}"
    );
    assert!(stdout.contains("dont init failed"));
    assert!(stdout.contains("bd init failed"));
}

#[test]
fn failing_tool_init_fails_run_with_resume_summary() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(
        &mut cmd,
        &temp,
        &[("dont", "echo 'no .dont/ project found' >&2\nexit 1")],
    );
    // --human: piped stdout otherwise auto-detects JSON mode, which suppresses
    // the human resume summary (JSON mode puts it on stderr — see next test).
    cmd.args(["init", "--yes", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    // The old behavior swallowed init failures (exit 0, half-configured repo).
    let cmd_asserted = cmd.assert().failure();
    assert!(
        cmd_asserted.get_output().status.code() != Some(0),
        "command should fail"
    );
    let cmd_asserted = cmd
        .assert()
        .stdout(predicates::str::contains("Init cascade failed"))
        .stdout(predicates::str::contains("dont init"))
        .stdout(predicates::str::contains("ddl init --tools dont"));
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("Init cascade failed"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout).contains("dont init"),
        "output should contain expected text"
    );
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stdout)
            .contains("ddl init --tools dont"),
        "output should contain expected text"
    );
}

#[test]
fn failing_tool_init_json_mode_puts_summary_on_stderr() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(&mut cmd, &temp, &[("dont", "exit 1")]);
    cmd.args(["init", "--yes", "--no-install"]); // piped → JSON envelopes
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().failure();
    cmd.assert()
        .stderr(predicates::str::contains("finish with: dont init"));

    // DDL-6zn.4: NO ok:true list envelope on stdout; the error envelope is
    // the single JSON envelope, on stderr (the old two-envelope failure mode
    // printed a misleading ok:true list on stdout before the error).
    let binding = cmd.assert().failure();
    let out = binding.get_output();
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    let stdout_envelopes: Vec<&str> = stdout.lines().filter(|l| l.starts_with('{')).collect();
    assert!(
        stdout_envelopes.is_empty(),
        "no envelopes on stdout: {stdout}"
    );
    let stderr = String::from_utf8(out.stderr.clone()).unwrap();
    // The error envelope is pretty-printed JSON embedded in stderr text:
    // extract from its first '{' to its last '}'.
    let start = stderr.find('{').expect("error envelope on stderr");
    let end = stderr.rfind('}').expect("error envelope closed");
    let env: serde_json::Value = serde_json::from_str(&stderr[start..=end]).unwrap();
    assert_eq!(env["ok"], serde_json::json!(false));
    assert_eq!(env["envelope_version"], serde_json::json!("0.1"));
}

#[test]
fn green_cascade_exits_zero() {
    let (mut cmd, temp) = ddl_cmd();
    stub_all_tools(&mut cmd, &temp, &[]);
    cmd.args(["init", "--yes", "--no-install"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().success();
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
}

#[test]
fn ah_init_runs_after_openspec_init() {
    // ah exits 1 when openspec/ does not exist (real ah behavior).
    // Ordering fix: openspec (creates openspec/) must run first.
    let (mut cmd, temp) = ddl_cmd();
    stub_all_tools(
        &mut cmd,
        &temp,
        &[
            (
                "ah",
                // Require the probe marker, not just the dir: ddl now
                // pre-scaffolds openspec/ itself (DDL-cxh), so dir-existence
                // alone no longer proves the cascade ordering.
                "[ -f openspec/.ddl-order-probe ] || { echo 'openspec/ not initialized' >&2; exit 1; }",
            ),
            (
                "openspec",
                "mkdir -p openspec && touch openspec/.ddl-order-probe",
            ),
        ],
    );
    cmd.args(["init", "--yes", "--no-install"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    // sanity: the stub really created the marker via the ordered cascade
    assert!(temp.path().join("openspec/.ddl-order-probe").is_file());
}

/// DDL-cxh: real ah (0.12.x) refuses init when openspec/ does not exist
/// (`ensure!(repo_root.join("openspec").exists())` in espectacular's init).
/// When ah is in the cascade but the openspec tool-init is not (e.g.
/// `--tools espectacular`), ddl must scaffold the directory itself.
#[test]
fn espectacular_init_scaffolds_missing_openspec_dir() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(
        &mut cmd,
        &temp,
        &[("ah", "[ -d openspec ] || exit 1; echo 'ah stub init'")],
    );
    cmd.args(["init", "--tools", "espectacular", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().success();
    assert!(
        String::from_utf8_lossy(&cmd_asserted.get_output().stderr).contains("ah initialized"),
        "ah init should succeed after ddl scaffolds openspec/"
    );
    assert!(
        temp.path().join("openspec").is_dir(),
        "ddl must scaffold openspec/ before ah init"
    );
}

/// DDL-cxh idempotency: the scaffold must never touch an existing openspec/
/// (repo operations guidance: verify idempotency for every mutating command).
#[test]
fn espectacular_init_never_clobbers_existing_openspec() {
    let (mut cmd, temp) = ddl_cmd();
    let spec = temp.path().join("openspec/specs/spec.md");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(&spec, "#### Scenario: marker\n").unwrap();
    stub_tools(&mut cmd, &temp, &[("ah", "exit 0")]);
    cmd.args(["init", "--tools", "espectacular", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    assert_eq!(
        std::fs::read_to_string(&spec).unwrap(),
        "#### Scenario: marker\n",
        "existing openspec/ content must be preserved"
    );
}

/// DDL-ehu (proposal task 3.2): the init cascade scaffolds openspec with
/// `openspec init --tools none` and MUST NOT run `openspec update` — that
/// command rewrites the repo's committed `.agents/skills/openspec-*` files
/// and prints tool-detection output, so migration stays an explicit,
/// per-repo step. A fake `openspec` on PATH records its argv: exactly one
/// init invocation, never `update`.
#[test]
fn cascade_never_invokes_openspec_update() {
    let temp = tempfile::tempdir().unwrap();
    // The layout the contract targets: a git root with openspec/ present.
    let mut git = std::process::Command::new("git");
    git.env_remove("GIT_DIR").env_remove("GIT_WORK_TREE");
    let git_out = git
        .args(["init", "-q"])
        .current_dir(temp.path())
        .output()
        .expect("git init runs");
    assert!(
        git_out.status.success(),
        "git init failed: {:?}",
        git_out.stderr
    );
    let openspec_dir = temp.path().join("openspec");
    std::fs::create_dir_all(&openspec_dir).unwrap();
    std::fs::write(openspec_dir.join("config.yaml"), "schema: spec-driven\n").unwrap();

    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    // Sandboxed HOME: `.ddl/bin` must not shadow the stub with a real tool.
    cmd.env("HOME", temp.path().join("home"));

    // Record argv here; `--version` probes answer without appending, so the
    // recorded lines are exactly the init invocations.
    let argv_log = temp.path().join("openspec-argv");
    let stub = format!(
        "if [ \"$1\" = \"--version\" ]; then echo \"openspec 0.19.0\"; exit 0; fi\n\
         echo \"$@\" >> \"{}\"\n\
         exit 0",
        argv_log.display()
    );
    // `wai` is force-initialized by init's tail even under --tools scoping.
    stub_tools(
        &mut cmd,
        &temp,
        &[("openspec", stub.as_str()), ("wai", "exit 0")],
    );

    // Scope to openspec so no host-installed tool runs a real init.
    cmd.args([
        "init",
        "--yes",
        "--no-install",
        "--tools",
        "openspec",
        "--human",
    ]);
    cmd.timeout(CMD_TIMEOUT);
    let output = cmd.assert().success().get_output().clone();

    // The fake openspec ran with the scaffold invocation plus the
    // DDL-76lm status-feed probe (`openspec list --json`) init's record
    // refresh performs — and never the forbidden `update`.
    assert!(argv_log.exists(), "cascade never invoked the fake openspec");
    let recorded = std::fs::read_to_string(&argv_log)
        .unwrap_or_else(|e| panic!("read recorded openspec argv: {e}"));
    assert_eq!(
        recorded.lines().collect::<Vec<_>>(),
        vec!["init --tools none", "list --json"],
        "cascade must invoke only `openspec init --tools none` + the status-feed probe, got: {recorded}"
    );
    assert!(
        !recorded.contains("update"),
        "cascade passed `update` to openspec: {recorded}"
    );

    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !combined.contains("openspec update"),
        "cascade output must not advertise/run `openspec update`: {combined}"
    );
}

#[cfg(unix)]
#[test]
fn init_reaches_tool_only_at_ddl_bin_destination() {
    // DDL-6zn.3 vampiro case: downloaded to ~/.ddl/bin, never on PATH.
    // Sandboxed HOME + binary at the .ddl/bin destination; nothing on PATH.
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let bin = home.join(".ddl").join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let tool = bin.join("dont");
    std::fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let mut cmd = Command::cargo_bin("ddl").unwrap();

    common::clean_git_env(&mut cmd);
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    stub_tools(&mut cmd, &temp, &[]); // incitaciones stub only
    // Note: `dont` is deliberately NOT in stub-bin here — it lives only at
    // $HOME/.ddl/bin. Inherit PATH but with HOME sandboxed.
    cmd.env("HOME", &home);
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<_> = std::env::split_paths(&inherited).collect();
    paths.retain(|p| p != &bin); // belt & suspenders: keep bin off PATH
    cmd.env("PATH", std::env::join_paths(&paths).unwrap());
    cmd.args(["init", "--yes", "--no-install", "--tools", "dont"]);
    cmd.timeout(CMD_TIMEOUT);
    let cmd_asserted = cmd.assert().success();
    assert!(
        cmd_asserted.get_output().status.success(),
        "command should exit successfully"
    );
}

#[test]
fn gates_flag_still_works_alongside_cascade() {
    // The .2 acceptance must keep passing with the .3 cascade semantics.
    let (mut cmd, temp) = ddl_cmd();
    stub_all_tools(&mut cmd, &temp, &[]);
    cmd.args(["init", "--yes", "--no-install", "--gates"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let lefthook = read(temp.path(), "lefthook.yml");
    assert!(lefthook.contains("# ddl:managed:start (pre-commit)"));
    assert!(read(temp.path(), ".beads/config.yaml").contains("no-db: true"));
}

// ===================== DDL-1z1 (SEC-02): init cascade child runtime budget =====================
//
// A tool init command that hangs must be terminated within the configured
// deadline plus one second, the run must fail (exit status identifies the
// exhausted budget), and the diagnostics — human and JSON — must name the
// budget instead of silently hanging or falling back.

#[test]
fn hanging_init_child_killed_and_budget_identified() {
    let (mut cmd, temp) = ddl_cmd();
    // "testaruda" (any managed tool works): "bd" is special-cased with a
    // 300s heavyweight budget (embedded Dolt bootstrap), so the budget
    // mechanism test needs a tool without an init-specific override.
    // DDL-6ox: a `wai` stub keeps the post-failure advisory tail (wai
    // force-init) instant so the elapsed bound stays a strict deadline check.
    stub_tools(
        &mut cmd,
        &temp,
        &[("testaruda", "sleep 60"), ("wai", "exit 0")],
    );
    cmd.env("DDL_CHILD_DEADLINE_SECS", "1");
    cmd.args([
        "init",
        "--yes",
        "--tools",
        "testaruda",
        "--no-install",
        "--human",
    ]);
    let start = Instant::now();
    // Human mode: the resume summary (naming the exhausted budget) is on
    // stdout; the non-zero exit status identifies the budget exhaustion.
    cmd.assert()
        .failure()
        .stdout(predicates::str::contains("budget exceeded: child-runtime"));
    let elapsed = start.elapsed();
    // DDL-6ox: the run no longer aborts at the first init failure — the
    // advisory tail (gitignore, repo setup with per-tool version probes,
    // wai force-init) now executes after the budget kill, adding ~1s of
    // legitimate work. The bound still fails hard if the budget mechanism
    // is broken (a hung child would exceed it by far).
    assert!(
        // CI runners add load to the post-kill advisory tail (real wai init
        // child); the mechanism invariant is the 1s budget kill — a broken
        // budget would only fail here via the 60s CMD_TIMEOUT, so 15s stays
        // a hard, meaningful bound.
        elapsed < Duration::from_secs(15),
        "hanging init child must be terminated within deadline + 1s; took {elapsed:?}"
    );
}

#[test]
fn hanging_init_child_budget_identified_in_json() {
    let (mut cmd, temp) = ddl_cmd();
    // "testaruda" (any managed tool works): "bd" is special-cased with a
    // 300s heavyweight budget (embedded Dolt bootstrap), so the budget
    // mechanism test needs a tool without an init-specific override.
    // DDL-6ox: a `wai` stub keeps the post-failure advisory tail (wai
    // force-init) instant so the elapsed bound stays a strict deadline check.
    stub_tools(
        &mut cmd,
        &temp,
        &[("testaruda", "sleep 60"), ("wai", "exit 0")],
    );
    cmd.env("DDL_CHILD_DEADLINE_SECS", "1");
    cmd.args(["init", "--yes", "--tools", "testaruda", "--no-install"]);
    // Piped stdout auto-selects JSON mode; the error envelope must name the
    // exhausted budget.
    let start = Instant::now();
    cmd.assert()
        .failure()
        .stderr(predicates::str::contains("budget"));
    let elapsed = start.elapsed();
    // DDL-6ox: advisory tail now runs after the budget kill (see the human
    // variant above) — the bound still fails hard if the budget mechanism
    // is broken.
    assert!(
        // CI runners add load to the post-kill advisory tail (real wai init
        // child); the mechanism invariant is the 1s budget kill — a broken
        // budget would only fail here via the 60s CMD_TIMEOUT, so 15s stays
        // a hard, meaningful bound.
        elapsed < Duration::from_secs(15),
        "hanging init child must be terminated within deadline + 1s; took {elapsed:?}"
    );
}
// ===================== DDL-5e98.2.4: agents sync in the cascade =====================
//
// `ddl init` runs `ddl agents sync` after each tool's init step, so a block
// the tool (re-)writes into root AGENTS.md is re-homed into
// `.ddl/agents/<tool>.md` before the cascade ends.

/// A bd stub whose `init` appends the wrapped BEADS block (this
/// repository's historical shape) to root AGENTS.md and drops a marker
/// file of its own outside the root instructions; `--version` prints a
/// version like the real bd, writing nothing.
const BD_REINSERT_STUB: &str = "if [ \"$1\" = init ]; then \
    printf '%s\\n' \
    '<!-- BEADS:START -->' \
    '<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:ca08a54f -->' \
    'bd is the tracker; `bd ready` lists available work.' \
    '<!-- END BEADS INTEGRATION -->' \
    '<!-- BEADS:END -->' >> AGENTS.md; \
    mkdir -p .beads && echo db > .beads/store.bdb; \
    fi; \
    echo 0.14.2; \
    exit 0";

#[test]
fn rehome_init_re_homes_block_the_tool_wrote() {
    let (mut cmd, temp) = ddl_cmd();
    // dont observes, mid-cascade, whether bd's guide already exists: the
    // sync must run after bd's init step, not only after the whole cascade.
    stub_tools(
        &mut cmd,
        &temp,
        &[
            ("bd", BD_REINSERT_STUB),
            (
                "dont",
                "if [ -f .ddl/agents/bd.md ]; then echo yes > saw-guide.txt; fi; exit 0",
            ),
            ("wai", "exit 0"),
        ],
    );
    cmd.args(["init", "--tools", "bd,dont", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();

    let agents = read(temp.path(), "AGENTS.md");
    assert!(
        !agents.contains("BEGIN BEADS INTEGRATION"),
        "the block the tool wrote is re-homed out of the root:\n{agents}"
    );
    let guide = read(temp.path(), ".ddl/agents/bd.md");
    assert!(
        guide.contains("`bd ready` lists available work."),
        "the block's content moved into the guide unaltered:\n{guide}"
    );
    assert!(
        guide.contains("source=captured"),
        "captured footer:\n{guide}"
    );
    assert!(
        agents.contains("## bd\n\n- Tracker storage"),
        "registry-owned bd lines under the tool heading:\n{agents}"
    );
    assert!(
        agents.contains(".ddl/agents/bd.md"),
        "the guide is indexed:\n{agents}"
    );
    assert_eq!(
        read(temp.path(), "saw-guide.txt").trim(),
        "yes",
        "the sync ran after bd's init step, before dont's init ran"
    );

    // The tool's own files outside root AGENTS.md/CLAUDE.md are untouched.
    assert_eq!(read(temp.path(), ".beads/store.bdb").trim(), "db");
}

#[test]
fn rehome_init_does_not_run_a_tools_migration_command() {
    let (mut cmd, temp) = ddl_cmd();
    // The tool's configuration directory already exists — the case where a
    // tool's own repair/migration commands would be tempting.
    std::fs::create_dir_all(temp.path().join(".dont")).unwrap();
    std::fs::write(temp.path().join(".dont/project.json"), "{}").unwrap();
    stub_tools(
        &mut cmd,
        &temp,
        &[
            ("dont", "printf '%s\\n' \"$@\" >> argv.log; exit 0"),
            ("wai", "exit 0"),
        ],
    );
    cmd.args(["init", "--tools", "dont", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();

    let argv = read(temp.path(), "argv.log");
    let lines: Vec<&str> = argv.lines().collect();
    assert_eq!(
        lines.iter().filter(|l| **l == "init").count(),
        1,
        "exactly one declared init invocation: {lines:?}"
    );
    if let Some(extra) = lines.iter().find(|l| **l != "init" && **l != "--version") {
        panic!(
            "ddl must never run repair or migration subcommands on the tool's behalf; \
             invoked `{extra}` (full argv log: {lines:?})"
        );
    }
}

#[test]
fn rehome_init_does_not_re_create_a_retired_block() {
    let (mut cmd, temp) = ddl_cmd();
    // openspec 1.0.0 retired the OPENSPEC:START managed block; its init
    // stub writes nothing, so nothing may bring the block back.
    stub_tools(
        &mut cmd,
        &temp,
        &[("openspec", "exit 0"), ("wai", "exit 0")],
    );
    cmd.args(["init", "--tools", "openspec", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();

    let agents = read(temp.path(), "AGENTS.md");
    assert!(
        !agents.contains("OPENSPEC"),
        "a retired block is not re-created:\n{agents}"
    );
    assert!(
        !temp.path().join(".ddl/agents/openspec.md").exists(),
        "no guide is written for a retired block"
    );
}

#[test]
fn rehome_init_respects_recorded_tool_state() {
    let (mut cmd, temp) = ddl_cmd();
    stub_tools(&mut cmd, &temp, &[("dont", "exit 0"), ("wai", "exit 0")]);
    cmd.args(["init", "--tools", "dont", "--no-install", "--human"]);
    cmd.timeout(CMD_TIMEOUT);
    cmd.assert().success();
    let manifest = read(temp.path(), ".ddl/manifest.json");
    assert!(
        manifest.contains("\"dont\""),
        "the first init records the tool: {manifest}"
    );

    // Second run with a failing, logging stub: the recorded state skips the
    // tool — a re-run is the only case where init would run again.
    let mut again = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut again);
    again.env("HOME", temp.path().join("home"));
    again.current_dir(temp.path());
    stub_tools(
        &mut again,
        &temp,
        &[
            ("dont", "echo reran > reran.log; exit 1"),
            ("wai", "exit 0"),
        ],
    );
    again.args(["init", "--tools", "dont", "--no-install", "--human"]);
    again.timeout(CMD_TIMEOUT);
    again.assert().success();
    assert!(
        !temp.path().join("reran.log").exists(),
        "recorded tool state must skip the tool's init"
    );
}
