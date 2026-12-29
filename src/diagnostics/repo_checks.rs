//! Repository doctor checks: gates wiring, agent instrumentation, gitignore,
//! pins, license, fmt, bd hook chain, changelog, beads export, skills.
//!
//! Purpose: answer "is THIS repository ddl-initialized and conformant?" —
//! one check per repo-level property, each keyed off the repo's git root.
//!
//! Responsibilities:
//! - register the repo-scope checks the doctor runner runs on a repo
//!   (`report.rs` owns registration; this file owns the checks themselves)
//! - decide each check's scope from repo evidence (dirs, pins), never from a
//!   universal "every repo hosts every tool" assumption
//! - report hygiene problems as `Severity::Warning` with an actionable fix
//!   hint; the status-pipeline checks at the bottom (DDL-852c) FAIL, since
//!   they guard the tracked brief/export/record contract and
//!   `ddl doctor --strict` exits non-zero on repo-scope findings
//!
//! - relocate-tool-state-into-dot-ddl (DDL-5e98.3.6): the root-clean check
//!   FAILS on the D5 corruption hazard — tracked state at both locations —
//!   and advises on machine-local disk state (a legacy dir left behind, a
//!   relocatable legacy dir at the root, below-floor tools): the standard
//!   gate decides from tracked files alone (DDL-3jm9.4), doctor still
//!   reports every finding; a hooksPath the relocation commit orphaned
//!   stays a fail (ddl.repo.hooks-path, machine-local, out of the gate)
//! - add-tool-environments (DDL-5e98.1.10): the `ddl.repo.env` check verifies
//!   the nearest environment is executable as locked — store presence and
//!   digests, `Unverified-build` listings, local-checkout installs, and the
//!   fleet-lockstep divergence (offline pins: cache → embedded); the
//!   ddl-ignore check extends to the environment files before their first
//!   commit
//!
//! Rationale: (DDL-ehu) agent instrumentation is verified against what each
//! tool itself publishes — a managed `AGENTS.md` block or a published
//! artifact — and only for tools the repo uses. ddl checks presence; it never
//! re-creates an artifact its writer retired (openspec's block since 1.0.0).
//! (DDL-5e98.3.6) relocation truth comes from the one registry
//! ([`crate::platform::tool::Relocation`]) — legacy state dirs, floors, and
//! the `ddl migrate --local` fix all derive from it, never a second table.
//! (DDL-5e98.1.10) environment truth comes from the committed lock plus the
//! machine's store; doctor never installs and never fetches — it only
//! compares what the lock names against what exists.
//! (DDL-5e98.2.6) instrumentation truth spans guides and root blocks: a
//! `.ddl/agents/<tool>.md` guide satisfies a block tool's requirement, a
//! foreign root block warns or reports informationally by its always-on
//! sources, a multi-variant conflict file warns, and `.ddl/<tool>/` plus
//! `.ddl/tools.toml` scope a tool as used.

use super::*;
use crate::dot_ddl::{DdlConfig, EnvSignal, ToolsLock, ToolsToml};
use crate::gates::{
    BeadRecord, CLOSED, FIELD_FOUND_BY, FOUND_BY_VALUES, extract_citations, is_default_or_vague,
    issues_jsonl, parse_issues,
};
use crate::platform::{MANAGED_TOOLS, Relocation, Tool};
use genesis::doctor::DoctorCheck;
use genesis::suite_linter::{LintResult, Severity};
use std::collections::HashSet;
use std::path::Path;

/// What a tool publishes as its agent-instrumentation surface.
///
/// The shape encodes the ownership rule (docs/standardization.md §4.2): the
/// check verifies the tool's published surface, never that the tool
/// reproduces something it has retired.
enum Instrumentation {
    /// The tool owns a delimited region of `AGENTS.md` and rewrites it.
    Block {
        start: &'static str,
        end: &'static str,
    },
    /// The tool publishes a file; that file's presence is the signal.
    Artifact {
        path: &'static str,
        /// `(path, migration hint)` of the layout this artifact replaced.
        legacy: Option<(&'static str, &'static str)>,
        /// Command that produces or migrates the artifact.
        writer: &'static str,
    },
}

/// One instrumentation row: the owning tool, the repo evidence that scopes
/// the check to repos using that tool, and what the tool publishes.
struct InstrumentationEntry {
    /// Tool name as it appears in diagnostics.
    tool: &'static str,
    /// Repo-relative dir whose existence means "this repo uses the tool";
    /// `None` only for ddl, which always owns the repo it checks.
    dir: Option<&'static str>,
    /// `versions.ddl.toml` `[tools]` key that also scopes the check.
    pin: Option<&'static str>,
    /// The tool's own directory under `.ddl/` — its presence scopes the
    /// check exactly like the legacy dir (health § Repository
    /// Instrumentation Check, DDL-5e98.2.6).
    ddl_dir: Option<&'static str>,
    published: Instrumentation,
}

/// The fleet's instrumentation table. Add a row when a managed tool starts
/// or stops publishing an agent surface.
const INSTRUMENTATION: &[InstrumentationEntry] = &[
    InstrumentationEntry {
        tool: "ddl",
        dir: None,
        pin: None,
        ddl_dir: None,
        published: Instrumentation::Block {
            start: crate::DDL_AGENTS_MARKER,
            end: "<!-- DDL:END -->",
        },
    },
    InstrumentationEntry {
        tool: "wai",
        dir: Some(".wai"),
        pin: Some("wai"),
        ddl_dir: Some("wai"),
        published: Instrumentation::Block {
            start: "<!-- WAI:START -->",
            end: "<!-- WAI:END -->",
        },
    },
    // The registry tool name, not the display name: the guide and conflict
    // files under `.ddl/agents/` are keyed on it (`bd.conflict.md`).
    InstrumentationEntry {
        tool: "bd",
        dir: Some(".beads"),
        pin: Some("bd"),
        ddl_dir: Some("beads"),
        published: Instrumentation::Block {
            start: "BEGIN BEADS INTEGRATION",
            end: "END BEADS INTEGRATION",
        },
    },
    // openspec 1.0.0 ("The OPSX Release", PR #578) stopped writing `AGENTS.md`
    // and moved project-wide facts into `openspec/config.yaml`; `project.md`
    // is the pre-1.0 layout the artifact replaced.
    InstrumentationEntry {
        tool: "openspec",
        dir: Some("openspec"),
        pin: Some("openspec"),
        ddl_dir: Some("openspec"),
        published: Instrumentation::Artifact {
            path: "openspec/config.yaml",
            legacy: Some((
                "openspec/project.md",
                "openspec update (migrates project.md into config.yaml)",
            )),
            writer: "openspec update",
        },
    },
];

impl InstrumentationEntry {
    /// This repo uses the tool when it has committed content for it or the
    /// repo pins it. Usage is judged from committed content only (DDL-3jm9.4):
    /// the tool's directory counts when git tracks a file under it, and so
    /// does a tracked file under the tool's `.ddl/` store. Neither signal is
    /// sufficient alone: genesis uses openspec without pinning it, and a repo
    /// can pin a tool it has not initialized yet (the artifact check then
    /// reports the missing artifact). Untracked machine-local directories —
    /// e.g. an ignored `.beads/` — never count, so a working copy and a fresh
    /// clone of the same commit produce the same findings.
    fn is_scoped(&self, root: &Path, pins: &[String]) -> bool {
        match (self.dir, self.pin, self.ddl_dir) {
            (None, None, None) => true,
            (dir, pin, ddl_dir) => {
                dir.is_some_and(|d| tracks_any(root, d))
                    || ddl_dir.is_some_and(|d| tracks_any(root, &format!(".ddl/{d}")))
                    || pin.is_some_and(|key| pins.iter().any(|p| p == key))
            }
        }
    }

    fn is_block(&self) -> bool {
        matches!(self.published, Instrumentation::Block { .. })
    }
}

/// True when git tracks at least one file under `rel` (relative to the repo
/// root) — a committed-content signal, blind to untracked working-copy state
/// (DDL-3jm9.4). Named apart from the multi-prefix `tracked_under` below.
fn tracks_any(root: &Path, rel: &str) -> bool {
    !genesis::git::tracked_paths(root, &[root.join(rel)])
        .unwrap_or_default()
        .is_empty()
}

/// `[tools]` keys from the repo's own `versions.ddl.toml` and
/// `.ddl/tools.toml`, each read from disk ONLY when git tracks that file.
/// Untracked or missing pins scope nothing — usage is judged from committed
/// content (DDL-3jm9.4), so an untracked local pin file never scopes a tool.
fn repo_pins(root: &Path) -> Vec<String> {
    let mut pins: Vec<String> = if tracks_any(root, "versions.ddl.toml") {
        std::fs::read_to_string(root.join("versions.ddl.toml"))
            .map(|text| {
                crate::manifest::parse_fleet_pins(&text)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    // The declared environment pins too (health § Repository
    // Instrumentation Check): `.ddl/tools.toml` keys are already registry
    // names, so they match the entries' `pin` keys directly.
    if tracks_any(root, ".ddl/tools.toml")
        && let Ok(text) = std::fs::read_to_string(root.join(".ddl/tools.toml"))
        && let Ok(parsed) = ToolsToml::parse(&text)
    {
        for name in parsed.tools.keys() {
            if !pins.contains(name) {
                pins.push(name.clone());
            }
        }
    }
    pins
}

/// Check the repo's lefthook gates wiring (DDL-6zn.5).
pub struct RepoGatesCheck;

impl DoctorCheck for RepoGatesCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.gates"
    }
    fn description(&self) -> &'static str {
        "Check that commit/push gates are wired in this repo"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let path = root.join("lefthook.yml");
        let content = path
            .exists()
            .then(|| std::fs::read_to_string(&path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        Ok(crate::gates::detect_lefthook_gates_problems(
            content.as_deref(),
            &crate::gates::GateCommands::for_repo(&root),
        )
        .into_iter()
        .map(|problem| LintResult::with_fix(problem, Severity::Warning, "ddl init --gates"))
        .collect())
    }
}

/// Check the repo's agent instrumentation (DDL-6zn.5, DDL-ehu,
/// DDL-5e98.2.6).
///
/// Each scoped tool must publish what it owns: a managed `AGENTS.md` block
/// or a `.ddl/agents/<tool>.md` guide for block writers, a file for
/// artifact writers. A layout the writer replaced is reported as
/// migration, not as a missing requirement. A foreign managed block still
/// in root `AGENTS.md` warns while `ddl agents sync` can re-home it (the
/// tool has an always-on source) and reports informationally otherwise; a
/// `<tool>.conflict.md` holding more than one variant warns until a human
/// keeps one.
pub struct RepoAgentBlocksCheck;

impl DoctorCheck for RepoAgentBlocksCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.blocks"
    }
    fn description(&self) -> &'static str {
        "Check that each used tool's published agent instrumentation is present"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let pins = repo_pins(&root);
        let scoped: Vec<&InstrumentationEntry> = INSTRUMENTATION
            .iter()
            .filter(|entry| entry.is_scoped(&root, &pins))
            .collect();

        let agents_path = root.join("AGENTS.md");
        let agents = agents_path
            .exists()
            .then(|| std::fs::read_to_string(&agents_path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

        let mut problems = Vec::new();
        let openspec_installed = crate::diagnostics::which("openspec").is_some();
        let block_tools: Vec<&str> = scoped
            .iter()
            .filter(|entry| entry.is_block())
            .map(|entry| entry.tool)
            .collect();
        problems.extend(conflict_findings(&root));

        match agents.as_deref() {
            // No AGENTS.md: only a scoped block-publishing tool has a claim on
            // it. Artifact publishers are checked below regardless.
            None => {
                if !block_tools.is_empty() {
                    problems.push(LintResult::with_fix(
                        format!(
                            "AGENTS.md missing — no managed blocks for {}",
                            block_tools.join(", ")
                        ),
                        Severity::Warning,
                        "ddl init",
                    ));
                }
            }
            Some(text) => {
                for entry in scoped.iter().filter(|entry| entry.is_block()) {
                    let Instrumentation::Block { start, end, .. } = entry.published else {
                        continue;
                    };
                    // A guide under `.ddl/agents/` is the block's accepted
                    // replacement (health § Repository Instrumentation
                    // Check): `ddl agents sync` re-homes the block into it.
                    let guide = guide_path(&root, entry.tool);
                    if guide.exists() {
                        // An existing guide is judged by its stub currency
                        // (health § Repository Instrumentation Check,
                        // design D4 of `add-agent-doc-stubs`): an
                        // `agents-doc` stub must match the resolved tool's
                        // output, a captured guide passes on its committed
                        // content.
                        problems.extend(guide_currency_findings(&root, entry.tool));
                    } else if !text.contains(start) || !text.contains(end) {
                        problems.push(LintResult::with_fix(
                            format!(
                                "AGENTS.md missing managed block for {} — neither \
                                 the block nor a .ddl/agents/{}.md guide is present",
                                entry.tool, entry.tool
                            ),
                            // `ddl init` runs each tool's init and then
                            // `ddl agents sync` — it can always produce the
                            // missing block or guide.
                            Severity::Warning,
                            "ddl init",
                        ));
                    }
                }
                problems.extend(foreign_block_findings(&root, text));
                if let Some(finding) = retired_openspec_block_finding(text, openspec_installed) {
                    problems.push(finding);
                }
                // DDL-9kz.1: the session-close protocol block is ddl-owned.
                // Report a missing span so the ritual becomes visible to
                // harnesses that stop at the repo root, and a drifted span
                // so a mangled ritual hides nothing (the drift evidence is
                // the product). The writer is `ddl init --gates`.
                if let Some(finding) = session_protocol_finding(text, &root) {
                    problems.push(finding);
                }
            }
        }

        for entry in scoped.iter().filter(|entry| !entry.is_block()) {
            problems.extend(artifact_findings(&root, entry, openspec_installed));
        }

        Ok(problems)
    }
}

/// `.ddl/agents/<tool>.md` for `tool`.
fn guide_path(root: &Path, tool: &str) -> std::path::PathBuf {
    root.join(".ddl").join("agents").join(format!("{tool}.md"))
}

/// Whether the tool's guide carries a complete `<!-- always -->` section —
/// one of the two always-on sources (spec § Always-On Sources).
fn guide_has_always(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| {
        text.contains(crate::agent_docs::ALWAYS_SECTION_START_MARKER)
            && text.contains(crate::agent_docs::ALWAYS_SECTION_END_MARKER)
    })
}

