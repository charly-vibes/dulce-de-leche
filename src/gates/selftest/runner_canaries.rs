//! Runner canary adapters for the remaining supported runners
//! (DDL-c0a9.15): bun test, vitest, julia `Pkg.test()`, and `just`.
//!
//! Each adapter mirrors the DDL-c0a9.5 structure ([`super::canaries`]):
//! stage a minimal known-failing project in the harness's scratch dir in
//! the runner's own idiom, run the runner's real command there, and
//! classify with the shared verdict rule — non-zero exit proves the
//! runner ([`Verdict::FailAsExpected`]), exit 0 means a swallowed failure
//! ([`Verdict::Error`]), spawn failure is [`Verdict::Unproven`]. Every
//! cache/write location is pinned into the scratch dir and the runs are
//! offline.
//!
//! Probe discipline follows the slice-1 adapters: exit codes alone lie
//! (a missing module or a compile error also exits non-zero), so each
//! adapter probes every binary it needs before trusting a non-zero exit,
//! and an absent tool short-circuits the run to UNPROVEN — skipped, not
//! failed.

use std::path::Path;

use super::{FixtureOutcome, SelftestFixture, gate_outcome, harness_unproven, spawn_captured};

/// `canary-vitest`: a scratch dir whose only vitest test file fails —
/// `vitest run --reporter=basic` must exit non-zero.
///
/// The probe is npx-free: a global `vitest` binary on PATH. `npx vitest`
/// would resolve-or-install over the network, which the offline
/// discipline forbids; a project-local `node_modules/.bin/vitest` cannot
/// be staged offline either (the scratch dir is fresh), so a host without
/// a global vitest simply reports UNPROVEN. The scratch `node_modules`
/// dir is created empty so vitest's cache (`.vite` under `node_modules`)
/// stays contained.
pub struct VitestCanary;

/// The scratch-local failing vitest test file (`test`/`expect` are
/// vitest globals — no imports, nothing to resolve).
const CANARY_VITEST_FILE: &str = r#"test("ddl canary must fail", () => { expect(1).toBe(2); });
"#;

impl SelftestFixture for VitestCanary {
    fn name(&self) -> &'static str {
        "canary-vitest"
    }

    fn backing_tool(&self) -> &'static str {
        "vitest"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("vitest").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_failing_vitest_file(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "vitest", &["run", "--reporter=basic"], &[]);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`vitest run --reporter=basic`", res, caught)
    }
}

/// Stage the always-failing vitest test file plus the contained-cache
/// `node_modules` dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_failing_vitest_file(tmp: &Path) -> Option<String> {
    if let Err(e) = std::fs::create_dir_all(tmp.join("node_modules")) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(tmp.join("canary_ddl.test.js"), CANARY_VITEST_FILE) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// `canary-bun`: a scratch dir whose only bun test file fails —
/// `bun test` must exit non-zero.
///
/// `BUN_INSTALL_CACHE_DIR` pins bun's package cache into the scratch dir;
/// a bare `bun test` on an import-free file never touches the network.
pub struct BunCanary;

/// The scratch-local failing bun test file (bun exposes `test`/`expect`
/// as globals in `*.test.js`).
const CANARY_BUN_FILE: &str = r#"test("ddl canary must fail", () => { expect(1).toBe(2); });
"#;

impl SelftestFixture for BunCanary {
    fn name(&self) -> &'static str {
        "canary-bun"
    }

    fn backing_tool(&self) -> &'static str {
        "bun"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("bun").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_failing_bun_file(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let env = [(
            "BUN_INSTALL_CACHE_DIR",
            tmp.join(".bun-cache").to_string_lossy().into_owned(),
        )];
        let res = spawn_captured(tmp, "bun", &["test"], &env);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`bun test`", res, caught)
    }
}

/// Stage the always-failing bun test file.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_failing_bun_file(tmp: &Path) -> Option<String> {
    if let Err(e) = std::fs::write(tmp.join("canary_ddl.test.js"), CANARY_BUN_FILE) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// `canary-julia`: a minimal julia package whose only test fails —
