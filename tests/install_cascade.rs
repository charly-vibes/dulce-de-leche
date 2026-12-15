//! Integration tests for the install → upgrade cascade across environments
//! (DDL-5e98.1.8, DDL-5e98.1.16, DDL-5e98.1.9 — openspec change
//! `add-tool-environments`).
//!
//! Purpose: pins the per-environment write scope and the fleet-pin flow
//! end-to-end against a local fixture server, never the network — `ddl
//! install` changes only the nearest environment (bootstrap § Install
//! Command), `ddl upgrade` moves the nearest environment to the fleet pins
//! for every locked target while leaving every other environment untouched
//! (version-management § Upgrade Command), canary upgrades are declared
//! `[diverge]` entries that plain and fleet upgrades respect and resolve
//! (§ Fleet Lockstep Policy), and doctor reports divergence without
//! changing its exit code (health § Environment Check).
//!
//! The fixture server is reached through `DDL_RELEASE_MIRROR` (a mirror of
//! the release hosts' paths), so the fetch → checksum → provenance →
//! rename path runs hermetically: the fixture release serves archives for
//! every target plus `checksums.txt` and `provenance.json`, exactly what a
//! real release publishes.

mod common;

use assert_cmd::Command;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// A digest-shaped sha256 fixture (64 hex chars).
const SHA_OLD: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

/// Build a tar.gz archive carrying the named entries (the fleet release
/// convention ddl's extractor accepts: gzip magic → tar.gz).
fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    for (name, bytes) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append_data(&mut header, name, *bytes).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

/// Build a zip archive containing `name -> data` regular-file entries (the
/// Windows release-asset convention).
fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options: zip::write::SimpleFileOptions = Default::default();
    for (name, data) in entries {
        writer.start_file(*name, options).unwrap();
        std::io::Write::write_all(&mut writer, data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

/// A stub release binary whose bytes are executable-shape and stable.
fn fixture_binary(marker: &str) -> Vec<u8> {
    format!("#!/bin/sh\necho {marker}\n").into_bytes()
}

/// Local HTTP fixture server mapping request paths to bodies and counting
/// served requests (the tests/tool_store.rs pattern). Shutdown joins on
/// drop.
struct FixtureServer {
    base: String,
    hits: Arc<AtomicUsize>,
    shutdown: mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn serve(routes: Vec<(String, Vec<u8>)>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_thread = Arc::clone(&hits);
        let join = std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            loop {
                if shutdown_rx.try_recv().is_ok() {
                    return;
                }
                match listener.accept() {
                    Ok((mut sock, _)) => {
                        let mut buf = [0u8; 4096];
                        let _ = sock.read(&mut buf);
                        let request = String::from_utf8_lossy(&buf);
                        let path = request.split_whitespace().nth(1).unwrap_or("").to_string();
                        let body = routes
                            .iter()
                            .find(|(route, _)| path == *route)
                            .map(|(_, b)| b.clone());
                        hits_thread.fetch_add(1, Ordering::SeqCst);
                        match body {
                            Some(body) => {
                                let response = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = sock.write_all(response.as_bytes());
                                let _ = sock.write_all(&body);
                            }
                            None => {
                                let _ = sock.write_all(
                                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                );
                            }
                        }
                    }
                    Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
                }
            }
        });
        Self {
            base: format!("http://{addr}"),
            hits,
            shutdown: shutdown_tx,
            join: Some(join),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::SeqCst)
    }
}

