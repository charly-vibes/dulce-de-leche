//! Integration tests for the shared tool store (DDL-5e98.1.2, openspec
//! add-tool-environments § Shared Tool Store, design D3).
//!
//! Scenarios bound in .espectacular/changes/add-tool-environments/
//! tool-environments/: checksum-mismatch-refused,
//! two-repos-share-one-artifact, offline-sync-with-populated-store.
//!
//! Purpose: pins the verify-then-rename store install — immutable entries
//! shared across environments, checksum refusal, offline success on a
//! populated store, cargo/npm --root/--prefix entries labeled
//! Unverified-build, and the fleet bundle as an artifact source — against
//! local HTTP fixture servers, never the network.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

use dulce_de_leche::dot_ddl::ToolsLock;
use dulce_de_leche::error::DdlError;
use dulce_de_leche::platform::Platform;
use dulce_de_leche::store::{self, ArtifactSource, BundleLookup, EntryOutcome, UNVERIFIED_BUILD};
use sha2::{Digest, Sha256};

/// A tool-version fixture target key; `ensure_entry` is target-parametric,
/// so the direct-install tests use a literal key.
const TARGET: &str = "linux-amd64";

fn sha256_hex(bytes: &[u8]) -> String {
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

/// A stub release binary whose bytes are executable-shape and stable.
fn fixture_binary(body: &[u8]) -> Vec<u8> {
    format!(
        "#!/bin/sh\necho wai-fixture {}\n",
        String::from_utf8_lossy(body)
    )
    .into_bytes()
}

/// Local HTTP fixture server mapping request paths to bodies and counting
/// served requests (the tests/fleet_pins.rs pattern), so a test can assert
/// exactly how many fetches the store made. Shutdown joins on drop.
struct FixtureServer {
    base: String,
    hits: Arc<AtomicUsize>,
    shutdown: mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn serve(routes: Vec<(&'static str, Vec<u8>)>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_thread = Arc::clone(&hits);
        let routes: Vec<(String, Vec<u8>)> = routes
            .into_iter()
            .map(|(p, b)| (p.to_string(), b))
            .collect();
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
                        let _ = hits_thread.fetch_add(1, Ordering::SeqCst);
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

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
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

/// The lock's target key for the machine the test runs on (the
/// `tools.lock` convention, e.g. `darwin-arm64`).
fn current_target() -> String {
    let platform = Platform::detect().expect("test platform must be supported");
    format!("{}-{}", platform.os.as_str(), platform.arch.as_str())
}

/// Parse a fixture `.ddl/tools.lock` text.
fn lock_of(text: &str) -> ToolsLock {
    ToolsLock::parse(text).unwrap()
}

/// A one-tool lock fixture with a per-target release source.
fn lock_toml(
    tool: &str,
    version: &str,
    target: &str,
    source: &str,
    sha256: Option<&str>,
) -> String {
    let sha = sha256
        .map(|s| format!("sha256 = \"{s}\"\n"))
        .unwrap_or_default();
    format!(
        "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n\n[tools.{tool}]\nversion = \"{version}\"\n\n[tools.{tool}.targets.{target}]\nsource = \"{source}\"\n{sha}"
    )
}

/// Deterministic digest of every file under `root` (sorted relative paths,
/// content-hashed) — the byte-identical assertions.
fn tree_digest(root: &Path) -> String {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let child = format!("{rel}/{name}");
            if path.is_dir() {
                walk(&path, &child, out);
            } else {
                out.push((child, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    if root.is_dir() {
        walk(root, "", &mut files);
    }
    let mut hasher = Sha256::new();
    for (rel, bytes) in files {
        hasher.update(rel.as_bytes());
        hasher.update([0]);
        hasher.update(&bytes);
        hasher.update([1]);
    }
    format!("{:x}", hasher.finalize())
}

/// A minimal local crate producing a binary named `bin_name` — the cargo
/// method fixture (task 2.2).
fn fixture_crate(dir: &Path, bin_name: &str) -> PathBuf {
    let package = dir.join("wai-fixture");
    std::fs::create_dir_all(package.join("src")).unwrap();
    std::fs::write(
        package.join("Cargo.toml"),
        format!(
            "[package]\nname = \"wai-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[[bin]]\nname = \"{bin_name}\"\npath = \"src/main.rs\"\n"
        ),
    )
    .unwrap();
    std::fs::write(
        package.join("src/main.rs"),
        "fn main() {\n    println!(\"store-fixture\");\n}\n",
    )
    .unwrap();
    package
}

/// Install a release entry from `server` and return its entry path.
fn install_release_entry(store: &Path, server: &FixtureServer, sha256: Option<&str>) -> PathBuf {
    let source = ArtifactSource::Release {
        url: server.url("/wai.tar.gz"),
        sha256: sha256.map(str::to_string),
        provenance: None,
        contract_sha256: None,
    };
    let outcome = store::ensure_entry(store, "wai", "2026.12.2", TARGET, &source, false).unwrap();
    assert_eq!(outcome, EntryOutcome::Installed);
    store::entry_path(store, "wai", "2026.12.2", TARGET)
}

/// Scenario: Checksum mismatch refused
/// WHEN a downloaded artifact's sha256 differs from the lock
/// THEN ddl discards it, exits with code 1, and leaves any existing store
/// entry untouched
#[test]
fn store_checksum_mismatch_refused() {
    let payload = fixture_binary(b"good");
    let good_archive = tar_gz(&[("wai", &payload)]);
    let good_sha = sha256_hex(&good_archive);
    let wrong_sha = "a".repeat(64);

    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let store = store::store_root(&home);

    // A fresh install whose bytes diverge from the recorded digest is
    // refused and creates no entry — the store stays untouched.
    let server = FixtureServer::serve(vec![("/wai.tar.gz", good_archive.clone())]);
    let source = ArtifactSource::Release {
        url: server.url("/wai.tar.gz"),
        sha256: Some(wrong_sha.clone()),
        provenance: None,
        contract_sha256: None,
    };
    let error = store::ensure_entry(&store, "wai", "2026.12.2", TARGET, &source, false)
        .expect_err("a checksum mismatch must refuse the install");
    assert!(
        matches!(error, DdlError::ChecksumMismatch { .. }),
        "mismatch must surface as ChecksumMismatch (exit 1 at the CLI), got: {error}"
    );
    assert!(
        !store::entry_path(&store, "wai", "2026.12.2", TARGET).exists(),
        "the refused download must not produce a store entry"
    );
    assert_eq!(server.hits(), 1);

    let entry = install_release_entry(&store, &server, Some(&good_sha));
    let before = tree_digest(&store);
    let bad_server = FixtureServer::serve(vec![("/wai.tar.gz", b"tampered".to_vec())]);
    let bad_source = ArtifactSource::Release {
        url: bad_server.url("/wai.tar.gz"),
        sha256: Some(wrong_sha),
        provenance: None,
        contract_sha256: None,
    };
    let outcome =
        store::ensure_entry(&store, "wai", "2026.12.2", TARGET, &bad_source, false).unwrap();
    assert_eq!(outcome, EntryOutcome::Present);
    assert_eq!(
        bad_server.hits(),
        0,
        "an installed entry is never re-fetched"
    );
    assert_eq!(
        tree_digest(&store),
        before,
        "an existing store entry must stay byte-identical"
    );
    assert_eq!(
        std::fs::read(store::entry_binary(&entry, "wai")).unwrap(),
        payload
    );
}

/// Scenario: Two repos share one artifact
/// WHEN two repositories lock `wai = "2026.12.2"`
/// THEN the artifact is downloaded and stored once
/// AND both repositories execute the same stored binary
#[test]
fn share_two_repos_share_one_artifact() {
    let payload = fixture_binary(b"shared");
    let archive = tar_gz(&[("wai", &payload)]);
    let sha = sha256_hex(&archive);

    let server = FixtureServer::serve(vec![("/wai_2026.12.2_linux_amd64.tar.gz", archive)]);
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let repo_a = temp.path().join("repo-a");
    let repo_b = temp.path().join("repo-b");
    let target = current_target();
    for repo in [&repo_a, &repo_b] {
        std::fs::create_dir_all(repo.join(".ddl")).unwrap();
        std::fs::write(
            repo.join(".ddl/tools.lock"),
            lock_toml(
                "wai",
                "2026.12.2",
                &target,
                &server.url("/wai_2026.12.2_linux_amd64.tar.gz"),
                Some(&sha),
            ),
        )
        .unwrap();
    }
    let lock_a = lock_of(&std::fs::read_to_string(repo_a.join(".ddl/tools.lock")).unwrap());
    let lock_b = lock_of(&std::fs::read_to_string(repo_b.join(".ddl/tools.lock")).unwrap());

    let first = store::ensure_locked_entries(&lock_a, &home, false).unwrap();
    assert_eq!(first.installed, vec!["wai 2026.12.2"]);
    assert_eq!(
        server.hits(),
        1,
        "the artifact must be fetched exactly once"
    );

    let second = store::ensure_locked_entries(&lock_b, &home, false).unwrap();
    assert!(second.installed.is_empty());
    assert_eq!(second.present, vec!["wai 2026.12.2"]);
    assert_eq!(server.hits(), 1, "a shared entry must never be re-fetched");

    let entry = store::entry_path(&store::store_root(&home), "wai", "2026.12.2", &target);
    assert!(
        store::entry_installed(&entry),
        "both repositories must resolve the same installed entry"
    );
    assert_eq!(
        std::fs::read(store::entry_binary(&entry, "wai")).unwrap(),
        payload,
        "both repositories execute the same stored binary"
    );
}

/// Scenario: Offline sync with populated store
/// WHEN the network is unavailable and every locked artifact is already in
/// the store
/// THEN `ddl sync` succeeds without network access
///
/// Arrangement: the store is populated from the local fixture once, then
/// the fixture server is dropped and the lock's source points at an
/// unroutable address.
#[test]
fn offline_sync_with_populated_store() {
    let payload = fixture_binary(b"offline");
    let archive = tar_gz(&[("wai", &payload)]);
    let sha = sha256_hex(&archive);

    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let target = current_target();

    let server = FixtureServer::serve(vec![("/wai.tar.gz", archive)]);
    let populated = lock_of(&lock_toml(
        "wai",
        "2026.12.2",
        &target,
        &server.url("/wai.tar.gz"),
        Some(&sha),
    ));
    // The fixture server is an in-process listener; a Windows TCP accept
    // can reset the first connection under runner load (10054 on CI) —
    // bounded retry before giving up.
    let mut attempts = 0;
    let report = loop {
        match store::ensure_locked_entries(&populated, &home, false) {
            Ok(report) => break report,
            Err(dulce_de_leche::error::DdlError::Network(_)) if attempts < 2 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(e) => panic!("ensure_locked_entries must fetch and install: {e}"),
        }
    };
    assert_eq!(report.installed, vec!["wai 2026.12.2"]);
    drop(server);

    let offline = lock_of(&lock_toml(
        "wai",
        "2026.12.2",
        &target,
        "http://127.0.0.1:9/wai.tar.gz",
        Some(&sha),
    ));
    let report = store::ensure_locked_entries(&offline, &home, false)
        .expect("sync must succeed offline when every locked artifact is in the store");
    assert!(report.installed.is_empty());
    assert_eq!(report.present, vec!["wai 2026.12.2"]);

    let entry = store::entry_path(&store::store_root(&home), "wai", "2026.12.2", &target);
    assert_eq!(
        std::fs::read(store::entry_binary(&entry, "wai")).unwrap(),
        payload,
        "the populated store serves the locked binary offline"
    );
}

/// A release install lands the binary at `bin/<tool>` beside an
/// identity.json carrying the verified digests (task 2.1: staged,
/// verify-then-rename install with identity.json).
#[test]
fn store_install_writes_identity_and_binary() {
    let payload = fixture_binary(b"identity");
    let archive = tar_gz(&[("wai", &payload)]);
    let sha = sha256_hex(&archive);
    let server = FixtureServer::serve(vec![("/wai.tar.gz", archive)]);

    let temp = tempfile::tempdir().unwrap();
    let store = store::store_root(&temp.path().join("home"));
    let entry = install_release_entry(&store, &server, Some(&sha));

    let binary = store::entry_binary(&entry, "wai");
    assert!(binary.ends_with(Path::new("bin").join(if cfg!(windows) { "wai.exe" } else { "wai" })));
    assert_eq!(std::fs::read(&binary).unwrap(), payload);

    let identity: store::StoreIdentity =
        serde_json::from_str(&std::fs::read_to_string(entry.join("identity.json")).unwrap())
            .unwrap();
    assert_eq!(identity.tool, "wai");
    assert_eq!(identity.version, "2026.12.2");
    assert_eq!(identity.target, TARGET);
    assert_eq!(identity.sha256.as_deref(), Some(sha.as_str()));
    assert_eq!(
        identity.source.as_deref(),
        Some(server.url("/wai.tar.gz").as_str())
    );
    assert_eq!(identity.verification, "verified");
    assert_eq!(server.hits(), 1);

    // A second ensure for the same triple is Present, never a re-download.
    let source = ArtifactSource::Release {
        url: server.url("/wai.tar.gz"),
        sha256: Some(sha),
        provenance: None,
        contract_sha256: None,
    };
    let outcome = store::ensure_entry(&store, "wai", "2026.12.2", TARGET, &source, false).unwrap();
    assert_eq!(outcome, EntryOutcome::Present);
    assert_eq!(server.hits(), 1);
}

/// Task 2.2 (design D3): cargo-only tools install with `--root` into a
/// store entry, and the entry is labeled `Unverified-build`.
#[test]
fn method_cargo_fixture_installs_with_root() {
    let temp = tempfile::tempdir().unwrap();
    let store = store::store_root(&temp.path().join("home"));
    let entry = store::entry_path(&store, "wai", "2026.12.2", TARGET);

    let registry_args = store::cargo_entry_args("wai-cli", "2026.12.2", &entry);
    assert_eq!(
        registry_args,
        vec![
            "install".to_string(),
            "--root".to_string(),
            entry.display().to_string(),
            "wai-cli".to_string(),
            "--version".to_string(),
            "2026.12.2".to_string(),
            "--locked".to_string(),
        ],
        "the registry install ddl runs for a cargo-only entry (design D3)"
    );

    let package = fixture_crate(temp.path(), "wai");
    let offline_args = vec![
        "install".to_string(),
        "--path".to_string(),
        package.display().to_string(),
        "--root".to_string(),
        entry.display().to_string(),
    ];
    let outcome =
        store::ensure_cargo_entry(&store, "wai", "2026.12.2", TARGET, &offline_args).unwrap();
    assert_eq!(outcome, EntryOutcome::Installed);

    let binary = store::entry_binary(&entry, "wai");
    assert!(
        binary.exists(),
        "cargo's --root layout must place bin/<tool>"
    );
    let identity: store::StoreIdentity =
        serde_json::from_str(&std::fs::read_to_string(entry.join("identity.json")).unwrap())
            .unwrap();
    assert_eq!(identity.method.as_deref(), Some("cargo install"));
    assert_eq!(identity.verification, UNVERIFIED_BUILD);
    assert_eq!(identity.sha256, None);

    // Installed-once: a second ensure never re-runs cargo.
    let outcome =
        store::ensure_cargo_entry(&store, "wai", "2026.12.2", TARGET, &offline_args).unwrap();
    assert_eq!(outcome, EntryOutcome::Present);
}

/// The npm entry arguments ddl runs for an npm tool (design D3:
/// `npm install --prefix <entry> <pkg>@<version>`).
#[test]
fn method_npm_entry_args_use_prefix() {
    let temp = tempfile::tempdir().unwrap();
    let entry = store::entry_path(
        &store::store_root(&temp.path().join("home")),
        "openspec",
        "7.3.0",
        TARGET,
    );
    assert_eq!(
        store::npm_entry_args("@fission-ai/openspec", "7.3.0", &entry),
        vec![
            "install".to_string(),
            "--prefix".to_string(),
            entry.display().to_string(),
            "@fission-ai/openspec@7.3.0".to_string(),
        ]
    );
}

/// Task 2.2 (design D3): npm tools install with `--prefix` into a store
/// entry, the shim-facing `bin/<tool>` is bound from the npm bin, and the
/// entry is labeled `Unverified-build`. Runs through a fixture `npm`
/// executable on PATH in a subprocess of this test binary.
#[cfg(unix)]
#[test]
fn method_npm_fixture_installs_with_prefix() {
    let child_dir = std::env::var("TOOL_STORE_NPM_FIXTURE_DIR").ok();
    let Some(base) = child_dir else {
        // Parent process: re-run this test with a fixture `npm` first on
        // PATH and the fixture root handed over via env.
        let temp = tempfile::tempdir().unwrap();
        let stub = install_stub_npm(temp.path());
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "method_npm_fixture_installs_with_prefix"])
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    stub.display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env("TOOL_STORE_NPM_FIXTURE", "1")
            .env("TOOL_STORE_NPM_FIXTURE_DIR", temp.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "fixture npm install failed:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let entry = store::entry_path(
            &store::store_root(&temp.path().join("home")),
            "openspec",
            "7.3.0",
            TARGET,
        );
        assert!(
            store::entry_binary(&entry, "openspec").exists(),
            "the npm bin must be bound at bin/<tool> for the shim"
        );
        // The bound bin must RUN: the launcher resolves its relative
        // import inside the package tree, so the bind has to preserve
        // that context (a bare copy out of node_modules fails with
        // ERR_MODULE_NOT_FOUND — the DDL-5f0m rollout hit it on
        // openspec 2.1.0).
        let bound = entry.join("bin").join("openspec");
        let run = std::process::Command::new(&bound).output().unwrap();
        assert!(
            run.status.success(),
            "the bound npm bin must run in place: {} {}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert!(
            String::from_utf8_lossy(&run.stdout).contains("marker-openspec"),
            "the bound bin executed the real launcher: {}",
            String::from_utf8_lossy(&run.stdout)
        );
        let identity: store::StoreIdentity =
            serde_json::from_str(&std::fs::read_to_string(entry.join("identity.json")).unwrap())
                .unwrap();
        assert_eq!(identity.method.as_deref(), Some("npm install"));
        assert_eq!(identity.verification, UNVERIFIED_BUILD);
        assert_eq!(identity.sha256, None);

        let argv = std::fs::read_to_string(entry.join(".fixture-npm-argv.log")).unwrap();
        assert!(
            argv.lines().any(|l| l == "--prefix"),
            "ddl must pass --prefix to npm, argv was: {argv}"
        );
        assert!(
            argv.lines().any(|l| l == entry.display().to_string()),
            "the --prefix must point at the store entry, argv was: {argv}"
        );
        assert!(
            argv.lines().any(|l| l == "@fission-ai/openspec@7.3.0"),
            "npm must receive the exact locked package@version, argv was: {argv}"
        );
        return;
    };

    // Child process: the real entry install against the fixture npm.
    let base = PathBuf::from(base);
    let store = store::store_root(&base.join("home"));
    let entry = store::entry_path(&store, "openspec", "7.3.0", TARGET);
    let args = store::npm_entry_args("@fission-ai/openspec", "7.3.0", &entry);
    let outcome = store::ensure_npm_entry(&store, "openspec", "7.3.0", TARGET, &args).unwrap();
    assert_eq!(outcome, EntryOutcome::Installed);
}

/// Write a fixture `npm` executable that records its argv (under the
/// prefix, since ddl's child policy drops unknown environment variables)
/// and materializes the `.bin` entry a real npm install creates under
/// `--prefix`, named after the requested package's binary.
#[cfg(unix)]
fn install_stub_npm(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = bin.join("npm");
    // Realistic npm layout: the launcher lives INSIDE the package tree
    // (node_modules/@scope/pkg/bin/) as an ESM-style script sourcing its
    // sibling dist/ by a path relative to itself, and node_modules/.bin/
    // holds a symlink to it. A bind that copies the launcher out of the
    // tree breaks the relative import (ERR_MODULE_NOT_FOUND) — the exact
    // openspec 2.1.0 failure the DDL-5f0m rollout hit.
    std::fs::write(
        &script,
        "#!/bin/sh\n# fixture npm: record argv, materialize the real npm layout\nprefix=\"\"\npkg=\"\"\nprev=\"\"\nfor arg in \"$@\"; do\n  if [ \"$prev\" = \"--prefix\" ]; then prefix=\"$arg\"; fi\n  case \"$arg\" in *@*) pkg=\"$arg\";; esac\n  prev=\"$arg\"\ndone\nbin=\"${pkg%@*}\"\nbin=\"${bin##*/}\"\npkgdir=\"$prefix/node_modules/fixtures/$bin\"\nmkdir -p \"$prefix/node_modules/.bin\" \"$pkgdir/bin\" \"$pkgdir/dist\" || exit 1\nprintf '%s\\n' \"$@\" > \"$prefix/.fixture-npm-argv.log\" || exit 1\nprintf '#!/bin/sh\\ndir=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\\n. \"$dir/../dist/cli.js\"\\n' > \"$pkgdir/bin/$bin\" || exit 1\nprintf 'echo \"marker-%s\"\\n' \"$bin\" > \"$pkgdir/dist/cli.js\" || exit 1\nchmod +x \"$pkgdir/bin/$bin\" \"$pkgdir/dist/cli.js\" || exit 1\nln -sf \"$pkgdir/bin/$bin\" \"$prefix/node_modules/.bin/$bin\" || exit 1\nexit 0\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// Build a fleet-bundle fixture: the bundle archive plus the manifest that
/// binds the tool's embedded archive digest (add-fleet-bundle-distribution).
fn fleet_bundle_fixture(
    tool: &str,
    version: &str,
    payload: &[u8],
    manifest_version: Option<&str>,
    tamper: bool,
) -> (Vec<u8>, String) {
    let asset = format!("{tool}_{version}_linux_amd64.tar.gz");
    let binding = tar_gz(&[(tool, payload)]);
    let archive_sha = sha256_hex(&binding);
    let embedded = if tamper {
        b"tampered-bytes".to_vec()
    } else {
        payload.to_vec()
    };
    let archive = tar_gz(&[(tool, &embedded)]);
    let manifest_version = manifest_version.unwrap_or(version);
    let manifest = format!(
        "{{\"tools\":{{\"{tool}\":{{\"version\":\"{manifest_version}\",\"archive_sha256\":\"{archive_sha}\",\"checksums_txt_sha256\":null,\"contract_sha256\":null}}}}}}"
    );
    let bundle = tar_gz(&[
        ("fleet-manifest.json", manifest.as_bytes()),
        (asset.as_str(), &archive),
    ]);
    (bundle, archive_sha)
}

/// Task 2.4: the fleet bundle serves the store entry without touching the
/// per-tool release source (the bundle is the artifact source when
/// present).
#[test]
fn bundle_fixture_serves_the_store() {
    let payload = fixture_binary(b"bundled");
    let (bundle, archive_sha) = fleet_bundle_fixture("wai", "2026.12.2", &payload, None, false);
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("home");
    let target = current_target();
    // The per-tool source is unroutable: only the bundle may serve bytes.
    let lock = lock_of(&lock_toml(
        "wai",
        "2026.12.2",
        &target,
        "http://127.0.0.1:9/wai.tar.gz",
        None,
    ));

    let bundle_url = "http://127.0.0.1:9/fleet.tar.gz";
    let report = store::ensure_locked_entries_from_bundle(
        &lock,
        &home,
        |_| Ok((bundle_url.to_string(), bundle.clone())),
        false,
    )
    .unwrap();
    assert_eq!(report.installed, vec!["wai 2026.12.2"]);

    let entry = store::entry_path(&store::store_root(&home), "wai", "2026.12.2", &target);
    assert_eq!(
        std::fs::read(store::entry_binary(&entry, "wai")).unwrap(),
        payload,
        "the bundle's embedded archive must be stored byte-identical"
    );
    let identity: store::StoreIdentity =
        serde_json::from_str(&std::fs::read_to_string(entry.join("identity.json")).unwrap())
            .unwrap();
    assert_eq!(identity.sha256.as_deref(), Some(archive_sha.as_str()));
    assert_eq!(identity.source.as_deref(), Some(bundle_url));
}

/// Task 2.4: a bundle entry whose archive diverges from its manifest
/// binding — or whose pinned version disagrees with the lock — is refused
/// and the per-tool source is consulted instead (fail-closed).
#[test]
fn bundle_fixture_refuses_tampered_and_stale_entries() {
    let payload = fixture_binary(b"bundle-verified");
    let temp = tempfile::tempdir().unwrap();
    let target = current_target();

    for (case, manifest_version, tamper) in [
        ("tampered-archive", None, true),
        ("version-disagreement", Some("9.9.9"), false),
    ] {
        let (bundle, _) =
            fleet_bundle_fixture("wai", "2026.12.2", &payload, manifest_version, tamper);
        let lookup = store::fleet_bundle_source(&bundle, "bundle-source", "wai", "2026.12.2");
        assert!(
            matches!(lookup, BundleLookup::Miss(_)),
            "{case}: the bundle entry must be refused, got {lookup:?}"
        );

        let home = temp.path().join(case);
        let lock = lock_of(&lock_toml(
            "wai",
            "2026.12.2",
            &target,
            "http://127.0.0.1:9/wai.tar.gz",
            None,
        ));
        store::ensure_locked_entries_from_bundle(
            &lock,
            &home,
            |_| Ok(("bundle-source".to_string(), bundle.clone())),
            false,
        )
        .expect_err(&format!(
            "{case}: refusal must fall back to the per-tool source, which is unroutable"
        ));
        assert!(
            !store::entry_path(&store::store_root(&home), "wai", "2026.12.2", &target).exists(),
            "{case}: a refused bundle entry must not create a store entry"
        );
    }
}

/// bootstrap § Windows binary placement (DDL-5e98.1.5, tasks 3.7): the
/// shim for a tool lands in `<ddl home>/shims/` as `<tool>.exe` on Windows
/// (bare name on POSIX) — a hardlink of the running binary, with the copy
/// fallback where links are refused, and never a symlink or junction.
#[test]
fn windows_binary_placement_places_the_shim_in_the_shims_dir() {
    let home = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();

    let shim = store::install_shim_at(home.path(), "wai", &exe).unwrap();

    let expected = home
        .path()
        .join("shims")
        .join(if cfg!(windows) { "wai.exe" } else { "wai" });
    assert_eq!(shim, expected, "the shim lands under the shims directory");
    assert!(shim.is_file(), "the shim exists at {:?}", shim);
    assert_eq!(
        fs::read(&shim).unwrap(),
        fs::read(&exe).unwrap(),
        "the shim carries the running binary's bytes (hardlink or copy)"
    );
    assert!(
        !fs::symlink_metadata(&shim)
            .unwrap()
            .file_type()
            .is_symlink(),
        "shims are hardlinks or copies, never symlinks"
    );

    let replaced = store::install_shim_at(home.path(), "wai", &exe).unwrap();
    assert_eq!(replaced, shim, "re-placement targets the same file");
}

/// bootstrap § Windows binary placement: without `DDL_HOME`, the shared
/// store lives under `%LOCALAPPDATA%\ddl\` (design D3, tasks 3.7).
#[cfg(windows)]
#[test]
#[serial_test::serial]
fn windows_binary_placement_default_store_home_under_localappdata() {
    let appdata = tempfile::tempdir().unwrap();
    let saved_ddl_home = std::env::var("DDL_HOME").ok();
    let saved_localappdata = std::env::var("LOCALAPPDATA").ok();
    unsafe {
        std::env::remove_var("DDL_HOME");
        std::env::set_var("LOCALAPPDATA", appdata.path());
    }
    let home = store::ddl_home().unwrap();
    unsafe {
        match saved_ddl_home {
            Some(value) => std::env::set_var("DDL_HOME", value),
            None => std::env::remove_var("DDL_HOME"),
        }
        match saved_localappdata {
            Some(value) => std::env::set_var("LOCALAPPDATA", value),
            None => std::env::remove_var("LOCALAPPDATA"),
        }
    }
    assert_eq!(
        home,
        appdata.path().join("ddl"),
        "the default home is %LOCALAPPDATA%\\ddl"
    );
    let shim = store::install_shim_at(&home, "wai", &std::env::current_exe().unwrap()).unwrap();
    assert!(
        shim.starts_with(appdata.path().join("ddl").join("shims")),
        "the shim is placed under %LOCALAPPDATA%\\ddl\\shims: {shim:?}"
    );
}
