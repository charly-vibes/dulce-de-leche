//! `ddl upgrade` — move environments to the fleet pins (or, with `--latest`,
//! to the latest releases as declared divergences).
//!
//! Purpose: the environment-wide version move (openspec
//! add-tool-environments, version-management § Upgrade Command and § Fleet
//! Lockstep Policy). Responsibilities: resolve the nearest environment (or
//! the global default, or every environment under `--fleet` directories),
//! resolve each locked tool's fleet-pin version — or the latest release
//! under `--latest`, which requires and records a `--reason` under
//! `[diverge]` — install the resolved version into the store for every
//! locked target (binary tools) or the current target (cargo/npm builds),
//! rewrite only that environment's declaration and lock, keep previous
//! store versions, and continue past a failed tool so one broken release
//! cannot hold the whole environment hostage. Rationale: a declared
//! `[diverge]` entry is a deliberate opt-out — plain and fleet upgrades
//! skip it with its reason until the pins catch up, at which point the
//! entry is removed and the resolution reported; network unavailability is
//! reported once for the run (nothing is half-upgraded, since writes only
//! happen after every tool resolves); and the command is idempotent — a
//! second run changes nothing and fetches nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;

use crate::platform::Tool;
use crate::store;

use super::install::{
    EnvTarget, StoreEntry, artifact_source_for, declaration_doc, declaration_path,
    declare_divergence, diverge_reason, ensure_with_fallback, env_manifest, fleet_pin,
    load_env_lock, mirrored, read_store_identity, reject, remove_declaration_diverge,
    resolve_env_target, resolved_entry, set_declaration_tool, write_declaration,
    write_env_lock_if_changed,
};

/// A store entry's coordinates for this upgrade's tool and version.
fn store_entry<'a>(tool: &'a Tool, version: &'a str, target: &'a str) -> StoreEntry<'a> {
    StoreEntry {
        tool,
        version,
        target,
    }
}

/// The tally of one environment's upgrade run.
#[derive(Default)]
struct UpgradeTally {
    upgraded: Vec<String>,
    up_to_date: Vec<String>,
    skipped: Vec<(String, String)>,
    failed: Vec<(String, String)>,
}

/// True when the error is a transport-level connectivity failure (the
/// network is down), not a per-tool problem (404, checksum mismatch).
fn is_network_unavailable(error: &DdlError) -> bool {
    match error {
        DdlError::Network(err) => err.is_connect() || err.is_timeout(),
        _ => false,
    }
}

/// Resolve the latest release version of `tool` from its GitHub releases
/// (the canary path; `--latest`). URLs are mirrored like the release
/// assets, so tests can serve the API response locally.
fn latest_release(tool: &Tool) -> Result<String> {
    let client = crate::installer::github_client()?;
    let url = mirrored(&format!(
        "https://api.github.com/repos/{}/releases/latest",
        tool.repo
    ));
    let response = client.get(&url).send().map_err(DdlError::Network)?;
    if !response.status().is_success() {
        return Err(DdlError::InstallFailed(format!(
            "GitHub API returned {} for {url}",
            response.status()
        )));
    }
    let payload: serde_json::Value = response.json().map_err(DdlError::Network)?;
    let tag = payload
        .get("tag_name")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let version = tag.trim_start_matches('v');
    if version.is_empty() {
        return Err(DdlError::InstallFailed(format!(
            "the latest release of {} carries no tag — cannot resolve --latest",
            tool.name
        )));
    }
    Ok(version.to_string())
}

/// Install `version` of `tool` into the store for every locked target of
/// its resolved entry — the current target for cargo/npm builds, whose
/// artifacts are machine-independent. Returns the verified digest per
/// fetched target.
fn install_version(
    store_root: &Path,
    tool: &Tool,
    version: &str,
    new_entry: &crate::dot_ddl::ToolLock,
    verbose: bool,
) -> Result<BTreeMap<String, String>> {
    let Some(current) = store::current_target_key() else {
        return Err(DdlError::UnsupportedPlatform(
            "this machine has no store target".to_string(),
        ));
    };
    let mut digests = BTreeMap::new();
    if tool.npm_package.is_some() {
        let lock_target = new_entry.targets.get(&current).cloned().unwrap_or_default();
        let source = artifact_source_for(tool, version, &lock_target);
        ensure_with_fallback(
            store_root,
            &store_entry(tool, version, &current),
            &source,
            verbose,
        )?;
        return Ok(digests);
    }
    for (key, lock_target) in &new_entry.targets {
        let entry = store::entry_path(store_root, tool.name, version, key);
        if store::entry_installed(&entry) {
            continue;
        }
        let source = artifact_source_for(tool, version, lock_target);
        // The cargo fallback applies to the current machine's target only:
        // other targets have no local build to fall back to.
        if *key == current {
            ensure_with_fallback(
                store_root,
                &store_entry(tool, version, key),
                &source,
                verbose,
            )?;
        } else {
            store::ensure_entry(store_root, tool.name, version, key, &source, verbose)?;
        }
        if let Some(digest) =
            read_store_identity(store_root, tool.name, version, key).and_then(|i| i.sha256)
        {
            // DDL-ajw: the identity digest enters the committed lock — a
            // malformed record fails the tool's upgrade, it is never copied.
            let digest = crate::manifest::lock_sha256(&digest)?.hex().to_string();
            digests.insert(key.clone(), digest);
        }
    }
    Ok(digests)
}

