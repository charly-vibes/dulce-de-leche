//! Shim resolution end-to-end: a copy of the ddl binary invoked as a tool
//! name resolves the nearest `.ddl/tools.lock` and execs the store entry
//! (DDL-5e98.1.3, spec tool-environments § Shim Resolution).
//!
//! Fixtures poison PATH with a fake `bd` that would answer if the shim
//! consulted the global environment; every assertion that a run "used the
//! lock" also asserts the poison output never appears.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The machine's target key in the `tools.lock` naming (e.g. `linux-amd64`).
fn target_key() -> String {
    dulce_de_leche::platform::Platform::detect()
        .unwrap()
        .as_str()
}

struct Fixture {
    home: PathBuf,
    poison_dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
        let _ = fs::remove_dir_all(&self.poison_dir);
    }
}

fn write_sh(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

/// A temp DDL_HOME with a store entry for `(tool, version)` whose binary
/// prints `<marker>` and exits `exit_code`.
fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "ddl-shim-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let home = root.join("home");
    let poison_dir = root.join("poison");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&poison_dir).unwrap();
    write_sh(&poison_dir, "bd", "echo PATH-POISON; exit 3");
    Fixture { home, poison_dir }
}

fn install_store_entry(home: &Path, version: &str, marker: &str, exit_code: u8) {
    let entry = dulce_de_leche::store::entry_path(
        &dulce_de_leche::store::store_root(home),
        "bd",
        version,
        &target_key(),
    );
    let bin = entry.join("bin");
    fs::create_dir_all(&bin).unwrap();
    write_sh(&bin, "bd", &format!("echo {marker}; exit {exit_code}"));
    fs::write(entry.join("identity.json"), "{}").unwrap();
}

fn write_lock(dir: &Path, body: &str) {
    let ddl = dir.join(".ddl");
    fs::create_dir_all(&ddl).unwrap();
    fs::write(ddl.join("tools.lock"), body).unwrap();
}

fn lock_for(version: &str) -> String {
    format!("schema = 1\n\n[tools.bd]\nversion = \"{version}\"\n")
}

/// Run a copy of the ddl binary named `bd` in `cwd` with the poisoned PATH.
fn run_shim(shim: &Path, cwd: &Path, fx: &Fixture, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(shim);
    cmd.current_dir(cwd)
        .env("DDL_HOME", &fx.home)
        .env("PATH", &fx.poison_dir)
        .args(args);
    cmd.output().expect("spawn shim")
}

#[test]
fn resolve_repository_lock_selects_the_version() {
    let fx = fixture();
    install_store_entry(&fx.home, "1.3.4", "bd-1.3.4-ready", 7);
    let repo = fx.home.parent().unwrap().join("repo");
    write_lock(&repo, &lock_for("1.3.4"));

    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join("bd");
    fs::copy(env!("CARGO_BIN_EXE_ddl"), &shim).unwrap();

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("bd-1.3.4-ready"), "stdout: {stdout}");
    assert!(!stdout.contains("PATH-POISON"));
    assert_eq!(out.status.code(), Some(7), "exit code passthrough");
}

#[test]
fn resolve_nested_repository_wins() {
    let fx = fixture();
    install_store_entry(&fx.home, "1.0.0", "bd-1.0.0-outer", 0);
    install_store_entry(&fx.home, "1.3.4", "bd-1.3.4-inner", 0);
    let outer = fx.home.parent().unwrap().join("outer");
    write_lock(&outer, &lock_for("1.0.0"));
    let inner = outer.join("nested");
    write_lock(&inner, &lock_for("1.3.4"));

    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join("bd");
    fs::copy(env!("CARGO_BIN_EXE_ddl"), &shim).unwrap();

    let out = run_shim(&shim, &inner, &fx, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("bd-1.3.4-inner"), "stdout: {stdout}");
    assert!(!stdout.contains("bd-1.0.0-outer"));
}

#[test]
fn missing_locked_version_not_in_store() {
    let fx = fixture();
    let repo = fx.home.parent().unwrap().join("repo");
    write_lock(&repo, &lock_for("9.9.9"));

    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join("bd");
    fs::copy(env!("CARGO_BIN_EXE_ddl"), &shim).unwrap();

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(127), "text: {text}");
    assert!(text.contains("bd") && text.contains("9.9.9") && text.contains("ddl sync"));
    assert!(!text.contains("PATH-POISON"));
}

#[test]
fn missing_tool_not_in_repository_lock() {
    let fx = fixture();
    install_store_entry(&fx.home, "1.3.4", "bd-1.3.4-ready", 0);
    let repo = fx.home.parent().unwrap().join("repo");
    write_lock(&repo, "schema = 1\n\n[tools.other]\nversion = \"1.0.0\"\n");

    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join("bd");
    fs::copy(env!("CARGO_BIN_EXE_ddl"), &shim).unwrap();

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(127), "text: {text}");
    assert!(text.contains("ddl install bd"), "text: {text}");
    assert!(!text.contains("PATH-POISON"));
}
