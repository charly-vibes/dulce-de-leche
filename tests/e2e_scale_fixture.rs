//! Scale probe fixture-failure tests (DDL-c0a9.10): a probe whose
//! declared fixture fails to materialize, or whose measured command
//! fails, reports fail — never pass.

use std::path::PathBuf;
use std::time::Duration;

use dulce_de_leche::dot_ddl::{DeclaredProbe, E2eConfig};
use dulce_de_leche::e2e::{Probe, ProbeStatus, RepoCtx, ScaleProbe};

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
/// Fixture materialization failure → fail naming fixture_cmd.
#[test]
fn failing_fixture_cmd_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let decl = DeclaredProbe::Scale {
        fixture_cmd: "exit 3".to_string(),
        fixture_path: "data/fixture".to_string(),
        run_cmd: "true".to_string(),
        budget_secs: 5,
    };
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(5));
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("fixture_cmd"),
        "detail: {}",
        result.detail
    );
}

/// Missing fixture path after fixture_cmd → fail.
#[test]
fn missing_fixture_path_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let decl = DeclaredProbe::Scale {
        fixture_cmd: "true".to_string(),
        fixture_path: "data/absent".to_string(),
        run_cmd: "true".to_string(),
        budget_secs: 5,
    };
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(5));
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("fixture_path"),
        "detail: {}",
        result.detail
    );
}

/// run_cmd failing within budget → fail (not pass).
#[test]
fn failing_run_cmd_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let decl = DeclaredProbe::Scale {
        fixture_cmd: "mkdir -p data/fixture".to_string(),
        fixture_path: "data/fixture".to_string(),
        run_cmd: "exit 7".to_string(),
        budget_secs: 5,
    };
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ScaleProbe.run(&ctx, Duration::from_secs(5));
    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("run_cmd"),
        "detail: {}",
        result.detail
    );
}
