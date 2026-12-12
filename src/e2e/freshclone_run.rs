//! Fresh-clone probe executor (DDL-c0a9.16, slice 2): run the slice-1
//! step plan ([`crate::e2e::freshclone`]) in a clean container with a
//! per-step report — the add-e2e-probe-contract "Fresh-clone probe
//! container contract", EGRP D-slice.
//!
//! The checkout is only ever READ: the repo is cloned via a `file://`
//! URL into a temp dir under a run-time hermetic git env (the
//! tests/common pattern); the extracted steps execute inside a container
//! mounting that clone at `/workspace`, never in the checkout. Runtime
//! resolution is podman → docker (binary on PATH AND reachable); none →
//! `Skips("no container runtime …")` with remediation; empty plan skips.
//!
//! NETWORK LIMITATION (deliberate, per D-slice): every step runs with
//! `--network none` — INCLUDING install steps, which typically need the
//! network (cargo/npm/brew fetch): a quickstart that downloads
//! dependencies fails here where a networked host would succeed.
//!
//! Evidence: `steps[]` (index, title, command, exit_code, duration_ms,
//! output_tail) covers EXECUTED steps only — stop at the first failing
//! step, later steps never run nor appear; unset fields omitted, never
//! null (D4); mechanism `freshclone-<runtime>`; digest in the detail
//! when resolvable; container removed on every exit path (guard). Tests
//! inject a fake [`ContainerRuntime`] via `run_with`/`applies_with` —
//! real docker/podman are never invoked in tests.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use super::{Applicability, Probe, ProbeId, ProbeKind, ProbeResult, RepoCtx};
use crate::e2e::freshclone::{QuickstartStep, StepPlan, extract_quickstart_plan};
use crate::e2e::freshclone_evidence::{freshclone_evidence, step_entry, step_failed, tail_text};
use crate::e2e::freshclone_runtime::{ContainerRuntime, Exec, Start, detect_runtime};
use crate::installer::run_child_captured;

/// Baseline image (design D6); `[e2e] container_image` overrides.
const DEFAULT_IMAGE: &str = "fedora:latest";

/// Default wall-clock budget; `[e2e.budgets] fresh-clone` overrides.
const DEFAULT_BUDGET_SECS: u64 = 1800;

/// D3 skip reason when the extractor finds nothing (empty plan).
const EMPTY_PLAN_REASON: &str = "no install/quickstart steps found in README (empty plan)";

/// No-runtime skip reason (D-slice: skip, never a checkout run).
const NO_RUNTIME_REASON: &str = "no container runtime";

/// No-runtime remediation appended to the skip detail.
const NO_RUNTIME_REMEDIATION: &str = " — install podman or docker; the fresh-clone probe never runs quickstart steps in the developer checkout";

/// The ready-made skip detail for `run_with`'s `None` seam.
const NO_RUNTIME_SKIP_DETAIL: &str = "no container runtime — install podman or docker; the fresh-clone probe never runs quickstart steps in the developer checkout";

/// The ready-made skip detail for a present-but-unreachable engine.
const ENGINE_UNREACHABLE_SKIP: &str = "no container runtime (engine unreachable)";

/// Git env vars stripped from the clone child (tests/common pattern,
/// applied at run time) so hook-exported git state cannot redirect it.
#[rustfmt::skip]
const GIT_ENV_VARS: [&str; 12] = [
    "GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX",
    "GIT_CONFIG_PARAMETERS", "GIT_CONFIG", "GIT_CONFIG_SYSTEM",
    "GIT_NAMESPACE", "GIT_QUARANTINE_PATH",
];

/// The `fresh-clone` probe (mandatory, DDL-c0a9.16): run the extracted
/// README quickstart plan in a clean container, report per step.
pub struct FreshCloneProbe;

impl Probe for FreshCloneProbe {
    fn id(&self) -> ProbeId {
        ProbeId::FreshClone
    }

    fn kind(&self) -> ProbeKind {
        ProbeKind::Mandatory
    }

    fn default_budget_secs(&self) -> u64 {
        DEFAULT_BUDGET_SECS
    }

    /// D3 detection: ≥1 extracted quickstart step AND a usable container
    /// runtime; otherwise the skip reason (empty plan / no runtime).
    fn applies(&self, ctx: &RepoCtx) -> Applicability {
        let runtime = detect_runtime();
        self.applies_with(ctx, runtime.as_ref().map(|rt| rt as &dyn ContainerRuntime))
    }

    fn run(&self, ctx: &RepoCtx, budget: Duration) -> ProbeResult {
        let runtime = detect_runtime();
        self.run_with(
            ctx,
            budget,
            runtime.as_ref().map(|rt| rt as &dyn ContainerRuntime),
        )
    }
}

