//! Scale probe acceptance tests (DDL-c0a9.10): the spec scenarios from
//! openspec/changes/add-e2e-probe-contract (dot-ddl + e2e-probes deltas).

use std::path::PathBuf;
use std::time::Duration;

use dulce_de_leche::dot_ddl::{DdlConfig, DeclaredProbe, E2eConfig};
use dulce_de_leche::e2e::{Probe, ProbeStatus, RepoCtx, ScaleProbe};
use genesis::config::ConfigFile;

fn ctx(repo_root: PathBuf, probes: Vec<DeclaredProbe>) -> RepoCtx {
    RepoCtx {
        repo_root,
        seed: None,
        e2e: E2eConfig {
            probes,
            ..Default::default()
        },
    }
}

fn scale_declaration(budget_secs: u64) -> DeclaredProbe {
    DeclaredProbe::Scale {
        fixture_cmd: "mkdir -p data/fixture".to_string(),
        fixture_path: "data/fixture".to_string(),
        run_cmd: "true".to_string(),
        budget_secs,
    }
}

/// Spec scenario (dot-ddl): declared scale probe parses and runs — pass
/// within budget.
#[test]
fn within_budget_passes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = ctx(dir.path().to_path_buf(), vec![scale_declaration(5)]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(5));
    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("budget_secs 5"),
        "detail: {}",
        result.detail
    );
}

/// Spec scenario: fail with "budget exceeded" past it, measured vs budget
/// in detail.
#[test]
fn exceeding_budget_fails_with_numbers() {
    let dir = tempfile::tempdir().expect("tempdir");
    let decl = DeclaredProbe::Scale {
        fixture_cmd: "mkdir -p data/fixture".to_string(),
        fixture_path: "data/fixture".to_string(),
        run_cmd: "sleep 2".to_string(),
        budget_secs: 1,
    };
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(1));
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("budget exceeded"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("measured"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("budget_secs 1"),
        "detail: {}",
        result.detail
    );
}

/// Honesty rule (e2e-probes spec scenario "undeclared scale probe cannot
/// pass"): absent declaration → `not-declared`, and the probe must not
/// have executed anything (the fixture dir stays absent even though
/// fixture_cmd would create it).
#[test]
fn absent_declaration_is_not_declared_and_never_runs() {
    let dir = tempfile::tempdir().expect("tempdir");
    let ctx = ctx(dir.path().to_path_buf(), vec![]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(5));
    assert_eq!(result.status, ProbeStatus::NotDeclared);
    assert!(
        result.detail.contains("no [[e2e.probes]]"),
        "detail: {}",
        result.detail
    );
    assert_ne!(result.status, ProbeStatus::Pass);
    assert!(
        !dir.path().join("data/fixture").exists(),
        "probe must not execute when undeclared"
    );
}
