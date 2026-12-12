//! `ddl.repo.gate-fixtures` (DDL-c0a9.14): every armed managed gate must
//! have a registered selftest fixture family.
//!
//! The managed lefthook entries are armed through [`GateCommands`]: a
//! non-empty field arms its lefthook entry, an empty field omits it. This
//! check walks the armed entries ([`armed_gate_ids`]) and verifies each
//! has full fixture coverage in the `ddl gates selftest` registry
//! ([`crate::gates::builtin_fixtures`]) — the DDL-c0a9.4 runner fixtures
//! (`ah-check`, `pretender`, `spk-lint`, `brief-drift`) plus the
//! DDL-c0a9.14 EGRP families (`egrp-close-evidence`, `egrp-provenance`,
//! `egrp-commit-citation`). An armed gate with missing coverage is an
//! Advisory naming the gate: the gate still runs, but nothing proves it
//! still catches its fixture.
//!
//! Cadence: the check is "weekly" — carried as `cadence` on the doctor
//! envelope's `data.repo.checks[]` item for harnesses. Nothing in ddl is
//! time-based (no scheduler): CI (`just test`) reruns the selftest suite
//! the check measures, and the doctor never reads a clock.

use std::path::Path;

use genesis::doctor::DoctorCheck;
use genesis::suite_linter::{LintResult, Severity};

use super::find_git_root;
use crate::gates::{GateCommands, builtin_fixture};

/// The doctor check name — the only repo check advertising a `cadence`
/// ("weekly") in the doctor envelope (DDL-c0a9.14).
pub const GATE_FIXTURES_CHECK: &str = "ddl.repo.gate-fixtures";

/// Managed gate id → the selftest fixture families that must be
/// registered for it (the compliance mapping). `None` = an armed gate id
/// with no fixture family at all — itself a compliance finding.
///
/// `close-evidence` requires BOTH its families: the gate's staged scan
/// carries the close verdicts (`egrp-close-evidence`) AND the new-bug
/// provenance family (`egrp-provenance`) over the same diff, so partial
/// registry coverage is still a finding. `help-snapshot` (opt-in since
/// DDL-c0a9.18) maps to an empty list: no fixture family exists yet, so
/// arming it is the compliance finding.
pub fn required_families(gate: &str) -> Option<&'static [&'static str]> {
    match gate {
        "ah-check" => Some(&["ah-check"]),
        "pretender" => Some(&["pretender"]),
        "spk-lint" => Some(&["spk-lint"]),
        "brief-drift" => Some(&["brief-drift"]),
        "close-evidence" => Some(&["egrp-close-evidence", "egrp-provenance"]),
        "commit-citation" => Some(&["egrp-commit-citation"]),
        "help-snapshot" => Some(&[]),
        _ => None,
    }
}

/// Armed managed gate ids, in managed-block wire order: one id per
/// non-empty [`GateCommands`] field. An empty field omits its lefthook
/// entry — the documented opt-out.
pub fn armed_gate_ids(commands: &GateCommands) -> Vec<&'static str> {
    let armed = [
        (!commands.ah_check.is_empty()).then_some("ah-check"),
        (!commands.pretender_gate.is_empty()).then_some("pretender"),
        (!commands.spk_lint.is_empty()).then_some("spk-lint"),
        (!commands.close_evidence.is_empty()).then_some("close-evidence"),
        (!commands.brief_drift.is_empty()).then_some("brief-drift"),
        (!commands.help_snapshot.is_empty()).then_some("help-snapshot"),
        (!commands.commit_citation.is_empty()).then_some("commit-citation"),
    ];
    armed.into_iter().flatten().collect()
}

/// Armed managed gates without full fixture coverage (the compliance
/// finding set): a gate lands here when it has no mapping entry at all,
/// or when a required fixture family is missing from the selftest
/// registry.
pub fn unfixtured_gates(commands: &GateCommands) -> Vec<&'static str> {
    armed_gate_ids(commands)
        .into_iter()
        .filter(|gate| is_unfixtured(gate))
        .collect()
}

/// True when `gate`'s fixture coverage is incomplete: unmapped, no
/// fixture family at all, or a listed family absent from
/// [`builtin_fixture`].
fn is_unfixtured(gate: &str) -> bool {
    match required_families(gate) {
        None => true,
        Some([]) => true,
        Some(families) => families
            .iter()
            .any(|family| builtin_fixture(family).is_none()),
    }
}

/// The advisory line: names every armed gate whose fixture coverage is
/// incomplete and where to register the missing family. Advisory by
/// design (renders "warn" on published genesis 0.17.0, "pass" after
/// DDL-c0a9.22) — the gate runs; only its proof is missing.
fn compliance_finding(gates: &[&str]) -> String {
    format!(
        "armed managed gate(s) without a selftest fixture family: {} — \
         `ddl gates selftest` cannot prove them; add a SelftestFixture to \
         src/gates/selftest and register it in builtin_fixtures",
        gates.join(", ")
    )
}

/// The DDL-c0a9.14 compliance check: armed managed gates must have a
/// registered selftest fixture family. Skipped outside a git repo (same
/// rule as every `ddl.repo.*` check).
pub struct RepoGateFixturesCheck;

impl DoctorCheck for RepoGateFixturesCheck {
    fn name(&self) -> &'static str {
        GATE_FIXTURES_CHECK
    }

    fn description(&self) -> &'static str {
        "Every armed managed gate has a registered selftest fixture family"
    }

    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let missing = unfixtured_gates(&GateCommands::for_repo(&root));
        if missing.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::new(
            compliance_finding(&missing),
            Severity::Advisory,
        )])
    }
}
