//! The shared tool store — `<ddl home>/store/<tool>/<version>/<target>/`
//! (DDL-5e98.1.2, openspec add-tool-environments § Shared Tool Store,
//! design D3).
//!
//! Purpose: install each locked `(tool, version, target)` exactly once into
//! a machine-global store, verify it against the lock's sha256 where one is
//! recorded, and never modify an entry after it is installed.
//! Responsibilities: resolve the ddl home and store paths; fetch (release
//! archive or fleet bundle), verify, stage and rename-in a release entry;
//! run the cargo `--root` and npm `--prefix` method installs into entries
//! and label them `Unverified-build`; parse a fleet bundle's manifest into
//! per-tool artifact sources; walk a parsed `.ddl/tools.lock` so `ddl
//! sync` can bring the store up to the lock; keep the `<ddl
//! home>/environments.toml` registry of environments `ddl sync` served;
//! own the global default environment's lock `<ddl home>/tools.lock`,
//! seeded from the fleet pins' offline chain on first use
//! (DDL-5e98.1.15); and garbage-collect entries no live lock references
//! (DDL-5e98.1.11).
//! Rationale (D3): an entry is materialized in an exclusive staging
//! directory on the entry's own filesystem and renamed into place, so an
//! entry appears atomically and complete or not at all; a checksum mismatch
//! is refused before any rename, leaving the store untouched; entries are
//! keyed by `(tool, version, target)`, so two environments locking the same
//! version share one store entry and a populated store needs no fetch at
//! all — which is what makes an offline sync succeed; cargo and npm builds
//! are not reproducible across machines, so their entries carry no
//! cross-machine sha256 and are labeled `Unverified-build`, mirroring the
//! existing `VerificationStatus` labels. The global default environment
//! seeds offline (cache, then embedded pins) because its first reader is
//! the shim, which must resolve in milliseconds (design D2). Gc keeps
//! every version the global default environment, a registered
//! environment's working tree, or any of its local branches still locks,
//! so reclaiming space can never break a branch that has not merged yet.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::dot_ddl::{ToolTarget, ToolsLock};
use crate::error::{DdlError, Result};
use crate::installer::{
    ExecutionScope, InstallMethod, VerificationStatus, apply_child_policy, binary_file_name,
    fetch_release_asset, make_executable, new_staging_dir, npm_command, sha256_hex,
    stage_entry_binary, verbose_print, verify_checksum, verify_download,
};
use crate::platform::{Platform, find_tool};

/// The store directory under the ddl home.
pub const STORE_DIR: &str = "store";

/// The shims directory under the ddl home (DDL-5e98.1.5, tasks 3.7):
/// hardlinks — copies where the filesystem refuses links — of the ddl
/// binary named after each managed tool.
pub const SHIMS_DIR: &str = "shims";

/// The identity record written into every store entry.
pub const IDENTITY_FILE: &str = "identity.json";

/// The binary directory inside a store entry (the shim-facing layout).
pub const BIN_DIR: &str = "bin";

/// The label designating a cargo/npm-built entry (design D3): no
/// cross-machine sha256 exists for a from-source build.
pub const UNVERIFIED_BUILD: &str = "Unverified-build";

/// The provenance recorded on entries served from a fleet bundle.
const BUNDLE_PROVENANCE: &str = "fleet-bundle";

/// Where ddl's fleet bundle assets are published (the release-asset
/// target token replaces `{target}`, e.g. `linux_amd64`).
const FLEET_BUNDLE_URL: &str = "https://github.com/charly-vibes/dulce-de-leche/releases/download/";

/// Upper bound for a fleet bundle's `fleet-manifest.json`.
const MANIFEST_MAX_BYTES: u64 = 1024 * 1024;

/// ddl's home directory: `DDL_HOME` when set, `%LOCALAPPDATA%\ddl` on
/// Windows (design D3, tasks 3.7), `~/.ddl` elsewhere.
pub fn ddl_home() -> Result<PathBuf> {
    if let Ok(home) = std::env::var("DDL_HOME") {
        return Ok(PathBuf::from(home));
    }
    if cfg!(windows) {
        let local = std::env::var("LOCALAPPDATA").map_err(|_| {
            DdlError::PrerequisiteMissing(
                "%LOCALAPPDATA% not set — it must point at AppData\\Local".to_string(),
            )
        })?;
        return Ok(PathBuf::from(local).join("ddl"));
    }
    let home = dirs::home_dir().ok_or_else(|| {
        DdlError::PrerequisiteMissing("no home directory — set DDL_HOME or $HOME".to_string())
    })?;
    Ok(home.join(".ddl"))
}

/// The store root under a ddl home.
pub fn store_root(ddl_home: &Path) -> PathBuf {
    ddl_home.join(STORE_DIR)
}

/// The shims directory under a ddl home.
pub fn shims_dir(ddl_home: &Path) -> PathBuf {
    ddl_home.join(SHIMS_DIR)
}

/// Place the shim for `tool` under `home`: a hardlink of the running ddl
/// binary named after it in the shims directory, `<tool>.exe` on Windows.
/// A copy replaces the hardlink where the filesystem refuses links
/// (network drives, FAT) — shims are never symlinks, so no Windows
/// junction or POSIX symlink enters the shims directory (tasks 3.7,
/// design D2). The running binary is the shim itself: a hardlink (or
/// copy) named `<tool>` dispatches on argv[0] with no second binary
/// target.
pub fn install_shim(tool_name: &str) -> Result<PathBuf> {
    install_shim_at(&ddl_home()?, tool_name, &std::env::current_exe()?)
}

