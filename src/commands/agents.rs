//! `ddl agents` — agent-docs operations.
//!
//! Purpose: re-home foreign managed blocks from root `AGENTS.md`/`CLAUDE.md`
//! into per-tool guides under `.ddl/agents/` and re-render the merged
//! ddl-managed root block, as one reviewable working-tree diff.
//!
//! Responsibilities:
//! - dispatch the `sync` subcommand to `agent_docs::sync_agents`
//! - print the sync report (re-homed tools, conflicts, captured guides,
//!   modified files)
//! - never create a commit — re-homing leaves the changes in the working
//!   tree for review (spec § Re-homing leaves no commit)
//!
//! Rationale (DDL-5e98.2.4): `ddl init` runs the same sync after each
//! tool's init step (installer `run_tool_init`); the standalone command
//! exists for the pilot run and for hand re-runs after a tool re-inserts
//! its block. DDL-5e98.2.5 extends this command with the `CLAUDE.md`
//! import reduction.

use super::*;

use sha2::{Digest, Sha256};

/// Dispatch `ddl agents <subcommand>`.
pub fn cmd_agents(cmd: &crate::cli::AgentsCmd, args: &crate::cli::Args) -> Result<()> {
    match cmd {
        crate::cli::AgentsCmd::Sync {
            global,
            force,
            dry_run,
        } => cmd_agents_sync(args, *global, *force, *dry_run),
        crate::cli::AgentsCmd::Status => cmd_agents_status(args),
        crate::cli::AgentsCmd::Remove { tool } => cmd_agents_remove(args, tool.as_deref()),
    }
}

/// Resolve the binary `ddl` would run for `tool`: the tool on PATH (by
/// invocation name), else the binary at the platform's `.ddl/bin`
/// destination (DDL-6zn.3: freshly installed binaries are not on PATH
/// yet). `None` when neither is runnable-shaped.
pub(crate) fn resolve_tool_binary(tool: &crate::platform::Tool) -> Option<std::path::PathBuf> {
    let invocation = crate::platform::invocation_name(tool.name).into_owned();
    if crate::installer::is_tool_installed(&invocation) {
        return Some(std::path::PathBuf::from(invocation));
    }
    let platform = detect_platform().ok()?;
    let dest = crate::installer::binary_dest_path(tool, &platform);
    dest.is_file().then_some(dest)
}

/// `ddl agents status` (spec § Guide Stub Currency): per-tool currency
/// report over the managed toolset, dispatching to the shared
/// implementation [`crate::agent_docs::guide_status`] (design D4: the
/// same function doctor calls).
fn cmd_agents_status(args: &crate::cli::Args) -> Result<()> {
    let repo_root = crate::installer::repo_root();
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for tool in crate::platform::MANAGED_TOOLS {
        let name = tool.name;
        let binary = resolve_tool_binary(tool);
        let status = crate::agent_docs::guide_status(&repo_root, tool.name, binary.as_deref())?;
        let (mark, line) = match status.verdict {
            crate::agent_docs::GuideVerdict::Current => (
                "✓",
                format!(
                    "{name} guide stub current{}",
                    version_suffix(status.version.as_deref())
                ),
            ),
            crate::agent_docs::GuideVerdict::Stale => (
                "⚠",
                format!(
                    "{name} guide stub stale (resolved {}) — run `ddl agents sync` to refresh",
                    status.version.as_deref().unwrap_or("unknown version")
                ),
            ),
            crate::agent_docs::GuideVerdict::Missing => (
                "ℹ",
                format!("{name}: missing guide — run `ddl init` or `ddl agents sync`"),
            ),
            crate::agent_docs::GuideVerdict::Captured => (
                "ℹ",
                format!("{name}: captured guide, no live source — kept as-is"),
            ),
            crate::agent_docs::GuideVerdict::NotInstalled => (
                "ℹ",
                format!(
                    "{name}: guide stub stamped{}; {name} cannot be run — leaving the stamp \
                     in place",
                    version_suffix(status.version.as_deref())
                ),
            ),
        };
        if !args.is_json() && !args.is_quiet() {
            println!("  {mark} agents: {line}");
        }
        rows.push(serde_json::json!({
            "tool": status.tool,
            "verdict": verdict_str(status.verdict),
            "version": status.version,
        }));
    }
    if args.is_json() {
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            serde_json::json!({ "tools": rows }),
            vec![],
            vec![],
        )?;
        println!("{json_str}");
    }
    Ok(())
}

