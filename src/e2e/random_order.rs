//! random-order suite probe (`src/e2e/random_order.rs`, DDL-c0a9.8).
//!
//! Purpose: catch order- and full-suite-only defects (the bogart-83mz
//! class, EGRP G12 / FM-07) by running the detected test suite in a
//! randomized, seed-recorded order and failing unless that run passes.
//! One result per detected runner (D3), worst status wins; `seed`,
//! `mechanism`, and `seed_reproduction_cmd` recorded per D7; a forced
//! seed (`RepoCtx.seed`, from `--seed`) reproduces the order, otherwise
//! the seed comes from OS entropy.
//!
//! Responsibilities:
//! - detect the suite runners from repo evidence, never config (D3):
//!   `Cargo.toml`; pytest config sites (`pytest.ini` / `conftest.py` /
//!   `pyproject.toml` `[tool.pytest.ini_options]` / `setup.cfg`
//!   `[tool:pytest]`); vitest / bun / julia per the `random_order_runners`
//!   table (the cargo mechanisms live in `random_order_cargo.rs`)
//! - pytest: `python3 -m pytest -p randomly --randomly-seed=<seed>`;
//!   pytest-randomly absent → fail with the remediation (fail-closed, D7:
//!   the probe cannot verify the invariant otherwise, never a fake pass)
//!
//! Rationale (EGRP honesty): every outcome that did not actually verify
//! the invariant is Fail or Skipped with the reason in detail — a missing
//! plugin, toolchain, or test list degrades the result, it never passes
//! vacuously. Unit tests: `random_order_test.rs`; execution fixtures:
//! `tests/e2e_random_order.rs`.

use super::*;
use crate::installer::run_child_captured;
use std::cmp::Reverse;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::random_order_cargo::run_cargo;
use super::random_order_runners::{
    detect_bun, detect_julia, detect_vitest, run_bun, run_julia, run_vitest,
};

/// Mechanism name recorded in the envelope (D7) — the string the wai
/// Arbiter keys on; never reword it.
pub(crate) const MECHANISM_PYTEST_RANDOMLY: &str = "pytest-randomly";

/// The empty-repo reason shared by `applies` and `run` (D3: skipped,
/// never pass).
pub(crate) const NO_SUPPORTED_RUNNER: &str = "no supported test runner";

/// D7 remediation for the missing pytest plugin (fail-closed: the probe
/// cannot verify the invariant otherwise — never a fake pass).
pub(crate) const PYTEST_RANDOMLY_REMEDIATION: &str = "pytest-randomly missing — add pytest-randomly (dev dependency) to the suite environment so the order can be randomized and reproduced from a recorded seed";

/// Default random-order budget: full-suite runs are slow (design review
/// item 4); `[e2e.budgets] random-order` overrides per id.
const DEFAULT_BUDGET_SECS: u64 = 1800;

const PYTEST_HELP_ARGS: &[&str] = &["-m", "pytest", "--help"];
const PYTEST_RANDOM_ARGS: &[&str] = &["-m", "pytest", "-p", "randomly"];

/// The `random-order` probe (D3: mandatory; D7: seed-recorded randomized
/// suite run per detected runner).
pub struct RandomOrderProbe;

impl Probe for RandomOrderProbe {
    fn id(&self) -> ProbeId {
        ProbeId::RandomOrder
    }

    fn kind(&self) -> ProbeKind {
        ProbeKind::Mandatory
    }

    fn default_budget_secs(&self) -> u64 {
        DEFAULT_BUDGET_SECS
    }

    fn applies(&self, ctx: &RepoCtx) -> Applicability {
        let runners = detect_runners(&ctx.repo_root);
        if runners.is_empty() {
            Applicability::Skips(NO_SUPPORTED_RUNNER.to_string())
        } else {
            let names: Vec<&str> = runners.iter().map(|r| r.name()).collect();
            Applicability::Applies(format!("detected runner(s): {}", names.join(", ")))
        }
    }

