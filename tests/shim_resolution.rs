//! Shim resolution end-to-end: a copy of the ddl binary invoked as a tool
//! name resolves the nearest `.ddl/tools.lock` and execs the store entry
//! (DDL-5e98.1.3, spec tool-environments § Shim Resolution). The
//! `resolver_commands_` tests pin the env commands running on the
//! resolver's own ddl with the floor check (DDL-5e98.1.4, § Environment
//! Commands Run on the Resolver); the `env_inject_` tests pin the shim's
//! `<TOOL>_DIR` injection for env-only tools (DDL-5e98.3.3, spec dot-ddl
//! § Native Relocation).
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

/// Executable file name for a stub command (`<name>`, `<name>.cmd` on
/// Windows, where executability is carried by the extension).
fn stub_file_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        name.to_string()
    }
}

/// Executable file name for a copy of the ddl binary itself (`<name>.exe`
/// on Windows — a spawned shim must carry the executable extension).
fn shim_file_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// A stub executable printing `<marker>` and exiting `<exit_code>`: a
/// POSIX shell script on unix, a batch file on Windows. The batch body
/// keeps the same observable contract — marker on stdout, exit code set.
fn stub_body(marker: &str, exit_code: u8) -> String {
    if cfg!(windows) {
        format!("@echo off\r\n@echo {marker}\r\n@exit /b {exit_code}\r\n")
    } else {
        format!("#!/bin/sh\necho {marker}\nexit {exit_code}\n")
    }
}

fn write_stub(dir: &Path, name: &str, marker: &str, exit_code: u8) -> PathBuf {
    let path = dir.join(stub_file_name(name));
    fs::write(&path, stub_body(marker, exit_code)).unwrap();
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
    write_stub(&poison_dir, "bd", "PATH-POISON", 3);
    write_stub(&poison_dir, "wai", "PATH-POISON", 3);
    Fixture { home, poison_dir }
}

fn install_store_entry(home: &Path, tool: &str, version: &str, marker: &str, exit_code: u8) {
    let entry = dulce_de_leche::store::entry_path(
        &dulce_de_leche::store::store_root(home),
        tool,
        version,
        &target_key(),
    );
    let bin = entry.join("bin");
    fs::create_dir_all(&bin).unwrap();
    write_stub(&bin, tool, marker, exit_code);
    fs::write(entry.join("identity.json"), "{}").unwrap();
}

fn write_declaration(dir: &Path, body: &str) {
    let ddl = dir.join(".ddl");
    fs::create_dir_all(&ddl).unwrap();
    fs::write(ddl.join("tools.toml"), body).unwrap();
}

/// The environment floor (platform registry): the first release whose ddl
/// understands the environment files, and the lowest `ddl` version a
/// declaration may pin.
fn floor() -> &'static str {
    dulce_de_leche::platform::ENVIRONMENT_FLOOR
}

/// A repository directory under the fixture root.
fn repo_dir(fx: &Fixture) -> PathBuf {
    fx.home.parent().unwrap().join("repo")
}

/// A copy of the ddl binary named after `name` — the shim under test.
fn shim_copy(fx: &Fixture, name: &str) -> PathBuf {
    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join(shim_file_name(name));
    fs::copy(env!("CARGO_BIN_EXE_ddl"), &shim).unwrap();
    shim
}

fn out_text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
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
/// The relocation env vars are removed so a test only sees what the shim
/// itself injects.
fn run_shim(shim: &Path, cwd: &Path, fx: &Fixture, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new(shim);
    cmd.current_dir(cwd)
        .env("DDL_HOME", &fx.home)
        .env("PATH", &fx.poison_dir)
        .env_remove("BEADS_DIR")
        .env_remove("DONT_DIR")
        .args(args);
    spawn_output(cmd)
}

/// Spawn and wait, retrying the Linux `ETXTBSY` race between the fixture
/// copy and the first `execve` (the freshly written shim is momentarily
/// still open for write on some filesystems).
fn spawn_output(mut cmd: Command) -> std::process::Output {
    let mut attempts = 0;
    loop {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            other => return other.expect("spawn shim"),
        }
    }
}

/// environments / Self row satisfied by the resolver: a repository lock
/// naming ddl (the fleet pins include it, so repositories declare it)
/// resolves through the running binary when the locked version matches —
/// ddl's own install guard refuses self store-writes, so the store can
/// never hold ddl and the shim's store lookup must not demand it. A
/// version mismatch keeps the 127 with remediation (found blocking
/// DDL-5e98.1.13's canary meter).
#[test]
fn self_row_resolves_to_the_running_binary_on_version_match() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.14.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["--version"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the running ddl satisfies its own row: {}",
        out_text(&out)
    );
}

