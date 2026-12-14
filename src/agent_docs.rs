//! Root AGENTS.md instruction-block renderer (DDL-5e98.2.1).
//!
//! Purpose: hold every rule that must apply every session in ONE
//! ddl-managed block of at most 4 KB, instead of the three blocks ddl
//! wrote before (`DDL`, `SESSION-PROTOCOL`, `BEADS-SEMANTICS`).
//!
//! Responsibilities: merge the always-on ddl rules (orientation, tracker,
//! quality gate, beads storage semantics, session-close ritual verbatim)
//! with each re-homed tool's always-on lines and the guide index; enforce
//! the 4 KB budget at render time, naming each section's size and writing
//! nothing on failure; remove the former blocks on render; keep prose
//! outside managed blocks byte-identical; stay idempotent.
//!
//! Rationale: agents read the root instructions every session, so the
//! block must stay small enough to read whole (design.md D1, D4 of
//! `add-progressive-agent-docs`). Budget enforcement at render time stops
//! the block from regrowing; the per-section report tells the owning tool
//! which `always` section to trim.
//!
//! DDL-5e98.2.2 adds the per-tool guide layer: `.ddl/agents/<tool>.md`
//! generated from `<tool> agents-doc` or, for tools without that contract,
//! from the captured managed block, each ending in a provenance footer
//! (generator, tool version, source, content sha); the root index lists
//! exactly the guides present with their read-when triggers (declared
//! `trigger:` line, else the registry default); a guide whose footer
//! version differs from the environment's resolved version is stale and
//! regenerated on the next sync.
//!
//! DDL-5e98.2.3 adds the always-on sources (spec § Always-On Sources): a
//! guide from `agents-doc` may carry one `<!-- always -->` section, and
//! for tools ddl cannot change the registry owns the lines instead; the
//! section is rendered verbatim under the tool's name in the root block,
//! while a tool with neither source keeps its block in the root.

use std::fmt;

use sha2::{Digest, Sha256};

/// START marker of the merged ddl-managed block. Reuses the `DDL` block
/// name so existing checkers keyed on [`crate::DDL_AGENTS_MARKER`] keep
/// matching; the block's CONTENT is the merge of all three former blocks.
pub use crate::DDL_AGENTS_MARKER as DDL_BLOCK_START_MARKER;

/// END marker of the merged ddl-managed block.
pub const DDL_BLOCK_END_MARKER: &str = "<!-- DDL:END -->";

/// START marker of the former session-close protocol block, removed on
/// render.
pub use crate::SESSION_PROTOCOL_MARKER as SESSION_PROTOCOL_START_MARKER;

/// END marker of the former session-close protocol block, removed on render.
pub const SESSION_PROTOCOL_END_MARKER: &str = "<!-- SESSION-PROTOCOL:END -->";

/// START marker of the former beads-semantics block, removed on render.
pub const BEADS_SEMANTICS_START_MARKER: &str = "<!-- BEADS-SEMANTICS:START -->";

/// END marker of the former beads-semantics block, removed on render.
pub const BEADS_SEMANTICS_END_MARKER: &str = "<!-- BEADS-SEMANTICS:END -->";

/// The root block's size budget in bytes (design.md D4).
pub const BUDGET_BYTES: usize = 4096;

/// START marker of the `always` section an `agents-doc` output may carry
/// (design D2 of add-progressive-agent-docs): at most one per output.
pub const ALWAYS_SECTION_START_MARKER: &str = "<!-- always -->";

/// END marker of the `always` section.
pub const ALWAYS_SECTION_END_MARKER: &str = "<!-- /always -->";

/// The text between the always markers, verbatim; `None` when the output
/// has no complete always section.
fn extract_always_section(output: &str) -> Option<String> {
    let start = output.find(ALWAYS_SECTION_START_MARKER)? + ALWAYS_SECTION_START_MARKER.len();
    let end = start + output[start..].find(ALWAYS_SECTION_END_MARKER)?;
    let body = output[start..end].trim();
    Some(body.to_string()).filter(|b| !b.is_empty())
}

