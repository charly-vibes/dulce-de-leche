//! Scale declaration validation tests (DDL-c0a9.10): the design D5
//! warning rules — unknown/duplicate ids, zero budget_secs, service-env
//! unit/image shapes, bad probe_ids.

use dulce_de_leche::dot_ddl::{DdlConfig, DeclaredProbe};
use genesis::config::ConfigFile;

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

fn scale_toml(budget_secs: u64) -> String {
    format!(
        r#"
[[e2e.probes]]
id = "scale"
fixture_cmd = "x"
fixture_path = "data/fixture"
run_cmd = "y"
budget_secs = {budget_secs}
"#
    )
}

/// A zero `budget_secs` warns.
#[test]
fn zero_budget_secs_warns() {
    let config = parse(&scale_toml(0));
    assert!(
        warnings(&config).iter().any(|w| w.contains("budget_secs")),
        "warnings: {:?}",
        warnings(&config)
    );
}

/// A positive `budget_secs` does not warn.
#[test]
fn positive_budget_secs_is_warning_free() {
    let config = parse(&scale_toml(5));
    assert!(
        warnings(&config).is_empty(),
        "warnings: {:?}",
        warnings(&config)
    );
}

/// Duplicate probe ids warn.
#[test]
fn duplicate_ids_warn() {
    let config = parse(&format!("{}", scale_toml(5).repeat(2)));
    assert!(
        warnings(&config).iter().any(|w| w.contains("duplicate")),
        "warnings: {:?}",
        warnings(&config)
    );
}

/// A systemd service-env without a unit warns, naming the entry.
#[test]
fn systemd_without_unit_warns() {
    let config = parse(
        r#"
[[e2e.probes]]
id = "service-env"
runner = "systemd"
"#,
    );
    assert!(
        warnings(&config)
            .iter()
            .any(|w| w.contains("systemd") && w.contains("unit")),
        "warnings: {:?}",
        warnings(&config)
    );
}

/// A service-env setting both `unit` and `image` warns, and its
/// `probe_ids` naming unknown or undeclared probes warns.
#[test]
fn bad_service_env_shape_and_probe_ids_warn() {
    let config = parse(
        r#"
[[e2e.probes]]
id = "service-env"
runner = "container"
unit = "u.service"
image = "img"
probe_ids = ["fresh-clone", "scale"]
"#,
    );
    let warnings = warnings(&config);
    assert!(
        warnings.iter().any(|w| w.contains("exactly one of")),
        "warnings: {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("unknown probe 'fresh-clone'")),
        "warnings: {warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("undeclared probe 'scale'")),
        "warnings: {warnings:?}"
    );
}
