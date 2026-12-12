//! e2e probe kit unit tests (DDL-c0a9.8).
//!
//! Purpose: cover the frozen interface types (serde tokens, evidence
//! envelope shape, worst-status merge) and the random-order probe's pure
//! decision logic (detection table, seed-shuffle determinism, terse-list
//! parsing, reproduction commands) without paying pretender's app-role
//! budgets — this `_test`-suffixed file carries the test role, and the
//! helpers panic instead of using `.unwrap()`/`.expect(`. Execution
//! fixtures with real suites live in `tests/e2e_random_order.rs`.

use super::random_order::*;
use super::random_order_cargo::*;
use super::random_order_runners::detect_vitest;
use super::*;
use crate::dot_ddl::E2eConfig;

/// Test helper: write a fixture file (creating parents), panicking with
/// the path on failure.
fn write(path: &std::path::Path, contents: &str) {
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        panic!("fixture dir {parent:?} failed: {error}");
    }
    if let Err(error) = std::fs::write(path, contents) {
        panic!("fixture write {path:?} failed: {error}");
    }
}

/// Test helper: a temp dir, panicking on failure (see `write`).
fn temp_dir() -> tempfile::TempDir {
    match tempfile::tempdir() {
        Ok(dir) => dir,
        Err(error) => panic!("fixture tempdir failed: {error}"),
    }
}

/// Serialize as the envelope would (D4 JSON); empty string on failure so
/// a serialization bug fails the assertion, not the helper.
fn ser<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

#[test]
fn status_serde_matches_envelope_tokens() {
    assert_eq!(ser(&ProbeStatus::Pass), "\"pass\"");
    assert_eq!(ser(&ProbeStatus::Fail), "\"fail\"");
    assert_eq!(ser(&ProbeStatus::NotDeclared), "\"not-declared\"");
    assert_eq!(ser(&ProbeStatus::Skipped), "\"skipped\"");
}

#[test]
fn probe_ids_serialize_as_envelope_keys() {
    assert_eq!(ser(&ProbeId::RandomOrder), "\"random-order\"");
    assert_eq!(ser(&ProbeId::FreshClone), "\"fresh-clone\"");
    assert_eq!(ser(&ProbeId::HelpSnapshot), "\"help-snapshot\"");
    assert_eq!(ser(&ProbeId::ServiceEnv), "\"service-env\"");
}

#[test]
fn evidence_omits_unset_fields_and_never_nulls() {
    let empty = ser(&ProbeEvidence::default());
    assert_eq!(empty, "{}");
    let evidence = ProbeEvidence {
        runner: Some("cargo".to_string()),
        mechanism: Some("exact-permutation".to_string()),
        seed: Some(424_242),
        seed_reproduction_cmd: Some("ddl e2e run --only random-order --seed 424242".to_string()),
        ..Default::default()
    };
    let json = ser(&evidence);
    let seeded = json.contains("\"seed\":424242");
    assert!(seeded, "seed must be a number (D7): {json}");
    let has_repro = json.contains("\"seed_reproduction_cmd\"");
    assert!(has_repro, "repro cmd present: {json}");
    let no_nulls = !json.contains("null");
    assert!(no_nulls, "no nulls inside data (D4): {json}");
}

#[test]
fn worst_status_loses_nothing() {
    assert_eq!(
        worst_status(ProbeStatus::Pass, ProbeStatus::Fail),
        ProbeStatus::Fail
    );
    assert_eq!(
        worst_status(ProbeStatus::Skipped, ProbeStatus::Pass),
        ProbeStatus::Skipped
    );
    assert_eq!(
        worst_status(ProbeStatus::Fail, ProbeStatus::NotDeclared),
        ProbeStatus::Fail
    );
}

#[test]
fn shuffle_reproduces_the_same_permutation_from_the_same_seed() {
    let base: Vec<usize> = (0..32).collect();
    let mut a = base.clone();
    shuffle(&mut a, 424_242);
    let mut b = base.clone();
    shuffle(&mut b, 424_242);
    assert_eq!(a, b, "same seed must give the same order (D7)");
    let mut sorted = a.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, base, "a seed-shuffle is a permutation");
}

#[test]
fn terse_list_keeps_test_lines_only() {
    let text = "order_fixture::tests::alpha: test\norder_fixture::tests::beta: test\n\
                order_fixture::alpha_doctest: doc\nnot-a-test-line\n";
    let parsed = parse_terse_list(text);
    assert_eq!(parsed.len(), 2, "only `: test` lines count: {parsed:?}");
    assert_eq!(parsed[0], "order_fixture::tests::alpha");
    assert_eq!(parsed[1], "order_fixture::tests::beta");
}

#[test]
fn detection_follows_the_design_table() {
    let dir = temp_dir();
    let path = dir.path();
    let none = detect_runners(path);
    assert!(none.is_empty(), "empty repo must detect no runner");
    write(&path.join("Cargo.toml"), "[package]\nname = \"x\"\n");
    assert_eq!(detect_runners(path), vec![Runner::Cargo]);
    write(&path.join("pytest.ini"), "[pytest]\n");
    assert_eq!(detect_runners(path), vec![Runner::Cargo, Runner::Pytest]);
}

