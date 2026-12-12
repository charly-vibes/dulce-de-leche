//! Runner canaries (DDL-c0a9.5): prove the repo's test runners catch a
//! failing test.
//!
//! Responsibilities:
//! - stage a minimal known-failing project in the harness's scratch dir,
//!   in the runner's own idiom (a cargo lib test, a pytest file)
//! - run the runner's real test command there and classify the completed
//!   run with the shared verdict rule
//! - pin every build/cache write into the scratch dir so the real
//!   working tree is never touched
//!
//! Why: finanzas-r9n — 17 test files lacked an exit guard and the suite
//! reported green with failing assertions. A runner (or a wrapper around
//! it) that exits 0 on a known-failing suite is exactly the
//! green-signal-that-lies class the EGRP canaries exist to expose.
//!
//! Verdict semantics mirror the gate fixtures ([`super::fixtures`]) with
//! the subject inverted: the runner must exit non-zero on the
//! known-failing project → [`Verdict::FailAsExpected`]; exit 0 means the
//! failure was swallowed → [`Verdict::Error`]; an absent runner (or a
//! harness-side failure) → [`Verdict::Unproven`]. Registered via
//! [`super::builtin_canaries`], names namespaced `canary-<runner>`; the
//! harness, verdict rule, and cache schema are shared and need no
//! changes.

use std::path::Path;

use super::{FixtureOutcome, SelftestFixture, gate_outcome, harness_unproven, spawn_captured};

/// `canary-cargo`: a minimal cargo project whose only test fails —
/// `cargo test` must exit non-zero.
///
/// The build is pinned entirely into the scratch dir: `CARGO_HOME` is
/// redirected (an empty cargo home keeps the package-cache lock and any
/// registry writes out of the user's home and immune to its config),
/// `CARGO_TARGET_DIR` guards an ambient value pointing outside the
/// scratch, and `CARGO_NET_OFFLINE=true` forbids network (the fixture has
/// no dependencies, so none is ever needed). A toolchain-independent
/// `edition = "2021"` keeps the fixture compiling on any rust since 1.56.
pub struct CargoCanary;

/// The scratch-local `Cargo.toml`: no dependencies, nothing to resolve.
const CANARY_CARGO_TOML: &str = r#"[package]
name = "ddl-canary"
version = "0.0.0"
edition = "2021"
"#;

/// The scratch-local `src/lib.rs`: one deliberately failing test.
const CANARY_CARGO_LIB: &str = r#"#[cfg(test)]
mod canary {
    #[test]
    fn ddl_canary_must_fail() {
        assert_eq!(0, 1, "ddl selftest canary: a working runner must fail this test");
    }
}
"#;

impl SelftestFixture for CargoCanary {
    fn name(&self) -> &'static str {
        "canary-cargo"
    }

    fn backing_tool(&self) -> &'static str {
        "cargo"
    }

    fn tool_present(&self) -> bool {
        cargo_toolchain_present()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_failing_cargo_project(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "cargo", &["test"], &cargo_canary_env(tmp));
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`cargo test`", res, caught)
    }
}

/// True when `cargo test` can actually run: cargo AND rustc. A cargo
/// without a working rustc fails the build, not the test — that non-zero
/// exit must never be mistaken for a caught fixture, so both binaries
/// are probed.
fn cargo_toolchain_present() -> bool {
    let cargo = crate::diagnostics::which("cargo").is_some();
    let rustc = crate::diagnostics::which("rustc").is_some();
    cargo && rustc
}

/// Cargo env pinning every write into the scratch dir (see [`CargoCanary`]).
fn cargo_canary_env(tmp: &Path) -> [(&'static str, String); 3] {
    [
        ("CARGO_NET_OFFLINE", "true".to_string()),
        (
            "CARGO_HOME",
            tmp.join(".cargo-home").to_string_lossy().into_owned(),
        ),
        (
            "CARGO_TARGET_DIR",
            tmp.join("target").to_string_lossy().into_owned(),
        ),
    ]
}

/// Stage the always-failing cargo project into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_failing_cargo_project(tmp: &Path) -> Option<String> {
    let src = tmp.join("src");
    if let Err(e) = std::fs::create_dir_all(&src) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(tmp.join("Cargo.toml"), CANARY_CARGO_TOML) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(src.join("lib.rs"), CANARY_CARGO_LIB) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// `canary-pytest`: a scratch dir whose only pytest file fails —
/// `python3 -m pytest` must exit non-zero.
///
/// pytest's caches (`.pytest_cache`, `__pycache__`) land under its
/// rootdir — the scratch dir — so the run stays contained.
pub struct PytestCanary;

/// The scratch-local failing test file.
const CANARY_PYTEST_FILE: &str = r#"def test_ddl_canary_must_fail():
    assert 0 == 1, "ddl selftest canary: a working runner must fail this test"
"#;

impl SelftestFixture for PytestCanary {
    fn name(&self) -> &'static str {
        "canary-pytest"
    }

    fn backing_tool(&self) -> &'static str {
        "pytest"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("python3").is_some() && python3_imports_pytest()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_failing_pytest_file(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "python3", &["-m", "pytest", "test_ddl_canary.py"], &[]);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`python3 -m pytest`", res, caught)
    }
}

/// True when `python3 -m pytest` can actually run — interpreter AND
/// module. A missing pytest module also exits non-zero ("No module named
/// pytest"), indistinguishable from a caught fixture by exit code alone,
/// so the module is probed here instead of trusted.
fn python3_imports_pytest() -> bool {
    std::process::Command::new("python3")
        .args(["-c", "import pytest"])
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Stage the always-failing pytest file into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_failing_pytest_file(tmp: &Path) -> Option<String> {
    if let Err(e) = std::fs::write(tmp.join("test_ddl_canary.py"), CANARY_PYTEST_FILE) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// The built-in canary list (DDL-c0a9.5 + DDL-c0a9.15): one runner canary
/// per supported test runner.
///
/// Runner canaries invert the fixture: a minimal known-failing project
/// faces the runner, and the runner proves itself by exiting non-zero
/// (`canary-cargo`, `canary-pytest` from DDL-c0a9.5; `canary-vitest`,
/// `canary-bun`, `canary-julia`, `canary-just` from DDL-c0a9.15). Same
/// harness and verdict rule as the gate fixtures; the `ddl gates
/// selftest` command runs both families into one report.
pub fn builtin_canaries() -> Vec<Box<dyn SelftestFixture>> {
    let mut canaries: Vec<Box<dyn SelftestFixture>> =
        vec![Box::new(CargoCanary), Box::new(PytestCanary)];
    canaries.extend(super::runner_canaries());
    canaries
}

/// One built-in canary by name (`canary-cargo`, `canary-pytest`); `None`
/// for unknown names.
pub fn builtin_canary(name: &str) -> Option<Box<dyn SelftestFixture>> {
    builtin_canaries().into_iter().find(|f| f.name() == name)
}
