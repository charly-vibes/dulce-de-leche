//! The ddl e2e probe kit (add-e2e-probe-contract, design D2).
//!
//! Probes implement one trait; the runner (a later slice, DDL-c0a9.16)
//! owns discovery, budgets, statuses, and the JSON envelope. This module
//! defines the shared interface: probe ids, kinds, statuses, applicability,
//! and the per-probe result shape.
//!
//! Honesty rule (design D2, EGRP Q8): for a `ProbeKind::Declared` probe
//! with no matching `[[e2e.probes]]` entry the runner reports
//! [`ProbeStatus::NotDeclared`] and never calls `run` — an undeclared
//! probe cannot structurally reach `Pass`.

pub mod freshclone;
pub mod scale;

pub use scale::ScaleProbe;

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

/// Whether a probe is mandatory or declared-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeKind {
    /// Always evaluated; detection decides applies vs skipped.
    Mandatory,
    /// Only when declared; otherwise `NotDeclared` — never `Pass`
    /// (design D2 honesty rule).
    Declared,
}

/// Runner-enforced probe status (design D2).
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

/// Whether and why a probe applies to this repo (design D3).
#[derive(Debug, Clone)]
pub enum Applicability {
    /// The probe applies; the string is the evidence for applying.
    Applies(String),
    /// The probe does not apply; the string is the skip reason.
    NotApplicable(String),
}

/// Evidence a probe records for its result (design D2). Optional fields
/// are omitted, never null, in the JSON envelope.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbeEvidence {
    /// Per-step records (fresh-clone only).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub steps: Vec<serde_json::Value>,
    /// Random-order runner name (random-order only).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub runner: Option<String>,
    /// Random-order shuffle mechanism (random-order only).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub mechanism: Option<String>,
    /// Random-order seed (random-order only).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub seed: Option<u64>,
    /// Exact command to reproduce the random-order failure.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub seed_reproduction_cmd: Option<String>,
}

/// One probe's result: status plus human-readable detail and evidence.
#[derive(Debug, Clone)]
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
}

/// Context a probe runs against (design D2 — the slice-1 subset: repo
/// root and the parsed `[e2e]` config).
pub struct RepoCtx {
    /// The repo root (probes read the checkout; artifacts go to `.ddl/`).
    pub repo_root: PathBuf,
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