    /// One randomized run per detected runner (D3) — worst status wins,
    /// and the stable sort keeps cargo first on ties.
    fn run(&self, ctx: &RepoCtx, budget: Duration) -> ProbeResult {
        let runners = detect_runners(&ctx.repo_root);
        if runners.is_empty() {
            return ProbeResult::skipped(NO_SUPPORTED_RUNNER);
        }
        let seed = ctx.seed.unwrap_or_else(random_seed);
        let mut runs: Vec<(Runner, ProbeResult)> = runners
            .into_iter()
            .map(|runner| (runner, run_runner(runner, &ctx.repo_root, seed, budget)))
            .collect();
        runs.sort_by_key(|(runner, result)| (Reverse(result.status.rank()), *runner));
        let detail = runs
            .iter()
            .map(|(runner, result)| format!("{}: {}", runner.name(), result.detail))
            .collect::<Vec<_>>()
            .join("; ");
        let (_, mut winner) = runs.swap_remove(0);
        winner.detail = detail;
        winner
    }
}

/// Dispatch one detected runner's randomized suite run (D7 mechanisms).
fn run_runner(runner: Runner, repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    match runner {
        Runner::Cargo => run_cargo(repo_root, seed, budget),
        Runner::Pytest => run_pytest(repo_root, seed, budget),
        Runner::Vitest => run_vitest(repo_root, seed, budget),
        Runner::Bun => run_bun(repo_root, seed, budget),
        Runner::Julia => run_julia(repo_root, seed, budget),
    }
}

/// A runner detected in the repo (D3) — one variant per supported
/// runner; the cargo and pytest halves live in `random_order.rs` /
/// `random_order_cargo.rs`, the vitest/bun/julia half (DDL-c0a9.17) in
/// `random_order_runners.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Runner {
    Cargo,
    Pytest,
    Vitest,
    Bun,
    Julia,
}

impl Runner {
    /// The envelope `runner` field value (D4).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Runner::Cargo => "cargo",
            Runner::Pytest => "pytest",
            Runner::Vitest => "vitest",
            Runner::Bun => "bun",
            Runner::Julia => "julia",
        }
    }
}

/// D3 detection: evidence off repo files, never config — the toolchain
/// binaries are host state, surfaced by each runner at run time.
pub(crate) fn detect_runners(repo_root: &Path) -> Vec<Runner> {
    let cargo = repo_root.join("Cargo.toml").is_file();
    let pytest = detect_pytest(repo_root);
    let candidates = [
        cargo.then_some(Runner::Cargo),
        pytest.then_some(Runner::Pytest),
        detect_vitest(repo_root).then_some(Runner::Vitest),
        detect_bun(repo_root).then_some(Runner::Bun),
        detect_julia(repo_root).then_some(Runner::Julia),
    ];
    candidates.into_iter().flatten().collect()
}

/// Pytest detection per the D3 table: a pytest config file, or
/// `conftest.py`.
fn detect_pytest(repo_root: &Path) -> bool {
    repo_root.join("pytest.ini").is_file()
        || repo_root.join("conftest.py").is_file()
        || file_contains(
            &repo_root.join("pyproject.toml"),
            "[tool.pytest.ini_options]",
        )
        || file_contains(&repo_root.join("setup.cfg"), "[tool:pytest]")
}

fn file_contains(path: &Path, needle: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.contains(needle))
}

/// OS-entropy seed draw (D7: OS entropy when the run did not force one) —
/// /dev/urandom on unix; elsewhere (and as a fallback there) time+pid
/// mixed through SplitMix64.
pub(crate) fn random_seed() -> u64 {
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut raw = [0u8; 8];
        if let Ok(mut urandom) = std::fs::File::open("/dev/urandom")
            && urandom.read_exact(&mut raw).is_ok()
        {
            return SplitMix64::new(u64::from_le_bytes(raw)).next();
        }
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    SplitMix64::new(nanos ^ u64::from(std::process::id())).next()
}

/// SplitMix64 — a dependency-free seeded PRNG: the exact-permutation
/// fallback must reproduce the same order from the same seed (D7), and
/// the probe stays boring (64-bit state, no crates).
struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = self.0;
        let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Seed-deterministic Fisher–Yates (D7: same seed → same permutation).
