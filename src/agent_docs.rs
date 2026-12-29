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
//!
//! DDL-5e98.2.4 adds block re-homing (spec § Block Re-homing): `sync_agents`
//! moves each foreign managed block in root `AGENTS.md` or `CLAUDE.md` into
//! its tool's guide when the tool has an always-on source — identical
//! duplicates collapse into ONE guide, conflicting duplicates stay in place
//! with every variant in `<tool>.conflict.md`, nested marker wrappers move
//! as one unit — and re-renders the root block with the guide index. Every
//! file content is computed before anything is written; no commit is
//! created (the diff stays in the working tree for review).
//!
//! DDL-5e98.2.6 turns `agents-doc` guides into stubs (spec § Guide Stub
//! Form, design D2/D3/D7): a guide whose source is the tool's own
//! `agents-doc` print contract holds pointer prose naming `<tool>
//! agents-doc` plus the provenance footer stamp — never the full body,
//! which lives in the pinned binary and is re-hashed for currency (spec §
//! Guide Stub Currency). Captured guides keep full committed content,
//! byte-identical to the pre-stub renderer. [`guide_status`] is the one
//! currency enforcement point (`ddl agents status` and doctor);
//! [`remove_guide_stub`] is the ownership-bound removal core `ddl agents
//! remove` and `ddl gc` call.
//!
//! DDL-5e98.2.5 makes `CLAUDE.md` an import, never a copy (design D5):
//! when its managed blocks and prose are all already in `AGENTS.md`, sync
//! reduces the file to exactly `@AGENTS.md`; unique prose blocks the
//! rewrite and its differing section headings are reported.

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

