//! Migration: native relocation into `.ddl/<tool>/` (phase 2), the phase-1
//! undo, and broken-symlink detection.
//!
//! Purpose: `ddl migrate` moves every eligible tool's repository state into
//! `.ddl/<dir>/` — tracked files with `git mv` (history preserved),
//! machine-local files with a filesystem rename — and hands the result to
//! `commands::migrate` as one reviewable commit. `ddl migrate --local`
//! finishes the move in clones that pulled the relocation commit.
//!
//! Responsibilities: plan eligible tools from the one registry
//! ([`crate::platform::tool::Relocation`], design D3) against the
//! environment lock; refuse before anything moves or is written when git
//! tracks paths under the migration scope, unless `--force` overrides
//! (DDL-0p6t — the phase-1 move once left 22 tracked deletions across 3
//! dirs); move legacy state with rollback bookkeeping; retire
//! `versions.ddl.toml` once a `.ddl/tools.toml` declaration exists
//! (DDL-abwi — the legacy file is unread from then on; this removal is
//! announced and exempt from the tracked-scope guard); re-point
//! `core.hooksPath` before the relocation commit (D4 order of operations);
//! list tracked text files that still mention moved legacy paths without
//! rewriting them.
//!
//! Rationale (design D5, gh#30/DDL-0p6t): a conflicting destination is a
//! refusal, never a merge — merging tool state would corrupt it; git
//! neither follows symlinks nor moves untracked files, so the move is
//! split per top-level entry between `git mv` and `fs::rename`.
use super::*;
use std::path::{Path, PathBuf};

use crate::error::{DdlError, Result};

impl DdlDir {
    /// Undo migration for all migrated tools at once (bulk `--undo`): the
    /// way out of a phase-1 symlink farm. No code path creates those
    /// symlinks anymore (task 4.9, REMOVED requirement *Phase 1 Symlink
    /// Convention*) — this only restores configs that phase 1 symlinked,
    /// so users can then relocate natively.
    ///
    /// Non-destructive: each legacy symlink is replaced by a real copy of
    /// the current `.ddl/<tool>/` contents, but the `.ddl/` backing store is
    /// left untouched — so the undo can never lose tool state, and a
    /// subsequent `ddl migrate` re-links losslessly.
    ///
    /// Returns the `(tool, legacy_path)` pairs that were restored.
    pub fn unmigrate_all(&self) -> Result<Vec<(String, PathBuf)>> {
        let migrated = migrated_tools(self);
        for (tool_name, legacy_path) in &migrated {
            let ddl_tool_path = self.tool_path(tool_name);

            // Read the symlink target type BEFORE removing it — single-file
            // configs (symlink → a file inside .ddl/<tool>/) restore as a
            // single file; directory configs restore the whole tree.
            let is_single_file = std::fs::read_link(legacy_path)
                .ok()
                .map(|target| {
                    let resolved = if target.is_relative() {
                        legacy_path.parent().unwrap_or(Path::new(".")).join(&target)
                    } else {
                        target
                    };
                    resolved.is_file()
                })
                .unwrap_or(false);

            // Remove the legacy symlink (not its target).
            std::fs::remove_file(legacy_path)
                .or_else(|_| std::fs::remove_dir(legacy_path))
                .map_err(DdlError::Io)?;

            // Copy the current .ddl/<tool>/ contents back to the legacy
            // location. Copy (not move) keeps the backing store intact.
            if is_single_file {
                let file_in_tool_dir =
                    ddl_tool_path.join(legacy_path.file_name().unwrap_or_default());
                std::fs::copy(&file_in_tool_dir, legacy_path).map_err(DdlError::Io)?;
            } else if ddl_tool_path.is_dir() {
                std::fs::create_dir_all(legacy_path).map_err(DdlError::Io)?;
                for entry in std::fs::read_dir(&ddl_tool_path).map_err(DdlError::Io)? {
                    let entry = entry.map_err(DdlError::Io)?;
                    Self::copy_entry(&entry.path(), &legacy_path.join(entry.file_name()))?;
                }
            } else if ddl_tool_path.is_file() {
                std::fs::copy(&ddl_tool_path, legacy_path).map_err(DdlError::Io)?;
            }
        }
        // Return absolute paths — migrated_tools() yields CWD-relative legacy
        // paths, which are ambiguous outside the migrating process.
        Ok(migrated
            .into_iter()
            .map(|(tool, path)| {
                let abs = std::fs::canonicalize(&path).unwrap_or(path);
                (tool, abs)
            })
            .collect())
    }

    /// Recursively copy a file or directory tree.
    fn copy_entry(src: &Path, dst: &Path) -> Result<()> {
        if src.is_dir() {
            std::fs::create_dir_all(dst).map_err(DdlError::Io)?;
            for entry in std::fs::read_dir(src).map_err(DdlError::Io)? {
                let entry = entry.map_err(DdlError::Io)?;
                Self::copy_entry(&entry.path(), &dst.join(entry.file_name()))?;
            }
        } else {
            std::fs::copy(src, dst).map_err(DdlError::Io)?;
        }
        Ok(())
    }

    /// Detect broken symlinks in the .ddl/ directory.
    pub fn detect_broken_symlinks(&self) -> Vec<PathBuf> {
        let mut broken = Vec::new();
        if !self.path.exists() {
            return broken;
        }

        let entries = match std::fs::read_dir(&self.path) {
            Ok(e) => e,
            Err(_) => return broken,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            // Check if it's a symlink
            #[cfg(unix)]
            {
                if let Ok(meta) = std::fs::symlink_metadata(&path)
                    && meta.is_symlink()
                {
                    // Check if the target exists
                    if std::fs::metadata(&path).is_err() {
                        broken.push(path);
                    }
                }
            }
            #[cfg(windows)]
            {
                if let Ok(meta) = std::fs::symlink_metadata(&path) {
                    if meta.file_type().is_symlink() {
                        if std::fs::metadata(&path).is_err() {
                            broken.push(path);
                        }
                    }
                }
            }
        }

        broken
    }