pub(crate) fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut rng = SplitMix64::new(seed);
    for i in (1..items.len()).rev() {
        let j = (rng.next() % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

fn run_pytest(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    let evidence = random_order_evidence(
        Runner::Pytest,
        MECHANISM_PYTEST_RANDOMLY,
        seed,
        pytest_repro(seed),
    );
    match pytest_randomly_help(repo_root, budget) {
        HelpCheck::MissingTool(detail) => ProbeResult::fail(detail, evidence),
        HelpCheck::PluginMissing => ProbeResult::fail(PYTEST_RANDOMLY_REMEDIATION, evidence),
        HelpCheck::Ready => run_pytest_suite(repo_root, seed, budget, evidence),
    }
}

/// Plugin-presence outcome of the fail-closed check (D7).
enum HelpCheck {
    Ready,
    PluginMissing,
    MissingTool(String),
}

/// Probe plugin presence (D7): pytest `--help` lists `--randomly-seed`
/// only when pytest-randomly is installed; a missing python3/pytest
/// surfaces as MissingTool right here.
fn pytest_randomly_help(repo_root: &Path, budget: Duration) -> HelpCheck {
    let mut cmd = python_in(repo_root, PYTEST_HELP_ARGS);
    match run_bounded(&mut cmd, budget) {
        Err(message) => HelpCheck::MissingTool(format!("pytest unavailable: {message}")),
        Ok(out) if out.status.success() => {
            let help = String::from_utf8_lossy(&out.stdout).to_string();
            if help.contains("--randomly-seed") {
                HelpCheck::Ready
            } else {
                HelpCheck::PluginMissing
            }
        }
        Ok(out) => HelpCheck::MissingTool(format!(
            "pytest unavailable (python3 -m pytest --help exit {}): {}",
            exit_code(&out.status),
            output_tail(&out)
        )),
    }
}

fn run_pytest_suite(
    repo_root: &Path,
    seed: u64,
    budget: Duration,
    evidence: ProbeEvidence,
) -> ProbeResult {
    let mut cmd = python_in(repo_root, PYTEST_RANDOM_ARGS);
    cmd.arg(format!("--randomly-seed={seed}"));
    match run_bounded(&mut cmd, budget) {
        Err(message) => ProbeResult::fail(message, evidence),
        Ok(out) if out.status.success() => ProbeResult::pass_with(
            format!("suite passed in random order (pytest-randomly, seed {seed})"),
            evidence,
        ),
        Ok(out) => ProbeResult::fail(
            format!(
                "suite failed under random order (pytest-randomly, seed {seed}, exit {}): {}",
                exit_code(&out.status),
                output_tail(&out)
            ),
            evidence,
        ),
    }
}

/// D7 evidence for a random-order entry: runner, mechanism, seed, and the
/// exact reproduction command, all recorded together.
pub(crate) fn random_order_evidence(
    runner: Runner,
    mechanism: &str,
    seed: u64,
    repro: String,
) -> ProbeEvidence {
    ProbeEvidence {
        runner: Some(runner.name().to_string()),
        mechanism: Some(mechanism.to_string()),
        seed: Some(seed),
        seed_reproduction_cmd: Some(repro),
        ..Default::default()
    }
}

pub(crate) fn pytest_repro(seed: u64) -> String {
    format!("python3 -m pytest -p randomly --randomly-seed={seed}")
}

/// Bounded child run reusing the DDL-1z1 captured runner (runtime budget,
/// captured-output cap, process-group kill) — budget kills and spawn
/// failures come back as plain strings for the probe detail.
pub(crate) fn run_bounded(
    cmd: &mut Command,
    budget: Duration,
) -> Result<std::process::Output, String> {
    run_child_captured(cmd, budget).map_err(|err| err.to_string())
}

fn python_in(repo_root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("python3");
    cmd.current_dir(repo_root).args(args);
    cmd
}

pub(crate) fn exit_code(status: &std::process::ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| "signal".to_string(), |code| code.to_string())
}

/// Last 400 chars of combined output — enough to name the failing test
/// without flooding the envelope `detail` (D4).
pub(crate) fn output_tail(out: &std::process::Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let text = format!("{stdout}{stderr}");
    let text = text.trim();
    let total = text.chars().count();
    if total <= 400 {
        return text.to_string();
    }
    let skip = total - 400;
    format!("…{}", text.chars().skip(skip).collect::<String>())
}
