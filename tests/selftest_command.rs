//! Integration tests for `ddl gates selftest` (DDL-c0a9.4/DDL-c0a9.5).
//!
//! Acceptance: every registered fixture is failed by its gate (or is
//! UNPROVEN when the backing tool is absent — the verdict string is
//! asserted, never tool presence), a deliberately neutered fixture (one
//! the gate passes) reports an Error finding, and the verdicts land in
//! `.ddl/gates/selftest.json` with an RFC3339 `ran_at`. The DDL-c0a9.5
//! runner canaries share the report: each canary's runner must fail its
//! known-failing project (or be UNPROVEN), and a runner wrapped to
//! swallow failures is reported as an Error finding.

mod common;

use assert_cmd::Command;
use dulce_de_leche::gates::{
    CargoCanary, FixtureOutcome, SelftestFixture, SelftestReport, Verdict, builtin_canary,
    builtin_fixture, gate_outcome, run_selftest, selftest_json_path,
};
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — the selftest runs real gate commands (podras
/// render, pretender scan, ah check, spk lint) plus the cargo/pytest
/// canary runs.
const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// The managed gates registered by DDL-c0a9.4 that are asserted by name.
const BUILTIN_GATES: &[&str] = &["spk-lint"];

/// The runner canaries registered by DDL-c0a9.5.
const CANARY_GATES: &[&str] = &["canary-cargo", "canary-pytest"];

fn ddl_cmd() -> (Command, tempfile::TempDir) {
    let temp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp.path());
    cmd.timeout(CMD_TIMEOUT);
    (cmd, temp)
}

fn temp_repo() -> tempfile::TempDir {
    tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"))
}

fn must_parse<T: serde::de::DeserializeOwned>(bytes: &[u8], what: &str) -> T {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("{what} must parse: {e}"))
}

/// Run one built-in fixture or canary alone through the harness in a
/// scratch repo — either registry resolves the name.
fn run_sole(name: &str) -> (SelftestReport, tempfile::TempDir) {
    let repo = temp_repo();
    let fixture = builtin_fixture(name)
        .or_else(|| builtin_canary(name))
        .unwrap_or_else(|| panic!("no builtin fixture or canary named {name}"));
    let report = run_selftest(repo.path(), &[fixture])
        .unwrap_or_else(|e| panic!("run_selftest({name}): {e}"));
    (report, repo)
}

/// A gate that never fails anything.
///
/// The fixture materialises an obvious violation and the "gate" exits 0 —
/// exactly the neutered-gate class the harness must report as an Error
/// finding.
struct NeuteredGate;

impl SelftestFixture for NeuteredGate {
    fn name(&self) -> &'static str {
        "neutered"
    }

    fn backing_tool(&self) -> &'static str {
        "sh"
    }

    fn tool_present(&self) -> bool {
        dulce_de_leche::diagnostics::which("sh").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        std::fs::write(tmp.join("violation.txt"), "a violation no gate catches\n").ok();
        let res = std::process::Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .current_dir(tmp)
            .output();
        gate_outcome(self.name(), "`sh -c exit 0`", res, false)
    }
}

/// The cargo canary's swallowed-failure variant (DDL-c0a9.5 acceptance):
/// the same known-failing minimal project, but the runner runs under a
/// wrapper that turns the failure exit code into 0 — the finanzas-r9n
/// failure mode (green suite, failing assertions). The canary must report
/// an Error finding, never a proof. Name, backing tool, and tool probe
/// delegate to the real canary: the same runner sits underneath the
/// wrapper.
struct SwallowedCargoCanary;

/// Mirrors the production canary fixture (`CargoCanary`) — the wrapper
/// variant needs any always-failing cargo project, so the copies stay
/// independent on purpose (the NeuteredGate trick).
const SWALLOWED_CARGO_TOML: &str = r#"[package]
name = "ddl-canary"
version = "0.0.0"
edition = "2021"
"#;

const SWALLOWED_CARGO_LIB: &str = r#"#[cfg(test)]
mod canary {
    #[test]
    fn ddl_canary_must_fail() {
        assert_eq!(0, 1, "ddl selftest canary: a working runner must fail this test");
    }
}
"#;