/// The shims a tool answers to (DDL-h31w, DDL-5f0m inverse-alias note):
/// the invocation name — what gates call — and, when the shipped binary
/// name differs, the REGISTRY name too (wild's corpus gate spawns
/// `specodelic` while the invocation is `spk`). argv[0] dispatch resolves
/// the same lock either way; installing both names makes either spelling
/// resolve.
pub fn install_tool_shims(registry_name: &str) -> Result<()> {
    let invocation = crate::platform::invocation_name(registry_name);
    install_shim(invocation.as_ref())?;
    if invocation.as_ref() != registry_name {
        install_shim(registry_name)?;
    }
    Ok(())
}

/// [`install_shim`] against an explicit home and executable — the seam the
/// tests drive without touching process state.
pub fn install_shim_at(home: &Path, tool_name: &str, exe: &Path) -> Result<PathBuf> {
    let dir = shims_dir(home);
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(crate::installer::binary_file_name(tool_name));
    if link_shim(exe, &dest) {
        return Ok(dest);
    }
    copy_shim(exe, &dir, &dest, tool_name)?;
    Ok(dest)
}

/// The hardlink placement, racing the binary's users: a concurrent build
/// still holds the exe open for write (`Text file busy` on link —
/// transient), and a concurrent sync can recreate the shim between the
/// unlink and the link (`Already exists`). So the remove + link pair is
/// retried before the caller falls back to a copy.
fn link_shim(exe: &Path, dest: &Path) -> bool {
    let mut attempts = 0;
    loop {
        let _ = std::fs::remove_file(dest);
        match std::fs::hard_link(exe, dest) {
            Ok(()) => return true,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 100 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(_) => return false,
        }
    }
}

/// The copy fallback (filesystems refusing links): staged through a temp
/// file and renamed into place — writing an existing shim in place fails
/// with `Text file busy` while something executes it, and a rename
/// replaces it atomically.
fn copy_shim(exe: &Path, dir: &Path, dest: &Path, tool_name: &str) -> Result<()> {
    let staged = dir.join(format!(
        ".{}-staging-{}",
        crate::installer::binary_file_name(tool_name),
        std::process::id()
    ));
    let result = std::fs::copy(exe, &staged).and_then(|_| {
        std::fs::rename(&staged, dest)?;
        Ok(())
    });
    if let Err(e) = result {
        let _ = std::fs::remove_file(&staged);
        return Err(e.into());
    }
    Ok(())
}

/// The store entry path for a locked `(tool, version, target)` triple
/// (design D3 layout).
pub fn entry_path(store_root: &Path, tool: &str, version: &str, target: &str) -> PathBuf {
    store_root.join(tool).join(version).join(target)
}

/// The shim-facing binary path inside an entry (`bin/<tool>`, `<tool>.exe`
/// on Windows). On Windows an npm-installed entry carries npm's `.cmd`
/// launcher instead of an `.exe`, so the launcher resolves when no `.exe`
/// was placed — the same file the shim must execute there.
pub fn entry_binary(entry: &Path, tool: &str) -> PathBuf {
    let exe = entry.join(BIN_DIR).join(binary_file_name(tool));
    if cfg!(windows) && !exe.is_file() {
        let launcher = entry.join(BIN_DIR).join(format!("{tool}.cmd"));
        if launcher.is_file() {
            return launcher;
        }
    }
    exe
}

/// An entry is installed once its identity record exists — the rename into
/// place is atomic, so the record never appears in an incomplete entry.
pub fn entry_installed(entry: &Path) -> bool {
    entry.join(IDENTITY_FILE).is_file()
}

/// The install identity recorded in an entry's `identity.json` (design D3:
/// the `LockEntry` fields, plus the verification label).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreIdentity {
    pub tool: String,
    pub version: String,
    pub target: String,
    /// sha256 of the verified artifact the entry was installed from. Absent
    /// for cargo/npm entries (design D3: no cross-machine digest exists).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// The artifact source (release asset URL or bundle source label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Where the identity was verified from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    /// sha256 of the verified contract.json, where one exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_sha256: Option<String>,
    /// Install method for cargo/npm entries ("cargo install", "npm
    /// install"); absent for release installs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Verification label: the matched `VerificationStatus` label, or
    /// [`UNVERIFIED_BUILD`] for cargo/npm entries.
    pub verification: String,
}

/// Where a store entry's bytes come from.
#[derive(Debug, Clone)]
pub enum ArtifactSource {
    /// A release archive fetched from `url` and verified against the
    /// recorded `sha256` where the lock records one (DDL-yts policy
    /// otherwise).
    Release {
        url: String,
        sha256: Option<String>,
        provenance: Option<String>,
        contract_sha256: Option<String>,
    },
    /// A tool archive already extracted from a verified fleet bundle
    /// (task 2.4): digest-bound by the bundle manifest, no further fetch.
    FleetBundle {
        archive: Vec<u8>,
        archive_sha256: String,
        source: String,
        contract_sha256: Option<String>,
    },
    /// A cargo-only tool: `cargo install --root <entry>` (design D3).
    Cargo { crate_name: String, version: String },
    /// An npm tool: `npm install --prefix <entry>` (design D3).
    Npm { package: String, version: String },
}

/// Outcome of an entry ensure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOutcome {
    /// The entry was fetched, verified and renamed into place.
    Installed,
    /// The entry already existed and was left untouched (install once,
    /// share everywhere).
    Present,
}

/// What a fleet bundle offers for one tool.
#[derive(Debug, Clone)]
pub enum BundleLookup {
    /// The tool's archive, extracted and digest-bound to the manifest.
    Artifact(ArtifactSource),
    /// The bundle does not serve this tool (absent from the manifest,
    /// pinned version disagreement, digest mismatch, unreadable bundle);
    /// the reason labels the per-tool fallback.
    Miss(&'static str),
}

/// Report of a lock-to-store walk.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StoreReport {
    /// `"<tool> <version>"` triples installed by this walk.
    pub installed: Vec<String>,
    /// `"<tool> <version>"` triples already present in the store.
    pub present: Vec<String>,
    /// `"<tool> <version>"` triples with no entry for the machine's target.
    pub skipped: Vec<String>,
}

