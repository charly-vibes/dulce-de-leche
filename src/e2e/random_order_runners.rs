//! random-order suite probe — vitest, bun, and julia half (`DDL-c0a9.17`).
//!
//! Purpose: extend the random-order runner table (D3/D7) with the three
//! JS/julia runners, mirroring `random_order_cargo.rs` and recording the
//! seed + reproduction command with every mechanism name.
//!
//! Responsibilities:
//! - vitest (`node_modules/.bin/vitest run --sequence.shuffle
//!   --sequence.seed=<n>`): the installed binary's `--help` output is the
//!   support contract; a vitest predating shuffle (or seed) fails closed
//!   with the upgrade remediation
//! - bun (`bun test --randomize --seed=<n>`, bun ≥ 1.2.23): `bun test
//!   --help` is the contract; without randomize+seed support the probe
//!   Skips with the reason — no flag is invented; seeds are narrowed to
//!   bun's 32-bit range and the narrowed value is what the evidence
//!   records
//! - julia (`JULIA_PKG_OFFLINE=true julia --project=. -e 'using Pkg;
//!   Pkg.test()'`): stock julia exposes no ordering seed (`runtests.jl`
//!   definition order; no `Random.seed!` patching per the slice), so the
//!   recorded seed and reproduction command are documentation-only and
//!   the verdict is the plain offline run
//!
//! The [`SuiteInvoker`] seam is the runner-invocation test hook; it
//! carries the run budget, and is duplicated locally (the cargo/pytest
//! path keeps its direct `run_bounded` calls) per the slice's
//! no-refactor instruction.

use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::random_order::{Runner, exit_code, output_tail, random_order_evidence, run_bounded};

/// Mechanism names recorded in the envelope (D7) — the strings the wai
/// Arbiter keys on; never reword them.
pub(crate) const MECHANISM_VITEST_RANDOM: &str = "random-order-vitest";
pub(crate) const MECHANISM_BUN_RANDOM: &str = "random-order-bun";
pub(crate) const MECHANISM_JULIA_PKG: &str = "random-order-julia";

/// D7 remediations for an unusable vitest (fail-closed, never a fake
/// pass).
pub(crate) const VITEST_BINARY_REMEDIATION: &str = "vitest binary missing at node_modules/.bin/vitest — install dependencies (e.g. npm install) so the probe can run the local vitest offline";
pub(crate) const VITEST_SHUFFLE_REMEDIATION: &str = "installed vitest predates --sequence.shuffle — upgrade vitest so the suite can run in a recorded-seed random order";
pub(crate) const VITEST_SEED_REMEDIATION: &str = "installed vitest predates --sequence.seed — upgrade vitest so the random order can be reproduced from a recorded seed";

/// Bun seeds are 32-bit (0..=4294967295; anything else is an invalid
/// seed value) — the probe records the narrowed seed it actually ran.
const BUN_SEED_MODULUS: u64 = 4_294_967_296;

/// Stable argv (after the program), so the call sites stay short and the
/// argv cannot drift from the recorded reproduction commands.
const VITEST_HELP_ARGS: &[&str] = &["--help"];
const VITEST_RUN_ARG: &str = "run";
const VITEST_SEED_FLAG: &str = "--sequence.seed";
const BUN_HELP_ARGS: &[&str] = &["test", "--help"];
const BUN_TEST_ARG: &str = "test";
const BUN_RANDOMIZE_FLAG: &str = "--randomize";
const BUN_SEED_FLAG: &str = "--seed";
const JULIA_OFFLINE_ENV: &str = "JULIA_PKG_OFFLINE";
const JULIA_TEST_EXPR: &str = "using Pkg; Pkg.test()";
const JULIA_TEST_ARGS: &[&str] = &["--project=.", "-e", JULIA_TEST_EXPR];

/// Runner-invocation seam for the DDL-c0a9.17 tests: production runs the
/// bounded DDL-1z1 child runner under the invoker's budget; tests script
/// replies and capture argv. Duplicated locally (the cargo/pytest path
/// keeps its direct `run_bounded` calls) per the no-refactor instruction.
pub(crate) trait SuiteInvoker {
    /// Run the command under the invoker's budget, captured.
    fn invoke(&self, cmd: &mut Command) -> Result<std::process::Output, String>;
}