/// The `(version)` suffix for status lines, empty when no version is known.
fn version_suffix(version: Option<&str>) -> String {
    version.map(|v| format!(" ({v})")).unwrap_or_default()
}

/// The JSON spelling of a [`crate::agent_docs::GuideVerdict`].
fn verdict_str(verdict: crate::agent_docs::GuideVerdict) -> &'static str {
    match verdict {
        crate::agent_docs::GuideVerdict::Current => "current",
        crate::agent_docs::GuideVerdict::Stale => "stale",
        crate::agent_docs::GuideVerdict::Missing => "missing",
        crate::agent_docs::GuideVerdict::Captured => "captured",
        crate::agent_docs::GuideVerdict::NotInstalled => "not-installed",
    }
}

/// What one tool's stub removal found (project guide + global skill
/// stubs). Shared by `ddl agents remove` and `ddl gc` (design D5: one
/// ownership-bound removal path).
pub(crate) struct StubRemoval {
    /// Deleted (or, under dry-run, deletable) stub paths.
    pub removed: Vec<std::path::PathBuf>,
    /// The tool's guide is captured — no live source, retained as-is.
    pub retained_captured: bool,
    /// Same-named files ddl does not own — left in place.
    pub foreign: Vec<std::path::PathBuf>,
}

/// Remove every ddl-owned stub of `tool`: the project `agents-doc` guide
/// (via [`crate::agent_docs::remove_guide_stub`], footer-ownership-bound)
/// and the global `<tool>-guide` skill stubs in every known agent skill
/// directory (via the genesis helper, frontmatter-ownership-bound).
/// Captured guides and foreign files are reported, never deleted.
pub(crate) fn remove_tool_stubs(
    repo_root: &std::path::Path,
    tool: &str,
    dry_run: bool,
) -> Result<StubRemoval> {
    let mut removal = StubRemoval {
        removed: Vec::new(),
        retained_captured: false,
        foreign: Vec::new(),
    };
    let guide_path = repo_root
        .join(".ddl")
        .join("agents")
        .join(format!("{tool}.md"));
    if let Ok(text) = std::fs::read_to_string(&guide_path)
        && let Some(p) = crate::agent_docs::parse_guide_provenance(&text)
        && p.source != crate::agent_docs::GuideSource::AgentsDoc.as_str()
    {
        removal.retained_captured = true;
    }
    if crate::agent_docs::remove_guide_stub(repo_root, tool)? {
        removal.removed.push(guide_path);
    }
    if let Some(home) = dirs::home_dir() {
        let installer = genesis::aix::InstallIdentity::new("ddl", crate::VERSION);
        let mut skill_dirs: Vec<std::path::PathBuf> = genesis::aix::AGENT_DIRS
            .iter()
            .map(|dir| home.join(dir).join("skills"))
            .collect();
        // The shared fallback, even when an agent dir exists (discovery
        // only reports one side; removal probes both).
        skill_dirs.push(home.join(".agents").join("skills"));
        for dir in skill_dirs {
            let path = dir.join(format!("{tool}-guide.md"));
            match genesis::aix::remove(&path, &installer, tool, dry_run) {
                genesis::aix::RemoveOutcome::Removed { .. } => removal.removed.push(path),
                genesis::aix::RemoveOutcome::Foreign { .. } => removal.foreign.push(path),
                genesis::aix::RemoveOutcome::Missing { .. } => {}
            }
        }
    }
    Ok(removal)
}

