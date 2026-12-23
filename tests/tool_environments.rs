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
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::Duration;
use tempfile::TempDir;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// A digest-shaped sha256 fixture (64 hex chars).
const SHA: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

/// A repository tempdir plus a temp DDL_HOME: the store, the global
/// default environment and the pins cache all stay inside the fixture.
struct EnvFixture {
    repo: TempDir,
    plain: TempDir,
    home: TempDir,
}

fn env_fixture() -> EnvFixture {
    EnvFixture {
        repo: tempfile::tempdir().unwrap(),
        plain: tempfile::tempdir().unwrap(),
        home: tempfile::tempdir().unwrap(),
    }
}

impl EnvFixture {
    fn pins(&self, pins: &[(&str, &str)]) {
        let mut text = String::from("[tools]\n");
        for (name, version) in pins {
            text.push_str(&format!("{name} = \"{version}\"\n"));
        }
        std::fs::write(self.home.path().join("fleet-pins-cache.toml"), text).unwrap();
    }
}

/// Run the real ddl binary in `dir`: hermetic PATH (no fleet tool on PATH —
/// the fast PATH-installed probe must never fire), fixture DDL_HOME, the
/// release mirror pointed at a closed port so any unexpected fetch fails
/// fast, and the given extra environment.
fn env_cmd(dir: &Path, fx: &EnvFixture) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    let path = std::env::join_paths([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]).unwrap();
    cmd.env("PATH", path)
        .env("DDL_HOME", fx.home.path())
        .env("DDL_RELEASE_MIRROR", "http://127.0.0.1:1")
        .current_dir(dir)
        .timeout(CMD_TIMEOUT);
    cmd
}

/// Run `cmd`, returning its exit status and combined stdout+stderr text.
fn run(cmd: &mut Command) -> (Output, String) {
    let output = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output, text)
}

/// The store entry path for `(tool, version)` on this machine's target.
fn env_entry_path(fx: &EnvFixture, tool: &str, version: &str) -> PathBuf {
    let target = Platform::detect().unwrap();
    fx.home
        .path()
        .join("store")
        .join(tool)
        .join(version)
        .join(format!("{}-{}", target.os.as_str(), target.arch.as_str()))
}

/// Materialize a store entry the way the store writes it: `identity.json`
/// beside `bin/`, carrying the verified archive digest. An upgrade stores
/// the new version for every locked target, so a test seeding a pinned
/// version seeds every release target.
fn seed_env_entry(fx: &EnvFixture, tool: &str, version: &str, sha256: Option<&str>) {
    for (os, arch) in [
        ("darwin", "amd64"),
        ("darwin", "arm64"),
        ("linux", "amd64"),
        ("linux", "arm64"),
        ("windows", "amd64"),
        ("windows", "arm64"),
    ] {
        let entry = fx
            .home
            .path()
            .join("store")
            .join(tool)
            .join(version)
            .join(format!("{os}-{arch}"));
        std::fs::create_dir_all(entry.join("bin")).unwrap();
        let mut identity = serde_json::json!({
            "tool": tool,
            "version": version,
            "target": format!("{os}-{arch}"),
            "source": format!("https://fixture.invalid/{tool}.tar.gz"),
            "verification": "verified",
        });
        if let Some(sha256) = sha256 {
            identity["sha256"] = serde_json::json!(sha256);
        }
        std::fs::write(
            entry.join("identity.json"),
            serde_json::to_string_pretty(&identity).unwrap(),
        )
        .unwrap();
    }
}

fn sync_in(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    cmd.arg("sync").current_dir(dir);
    cmd
}

fn write_ddl_tools(dir: &Path, body: &str) {
    std::fs::create_dir_all(dir.join(".ddl")).unwrap();
    std::fs::write(dir.join(".ddl/tools.toml"), body).unwrap();
}