/// Stub-currency findings for a block tool's existing guide (health §
/// Repository Instrumentation Check, design D4 of `add-agent-doc-stubs`).
/// An `agents-doc` guide is a stub, so its currency — the same verdict
/// `ddl agents status` reports, via the one shared implementation — is the
/// check: `Current` passes silently, `Stale` warns naming `ddl agents
/// sync`, `Missing` keeps the missing-guide warning naming `ddl init`.
/// A `Captured` guide has no live source and passes on its committed
/// content without any tool subprocess. `NotInstalled` reports the stub's
/// state together with "tool not installed" and no fix hint, since every
/// repair command would need the missing binary. Warnings stay warnings:
/// the exit code is unchanged.
fn guide_currency_findings(root: &Path, tool: &str) -> Vec<LintResult> {
    use crate::agent_docs::GuideVerdict;
    let binary = crate::diagnostics::which(tool);
    let Ok(status) = crate::agent_docs::guide_status(root, tool, binary.as_deref()) else {
        // An unreadable guide or a failed tool call is not a doctor
        // finding; the stub is advisory and the next `ddl agents sync`
        // regenerates it.
        return vec![];
    };
    match status.verdict {
        GuideVerdict::Current | GuideVerdict::Captured => vec![],
        GuideVerdict::Stale => vec![LintResult::with_fix(
            format!(
                "{tool} guide stub is stale — its stamped sha does not match \
                 the resolved {tool} {version} agents-doc output — run \
                 `ddl agents sync`",
                version = status.version.as_deref().unwrap_or("tool's")
            ),
            Severity::Warning,
            "ddl agents sync",
        )],
        GuideVerdict::Missing => vec![LintResult::with_fix(
            format!(
                "{tool} guide is missing from .ddl/agents/{tool}.md and no \
                 managed block is present — run `ddl init`"
            ),
            Severity::Warning,
            "ddl init",
        )],
        GuideVerdict::NotInstalled => vec![LintResult::new(
            format!(
                "{tool} guide stub .ddl/agents/{tool}.md is present ({tool} \
                 not installed) — stub currency cannot be verified"
            ),
            Severity::Warning,
        )],
    }
}

/// Findings for the foreign managed blocks still sitting in root
/// `AGENTS.md` (DDL-5e98.2.6, health § Foreign block still in root / §
/// Block kept for lack of an always-on source). A block whose tool has an
/// always-on source — registry lines or the guide's `always` section — is
/// re-homable, so it warns naming `ddl agents sync`; without one the block
/// is all the tool has, so it reports informationally naming the missing
/// `agents-doc` section. ddl's own spans are not foreign.
fn foreign_block_findings(root: &Path, text: &str) -> Vec<LintResult> {
    crate::agent_docs::scan_root_blocks("AGENTS.md", text)
        .iter()
        .map(|block| {
            let rehomable = guide_has_always(&guide_path(root, block.tool))
                || crate::platform::find_tool(block.tool)
                    .is_some_and(|tool| !tool.always.trim().is_empty());
            if rehomable {
                LintResult::with_fix(
                    format!(
                        "{} managed block still in AGENTS.md (line {}) — re-home \
                         it into .ddl/agents/{}.md with `ddl agents sync`",
                        block.tool, block.line, block.tool
                    ),
                    Severity::Warning,
                    "ddl agents sync",
                )
            } else {
                LintResult::new(
                    format!(
                        "{} block stays in AGENTS.md (line {}): no always-on \
                         source to re-home it into — give the tool an \
                         `agents-doc` `always` section",
                        block.tool, block.line
                    ),
                    Severity::Advisory,
                )
            }
        })
        .collect()
}

/// Findings for the `<tool>.conflict.md` files under `.ddl/agents/`
/// (DDL-5e98.2.6, ticket 4.2): sync writes one per tool with conflicting
/// duplicates and clears resolved ones, so a file holding more than one
/// variant means a human must keep one — warn until then.
fn conflict_findings(root: &Path) -> Vec<LintResult> {
    let dir = root.join(".ddl").join("agents");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let stem = name.to_string_lossy();
            let stem = stem.strip_suffix(".conflict.md")?;
            let text = std::fs::read_to_string(entry.path()).ok()?;
            let variants = text.lines().filter(|l| l.starts_with("## ")).count();
            (variants > 1).then(|| {
                LintResult::with_fix(
                    format!(
                        "{stem} conflict file holds {variants} differing block \
                         variants — keep one, then re-run `ddl agents sync`"
                    ),
                    Severity::Warning,
                    "ddl agents sync",
                )
            })
        })
        .collect()
}

/// DDL-9kz.1: the session-close protocol span in AGENTS.md is ddl-owned.
/// Missing markers → one warning; markers present but the body no longer
/// matches [`crate::session_protocol_block`] → one drifted warning. A
/// conforming span emits nothing.
fn session_protocol_finding(text: &str, root: &Path) -> Option<LintResult> {
    let start = crate::SESSION_PROTOCOL_MARKER;
    let end = "<!-- SESSION-PROTOCOL:END -->";
    let Some(begin) = text.find(start) else {
        return Some(LintResult::with_fix(
            "AGENTS.md missing the session-close protocol block — harnesses \
             that stop at the repo root never see the close ritual",
            Severity::Warning,
            "ddl init --gates",
        ));
    };
    let Some(end_idx) = text[begin..].find(end) else {
        return Some(LintResult::with_fix(
            "AGENTS.md session-close protocol block is truncated (START \
             marker without END)",
            Severity::Warning,
            "ddl init --gates",
        ));
    };
    let span = &text[begin..begin + end_idx + end.len()];
    if span != crate::session_protocol_block_for(root) {
        return Some(LintResult::with_fix(
            "AGENTS.md session-close protocol block has drifted from the \
             canonical ritual text",
            Severity::Warning,
            "ddl init --gates (rewrites the span in place)",
        ));
    }
    None
}

/// openspec 1.0.0 ("The OPSX Release", PR #578) retired this managed block: it
/// writes no `AGENTS.md`, and `openspec update` removes authentic legacy
/// copies (fingerprint-gated). ddl never writes or requires it — a repo still
/// carrying the block gets one advisory naming the supported removal, whether
/// or not it is on the artifact layout.
fn retired_openspec_block_finding(text: &str, installed: bool) -> Option<LintResult> {
    const MARKER: &str = "OPENSPEC:START";
    if !text.contains(MARKER) {
        return None;
    }
    let message = format!(
        "AGENTS.md carries the retired {MARKER} managed block — openspec 1.0.0 \
         no longer publishes it"
    );
    Some(if installed {
        LintResult::with_fix(
            message,
            Severity::Warning,
            "openspec update (removes authentic legacy blocks)",
        )
    } else {
        LintResult::new(
            format!("{message} (openspec not installed)"),
            Severity::Warning,
        )
    })
}

/// Findings for an artifact-publishing tool. Presence of the artifact passes;
/// the layout it replaced is a migration advisory; neither file on a scoped
/// repo is a missing-artifact warning. A fix hint is emitted only when the
/// tool is installed, so doctor never names a command that cannot run.
fn artifact_findings(
    root: &Path,
    entry: &InstrumentationEntry,
    installed: bool,
) -> Vec<LintResult> {
    let (path, legacy, writer) = match entry.published {
        Instrumentation::Artifact {
            path,
            legacy,
            writer,
        } => (path, legacy, writer),
        Instrumentation::Block { .. } => return vec![],
    };
    let tool = entry.tool;
    let artifact = root.join(path).exists();
    let legacy_present = legacy.is_some_and(|(legacy_path, _)| root.join(legacy_path).exists());
    let (message, fix) = match (artifact, legacy_present) {
        (true, false) => return vec![],
        (true, true) => {
            let legacy_path = legacy.map(|(legacy_path, _)| legacy_path).unwrap_or(path);
            (
                format!(
                    "{tool} hybrid layout: {path} is authoritative — migrate and \
                     delete {legacy_path}"
                ),
                writer,
            )
        }
        (false, true) => {
            let (legacy_path, hint) = legacy.unwrap_or((path, writer));
            (
                format!(
                    "{tool} legacy layout: {legacy_path} is not read by {tool} 1.x — \
                     migrate it into {path}"
                ),
                hint,
            )
        }
        (false, false) => (
            format!("{tool} is scoped but {path} is missing — the tool published no artifact"),
            writer,
        ),
    };
    let finding = if installed {
        LintResult::with_fix(message, Severity::Warning, fix)
    } else {
        LintResult::new(
            format!("{message} ({tool} not installed)"),
            Severity::Warning,
        )
    };
    vec![finding]
}

/// Check that no ignore rule hides committed `.ddl/` state (spec
/// `dot-ddl` § Root rule hides committed state, task DDL-5e98.3.1): a root
/// or global ignore rule matching a git-tracked path under `.ddl/` makes
/// fresh clones unable to re-add that state, so the doctor must fail
/// naming the rule, its file, and the fix. `git check-ignore -v` is the
/// single arbiter — it resolves root, global excludesFile, and
/// `.git/info/exclude` rules with git's own precedence, so ddl never
/// re-implements gitignore semantics.
pub struct RepoDdlIgnoreCheck;

impl DoctorCheck for RepoDdlIgnoreCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.ddl-ignore"
    }
    fn description(&self) -> &'static str {
        "Check that no ignore rule hides committed .ddl/ state"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let tracked = std::process::Command::new("git")
            .args(["ls-files", "--", ".ddl/"])
            .current_dir(&root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        // The environment files are committed repository files (dot-ddl §
        // Environment Files, DDL-5e98.1.10): probe them even before their
        // first commit, when a rule would already hide them from fresh
        // clones.
        let env_files = [".ddl/tools.toml", ".ddl/tools.lock"];
        let mut paths: Vec<String> = if tracked.status.success() {
            String::from_utf8_lossy(&tracked.stdout)
                .lines()
                .map(str::to_string)
                .collect()
        } else {
            vec![]
        };
        for file in env_files {
            if root.join(file).exists() && !paths.iter().any(|p| p == file) {
                paths.push(file.to_string());
            }
        }
        if paths.is_empty() {
            return Ok(vec![]);
        }
        let mut findings = Vec::new();
        for path in &paths {
            let matched = std::process::Command::new("git")
                // `--no-index`: check-ignore skips tracked paths by
                // default, and the paths probed here ARE tracked — the
                // question is whether a rule shadows them for fresh clones.
                .args(["check-ignore", "-v", "--no-index", "--", path])
                .current_dir(&root)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .env_remove("GIT_INDEX_FILE")
                .output()
                .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            // Exit 0 = ignored, with `source:line:pattern<TAB>path` on stdout.
            if !matched.status.success() {
                continue;
            }
            let verdict = String::from_utf8_lossy(&matched.stdout);
            let Some((rule_part, _)) = verdict.trim().split_once('\t') else {
                continue;
            };
            let (source, pattern) = match rule_part.split_once(':') {
                Some((source, rest)) => match rest.rsplit_once(':') {
                    Some((_, pattern)) => (source, pattern),
                    None => (source, rest),
                },
                None => ("unknown", rule_part),
            };
            findings.push(LintResult::with_fix(
                format!(
                    "ignore rule `{pattern}` in {source} hides {path} — committed .ddl/ state must stay addable"
                ),
                Severity::Error,
                format!("remove `{pattern}` from {source} — machine-local ignores belong in .ddl/.gitignore"),
            ));
        }
        Ok(findings)
    }
}

/// The environment check (DDL-5e98.1.10, health § Environment Check,
/// version-management § Fleet Lockstep Policy): the nearest environment must
/// be executable as locked. A repo without `.ddl/tools.lock` has no
/// environment to verify — no findings.
pub struct RepoEnvCheck;