impl FreshCloneProbe {
    /// Applicability against an injected runtime (test seam; `None` =
    /// no usable runtime, deterministic on any host).
    pub fn applies_with(
        &self,
        ctx: &RepoCtx,
        runtime: Option<&dyn ContainerRuntime>,
    ) -> Applicability {
        let plan = readme_plan(&ctx.repo_root);
        if plan.is_empty() {
            return Applicability::Skips(EMPTY_PLAN_REASON.to_string());
        }
        match runtime {
            Some(rt) if rt.reachable() => Applicability::Applies(format!(
                "{} quickstart step(s) in README; container runtime {}",
                plan.len(),
                rt.name()
            )),
            Some(_) => Applicability::Skips(format!("{NO_RUNTIME_REASON} (engine unreachable)")),
            None => Applicability::Skips(format!("{NO_RUNTIME_REASON}{NO_RUNTIME_REMEDIATION}")),
        }
    }

    /// The probe against an injected runtime (test seam; `None` = the
    /// no-runtime skip path). See the module docs for the contract.
    pub fn run_with(
        &self,
        ctx: &RepoCtx,
        budget: Duration,
        runtime: Option<&dyn ContainerRuntime>,
    ) -> ProbeResult {
        let Some(rt) = runtime else {
            return ProbeResult::skipped(NO_RUNTIME_SKIP_DETAIL);
        };
        if rt.reachable() {
            self.execute(ctx, budget, rt)
        } else {
            ProbeResult::skipped(ENGINE_UNREACHABLE_SKIP)
        }
    }

    /// The probe once a reachable runtime is in hand: clone, extract,
    /// start, and execute the plan.
    fn execute(&self, ctx: &RepoCtx, budget: Duration, rt: &dyn ContainerRuntime) -> ProbeResult {
        let started = Instant::now();
        let mechanism = format!("freshclone-{}", rt.name());
        let (temp, steps) = match clone_plan(ctx, budget, started, &mechanism) {
            Ok(plan) => plan,
            Err(result) => return *result,
        };
        let image = ctx
            .e2e
            .container_image
            .clone()
            .unwrap_or_else(|| DEFAULT_IMAGE.to_string());
        let digest = rt.image_digest(&image);
        let executed = Vec::new();
        let cx = StepLoop {
            runtime: rt,
            image,
            digest,
            mechanism,
            budget,
            started,
            executed,
        };
        run_steps(cx, &steps, &temp.0.join("clone"))
    }
}

/// Per-run execution context: the resolved runtime, image, mechanism,
/// and the run's wall clock.
struct StepLoop<'a> {
    runtime: &'a dyn ContainerRuntime,
    image: String,
    digest: Option<String>,
    mechanism: String,
    budget: Duration,
    started: Instant,
    /// Evidence entries for the steps that ran so far.
    executed: Vec<serde_json::Value>,
}

impl StepLoop<'_> {
    /// Remaining wall clock from the run start.
    fn left(&self) -> Duration {
        self.budget.saturating_sub(self.started.elapsed())
    }
}

/// Clone the checkout into a temp dir (the checkout stays read-only) and
/// extract the plan from the CLONE's README. Early failures — and the
/// empty-plan skip — come back as the ready-made `Err` result.
fn clone_plan(
    ctx: &RepoCtx,
    budget: Duration,
    started: Instant,
    mechanism: &str,
) -> Result<(TempClone, Vec<QuickstartStep>), Box<ProbeResult>> {
    let temp = TempClone::create().map_err(|err| {
        Box::new(ProbeResult::fail(
            format!("temp clone dir failed: {err}"),
            freshclone_evidence(mechanism, Vec::new()),
        ))
    })?;
    let clone_dir = temp.0.join("clone");
    hermetic_clone(&ctx.repo_root, &clone_dir, &temp.0, left(budget, started))
        .map_err(|err| ProbeResult::fail(err, freshclone_evidence(mechanism, Vec::new())))?;
    let StepPlan::Steps(steps) = readme_plan(&clone_dir) else {
        return Err(Box::new(ProbeResult::skipped(EMPTY_PLAN_REASON)));
    };
    Ok((temp, steps))
}

/// Start the container for `cx`, then execute the plan inside it, the
/// removal guard bracketing every exit path.
fn run_steps(cx: StepLoop, steps: &[QuickstartStep], clone_dir: &Path) -> ProbeResult {
    let start = Start {
        image: &cx.image,
        workdir: clone_dir,
        deadline: cx.left(),
    };
    let container = match cx.runtime.start(&start) {
        Ok(id) => id,
        Err(err) => {
            return ProbeResult::fail(
                format!("container start failed ({}): {err}", cx.image),
                freshclone_evidence(&cx.mechanism, Vec::new()),
            );
        }
    };
    let guard = ContainerGuard {
        runtime: cx.runtime,
        id: &container,
    };
    let result = execute_steps(cx, steps, &container);
    drop(guard);
    result
}