    /// Run doctor checks on the .ddl/ directory.
    pub fn doctor(&self, fix: bool) -> Result<Vec<String>> {
        let mut messages = Vec::new();

        // Check .ddl/ exists
        if !self.path.exists() {
            messages.push("✗ .ddl/ directory not found".to_string());
            if fix {
                Self::create_at(&self.path)?;
                messages.push("  ✓ .ddl/ created".to_string());
            }
            return Ok(messages);
        }
        messages.push("✓ .ddl/ directory found".to_string());

        // Check manifest
        let manifest_path = self.manifest_path();
        if manifest_path.exists() {
            messages.push(format!(
                "✓ manifest.json ({} tools tracked)",
                self.manifest.tools.len()
            ));
        } else {
            messages.push("✗ manifest.json not found".to_string());
            if fix {
                self.save_manifest()?;
                messages.push("  ✓ manifest.json created".to_string());
            }
        }

        // Check config
        let config_path = self.config_path();
        if config_path.exists() {
            messages.push("✓ config.toml found".to_string());
        } else {
            messages.push("○ config.toml not found (will be created on next init)".to_string());
        }

        // Check broken symlinks
        let broken = self.detect_broken_symlinks();
        if broken.is_empty() {
            messages.push("✓ no broken symlinks".to_string());
        } else {
            for symlink in &broken {
                messages.push(format!("✗ broken symlink: {}", symlink.display()));
                if fix {
                    std::fs::remove_file(symlink)
                        .or_else(|_| std::fs::remove_dir(symlink))
                        .map_err(DdlError::Io)?;
                    messages.push(format!("  ✓ removed broken symlink: {}", symlink.display()));
                }
            }
        }

        // Check per-tool status
        for (name, entry) in &self.manifest.tools {
            match entry.status.as_str() {
                "installed" => {
                    if crate::installer::is_tool_installed(name) {
                        messages.push(format!("✓ {} — installed and on PATH", name));
                    } else {
                        messages.push(format!(
                            "✗ {} — recorded as installed but not on PATH",
                            name
                        ));
                        if fix {
                            messages.push(format!("  ℹ  Run `ddl install {}` to reinstall", name));
                        }
                    }
                }
                "failed" => {
                    messages.push(format!(
                        "✗ {} — previously failed (via {})",
                        name, entry.source
                    ));
                    if fix {
                        messages.push(format!("  ℹ  Run `ddl install {}` to retry", name));
                    }
                }
                _ => {
                    messages.push(format!("○ {} — unknown status: {}", name, entry.status));
                }
            }
        }

        Ok(messages)
    }
}

/// The status of a tool as recorded in the manifest.
pub enum ToolStatus {
    Installed { version: String, source: String },
    Failed { source: String },
    NotTracked,
    Unknown,
}

/// Collect all tool config directories that have been migrated.
/// Returns a map of tool name to legacy path.
///
/// Detects both directory and single-file symlink targets (e.g. `.pretender.toml`
/// pointing to `.ddl/pretender/.pretender.toml`). Resolves relative symlink targets
/// to absolute before comparing, and normalises the expected path so that detection
/// works regardless of whether the DdlDir was created with a relative or absolute path.
pub fn migrated_tools(ddl_dir: &DdlDir) -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    for (tool_name, legacy_path_str) in config::legacy_config_pairs() {
        let legacy_path = PathBuf::from(legacy_path_str);
        if is_symlink(&legacy_path)
            && let Ok(target) = std::fs::read_link(&legacy_path)
        {
            // Resolve relative symlink targets to absolute (relative to the
            // symlink's parent directory) before comparing.
            let resolved = if target.is_relative() {
                legacy_path.parent().unwrap_or(Path::new(".")).join(&target)
            } else {
                target.clone()
            };
            // Canonicalise both resolved and expected paths so that relative
            // vs absolute DdlDir paths don't break detection.
            let resolved = std::fs::canonicalize(&resolved).unwrap_or(resolved);
            let expected = ddl_dir.tool_path(tool_name);
            let expected = std::fs::canonicalize(&expected).unwrap_or(expected);
            // Directory configs: symlink points directly to .ddl/<tool>/.
            // Single-file configs: symlink points to a file inside .ddl/<tool>/.
            if resolved == expected || resolved.parent() == Some(&expected) {
                result.push((tool_name.to_string(), legacy_path));
            }
        }
    }
    result
}

/// Best-effort check whether a path is tracked by git (staged or committed).
///
/// Delegates to `genesis::git::tracked` (`git ls-files --error-unmatch`),
/// resolving the repository root explicitly from the path's parent so the
/// invocation never relies on the current working directory. Returns false
/// when git is unavailable, the path is outside a repository, or the path is
/// untracked — in which case symlink migration is safe (git does not follow
/// symlinks, but untracked content has no history to corrupt).
pub fn is_git_tracked(path: &Path) -> bool {
    // `Path::parent` of a bare relative name (e.g. ".wai") is Some(""); the
    // previous `git -C ""` invocation treated that as a cwd no-op, so map it
    // to "." to keep the same effective directory.
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match genesis::git::repo_root_from(parent) {
        Ok(root) => {
            // Whole-repo probe: `tracked` relativizes path == root to an
            // empty pathspec, which git rejects (exit 128). The previous
            // `ls-files --error-unmatch <abs root>` matched whenever the
            // repo knew any path, so use "." for that case.
            let probe = if path == root { Path::new(".") } else { path };
            genesis::git::tracked(&root, probe).unwrap_or(false)
        }
        // Outside any repository: best-effort degradation, same as untracked.
        Err(_) => false,
    }
}