impl DoctorCheck for RepoEnvCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.env"
    }
    fn description(&self) -> &'static str {
        "Check the environment is executable as locked"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let Some(lock) = ToolsLock::load(&root.join(".ddl").join("tools.lock"))
            .ok()
            .flatten()
        else {
            return Ok(vec![]);
        };
        let Ok(home) = crate::store::ddl_home() else {
            return Ok(vec![]);
        };
        let store = crate::store::store_root(&home);
        let mut findings = Vec::new();

        // Store presence and digest verification for this machine's target:
        // a locked version absent from the store fails (health *Lock entry
        // missing from store*); an installed cargo/npm entry carries no
        // cross-machine digest and is listed as `Unverified-build` without
        // failing (*Clean environment*).
        let target_key = crate::store::current_target_key();
        for (tool, entry) in &lock.tools {
            let Some(target_key) = target_key.as_deref() else {
                break;
            };
            // The self row: ddl's own install guard refuses self
            // store-writes (platform::resolve self-name message), so the
            // store can never hold ddl. The running binary is the row's
            // proof: matching version satisfies it silently, a mismatch
            // gets an advisory naming both.
            if crate::platform::is_self_name(tool) {
                if entry.version != crate::VERSION {
                    findings.push(LintResult::new(
                        format!(
                            "{tool} {} is locked, but the running ddl is {} — \
                             the store cannot hold ddl (self-install guard); \
                             upgrade the environment or re-run under the \
                             locked version",
                            entry.version,
                            crate::VERSION
                        ),
                        Severity::Advisory,
                    ));
                }
                continue;
            }
            let Some(target_entry) = entry.targets.get(target_key) else {
                continue;
            };
            let entry_path = crate::store::entry_path(&store, tool, &entry.version, target_key);
            if !crate::store::entry_installed(&entry_path) {
                findings.push(LintResult::with_fix(
                    format!(
                        "{tool} {} is locked but missing from the store ({}) — this environment cannot run it as locked",
                        entry.version,
                        entry_path.display()
                    ),
                    Severity::Error,
                    "ddl sync",
                ));
                continue;
            }
            let identity = read_store_identity(&entry_path);
            let verified = identity.as_ref().and_then(|i| i.sha256.as_deref());
            match (target_entry.sha256.as_deref(), verified) {
                (Some(expected), Some(actual)) => {
                    // DDL-ajw: both recorded digests must parse as SHA-256 —
                    // a corrupt lock or identity is its own finding, never a
                    // silent pass.
                    match (
                        crate::manifest::lock_sha256(expected),
                        crate::manifest::lock_sha256(actual),
                    ) {
                        (Ok(expected), Ok(actual)) if expected != actual => {
                            findings.push(LintResult::with_fix(
                                format!(
                                    "{tool} {} is stored with a digest that does not match the lock — \
                                     the entry was not installed from the locked artifact",
                                    entry.version
                                ),
                                Severity::Error,
                                "ddl sync",
                            ));
                        }
                        (Err(e), _) | (_, Err(e)) => findings.push(LintResult::with_fix(
                            format!(
                                "{tool} {} records a malformed sha256 ({e}) — \
                                 the lock or the store identity is corrupt",
                                entry.version
                            ),
                            Severity::Error,
                            "ddl sync",
                        )),
                        _ => {}
                    }
                }
                (_, None) => findings.push(LintResult::new(
                    format!(
                        "{tool} {} is installed as {} (a cargo/npm build carries no \
                         cross-machine sha256)",
                        entry.version,
                        crate::store::UNVERIFIED_BUILD
                    ),
                    Severity::Advisory,
                )),
                _ => {}
            }
        }

        // Local-checkout installs (health *Local-checkout install detected*):
        // an agent that ran `cargo install --path` shadows the locked version
        // with whatever the checkout builds.
        findings.extend(local_checkout_findings());

        // Fleet lockstep (version-management § Fleet Lockstep Policy): the
        // lock equals the fleet pins unless `[diverge]` declares otherwise.
        // Doctor resolves the pins offline (cache → embedded), never a fetch.
        let pins = offline_fleet_pins(&home);
        let diverge = diverge_reasons(&root);
        for (tool, entry) in &lock.tools {
            let Some((_, pin)) = pins.iter().find(|(name, _)| name == tool) else {
                continue;
            };
            if pin == &entry.version {
                continue;
            }
            findings.push(match diverge.get(tool) {
                Some(reason) => LintResult::new(
                    format!(
                        "{tool} locks {} while the fleet pins name {pin} — declared \
                         divergence: {reason}",
                        entry.version
                    ),
                    Severity::Advisory,
                ),
                None => LintResult::with_fix(
                    format!(
                        "{tool} locks {} but the fleet pins name {pin} — undeclared \
                         divergence; upgrade to the fleet pins or declare the divergence \
                         under [diverge] in .ddl/tools.toml",
                        entry.version
                    ),
                    Severity::Warning,
                    format!("ddl upgrade {tool}"),
                ),
            });
        }
        Ok(findings)
    }
}

/// The `identity.json` of a store entry, when present and parsable.
fn read_store_identity(entry: &Path) -> Option<crate::store::StoreIdentity> {
    let text = std::fs::read_to_string(entry.join(crate::store::IDENTITY_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// The fleet pins as doctor sees them — `<ddl home>/fleet-pins-cache.toml`
/// when one exists, else the copy embedded in this ddl. Never a fetch: a
/// doctor run must not stall on the network.
fn offline_fleet_pins(home: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(home.join(crate::fleet_pins::CACHE_FILE))
        .map(|text| crate::manifest::parse_fleet_pins(&text))
        .unwrap_or_else(|_| crate::fleet_pins::embedded_pins())
}

/// The `[diverge]` table of the repo's `.ddl/tools.toml`: tool → recorded
/// reason. A missing or unparsable declaration diverges nothing.
fn diverge_reasons(root: &Path) -> std::collections::BTreeMap<String, String> {
    #[derive(serde::Deserialize, Default)]
    struct DivergeTable {
        #[serde(default)]
        diverge: std::collections::BTreeMap<String, String>,
    }
    std::fs::read_to_string(root.join(".ddl/tools.toml"))
        .ok()
        .and_then(|text| toml::from_str::<DivergeTable>(&text).ok())
        .map(|table| table.diverge)
        .unwrap_or_default()
}

/// One `cargo install --list` row of a managed tool: the tool, its crate
/// name and, for a local-checkout install, the checkout path.
struct CargoInstall {
    tool: &'static str,
    crate_name: &'static str,
    checkout: Option<String>,
}

/// Parse `cargo install --list`: rows are `crate vX.Y.Z:` (registry install)
/// or `crate vX.Y.Z (/path/to/checkout):` (built from a local checkout).
/// A crate maps to a managed tool only through the registry's
/// `crate_name`, so binary-distributed tools (bd, sad) never match.
fn parse_cargo_install_list(output: &str) -> Vec<CargoInstall> {
    let mut installs = Vec::new();
    for line in output.lines() {
        let Some(row) = line.trim().strip_suffix(':') else {
            continue;
        };
        let (name_version, checkout) = match row.split_once(" (") {
            Some((head, tail)) => (head, tail.strip_suffix(')').map(str::to_string)),
            None => (row, None),
        };
        let crate_name = name_version.split_whitespace().next().unwrap_or("");
        if let Some(tool) = MANAGED_TOOLS
            .iter()
            .find(|t| !t.crate_name.is_empty() && t.crate_name == crate_name)
        {
            installs.push(CargoInstall {
                tool: tool.name,
                crate_name: tool.crate_name,
                checkout,
            });
        }
    }
    installs
}

/// The local-checkout findings: one warning per managed tool `cargo install
/// --list` reports from a local path, naming the tool, the path and the
/// `[dev]` override plus `cargo uninstall` remediation.
fn local_checkout_findings() -> Vec<LintResult> {
    let output = std::process::Command::new("cargo")
        .args(["install", "--list"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).to_string());
    let Some(output) = output else {
        return vec![];
    };
    parse_cargo_install_list(&output)
        .into_iter()
        .filter_map(|install| {
            let checkout = install.checkout?;
            Some(LintResult::with_fix(
                format!(
                    "{} is installed from a local checkout at {checkout} — the checkout \
                     build shadows the locked version",
                    install.tool
                ),
                Severity::Warning,
                format!(
                    "declare a [dev] override in that tool's repository, then \
                     cargo uninstall {}",
                    install.crate_name
                ),
            ))
        })
        .collect()
}

/// A managed tool's legacy root state dir (`".wai"`), `None` for
/// non-relocatable tools: the registry's phase-1 legacy config when it
/// carries one, else the relocation dir dotted — bd's tracked `.beads/`
/// store is phase-2 relocation state, so the registry deliberately lists no
/// phase-1 config for it (platform::tool `Relocation` docs).
fn legacy_state_dir(tool: &Tool) -> Option<String> {
    let dir = tool.relocation.dir()?;
    Some(match tool.relocation.legacy() {
        Some(legacy) => legacy.to_string(),
        None => format!(".{dir}"),
    })
}

/// Tracked paths under any of `prefixes` in one `git ls-files` pass — the
/// tracked-vs-untracked split decides between the D5 failure shapes.
fn tracked_under(
    root: &Path,
    prefixes: &[String],
) -> std::result::Result<Vec<String>, Box<dyn std::error::Error>> {
    if prefixes.is_empty() {
        return Ok(vec![]);
    }
    let out = std::process::Command::new("git")
        .arg("ls-files")
        .arg("--")
        .args(prefixes)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
    Ok(if out.status.success() {
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    } else {
        vec![]
    })
}

/// The top-level entries a legacy dir still holds — directories with a
/// trailing `/`, capped, so the left-behind failure names what `ddl
/// migrate --local` still has to move.
fn leftover_entries(dir: &Path) -> String {
    const CAP: usize = 5;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return "unreadable contents".to_string();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            match entry.file_type().map(|t| t.is_dir()) {
                Ok(true) => format!("{name}/"),
                _ => name,
            }
        })
        .collect();
    if names.len() > CAP {
        let rest = names.len() - CAP;
        names.truncate(CAP);
        names.push(format!("+{rest} more"));
    }
    names.join(", ")
}

/// The root-clean relocation check (spec health § Root Clean Check, dot-ddl
/// § Native Relocation "Both locations present" / "Machine-local state left
/// behind", design D5; DDL-5e98.3.6).
///
/// Per relocatable tool with its legacy root state dir still on disk:
/// tracked state at BOTH locations FAILs (D5 — the tool reads only
/// `.ddl/<dir>/` and ddl never merges). Everything only a checkout's disk
/// can know is Advisory since DDL-3jm9.4 — the standard gate must decide
/// from tracked files alone, which a fresh clone of the same commit
/// reproduces; doctor still reports it: `.ddl/<dir>/` tracked with only
/// untracked or ignored leftovers at the legacy path names them and
/// `ddl migrate --local` (this clone has not finished the move), a locked
/// version meeting the tool's floor points at `ddl migrate`, a version
/// below it reports informationally (renders pass-level) naming the floor.
/// A leftover `versions.ddl.toml` beside the tracked `.ddl/tools.toml`
/// warns; a root with every relocatable tool moved and the pins file
/// retired passes.
pub struct RepoRootCleanCheck;

impl DoctorCheck for RepoRootCleanCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.root-clean"
    }
    fn description(&self) -> &'static str {
        "Check legacy root tool state against the .ddl/ relocation"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let lock = ToolsLock::load(&root.join(".ddl").join("tools.lock"))
            .ok()
            .flatten();
        let mut findings = Vec::new();

        if root.join("versions.ddl.toml").exists() && root.join(".ddl/tools.toml").exists() {
            findings.push(LintResult::with_fix(
                "versions.ddl.toml still pins tools at the root while .ddl/tools.toml is the \
                 tracked pin source — retire the legacy pins file with ddl migrate",
                Severity::Warning,
                "ddl migrate",
            ));
        }

        for tool in MANAGED_TOOLS {
            let Some(dir) = tool.relocation.dir() else {
                continue;
            };
            let Some(legacy) = legacy_state_dir(tool) else {
                continue;
            };
            let legacy_path = root.join(&legacy);
            if !legacy_path.exists() {
                continue;
            }
            let name = tool.name;
            let tracked = tracked_under(&root, &[legacy.to_string(), format!(".ddl/{dir}")])?;
            let at = |prefix: &str| {
                tracked
                    .iter()
                    .any(|p| p == prefix || p.starts_with(&format!("{prefix}/")))
            };
            let (legacy_tracked, ddl_tracked) = (at(&legacy), at(&format!(".ddl/{dir}")));
            if ddl_tracked {
                let verdict = if legacy_tracked {
                    LintResult::with_fix(
                        format!(
                            "{name} state is tracked in BOTH {legacy}/ and .ddl/{dir}/ — the \
                             tool reads only .ddl/{dir}/ and ddl does not merge the two \
                             locations"
                        ),
                        Severity::Error,
                        "keep one location and remove the other by hand — merging tool state \
                         (databases, ledgers) would corrupt it",
                    )
                } else {
                    // Disk-only leftovers the commit does not carry: advisory,
                    // since the gate reads tracked files alone (DDL-3jm9.4).
                    LintResult::with_fix(
                        format!(
                            "{legacy}/ still holds machine-local state ({}) left behind after \
                             the tracked {name} state moved to .ddl/{dir}/ — this clone has \
                             not finished the move; finish it with ddl migrate --local",
                            leftover_entries(&legacy_path)
                        ),
                        Severity::Advisory,
                        "ddl migrate --local",
                    )
                };
                findings.push(verdict);
                continue;
            }
            let relocatable_now = match lock.as_ref().and_then(|l| l.tools.get(name)) {
                Some(entry) => tool.relocation_dir(&entry.version).is_some(),
                None => matches!(tool.relocation, Relocation::EnvOnly { .. }),
            };
            if relocatable_now {
                // Nothing tracked at either location — the finding hangs on
                // this checkout's legacy dir and lock, so advisory
                // (DDL-3jm9.4); doctor keeps surfacing it.
                findings.push(LintResult::with_fix(
                    format!(
                        "{legacy}/ still holds {name} state at the root and {name}'s locked \
                         version meets its relocation floor — relocate it into .ddl/{dir}/ \
                         with ddl migrate"
                    ),
                    Severity::Advisory,
                    "ddl migrate",
                ));
            } else {
                let Relocation::At { floor, .. } = tool.relocation else {
                    continue;
                };
                findings.push(LintResult::new(
                    format!(
                        "{legacy}/ holds {name} state at the root — informational: {name} \
                         relocates into .ddl/{dir}/ once its locked version reaches floor \
                         {floor}; nothing to migrate yet"
                    ),
                    Severity::Advisory,
                ));
            }
        }
        Ok(findings)
    }
}

/// Check the repo's .gitignore coverage of tool data dirs (DDL-6zn.5).
pub struct RepoGitignoreCheck;

impl DoctorCheck for RepoGitignoreCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.gitignore"
    }
    fn description(&self) -> &'static str {
        "Check that tool data dirs are gitignored in this repo"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let path = root.join(".gitignore");
        let text = path
            .exists()
            .then(|| std::fs::read_to_string(&path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let existing: Vec<String> = text
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .collect();
        Ok(crate::gates::GITIGNORE_TOOL_DIR_ENTRIES
            .iter()
            .filter(|e| !existing.contains(&e.to_string()))
            .map(|e| {
                LintResult::with_fix(
                    format!("{e} not gitignored"),
                    Severity::Warning,
                    "ddl init --gates",
                )
            })
            .collect())
    }
}

/// The default/vague share (percent, rounded to nearest) above which the
/// measurement's wording names the excess (DDL-8e1k). Chosen 30%: below
/// the 2026-12 fleet baseline (47%) and ddl's own 39% (105/270), so the
/// line marks repos meaningfully better than today's fleet instead of
/// naming every repo from day one, while still flagging a repo where a
/// third of closes carry no rationale. Advisory either way — EGRP G10
/// reads the trend of this number, never a hard gate.
const CLOSE_EVIDENCE_WARN_PCT: usize = 30;

