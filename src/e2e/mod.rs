//! The ddl e2e probe kit (add-e2e-probe-contract, design D2/D4).
//!
//! Probes implement one trait; the runner (a later slice, DDL-c0a9.16)
//! owns discovery, budgets, statuses, and the JSON envelope. This module
//! defines the shared interface: probe ids, kinds, statuses, applicability,
//! and the per-probe result shape, plus one module per probe
//! (`src/e2e/<id>.rs`).
//!
//! Honesty rule (design D2, EGRP Q8): for a `ProbeKind::Declared` probe
//! with no matching `[[e2e.probes]]` entry the runner reports
//! [`ProbeStatus::NotDeclared`] and never calls `run` — an undeclared
//! probe cannot structurally reach `Pass`. The envelope carries no nulls:
//! optional evidence fields are omitted, never null (D4).

pub mod freshclone;
pub(crate) mod freshclone_evidence;
pub mod freshclone_run;
pub mod freshclone_runtime;
pub mod scale;
pub mod service_env;
pub mod surface;

mod random_order;
mod random_order_cargo;
mod random_order_runners;
#[cfg(all(test, unix))]
mod random_order_runners_test;
#[cfg(test)]
mod random_order_test;

pub use freshclone_run::FreshCloneProbe;
pub use random_order::RandomOrderProbe;
pub use scale::ScaleProbe;
pub use service_env::ServiceEnvProbe;

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::dot_ddl::{DeclaredProbe, E2eConfig};

/// Stable probe ids — envelope `probes[].id`, `--only`/`--skip` keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeId {
    FreshClone,
    RandomOrder,
    Surface,
    HelpSnapshot,
    Scale,
    ServiceEnv,
}

impl ProbeId {
    /// The id as it appears in the envelope and in `[[e2e.probes]]` tags.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProbeId::FreshClone => "fresh-clone",
            ProbeId::RandomOrder => "random-order",
            ProbeId::Surface => "surface",
            ProbeId::HelpSnapshot => "help-snapshot",
            ProbeId::Scale => "scale",
            ProbeId::ServiceEnv => "service-env",
        }
    }
}

/// Whether a probe is always evaluated for applicable repos (mandatory,
/// detected from repo evidence per D3) or only when the repo declares it
/// in `[[e2e.probes]]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeKind {
    /// Always evaluated; detection decides applies vs skipped.
    Mandatory,
    /// Only when declared; otherwise `NotDeclared` — never `Pass`
    /// (design D2 honesty rule).
    Declared,
}

/// Runner-enforced probe outcome (D2/D4).
///
/// `NotDeclared` and `Skipped` are structurally distinct from `Pass` —
/// neither ever counts as a verification (EGRP honesty rule: no
/// self-reported passes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeStatus {
    /// The probe ran and held.
    Pass,
    /// The probe ran and found a violation (or the probe crashed).
    Fail,
    /// A declared-kind probe without a matching declaration.
    NotDeclared,
    /// Applicable class but nothing to do; reason recorded in `detail`.
    Skipped,
}

impl ProbeStatus {
    /// Severity rank for worst-status-wins merges (D3: multiple detected
    /// runners produce several runs and the worst status wins).
    pub fn rank(self) -> u8 {
        match self {
            ProbeStatus::Pass => 0,
            ProbeStatus::Skipped => 1,
            ProbeStatus::NotDeclared => 2,
            ProbeStatus::Fail => 3,
        }
    }
}

/// Worst-status-wins merge for probes that run several sub-runs (D3).
pub fn worst_status(a: ProbeStatus, b: ProbeStatus) -> ProbeStatus {
    if a.rank() >= b.rank() { a } else { b }
}

/// Whether and why a probe applies to this repo (D3) — detection is
/// evidence-based off repo files, never off config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applicability {
    /// The probe runs; the string names the detected evidence.
    Applies(String),
    /// The probe does not apply; the string is the envelope `detail`
    /// reason (e.g. "no supported test runner").
    Skips(String),
}

/// Run-scoped probe context (D2) — the runner builds one per `ddl e2e
/// run` and passes it to every probe.
#[derive(Debug, Default)]
pub struct RepoCtx {
    /// The repo root (probes read the checkout; artifacts go to `.ddl/`).
    pub repo_root: PathBuf,
    /// The forced seed from `--seed <n>` (D7 reproduction), `None` when
    /// the run did not force one and probes draw from OS entropy.
    pub seed: Option<u64>,
    /// The parsed `[e2e]` section of `.ddl/config.toml` (defaults when
    /// the section is absent).
    pub e2e: E2eConfig,
}