#[test]
fn pytest_detection_covers_every_config_site() {
    let sites = [
        ("pytest.ini", "[pytest]\n"),
        ("conftest.py", "\n"),
        ("pyproject.toml", "[project]\n[tool.pytest.ini_options]\n"),
        ("setup.cfg", "[metadata]\n[tool:pytest]\n"),
    ];
    for (file, content) in sites {
        let dir = temp_dir();
        write(&dir.path().join(file), content);
        let detected = detect_runners(dir.path());
        assert_eq!(detected, vec![Runner::Pytest], "via {file}");
    }
}

#[test]
fn pyproject_without_pytest_section_is_not_a_pytest_runner() {
    let dir = temp_dir();
    write(
        &dir.path().join("pyproject.toml"),
        "[project]\nname = \"x\"\n",
    );
    let detected = detect_runners(dir.path());
    assert!(detected.is_empty(), "no pytest section, no runner");
}

#[test]
fn vitest_detection_follows_the_design_table() {
    let dir = temp_dir();
    let path = dir.path();
    assert!(!detect_vitest(path), "an empty repo does not run vitest");
    write(&path.join("node_modules/.bin/vitest"), "#!/bin/sh\n");
    assert!(
        detect_vitest(path),
        "the installed local runner is evidence"
    );
    let dir = temp_dir();
    write(
        &dir.path().join("package.json"),
        r#"{"devDependencies": {"vitest": "^4.0.0"}}"#,
    );
    assert!(
        detect_vitest(dir.path()),
        "a devDependencies declaration is evidence"
    );
    let dir = temp_dir();
    write(
        &dir.path().join("package.json"),
        r#"{"devDependencies": {"@vitest/ui": "^4.0.0"}}"#,
    );
    assert!(
        !detect_vitest(dir.path()),
        "similarly named packages are not vitest"
    );
}

#[test]
fn bun_and_julia_detection_follow_the_design_table() {
    let dir = temp_dir();
    write(&dir.path().join("bunfig.toml"), "[test]\n");
    write(&dir.path().join("Project.toml"), "[deps]\n");
    assert_eq!(
        detect_runners(dir.path()),
        vec![Runner::Bun, Runner::Julia],
        "bun config and the julia manifest are evidence"
    );
    let dir = temp_dir();
    write(&dir.path().join("bun.lockb"), "");
    assert_eq!(
        detect_runners(dir.path()),
        vec![Runner::Bun],
        "the lockfile is evidence"
    );
}

#[test]
fn the_runner_table_orders_the_detection_matrix() {
    let dir = temp_dir();
    let path = dir.path();
    write(
        &path.join("package.json"),
        r#"{"devDependencies": {"vitest": "^4.0.0"}}"#,
    );
    write(&path.join("bun.lockb"), "");
    write(&path.join("Project.toml"), "[deps]\n");
    assert_eq!(
        detect_runners(path),
        vec![Runner::Vitest, Runner::Bun, Runner::Julia]
    );
}

#[test]
fn applies_reports_the_skipped_reason_without_a_runner() {
    let dir = temp_dir();
    let ctx = RepoCtx {
        repo_root: dir.path().to_path_buf(),
        seed: None,
        e2e: E2eConfig::default(),
    };
    let applies = RandomOrderProbe.applies(&ctx);
    assert_eq!(
        applies,
        Applicability::Skips(NO_SUPPORTED_RUNNER.to_string())
    );
}

#[test]
fn repro_commands_match_the_design_d7_strings() {
    assert_eq!(
        nightly_repro(424_242),
        "cargo +nightly test -- -Zunstable-options --shuffle-seed 424242"
    );
    assert_eq!(
        pytest_repro(424_242),
        "python3 -m pytest -p randomly --randomly-seed=424242"
    );
    assert_eq!(
        exact_permutation_repro(424_242),
        "ddl e2e run --only random-order --seed 424242"
    );
}

#[test]
fn evidence_is_complete_for_random_order_results() {
    let evidence = random_order_evidence(
        Runner::Cargo,
        MECHANISM_EXACT_PERMUTATION,
        7,
        "cmd".to_string(),
    );
    assert_eq!(evidence.runner.as_deref(), Some("cargo"));
    assert_eq!(evidence.mechanism.as_deref(), Some("exact-permutation"));
    assert_eq!(evidence.seed, Some(7));
    assert_eq!(evidence.seed_reproduction_cmd.as_deref(), Some("cmd"));
}

/// Not a distribution test: just pins that the draw path (urandom, or
/// the time/pid fallback) never collapses to the zero seed.
#[test]
fn random_seed_draws_nonzero_entropy() {
    let seed = random_seed();
    assert_ne!(seed, 0, "the entropy draw must not collapse to zero");
}
