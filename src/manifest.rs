//! Manifest management — read/write `.ddl/manifest.json`.
//!
//! Purpose: the typed model of the manifest file plus its parse/save
//! primitives.
//! Responsibilities: serde model, parse semantics, in-memory mutations.
//! Rationale (SEC-01, DDL-8u8): parse semantics are load-bearing for
//! durability — an empty file parses as a fresh manifest (compat with the
//! fresh-creation window), and corrupt JSON returns an error rather than
//! silently resetting established state. Interrupted writes can no longer
//! *produce* an empty or partial file: all on-disk manifest replacement is
//! staged + fsynced + renamed atomically (see `dot_ddl::write_manifest_atomic`
//! and `Manifest::save`), never truncated in place.
//!
//! Rationale (DDL-5bs, SEC-04): the manifest stays the *install inventory*
//! (what is installed); artifact identities live in a separate install lock
//! (`InstallLock`, `.ddl/lock.json`) so inventory bookkeeping can never
//! corrupt a recorded version/URL/digest identity, and a locked replay can
//! reproduce the exact verified bytes.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

use crate::error::{DdlError, Result};

/// The fleet-global version pins file, embedded from ddl's own
/// `versions.ddl.toml` at build time (DDL-fw7).
///
/// Rationale: docs/standardization.md §pins makes ddl's own pins the
/// canonical fleet source — per-repo CI installs are pinned to the same
/// versions ddl itself dogfoods. `ddl init` scaffolds a repo's
/// `versions.ddl.toml` from this constant when the repo has none; the
/// repo then owns (and deliberately updates) its copy.
pub const FLEET_VERSIONS_PIN: &str = include_str!("../versions.ddl.toml");

/// The manifest file tracking installed tools and their versions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub ddl_version: String,
    pub migration_state: String,
    pub tools: HashMap<String, ToolEntry>,
    /// Tools whose init cascade ran successfully (DDL-6zn.3, idempotent-
    /// until-green): re-runs skip these instead of failing on tools that
    /// refuse re-init (e.g. `dont init` guards against overwriting state).
    #[serde(default)]
    pub inited: Vec<String>,
}

/// A single tool entry in the manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolEntry {
    pub installed: String,
    pub source: String,
    pub status: String,
    pub compatible: String,
}

impl Manifest {
    /// Create a new empty manifest.
    pub fn new() -> Self {
        Self {
            ddl_version: crate::VERSION.to_string(),
            migration_state: "none".to_string(),
            tools: HashMap::new(),
            inited: Vec::new(),
        }
    }

    /// Load the manifest from a file path.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let contents = std::fs::read_to_string(path).map_err(DdlError::Io)?;
        Self::parse(&contents)
    }

    /// Parse a manifest from a JSON string. An empty string (freshly created
    /// file) yields a new empty manifest.
    pub fn parse(contents: &str) -> Result<Self> {
        if contents.trim().is_empty() {
            return Ok(Self::new());
        }
        let manifest: Manifest = serde_json::from_str(contents).map_err(DdlError::Serde)?;
        Ok(manifest)
    }

    /// Save the manifest to a file path as an atomic replace (SEC-01,
    /// DDL-8u8) through [`genesis::fs::atomic_write_json`].
    ///
    /// Rationale: the previous implementation wrote with `std::fs::write`
    /// (truncate-then-write). Any crash mid-write would leave an empty or
    /// partial file — and since an empty file parses as a fresh manifest,
    /// established tool state was silently reset. The staged-replace
    /// protocol (temp sibling, fsync, rename, temp removed on failure)
    /// publishes either the complete old or the complete new file, and is
    /// the fleet primitive genesis::fs was ported from, so ddl delegates
    /// to it. Note: manifest writes that require locking/concurrency
    /// guarantees go through `DdlDir::save_manifest`/`record_tool`, which
    /// add the dedicated lock file on top of this same staged-replace
    /// pattern.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
        }
        genesis::fs::atomic_write_json(path, self).map_err(DdlError::from)
    }

    /// Add or update a tool entry.
    pub fn set_tool(&mut self, name: &str, entry: ToolEntry) {
        self.tools.insert(name.to_string(), entry);
    }

    /// Get a tool entry by name.
    pub fn get_tool(&self, name: &str) -> Option<&ToolEntry> {
        self.tools.get(name)
    }

    /// Check if a tool's init cascade already ran successfully (DDL-6zn.3).
    pub fn is_inited(&self, name: &str) -> bool {
        self.inited.iter().any(|t| t == name)
    }

    /// Check if a tool is installed (status == "installed").
    pub fn is_installed(&self, name: &str) -> bool {
        self.tools
            .get(name)
            .is_some_and(|t| t.status == "installed")
    }
}