/// The root block's always-on section for `tool` (spec § Always-On
/// Sources): the `always` section of its `agents-doc` guide when the tool
/// declares one, else the lines ddl's registry owns for it. `None` when
/// the tool has neither source — its managed block then stays in the root
/// (informational, doctor reports it).
pub fn always_section(tool: &str, guide: Option<&Guide>) -> Option<ToolSection> {
    if let Some(body) = guide.and_then(|g| g.always.as_deref()) {
        return Some(ToolSection {
            tool: tool.to_string(),
            body: body.to_string(),
        });
    }
    let body = crate::platform::find_tool(tool)?.always.trim();
    if body.is_empty() {
        return None;
    }
    Some(ToolSection {
        tool: tool.to_string(),
        body: body.to_string(),
    })
}

/// One tool's always-on lines, rendered verbatim under a `## {tool}`
/// heading (design.md D1: ddl never rewrites what a tool says about
/// itself).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSection {
    /// Tool name used as the section heading.
    pub tool: String,
    /// The tool's always-on lines, copied verbatim.
    pub body: String,
}

/// One section's contribution to the budget, named for the failure report
/// so the owning tool knows what to trim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionSize {
    /// Section name (`ddl rules`, a tool name, or `index`).
    pub name: String,
    /// Section size in bytes.
    pub bytes: usize,
}

/// The rendered block exceeded [`BUDGET_BYTES`]. Carries every section's
/// size so the owning tool can trim its `always` section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetExceeded {
    /// Rendered block size in bytes.
    pub total: usize,
    /// Per-section sizes, in render order.
    pub sections: Vec<SectionSize>,
}

impl fmt::Display for BudgetExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "rendered ddl block is {} bytes, over the {} budget; sections: ",
            self.total, BUDGET_BYTES
        )?;
        let list: Vec<String> = self
            .sections
            .iter()
            .map(|s| format!("{} {} bytes", s.name, s.bytes))
            .collect();
        write!(f, "{}", list.join(", "))
    }
}

impl std::error::Error for BudgetExceeded {}

/// Body text of a genesis::aix managed block: everything between the
/// START marker's `-->` and the END marker, trimmed of the surrounding
/// blank lines.
fn block_body(block: &str) -> &str {
    let Some((_, rest)) = block.split_once("-->\n") else {
        return block;
    };
    match rest.rsplit_once("<!-- ") {
        Some((body, _)) => body.trim(),
        None => rest.trim(),
    }
}

/// The always-on ddl rules section: orientation and command list, beads
/// storage semantics, and the session-close ritual verbatim. Reuses the
/// existing block generators so the merged block can never drift from the
/// text the other writers (gates wiring, doctor checks) know.
pub fn ddl_rules_section() -> String {
    [
        block_body(&crate::agents_block()),
        block_body(&crate::installer::beads_semantics_block()),
        block_body(&crate::session_protocol_block()),
    ]
    .join("\n\n")
}

/// The guide-index section: one read-when trigger line per guide in
/// `.ddl/agents/` (design.md D1). Empty when there are no guides.
pub fn guide_index_section(index: &[String]) -> String {
    if index.is_empty() {
        return String::new();
    }
    let mut text = String::from("## Guides\n\nRead a guide when its trigger applies:\n\n");
    for line in index {
        text.push_str("- ");
        text.push_str(line.trim());
        text.push('\n');
    }
    text
}

/// Merge the always-on sections into the block body: ddl rules, each
/// tool's always-on lines under its name, then the guide index.
pub fn merged_block_body(tool_sections: &[ToolSection], index: &[String]) -> String {
    let mut parts = vec![ddl_rules_section()];
    parts.extend(
        tool_sections
            .iter()
            .map(|t| format!("## {}\n\n{}", t.tool, t.body.trim())),
    );
    let index_section = guide_index_section(index);
    if !index_section.is_empty() {
        parts.push(index_section);
    }
    parts.join("\n\n")
}