/// Batched sibling of [`is_git_tracked`]: the subset of `paths` git tracks
/// (staged or committed), via one `genesis::git::tracked_paths` spawn
/// instead of one spawn per path. The repository root is resolved from the
/// first path's parent (all legacy candidates share it), keeping the
/// invocation independent of the current working directory like
/// [`is_git_tracked`]. Returns an empty list when git is unavailable, the
/// paths are outside any repository, or nothing is tracked.
pub fn tracked_among<P: AsRef<Path>>(paths: &[P]) -> Vec<String> {
    let Some(first) = paths.first() else {
        return Vec::new();
    };
    let parent = first
        .as_ref()
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    match genesis::git::repo_root_from(parent) {
        Ok(root) => genesis::git::tracked_paths(&root, paths).unwrap_or_default(),
        // Outside any repository: nothing is tracked.
        Err(_) => Vec::new(),
    }
}

/// Check if a path is a symlink.
pub(crate) fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| {
            #[cfg(unix)]
            {
                m.is_symlink()
            }
            #[cfg(windows)]
            {
                m.file_type().is_symlink()
            }
        })
        .unwrap_or(false)
}

// ===== Phase 2: native relocation (relocate-tool-state-into-dot-ddl) =====

/// Root `.gitignore` lines ddl wrote in earlier releases: the `.ddl/` data
/// entries (former `dot_ddl::GITIGNORE_ENTRIES`, comment line included) and
/// the beads tracked-export negation block written by
/// `ensure_gitignore_tool_dirs` (comment line included). Both blocks are
/// retired: `.ddl/.gitignore` now owns the machine-local split, and the
/// beads negation belongs to the relocation (dot-ddl § Legacy root entries
/// removed). `ddl migrate` strips them and reports each.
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

/// The relocation subject planned for one tool.
pub(crate) struct PlannedTool {
    /// Registry name (e.g. `wai`).
    pub name: &'static str,
    /// `.ddl/` directory name (design D2: without the dot).
    pub dir: &'static str,
    /// Legacy root state dir relative to the repo root (e.g. `.beads`).
    pub legacy: String,
}

/// The plan for one `ddl migrate` run: tools to move and skips with
/// reasons (below floor, non-relocatable, conflicting destination).
pub(crate) struct RelocationPlan {
    pub tools: Vec<PlannedTool>,
    pub skips: Vec<(String, String)>,
}

/// A finished entry move, with everything the rollback needs to reverse it.
struct EntryMove {
    /// Repo-relative source path (e.g. `.beads/issues.jsonl`).
    rel_src: String,
    /// Repo-relative destination path.
    rel_dst: String,
}

/// What the pins-file decision did (task 4.6, reshaped by DDL-abwi: the
/// legacy file is unread once a declaration exists, so it is removed
/// whenever one does — announced, and exempt from the tracked-scope guard
/// because a kept-only-for-conformance file is always tracked).
pub(crate) enum PinReport {
    /// No `versions.ddl.toml` at the root — nothing to do.
    Absent,
    /// Removed: `.ddl/tools.toml` exists so nothing reads the legacy file
    /// anymore (`git rm`-ed when tracked). Carries the tools whose legacy
    /// pins differed from the declaration — the declaration is
    /// authoritative, the names ride the announcement.
    Retired(Vec<String>),
    /// Kept: no `.ddl/tools.toml` exists to supersede the file (the
    /// `ddl sync` import still reads it to create the declaration).
    KeptNoDeclaration,
    /// Kept: this repo compiles ddl itself — `src/manifest.rs` embeds
    /// `versions.ddl.toml` via `include_str!`, so retiring the file would
    /// break `cargo build` in ddl's own repository.
    KeptSelf,
}

/// Whether `root` compiles ddl itself: its `Cargo.toml` declares the
/// `dulce-de-leche` package, so `src/manifest.rs`'s
/// `include_str!("../versions.ddl.toml")` makes the root pins file a
/// build-time requirement. Migrate keeps the file beside a declaration and
/// the root-clean check does not call it legacy.
pub(crate) fn is_self_source_repo(root: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return false;
    };
    text.lines()
        .any(|l| l.trim() == "name = \"dulce-de-leche\"")
}

/// The `core.hooksPath` rewrite (beads hooks, DDL-sl9 chain).
pub(crate) struct HooksReport {
    /// The previous value; `None` when `core.hooksPath` was unset.
    pub from: Option<String>,
    /// The new value (e.g. `.ddl/beads/hooks`).
    pub to: String,
    /// The legacy value `ddl migrate` prints for `git revert` recovery.
    pub legacy_reset: String,
}

