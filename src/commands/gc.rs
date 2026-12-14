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
    let report = crate::store::gc_store(&crate::store::store_root(&ddl_home), &ddl_home)?;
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
    Ok(())
}
