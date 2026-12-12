//! random-order runners (vitest/bun/julia) unit tests (DDL-c0a9.17).
//!
//! Purpose: the vitest/bun/julia invocation + verdict mapping through the
//! scripted [`SuiteInvoker`] seam — no real runner binary is needed, so
//! the suite stays green on hosts without vitest, bun, or julia: the
//! missing-tool and missing-contract paths assert the honest verdicts.
//! (The detection matrix lives in `random_order_test.rs` with slice 1's
//! detection tests.) Helpers panic instead of using
//! `.unwrap()`/`.expect(` (pretender counts both).

use super::random_order_runners::*;
use crate::e2e::ProbeStatus;
use std::cell::RefCell;
use std::process::Command;

const SEED: u64 = 424_242;

/// Test helper: a temp dir, panicking on failure.
fn temp_dir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(error) => panic!("fixture tempdir failed: {error}"),
    }
}

/// Test helper: write a fixture file (creating parents), panicking with
/// the path on failure.
fn write(path: &std::path::Path, contents: &str) {
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        panic!("fixture dir {parent:?} failed: {error}");
    }
    if let Err(error) = std::fs::write(path, contents) {
        panic!("fixture write {path:?} failed: {error}");
    }
}

/// A canned child result: code 0 passes, anything else fails; `text`
/// feeds the output tail the verdict details quote.
#[cfg(unix)]
fn output(code: i32, text: &str) -> std::process::Output {
    std::process::Output {
        status: std::os::unix::process::ExitStatusExt::from_raw(code << 8),
        stdout: text.as_bytes().to_vec(),
        stderr: Vec::new(),
    }
}

/// Scripted passing child run.
#[cfg(unix)]
fn pass(text: &str) -> Result<std::process::Output, String> {
    Ok(output(0, text))
}

/// Scripted failing child run.
#[cfg(unix)]
fn fail_out(code: i32, text: &str) -> Result<std::process::Output, String> {
    Ok(output(code, text))
}

/// One recorded invocation: argv plus the explicit envs (julia's offline
/// env is part of the invocation contract).
#[cfg(unix)]
struct Call {
    argv: Vec<String>,
    envs: Vec<(String, String)>,
}

/// Scripted child runs: each `invoke` consumes the next scripted reply
/// in order and records the invoked argv + envs for the assertions.
#[cfg(unix)]
struct FakeInvoker {
    replies: RefCell<Vec<Result<std::process::Output, String>>>,
    calls: RefCell<Vec<Call>>,
}

#[cfg(unix)]
impl SuiteInvoker for FakeInvoker {
    fn invoke(&self, cmd: &mut Command) -> Result<std::process::Output, String> {
        let argv = std::iter::once(cmd.get_program().to_string_lossy().to_string())
            .chain(cmd.get_args().map(|arg| arg.to_string_lossy().to_string()))
            .collect();
        let envs = cmd
            .get_envs()
            .filter_map(|(key, value)| {
                value.map(|value| {
                    (
                        key.to_string_lossy().to_string(),
                        value.to_string_lossy().to_string(),
                    )
                })
            })
            .collect();
        self.calls.borrow_mut().push(Call { argv, envs });
        if self.replies.borrow().is_empty() {
            panic!("fake invoker ran dry: scripted replies exhausted");
        }
        self.replies.borrow_mut().remove(0)
    }
}

/// A fake invoker with the scripted replies, consumed in order.
#[cfg(unix)]
fn fake(replies: Vec<Result<std::process::Output, String>>) -> FakeInvoker {
    FakeInvoker {
        replies: RefCell::new(replies),
        calls: RefCell::new(Vec::new()),
    }
}
#[test]
fn vitest_support_reads_the_help_contract() {
    let modern = "  --sequence.shuffle [boolean]  \n  --sequence.seed=1000 [number]\n";
    let support = vitest_support(modern);
    assert_eq!(support.shuffle, Some("--sequence.shuffle"));
    assert!(
        support.seed,
        "the seed option is the recorded-seed contract"
    );
    let alias = "  --shuffle  shuffle the files\n";
    let support = vitest_support(alias);
    assert_eq!(
        support.shuffle,
        Some("--shuffle"),
        "the shorthand is the fallback"
    );
    assert!(!support.seed);
    assert_eq!(
        vitest_support("usage: vitest [--run]").shuffle,
        None,
        "no invented flags"
    );
}

#[test]
fn random_order_probe_vitest_records_seed() {
    let dir = temp_dir();
    write(&dir.path().join("node_modules/.bin/vitest"), "#!/bin/sh\n");
    let invoker = fake(vec![
        pass("--sequence.shuffle [boolean]\n--sequence.seed=1000 [number]\n"),
        pass("Test Files  1 passed (1)\n"),
    ]);
    let result = run_vitest_with(&invoker, dir.path(), SEED);
    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert_eq!(result.evidence.runner.as_deref(), Some("vitest"));
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some(MECHANISM_VITEST_RANDOM)
    );
    assert_eq!(result.evidence.seed, Some(SEED));
    assert_eq!(
        result.evidence.seed_reproduction_cmd.as_deref(),
        Some("node_modules/.bin/vitest run --sequence.shuffle --sequence.seed=424242")
    );
    let calls = invoker.calls.borrow();
    assert_eq!(calls.len(), 2, "help probe, then the suite run");
    assert_eq!(
        calls[1].argv[1..],
        ["run", "--sequence.shuffle", "--sequence.seed=424242"]
    );
    assert_eq!(
        result.detail,
        "suite passed in vitest random order (seed 424242; shuffle via --sequence.shuffle)"
    );
}