fn entry_label(tool: &str, version: &str) -> String {
    format!("{tool} {version}")
}

/// Reject lock-supplied path components — a hostile lock must not be able
/// to steer a store write outside `<store>/<tool>/<version>/<target>/`.
fn validate_component(value: &str, what: &str) -> Result<()> {
    let hostile = value.is_empty()
        || value == "."
        || value == ".."
        || value.contains('/')
        || value.contains('\\');
    if hostile {
        return Err(DdlError::InstallFailed(format!(
            "invalid store {what} {value:?} — store entries are <tool>/<version>/<target>"
        )));
    }
    Ok(())
}

/// Install the locked `(tool, version, target)` once into the store: an
/// installed entry is returned as [`EntryOutcome::Present`] and never
/// touched; a missing entry is fetched, verified and renamed into place.
pub fn ensure_entry(
    store_root: &Path,
    tool: &str,
    version: &str,
    target: &str,
    source: &ArtifactSource,
    verbose: bool,
) -> Result<EntryOutcome> {
    validate_component(tool, "tool name")?;
    validate_component(version, "version")?;
    validate_component(target, "target")?;
    let entry = entry_path(store_root, tool, version, target);
    if entry_installed(&entry) {
        return Ok(EntryOutcome::Present);
    }
    match source {
        ArtifactSource::Release {
            url,
            sha256,
            provenance,
            contract_sha256,
        } => ensure_release_entry(
            &entry,
            tool,
            version,
            target,
            url,
            sha256.as_deref(),
            provenance.as_deref(),
            contract_sha256.as_deref(),
            verbose,
        ),
        ArtifactSource::FleetBundle {
            archive,
            archive_sha256,
            source: label,
            contract_sha256,
        } => ensure_bundle_entry(
            &entry,
            &BundleBinding {
                tool,
                version,
                target,
                archive_sha256,
                source: label,
                contract_sha256: contract_sha256.as_deref(),
            },
            archive,
        ),
        ArtifactSource::Cargo {
            crate_name,
            version: at,
        } => {
            let args = cargo_entry_args(crate_name, at, &entry);
            ensure_cargo_entry(store_root, tool, version, target, &args)
        }
        ArtifactSource::Npm {
            package,
            version: at,
        } => {
            let args = npm_entry_args(package, at, &entry);
            ensure_npm_entry(store_root, tool, version, target, &args)
        }
    }
}

/// Fetch, verify and rename-in a release entry. Verification runs before
/// any store mutation: a mismatch discards the staging directory and leaves
/// the store untouched (*Checksum mismatch refused*).
#[allow(clippy::too_many_arguments)]
fn ensure_release_entry(
    entry: &Path,
    tool: &str,
    version: &str,
    target: &str,
    url: &str,
    recorded_sha256: Option<&str>,
    provenance: Option<&str>,
    contract_sha256: Option<&str>,
    verbose: bool,
) -> Result<EntryOutcome> {
    verbose_print(
        verbose,
        &format!("store: fetching {tool} {version} from {url}"),
    );
    let bytes = fetch_release_asset(url, tool)?;
    let verification = match recorded_sha256 {
        Some(expected) => {
            verify_checksum(&bytes, expected, tool, url)?;
            VerificationStatus::Verified
        }
        None => match find_tool(tool) {
            Some(tool_descriptor) => verify_download(url, &bytes, tool_descriptor, verbose)?,
            None => {
                return Err(DdlError::InstallFailed(format!(
                    "no sha256 recorded in the lock for {tool} and {tool} is not a managed tool — refusing an unverified store install"
                )));
            }
        },
    };
    let identity = StoreIdentity {
        tool: tool.to_string(),
        version: version.to_string(),
        target: target.to_string(),
        sha256: Some(sha256_hex(&bytes)),
        source: Some(url.to_string()),
        provenance: provenance.map(str::to_string),
        contract_sha256: contract_sha256.map(str::to_string),
        method: None,
        verification: verification.label().to_string(),
    };
    install_staged_entry(entry, tool, &bytes, &identity, url)?;
    Ok(EntryOutcome::Installed)
}

/// A bundle-manifest binding for one (tool, version, target) archive.
struct BundleBinding<'a> {
    tool: &'a str,
    version: &'a str,
    target: &'a str,
    archive_sha256: &'a str,
    source: &'a str,
    contract_sha256: Option<&'a str>,
}

/// Verify a bundle-served archive against its manifest binding once more at
/// the entry boundary, then rename it into place.
fn ensure_bundle_entry(
    entry: &Path,
    binding: &BundleBinding<'_>,
    archive: &[u8],
) -> Result<EntryOutcome> {
    let BundleBinding {
        tool,
        version,
        target,
        archive_sha256,
        source,
        contract_sha256,
    } = *binding;
    // DDL-ajw: the bundle manifest's recorded digest must parse as SHA-256 —
    // a malformed binding refuses the entry, it is never compared or copied.
    let expected = crate::manifest::lock_sha256(archive_sha256)?;
    let actual = sha256_hex(archive);
    if actual != expected.hex() {
        return Err(DdlError::ChecksumMismatch {
            tool: tool.to_string(),
            expected: expected.hex().to_string(),
            actual,
            url: source.to_string(),
        });
    }
    let identity = StoreIdentity {
        tool: tool.to_string(),
        version: version.to_string(),
        target: target.to_string(),
        sha256: Some(expected.hex().to_string()),
        source: Some(source.to_string()),
        provenance: Some(BUNDLE_PROVENANCE.to_string()),
        contract_sha256: contract_sha256.map(str::to_string),
        method: None,
        verification: VerificationStatus::Verified.label().to_string(),
    };
    install_staged_entry(entry, tool, archive, &identity, source)?;
    Ok(EntryOutcome::Installed)
}

