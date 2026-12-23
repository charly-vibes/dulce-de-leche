//! `ddl sync` — apply the declared tool environment.
//!
//! Purpose: the entry point that reads `.ddl/tools.toml` and applies it.
//! Responsibilities (DDL-5e98.1.1 slice only): validate the declaration
//! (exact versions, registry-name keys), the one-time import of
//! `versions.ddl.toml` when the declaration is absent (legacy
//! `.ddl/lock.json` entries merged as the current target), and reporting.
//! Rationale: the rejection cases exit 2 — a declaration error is a caller
//! mistake, not a ddl failure (exit 1) — and the import is one-time: once
//! `.ddl/tools.toml` exists, the legacy file is no longer read. Sync then
//! writes the committed `.ddl/tools.lock` (DDL-5e98.1.14): deterministic
//! TOML, schema 1, with the legacy `.ddl/lock.json` entry merged once as
//! the current target, so two runs on an unchanged declaration leave the
//! lock byte-identical. The store and install behavior belong to later
//! slices (DDL-5e98.1.12). Rationale (DDL-5e98.1.4, design D5): the `ddl`
//! entry can never pin a release below the environment floor — an older
//! locked ddl could not serve this environment's own commands — so sync
//! rejects such declarations with exit 1 before any write. Rationale
//! (DDL-5e98.1.11): each served lock is
//! recorded in `<ddl home>/environments.toml` — canonical path, sorted,
//! deduplicated, byte-identical on re-record — so `ddl gc` knows which
//! working trees and branches still need their store entries.

use std::collections::BTreeMap;
use std::path::Path;
use std::process;

use crate::cli::Args;
use crate::dot_ddl::{Declarations, ToolsLock, ToolsToml, normalize_name, validate_version};
use crate::error::Result;
use crate::manifest::{InstallLock, parse_fleet_pins};
use crate::output;

const DECLARATION: &str = ".ddl/tools.toml";
const LOCK: &str = ".ddl/tools.lock";
const LEGACY_LOCK: &str = ".ddl/lock.json";
const LEGACY_PINS: &str = "versions.ddl.toml";

/// A declaration error: prints and exits 2 (caller mistake, not a ddl
/// failure) — delegates to the recording reject (the scratch record feeds
/// `ddl feedback bug --from-last-error`).
fn reject(msg: &str, json: bool) -> ! {
    super::install::reject(msg, json)
}

/// Validate declared `(key, version)` pairs: normalize keys to registry
/// names (reporting renames) and require exact versions. Returns the
/// normalized declarations.
fn validate(
    entries: impl Iterator<Item = (String, String)>,
    renames: &mut Vec<String>,
    json: bool,
) -> ToolsToml {
    let mut tools = Declarations::new();
    for (key, version) in entries {
        let (registry, rename) = match normalize_name(&key) {
            Ok(n) => n,
            Err(msg) => reject(&msg, json),
        };
        if let Some(report) = rename
            && !renames.contains(&report)
        {
            renames.push(report);
        }
        if let Err(msg) = validate_version(registry, &version) {
            reject(&msg, json);
        }
        if registry == "ddl" && crate::platform::below_environment_floor(&version) {
            floor_reject(&version, json);
        }
        tools.insert(registry.to_string(), version);
    }
    // The lock resolves declarations only — `[dev]` overrides never
    // validate here and never reach the lock (DDL-5e98.1.6).
    ToolsToml {
        tools,
        dev: BTreeMap::new(),
    }
}

/// The floor rejection: names the floor and the upgrade path. Exit 1 —
/// a capability the running ddl refuses to serve, not a caller-mistake
/// parse error (which exits 2).
fn floor_reject(version: &str, json: bool) -> ! {
    let msg = format!(
        "ddl = \"{version}\" is below the environment floor ({}): \
         this repository cannot lock a ddl older than the first \
         environment-aware release.\nRun `ddl upgrade ddl` to raise the \
         declaration.",
        crate::platform::ENVIRONMENT_FLOOR
    );
    output::print_error(&msg, json);
    process::exit(1);
}