/// `julia --project=<scratch> -e 'using Pkg; Pkg.test()'` must exit
/// non-zero.
///
/// The fixture is a zero-dependency package (name/uuid/version plus a
/// `src/<module>.jl` — without it the test env fails to precompile, and
/// that non-zero exit must never be mistaken for a caught test). Writes
/// are pinned: `JULIA_PKG_OFFLINE=true` forbids network (no deps, so no
/// registry access) and `JULIA_DEPOT_DIR` redirects the depot into the
/// scratch dir.
pub struct JuliaCanary;

/// The scratch-local zero-dependency `Project.toml`.
const CANARY_JULIA_PROJECT: &str = r#"name = "ddl-canary"
uuid = "6b1b2a34-5c0d-4e21-9f7a-3d1c8b0a2e4f"
version = "0.0.0"
"#;

/// The scratch-local package module (Pkg.test precompiles it).
const CANARY_JULIA_MODULE: &str = "module DdlCanary\n\nend\n";

/// The scratch-local failing `test/runtests.jl`.
const CANARY_JULIA_TEST: &str = "using Test\n@test 1 == 2\n";

impl SelftestFixture for JuliaCanary {
    fn name(&self) -> &'static str {
        "canary-julia"
    }

    fn backing_tool(&self) -> &'static str {
        "julia"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("julia").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_failing_julia_package(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let env = [
            ("JULIA_PKG_OFFLINE", "true".to_string()),
            (
                "JULIA_DEPOT_DIR",
                tmp.join(".julia-depot").to_string_lossy().into_owned(),
            ),
        ];
        let args = [
            format!("--project={}", tmp.to_string_lossy()),
            "--startup-file=no".to_string(),
            "-e".to_string(),
            "using Pkg; Pkg.test()".to_string(),
        ];
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let res = spawn_captured(tmp, "julia", &args, &env);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`julia Pkg.test()`", res, caught)
    }
}

/// Stage the always-failing julia package into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_failing_julia_package(tmp: &Path) -> Option<String> {
    for (rel, body) in [
        ("Project.toml", CANARY_JULIA_PROJECT),
        ("src/DdlCanary.jl", CANARY_JULIA_MODULE),
        ("test/runtests.jl", CANARY_JULIA_TEST),
    ] {
        let path = tmp.join(rel);
        if let Some(dir) = path.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            return Some(format!("scratch fixture: {e}"));
        }
        if let Err(e) = std::fs::write(path, body) {
            return Some(format!("scratch fixture: {e}"));
        }
    }
    None
}

/// `canary-just`: a scratch justfile whose default recipe fails —
/// `just --justfile <scratch justfile> default` must exit non-zero.
///
/// `just` reads only the given justfile and runs recipe lines through
/// `sh`; there is nothing to download and nothing is cached, so the run
/// is contained by construction. A recipe that swallows its own failure
/// (a line ending in `|| true`) exits 0 and classifies as an Error
/// finding via the shared verdict rule.
pub struct JustCanary;

/// The scratch-local failing justfile.
const CANARY_JUSTFILE: &str = "default:\n    @sh -c 'exit 1'\n";

impl SelftestFixture for JustCanary {
    fn name(&self) -> &'static str {
        "canary-just"
    }

    fn backing_tool(&self) -> &'static str {
        "just"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("just").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_justfile(tmp, CANARY_JUSTFILE) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "just", &["--justfile", "justfile", "default"], &[]);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`just default`", res, caught)
    }
}

/// Stage a justfile into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_justfile(tmp: &Path, body: &str) -> Option<String> {
    if let Err(e) = std::fs::write(tmp.join("justfile"), body) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// The DDL-c0a9.15 runner canaries: appended to the slice-1 registry