/// Advisory close-evidence measurement (DDL-8e1k): the EGRP G10 baseline.
///
/// Over the repo's CLOSED bug+task tickets (epics and other types are
/// outside the denominator; opens are not closes), what share of close
/// reasons is missing/empty, bd's default `Closed`, vague-only, or under
/// 20 chars — the "default/vague rate" the autonomy levels are baselined
/// from (fleet 2026-12: 47%, ddl: 105/270 = 39%).
///
/// The predicate reuses DDL-myoo's classifier reject half
/// ([`is_default_or_vague`]) — no second vague-word list; the 20-char
/// floor is the classifier's own typed-reason minimum, not a new
/// convention.
///
/// Verdict is ALWAYS [`Severity::Advisory`], never blocking: the numbers
/// go in the detail of a pass-level item (decision 2026-12-11 — no new
/// JSON keys, `ddl doctor --strict` must not trip on a measurement), and
/// the message wording says "over the warn line" once the share crosses
/// [`CLOSE_EVIDENCE_WARN_PCT`]. A missing export skips with a reason —
/// the tracked-export invariant is `ddl.repo.beads-export`'s job, not a
/// warning here.
pub struct RepoCloseEvidenceCheck;

impl DoctorCheck for RepoCloseEvidenceCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.close-evidence"
    }
    fn description(&self) -> &'static str {
        "Report the default/vague close rate over closed bugs and tasks"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let export = root.join(issues_jsonl(&root));
        if !export.is_file() {
            return Ok(vec![LintResult::new(
                "skipped: no .beads/issues.jsonl to measure — `bd export` writes it",
                Severity::Advisory,
            )]);
        }
        let jsonl = std::fs::read_to_string(&export)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let (total, vague) = close_evidence_stats(&jsonl);
        if total == 0 {
            return Ok(vec![LintResult::new(
                "skipped: no closed bug/task closes in .beads/issues.jsonl",
                Severity::Advisory,
            )]);
        }
        Ok(vec![LintResult::new(
            close_evidence_message(total, vague),
            Severity::Advisory,
        )])
    }
}

/// (closed bugs+tasks total, default/vague among them) over one
/// `parse_issues` pass — the doctor budget (<2s) is one linear scan, no
/// git subprocesses: a reason's SHA citation may be unresolvable and it
/// still carries rationale text.
fn close_evidence_stats(jsonl: &str) -> (usize, usize) {
    let mut total = 0;
    let mut vague = 0;
    for record in parse_issues(jsonl) {
        let typed_close = record.status.eq_ignore_ascii_case(CLOSED)
            && matches!(record.issue_type.as_str(), "bug" | "task");
        if !typed_close {
            continue;
        }
        total += 1;
        vague += usize::from(is_default_or_vague(record.close_reason.as_deref()));
    }
    (total, vague)
}

/// The measurement line (DDL-8e1k): `close evidence: N/M closes carry a
/// reason (x% default/vague)`, plus the over-threshold wording once the
/// default/vague share crosses [`CLOSE_EVIDENCE_WARN_PCT`]. Percent
/// rounds to nearest, so the ddl repo's own 105/270 renders as the
/// recorded 39% baseline. `total` must be positive — the caller skips a
/// 0/0 repo.
fn close_evidence_message(total: usize, vague: usize) -> String {
    let carrying = total - vague;
    let pct = (vague * 100 + total / 2) / total;
    let line =
        format!("close evidence: {carrying}/{total} closes carry a reason ({pct}% default/vague)");
    if pct > CLOSE_EVIDENCE_WARN_PCT {
        format!("{line} — over the {CLOSE_EVIDENCE_WARN_PCT}% warn line")
    } else {
        line
    }
}

/// The close-reason citation share (percent, rounded to nearest) below
/// which the citation measurement names the shortfall (DDL-c0a9.3).
/// Chosen 50%: below the fleet default, so the line marks repos whose
/// closes cite less than half the time instead of naming every repo
/// from day one — a baseline to read trends against, not a gate.
const COMMIT_CITATION_WARN_PCT: usize = 50;

/// The unknown-provenance share (percent, rounded to nearest) above
/// which the provenance measurement names the excess (DDL-c0a9.3).
/// Chosen 40%: a baseline the EGRP G10 reads the trend of, advisory
/// either way — never a gate.
const BUG_PROVENANCE_WARN_PCT: usize = 40;

/// Advisory commit-citation measurement (DDL-c0a9.3, EGRP G10): over the
/// repo's CLOSED bug+task tickets (epics and other types are outside the
/// denominator; opens are not closes), what share of close reasons cites
/// a ticket id that exists in the tracked export.
///
/// The predicate is the commit-citation gate's own (DDL-c0a9.1), not a
/// re-typed pattern: [`extract_citations`] yields the candidate ids and
/// existence in the export qualifies them — prose hyphens (`no-db`)
/// extract candidates too and never read as citations, exactly the
/// qualification the gate applies to commit messages.
///
/// Verdict is ALWAYS [`Severity::Advisory`], never blocking: the numbers
/// go in the detail of a pass-level item (decision 2026-12-11 — no new
/// JSON keys, `ddl doctor --strict` must not trip on a measurement), and
/// the wording names the shortfall once the citing share falls under
/// [`COMMIT_CITATION_WARN_PCT`]. A missing export skips with a reason —
/// the tracked-export invariant is `ddl.repo.beads-export`'s job.
pub struct RepoCommitCitationCheck;

impl DoctorCheck for RepoCommitCitationCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.commit-citation"
    }
    fn description(&self) -> &'static str {
        "Report the close-reason citation rate over closed bugs and tasks"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let export = root.join(issues_jsonl(&root));
        if !export.is_file() {
            return Ok(vec![LintResult::new(
                "skipped: no .beads/issues.jsonl to measure — `bd export` writes it",
                Severity::Advisory,
            )]);
        }
        let jsonl = std::fs::read_to_string(&export)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let records = parse_issues(&jsonl);
        let (total, citing) = commit_citation_stats(&records);
        if total == 0 {
            return Ok(vec![LintResult::new(
                "skipped: no closed bug/task closes in .beads/issues.jsonl",
                Severity::Advisory,
            )]);
        }
        Ok(vec![LintResult::new(
            commit_citation_message(total, citing),
            Severity::Advisory,
        )])
    }
}

/// (closed bugs+tasks total, close reasons citing a known ticket) over
/// one `parse_issues` pass — the doctor budget (<2s) is one linear
/// scan, no git subprocesses. The id set spans the whole export (any
/// status, any type): the same store the commit-citation gate resolves
/// citations against.
fn commit_citation_stats(records: &[BeadRecord]) -> (usize, usize) {
    let known: HashSet<&str> = records.iter().map(|record| record.id.as_str()).collect();
    let mut total = 0;
    let mut citing = 0;
    for record in records {
        let typed_close = record.status.eq_ignore_ascii_case(CLOSED)
            && matches!(record.issue_type.as_str(), "bug" | "task");
        if !typed_close {
            continue;
        }
        total += 1;
        citing += usize::from(cites_known_ticket(&known, record.close_reason.as_deref()));
    }
    (total, citing)
}

/// Whether a close reason cites a ticket id that exists in the export —
/// the commit-citation gate's own predicate: [`extract_citations`] for
/// the candidate pattern, membership in the id set for the
/// qualification, so a prose hyphen (`no-db`) or an unknown id never
/// reads as a citation.
fn cites_known_ticket(known: &HashSet<&str>, reason: Option<&str>) -> bool {
    reason.is_some_and(|reason| {
        extract_citations(reason)
            .iter()
            .any(|id| known.contains(id.as_str()))
    })
}

/// The measurement line (DDL-c0a9.3): `commit citations: N/M closes cite
/// a ticket (x% cite)`, plus the under-threshold wording once the citing
/// share falls below [`COMMIT_CITATION_WARN_PCT`]. Percent rounds to
/// nearest. `total` must be positive — the caller skips a 0/0 repo.
fn commit_citation_message(total: usize, citing: usize) -> String {
    let pct = (citing * 100 + total / 2) / total;
    let line = format!("commit citations: {citing}/{total} closes cite a ticket ({pct}% cite)");
    if pct < COMMIT_CITATION_WARN_PCT {
        format!("{line} — under the {COMMIT_CITATION_WARN_PCT}% warn line")
    } else {
        line
    }
}

/// Advisory bug-provenance measurement (DDL-c0a9.3, EGRP G10): over the
/// repo's CLOSED bugs (epics and tasks are outside the denominator),
/// what share declares no usable `found_by` — the field absent, not a
/// string, or a value outside DDL-c0a9.2's legal set
/// ([`FOUND_BY_VALUES`], which excludes `unknown` itself, so an unknown
/// origin counts here).
///
/// The channel set is the provenance gate's own ([`FIELD_FOUND_BY`] +
/// [`FOUND_BY_VALUES`]) — no second list; anything the gate would reject
/// reads as unknown provenance, the share the autonomy levels are
/// baselined from.
///
/// Verdict is ALWAYS [`Severity::Advisory`], never blocking: the numbers
/// go in the detail of a pass-level item (decision 2026-12-11 — no new
/// JSON keys, `ddl doctor --strict` must not trip on a measurement), and
/// the wording names the excess once the unknown share rises over
/// [`BUG_PROVENANCE_WARN_PCT`]. A missing export skips with a reason.
pub struct RepoBugProvenanceCheck;

impl DoctorCheck for RepoBugProvenanceCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.bug-provenance"
    }
    fn description(&self) -> &'static str {
        "Report the unknown found_by share over closed bugs"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let export = root.join(issues_jsonl(&root));
        if !export.is_file() {
            return Ok(vec![LintResult::new(
                "skipped: no .beads/issues.jsonl to measure — `bd export` writes it",
                Severity::Advisory,
            )]);
        }
        let jsonl = std::fs::read_to_string(&export)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let records = parse_issues(&jsonl);
        let (total, unknown) = bug_provenance_stats(&records);
        if total == 0 {
            return Ok(vec![LintResult::new(
                "skipped: no closed bugs in .beads/issues.jsonl",
                Severity::Advisory,
            )]);
        }
        Ok(vec![LintResult::new(
            bug_provenance_message(total, unknown),
            Severity::Advisory,
        )])
    }
}

/// (closed bugs total, found_by absent or outside the legal set) over
/// one `parse_issues` pass — the doctor budget (<2s) is one linear
/// scan, no git subprocesses.
fn bug_provenance_stats(records: &[BeadRecord]) -> (usize, usize) {
    let mut total = 0;
    let mut unknown = 0;
    for record in records {
        if record.status.eq_ignore_ascii_case(CLOSED) && record.issue_type == "bug" {
            total += 1;
            unknown += usize::from(found_by_is_unknown(record));
        }
    }
    (total, unknown)
}

/// `found_by` reads unknown when the field is absent, not a string, or
/// outside [`FOUND_BY_VALUES`] — the gate's legal channels are the only
/// known provenance (`unknown` itself is outside the set).
fn found_by_is_unknown(record: &BeadRecord) -> bool {
    let declared = record
        .metadata
        .as_ref()
        .and_then(|meta| meta.get(FIELD_FOUND_BY))
        .and_then(serde_json::Value::as_str);
    !declared.is_some_and(|value| FOUND_BY_VALUES.contains(&value))
}

/// The measurement line (DDL-c0a9.3): `bug provenance: N/M bugs declare
/// found_by (x% unknown)`, plus the over-threshold wording once the
/// unknown share rises over [`BUG_PROVENANCE_WARN_PCT`]. Percent rounds
/// to nearest. `total` must be positive — the caller skips a 0/0 repo.
fn bug_provenance_message(total: usize, unknown: usize) -> String {
    let known = total - unknown;
    let pct = (unknown * 100 + total / 2) / total;
    let line = format!("bug provenance: {known}/{total} bugs declare found_by ({pct}% unknown)");
    if pct > BUG_PROVENANCE_WARN_PCT {
        format!("{line} — over the {BUG_PROVENANCE_WARN_PCT}% warn line")
    } else {
        line
    }
}

/// Check architecture-enforcement readiness (dulce-de-leche#154).
///
/// Fires only where the gate stack lives (a `pretender.toml` exists —
/// otherwise `ddl.repo.gates` already owns the wiring debt). Notifications
/// name exactly what must change for the crystal/fluid rule to be
/// enforced, not merely wired:
///
/// - malformed `pretender.toml`: `ddl init --gates` refuses it (the
///   testaruda#111 posture); doctor must not pretend it reads.
/// - `mode` other than `gate`: boundary findings only hard-fail in
///   gate mode; tiered silently degrades to advisory.
/// - no `[[boundaries]]` table: the rule is undeclared.
/// - `[[boundaries]]` declared but `src/features`/`src/core` absent: the
///   table addresses paths that do not exist.
/// - `versions.ddl.toml` pins predating enforcement (pretender 0.15.0,
///   testaruda 0.5.12): the wiring would run binaries that cannot enforce.
pub struct RepoEnforcementCheck;

/// Versions below which the gate stack cannot enforce boundaries.
const ENFORCEMENT_MINIMUMS: &[(&str, &str)] = &[("pretender", "0.15.0"), ("testaruda", "0.5.12")];

fn stale_enforcement_pins(pins_text: &str) -> Vec<String> {
    let Ok(pins) = toml::from_str::<toml::Value>(pins_text) else {
        return vec![];
    };
    let mut stale = Vec::new();
    for (tool, min) in ENFORCEMENT_MINIMUMS {
        let Some(current) = pins.get(*tool).and_then(|v| v.as_str()) else {
            continue;
        };
        match (semver::Version::parse(current), semver::Version::parse(min)) {
            (Ok(cur), Ok(min)) if cur < min => {
                stale.push(format!("{tool} {current} (enforcement needs {min})"))
            }
            _ => {}
        }
    }
    stale
}