/// A mismatch still serves the resolver (spec: environment commands run on
/// the resolver; the resolver's view is the reference) and prints an
/// advisory naming both versions — never a silent wrong-version run.
#[test]
fn self_row_mismatch_serves_resolver_with_advisory() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.9.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["--version"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "the resolver still serves the invocation: {}",
        out_text(&out)
    );
    let text = out_text(&out);
    assert!(
        text.contains("0.9.0") && text.contains("running ddl"),
        "the advisory names the locked and the running version: {text}"
    );
}

/// environments / Invocation alias: a tool whose binary name differs
/// from its registry name (specodelic ships `spk`) is linked under the
/// INVOCATION name (what gates call) and the shim's resolution maps the
/// invocation back to the registry-keyed lock — kaya's gates call `spk`
/// while the lock lists `specodelic` (found during the DDL-5f0m fleet
/// rollout conversion).
#[test]
fn invocation_alias_resolves_through_the_lock() {
    let fx = fixture();
    install_store_entry(
        &fx.home,
        "specodelic",
        "0.16.0",
        "specodelic-0.16.0-ready",
        9,
    );
    let repo = repo_dir(&fx);
    write_lock(
        &repo,
        "schema = 1\n\n[tools.specodelic]\nversion = \"0.16.0\"\n",
    );

    let shim = shim_copy(&fx, "spk");

    let out = run_shim(&shim, &repo, &fx, &["lint"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("specodelic-0.16.0-ready"),
        "stdout: {stdout}"
    );
    assert_eq!(out.status.code(), Some(9), "exit code passthrough");
}

#[test]
fn resolve_repository_lock_selects_the_version() {
    let fx = fixture();
    install_store_entry(&fx.home, "bd", "1.3.4", "bd-1.3.4-ready", 7);
    let repo = repo_dir(&fx);
    write_lock(&repo, &lock_for("1.3.4"));

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("bd-1.3.4-ready"), "stdout: {stdout}");
    assert!(!stdout.contains("PATH-POISON"));
    assert_eq!(out.status.code(), Some(7), "exit code passthrough");
}

#[test]
fn resolve_nested_repository_wins() {
    let fx = fixture();
    install_store_entry(&fx.home, "bd", "1.0.0", "bd-1.0.0-outer", 0);
    install_store_entry(&fx.home, "bd", "1.3.4", "bd-1.3.4-inner", 0);
    let outer = fx.home.parent().unwrap().join("outer");
    write_lock(&outer, &lock_for("1.0.0"));
    let inner = outer.join("nested");
    write_lock(&inner, &lock_for("1.3.4"));

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &inner, &fx, &[]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("bd-1.3.4-inner"), "stdout: {stdout}");
    assert!(!stdout.contains("bd-1.0.0-outer"));
}

#[test]
fn missing_locked_version_not_in_store() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    write_lock(&repo, &lock_for("9.9.9"));

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(127), "text: {text}");
    assert!(text.contains("bd") && text.contains("9.9.9") && text.contains("ddl sync"));
    assert!(!text.contains("PATH-POISON"));
}

#[test]
fn missing_tool_not_in_repository_lock() {
    let fx = fixture();
    install_store_entry(&fx.home, "bd", "1.3.4", "bd-1.3.4-ready", 0);
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.other]\nversion = \"1.0.0\"\n");

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(127), "text: {text}");
    assert!(text.contains("ddl install bd"), "text: {text}");
    assert!(!text.contains("PATH-POISON"));
}

/// The version the fleet pins lock for `tool` — the global default
/// environment is seeded from the pins, so this is the version the shim
/// resolves outside any repository.
fn pin_version(tool: &str) -> String {
    dulce_de_leche::fleet_pins::embedded_pins()
        .into_iter()
        .find(|(name, _)| name == tool)
        .map(|(_, version)| version)
        .unwrap_or_else(|| panic!("no fleet pin for {tool}"))
}

/// The global default environment's lock under the fixture home.
fn global_lock_path(fx: &Fixture) -> PathBuf {
    dulce_de_leche::store::global_lock_path(&fx.home)
}

