//! Fleet pins resolution — published → cache → embedded (DDL-5e98.1.7,
//! openspec add-tool-environments § Fleet Pins Source).
//!
//! Responsibilities:
//! - fetch the published `fleet-pins.toml`, refresh the cache on success;
//! - fall back to `<ddl home>/fleet-pins-cache.toml` offline;
//! - fall back to the copy embedded in this ddl when no cache exists;
//! - label which source answered, so `--json` output can carry it;
//! - serve the same chain offline (`offline_pins`) for callers that must
//!   never wait on a fetch — gc and the shim's global-environment seed
//!   (DDL-5e98.1.15).
//!
//! Rationale: the resolver's view of the fleet pins is the single reference —
//! every consumer (sync, upgrade, doctor) asks here, so pins can never drift
//! per tool. The embedded copy mirrors `manifest::FLEET_VERSIONS_PIN` (the
//! same `versions.ddl.toml` text) and is exposed verbatim rather than
//! re-included, keeping one source of truth.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{DdlError, Result};

/// Where the fleet pins are published next to `compatibility.json`.
// The Pages site serves at /<repo-name>/ — project sites have no /ddl/
// alias, so the short form 404s and every consumer silently fell back to
// the cache/embedded links (observed 2026-12-29 releasing 0.16.0).
pub const PUBLISHED_URL: &str = "https://charly-vibes.github.io/dulce-de-leche/fleet-pins.toml";

/// Cache file name inside the ddl home (`.ddl/`) directory, beside
/// `compatibility-cache.json`.
pub const CACHE_FILE: &str = "fleet-pins-cache.toml";

/// The pins compiled into this ddl (`versions.ddl.toml`), the last link of
/// the fallback chain.
pub fn embedded_pins() -> Vec<(String, String)> {
    crate::manifest::parse_fleet_pins(crate::manifest::FLEET_VERSIONS_PIN)
}

/// Which link of the fallback chain answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FleetPinsSource {
    /// Fetched from [`PUBLISHED_URL`].
    Published,
    /// Read from the local cache after a failed fetch.
    Cache,
    /// Compiled into this ddl; used when neither network nor cache exist.
    Embedded,
}

impl FleetPinsSource {
    /// Label used in `--json` output.
    pub fn label(&self) -> &'static str {
        match self {
            FleetPinsSource::Published => "published",
            FleetPinsSource::Cache => "cache",
            FleetPinsSource::Embedded => "embedded",
        }
    }
}

/// Resolved fleet pins plus the source that answered.
#[derive(Debug, Clone)]
pub struct FleetPins {
    pub source: FleetPinsSource,
    pins: Vec<(String, String)>,
}

impl FleetPins {
    /// `(name, version)` pairs in file order; the resolver's reference view.
    pub fn pins(&self) -> &[(String, String)] {
        &self.pins
    }
}

/// Resolve the fleet pins with the default published-file fetch.
pub fn resolve(ddl_home: &Path) -> Result<FleetPins> {
    resolve_with_fetch(ddl_home, fetch_published)
}

/// The fleet pins without touching the network: the cache when it holds a
/// parseable pin set, else the embedded copy — the chain `ddl gc` and the
/// shim's global-environment seed use, because neither may wait on a
/// fetch (design D2's resolution budget; an offline gc keeps the pins'
/// versions). The published file lands in the cache as soon as any
/// command resolves the pins, so the offline chain serves it from then on.
pub fn offline_pins(ddl_home: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(cache_path_for(ddl_home))
        .ok()
        .map(|text| crate::manifest::parse_fleet_pins(&text))
        .filter(|pins| !pins.is_empty())
        .unwrap_or_else(embedded_pins)
}

/// Fetch-injectable core of [`resolve`] (unit-testable against a local file
/// server). Chain: published fetch → `fleet-pins-cache.toml` → embedded.
pub fn resolve_from(ddl_home: &Path, url: &str) -> Result<FleetPins> {
    resolve_with_fetch(ddl_home, || fetch_url(url))
}

fn resolve_with_fetch(
    ddl_home: &Path,
    fetch: impl FnOnce() -> Result<String>,
) -> Result<FleetPins> {
    let cache_path = ddl_home.join(CACHE_FILE);
    if let Ok(text) = fetch() {
        let pins = crate::manifest::parse_fleet_pins(&text);
        if !pins.is_empty() {
            save_cache(&cache_path, &text)?;
            return Ok(FleetPins {
                source: FleetPinsSource::Published,
                pins,
            });
        }
    }
    if let Ok(text) = std::fs::read_to_string(&cache_path) {
        let pins = crate::manifest::parse_fleet_pins(&text);
        if !pins.is_empty() {
            return Ok(FleetPins {
                source: FleetPinsSource::Cache,
                pins,
            });
        }
    }
    Ok(FleetPins {
        source: FleetPinsSource::Embedded,
        pins: embedded_pins(),
    })
}

fn save_cache(cache_path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = cache_path.parent() {
        std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
    }
    std::fs::write(cache_path, text).map_err(DdlError::Io)
}

fn fetch_published() -> Result<String> {
    fetch_url(PUBLISHED_URL)
}

fn fetch_url(url: &str) -> Result<String> {
    let response = reqwest::blocking::get(url)?;
    if !response.status().is_success() {
        return Err(DdlError::Network(response.error_for_status().unwrap_err()));
    }
    response.text().map_err(DdlError::Network)
}

/// Cache path for a ddl home, exposed so callers can warm or inspect it.
pub fn cache_path_for(ddl_home: &Path) -> PathBuf {
    ddl_home.join(CACHE_FILE)
}
