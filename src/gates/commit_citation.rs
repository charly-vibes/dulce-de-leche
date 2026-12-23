//! Standalone commit-citation gate (`ddl gates commit-citation`, DDL-c0a9.1).
//!
//! A commit-msg gate: PASS when the message cites a ticket id that exists in
//! the repo's tracked beads store (`.beads/issues.jsonl`, any status), FAIL
//! (exit 1) otherwise. Exempt kinds are pinned here as consts + [`ExemptKind`]
//! so tests and the DDL-c0a9.3 doctor advisory (which imports
//! [`extract_citations`] and [`classify_exemption`]) share one definition.

use std::path::Path;

use super::citation_scan::{ref_trailer_values, scan_citation_tokens};
use super::citation_store::{BeadsStore, nearest_ids};

/// Gate name carried in the report and JSON envelope.
pub const GATE_NAME: &str = "commit-citation";

/// Report status: the message cites at least one known ticket id.
pub const STATUS_PASS: &str = "pass";

/// Report status: an exempt kind — PASS without any citation.
pub const STATUS_EXEMPT: &str = "exempt";

/// Report status: missing or unknown citation — the gate exits 1.
pub const STATUS_FAIL: &str = "fail";

/// Conventional commit types exempt from ticket citation.
///
/// Types outside this list (`feat`, `fix`, …) must cite a ticket.
pub const EXEMPT_CONVENTIONAL_TYPES: &[&str] = &["chore", "docs", "style", "ci", "build"];

/// Subject prefixes of beads export commits, pinned from real subjects.
///
/// `bd export` and grounding rounds land as `beads: …`; the `beads+` prefix
/// also admits the `beads+openspec:` variants seen in `git log --oneline`.
pub const BEADS_EXPORT_SUBJECT_PREFIXES: &[&str] = &["beads:", "beads+"];

/// Subject prefixes of brief-render commits, pinned from real subjects.
///
/// `docs(brief):` renders in wai/genesis/dont/espectacular, `chore(podras):
/// regenerate brief …` in ddl, and the plain `brief:`/`brief(…)` forms.
pub const BRIEF_RENDER_SUBJECT_PREFIXES: &[&str] =
    &["brief:", "brief(", "docs(brief):", "chore(podras):"];

/// Merge-commit subject prefix, as git generates it.
///
/// Covers `Merge branch 'x'` and `Merge pull request #129 from …`.
pub const MERGE_SUBJECT_PREFIX: &str = "Merge ";

/// Revert-commit subject prefix, as git generates it.
///
/// Covers `Revert "feat: …"` subjects.
pub const REVERT_SUBJECT_PREFIX: &str = "Revert ";

pub use super::citation_scan::CITATION_TRAILER;

/// The accepted citation forms, listed verbatim in the FAIL output.
pub const ACCEPTED_FORMS: &str = "a known ticket id in the subject (e.g. \
`feat(parser): x (DDL-xxxx)`) or a `Refs:` trailer (`Refs: DDL-xxxx`); exempt \
without citation: chore|docs|style|ci|build types, `beads:` export commits, \
brief-render commits, `Merge `/`Revert ` commits";

/// Why a message is exempt from ticket citation.
///
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExemptKind {
    /// Conventional commit whose type is in [`EXEMPT_CONVENTIONAL_TYPES`].
    ConventionalType(&'static str),
    /// Beads export/grounding commit (`beads:` / `beads+…` subjects).
    BeadsExport,
    /// Brief-render commit (`docs(brief):`, `chore(podras):`, `brief:`).
    BriefRender,
    /// Git merge commit (`Merge ` subject).
    Merge,
    /// Git revert commit (`Revert ` subject).
    Revert,
}

impl ExemptKind {
    /// Stable snake_case label for reports and the JSON envelope.
    pub fn as_str(self) -> &'static str {
        match self {
            ExemptKind::ConventionalType(_) => "conventional-type",
            ExemptKind::BeadsExport => "beads-export",
            ExemptKind::BriefRender => "brief-render",
            ExemptKind::Merge => "merge",
            ExemptKind::Revert => "revert",
        }
    }
}