/// The verify-then-rename core: extract into an exclusive staging directory
/// beside the entry, write the identity record, then rename the whole
/// directory into place (design D3: the store is never written in place).
/// The staged directory is removed on every outcome, so a failed install
/// leaves no staging residue and a won race discards its staging copy.
fn install_staged_entry(
    entry: &Path,
    tool: &str,
    bytes: &[u8],
    identity: &StoreIdentity,
    url: &str,
) -> Result<()> {
    let parent = entry
        .parent()
        .ok_or_else(|| DdlError::InstallFailed("store entry has no parent".to_string()))?;
    std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
    let staging = new_staging_dir(parent, tool)?;
    let result = (|| -> Result<()> {
        stage_entry_binary(bytes, &staging, tool, url)?;
        let rendered = serde_json::to_string_pretty(identity).map_err(DdlError::Serde)?;
        std::fs::write(staging.join(IDENTITY_FILE), rendered).map_err(DdlError::Io)?;
        match std::fs::rename(&staging, entry) {
            Ok(()) => Ok(()),
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    || e.kind() == std::io::ErrorKind::DirectoryNotEmpty =>
            {
                // A concurrent install won the rename; the immutable entry
                // wins and this staging copy is discarded.
                Ok(())
            }
            Err(e) => Err(DdlError::Io(e)),
        }
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// The `cargo install` arguments for a cargo-only entry (design D3:
/// `--root` pointed into the entry, exact version, locked graph).
pub fn cargo_entry_args(crate_name: &str, version: &str, entry: &Path) -> Vec<String> {
    vec![
        "install".to_string(),
        "--root".to_string(),
        entry.display().to_string(),
        crate_name.to_string(),
        "--version".to_string(),
        version.to_string(),
        "--locked".to_string(),
    ]
}

/// Install a cargo-built entry: run `cargo` with the given arguments (which
/// must place the binary under `<entry>/bin` via `--root`), then record the
/// [`UNVERIFIED_BUILD`] identity (design D3).
///
/// A `cargo`-owned entry is written by cargo itself; the identity record is
/// written only after a successful run, so an entry counts as installed
/// only when the build and the binary placement both succeeded.
pub fn ensure_cargo_entry(
    store_root: &Path,
    tool: &str,
    version: &str,
    target: &str,
    args: &[String],
) -> Result<EntryOutcome> {
    validate_component(tool, "tool name")?;
    validate_component(version, "version")?;
    validate_component(target, "target")?;
    let entry = entry_path(store_root, tool, version, target);
    if entry_installed(&entry) {
        return Ok(EntryOutcome::Present);
    }
    InstallMethod::Cargo.check_prerequisites()?;
    run_package_manager("cargo", Command::new("cargo"), args, "cargo install")?;
    let binary = entry_binary(&entry, tool);
    if !binary.is_file() {
        return Err(DdlError::InstallFailed(format!(
            "cargo install produced no {} under {} — cannot record the store entry",
            binary_file_name(tool),
            entry.join(BIN_DIR).display()
        )));
    }
    write_method_identity(&entry, tool, version, target, InstallMethod::Cargo)?;
    Ok(EntryOutcome::Installed)
}

/// The `npm install` arguments for an npm entry (design D3: `--prefix`
/// pointed into the entry, the exact locked `<package>@<version>`).
pub fn npm_entry_args(package: &str, version: &str, entry: &Path) -> Vec<String> {
    vec![
        "install".to_string(),
        "--prefix".to_string(),
        entry.display().to_string(),
        format!("{package}@{version}"),
    ]
}

/// Install an npm-built entry: run `npm` with the given arguments (which
/// must install under `<entry>` via `--prefix`), bind the shim-facing
/// `bin/<tool>` from npm's `.bin` entry, then record the
/// [`UNVERIFIED_BUILD`] identity (design D3).
pub fn ensure_npm_entry(
    store_root: &Path,
    tool: &str,
    version: &str,
    target: &str,
    args: &[String],
) -> Result<EntryOutcome> {
    validate_component(tool, "tool name")?;
    validate_component(version, "version")?;
    validate_component(target, "target")?;
    let entry = entry_path(store_root, tool, version, target);
    if entry_installed(&entry) {
        return Ok(EntryOutcome::Present);
    }
    InstallMethod::Npm.check_prerequisites()?;
    run_package_manager("npm", npm_command("npm"), args, "npm install")?;
    bind_npm_bin(&entry, tool)?;
    write_method_identity(&entry, tool, version, target, InstallMethod::Npm)?;
    Ok(EntryOutcome::Installed)
}

/// Run a package-manager child under the restricted-privilege policy
/// (DDL-uu8), inheriting stdio so build output stays visible.
fn run_package_manager(
    program: &str,
    mut command: Command,
    args: &[String],
    what: &str,
) -> Result<()> {
    apply_child_policy(&mut command, ExecutionScope::PackageBuild, &[])
        .map_err(|e| DdlError::InstallFailed(format!("{what} rejected by child policy: {e}")))?;
    let status = command
        .args(args)
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .status()
        .map_err(|e| DdlError::InstallFailed(format!("Failed to run {program}: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(DdlError::InstallFailed(format!(
            "{what} exited with code {}",
            status.code().unwrap_or(-1)
        )))
    }
}

/// Bind the shim-facing `bin/<tool>` from npm's `.bin` entry (design D3:
/// "the shim executes `<entry>/bin/<name>`"). npm's `.bin` entry is a
/// symlink to the package's own launcher, and that launcher resolves its
/// imports RELATIVE TO ITSELF (ESM packages keep `dist/` beside `bin/`),
/// so a bare copy out of `node_modules` breaks them — the bound bin died
/// with ERR_MODULE_NOT_FOUND on every npm-channel entry (found on
/// openspec 2.1.0 during the DDL-5f0m fleet rollout). POSIX binds a
/// two-line stub that execs the real launcher in place: the package tree
/// under `node_modules` keeps every relative path intact. Windows npm
/// shims are `.cmd` files without such relative imports and keep the copy.
fn bind_npm_bin(entry: &Path, tool: &str) -> Result<()> {
    let bin_dir = entry.join(BIN_DIR);
    std::fs::create_dir_all(&bin_dir).map_err(DdlError::Io)?;
    let source = entry
        .join("node_modules")
        .join(".bin")
        .join(binary_file_name(tool));
    if !source.is_file() {
        return Err(DdlError::InstallFailed(format!(
            "npm produced no {} under {} — cannot bind the store entry's bin",
            binary_file_name(tool),
            entry.join("node_modules/.bin").display()
        )));
    }
    let dest = bin_dir.join(binary_file_name(tool));
    if cfg!(windows) {
        std::fs::copy(&source, &dest).map_err(DdlError::Io)?;
        return make_executable(&dest);
    }
    let real = std::fs::canonicalize(&source).map_err(DdlError::Io)?;
    let rel = relative_to(&bin_dir, &real);
    let stub = format!(
        "#!/bin/sh\n# ddl bind: exec the npm launcher in place — its relative imports\n# resolve inside the package tree under node_modules (a bare copy\n# breaks them). Generated by ddl install; do not edit.\nexec \"$(dirname \"$0\")/{}\" \"$@\"\n",
        rel.display()
    );
    std::fs::write(&dest, stub).map_err(DdlError::Io)?;
    make_executable(&dest)
}

/// The path `to` (absolute) expressed relative to the directory `from`
/// (absolute): walk the common component prefix, then one `..` per
/// remaining `from` component. Both sides are canonicalized by the caller
/// when they come from symlink resolution.
fn relative_to(from: &Path, to: &Path) -> PathBuf {
    use std::path::Component;
    let from_parts: Vec<_> = from.components().collect();
    let to_parts: Vec<_> = to.components().collect();
    let mut common = 0;
    while common < from_parts.len()
        && common < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }
    let mut rel = PathBuf::new();
    for _ in common..from_parts.len() {
        rel.push("..");
    }
    for part in &to_parts[common..] {
        if let Component::Normal(part) = part {
            rel.push(part);
        }
    }
    rel
}

/// Record the `Unverified-build` identity of a cargo/npm entry.
fn write_method_identity(
    entry: &Path,
    tool: &str,
    version: &str,
    target: &str,
    method: InstallMethod,
) -> Result<()> {
    let identity = StoreIdentity {
        tool: tool.to_string(),
        version: version.to_string(),
        target: target.to_string(),
        sha256: None,
        source: None,
        provenance: None,
        contract_sha256: None,
        method: Some(method.to_string()),
        verification: UNVERIFIED_BUILD.to_string(),
    };
    let rendered = serde_json::to_string_pretty(&identity).map_err(DdlError::Serde)?;
    std::fs::write(entry.join(IDENTITY_FILE), rendered).map_err(DdlError::Io)
}

/// Resolve a lock's per-target entry into the artifact source the store
/// installs from (design D3: release sources install from their URL;
/// `method`-tagged targets install via cargo/npm).
fn source_from_lock_target(tool: &str, version: &str, target: &ToolTarget) -> ArtifactSource {
    match target.method.as_deref() {
        Some(m) if m == InstallMethod::Npm.to_string() => ArtifactSource::Npm {
            package: registry_package(tool),
            version: version.to_string(),
        },
        Some(m) if m == InstallMethod::Cargo.to_string() => ArtifactSource::Cargo {
            crate_name: crate_name(tool),
            version: version.to_string(),
        },
        _ => match &target.source {
            Some(url) => ArtifactSource::Release {
                url: url.clone(),
                sha256: target.sha256.clone(),
                provenance: target.provenance.clone(),
                contract_sha256: target.contract_sha256.clone(),
            },
            None => ArtifactSource::Cargo {
                crate_name: crate_name(tool),
                version: version.to_string(),
            },
        },
    }
}

/// The registry package for a tool (its npm package, falling back to the
/// crate name for registry-style entries).
fn registry_package(tool: &str) -> String {
    match find_tool(tool) {
        Some(t) => t.npm_package.unwrap_or(t.crate_name).to_string(),
        None => tool.to_string(),
    }
}

/// The crates.io package for a tool.
fn crate_name(tool: &str) -> String {
    match find_tool(tool) {
        Some(t) if !t.crate_name.is_empty() => t.crate_name.to_string(),
        _ => tool.to_string(),
    }
}

/// Parse a fleet bundle into the artifact source for one tool
/// (add-fleet-bundle-distribution): the tool's embedded archive is read,
/// digest-bound against `fleet-manifest.json`, and version-checked against
/// the lock. Any refusal is a [`BundleLookup::Miss`] carrying the reason —
/// the per-tool source is used instead, never a partial trust.
pub fn fleet_bundle_source(bundle: &[u8], source: &str, tool: &str, version: &str) -> BundleLookup {
    let (manifest, archive) = match read_bundle_entries(bundle, tool) {
        Ok(found) => found,
        Err(reason) => return BundleLookup::Miss(reason),
    };
    let Some(entry) = manifest.tools.get(tool) else {
        return BundleLookup::Miss("the tool is not in the bundle manifest");
    };
    if entry.version != version {
        return BundleLookup::Miss("the bundle pins a different version than the lock");
    }
    let Some(archive) = archive else {
        return BundleLookup::Miss("the tool's archive is missing from the bundle");
    };
    let actual = sha256_hex(&archive);
    if actual != entry.archive_sha256.to_lowercase() {
        return BundleLookup::Miss("the archive diverges from its manifest binding");
    }
    BundleLookup::Artifact(ArtifactSource::FleetBundle {
        archive,
        archive_sha256: actual,
        source: source.to_string(),
        contract_sha256: entry.contract_sha256.clone(),
    })
}

/// The `fleet-manifest.json` schema (canonical JSON, sorted keys).
#[derive(Debug, Deserialize)]
struct FleetBundleManifest {
    tools: BTreeMap<String, FleetBundleEntry>,
}

#[derive(Debug, Deserialize)]
struct FleetBundleEntry {
    version: String,
    archive_sha256: String,
    #[serde(default)]
    contract_sha256: Option<String>,
}

/// Read `fleet-manifest.json` and the tool's embedded archive from a
/// bundle: regular files only, size-bounded, refusing to guess.
fn read_bundle_entries(
    bundle: &[u8],
    tool: &str,
) -> std::result::Result<(FleetBundleManifest, Option<Vec<u8>>), &'static str> {
    let decoder = flate2::read::GzDecoder::new(bundle);
    let mut archive = tar::Archive::new(decoder);
    let mut manifest: Option<FleetBundleManifest> = None;
    let mut tool_archive: Option<Vec<u8>> = None;
    let mut entries = match archive.entries() {
        Ok(entries) => entries,
        Err(_) => return Err("the bundle is not a readable tar.gz"),
    };
    let archive_prefix = format!("{tool}_");
    loop {
        let next = match entries.next() {
            Some(Ok(entry)) => entry,
            Some(Err(_)) => return Err("the bundle could not be read"),
            None => break,
        };
        let mut entry = next;
        let path = match entry.path() {
            Ok(p) => p.to_path_buf(),
            Err(_) => return Err("the bundle could not be read"),
        };
        if !entry.header().entry_type().is_file() {
            return Err("the bundle carries a non-regular entry");
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return Err("a bundle entry has no usable name");
        };
        if name == "fleet-manifest.json" {
            let bytes = match read_bounded(&mut entry, MANIFEST_MAX_BYTES) {
                Ok(bytes) => bytes,
                Err(_) => return Err("fleet-manifest.json could not be read"),
            };
            match serde_json::from_slice(&bytes) {
                Ok(parsed) => manifest = Some(parsed),
                Err(_) => return Err("fleet-manifest.json is malformed"),
            }
        } else if name.starts_with(&archive_prefix) && name.ends_with(".tar.gz") {
            match read_bounded(&mut entry, crate::installer::MAX_RELEASE_ASSET_BYTES) {
                Ok(bytes) => tool_archive = Some(bytes),
                Err(_) => return Err("the tool's archive could not be read"),
            }
        }
    }
    match manifest {
        Some(manifest) => Ok((manifest, tool_archive)),
        None => Err("fleet-manifest.json is missing from the bundle"),
    }
}

