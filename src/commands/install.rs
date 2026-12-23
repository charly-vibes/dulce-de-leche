//! `ddl install <tool>` — install one tool into the nearest environment.
//!
//! Purpose: the single-tool entry point of the per-repo tool environments
//! (openspec add-tool-environments, bootstrap § Install Command).
//! Responsibilities: resolve the tool, keep the DDL-zw4 fast path (an
//! already-installed PATH tool is only recorded), resolve the nearest
//! environment — the nearest `.ddl/` with a declaration or lock above the
//! cwd, or the global default environment (`--global`, or outside any
//! repository) — and install the declared (or fleet-pin) version into the
//! shared store, recording the machine-verified digest on the lock's
//! current target. Rationale: the declaration wins over the pin (install
//! never bumps a declared version — that is `ddl upgrade`'s move), the
//! lock keeps every other tool's entries verbatim so only the nearest
//! environment changes, and a store entry already present is verified
//! against the lock instead of refetched (idempotent installs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;
use crate::dot_ddl::{ToolLock, ToolTarget, ToolsLock};
use crate::platform::Tool;
use crate::store::{ArtifactSource, EntryOutcome};

/// The environment a command targets: the nearest repository environment
/// (its root holds `.ddl/`), or the global default environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EnvTarget {
    /// The repository whose `.ddl/` anchors the environment; the root is
    /// the directory CONTAINING `.ddl/`.
    Repo(PathBuf),
    /// ddl's home: one machine-global lock (`<ddl home>/tools.lock`),
    /// seeded from the fleet pins.
    Global,
}

/// Resolve the target environment: `--global` always wins; otherwise the
/// nearest ancestor with `.ddl/tools.toml` or `.ddl/tools.lock` anchors
/// the environment, and outside any repository the global default
/// environment answers (spec tool-environments § Global Default
/// Environment).
pub(crate) fn resolve_env_target(explicit_global: bool) -> Result<EnvTarget> {
    if explicit_global {
        return Ok(EnvTarget::Global);
    }
    let mut dir = std::env::current_dir()?;
    loop {
        let ddl = dir.join(".ddl");
        if ddl.join("tools.toml").exists() || ddl.join("tools.lock").exists() {
            return Ok(EnvTarget::Repo(dir));
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            None => return Ok(EnvTarget::Global),
        }
    }
}

/// The environment's declaration path; the global environment has none
/// (its lock is seeded from the fleet pins).
pub(crate) fn declaration_path(env: &EnvTarget) -> Option<PathBuf> {
    match env {
        EnvTarget::Repo(root) => Some(root.join(".ddl/tools.toml")),
        EnvTarget::Global => None,
    }
}

/// The environment's lock path: the repository's `.ddl/tools.lock`, or the
/// global default environment's lock under the ddl home.
pub(crate) fn lock_path(env: &EnvTarget, ddl_home: &Path) -> PathBuf {
    match env {
        EnvTarget::Repo(root) => root.join(".ddl/tools.lock"),
        EnvTarget::Global => crate::store::global_lock_path(ddl_home),
    }
}

/// A caller-mistake rejection: prints and exits 2 (the sync convention —
/// a wrong invocation is not a ddl failure), and records the scratch
/// error for `ddl feedback bug --from-last-error` (genesis feedback reads
/// it from $XDG_CACHE_HOME; found missing on CI where the feedback tests
/// exercise the real reject path).
pub(crate) fn reject(msg: &str, json: bool) -> ! {
    genesis::feedback::scratch::write_scratch_best_effort(
        "ddl",
        &genesis::feedback::scratch::ErrorRecord {
            ts: chrono::Utc::now().to_rfc3339(),
            argv: std::env::args().collect(),
            exit: 2,
            footer: None,
            kind: "error".to_string(),
            message: Some(msg.to_string()),
        },
    );
    output::print_error(msg, json);
    std::process::exit(2);
}

/// Test seam: `DDL_RELEASE_MIRROR` replaces the `https://` scheme and
/// authority of release URLs with the mirror base, keeping the full host
/// path — so end-to-end install/upgrade tests can serve releases from a
/// local fixture server. Verification is unaffected: the lock's digests
/// and the release's own checksums/provenance are checked exactly as for
/// the canonical URLs.
pub(crate) fn mirrored(url: &str) -> String {
    match std::env::var("DDL_RELEASE_MIRROR") {
        Ok(base) if !base.is_empty() => {
            let rest = url.strip_prefix("https://").unwrap_or(url);
            format!("{}/{}", base.trim_end_matches('/'), rest)
        }
        _ => url.to_string(),
    }
}