impl DoctorCheck for RepoEnforcementCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.enforcement"
    }
    fn description(&self) -> &'static str {
        "Check that architecture boundaries are declared and enforceable"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let path = root.join("pretender.toml");
        if !path.exists() {
            return Ok(vec![]);
        }
        let content = std::fs::read_to_string(&path)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let parsed = toml::from_str::<toml::Value>(&content);
        if parsed.is_err() {
            return Ok(vec![LintResult::with_fix(
                "pretender.toml is malformed — gate wiring cannot read it",
                Severity::Warning,
                "fix or remove pretender.toml; ddl init --gates refuses to overwrite it",
            )]);
        }
        let parsed = parsed.unwrap();

        let mut findings = Vec::new();
        // The live knob is [pretender].mode (PretenderSection); there is
        // no [check] table in the schema.
        let mode = parsed
            .get("pretender")
            .and_then(|c| c.get("mode"))
            .and_then(|m| m.as_str());
        if mode != Some("gate") {
            findings.push(LintResult::with_fix(
                format!(
                    "boundary enforcement inactive: mode is {} — findings only hard-fail in gate mode",
                    mode.map(|m| format!("`{m}`")).unwrap_or_else(|| "unset".into()))
                ,
                Severity::Warning,
                "set mode = \"gate\" in pretender.toml, or rerun ddl init --gates",
            ));
        }
        let has_boundaries = parsed.get("boundaries").is_some();
        if !has_boundaries {
            findings.push(LintResult::with_fix(
                "no [[boundaries]] table — the crystal/fluid rule is undeclared",
                Severity::Warning,
                "declare [[boundaries]] (from = \"src/features/*\", \
                 may_use = [\"src/core/**\"]) or rerun ddl init --gates",
            ));
        } else if !root.join("src/features").exists() || !root.join("src/core").exists() {
            findings.push(LintResult::with_fix(
                "boundaries declared but the features/core layout is missing",
                Severity::Warning,
                "scaffold src/features/ and src/core/ (ddl init --gates does it)",
            ));
        }
        for pins_file in ["versions.ddl.toml", ".ddl/tools.toml"] {
            let Ok(text) = std::fs::read_to_string(root.join(pins_file)) else {
                continue;
            };
            let stale = stale_enforcement_pins(&text);
            if !stale.is_empty() {
                findings.push(LintResult::with_fix(
                    format!(
                        "pins predate boundary enforcement: {} — the gate would run binaries that cannot enforce",
                        stale.join(", ")
                    ),
                    Severity::Warning,
                    format!("bump {pins_file} to pretender 0.15.0 / testaruda 0.5.12"),
                ));
                break; // one pins notice is enough; the declaration is the fix site
            }
        }
        Ok(findings)
    }
}

/// Check the repo's version pins (DDL-6zn.5, DDL-abwi).
///
/// Only meaningful for Rust repos (a `Cargo.toml` at the repo root):
/// the standardization policy pins ecosystem CI installs. The committed
/// declaration `.ddl/tools.toml` is the pin source; the legacy
/// `versions.ddl.toml` satisfies the check too (absent-ok once a
/// declaration exists — `ddl migrate` retires it). Non-Rust repos emit
/// nothing.
pub struct RepoPinsCheck;

impl DoctorCheck for RepoPinsCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.pins"
    }
    fn description(&self) -> &'static str {
        "Check that ecosystem CI installs are pinned in this repo"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        if !root.join("Cargo.toml").exists() {
            return Ok(vec![]);
        }
        if root.join("versions.ddl.toml").exists() || root.join(".ddl/tools.toml").exists() {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::with_fix(
            "no pin source — versions.ddl.toml (or a .ddl/tools.toml declaration) is missing, \
             CI installs are unpinned",
            Severity::Warning,
            "declare pins in .ddl/tools.toml or add versions.ddl.toml \
             (docs/standardization.md §4)",
        )])
    }
}

/// Check the repo's fleet-standard license posture (DDL-rod).
///
/// A LICENSE file must exist at the repo root; when the repo is Rust
/// (has `Cargo.toml`), the LICENSE text must also agree with the declared
/// `license` field — the gently audit class (declared MIT, upstream port
/// actually GPL-2.0-or-later) is mechanically detectable as a mismatch.
pub struct RepoLicenseCheck;

impl DoctorCheck for RepoLicenseCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.license"
    }
    fn description(&self) -> &'static str {
        "Check that LICENSE exists and matches Cargo.toml's license field"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let license_path = ["LICENSE", "LICENSE.md", "LICENSE.txt"]
            .iter()
            .map(|f| root.join(f))
            .find(|p| p.exists());
        let cargo_toml = root
            .join("Cargo.toml")
            .exists()
            .then(|| std::fs::read_to_string(root.join("Cargo.toml")))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let declared = cargo_toml.as_deref().and_then(declared_license);
        let mut problems = Vec::new();
        let Some(path) = license_path else {
            problems.push(LintResult::with_fix(
                "LICENSE missing at repo root",
                Severity::Warning,
                "add a LICENSE file (docs/standardization.md §fleet-compliance)",
            ));
            return Ok(problems);
        };
        let text = std::fs::read_to_string(&path)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        match declared {
            None if cargo_toml.is_some() => problems.push(LintResult::with_fix(
                "Cargo.toml declares no license field",
                Severity::Warning,
                "set package.license (docs/standardization.md §fleet-compliance)",
            )),
            Some(decl) if !license_text_matches(&decl, &text) => {
                problems.push(LintResult::with_fix(
                    format!("LICENSE text does not match declared license {decl}"),
                    Severity::Warning,
                    "reconcile LICENSE with Cargo.toml license (docs/standardization.md §fleet-compliance)",
                ));
            }
            _ => {}
        }
        Ok(problems)
    }
}

/// Read the `license = "…"` field out of a Cargo.toml, if any.
fn declared_license(cargo_toml: &str) -> Option<String> {
    cargo_toml.lines().find_map(|line| {
        let t = line.trim();
        t.strip_prefix("license =")
            .map(|rest| rest.trim().trim_matches('"').trim_matches('\'').to_string())
            .filter(|s| !s.is_empty())
    })
}

/// Best-effort match of a LICENSE file's text against a declared SPDX id.
/// Unknown ids (and `OR`/`WITH` expressions) pass — only the well-known
/// fleet licenses are mechanically verifiable.
fn license_text_matches(declared: &str, text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    let d = declared.to_ascii_lowercase();
    if d.contains(" or ") || d.contains(" with ") {
        return true;
    }
    if d.starts_with("gpl-2") {
        t.contains("gnu general public license") && t.contains("version 2")
    } else if d.starts_with("gpl-3") {
        t.contains("gnu general public license") && t.contains("version 3")
    } else if d.starts_with("apache") {
        t.contains("apache license")
    } else if d.starts_with("mit") {
        t.contains("mit license") || t.contains("permission is hereby granted")
    } else {
        true
    }
}

/// Check that rustfmt is gated somewhere mechanical (DDL-rod).
///
/// The gently audit class: no `fmt`/`fmt-check` just recipes, no rustfmt in
/// CI, no fmt gate in lefthook — the repo silently opted out. The justfile
/// `fmt-check` recipe is the fleet's canonical gate surface.
pub struct RepoFmtCheck;

impl DoctorCheck for RepoFmtCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.fmt"
    }
    fn description(&self) -> &'static str {
        "Check that rustfmt is gated (fmt-check recipe in justfile)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        if !root.join("Cargo.toml").exists() {
            return Ok(vec![]);
        }
        let justfile = root
            .join("justfile")
            .exists()
            .then(|| std::fs::read_to_string(root.join("justfile")))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let gated = justfile
            .as_deref()
            .map(|t| t.lines().any(|l| l.trim().starts_with("fmt-check")))
            .unwrap_or(false);
        if gated {
            Ok(vec![])
        } else {
            Ok(vec![LintResult::with_fix(
                "rustfmt not gated — no fmt-check recipe in justfile",
                Severity::Warning,
                "add fmt/fmt-check recipes (docs/standardization.md §fleet-compliance)",
            )])
        }
    }
}

/// Check that lefthook chains the beads hooks (DDL-rod, the DDL-0tp class).
///
/// When lefthook replaces the bd shim it must chain `bd hooks run` for both
/// pre-commit and pre-push, or beads checks silently stop running.
pub struct RepoBdHookChainCheck;

impl DoctorCheck for RepoBdHookChainCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.bd-hooks"
    }
    fn description(&self) -> &'static str {
        "Check that lefthook chains `bd hooks run` for pre-commit and pre-push"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let content = root
            .join("lefthook.yml")
            .exists()
            .then(|| std::fs::read_to_string(root.join("lefthook.yml")))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let Some(text) = content else {
            // RepoGatesCheck already flags a missing lefthook.yml; the bd
            // chain check has nothing extra to say without it.
            return Ok(vec![]);
        };
        let missing: Vec<&str> = ["pre-commit", "pre-push"]
            .into_iter()
            .filter(|h| !text.contains(&format!("bd hooks run {h}")))
            .collect();
        if missing.is_empty() {
            Ok(vec![])
        } else {
            Ok(vec![LintResult::with_fix(
                format!(
                    "lefthook does not chain `bd hooks run {}`",
                    missing.join(", ")
                ),
                Severity::Warning,
                "ddl init --gates",
            )])
        }
    }
}

/// Check that a CHANGELOG.md exists at the repo root (DDL-rod).
pub struct RepoChangelogCheck;

impl DoctorCheck for RepoChangelogCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.changelog"
    }
    fn description(&self) -> &'static str {
        "Check that CHANGELOG.md exists at the repo root"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        if root.join("CHANGELOG.md").exists() {
            Ok(vec![])
        } else {
            Ok(vec![LintResult::with_fix(
                "CHANGELOG.md missing at repo root",
                Severity::Warning,
                "add CHANGELOG.md (docs/standardization.md §fleet-compliance)",
            )])
        }
    }
}

/// Check the repo's beads tracked-export invariant (DDLBeads).
///
/// The 2026-10 sweep found three failure shapes across the workspace:
/// db-mode configs never flipped to no-db, exports missing entirely
/// (funkalization), and exports present but untracked/stale (gently,
/// uarup). This check flags all of them with their one-line fixes.
///
/// The store it judges is wherever the tracked export lives — `.beads/`
/// legacy, `.ddl/beads/` relocated (DDL-3jm9.2) — never a hard-coded
/// legacy path, so findings and fixes name the real paths. Its verdict
/// reads the store's gitignored `config.yaml`, so it is machine-local by
/// construction and stays out of the standard gate (DDL-3jm9.4); doctor
/// keeps reporting it.
pub struct RepoBeadsExportCheck;

impl DoctorCheck for RepoBeadsExportCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.beads-export"
    }
    fn description(&self) -> &'static str {
        "Check that the beads store's issues.jsonl exists, is tracked, and is fresh"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        // DDL-3jm9.2: judge the store the repo actually uses — wherever
        // `issues_jsonl` resolves the tracked export — never a hard-coded
        // legacy `.beads/` a moved repo no longer holds. config.yaml, the
        // embedded DB and the export all live beside the store file.
        let store = root.join(crate::gates::issues_jsonl(&root));
        let store_arg = store
            .strip_prefix(&root)
            .unwrap_or(&store)
            .display()
            .to_string();
        let Some(beads_dir) = store.parent() else {
            return Ok(vec![]);
        };
        if !beads_dir.is_dir() {
            return Ok(vec![]);
        }
        let config_path = beads_dir.join("config.yaml");
        let config = config_path
            .exists()
            .then(|| std::fs::read_to_string(&config_path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let config_no_db = config
            .as_deref()
            .is_some_and(|t| t.lines().any(|l| l.trim_start().starts_with("no-db: true")));
        let jsonl_lines = store
            .exists()
            .then(|| std::fs::read_to_string(&store).map(|t| t.lines().count()))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let tracked = genesis::git::tracked(&root, &store).ok();
        let bd_count = crate::gates::find_in_path("bd").and_then(|bd| {
            std::process::Command::new(bd)
                .arg("count")
                .current_dir(&root)
                .stdin(std::process::Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .trim()
                        .parse::<u64>()
                        .ok()
                })
        });
        let input = crate::gates::BeadsExportProblemsInput {
            beads_dir_exists: true,
            config_exists: config.is_some(),
            config_no_db,
            embeddeddolt_exists: beads_dir.join("embeddeddolt").is_dir(),
            issues_jsonl_exists: store.is_file(),
            issues_jsonl_tracked: tracked,
            issues_jsonl_lines: jsonl_lines,
            bd_count,
        };
        Ok(crate::gates::detect_beads_export_problems(&input)
            .into_iter()
            .map(|problem| {
                LintResult::with_fix(
                    problem,
                    Severity::Warning,
                    format!("bd export -o {store_arg} && git add -f {store_arg}"),
                )
            })
            .collect())
    }
}

/// Check the repo's beads ticket-schema validation invariant: bd must
/// refuse ticket creations whose metadata violates the schema
/// (validation.metadata.mode: error + fields, bd 1.3.0+). Unarmed
/// validation is hygiene (Warning), not a status-pipeline failure: bd
/// keeps working, it just accepts non-conforming tickets. The config it
/// reads sits beside the repo's real store — `.beads/config.yaml` legacy,
/// `.ddl/beads/config.yaml` relocated (DDL-3jm9.2) — and findings name
/// that path; the verdict hinges on a gitignored file, so the check is
/// out of the standard gate (DDL-3jm9.4) and doctor keeps reporting it.
pub struct RepoBeadsValidationCheck;

impl DoctorCheck for RepoBeadsValidationCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.beads-validation"
    }
    fn description(&self) -> &'static str {
        "Check that the beads config.yaml arms bd ticket-schema validation (mode: error + fields)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        // DDL-3jm9.2: the validation block lives in the config beside the
        // store the repo actually uses, never at a hard-coded legacy
        // `.beads/` a moved repo no longer holds.
        let store = root.join(crate::gates::issues_jsonl(&root));
        let Some(beads_dir) = store.parent() else {
            return Ok(vec![]);
        };
        if !beads_dir.is_dir() {
            return Ok(vec![]);
        }
        let config_path = beads_dir.join("config.yaml");
        let config = config_path
            .exists()
            .then(|| std::fs::read_to_string(&config_path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let config_name = config_path
            .strip_prefix(&root)
            .unwrap_or(&config_path)
            .display()
            .to_string();
        Ok(
            crate::gates::detect_beads_validation_problems_at(config.as_deref(), &config_name)
                .into_iter()
                .map(|(problem, fix)| LintResult::with_fix(problem, Severity::Warning, fix))
                .collect(),
        )
    }
}