impl Default for Manifest {
    fn default() -> Self {
        Self::new()
    }
}

/// A recorded artifact identity for one tool installation (DDL-5bs, SEC-04).
///
/// This is what a locked replay reproduces: the exact version, the concrete
/// (tag-pinned) artifact URL the verified bytes came from, the sha256 digest
/// those bytes matched under the DDL-yts/wof policies, and the day the
/// identity was recorded (a deterministic time input for the release-age
/// policy — never the wall clock).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockEntry {
    pub tool: String,
    pub version: String,
    pub artifact_url: String,
    pub sha256: String,
    pub recorded_epoch_day: u64,
    /// sha256 of the installed tool's verified contract.json (wild-xgd,
    /// extending lock_pins_hashes). `None` for entries recorded before
    /// bundle caching existed — a None never fabricates a base contract;
    /// shadow checks against it yield `missing-base-contract` Unknown.
    #[serde(default)]
    pub contract_sha256: Option<String>,
}

/// Parse a recorded lock digest as a SHA-256 [`genesis::digest::Digest`]
/// (DDL-ajw). The persisted lock format stays bare lowercase hex — a typed
/// digest field would refuse to deserialize old locks — so validation
/// happens at the boundary instead: every construction or verification of a
/// recorded digest goes through here, and malformed input (wrong length,
/// uppercase, non-hex) is refused once, never normalized or compared.
pub(crate) fn lock_sha256(hex: &str) -> Result<genesis::digest::Digest> {
    genesis::digest::Digest::new(genesis::digest::DigestAlgo::Sha256, hex)
        .map_err(|e| DdlError::InvalidDigest(e.to_string()))
}

impl LockEntry {
    /// Validated constructor for a recorded install identity. Both digests
    /// must parse as SHA-256 — a malformed digest is refused here, at the
    /// record's construction, never stored into the lock.
    pub fn new(
        tool: String,
        version: String,
        artifact_url: String,
        sha256: String,
        recorded_epoch_day: u64,
        contract_sha256: Option<String>,
    ) -> Result<Self> {
        lock_sha256(&sha256)?;
        if let Some(contract) = &contract_sha256 {
            lock_sha256(contract)?;
        }
        Ok(Self {
            tool,
            version,
            artifact_url,
            sha256,
            recorded_epoch_day,
            contract_sha256,
        })
    }

    /// Validate the digests of an entry loaded from an existing lock.
    /// Parsing stays tolerant (old locks keep loading); refusing happens
    /// here, where the identity is about to be trusted, copied or verified.
    pub fn validate(&self) -> Result<()> {
        lock_sha256(&self.sha256)?;
        if let Some(contract) = &self.contract_sha256 {
            lock_sha256(contract)?;
        }
        Ok(())
    }
}

/// The install lock: `.ddl/lock.json`, the identity record of what was
/// verified (DDL-5bs, SEC-04).
///
/// Distinct from the [`Manifest`] inventory by design: the lock can be
/// replayed, shared and audited without touching inventory state, and
/// inventory mutations cannot corrupt an artifact identity.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallLock {
    #[serde(default)]
    pub entries: HashMap<String, LockEntry>,
}

impl InstallLock {
    /// Create a new empty lock.
    pub fn new() -> Self {
        Self::default()
    }

    /// Load the lock from a file path. A missing file is an empty lock —
    /// the only migration state (v1 is the first lock schema; tools replay
    /// nothing until the next verified install records an identity).
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::new());
        }
        let contents = std::fs::read_to_string(path).map_err(DdlError::Io)?;
        Self::parse(&contents)
    }

    /// Parse a lock from a JSON string. An empty string (freshly created
    /// file) yields an empty lock, matching the manifest's fresh-creation
    /// window semantics.
    pub fn parse(contents: &str) -> Result<Self> {
        if contents.trim().is_empty() {
            return Ok(Self::new());
        }
        let lock: InstallLock = serde_json::from_str(contents).map_err(DdlError::Serde)?;
        Ok(lock)
    }

    /// Save the lock as an atomic staged replace through
    /// [`genesis::fs::atomic_write_json`] (same fleet primitive as
    /// [`Manifest::save`], DDL-8u8): a crash leaves either the old or the
    /// new lock, never a partial file.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
        }
        genesis::fs::atomic_write_json(path, self).map_err(DdlError::from)
    }

    /// Record (or replace) a tool's artifact identity.
    pub fn record(&mut self, entry: LockEntry) {
        self.entries.insert(entry.tool.clone(), entry);
    }

    /// Get a tool's recorded identity, if any.
    pub fn get(&self, tool: &str) -> Option<&LockEntry> {
        self.entries.get(tool)
    }
}