/// ([`super::canaries::builtin_canaries`]), same harness and verdict
/// rule.
pub fn runner_canaries() -> Vec<Box<dyn SelftestFixture>> {
    vec![
        Box::new(VitestCanary),
        Box::new(BunCanary),
        Box::new(JuliaCanary),
        Box::new(JustCanary),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gates::{Verdict, run_selftest};

    /// Run one canary alone through the shared harness in a scratch repo.
    fn run_sole(fixture: Box<dyn SelftestFixture>) -> FixtureOutcome {
        let repo = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let report =
            run_selftest(repo.path(), &[fixture]).unwrap_or_else(|e| panic!("run_selftest: {e}"));
        report.results[0].clone()
    }

    /// A real run must prove the runner (fail-as-expected); a probe miss
    /// must be skipped, not failed (unproven, no Error finding). Both
    /// branches are asserted on the recorded verdict, never tool
    /// presence — the test is honest on hosts with and without the tool.
    #[test]
    fn runner_canaries_run_or_skip_cleanly() {
        for canary in runner_canaries() {
            let probed = canary.tool_present();
            let name = canary.name();
            let r = run_sole(canary);
            let verdict = r.verdict.as_str();
            if probed {
                assert_eq!(verdict, "fail-as-expected", "{}: {}", name, r.detail);
            } else {
                assert_eq!(verdict, "unproven", "{}: {}", name, r.detail);
                assert!(r.detail.contains("not on PATH"), "{}", r.detail);
            }
        }
    }

    /// The registry must expose every DDL-c0a9.15 canary under its
    /// `canary-<runner>` name.
    #[test]
    fn runner_canaries_are_all_registered() {
        let names: Vec<&str> = crate::gates::builtin_canaries()
            .iter()
            .map(|f| f.name())
            .collect();
        for canary in runner_canaries() {
            assert!(
                names.contains(&canary.name()),
                "{} must be registered in builtin_canaries",
                canary.name()
            );
        }
    }

    /// The swallowed-failure case (finanzas-r9n): a justfile whose
    /// default recipe swallows its failure (a line ending in `|| true`)
    /// exits 0 — an Error finding, never a proof. Probe tool presence is
    /// delegated to the real canary: the same runner sits underneath.
    #[test]
    fn just_canary_detects_swallowed_failure() {
        let repo = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
        let report = run_selftest(repo.path(), &[Box::new(SwallowedJust)])
            .unwrap_or_else(|e| panic!("run_selftest: {e}"));
        let r = &report.results[0];
        if r.verdict == Verdict::Unproven {
            assert!(!report.has_errors(), "unproven never fails the run");
            return;
        }
        assert_eq!(r.verdict, Verdict::Error, "{}", r.detail);
        assert!(r.detail.contains("passed the fixture"), "{}", r.detail);
        assert!(report.has_errors(), "the swallowed-failure run must fail");
    }

    /// A justfile whose default recipe swallows its failure (`exit 1`
    /// piped through `|| true` exits 0) — the wrapper variant of
    /// [`JustCanary`] for the red test. Name, backing tool, and tool
    /// probe delegate to the real canary: the same runner sits
    /// underneath the wrapper.
    struct SwallowedJust;

    const SWALLOWED_JUSTFILE: &str = "default:\n    @sh -c 'exit 1' || true\n";

    impl SelftestFixture for SwallowedJust {
        fn name(&self) -> &'static str {
            JustCanary.name()
        }

        fn backing_tool(&self) -> &'static str {
            JustCanary.backing_tool()
        }

        fn tool_present(&self) -> bool {
            JustCanary.tool_present()
        }

        fn run(&self, tmp: &Path) -> FixtureOutcome {
            if let Some(fail) = stage_justfile(tmp, SWALLOWED_JUSTFILE) {
                return harness_unproven(JustCanary.name(), fail);
            }
            let res = spawn_captured(tmp, "just", &["--justfile", "justfile", "default"], &[]);
            let caught = res.as_ref().is_ok_and(|o| !o.status.success());
            gate_outcome(
                JustCanary.name(),
                "the failure-swallowing `just default` recipe",
                res,
                caught,
            )
        }
    }
}
