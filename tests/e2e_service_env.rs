//! Service-env probe acceptance tests (DDL-c0a9.19): the declared-only
//! scrubbed env, the hermetic `requires` gate, and the
//! `ddl.repo.service-env` doctor nudge over a fixture repo.

use std::path::PathBuf;
use std::time::Duration;

mod common;

use dulce_de_leche::diagnostics::RepoServiceEnvCheck;
use dulce_de_leche::dot_ddl::{DeclaredProbe, ServiceEnvRunner};
use dulce_de_leche::e2e::{Applicability, Probe, ProbeStatus, RepoCtx, ServiceEnvProbe};
use genesis::doctor::DoctorCheck;
use genesis::suite_linter::Severity;
use serial_test::serial;

fn ctx(repo_root: PathBuf, probes: Vec<DeclaredProbe>) -> RepoCtx {
    RepoCtx {
        repo_root,
        seed: None,
        e2e: dulce_de_leche::dot_ddl::E2eConfig {
            probes,
            ..Default::default()
        },
    }
}

fn service_env(env: &[&str], run_cmd: Option<&str>) -> DeclaredProbe {
    DeclaredProbe::ServiceEnv {
        runner: ServiceEnvRunner::Systemd,
        unit: Some("worker.service".to_string()),
        image: None,
        probe_ids: Vec::new(),
        requires: Vec::new(),
        env: env.iter().map(|s| s.to_string()).collect(),
        run_cmd: run_cmd.map(str::to_string),
    }
}

/// Add `requires` to a declaration (the bare helper keeps ≤2 params).
fn requiring(requires: &[&str], mut decl: DeclaredProbe) -> DeclaredProbe {
    let DeclaredProbe::ServiceEnv { requires: slot, .. } = &mut decl else {
        panic!("requiring() needs a service-env declaration");
    };
    *slot = requires.iter().map(|s| s.to_string()).collect();
    decl
}

/// A fixture repo whose justfile reads `W4_SVC_TOKEN` — the undeclared
/// usage the probe and the nudge must catch.
fn fixture_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("justfile"),
        "check:\n\t@echo {{env_var(\"W4_SVC_TOKEN\")}}\n",
    )
    .unwrap();
    dir
}