/// Everything one relocation run did, for the command to report.
pub(crate) struct RelocationOutcome {
    /// `(tool, legacy dir, .ddl dir)` triples that moved.
    pub moved: Vec<(String, String, String)>,
    /// `(subject, reason)` skips (below floor, non-relocatable, conflict).
    pub skipped: Vec<(String, String)>,
    /// `--local` per-tool refusals on a conflicting destination.
    pub refused: Vec<(String, String)>,
    /// Tracked text files still mentioning moved legacy paths (listed,
    /// never rewritten — design Risks).
    pub references: Vec<String>,
    /// The `versions.ddl.toml` decision.
    pub pins: PinReport,
    /// The `core.hooksPath` rewrite, when one happened.
    pub hooks: Option<HooksReport>,
    /// The relocation commit sha, when one was created (full mode only).
    pub commit: Option<String>,
    /// Root `.gitignore` lines the run stripped (spec: Legacy root entries
    /// removed), for the command to report.
    pub gitignore_removed: Vec<String>,
    /// DDL-0p6t: the tracked paths under the migration scope the run
    /// relocated under `--force` (the command announces the override
    /// prominently). Empty unless the tracked-scope guard was overridden.
    pub forced_tracked: Vec<String>,
}

/// Git with ddl's hook-context hygiene (genesis `EnvPolicy::StripHookContext`
/// semantics): a parent hook can never redirect the migration at another
/// worktree. Paths passed to the command are repo-relative.
fn git_command(root: &Path, args: &[&str]) -> std::process::Command {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE");
    cmd
}

/// Run git, returning stdout on success and a stderr-carrying error
/// otherwise.
fn git_string(root: &Path, args: &[&str]) -> Result<String> {
    let out = git_command(root, args).output().map_err(DdlError::Io)?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(DdlError::Other(format!(
            "git {} failed: {}{}",
            args.join(" "),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )))
    }
}

/// Run git tolerantly: `Ok(None)` on a non-zero exit (git uses exit codes
/// as answers for `config --get`, `grep -l`), `Ok(Some(stdout))` on
/// success, `Err` only when git cannot be spawned at all.
fn git_lenient(root: &Path, args: &[&str]) -> Result<Option<String>> {
    let out = git_command(root, args).output().map_err(DdlError::Io)?;
    Ok(out
        .status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).to_string()))
}