/// Read a bundle entry fully, bounded by `max` bytes.
fn read_bounded<R: std::io::Read>(entry: &mut R, max: u64) -> std::io::Result<Vec<u8>> {
    let mut bounded = entry.take(max.saturating_add(1));
    let mut bytes = Vec::new();
    bounded.read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "bundle entry exceeds its size budget",
        ));
    }
    Ok(bytes)
}

/// Bring the store up to the lock for this machine's target: every locked
/// tool's current-target entry is ensured, consulting the published fleet
/// bundle first (task 2.4). Installed entries are never re-fetched, so a
/// populated store succeeds offline (*Offline sync with populated store*).
pub fn ensure_locked_entries(
    lock: &ToolsLock,
    ddl_home: &Path,
    verbose: bool,
) -> Result<StoreReport> {
    ensure_locked_entries_from_bundle(lock, ddl_home, fetch_published_bundle, verbose)
}

/// [`ensure_locked_entries`] with the bundle fetch injected (the
/// tests/fleet_pins.rs seam): the closure maps the lock's target key to the
/// bundle source label and bytes, or errors when no bundle is available.
pub fn ensure_locked_entries_from_bundle(
    lock: &ToolsLock,
    ddl_home: &Path,
    mut bundle_fetch: impl FnMut(&str) -> Result<(String, Vec<u8>)>,
    verbose: bool,
) -> Result<StoreReport> {
    let root = store_root(ddl_home);
    let mut report = StoreReport::default();
    let Some(target) = current_target_key() else {
        report.skipped = lock
            .tools
            .iter()
            .map(|(name, tool)| entry_label(name, &tool.version))
            .collect();
        return Ok(report);
    };
    // The bundle serves every tool, so it is fetched at most once per walk;
    // an unavailable bundle falls back to the per-tool sources (labeled).
    let mut bundle_memo: Option<Option<(String, std::sync::Arc<Vec<u8>>)>> = None;
    for (name, tool_lock) in &lock.tools {
        let entry = entry_path(&root, name, &tool_lock.version, &target);
        if entry_installed(&entry) {
            report.present.push(entry_label(name, &tool_lock.version));
            continue;
        }
        let bundle = match bundle_memo.clone() {
            Some(cached) => cached,
            None => {
                let resolved = match bundle_fetch(&target) {
                    Ok((label, bytes)) => Some((label, std::sync::Arc::new(bytes))),
                    Err(DdlError::NoReleaseBinary { .. }) => {
                        verbose_print(
                            verbose,
                            &format!("no fleet bundle for {target} — using per-tool sources"),
                        );
                        None
                    }
                    Err(e) => {
                        eprintln!("  ⚠ bundle-fetch-failed: {e} — using per-tool sources");
                        None
                    }
                };
                bundle_memo = Some(resolved.clone());
                resolved
            }
        };
        let Some(lock_target) = tool_lock.targets.get(&target) else {
            report.skipped.push(entry_label(name, &tool_lock.version));
            continue;
        };
        let bundle_source = bundle.and_then(|(label, bytes)| {
            match fleet_bundle_source(&bytes, &label, name, &tool_lock.version) {
                BundleLookup::Artifact(artifact) => Some(artifact),
                BundleLookup::Miss(reason) => {
                    verbose_print(
                        verbose,
                        &format!("fleet bundle: {name}: {reason} — using the per-tool source"),
                    );
                    None
                }
            }
        });
        let source = bundle_source
            .unwrap_or_else(|| source_from_lock_target(name, &tool_lock.version, lock_target));
        ensure_entry(&root, name, &tool_lock.version, &target, &source, verbose)?;
        report.installed.push(entry_label(name, &tool_lock.version));
    }
    Ok(report)
}

