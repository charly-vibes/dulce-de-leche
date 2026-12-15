//! Dev override end-to-end (DDL-5e98.1.6, spec tool-environments § Dev
//! Override): a `[dev]` entry in `.ddl/tools.toml` makes the shim run the
//! declared incremental build and then execute the built binary instead of
//! the store — but only inside the declaring repository, and only when the
//! shim resolves through that repository's lock. `DDL_DEV_SKIP_BUILD=1`
//! skips the build when the override binary exists; a failed build exits
//! with its code, prints the build output, and never falls back to the
//! store.
//!
//! Fixtures poison PATH the same way tests/shim_resolution.rs does: a stub
//! that would answer if the shim ever consulted PATH, so every assertion
//! that a run "used the override" also asserts the poison never appears.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The machine's target key in the `tools.lock` naming (e.g. `linux-amd64`).
fn target_key() -> String {
    dulce_de_leche::platform::Platform::detect()
        .unwrap()
        .as_str()
}

/// Executable file name for a stub command (`<name>`, `<name>.exe`/`.cmd`
/// on Windows, where executability is carried by the extension).
fn stub_file_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.cmd")
    } else {
        name.to_string()
    }
}

/// A stub executable printing `<marker>` and exiting `<exit_code>`: a
/// POSIX shell script on unix, a batch file on Windows.
fn stub_body(marker: &str, exit_code: u8) -> String {
    if cfg!(windows) {
        format!("@echo off\r\n@echo {marker}\r\n@exit /b {exit_code}\r\n")
    } else {
        format!("#!/bin/sh\necho {marker}\nexit {exit_code}\n")
    }
}

fn write_stub(dir: &Path, name: &str, marker: &str, exit_code: u8) -> PathBuf {
    write_stub_at(&dir.join(stub_file_name(name)), marker, exit_code)
}

/// Write a stub executable at an exact path (the `[dev]` `bin` is declared
/// verbatim, so the override fixture targets its file directly).
fn write_stub_at(path: &Path, marker: &str, exit_code: u8) -> PathBuf {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, stub_body(marker, exit_code)).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    path.to_path_buf()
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

/// A temp DDL_HOME plus a PATH-poison directory whose stubs would answer
/// if the shim ever fell through to PATH.
fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!(
        "ddl-dev-override-{}-{}",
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
    write_stub(&poison_dir, "pretender", "PATH-POISON", 3);
    write_stub(&poison_dir, "bd", "PATH-POISON", 3);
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

fn write_lock(dir: &Path, body: &str) {
    let ddl = dir.join(".ddl");
    fs::create_dir_all(&ddl).unwrap();
    fs::write(ddl.join("tools.lock"), body).unwrap();
}

/// A repository directory under the fixture root.
fn repo_dir(fx: &Fixture) -> PathBuf {
    fx.home.parent().unwrap().join("repo")
}

/// A copy of the ddl binary named after `tool` — the shim under test.
fn shim_copy(fx: &Fixture, tool: &str) -> PathBuf {
    let shim_dir = fx.home.parent().unwrap().join("shims");
    fs::create_dir_all(&shim_dir).unwrap();
    let shim = shim_dir.join(stub_file_name(tool));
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

/// Run a copy of the binary named `shim` in `cwd` with the poison stub
/// leading PATH — a shim that ever consulted PATH for the tool would hit
/// it — with the inherited PATH behind it so the dev build's own
/// utilities (`mkdir`, `printf`, …) still resolve.
fn run_shim(shim: &Path, cwd: &Path, fx: &Fixture, args: &[&str]) -> std::process::Output {
    run_shim_env(shim, cwd, fx, args, &[])
}

/// Run the shim with extra environment entries (the `DDL_DEV_SKIP_BUILD`
/// fixtures).
fn run_shim_env(
    shim: &Path,
    cwd: &Path,
    fx: &Fixture,
    args: &[&str],
    extra_env: &[(&str, &str)],
) -> std::process::Output {
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        [fx.poison_dir.clone()]
            .into_iter()
            .chain(std::env::split_paths(&inherited)),
    )
    .unwrap();
    let mut cmd = Command::new(shim);
    cmd.current_dir(cwd)
        .env("DDL_HOME", &fx.home)
        .env("PATH", path)
        .args(args);
    for (var, value) in extra_env {
        cmd.env(var, value);
    }
    spawn_output(cmd)
}

/// The `[dev]` build command a fixture uses to produce the override binary:
/// it "builds" by writing the stub into `target/release/`.
fn dev_build_command() -> &'static str {
    if cfg!(windows) {
        "if not exist target\\release mkdir target\\release && (echo @echo off)>target\\release\\pretender.cmd && (echo @echo DEV-PRETENDER)>>target\\release\\pretender.cmd"
    } else {
        "mkdir -p target/release && printf '#!/bin/sh\\necho DEV-PRETENDER\\nexit 0\\n' > \
         target/release/pretender && chmod +x target/release/pretender"
    }
}