/// Scenario: Sync installs the shims the environment owes (DDL-h31w):
/// WHEN `.ddl/tools.toml` declares `specodelic` with a `[dev] spk` override
/// THEN `ddl sync` places BOTH shim names — the invocation name `spk` and
/// the registry name `specodelic` — hardlinked under the shims directory,
/// so argv[0] dispatch resolves the same lock either way.
#[test]
fn sync_installs_both_shim_names_for_dev_override_tool() {
    let temp = TempDir::new().unwrap();
    let fx = env_fixture();
    write_ddl_tools(
        temp.path(),
        "[tools]\nspecodelic = \"0.13.0\"\n\n[dev]\nspk = { bin = \"target/debug/spk\", build = \"true\" }\n",
    );
    sync_in(temp.path())
        .env("DDL_HOME", fx.home.path())
        .env("DDL_RELEASE_MIRROR", "http://127.0.0.1:1")
        .assert()
        .code(0);

    let shims = fx.home.path().join("shims");
    let ext = if cfg!(windows) { ".exe" } else { "" };
    assert!(
        shims.join(format!("spk{ext}")).is_file(),
        "the invocation-name shim must exist after sync"
    );
    assert!(
        shims.join(format!("specodelic{ext}")).is_file(),
        "the registry-name shim must exist after sync"
    );
    assert!(
        !env_entry_path(&fx, "specodelic", "0.13.0").exists(),
        "sync still writes no store entry (store writes are a later slice)"
    );
}

/// Scenario: A `[dev]`-only key gets its shim without a store entry
/// (DDL-h31w): WHEN the declaration carries only `[dev] spk` THEN sync
/// places the `spk` shim — the dev override runs the built binary — and
/// places the registry-name shim too, while the store stays untouched.
#[test]
fn sync_installs_shim_for_dev_only_key_without_store_entry() {
    let temp = TempDir::new().unwrap();
    let fx = env_fixture();
    write_ddl_tools(
        temp.path(),
        "[dev]\nspk = { bin = \"target/debug/spk\", build = \"true\" }\n",
    );
    sync_in(temp.path())
        .env("DDL_HOME", fx.home.path())
        .env("DDL_RELEASE_MIRROR", "http://127.0.0.1:1")
        .assert()
        .code(0);

    let shims = fx.home.path().join("shims");
    let ext = if cfg!(windows) { ".exe" } else { "" };
    assert!(
        shims.join(format!("spk{ext}")).is_file(),
        "the dev-only key must get its shim without a store entry"
    );
    assert!(
        shims.join(format!("specodelic{ext}")).is_file(),
        "the registry name must get its shim too (inverse alias)"
    );
    assert!(
        std::fs::read_dir(fx.home.path().join("store")).is_err(),
        "no store entry may exist for a dev-only key"
    );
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
        r#"{{"tool":"{tool}","version":"{version}","artifact_url":"https://fixture.example/{tool}_{version}_archive.tar.gz","sha256":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","recorded_epoch_day":20797,"contract_sha256":"cafecafecafecafecafecafecafecafecafecafecafecafecafecafecafecafe"}}"#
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
        // Digest-shaped (DDL-ajw): sync refuses a legacy entry whose digest
        // is not SHA-256, so the import fixture records a real one.
        r#"{"entries":{"pretender":{"tool":"pretender","version":"0.12.0","artifact_url":"https://example/pretender","sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","recorded_epoch_day":1}}}"#,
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

// === Install (DDL-5e98.1.8, bootstrap § Install Command) ====================

/// Scenario: Install unknown tool
/// WHEN user runs `ddl install unknown-tool`
/// THEN the system displays a "did you mean" suggestion if a similar tool
/// name exists and exits with code 2, before touching any environment.
#[test]
fn env_install_unknown_tool_exits_two_with_suggestion() {
    let fx = env_fixture();
    let (out, text) = run(env_cmd(fx.plain.path(), &fx).args(["install", "waii"]));
    assert_eq!(out.status.code(), Some(2), "unknown tool exits 2: {text}");
    assert!(
        text.contains("Did you mean") && text.contains("wai"),
        "the rejection suggests the closest tool: {text}"
    );
    assert!(
        !fx.plain.path().join(".ddl").exists(),
        "a rejected install writes no environment"
    );
}

/// Scenario: Explicit global target (tool-environments § Global Default
/// Environment). WHEN user runs `ddl install --global wai` from any
/// directory THEN ddl changes only the global default environment's
/// declaration and lock — the repository's declaration stays untouched and
/// no repository lock appears.
#[test]
fn env_explicit_global_target_changes_only_global_env() {
    let fx = env_fixture();
    fx.pins(&[("wai", "2026.12.2")]);
    seed_env_entry(&fx, "wai", "2026.12.2", Some(SHA));
    write_ddl_tools(fx.repo.path(), "[tools]\nwai = \"2026.11.17\"\n");
    let decl_before = std::fs::read_to_string(fx.repo.path().join(".ddl/tools.toml")).unwrap();

    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["install", "--global", "wai"]));
    assert!(
        out.status.success(),
        "the global install must succeed: {text}"
    );

    let global_lock = std::fs::read_to_string(fx.home.path().join("tools.lock")).unwrap();
    assert!(
        global_lock.contains("version = \"2026.12.2\""),
        "the global default environment locks the fleet pin: {global_lock}"
    );
    assert_eq!(
        std::fs::read_to_string(fx.repo.path().join(".ddl/tools.toml")).unwrap(),
        decl_before,
        "the repository declaration is untouched"
    );
    assert!(
        !fx.repo.path().join(".ddl/tools.lock").exists(),
        "no repository lock is created for a global install"
    );
    assert!(
        env_entry_path(&fx, "wai", "2026.12.2")
            .join("identity.json")
            .is_file(),
        "the global pin's store entry is ensured"
    );
    assert!(
        !fx.home
            .path()
            .join("store")
            .join("wai")
            .join("2026.11.17")
            .exists(),
        "the repository's version is not installed"
    );

    // The same run from outside any repository is a no-op on the same state.
    let (out, text) = run(env_cmd(fx.plain.path(), &fx).args(["install", "--global", "wai"]));
    assert!(out.status.success(), "the repeat must succeed: {text}");
    assert_eq!(
        std::fs::read_to_string(fx.home.path().join("tools.lock")).unwrap(),
        global_lock,
        "the global lock is byte-identical after a repeat"
    );
}