/// The compatibility matrix embedded in the binary.
pub const EMBEDDED_COMPATIBILITY: &str = r#"{
    "wai": ">=2026.3.0",
    "dont": ">=0.2.0",
    "ah": ">=0.2.0",
    "pretender": ">=0.3.0",
    "sad": ">=0.1.0",
    "testaruda": ">=0.2.0",
    "vampiro": ">=0.4.0",
    "incitaciones": ">=0.8.0",
    "turu": ">=0.3.0",
    "specodelic": ">=0.1.0",
    "funkalization": ">=0.1.0",
    "bd": ">=0.0.0",
    "openspec": ">=0.0.0",
    "wild": ">=0.0.0",
    "bajan": ">=0.1.0",
    "podras": ">=0.0.0",
    "kaya": ">=0.1.0",
    "heaven": ">=0.1.0",
    "signo": ">=0.1.0"
}"#;

/// Parse the `[tools]` entries of a `versions.ddl.toml`-shaped pin file
/// into `(name, version)` pairs (DDL-gef). The pins file is the fleet's
/// CI-install contract; the e2e doctor-clean test probes the live PATH
/// tools against these to decide whether the environment is in contract.
/// Lines that are comments, blank, or section headers are ignored.
pub fn parse_fleet_pins(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.trim().split_once('=')?;
            let name = name.trim().to_string();
            if name.is_empty() || name.starts_with('#') || name.starts_with('[') {
                return None;
            }
            let version = rest.split('#').next()?.trim();
            // fleet pins are always double-quoted; anything else (TOML
            // single-quoted strings, arrays, bare keys) is not a pin entry
            let version = version.strip_prefix('"')?.strip_suffix('"')?;
            Some((name, version.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_pins_parse_names_and_versions() {
        let pins = parse_fleet_pins(crate::manifest::FLEET_VERSIONS_PIN);
        // Every shipped §4 tool appears exactly once with a version. The
        // third-party versions themselves are not pinned here: the pin file is
        // the source of truth, so re-asserting today's numbers only meant every
        // deliberate bump had to edit this test (and a stale copy proved
        // nothing about parsing).
        for tool in [
            "wai",
            "pretender",
            "dont",
            "testaruda",
            "openspec",
            "bd",
            "dulce-de-leche",
        ] {
            let found: Vec<&(String, String)> =
                pins.iter().filter(|(name, _)| name == tool).collect();
            assert_eq!(
                found.len(),
                1,
                "{tool} must appear exactly once in the [tools] pins"
            );
            let version = &found[0].1;
            assert!(
                version.chars().next().is_some_and(|c| c.is_ascii_digit()),
                "{tool} pin must carry a version, got {version:?}"
            );
        }
        // Self-pin: hyphenated key, and a release bump must move it with the
        // crate version (this is the invariant a hardcoded pair did not test).
        assert!(
            pins.contains(&(
                "dulce-de-leche".to_string(),
                env!("CARGO_PKG_VERSION").to_string()
            )),
            "self pin must equal the crate version"
        );
    }

    #[test]
    fn fleet_pins_parse_ignores_headers_comments_and_blank_lines() {
        let text = "[tools]\n\n# comment line\nwai = \"2026.10.10\"      # trailing comment\n[other]\nfoo = 'bar'\n";
        let pins = parse_fleet_pins(text);
        assert_eq!(pins, vec![("wai".to_string(), "2026.10.10".to_string())]);
    }

    #[test]
    fn old_manifest_json_without_inited_field_parses_with_empty_default() {
        // 0.7.0-era manifest (DDL-6zn.3 added `inited`) — must stay loadable.
        let old = r#"{
            "ddl_version": "0.7.0",
            "migration_state": "none",
            "tools": {
                "wai": {"installed": "2026.10.3", "source": "binary download", "status": "installed", "compatible": ">=2026.3.0"}
            }
        }"#;
        let m = Manifest::parse(old).unwrap();
        assert!(m.is_installed("wai"));
        assert!(!m.is_inited("wai"));
        assert!(m.inited.is_empty());
    }

    #[test]
    fn lock_entry_construction_refuses_malformed_sha256() {
        // DDL-ajw: a recorded identity is built through a validated
        // constructor — wrong length, uppercase, and non-hex digits are
        // refused at construction, never stored.
        let short = LockEntry::new(
            "wai".into(),
            "2026.10.3".into(),
            "https://example.test/wai.tar.gz".into(),
            "abc".into(),
            20_470,
            None,
        );
        assert!(short.is_err(), "a 3-char digest must be refused");
        let upper = LockEntry::new(
            "wai".into(),
            "2026.10.3".into(),
            "https://example.test/wai.tar.gz".into(),
            "A".repeat(64),
            20_470,
            None,
        );
        assert!(
            upper.is_err(),
            "uppercase hex must be refused, not normalized"
        );
        let bad_contract = LockEntry::new(
            "wai".into(),
            "2026.10.3".into(),
            "https://example.test/wai.tar.gz".into(),
            "a".repeat(64),
            20_470,
            Some("cafecode".into()),
        );
        assert!(
            bad_contract.is_err(),
            "a malformed contract digest must be refused"
        );
        let ok = LockEntry::new(
            "wai".into(),
            "2026.10.3".into(),
            "https://example.test/wai.tar.gz".into(),
            "a".repeat(64),
            20_470,
            Some("c".repeat(64)),
        )
        .expect("well-formed digests must construct");
        assert_eq!(ok.sha256, "a".repeat(64));
        assert_eq!(ok.contract_sha256.as_deref(), Some("c".repeat(64).as_str()));
    }

    #[test]
    fn lock_sha256_boundary_refuses_wrong_length_uppercase_and_non_hex() {
        assert!(
            lock_sha256(&"a".repeat(63)).is_err(),
            "short digest refused"
        );
        assert!(lock_sha256(&"a".repeat(65)).is_err(), "long digest refused");
        assert!(
            lock_sha256(&"a".repeat(64).to_uppercase()).is_err(),
            "uppercase refused"
        );
        assert!(
            lock_sha256(&format!("{}zz", "a".repeat(62))).is_err(),
            "non-hex digits refused"
        );
        assert!(
            lock_sha256(&"a".repeat(64)).is_ok(),
            "64 lowercase hex digits accepted"
        );
    }

    #[test]
    fn old_bare_hex_lock_still_loads_and_round_trips_byte_identically() {
        // The persisted lock format is bare hex — no `sha256:` prefix. A
        // 0.15.x-era lock (both digests present) must parse unchanged, and
        // parse → serialize must not move a byte.
        let old = format!(
            r#"{{"entries":{{"wai":{{"tool":"wai","version":"2026.10.3","artifact_url":"https://example.test/wai.tar.gz","sha256":"{}","recorded_epoch_day":20470,"contract_sha256":"{}"}}}}}}"#,
            "a".repeat(64),
            "c".repeat(64),
        );
        let lock = InstallLock::parse(&old).expect("an old-format lock must still load");
        let entry = lock.get("wai").expect("entry present");
        assert_eq!(entry.sha256, "a".repeat(64));
        let serialized = serde_json::to_string(&lock).expect("serialize");
        assert_eq!(serialized, old, "parse → serialize must be byte-identical");
    }

    #[test]
    fn old_lock_without_contract_digest_parses_and_reloads_identically() {
        // Locks recorded before bundle caching (wild-xgd) carry no
        // contract_sha256; serde's default keeps them loading, and the
        // round-trip stays semantically identical.
        let old = format!(
            r#"{{"entries":{{"wai":{{"tool":"wai","version":"2026.10.3","artifact_url":"https://example.test/wai.tar.gz","sha256":"{}","recorded_epoch_day":20470}}}}}}"#,
            "a".repeat(64),
        );
        let lock = InstallLock::parse(&old).expect("old lock must load");
        let entry = lock.get("wai").expect("entry present");
        assert!(entry.contract_sha256.is_none());
        let reloaded =
            InstallLock::parse(&serde_json::to_string(&lock).expect("serialize")).expect("reload");
        assert_eq!(lock, reloaded);
    }
}