fn report_renames(renames: &[String]) {
    for r in renames {
        println!("  {r}");
    }
}

/// `ddl sync` (DDL-5e98.1.1 slice): validate `.ddl/tools.toml`, or import
/// it from `versions.ddl.toml` when absent.
pub fn cmd_sync(args: &Args, locked: bool) -> Result<()> {
    let json = args.is_json();
    let cwd = std::env::current_dir()?;
    let declaration = cwd.join(DECLARATION);

    if declaration.exists() {
        sync_declaration(&cwd, &declaration, json, locked)
    } else if cwd.join(LEGACY_PINS).exists() {
        import_legacy(&cwd, &declaration, json, locked)
    } else {
        println!(
            "No {DECLARATION} and no {LEGACY_PINS} — nothing to sync. Declare tools in {DECLARATION}."
        );
        Ok(())
    }
}

/// Validate the existing declaration and resolve each entry to its exact
/// release. (Store writes belong to a later slice.)
fn sync_declaration(cwd: &Path, declaration: &Path, json: bool, locked: bool) -> Result<()> {
    let _ = cwd;
    let text = std::fs::read_to_string(declaration).map_err(crate::error::DdlError::Io)?;
    let parsed = match ToolsToml::parse(&text) {
        Ok(p) => p,
        Err(e) => reject(&format!("cannot parse {DECLARATION}: {e}"), json),
    };
    let mut renames = Vec::new();
    let tools = validate(parsed.tools.into_iter(), &mut renames, json);
    // Write the normalized registry-name keys back (Package names
    // normalized: "ddl writes the registry name").
    if !renames.is_empty() {
        if locked {
            reject(
                &format!(
                    "{DECLARATION} would be rewritten (registry-name normalization) — \
                     refusing under --locked; run `ddl sync` to apply"
                ),
                json,
            );
        }
        std::fs::write(declaration, tools.render()).map_err(crate::error::DdlError::Io)?;
    }
    report_renames(&renames);
    write_lock(cwd, &tools.tools, locked, json)?;
    install_shims(cwd, &tools.tools, &parsed.dev)?;
    for (name, version) in &tools.tools {
        println!("resolved {name} {version}");
    }
    println!("{} tools declared in {DECLARATION}.", tools.tools.len());
    Ok(())
}