/// The fleet pin for `tool` from the offline chain (cache, then embedded):
/// the same reference view the shim's global seed and `ddl gc` use, so no
/// install or upgrade ever waits on a fetch to know the pins.
pub(crate) fn fleet_pin(ddl_home: &Path, tool: &str) -> Option<String> {
    crate::fleet_pins::offline_pins(ddl_home)
        .into_iter()
        .find(|(name, _)| name == tool)
        .map(|(_, version)| version)
}

/// Parse the environment's declaration into the full document (tools
/// table plus the auxiliary `[dev]`/`[diverge]` tables) — an absent file
/// is an empty declaration. A parse error is a caller mistake: exit 2.
pub(crate) fn declaration_doc(env: &EnvTarget, json: bool) -> Result<toml::Value> {
    let Some(path) = declaration_path(env) else {
        return Ok(toml::Value::Table(Default::default()));
    };
    if !path.exists() {
        return Ok(toml::Value::Table(Default::default()));
    }
    let text = std::fs::read_to_string(&path).map_err(DdlError::Io)?;
    match toml::from_str(&text) {
        Ok(doc) => Ok(doc),
        Err(e) => reject(&format!("cannot parse .ddl/tools.toml: {e}"), json),
    }
}

/// The declared exact version of `tool`, when the declaration lists one.
pub(crate) fn declared_version(doc: &toml::Value, tool: &str) -> Option<String> {
    doc.get("tools")
        .and_then(|tools| tools.get(tool))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// The `[diverge]` reason recorded for `tool`, when declared.
pub(crate) fn diverge_reason(doc: &toml::Value, tool: &str) -> Option<String> {
    doc.get("diverge")
        .and_then(|table| table.get(tool))
        .and_then(|v| v.as_str())
        .map(str::to_string)
}

/// Set `tools.<tool> = version` in the declaration document, preserving
/// the auxiliary tables — the declaration is hand-edited, so a rewrite
/// must not drop `[dev]` or `[diverge]`.
pub(crate) fn set_declaration_tool(doc: &mut toml::Value, tool: &str, version: &str) {
    let table = doc.as_table_mut().expect("declaration document");
    let tools = table
        .entry("tools")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .expect("the [tools] table");
    tools.insert(tool.to_string(), toml::Value::String(version.to_string()));
}

/// Declare `diverge.<tool> = reason` in the declaration document (the
/// canary upgrade's recorded divergence).
pub(crate) fn declare_divergence(doc: &mut toml::Value, tool: &str, reason: &str) {
    let table = doc.as_table_mut().expect("declaration document");
    let diverge = table
        .entry("diverge")
        .or_insert_with(|| toml::Value::Table(Default::default()))
        .as_table_mut()
        .expect("the [diverge] table");
    diverge.insert(tool.to_string(), toml::Value::String(reason.to_string()));
}

/// Remove `diverge.<tool>` from the declaration document; returns the
/// removed reason when the tool was declared divergent.
pub(crate) fn remove_declaration_diverge(doc: &mut toml::Value, tool: &str) -> Option<String> {
    let reason = diverge_reason(doc, tool)?;
    if let Some(table) = doc.get_mut("diverge").and_then(|t| t.as_table_mut()) {
        table.remove(tool);
        if table.is_empty() {
            doc.as_table_mut().unwrap().remove("diverge");
        }
    }
    Some(reason)
}

/// Render and write the declaration document atomically (the sync write
/// primitive — deterministic TOML, staged replace).
pub(crate) fn write_declaration(env: &EnvTarget, doc: &toml::Value) -> Result<()> {
    let Some(path) = declaration_path(env) else {
        return Ok(());
    };
    let rendered = toml::to_string_pretty(doc)
        .map_err(|e| DdlError::Other(format!("cannot render the declaration: {e}")))?;
    crate::dot_ddl::write_bytes_atomic(&path, rendered.as_bytes())
}

/// The store artifact source for a lock target, release URLs mirrored
/// (design D3): a method-tagged target installs via its package manager, a
/// source-tagged target downloads its release archive.
pub(crate) fn artifact_source_for(
    tool: &Tool,
    version: &str,
    target: &ToolTarget,
) -> ArtifactSource {
    match target.method.as_deref() {
        Some("npm install") => ArtifactSource::Npm {
            package: tool.npm_package.unwrap_or(tool.crate_name).to_string(),
            version: version.to_string(),
        },
        Some("cargo install") => ArtifactSource::Cargo {
            crate_name: tool.crate_name.to_string(),
            version: version.to_string(),
        },
        _ => match &target.source {
            Some(url) => ArtifactSource::Release {
                url: mirrored(url),
                sha256: target.sha256.clone(),
                provenance: target.provenance.clone(),
                contract_sha256: target.contract_sha256.clone(),
            },
            None => ArtifactSource::Cargo {
                crate_name: tool.crate_name.to_string(),
                version: version.to_string(),
            },
        },
    }
}

/// The `identity.json` of a store entry, when present and parsable.
pub(crate) fn read_store_identity(
    store_root: &Path,
    tool: &str,
    version: &str,
    target: &str,
) -> Option<crate::store::StoreIdentity> {
    let entry = crate::store::entry_path(store_root, tool, version, target);
    let text = std::fs::read_to_string(entry.join(crate::store::IDENTITY_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Rebuild the environment's lock with `tool` at `version`, keeping every
/// other tool's entries verbatim (only the nearest environment changes).
pub(crate) fn rebuild_lock(existing: &ToolsLock, tool: &str, version: &str) -> Result<ToolsLock> {
    let mut decls: BTreeMap<String, String> = existing
        .tools
        .iter()
        .map(|(name, entry)| (name.clone(), entry.version.clone()))
        .collect();
    decls.insert(tool.to_string(), version.to_string());
    ToolsLock::resolve(
        &decls,
        &crate::manifest::InstallLock::default(),
        Some(existing),
    )
}

/// The environment's lock, loaded or seeded: the global environment seeds
/// from the fleet pins on first use; a repository lock is read as-is.
pub(crate) fn load_env_lock(env: &EnvTarget, ddl_home: &Path) -> Result<ToolsLock> {
    match env {
        EnvTarget::Global => crate::store::ensure_global_lock(ddl_home),
        EnvTarget::Repo(_) => Ok(ToolsLock::load(&lock_path(env, ddl_home))?.unwrap_or_default()),
    }
}

/// Write the environment's lock when it changed, registering it in the
/// gc registry like `ddl sync` does.
pub(crate) fn write_env_lock_if_changed(
    env: &EnvTarget,
    ddl_home: &Path,
    current: &ToolsLock,
    updated: &ToolsLock,
) -> Result<bool> {
    if current.render() == updated.render() {
        return Ok(false);
    }
    updated.write(&lock_path(env, ddl_home))?;
    crate::store::record_environment(ddl_home, &lock_path(env, ddl_home))?;
    Ok(true)
}

/// The manifest of an environment root, created on first install (the
/// spec's `.ddl/manifest.json` update). The global environment tracks no
/// repository manifest.
pub(crate) fn env_manifest(root: &Path) -> Result<DdlDir> {
    DdlDir::create_at(&root.join(".ddl"))
}

/// One store entry's coordinates: which tool, at which version, for which
/// target key. Groups the identity arguments the store-entry flows share.
pub(crate) struct StoreEntry<'a> {
    pub tool: &'a Tool,
    pub version: &'a str,
    pub target: &'a str,
}

/// Ensure one `(tool, version, target)` store entry, falling back to a
/// cargo build into the store when the release publishes no binary
/// (bootstrap § Install known tool).
pub(crate) fn ensure_with_fallback(
    store_root: &Path,
    entry: &StoreEntry<'_>,
    source: &ArtifactSource,
    verbose: bool,
) -> Result<EntryOutcome> {
    let StoreEntry {
        tool,
        version,
        target,
    } = entry;
    match crate::store::ensure_entry(store_root, tool.name, version, target, source, verbose) {
        Err(DdlError::NoReleaseBinary { .. }) => {
            let fallback = ArtifactSource::Cargo {
                crate_name: tool.crate_name.to_string(),
                version: version.to_string(),
            };
            crate::store::ensure_entry(store_root, tool.name, version, target, &fallback, verbose)
        }
        other => other,
    }
}

/// Handle the already-on-PATH case: report the tracked version, or probe
/// and record an untracked install (DDL-zw4) so manifest-driven paths
/// (status, version --json) see it. Source "skipped" matches the init
/// already-installed flow. Returns true when the install can be skipped.
fn already_installed(
    tool: &crate::platform::Tool,
    ddl_dir: &mut DdlDir,
    args: &crate::cli::Args,
) -> Result<bool> {
    if !crate::installer::is_tool_installed(tool.name) {
        return Ok(false);
    }
    if let Some(entry) = ddl_dir.manifest.get_tool(tool.name) {
        let msg = format!(
            "{} v{} is already installed (via {})",
            tool.name, entry.installed, entry.source
        );
        output::print_success(&msg, args.is_json());
    } else {
        let ver = crate::installer::get_installed_version(tool.name)
            .unwrap_or_else(|| "unknown".to_string());
        ddl_dir.record_installed(tool.name, &ver, "skipped")?;
        let msg = format!("{} v{} is already installed on PATH", tool.name, ver);
        output::print_success(&msg, args.is_json());
    }
    Ok(true)
}

/// Install into the target environment: declare the version, resolve the
/// lock entry, ensure the store entry, record the manifest.
fn install_into_environment(tool: &Tool, global: bool, args: &crate::cli::Args) -> Result<()> {
    let json = args.is_json();
    let verbose = args.verbose_quiet.raw_count() >= 1;
    let ddl_home = crate::store::ddl_home()?;
    let store_root = crate::store::store_root(&ddl_home);
    let env = resolve_env_target(global)?;

    // The version: the declaration wins; otherwise the fleet pin.
    let mut doc = declaration_doc(&env, json)?;
    let declared = declared_version(&doc, tool.name);
    let version = match declared.clone() {
        Some(v) => {
            if let Err(msg) = crate::dot_ddl::validate_version(tool.name, &v) {
                reject(&msg, json);
            }
            v
        }
        None => fleet_pin(&ddl_home, tool.name).ok_or_else(|| {
            DdlError::InstallFailed(format!(
                "{} is neither declared in the environment nor fleet-pinned — \
                 declare it in .ddl/tools.toml",
                tool.name
            ))
        })?,
    };
    if tool.name == "ddl" && crate::platform::below_environment_floor(&version) {
        return Err(DdlError::InstallFailed(format!(
            "ddl = \"{version}\" is below the environment floor ({}) — the \
             environment cannot lock an older resolver; raise the declaration",
            crate::platform::ENVIRONMENT_FLOOR
        )));
    }

    // The lock: other tools' entries kept verbatim, this entry resolved.
    let existing = load_env_lock(&env, &ddl_home)?;
    let mut updated = rebuild_lock(&existing, tool.name, &version)?;

    // Install this machine's target entry from the resolved lock entry.
    let Some(target) = crate::store::current_target_key() else {
        return Err(DdlError::UnsupportedPlatform(
            "this machine has no store target".to_string(),
        ));
    };
    let lock_target = updated
        .tools
        .get(tool.name)
        .and_then(|entry| entry.targets.get(&target))
        .cloned()
        .unwrap_or_default();
    let source = artifact_source_for(tool, &version, &lock_target);
    let store_entry = StoreEntry {
        tool,
        version: &version,
        target: &target,
    };
    let outcome = ensure_with_fallback(&store_root, &store_entry, &source, verbose)?;

    let already = outcome == EntryOutcome::Present;
    if already {
        verify_stored_entry(&store_root, &store_entry, &lock_target)?;
    } else if let Some(digest) =
        read_store_identity(&store_root, tool.name, &version, &target).and_then(|i| i.sha256)
    {
        // Record the machine-verified digest on the lock's current target.
        if let Some(slot) = updated
            .tools
            .get_mut(tool.name)
            .and_then(|entry| entry.targets.get_mut(&target))
        {
            slot.sha256 = Some(digest);
            slot.provenance = Some("machine-verified".to_string());
        }
    }

    // The shim: the resolver binary itself linked under the tool's name —
    // argv[0] dispatch resolves through the lock and execs this store
    // entry (DDL-5e98.1.18). Found unwired on the fresh-runner CI run,
    // where the smoke never found `bd` after a successful provisioning.
    // The shim links under the tool's INVOCATION name (what gates call —
    // specodelic ships `spk`), not the registry key the lock and store
    // use; the shim's resolution maps the invocation back (DDL-5f0m).
    crate::store::install_tool_shims(tool.name)?;

    // Writes: declaration + lock for a repository environment, the global
    // lock only for `--global`.
    match &env {
        EnvTarget::Repo(root) => {
            if declared.as_deref() != Some(version.as_str()) {
                set_declaration_tool(&mut doc, tool.name, &version);
                write_declaration(&env, &doc)?;
            }
            write_env_lock_if_changed(&env, &ddl_home, &existing, &updated)?;
            env_manifest(root)?.record_installed(tool.name, &version, "environment")?;
        }
        EnvTarget::Global => {
            write_env_lock_if_changed(&env, &ddl_home, &existing, &updated)?;
        }
    }

    // Report — a reinstall points at the upgrade when a newer pin exists.
    let message = if already {
        let mut message = format!("{} {version} is already installed", tool.name);
        if fleet_pin(&ddl_home, tool.name).is_some_and(|pin| pin != version) {
            message.push_str(&format!(
                "\nA newer release is pinned by the fleet — run `ddl upgrade {}`.",
                tool.name
            ));
        }
        message
    } else {
        format!("{} {version} installed", tool.name)
    };
    output::print_install_result(true, tool.name, &message, json);
    Ok(())
}

/// Verify a store entry already present against the lock's digest for the
/// target: where both the lock and the entry record a sha256 and they
/// disagree, the entry was not installed from the locked artifact.
fn verify_stored_entry(
    store_root: &Path,
    entry: &StoreEntry<'_>,
    lock_target: &ToolTarget,
) -> Result<()> {
    let tool = entry.tool.name;
    let version = entry.version;
    let target = entry.target;
    let Some(expected) = lock_target.sha256.as_deref() else {
        return Ok(());
    };
    let Some(actual) =
        read_store_identity(store_root, tool, version, target).and_then(|identity| identity.sha256)
    else {
        return Ok(());
    };
    // DDL-ajw: both recorded digests must parse as SHA-256 — a corrupt
    // record refuses the verification, it never compares equal to itself.
    let expected = crate::manifest::lock_sha256(expected)?;
    let actual = crate::manifest::lock_sha256(&actual)?;
    if actual != expected {
        return Err(DdlError::InstallFailed(format!(
            "{tool} {version} is in the store but its recorded digest does not \
             match the lock — the entry was not installed from the locked \
             artifact; run `ddl sync` to repair"
        )));
    }
    Ok(())
}

/// `ddl install <tool> [--global]` — install a single tool into the
/// nearest environment (or the global default environment with --global).
pub fn cmd_install(tool_name: &str, args: &crate::cli::Args, global: bool) -> Result<()> {
    let json = args.is_json();
    let tool = match crate::platform::resolve_tool(tool_name) {
        Ok(tool) => tool,
        Err(msg) => reject(&msg, json),
    };

    // DDL-zw4 fast path: a tool already on PATH is only recorded — a
    // --global install never touches the working directory. The fast path
    // yields to the nearest environment's declaration: the declaration
    // wins over a recorded install (module doc; environments contract), so
    // `ddl install <tool>` still fills the store with the declared version
    // on machines that already recorded the tool — otherwise no such
    // machine could ever reach a passing `ddl.repo.env` (found blocking
    // DDL-5e98.1.13's canary meter).
    if !global && !declared_here(tool)? {
        let mut ddl_dir = DdlDir::find_or_create()?;
        if already_installed(tool, &mut ddl_dir, args)? {
            return Ok(());
        }
    }
    install_into_environment(tool, global, args)
}

/// Whether the nearest environment's declaration lists `tool` at an exact
/// version. A Global environment declares nothing.
fn declared_here(tool: &Tool) -> Result<bool> {
    let env = resolve_env_target(false)?;
    let Some(path) = declaration_path(&env) else {
        return Ok(false);
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let doc: toml::Value = toml::from_str(&text)?;
    Ok(declared_version(&doc, tool.name).is_some())
}

/// A single tool's resolved lock entry (the rebuild of one tool at one
/// version), shared with the upgrade flow.
pub(crate) fn resolved_entry(tool: &Tool, version: &str) -> Result<ToolLock> {
    let decls = BTreeMap::from([(tool.name.to_string(), version.to_string())]);
    Ok(
        ToolsLock::resolve(&decls, &crate::manifest::InstallLock::default(), None)?
            .tools
            .get(tool.name)
            .cloned()
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declaration_document_round_trips_auxiliary_tables() {
        let doc: toml::Value = toml::from_str(
            "[tools]\nwai = \"2026.11.17\"\n\n[dev]\nspk = { bin = \"t\", build = \"b\" }\n\n[diverge]\nwai = \"reason\"\n",
        )
        .unwrap();
        assert_eq!(declared_version(&doc, "wai").as_deref(), Some("2026.11.17"));
        assert_eq!(diverge_reason(&doc, "wai").as_deref(), Some("reason"));
        let mut doc = doc;
        set_declaration_tool(&mut doc, "wai", "2026.12.2");
        assert_eq!(declared_version(&doc, "wai").as_deref(), Some("2026.12.2"));
        assert!(
            doc.get("dev").is_some() && diverge_reason(&doc, "wai").is_some(),
            "auxiliary tables survive the rewrite"
        );
        assert_eq!(
            remove_declaration_diverge(&mut doc, "wai").as_deref(),
            Some("reason")
        );
        assert!(diverge_reason(&doc, "wai").is_none());
        assert!(
            doc.get("diverge").is_none(),
            "an empty [diverge] is removed"
        );
    }
}
