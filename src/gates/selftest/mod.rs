//! `ddl gates selftest` (DDL-c0a9.4): prove the managed gates still catch
//! their known-bad fixtures.
//!
//! For every registered fixture the harness materialises a minimal
//! known-bad repo state in a unique scratch dir under [`std::env::temp_dir`]
//! (process id + sequence — never inside the real working tree), runs the
//! gate's real command against it exactly as the managed lefthook block
//! does, and records the verdicts in `.ddl/gates/selftest.json` (RFC3339
//! `ran_at` + per-gate `results`; DDL-c0a9.14's doctor check reads the
//! file's age later).
//!
//! Verdict semantics:
//! - a gate that FAILS its known-bad fixture proves itself →
//!   [`Verdict::FailAsExpected`]
//! - a gate that PASSES (or silently skips) a known-bad fixture is a
//!   finding → [`Verdict::Error`]; the command exits non-zero
//! - a gate whose backing tool is absent (or a harness-side failure) is
//!   [`Verdict::Unproven`] — never a pass, never a failure of the run; the
//!   missing tool is named in the output and the report
//!
//! Extension point (wave-2 DDL-c0a9.5 runner canaries, wave-4 DDL-c0a9.14
//! doctor check): implement [`SelftestFixture`] and append an entry to
//! [`builtin_fixtures`] — the harness (scratch dir, verdict rule, cache) is
//! shared and needs no changes. Classify a completed gate run with
//! [`gate_outcome`]; report harness-side failures (git plumbing, scratch
//! dir) with [`harness_unproven`].

mod fixtures;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::Utc;
use serde::Serialize;

use crate::error::{DdlError, Result};

pub use fixtures::*;

/// Verdict for one selftested gate.
///
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// The gate failed its known-bad fixture — the gate works.
    FailAsExpected,
    /// The gate passed (or silently skipped) a known-bad fixture — a
    /// broken or disarmed gate; the selftest run fails.
    Error,
    /// The gate's backing tool is absent — nothing was proven; never a
    /// pass, never a failure of the run.
    Unproven,
}

impl Verdict {
    /// The exact string written to `.ddl/gates/selftest.json`.
    pub fn as_str(&self) -> &'static str {
        match self {
            Verdict::FailAsExpected => "fail-as-expected",
            Verdict::Error => "error",
            Verdict::Unproven => "unproven",
        }
    }
}

impl std::fmt::Display for Verdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One gate's selftest outcome.
///
/// Also one entry of the `.ddl/gates/selftest.json` `results` array.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct FixtureOutcome {
    /// Gate name (`ah-check`, `pretender`, `spk-lint`, `brief-drift`).
    pub gate: String,
    pub verdict: Verdict,
    /// One-line human explanation: what was caught, what passed, or which
    /// tool was missing.
    pub detail: String,
}

/// A selftest fixture: materialises a known-bad repo state for one managed
/// gate in a scratch dir and runs the gate's real command against it.
///
/// Extension point — see the module docs. Implementors must keep `run`
/// inside `tmp` (the scratch dir is removed after the run) and must never
/// touch the real working tree.
pub trait SelftestFixture {
    /// Gate name as it appears in output and `.ddl/gates/selftest.json`.
    fn name(&self) -> &'static str;
    /// The gate's primary backing binary, named in UNPROVEN reports.
    fn backing_tool(&self) -> &'static str;
    /// Whether every binary the gate needs is on PATH; `false` short-
    /// circuits the run to UNPROVEN.
    fn tool_present(&self) -> bool;
    /// Materialise the known-bad fixture inside `tmp`, run the gate there,
    /// and classify the result (see [`gate_outcome`]).
    fn run(&self, tmp: &Path) -> FixtureOutcome;
}

/// The aggregate selftest result.
///
/// Exactly the `.ddl/gates/selftest.json` schema (`ran_at` + `results`).
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct SelftestReport {
    /// RFC3339 timestamp of the run (DDL-c0a9.14 reads the file's age).
    pub ran_at: String,
    pub results: Vec<FixtureOutcome>,
}

impl SelftestReport {
    /// True when any non-skipped gate passed its known-bad fixture.
    ///
    /// This is the condition that makes `ddl gates selftest` exit
    /// non-zero; UNPROVEN verdicts never count.
    pub fn has_errors(&self) -> bool {
        self.results.iter().any(|r| r.verdict == Verdict::Error)
    }
}

/// Monotonic per-process sequence: fixtures never share a scratch dir, not
/// even under parallel test threads of one process.
static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