/// Production invoker: the shared bounded runner under one budget.
pub(crate) struct ProcessInvoker {
    budget: Duration,
}

impl SuiteInvoker for ProcessInvoker {
    fn invoke(&self, cmd: &mut Command) -> Result<std::process::Output, String> {
        run_bounded(cmd, self.budget)
    }
}

/// D3 vitest detection: the installed local runner binary, or a
/// devDependencies declaration (exact `vitest` key — `@vitest/ui` is
/// not vitest).
pub(crate) fn detect_vitest(repo_root: &Path) -> bool {
    vitest_bin(repo_root).is_file() || package_json_declares_vitest(&repo_root.join("package.json"))
}

/// Exact-key `vitest` lookup in `devDependencies`; a missing or
/// unparsable package.json is not evidence.
fn package_json_declares_vitest(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|value| {
            value
                .get("devDependencies")
                .and_then(|deps| deps.get("vitest"))
                .is_some()
        })
}

/// D3 bun detection: bun config or lockfile evidence.
pub(crate) fn detect_bun(repo_root: &Path) -> bool {
    repo_root.join("bunfig.toml").is_file() || repo_root.join("bun.lockb").is_file()
}

/// D3 julia detection: a julia project manifest. The `julia` toolchain
/// is host state, surfaced at run time (missing → honest fail), keeping
/// detection deterministic off repo evidence — the cargo/pytest rule.
pub(crate) fn detect_julia(repo_root: &Path) -> bool {
    repo_root.join("Project.toml").is_file()
}

/// Shuffle/seed support of an installed vitest, parsed from its `--help`
/// output (the documented CLI contract: `--sequence.shuffle`,
/// `--sequence.seed=<n>`; the bare `--shuffle` shorthand is the fallback
/// when the installed help lists it).
pub(crate) struct VitestSupport {
    /// The shuffle flag the installed vitest lists, if any.
    pub(crate) shuffle: Option<&'static str>,
    /// Whether `--sequence.seed` is listed (the recorded-seed contract).
    pub(crate) seed: bool,
}

/// Parse the help contract: no invented flags — only what the installed
/// binary's own `--help` lists.
pub(crate) fn vitest_support(help: &str) -> VitestSupport {
    let sequence_shuffle = help.contains("--sequence.shuffle");
    let shuffle = if sequence_shuffle {
        Some("--sequence.shuffle")
    } else if help.contains("--shuffle") {
        Some("--shuffle")
    } else {
        None
    };
    VitestSupport {
        shuffle,
        seed: help.contains(VITEST_SEED_FLAG),
    }
}

/// Vitest half of the random-order probe.
pub(crate) fn run_vitest(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    run_vitest_with(&ProcessInvoker { budget }, repo_root, seed)
}

/// Vitest half with the invoker seam exposed for scripted tests.
pub(crate) fn run_vitest_with(
    invoker: &dyn SuiteInvoker,
    repo_root: &Path,
    seed: u64,
) -> ProbeResult {
    // The canonical evidence: the documented primary flag. A suite run
    // through the `--shuffle` shorthand rebuilds it with the detected
    // flag, so the reproduction command always matches what ran.
    let evidence = random_order_evidence(
        Runner::Vitest,
        MECHANISM_VITEST_RANDOM,
        seed,
        vitest_repro("--sequence.shuffle", seed),
    );
    let bin = vitest_bin(repo_root);
    if !bin.is_file() {
        return ProbeResult::fail(VITEST_BINARY_REMEDIATION, evidence);
    }
    let help = match vitest_help(invoker, &bin, repo_root) {
        Ok(help) => help,
        Err(failure) => return ProbeResult::fail(failure, evidence),
    };
    let support = vitest_support(&help);
    match support.shuffle {
        None => ProbeResult::fail(VITEST_SHUFFLE_REMEDIATION, evidence),
        Some(_) if !support.seed => ProbeResult::fail(VITEST_SEED_REMEDIATION, evidence),
        Some(flag) => run_vitest_suite(invoker, repo_root, flag, seed),
    }
}

/// The local runner binary the probe executes — the D3 evidence path.
fn vitest_bin(repo_root: &Path) -> PathBuf {
    repo_root.join("node_modules").join(".bin").join("vitest")
}

