//! Integration tests for `ddl gates selftest` (DDL-c0a9.4).
//!
//! Acceptance: every registered fixture is failed by its gate (or is
//! UNPROVEN when the backing tool is absent — the verdict string is
//! asserted, never tool presence), a deliberately neutered fixture (one
//! the gate passes) reports an Error finding, and the verdicts land in
//! `.ddl/gates/selftest.json` with an RFC3339 `ran_at`.

mod common;

use assert_cmd::Command;
use dulce_de_leche::gates::{
    FixtureOutcome, SelftestFixture, SelftestReport, Verdict, builtin_fixture, gate_outcome,
    run_selftest, selftest_json_path,
};
use std::path::Path;
use std::time::Duration;

/// Timeout for each test — the selftest runs four real gate commands
/// (podras render, pretender scan, ah check, spk lint).
const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// The four managed gates registered by DDL-c0a9.4.
const BUILTIN_GATES: &[&str] = &["ah-check", "pretender", "spk-lint", "brief-drift"];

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

/// Run one built-in fixture alone through the harness in a scratch repo.
fn run_sole_fixture(name: &str) -> (SelftestReport, tempfile::TempDir) {
    let repo = temp_repo();
    let fixture =
        builtin_fixture(name).unwrap_or_else(|| panic!("no builtin fixture named {name}"));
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
        let (report, _repo) = run_sole_fixture(name);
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

/// The CLI run reports every built-in gate, exits non-zero exactly when a
/// verdict is an Error (UNPROVEN never fails the run), and writes the
/// cache file with a parseable RFC3339 ran_at whose results mirror the
/// envelope.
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
    for gate in BUILTIN_GATES {
        assert!(
            names.contains(gate),
            "selftest must report gate `{gate}`, got {names:?}"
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

/// The neutered case: a fixture the gate passes must be an Error finding
/// (never fail-as-expected, never a passing run), and the cache is
/// written even for failing runs.
#[test]
fn neutered_fixture_is_reported_as_error() {
    let repo = temp_repo();
    let report = run_selftest(repo.path(), &[Box::new(NeuteredGate)])
        .unwrap_or_else(|e| panic!("run_selftest: {e}"));
    let r = &report.results[0];
    assert_eq!(r.gate, "neutered");
    if r.verdict == Verdict::Unproven {
        assert!(!report.has_errors(), "unproven never fails the run");
        return;
    }
    assert_eq!(
        r.verdict,
        Verdict::Error,
        "a gate that passes a known-bad fixture is an Error finding"
    );
    assert!(
        r.detail.contains("passed the fixture"),
        "detail names the pass-through: {}",
        r.detail
    );
    assert!(report.has_errors(), "the neutered run must fail");
    assert!(
        selftest_json_path(repo.path()).exists(),
        "the cache is written even for failing runs"
    );
}
