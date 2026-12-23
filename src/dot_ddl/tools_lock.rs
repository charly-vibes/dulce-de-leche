//! `.ddl/tools.lock` — the committed environment lock (DDL-5e98.1.14).
//!
//! Purpose: the typed model, deterministic renderer and resolver of the
//! environment lock (openspec add-tool-environments § Environment Lock,
//! design D4).
//! Responsibilities: parse and render schema-1 lock TOML; resolve a
//! validated declaration into per-tool, per-target entries — the release
//! artifact source for every release target, the sha256 only where a
//! machine-verified identity exists (the merged legacy `.ddl/lock.json`
//! entry for the current target), and the install method for tools without
//! release binaries.
//! Rationale (D4): TOML because lock diffs are reviewed in PRs; the
//! renderer emits sorted keys and no timestamps, so two runs on an
//! unchanged declaration are byte-identical; the legacy lock.json is
//! merged once — an existing tools.lock is authoritative for its target
//! entries, so removing the legacy file never changes the committed lock.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::persist::write_bytes_atomic;
use crate::error::{DdlError, Result};
use crate::manifest::InstallLock;
use crate::platform::{Arch, Os, Platform, Tool};

/// The one schema version this ddl writes and reads.
pub const LOCK_SCHEMA: i64 = 1;

/// A per-target lock entry: the artifact source and digests where the
/// release publishes a verified binary, the install method otherwise.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ToolTarget {
    /// URL the release artifact is obtained from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// sha256 of the release artifact, where a machine-verified identity
    /// exists. Absent for targets without a release binary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Where the identity was verified from (design D4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    /// sha256 of the verified contract.json, where one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_sha256: Option<String>,
    /// Install method for targets resolved without a release binary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
}

/// One tool's locked entry: the resolved version and its per-target entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ToolLock {
    pub version: String,
    #[serde(default)]
    pub targets: BTreeMap<String, ToolTarget>,
}

/// The parsed `.ddl/tools.lock` (schema 1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ToolsLock {
    pub schema: i64,
    #[serde(default)]
    pub tools: BTreeMap<String, ToolLock>,
}

/// The release matrix every binary release publishes: macOS, Linux,
/// Windows × amd64/arm64 (the pinned platform naming, DDL-oymq).
const RELEASE_OS: [Os; 3] = [Os::Macos, Os::Linux, Os::Windows];
const RELEASE_ARCH: [Arch; 2] = [Arch::Amd64, Arch::Arm64];

/// The lock's target key for a release platform, e.g. `darwin-arm64`.
fn target_key(os: &Os, arch: &Arch) -> String {
    format!("{}-{}", os.as_str(), arch.as_str())
}

/// The release-asset target token, e.g. `darwin_arm64` (the release asset
/// naming pinned in `installer`).
fn asset_target(os: &Os, arch: &Arch) -> String {
    format!("{}_{}", os.as_str(), arch.as_str())
}

/// The release archive URL for `(tool, version)` on a release target,
/// mirroring the fleet release-asset convention (`<prefix>_<version>_
/// <target>.tar.gz`, `.zip` on Windows, tag `v<version>`).
fn release_asset_url(tool: &Tool, version: &str, os: &Os, arch: &Arch) -> String {
    let ext = if *os == Os::Windows { "zip" } else { "tar.gz" };
    format!(
        "https://github.com/{}/releases/download/v{version}/{}_{}_{}.{}",
        tool.repo,
        tool.binary_asset_prefix(),
        version,
        asset_target(os, arch),
        ext,
    )
}

impl ToolsLock {
    /// Parse the lock from its TOML text.
    pub fn parse(contents: &str) -> Result<Self> {
        toml::from_str(contents).map_err(DdlError::Toml)
    }

    /// Render the lock as TOML: fixed field order, BTreeMap-sorted keys,
    /// no timestamps — two identical states render byte-identically.
    pub fn render(&self) -> String {
        let mut out =
            format!("# Tool lock — written by `ddl sync`; commit it.\nschema = {LOCK_SCHEMA}\n");
        for (name, tool) in &self.tools {
            out.push_str(&format!(
                "\n[tools.{name}]\nversion = \"{}\"\n",
                tool.version
            ));
            for (key, entry) in &tool.targets {
                out.push_str(&format!("\n[tools.{name}.targets.{key}]\n"));
                render_target_fields(&mut out, entry);
            }
        }
        out
    }