/// Check that incitaciones skills are installed globally.
pub struct IncitacionesSkillsCheck;

impl DoctorCheck for IncitacionesSkillsCheck {
    fn name(&self) -> &'static str {
        "ddl.incitaciones-skills"
    }
    fn description(&self) -> &'static str {
        "Check that incitaciones skills are installed globally"
    }
    fn run(
        &self,
        _repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let status = crate::skills::skill_status();
        if status.global_version.is_some() {
            // DDL-6zn.4: installed-globally is a pass, not an Advisory→Warn.
            Ok(vec![])
        } else if let Some(ver) = status.local_version {
            Ok(vec![LintResult::new(
                format!(
                    "incitaciones skills only local (npm:{ver}) — run `npx incitaciones install --global` for all projects",
                    ver = ver
                ),
                Severity::Warning,
            )])
        } else {
            Ok(vec![LintResult::new(
                "incitaciones skills not installed — run `npx incitaciones install --global`",
                Severity::Warning,
            )])
        }
    }
}

/// Detect a `core.hooksPath` that points nowhere (DDL-cm1d).
///
/// The DDL-uce recurrence class: a copied or renamed checkout left a stale
/// repo-local `core.hooksPath` at a nonexistent path, so NO git hook ran in
/// that checkout — the whole gate chain (lefthook, bd validation, kaya
/// capture) was silently dead while every other sibling repo stayed healthy.
/// The recurrence risk is per-clone, which is exactly what a per-repo doctor
/// check can catch at every doctor run.
///
/// Reads the effective `core.hooksPath` (repo-local and global, as git
/// resolves it), expands `~/`, resolves a relative value against the repo
/// root (git's hook lookup behavior), and flags a value whose directory does
/// not exist at `Severity::Error` — with no hooksPath at all (the common
/// state) it emits nothing. Extended (DDL-sl9, relocate-tool-state-into-dot-ddl
/// task 5.3): a missing dir at or under a relocatable tool's legacy root
/// state path is the clone that pulled the relocation commit, so the fix is
/// `ddl migrate --local` — that command sets `core.hooksPath` to the new
/// location; any other stale value keeps the manual config fix.
pub struct RepoHooksPathCheck;

impl DoctorCheck for RepoHooksPathCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.hooks-path"
    }
    fn description(&self) -> &'static str {
        "Detect a core.hooksPath that points nowhere (hooks silently dead)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let out = std::process::Command::new("git")
            .args(["config", "--get", "core.hooksPath"])
            .current_dir(&root)
            .output()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if value.is_empty() {
            return Ok(dead_hooks(&root));
        }
        // git expands a leading `~/` in core.hooksPath against the user home.
        let expanded = if value == "~" || value.starts_with("~/") {
            match std::env::var_os("HOME") {
                Some(home) => std::path::PathBuf::from(home).join(value.trim_start_matches("~/")),
                None => std::path::PathBuf::from(&value),
            }
        } else {
            std::path::PathBuf::from(&value)
        };
        // A relative hooksPath is resolved by git against the repo root.
        let target = if expanded.is_absolute() {
            expanded
        } else {
            root.join(expanded)
        };
        if target.exists() {
            return Ok(dead_hooks(&root));
        }
        let relocation = MANAGED_TOOLS.iter().any(|tool| {
            legacy_state_dir(tool).is_some_and(|legacy| target.starts_with(root.join(&legacy)))
        });
        Ok(vec![LintResult::with_fix(
            if relocation {
                format!(
                    "core.hooksPath '{value}' points nowhere — the hooks moved into .ddl/ with \
                     the relocation and this clone still points at the legacy path; no git \
                     hook runs in this checkout"
                )
            } else {
                format!(
                    "core.hooksPath '{value}' points nowhere — no git hook (gates, \
                     bd validation, record capture) runs in this checkout"
                )
            },
            Severity::Error,
            if relocation {
                "ddl migrate --local"
            } else {
                "fix: git config core.hooksPath <existing dir> or unset it \
                 (per-clone risk — a copied .git/config carried the stale value)"
            },
        )])
    }
}

/// Hooks declared in `lefthook.yml` that git never runs here (DDL-khio):
/// no executable shim calling lefthook in the effective hooks directory.
/// A directory check is not enough — bd installs its own shims there, and
/// `lefthook install` refuses while `core.hooksPath` is set, so a declared
/// hook can stay dead in a directory that looks healthy.
fn dead_hooks(root: &Path) -> Vec<LintResult> {
    const GIT_HOOKS: [&str; 7] = [
        "pre-commit",
        "prepare-commit-msg",
        "commit-msg",
        "post-commit",
        "pre-push",
        "post-merge",
        "post-checkout",
    ];
    let Ok(config) = std::fs::read_to_string(root.join("lefthook.yml")) else {
        return vec![];
    };
    // Resolves core.hooksPath, `~` and linked worktrees.
    let hooks_dir = match std::process::Command::new("git")
        .args(["rev-parse", "--git-path", "hooks"])
        .current_dir(root)
        .output()
    {
        Ok(out) if out.status.success() => {
            root.join(String::from_utf8_lossy(&out.stdout).trim_end())
        }
        _ => return vec![],
    };
    let dead: Vec<&str> = config
        .lines()
        .filter_map(|line| line.split_once(':').map(|(key, _)| key))
        .filter(|key| GIT_HOOKS.contains(key) && !is_live_shim(&hooks_dir.join(key)))
        .collect();
    if dead.is_empty() {
        return vec![];
    }
    vec![LintResult::with_fix(
        format!(
            "hook(s) declared in lefthook.yml never run in this checkout: {} — no lefthook shim \
             in {}",
            dead.join(", "),
            hooks_dir.display()
        ),
        Severity::Warning,
        "lefthook install --force",
    )]
}

/// An executable hook file that hands over to lefthook.
fn is_live_shim(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0) {
            return false;
        }
    }
    std::fs::read_to_string(path).is_ok_and(|text| text.contains("lefthook"))
}

/// Surface the post-commit gate-guard's warning log (DDL-12ar).
///
/// The guard cannot block (post-commit runs after the commit already
/// landed), so its durable signal is the append-only log it writes into
/// the git dir (`<git-dir>/ddl/gate-warn.log`): one line per commit that
/// landed without the pre-commit chain running. A non-empty log means
/// gate-free commits happened in this checkout — surfaced here so
/// `ddl doctor` reports them even when nobody watched the commit output.
/// Advisory: entries persist until the log is removed, so the finding
/// stays until someone acts on it (verify the named commits, then delete
/// the log to acknowledge).
pub struct RepoGateGuardCheck;

impl DoctorCheck for RepoGateGuardCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.gate-guard"
    }
    fn description(&self) -> &'static str {
        "Surface gate-guard warnings (commits that landed without the pre-commit chain)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let out = std::process::Command::new("git")
            .args(["rev-parse", "--absolute-git-dir"])
            .current_dir(&root)
            .output()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        if !out.status.success() {
            return Ok(vec![]);
        }
        let git_dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let log = std::path::Path::new(&git_dir)
            .join("ddl")
            .join("gate-warn.log");
        let Ok(text) = std::fs::read_to_string(&log) else {
            // No log = no recorded skip. The log's existence is the signal;
            // a missing marker dir is the healthy steady state.
            return Ok(vec![]);
        };
        let entries: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if entries.is_empty() {
            return Ok(vec![]);
        }
        let last = entries.last().copied().unwrap_or_default();
        Ok(vec![LintResult::with_fix(
            format!(
                "{} gate-guard warning(s) on record — commit(s) landed here without the \
                 pre-commit chain running; last: {last}",
                entries.len()
            ),
            Severity::Warning,
            "verify the named commits' gates manually (or re-run them and amend), then \
             delete <git-dir>/ddl/gate-warn.log to acknowledge",
        )])
    }
}

/// Check that the repo wires the standard `just ci` gate (DDL-9kz.6.1).
///
/// The fleet standard runs every gate through `just ci` (parity between
/// local and CI, docs/standardization.md §9). A repo with no justfile, or a
/// justfile without a `ci` recipe, silently opts out of the standard gate
/// while still looking ddl-initialized. Advisory: not every repo must adopt
/// just, but the choice should be visible to the doctor reader.
pub struct RepoJustCiCheck;

impl DoctorCheck for RepoJustCiCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.just-ci"
    }
    fn description(&self) -> &'static str {
        "Check that the repo's justfile carries the standard ci recipe"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let path = ["justfile", "Justfile", ".justfile"]
            .iter()
            .map(|f| root.join(f))
            .find(|p| p.is_file());
        let Some(path) = path else {
            return Ok(vec![LintResult::with_fix(
                "no justfile — the standard 'just ci' gate is not wired",
                Severity::Warning,
                "add a justfile with a ci recipe (docs/standardization.md §9)",
            )]);
        };
        let text = std::fs::read_to_string(&path)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let has_ci = text.lines().any(|line| {
            let line = line.trim_start();
            // recipe syntax: `ci:` or `ci args:`, optional `@` prefix,
            // and `just ci` inside a recipe line also implies it (aliases).
            if line.starts_with('#')
                || line.starts_with('@') && !line.trim_start_matches('@').starts_with("ci")
            {
                return false;
            }
            let stripped = line.trim_start_matches('@');
            let mut tokens = stripped.split_whitespace();
            let head = tokens.next().unwrap_or("");
            head == "ci:" || head == "ci"
        }) || text.lines().any(|l| l.contains("just ci"));
        if has_ci {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::with_fix(
            "justfile has no ci recipe — the standard gate recipe is missing",
            Severity::Warning,
            "add a ci recipe running the standard pipeline (docs/standardization.md §9)",
        )])
    }
}

/// Check the README front-door contract (DDL-udq, docs/standardization.md §5.1).
///
/// Mandatory for every ddl-managed tool (recommended elsewhere): a cold
/// reader must be able to decide, run once, and find recurring answers from
/// the README alone. The check verifies the required section headings of the
/// v0.4 front-door contract and aggregates every miss into one finding that
/// names them all — the fix points at the canonical skeleton.
pub struct RepoReadmeFrontdoorCheck;

impl DoctorCheck for RepoReadmeFrontdoorCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.readme-frontdoor"
    }
    fn description(&self) -> &'static str {
        "Check README against the front-door contract (§5.1)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let path = ["README.md", "readme.md", "Readme.md"]
            .iter()
            .map(|f| root.join(f))
            .find(|p| p.is_file());
        let Some(path) = path else {
            return Ok(vec![LintResult::with_fix(
                "no README.md — the front door is missing entirely (§5.1)",
                Severity::Warning,
                "add a README.md per the §5.1 front-door skeleton",
            )]);
        };
        let text = std::fs::read_to_string(&path)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let headings: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("## "))
            .map(|h| h.trim())
            .collect();
        let has = |needle: &str| headings.iter().any(|h| h.starts_with(needle));
        let mut missing = Vec::new();
        // 3. When to use
        if !has("When to use") {
            missing.push("## When to use");
        }
        // 4. Install (accept the common 'Installation' spelling)
        if !has("Install") {
            missing.push("## Install");
        }
        // 5. Quick start
        if !has("Quick start") {
            missing.push("## Quick start");
        }
        // 6. Common workflows
        if !has("Common workflows") {
            missing.push("## Common workflows");
        }
        // 7. Commands
        if !has("Commands") {
            missing.push("## Commands");
        }
        // 8. FAQ — inline section or a link to the faq/troubleshooting page
        if !has("FAQ")
            && !text.contains("docs/src/faq.md")
            && !text.contains("docs/src/troubleshooting.md")
        {
            missing.push("## FAQ (or a docs/src/faq.md|troubleshooting.md link)");
        }
        if missing.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::with_fix(
            format!(
                "README front door is missing required §5.1 sections: {}",
                missing.join(", ")
            ),
            Severity::Warning,
            "fill the sections per the §5.1 canonical skeleton (docs/standardization.md §5.1)",
        )])
    }
}

/// The number of undeclared signals named before the nudge truncates
/// (DDL-c0a9.19): five keeps the one-line advisory readable.
const SERVICE_ENV_NUDGE_CAP: usize = 5;

/// Advisory env-signal declaration nudge (DDL-c0a9.19).
///
/// The service-env probe (src/e2e/service_env.rs) can only hold when
/// every env signal the repo reads is declared to it; this check runs the
/// same scanner ([`crate::dot_ddl::used_signals`]) at doctor time and
/// names the used-but-undeclared signals — var + file — so a repo
/// declares them before the probe ever runs. Advisory either way: usage
/// is evidence, not a violation, and a repo with no declared service-env
/// probe gets the same nudge (declaring is the fix). Committed sources
/// only, bounded to `src/` + justfiles — no subprocesses, no network.
pub struct RepoServiceEnvCheck;

impl DoctorCheck for RepoServiceEnvCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.service-env"
    }
    fn description(&self) -> &'static str {
        "Nudge when env usage signals are not declared to a service-env probe"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let undeclared = undeclared_env_signals(&root);
        if undeclared.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::new(
            service_env_nudge_message(&undeclared),
            Severity::Advisory,
        )])
    }
}

/// Used signals minus the declared set. An unreadable or missing
/// `.ddl/config.toml` declares nothing — the nudge is exactly the push to
/// declare.
fn undeclared_env_signals(root: &Path) -> Vec<EnvSignal> {
    let declared = std::fs::read_to_string(<DdlConfig as genesis::config::ConfigFile>::path(
        &root.join(".ddl"),
    ))
    .ok()
    .and_then(|text| toml::from_str::<DdlConfig>(&text).ok())
    .map(|config| crate::dot_ddl::declared_signals(&config.e2e.probes))
    .unwrap_or_default();
    crate::dot_ddl::used_signals(root)
        .into_iter()
        .filter(|signal| !declared.contains(&signal.name))
        .collect()
}