/// Section names and sizes in render order, for the budget report.
fn section_sizes(tool_sections: &[ToolSection], index: &[String]) -> Vec<SectionSize> {
    let mut sizes = vec![SectionSize {
        name: "ddl rules".to_string(),
        bytes: ddl_rules_section().len(),
    }];
    sizes.extend(tool_sections.iter().map(|t| SectionSize {
        bytes: format!("## {}\n\n{}", t.tool, t.body.trim()).len(),
        name: t.tool.clone(),
    }));
    let index_section = guide_index_section(index);
    if !index_section.is_empty() {
        sizes.push(SectionSize {
            name: "index".to_string(),
            bytes: index_section.len(),
        });
    }
    sizes
}

/// Render the merged ddl-managed block (markers included). Fails with
/// per-section sizes when the block would exceed [`BUDGET_BYTES`]; nothing
/// is written by any caller on `Err`.
pub fn render_ddl_block(
    tool_sections: &[ToolSection],
    index: &[String],
) -> Result<String, BudgetExceeded> {
    let body = merged_block_body(tool_sections, index);
    let block = format!(
        "{}\n{}\n{}",
        DDL_BLOCK_START_MARKER, body, DDL_BLOCK_END_MARKER
    );
    if block.len() > BUDGET_BYTES {
        return Err(BudgetExceeded {
            total: block.len(),
            sections: section_sizes(tool_sections, index),
        });
    }
    Ok(block)
}

/// Remove every span delimited by the given markers from `text`. Text
/// outside the spans — including owner prose and other tools' blocks — is
/// copied through unchanged.
pub fn remove_block_spans(text: &str, start_marker: &str, end_marker: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(start_marker) {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        match after.find(end_marker) {
            Some(j) => rest = &after[j + end_marker.len()..],
            None => {
                // Unterminated block: leave it alone rather than swallow
                // the rest of the file.
                out.push_str(after);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The prose outside all managed blocks ddl knows, for the
/// byte-identical-preservation contract: the three former ddl blocks and
/// the merged block are stripped; other tools' blocks and owner prose stay.
pub fn prose_outside_blocks(text: &str) -> String {
    let text = remove_block_spans(text, DDL_BLOCK_START_MARKER, DDL_BLOCK_END_MARKER);
    let text = remove_block_spans(
        &text,
        SESSION_PROTOCOL_START_MARKER,
        SESSION_PROTOCOL_END_MARKER,
    );
    let text = remove_block_spans(
        &text,
        BEADS_SEMANTICS_START_MARKER,
        BEADS_SEMANTICS_END_MARKER,
    );
    text.trim_end_matches('\n').to_string()
}

/// Render the root AGENTS.md text: remove the former `SESSION-PROTOCOL`,
/// `BEADS-SEMANTICS` and `DDL` blocks, then append the merged
/// ddl-managed block. Fails with [`BudgetExceeded`] before anything is
/// written when the merged block exceeds [`BUDGET_BYTES`].
pub fn render_root_agents_md(
    existing: Option<&str>,
    tool_sections: &[ToolSection],
    index: &[String],
) -> Result<String, BudgetExceeded> {
    let text = existing.unwrap_or("");
    let text = remove_block_spans(
        text,
        SESSION_PROTOCOL_START_MARKER,
        SESSION_PROTOCOL_END_MARKER,
    );
    let text = remove_block_spans(
        &text,
        BEADS_SEMANTICS_START_MARKER,
        BEADS_SEMANTICS_END_MARKER,
    );
    let text = remove_block_spans(&text, DDL_BLOCK_START_MARKER, DDL_BLOCK_END_MARKER);
    let block = render_ddl_block(tool_sections, index)?;
    let mut out = text.trim_end_matches('\n').to_string();
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&block);
    out.push('\n');
    Ok(out)
}

/// Render the merged block and write it to `path` (the root `AGENTS.md`).
/// Returns `Ok(false)` when the file is already byte-identical
/// (idempotent). Renders BEFORE writing: an over-budget render returns
/// `Err` and leaves the file untouched.
pub fn write_root_agents_md(
    path: &std::path::Path,
    tool_sections: &[ToolSection],
    index: &[String],
) -> Result<bool, crate::error::DdlError> {
    let existing = path
        .exists()
        .then(|| std::fs::read_to_string(path))
        .transpose()
        .map_err(crate::error::DdlError::Io)?;
    let rendered = render_root_agents_md(existing.as_deref(), tool_sections, index)
        .map_err(|e| crate::error::DdlError::Other(e.to_string()))?;
    if existing.as_deref() == Some(rendered.as_str()) {
        return Ok(false);
    }
    std::fs::write(path, rendered).map_err(crate::error::DdlError::Io)?;
    Ok(true)
}

/// Where a guide's content came from (spec § Tool Guides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideSource {
    /// The tool printed its own guide via `<tool> agents-doc` (design D2).
    AgentsDoc,
    /// ddl captured the managed block the tool's init wrote (design D2
    /// fallback, for tools without the contract).
    Captured,
}

impl GuideSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AgentsDoc => "agents-doc",
            Self::Captured => "captured",
        }
    }
}

