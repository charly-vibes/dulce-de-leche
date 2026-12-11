//! e2e probe kit — the frozen interface half of the probe contract
//! (add-e2e-probe-contract, DDL-c0a9.6).
//!
//! Purpose: `ddl e2e` probes catch real-use defects — broken fresh-clone
//! quickstarts, order- and full-suite-only failures, advertised-but-
//! unimplemented CLI surface — with honest, Arbiter-consumable results.
//! This module holds the shared types every probe and the runner build on.
//!
//! Responsibilities:
//! - define the interface the design freezes (D2/D4): [`ProbeId`],
//!   [`ProbeKind`], [`ProbeStatus`], [`Applicability`], the [`Probe`]
//!   trait, [`ProbeResult`], [`ProbeEvidence`], and the run-scoped
//!   [`RepoCtx`]
//! - register one module per probe (`src/e2e/<id>.rs`) and re-export it
//!
//! Rationale: statuses are runner-enforced, not probe-honored — a
//! declared-kind probe without a matching `[[e2e.probes]]` entry reports
//! `not-declared` without its run function being invoked, so an undeclared
//! probe structurally cannot pass (EGRP honesty rule). The envelope carries
//! no nulls: optional fields are omitted, never null (D4). Unit tests live
//! in `random_order_test.rs` so this app-role file keeps pretender's
//! budgets (unwrap density, file length) for production code only.

mod random_order;
mod random_order_cargo;
#[cfg(test)]
mod random_order_test;

pub use random_order::RandomOrderProbe;

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

/// Stable probe ids — envelope `probes[].id`, `--only`/`--skip` keys (D2).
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

/// Whether a probe is always evaluated for applicable repos (mandatory,
/// detected from repo evidence per D3) or only when the repo declares it
/// in `[[e2e.probes]]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeKind {
    Mandatory,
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
    Pass,
    Fail,
    NotDeclared,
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
///
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Applicability {
    /// The probe runs; the string names the detected evidence.
    Applies(String),
    /// The probe does not apply; the string is the envelope `detail`
    /// reason (e.g. "no supported test runner").
    NotApplicable(String),
}

/// Run-scoped probe context (D2) — the runner builds one per `ddl e2e
/// run` and passes it to every probe.
///
pub struct RepoCtx {
    /// Repository root the probe operates on.
    pub repo_root: PathBuf,
    /// The forced seed from `--seed <n>` (D7 reproduction), `None` when
    /// the run did not force one and probes draw from OS entropy.
    pub seed: Option<u64>,
}

/// One e2e probe (`src/e2e/<id>.rs`, registered in this module).
///
pub trait Probe {
    fn id(&self) -> ProbeId;
    fn kind(&self) -> ProbeKind;
    /// Default wall-clock budget; `[e2e.budgets]` overrides per id.
    fn default_budget_secs(&self) -> u64;
    fn applies(&self, ctx: &RepoCtx) -> Applicability;
    /// Run within `budget`; returns a result, never panics past the runner
    /// (the runner catches panics → status Fail, detail "probe crashed: …").
    fn run(&self, ctx: &RepoCtx, budget: Duration) -> ProbeResult;
}

/// A probe's verdict: the envelope entry's `status`/`detail` plus the
/// probe-specific evidence fields (D4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeResult {
    pub status: ProbeStatus,
    pub detail: String,
    pub evidence: ProbeEvidence,
}

impl ProbeResult {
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
/// (D4) — `runner`/`mechanism`/`seed`/`seed_reproduction_cmd` are set only
/// by the random-order probe; unset fields are omitted from JSON, never
/// null ("no nulls anywhere inside `data`").
///
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeEvidence {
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