/// The one-line advisory: var + file for up to [`SERVICE_ENV_NUDGE_CAP`]
/// signals, then the remaining count and the declaring fix.
fn service_env_nudge_message(undeclared: &[EnvSignal]) -> String {
    let named: Vec<String> = undeclared
        .iter()
        .take(SERVICE_ENV_NUDGE_CAP)
        .map(|signal| format!("{} ({})", signal.name, signal.file))
        .collect();
    let mut line = format!(
        "env signals used but not declared to any service-env probe: {}",
        named.join(", ")
    );
    if undeclared.len() > SERVICE_ENV_NUDGE_CAP {
        line.push_str(&format!(
            " (+{} more)",
            undeclared.len() - SERVICE_ENV_NUDGE_CAP
        ));
    }
    line.push_str(
        " — declare them in [[e2e.probes]] (id = \"service-env\", env = […]) \
in .ddl/config.toml",
    );
    line
}

// ── Status-pipeline checks (DDL-852c, openspec tasks 2.2) ────────────
// Unlike the hygiene checks above (warning-only), the status-pipeline
// checks FAIL (`Severity::Error`): they guard the tracked brief/export/
// record contract, and `ddl doctor --strict` exits non-zero on them.
// All freshness verdicts are content-diff based (D2) — never timestamps.

/// Feed stores whose tracked presence obliges a status record (D1: a
/// record is owed exactly when there is committed state to orient on).
const TRACKED_FEED_STORES: &[&str] = &[".beads/issues.jsonl", "BRIEF.md", "BRIEF.json"];

/// Whether any feed's tracked store file is known to git (content-based:
/// `git ls-files`, never timestamps).
fn tracked_brief_or_beads_store(root: &Path) -> bool {
    TRACKED_FEED_STORES
        .iter()
        .any(|p| genesis::git::tracked(root, std::path::Path::new(p)).unwrap_or(false))
}

/// The `.ddl/` manifest when present; `None` scopes the feed obtainment
/// to "nothing installed" (every feed then reports `unavailable` and the
/// freshness verdict conservatively passes — a missing manifest is the
/// dot-ddl check's finding, not this one's).
fn ddl_manifest(root: &Path) -> Option<crate::manifest::Manifest> {
    crate::manifest::Manifest::load(&root.join(".ddl").join("manifest.json")).ok()
}

/// Check that the status record exists where it is owed and that its
/// feeds are fresh by CONTENT DIFF (DDL-852c task 2.2, design D2).
///
/// - record missing + tracked brief/beads store → FAIL: run the refresh
///   ordering ([`crate::repo_status::STATUS_ORDERING_MESSAGE`] is the
///   prescribed sentence, shared with the gate and `--refresh` output).
/// - record present → each recorded feed's committed artifact is
///   re-obtained fresh through the phase-1 obtainers and compared with
///   the volatile-field normalization; a non-empty diff is FAIL, one
///   finding naming every stale feed. A feed whose producer cannot be
///   obtained (not installed, no brief) passes conservatively — absence
///   of comparison evidence is not staleness.
/// - record missing + nothing tracked → PASS (nothing to orient on).
///
/// Never derives a verdict from file timestamps: the may-be-stale
/// display heuristic lives in `ddl status`, not here.
pub struct RepoStatusFreshCheck;

impl DoctorCheck for RepoStatusFreshCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.status-fresh"
    }
    fn description(&self) -> &'static str {
        "Check that the status record exists and its feeds are fresh by content diff"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let ddl_dir = root.join(".ddl");
        let record_file = crate::repo_status::record_path(&ddl_dir);
        if !record_file.exists() {
            if tracked_brief_or_beads_store(&root) {
                return Ok(vec![LintResult::with_fix(
                    format!(
                        "no status record at {} but a tracked brief/beads store exists — clones and CI have no freshness verdict; {}",
                        record_file.display(),
                        crate::repo_status::STATUS_ORDERING_MESSAGE
                    ),
                    Severity::Error,
                    "ddl status --refresh",
                )]);
            }
            return Ok(vec![]);
        }
        let record = crate::repo_status::load_record(&record_file).map_err(
            |e| -> Box<dyn std::error::Error> {
                format!("status record unreadable at {}: {e}", record_file.display()).into()
            },
        )?;

        // Authoritative content-diff verdicts: re-obtain every feed fresh
        // (the obtainers compare committed artifacts vs fresh output with
        // volatile fields normalized — D2) and match by feed name.
        let manifest = ddl_manifest(&root);
        let installed = |name: &str| manifest.as_ref().is_some_and(|m| m.is_installed(name));
        let ctx = crate::repo_status::FeedContext {
            repo_root: root.clone(),
            ddl_dir: ddl_dir.clone(),
            podras_installed: installed("podras"),
            bd_installed: installed("bd"),
            openspec_installed: installed("openspec"),
        };
        let fresh = crate::repo_status::obtain_all(&ctx);
        let stale: Vec<String> = record
            .data
            .feeds
            .iter()
            .filter_map(|feed| {
                let verdict = fresh
                    .iter()
                    .find(|f| f.name == feed.name)
                    .filter(|f| f.is_available())
                    .and_then(|f| f.staleness())?;
                (verdict == crate::repo_status::Staleness::Stale).then(|| feed.name.clone())
            })
            .collect();
        if stale.is_empty() {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::with_fix(
            format!(
                "status record feeds are stale by content diff ({}) — {}",
                stale.join(", "),
                crate::repo_status::STATUS_ORDERING_MESSAGE
            ),
            Severity::Error,
            "ddl status --refresh",
        )])
    }

    fn auto_fixable(&self) -> bool {
        true
    }

    /// DDL-852c task 2.3: the applied fix for a stale or missing record is
    /// exactly the `--refresh` ordering (`run_refresh`), never a partial
    /// repair — obtain → `podras brief --write` → `bd export` → record
    /// rewrite, under the manifest lock.
    fn fix(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let manifest = ddl_manifest(&root).ok_or_else(|| -> Box<dyn std::error::Error> {
            "no `.ddl/manifest.json` — run `ddl init` first".into()
        })?;
        crate::repo_status::run_refresh(&root, &root.join(".ddl"), &manifest)
            .map(|report| {
                let obtained = report.record.data.feeds.len();
                vec![LintResult::new(
                    format!(
                        "status record refreshed via the obtain-and-write ordering ({obtained} feeds; record at {})",
                        crate::repo_status::record_path(&root.join(".ddl")).display()
                    ),
                    Severity::Advisory,
                )]
            })
            .map_err(|e| -> Box<dyn std::error::Error> { e.to_string().into() })
    }
}

/// Check that the repo's AGENTS.md beads blocks state the export/sync
/// semantics (DDL-852c task 2.2, DDL-4jvz task 3.3 check side; widened
/// scan per DDL-os27).
///
/// FAIL when ANY AGENTS.md line — in the ddl-managed
/// `BEADS-SEMANTICS` span, a bd-generated legacy `BEADS INTEGRATION`
/// block, or loose prose — claims `.beads/issues.jsonl` is the source
/// of truth: the export is a committed OUTPUT of `bd export` (the live
/// per-machine DB is the store, git is the sync), and that
/// contradiction is the exact class that misleads agents into treating
/// the jsonl as writable state. The fix hint distinguishes owners: a
/// claim inside the managed span is rewritten by `ddl init --gates`; a
/// claim outside it lives in a bd-owned block that init must not
/// rewrite, so the hint is a manual/bd-side edit. A line that negates
/// the claim ("issues.jsonl is an export, not the source of truth")
/// is a correct disclaimer, not a contradiction. PASS when no line
/// claims it, including repos with no beads block at all (writing the
/// block is `ddl init --gates` wiring's job). A managed span that
/// merely drifted from the canonical text is reported (warning) via
/// [`crate::gates::detect_beads_semantics_block_problems`].
pub struct RepoBeadsBlockCheck;

/// True when the line claims `.beads/issues.jsonl` is the source of
/// truth. A negation token before the claim (`not`, `never`, `n't`)
/// marks a correct statement — "issues.jsonl is an export, not the
/// source of truth" — rather than a contradiction; the claim itself
/// ("… committed to git — the source of truth") carries no negation.
fn claims_export_is_source_of_truth(line: &str) -> bool {
    let lower = line.to_lowercase();
    let Some(claim_at) = lower.find("source of truth") else {
        return false;
    };
    if !lower.contains("issues.jsonl") {
        return false;
    }
    !lower[..claim_at]
        .split_whitespace()
        .any(|token| token == "not" || token == "never" || token.ends_with("n't"))
}

impl DoctorCheck for RepoBeadsBlockCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.beads-block"
    }
    fn description(&self) -> &'static str {
        "Check that the AGENTS.md beads-semantics block states the export/sync semantics"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let agents_path = root.join("AGENTS.md");
        let Some(text) = agents_path
            .exists()
            .then(|| std::fs::read_to_string(&agents_path))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?
        else {
            // No AGENTS.md: no beads block exists — pass (absence is the
            // wiring's finding, not a semantics contradiction).
            return Ok(vec![]);
        };
        // Managed-span byte range, when the marker is present: a claim
        // inside it is rewritten by `ddl init --gates`; a claim outside
        // it (bd-generated legacy block, DDL-os27) is not.
        let managed = text
            .find(crate::installer::BEADS_SEMANTICS_MARKER)
            .map(|begin| {
                let end_marker = "<!-- BEADS-SEMANTICS:END -->";
                let end = text[begin..]
                    .find(end_marker)
                    .map_or(text.len(), |idx| begin + idx + end_marker.len());
                (begin, end)
            });
        // Scan the WHOLE file: the live contradiction class lives in the
        // bd-generated `BEADS INTEGRATION v:1` blocks (DDL-os27), which
        // sit outside the managed span — scanning only the span PASSed
        // every fleet repo carrying them. A claim may also be
        // soft-wrapped across two lines (subject ends one line, "is the
        // source of truth" starts the next), so each line is also tested
        // joined with its successor; a negation in the joined sentence
        // ("don't treat JSONL as the source of truth") still passes.
        let lines: Vec<&str> = text.lines().collect();
        let mut offset = 0usize;
        let mut finding: Option<(String, bool)> = None;
        for (i, line) in lines.iter().enumerate() {
            let joined = |line: &str| -> Option<String> {
                let next = *lines.get(i + 1)?;
                if !line.contains("issues.jsonl")
                    || !next.to_lowercase().contains("source of truth")
                {
                    return None;
                }
                Some(format!("{line} {}", next.trim()))
            };
            let claim = if claims_export_is_source_of_truth(line) {
                Some((*line).to_string())
            } else {
                joined(line).filter(|j| claims_export_is_source_of_truth(j))
            };
            if let Some(claim) = claim {
                let in_managed = managed.is_some_and(|(s, e)| offset >= s && offset < e);
                finding = Some((claim, in_managed));
                break;
            }
            offset += line.len() + 1;
        }
        if let Some((claim, in_managed)) = finding {
            let (detail, fix) = if in_managed {
                (
                    format!(
                        "AGENTS.md beads-semantics block claims `.beads/issues.jsonl` is the source of truth (\"{}\") — the export is the committed output of `bd export`, never the source of truth (the live bd database is the store; git is the sync)",
                        claim.trim()
                    ),
                    "ddl init --gates".to_string(),
                )
            } else {
                (
                    format!(
                        "AGENTS.md beads block claims `.beads/issues.jsonl` is the source of truth (\"{}\") — the claim sits outside the ddl-managed span in a bd-generated block; the export is the committed output of `bd export`, never the source of truth (the live bd database is the store; git is the sync)",
                        claim.trim()
                    ),
                    "edit the bd-generated beads block by hand or via bd — state the export/sync semantics (live per-machine DB is the store; `.beads/issues.jsonl` is the committed export; git is the sync); `ddl init --gates` only appends the managed span and cannot rewrite a bd-owned block"
                        .to_string(),
                )
            };
            return Ok(vec![LintResult::with_fix(detail, Severity::Error, fix)]);
        }
        // No contradiction: report a span drifted from the canonical text.
        Ok(
            crate::gates::detect_beads_semantics_block_problems(Some(&text))
                .into_iter()
                .map(|problem| LintResult::with_fix(problem, Severity::Warning, "ddl init --gates"))
                .collect(),
        )
    }
}

/// Check that the brief-drift gate is armed where a brief render is
/// committed (DDL-852c task 2.2, DDL-4jvz, design D6).
///
/// Content-based on BOTH sides, never timestamps: a render is committed
/// when `BRIEF.md`/`BRIEF.json` is git-tracked
/// ([`crate::gates::GateCommands::brief_render_tracked`]); the gate is
/// present when the lefthook pre-commit managed span carries the
/// `ddl-brief-drift` entry. FAIL (render committed, gate absent) means a
/// render can drift silently into commits; PASS with no render
/// (beads-only repos keep the export-drift guard) or with the gate armed.
pub struct RepoBriefDriftGateCheck;

impl DoctorCheck for RepoBriefDriftGateCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.brief-drift-gate"
    }
    fn description(&self) -> &'static str {
        "Check that the brief-drift gate is armed where a brief render is committed"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let commands = crate::gates::GateCommands::for_repo(&root);
        if commands.brief_drift.is_empty() {
            // No render committed → no gate obligation ("no render, no
            // gate", DDL-4jvz). A config-disabled entry resolves to empty
            // here too: the repo owns that opt-out.
            return Ok(vec![]);
        }
        let lefthook = root.join("lefthook.yml");
        let content = lefthook
            .exists()
            .then(|| std::fs::read_to_string(&lefthook))
            .transpose()
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
        let start_marker = format!("{}pre-commit)", crate::gates::MARKER_START_PREFIX);
        let end_marker = format!("{}pre-commit)", crate::gates::MARKER_END_PREFIX);
        let gate_present = content.as_deref().is_some_and(|text| {
            text.find(&start_marker)
                .map(|begin| {
                    text[begin..].find(&end_marker).is_some_and(|end| {
                        text[begin..begin + end + end_marker.len()].contains("ddl-brief-drift:")
                    })
                })
                .unwrap_or(false)
        });
        if gate_present {
            return Ok(vec![]);
        }
        Ok(vec![LintResult::with_fix(
            "a brief render is committed (BRIEF.md/BRIEF.json tracked) but the lefthook pre-commit managed span has no ddl-brief-drift gate — a drifted render can be committed silently",
            Severity::Error,
            "ddl init --gates",
        )])
    }
}