/// The lock's target key for the machine ddl runs on (the `tools.lock`
/// naming, e.g. `darwin-arm64`). The doctor environment check reads it to
/// resolve the store entry a lock's tool must have on this machine.
pub fn current_target_key() -> Option<String> {
    let platform = Platform::detect()?;
    Some(format!(
        "{}-{}",
        platform.os.as_str(),
        platform.arch.as_str()
    ))
}

/// The published fleet bundle asset URL for a lock target key
/// (`fleet-<ddl-version>-<target>.tar.gz`, release-asset token naming).
fn fetch_published_bundle(target: &str) -> Result<(String, Vec<u8>)> {
    let asset_target = target.replace('-', "_");
    let url = format!(
        "{FLEET_BUNDLE_URL}v{}/fleet-{}-{asset_target}.tar.gz",
        crate::VERSION,
        crate::VERSION
    );
    let bytes = fetch_release_asset(&url, "ddl")?;
    Ok((url, bytes.to_vec()))
}

/// The environment registry beside the store: `<ddl
/// home>/environments.toml` (DDL-5e98.1.11, tasks 7.1).
pub const ENVIRONMENTS_FILE: &str = "environments.toml";

/// The one schema version this ddl writes and reads for the registry.
pub const ENVIRONMENTS_SCHEMA: i64 = 1;

