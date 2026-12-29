//! Integration tests for store garbage collection (DDL-5e98.1.11, openspec
//! add-tool-environments § Shared Tool Store scenario *Unused entries
//! collected*, tasks 7.1, design D3).
//!
//! Purpose: pins `ddl gc` against a two-branch git fixture — entries locked
//! by the working tree, by any local branch of a registered environment, or
//! by the global default environment survive; everything else is removed
//! with the reclaimed size reported; vanished environments are pruned and
//! `ddl sync` records the environments it served.
//! Responsibilities: build real git fixtures with per-branch locks, install
//! store entries from local fixture servers (never the network), and assert
//! the gc keep/drop/prune/report behavior end to end.
//! Rationale (design D3, disk-growth risk): the dangerous gc failure is
//! dropping a version that only an unmerged branch locks, so that survival
//! is the centerpiece fixture; the environment registry and its
//! deterministic update are pinned alongside because gc decisions are only
//! as safe as the registry they read.

mod common;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use assert_cmd::Command;
use dulce_de_leche::platform::Platform;
use dulce_de_leche::store::{self, ArtifactSource, EntryOutcome};
use sha2::{Digest, Sha256};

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
        "#!/bin/sh\necho gc-fixture {}\n",
        String::from_utf8_lossy(body)
    )
    .into_bytes()
}

