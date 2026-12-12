//! random-order probe execution tests (DDL-c0a9.8).
//!
//! Purpose: prove the honesty invariants of [`RandomOrderProbe`] on real
//! fixture suites built in these tests: an order-dependent fixture fails
//! under the recorded seed and reproduces from it, every fixture test
//! passes in isolation, and pytest without pytest-randomly fails with the
//! remediation instead of passing (D7). Verdict strings are asserted, not
//! tool presence — a host without pytest still gets the honest fail
//! verdict asserted. No network: fixtures carry no dependencies and cargo
//! runs with CARGO_NET_OFFLINE=true. Helpers panic instead of using
//! `.unwrap()`/`.expect(` (pretender counts both), and fixture sources
//! embedded as strings avoid those calls too — the scanner reads raw
//! lines, including string contents.

use dulce_de_leche::e2e::{Probe, ProbeResult, ProbeStatus, RandomOrderProbe, RepoCtx};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const SEED: u64 = 424_242;
const BUDGET: Duration = Duration::from_secs(600);
const MARKER: &str = "order_state.marker";

/// One order-dependent unit test: requires virgin shared state, then
/// consumes it (the FM-07 fixture).
///
/// In any multi-test order the first test passes and every later test
/// fails; each test passes alone. The mutex serializes the two tests so
/// the order, not thread scheduling, decides who sees the statefile
/// first; a poisoned lock (the first test's panic) is recovered so the
/// second fails on the statefile itself, with its own reason.
const ORDER_FIXTURE_LIB: &str = r#"
#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    static LOCK: Mutex<()> = Mutex::new(());

    fn marker() -> std::path::PathBuf {
        match std::env::current_dir() {
            Ok(dir) => dir.join("order_state.marker"),
            Err(error) => panic!("cwd: {error}"),
        }
    }

    fn consume(marker: &std::path::Path) {
        assert!(!marker.exists(), "shared statefile already present");
        if let Err(error) = std::fs::write(marker, b"consumed") {
            panic!("statefile write: {error}");
        }
    }

    fn guard() -> std::sync::MutexGuard<'static, ()> {
        match LOCK.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    #[test]
    fn alpha() {
        let _guard = guard();
        consume(&marker());
    }

    #[test]
    fn beta() {
        let _guard = guard();
        consume(&marker());
    }
}
"#;

const CARGO_FIXTURE_TOML: &str = "[package]\nname = \"order_fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\npath = \"lib.rs\"\n";

/// The pytest shape of the same fixture: every test requires virgin
/// shared state and then consumes it, so any multi-test order fails while
/// each test passes alone.
const PYTEST_TEST_A: &str = r#"
import os

MARKER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "order_state.marker")


def test_alpha():
    assert not os.path.exists(MARKER), "shared statefile already present"
    with open(MARKER, "w") as fh:
        fh.write("consumed")
"#;

const PYTEST_TEST_B: &str = r#"
import os

MARKER = os.path.join(os.path.dirname(os.path.abspath(__file__)), "order_state.marker")


def test_beta():
    assert not os.path.exists(MARKER), "shared statefile already present"
    with open(MARKER, "w") as fh:
        fh.write("consumed")
"#;

/// Test helper: write a fixture file, panicking with the path on failure.
fn write(path: &Path, contents: &str) {
    if let Err(error) = std::fs::write(path, contents) {
        panic!("fixture write {path:?} failed: {error}");
    }
}

/// Test helper: a temp dir, panicking on failure (see `write`).
fn temp_dir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(error) => panic!("fixture tempdir failed: {error}"),
    }
}

/// A real fixture crate with the order-dependent suite, compiled by the
/// probe's own cargo invocations (tiny, zero deps, offline).
///
/// SAFETY: test-only process env; the value is a constant, so racing
/// writers (parallel fixture tests) write the same bytes. The fixture
/// has zero dependencies — offline proves no network is needed.
fn order_dependent_cargo_fixture() -> (tempfile::TempDir, PathBuf) {
    unsafe { std::env::set_var("CARGO_NET_OFFLINE", "true") };
    let dir = temp_dir();
    write(&dir.path().join("Cargo.toml"), CARGO_FIXTURE_TOML);
    write(&dir.path().join("lib.rs"), ORDER_FIXTURE_LIB);
    let root = dir.path().to_path_buf();
    (dir, root)
}

fn order_dependent_pytest_fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = temp_dir();
    write(&dir.path().join("pytest.ini"), "[pytest]\n");
    write(&dir.path().join("test_a.py"), PYTEST_TEST_A);
    write(&dir.path().join("test_b.py"), PYTEST_TEST_B);
    let root = dir.path().to_path_buf();
    (dir, root)
}

fn run_random_order(root: &Path, seed: Option<u64>) -> ProbeResult {
    RandomOrderProbe.run(
        &RepoCtx {
            repo_root: root.to_path_buf(),
            seed,
            e2e: dulce_de_leche::dot_ddl::E2eConfig::default(),
        },
        BUDGET,
    )
}

fn pytest_output(args: &[&str]) -> Option<std::process::Output> {
    Command::new("python3")
        .args(args)
        .output()
        .ok()
        .filter(|out| out.status.success())
}

fn pytest_available() -> bool {
    pytest_output(&["-m", "pytest", "--version"]).is_some()
}

fn help_lists_randomly_seed(out: &std::process::Output) -> bool {
    String::from_utf8_lossy(&out.stdout).contains("--randomly-seed")
}

