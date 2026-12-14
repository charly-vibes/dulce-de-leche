//! `ddl migrate` — phase-1 config migration under .ddl/ and its undo.
//!
//! Rationale (dot-ddl § Gitignore Convention): root `.gitignore` entries
//! ddl once wrote for `.ddl/` data (and the beads tracked-export negation
//! block) are retired — the split now lives in the ddl-owned
//! `.ddl/.gitignore`; migrate removes the legacy lines and reports each.

use super::*;

/// Bulk undo: legacy paths are restored as copies of the .ddl/ backing store,
/// which is left untouched (DDL-6zn.7). Clears phase1 residue (gh#30).
fn migrate_undo(ddl_dir: DdlDir, args: &crate::cli::Args) -> Result<()> {
    let restored = ddl_dir.unmigrate_all()?;
    if restored.is_empty() {
        output::print_success("No migrated configs found.", args.is_json());
        return Ok(());
    }
    for (tool_name, legacy_path) in &restored {
        if !args.is_json() {
            println!("  Restoring {}...", tool_name);
        }
        output::print_install_result(
            true,
            tool_name,
            &format!("{} restored to {}", tool_name, legacy_path.display()),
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

/// Migrate one legacy config unless its path is git-tracked (safety guard,
/// gh#30: git does not follow symlinks, so replacing a tracked path with one
/// makes every tracked file under it vanish from the repo). Returns true
/// when the tool was skipped because it is tracked.
fn migrate_one(
    ddl_dir: &mut DdlDir,
    tool_name: &str,
    legacy_path: &std::path::Path,
    tracked: bool,
    args: &crate::cli::Args,
) -> Result<bool> {
    if tracked {
        if !args.is_json() {
            println!(
                "  Skipping {}: {} is git-tracked — symlinking it would break the repo for other clones. To migrate anyway, untrack it first (git rm -r --cached {}) and commit.",
                tool_name,
                legacy_path.display(),
                legacy_path.display()
            );
        }
        return Ok(true);
    }
    if !args.is_json() {
        println!(
            "  Migrating {} from {}...",
            tool_name,
            legacy_path.display()
        );
    }
    ddl_dir.migrate_tool(tool_name, legacy_path)?;
    output::print_install_result(
        true,
        tool_name,
        &format!(
            "{} migrated to {}",
            tool_name,
            ddl_dir.tool_path(tool_name).display()
        ),
        args.is_json(),
    );
    Ok(false)
}

/// Forward migration: move legacy configs under .ddl/ and stamp phase1.
/// Forward migration: move legacy configs under .ddl/ and stamp phase1.
fn migrate_forward(ddl_dir: DdlDir, args: &crate::cli::Args) -> Result<()> {
    let legacy_configs = ddl_dir.detect_legacy_configs();
    if legacy_configs.is_empty() {
        output::print_success(
            "No legacy configs found. Nothing to migrate.",
            args.is_json(),
        );
        return Ok(());
    }

    if !args.is_json() {
        println!("Phase 1 migration — moving configs under .ddl/...");
    }

    let mut ddl_dir = ddl_dir;
    let all_tracked = migrate_all_configs(&mut ddl_dir, &legacy_configs, args)?;
    if all_tracked {
        output::print_success(
            "All legacy configs are git-tracked — nothing migrated. Untrack them first if you want them under .ddl/.",
            args.is_json(),
        );
        return Ok(());
    }

    ddl_dir.manifest.migration_state = "phase1".to_string();
    ddl_dir.save_manifest()?;

    if !args.is_json() {
        println!();
        println!("Done. All configs are now under .ddl/.");
        println!("Run `ddl migrate --undo` to restore the previous layout.");
    }

    Ok(())
}

/// Migrate each legacy config, skipping git-tracked paths (gh#30 guard).
/// Returns true when every config was skipped as tracked.
fn migrate_all_configs(
    ddl_dir: &mut DdlDir,
    legacy_configs: &[(&'static str, std::path::PathBuf)],
    args: &crate::cli::Args,
) -> Result<bool> {
    // One batched git query for the whole set, not one spawn per config.
    let paths: Vec<&std::path::Path> = legacy_configs.iter().map(|(_, p)| p.as_path()).collect();
    let tracked_paths = crate::dot_ddl::tracked_among(&paths);
    let mut skipped_tracked = 0usize;
    for (tool_name, legacy_path) in legacy_configs {
        // `tracked_paths` lists tracked files, so a directory config counts
        // as tracked when any tracked file lies under it.
        let tracked = tracked_paths.iter().any(|t| {
            let t = std::path::Path::new(t);
            t == *legacy_path || t.starts_with(legacy_path)
        });
        if migrate_one(ddl_dir, tool_name, legacy_path, tracked, args)? {
            skipped_tracked += 1;
        }
    }
    Ok(skipped_tracked == legacy_configs.len())
}

/// Root `.gitignore` lines ddl wrote in earlier releases: the `.ddl/` data
/// entries (former `dot_ddl::GITIGNORE_ENTRIES`, comment line included) and
/// the beads tracked-export negation block written by
/// `ensure_gitignore_tool_dirs` (comment line included). Both blocks are
/// retired: `.ddl/.gitignore` now owns the machine-local split, and the
/// beads negation belongs to the relocation (dot-ddl § Legacy root entries
/// removed).
pub(crate) const LEGACY_ROOT_GITIGNORE_LINES: &[&str] = &[
    "# dulce-de-leche — data files (do not commit)",
    ".ddl/**/*.db",
    ".ddl/**/store/",
    ".ddl/install-log.json",
    ".ddl/doctor-cache.json",
    ".ddl/compatibility-cache.json",
    ".ddl/e2e/",
    "# ddl: tracked beads export negates the global ignore (DDL-9kz.2)",
    "!.beads/",
    ".beads/embeddeddolt/",
];

/// Remove ddl-written root `.gitignore` lines (spec: Legacy root entries
/// removed), reporting each removal. Every other line is preserved
/// byte-for-byte; a missing root `.gitignore` is a no-op.
fn remove_legacy_gitignore_entries(args: &crate::cli::Args) -> Result<()> {
    let path = std::path::Path::new(".gitignore");
    let Ok(contents) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let (kept, removed): (Vec<&str>, Vec<&str>) = contents
        .lines()
        .partition(|line| !LEGACY_ROOT_GITIGNORE_LINES.contains(&line.trim()));
    if removed.is_empty() {
        return Ok(());
    }
    let mut out = kept.join("\n");
    if contents.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    std::fs::write(path, out).map_err(DdlError::Io)?;
    for line in &removed {
        if !args.is_json() {
            println!("  removed {line:?} from .gitignore — .ddl/.gitignore owns this split now");
        }
    }
    Ok(())
}

pub fn cmd_migrate(undo: bool, args: &crate::cli::Args) -> Result<()> {
    let ddl_dir = DdlDir::find_or_create()?;
    if undo {
        migrate_undo(ddl_dir, args)
    } else {
        remove_legacy_gitignore_entries(args)?;
        migrate_forward(ddl_dir, args)
    }
}