/// A stale lock that pins the environment floor, for the env-command
/// fixtures whose declaration raises the lock to the floor.
fn stale_lock_for(version: &str) -> String {
    format!("schema = 1\n\n[tools.ddl]\nversion = \"{version}\"\n")
}

/// Scenario: Older ddl locked (spec tool-environments § Environment
/// Commands Run on the Resolver): a copy of the resolver invoked as `ddl`
/// performs the sync itself — the store binary the stale lock pins would
/// answer if it were executed, so its marker must never appear.
#[test]
fn resolver_commands_older_ddl_locked() {
    let fx = fixture();
    install_store_entry(&fx.home, "ddl", "0.7.0", "LOCKED-DDL-0.7.0", 9);
    let repo = repo_dir(&fx);
    let floor = floor();
    write_declaration(&repo, &format!("[tools]\nddl = \"{floor}\"\n"));
    write_lock(&repo, &stale_lock_for("0.7.0"));

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["sync"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(0), "text: {text}");
    assert!(
        text.contains(&format!("resolved ddl {floor}")),
        "the resolver's ddl must perform the sync, got: {text}"
    );
    assert!(
        !text.contains("LOCKED-DDL-0.7.0"),
        "the locked ddl must not be executed, got: {text}"
    );
    let lock = fs::read_to_string(repo.join(".ddl/tools.lock")).unwrap();
    assert!(
        lock.contains(&format!("version = \"{floor}\"")),
        "sync must raise the stale lock to the declaration, got: {lock}"
    );
}

/// Scenario: ddl below the environment floor (spec tool-environments §
/// Environment Commands Run on the Resolver): `ddl sync` exits 1 without
/// writing the lock, naming the floor and `ddl upgrade ddl`.
#[test]
fn resolver_commands_ddl_below_the_environment_floor() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    write_declaration(&repo, "[tools]\nddl = \"0.7.0\"\n");
    let stale = stale_lock_for("0.7.0");
    write_lock(&repo, &stale);

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["sync"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(1), "text: {text}");
    assert!(
        text.contains(floor()) && text.contains("ddl upgrade ddl"),
        "rejection must name the floor and the upgrade path, got: {text}"
    );
    let lock = fs::read_to_string(repo.join(".ddl/tools.lock")).unwrap();
    assert_eq!(lock, stale, "the lock must not be written");
}