/// The tool's own guide via its `agents-doc` contract (spec § The
/// agents-doc contract): run the resolved binary's `agents-doc` and build
/// the guide from stdout. `None` when the binary is unresolvable, the
// Test seam: `true` forces the capture fallback regardless of the
// machine's installed binaries (which now implement the contract, making
// "no always-on source" scenarios unreachable otherwise). Thread-local —
// parallel tests isolate. Set it via `disable_live_agentsdoc_for_test`.
thread_local! {
    static LIVE_AGENTSDOC_DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test-only: force [`sync_agents`] onto the capture-fallback path for the
/// calling thread, so capture-path tests stay deterministic on machines
/// with contract-implementing binaries installed. Hidden from the public
/// API surface.
#[doc(hidden)]
pub fn disable_live_agentsdoc_for_test() {
    LIVE_AGENTSDOC_DISABLED.with(|cell| cell.set(true));
}

/// The tool's own guide via its `agents-doc` contract (spec § The
/// agents-doc contract): run the resolved binary's `agents-doc` and build
/// the guide from stdout. `None` when the binary is unresolvable, the
/// command fails, or prints nothing — the caller falls back to the
/// captured-guide path.
fn live_agents_doc_guide(tool: &str) -> Option<Guide> {
    if LIVE_AGENTSDOC_DISABLED.with(std::cell::Cell::get) {
        return None;
    }
    let registry_tool = crate::platform::find_tool(tool)?;
    let binary = crate::commands::agents::resolve_tool_binary(registry_tool)?;
    let mut cmd = tool_cmd(Some(&binary), tool);
    cmd.arg("agents-doc");
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let version = resolved_version(Some(&binary), tool).unwrap_or_default();
    Some(Guide::from_agents_doc(tool, text, &version))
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

/// Merge the always-on sections into the block body, relocation-aware:
/// ddl rules, each tool's always-on lines under its name, then the guide
/// index. With `relocated` the session-close ritual and bd's registry
/// always lines render the `.ddl/beads/` export path with no forced add
/// (task 6.2); `false` keeps the legacy text byte-identical.
pub fn merged_block_body_relocated(
    tool_sections: &[ToolSection],
    index: &[String],
    relocated: bool,
) -> String {
    let mut body = merged_block_body(tool_sections, index);
    if relocated {
        body = body
            .replace(
                crate::LEGACY_BD_EXPORT_LINE,
                crate::RELOCATED_BD_EXPORT_LINE,
            )
            // The beads storage-semantics line and bd's registry `always`
            // line name the legacy export path; relocated state serves the
            // tracker from `.ddl/beads/issues.jsonl` (DDL-3jm9 relocation).
            .replace(
                "`.beads/issues.jsonl` is the committed export",
                "`.ddl/beads/issues.jsonl` is the committed export",
            )
            // The legacy step-4 rationale names the global ignore that
            // forced the add; the relocated state has neither.
            .replace(
                "4. Export the tracker (git is the sync mechanism; the global gitignore\n   \
                 excludes `.beads/`, hence the forced add):",
                "4. Export the tracker (git is the sync mechanism; bd lives under\n   \
                 `.ddl/beads/`, which no global gitignore excludes):",
            );
    }
    body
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

/// Render the merged ddl-managed block (markers included),
/// relocation-aware: see [`merged_block_body_relocated`] for the
/// `relocated` contract. Fails with per-section sizes when the block would
/// exceed [`BUDGET_BYTES`]; nothing is written by any caller on `Err`.
pub fn render_ddl_block_relocated(
    tool_sections: &[ToolSection],
    index: &[String],
    relocated: bool,
) -> Result<String, BudgetExceeded> {
    let body = merged_block_body_relocated(tool_sections, index, relocated);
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

/// Render the merged ddl-managed block (markers included) with the legacy
/// ritual text — byte-identical to pre-relocation releases. The
/// relocation-aware render lives in [`render_ddl_block_relocated`].
pub fn render_ddl_block(
    tool_sections: &[ToolSection],
    index: &[String],
) -> Result<String, BudgetExceeded> {
    render_ddl_block_relocated(tool_sections, index, false)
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
pub fn render_root_agents_md_relocated(
    existing: Option<&str>,
    tool_sections: &[ToolSection],
    index: &[String],
    relocated: bool,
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
    let block = render_ddl_block_relocated(tool_sections, index, relocated)?;
    let mut out = text.trim_end_matches('\n').to_string();
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&block);
    out.push('\n');
    Ok(out)
}

/// Render the root AGENTS.md with the merged block's legacy ritual text
/// (see [`render_root_agents_md_relocated`] for the relocation-aware
/// variant).
pub fn render_root_agents_md(
    existing: Option<&str>,
    tool_sections: &[ToolSection],
    index: &[String],
) -> Result<String, BudgetExceeded> {
    render_root_agents_md_relocated(existing, tool_sections, index, false)
}

/// Render the merged block and write it to `path` (the root `AGENTS.md`).
/// Returns `Ok(false)` when the file is already byte-identical
/// (idempotent). Renders BEFORE writing: an over-budget render returns
/// `Err` and leaves the file untouched. The ritual text follows the
/// repository's relocation state (task 6.2): `.ddl/beads/` present renders
/// the relocated session-close ritual.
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
    let relocated = crate::bd_relocated(path.parent().unwrap_or(std::path::Path::new(".")));
    let rendered =
        render_root_agents_md_relocated(existing.as_deref(), tool_sections, index, relocated)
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

/// Pointer prose of an `agents-doc` stub: names the exact command that
/// prints the full guide (spec § Guide Stub Form).
fn stub_pointer_prose(tool: &str) -> String {
    format!(
        "This guide is a stub: the full guide lives in the tool. Run `{tool} agents-doc` to \
         print it."
    )
}

/// Render a guide's markdown. For source `captured` this is the body then
/// the provenance footer (spec § Tool Guides) — byte-identical to the
/// pre-stub renderer. For source `agents-doc` the guide is a stub (spec §
/// Guide Stub Form): the declared trigger line, the pointer prose naming
/// `<tool> agents-doc`, the `always` section re-wrapped in its markers so
/// a later sync can still re-render it into the root block, and the
/// footer — whose `sha` stays the content sha256 of that version's FULL
/// `agents-doc` output (design D2), not of the stub itself.
pub fn render_guide_md(guide: &Guide) -> String {
    let mut text = String::new();
    match guide.source {
        GuideSource::AgentsDoc => {
            if let Some(trigger) = &guide.trigger {
                text.push_str(&format!("trigger: {trigger}"));
                text.push_str("\n\n");
            }
            text.push_str(&stub_pointer_prose(&guide.tool));
            text.push('\n');
            if let Some(always) = &guide.always {
                text.push_str(&format!(
                    "\n{}\n{}\n{}\n",
                    ALWAYS_SECTION_START_MARKER, always, ALWAYS_SECTION_END_MARKER
                ));
            }
        }
        GuideSource::Captured => {
            text.push_str(&format!(
                "{}\n\n{}\n\n",
                guide.body.trim(),
                GUIDE_FOOTER_SEPARATOR
            ));
        }
    }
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
// ── Stub currency and removal (DDL-5e98.2.6, spec § Guide Stub Currency
// and § Guide Stub Removal) ────────────────────────────────────────────

/// Currency verdict for one tool's guide (spec § Guide Stub Currency).
/// `NotInstalled` stands in for a currency verdict when the resolved
/// binary cannot be run — no fix hint may then require the binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideVerdict {
    /// The stub's stamped sha matches the resolved tool's `agents-doc` hash.
    Current,
    /// The hash differs — the next sync rewrites the stub.
    Stale,
    /// No `.ddl/agents/<tool>.md` exists.
    Missing,
    /// The guide's source is `captured`; no tool subprocess is run.
    Captured,
    /// The resolved tool binary cannot be run.
    NotInstalled,
}

/// One tool's guide verdict plus the version reported with it: the
/// resolved version when the binary answered, else the stamped version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideStatus {
    pub tool: String,
    pub verdict: GuideVerdict,
    pub version: Option<String>,
}

/// The path of `tool`'s project guide.
fn guide_path(repo_root: &std::path::Path, tool_name: &str) -> std::path::PathBuf {
    repo_root
        .join(".ddl")
        .join("agents")
        .join(format!("{tool_name}.md"))
}

/// A command against the resolved binary when given, else the tool on
/// `PATH`.
fn tool_cmd(binary: Option<&std::path::Path>, tool_name: &str) -> std::process::Command {
    match binary {
        Some(bin) => std::process::Command::new(bin),
        None => std::process::Command::new(tool_name),
    }
}

/// The resolved version of the tool, when its binary answers `--version`.
fn resolved_version(binary: Option<&std::path::Path>, tool_name: &str) -> Option<String> {
    let mut version_cmd = tool_cmd(binary, tool_name);
    version_cmd.arg("--version");
    let out = version_cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Some(text).filter(|t| !t.is_empty())
}

/// Verdict for one tool's guide, the shared implementation of `ddl agents
/// status` and the doctor check (design D4). Missing (no
/// `.ddl/agents/<tool>.md`) | Captured (footer source is `captured` — no
/// tool run) | for `agents-doc` guides the resolved tool's `agents-doc`
/// output — the same mechanism the sync flow feeds
/// [`Guide::from_agents_doc`] — is hashed and compared against the
/// footer's stamped sha: Current | Stale. When the binary cannot be run
/// the verdict is NotInstalled, carrying the stamped version, and no fix
/// hint requires the binary.
pub fn guide_status(
    repo_root: &std::path::Path,
    tool_name: &str,
    binary: Option<&std::path::Path>,
) -> crate::error::Result<GuideStatus> {
    let path = guide_path(repo_root, tool_name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(GuideStatus {
                tool: tool_name.to_string(),
                verdict: GuideVerdict::Missing,
                version: None,
            });
        }
        Err(e) => return Err(crate::error::DdlError::Io(e)),
    };
    let Some(p) = parse_guide_provenance(&text) else {
        // Present but not a ddl guide: nothing to re-derive, nothing to
        // run — reported like a captured guide (retained, never removed).
        return Ok(GuideStatus {
            tool: tool_name.to_string(),
            verdict: GuideVerdict::Captured,
            version: None,
        });
    };
    if p.source != GuideSource::AgentsDoc.as_str() {
        return Ok(GuideStatus {
            tool: tool_name.to_string(),
            verdict: GuideVerdict::Captured,
            version: p.version,
        });
    }
    let mut cmd = tool_cmd(binary, tool_name);
    cmd.arg("agents-doc");
    let out = match cmd.output() {
        Ok(out) if out.status.success() => out,
        // Unresolvable or failing binary: the stamped state stands in for
        // a currency verdict (spec § Tool binary missing).
        _ => {
            return Ok(GuideStatus {
                tool: tool_name.to_string(),
                verdict: GuideVerdict::NotInstalled,
                version: p.version,
            });
        }
    };
    let output = String::from_utf8_lossy(&out.stdout);
    let sha = content_sha(output.trim());
    let version = resolved_version(binary, tool_name).or(p.version);
    Ok(GuideStatus {
        tool: tool_name.to_string(),
        verdict: if sha == p.sha {
            GuideVerdict::Current
        } else {
            GuideVerdict::Stale
        },
        version,
    })
}

/// Delete `.ddl/agents/<tool>.md` — but only when its footer names
/// `agents-doc` as the source (design D5: removal is ownership-bound).
/// `Ok(false)` for a captured guide or a missing file; the caller reports
/// it as retained.
pub fn remove_guide_stub(
    repo_root: &std::path::Path,
    tool_name: &str,
) -> crate::error::Result<bool> {
    let path = guide_path(repo_root, tool_name);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(crate::error::DdlError::Io(e)),
    };
    match parse_guide_provenance(&text) {
        Some(p) if p.source == GuideSource::AgentsDoc.as_str() => {}
        _ => return Ok(false),
    }
    std::fs::remove_file(&path)?;
    Ok(true)
}
// ── Block re-homing (DDL-5e98.2.4, spec § Block Re-homing) ────────────

/// One managed block found in a root file: a genesis
/// `<!-- NAME:START -->` … `<!-- NAME:END -->` unit or bd's bare
/// `<!-- BEGIN BEADS INTEGRATION … -->` pair. Nested marker pairs move as
/// ONE unit with their enclosing block (design D3: the outermost marker
/// pair owned by the tool is the unit moved).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootBlock {
    /// Registry tool the block belongs to.
    pub tool: &'static str,
    /// The block's marker name (`WAI`, `WAI:REFLECT:REF`, …). A tool may
    /// legitimately ship several distinct managed blocks; identical-check
    /// and duplicate removal apply per name, never across names.
    pub name: String,
    /// File the block sits in (`AGENTS.md` or `CLAUDE.md`), for conflict
    /// labels.
    pub file: &'static str,
    /// 1-based line of the block's outermost START marker.
    pub line: usize,
    /// Byte span the block occupies in its file: from the START line's
    /// beginning through the END line (inclusive), plus one following
    /// blank line when present so removal leaves clean spacing.
    pub span: std::ops::Range<usize>,
    /// The block's content between the markers — the guide-capture body.
    /// The unit's own marker lines are excluded; nested foreign blocks
    /// (e.g. `BEADS-SEMANTICS` inside a `BEADS:START` wrapper) move with
    /// the unit and stay verbatim.
    pub body: String,
}