/// `ddl agents remove [--tool]` (spec § Guide Stub Removal): remove only
/// ddl-installed stubs and list every outcome.
fn cmd_agents_remove(args: &crate::cli::Args, tool_filter: Option<&str>) -> Result<()> {
    if let Some(name) = tool_filter
        && crate::platform::find_tool(name).is_none()
    {
        return Err(DdlError::Other(format!(
            "Unknown tool '{name}' — registry names only (see `ddl catalog`)"
        )));
    }
    let repo_root = crate::installer::repo_root();
    let mut removed: Vec<String> = Vec::new();
    let mut retained: Vec<String> = Vec::new();
    let mut foreign: Vec<String> = Vec::new();
    for tool in crate::platform::MANAGED_TOOLS {
        if let Some(name) = tool_filter
            && tool.name != name
        {
            continue;
        }
        let removal = remove_tool_stubs(&repo_root, tool.name, false)?;
        for path in &removal.removed {
            if !args.is_quiet() {
                println!("  ✓ agents: removed {}", path.display());
            }
            removed.push(path.display().to_string());
        }
        if removal.retained_captured {
            if !args.is_quiet() {
                println!(
                    "  ℹ agents: {0}: captured guide .ddl/agents/{0}.md retained (no live \
                     source to re-derive it)",
                    tool.name
                );
            }
            retained.push(tool.name.to_string());
        }
        for path in &removal.foreign {
            if !args.is_quiet() {
                println!(
                    "  ⚠ agents: {} is not ddl's — left in place",
                    path.display()
                );
            }
            foreign.push(path.display().to_string());
        }
    }
    if args.is_json() {
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            serde_json::json!({
                "removed": removed,
                "retainedCaptured": retained,
                "foreign": foreign,
            }),
            vec![],
            vec![],
        )?;
        println!("{json_str}");
    } else if removed.is_empty() && retained.is_empty() && foreign.is_empty() && !args.is_quiet() {
        println!("  ℹ agents: no ddl-installed stubs found");
    }
    Ok(())
}

/// `ddl agents sync`: re-home foreign managed blocks into guides, or —
/// under `--global` — install `<tool>-guide` skill stubs machine-wide.
fn cmd_agents_sync(
    args: &crate::cli::Args,
    global: bool,
    force: bool,
    dry_run: bool,
) -> Result<()> {
    if global {
        return cmd_agents_sync_global(args, force, dry_run);
    }
    let repo_root = crate::installer::repo_root();
    let report = crate::agent_docs::sync_agents(&repo_root)?;
    if args.is_json() {
        let data = serde_json::json!({
            "rehomed": report.rehomed,
            "conflicted": report.conflicted,
            "captured": report.captured,
            "modified": report.modified,
            "claudeReduced": report.claude_reduced,
            "uniqueProseHeadings": report.unique_prose_headings,
        });
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        return Ok(());
    }
    if report.claude_reduced {
        println!("  ✓ agents: CLAUDE.md reduced to @AGENTS.md");
    }
    for heading in &report.unique_prose_headings {
        println!(
            "  ⚠ agents: CLAUDE.md holds prose absent from AGENTS.md ({heading}) — left \
             unchanged; move the section into AGENTS.md to allow the @AGENTS.md import"
        );
    }
    if report.rehomed.is_empty()
        && report.conflicted.is_empty()
        && report.captured.is_empty()
        && !report.claude_reduced
        && report.unique_prose_headings.is_empty()
    {
        println!("  ✓ agents: nothing to re-home");
        return Ok(());
    }
    for tool in &report.rehomed {
        println!("  ✓ agents: {tool} block re-homed into .ddl/agents/{tool}.md");
    }
    for tool in &report.agents_doc {
        println!(
            "  ✓ agents: {tool} guide refreshed from `{tool} agents-doc` — stub written; \
             always-on lines re-homed into the root block"
        );
    }
    for tool in &report.captured {
        if report.rehomed.iter().any(|t| t == tool) {
            continue;
        }
        println!(
            "  ℹ agents: {tool} block captured into .ddl/agents/{tool}.md (stays in the root — \
             no always-on source)"
        );
    }
    for tool in &report.conflicted {
        println!(
            "  ⚠ agents: conflicting {tool} variants stay in place — every variant is listed in \
             .ddl/agents/{tool}.conflict.md"
        );
    }
    for file in &report.modified {
        println!("  ℹ agents: {file} updated — left in the working tree, no commit created");
    }
    Ok(())
}