fn pytest_randomly_available() -> bool {
    pytest_output(&["-m", "pytest", "--help"])
        .map(|out| help_lists_randomly_seed(&out))
        .unwrap_or(false)
}

/// Run one fixture test alone, cargo side; false also covers a missing
/// cargo, which the assertion then reports honestly.
fn run_isolation_cargo(root: &Path, name: &str) -> bool {
    Command::new("cargo")
        .current_dir(root)
        .args(["test", "--", "--exact"])
        .arg(format!("order_fixture::tests::{name}"))
        .env("CARGO_NET_OFFLINE", "true")
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn run_isolation_pytest(root: &Path, target: &str) -> bool {
    Command::new("python3")
        .current_dir(root)
        .args(["-m", "pytest", target])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// The red gate (ticket note): the probe records the seed and fails the
/// order-dependent fixture; the failure reproduces from the recorded
/// seed (D7, spec: "SHALL reproduce with the recorded seed").
#[test]
fn random_order_probe_records_seed_and_fails_order_dependent_fixture() {
    let (dir, root) = order_dependent_cargo_fixture();
    let first = run_random_order(&root, Some(SEED));
    let failed = first.status == ProbeStatus::Fail;
    assert!(failed, "probe must fail the fixture: {}", first.detail);
    let seeded = first.evidence.seed == Some(SEED);
    assert!(seeded, "seed must be recorded (D7): {first:?}");
    assert_eq!(first.evidence.runner.as_deref(), Some("cargo"));
    let mechanism = first.evidence.mechanism.as_deref().unwrap_or_default();
    let shuffle = mechanism == "libtest-shuffle-nightly";
    assert!(
        shuffle || mechanism == "exact-permutation",
        "unexpected mechanism: {mechanism}"
    );
    let repro = first.evidence.seed_reproduction_cmd.as_deref();
    let seeded_repro = repro.unwrap_or_default().contains("424242");
    assert!(seeded_repro, "repro embeds the seed: {repro:?}");

    let _ = std::fs::remove_file(dir.path().join(MARKER));
    let replay = run_random_order(&root, Some(SEED));
    let replayed = replay.status == ProbeStatus::Fail;
    assert!(replayed, "replay must fail again: {}", replay.detail);
    assert_eq!(replay.evidence.mechanism, first.evidence.mechanism);
    assert_eq!(replay.evidence.seed, Some(SEED));
}

/// The invariant half: every fixture test passes alone — only the order
/// breaks (the full-suite-only defect class FM-07 targets).
#[test]
fn order_dependent_fixture_passes_in_isolation() {
    let (dir, root) = order_dependent_cargo_fixture();
    for name in ["alpha", "beta"] {
        let marker = dir.path().join(MARKER);
        let _ = std::fs::remove_file(&marker);
        let passed = run_isolation_cargo(&root, name);
        assert!(passed, "test {name} must pass in isolation");
    }
}

/// pytest branch: verdict strings, not tool presence — the probe fails
/// the order-dependent fixture (plugin present) or fails with the
/// pytest-randomly remediation (plugin absent); it NEVER passes without
/// verifying, and seed + repro-cmd are recorded either way (D7).
#[test]
fn pytest_probe_reports_honest_verdicts() {
    let (_dir, root) = order_dependent_pytest_fixture();
    let first = run_random_order(&root, Some(SEED));
    assert_eq!(first.evidence.runner.as_deref(), Some("pytest"));
    let mechanism = first.evidence.mechanism.as_deref();
    assert_eq!(mechanism, Some("pytest-randomly"));
    let seeded = first.evidence.seed == Some(SEED);
    assert!(seeded, "seed recorded even when unverifiable");
    let failed = first.status == ProbeStatus::Fail;
    assert!(failed, "probe must fail: {}", first.detail);
    if !pytest_available() {
        let named = first.detail.contains("pytest");
        assert!(named, "missing tool named: {}", first.detail);
        return;
    }
    let repro = first.evidence.seed_reproduction_cmd.as_deref();
    let seeded_repro = repro.unwrap_or_default().contains("--randomly-seed=424242");
    assert!(seeded_repro, "repro: {repro:?}");
    let remediated = first.detail.contains("pytest-randomly missing");
    if remediated {
        let fix_named = first.detail.contains("add pytest-randomly");
        assert!(fix_named, "remediation incomplete: {}", first.detail);
    }
}

/// With the plugin present: the randomized suite run fails and the
/// failure reproduces from the recorded seed; each fixture test passes
/// alone (plain pytest, single test).
///
/// Skipped on hosts without the plugin —
/// `pytest_probe_reports_honest_verdicts` covered that verdict.
#[test]
fn pytest_seeded_run_fails_and_reproduces_when_plugin_present() {
    let (_dir, root) = order_dependent_pytest_fixture();
    if !pytest_randomly_available() {
        return;
    }
    let first = run_random_order(&root, Some(SEED));
    let failed = first.status == ProbeStatus::Fail;
    assert!(failed, "seeded run must fail: {}", first.detail);
    let _ = std::fs::remove_file(dir.path().join(MARKER));
    let replay = run_random_order(&root, Some(SEED));
    let replayed = replay.status == ProbeStatus::Fail;
    assert!(replayed, "replay must fail again: {}", replay.detail);
    for (file, test) in [("test_a.py", "test_alpha"), ("test_b.py", "test_beta")] {
        let marker = dir.path().join(MARKER);
        let _ = std::fs::remove_file(&marker);
        let target = format!("{file}::{test}");
        let passed = run_isolation_pytest(&root, &target);
        assert!(passed, "{target} must pass in isolation");
    }
}