/// Separator between a guide's body and its provenance footer.
pub const GUIDE_FOOTER_SEPARATOR: &str = "---";
/// Provenance footer's generator line value.
pub const GUIDE_GENERATOR: &str = "ddl agents sync";

/// One per-tool guide: the tool's instructions plus the provenance ddl
/// needs to regenerate it when the locked version changes (spec § Tool
/// Guides, § Guide Index).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guide {
    /// Tool name; the file is `<tool>.md` under `.ddl/agents/`.
    pub tool: String,
    /// The guide body: the tool's instructions verbatim (ddl never rewrites
    /// tool text). For `agents-doc` guides this is the command's output
    /// including its declared `trigger:` first line, when present.
    pub body: String,
    /// The tool's declared read-when trigger (`trigger:` line). `None` for
    /// captured guides, which fall back to the registry default.
    pub trigger: Option<String>,
    /// The tool's own always-on lines (DDL-5e98.2.3): the verbatim content
    /// of the guide's `<!-- always -->` section, when it declares one.
    /// `None` for captured guides and for outputs without the section.
    pub always: Option<String>,
    /// The tool version the guide was generated from, when known.
    pub version: Option<String>,
    pub source: GuideSource,
}

impl Guide {
    /// Build a guide from `<tool> agents-doc` stdout. A leading
    /// `trigger: <text>` line becomes the index trigger; the guide body is
    /// the tool's output verbatim — ddl never rewrites tool text (design
    /// D1), so the declared trigger line stays in the guide too.
    pub fn from_agents_doc(tool: &str, output: &str, version: &str) -> Self {
        let trigger = output
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("trigger: "))
            .map(|t| t.trim().to_string());
        Self {
            tool: tool.to_string(),
            body: output.trim().to_string(),
            trigger,
            always: extract_always_section(output),
            version: Some(version.to_string()),
            source: GuideSource::AgentsDoc,
        }
    }

    /// Build a guide from a captured managed block (the D2 fallback).
    pub fn from_captured(tool: &str, block_body: &str, version: Option<&str>) -> Self {
        Self {
            tool: tool.to_string(),
            body: block_body.trim().to_string(),
            trigger: None,
            always: None,
            version: version.map(str::to_string),
            source: GuideSource::Captured,
        }
    }

    /// The index line for this guide: `<trigger> — .ddl/agents/<tool>.md`.
    /// The trigger is the tool's declared line, else the registry default
    /// for that tool (spec § Trigger source).
    pub fn index_line(&self) -> String {
        let trigger = self.trigger.clone().unwrap_or_else(|| {
            crate::platform::find_tool(&self.tool)
                .map(|t| t.trigger.to_string())
                .unwrap_or_else(|| format!("Read when working with {}.", self.tool))
        });
        format!("{trigger} — .ddl/agents/{}.md", self.tool)
    }
}

/// Parse a written guide's provenance footer: tool, version, source and
/// content sha. `None` when the text has no footer (not a ddl guide).
pub fn parse_guide_provenance(text: &str) -> Option<GuideProvenance> {
    let start = text.find(GUIDE_FOOTER_START_MARKER)?;
    let footer = &text[start..];
    let mut provenance = GuideProvenance {
        tool: String::new(),
        version: None,
        source: String::new(),
        sha: String::new(),
    };
    for line in footer.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim_start_matches("* ").trim() {
            "tool" => provenance.tool = value.trim().to_string(),
            "version" => provenance.version = Some(value.trim().to_string()),
            "source" => provenance.source = value.trim().to_string(),
            "sha" => provenance.sha = value.trim().to_string(),
            _ => {}
        }
    }
    Some(provenance)
}