/// Unique scratch dir for one fixture run: `std::env::temp_dir` + process
/// id + sequence — never inside the real working tree.
///
/// A leftover from a killed run is removed first so stale fixture files
/// cannot leak in.
fn scratch_dir(gate: &str) -> std::io::Result<PathBuf> {
    let safe: String = gate
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("ddl-selftest-{}-{seq}-{safe}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// UNPROVEN for a harness-side failure (scratch dir, fixture git
/// plumbing): the gate was never truly exercised, so this is never a pass
/// and never a finding.
pub fn harness_unproven(gate: &str, detail: impl Into<String>) -> FixtureOutcome {
    FixtureOutcome {
        gate: gate.to_string(),
        verdict: Verdict::Unproven,
        detail: detail.into(),
    }
}

/// The shared verdict rule every fixture applies to a completed gate run.
///
/// `caught` → [`Verdict::FailAsExpected`]; a finished run that did not
/// catch the fixture → [`Verdict::Error`] (a gate that lets a known-bad
/// repo pass is a finding); spawn failure → [`Verdict::Unproven`].
///
/// `detail` carries the gate's first output line for the report.
pub fn gate_outcome(
    gate: &str,
    what: &str,
    res: std::io::Result<std::process::Output>,
    caught: bool,
) -> FixtureOutcome {
    let out = match res {
        Ok(out) => out,
        Err(e) => return harness_unproven(gate, format!("{what} could not be run: {e}")),
    };
    let code = out.status.code().unwrap_or(-1);
    let line = first_line(&out);
    let (verdict, verb) = if caught {
        (Verdict::FailAsExpected, "failed the fixture")
    } else {
        (Verdict::Error, "passed the fixture")
    };
    FixtureOutcome {
        gate: gate.to_string(),
        verdict,
        detail: format!("{what} {verb} (exit {code}): {line}"),
    }
}

/// Run `program args` inside `dir`, capturing both streams.
///
/// `Err` only when the binary could not be spawned (vanished between the
/// PATH probe and the run).
fn spawn_captured(
    dir: &Path,
    program: &str,
    args: &[&str],
    env: &[(&str, String)],
) -> std::io::Result<std::process::Output> {
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(dir);
    for (key, value) in env {
        cmd.env(key, value);
    }
    cmd.output()
}

/// Hook-exported git env that would redirect `git init`/`git add` at an
/// outer worktree's gitdir (tests/common hygiene, mirrored for the
/// harness's own git calls).
const GIT_ENV_VARS: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_CONFIG_PARAMETERS",
    "GIT_QUARANTINE_PATH",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_NAMESPACE",
];

/// `git <args>` inside `dir` with the hook-exported env stripped.
pub(super) fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    for var in GIT_ENV_VARS {
        cmd.env_remove(var);
    }
    cmd
}

/// Bounded first output line (stdout before stderr) for report details.
///
/// The cache must stay small.
fn first_line(out: &std::process::Output) -> String {
    let out_text = String::from_utf8_lossy(&out.stdout);
    let err_text = String::from_utf8_lossy(&out.stderr);
    let line = out_text
        .lines()
        .chain(err_text.lines())
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("<no output>");
    let mut bounded: String = line.chars().take(160).collect();
    if line.chars().count() > 160 {
        bounded.push('…');
    }
    bounded
}

/// The built-in fixture list: one per managed pre-commit gate.
///
/// Extension point (DDL-c0a9.4): later tickets append entries here —
/// wave-2 (DDL-c0a9.5) runner canaries and wave-4 (DDL-c0a9.14) doctor
/// checks plug in without harness changes. Implement [`SelftestFixture`],
/// add a `Box::new(...)` entry, done.
///
/// Every fixture invokes the sibling binary from PATH exactly as the
/// managed lefthook block does (`DEFAULT_AH_CHECK`,
/// `DEFAULT_PRETENDER_GATE`, `DEFAULT_SPK_LINT`, and the rendered
/// brief-drift script).
pub fn builtin_fixtures() -> Vec<Box<dyn SelftestFixture>> {
    vec![
        Box::new(AhCheckFixture),
        Box::new(PretenderFixture),
        Box::new(SpkLintFixture),
        Box::new(BriefDriftFixture),
    ]
}

/// One built-in fixture by gate name (`ah-check`, `pretender`, `spk-lint`,
/// `brief-drift`); `None` for unknown names.
pub fn builtin_fixture(name: &str) -> Option<Box<dyn SelftestFixture>> {
    builtin_fixtures().into_iter().find(|f| f.name() == name)
}