// === Upgrade (DDL-5e98.1.16, version-management § Upgrade Command) ==========

/// Scenario: No updates available. WHEN user runs `ddl upgrade` and all
/// tools are at their resolved versions THEN the system reports "All tools
/// are up to date" and exits with code 0, writing nothing.
#[test]
fn env_no_updates_available_reports_up_to_date() {
    let fx = env_fixture();
    fx.pins(&[("wai", "2026.11.17")]);
    write_ddl_tools(fx.repo.path(), "[tools]\nwai = \"2026.11.17\"\n");
    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["sync"]));
    assert!(out.status.success(), "sync must succeed: {text}");
    seed_env_entry(&fx, "wai", "2026.11.17", Some(SHA));
    let (lock_before, decl_before) = (
        std::fs::read(fx.repo.path().join(".ddl/tools.lock")).unwrap(),
        std::fs::read(fx.repo.path().join(".ddl/tools.toml")).unwrap(),
    );

    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["upgrade"]));
    assert!(out.status.success(), "upgrade must succeed: {text}");
    assert!(
        text.contains("All tools are up to date"),
        "an all-pinned environment reports it: {text}"
    );
    assert_eq!(
        std::fs::read(fx.repo.path().join(".ddl/tools.lock")).unwrap(),
        lock_before,
        "the lock is untouched"
    );
    assert_eq!(
        std::fs::read(fx.repo.path().join(".ddl/tools.toml")).unwrap(),
        decl_before,
        "the declaration is untouched"
    );
}