/// Upgrade one environment: every locked tool (or the named tool only)
/// moves to its fleet pin — or the latest release under `--latest`. The
/// declaration and lock are rewritten only when something moved; a failed
/// tool keeps its entry and the remaining tools continue.
fn upgrade_environment(
    env: &EnvTarget,
    tool_filter: Option<&str>,
    latest: bool,
    reason: Option<&str>,
    fleet: bool,
    args: &crate::cli::Args,
) -> Result<()> {
    let json = args.is_json();
    let verbose = args.verbose_quiet.raw_count() >= 1;
    let ddl_home = store::ddl_home()?;
    let store_root = store::store_root(&ddl_home);
    let mut doc = declaration_doc(env, json)?;
    let doc_before = doc.clone();
    let existing = load_env_lock(env, &ddl_home)?;
    let mut tally = UpgradeTally::default();

    // The tools to move: the named one, else every tool the environment
    // lists — the lock's tools plus any freshly declared one a sync has
    // not locked yet.
    let tools: Vec<String> = match tool_filter {
        Some(name) => {
            let tool = match crate::platform::resolve_tool(name) {
                Ok(tool) => tool,
                Err(msg) => reject(&msg, json),
            };
            vec![tool.name.to_string()]
        }
        None => {
            let mut names: Vec<String> = existing.tools.keys().cloned().collect();
            if let Some(declared) = doc.get("tools").and_then(|t| t.as_table()) {
                for key in declared.keys() {
                    if !names.contains(key) {
                        names.push(key.clone());
                    }
                }
            }
            names.sort();
            names
        }
    };

    let mut updated = existing.clone();
    for name in tools {
        let Some(tool) = crate::platform::find_tool(&name) else {
            tally
                .failed
                .push((name.clone(), "not a managed tool".to_string()));
            continue;
        };
        let Some(entry) = updated.tools.get(&name) else {
            if fleet {
                tally
                    .skipped
                    .push((name.clone(), "not in the environment".to_string()));
                println!("skipped {name}: not in the environment");
            } else {
                reject(
                    &format!(
                        "{name} is not in this environment — declare it in \
                         .ddl/tools.toml or run `ddl install {name}`"
                    ),
                    json,
                );
            }
            continue;
        };
        let locked = entry.version.clone();

        // The target version: the fleet pin, or the latest release.
        let target = if latest {
            match latest_release(tool) {
                Ok(version) => version,
                Err(error) => {
                    tally.failed.push((name.clone(), error.to_string()));
                    println!("✗ {name}: {error}");
                    continue;
                }
            }
        } else {
            match fleet_pin(&ddl_home, &name) {
                Some(version) => version,
                None => {
                    let error = format!("no fleet pin names {name}");
                    tally.failed.push((name.clone(), error.clone()));
                    println!("✗ {name}: {error}");
                    continue;
                }
            }
        };

        // A declared divergence is deliberate: skip it until the pins catch
        // up, then remove the declaration and report the resolution. The
        // canary path (--latest) re-declares instead: it exists to move a
        // diverged tool to a newer release.
        if !latest && let Some(why) = diverge_reason(&doc, &name) {
            if target != locked {
                tally.skipped.push((name.clone(), why.clone()));
                println!("skipped {name}: declared divergence — {why}");
                continue;
            }
            remove_declaration_diverge(&mut doc, &name);
            println!("resolved divergence: {name} — the fleet pins now name {target}");
        }

        if target == locked
            && store::current_target_key().is_some_and(|key| {
                store::entry_installed(&store::entry_path(&store_root, &name, &locked, &key))
            })
        {
            tally.up_to_date.push(name.clone());
            println!("{name} {locked} is up to date");
            continue;
        }

        let new_entry = match resolved_entry(tool, &target) {
            Ok(entry) => entry,
            Err(error) => {
                tally.failed.push((name.clone(), error.to_string()));
                println!("✗ {name}: {error}");
                continue;
            }
        };
        match install_version(&store_root, tool, &target, &new_entry, verbose) {
            Ok(digests) => {
                let mut merged = new_entry;
                for (key, digest) in digests {
                    if let Some(slot) = merged.targets.get_mut(&key) {
                        slot.sha256 = Some(digest);
                        slot.provenance = Some("machine-verified".to_string());
                    }
                }
                updated.tools.insert(name.clone(), merged);
                if declaration_path(env).is_some() {
                    set_declaration_tool(&mut doc, &name, &target);
                    if let Some(why) = reason.filter(|_| latest) {
                        declare_divergence(&mut doc, &name, why);
                    }
                }
                if let EnvTarget::Repo(root) = env {
                    env_manifest(root)?.record_installed(&name, &target, "environment")?;
                }
                tally.upgraded.push(name.clone());
                println!("{name} upgraded {locked} → {target}");
            }
            Err(error) => {
                if is_network_unavailable(&error) {
                    println!("⚠ Network unavailable — cannot upgrade");
                    println!(
                        "  Run `ddl version` to see the installed versions, and try again once connectivity returns."
                    );
                    return Err(DdlError::InstallFailed(
                        "network unavailable — nothing was upgraded".to_string(),
                    ));
                }
                tally.failed.push((name.clone(), error.to_string()));
                println!("✗ {name}: {error}");
                continue;
            }
        }
    }

    // Writes: only what moved — a no-op run rewrites nothing.
    if doc != doc_before {
        write_declaration(env, &doc)?;
    }
    write_env_lock_if_changed(env, &ddl_home, &existing, &updated)?;

    // Summary.
    if tally.upgraded.is_empty() && tally.failed.is_empty() {
        println!("All tools are up to date");
    }
    if !tally.failed.is_empty() {
        return Err(DdlError::PartialFailure);
    }
    Ok(())
}

