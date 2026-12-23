//! EGRP gate selftest fixtures + `ddl.repo.gate-fixtures` compliance
//! (DDL-c0a9.14).
//!
//! - Registry completeness: every EGRP fixture family resolves in the
//!   builtin registry and holds BOTH scenarios under the shared harness —
//!   the red repo is caught, the green repo passes (`fail-as-expected`,
//!   never an error finding). The DDL-c0a9.4 families stay registered.
//! - Compliance: a fixture repo with two armed gates — one covered
//!   (`close-evidence`), one without any fixture family (`help-snapshot`)
//!   — gets exactly one Advisory naming the uncovered gate; fully covered
//!   arming (the shipped defaults included) passes.
//! - Cadence: the doctor envelope carries `cadence: "weekly"` on this
//!   check's repo item and on no other item — informational for
//!   harnesses; CI (`just test`) reruns the selftest suite.

mod common;

use assert_cmd::Command;
use dulce_de_leche::diagnostics::{
    RepoGateFixturesCheck, armed_gate_ids, required_families, unfixtured_gates,
};
use dulce_de_leche::gates::{
    GateCommands, SelftestReport, Verdict, builtin_fixture, builtin_fixtures, run_selftest,
};
use genesis::doctor::DoctorCheck;
use genesis::suite_linter::Severity;
use serde_json::Value;
use std::time::Duration;

/// Timeout per test — the doctor CLI runs tool version probes.
const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// The DDL-c0a9.14 fixture families.
const EGRP_FAMILIES: &[&str] = &[
    "egrp-close-evidence",
    "egrp-provenance",
    "egrp-commit-citation",
];

/// The DDL-c0a9.4 fixture families that must stay registered.
const EARLIER_FAMILIES: &[&str] = &["ah-check", "pretender", "spk-lint", "brief-drift"];

/// Run one builtin fixture family alone through the shared harness in a
/// scratch repo.
fn run_family(name: &str) -> SelftestReport {
    let fixture = builtin_fixture(name)
        .unwrap_or_else(|| panic!("{name} must be registered in builtin_fixtures"));
    let repo = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    run_selftest(repo.path(), &[fixture]).unwrap_or_else(|e| panic!("run_selftest({name}): {e}"))
}

/// A repo root (fake `.git` dir — the doctor checks key off a `.git`
/// entry; `GateCommands::for_repo` reads only `.ddl/config.toml`) with a
/// `[gates]` config carrying `entries` (`Some("")` disarms a gate).
fn gates_config_repo(entries: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    std::fs::create_dir_all(dir.path().join(".git")).expect("git dir");
    std::fs::create_dir_all(dir.path().join(".ddl")).expect("ddl dir");
    let mut toml = String::from("[gates]\n");
    for (key, value) in entries {
        toml.push_str(&format!("{key} = \"{value}\"\n"));
    }
    std::fs::write(dir.path().join(".ddl/config.toml"), toml).expect("config write");
    dir
}

/// Run `ddl doctor --json` inside `dir` and return the `data` payload.
fn doctor_json(dir: &std::path::Path) -> Value {
    let mut cmd = Command::cargo_bin("ddl").unwrap_or_else(|e| panic!("cargo bin ddl: {e}"));
    common::clean_git_env(&mut cmd);
    cmd.current_dir(dir);
    cmd.args(["doctor", "--json"]).timeout(CMD_TIMEOUT);
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value =
        serde_json::from_slice(&out).unwrap_or_else(|e| panic!("doctor envelope: {e}"));
    envelope["data"].clone()
}

/// The repo-check item with `check` name.
fn repo_item<'a>(data: &'a Value, check: &str) -> &'a Value {
    data["repo"]["checks"]
        .as_array()
        .unwrap_or_else(|| panic!("repo.checks array"))
        .iter()
        .find(|item| item["check"] == check)
        .unwrap_or_else(|| panic!("{check} must appear in repo.checks"))
}

// ===================== registry completeness =====================

/// Each EGRP family resolves in the builtin registry and holds both
/// scenarios: the gate catches the red repo AND passes the green repo —
/// `fail-as-expected`, never an error finding.
#[test]
fn egrp_families_are_registered_and_hold_red_and_green() {
    for name in EGRP_FAMILIES {
        let report = run_family(name);
        assert_eq!(report.results.len(), 1, "{name}: exactly one verdict");
        let r = &report.results[0];
        assert_eq!(r.gate, *name, "verdict must carry the family name");
        assert_eq!(
            r.verdict,
            Verdict::FailAsExpected,
            "{name} must catch its red repo and pass its green repo: {}",
            r.detail
        );
        assert!(!report.has_errors(), "{name}: both halves held");
    }
}

/// The DDL-c0a9.4 families stay registered alongside the EGRP ones.
#[test]
fn earlier_fixture_families_stay_registered() {
    let names: Vec<&str> = builtin_fixtures().iter().map(|f| f.name()).collect();
    for name in EARLIER_FAMILIES.iter().chain(EGRP_FAMILIES) {
        assert!(
            names.contains(name),
            "{name} must stay registered in builtin_fixtures, got {names:?}"
        );
    }
}

