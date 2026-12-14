//! Integration tests for `.ddl/tools.toml` environment declaration
//! (DDL-5e98.1.1, openspec add-tool-environments).
//!
//! Scenarios bound in .espectacular/tool-environments/:
//! exact-version-accepted, range-rejected, package-names-normalized,
//! legacy-pins-imported.

use assert_cmd::Command;
use predicates::prelude::*;
use std::path::Path;
use tempfile::TempDir;

fn sync_in(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    cmd.arg("sync").current_dir(dir);
    cmd
}

fn write_ddl_tools(dir: &Path, body: &str) {
    std::fs::create_dir_all(dir.join(".ddl")).unwrap();
    std::fs::write(dir.join(".ddl/tools.toml"), body).unwrap();
}

/// Scenario: Exact version accepted
/// WHEN `.ddl/tools.toml` contains `pretender = "0.13.0"`
/// THEN `ddl sync` accepts the entry and resolves it to that release
#[test]
fn declaration_exact_version_accepted() {
    let temp = TempDir::new().unwrap();
    write_ddl_tools(
        temp.path(),
        "[tools]\npretender = \"0.13.0\"\nbd = \"1.3.4\"\n",
    );
    sync_in(temp.path())
        .assert()
        .code(0)
        .stdout(predicate::str::contains("pretender"))
        .stdout(predicate::str::contains("0.13.0"));
}

/// Scenario: Range rejected
/// WHEN `.ddl/tools.toml` contains `pretender = ">=0.13"` or `= "latest"`
/// THEN ddl exits with code 2, naming the entry and stating that only
/// exact versions are accepted
#[test]
fn declaration_range_rejected() {
    for bad in [">=0.13", "~0.13", "1.*", "latest"] {
        let temp = TempDir::new().unwrap();
        write_ddl_tools(temp.path(), &format!("[tools]\npretender = \"{bad}\"\n"));
        let asserted = sync_in(temp.path()).assert().code(2).get_output().clone();
        let out = format!(
            "{}{}",
            String::from_utf8_lossy(&asserted.stdout),
            String::from_utf8_lossy(&asserted.stderr)
        );
        assert!(
            out.contains("pretender"),
            "rejection for {bad:?} must name the entry, got: {out}"
        );
        assert!(
            out.to_lowercase().contains("exact"),
            "rejection for {bad:?} must state only exact versions are accepted, got: {out}"
        );
    }
}

/// Scenario: Package names normalized
/// WHEN the file uses crate/package names (`dulce-de-leche`,
/// `espectacular`, `wai-cli`)
/// THEN ddl writes the registry names (`ddl`, `ah`, `wai`) and reports each
/// rename; an unknown name exits 2 with a "did you mean" suggestion.
#[test]
fn names_package_names_normalized() {
    let temp = TempDir::new().unwrap();
    write_ddl_tools(
        temp.path(),
        "[tools]\ndulce-de-leche = \"0.13.0\"\nespectacular = \"0.12.3\"\nwai-cli = \"2026.11.17\"\n",
    );
    let asserted = sync_in(temp.path()).assert().code(0).get_output().clone();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&asserted.stdout),
        String::from_utf8_lossy(&asserted.stderr)
    );
    for (pkg, registry) in [
        ("dulce-de-leche", "ddl"),
        ("espectacular", "ah"),
        ("wai-cli", "wai"),
    ] {
        assert!(
            out.contains(pkg) && out.contains(registry),
            "rename {pkg} -> {registry} must be reported, got: {out}"
        );
    }
    let written = std::fs::read_to_string(temp.path().join(".ddl/tools.toml")).unwrap();
    assert!(
        written.contains("ddl = \"0.13.0\"")
            && written.contains("ah = \"0.12.3\"")
            && written.contains("wai = \"2026.11.17\""),
        "normalized registry names must be written back, got: {written}"
    );

    // Unknown name: exit 2 with a closest-registry-name suggestion.
    let temp = TempDir::new().unwrap();
    write_ddl_tools(temp.path(), "[tools]\npretendr = \"0.13.0\"\n");
    let asserted = sync_in(temp.path()).assert().code(2).get_output().clone();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&asserted.stdout),
        String::from_utf8_lossy(&asserted.stderr)
    );
    assert!(
        out.to_lowercase().contains("did you mean") && out.contains("pretender"),
        "unknown name must exit 2 with a suggestion, got: {out}"
    );
}

/// Scenario: Legacy pins imported
/// WHEN a repository has `versions.ddl.toml` and no `.ddl/tools.toml`
/// THEN `ddl sync` writes `.ddl/tools.toml` with the same tool versions
/// (legacy `.ddl/lock.json` entries merged as the current target) and
/// reports that the legacy file was imported and is no longer read once the
/// new file exists.
#[test]
fn legacy_pins_imported() {
    let temp = TempDir::new().unwrap();
    std::fs::create_dir_all(temp.path().join(".ddl")).unwrap();
    std::fs::write(
        temp.path().join("versions.ddl.toml"),
        "[tools]\npretender = \"0.12.0\"\ndulce-de-leche = \"0.13.0\"\n",
    )
    .unwrap();
    std::fs::write(
        temp.path().join(".ddl/lock.json"),
        r#"{"entries":{"pretender":{"tool":"pretender","version":"0.12.0","artifact_url":"https://example/pretender","sha256":"abc","recorded_epoch_day":1}}}"#,
    )
    .unwrap();

    let asserted = sync_in(temp.path()).assert().code(0).get_output().clone();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&asserted.stdout),
        String::from_utf8_lossy(&asserted.stderr)
    );
    assert!(
        out.to_lowercase().contains("import"),
        "import must be reported, got: {out}"
    );
    assert!(
        out.contains("no longer read"),
        "report must state the legacy file is no longer read, got: {out}"
    );

    let written = std::fs::read_to_string(temp.path().join(".ddl/tools.toml")).unwrap();
    assert!(
        written.contains("pretender = \"0.12.0\""),
        "same tool versions must be written, got: {written}"
    );
    // Crate name normalized to the registry name (dulce-de-leche -> ddl).
    assert!(
        written.contains("ddl = \"0.13.0\""),
        "crate names normalize to registry names, got: {written}"
    );
}
