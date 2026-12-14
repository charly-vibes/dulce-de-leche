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

/// Dispatch `ddl agents <subcommand>`.
pub fn cmd_agents(cmd: &crate::cli::AgentsCmd, args: &crate::cli::Args) -> Result<()> {
    match cmd {
        crate::cli::AgentsCmd::Sync => cmd_agents_sync(args),
    }
}

/// `ddl agents sync`: re-home foreign managed blocks into guides.
fn cmd_agents_sync(args: &crate::cli::Args) -> Result<()> {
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
