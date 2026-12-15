//! Integration: the stamped `validation.on-close: error` makes real `bd`
//! refuse empty and terse close reasons in a no-db repo (DDL-c0a9.21).
//!
//! The other beads validation coverage (src/gates/tests.rs,
//! tests/doctor_repo_checks.rs) is string-level — this is the one test
//! that proves the stamped config actually arms bd 1.3.0's close gate.
//! Deviation from the suite's hermetic-tool pattern (stubs only): these
//! tests intentionally invoke the real `bd` binary, because the invariant
//! under test is bd's own close-time validation. A `bd --version` probe
//! keeps them deterministic on hosts without bd ≥ 1.3.0: the tests report
//! a skip instead of failing.

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

/// Timeout for each spawned command — every step here is instant.
const CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Metadata satisfying the stamped ticket schema (since DDL-c0a9.20 the
/// lane/estimate_minutes fields are check-when-present: absent values
/// are fine — epics exempt via `unless: epic` — but a violating value is
/// refused).
const TICKET_METADATA: &str = r#"{"lane":"review","estimate_minutes":15}"#;

/// A close reason long enough to pass bd's 20-character floor.
const ACCEPTED_REASON: &str =
    "wrapped up the probe ticket with a complete summary of what was done";

/// Test-fn error type: lets every fallible call propagate with `?`
/// instead of panicking at the call site.
type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The `(major, minor)` from `bd --version`, when parseable.
fn bd_version() -> Option<(u64, u64)> {
    let out = Command::new(common::provisioned_binary("bd"))
        .arg("--version")
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let rest = text.strip_prefix("bd version ")?;
    let core = rest.split([' ', '\n', '-']).next()?;
    let mut digits = core.split('.');
    Some((
        digits.next()?.parse().ok()?,
        digits.next().unwrap_or("0").parse().ok()?,
    ))
}

/// Whether the host bd can arm `validation.on-close` (bd 1.3.0+).
fn close_gate_available() -> bool {
    match bd_version() {
        Some((major, minor)) => major > 1 || (major == 1 && minor >= 3),
        None => false,
    }
}

/// Prepend a stub `incitaciones` so init's skill-install step never hits
/// the network (same hermeticity pattern as tests/gates_command.rs).
fn stub_incitaciones_on_path(cmd: &mut Command, temp: &Path) -> TestResult {
    let bin_dir = temp.join("stub-bin");
    std::fs::create_dir_all(&bin_dir)?;
    let stub = bin_dir.join("incitaciones");
    std::fs::write(&stub, "#!/bin/sh\nexit 0\n")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755))?;
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    cmd.env("PATH", std::env::join_paths(paths)?);
    Ok(())
}

fn bd_cmd(temp: &Path) -> Command {
    let mut cmd = Command::new(common::provisioned_binary("bd"));
    common::clean_git_env(&mut cmd);
    // Same scrub family as clean_git_env: the invoking shell's
    // BEADS_DIR/DDL_* must not redirect bd away from the fixture repo.
    common::clean_ddl_env_assert(&mut cmd);
    cmd.current_dir(temp);
    cmd.timeout(CMD_TIMEOUT);
    cmd
}

/// Run bd with `args` in the fixture repo and return its raw output.
fn run_bd(temp: &Path, args: &[&str]) -> std::io::Result<std::process::Output> {
    bd_cmd(temp).args(args).output()
}

