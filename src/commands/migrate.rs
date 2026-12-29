//! `ddl migrate` — native relocation into `.ddl/<tool>/` (one reviewable
//! commit), `--local` completion for clones that pulled the relocation
//! commit, and the phase-1 `--undo`.
//!
//! Purpose: the command layer around [`crate::dot_ddl::migrate`]'s
//! relocation engine — plan → move → commit in `relocate`, clone completion
//! in `relocate_local`, symlink-farm restore in `migrate_undo`.
//!
//! Responsibilities: print the run report (the `--force` override warning
//! when the tracked-scope guard was overridden, moves, skips with reasons,
//! pins decision, hooksPath rewrite, reference listing, revert recipe),
//! map `--local` per-tool refusals to exit code 1, and keep `--undo`
//! restoring configs that phase 1 symlinked.
//!
//! Rationale (dot-ddl § Relocation Migration, design D4/D4a): the
//! relocation commit is the reviewable unit — the engine refuses a dirty
//! tree, rolls back on commit failure, and never merges two locations;
//! `--local` creates no commit because nothing tracked changes. Rationale
//! (dot-ddl § Gitignore Convention): root `.gitignore` entries ddl once
//! wrote are retired — the engine strips them and this layer reports each
//! removal.

use super::*;

/// Bulk undo: legacy paths are restored as copies of the .ddl/ backing
/// store, which is left untouched (DDL-6zn.7). Clears phase1 residue
/// (gh#30). Still the way out of a phase-1 symlink farm (task 4.9: the
/// farm is gone, the undo stays).
fn migrate_undo(ddl_dir: DdlDir, args: &crate::cli::Args) -> Result<()> {
    let restored = ddl_dir.unmigrate_all()?;
    if restored.is_empty() {
        output::print_success("No migrated configs found.", args.is_json());
        return Ok(());
    }
    for (tool_name, legacy_path) in &restored {
        if !args.is_json() {
            println!("  Restoring {tool_name}...");
        }
        output::print_install_result(
            true,
            tool_name,
            &format!("{tool_name} restored to {}", legacy_path.display()),
            args.is_json(),
        );
    }
    // Clear the migration residue: the manifest must not keep claiming
    // phase1 once every symlink has been restored (gh#30).
    let mut ddl_dir = ddl_dir;
    ddl_dir.manifest.migration_state = "none".to_string();
    ddl_dir.save_manifest()?;
    Ok(())
}

/// The git repository root for the relocation, or the cwd when there is
/// none (no-git dirs keep the landed root-gitignore cleanup behavior).
fn relocation_root() -> std::path::PathBuf {
    crate::diagnostics::find_git_root(Path::new("."))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// Print the full relocation report and the revert recipe.
fn print_relocation(outcome: &crate::dot_ddl::RelocationOutcome) {
    // DDL-0p6t: a --force run over tracked migration scope announces the
    // override first and loudly, naming the blast radius it accepted.
    if !outcome.forced_tracked.is_empty() {
        const CAP: usize = 5;
        let names: Vec<&str> = outcome
            .forced_tracked
            .iter()
            .take(CAP)
            .map(String::as_str)
            .collect();
        let more = outcome.forced_tracked.len().saturating_sub(CAP);
        println!(
            "⚠ --force: relocating {} git-tracked path(s) under the migration scope ({}){} — \
             review the relocation commit as pure renames before pushing",
            outcome.forced_tracked.len(),
            names.join(", "),
            if more > 0 {
                format!(" … and {more} more")
            } else {
                String::new()
            }
        );
    }
    for line in &outcome.gitignore_removed {
        println!("  removed {line:?} from .gitignore — .ddl/.gitignore owns this split now");
    }
    for (tool, legacy, dest) in &outcome.moved {
        println!("Relocated {tool}: {legacy}/ -> {dest}/");
    }
    for (subject, reason) in &outcome.skipped {
        println!("  skipped {subject}: {reason}");
    }
    match &outcome.pins {
        crate::dot_ddl::PinReport::Absent => {}
        crate::dot_ddl::PinReport::Retired(differing) if differing.is_empty() => {
            println!("  removed versions.ddl.toml — .ddl/tools.toml is the tracked pin source now");
        }
        crate::dot_ddl::PinReport::Retired(differing) => {
            println!(
                "  removed versions.ddl.toml — .ddl/tools.toml is the tracked pin source now \
                 (its legacy pins differed for: {} — the declaration is authoritative)",
                differing.join(", ")
            );
        }
        crate::dot_ddl::PinReport::KeptSelf => {
            println!(
                "  kept versions.ddl.toml — ddl's own fleet-pin source: src/manifest.rs \
                 embeds it at build time (include_str!)"
            );
        }
        crate::dot_ddl::PinReport::KeptNoDeclaration => {
            println!(
                "  kept versions.ddl.toml — no .ddl/tools.toml declaration exists yet \
                 (`ddl sync` imports it into one)"
            );
        }
    }
    if let Some(hooks) = &outcome.hooks {
        let from = hooks.from.as_deref().unwrap_or("(unset)");
        println!("core.hooksPath: {from} -> {}", hooks.to);
    }
    if !outcome.references.is_empty() {
        println!("Tracked files still mention moved legacy paths (listed, not rewritten):");
        for file in &outcome.references {
            println!("  - {file}");
        }
    }
    if outcome.moved.is_empty() && matches!(outcome.pins, crate::dot_ddl::PinReport::Absent) {
        println!("Nothing to relocate. Every eligible tool's state is already under .ddl/.");
        return;
    }
    if let Some(sha) = &outcome.commit {
        println!(
            "Created {sha} chore(ddl): relocate tool state into .ddl/ — one commit, pure \
             rename diff."
        );
        println!("To undo: git revert {sha}");
        if let Some(hooks) = &outcome.hooks {
            println!("  then: git config core.hooksPath {}", hooks.legacy_reset);
        }
        println!(
            "  machine-local state under .ddl/ is ignored — move it back by hand if you need it"
        );
        println!("Other clones: run `ddl migrate --local` after pulling this commit.");
    }
}

pub fn cmd_migrate(undo: bool, local: bool, force: bool, args: &crate::cli::Args) -> Result<()> {
    if undo {
        let ddl_dir = DdlDir::find_or_create()?;
        return migrate_undo(ddl_dir, args);
    }
    let root = relocation_root();
    if local {
        let outcome = crate::dot_ddl::relocate_local(&root, force)?;
        if !outcome.forced_tracked.is_empty() {
            println!(
                "⚠ --force: moving {} tracked leftover path(s) into .ddl/ (staged as renames, \
                 no commit)",
                outcome.forced_tracked.len()
            );
        }
        for (tool, legacy, dest) in &outcome.moved {
            println!("Relocated {tool}: {legacy}/ -> {dest}/");
        }
        if let Some(hooks) = &outcome.hooks {
            let from = hooks.from.as_deref().unwrap_or("(unset)");
            println!("core.hooksPath: {from} -> {}", hooks.to);
        }
        if outcome.moved.is_empty() && outcome.refused.is_empty() {
            println!("Nothing to relocate locally. No machine-local state is left behind.");
            return Ok(());
        }
        if !outcome.refused.is_empty() {
            let details: Vec<String> = outcome
                .refused
                .iter()
                .map(|(tool, reason)| format!("{tool}: {reason}"))
                .collect();
            return Err(DdlError::Other(details.join("\n")));
        }
        println!("Done. This clone is caught up with the relocation commit.");
        return Ok(());
    }
    let outcome = crate::dot_ddl::relocate(&root, force)?;
    print_relocation(&outcome);
    Ok(())
}