/// `ddl agents sync --global` (spec § Global Skill Stubs): install one
/// `<tool>-guide` stub per managed tool with an `agents-doc` guide into
/// each agent skill directory discovered on the machine, via the genesis
/// stub helper (ownership stamps, collision policy). The stub's content
/// sha is the footer sha of the guide body — the resolved tool's
/// `agents-doc` output is run once, hashed, and discarded.
fn cmd_agents_sync_global(args: &crate::cli::Args, force: bool, dry_run: bool) -> Result<()> {
    // DDL-uu8 (SEC-04): the global scope writes to shared agent skill
    // directories, so it requires explicit authorization — unless this is
    // a dry run, which writes nothing anywhere.
    if !dry_run {
        crate::installer::authorize_scope(crate::installer::ExecutionScope::GlobalSkill)?;
    }
    let repo_root = crate::installer::repo_root();
    let home = dirs::home_dir().ok_or_else(|| {
        DdlError::Other("no home directory — cannot discover agent skill directories".to_string())
    })?;
    let targets = genesis::aix::discover(None, &home, genesis::aix::Scope::Machine);
    let installer = genesis::aix::InstallIdentity::new("ddl", crate::VERSION);
    let mut installed: Vec<serde_json::Value> = Vec::new();
    let mut skipped: Vec<serde_json::Value> = Vec::new();
    for tool in crate::platform::MANAGED_TOOLS {
        let guide_path = repo_root
            .join(".ddl")
            .join("agents")
            .join(format!("{}.md", tool.name));
        let agents_doc_guide = std::fs::read_to_string(&guide_path)
            .ok()
            .and_then(|text| crate::agent_docs::parse_guide_provenance(&text))
            .is_some_and(|p| p.source == crate::agent_docs::GuideSource::AgentsDoc.as_str());
        if !agents_doc_guide {
            skipped.push(serde_json::json!({
                "tool": tool.name,
                "reason": "no agents-doc guide",
            }));
            continue;
        }
        let binary = resolve_tool_binary(tool);
        let run_tool = |arg: &str| -> Option<String> {
            let mut cmd = match binary.as_deref() {
                Some(bin) => std::process::Command::new(bin),
                None => std::process::Command::new(
                    crate::platform::invocation_name(tool.name).into_owned(),
                ),
            };
            let out = cmd.arg(arg).output().ok()?;
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        };
        let Some(doc) = run_tool("agents-doc") else {
            skipped.push(serde_json::json!({
                "tool": tool.name,
                "reason": "tool binary not runnable",
            }));
            if !args.is_quiet() {
                println!(
                    "  ⚠ agents: {}: binary not runnable — no global stub written",
                    tool.name
                );
            }
            continue;
        };
        // The same hash the provenance footer stamps (design D2).
        let sha = format!("{:x}", Sha256::digest(doc.as_bytes()));
        let version = run_tool("--version").unwrap_or_default();
        let params = genesis::aix::StubParams {
            tool: tool.name.to_string(),
            skill: format!("{}-guide", tool.name),
            guide_command: format!("{} agents-doc", crate::platform::invocation_name(tool.name)),
            version,
            content_sha256: sha,
            installer: installer.clone(),
        };
        for dir in &targets {
            match genesis::aix::install(&params, dir, dry_run, force) {
                Ok(outcome) => {
                    if !args.is_quiet() {
                        let verb = if outcome.dry_run {
                            "would install"
                        } else if outcome.replaced {
                            "replaced"
                        } else {
                            "installed"
                        };
                        println!(
                            "  ✓ agents: {verb} {}-guide at {}",
                            tool.name,
                            outcome.path.display()
                        );
                    }
                    installed.push(serde_json::json!({
                        "tool": tool.name,
                        "path": outcome.path.display().to_string(),
                        "replaced": outcome.replaced,
                        "dryRun": outcome.dry_run,
                    }));
                }
                Err(genesis::aix::StubError::Foreign { path, .. }) => {
                    if !args.is_quiet() {
                        println!(
                            "  ⚠ agents: {} is not ddl's — skipped (use --force to replace)",
                            path.display()
                        );
                    }
                    skipped.push(serde_json::json!({
                        "tool": tool.name,
                        "reason": "foreign same-name file",
                        "path": path.display().to_string(),
                    }));
                }
                Err(e) => {
                    if !args.is_quiet() {
                        println!("  ⚠ agents: {}: {e}", tool.name);
                    }
                    skipped.push(serde_json::json!({
                        "tool": tool.name,
                        "reason": e.to_string(),
                    }));
                }
            }
        }
    }
    if args.is_json() {
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            serde_json::json!({
                "scope": "global",
                "dryRun": dry_run,
                "installed": installed,
                "skipped": skipped,
            }),
            vec![],
            vec![],
        )?;
        println!("{json_str}");
    }
    Ok(())
}
