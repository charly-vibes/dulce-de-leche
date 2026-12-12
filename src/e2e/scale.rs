//! The `scale` probe (DDL-c0a9.10, add-e2e-probe-contract design D3/D5).
//!
//! Never mandatory: it runs only when the repo declares a
//! `[[e2e.probes]]` entry with `id = "scale"`; absent that entry it
//! reports `not-declared` and never runs (EGRP honesty rule — a probe
//! that did not run cannot pass).
//!
//! Semantics (design D5, spec scenario "declared scale probe parses and
//! runs"): materialize the fixture by running `fixture_cmd` once (the
//! fixture is never cleaned up by the probe), verify `fixture_path`
//! exists, then execute `run_cmd` under `sh -c` in the repo root and
//! compare its wall clock to `budget_secs`. The child always runs to
//! completion — the probe records and reports, it does not kill on
//! exceed.

use std::process::Command;
use std::time::{Duration, Instant};

use crate::dot_ddl::DeclaredProbe;

use super::{Applicability, Probe, ProbeId, ProbeKind, ProbeResult, ProbeStatus, RepoCtx};

/// The scale probe: verifies the repo's declared scale budget on its
/// declared fixture.
pub struct ScaleProbe;

fn format_secs(d: Duration) -> String {
    format!("{:.3}s", d.as_secs_f64())
}

impl Probe for ScaleProbe {
    fn id(&self) -> ProbeId {
        ProbeId::Scale
    }

    fn kind(&self) -> ProbeKind {
        ProbeKind::Declared
    }

    fn default_budget_secs(&self) -> u64 {
        // Unused: the budget comes from the declaration's `budget_secs`.
        600
    }

    fn applies(&self, _ctx: &RepoCtx) -> Applicability {
        Applicability::NotApplicable("declared only — never mandatory".to_string())
    }

    fn run(&self, ctx: &RepoCtx, _budget: Duration) -> ProbeResult {
        let Some(DeclaredProbe::Scale {
            fixture_cmd,
            fixture_path,
            run_cmd,
            budget_secs,
        }) = super::declared_probe(&ctx.e2e, "scale")
        else {
            return undeclared_result();
        };
        if let Some(result) = self.materialize_fixture(ctx, fixture_cmd, fixture_path) {
            return result;
        }
        self.measure_run(ctx, run_cmd, *budget_secs)
    }
}

/// The runner-enforced honesty rule, restated locally: an undeclared
/// declared-kind probe reports `not-declared` with the design's detail.
fn undeclared_result() -> ProbeResult {
    ProbeResult::new(
        ProbeStatus::NotDeclared,
        "no [[e2e.probes]] entry with id \"scale\" in .ddl/config.toml; \
declare it to have the scale budget verified (doctor nudges when scale signals are present)",
    )
}

impl ScaleProbe {
    /// Materialize the fixture (design D-r5: run `fixture_cmd` once, never
    /// cleaned up) and verify `fixture_path` exists. `None` on success.
    fn materialize_fixture(
        &self,
        ctx: &RepoCtx,
        fixture_cmd: &str,
        fixture_path: &str,
    ) -> Option<ProbeResult> {
        let outcome = failed_cmd_result("fixture_cmd", run_shell(ctx, fixture_cmd), None);
        if outcome.is_some() {
            return outcome;
        }
        (!ctx.repo_root.join(fixture_path).exists()).then(|| {
            ProbeResult::new(
                ProbeStatus::Fail,
                format!("fixture_path '{fixture_path}' does not exist after fixture_cmd"),
            )
        })
    }

    /// Measure the declared command; the child runs to completion and the
    /// probe compares wall time (record-and-report, no kill).
    fn measure_run(&self, ctx: &RepoCtx, run_cmd: &str, budget_secs: u64) -> ProbeResult {
        let budget = Duration::from_secs(budget_secs);
        let start = Instant::now();
        let result = run_shell(ctx, run_cmd);
        let measured = start.elapsed();
        if let Some(result) = failed_cmd_result("run_cmd", result, Some(measured)) {
            return result;
        }
        if measured > budget {
            return ProbeResult::new(
                ProbeStatus::Fail,
                format!(
                    "budget exceeded: measured {} > budget_secs {budget_secs}",
                    format_secs(measured)
                ),
            );
        }
        ProbeResult::new(
            ProbeStatus::Pass,
            format!(
                "run_cmd completed in {} (budget_secs {budget_secs})",
                format_secs(measured)
            ),
        )
    }
}

/// A non-success command outcome (non-zero exit or spawn failure) is a
/// fail carrying the exit code, the optional measured time, and the
/// declared-command label.
fn failed_cmd_result(
    label: &str,
    result: std::io::Result<std::process::ExitStatus>,
    measured: Option<Duration>,
) -> Option<ProbeResult> {
    match result {
        Ok(status) if !status.success() => Some(ProbeResult::new(
            ProbeStatus::Fail,
            format!(
                "{label} failed (exit code {}){}",
                status.code().unwrap_or(-1),
                measured
                    .map(|m| format!(" after {}", format_secs(m)))
                    .unwrap_or_default(),
            ),
        )),
        Err(err) => Some(ProbeResult::new(
            ProbeStatus::Fail,
            format!("{label} could not be spawned: {err}"),
        )),
        _ => None,
    }
}

/// Run a declared command under `sh -c` in the repo root (same shell
/// discipline as the gates runner). Output is not captured; the probe
/// reports exit codes, not streams.
fn run_shell(ctx: &RepoCtx, cmd: &str) -> std::io::Result<std::process::ExitStatus> {
    Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(&ctx.repo_root)
        .status()
}
