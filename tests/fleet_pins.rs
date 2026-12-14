//! Integration tests for fleet pins resolution (DDL-5e98.1.7, openspec
//! add-tool-environments § Fleet Pins Source).
//!
//! Scenarios bound in .espectacular/changes/add-tool-environments/
//! tool-environments/: published-pins-newer-than-embedded, offline.
//!
//! Purpose: pins the published → cache → embedded fallback chain and the
//! `--json` source labels against a real local file server, so a regression
//! in the chain order or the labeling cannot ship silently.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;

use dulce_de_leche::fleet_pins::{self, FleetPinsSource};

/// One-shot HTTP server: answers the first GET with `status` + `body`.
/// Returns the bound URL; `join` the returned handle after dropping the
/// shutdown signal so the test asserts nothing is left dangling.
fn serve_once(
    status_line: &str,
    body: &str,
) -> (String, mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let status_line = status_line.to_string();
    let body = Arc::new(body.to_string());
    let join = std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = sock.read(&mut buf);
        let response = format!(
            "{status_line}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = sock.write_all(response.as_bytes());
        let _ = done_rx.recv();
    });
    (format!("http://{addr}/fleet-pins.toml"), done_tx, join)
}

fn pins_of(text: &str) -> Vec<(String, String)> {
    dulce_de_leche::manifest::parse_fleet_pins(text)
}

fn finish(done: mpsc::Sender<()>, join: std::thread::JoinHandle<()>) {
    drop(done);
    join.join().unwrap();
}

/// ddl home is the repo's `.ddl/` directory (same convention as
/// `compatibility-cache.json`); the pins cache lives beside it.
fn ddl_home(dir: &Path) -> std::path::PathBuf {
    dir.join(".ddl")
}

fn cache_path(dir: &Path) -> std::path::PathBuf {
    ddl_home(dir).join("fleet-pins-cache.toml")
}

#[test]
fn published_pins_newer_than_embedded_are_used_and_cached() {
    let published = "[tools]\nwai = \"2026.12.9\"\npretender = \"0.12.0\"\n";
    let (url, done, join) = serve_once("HTTP/1.1 200 OK", published);
    let dir = tempfile::tempdir().unwrap();

    let resolved = fleet_pins::resolve_from(&ddl_home(dir.path()), &url)
        .expect("published fetch must succeed");

    // THEN ddl uses the published version, not the embedded one.
    let pins = resolved.pins();
    assert_eq!(
        pins.iter()
            .find(|(n, _)| n == "wai")
            .map(|(_, v)| v.as_str()),
        Some("2026.12.9"),
        "published pin must win over the embedded copy"
    );
    assert_eq!(resolved.source, FleetPinsSource::Published);
    assert_eq!(resolved.source.label(), "published");

    let cached = std::fs::read_to_string(cache_path(dir.path())).unwrap();
    assert_eq!(
        pins_of(&cached),
        pins_of(published),
        "THEN the cache is refreshed with the published content"
    );

    finish(done, join);
}

#[test]
fn offline_uses_the_cached_pins_and_labels_the_source() {
    let cached = "[tools]\nwai = \"2026.12.6\"\n";
    let (url, done, join) = serve_once("HTTP/1.1 404 Not Found", "not found");
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".ddl")).unwrap();
    std::fs::write(dir.path().join(".ddl/fleet-pins-cache.toml"), cached).unwrap();

    let resolved =
        fleet_pins::resolve_from(&ddl_home(dir.path()), &url).expect("cache fallback must succeed");

    assert_eq!(
        resolved.pins(),
        pins_of(cached),
        "offline resolution must serve the cache"
    );
    assert_eq!(resolved.source, FleetPinsSource::Cache);
    assert_eq!(resolved.source.label(), "cache");

    finish(done, join);
}

#[test]
fn offline_without_cache_falls_back_to_the_embedded_copy() {
    let (url, done, join) = serve_once("HTTP/1.1 404 Not Found", "not found");
    let dir = tempfile::tempdir().unwrap();

    let resolved = fleet_pins::resolve_from(&ddl_home(dir.path()), &url)
        .expect("embedded fallback must succeed");

    assert_eq!(resolved.pins(), fleet_pins::embedded_pins());
    assert_eq!(resolved.source, FleetPinsSource::Embedded);
    assert_eq!(resolved.source.label(), "embedded");

    finish(done, join);
}