/// Provenance parsed back from a written guide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideProvenance {
    pub tool: String,
    pub version: Option<String>,
    /// `agents-doc` or `captured`.
    pub source: String,
    /// sha256 hex of the guide body the footer covers.
    pub sha: String,
}

const GUIDE_FOOTER_START_MARKER: &str = "<!-- ddl-guide-provenance";

/// sha256 hex of `text`, the guide body the footer's `sha` covers.
fn content_sha(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Render a guide's markdown: the body, then the provenance footer naming
/// generator, tool version, source and content sha (spec § Tool Guides).
pub fn render_guide_md(guide: &Guide) -> String {
    let mut text = format!("{}\n\n{}\n\n", guide.body.trim(), GUIDE_FOOTER_SEPARATOR);
    text.push_str("<!-- ddl-guide-provenance\n");
    text.push_str(&format!("generator={GUIDE_GENERATOR}\n"));
    text.push_str(&format!("tool={}\n", guide.tool));
    if let Some(version) = &guide.version {
        text.push_str(&format!("version={version}\n"));
    }
    text.push_str(&format!("source={}\n", guide.source.as_str()));
    text.push_str(&format!("sha={}\n", content_sha(guide.body.trim())));
    text.push_str("-->\n");
    text
}

/// Write the guide to `<agents_dir>/<tool>.md`, creating the directory.
/// Returns the written path.
pub fn write_guide(
    agents_dir: &std::path::Path,
    guide: &Guide,
) -> std::io::Result<std::path::PathBuf> {
    std::fs::create_dir_all(agents_dir)?;
    let path = agents_dir.join(format!("{}.md", guide.tool));
    std::fs::write(&path, render_guide_md(guide))?;
    Ok(path)
}

/// Read every guide present in `agents_dir`, parsed back into [`Guide`]s
/// (trigger from the body's `trigger:` line, provenance from the footer).
/// Guides are returned sorted by tool name so the index is stable.
pub fn read_guides(agents_dir: &std::path::Path) -> Vec<Guide> {
    let Ok(entries) = std::fs::read_dir(agents_dir) else {
        return Vec::new();
    };
    let mut guides: Vec<Guide> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|x| x != "md") {
            continue;
        }
        let Some(tool) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        // `<tool>.conflict.md` and friends are not guides; skip them.
        if tool.contains('.') {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(provenance) = parse_guide_provenance(&text) else {
            continue;
        };
        let source = match provenance.source.as_str() {
            "agents-doc" => GuideSource::AgentsDoc,
            _ => GuideSource::Captured,
        };
        let trigger = text
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("trigger: "))
            .map(|t| t.trim().to_string());
        guides.push(Guide {
            tool: tool.to_string(),
            body: guide_body(&text).to_string(),
            trigger,
            always: extract_always_section(&text),
            version: provenance.version,
            source,
        });
    }
    guides.sort_by(|a, b| a.tool.cmp(&b.tool));
    guides
}

/// A written guide's body: everything before the footer separator.
fn guide_body(text: &str) -> &str {
    match text.find(GUIDE_FOOTER_SEPARATOR) {
        Some(i) => text[..i].trim_end(),
        None => text,
    }
}

/// One index line per guide, in [`read_guides`] order (spec § Guide Index:
/// exactly the guides present).
pub fn index_lines(guides: &[Guide]) -> Vec<String> {
    guides.iter().map(Guide::index_line).collect()
}

/// Is a written guide stale — its footer version differing from the
/// environment's resolved version? This is the regeneration trigger of
/// spec § Version change refreshes guide: the next sync regenerates the
/// guide when this returns true. A guide without a version footer cannot
/// be version-checked and is never stale.
pub fn guide_is_stale(guide_text: &str, resolved_version: &str) -> bool {
    match parse_guide_provenance(guide_text) {
        Some(p) => p.version.as_deref().map(|v| v != resolved_version) == Some(true),
        None => false,
    }
}