/// The environment registry file under a ddl home.
pub fn environments_path(ddl_home: &Path) -> PathBuf {
    ddl_home.join(ENVIRONMENTS_FILE)
}

/// The parsed `<ddl home>/environments.toml` (DDL-5e98.1.11): the
/// canonical `.ddl/tools.lock` paths `ddl sync` has served on this
/// machine, kept sorted and unique so the render is deterministic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Environments {
    pub schema: i64,
    #[serde(default)]
    pub environments: BTreeSet<String>,
}

impl Environments {
    /// Parse the registry from its TOML text.
    pub fn parse(contents: &str) -> Result<Self> {
        toml::from_str(contents).map_err(DdlError::Toml)
    }

    /// Render the registry as TOML: sorted lock paths, no timestamps —
    /// two identical states render byte-identically.
    pub fn render(&self) -> String {
        let mut out = format!(
            "# Environments `ddl sync` has served on this machine — written by ddl; read by `ddl gc`.\nschema = {ENVIRONMENTS_SCHEMA}\n"
        );
        let listed: Vec<String> = self
            .environments
            .iter()
            .map(|lock| format!("\"{lock}\""))
            .collect();
        out.push_str(&format!("environments = [{}]\n", listed.join(", ")));
        out
    }
}

/// Load the environment registry; a missing file is an empty registry. A
/// registry written by a newer ddl is refused: gc must never decide
/// removals from a registry it cannot fully read.
pub fn load_environments(path: &Path) -> Result<Environments> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Environments::default());
        }
        Err(e) => return Err(DdlError::Io(e)),
    };
    let registry = Environments::parse(&text)?;
    if registry.schema > ENVIRONMENTS_SCHEMA {
        return Err(DdlError::InstallFailed(format!(
            "environments.toml schema {} is newer than this ddl supports ({ENVIRONMENTS_SCHEMA}) — upgrade ddl",
            registry.schema
        )));
    }
    Ok(registry)
}

/// Record the environment a sync served (tasks 7.1): upsert the canonical
/// lock path — sorted, deduplicated — writing the registry only when it
/// changes, so re-syncing an unchanged environment is byte-identical.
pub fn record_environment(ddl_home: &Path, lock_path: &Path) -> Result<()> {
    let served = std::fs::canonicalize(lock_path)?
        .to_string_lossy()
        .into_owned();
    let path = environments_path(ddl_home);
    let mut registry = load_environments(&path)?;
    if !registry.environments.insert(served) {
        return Ok(());
    }
    registry.schema = ENVIRONMENTS_SCHEMA;
    std::fs::create_dir_all(ddl_home)?;
    crate::dot_ddl::write_bytes_atomic(&path, registry.render().as_bytes())
}

/// What gc removed (DDL-5e98.1.11).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GcReport {
    /// `"<tool> <version> <target>"` entries removed.
    pub dropped: Vec<String>,
    /// Bytes reclaimed by the removals.
    pub reclaimed_bytes: u64,
    /// Entries kept because a live lock references their version.
    pub kept: usize,
    /// Environment records dropped because their working tree is gone.
    pub pruned_environments: Vec<String>,
}