#[test]
fn vitest_maps_a_failing_suite_to_fail() {
    let dir = temp_dir();
    write(&dir.path().join("node_modules/.bin/vitest"), "#!/bin/sh\n");
    let invoker = fake(vec![
        pass("--sequence.shuffle [boolean]\n--sequence.seed=1000 [number]\n"),
        fail_out(1, "FAIL  src/a.test.ts > alpha\n"),
    ]);
    let result = run_vitest_with(&invoker, dir.path(), SEED);
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("exit 1"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("alpha"),
        "the tail names the failure"
    );
    assert_eq!(result.evidence.seed, Some(SEED));
}

#[test]
fn vitest_fails_closed_when_help_lists_no_shuffle() {
    let dir = temp_dir();
    write(&dir.path().join("node_modules/.bin/vitest"), "#!/bin/sh\n");
    let invoker = fake(vec![pass("usage: vitest [--run] [--coverage]\n")]);
    let result = run_vitest_with(&invoker, dir.path(), SEED);
    assert_eq!(result.status, ProbeStatus::Fail);
    assert_eq!(result.detail, VITEST_SHUFFLE_REMEDIATION);
    assert_eq!(
        invoker.calls.borrow().len(),
        1,
        "no suite run without shuffle support"
    );
}

#[test]
fn vitest_fails_closed_without_a_local_binary() {
    let dir = temp_dir();
    let invoker = fake(vec![]);
    let result = run_vitest_with(&invoker, dir.path(), SEED);
    assert_eq!(result.status, ProbeStatus::Fail);
    assert_eq!(result.detail, VITEST_BINARY_REMEDIATION);
    assert!(
        invoker.calls.borrow().is_empty(),
        "nothing runs without the binary"
    );
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some(MECHANISM_VITEST_RANDOM)
    );
}

#[test]
fn random_order_probe_bun_records_the_masked_seed() {
    let invoker = fake(vec![
        pass("--randomize  Run tests in a random order\n--seed=<seed>  Specify a seed\n"),
        pass(" 4 pass\n --seed=4294967295\n"),
    ]);
    let result = run_bun_with(&invoker, temp_dir().path(), u64::MAX);
    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some(MECHANISM_BUN_RANDOM)
    );
    assert_eq!(result.evidence.runner.as_deref(), Some("bun"));
    assert_eq!(
        result.evidence.seed,
        Some(4_294_967_295),
        "bun narrows seeds to 32-bit"
    );
    assert_eq!(
        result.evidence.seed_reproduction_cmd.as_deref(),
        Some("bun test --seed=4294967295")
    );
    let calls = invoker.calls.borrow();
    assert_eq!(
        calls[1].argv,
        ["bun", "test", "--randomize", "--seed=4294967295"]
    );
    assert!(
        result.detail.contains("4294967295"),
        "detail: {}",
        result.detail
    );
}

#[test]
fn bun_skips_when_help_lacks_the_randomize_contract() {
    let invoker = fake(vec![pass("usage: bun test [flags] [...files]\n")]);
    let result = run_bun_with(&invoker, temp_dir().path(), SEED);
    assert_eq!(
        result.status,
        ProbeStatus::Skipped,
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("--randomize"),
        "the reason names the gap"
    );
    assert_eq!(
        invoker.calls.borrow().len(),
        1,
        "no suite run without the contract"
    );
    let invoker = fake(vec![pass("--randomize  Run tests in a random order\n")]);
    let result = run_bun_with(&invoker, temp_dir().path(), SEED);
    assert_eq!(
        result.status,
        ProbeStatus::Skipped,
        "seed support is part of the contract: {}",
        result.detail
    );
    assert!(result.detail.contains("--seed"), "the reason names the gap");
}

#[test]
fn bun_fails_when_bun_is_unavailable() {
    let invoker = fake(vec![
        Err("spawn bun: No such file or directory".to_string()),
    ]);
    let result = run_bun_with(&invoker, temp_dir().path(), SEED);
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("bun unavailable"),
        "detail: {}",
        result.detail
    );
}

#[test]
fn julia_probe_verdicts_a_plain_offline_pkg_test() {
    let invoker = fake(vec![pass("Test Summary: |     Pass  All\n")]);
    let result = run_julia_with(&invoker, temp_dir().path(), SEED);
    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert_eq!(result.evidence.runner.as_deref(), Some("julia"));
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some(MECHANISM_JULIA_PKG)
    );
    assert_eq!(
        result.evidence.seed,
        Some(SEED),
        "the seed is recorded even though it is documentation-only"
    );
    assert_eq!(
        result.evidence.seed_reproduction_cmd.as_deref(),
        Some("JULIA_PKG_OFFLINE=true julia --project=. -e 'using Pkg; Pkg.test()'")
    );
    let calls = invoker.calls.borrow();
    assert_eq!(
        calls.len(),
        1,
        "no help probe: plain Pkg.test is the documented contract"
    );
    assert_eq!(
        calls[0].argv,
        ["julia", "--project=.", "-e", "using Pkg; Pkg.test()"]
    );
    assert_eq!(
        calls[0].envs,
        vec![("JULIA_PKG_OFFLINE".to_string(), "true".to_string())]
    );
    assert!(
        result.detail.contains("documentation-only"),
        "detail: {}",
        result.detail
    );
}

#[test]
fn julia_maps_a_failing_suite_to_fail() {
    let invoker = fake(vec![fail_out(1, "Test Summary: | Fail  Total  2\n")]);
    let result = run_julia_with(&invoker, temp_dir().path(), SEED);
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("exit 1"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("documentation-only"),
        "detail: {}",
        result.detail
    );
}