/// Local HTTP fixture server mapping request paths to bodies (the
/// tests/tool_store.rs pattern), so store entries install without network.
/// Shutdown joins on drop.
struct FixtureServer {
    base: String,
    shutdown: mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl FixtureServer {
    fn serve(routes: Vec<(&'static str, Vec<u8>)>) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();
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
            shutdown: shutdown_tx,
            join: Some(join),
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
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

/// The store entry target key for the machine the test runs on (the
/// `tools.lock` convention, e.g. `darwin-arm64`).
fn current_target() -> String {
    let platform = Platform::detect().expect("test platform must be supported");
    format!("{}-{}", platform.os.as_str(), platform.arch.as_str())
}

/// A one-tool `.ddl/tools.lock` fixture with a per-target release source
/// (the schema-1 shape `ddl sync` writes and every reader parses).
fn lock_toml(tool: &str, version: &str, target: &str, source: &str, sha256: &str) -> String {
    format!(
        "# Tool lock — written by `ddl sync`; commit it.\nschema = 1\n\n[tools.{tool}]\nversion = \"{version}\"\n\n[tools.{tool}.targets.{target}]\nsource = \"{source}\"\nsha256 = \"{sha256}\"\n"
    )
}

/// Run a git command in `repo` with a pinned fixture identity, the
/// hermetic global config, and no signing; panics on failure.
fn git(repo: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args([
            "-c",
            "user.name=ddl-store-gc",
            "-c",
            "user.email=ddl-store-gc@test",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .current_dir(repo)
        .status()
        .expect("git runs");
    assert!(
        status.success(),
        "git {args:?} failed in {}",
        repo.display()
    );
}

/// Write `.ddl/tools.lock` pinning `tool` at `version` for the current
/// target, served from `source` with digest `sha256`.
fn write_lock(repo: &Path, tool: &str, version: &str, source: &str, sha256: &str) {
    let ddl = repo.join(".ddl");
    std::fs::create_dir_all(&ddl).unwrap();
    std::fs::write(
        ddl.join("tools.lock"),
        lock_toml(tool, version, &current_target(), source, sha256),
    )
    .unwrap();
}

/// Commit the current tree state on a new branch `name` (or the current
/// branch when `name` is None).
fn commit(repo: &Path, message: &str, name: Option<&str>) {
    git(repo, &["add", "-A"]);
    if let Some(name) = name {
        git(repo, &["checkout", "-b", name]);
    }
    git(repo, &["commit", "--allow-empty", "-m", message]);
}

/// Install a release entry for `(tool, version)` from `server` and return
/// the entry path.
fn install_entry(
    store_root: &Path,
    server: &FixtureServer,
    tool: &str,
    version: &str,
    sha256: &str,
) -> PathBuf {
    let source = ArtifactSource::Release {
        url: server.url(&format!("/{tool}-{version}.tar.gz")),
        sha256: Some(sha256.to_string()),
        provenance: None,
        contract_sha256: None,
    };
    let outcome =
        store::ensure_entry(store_root, tool, version, &current_target(), &source, false).unwrap();
    assert_eq!(outcome, EntryOutcome::Installed);
    store::entry_path(store_root, tool, version, &current_target())
}

/// Total bytes of every regular file under `dir` (store entries hold no
/// links by design).
fn dir_size(dir: &Path) -> u64 {
    if dir.is_file() {
        return std::fs::metadata(dir).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                total += dir_size(&path);
            } else {
                total += std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

/// Scenario: Unused entries collected
/// WHEN user runs `ddl gc`
/// THEN ddl keeps every store entry referenced by the global default
/// environment, or by `.ddl/tools.lock` in the working tree or on any
/// local branch of a registered environment
/// AND removes all other entries and reports what was removed and the
/// space reclaimed
#[test]
fn gc_unused_entries_collected() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("ddl-home");
    let store = store::store_root(&home);

    let kept_archive = tar_gz(&[("wai", &fixture_binary(b"working-tree"))]);
    let kept_sha = sha256_hex(&kept_archive);
    let branch_archive = tar_gz(&[("wai", &fixture_binary(b"branch-only"))]);
    let branch_sha = sha256_hex(&branch_archive);
    let stray_archive = tar_gz(&[("zz-gc-fixture", &fixture_binary(b"stray"))]);
    let stray_sha = sha256_hex(&stray_archive);
    let server = FixtureServer::serve(vec![
        ("/wai-2026.12.2.tar.gz", kept_archive),
        ("/wai-2026.12.3.tar.gz", branch_archive),
        ("/zz-gc-fixture-9.9.9.tar.gz", stray_archive),
    ]);

    let repo = temp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init"]);
    write_lock(
        &repo,
        "wai",
        "2026.12.2",
        &server.url("/wai-2026.12.2.tar.gz"),
        &kept_sha,
    );
    commit(&repo, "lock the working-tree version", None);
    git(&repo, &["branch", "-M", "main"]);
    write_lock(
        &repo,
        "wai",
        "2026.12.3",
        &server.url("/wai-2026.12.3.tar.gz"),
        &branch_sha,
    );
    commit(&repo, "lock the branch-only version", Some("next"));
    git(&repo, &["checkout", "main"]);
    assert!(repo.join(".ddl/tools.lock").exists(), "fixture re-checkout");

    let stray_entry = install_entry(&store, &server, "zz-gc-fixture", "9.9.9", &stray_sha);
    let kept_entry = install_entry(&store, &server, "wai", "2026.12.2", &kept_sha);
    let branch_entry = install_entry(&store, &server, "wai", "2026.12.3", &branch_sha);
    let stray_bytes = dir_size(&stray_entry);
    assert!(
        stray_bytes > 0,
        "the stray entry must have bytes to reclaim"
    );

    store::record_environment(&home, &repo.join(".ddl/tools.lock")).unwrap();

    let report = store::gc_store(&store, &home).unwrap();

    assert_eq!(
        report.dropped,
        vec![format!("zz-gc-fixture 9.9.9 {}", current_target())],
        "gc must report exactly what it removed"
    );
    assert_eq!(report.reclaimed_bytes, stray_bytes, "space reclaimed");
    assert_eq!(report.kept, 2, "both locked versions survive");
    assert!(report.pruned_environments.is_empty());

    assert!(
        !store::entry_installed(&stray_entry),
        "the unreferenced entry must be gone"
    );
    assert!(
        store::entry_installed(&kept_entry),
        "the working-tree version must survive gc"
    );
    assert!(
        store::entry_installed(&branch_entry),
        "the version locked only on the non-checked-out branch must survive gc"
    );
    drop(server);
}

/// A registered environment whose working tree is gone is pruned and its
/// exclusively locked entries are collected; the registry rewrite is
/// deterministic.
#[test]
fn gc_drops_vanished_environments() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("ddl-home");
    let store = store::store_root(&home);

    let live_archive = tar_gz(&[("wai", &fixture_binary(b"live"))]);
    let live_sha = sha256_hex(&live_archive);
    let vanished_archive = tar_gz(&[("gc-vanish", &fixture_binary(b"vanished"))]);
    let vanished_sha = sha256_hex(&vanished_archive);
    let server = FixtureServer::serve(vec![
        ("/wai-2026.12.2.tar.gz", live_archive),
        ("/gc-vanish-0.1.0.tar.gz", vanished_archive),
    ]);

    let live_repo = temp.path().join("live");
    std::fs::create_dir_all(&live_repo).unwrap();
    git(&live_repo, &["init"]);
    write_lock(
        &live_repo,
        "wai",
        "2026.12.2",
        &server.url("/wai-2026.12.2.tar.gz"),
        &live_sha,
    );
    commit(&live_repo, "live environment", None);

    let gone_repo = temp.path().join("gone");
    std::fs::create_dir_all(&gone_repo).unwrap();
    git(&gone_repo, &["init"]);
    write_lock(
        &gone_repo,
        "gc-vanish",
        "0.1.0",
        &server.url("/gc-vanish-0.1.0.tar.gz"),
        &vanished_sha,
    );
    commit(&gone_repo, "environment about to vanish", None);

    let live_entry = install_entry(&store, &server, "wai", "2026.12.2", &live_sha);
    let gone_entry = install_entry(&store, &server, "gc-vanish", "0.1.0", &vanished_sha);
    store::record_environment(&home, &live_repo.join(".ddl/tools.lock")).unwrap();
    store::record_environment(&home, &gone_repo.join(".ddl/tools.lock")).unwrap();
    let before = std::fs::read(store::environments_path(&home)).unwrap();
    store::record_environment(&home, &live_repo.join(".ddl/tools.lock")).unwrap();
    let after_repeat = std::fs::read(store::environments_path(&home)).unwrap();
    assert_eq!(
        before, after_repeat,
        "re-recording a served lock is a no-op"
    );

    let gone_lock = std::fs::canonicalize(gone_repo.join(".ddl/tools.lock"))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    std::fs::remove_dir_all(&gone_repo).unwrap();

    let report = store::gc_store(&store, &home).unwrap();

    assert_eq!(report.pruned_environments, vec![gone_lock]);
    assert_eq!(
        report.dropped,
        vec![format!("gc-vanish 0.1.0 {}", current_target())]
    );
    assert_eq!(report.kept, 1);
    assert!(
        store::entry_installed(&live_entry),
        "live environment keeps its entry"
    );
    assert!(
        !store::entry_installed(&gone_entry),
        "vanished environment's entry is collected"
    );

    let registry = store::load_environments(&store::environments_path(&home)).unwrap();
    let live_lock = std::fs::canonicalize(live_repo.join(".ddl/tools.lock"))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        registry.environments,
        [live_lock]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
    );
    drop(server);
}

/// `ddl sync` records the environment it served in
/// `<ddl home>/environments.toml`, deterministically (tasks 7.1).
#[test]
fn gc_sync_records_environments() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("ddl-home");
    let repo = temp.path().join("repo");
    std::fs::create_dir_all(repo.join(".ddl")).unwrap();
    std::fs::write(
        repo.join(".ddl/tools.toml"),
        "[tools]\nwai = \"2026.12.2\"\n",
    )
    .unwrap();
    write_lock(
        &repo,
        "wai",
        "2026.12.2",
        "https://example.invalid/wai.tar.gz",
        &"a".repeat(64),
    );

    let mut sync = Command::cargo_bin("ddl").unwrap();
    sync.arg("sync")
        .env("DDL_HOME", &home)
        .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config())
        .current_dir(&repo);
    sync.assert().success();

    let registry_path = store::environments_path(&home);
    let served = std::fs::canonicalize(repo.join(".ddl/tools.lock"))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let first = std::fs::read(&registry_path).expect("sync must write environments.toml");
    let text = String::from_utf8(first.clone()).unwrap();
    assert!(
        text.contains("schema = 1"),
        "registry carries a schema: {text}"
    );
    assert!(
        text.contains(&served),
        "registry records the served lock: {text}"
    );

    sync.assert().success();
    let second = std::fs::read(&registry_path).unwrap();
    assert_eq!(
        first, second,
        "syncing an unchanged environment is byte-identical"
    );
}

// ===================== stubs_ (openspec add-agent-doc-stubs, task 2.3)
// =====================
// Scenario: Gc removes orphaned stubs
// WHEN `ddl gc` garbage-collects the last reference of a tool
// THEN the tool's project guide stub and global skill stub are removed in
// the same gc pass; a kept tool's stubs and a captured guide survive.

/// Seed a global `<tool>-guide` skill stub in the sandboxed HOME the way
/// `ddl agents sync --global` would (genesis helper, ddl-owned stamp).
fn seed_global_stub(home: &Path, tool: &str) -> PathBuf {
    let skills = home.join(".claude").join("skills");
    std::fs::create_dir_all(&skills).unwrap();
    genesis::aix::install(
        &genesis::aix::StubParams {
            tool: tool.to_string(),
            skill: format!("{tool}-guide"),
            guide_command: format!("{tool} agents-doc"),
            version: "9.9.9".to_string(),
            content_sha256: "a".repeat(64),
            installer: genesis::aix::InstallIdentity::new("ddl", "9.9.9"),
        },
        &skills,
        false,
        false,
    )
    .expect("seed global stub");
    skills.join(format!("{tool}-guide.md"))
}

#[test]
fn gc_stubs_remove_orphaned_stubs_in_same_pass() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("ddl-home");
    let store = store::store_root(&home);
    let repo = temp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();

    // Two stray tools gc will fully collect; one carries an agents-doc
    // stub, the other a captured guide.
    let zz_archive = tar_gz(&[("zz-gc-fixture", &fixture_binary(b"zz"))]);
    let zz_sha = sha256_hex(&zz_archive);
    let yy_archive = tar_gz(&[("yy-gc-fixture", &fixture_binary(b"yy"))]);
    let yy_sha = sha256_hex(&yy_archive);
    let wai_archive = tar_gz(&[("wai", &fixture_binary(b"kept"))]);
    let wai_sha = sha256_hex(&wai_archive);
    let server = FixtureServer::serve(vec![
        ("/zz-gc-fixture-9.9.9.tar.gz", zz_archive),
        ("/yy-gc-fixture-9.9.9.tar.gz", yy_archive),
        ("/wai-2026.12.2.tar.gz", wai_archive),
    ]);
    install_entry(&store, &server, "zz-gc-fixture", "9.9.9", &zz_sha);
    install_entry(&store, &server, "yy-gc-fixture", "9.9.9", &yy_sha);

    // `wai` stays: the working-tree lock references its version.
    git(&repo, &["init"]);
    write_lock(
        &repo,
        "wai",
        "2026.12.2",
        &server.url("/wai-2026.12.2.tar.gz"),
        &wai_sha,
    );
    commit(&repo, "lock the kept version", None);
    install_entry(&store, &server, "wai", "2026.12.2", &wai_sha);
    store::record_environment(&home, &repo.join(".ddl/tools.lock")).unwrap();

    // Project guides: agents-doc stubs for zz and wai, a captured guide
    // for yy. Global skill stubs for zz and wai.
    let agents_dir = repo.join(".ddl").join("agents");
    std::fs::create_dir_all(&agents_dir).unwrap();
    for (tool, body) in [
        ("zz-gc-fixture", "# zz stub body\n"),
        ("wai", "# wai stub body\n"),
    ] {
        dulce_de_leche::agent_docs::write_guide(
            &agents_dir,
            &dulce_de_leche::agent_docs::Guide::from_agents_doc(tool, body, "9.9.9"),
        )
        .unwrap();
    }
    dulce_de_leche::agent_docs::write_guide(
        &agents_dir,
        &dulce_de_leche::agent_docs::Guide::from_captured("yy-gc-fixture", "captured body", None),
    )
    .unwrap();
    let zz_global = seed_global_stub(&home, "zz-gc-fixture");
    let wai_global = seed_global_stub(&home, "wai");
    assert!(zz_global.exists() && wai_global.exists(), "seed re-check");

    // `ddl gc` end to end: HOME sandboxed so the removal walks this
    // fixture's store, registry, and agent dirs only.
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_ddl_env_assert(&mut cmd);
    common::clean_git_env(&mut cmd);
    cmd.env("HOME", &home);
    cmd.env("DDL_HOME", &home);
    cmd.current_dir(&repo);
    cmd.arg("gc");
    let output = cmd.assert().success().get_output().stdout.clone();
    let text = String::from_utf8_lossy(&output);

    assert!(
        text.contains(&format!("dropped zz-gc-fixture 9.9.9 {}", current_target())),
        "the stray entry is dropped:\n{text}"
    );
    assert!(
        !repo.join(".ddl/agents/zz-gc-fixture.md").exists(),
        "the gc'd tool's project stub is removed"
    );
    assert!(
        !zz_global.exists(),
        "the gc'd tool's global skill stub is removed"
    );
    assert!(
        text.contains("removed stub"),
        "the removal is reported:\n{text}"
    );
    let yy_guide = repo.join(".ddl/agents/yy-gc-fixture.md");
    assert!(yy_guide.exists(), "the captured guide survives");
    assert!(
        text.contains("retained captured guide"),
        "captured retention is reported:\n{text}"
    );
    assert!(
        repo.join(".ddl/agents/wai.md").exists() && wai_global.exists(),
        "a kept tool's stubs survive gc"
    );
}