/// Cache path: `.ddl/gates/selftest.json` — DDL-c0a9.14's doctor check
/// reads this file's age.
pub fn selftest_json_path(repo_root: &Path) -> PathBuf {
    repo_root.join(".ddl/gates/selftest.json")
}

/// Run every fixture through the harness and persist the verdicts to
/// `.ddl/gates/selftest.json`.
///
/// Exit-code policy lives with the caller
/// ([`SelftestReport::has_errors`]); UNPROVEN verdicts never fail the run.
pub fn run_selftest(
    repo_root: &Path,
    fixtures: &[Box<dyn SelftestFixture>],
) -> Result<SelftestReport> {
    let mut results = Vec::with_capacity(fixtures.len());
    for fixture in fixtures {
        results.push(exercise(fixture.as_ref()));
    }
    let report = SelftestReport {
        ran_at: Utc::now().to_rfc3339(),
        results,
    };
    write_cache(repo_root, &report)?;
    Ok(report)
}

/// Run one fixture: UNPROVEN fast-path on the tool probe, otherwise
/// materialise + run inside a fresh scratch dir (removed afterwards).
fn exercise(fixture: &dyn SelftestFixture) -> FixtureOutcome {
    if !fixture.tool_present() {
        return harness_unproven(
            fixture.name(),
            format!(
                "backing tool `{}` not on PATH — gate not exercised",
                fixture.backing_tool()
            ),
        );
    }
    let dir = match scratch_dir(fixture.name()) {
        Ok(dir) => dir,
        Err(e) => return harness_unproven(fixture.name(), format!("scratch dir: {e}")),
    };
    let outcome = fixture.run(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    outcome
}

/// Atomically stage the report into `.ddl/gates/selftest.json`.
///
/// Same write primitive `.ddl/status.json` uses.
fn write_cache(repo_root: &Path, report: &SelftestReport) -> Result<()> {
    let path = selftest_json_path(repo_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
    }
    let bytes =
        serde_json::to_vec_pretty(report).map_err(|e| DdlError::Other(format!("selftest: {e}")))?;
    crate::dot_ddl::persist::write_bytes_atomic(&path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The report written to the cache must round-trip with kebab-case
    /// verdicts — DDL-c0a9.14 greps the file by verdict string.
    #[test]
    fn verdict_serializes_to_the_pinned_schema_strings() {
        for (verdict, expected) in [
            (Verdict::FailAsExpected, "fail-as-expected"),
            (Verdict::Error, "error"),
            (Verdict::Unproven, "unproven"),
        ] {
            let outcome = FixtureOutcome {
                gate: "x".into(),
                verdict,
                detail: String::new(),
            };
            let json = serde_json::to_value(&outcome).unwrap_or_default();
            assert_eq!(json["verdict"], expected);
        }
    }

    /// The verdict rule: a finished run that catches the fixture proves
    /// the gate; a finished run that does not is an Error finding; a
    /// spawn failure is UNPROVEN, never a pass.
    #[test]
    #[cfg(unix)]
    fn gate_outcome_classifies_caught_pass_and_spawn_failure() {
        let run_true = || -> std::io::Result<std::process::Output> {
            std::process::Command::new("true")
                .output()
                .map_err(|e| std::io::Error::other(e.to_string()))
        };
        let caught = gate_outcome("g", "`true`", run_true(), true);
        assert_eq!(caught.verdict, Verdict::FailAsExpected);

        let passed = gate_outcome("g", "`true`", run_true(), false);
        assert_eq!(passed.verdict, Verdict::Error);

        let err: std::io::Result<std::process::Output> = Err(std::io::Error::other("vanished"));
        let unproven = gate_outcome("g", "`true`", err, false);
        assert_eq!(unproven.verdict, Verdict::Unproven);
    }

    /// Scratch dirs live under std::env::temp_dir (never the working
    /// tree), are unique per call, and pre-existing leftovers are removed.
    #[test]
    fn scratch_dirs_are_unique_temp_paths() {
        let a = scratch_dir("ah-check").unwrap_or_else(|e| panic!("scratch: {e}"));
        let b = scratch_dir("ah-check").unwrap_or_else(|e| panic!("scratch: {e}"));
        assert_ne!(a, b);
        assert!(a.starts_with(std::env::temp_dir()));
        assert!(a.to_string_lossy().contains("ddl-selftest"));
        std::fs::remove_dir_all(&a).ok();
        std::fs::remove_dir_all(&b).ok();
    }
}