/// The repo-relative paths git tracks under any of `prefixes` (one
/// `git ls-files` spawn).
fn tracked_paths(root: &Path, prefixes: &[&str]) -> Vec<String> {
    if prefixes.is_empty() {
        return Vec::new();
    }
    let mut args: Vec<&str> = vec!["ls-files", "--"];
    args.extend(prefixes.iter().copied());
    match git_command(root, &args).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// A managed tool's legacy root state dir (`.wai`, `.beads`): the
/// registry's phase-1 legacy config when it carries one, else the
/// relocation dir dotted (bd's tracked `.beads/` store has no phase-1
/// config — platform::tool `Relocation` docs).
fn legacy_state_path(tool: &crate::platform::Tool) -> Option<String> {
    let dir = tool.relocation.dir()?;
    Some(match tool.relocation.legacy() {
        Some(legacy) => legacy.to_string(),
        None => format!(".{dir}"),
    })
}

/// Is `tool` relocatable at the environment's LOCKED version (design D3)?
/// With no lock entry, only env-only tools qualify (the shim satisfies
/// them at any version) — the same rule doctor's root-clean check uses.
fn relocatable_at_lock(tool: &crate::platform::Tool, lock: Option<&ToolsLock>) -> bool {
    match lock.and_then(|l| l.tools.get(tool.name)) {
        Some(entry) => tool.relocation_dir(&entry.version).is_some(),
        None => matches!(tool.relocation, crate::platform::Relocation::EnvOnly { .. }),
    }
}

/// The skip `(subject, reason)` rows for non-relocatable artifacts whose
/// root path exists (Root Artifact Policy: lefthook.yml et al.). The
/// registry rows carry the tool name, so the artifact probes cover the
/// known non-relocatable surface shapes: the bare name, its config-file
/// suffixes, and the dotted legacy dir.
fn non_relocatable_skips(root: &Path) -> Vec<(String, String)> {
    crate::platform::NON_RELOCATABLE_TOOLS
        .iter()
        .filter_map(|(name, reason)| {
            let present = [
                name.to_string(),
                format!("{name}.yml"),
                format!("{name}.yaml"),
                format!("{name}.toml"),
                format!(".{name}"),
            ]
            .iter()
            .any(|candidate| root.join(candidate).exists());
            present.then(|| ((*name).to_string(), (*reason).to_string()))
        })
        .collect()
}

/// Plan the full relocation at `root` against `lock`.
pub(crate) fn plan_relocation(root: &Path, lock: Option<&ToolsLock>) -> RelocationPlan {
    let mut plan = RelocationPlan {
        tools: Vec::new(),
        skips: non_relocatable_skips(root),
    };
    for tool in crate::platform::MANAGED_TOOLS {
        let Some(dir) = tool.relocation.dir() else {
            continue;
        };
        let Some(legacy) = legacy_state_path(tool) else {
            continue;
        };
        if !root.join(&legacy).exists() {
            continue;
        }
        let name = tool.name;
        // D5: a conflicting destination is a skip, never a merge. A
        // destination dir created empty by `ddl install` still accepts
        // entries.
        let dest = root.join(".ddl").join(dir);
        if dest.exists() && std::fs::read_dir(&dest).is_ok_and(|mut e| e.next().is_some()) {
            plan.skips.push((
                name.to_string(),
                format!(
                    "both {legacy}/ and .ddl/{dir}/ hold state and ddl does not merge the two \
                     locations (design D5) — remove one by hand"
                ),
            ));
            continue;
        }
        if !relocatable_at_lock(tool, lock) {
            if let crate::platform::Relocation::At { floor, .. } = tool.relocation {
                let locked = lock
                    .and_then(|l| l.tools.get(name))
                    .map(|e| e.version.as_str())
                    .unwrap_or("no locked version");
                plan.skips.push((
                    name.to_string(),
                    format!(
                        "locked version {locked} is below the relocation floor {floor} — \
                         {legacy}/ stays at the root until the locked release resolves \
                         .ddl/{dir}/"
                    ),
                ));
            }
            continue;
        }
        plan.tools.push(PlannedTool { name, dir, legacy });
    }
    plan
}

/// Plan the `--local` completion at `root`: tools whose `.ddl/<dir>/` came
/// with the relocation commit and whose legacy dir still holds machine
/// -local state.
pub(crate) fn plan_local(root: &Path) -> RelocationPlan {
    let mut plan = RelocationPlan {
        tools: Vec::new(),
        skips: Vec::new(),
    };
    for tool in crate::platform::MANAGED_TOOLS {
        let Some(dir) = tool.relocation.dir() else {
            continue;
        };
        let Some(legacy) = legacy_state_path(tool) else {
            continue;
        };
        if !root.join(".ddl").join(dir).exists() || !root.join(&legacy).exists() {
            continue;
        }
        plan.tools.push(PlannedTool {
            name: tool.name,
            dir,
            legacy,
        });
    }
    plan
}

/// Move `tool`'s legacy entries into `.ddl/<dir>/` one by one: tracked
/// entries via `git mv` (index updated, history preserved), untracked and
/// ignored entries via a filesystem rename (design D4 order of
/// operations). Appends every performed move to `record`. `Err` names the
/// first conflicting destination path and NOTHING has moved for the tool:
/// every destination is checked before the first entry moves (D4a — a
/// refused tool is left whole).
fn move_tool_entries(
    root: &Path,
    tool: &PlannedTool,
    tracked: &[String],
    record: &mut Vec<EntryMove>,
) -> std::result::Result<(), String> {
    let legacy_dir = root.join(&tool.legacy);
    let dest_dir = root.join(".ddl").join(tool.dir);
    let mut names: Vec<String> = std::fs::read_dir(&legacy_dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    // Conflict pre-scan: nothing moves until every destination is free.
    for name in &names {
        if dest_dir.join(name).exists() {
            return Err(format!(".ddl/{}/{name}", tool.dir));
        }
    }
    std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
    for name in names {
        let rel_src = format!("{}/{name}", tool.legacy);
        let rel_dst = format!(".ddl/{}/{}", tool.dir, name);
        let tracked_entry = tracked
            .iter()
            .any(|t| t == &rel_src || t.starts_with(&format!("{rel_src}/")));
        if tracked_entry {
            git_string(root, &["mv", &rel_src, &rel_dst]).map_err(|e| e.to_string())?;
        } else {
            std::fs::rename(root.join(&rel_src), root.join(&rel_dst)).map_err(|e| e.to_string())?;
        }
        record.push(EntryMove { rel_src, rel_dst });
    }
    // The legacy dir is empty now — remove it (best effort: a mount point
    // or permission quirk must not fail the run).
    let _ = std::fs::remove_dir(&legacy_dir);
    Ok(())
}

/// Reverse every recorded move (rollback renames destinations back); the
/// caller then unstages with `git reset`.
fn reverse_moves(root: &Path, moves: &[EntryMove]) -> Result<()> {
    for mv in moves.iter().rev() {
        if let Some(parent) = root.join(&mv.rel_src).parent() {
            std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
        }
        std::fs::rename(root.join(&mv.rel_dst), root.join(&mv.rel_src)).map_err(DdlError::Io)?;
    }
    Ok(())
}

/// Tracked text files that still mention any moved legacy path — LISTED,
/// never rewritten (design Risks: hard-coded legacy paths). `.ddl/` itself
/// is excluded: the moved state is tool-owned.
fn reference_hits(root: &Path, legacies: &[String]) -> Vec<String> {
    let mut hits: Vec<String> = Vec::new();
    for legacy in legacies {
        let query = ["grep", "-I", "-l", "-F", "-e", legacy.as_str()];
        if let Ok(Some(out)) = git_lenient(root, &query) {
            hits.extend(
                out.lines()
                    .filter(|p| !p.starts_with(".ddl/"))
                    .map(str::to_string),
            );
        }
    }
    hits.sort();
    hits.dedup();
    hits
}

/// The `core.hooksPath` rewrite for a moved tool whose hooks dir came
/// along: set only when the old value pointed at the legacy hooks dir (or
/// was unset) — a repo that deliberately hooks elsewhere keeps its value.
fn rewrite_hooks_path(root: &Path, tool: &PlannedTool) -> Result<Option<HooksReport>> {
    let new_hooks = format!(".ddl/{}/hooks", tool.dir);
    if !root.join(&new_hooks).is_dir() {
        return Ok(None);
    }
    let legacy_hooks = format!("{}/hooks", tool.legacy);
    let current = git_lenient(root, &["config", "--get", "core.hooksPath"])?
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    match current {
        Some(value) if value != legacy_hooks => Ok(None),
        current => {
            git_string(root, &["config", "core.hooksPath", &new_hooks])?;
            Ok(Some(HooksReport {
                from: current,
                to: new_hooks.clone(),
                legacy_reset: legacy_hooks,
            }))
        }
    }
}

/// The `versions.ddl.toml` decision (task 4.6, DDL-abwi): once a
/// `.ddl/tools.toml` declaration exists nothing reads the legacy file, so
/// it is removed (`git rm` when tracked) and the differing pins — if any —
/// are named in the announcement; the declaration is authoritative. With
/// no declaration the file stays: `ddl sync` still reads it for the
/// one-time import that creates the declaration.
fn pins_decision(root: &Path) -> PinReport {
    let Ok(pins_text) = std::fs::read_to_string(root.join("versions.ddl.toml")) else {
        return PinReport::Absent;
    };
    if is_self_source_repo(root) {
        return PinReport::KeptSelf;
    }
    let declared = std::fs::read_to_string(root.join(".ddl/tools.toml"))
        .ok()
        .and_then(|text| ToolsToml::parse(&text).ok())
        .map(|decl| decl.tools);
    let Some(declared) = declared else {
        return PinReport::KeptNoDeclaration;
    };
    let differing: Vec<String> = crate::manifest::parse_fleet_pins(&pins_text)
        .into_iter()
        .filter(|(name, version)| declared.get(name).is_none_or(|d| d != version))
        .map(|(name, _)| name)
        .collect();
    PinReport::Retired(differing)
}

/// The DDL-0p6t refusal: git tracks paths under the migration scope, and
/// nothing has been written or moved yet. Names the tracked blast radius
/// (capped listing — the phase-1 incident was 22 paths) and the `--force`
/// override.
fn tracked_scope_refusal(tracked: &[String]) -> String {
    const CAP: usize = 12;
    let mut lines = vec![format!(
        "refusing: {} git-tracked path(s) under the migration scope would move into .ddl/ \
         (the phase-1 move once left 22 deletions across 3 tracked dirs — \
         dulce-de-leche#30):",
        tracked.len()
    )];
    for path in tracked.iter().take(CAP) {
        lines.push(format!("  - {path}"));
    }
    if tracked.len() > CAP {
        lines.push(format!("  … and {} more", tracked.len() - CAP));
    }
    lines.push(
        "moving tracked state changes every clone's checkout — re-run with --force to \
         relocate anyway (the move stays one reviewable commit of pure renames)"
            .to_string(),
    );
    lines.join("\n")
}

/// State captured for the failure rollback ("leaves the tree as before the
/// run", spec *Relocation commit fails*).
struct Rollback {
    moves: Vec<EntryMove>,
    root_gitignore_old: Option<String>,
    ddl_gitignore_created: bool,
    pins_old: Option<String>,
    hooks_old: Option<Option<String>>,
    /// Destination dirs the run touched; removed on rollback when the
    /// reversed moves left them empty (`remove_dir` never deletes content).
    dest_dirs: Vec<std::path::PathBuf>,
    /// The relocation flips `bd_relocated`, so the refreshed brief render
    /// pair was staged into the commit; restored on rollback.
    briefs_refreshed: bool,
    /// Whether the pair was tracked when the run found it: tracked pair is
    /// checked out on rollback, an untracked (refresh-created) pair is
    /// removed.
    briefs_were_tracked: bool,
}

impl Rollback {
    fn new() -> Self {
        Self {
            moves: Vec::new(),
            root_gitignore_old: None,
            ddl_gitignore_created: false,
            pins_old: None,
            hooks_old: None,
            dest_dirs: Vec::new(),
            briefs_refreshed: false,
            briefs_were_tracked: false,
        }
    }
}

/// Restore the pre-run tree: hooksPath, every move, staging, the root
/// `.gitignore`, the `.ddl/.gitignore` ddl created, and the pins file.
fn rollback(root: &Path, rb: Rollback) -> Result<()> {
    if let Some(old) = rb.hooks_old {
        match old {
            Some(value) => {
                let _ = git_lenient(root, &["config", "core.hooksPath", &value]);
            }
            None => {
                let _ = git_lenient(root, &["config", "--unset", "core.hooksPath"]);
            }
        }
    }
    reverse_moves(root, &rb.moves)?;
    // Destination dirs the run created must not survive once the reversed
    // moves left them empty.
    for dest in &rb.dest_dirs {
        let _ = std::fs::remove_dir(dest);
    }
    // Unstage everything the run staged (mixed reset: index to HEAD; the
    // working tree — already restored above — stays).
    let _ = git_lenient(root, &["reset", "--mixed", "--quiet"]);
    if rb.briefs_refreshed {
        if rb.briefs_were_tracked {
            let _ = git_lenient(root, &["checkout", "HEAD", "--", "BRIEF.md", "BRIEF.json"]);
        } else {
            let _ = std::fs::remove_file(root.join("BRIEF.md"));
            let _ = std::fs::remove_file(root.join("BRIEF.json"));
        }
    }
    if let Some(old) = rb.root_gitignore_old {
        std::fs::write(root.join(".gitignore"), old).map_err(DdlError::Io)?;
    }
    if rb.ddl_gitignore_created {
        let _ = std::fs::remove_file(root.join(".ddl/.gitignore"));
    }
    if let Some(old) = rb.pins_old {
        std::fs::write(root.join("versions.ddl.toml"), old).map_err(DdlError::Io)?;
    }
    Ok(())
}

/// The legacy dirs that actually moved (for the reference scan).
fn legacies_moved(moves: &[EntryMove]) -> Vec<String> {
    let mut legacies: Vec<String> = moves
        .iter()
        .filter_map(|mv| mv.rel_src.split('/').next().map(str::to_string))
        .collect();
    legacies.sort();
    legacies.dedup();
    legacies
}

/// The relocation commit body: tools and skips for reviewers, the clone
/// follow-up for other machines (design D4/D4a).
fn commit_body(outcome: &RelocationOutcome) -> String {
    let mut lines = Vec::new();
    if !outcome.moved.is_empty() {
        let moved: Vec<String> = outcome
            .moved
            .iter()
            .map(|(tool, legacy, dest)| format!("{tool} ({legacy}/ -> {dest}/)"))
            .collect();
        lines.push(format!("Relocated: {}", moved.join(", ")));
    }
    if !outcome.skipped.is_empty() {
        let skipped: Vec<String> = outcome
            .skipped
            .iter()
            .map(|(subject, reason)| format!("{subject}: {reason}"))
            .collect();
        lines.push(format!("Skipped: {}", skipped.join("; ")));
    }
    lines.push(
        "Other clones: run `ddl migrate --local` after pulling this commit — it moves \
         per-machine state and re-points core.hooksPath."
            .to_string(),
    );
    lines.join("\n")
}

/// Remove ddl-written root `.gitignore` lines (spec: Legacy root entries
/// removed). Returns the previous content when anything was removed so
/// the caller can roll back; every other line is preserved byte-for-byte;
/// a missing root `.gitignore` removes nothing.
fn strip_legacy_gitignore_lines(root: &Path) -> Result<Option<String>> {
    let path = root.join(".gitignore");
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return Ok(None);
    };
    let (kept, removed): (Vec<&str>, Vec<&str>) = contents
        .lines()
        .partition(|line| !LEGACY_ROOT_GITIGNORE_LINES.contains(&line.trim()));
    if removed.is_empty() {
        return Ok(None);
    }
    let mut out = kept.join("\n");
    if contents.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    std::fs::write(&path, out).map_err(DdlError::Io)?;
    Ok(Some(contents))
}

/// The full relocation at `root` (tasks 4.1–4.8): plan, guard the tracked
/// blast radius (DDL-0p6t: refuse unless `force`), move, write
/// `.ddl/.gitignore`, retire the pins file (DDL-abwi: whenever a
/// declaration exists — announced, exempt from the guard), re-point
/// `core.hooksPath`, commit once. On a commit failure everything rolls
/// back and the hook output rides the error. Returns the outcome for the
/// caller to print.
pub(crate) fn relocate(root: &Path, force: bool) -> Result<RelocationOutcome> {
    // Dirty tree refused: nothing moves, nothing is written (spec).
    let dirty = git_lenient(root, &["status", "--porcelain"])?.unwrap_or_default();
    if !dirty.trim().is_empty() {
        return Err(DdlError::Other(format!(
            "the working tree has uncommitted changes — ddl migrate relocates tool state in \
             one clean commit; commit or stash first:\n{}",
            dirty.trim_end()
        )));
    }

    let lock = ToolsLock::load(&root.join(".ddl").join("tools.lock"))
        .ok()
        .flatten();
    let plan = plan_relocation(root, lock.as_ref());

    let mut rb = Rollback::new();
    let mut outcome = RelocationOutcome {
        moved: Vec::new(),
        skipped: plan.skips,
        refused: Vec::new(),
        references: Vec::new(),
        pins: PinReport::Absent,
        hooks: None,
        commit: None,
        gitignore_removed: Vec::new(),
        forced_tracked: Vec::new(),
    };

    // DDL-0p6t tracked-scope guard, BEFORE anything is written or moved:
    // one batched `git ls-files` over the planned legacy dirs. The
    // `versions.ddl.toml` retirement is deliberately outside this scope —
    // it is announced, and a kept-only-for-conformance pins file is always
    // tracked, so gating it here would pin every run behind --force
    // (DDL-abwi).
    let legacy_refs: Vec<&str> = plan.tools.iter().map(|t| t.legacy.as_str()).collect();
    let tracked = tracked_paths(root, &legacy_refs);
    if !tracked.is_empty() {
        if !force {
            return Err(DdlError::Other(tracked_scope_refusal(&tracked)));
        }
        outcome.forced_tracked = tracked.clone();
    }

    // Root `.gitignore` cleanup first (task 2.2, landed): removals ride the
    // relocation commit; captured for the rollback.
    if let Some(old) = strip_legacy_gitignore_lines(root)? {
        outcome.gitignore_removed = old
            .lines()
            .filter(|line| LEGACY_ROOT_GITIGNORE_LINES.contains(&line.trim()))
            .map(str::to_string)
            .collect();
        rb.root_gitignore_old = Some(old);
    }

    for tool in &plan.tools {
        rb.dest_dirs.push(root.join(".ddl").join(tool.dir));
    }

    for tool in &plan.tools {
        match move_tool_entries(root, tool, &tracked, &mut rb.moves) {
            Ok(()) => outcome.moved.push((
                tool.name.to_string(),
                tool.legacy.clone(),
                format!(".ddl/{}", tool.dir),
            )),
            Err(conflict) => outcome.skipped.push((
                tool.name.to_string(),
                format!(
                    "destination {conflict} already exists — ddl does not merge tool state \
                     (design D5)"
                ),
            )),
        }
    }

    let pins = pins_decision(root);
    if matches!(pins, PinReport::Retired(..)) {
        rb.pins_old = std::fs::read_to_string(root.join("versions.ddl.toml")).ok();
        let pin_tracked = !tracked_paths(root, &["versions.ddl.toml"]).is_empty();
        if pin_tracked {
            git_string(root, &["rm", "--quiet", "versions.ddl.toml"])?;
        } else {
            std::fs::remove_file(root.join("versions.ddl.toml")).map_err(DdlError::Io)?;
        }
    }
    outcome.pins = pins;

    let moved_anything = !rb.moves.is_empty();
    let retired_pins = matches!(outcome.pins, PinReport::Retired(..));
    if !moved_anything && !retired_pins {
        // Nothing to relocate: unstage (nothing should be staged) and drop
        // destination dirs the run may have created; the root `.gitignore`
        // cleanup KEEPS — it is landed ddl behavior (task 2.2) that does
        // not depend on the relocation, and no relocation commit exists
        // for it to ride. Nothing else is written, so the tree stays as
        // the run found it apart from that cleanup.
        let _ = git_lenient(root, &["reset", "--mixed", "--quiet"]);
        for dest in &rb.dest_dirs {
            let _ = std::fs::remove_dir(dest);
        }
        return Ok(outcome);
    }

    // `.ddl/.gitignore` (task 2.1): machine-local data stays ignored at the
    // new location. Written only when missing; captured for the rollback.
    if !root.join(".ddl/.gitignore").exists() {
        std::fs::write(root.join(".ddl/.gitignore"), DDL_GITIGNORE).map_err(DdlError::Io)?;
        rb.ddl_gitignore_created = true;
    }

    // D4 order of operations: hooksPath AFTER the moves, BEFORE the commit,
    // so the relocation commit itself runs the moved hooks.
    for tool in &plan.tools {
        if let Some(report) = rewrite_hooks_path(root, tool)? {
            rb.hooks_old = Some(report.from.clone());
            outcome.hooks = Some(report);
        }
    }

    outcome.references = reference_hits(root, &legacies_moved(&rb.moves));

    // The relocation flips `bd_relocated`, so podras's fresh render
    // switches to the relocated ritual (no `git add -f`): refresh the
    // committed render pair from the moved state and stage it into the
    // same commit, or the brief-drift gate rejects the relocation commit
    // (found in dogfood, DDL-5e98.3.7). Best effort — podras missing or
    // failing is an advisory skip, matching the gate's own semantics; the
    // commit then carries the renders the run found. `BEADS_DIR` points
    // the render's bd reads at the moved state.
    let briefs_were_tracked = !tracked_paths(root, &["BRIEF.md", "BRIEF.json"]).is_empty();
    let podras = std::env::var_os("PODRAS_BIN").unwrap_or_else(|| "podras".into());
    let rendered = std::process::Command::new(&podras)
        .args(["brief", "--write"])
        .current_dir(root)
        .env("BEADS_DIR", root.join(".ddl").join("beads"))
        .output();
    if let Ok(out) = rendered
        && out.status.success()
        && root.join("BRIEF.md").exists()
        && root.join("BRIEF.json").exists()
    {
        git_lenient(root, &["add", "BRIEF.md", "BRIEF.json"])?;
        rb.briefs_refreshed = true;
        rb.briefs_were_tracked = briefs_were_tracked;
    }

    // Stage the run's own file edits; the `git mv`s staged themselves.
    let _ = git_lenient(root, &["add", ".ddl/.gitignore"]);
    if rb.root_gitignore_old.is_some() {
        let _ = git_lenient(root, &["add", ".gitignore"]);
    }

    // One commit (design D4): a pure rename diff with a body naming tools,
    // skips and the clone follow-up.
    let body = commit_body(&outcome);
    let commit_output = git_command(
        root,
        &[
            "commit",
            "-m",
            "chore(ddl): relocate tool state into .ddl/",
            "-m",
            &body,
        ],
    )
    .output();
    match commit_output {
        Ok(out) if out.status.success() => {
            outcome.commit = git_string(root, &["rev-parse", "HEAD"]).ok();
            Ok(outcome)
        }
        Ok(out) => {
            // Rollback (reverse of D4's order) and surface the hook output.
            let hook_output = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            rollback(root, rb)?;
            Err(DdlError::Other(format!(
                "the relocation commit failed — every path moved back, core.hooksPath restored, \
                 tree unchanged:\n{}",
                hook_output.trim_end()
            )))
        }
        Err(e) => {
            rollback(root, rb)?;
            Err(DdlError::Io(e))
        }
    }
}

/// `ddl migrate --local` at `root` (task 4.5, design D4a): move untracked
/// and ignored legacy leftovers into the `.ddl/<dir>/` the relocation
/// commit brought, re-point `core.hooksPath`, create NO commit. The same
/// DDL-0p6t tracked-scope guard applies — a tracked file left under a
/// legacy dir would be orphaned by the filesystem rename — with the same
/// `force` override (a forced run stages tracked moves with `git mv`).
/// Per-tool destination conflicts surface in
/// [`RelocationOutcome::refused`].
pub(crate) fn relocate_local(root: &Path, force: bool) -> Result<RelocationOutcome> {
    let plan = plan_local(root);
    let mut outcome = RelocationOutcome {
        moved: Vec::new(),
        skipped: Vec::new(),
        refused: Vec::new(),
        references: Vec::new(),
        pins: PinReport::Absent,
        hooks: None,
        commit: None,
        gitignore_removed: Vec::new(),
        forced_tracked: Vec::new(),
    };
    let legacy_refs: Vec<&str> = plan.tools.iter().map(|t| t.legacy.as_str()).collect();
    let tracked = tracked_paths(root, &legacy_refs);
    if !tracked.is_empty() {
        if !force {
            return Err(DdlError::Other(tracked_scope_refusal(&tracked)));
        }
        outcome.forced_tracked = tracked.clone();
    }
    let mut moves: Vec<EntryMove> = Vec::new();
    for tool in &plan.tools {
        match move_tool_entries(root, tool, &tracked, &mut moves) {
            Ok(()) => outcome.moved.push((
                tool.name.to_string(),
                tool.legacy.clone(),
                format!(".ddl/{}", tool.dir),
            )),
            Err(conflict) => outcome.refused.push((
                tool.name.to_string(),
                format!(
                    "destination {conflict} already exists — nothing moved for {name}; merging \
                     tool state would corrupt it (design D5)",
                    name = tool.name
                ),
            )),
        }
    }
    for tool in &plan.tools {
        if let Some(report) = rewrite_hooks_path(root, tool)? {
            outcome.hooks = Some(report);
        }
    }
    Ok(outcome)
}