/// Outcome of [`check_commit_citation`], as the `--json` envelope carries it.
///
#[derive(Debug, Clone, serde::Serialize)]
pub struct CommitCitationReport {
    /// Always [`GATE_NAME`].
    pub gate: &'static str,
    /// [`STATUS_PASS`], [`STATUS_EXEMPT`] or [`STATUS_FAIL`].
    pub status: String,
    /// The message's subject line (first non-comment, non-blank line).
    pub subject: String,
    /// Citation candidates carrying a known prefix (subject + `Refs:`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<String>,
    /// The exempt kind when [`STATUS_EXEMPT`]; absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exempt: Option<ExemptKind>,
    /// Number of ids in the tracked beads store (0 when it is missing).
    pub known_id_count: usize,
    /// Nearest existing ids (edit-distance ranking, top 3) on FAIL.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub suggestions: Vec<String>,
    /// One-line human verdict; the command prefixes it with the gate name.
    pub message: String,
}

/// The subject line: first non-blank line that is not a `#` comment.
///
/// Commit-msg hook files still carry git's comment banner.
pub fn subject_line(msg: &str) -> Option<&str> {
    msg.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Citation candidates in `msg`: id-shaped tokens in the subject or a
/// `Refs:` trailer, deduped in order.
///
/// A candidate is `[prefix]-[suffix]`: prefix 2–10 alnum starting with a
/// letter, suffix alnum with inner dots (`DDL-9kz.3.10`), trailing sentence
/// dots trimmed (`close DDL-eki4.` cites `DDL-eki4`). Hyphenated prose
/// (`no-db`, `commit-msg`) yields candidates too — callers qualify them
/// against the store's prefix set before treating them as citations, which
/// is exactly what [`check_commit_citation`] does.
pub fn extract_citations(msg: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(subject) = subject_line(msg) {
        scan_citation_tokens(subject, &mut out);
    }
    for value in ref_trailer_values(msg) {
        scan_citation_tokens(value, &mut out);
    }
    out
}

/// Exempt kind for `msg`, if any — the message then PASSES with no citation.
pub fn classify_exemption(msg: &str) -> Option<ExemptKind> {
    let subject = subject_line(msg)?;
    if subject.starts_with(MERGE_SUBJECT_PREFIX) {
        return Some(ExemptKind::Merge);
    }
    if subject.starts_with(REVERT_SUBJECT_PREFIX) {
        return Some(ExemptKind::Revert);
    }
    if BEADS_EXPORT_SUBJECT_PREFIXES
        .iter()
        .any(|p| subject.starts_with(p))
    {
        return Some(ExemptKind::BeadsExport);
    }
    if BRIEF_RENDER_SUBJECT_PREFIXES
        .iter()
        .any(|p| subject.starts_with(p))
    {
        return Some(ExemptKind::BriefRender);
    }
    exempt_conventional_type(subject).map(ExemptKind::ConventionalType)
}

/// Conventional type of `subject` when it is in [`EXEMPT_CONVENTIONAL_TYPES`].
///
/// `chore(record):` yields `chore`; `feat(gates):` yields `None` because it
/// needs a citation.
fn exempt_conventional_type(subject: &str) -> Option<&'static str> {
    let head = subject.split(':').next()?;
    let head = head.strip_suffix('!').unwrap_or(head);
    let head = match head.rfind('(') {
        Some(i) if head.ends_with(')') => &head[..i],
        _ => head,
    };
    let head = head.trim();
    if head.is_empty()
        || !head
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return None;
    }
    EXEMPT_CONVENTIONAL_TYPES
        .iter()
        .copied()
        .find(|t| *t == head)
}

/// The gate's citation candidates, split by prefix qualification.
///
struct Citations {
    /// Candidates carrying a store-known prefix.
    qualified: Vec<String>,
    /// Candidates rejected as prose hyphens (no known prefix).
    unqualified: Vec<String>,
}

