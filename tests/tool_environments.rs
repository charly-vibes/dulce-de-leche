//! Integration tests for `.ddl/tools.toml` environment declaration
//! (DDL-5e98.1.1, openspec add-tool-environments).
//!
//! Scenarios bound in .espectacular/tool-environments/:
//! exact-version-accepted, range-rejected, package-names-normalized,
//! legacy-pins-imported, lock-records-every-target, lock-is-deterministic.

use assert_cmd::Command;
use dulce_de_leche::dot_ddl::ToolsLock;
use dulce_de_leche::platform::{Arch, Os, Platform};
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

/// The six release targets (macOS, Linux, Windows × amd64/arm64) as the
/// lock's target keys, in deterministic order.
fn release_target_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for os in [Os::Macos, Os::Linux, Os::Windows] {
        for arch in [Arch::Amd64, Arch::Arm64] {
            keys.push(format!("{}-{}", os.as_str(), arch.as_str()));
        }
    }
    keys
}

fn current_target_key() -> String {
    Platform::detect().unwrap().as_str()
}

fn write_legacy_lock_json(dir: &Path, tool: &str, version: &str) {
    let entry = format!(
        r#"{{"tool":"{tool}","version":"{version}","artifact_url":"https://fixture.example/{tool}_{version}_archive.tar.gz","sha256":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","recorded_epoch_day":20797,"contract_sha256":"cafeboundbadcodedecafefeedface15517967f37ff8afc9ecab685a1bdbcabbcd"}}"#
    );
    std::fs::write(
        dir.join(".ddl/lock.json"),
        format!(r#"{{"entries":{{"{tool}":{entry}}}}}"#),
    )
    .unwrap();
}

/// Scenario: Lock records every target
/// WHEN `ddl sync` resolves `pretender = "0.13.0"`
/// THEN `.ddl/tools.lock` records the version and one sha256 per target the
/// release publishes (macOS, Linux, Windows × amd64/arm64)
/// AND records the install method, without a sha256, for targets without a
/// release binary (npm tools).
#[test]
fn lock_records_every_target() {
    let temp = TempDir::new().unwrap();
    write_ddl_tools(
        temp.path(),
        "[tools]\npretender = \"0.13.0\"\nopenspec = \"7.3.0\"\n",
    );
    write_legacy_lock_json(temp.path(), "pretender", "0.13.0");

    sync_in(temp.path()).assert().code(0);

    let text = std::fs::read_to_string(temp.path().join(".ddl/tools.lock")).unwrap();
    let lock = ToolsLock::parse(&text).unwrap();
    assert_eq!(lock.schema, 1, "lock must carry schema 1, got: {text}");

    // The binary-distributed tool: version plus a table for every release
    // target; the machine-verified legacy entry provides the current
    // target's source and sha256.
    let pretender = lock.tools.get("pretender").expect("pretender locked");
    assert_eq!(pretender.version, "0.13.0");
    for key in release_target_keys() {
        let entry = pretender
            .targets
            .get(&key)
            .unwrap_or_else(|| panic!("target {key} missing from lock, got: {text}"));
        let is_current = key == current_target_key();
        assert_eq!(
            entry.sha256.is_some(),
            is_current,
            "target {key}: sha256 only where the release binary is machine-verified, got: {text}"
        );
        assert!(
            entry.source.as_deref().unwrap_or("").contains("pretender"),
            "target {key} must record its artifact source, got: {text}"
        );
    }
    let current = &pretender.targets[&current_target_key()];
    assert_eq!(
        current.sha256.as_deref(),
        Some("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
    assert_eq!(
        current.source.as_deref(),
        Some("https://fixture.example/pretender_0.13.0_archive.tar.gz")
    );

    // The npm tool: install method per target, never a sha256.
    let openspec = lock.tools.get("openspec").expect("openspec locked");
    assert_eq!(openspec.version, "7.3.0");
    for key in release_target_keys() {
        let entry = openspec
            .targets
            .get(&key)
            .unwrap_or_else(|| panic!("npm target {key} missing, got: {text}"));
        assert!(
            entry.method.as_deref().unwrap_or("").contains("npm"),
            "npm target {key} must record the install method, got: {text}"
        );
        assert!(
            entry.sha256.is_none(),
            "npm target {key} must not record a sha256, got: {text}"
        );
    }
}

/// Scenario: Lock is deterministic
/// WHEN `ddl sync` runs twice on an unchanged `.ddl/tools.toml`
/// THEN the second run leaves `.ddl/tools.lock` byte-identical — including
/// after the legacy `.ddl/lock.json` is gone (merge-once: the written lock
/// is authoritative, the legacy file is never re-merged).
#[test]
fn lock_is_deterministic() {
    let temp = TempDir::new().unwrap();
    write_ddl_tools(temp.path(), "[tools]\npretender = \"0.13.0\"\n");
    write_legacy_lock_json(temp.path(), "pretender", "0.13.0");

    sync_in(temp.path()).assert().code(0);
    let first = std::fs::read(temp.path().join(".ddl/tools.lock")).unwrap();

    sync_in(temp.path()).assert().code(0);
    let second = std::fs::read(temp.path().join(".ddl/tools.lock")).unwrap();
    assert_eq!(
        first, second,
        "second run must leave the lock byte-identical"
    );

    // Merge-once: removing the legacy file changes nothing on the next run.
    std::fs::remove_file(temp.path().join(".ddl/lock.json")).unwrap();
    sync_in(temp.path()).assert().code(0);
    let third = std::fs::read(temp.path().join(".ddl/tools.lock")).unwrap();
    assert_eq!(
        first, third,
        "lock.json is merged once; later runs must not change the lock"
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
