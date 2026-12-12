//! random-order suite probe — cargo half (`DDL-c0a9.8`).
//!
//! Purpose: run the cargo suite in a randomized, seed-recorded order and
//! report the D7 mechanism that actually ran.
//!
//! Responsibilities:
//! - nightly libtest shuffle (`cargo +nightly test -- -Zunstable-options
//!   --shuffle-seed <seed>`) when `cargo +nightly -vV` succeeds
//! - stable fallback: enumerate `cargo test -- --list --format terse`,
//!   shuffle with the seed (SplitMix64 Fisher–Yates), run each test as
//!   `cargo test -- --exact <name>` sequentially, stopping at the first
//!   failure (deterministic; D7)
//! - the reproduction command an engineer pastes: the design-literal
//!   cargo command for nightly; the ddl replay command for the
//!   exact-permutation fallback, whose order lives in ddl itself

use super::*;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::random_order::{
    Runner, exit_code, output_tail, random_order_evidence, run_bounded, shuffle,
};

/// Mechanism names recorded in the envelope (D7) — the strings the wai
/// Arbiter keys on; never reword them.
pub(crate) const MECHANISM_NIGHTLY_SHUFFLE: &str = "libtest-shuffle-nightly";
pub(crate) const MECHANISM_EXACT_PERMUTATION: &str = "exact-permutation";

/// Stable argv suffixes (after `cargo`), so call sites stay short and the
/// argv cannot drift from the recorded reproduction commands.
const NIGHTLY_SHUFFLE_ARGS: &[&str] = &[
    "+nightly",
    "test",
    "--",
    "-Zunstable-options",
    "--shuffle-seed",
];
const EXACT_ONCE_ARGS: &[&str] = &["test", "--", "--exact"];
const CARGO_LIST_ARGS: &[&str] = &["test", "--", "--list", "--format", "terse"];

pub(crate) fn run_cargo(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    if nightly_available() {
        run_cargo_nightly(repo_root, seed, budget)
    } else {
        run_cargo_exact_permutation(repo_root, seed, budget)
    }
}

/// D7 primary mechanism: nightly libtest shuffle, one full-suite run.
fn run_cargo_nightly(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    let evidence = random_order_evidence(
        Runner::Cargo,
        MECHANISM_NIGHTLY_SHUFFLE,
        seed,
        nightly_repro(seed),
    );
    match run_bounded(
        cargo_in(repo_root, NIGHTLY_SHUFFLE_ARGS).arg(seed.to_string()),
        budget,
    ) {
        Err(message) => ProbeResult::fail(message, evidence),
        Ok(out) if out.status.success() => ProbeResult::pass_with(
            format!("suite passed in libtest-shuffle order (seed {seed})"),
            evidence,
        ),
        Ok(out) => ProbeResult::fail(
            format!(
                "suite failed under libtest shuffle (exit {}): {}",
                exit_code(&out.status),
                output_tail(&out)
            ),
            evidence,
        ),
    }
}

/// D7 stable fallback: enumerate the suite, shuffle with the seed, run
/// each test as its own `--exact` invocation, sequentially (deterministic
/// and slow — nightly is the documented primary path; this keeps the
/// probe honest on stable-only hosts).
fn run_cargo_exact_permutation(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    let mut order = match list_cargo_tests(repo_root, budget) {
        Ok(names) if names.is_empty() => {
            return ProbeResult::skipped("cargo runner has no tests enumerated");
        }
        Ok(names) => names,
        Err(message) => return ProbeResult::fail(message, exact_order_evidence(seed)),
    };
    shuffle(&mut order, seed);
    run_exact_sequence(repo_root, &order, seed, budget)
}

/// The shuffled `--exact` sequence, stopping at (and reporting) the first
/// failing test — the fresh-clone step discipline.
fn run_exact_sequence(
    repo_root: &Path,
    order: &[String],
    seed: u64,
    budget: Duration,
) -> ProbeResult {
    let evidence = exact_order_evidence(seed);
    let total = order.len();
    for (index, name) in order.iter().enumerate() {
        let step = run_exact_once(repo_root, name, budget);
        if let Some(failure) = exact_failure(step, order, index, seed) {
            return ProbeResult::fail(failure, evidence);
        }
    }
    ProbeResult::pass_with(exact_pass_detail(total, seed), evidence)
}

