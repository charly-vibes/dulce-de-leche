//! Scale declaration config tests (DDL-c0a9.10): the `[e2e]` TOML schema
//! and validation warnings per openspec dot-ddl delta / design D5.

use dulce_de_leche::dot_ddl::{DdlConfig, DeclaredProbe};
use dulce_de_leche::e2e::{ProbeStatus, declared_status};
use genesis::config::ConfigFile;

/// The config round-trips the design's example TOML declaration.
#[test]
fn declaration_parses_from_toml() {
    let toml = r#"
[e2e]

[[e2e.probes]]
id = "scale"
fixture_cmd = "python3 scripts/gen_fixtures.py --books 10000"
fixture_path = "data/fixture"
run_cmd = "just scale-check"
budget_secs = 120
"#;
    let config = parse(toml);
    assert_eq!(config.e2e.probes.len(), 1);
    let DeclaredProbe::Scale {
        fixture_cmd,
        fixture_path,
        run_cmd,
        budget_secs,
    } = &config.e2e.probes[0]
    else {
        panic!("expected a scale declaration");
    };
    assert_eq!(fixture_cmd, "python3 scripts/gen_fixtures.py --books 10000");
    assert_eq!(fixture_path, "data/fixture");
    assert_eq!(run_cmd, "just scale-check");
    assert_eq!(*budget_secs, 120);
}

/// Absent `[e2e]` section loads with defaults (spec scenario: absent e2e
/// section keeps every declared probe not-declared).
#[test]
fn absent_e2e_section_defaults() {
    let config = parse("[gates]\n");
    assert!(config.e2e.probes.is_empty());
    assert_eq!(
        declared_status(&config.e2e, "scale").map(|r| r.status),
        Some(ProbeStatus::NotDeclared)
    );
}

/// Valid declarations produce no warnings.
#[test]
fn valid_declaration_is_warning_free() {
    let config = parse(
        r#"
[[e2e.probes]]
id = "scale"
fixture_cmd = "x"
fixture_path = "data/fixture"
run_cmd = "y"
budget_secs = 120

[[e2e.probes]]
id = "service-env"
runner = "systemd"
unit = "worker.service"
probe_ids = ["scale"]
"#,
    );
    let warnings = warnings(&config);
    assert!(warnings.is_empty(), "warnings: {warnings:?}");
}

fn parse(toml: &str) -> DdlConfig {
    match toml::from_str(toml) {
        Ok(config) => config,
        Err(err) => panic!("config parse failed: {err}"),
    }
}

fn warnings(config: &DdlConfig) -> Vec<String> {
    match config.validate() {
        Ok(items) => items.into_iter().map(|w| w.message).collect(),
        Err(err) => panic!("validate failed: {err:?}"),
    }
}
