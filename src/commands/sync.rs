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
//! slices (DDL-5e98.1.12). Rationale (DDL-5e98.1.11): each served lock is
//! recorded in `<ddl home>/environments.toml` — canonical path, sorted,
//! deduplicated, byte-identical on re-record — so `ddl gc` knows which
//! working trees and branches still need their store entries.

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
/// failure).
fn reject(msg: &str, json: bool) -> ! {
    output::print_error(msg, json);
    process::exit(2);
}

/// Validate declared `(key, version)` pairs: normalize keys to registry
/// names (reporting renames) and require exact versions. Returns the
/// normalized declarations.
fn validate(
    entries: impl Iterator<Item = (String, String)>,
    renames: &mut Vec<String>,
) -> ToolsToml {
    let mut tools = Declarations::new();
    for (key, version) in entries {
        let (registry, rename) = match normalize_name(&key) {
            Ok(n) => n,
            Err(msg) => reject(&msg, true),
        };
        if let Some(report) = rename
            && !renames.contains(&report)
        {
            renames.push(report);
        }
        if let Err(msg) = validate_version(registry, &version) {
            reject(&msg, true);
        }
        tools.insert(registry.to_string(), version);
    }
    ToolsToml { tools }
}

fn report_renames(renames: &[String]) {
    for r in renames {
        println!("  {r}");
    }
}

/// `ddl sync` (DDL-5e98.1.1 slice): validate `.ddl/tools.toml`, or import
/// it from `versions.ddl.toml` when absent.
pub fn cmd_sync(args: &Args) -> Result<()> {
    let json = args.is_json();
    let cwd = std::env::current_dir()?;
    let declaration = cwd.join(DECLARATION);

    if declaration.exists() {
        sync_declaration(&cwd, &declaration, json)
    } else if cwd.join(LEGACY_PINS).exists() {
        import_legacy(&cwd, &declaration, json)
    } else {
        println!(
            "No {DECLARATION} and no {LEGACY_PINS} — nothing to sync. Declare tools in {DECLARATION}."
        );
        Ok(())
    }
}

/// Validate the existing declaration and resolve each entry to its exact
/// release. (Store writes belong to a later slice.)
fn sync_declaration(cwd: &Path, declaration: &Path, json: bool) -> Result<()> {
    let _ = cwd;
    let text = std::fs::read_to_string(declaration).map_err(crate::error::DdlError::Io)?;
    let parsed = match ToolsToml::parse(&text) {
        Ok(p) => p,
        Err(e) => reject(&format!("cannot parse {DECLARATION}: {e}"), json),
    };
    let mut renames = Vec::new();
    let tools = validate(parsed.tools.into_iter(), &mut renames);
    // Write the normalized registry-name keys back (Package names
    // normalized: "ddl writes the registry name").
    if !renames.is_empty() {
        std::fs::write(declaration, tools.render()).map_err(crate::error::DdlError::Io)?;
    }
    report_renames(&renames);
    write_lock(cwd, &tools.tools)?;
    for (name, version) in &tools.tools {
        println!("resolved {name} {version}");
    }
    println!("{} tools declared in {DECLARATION}.", tools.tools.len());
    Ok(())
}

/// Resolve the declaration into `.ddl/tools.lock` and write it (design
/// D4): the legacy `.ddl/lock.json` entries merge once as the current
/// target — an existing lock keeps its per-target entries, so later runs
/// stay byte-identical even after the legacy file is gone.
fn write_lock(cwd: &Path, tools: &Declarations) -> Result<()> {
    let legacy = InstallLock::load(&cwd.join(LEGACY_LOCK))?;
    let existing = ToolsLock::load(&cwd.join(LOCK))?;
    let lock = ToolsLock::resolve(tools, &legacy, existing.as_ref());
    lock.write(&cwd.join(LOCK))?;
    crate::store::record_environment(&crate::store::ddl_home()?, &cwd.join(LOCK))?;
    println!("wrote {LOCK}");
    Ok(())
}

/// One-time import: `versions.ddl.toml` → `.ddl/tools.toml`. Legacy
/// `.ddl/lock.json` entries merge as the current target (their verified
/// version wins where both exist). The legacy file is not read again once
/// the declaration exists.
fn import_legacy(cwd: &Path, declaration: &Path, _json: bool) -> Result<()> {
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
    let tools = validate(pinned, &mut renames);
    std::fs::write(declaration, tools.render()).map_err(crate::error::DdlError::Io)?;
    report_renames(&renames);
    write_lock(cwd, &tools.tools)?;
    println!("Imported {LEGACY_PINS} into {DECLARATION}.");
    println!("{LEGACY_PINS} is no longer read now that {DECLARATION} exists.");
    Ok(())
}