/// The installed vitest's own help contract (the support probe). Spawn
/// and exit failures degrade to the missing-tool fail, not a guess.
fn vitest_help(invoker: &dyn SuiteInvoker, bin: &Path, repo_root: &Path) -> Result<String, String> {
    let mut cmd = Command::new(bin);
    cmd.current_dir(repo_root).args(VITEST_HELP_ARGS);
    match invoker.invoke(&mut cmd) {
        Err(message) => Err(format!("vitest unavailable: {message}")),
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => Err(format!(
            "vitest unavailable (--help exit {}): {}",
            exit_code(&out.status),
            output_tail(&out)
        )),
    }
}

fn vitest_repro(flag: &str, seed: u64) -> String {
    format!("node_modules/.bin/vitest run {flag} {VITEST_SEED_FLAG}={seed}")
}

/// The suite run: `run` first keeps vitest out of watch mode; the seed
/// rides the dot-notation option the help probe confirmed.
fn run_vitest_suite(
    invoker: &dyn SuiteInvoker,
    repo_root: &Path,
    flag: &str,
    seed: u64,
) -> ProbeResult {
    let evidence = random_order_evidence(
        Runner::Vitest,
        MECHANISM_VITEST_RANDOM,
        seed,
        vitest_repro(flag, seed),
    );
    let mut cmd = vitest_suite_cmd(repo_root, flag, seed);
    match invoker.invoke(&mut cmd) {
        Err(message) => ProbeResult::fail(message, evidence),
        Ok(out) if out.status.success() => ProbeResult::pass_with(
            format!("suite passed in vitest random order (seed {seed}; shuffle via {flag})"),
            evidence,
        ),
        Ok(out) => ProbeResult::fail(
            format!(
                "suite failed under vitest random order (seed {seed}, exit {}): {}",
                exit_code(&out.status),
                output_tail(&out)
            ),
            evidence,
        ),
    }
}

/// The suite argv: `run` first (never watch mode), then the
/// help-confirmed shuffle flag, then the forced seed.
fn vitest_suite_cmd(repo_root: &Path, flag: &str, seed: u64) -> Command {
    let mut cmd = Command::new(vitest_bin(repo_root));
    cmd.current_dir(repo_root)
        .arg(VITEST_RUN_ARG)
        .arg(flag)
        .arg(format!("{VITEST_SEED_FLAG}={seed}"));
    cmd
}

/// Bun half of the random-order probe.
pub(crate) fn run_bun(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    run_bun_with(&ProcessInvoker { budget }, repo_root, seed)
}

/// Bun half with the invoker seam exposed for scripted tests.
pub(crate) fn run_bun_with(invoker: &dyn SuiteInvoker, repo_root: &Path, seed: u64) -> ProbeResult {
    let bun_seed = seed % BUN_SEED_MODULUS;
    let evidence = random_order_evidence(
        Runner::Bun,
        MECHANISM_BUN_RANDOM,
        bun_seed,
        bun_repro(bun_seed),
    );
    let help = match bun_help(invoker, repo_root) {
        Ok(help) => help,
        Err(failure) => return ProbeResult::fail(failure, evidence),
    };
    if !(help.contains(BUN_RANDOMIZE_FLAG) && help.contains(BUN_SEED_FLAG)) {
        return ProbeResult::skipped(bun_skip_reason(&help));
    }
    run_bun_suite(invoker, repo_root, seed)
}

/// The installed bun's own help contract (the support probe). Spawn and
/// exit failures degrade to the missing-tool fail, not a guess.
fn bun_help(invoker: &dyn SuiteInvoker, repo_root: &Path) -> Result<String, String> {
    let mut cmd = Command::new("bun");
    cmd.current_dir(repo_root).args(BUN_HELP_ARGS);
    match invoker.invoke(&mut cmd) {
        Err(message) => Err(format!("bun unavailable: {message}")),
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => Err(format!(
            "bun unavailable (bun test --help exit {}): {}",
            exit_code(&out.status),
            output_tail(&out)
        )),
    }
}