    /// Resolve a validated declaration into the lock. `legacy` is the
    /// `.ddl/lock.json` record: its entry merges once as the current
    /// machine's target (machine-verified source and digests win where the
    /// declared version matches the verified one). `existing` is a lock
    /// already on disk: its per-target entries are kept verbatim for tools
    /// whose version is unchanged — the merge-once semantics (design D4)
    /// that keeps later runs byte-identical even after the legacy file is
    /// gone.
    ///
    /// Errors when the merged legacy entry records a malformed digest
    /// (DDL-ajw): the entry is copied into the committed lock, so a corrupt
    /// `.ddl/lock.json` refuses the merge, it never reaches the record
    /// reviewed in PRs.
    pub fn resolve(
        declarations: &BTreeMap<String, String>,
        legacy: &InstallLock,
        existing: Option<&ToolsLock>,
    ) -> Result<Self> {
        let current = Platform::detect().map(|p| p.as_str());
        let mut tools = BTreeMap::new();
        for (name, version) in declarations {
            match unchanged_entry(existing, name, version) {
                Some(prev) => {
                    tools.insert(name.clone(), prev.clone());
                    continue;
                }
                None => {
                    let targets = resolved_targets(name, version, current.as_deref(), legacy)?;
                    tools.insert(
                        name.clone(),
                        ToolLock {
                            version: version.clone(),
                            targets,
                        },
                    );
                }
            }
        }
        Ok(Self {
            schema: LOCK_SCHEMA,
            tools,
        })
    }

    /// Load the lock from `.ddl/tools.lock`; a missing file is None.
    pub fn load(path: &Path) -> Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(path).map_err(DdlError::Io)?;
        Self::parse(&text).map(Some)
    }

    /// Write the lock atomically (staged replace, SEC-01 protocol).
    pub fn write(&self, path: &Path) -> Result<()> {
        write_bytes_atomic(path, self.render().as_bytes())
    }
}

/// Per-target entries for a binary-distributed tool: the release publishes
/// an archive for every release target; digests are attached later from a
/// verified identity.
fn binary_targets(tool: &Tool, version: &str) -> BTreeMap<String, ToolTarget> {
    RELEASE_OS
        .iter()
        .flat_map(|os| RELEASE_ARCH.iter().map(move |arch| (os, arch)))
        .map(|(os, arch)| {
            (
                target_key(os, arch),
                ToolTarget {
                    source: Some(release_asset_url(tool, version, os, arch)),
                    ..ToolTarget::default()
                },
            )
        })
        .collect()
}

/// Per-target entries for a tool without release binaries: the install
/// method, no source and no sha256 (design D3).
fn npm_targets() -> BTreeMap<String, ToolTarget> {
    RELEASE_OS
        .iter()
        .flat_map(|os| RELEASE_ARCH.iter().map(move |arch| (os, arch)))
        .map(|(os, arch)| {
            (
                target_key(os, arch),
                ToolTarget {
                    method: Some("npm install".to_string()),
                    ..ToolTarget::default()
                },
            )
        })
        .collect()
}

/// A tool's entry in an existing lock whose recorded version is unchanged:
/// kept verbatim (design D4 merge-once semantics).
fn unchanged_entry<'a>(
    existing: Option<&'a ToolsLock>,
    name: &str,
    version: &str,
) -> Option<&'a ToolLock> {
    existing
        .and_then(|lock| lock.tools.get(name))
        .filter(|prev| prev.version == version)
}
/// Build a tool's target map: platform defaults, plus the legacy lock's
/// committed target when it matches the declared version and the platform.
fn resolved_targets(
    name: &str,
    version: &str,
    current: Option<&str>,
    legacy: &InstallLock,
) -> Result<BTreeMap<String, ToolTarget>> {
    let mut targets = default_targets(name, version);
    let legacy_pair = current
        .filter(|key| targets.contains_key(*key))
        .and_then(|key| legacy.entries.get(name).map(|entry| (key, entry)))
        .filter(|(_, entry)| entry.version == *version);
    if let Some((key, entry)) = legacy_pair {
        merge_legacy_target(&mut targets, key, entry)?;
    }
    Ok(targets)
}

/// Per-tool target entries as the lock first records them: release-asset
/// sources for binary-distributed tools, npm entries otherwise, and an
/// empty map for tools the platform does not know.
fn default_targets(name: &str, version: &str) -> BTreeMap<String, ToolTarget> {
    match crate::platform::find_tool(name) {
        Some(tool) if tool.npm_package.is_none() => binary_targets(tool, version),
        Some(_) => npm_targets(),
        None => BTreeMap::new(),
    }
}