/// One e2e probe (`src/e2e/<id>.rs`, registered here).
pub trait Probe {
    /// Stable probe id.
    fn id(&self) -> ProbeId;
    /// Mandatory (always evaluated) or declared (declaration required).
    fn kind(&self) -> ProbeKind;
    /// Default wall-clock budget; `[e2e.budgets]` overrides per id.
    fn default_budget_secs(&self) -> u64;
    /// Whether and why the probe applies to this repo (design D3).
    fn applies(&self, ctx: &RepoCtx) -> Applicability;
    /// Run within `budget`; returns a result, never panics past the runner
    /// (the runner catches panics → status Fail, detail "probe crashed: …").
    fn run(&self, ctx: &RepoCtx, budget: Duration) -> ProbeResult;
}

/// A probe's verdict: the envelope entry's `status`/`detail` plus the
/// probe-specific evidence fields (D4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    /// Runner-enforced status.
    pub status: ProbeStatus,
    /// Human-readable outcome; carries measured-vs-budget numbers on a
    /// budget-exceeded fail and the skip/not-declared reason otherwise.
    pub detail: String,
    /// Structured evidence; empty for statuses without evidence.
    pub evidence: ProbeEvidence,
}

impl ProbeResult {
    /// A result without evidence.
    pub fn new(status: ProbeStatus, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
            evidence: ProbeEvidence::default(),
        }
    }

    /// A verified pass with no probe-specific evidence.
    pub fn pass(detail: impl Into<String>) -> Self {
        Self {
            status: ProbeStatus::Pass,
            detail: detail.into(),
            evidence: ProbeEvidence::default(),
        }
    }

    /// A verified pass carrying probe-specific evidence.
    pub fn pass_with(detail: impl Into<String>, evidence: ProbeEvidence) -> Self {
        Self {
            status: ProbeStatus::Pass,
            detail: detail.into(),
            evidence,
        }
    }

    /// A skipped probe: applicable class but nothing to do — the reason is
    /// the detail (D2), never a pass.
    pub fn skipped(detail: impl Into<String>) -> Self {
        Self {
            status: ProbeStatus::Skipped,
            detail: detail.into(),
            evidence: ProbeEvidence::default(),
        }
    }

    /// A failed verification carrying probe-specific evidence.
    pub fn fail(detail: impl Into<String>, evidence: ProbeEvidence) -> Self {
        Self {
            status: ProbeStatus::Fail,
            detail: detail.into(),
            evidence,
        }
    }
}

/// Probe-specific evidence serialized into the envelope `probes[]` entry
/// (D4). `runner`/`seed`/`seed_reproduction_cmd` are set only by the
/// random-order probe; `steps` only by fresh-clone; `mechanism` by
/// random-order and by the service-env probe
/// ("service-env-scrubbed"). Unset fields are omitted from JSON, never
/// null ("no nulls anywhere inside `data`").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeEvidence {
    /// Per-step records (fresh-clone only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<serde_json::Value>,
    /// The suite runner that produced this result ("cargo", "pytest", …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// The randomization mechanism used (D7: "libtest-shuffle-nightly",
    /// "exact-permutation", "pytest-randomly").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanism: Option<String>,
    /// The recorded seed (D7: a number).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// The exact command an engineer pastes to reproduce the run (D7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed_reproduction_cmd: Option<String>,
}

/// The declared probe entry for `id`, if the repo declared one.
///
/// This is the structural gate behind the honesty rule: a declared-kind
/// probe with no entry here must report `NotDeclared` without running.
pub fn declared_probe<'a>(e2e: &'a E2eConfig, id: &str) -> Option<&'a DeclaredProbe> {
    e2e.probes.iter().find(|p| p.id() == id)
}

/// The runner-enforced result for a declared-kind probe: `NotDeclared`
/// with the design's detail line when undeclared, `None` when declared
/// (the caller then runs the probe).
pub fn declared_status(e2e: &E2eConfig, id: &str) -> Option<ProbeResult> {
    if declared_probe(e2e, id).is_some() {
        None
    } else {
        Some(ProbeResult::new(
            ProbeStatus::NotDeclared,
            format!(
                "no [[e2e.probes]] entry with id \"{id}\" in .ddl/config.toml; \
declare it to have the {id} budget verified (doctor nudges when {id} signals are present)"
            ),
        ))
    }
}