/// The skip reason names the exact gap — no flag is invented.
fn bun_skip_reason(help: &str) -> String {
    let missing = if help.contains(BUN_RANDOMIZE_FLAG) {
        BUN_SEED_FLAG
    } else {
        BUN_RANDOMIZE_FLAG
    };
    format!(
        "bun test --help lists no {missing} flag (bun predates v1.2.23 randomize/seed support or \
         the contract changed) — random-order verification skipped, no flag invented"
    )
}

/// The suite run: `--seed` implies and pins the randomize order, and
/// `--randomize` stays explicit so the intent is visible in the argv.
fn run_bun_suite(invoker: &dyn SuiteInvoker, repo_root: &Path, seed: u64) -> ProbeResult {
    let bun_seed = seed % BUN_SEED_MODULUS;
    let evidence = random_order_evidence(
        Runner::Bun,
        MECHANISM_BUN_RANDOM,
        bun_seed,
        bun_repro(bun_seed),
    );
    let mut cmd = Command::new("bun");
    cmd.current_dir(repo_root)
        .arg(BUN_TEST_ARG)
        .arg(BUN_RANDOMIZE_FLAG)
        .arg(format!("--seed={bun_seed}"));
    match invoker.invoke(&mut cmd) {
        Err(message) => ProbeResult::fail(message, evidence),
        Ok(out) if out.status.success() => {
            ProbeResult::pass_with(bun_pass_detail(seed, bun_seed), evidence)
        }
        Ok(out) => ProbeResult::fail(
            format!(
                "suite failed under bun random order (seed {bun_seed}, exit {}): {}",
                exit_code(&out.status),
                output_tail(&out)
            ),
            evidence,
        ),
    }
}

/// The pass detail notes the 32-bit narrowing when it happened.
fn bun_pass_detail(seed: u64, bun_seed: u64) -> String {
    if bun_seed == seed {
        return format!("suite passed in bun random order (seed {bun_seed})");
    }
    format!(
        "suite passed in bun random order (seed {bun_seed}; narrowed from {seed} to bun's 32-bit range)"
    )
}

/// D7 reproduction command: the documented minimal form (a `--seed` run
/// reproduces the randomized order).
fn bun_repro(bun_seed: u64) -> String {
    format!("bun test --seed={bun_seed}")
}

/// Julia half of the random-order probe.
pub(crate) fn run_julia(repo_root: &Path, seed: u64, budget: Duration) -> ProbeResult {
    run_julia_with(&ProcessInvoker { budget }, repo_root, seed)
}

/// Julia half with the invoker seam exposed for scripted tests.
///
/// Stock julia exposes no ordering seed: Pkg.test runs `test/runtests.jl`
/// in definition order and there is no `--shuffle`-style flag, while
/// `Random.seed!` patching would be a custom runner (excluded per the
/// slice). The recorded seed and reproduction command are therefore
/// documentation-only — they reproduce the offline run, not a forced
/// order.
pub(crate) fn run_julia_with(
    invoker: &dyn SuiteInvoker,
    repo_root: &Path,
    seed: u64,
) -> ProbeResult {
    let evidence = random_order_evidence(Runner::Julia, MECHANISM_JULIA_PKG, seed, julia_repro());
    let mut cmd = Command::new("julia");
    cmd.current_dir(repo_root).args(JULIA_TEST_ARGS);
    cmd.env(JULIA_OFFLINE_ENV, "true");
    match invoker.invoke(&mut cmd) {
        Err(message) => ProbeResult::fail(format!("julia unavailable: {message}"), evidence),
        Ok(out) if out.status.success() => {
            ProbeResult::pass_with(julia_pass_detail(seed), evidence)
        }
        Ok(out) => ProbeResult::fail(
            format!(
                "suite failed under Pkg.test (seed {seed} documentation-only, exit {}): {}",
                exit_code(&out.status),
                output_tail(&out)
            ),
            evidence,
        ),
    }
}

/// The pass detail documents the seed as documentation-only (no stock
/// ordering seed).
fn julia_pass_detail(seed: u64) -> String {
    format!(
        "suite passed via offline Pkg.test (stock julia exposes no ordering seed; recorded seed \
         {seed} is documentation-only)"
    )
}

/// D7 reproduction command (documentation-only for julia): the exact
/// offline run, including the env the probe sets.
fn julia_repro() -> String {
    format!("{JULIA_OFFLINE_ENV}=true julia --project=. -e '{JULIA_TEST_EXPR}'")
}
