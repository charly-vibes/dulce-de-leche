//! The `service-env` probe (DDL-c0a9.19, add-e2e-probe-contract D3/D5,
//! slice 2 of DDL-c0a9.10).
//!
//! Never mandatory: it runs only when the repo declares a
//! `[[e2e.probes]]` entry with `id = "service-env"`; absent that entry it
//! reports `not-declared` and never runs (EGRP honesty rule — a probe
//! that did not run cannot pass).
//!
//! Semantics: verify the repo's env signals are DECLARED-ONLY. Each
//! declared entry's `run_cmd` (the repo's own test/start command) runs in
//! a scrubbed environment — `env -i` discipline: PATH, HOME, and exactly
//! the declared signals, everything else stripped. A command that fails
//! in the scrubbed env has hit an undeclared required signal — that
//! failure IS the detection (LD_PRELOAD-style read tracing is out of
//! scope by design); when the failure output names a used-but-undeclared
//! signal from the shared scanner, the fail names it with its file.
//! Evidence records mechanism `service-env-scrubbed`; unset evidence
//! fields stay omitted (no nulls, design D4).
//!
//! Runnability (design D3, hermetic detection only): a declared entry's
//! `requires` gate the probe — `bin:<name>` must resolve on PATH,
//! `env:<VAR>` must be set, a bare entry is a binary. An unsatisfiable
//! requirement skips the probe with that reason, never a pass.

use std::process::{Command, Output};
use std::time::Duration;

use crate::dot_ddl::{DeclaredProbe, EnvSignal, ServiceEnvRunner, used_signals};

use super::{
    Applicability, Probe, ProbeEvidence, ProbeId, ProbeKind, ProbeResult, ProbeStatus, RepoCtx,
    worst_status,
};

/// The evidence `mechanism` recorded by every run that executed.
const MECHANISM: &str = "service-env-scrubbed";

/// The service-env probe: verify declared service env signals are
/// declared-only.
pub struct ServiceEnvProbe;

impl Probe for ServiceEnvProbe {
    fn id(&self) -> ProbeId {
        ProbeId::ServiceEnv
    }

    fn kind(&self) -> ProbeKind {
        ProbeKind::Declared
    }

    fn default_budget_secs(&self) -> u64 {
        // Unused: the declared command is record-and-report (like scale);
        // the runner kills on the envelope budget, not the probe.
        600
    }

    fn applies(&self, ctx: &RepoCtx) -> Applicability {
        let Some(decl @ DeclaredProbe::ServiceEnv { runner, env, .. }) = declared(ctx) else {
            return Applicability::Skips("declared only — never mandatory".to_string());
        };
        if let Some(reason) = unrunnable_reason(decl) {
            return Applicability::Skips(reason);
        }
        Applicability::Applies(format!(
            "declared service-env probe (runner {}) with {} declared env signal(s) — \
run_cmd is verified in the scrubbed declared-only env",
            runner_label(*runner),
            env.len()
        ))
    }

    fn run(&self, ctx: &RepoCtx, _budget: Duration) -> ProbeResult {
        let decls: Vec<&DeclaredProbe> = ctx
            .e2e
            .probes
            .iter()
            .filter(|p| p.id() == "service-env")
            .collect();
        let Some(first) = decls.first() else {
            return undeclared_result();
        };
        let mut merged = run_declared(ctx, first);
        for decl in &decls[1..] {
            merged = merge(merged, run_declared(ctx, decl));
        }
        merged
    }
}

/// The runner-enforced honesty rule, restated locally: an undeclared
/// declared-kind probe reports `not-declared` with the design's detail.
fn undeclared_result() -> ProbeResult {
    ProbeResult::new(
        ProbeStatus::NotDeclared,
        "no [[e2e.probes]] entry with id \"service-env\" in .ddl/config.toml; \
declare it to have the service env verified (doctor nudges when env usage signals are undeclared)",
    )
}

/// The first declared service-env entry, if the repo declared one.
fn declared(ctx: &RepoCtx) -> Option<&DeclaredProbe> {
    super::declared_probe(&ctx.e2e, "service-env")
}

/// One declaration's verified scrubbed run (or its skip).
fn run_declared(ctx: &RepoCtx, decl: &DeclaredProbe) -> ProbeResult {
    let DeclaredProbe::ServiceEnv { env, run_cmd, .. } = decl else {
        return undeclared_result();
    };
    if let Some(reason) = unrunnable_reason(decl) {
        return ProbeResult::skipped(reason);
    }
    let Some(run_cmd) = run_cmd.as_deref() else {
        return ProbeResult::skipped(
            "service-env declaration has no run_cmd — add run_cmd so there is \
a command to verify in the scrubbed env",
        );
    };
    scrubbed_run(ctx, env, run_cmd)
}