/// Seed a beads repo for close-gate probing: `.beads/config.yaml` carries
/// `no-db: true` (on bd 1.x: invocations run without opening the Dolt DB;
/// issues.jsonl is the export surface), then `bd init` creates the store.
fn seed_nodb_repo(temp: &Path) -> TestResult {
    std::fs::create_dir_all(temp.join(".beads"))?;
    std::fs::write(temp.join(".beads/config.yaml"), "no-db: true\n")?;
    let seeded = run_bd(temp, &["init", "-q"])?;
    assert!(
        seeded.status.success(),
        "bd init failed: {}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    // Idempotent-until-green (DDL-6zn.3): bd refuses re-init ("already
    // initialized" — on bd 1.x, no-db only skips opening the DB per
    // invocation; Dolt is still created by the init above). Record every
    // cascade candidate as inited so `ddl init --gates` skips the tool-init
    // phase and goes straight to stamping.
    std::fs::create_dir_all(temp.join(".ddl"))?;
    std::fs::write(
        temp.join(".ddl/manifest.json"),
        r#"{"ddl_version":"0.12.0","migration_state":"none","tools":{},"inited":["bd","dont","ah","pretender","testaruda","vampiro","openspec","specodelic","incitaciones"]}"#,
    )?;
    Ok(())
}

/// Run `ddl init --gates` and assert the stamped config arms the gate.
fn stamp_close_gate(temp: &Path) -> TestResult {
    let mut init = Command::cargo_bin("ddl")?;
    common::clean_git_env(&mut init);
    common::clean_ddl_env_assert(&mut init);
    init.current_dir(temp);
    init.timeout(CMD_TIMEOUT);
    stub_incitaciones_on_path(&mut init, temp)?;
    init.args(["init", "--yes", "--no-install", "--gates"])
        .assert()
        .success();
    let config = std::fs::read_to_string(temp.join(".beads/config.yaml"))?;
    assert!(
        config.contains("on-close: error"),
        "stamped config must arm the close gate: {config}"
    );
    Ok(())
}

/// Create a ticket conforming to the stamped metadata schema (declaring
/// `metadata.lane` + `metadata.estimate_minutes` within their enums and
/// bounds).
fn create_ticket(temp: &Path, title: &str) -> Result<String, Box<dyn std::error::Error>> {
    let out = run_bd(
        temp,
        &["create", title, "--metadata", TICKET_METADATA, "--json"],
    )?;
    assert!(
        out.status.success(),
        "bd create failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let created: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    Ok(created["id"]
        .as_str()
        .ok_or("bd create --json carries no id")?
        .to_string())
}

fn fixture() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    seed_nodb_repo(temp.path())?;
    stamp_close_gate(temp.path())?;
    Ok(temp)
}

#[test]
fn close_without_reason_is_refused() -> TestResult {
    if !close_gate_available() {
        eprintln!("skipping: bd >= 1.3.0 not found on PATH (validation.on-close needs it)");
        return Ok(());
    }
    let temp = fixture()?;
    let id = create_ticket(temp.path(), "on-close gate: empty reason probe")?;
    let out = run_bd(temp.path(), &["close", &id])?;
    assert!(
        !out.status.success(),
        "bd must refuse a close without a reason"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("close reason"),
        "refusal must name the close reason: {stderr}"
    );
    Ok(())
}

#[test]
fn terse_close_reason_is_refused() -> TestResult {
    if !close_gate_available() {
        eprintln!("skipping: bd >= 1.3.0 not found on PATH (validation.on-close needs it)");
        return Ok(());
    }
    let temp = fixture()?;
    let id = create_ticket(temp.path(), "on-close gate: terse reason probe")?;
    let out = run_bd(temp.path(), &["close", &id, "--reason", "too short"])?;
    assert!(!out.status.success(), "bd must refuse a terse close reason");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("terse"),
        "refusal must call out the terse reason"
    );
    Ok(())
}

#[test]
fn long_close_reason_is_accepted() -> TestResult {
    if !close_gate_available() {
        eprintln!("skipping: bd >= 1.3.0 not found on PATH (validation.on-close needs it)");
        return Ok(());
    }
    let temp = fixture()?;
    let id = create_ticket(temp.path(), "on-close gate: accepted reason probe")?;
    let out = run_bd(temp.path(), &["close", &id, "--reason", ACCEPTED_REASON])?;
    assert!(
        out.status.success(),
        "bd must accept a 20+ char close reason: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("Closed"),
        "success path reports the closure: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    Ok(())
}