/// bd's bare block opens with `BEGIN BEADS INTEGRATION` instead of the
/// genesis `NAME:START` convention; the pair is otherwise a managed block.
const BD_BEGIN_PREFIX: &str = "BEGIN BEADS INTEGRATION";
/// bd's bare block's END half.
const BD_END_PREFIX: &str = "END BEADS INTEGRATION";

/// The registry tool a block-marker name belongs to; `None` for ddl's own
/// blocks (the renderer owns them) and for names no managed tool writes.
fn block_tool(name: &str) -> Option<&'static str> {
    match name {
        "DDL" | "SESSION-PROTOCOL" | "BEADS-SEMANTICS" => return None,
        "BEADS" | "BEADS INTEGRATION" => return Some("bd"),
        "ah:managed" => return Some("ah"),
        _ => {}
    }
    crate::platform::MANAGED_TOOLS
        .iter()
        .find(|t| {
            name == t.name.to_uppercase()
                || name.starts_with(&format!("{}:", t.name.to_uppercase()))
        })
        .map(|t| t.name)
}

/// Parse a line as a managed-block START marker: the block name and the
/// byte offset just past its `-->` (content following on the same line,
/// as this repository's `<!-- WAI:START --># Workflow Tools`, belongs to
/// the block). Only lines whose first token is `<!--` are markers, so
/// in-block prose and provenance footers never match.
fn parse_start_line(line: &str) -> Option<(String, usize)> {
    let indented = line.trim_start();
    let after_indent = line.len() - indented.len();
    let rest = indented.strip_prefix("<!--")?;
    let after_open = after_indent + "<!--".len();
    let body = rest.trim_start();
    let after_ws = after_open + (rest.len() - body.len());
    if let Some(tail) = body.strip_prefix(BD_BEGIN_PREFIX) {
        let tail_ws = tail.len() - tail.trim_start().len();
        let tail = tail.trim_start();
        return tail.find("-->").map(|i| {
            (
                "BEADS INTEGRATION".to_string(),
                after_ws + BD_BEGIN_PREFIX.len() + tail_ws + i + "-->".len(),
            )
        });
    }
    for suffix in [":START", ":start"] {
        if let Some(i) = body.find(suffix) {
            let after = &body[i + suffix.len()..];
            let trimmed = after.trim_start();
            let arrow_at = after_ws + i + suffix.len() + (after.len() - trimmed.len());
            if trimmed.starts_with("-->") {
                return Some((body[..i].trim_end().to_string(), arrow_at + "-->".len()));
            }
        }
    }
    None
}