/// Run `run_cmd` in the scrubbed env and classify the outcome.
fn scrubbed_run(ctx: &RepoCtx, declared_env: &[String], run_cmd: &str) -> ProbeResult {
    let evidence = ProbeEvidence {
        mechanism: Some(MECHANISM.to_string()),
        ..ProbeEvidence::default()
    };
    let mut cmd = Command::new("sh");
    cmd.args(["-c", run_cmd]).current_dir(&ctx.repo_root);
    scrub_env(&mut cmd, declared_env);
    match cmd.output() {
        Err(err) => ProbeResult::fail(format!("run_cmd could not be spawned: {err}"), evidence),
        Ok(output) => classify(ctx, declared_env, output, evidence),
    }
}

/// `env -i` discipline: strip everything, then restore PATH and HOME and
/// pass through exactly the declared signals the parent provides. A
/// declared signal absent from the parent stays absent — declaring is
/// permission, not provision.
fn scrub_env(cmd: &mut Command, declared_env: &[String]) {
    cmd.env_clear();
    for var in ["PATH", "HOME"] {
        if let Some(value) = std::env::var_os(var) {
            cmd.env(var, value);
        }
    }
    for var in declared_env {
        if let Some(value) = std::env::var_os(var) {
            cmd.env(var, value);
        }
    }
}

/// Success is the verdict; a failure in the scrubbed env is an undeclared
/// required signal, classified against the scanner's candidate set.
fn classify(
    ctx: &RepoCtx,
    declared_env: &[String],
    output: Output,
    evidence: ProbeEvidence,
) -> ProbeResult {
    if output.status.success() {
        return ProbeResult::pass_with(
            format!(
                "declared-only env held: run_cmd completed with {} declared signal(s) scrubbed in",
                declared_env.len()
            ),
            evidence,
        );
    }
    failure(ctx, declared_env, &output, evidence)
}

/// Name the used-but-undeclared signals the output blames; a failure that
/// names none stays generic (a declared signal the parent does not
/// provide can also explain it — declaring is permission, not provision).
fn failure(
    ctx: &RepoCtx,
    declared_env: &[String],
    output: &Output,
    evidence: ProbeEvidence,
) -> ProbeResult {
    let code = output.status.code().unwrap_or(-1);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let undeclared: Vec<EnvSignal> = used_signals(&ctx.repo_root)
        .into_iter()
        .filter(|signal| !declared_env.contains(&signal.name))
        .collect();
    let named: Vec<String> = undeclared
        .iter()
        .filter(|signal| text.contains(&signal.name))
        .map(render)
        .collect();
    if !named.is_empty() {
        return ProbeResult::fail(named_message(&named, code), evidence);
    }
    ProbeResult::fail(
        generic_message(undeclared.len(), declared_env.len(), code),
        evidence,
    )
}

/// `NAME (file)` for one env signal.
fn render(signal: &EnvSignal) -> String {
    format!("{} ({})", signal.name, signal.file)
}

fn named_message(named: &[String], code: i32) -> String {
    format!(
        "run_cmd failed (exit code {code}) on undeclared env signal(s): {} — \
declare them in the service-env entry's env list",
        named.join(", ")
    )
}

fn generic_message(undeclared: usize, declared_count: usize, code: i32) -> String {
    format!(
        "run_cmd failed (exit code {code}) in the scrubbed env (PATH, HOME + \
{declared_count} declared signal(s)); the output names none of the \
{undeclared} used-but-undeclared signal(s) — a declared signal the parent \
does not provide may also explain the failure"
    )
}

/// The first unsatisfied `requires` entry, if any (D3 hermetic gate).
fn unrunnable_reason(decl: &DeclaredProbe) -> Option<String> {
    let DeclaredProbe::ServiceEnv { requires, .. } = decl else {
        return None;
    };
    requires.iter().find_map(|req| {
        if let Some(var) = req.strip_prefix("env:") {
            std::env::var_os(var)
                .is_none()
                .then(|| format!("required env var '{var}' is not set in this environment"))
        } else {
            let bin = req.strip_prefix("bin:").unwrap_or(req);
            crate::diagnostics::which(bin)
                .is_none()
                .then(|| format!("required binary '{bin}' is not on PATH in this environment"))
        }
    })
}

fn runner_label(runner: ServiceEnvRunner) -> &'static str {
    match runner {
        ServiceEnvRunner::Systemd => "systemd",
        ServiceEnvRunner::Container => "container",
    }
}

/// Worst-status merge across several declared service-env entries; the
/// executed evidence (mechanism set) outranks a skip's empty evidence.
fn merge(prev: ProbeResult, next: ProbeResult) -> ProbeResult {
    let evidence = if prev.evidence.mechanism.is_some() {
        prev.evidence
    } else {
        next.evidence
    };
    ProbeResult {
        status: worst_status(prev.status, next.status),
        detail: format!("{}; {}", prev.detail, next.detail),
        evidence,
    }
}