/// `ddl upgrade --fleet <dir>...`: every environment found under the given
/// directories moves to the fleet pins, each skipping its declared
/// divergences with their reasons.
fn fleet_upgrade(
    dirs: &[PathBuf],
    tool_filter: Option<&str>,
    args: &crate::cli::Args,
) -> Result<()> {
    let mut environments = Vec::new();
    let mut stack: Vec<PathBuf> = dirs.iter().rev().cloned().collect();
    while let Some(dir) = stack.pop() {
        let ddl = dir.join(".ddl");
        if ddl.join("tools.toml").exists() || ddl.join("tools.lock").exists() {
            environments.push(dir.clone());
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && path.file_name() != Some(std::ffi::OsStr::new(".git")))
            .collect();
        children.sort();
        for child in children {
            stack.push(child);
        }
    }
    if environments.is_empty() {
        println!("No environments found under the given directories.");
        return Ok(());
    }

    let mut failed = 0;
    for root in environments {
        println!("── {}", root.display());
        match upgrade_environment(&EnvTarget::Repo(root), tool_filter, false, None, true, args) {
            Ok(()) => {}
            Err(error) => {
                failed += 1;
                eprintln!("✗ environment failed: {error}");
            }
        }
    }
    if failed > 0 {
        return Err(DdlError::PartialFailure);
    }
    Ok(())
}

/// `ddl upgrade [tool] [--global] [--latest --reason] [--fleet <dir>...]`.
pub fn cmd_upgrade(
    tool_name: Option<&str>,
    args: &crate::cli::Args,
    global: bool,
    latest: bool,
    reason: Option<&str>,
    fleet_dirs: &[PathBuf],
) -> Result<()> {
    let json = args.is_json();
    if !fleet_dirs.is_empty() {
        return fleet_upgrade(fleet_dirs, tool_name, args);
    }
    if latest && reason.is_none() {
        // A canary without a recorded reason is an undeclared divergence
        // waiting to happen — exit 2, the caller-mistake convention.
        super::install::reject(
            "--latest declares a divergence and requires --reason: \
             `ddl upgrade <tool> --latest --reason \"<why the fleet must wait>\"`",
            json,
        );
    }
    let env = resolve_env_target(global)?;
    upgrade_environment(&env, tool_name, latest, reason, false, args)
}