impl SelftestFixture for SwallowedCargoCanary {
    fn name(&self) -> &'static str {
        CargoCanary.name()
    }

    fn backing_tool(&self) -> &'static str {
        CargoCanary.backing_tool()
    }

    fn tool_present(&self) -> bool {
        CargoCanary.tool_present()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        std::fs::create_dir_all(tmp.join("src")).expect("stage swallowed-cargo fixture");
        std::fs::write(tmp.join("Cargo.toml"), SWALLOWED_CARGO_TOML)
            .expect("stage swallowed-cargo fixture");
        std::fs::write(tmp.join("src/lib.rs"), SWALLOWED_CARGO_LIB)
            .expect("stage swallowed-cargo fixture");
        // The wrapper runs the real `cargo test` (output kept, so the
        // report detail shows a genuine runner line) and then swallows
        // its exit code — by construction a pass, which must classify as
        // an Error finding.
        let out = std::process::Command::new("sh")
            .args(["-c", "cargo test; exit 0"])
            .current_dir(tmp)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", tmp.join("target"))
            .output();
        let caught = out.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(
            self.name(),
            "the failure-swallowing `cargo test` wrapper",
            out,
            caught,
        )
    }
}

#[test]
fn help_advertises_selftest() {
    let (mut cmd, _temp) = ddl_cmd();
    let help = String::from_utf8(
        cmd.args(["gates", "--help"])
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    )
    .unwrap_or_default();
    assert!(
        help.contains("selftest"),
        "`ddl gates --help` must advertise selftest"
    );
}

/// Every registered fixture must be failed by its own gate.
///
/// UNPROVEN is the only acceptable alternative (backing tool absent) —
/// the verdict string is asserted, never tool presence, and a gate that
/// let its known-bad repo pass would fail this test.
#[test]
fn builtin_fixtures_are_failed_by_their_gates() {
    for name in BUILTIN_GATES {
        let (report, _repo) = run_sole(name);
        assert_eq!(report.results.len(), 1, "{name}: exactly one verdict");
        let r = &report.results[0];
        assert_eq!(r.gate, *name, "verdict must carry the gate name");
        assert!(
            matches!(r.verdict, Verdict::FailAsExpected | Verdict::Unproven),
            "{name} must fail its known-bad fixture or be unproven, got {} ({})",
            r.verdict,
            r.detail
        );
        assert!(
            !report.has_errors(),
            "{name}: unproven never fails, caught never errors"
        );
    }
}

/// The CLI run reports every built-in gate and runner canary, exits
/// non-zero exactly when a verdict is an Error (UNPROVEN never fails the
/// run), and writes the cache file with a parseable RFC3339 ran_at whose
/// results mirror the envelope.
#[test]
fn selftest_reports_every_builtin_gate_and_writes_the_cache() {
    let (mut cmd, temp) = ddl_cmd();
    let output = cmd
        .args(["gates", "selftest", "--json"])
        .assert()
        .get_output()
        .clone();
    let envelope: serde_json::Value =
        must_parse(&output.stdout, "selftest --json envelope on stdout");

    let results = envelope["data"]["results"]
        .as_array()
        .unwrap_or_else(|| panic!("envelope carries a results array"));
    let names: Vec<&str> = results.iter().filter_map(|r| r["gate"].as_str()).collect();
    for gate in BUILTIN_GATES.iter().chain(CANARY_GATES.iter()) {
        assert!(
            names.contains(gate),
            "selftest must report `{gate}`, got {names:?}"
        );
    }
    for r in results {
        let verdict = r["verdict"]
            .as_str()
            .unwrap_or_else(|| panic!("verdict string"));
        assert!(
            verdict == "fail-as-expected" || verdict == "unproven",
            "gate `{}` must fail its fixture or be unproven, got {verdict} ({})",
            r["gate"].as_str().unwrap_or("?"),
            r["detail"].as_str().unwrap_or("")
        );
    }
    let errors = results.iter().filter(|r| r["verdict"] == "error").count();
    assert_eq!(
        output.status.code(),
        if errors > 0 { Some(1) } else { Some(0) },
        "exit code must track Error findings only ({errors} errors, unproven never fails)"
    );

    let cache_bytes = std::fs::read(selftest_json_path(temp.path()))
        .unwrap_or_else(|e| panic!("selftest.json written: {e}"));
    let cache: serde_json::Value = must_parse(&cache_bytes, "selftest.json");
    let ran_at = cache["ran_at"]
        .as_str()
        .unwrap_or_else(|| panic!("ran_at string"));
    chrono::DateTime::parse_from_rfc3339(ran_at)
        .unwrap_or_else(|e| panic!("ran_at `{ran_at}` must be RFC3339: {e}"));
    assert_eq!(
        cache["results"], envelope["data"]["results"],
        "cache mirrors the envelope"
    );
}