/// A git fixture repo (doctor checks scope off the git root).
fn git_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut git = std::process::Command::new("git");
    git.args(["init", "-q"]).current_dir(dir.path());
    common::with_hermetic_git_env(&mut git);
    let out = git.output().expect("spawn git");
    assert!(
        out.status.success(),
        "git init failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// The assignment's detection mechanism: a command failing in the scrubbed
/// env while its output blames an undeclared signal — the fail names var
/// and file, and the evidence records the mechanism.
#[test]
fn undeclared_signal_failure_is_detected_and_named() {
    let dir = fixture_repo();
    let decl = service_env(
        &[],
        Some("if [ -z \"$W4_SVC_TOKEN\" ]; then echo \"W4_SVC_TOKEN is required\" >&2; exit 7; fi"),
    );
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
    assert_eq!(
        result.status,
        ProbeStatus::Fail,
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("W4_SVC_TOKEN"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("justfile"),
        "detail: {}",
        result.detail
    );
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some("service-env-scrubbed")
    );
}

/// A scrubbed-env failure whose output names no undeclared signal stays a
/// fail (it cannot pass — the command did not hold), but the detail says
/// so instead of blaming a specific var.
#[test]
fn silent_failure_in_scrubbed_env_is_generic_fail() {
    let dir = fixture_repo();
    let decl = service_env(&[], Some("exit 3"));
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
    assert_eq!(
        result.status,
        ProbeStatus::Fail,
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("exit code 3"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("names none"),
        "detail: {}",
        result.detail
    );
}

/// A declared signal the parent provides passes through the scrub: the
/// command reads it and holds — declared-only is the contract.
#[test]
#[serial]
fn declared_signal_passes_through_scrub() {
    let dir = fixture_repo();
    let var = "DDL_W4_SVC_PASS_TOKEN";
    unsafe { std::env::set_var(var, "1") };
    let decl = service_env(&[var], Some(&format!("[ -n \"${var}\" ]")));
    let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
    let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
    unsafe { std::env::remove_var(var) };
    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some("service-env-scrubbed")
    );
}

/// The honesty rule: no declaration → not-declared, never a pass.
#[test]
fn undeclared_probe_reports_not_declared() {
    let dir = fixture_repo();
    let ctx = ctx(dir.path().to_path_buf(), vec![]);
    let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
    assert_eq!(result.status, ProbeStatus::NotDeclared);
    assert!(
        result.detail.contains("service-env"),
        "detail: {}",
        result.detail
    );
    assert_eq!(result.evidence.mechanism, None);
}

/// A declaration without run_cmd has nothing to verify: skipped, never a
/// pass.
#[test]
fn missing_run_cmd_skips() {
    let dir = fixture_repo();
    let ctx = ctx(dir.path().to_path_buf(), vec![service_env(&[], None)]);
    let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
    assert_eq!(result.status, ProbeStatus::Skipped);
    assert!(
        result.detail.contains("run_cmd"),
        "detail: {}",
        result.detail
    );
}

/// Hermetic D3 gate, run side: a required binary or env var this
/// environment cannot provide skips the probe with that reason.
#[test]
fn unsatisfied_requires_skip_run() {
    let dir = fixture_repo();
    let cases: [&[&str]; 2] = [&["bin:w4-no-such-binary-xyz"], &["env:W4_NO_SUCH_VAR_XYZ"]];
    for requires in cases {
        let decl = requiring(requires, service_env(&[], Some("true")));
        let ctx = ctx(dir.path().to_path_buf(), vec![decl]);
        let result = ServiceEnvProbe.run(&ctx, Duration::from_secs(10));
        assert_eq!(result.status, ProbeStatus::Skipped);
        assert!(
            result.detail.contains("not on PATH") || result.detail.contains("not set"),
            "detail: {}",
            result.detail
        );
    }
}

/// Hermetic D3 gate, applies side: unsatisfiable → Skips with the reason;
/// satisfiable (a bare entry is a binary) → Applies naming the scrub.
#[test]
fn applies_gates_on_declared_and_requires() {
    let dir = fixture_repo();
    let unrunnable = requiring(
        &["bin:w4-no-such-binary-xyz"],
        service_env(&[], Some("true")),
    );
    let unrunnable_ctx = ctx(dir.path().to_path_buf(), vec![unrunnable]);
    match ServiceEnvProbe.applies(&unrunnable_ctx) {
        Applicability::Skips(reason) => {
            assert!(reason.contains("w4-no-such-binary-xyz"), "reason: {reason}");
        }
        Applicability::Applies(detail) => panic!("expected Skips, got: {detail}"),
    }

    let runnable = requiring(&["sh"], service_env(&["W4_SVC_TOKEN"], Some("true")));
    let runnable_ctx = ctx(dir.path().to_path_buf(), vec![runnable]);
    match ServiceEnvProbe.applies(&runnable_ctx) {
        Applicability::Applies(detail) => {
            assert!(detail.contains("service-env"), "detail: {detail}");
        }
        Applicability::Skips(reason) => panic!("expected Applies, got: {reason}"),
    }

    let undeclared_ctx = ctx(dir.path().to_path_buf(), vec![]);
    match ServiceEnvProbe.applies(&undeclared_ctx) {
        Applicability::Skips(reason) => {
            assert!(reason.contains("declared only"), "reason: {reason}");
        }
        Applicability::Applies(detail) => panic!("expected Skips, got: {detail}"),
    }
}

/// The nudge names var + file for one undeclared usage.
#[test]
fn nudge_names_undeclared_var_and_file() {
    let dir = git_repo();
    std::fs::write(
        dir.path().join("justfile"),
        "check:\n\t@echo {{env_var(\"W4_NUDGE_TOKEN\")}}\n",
    )
    .unwrap();
    let findings = RepoServiceEnvCheck.run(dir.path()).expect("check run");
    assert_eq!(findings.len(), 1, "findings: {:?}", findings);
    assert!(matches!(findings[0].severity, Severity::Advisory));
    assert!(
        findings[0].message.contains("W4_NUDGE_TOKEN"),
        "message: {}",
        findings[0].message
    );
    assert!(
        findings[0].message.contains("justfile"),
        "message: {}",
        findings[0].message
    );
}

/// Declared usage is silent: the same fixture with the signal declared in
/// `.ddl/config.toml` emits no finding.
#[test]
fn declared_usage_is_silent() {
    let dir = git_repo();
    std::fs::write(
        dir.path().join("justfile"),
        "check:\n\t@echo {{env_var(\"W4_NUDGE_TOKEN\")}}\n",
    )
    .unwrap();
    let ddl = dir.path().join(".ddl");
    std::fs::create_dir(&ddl).unwrap();
    std::fs::write(
        ddl.join("config.toml"),
        "[[e2e.probes]]\nid = \"service-env\"\nrunner = \"systemd\"\n\
unit = \"worker.service\"\nenv = [\"W4_NUDGE_TOKEN\"]\n",
    )
    .unwrap();
    let findings = RepoServiceEnvCheck.run(dir.path()).expect("check run");
    assert!(findings.is_empty(), "findings: {:?}", findings);
}

/// The nudge caps the named list at five and counts the rest.
#[test]
fn nudge_caps_at_five_signals() {
    let dir = git_repo();
    let mut justfile = String::new();
    for suffix in ["A", "B", "C", "D", "E", "F", "G"] {
        justfile.push_str(&format!(
            "recipe{suffix}:\n\t@echo {{{{env_var(\"W4_CAP_{suffix}\")}}}}\n"
        ));
    }
    std::fs::write(dir.path().join("justfile"), justfile).unwrap();
    let findings = RepoServiceEnvCheck.run(dir.path()).expect("check run");
    assert_eq!(findings.len(), 1);
    let message = &findings[0].message;
    assert!(message.contains("(+2 more)"), "message: {message}");
    let expected = [
        ("A", true),
        ("B", true),
        ("C", true),
        ("D", true),
        ("E", true),
        ("F", false),
        ("G", false),
    ];
    for (suffix, present) in expected {
        assert_eq!(
            message.contains(&format!("W4_CAP_{suffix}")),
            present,
            "W4_CAP_{suffix} presence in message: {message}"
        );
    }
}

/// Outside a git repo the check scopes to nothing (the presence/absence
/// of `ddl.repo.*` items IS the signal, like every repo check).
#[test]
fn non_git_dir_is_skipped() {
    let dir = fixture_repo();
    let findings = RepoServiceEnvCheck.run(dir.path()).expect("check run");
    assert!(findings.is_empty(), "findings: {:?}", findings);
}