/// The override binary path a fixture declares, relative to the repo root.
fn dev_bin() -> &'static str {
    if cfg!(windows) {
        "target/release/pretender.cmd"
    } else {
        "target/release/pretender"
    }
}

/// The declaring repository: lock + store entry for pretender 0.12.0 plus
/// the `[dev]` override.
fn declaring_repo(fx: &Fixture) -> PathBuf {
    let repo = repo_dir(fx);
    install_store_entry(&fx.home, "pretender", "0.12.0", "STORE-PRETENDER-0.12.0", 0);
    write_lock(
        &repo,
        "schema = 1\n\n[tools.pretender]\nversion = \"0.12.0\"\n",
    );
    write_declaration(
        &repo,
        &format!(
            "[tools]\npretender = \"0.12.0\"\n\n[dev]\npretender = {{ bin = \"{}\", \
             build = \"{}\" }}\n",
            dev_bin(),
            dev_build_command()
        ),
    );
    repo
}

/// The `[dev]` build command and binary path for a named binary, printing
/// `marker` — the pretender variants above, generalized (DDL-h31w).
fn dev_bin_for(binary: &str) -> String {
    if cfg!(windows) {
        format!("target/release/{binary}.cmd")
    } else {
        format!("target/release/{binary}")
    }
}

fn dev_build_command_for(binary: &str, marker: &str) -> String {
    if cfg!(windows) {
        format!(
            "if not exist target\\release mkdir target\\release && (echo @echo off)>target\\release\\{binary}.cmd && (echo @echo {marker})>>target\\release\\{binary}.cmd"
        )
    } else {
        format!(
            "mkdir -p target/release && printf '#!/bin/sh\\necho {marker}\\nexit 0\\n' > \
             target/release/{binary} && chmod +x target/release/{binary}"
        )
    }
}
/// Scenario: Registry-name invocation serves the dev override (DDL-h31w
/// inverse alias): a `[dev]` key is an invocation name (`[dev] spk`), but
/// a gate may spawn the tool under its REGISTRY name (`specodelic`) —
/// both argv[0] names must serve the same override.
#[test]
fn dev_override_serves_the_registry_name_invocation_too() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    install_store_entry(
        &fx.home,
        "specodelic",
        "0.13.0",
        "STORE-SPECODELIC-0.13.0",
        0,
    );
    write_lock(
        &repo,
        "schema = 1\n\n[tools.specodelic]\nversion = \"0.13.0\"\n",
    );
    write_declaration(
        &repo,
        &format!(
            "[tools]\nspecodelic = \"0.13.0\"\n\n[dev]\nspk = {{ bin = \"{}\", \
             build = \"{}\" }}\n",
            dev_bin_for("spk"),
            dev_build_command_for("spk", "DEV-SPECODELIC")
        ),
    );

    // The registry name — what wild's corpus gate spawns — resolves the
    // same `[dev] spk` override the invocation name does.
    let shim = shim_copy(&fx, "specodelic");
    let out = run_shim(&shim, &repo, &fx, &["check"]);
    let text = out_text(&out);
    assert!(
        text.contains("DEV-SPECODELIC"),
        "the registry-name invocation must run the dev override, got: {text}"
    );
    assert!(
        !text.contains("STORE-SPECODELIC-0.13.0"),
        "the store entry must not execute when a dev override applies: {text}"
    );
    assert!(!text.contains("PATH-POISON"), "got: {text}");
}

/// Scenario: Tool repository runs its own HEAD — the shim runs the build
/// command, then executes the built binary with the original arguments.
#[test]
fn dev_override_tool_repository_runs_its_own_head() {
    let fx = fixture();
    let repo = declaring_repo(&fx);

    let shim = shim_copy(&fx, "pretender");

    let out = run_shim(&shim, &repo, &fx, &["check"]);
    let text = out_text(&out);
    assert!(
        text.contains("DEV-PRETENDER"),
        "the built binary must execute after the build, got: {text}"
    );
    assert!(
        !text.contains("STORE-PRETENDER-0.12.0"),
        "the store entry must not execute when a dev override applies: {text}"
    );
    assert!(!text.contains("PATH-POISON"), "got: {text}");
    assert!(
        repo.join(dev_bin()).is_file(),
        "the build command must have produced the override binary"
    );
}

/// Scenario: Build skipped on request — `DDL_DEV_SKIP_BUILD=1` and an
/// existing override binary executes it without running the build command.
#[test]
fn dev_override_build_skipped_on_request() {
    let fx = fixture();
    let repo = declaring_repo(&fx);
    let skip_build = if cfg!(windows) {
        "echo built>built.stamp"
    } else {
        "printf x > built.stamp"
    };
    write_declaration(
        &repo,
        &format!(
            "[tools]\npretender = \"0.12.0\"\n\n[dev]\npretender = {{ bin = \"{}\", build = \
             \"{}\" }}\n",
            dev_bin(),
            skip_build
        ),
    );
    write_stub_at(&repo.join(dev_bin()), "DEV-SKIPPED", 5);

    let shim = shim_copy(&fx, "pretender");

    let out = run_shim_env(
        &shim,
        &repo,
        &fx,
        &["check"],
        &[("DDL_DEV_SKIP_BUILD", "1")],
    );
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(5), "exit code passthrough: {text}");
    assert!(
        text.contains("DEV-SKIPPED"),
        "the existing binary must execute without a build, got: {text}"
    );
    assert!(
        !repo.join("built.stamp").exists(),
        "the build command must not run under DDL_DEV_SKIP_BUILD=1: {text}"
    );
}