/// Assert a single-verdict Error finding: the fixture's gate passed it
/// (named in the detail), the run fails.
fn assert_error_finding(report: &SelftestReport, gate: &str) {
    let r = &report.results[0];
    assert_eq!(r.gate, gate);
    assert_eq!(
        r.verdict,
        Verdict::Error,
        "a fixture the gate passes is an Error finding, never a proof"
    );
    assert!(
        r.detail.contains("passed the fixture"),
        "detail names the pass-through: {}",
        r.detail
    );
    assert!(report.has_errors(), "the run must fail on an Error finding");
}

/// The neutered case: a fixture the gate passes must be an Error finding
/// (never fail-as-expected, never a passing run), and the cache is
/// written even for failing runs.
#[test]
fn neutered_fixture_is_reported_as_error() {
    let repo = temp_repo();
    let report = run_selftest(repo.path(), &[Box::new(NeuteredGate)])
        .unwrap_or_else(|e| panic!("run_selftest: {e}"));
    if report.results[0].verdict == Verdict::Unproven {
        assert!(!report.has_errors(), "unproven never fails the run");
        return;
    }
    assert_error_finding(&report, "neutered");
    assert!(
        selftest_json_path(repo.path()).exists(),
        "the cache is written even for failing runs"
    );
}

/// Every registered runner canary must be failed by its runner.
///
/// Same rule as the gate fixtures: fail-as-expected proves the runner
/// catches failures, UNPROVEN is the only acceptable alternative (backing
/// tool absent) — the verdict string is asserted, never tool presence.
#[test]
fn runner_canaries_fail_as_expected_or_are_unproven() {
    for name in CANARY_GATES {
        let (report, _repo) = run_sole(name);
        let r = &report.results[0];
        assert_eq!(r.gate, *name, "verdict must carry the canary name");
        let verdict = r.verdict.as_str();
        assert!(
            verdict == "fail-as-expected" || verdict == "unproven",
            "{name} must fail its known-failing project or be unproven: {verdict} ({})",
            r.detail
        );
        assert!(
            !report.has_errors(),
            "{name}: an Error finding must fail the run"
        );
    }
}

/// The swallowed-failure case (DDL-c0a9.5 acceptance, finanzas-r9n): a
/// runner wrapped to turn the failure exit code into 0 must be reported
/// as an Error finding — never a proof.
#[test]
fn runner_canary_detects_swallowed_failure_cargo() {
    let repo = temp_repo();
    let report = run_selftest(repo.path(), &[Box::new(SwallowedCargoCanary)])
        .unwrap_or_else(|e| panic!("run_selftest: {e}"));
    assert_eq!(report.results.len(), 1, "exactly one canary verdict");
    match report.results[0].verdict {
        Verdict::Unproven => {
            assert!(!report.has_errors(), "unproven never fails the run");
        }
        verdict => {
            assert_eq!(
                verdict,
                Verdict::Error,
                "a runner that swallows the failure exit code is an Error finding"
            );
            assert!(
                report.results[0].detail.contains("passed the fixture"),
                "detail names the swallowed pass-through: {}",
                report.results[0].detail
            );
            assert!(report.has_errors(), "the swallowed-failure run must fail");
        }
    }
}