/// Check for hand-written status artifacts at the repo root (DDL-852c
/// task 2.2, DDL-qfc5 decision input).
///
/// WARN (never fail): the `AGENT-SUMMARY.md` class — root-level
/// hand-maintained status files that duplicate what the managed record
/// maintains. Each is listed with its last-commit date; the decision to
/// archive it out of the repo root or adopt it into the managed pipeline
/// is a human one, so no fix command is attached.
pub struct RepoUnmanagedArtifactsCheck;

impl DoctorCheck for RepoUnmanagedArtifactsCheck {
    fn name(&self) -> &'static str {
        "ddl.repo.unmanaged-status-artifacts"
    }
    fn description(&self) -> &'static str {
        "List hand-written status artifacts at the repo root (DDL-qfc5)"
    }
    fn run(
        &self,
        repo_root: &Path,
    ) -> std::result::Result<Vec<LintResult>, Box<dyn std::error::Error>> {
        let Some(root) = find_git_root(repo_root) else {
            return Ok(vec![]);
        };
        let artifacts = crate::repo_status::detect_unmanaged_status_artifacts(&root);
        if artifacts.is_empty() {
            return Ok(vec![]);
        }
        let listed: Vec<String> = artifacts
            .iter()
            .map(|a| {
                format!(
                    "{} (last commit {})",
                    a.path.display(),
                    a.last_commit_date.as_deref().unwrap_or("untracked")
                )
            })
            .collect();
        Ok(vec![LintResult::new(
            format!(
                "unmanaged status artifacts at the repo root: {} — archive them out of the repo root or adopt them into the managed pipeline (`ddl status --refresh` maintains the record)",
                listed.join("; ")
            ),
            Severity::Warning,
        )])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_repo() -> (tempfile::TempDir, std::path::PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap();
        (temp, root)
    }

    fn run_check(check: &dyn DoctorCheck, root: &std::path::Path) -> Vec<LintResult> {
        check.run(root).expect("check must not error")
    }

    // DDL-12ar: ddl.repo.gate-guard

    #[test]
    fn gate_guard_passes_without_a_warning_log() {
        let (_t, root) = git_repo();
        let out = run_check(&RepoGateGuardCheck, &root);
        assert!(out.is_empty(), "no log = no recorded skip: {out:?}");
    }

    #[test]
    fn gate_guard_surfaces_recorded_gate_free_commits() {
        let (_t, root) = git_repo();
        let out = std::process::Command::new("git")
            .args(["rev-parse", "--absolute-git-dir"])
            .current_dir(&root)
            .output()
            .unwrap();
        let gd = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let dir = std::path::Path::new(&gd).join("ddl");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("gate-warn.log"),
            "2026-01-01T00:00:00Z ddl-gate-guard: gate marker ABSENT — the pre-commit chain did not run for this commit (head=abc)\n",
        )
        .unwrap();
        let findings = run_check(&RepoGateGuardCheck, &root);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0]
                .message
                .contains("1 gate-guard warning(s) on record"),
            "the finding counts the entries: {:?}",
            findings[0].message
        );
        assert!(
            findings[0].message.contains("gate marker ABSENT"),
            "the finding surfaces the last entry verbatim: {:?}",
            findings[0].message
        );
    }

    // DDL-cm1d: ddl.repo.hooks-path

    #[test]
    fn hooks_path_ok_when_effective_value_resolves() {
        let (_t, root) = git_repo();
        // The check reads the EFFECTIVE config (repo-local + global). This
        // assertion therefore covers both "unset everywhere" and "a valid
        // machine-global value (e.g. ~/.git-hooks, this dev machine)" — a
        // dangling global value can only be reproduced with env mutation
        // and is out of unit-test reach; the dangling LOCAL case (the
        // DDL-uce class) is the next test.
        let out = run_check(&RepoHooksPathCheck, &root);
        assert!(out.is_empty(), "valid/unset hooksPath must pass: {out:?}");
    }

    #[test]
    fn hooks_path_rejects_nowhere_local() {
        let (_t, root) = git_repo();
        std::process::Command::new("git")
            .args(["config", "core.hooksPath", "/nonexistent/ddl-uce-case"])
            .current_dir(&root)
            .status()
            .unwrap();
        let out = run_check(&RepoHooksPathCheck, &root);
        assert!(
            !out.is_empty(),
            "hooksPath pointing at a nonexistent path must be flagged"
        );
        assert!(matches!(out[0].severity, Severity::Error));
    }

    #[test]
    fn hooks_path_ok_when_directory_exists() {
        let (_t, root) = git_repo();
        std::fs::create_dir_all(root.join("hooks-dir")).unwrap();
        std::process::Command::new("git")
            .args(["config", "core.hooksPath", "hooks-dir"])
            .current_dir(&root)
            .status()
            .unwrap();
        let out = run_check(&RepoHooksPathCheck, &root);
        assert!(out.is_empty(), "existing hooks dir must pass: {out:?}");
    }

    #[test]
    fn hooks_path_nowhere_outside_legacy_keeps_config_fix() {
        let (_t, root) = git_repo();
        std::process::Command::new("git")
            .args(["config", "core.hooksPath", "gone-hooks"])
            .current_dir(&root)
            .status()
            .unwrap();
        let out = run_check(&RepoHooksPathCheck, &root);
        assert_eq!(out.len(), 1, "still flagged: {out:?}");
        assert!(
            out[0]
                .fix
                .as_deref()
                .unwrap_or("")
                .contains("git config core.hooksPath"),
            "a stale non-relocation hooksPath keeps the config fix: {out:?}"
        );
    }

    #[test]
    fn hooks_path_missing_under_legacy_dir_names_migrate_local() {
        let (_t, root) = git_repo();
        std::process::Command::new("git")
            .args(["config", "core.hooksPath", ".beads/hooks"])
            .current_dir(&root)
            .status()
            .unwrap();
        let out = run_check(&RepoHooksPathCheck, &root);
        assert_eq!(out.len(), 1, "flagged: {out:?}");
        assert!(
            out[0].fix.as_deref() == Some("ddl migrate --local"),
            "relocation orphan names ddl migrate --local: {out:?}"
        );
        assert!(
            out[0].message.contains(".beads/hooks"),
            "names the stale path: {out:?}"
        );
    }

    // DDL-9kz.6.1: ddl.repo.just-ci

    #[test]
    fn just_ci_flags_missing_justfile() {
        let (_t, root) = git_repo();
        let out = run_check(&RepoJustCiCheck, &root);
        assert_eq!(out.len(), 1, "no justfile must be flagged");
    }

    #[test]
    fn just_ci_flags_justfile_without_ci_recipe() {
        let (_t, root) = git_repo();
        std::fs::write(root.join("justfile"), "build:\n    cargo build\n").unwrap();
        let out = run_check(&RepoJustCiCheck, &root);
        assert_eq!(out.len(), 1, "justfile without a ci recipe must be flagged");
    }

    #[test]
    fn just_ci_ok_with_ci_recipe() {
        let (_t, root) = git_repo();
        std::fs::write(root.join("justfile"), "ci:\n    @just fmt-check\n").unwrap();
        let out = run_check(&RepoJustCiCheck, &root);
        assert!(out.is_empty(), "ci recipe present must pass: {out:?}");
    }

    // DDL-udq: ddl.repo.readme-frontdoor

    #[test]
    fn frontdoor_flags_missing_readme() {
        let (_t, root) = git_repo();
        let out = run_check(&RepoReadmeFrontdoorCheck, &root);
        assert_eq!(out.len(), 1, "missing README must be flagged");
    }

    #[test]
    fn frontdoor_lists_missing_sections() {
        let (_t, root) = git_repo();
        std::fs::write(
            root.join("README.md"),
            "# tool\n\n> One sentence.\n> **Why:** because.\n> **Status:** beta.\n\n## Install\n\n```sh\ncargo install tool\n```\n",
        )
        .unwrap();
        let out = run_check(&RepoReadmeFrontdoorCheck, &root);
        assert_eq!(out.len(), 1);
        let detail = &out[0].message;
        for section in ["When to use", "Quick start", "Common workflows", "FAQ"] {
            assert!(
                detail.contains(section),
                "missing '{section}' must be listed, got: {detail}"
            );
        }
        assert!(
            !detail.contains("Install"),
            "present section must not be listed"
        );
    }

    #[test]
    fn frontdoor_ok_with_all_sections() {
        let (_t, root) = git_repo();
        std::fs::write(
            root.join("README.md"),
            "# tool\n\n> One sentence.\n> **Why:** because.\n> **Status:** beta.\n\n## When to use\n\n- use it\n\n## Install\n\n```sh\ncargo install tool\n```\n\n## Quick start\n\n```sh\ntool run\n# → ok\n```\n\n## Common workflows\n\n1. job — `cmd` → result\n\n## Commands\n\n| c | d |\n|---|---|\n\n## FAQ\n\n- q?\n\n## License\n\nMIT\n",
        )
        .unwrap();
        let out = run_check(&RepoReadmeFrontdoorCheck, &root);
        assert!(out.is_empty(), "complete front door must pass: {out:?}");
    }

    // DDL-8e1k: ddl.repo.close-evidence

    fn bead(id: &str, status: &str, issue_type: &str, reason: Option<&str>) -> String {
        let reason = match reason {
            Some(r) => format!(r#""close_reason":"{r}","#),
            None => String::new(),
        };
        format!(
            r#"{{"id":"{id}","title":"t","status":"{status}","issue_type":"{issue_type}",{reason}"labels":[]}}"#
        )
    }

    #[test]
    fn close_evidence_stats_counts_only_closed_bugs_and_tasks() {
        let jsonl = [
            bead(
                "a",
                "closed",
                "task",
                Some("rolled back the flag after the smoke run"),
            ),
            bead("b", "closed", "bug", Some("Closed")),
            bead("c", "closed", "epic", Some("shipped the whole epic")), // type out
            bead("d", "closed", "feature", Some("added the whole feature")), // type out
            bead(
                "e",
                "open",
                "task",
                Some("rolled back the flag after the smoke run"),
            ), // not a close
            "not json at all".to_string(),                               // skipped by parse_issues
        ]
        .join("\n");
        assert_eq!(close_evidence_stats(&jsonl), (2, 1));
    }

    #[test]
    fn close_evidence_stats_uses_the_classifier_floors() {
        // 19 chars (under TYPED_MIN_REASON) → default/vague; the same text
        // plus one char carries a reason. "closed" (default, case-insensitive)
        // and "done" (vague) stay in the measure either way.
        let jsonl = [
            bead("a", "closed", "task", Some("rolled back the fla")),
            bead("b", "closed", "task", Some("rolled back the flag")),
            bead("c", "closed", "task", Some("CLOSED")),
            bead("d", "closed", "task", Some("done")),
            bead("e", "closed", "task", None),
        ]
        .join("\n");
        assert_eq!(close_evidence_stats(&jsonl), (5, 4));
    }

    #[test]
    fn close_evidence_message_renders_counts_and_percent() {
        // 1/5 vague = 20%, at/below the warn line: plain measurement line.
        assert_eq!(
            close_evidence_message(5, 1),
            "close evidence: 4/5 closes carry a reason (20% default/vague)"
        );
    }

    #[test]
    fn close_evidence_message_rounds_to_nearest() {
        // 11/40 = 27.5% → 28 (a floor would render 27).
        assert_eq!(
            close_evidence_message(40, 11),
            "close evidence: 29/40 closes carry a reason (28% default/vague)"
        );
        // The ddl repo's recorded baseline: 105/270 = 38.89% → 39%, and over
        // the warn line — the wording the ddl repo itself gets today.
        assert_eq!(
            close_evidence_message(270, 105),
            "close evidence: 165/270 closes carry a reason (39% default/vague) — over the 30% warn line"
        );
    }

    #[test]
    fn close_evidence_message_names_excess_over_the_warn_line() {
        let at_line = close_evidence_message(10, 3); // exactly 30%
        assert!(
            !at_line.contains("warn line"),
            "at-threshold is not over the line: {at_line}"
        );
        let over = close_evidence_message(3, 2); // 67%
        assert_eq!(
            over,
            "close evidence: 1/3 closes carry a reason (67% default/vague) — over the 30% warn line"
        );
    }

    /// Write `.beads/issues.jsonl` with `contents` (one record per line).
    fn write_beads_export(root: &std::path::Path, contents: &str) {
        std::fs::create_dir_all(root.join(".beads")).unwrap();
        std::fs::write(root.join(".beads/issues.jsonl"), contents).unwrap();
    }

    #[test]
    fn close_evidence_check_reports_advisory_on_fixture_export() {
        let (_t, root) = git_repo();
        // 1 vague of 4 closed tasks = 25%, under the warn line: the plain
        // measurement line, advisory severity.
        let jsonl = [
            bead("a", "closed", "task", Some("Closed")),
            bead("b", "closed", "bug", Some("rolled back the flag")),
            bead("c", "closed", "bug", Some("superseded-by:DDL-t9")),
            bead("d", "closed", "bug", Some("fixed by trimming the buffer")),
            bead(
                "e",
                "closed",
                "task",
                Some("wired the export into the hook chain"),
            ),
        ]
        .join("\n");
        write_beads_export(&root, &jsonl);
        let out = run_check(&RepoCloseEvidenceCheck, &root);
        assert_eq!(out.len(), 1);
        assert_eq!(
            out[0].message,
            "close evidence: 4/5 closes carry a reason (20% default/vague)"
        );
        assert!(
            matches!(out[0].severity, Severity::Advisory),
            "never blocking"
        );
    }

    #[test]
    fn close_evidence_check_skips_missing_export_with_a_reason() {
        let (_t, root) = git_repo();
        let out = run_check(&RepoCloseEvidenceCheck, &root);
        assert_eq!(out.len(), 1);
        assert!(
            out[0].message.starts_with("skipped:"),
            "missing export is a skip with reason: {}",
            out[0].message
        );
        assert!(matches!(out[0].severity, Severity::Advisory));
    }
}