/// The outcome of one exact-permutation step.
enum ExactStep {
    Passed,
    Failed(std::process::Output),
    BudgetExceeded(String),
}

/// One `--exact` invocation of the shuffled sequence: its own cargo run,
/// bounded by the remaining budget.
fn run_exact_once(repo_root: &Path, name: &str, budget: Duration) -> ExactStep {
    match run_bounded(cargo_in(repo_root, EXACT_ONCE_ARGS).arg(name), budget) {
        Err(message) => ExactStep::BudgetExceeded(message),
        Ok(out) if out.status.success() => ExactStep::Passed,
        Ok(out) => ExactStep::Failed(out),
    }
}

/// First failure of the shuffled sequence, as the envelope detail —
/// `None` keeps the sequence running.
fn exact_failure(step: ExactStep, order: &[String], index: usize, seed: u64) -> Option<String> {
    let name = &order[index];
    let ran = index + 1;
    let total = order.len();
    let remaining = total - ran;
    match step {
        ExactStep::Passed => None,
        ExactStep::BudgetExceeded(message) => Some(format!(
            "test {ran}/{total} ({name}) hit the budget under exact-permutation (seed {seed}): {message}"
        )),
        ExactStep::Failed(output) => Some(format!(
            "test {ran}/{total} ({name}) failed under exact-permutation order (seed {seed}, exit {}); remaining {remaining} test(s) not run: {}",
            exit_code(&output.status),
            output_tail(&output),
        )),
    }
}

fn exact_pass_detail(total: usize, seed: u64) -> String {
    format!("{total} test(s) passed in seed-shuffled exact-permutation order (seed {seed})")
}

/// Enumerate the suite (D7 stable fallback input):
/// `cargo test -- --list --format terse` → one `name: test` line per test.
fn list_cargo_tests(repo_root: &Path, budget: Duration) -> Result<Vec<String>, String> {
    let out = run_bounded(&mut cargo_in(repo_root, CARGO_LIST_ARGS), budget)
        .map_err(|message| format!("enumerating cargo tests failed: {message}"))?;
    if !out.status.success() {
        return Err(format!(
            "enumerating cargo tests failed (exit {}): {}",
            exit_code(&out.status),
            output_tail(&out)
        ));
    }
    Ok(parse_terse_list(&String::from_utf8_lossy(&out.stdout)))
}

/// `name: test` lines only — `: doc` (doctests) and other suffixes are
/// not shufflable unit tests.
pub(crate) fn parse_terse_list(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .map(str::to_string)
        .collect()
}

/// A repo-rooted `cargo` command — the probe's children always run
/// against the repo the probe detected, never ddl's own cwd.
fn cargo_in(repo_root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(repo_root).args(args);
    cmd
}

/// D7 nightly detection: `cargo +nightly -vV` succeeding.
fn nightly_available() -> bool {
    Command::new("cargo")
        .args(["+nightly", "-vV"])
        .output()
        .is_ok_and(|out| out.status.success())
}

pub(crate) fn nightly_repro(seed: u64) -> String {
    format!("cargo +nightly test -- -Zunstable-options --shuffle-seed {seed}")
}

/// D7: the stable fallback's order lives in ddl itself, so its
/// reproduction is the replay command (spec: `ddl e2e run --only
/// random-order --seed <n>`).
pub(crate) fn exact_permutation_repro(seed: u64) -> String {
    format!("ddl e2e run --only random-order --seed {seed}")
}

fn exact_order_evidence(seed: u64) -> ProbeEvidence {
    random_order_evidence(
        Runner::Cargo,
        MECHANISM_EXACT_PERMUTATION,
        seed,
        exact_permutation_repro(seed),
    )
}