/// Parse a line as a managed-block END marker: the block name and the byte
/// offset of its `<!--` (content before it on the same line belongs to the
/// block).
fn parse_end_line(line: &str) -> Option<(String, usize)> {
    let trimmed = line.trim_end();
    let comment_at = trimmed.rfind("<!--")?;
    let body = trimmed[comment_at + "<!--".len()..].trim_start();
    if let Some(tail) = body.strip_prefix(BD_END_PREFIX) {
        if tail.trim_start().starts_with("-->") {
            return Some(("BEADS INTEGRATION".to_string(), comment_at));
        }
        return None;
    }
    let closing = body.strip_suffix("-->")?.trim_end();
    for suffix in [":END", ":end"] {
        if let Some(name) = closing.strip_suffix(suffix) {
            return Some((name.trim_end().to_string(), comment_at));
        }
    }
    None
}

/// Extend a block span over ONE following blank line, so removing the block
/// leaves clean spacing behind (the blank line before it stays).
fn blank_line_absorbed(start: usize, end: usize, text: &str) -> std::ops::Range<usize> {
    let mut span = start..end;
    if text[span.end..].starts_with('\n') {
        span.end += 1;
    }
    span
}

/// Scan one root file's text for managed blocks, in file order. Each
/// top-level marker pair is one unit; nested marker pairs move with it.
/// Unclosed or stray markers are left alone — a broken pair stays where it
/// is for a human (or doctor) to fix.
pub(crate) fn scan_root_blocks(file: &'static str, text: &str) -> Vec<RootBlock> {
    struct Open {
        name: String,
        tool: Option<&'static str>,
        content_start: usize,
        line: usize,
        line_start: usize,
        start_line: String,
        nested: Vec<(Option<&'static str>, String)>,
    }
    let mut blocks: Vec<RootBlock> = Vec::new();
    let mut stack: Vec<Open> = Vec::new();
    let mut offset = 0usize;
    for (idx, line) in text.split_inclusive('\n').enumerate() {
        let line_no = idx + 1;
        let line_start = offset;
        offset += line.len();
        if let Some((name, marker_end)) = parse_start_line(line) {
            stack.push(Open {
                tool: block_tool(&name),
                name,
                content_start: line_start + marker_end,
                line: line_no,
                line_start,
                start_line: line.trim_end().to_string(),
                nested: Vec::new(),
            });
            continue;
        }
        let Some((name, marker_begin)) = parse_end_line(line) else {
            continue;
        };
        let Some(pos) = stack.iter().rposition(|o| o.name == name) else {
            continue;
        };
        let mut closed = stack.remove(pos);
        for absorbed in stack.drain(pos..) {
            closed.nested.push((absorbed.tool, absorbed.start_line));
            closed.nested.extend(absorbed.nested);
        }
        if stack.is_empty() {
            // Top-level unit completes: its own END line is not body
            // content, and nested same-tool marker lines are stripped so
            // wrapped and bare copies of one block compare equal.
            let content_end = line_start + marker_begin;
            let nested_same_tool: Vec<&str> = closed
                .nested
                .iter()
                .filter(|(t, _)| t.is_some() && *t == closed.tool)
                .map(|(_, l)| l.as_str())
                .collect();
            let body = text[closed.content_start..content_end]
                .lines()
                .filter(|l| {
                    let t = l.trim();
                    t.is_empty() || !nested_same_tool.contains(&t)
                })
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(tool) = closed.tool {
                blocks.push(RootBlock {
                    tool,
                    name: closed.name,
                    file,
                    line: closed.line,
                    span: blank_line_absorbed(closed.line_start, offset, text),
                    body: body.trim().to_string(),
                });
            }
        } else {
            let top = stack.last_mut().unwrap();
            top.nested.push((closed.tool, closed.start_line));
            top.nested.extend(closed.nested);
            top.nested
                .push((block_tool(&name), line.trim_end().to_string()));
        }
    }
    blocks
}

/// Remove the given sorted, disjoint byte spans from `text`.
fn remove_spans(text: &str, spans: &[std::ops::Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for span in spans {
        if span.start < cursor || span.end > text.len() {
            continue;
        }
        out.push_str(&text[cursor..span.start]);
        cursor = span.end;
    }
    out.push_str(&text[cursor..]);
    out
}

/// Every conflicting variant, labeled with its file and line (spec §
/// Conflicting duplicates); doctor warns until one variant remains.
fn render_conflict_md(tool: &str, variants: &[&RootBlock]) -> String {
    let mut text = format!(
        "# {tool} — conflicting block variants\n\n\
         `ddl agents sync` found more than one differing {tool} block; every copy \
         stays in place until a human keeps one. Variants:\n"
    );
    for variant in variants {
        text.push_str(&format!(
            "\n## {}:{}\n\n{}\n",
            variant.file, variant.line, variant.body
        ));
    }
    text
}

/// Clear the conflict files sync owns (`<tool>.conflict.md`) so a resolved
/// conflict stops being reported; current ones are written below.
fn remove_conflict_files(agents_dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(agents_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_conflict = path.extension().is_some_and(|x| x == "md")
            && path
                .file_stem()
                .is_some_and(|s| s.to_string_lossy().ends_with(".conflict"));
        if is_conflict && std::fs::remove_file(&path).is_err() {
            eprintln!(
                "  ⚠ could not remove stale conflict file {}",
                path.display()
            );
        }
    }
}

/// The tool version a captured block was written by, when the block
/// carries a genesis provenance footer naming one.
fn block_version(body: &str) -> Option<String> {
    body.lines().find_map(|line| {
        let trimmed = line.trim();
        if !trimmed.starts_with("<!--") || !trimmed.contains("provenance") {
            return None;
        }
        trimmed
            .split_whitespace()
            .find_map(|token| token.strip_prefix("version="))
            .map(str::to_string)
    })
}

fn read_optional(path: &std::path::Path) -> Result<Option<String>, crate::error::DdlError> {
    if !path.exists() {
        return Ok(None);
    }
    std::fs::read_to_string(path)
        .map(Some)
        .map_err(crate::error::DdlError::Io)
}

/// What one `ddl agents sync` run did (spec § Block Re-homing).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SyncReport {
    /// Tools whose blocks were removed from the root into their guide.
    pub rehomed: Vec<String>,
    /// Tools whose guide was refreshed from their `agents-doc` output
    /// (spec § The agents-doc contract): the written file is a stub.
    pub agents_doc: Vec<String>,
    /// Tools whose differing variants stayed in place; every variant is
    /// listed in `<tool>.conflict.md`.
    pub conflicted: Vec<String>,
    /// Guides written from captured block content.
    pub captured: Vec<String>,
    /// Root files rewritten (`AGENTS.md`, `CLAUDE.md`).
    pub modified: Vec<String>,
    /// `CLAUDE.md` was reduced to the single line `@AGENTS.md`
    /// (spec § Harness Entry Files: CLAUDE.md reduced to import).
    pub claude_reduced: bool,
    /// Headings of `CLAUDE.md` prose absent from `AGENTS.md`; their
    /// presence blocked the reduction and the file is left unchanged
    /// (spec § Harness Entry Files: unique prose protected).
    pub unique_prose_headings: Vec<String>,
}

impl SyncReport {
    /// Whether the run left any working-tree change to review.
    pub fn changed(&self) -> bool {
        !self.modified.is_empty()
    }
}

/// The exact text `CLAUDE.md` is reduced to (spec § Harness Entry Files).
pub const CLAUDE_IMPORT: &str = "@AGENTS.md";

/// The headings of `prose` (text outside managed blocks) that are absent
/// from `agents`, i.e. the unique sections the DDL-0p6t failure class
/// protects. Empty when the prose can be dropped safely.
fn claude_unique_prose(prose: &str, agents: Option<&str>) -> Vec<String> {
    if prose.trim().is_empty() {
        return Vec::new();
    }
    let headings: Vec<String> = prose
        .lines()
        .filter(|l| l.trim_start().starts_with('#'))
        .map(|l| l.trim().to_string())
        .collect();
    let Some(agents) = agents else {
        return headings;
    };
    let differing: Vec<String> = headings
        .iter()
        .filter(|h| !agents.contains(h.as_str()))
        .cloned()
        .collect();
    if differing.is_empty() && headings.is_empty() && !agents.contains(prose.trim()) {
        // Untitled prose absent from AGENTS.md is unique too.
        return vec!["(prose without a heading)".to_string()];
    }
    differing
}

/// Reduce `CLAUDE.md` to the `@AGENTS.md` import when safe (spec §
/// Harness Entry Files): every managed block and every piece of prose
/// that `AGENTS.md` already carries may be dropped; prose absent from
/// `AGENTS.md` blocks the rewrite and its headings are reported. Already
/// reduced files are left untouched (idempotent).
fn apply_claude_reduction(
    claude_text: Option<&str>,
    agents_text: Option<&str>,
    claude_path: &std::path::Path,
    blocks: &[RootBlock],
    report: &mut SyncReport,
) -> Result<(), crate::error::DdlError> {
    let Some(text) = claude_text else {
        return Ok(());
    };
    // Already an import: nothing to do, second run no further change.
    if text.trim() == CLAUDE_IMPORT {
        return Ok(());
    }
    // Every scanned block in CLAUDE.md is either removed, kept in
    // AGENTS.md, or captured into a guide — none of it is unique.
    let mut spans: Vec<std::ops::Range<usize>> = blocks
        .iter()
        .filter(|b| b.file == "CLAUDE.md")
        .map(|b| b.span.clone())
        .collect();
    spans.sort_by_key(|s| s.start);
    let prose = prose_outside_blocks(&remove_spans(text, &spans));
    let headings = claude_unique_prose(&prose, agents_text);
    if !headings.is_empty() {
        // Unique prose blocks the rewrite (the DDL-0p6t failure class):
        // leave the file unchanged and report the differing headings.
        report.unique_prose_headings = headings;
        return Ok(());
    }
    let reduced = format!("{CLAUDE_IMPORT}\n");
    if reduced != text {
        std::fs::write(claude_path, &reduced).map_err(crate::error::DdlError::Io)?;
        report.modified.push("CLAUDE.md".to_string());
        report.claude_reduced = true;
    }
    Ok(())
}

/// Re-home foreign managed blocks (spec § Block Re-homing): identical
/// duplicates collapse into one guide under `.ddl/agents/<tool>.md`,
/// conflicting duplicates stay in place with every variant in
/// `<tool>.conflict.md`, nested wrappers move as one unit, and the merged
/// ddl-managed root block is re-rendered with the guide index. A tool with
/// an always-on source loses its root block; a tool with neither source
/// keeps its block in the root, captured into its guide. Every file
/// content is computed BEFORE anything is written, so a budget failure
/// writes nothing. No commit is created — the diff stays in the working
/// tree for review.
pub fn sync_agents(repo_root: &std::path::Path) -> Result<SyncReport, crate::error::DdlError> {
    let agents_path = repo_root.join("AGENTS.md");
    let claude_path = repo_root.join("CLAUDE.md");
    let agents_text = read_optional(&agents_path)?;
    let claude_text = read_optional(&claude_path)?;

    let mut blocks = Vec::new();
    if let Some(text) = &agents_text {
        blocks.extend(scan_root_blocks("AGENTS.md", text));
    }
    if let Some(text) = &claude_text {
        blocks.extend(scan_root_blocks("CLAUDE.md", text));
    }

    let agents_dir = repo_root.join(".ddl").join("agents");
    remove_conflict_files(&agents_dir);

    let mut by_tool: std::collections::BTreeMap<&'static str, Vec<&RootBlock>> = Default::default();
    for block in &blocks {
        by_tool.entry(block.tool).or_default().push(block);
    }

    let existing = read_guides(&agents_dir);
    let mut rehomed: Vec<String> = Vec::new();
    let mut conflicted: Vec<String> = Vec::new();
    let mut captured: Vec<Guide> = Vec::new();
    let mut live_guides: Vec<Guide> = Vec::new();
    let mut conflicts: Vec<(&'static str, String)> = Vec::new();
    let mut removals: Vec<&RootBlock> = Vec::new();

    for (tool, group) in &by_tool {
        // Group by marker name: a tool may legitimately ship several
        // distinct managed blocks (wai's main + `WAI:REFLECT:REF`), and
        // their bodies differ by design — identical-check and duplicate
        // removal apply within one name, never across names.
        let mut by_name: std::collections::BTreeMap<&str, Vec<&RootBlock>> = Default::default();
        for block in group {
            by_name.entry(block.name.as_str()).or_default().push(block);
        }
        let identical = by_name
            .values()
            .all(|g| g.iter().all(|b| b.body == g[0].body));
        if !identical {
            conflicted.push((*tool).to_string());
            conflicts.push((tool, render_conflict_md(tool, group)));
            continue;
        }
        let mut captured_this_tool = false;
        // The tool's own `agents-doc` contract owns the guide when the
        // resolved binary answers (spec § The agents-doc contract): its
        // `always` section re-homes the block, and the guide file becomes a
        // stub stamped with this version's content sha. Capture stays the
        // fallback for tools the contract can't reach.
        let live = live_agents_doc_guide(tool);
        if let Some(lg) = &live {
            live_guides.push(lg.clone());
        }
        let guide = live
            .as_ref()
            .or_else(|| existing.iter().find(|g| g.tool == *tool));
        for name_group in by_name.values() {
            if !captured_this_tool && guide.is_none() {
                captured.push(Guide::from_captured(
                    tool,
                    &name_group[0].body,
                    block_version(&name_group[0].body).as_deref(),
                ));
                captured_this_tool = true;
            }
            if always_section(tool, guide).is_some() {
                rehomed.push((*tool).to_string());
                removals.extend(name_group.iter().copied());
            } else {
                // No always-on source: one copy per block name stays in the
                // root (scan order: AGENTS.md before CLAUDE.md).
                removals.extend(name_group.iter().skip(1).copied());
            }
        }
    }

    // The guide set after this run drives the index and the root block;
    // render everything BEFORE writing so a failure writes nothing.
    let mut combined = existing.clone();
    combined.extend(captured.iter().cloned());
    // A live `agents-doc` guide supersedes the stored one for this run:
    // index and root sections render from the tool's current output.
    for lg in &live_guides {
        combined.retain(|g| g.tool != lg.tool);
        combined.push(lg.clone());
    }
    combined.sort_by(|a, b| a.tool.cmp(&b.tool));
    let index = index_lines(&combined);
    // A tool's always-on lines render while its block is OUT of the root:
    // re-homed this run, or re-homed in an earlier run (guide present, no
    // block found now). A tool whose block stays in the root (no source, or
    // conflicting variants) keeps its lines visible in the block itself.
    let sections: Vec<ToolSection> = combined
        .iter()
        .filter_map(|g| {
            let rehomed_now = rehomed.iter().any(|t| t == &g.tool);
            if by_tool.contains_key(g.tool.as_str()) && !rehomed_now {
                return None;
            }
            let guide = live_guides
                .iter()
                .find(|lg| lg.tool == g.tool)
                .or_else(|| existing.iter().find(|eg| eg.tool == g.tool));
            always_section(&g.tool, guide)
        })
        .collect();

    let mut report = SyncReport::default();

    let stripped_agents = agents_text.as_deref().map(|text| {
        let mut spans: Vec<std::ops::Range<usize>> = removals
            .iter()
            .filter(|b| b.file == "AGENTS.md")
            .map(|b| b.span.clone())
            .collect();
        spans.sort_by_key(|s| s.start);
        remove_spans(text, &spans)
    });
    // The ritual follows the repository's relocation state (task 6.2).
    let relocated = crate::bd_relocated(repo_root);
    let agents_rendered =
        render_root_agents_md_relocated(stripped_agents.as_deref(), &sections, &index, relocated)
            .map_err(|e| crate::error::DdlError::Other(e.to_string()))?;
    if agents_rendered != agents_text.as_deref().unwrap_or("") {
        std::fs::write(&agents_path, &agents_rendered).map_err(crate::error::DdlError::Io)?;
        report.modified.push("AGENTS.md".to_string());
    }

    apply_claude_reduction(
        claude_text.as_deref(),
        agents_text.as_deref(),
        &claude_path,
        &blocks,
        &mut report,
    )?;

    for guide in &captured {
        write_guide(&agents_dir, guide).map_err(crate::error::DdlError::Io)?;
        report.captured.push(guide.tool.clone());
    }
    for guide in &live_guides {
        write_guide(&agents_dir, guide).map_err(crate::error::DdlError::Io)?;
        report.agents_doc.push(guide.tool.clone());
    }
    if !conflicts.is_empty() {
        std::fs::create_dir_all(&agents_dir).map_err(crate::error::DdlError::Io)?;
    }
    for (tool, content) in &conflicts {
        let path = agents_dir.join(format!("{tool}.conflict.md"));
        std::fs::write(path, content).map_err(crate::error::DdlError::Io)?;
    }

    report.rehomed = rehomed;
    report.conflicted = conflicted;
    Ok(report)
}