impl Drop for FixtureServer {
    fn drop(&mut self) {
        let _ = self.shutdown.send(());
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// The machine's target key in the `tools.lock` naming (e.g. `linux-amd64`).
fn target_key() -> String {
    dulce_de_leche::platform::Platform::detect()
        .unwrap()
        .as_str()
}

/// The six release targets as `(os, arch)` pairs, in the lock's order.
const RELEASE_TARGETS: [(&str, &str); 6] = [
    ("darwin", "amd64"),
    ("darwin", "arm64"),
    ("linux", "amd64"),
    ("linux", "arm64"),
    ("windows", "amd64"),
    ("windows", "arm64"),
];

/// The fixture server routes plus the digest per target key (e.g.
/// `linux-amd64`).
type ReleaseFixture = (Vec<(String, Vec<u8>)>, BTreeMap<String, String>);

/// A full release fixture for `(owner_repo, tool, version)`: one archive
/// per release target (`.zip` for Windows), plus the `checksums.txt` and
/// `provenance.json` the DDL-yts / DDL-wof verification fetches. Returns
/// the routes and the digest per target key (e.g. `linux-amd64`).
fn release_routes(owner_repo: &str, tool: &str, version: &str, marker: &str) -> ReleaseFixture {
    let mut routes = Vec::new();
    let mut digests = BTreeMap::new();
    let mut artifacts = BTreeMap::new();
    let mut checksums = String::new();
    let base = format!("/github.com/{owner_repo}/releases/download/v{version}");
    for (os, arch) in RELEASE_TARGETS {
        let name = if os == "windows" {
            format!("{tool}_{version}_{os}_{arch}.zip")
        } else {
            format!("{tool}_{version}_{os}_{arch}.tar.gz")
        };
        let bytes = if os == "windows" {
            zip_bytes(&[(tool, &fixture_binary(marker))])
        } else {
            tar_gz(&[(tool, &fixture_binary(marker))])
        };
        let digest = sha256_hex(&bytes);
        digests.insert(format!("{os}-{arch}"), digest.clone());
        artifacts.insert(name.clone(), digest.clone());
        checksums.push_str(&format!("{digest}  {name}\n"));
        routes.push((format!("{base}/{name}"), bytes));
    }
    routes.push((format!("{base}/checksums.txt"), checksums.into_bytes()));
    let provenance = serde_json::json!({
        "repository": owner_repo,
        "workflow": "Release",
        "tag": format!("v{version}"),
        "artifacts": artifacts,
    });
    routes.push((
        format!("{base}/provenance.json"),
        serde_json::to_vec(&provenance).unwrap(),
    ));
    (routes, digests)
}

struct Fixture {
    /// Workspace root: sibling repositories live directly under it.
    root: tempfile::TempDir,
    home: tempfile::TempDir,
    bin: tempfile::TempDir,
}

fn fixture() -> Fixture {
    Fixture {
        root: tempfile::tempdir().unwrap(),
        home: tempfile::tempdir().unwrap(),
        bin: tempfile::tempdir().unwrap(),
    }
}

impl Fixture {
    fn repo(&self, name: &str) -> PathBuf {
        let dir = self.root.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

/// Run the real ddl binary in `dir` with a hermetic PATH (no fleet tool or
/// cargo reachable — the fast PATH-installed probe must never fire and the
/// doctor cargo probe reads the fixture stub), a fixture DDL_HOME, and the
/// release mirror pointed at `server` (a closed port when `None`, so any
/// unexpected fetch fails fast and loudly).
fn ddl_cmd(dir: &Path, fx: &Fixture, mirror: Option<&FixtureServer>) -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    let path = std::env::join_paths([
        fx.bin.path().to_path_buf(),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ])
    .unwrap();
    cmd.env("PATH", path)
        .env("DDL_HOME", fx.home.path())
        .env(
            "DDL_RELEASE_MIRROR",
            mirror
                .map(|s| s.base.as_str())
                .unwrap_or("http://127.0.0.1:1"),
        )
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

fn write_declaration(dir: &Path, body: &str) {
    std::fs::create_dir_all(dir.join(".ddl")).unwrap();
    std::fs::write(dir.join(".ddl/tools.toml"), body).unwrap();
}

fn read_file(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The fleet pins cache inside the ddl home — the pins every offline
/// resolution (install, upgrade, doctor) reads ahead of the embedded copy.
fn write_pins(fx: &Fixture, pins: &[(&str, &str)]) {
    let mut text = String::from("[tools]\n");
    for (name, version) in pins {
        text.push_str(&format!("{name} = \"{version}\"\n"));
    }
    std::fs::write(fx.home.path().join("fleet-pins-cache.toml"), text).unwrap();
}

/// The store entry path for `(tool, version)` on this machine's target.
fn entry_path(fx: &Fixture, tool: &str, version: &str) -> PathBuf {
    fx.home
        .path()
        .join("store")
        .join(tool)
        .join(version)
        .join(target_key())
}

/// Materialize a store entry the way the store writes it: `identity.json`
/// beside `bin/`, carrying the verified archive digest.
fn seed_store_entry(fx: &Fixture, tool: &str, version: &str, sha256: Option<&str>) {
    let entry = entry_path(fx, tool, version);
    std::fs::create_dir_all(entry.join("bin")).unwrap();
    std::fs::write(
        entry.join("bin").join(tool),
        fixture_binary(&format!("{tool} {version}")),
    )
    .unwrap();
    let mut identity = serde_json::json!({
        "tool": tool,
        "version": version,
        "target": target_key(),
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

/// Run `ddl sync` in a repo so its declaration resolves into a real lock.
fn sync_repo(repo: &Path, fx: &Fixture) {
    let (out, text) = run(ddl_cmd(repo, fx, None).args(["sync"]));
    assert!(
        out.status.success(),
        "sync must succeed in the fixture: {text}"
    );
}

fn git(root: &Path, args: &[&str]) {
    std::fs::create_dir_all(root.join(".githooks")).unwrap();
    let out = StdCommand::new("git")
        .arg("-c")
        .arg(format!(
            "core.hooksPath={}",
            root.join(".githooks").display()
        ))
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_CONFIG_SYSTEM")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A quiet `cargo` stub: the doctor's `cargo install --list` probe reads
/// the empty fixture listing, never the machine's real install state.
fn stub_cargo(bin: &Path) {
    let cargo = bin.join("cargo");
    std::fs::write(&cargo, "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// bootstrap / Install known tool: `ddl install wai` in an environment
/// declaring wai installs the declared version into the shared store via a
/// verified binary download, records the machine-verified digest in the
/// nearest lock, updates the manifest — and a second run is a no-op that
/// refetches nothing.
#[test]
fn env_install_known_tool_installs_declared_version() {
    let fx = fixture();
    let (routes, digests) =
        release_routes("charly-vibes/wai", "wai", "2026.11.17", "wai 2026.11.17");
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_declaration(&repo, "[tools]\nwai = \"2026.11.17\"\n");

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "install must succeed: {text}");
    assert!(
        text.contains("2026.11.17"),
        "the install reports the installed version: {text}"
    );

    // The store entry: verified archive digest beside the extracted binary.
    let identity: serde_json::Value = serde_json::from_str(&read_file(
        &entry_path(&fx, "wai", "2026.11.17").join("identity.json"),
    ))
    .unwrap();
    assert_eq!(
        identity["sha256"],
        serde_json::json!(digests[&target_key()]),
        "the entry records the verified archive digest: {identity}"
    );
    assert!(
        entry_path(&fx, "wai", "2026.11.17")
            .join("bin")
            .join("wai")
            .is_file(),
        "the store entry carries the extracted binary"
    );

    // The nearest lock records the version and the machine-verified digest.
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    assert!(
        lock.contains("version = \"2026.11.17\""),
        "the lock records the declared version: {lock}"
    );
    assert!(
        lock.contains(&format!("sha256 = \"{}\"", digests[&target_key()])),
        "the lock records the machine-verified digest for the current target: {lock}"
    );

    // The declaration keeps its declared version, the manifest records the
    // environment install.
    assert_eq!(
        read_file(&repo.join(".ddl/tools.toml")),
        "[tools]\nwai = \"2026.11.17\"\n",
        "the declared version is unchanged"
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&read_file(&repo.join(".ddl/manifest.json"))).unwrap();
    assert_eq!(manifest["tools"]["wai"]["installed"], "2026.11.17");

    // Install wires the tool shim: the resolver binary linked under the
    // tool's name in the shims dir — argv[0] dispatch resolves through the
    // lock and execs the store entry (DDL-5e98.1.18; found unwired on the
    // fresh-runner CI run, where the smoke never found `bd`).
    let shim_name = if cfg!(windows) { "wai.exe" } else { "wai" };
    let shim = fx.home.path().join("shims").join(shim_name);
    assert!(
        shim.is_file(),
        "install must link the tool shim into the shims dir: missing {shim:?}"
    );

    // Re-running installs nothing and fetches nothing.
    let (lock_before, decl_before, identity_before, hits) = (
        read_file(&repo.join(".ddl/tools.lock")),
        read_file(&repo.join(".ddl/tools.toml")),
        read_file(&entry_path(&fx, "wai", "2026.11.17").join("identity.json")),
        server.hits(),
    );
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "reinstall must succeed: {text}");
    assert!(
        text.contains("already installed"),
        "a reinstall reports the tool as already installed: {text}"
    );
    assert_eq!(server.hits(), hits, "a reinstall must not refetch");
    assert_eq!(read_file(&repo.join(".ddl/tools.lock")), lock_before);
    assert_eq!(read_file(&repo.join(".ddl/tools.toml")), decl_before);
    assert_eq!(
        read_file(&entry_path(&fx, "wai", "2026.11.17").join("identity.json")),
        identity_before
    );
}

/// environments / Install known tool, recorded-tool variant: the DDL-zw4
/// fast path (a tool already on PATH and manifest-recorded is only
/// recorded) must not swallow a tool the nearest environment DECLARES —
/// the declaration wins over the recorded install, so `ddl install wai`
/// still fills the store with the declared version. Otherwise no machine
/// with pre-existing fleet tools can ever reach a passing `ddl.repo.env`
/// (found blocking DDL-5e98.1.13's canary meter).
#[test]
fn env_install_overrides_recorded_path_tool() {
    let fx = fixture();
    let (routes, digests) =
        release_routes("charly-vibes/wai", "wai", "2026.11.17", "wai 2026.11.17");
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_declaration(&repo, "[tools]\nwai = \"2026.11.17\"\n");

    // Pre-existing state — the fast path's exact trigger: wai reachable on
    // the hermetic PATH and recorded in the environment manifest at an
    // older version.
    std::fs::write(fx.bin.path().join("wai"), "#!/bin/sh\nexit 0\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            fx.bin.path().join("wai"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let manifest = serde_json::json!({
        "ddl_version": "0.14.0",
        "migration_state": "none",
        "tools": {
            "wai": {
                "installed": "2026.9.28",
                "source": "crates",
                "status": "installed",
                "compatible": "true"
            }
        },
        "inited": []
    });
    std::fs::create_dir_all(repo.join(".ddl")).unwrap();
    std::fs::write(
        repo.join(".ddl/manifest.json"),
        serde_json::to_vec(&manifest).unwrap(),
    )
    .unwrap();

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "install must succeed: {text}");

    // The store holds the DECLARED version with its verified digest — the
    // precondition ddl.repo.env needs on a machine that already recorded
    // the tool.
    let identity: serde_json::Value = serde_json::from_str(&read_file(
        &entry_path(&fx, "wai", "2026.11.17").join("identity.json"),
    ))
    .unwrap();
    assert_eq!(
        identity["sha256"],
        serde_json::json!(digests[&target_key()]),
        "the declared version must be in the store: {identity}"
    );
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    assert!(
        lock.contains("version = \"2026.11.17\""),
        "the lock records the declared version: {lock}"
    );
}

/// bootstrap / Reinstall already installed tool: with the locked version in
/// the store, `ddl install wai` verifies the stored artifact against the
/// lock, reports it as already installed, and suggests `ddl upgrade wai`
/// when a newer fleet pin exists.
#[test]
fn env_reinstall_already_installed_tool_verifies_store() {
    let fx = fixture();
    let (routes, digests) =
        release_routes("charly-vibes/wai", "wai", "2026.11.17", "wai 2026.11.17");
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_declaration(&repo, "[tools]\nwai = \"2026.11.17\"\n");
    write_pins(&fx, &[("wai", "2026.12.2")]);
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "initial install must succeed: {text}");
    let hits_after_install = server.hits();

    // The stored artifact no longer matches the lock: the reinstall must
    // refuse instead of waving the entry through.
    let identity_path = entry_path(&fx, "wai", "2026.11.17").join("identity.json");
    let digest = digests[&target_key()].clone();
    let tampered = read_file(&identity_path).replace(&digest, &"0".repeat(64));
    std::fs::write(&identity_path, tampered).unwrap();
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(
        !out.status.success(),
        "a store artifact that does not match the lock must fail: {text}"
    );
    assert!(
        text.contains("ddl sync"),
        "the refusal names the remedy: {text}"
    );

    // Restore the verified identity: the reinstall reports the tool as
    // already installed and points at the newer fleet pin.
    seed_store_entry(&fx, "wai", "2026.11.17", None);
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "reinstall must succeed: {text}");
    assert!(
        text.contains("already installed"),
        "the reinstall reports the tool: {text}"
    );
    assert!(
        text.contains("ddl upgrade wai"),
        "a newer fleet pin suggests the upgrade: {text}"
    );
    assert_eq!(
        server.hits(),
        hits_after_install,
        "no run after the first refetches"
    );
}

/// bootstrap / Install does not affect other environments: installing wai
/// in repository A leaves repository B's declaration, lock and store entry
/// byte-identical.
#[test]
fn env_install_does_not_affect_other_environments() {
    let fx = fixture();
    let (routes, _) = release_routes("charly-vibes/wai", "wai", "2026.11.17", "wai 2026.11.17");
    let server = FixtureServer::serve(routes);
    let repo_a = fx.repo("a");
    let repo_b = fx.repo("b");
    write_declaration(&repo_a, "[tools]\nwai = \"2026.11.17\"\n");
    write_declaration(&repo_b, "[tools]\nwai = \"2026.11.15\"\n");
    seed_store_entry(&fx, "wai", "2026.11.15", Some(SHA_OLD));
    let b_identity = read_file(&entry_path(&fx, "wai", "2026.11.15").join("identity.json"));

    let (out, text) = run(ddl_cmd(&repo_a, &fx, Some(&server)).args(["install", "wai"]));
    assert!(out.status.success(), "install in A must succeed: {text}");

    assert!(
        !repo_b.join(".ddl/tools.lock").exists(),
        "installing in A must not create B's lock"
    );
    assert_eq!(
        read_file(&repo_b.join(".ddl/tools.toml")),
        "[tools]\nwai = \"2026.11.15\"\n",
        "B's declaration is unchanged"
    );
    assert_eq!(
        read_file(&entry_path(&fx, "wai", "2026.11.15").join("identity.json")),
        b_identity,
        "B's store entry is untouched"
    );
}

/// version-management / Upgrade all tools: `ddl upgrade` moves every tool
/// of the nearest environment to its fleet pin — wai is upgraded to the
/// pinned release with its digest recorded in the lock, the already-pinned
/// pretender is reported up to date — and a second run changes nothing and
/// fetches nothing.
#[test]
fn env_upgrade_all_tools_moves_locks_to_pins() {
    let fx = fixture();
    let (routes, digests) = release_routes("charly-vibes/wai", "wai", "2026.12.2", "wai 2026.12.2");
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_pins(&fx, &[("wai", "2026.12.2"), ("pretender", "0.12.0")]);
    write_declaration(
        &repo,
        "[tools]\npretender = \"0.12.0\"\nwai = \"2026.11.17\"\n",
    );
    sync_repo(&repo, &fx);
    seed_store_entry(&fx, "pretender", "0.12.0", None);

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade"]));
    assert!(out.status.success(), "upgrade must succeed: {text}");
    assert!(
        text.contains("wai") && text.contains("2026.12.2"),
        "the upgrade reports wai's new version: {text}"
    );
    assert!(
        text.contains("pretender"),
        "the upgrade reports the already-pinned tool: {text}"
    );

    let decl = read_file(&repo.join(".ddl/tools.toml"));
    assert!(
        decl.contains("wai = \"2026.12.2\""),
        "the declaration moved to the pin: {decl}"
    );
    assert!(
        decl.contains("pretender = \"0.12.0\""),
        "the pinned tool's declaration is unchanged: {decl}"
    );
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    assert!(
        lock.contains("version = \"2026.12.2\""),
        "the lock moved to the pin: {lock}"
    );
    assert!(
        lock.contains(&format!("sha256 = \"{}\"", digests[&target_key()])),
        "the lock records the machine-verified digest: {lock}"
    );
    let identity: serde_json::Value = serde_json::from_str(&read_file(
        &entry_path(&fx, "wai", "2026.12.2").join("identity.json"),
    ))
    .unwrap();
    assert_eq!(
        identity["sha256"],
        serde_json::json!(digests[&target_key()])
    );

    // Second run: nothing to do, nothing fetched, nothing written.
    let (decl_before, lock_before, hits) = (
        read_file(&repo.join(".ddl/tools.toml")),
        read_file(&repo.join(".ddl/tools.lock")),
        server.hits(),
    );
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade"]));
    assert!(out.status.success(), "second upgrade must succeed: {text}");
    assert!(
        text.contains("All tools are up to date"),
        "an all-pinned environment reports it: {text}"
    );
    assert_eq!(server.hits(), hits, "no upgrade fetches for pinned tools");
    assert_eq!(read_file(&repo.join(".ddl/tools.toml")), decl_before);
    assert_eq!(read_file(&repo.join(".ddl/tools.lock")), lock_before);
}

/// version-management / Upgrade binary-downloaded tool: upgrading a
/// binary-distributed tool fetches the release for every locked target,
/// stores each target's entry beside the previous version, and records
/// every target's sha256 in the lock.
#[test]
fn env_upgrade_binary_downloaded_tool_records_all_targets() {
    let fx = fixture();
    let (routes, digests) = release_routes("charly-vibes/wai", "wai", "2026.12.2", "wai 2026.12.2");
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_pins(&fx, &[("wai", "2026.12.2")]);
    write_declaration(&repo, "[tools]\nwai = \"2026.11.17\"\n");
    sync_repo(&repo, &fx);
    seed_store_entry(&fx, "wai", "2026.11.17", None);

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade", "wai"]));
    assert!(out.status.success(), "upgrade must succeed: {text}");

    // Every locked target has a store entry for the new version.
    for (os, arch) in RELEASE_TARGETS {
        let entry = fx
            .home
            .path()
            .join("store")
            .join("wai")
            .join("2026.12.2")
            .join(format!("{os}-{arch}"));
        assert!(
            entry.join("identity.json").is_file(),
            "target {os}-{arch} must be stored: {text}"
        );
    }
    // The previous version stays in the store.
    assert!(
        entry_path(&fx, "wai", "2026.11.17")
            .join("identity.json")
            .is_file(),
        "the previous store version is kept"
    );

    // The lock records every target's digest.
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    for (key, digest) in &digests {
        assert!(
            lock.contains(&format!("sha256 = \"{digest}\"")),
            "target {key} digest must be recorded: {lock}"
        );
    }
}

/// version-management / Other environments unchanged: upgrading wai in
/// repository A leaves repository B's lock, declaration and store entry
/// untouched.
#[test]
fn env_upgrade_other_environments_unchanged() {
    let fx = fixture();
    let (routes, _) = release_routes("charly-vibes/wai", "wai", "2026.12.2", "wai 2026.12.2");
    let server = FixtureServer::serve(routes);
    let repo_a = fx.repo("a");
    let repo_b = fx.repo("b");
    write_pins(&fx, &[("wai", "2026.12.2")]);
    write_declaration(&repo_a, "[tools]\nwai = \"2026.11.17\"\n");
    write_declaration(&repo_b, "[tools]\nwai = \"2026.11.15\"\n");
    sync_repo(&repo_a, &fx);
    sync_repo(&repo_b, &fx);
    seed_store_entry(&fx, "wai", "2026.11.15", Some(SHA_OLD));
    let (b_lock, b_decl, b_identity) = (
        read_file(&repo_b.join(".ddl/tools.lock")),
        read_file(&repo_b.join(".ddl/tools.toml")),
        read_file(&entry_path(&fx, "wai", "2026.11.15").join("identity.json")),
    );

    let (out, text) = run(ddl_cmd(&repo_a, &fx, Some(&server)).args(["upgrade", "wai"]));
    assert!(out.status.success(), "upgrade in A must succeed: {text}");

    assert_eq!(
        read_file(&repo_b.join(".ddl/tools.lock")),
        b_lock,
        "B's lock is untouched"
    );
    assert_eq!(
        read_file(&repo_b.join(".ddl/tools.toml")),
        b_decl,
        "B's declaration is untouched"
    );
    assert_eq!(
        read_file(&entry_path(&fx, "wai", "2026.11.15").join("identity.json")),
        b_identity,
        "B's store entry is untouched"
    );
}

/// version-management / Upgrade fails: a tool whose upgraded artifact does
/// not verify reports the failure, keeps its previous lock entry, and does
/// not stop the remaining tools from upgrading; the command exits 1.
/// Pretender's release serves a checksums.txt binding a wrong digest — the
/// downloaded archive cannot verify, so that tool fails while wai upgrades.
#[test]
fn env_upgrade_fails_keeps_entry_and_continues() {
    let fx = fixture();
    let mut routes = Vec::new();
    let (wai_routes, _) = release_routes("charly-vibes/wai", "wai", "2026.12.2", "wai 2026.12.2");
    routes.extend(wai_routes);
    let (pretender_routes, _pretender_digests) = release_routes(
        "charly-vibes/pretender",
        "pretender",
        "0.14.0",
        "pretender 0.14.0",
    );
    routes.extend(pretender_routes);
    let base = "/github.com/charly-vibes/pretender/releases/download/v0.14.0/checksums.txt";
    let wrong = routes.iter_mut().find(|(route, _)| route == base).unwrap();
    let key = target_key();
    let (os, arch) = key.split_once('-').unwrap();
    let ext = if os == "windows" { "zip" } else { "tar.gz" };
    wrong.1 = format!("{}  pretender_0.14.0_{os}_{arch}.{ext}\n", "0".repeat(64)).into_bytes();
    let server = FixtureServer::serve(routes);

    let repo = fx.repo("a");
    write_pins(&fx, &[("wai", "2026.12.2"), ("pretender", "0.14.0")]);
    write_declaration(
        &repo,
        "[tools]\npretender = \"0.12.0\"\nwai = \"2026.11.17\"\n",
    );
    sync_repo(&repo, &fx);
    seed_store_entry(&fx, "pretender", "0.12.0", None);

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade"]));
    assert_eq!(
        out.status.code(),
        Some(1),
        "a failed tool is a partial failure: {text}"
    );
    assert!(
        text.contains("pretender"),
        "the failure names the tool: {text}"
    );

    // wai upgraded despite pretender's failure.
    assert!(
        read_file(&repo.join(".ddl/tools.toml")).contains("wai = \"2026.12.2\""),
        "wai upgraded: {}",
        read_file(&repo.join(".ddl/tools.toml"))
    );
    // pretender's entry is unchanged everywhere.
    let decl = read_file(&repo.join(".ddl/tools.toml"));
    assert!(
        decl.contains("pretender = \"0.12.0\""),
        "a failed tool keeps its declaration: {decl}"
    );
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    assert!(
        lock.contains("version = \"0.12.0\""),
        "a failed tool keeps its lock entry: {lock}"
    );
    assert!(
        !fx.home
            .path()
            .join("store")
            .join("pretender")
            .join("0.14.0")
            .exists(),
        "a failed tool leaves no new store entry"
    );
}

/// version-management / Canary upgrade: `ddl upgrade wai --latest --reason`
/// locks the latest release and declares the divergence; `--latest` without
/// `--reason` exits 2.
#[test]
fn diverge_canary_upgrade_locks_latest_with_reason() {
    let fx = fixture();
    let mut routes = vec![(
        "/api.github.com/repos/charly-vibes/wai/releases/latest".to_string(),
        br#"{"tag_name": "v2026.12.9"}"#.to_vec(),
    )];
    let (release, _) = release_routes("charly-vibes/wai", "wai", "2026.12.9", "wai 2026.12.9");
    routes.extend(release);
    let server = FixtureServer::serve(routes);
    let repo = fx.repo("a");
    write_pins(&fx, &[("wai", "2026.11.17")]);
    write_declaration(&repo, "[tools]\nwai = \"2026.11.17\"\n");
    sync_repo(&repo, &fx);
    seed_store_entry(&fx, "wai", "2026.11.17", None);

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args([
        "upgrade",
        "wai",
        "--latest",
        "--reason",
        "canary 2026.12.9",
    ]));
    assert!(
        out.status.success(),
        "the canary upgrade must succeed: {text}"
    );

    let decl = read_file(&repo.join(".ddl/tools.toml"));
    assert!(
        decl.contains("wai = \"2026.12.9\""),
        "the latest release is locked: {decl}"
    );
    assert!(
        decl.contains("canary 2026.12.9"),
        "the divergence is declared with the recorded reason: {decl}"
    );
    assert!(
        decl.contains("[diverge]"),
        "the declaration carries the [diverge] table: {decl}"
    );
    let lock = read_file(&repo.join(".ddl/tools.lock"));
    assert!(
        lock.contains("version = \"2026.12.9\""),
        "the lock moved to the latest release: {lock}"
    );
    assert!(
        entry_path(&fx, "wai", "2026.12.9")
            .join("identity.json")
            .is_file(),
        "the latest release is in the store"
    );

    // --latest without --reason is a caller mistake: exit 2.
    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade", "wai", "--latest"]));
    assert_eq!(
        out.status.code(),
        Some(2),
        "missing --reason exits 2: {text}"
    );
    assert!(
        text.contains("--reason"),
        "the rejection names the missing flag: {text}"
    );
}

/// version-management / Divergence resolved: when the fleet pins reach the
/// version a `[diverge]` entry locks, the next `ddl upgrade` removes the
/// declaration and reports the resolution.
#[test]
fn diverge_divergence_resolved_removes_entry_and_reports() {
    let fx = fixture();
    let server = FixtureServer::serve(Vec::new());
    let repo = fx.repo("a");
    write_pins(&fx, &[("wai", "2026.12.2")]);
    write_declaration(
        &repo,
        "[tools]\nwai = \"2026.12.2\"\n\n[diverge]\nwai = \"canary 2026.12.2\"\n",
    );
    sync_repo(&repo, &fx);
    seed_store_entry(&fx, "wai", "2026.12.2", None);

    let (out, text) = run(ddl_cmd(&repo, &fx, Some(&server)).args(["upgrade"]));
    assert!(out.status.success(), "the upgrade must succeed: {text}");
    assert!(
        text.to_lowercase().contains("resolved"),
        "the resolution is reported: {text}"
    );

    let decl = read_file(&repo.join(".ddl/tools.toml"));
    assert!(
        !decl.contains("[diverge]"),
        "the caught-up divergence is removed: {decl}"
    );
    assert!(
        decl.contains("wai = \"2026.12.2\""),
        "the pinned version stays: {decl}"
    );
    assert_eq!(server.hits(), 0, "a resolved pin needs no fetch");
}

/// version-management / Fleet upgrade: `ddl upgrade --fleet` upgrades every
/// environment under the given directories and skips tools a repository
/// declares under `[diverge]`, reporting each skip with its reason.
#[test]
fn diverge_fleet_upgrade_skips_declared_divergences() {
    let fx = fixture();
    let (routes, _) = release_routes("charly-vibes/wai", "wai", "2026.12.2", "wai 2026.12.2");
    let server = FixtureServer::serve(routes);
    let repo_a = fx.repo("fleet-a");
    let repo_b = fx.repo("fleet-b");
    write_pins(&fx, &[("wai", "2026.12.2")]);
    write_declaration(&repo_a, "[tools]\nwai = \"2026.11.17\"\n");
    write_declaration(
        &repo_b,
        "[tools]\nwai = \"2026.11.15\"\n\n[diverge]\nwai = \"pipeline schema pending DDL-xyz\"\n",
    );
    sync_repo(&repo_a, &fx);
    sync_repo(&repo_b, &fx);
    seed_store_entry(&fx, "wai", "2026.11.15", Some(SHA_OLD));

    let (out, text) = run(ddl_cmd(fx.root.path(), &fx, Some(&server)).args([
        "upgrade",
        "--fleet",
        fx.root.path().to_str().unwrap(),
    ]));
    assert!(
        out.status.success(),
        "the fleet upgrade must succeed: {text}"
    );

    let a_lock = read_file(&repo_a.join(".ddl/tools.lock"));
    assert!(
        a_lock.contains("version = \"2026.12.2\""),
        "the conforming repository moved to the pins: {a_lock}"
    );
    let b_decl = read_file(&repo_b.join(".ddl/tools.toml"));
    assert!(
        b_decl.contains("wai = \"2026.11.15\"")
            && b_decl.contains("pipeline schema pending DDL-xyz"),
        "the divergent repository keeps its declaration: {b_decl}"
    );
    let b_lock = read_file(&repo_b.join(".ddl/tools.lock"));
    assert!(
        b_lock.contains("version = \"2026.11.15\""),
        "the divergent repository keeps its lock: {b_lock}"
    );
    assert!(
        text.contains("pipeline schema pending DDL-xyz"),
        "the skip reports the recorded reason: {text}"
    );
}

/// health / Divergence reported: an undeclared divergence warns with both
/// versions and the upgrade path, and the finding does not change doctor's
/// exit code.
#[test]
#[cfg(unix)]
fn diverge_reported_divergence_keeps_doctor_exit_zero() {
    let fx = fixture();
    stub_cargo(fx.bin.path());
    let repo = fx.repo("a");
    git(&repo, &["init", "-q"]);
    let mut lock = "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n".to_string();
    lock.push_str("\n[tools.wai]\nversion = \"999.9.9\"\n");
    for (os, arch) in RELEASE_TARGETS {
        lock.push_str(&format!("\n[tools.wai.targets.{os}-{arch}]\n"));
        lock.push_str(&format!(
            "source = \"https://github.com/charly-vibes/wai/releases/download/v999.9.9/wai_999.9.9_{os}_{arch}.tar.gz\"\n"
        ));
        lock.push_str(&format!("sha256 = \"{SHA_OLD}\"\n"));
    }
    std::fs::create_dir_all(repo.join(".ddl")).unwrap();
    std::fs::write(repo.join(".ddl/tools.lock"), lock).unwrap();
    seed_store_entry(&fx, "wai", "999.9.9", Some(SHA_OLD));

    let (out, text) = run(ddl_cmd(&repo, &fx, None)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .args(["doctor", "--json"]));
    assert!(
        out.status.success(),
        "a divergence warning must not change doctor's exit code: {text}"
    );
    let envelope: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let findings: Vec<&serde_json::Value> = envelope["data"]["repo"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["check"] == "ddl.repo.env")
        .collect();
    assert_eq!(findings.len(), 1, "one env finding expected: {text}");
    assert_eq!(findings[0]["level"], "warn");
    let detail = findings[0]["detail"].as_str().unwrap();
    assert!(
        detail.contains("wai") && detail.contains("999.9.9") && detail.contains("2026.11.17"),
        "the warning names the tool, the locked version and the fleet pin: {detail}"
    );
    assert!(
        findings[0]["fix"]
            .as_str()
            .unwrap_or("")
            .contains("ddl upgrade wai"),
        "the warning names the upgrade: {text}"
    );
}