/// Scenario: Override does not leak — with the dev override present in the
/// declaring repo, any other repository resolves the tool to its own locked
/// store version.
#[test]
fn dev_override_override_does_not_leak() {
    let fx = fixture();
    declaring_repo(&fx);
    let other = fx.home.parent().unwrap().join("other-repo");
    install_store_entry(&fx.home, "pretender", "1.0.0", "STORE-PRETENDER-1.0.0", 4);
    write_lock(
        &other,
        "schema = 1\n\n[tools.pretender]\nversion = \"1.0.0\"\n",
    );

    let shim = shim_copy(&fx, "pretender");

    let out = run_shim(&shim, &other, &fx, &["check"]);
    let text = out_text(&out);
    assert_eq!(
        out.status.code(),
        Some(4),
        "the other repo's exit code: {text}"
    );
    assert!(
        text.contains("STORE-PRETENDER-1.0.0"),
        "the other repository must resolve its locked version, got: {text}"
    );
    assert!(
        !text.contains("DEV-PRETENDER"),
        "the dev override must not leak across repositories: {text}"
    );
    assert!(!text.contains("PATH-POISON"), "got: {text}");
}

/// The `[dev] ddl` dogfood (task 4.3): this repository declares the HEAD
/// build as its own `ddl` override — the shim resolves it inside the repo
/// and the declaration round-trips through the parser unchanged.
#[test]
fn dogfood_this_repository_declares_dev_ddl() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(repo.join(".ddl/tools.toml")).unwrap();
    let declaration = dulce_de_leche::dot_ddl::ToolsToml::parse(&text).unwrap();
    let dev = declaration
        .dev
        .get("ddl")
        .expect("the [dev] ddl dogfood entry");
    assert_eq!(dev.bin, "target/release/ddl");
    assert!(dev.build.contains("cargo build"), "build: {}", dev.build);
    // The dogfood pin tracks the LAST release: the release prep bumps the
    // crate version first and the fleet pin flip follows the release, so
    // the pin never EXCEEDS the shipping version (declaring a future
    // version would break resolution). Equality holds after each flip;
    // during the release-prep window the pin is one release behind.
    let pin = declaration
        .tools
        .get("ddl")
        .map(String::as_str)
        .expect("the [tools] ddl pin");
    let parts = |v: &str| -> Vec<u32> {
        v.split('.')
            .map(|p| p.parse().expect("semver component"))
            .collect()
    };
    let (pin_v, crate_v) = (parts(pin), parts(env!("CARGO_PKG_VERSION")));
    assert!(
        pin_v <= crate_v,
        "the dogfood pin {pin} must not exceed the shipping version"
    );
    let rendered = declaration.render();
    assert!(rendered.contains("[dev]"), "render drops [dev]: {rendered}");
    assert!(
        rendered.contains("target/release/ddl"),
        "render: {rendered}"
    );
}

/// Scenario: Override build fails — a non-zero build exit is the shim's
/// exit, the build output is printed, and the store is never consulted.
#[test]
fn dev_override_override_build_fails() {
    let fx = fixture();
    let repo = repo_dir(&fx);
    install_store_entry(&fx.home, "pretender", "0.12.0", "STORE-PRETENDER-0.12.0", 0);
    write_lock(
        &repo,
        "schema = 1\n\n[tools.pretender]\nversion = \"0.12.0\"\n",
    );
    let failing_build = if cfg!(windows) {
        "echo BUILD-OUTPUT-FAILED & exit /b 7"
    } else {
        "echo BUILD-OUTPUT-FAILED; exit 7"
    };
    write_declaration(
        &repo,
        &format!(
            "[tools]\npretender = \"0.12.0\"\n\n[dev]\npretender = {{ bin = \"{}\", build = \
             \"{}\" }}\n",
            dev_bin(),
            failing_build
        ),
    );

    let shim = shim_copy(&fx, "pretender");

    let out = run_shim(&shim, &repo, &fx, &["check"]);
    let text = out_text(&out);
    assert_eq!(out.status.code(), Some(7), "the build's exit code: {text}");
    assert!(
        text.contains("BUILD-OUTPUT-FAILED"),
        "the build output must be printed, got: {text}"
    );
    assert!(
        !text.contains("STORE-PRETENDER-0.12.0"),
        "a failed build must never fall back to the store: {text}"
    );
    assert!(!text.contains("PATH-POISON"), "got: {text}");
}