/// Scenario: Outside any repository (spec tool-environments § Global
/// Default Environment): with no `.ddl/tools.lock` in any ancestor, the
/// shim resolves through the global default environment — seeded on first
/// use from the fleet pins — and never touches PATH.
#[test]
fn global_outside_any_repository() {
    let fx = fixture();
    let version = pin_version("wai");
    install_store_entry(&fx.home, "wai", &version, "wai-global-status", 5);
    let outside = fx.home.parent().unwrap().to_path_buf();

    let shim = shim_copy(&fx, "wai");

    let out = run_shim(&shim, &outside, &fx, &["status"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(5), "text: {text}");
    assert!(
        text.contains("wai-global-status"),
        "the globally locked wai must execute, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
    let lock = fs::read_to_string(global_lock_path(&fx)).unwrap();
    assert!(
        lock.contains("[tools.wai]") && lock.contains(&format!("version = \"{version}\"")),
        "the first call must seed the global lock from the fleet pins, got: {lock}"
    );
}

/// Scenario: Tool absent everywhere (spec tool-environments § Global
/// Default Environment): no repository lock applies and the global default
/// environment does not list the tool — exit 127 suggesting `ddl install
/// --global`, never the next binary on PATH.
#[test]
fn global_tool_absent_everywhere() {
    let fx = fixture();
    fs::write(
        global_lock_path(&fx),
        "schema = 1\n\n[tools.other]\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    let outside = fx.home.parent().unwrap().to_path_buf();

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &outside, &fx, &["ready"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(127), "text: {text}");
    assert!(
        text.contains("ddl install --global bd"),
        "remediation must suggest the global install, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Scenario: Newer lock schema (spec tool-environments § Lock Schema
/// Compatibility): a shim reading a lock that declares a newer schema
/// exits 1, names both schema numbers and suggests `ddl upgrade --global
/// ddl` — it never resolves anything from a lock it cannot serve.
#[test]
fn schema_newer_lock_refused_naming_both_numbers() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 2\n\n[tools.bd]\nversion = \"1.3.4\"\n");

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &repo, &fx, &["ready"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(1), "text: {text}");
    assert!(
        text.contains("schema 2") && text.contains("schema 1"),
        "the refusal names both schema numbers, got: {text}"
    );
    assert!(
        text.contains("ddl upgrade --global ddl"),
        "the refusal suggests the shim refresh, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// The same refusal guards the global default environment: a newer-schema
/// global lock is refused before any resolution.
#[test]
fn schema_newer_global_lock_refused() {
    let fx = fixture();
    fs::write(
        global_lock_path(&fx),
        "schema = 2\n\n[tools.bd]\nversion = \"1.3.4\"\n",
    )
    .unwrap();
    let outside = fx.home.parent().unwrap().to_path_buf();

    let shim = shim_copy(&fx, "bd");

    let out = run_shim(&shim, &outside, &fx, &["ready"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(1), "text: {text}");
    assert!(
        text.contains("schema 2") && text.contains("ddl upgrade --global ddl"),
        "got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Scenario: Repository locks a different ddl (spec tool-environments §
/// Lock Schema Compatibility): the `ddl` shim resolves the lock with its
/// own resolver and executes the stored ddl the repository locked — for
/// ordinary commands, never for the environment commands, which always
/// run the resolver (§ Environment Commands Run on the Resolver).
#[test]
fn self_repository_locks_a_different_ddl() {
    let fx = fixture();
    install_store_entry(&fx.home, "ddl", "0.14.0", "LOCKED-DDL-0.14.0", 3);
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.14.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["status"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(3), "exit code passthrough: {text}");
    assert!(
        text.contains("LOCKED-DDL-0.14.0"),
        "the repo-locked ddl must execute for ordinary commands, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Spawn with a hard deadline, killing on overrun: the recursion test's
/// red run loops forever pre-fix, so it must fail bounded, not hang.
fn spawn_bounded(mut cmd: Command, deadline: std::time::Duration) -> Option<std::process::Output> {
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    let start = std::time::Instant::now();
    let mut child = cmd.spawn().ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return child.wait_with_output().ok(),
            Ok(None) if start.elapsed() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
}

/// The store entry for `ddl` whose binary is the ddl binary itself — the
/// dispatch-capable shape a cargo-method entry produces when the locked
/// ddl is built from this crate.
fn install_ddl_store_entry(fx: &Fixture, version: &str) {
    // A stub, not a copy of the real binary: the copy prints the crate's
    // own version, which drifts every release bump (caught on Windows CI —
    // the store entry for "0.13.0" printed "ddl 0.14.0"). The marker pins
    // the assertion to the entry, not to the crate version.
    let entry = dulce_de_leche::store::entry_path(
        &dulce_de_leche::store::store_root(&fx.home),
        "ddl",
        version,
        &target_key(),
    );
    let bin = entry.join("bin");
    fs::create_dir_all(&bin).unwrap();
    write_stub(&bin, "ddl", "DDL-LOCKED-SELF", 0);
    fs::write(entry.join("identity.json"), "{}").unwrap();
}

/// The repo-locked ddl binary was already resolved by this shim: it must
/// run its own CLI for self-names, never re-enter repository resolution —
/// a store entry built from this crate would otherwise exec itself
/// forever (the dev-override marker, generalized to the locked exec).
#[test]
fn self_locked_ddl_does_not_re_enter_resolution() {
    let fx = fixture();
    install_ddl_store_entry(&fx, "0.13.0");
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.13.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let mut cmd = Command::new(&shim);
    cmd.current_dir(&repo)
        .env("DDL_HOME", &fx.home)
        .env("PATH", &fx.poison_dir)
        .env_remove("DDL_SELF_RESOLVED")
        .args(["--version"]);
    let out = spawn_bounded(cmd, std::time::Duration::from_secs(15)).expect(
        "deadline hit: the resolved ddl re-entered resolution (exec \
                 loop)",
    );
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(0), "text: {text}");
    assert!(
        text.contains("DDL-LOCKED-SELF"),
        "the shim must exec the locked store entry, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Control: flag-first forms are env commands too — `ddl --verbose install`
/// runs the resolver, never the store binary the lock pins, even though
/// the command name is not argv[0].
#[test]
fn self_flag_first_env_commands_still_run_the_resolver() {
    let fx = fixture();
    install_store_entry(&fx.home, "ddl", "0.14.0", "LOCKED-DDL-0.14.0", 3);
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.14.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["--verbose", "install", "--help"]);
    let text = out_text(&out);
    assert!(
        !text.contains("LOCKED-DDL-0.14.0"),
        "a flag-first env command must run the resolver, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Control: the environment commands still run the resolver's own ddl even
/// when the repository locks a different one — `sync` never executes the
/// store binary the lock pins.
#[test]
fn self_environment_commands_still_run_the_resolver() {
    let fx = fixture();
    install_store_entry(&fx.home, "ddl", "0.14.0", "LOCKED-DDL-0.14.0", 3);
    let repo = repo_dir(&fx);
    write_lock(&repo, "schema = 1\n\n[tools.ddl]\nversion = \"0.14.0\"\n");

    let shim = shim_copy(&fx, "ddl");

    let out = run_shim(&shim, &repo, &fx, &["sync"]);
    let text = out_text(&out);
    assert!(
        !text.contains("LOCKED-DDL-0.14.0"),
        "the locked ddl must not run for `sync`, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// A repository lock pinning `bd`, plus a store binary that reports the
/// `BEADS_DIR` it was invoked with.
fn bd_env_fixture(fx: &Fixture) -> PathBuf {
    let expansion = if cfg!(windows) {
        "%BEADS_DIR%"
    } else {
        "$BEADS_DIR"
    };
    install_store_entry(
        &fx.home,
        "bd",
        "1.3.4",
        &format!("BEADS_DIR={expansion}"),
        6,
    );
    let repo = repo_dir(fx);
    write_lock(&repo, &lock_for("1.3.4"));
    // Canonicalize (macOS /var → /private/var) then strip the Windows
    // verbatim prefix: the shim injects the plain absolute path, so the
    // expectation must be prefix-free on both platforms (caught on
    // Windows CI — canonicalize() returns \\?\C:\... there).
    let canonical = repo.canonicalize().unwrap();
    #[cfg(windows)]
    {
        let plain = canonical
            .as_os_str()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        return PathBuf::from(plain);
    }
    #[cfg(not(windows))]
    canonical
}

/// Scenario: Env-only tool through the shim (spec dot-ddl § Native
/// Relocation): with `.ddl/beads/` present and `BEADS_DIR` unset, the shim
/// executes bd with `BEADS_DIR` set to the absolute `.ddl/beads/` path.
#[test]
fn env_inject_env_only_tool_through_the_shim() {
    let fx = fixture();
    let repo = bd_env_fixture(&fx);
    fs::create_dir_all(repo.join(".ddl/beads")).unwrap();

    let shim = shim_copy(&fx, "bd");

    // Bounded retry: a Windows runner's AV can transiently lock the
    // freshly-written fixture stub, and the shim then reports the locked
    // version "missing from the tool store" (127) — caught once on
    // Windows CI after the same test passed ten consecutive runs.
    let mut attempts = 0;
    let (out, text) = loop {
        let out = run_shim(&shim, &repo, &fx, &["ready"]);
        let text = out_text(&out);
        if out.status.code() == Some(6) || attempts >= 2 {
            break (out, text);
        }
        attempts += 1;
        std::thread::sleep(std::time::Duration::from_millis(300));
    };
    assert_eq!(out.status.code(), Some(6), "text: {text}");
    // Join by component: `join(".ddl/beads")` embeds the literal slash and
    // renders mixed separators on Windows, which never matches the shim's
    // normalized injection (caught on Windows CI).
    let expected = repo.join(".ddl").join("beads");
    assert!(
        text.contains(&format!("BEADS_DIR={}", expected.display())),
        "the shim must inject the absolute .ddl/beads path, got: {text}"
    );
    assert!(!text.contains("PATH-POISON"));
}

/// Scenario: Explicit env var wins (spec dot-ddl § Native Relocation):
/// `BEADS_DIR` already set is passed through untouched, even though
/// `.ddl/beads/` exists.
#[test]
fn env_inject_explicit_env_var_wins() {
    let fx = fixture();
    let repo = bd_env_fixture(&fx);
    fs::create_dir_all(repo.join(".ddl/beads")).unwrap();

    let shim = shim_copy(&fx, "bd");

    let mut cmd = Command::new(&shim);
    cmd.current_dir(&repo)
        .env("DDL_HOME", &fx.home)
        .env("PATH", &fx.poison_dir)
        .env("BEADS_DIR", "/explicit/custom")
        .args(["ready"]);
    let out = spawn_output(cmd);

    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(6), "text: {text}");
    assert!(
        text.contains("BEADS_DIR=/explicit/custom"),
        "an explicit BEADS_DIR must win untouched, got: {text}"
    );
    assert!(!text.contains(".ddl/beads"), "got: {text}");
}