/// Install the shims the environment owes (DDL-h31w): every declared tool
/// and every `[dev]` key gets its shim hardlinked into the shims directory
/// exactly as [`crate::store::install_shim`] places one — both the
/// registry name AND the invocation name when they differ (specodelic
/// ships `spk`), so argv[0] dispatch serves the same lock either way. A
/// `[dev]`-only key gets its shim without a store entry: the override runs
/// the built binary. Idempotent — re-running replaces the hardlink.
///
/// A shim for a declared tool is only written when the lock's store entry
/// is actually installed: a shim that dispatches to a missing entry would
/// shadow whatever PATH already serves (a cargo-installed binary on CI)
/// with a dead resolution — exit 127 at the first invocation. `ddl sync`
/// verifies; `ddl install` provisions (and writes shims via
/// [`crate::store::install_tool_shims`]).
fn install_shims(
    cwd: &Path,
    tools: &Declarations,
    dev: &BTreeMap<String, crate::dot_ddl::DevOverride>,
) -> Result<()> {
    let lock = ToolsLock::load(&cwd.join(LOCK))?.unwrap_or_default();
    let store_root = crate::store::store_root(&crate::store::ddl_home()?);
    let target = crate::store::current_target_key();
    let mut names = std::collections::BTreeSet::new();
    for registry in tools.keys() {
        names.insert(registry.clone());
        names.insert(crate::platform::invocation_name(registry).into_owned());
    }
    let mut dev_names = std::collections::BTreeSet::new();
    for key in dev.keys() {
        dev_names.insert(key.clone());
        if let Some(registry) = crate::platform::registry_name_for(key) {
            dev_names.insert(registry.to_string());
            dev_names.insert(crate::platform::invocation_name(registry).into_owned());
        }
    }
    names.extend(dev_names.iter().cloned());
    for name in &names {
        if dev_names.contains(name) {
            crate::store::install_shim(name)?;
            println!("shim {name}");
            continue;
        }
        // Declared tool: resolve to its registry key's lock entry and only
        // link the shim when the store actually holds the bytes.
        let registry = tools
            .contains_key(name)
            .then_some(name.clone())
            .or_else(|| {
                tools
                    .keys()
                    .find(|k| crate::platform::invocation_name(k).as_ref() == name)
                    .cloned()
            });
        let Some(registry) = registry else {
            continue;
        };
        let provisioned =
            lock.tools
                .get(&registry)
                .zip(target.as_ref())
                .is_some_and(|(entry, target)| {
                    crate::store::entry_installed(&crate::store::entry_path(
                        &store_root,
                        &registry,
                        &entry.version,
                        target,
                    ))
                });
        if provisioned {
            crate::store::install_shim(name)?;
            println!("shim {name}");
        } else {
            println!(
                "declared {registry}: locked {} is not in the store — run `ddl install {registry}`",
                lock.tools
                    .get(&registry)
                    .map(|e| e.version.as_str())
                    .unwrap_or("?")
            );
        }
    }
    Ok(())
}

/// Resolve the declaration into `.ddl/tools.lock` and write it (design
/// D4): the legacy `.ddl/lock.json` entries merge once as the current
/// target — an existing lock keeps its per-target entries, so later runs
/// stay byte-identical even after the legacy file is gone.
fn write_lock(cwd: &Path, tools: &Declarations, locked: bool, json: bool) -> Result<()> {
    let legacy = InstallLock::load(&cwd.join(LEGACY_LOCK))?;
    let existing = ToolsLock::load(&cwd.join(LOCK))?;
    let lock = ToolsLock::resolve(tools, &legacy, existing.as_ref())?;
    if let Some(current) = &existing
        && locked
        && current.render() != lock.render()
    {
        reject(
            &format!(
                "{LOCK} drifted from the declaration — refusing under --locked; \
                 run `ddl sync` to apply"
            ),
            json,
        );
    }
    lock.write(&cwd.join(LOCK))?;
    crate::store::record_environment(&crate::store::ddl_home()?, &cwd.join(LOCK))?;
    println!("wrote {LOCK}");
    Ok(())
}

/// One-time import: `versions.ddl.toml` → `.ddl/tools.toml`. Legacy
/// `.ddl/lock.json` entries merge as the current target (their verified
/// version wins where both exist). The legacy file is not read again once
/// the declaration exists.
fn import_legacy(cwd: &Path, declaration: &Path, json: bool, locked: bool) -> Result<()> {
    let pins = parse_fleet_pins(
        &std::fs::read_to_string(cwd.join(LEGACY_PINS)).map_err(crate::error::DdlError::Io)?,
    );
    let lock = InstallLock::load(&cwd.join(".ddl/lock.json"))?;
    let pinned = pins
        .into_iter()
        .map(|(name, version)| match lock.entries.get(&name) {
            Some(entry) => (name, entry.version.clone()),
            None => (name, version),
        });
    let mut renames = Vec::new();
    let tools = validate(pinned, &mut renames, json);
    std::fs::write(declaration, tools.render()).map_err(crate::error::DdlError::Io)?;
    report_renames(&renames);
    write_lock(cwd, &tools.tools, locked, json)?;
    install_shims(cwd, &tools.tools, &Default::default())?;
    println!("Imported {LEGACY_PINS} into {DECLARATION}.");
    println!("{LEGACY_PINS} is no longer read now that {DECLARATION} exists.");
    Ok(())
}