/// Merge the legacy `.ddl/lock.json` entry into the current machine's
/// target slot: the machine-verified source and digests win. The entry is
/// copied into the committed lock, so its digests are validated first —
/// a corrupt legacy record refuses the merge (DDL-ajw), it never reaches
/// the reviewed file.
fn merge_legacy_target(
    targets: &mut BTreeMap<String, ToolTarget>,
    key: &str,
    entry: &crate::manifest::LockEntry,
) -> Result<()> {
    entry.validate()?;
    let slot = targets.entry(key.to_string()).or_default();
    slot.source = Some(entry.artifact_url.clone());
    slot.sha256 = Some(entry.sha256.clone());
    slot.provenance = Some("machine-verified".to_string());
    slot.contract_sha256 = entry.contract_sha256.clone();
    Ok(())
}

/// Render one target's optional fields in fixed order.
fn render_target_fields(out: &mut String, entry: &ToolTarget) {
    if let Some(v) = &entry.source {
        out.push_str(&format!("source = \"{v}\"\n"));
    }
    if let Some(v) = &entry.sha256 {
        out.push_str(&format!("sha256 = \"{v}\"\n"));
    }
    if let Some(v) = &entry.provenance {
        out.push_str(&format!("provenance = \"{v}\"\n"));
    }
    if let Some(v) = &entry.contract_sha256 {
        out.push_str(&format!("contract_sha256 = \"{v}\"\n"));
    }
    if let Some(v) = &entry.method {
        out.push_str(&format!("method = \"{v}\"\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_asset_url_matches_fleet_shape() {
        let tool = crate::platform::find_tool("wai").unwrap();
        assert_eq!(
            release_asset_url(tool, "2026.11.17", &Os::Linux, &Arch::Amd64),
            "https://github.com/charly-vibes/wai/releases/download/v2026.11.17/wai_2026.11.17_linux_amd64.tar.gz"
        );
        assert!(
            release_asset_url(tool, "2026.11.17", &Os::Windows, &Arch::Amd64).ends_with(".zip"),
        );
    }

    #[test]
    fn render_is_sorted_and_schema_tagged() {
        let lock = ToolsLock::resolve(
            &BTreeMap::from([
                ("wai".to_string(), "2026.11.17".to_string()),
                ("ah".to_string(), "0.12.3".to_string()),
            ]),
            &InstallLock::new(),
            None,
        );
        let lock = match lock {
            Ok(lock) => lock,
            Err(e) => panic!("resolve of an empty legacy lock cannot fail: {e}"),
        };
        let text = lock.render();
        assert!(text.starts_with("# Tool lock"));
        assert!(text.contains("schema = 1"));
        assert!(
            text.find("[tools.ah]").unwrap() < text.find("[tools.wai]").unwrap(),
            "tools must render sorted, got: {text}"
        );
    }

    #[test]
    fn round_trips_through_parse() {
        let lock = ToolsLock::resolve(
            &BTreeMap::from([("openspec".to_string(), "7.3.0".to_string())]),
            &InstallLock::new(),
            None,
        );
        let lock = match lock {
            Ok(lock) => lock,
            Err(e) => panic!("resolve of an empty legacy lock cannot fail: {e}"),
        };
        let parsed = ToolsLock::parse(&lock.render()).unwrap();
        assert_eq!(parsed, lock);
    }

    #[test]
    fn resolve_refuses_a_legacy_entry_with_malformed_digest() {
        // DDL-ajw: the legacy `.ddl/lock.json` entry merges into the
        // committed lock — a malformed digest refuses the merge, it is
        // never copied into the reviewed record.
        let parsed = InstallLock::parse(
            r#"{"entries":{"wai":{"tool":"wai","version":"2026.11.17","artifact_url":"https://example.test/wai.tar.gz","sha256":"short","recorded_epoch_day":20470}}}"#,
        );
        let legacy = match parsed {
            Ok(lock) => lock,
            Err(e) => panic!("tolerant parse of a corrupt legacy lock failed: {e}"),
        };
        let decls = BTreeMap::from([("wai".to_string(), "2026.11.17".to_string())]);
        assert!(
            ToolsLock::resolve(&decls, &legacy, None).is_err(),
            "a malformed legacy digest must refuse the merge"
        );
    }
}