/// Every wired GateCommands field maps to a mapping entry: all seven
/// fields armed yield seven ids and each id resolves in
/// `required_families` (an unmapped armed id would silently escape the
/// compliance check).
#[test]
fn every_wired_gate_field_maps_to_families() {
    let all_armed = GateCommands {
        ah_check: "x".into(),
        pretender_gate: "x".into(),
        spk_lint: "x".into(),
        brief_drift: "x".into(),
        help_snapshot: "x".into(),
        close_evidence: "x".into(),
        commit_citation: "x".into(),
        standard: String::new(),
    };
    let ids = armed_gate_ids(&all_armed);
    assert_eq!(ids.len(), 7, "all seven fields armed -> seven ids: {ids:?}");
    for id in &ids {
        assert!(
            required_families(id).is_some(),
            "armed gate id '{id}' has no fixture-family mapping"
        );
    }
}

/// The shipped default arming is fully covered: adding a managed gate
/// without a fixture family must fail this (and the doctor advisory).
#[test]
fn shipped_default_arming_is_fully_covered() {
    assert!(
        unfixtured_gates(&GateCommands::default()).is_empty(),
        "the shipped default gates must all have fixture families"
    );
}

// ===================== compliance check =====================

/// The assignment's compliance scenario: two armed gates — close-evidence
/// (covered by `egrp-close-evidence` + `egrp-provenance`) and
/// help-snapshot (no fixture family at all). Exactly one Advisory, naming
/// the uncovered gate and never the covered one.
#[test]
fn two_armed_gates_advisory_names_the_uncovered_one() {
    let dir = gates_config_repo(&[
        ("ah_check", ""),
        ("pretender_gate", ""),
        ("spk_lint", ""),
        ("commit_citation", ""),
        ("close_evidence", "ddl gates close-evidence --staged"),
        ("help_snapshot", "ddl gates help-snapshot"),
    ]);
    let findings = RepoGateFixturesCheck
        .run(dir.path())
        .unwrap_or_else(|e| panic!("check runs: {e}"));
    assert_eq!(findings.len(), 1, "exactly one advisory");
    assert!(
        matches!(findings[0].severity, Severity::Advisory),
        "missing coverage is advisory, got {:?}",
        findings[0].severity
    );
    let msg = &findings[0].message;
    assert!(
        msg.contains("help-snapshot"),
        "must name the uncovered gate: {msg}"
    );
    assert!(
        !msg.contains("close-evidence"),
        "the covered gate must not be named: {msg}"
    );
    assert!(
        msg.contains("builtin_fixtures"),
        "must point at the registry to extend: {msg}"
    );
}

/// Fully covered arming passes silently: the shipped defaults, and an
/// explicit close-evidence + commit-citation arming.
#[test]
fn covered_arming_passes_the_compliance_check() {
    let bare = gates_config_repo(&[]);
    let findings = RepoGateFixturesCheck
        .run(bare.path())
        .unwrap_or_else(|e| panic!("check runs: {e}"));
    assert!(
        findings.is_empty(),
        "default arming is covered: {findings:?}"
    );

    let two = gates_config_repo(&[
        ("ah_check", ""),
        ("pretender_gate", ""),
        ("spk_lint", ""),
        ("close_evidence", "ddl gates close-evidence --staged"),
        ("commit_citation", "ddl gates commit-citation {1}"),
    ]);
    let findings = RepoGateFixturesCheck
        .run(two.path())
        .unwrap_or_else(|e| panic!("check runs: {e}"));
    assert!(findings.is_empty(), "covered arming passes: {findings:?}");
}

// ===================== doctor envelope: cadence =====================

/// The doctor envelope carries `cadence: "weekly"` on the gate-fixtures
/// repo item, on no other repo item, and never on a tool diagnostic.
#[test]
fn doctor_envelope_marks_the_gate_fixture_check_weekly() {
    let dir = gates_config_repo(&[]);
    let data = &doctor_json(dir.path());
    let item = repo_item(data, "ddl.repo.gate-fixtures");
    assert_eq!(
        item["cadence"],
        serde_json::json!("weekly"),
        "gate-fixtures check advertises its weekly cadence: {item}"
    );
    let others = data["repo"]["checks"]
        .as_array()
        .expect("repo.checks array")
        .iter()
        .filter(|c| c["check"] != "ddl.repo.gate-fixtures")
        .filter(|c| c.get("cadence").is_some())
        .count();
    assert_eq!(others, 0, "no other repo check carries a cadence");
    for item in data["diagnostics"].as_array().expect("diagnostics array") {
        assert!(
            item.get("cadence").is_none(),
            "tool diagnostics never carry a cadence: {item}"
        );
    }
}

/// An armed gate without a fixture family renders as a warn-level repo
/// item (published genesis 0.17.0 maps Severity::Advisory → "warn";
/// "pass" after DDL-c0a9.22) naming the gate — with the weekly cadence
/// still attached.
#[test]
fn doctor_warns_when_an_armed_gate_has_no_fixture() {
    let dir = gates_config_repo(&[
        ("ah_check", ""),
        ("pretender_gate", ""),
        ("spk_lint", ""),
        ("commit_citation", ""),
        ("help_snapshot", "ddl gates help-snapshot"),
    ]);
    let data = &doctor_json(dir.path());
    let item = repo_item(data, "ddl.repo.gate-fixtures");
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(
        item["level"],
        serde_json::json!("pass"),
        "advisory item: {item}"
    );
    let detail = item["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("help-snapshot"), "names the gate: {detail}");
    assert_eq!(
        item["cadence"],
        serde_json::json!("weekly"),
        "cadence rides the finding too"
    );
}