/// Execute the plan's steps in order; stop at (and report) the first
/// failing step — later steps never run and never appear.
fn execute_steps(mut cx: StepLoop, steps: &[QuickstartStep], container: &str) -> ProbeResult {
    let total = steps.len();
    for step in steps {
        if let Err(detail) = run_step(&mut cx, total, step, container) {
            let executed = std::mem::take(&mut cx.executed);
            return ProbeResult::fail(detail, freshclone_evidence(&cx.mechanism, executed));
        }
    }
    pass_detail(cx)
}

/// One step: exec with the remaining budget, record its evidence entry;
/// `Err` stops the probe at the first failing step.
fn run_step(
    cx: &mut StepLoop,
    total: usize,
    step: &QuickstartStep,
    container: &str,
) -> Result<(), String> {
    let number = step.index + 1;
    let (deadline, at) = (cx.left(), Instant::now());
    if deadline.is_zero() {
        return Err(format!("budget exhausted before step {number} of {total}"));
    }
    let script = step.commands.join("\n");
    let call = Exec {
        container,
        script: &script,
        deadline,
    };
    let run = cx
        .runtime
        .exec(&call)
        .map_err(|err| format!("step {number} of {total} could not execute: {err}"))?;
    let duration_ms = at.elapsed().as_millis() as u64;
    cx.executed
        .push(step_entry(step, &script, &run, duration_ms));
    if run.exit_code != 0 {
        return Err(step_failed(number, total, run.exit_code, &step.title));
    }
    Ok(())
}

/// The pass verdict: every step green, image and digest named.
fn pass_detail(mut cx: StepLoop) -> ProbeResult {
    let mut detail = format!(
        "all {} quickstart steps passed in {}",
        cx.executed.len(),
        cx.image
    );
    if let Some(digest) = &cx.digest {
        detail.push_str(&format!(" (digest {digest})"));
    }
    let executed = std::mem::take(&mut cx.executed);
    ProbeResult::pass_with(detail, freshclone_evidence(&cx.mechanism, executed))
}

/// A unique temp dir holding the probe clone; removed best-effort on
/// drop — the clone never lives inside the developer checkout.
struct TempClone(PathBuf);

impl TempClone {
    fn create() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir =
            std::env::temp_dir().join(format!("ddl-freshclone-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|err| format!("create: {err}"))?;
        Ok(Self(dir))
    }
}

impl Drop for TempClone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Removes the started container on every exit path (early returns and
/// the first-failing-step return included).
struct ContainerGuard<'a> {
    runtime: &'a dyn ContainerRuntime,
    id: &'a str,
}

impl Drop for ContainerGuard<'_> {
    fn drop(&mut self) {
        self.runtime.remove(self.id);
    }
}

/// Remaining budget from `started`; zero once exhausted.
fn left(budget: Duration, started: Instant) -> Duration {
    budget.saturating_sub(started.elapsed())
}

/// Extract the plan from the repo's README (`README.md`, then `README`);
/// unreadable or absent → [`StepPlan::Empty`].
fn readme_plan(repo_root: &Path) -> StepPlan {
    for name in ["README.md", "README"] {
        if let Ok(text) = std::fs::read_to_string(repo_root.join(name)) {
            return extract_quickstart_plan(&text);
        }
    }
    StepPlan::Empty
}

/// `file://` URL for `path` — forces git's file transport (no local
/// hardlink/copy shortcut).
fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

/// Clone `source` into `dest` with run-time git hygiene (tests/common
/// pattern): hook-exported GIT_* vars stripped and GIT_CONFIG_GLOBAL
/// pointed at an empty stand-in, so the developer's global config
/// (hooks, templates, credential helpers) cannot leak into the clone.
/// Non-success becomes `Err("git clone failed: <tail>")`.
fn hermetic_clone(
    source: &Path,
    dest: &Path,
    temp_root: &Path,
    deadline: Duration,
) -> Result<std::process::Output, String> {
    let standin = temp_root.join("gitconfig");
    std::fs::write(&standin, "").map_err(|err| format!("git clone failed: stand-in: {err}"))?;
    let mut cmd = Command::new("git");
    cmd.arg("clone")
        .arg("--quiet")
        .arg(file_url(source))
        .arg(dest);
    for var in GIT_ENV_VARS {
        cmd.env_remove(var);
    }
    cmd.env("GIT_CONFIG_GLOBAL", &standin);
    let output =
        run_child_captured(&mut cmd, deadline).map_err(|err| format!("git clone failed: {err}"))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!("git clone failed: {}", tail_text(&output)))
    }
}