/// Scenario: Upgrade single tool. WHEN user runs `ddl upgrade wai` THEN the
/// system upgrades only the specified tool's lock entry and store entry —
/// pretender stays exactly where it is.
#[test]
fn env_upgrade_single_tool_moves_only_that_tool() {
    let fx = env_fixture();
    fx.pins(&[("wai", "2026.12.2"), ("pretender", "0.12.0")]);
    write_ddl_tools(
        fx.repo.path(),
        "[tools]\npretender = \"0.12.0\"\nwai = \"2026.11.17\"\n",
    );
    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["sync"]));
    assert!(out.status.success(), "sync must succeed: {text}");
    seed_env_entry(&fx, "wai", "2026.12.2", Some(SHA));
    seed_env_entry(&fx, "pretender", "0.12.0", None);
    let lock_before = std::fs::read_to_string(fx.repo.path().join(".ddl/tools.lock")).unwrap();

    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["upgrade", "wai"]));
    assert!(out.status.success(), "upgrade must succeed: {text}");
    assert!(
        text.contains("2026.12.2"),
        "the upgrade reports wai's new version: {text}"
    );

    let decl = std::fs::read_to_string(fx.repo.path().join(".ddl/tools.toml")).unwrap();
    assert!(
        decl.contains("wai = \"2026.12.2\""),
        "wai's declaration moved to the pin: {decl}"
    );
    let lock = std::fs::read_to_string(fx.repo.path().join(".ddl/tools.lock")).unwrap();
    assert!(
        lock.contains("version = \"2026.12.2\""),
        "wai's lock entry moved to the pin: {lock}"
    );
    assert!(
        env_entry_path(&fx, "wai", "2026.12.2")
            .join("identity.json")
            .is_file(),
        "wai's store entry is ensured"
    );
    let pretender_before = lock_before
        .split("[tools.pretender]")
        .nth(1)
        .unwrap()
        .split("[tools.")
        .next()
        .unwrap();
    let pretender_after = lock
        .split("[tools.pretender]")
        .nth(1)
        .unwrap()
        .split("[tools.")
        .next()
        .unwrap();
    assert_eq!(
        pretender_after, pretender_before,
        "pretender's lock entry is carried over verbatim"
    );
    assert!(
        decl.contains("pretender = \"0.12.0\""),
        "pretender's declaration is untouched: {decl}"
    );
}

/// Scenario: Upgrade requires network. WHEN user runs `ddl upgrade` and
/// network is unavailable THEN the system reports "⚠ Network unavailable —
/// cannot upgrade", suggests `ddl version`, and exits with code 1, leaving
/// the environment untouched.
#[test]
fn env_upgrade_requires_network_reports_unavailable() {
    let fx = env_fixture();
    fx.pins(&[("wai", "2026.12.2")]);
    write_ddl_tools(fx.repo.path(), "[tools]\nwai = \"2026.11.17\"\n");
    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["sync"]));
    assert!(out.status.success(), "sync must succeed: {text}");
    let (lock_before, decl_before) = (
        std::fs::read_to_string(fx.repo.path().join(".ddl/tools.lock")).unwrap(),
        std::fs::read_to_string(fx.repo.path().join(".ddl/tools.toml")).unwrap(),
    );

    let (out, text) = run(env_cmd(fx.repo.path(), &fx).args(["upgrade"]));
    assert_eq!(
        out.status.code(),
        Some(1),
        "network unavailability exits 1: {text}"
    );
    assert!(
        text.contains("Network unavailable"),
        "the run reports the network: {text}"
    );
    assert!(
        text.contains("ddl version"),
        "the run suggests ddl version: {text}"
    );
    assert_eq!(
        std::fs::read_to_string(fx.repo.path().join(".ddl/tools.lock")).unwrap(),
        lock_before,
        "the lock is unchanged"
    );
    assert_eq!(
        std::fs::read_to_string(fx.repo.path().join(".ddl/tools.toml")).unwrap(),
        decl_before,
        "the declaration is unchanged"
    );
}