/// Run the gate: classify the message against the tracked beads store.
///
/// - exempt kinds ([`classify_exemption`]) → [`STATUS_EXEMPT`]
/// - any qualified candidate that exists in `.beads/issues.jsonl` →
///   [`STATUS_PASS`]
/// - no qualified candidate (missing id) or none existing (unknown id,
///   including foreign-repo ids absent locally) → [`STATUS_FAIL`] with the
///   accepted forms and the nearest existing ids (top 3)
/// - a missing store fails closed: no store, no verification
pub fn check_commit_citation(repo_root: &Path, msg: &str) -> CommitCitationReport {
    let subject = subject_line(msg).unwrap_or("").to_string();
    let store = BeadsStore::load(repo_root);
    let known_id_count = store.as_ref().map_or(0, |s| s.ids.len());
    if let Some(kind) = classify_exemption(msg) {
        return exempt_report(subject, kind, known_id_count);
    }
    let citations = qualified_citations(msg, store.as_ref());
    let known: Vec<String> = store
        .as_ref()
        .map(|s| {
            citations
                .qualified
                .iter()
                .filter(|c| s.id_set.contains(*c))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    if !known.is_empty() {
        return pass_report(subject, citations.qualified.clone(), known_id_count, known);
    }
    fail_report(subject, citations, known_id_count, store)
}

/// The exempt report: PASS without any citation.
fn exempt_report(subject: String, kind: ExemptKind, known_id_count: usize) -> CommitCitationReport {
    CommitCitationReport {
        gate: GATE_NAME,
        status: STATUS_EXEMPT.to_string(),
        subject,
        citations: Vec::new(),
        exempt: Some(kind),
        known_id_count,
        suggestions: Vec::new(),
        message: format!("exempt ({}) — no ticket citation required", kind.as_str()),
    }
}

/// The PASS report: at least one cited id exists in the store.
fn pass_report(
    subject: String,
    qualified: Vec<String>,
    known_id_count: usize,
    known: Vec<String>,
) -> CommitCitationReport {
    CommitCitationReport {
        gate: GATE_NAME,
        status: STATUS_PASS.to_string(),
        subject,
        citations: qualified,
        exempt: None,
        known_id_count,
        suggestions: Vec::new(),
        message: format!("cited {}", known.join(", ")),
    }
}

/// Split the extracted candidates into prefix-qualified and unqualified.
fn qualified_citations(msg: &str, store: Option<&BeadsStore>) -> Citations {
    let candidates = extract_citations(msg);
    match store {
        Some(s) => {
            let (qualified, unqualified) = candidates.into_iter().partition(|c| s.qualifies(c));
            Citations {
                qualified,
                unqualified,
            }
        }
        None => Citations {
            qualified: Vec::new(),
            unqualified: candidates,
        },
    }
}

/// The FAIL report: missing or unknown id, with accepted forms + nearest ids.
///
/// Suggestion targets are the unknown qualified ids when present, else the
/// unqualified candidates (prose hyphens); a missing store yields none.
fn fail_report(
    subject: String,
    citations: Citations,
    known_id_count: usize,
    store: Option<BeadsStore>,
) -> CommitCitationReport {
    let suggestions = nearest_suggestions(&citations, store.as_ref());
    let detail = fail_detail(&citations.qualified);
    let mut message = format!(
        "{detail}; accepted: {ACCEPTED_FORMS}; {}",
        store_note(known_id_count, store.is_none())
    );
    if !suggestions.is_empty() {
        message.push_str(&format!("; nearest ids: {}", suggestions.join(", ")));
    }
    CommitCitationReport {
        gate: GATE_NAME,
        status: STATUS_FAIL.to_string(),
        subject,
        citations: citations.qualified,
        exempt: None,
        known_id_count,
        suggestions,
        message,
    }
}

/// The detail clause of the FAIL message: missing vs unknown id.
fn fail_detail(qualified: &[String]) -> String {
    if qualified.is_empty() {
        "no known ticket id in the subject or a Refs: trailer".to_string()
    } else {
        format!("unknown ticket id(s): {}", qualified.join(", "))
    }
}

/// Top-3 existing ids nearest to the FAIL's citation targets.
fn nearest_suggestions(citations: &Citations, store: Option<&BeadsStore>) -> Vec<String> {
    let targets = if citations.qualified.is_empty() {
        citations.unqualified.clone()
    } else {
        citations.qualified.clone()
    };
    store
        .map(|s| nearest_ids(&targets, &s.ids, 3))
        .unwrap_or_default()
}

/// The store clause of the FAIL message.
fn store_note(known_id_count: usize, missing: bool) -> String {
    if missing {
        "tracked beads export (issues.jsonl) not found in this repo (fail-closed: no store to verify against)"
            .to_string()
    } else {
        format!("{known_id_count} known ids in the tracked beads export")
    }
}
