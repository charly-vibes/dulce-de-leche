//! `ddl gc` — reclaim shared-store space (DDL-5e98.1.11, openspec
//! add-tool-environments § Shared Tool Store, scenario *Unused entries
//! collected*, design D3).
//!
//! Purpose: drop store entries that no live environment references and
//! prune environment records whose working tree is gone.
//! Responsibilities: resolve the ddl home, run the store gc walk, and
//! report what was removed and the bytes reclaimed.
//! Rationale (design D3 disk-growth risk): removal is decided only from
//! keep sets gc can fully read — the global default environment, any
//! registered environment's working tree, or any of its local branches —
//! so an unmerged branch never loses its versions; an unreadable
//! environment registry aborts before the first store mutation.

use crate::cli::Args;
use crate::error::Result;

/// `ddl gc` (DDL-5e98.1.11): collect store entries no live lock
/// references, prune vanished environments, and report the reclaim.
pub fn cmd_gc(_args: &Args) -> Result<()> {
    let ddl_home = crate::store::ddl_home()?;
    let store_root = crate::store::store_root(&ddl_home);
    let report = crate::store::gc_store(&store_root, &ddl_home)?;
    for entry in &report.dropped {
        println!("dropped {entry}");
    }
    for env in &report.pruned_environments {
        println!("pruned environment {env} (working tree gone)");
    }
    println!(
        "kept {} store entries; reclaimed {} bytes",
        report.kept, report.reclaimed_bytes
    );
    remove_collected_tool_stubs(&store_root, &ddl_home, &report)?;
    Ok(())
}

/// Remove the stubs of every tool whose LAST store reference this gc pass
/// collected (openspec add-agent-doc-stubs task 2.3, spec § Gc removes
/// orphaned stubs, design D5): a tool is fully collected when no store
/// entry of its versions survived (the tool's store directory is gone)
/// and no live lock — the global default's or any registered
/// environment's — still references it. Its project guide and global
/// skill stubs then go through the same ownership-bound removal
/// `ddl agents remove` uses, so uninstalling a tool cannot strand
/// pointers.
fn remove_collected_tool_stubs(
    store_root: &std::path::Path,
    ddl_home: &std::path::Path,
    report: &crate::store::GcReport,
) -> Result<()> {
    use std::collections::BTreeSet;

    // Distinct registry names among the dropped labels (`<tool> <version>
    // <target>`), order-stable.
    let mut dropped_tools = Vec::new();
    for label in &report.dropped {
        let Some(tool) = label.split(' ').next() else {
            continue;
        };
        if !dropped_tools.iter().any(|t: &String| t == tool) {
            dropped_tools.push(tool.to_string());
        }
    }
    if dropped_tools.is_empty() {
        return Ok(());
    }
    // Every tool any live lock references stays referenced even when this
    // pass dropped one of its versions.
    let mut referenced: BTreeSet<String> = BTreeSet::new();
    let mut locked_tools = |lock_path: &std::path::Path| -> Result<()> {
        if let Some(lock) = crate::dot_ddl::ToolsLock::load(lock_path)? {
            referenced.extend(lock.tools.keys().cloned());
        }
        Ok(())
    };
    locked_tools(&crate::store::global_lock_path(ddl_home))?;
    let registry = crate::store::load_environments(&crate::store::environments_path(ddl_home))?;
    for lock_path in &registry.environments {
        locked_tools(std::path::Path::new(lock_path))?;
    }
    let repo_root = crate::installer::repo_root();
    for tool in dropped_tools {
        if store_root.join(&tool).exists() || referenced.contains(&tool) {
            continue;
        }
        let removal = super::agents::remove_tool_stubs(&repo_root, &tool, false)?;
        for path in &removal.removed {
            println!("removed stub {}", path.display());
        }
        if removal.retained_captured {
            println!(
                "retained captured guide .ddl/agents/{tool}.md (no live source to re-derive it)"
            );
        }
        for path in &removal.foreign {
            println!("left foreign file {} in place", path.display());
        }
    }
    Ok(())
}