/// Garbage-collect the shared store (DDL-5e98.1.11, scenario *Unused
/// entries collected*): keep every entry whose `(tool, version)` is locked
/// by the global default environment, or by `.ddl/tools.lock` in the
/// working tree or on any local branch of a registered environment;
/// remove the rest; prune records whose working tree is gone. The keep set
/// is read in full before the first removal, and an unreadable registry
/// aborts before any store mutation.
pub fn gc_store(store_root: &Path, ddl_home: &Path) -> Result<GcReport> {
    let registry_path = environments_path(ddl_home);
    let registry = load_environments(&registry_path)?;
    let mut live: Vec<&str> = Vec::new();
    let mut pruned = Vec::new();
    for lock in &registry.environments {
        if Path::new(lock).exists() {
            live.push(lock.as_str());
        } else {
            pruned.push(lock.clone());
        }
    }
    let mut keep = global_versions(ddl_home);
    for lock in &live {
        keep.extend(environment_versions(Path::new(lock)));
    }
    let mut report = GcReport::default();
    for tool_dir in sorted_subdirs(store_root)? {
        for version_dir in sorted_subdirs(&tool_dir)? {
            for target_dir in sorted_subdirs(&version_dir)? {
                if !entry_installed(&target_dir) {
                    continue;
                }
                let tool = component(&tool_dir);
                let version = component(&version_dir);
                if keep.contains(&(tool.clone(), version.clone())) {
                    report.kept += 1;
                    continue;
                }
                let label = format!("{tool} {version} {}", component(&target_dir));
                let bytes = tree_bytes(&target_dir);
                std::fs::remove_dir_all(&target_dir)?;
                report.dropped.push(label);
                report.reclaimed_bytes += bytes;
            }
            let _ = std::fs::remove_dir(&version_dir);
        }
        let _ = std::fs::remove_dir(&tool_dir);
    }
    if !pruned.is_empty() {
        let kept = Environments {
            schema: ENVIRONMENTS_SCHEMA,
            environments: live.iter().map(|lock| (*lock).to_string()).collect(),
        };
        crate::dot_ddl::write_bytes_atomic(&registry_path, kept.render().as_bytes())?;
    }
    report.pruned_environments = pruned;
    Ok(report)
}

/// The global default environment's `(tool, version)` pairs (tasks 7.1):
/// its lock once it exists (DDL-5e98.1.15), else the fleet pins' offline
/// chain — gc never consults the network, so an offline gc still keeps
/// the global pins' versions.
fn global_versions(ddl_home: &Path) -> BTreeSet<(String, String)> {
    let mut keep = match global_lock(ddl_home) {
        Ok(lock) => lock
            .tools
            .into_iter()
            .map(|(tool, entry)| (tool, entry.version))
            .collect(),
        Err(_) => BTreeSet::new(),
    };
    keep.extend(crate::fleet_pins::offline_pins(ddl_home));
    keep
}

/// The global default environment's lock file name under the ddl home
/// (DDL-5e98.1.15, spec tool-environments § Global Default
/// Environment): one environment per machine, answers only when no
/// repository lock exists.
pub const GLOBAL_LOCK_FILE: &str = "tools.lock";

/// The global default environment's lock path under a ddl home.
pub fn global_lock_path(ddl_home: &Path) -> PathBuf {
    ddl_home.join(GLOBAL_LOCK_FILE)
}

/// The global default environment's lock, seeding it from the fleet pins
/// on first use (spec: initialized from the fleet pins). The seed uses
/// the pins' offline chain — cache, then the embedded copy — because the
/// callers (the shim, gc) must never wait on a fetch; the published file
/// lands in the cache as soon as any command resolves the pins, and the
/// seeded lock is authoritative afterwards. A lock already on disk is
/// returned untouched.
pub fn ensure_global_lock(ddl_home: &Path) -> Result<ToolsLock> {
    let path = global_lock_path(ddl_home);
    if let Some(lock) = ToolsLock::load(&path)? {
        return Ok(lock);
    }
    let declarations: BTreeMap<String, String> = crate::fleet_pins::offline_pins(ddl_home)
        .into_iter()
        .collect();
    let lock = ToolsLock::resolve(
        &declarations,
        &crate::manifest::InstallLock::default(),
        None,
    )?;
    std::fs::create_dir_all(ddl_home)?;
    lock.write(&path)?;
    Ok(lock)
}

/// The parsed global default environment lock; a missing file is an
/// empty lock (matching [`ToolsLock::load`]'s repository behavior).
fn global_lock(ddl_home: &Path) -> Result<ToolsLock> {
    Ok(ToolsLock::load(&global_lock_path(ddl_home))?.unwrap_or_default())
}

/// The `(tool, version)` pairs one environment keeps: its working-tree
/// lock plus `.ddl/tools.lock` on every local branch (design D3: an
/// unmerged branch's versions survive offline; a branch without a lock or
/// a tree git cannot read simply contributes nothing).
fn environment_versions(lock_path: &Path) -> BTreeSet<(String, String)> {
    let mut keep = BTreeSet::new();
    let Some(tree) = lock_path.parent().and_then(Path::parent) else {
        return keep;
    };
    if let Ok(text) = std::fs::read_to_string(tree.join(".ddl/tools.lock")) {
        keep.extend(lock_versions(&text));
    }
    for branch in local_branches(tree) {
        if let Some(text) = branch_lock(tree, &branch) {
            keep.extend(lock_versions(&text));
        }
    }
    keep
}

/// The `(tool, version)` pairs a lock text pins; an unparsable lock
/// contributes nothing rather than failing the whole gc.
fn lock_versions(text: &str) -> BTreeSet<(String, String)> {
    ToolsLock::parse(text)
        .map(|lock| {
            lock.tools
                .into_iter()
                .map(|(tool, entry)| (tool, entry.version))
                .collect()
        })
        .unwrap_or_default()
}

/// The local branch names of the git repository at `tree`; no git, no
/// repository, or a failing git yields none.
fn local_branches(tree: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["for-each-ref", "refs/heads", "--format=%(refname:short)"])
        .output();
    match output {
        Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// A branch's `.ddl/tools.lock` text, when the branch carries one.
fn branch_lock(tree: &Path, branch: &str) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(tree)
        .args(["show", &format!("{branch}:.ddl/tools.lock")])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The file-name component of a store path segment.
fn component(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The subdirectories of `dir`, sorted; an absent directory yields none
/// (an absent store has nothing to collect).
fn sorted_subdirs(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(DdlError::Io(e)),
    };
    for entry in entries {
        let path = entry?.path();
        if path.is_dir() {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// Total bytes of every file under `dir`, links not followed (a store
/// entry holds no links by design).
fn tree_bytes(dir: &Path) -> u64 {
    let mut total = 0;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return total;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += tree_bytes(&path);
        } else if let Ok(meta) = std::fs::symlink_metadata(&path) {
            total += meta.len();
        }
    }
    total
}
