//! Staged close scanning — parse the beads export, diff HEAD vs index,
//! and classify the closes that are new in this commit (DDL-myoo).

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::classify::{CLOSED, CloseEvidence, EvidenceGap, classify_reason};
use super::provenance::{BugProvenanceReport, scan_new_bug_provenance};
use crate::error::Result;

/// The tracked beads export at bd's legacy root path.
pub const ISSUES_JSONL: &str = ".beads/issues.jsonl";

/// The tracked beads export once bd state is relocated into `.ddl/beads/`.
pub const RELOCATED_ISSUES_JSONL: &str = ".ddl/beads/issues.jsonl";

/// The tracked beads export of the repository at `repo_root`. Decided by
/// whether the store FILE exists, not by the `.ddl/beads` directory: a
/// hard-coded legacy path reads as an empty store in a relocated repo and
/// passes vacuously (DDL-2zi8), while an empty relocated dir must not
/// shadow a tracked legacy store (DDL-3jm9.1).
pub fn issues_jsonl(repo_root: &Path) -> std::path::PathBuf {
    if repo_root.join(RELOCATED_ISSUES_JSONL).is_file() {
        repo_root.join(RELOCATED_ISSUES_JSONL)
    } else {
        repo_root.join(ISSUES_JSONL)
    }
}

/// One `.beads/issues.jsonl` record — the fields this gate reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BeadRecord {
    pub id: String,
    pub title: String,
    pub status: String,
    pub issue_type: String,
    /// The `close_reason` value; `None` when the key is absent or null.
    pub close_reason: Option<String>,
    /// The record's `metadata` object; `None` when the key is absent or
    /// not an object — the provenance family reads inside it (DDL-c0a9.2).
    pub metadata: Option<serde_json::Map<String, serde_json::Value>>,
}

/// Parse the JSONL export. Unparseable lines and records without an `id`
/// are skipped: the export is bd-owned output, never gated on its
/// formatting.
pub fn parse_issues(jsonl: &str) -> Vec<BeadRecord> {
    jsonl
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|record| {
            let id = record.get("id")?.as_str()?.to_string();
            let value_str = |key: &str| {
                record
                    .get(key)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            Some(BeadRecord {
                id,
                title: value_str("title"),
                status: value_str("status"),
                issue_type: value_str("issue_type"),
                close_reason: record
                    .get("close_reason")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                metadata: record.get("metadata").and_then(|v| v.as_object()).cloned(),
            })
        })
        .collect()
}

/// A close this commit stages without acceptable evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CloseOffender {
    pub id: String,
    pub title: String,
    /// The staged close reason; empty when the key is absent (the
    /// envelope contract forbids nulls inside `data`).
    pub reason: String,
    pub gap: EvidenceGap,
    /// The reopen-and-reclose fix for this ticket.
    pub hint: String,
}

/// Outcome of one gate pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct CloseEvidenceReport {
    /// How many newly-closed tickets were inspected.
    pub checked: usize,
    pub offenders: Vec<CloseOffender>,
    /// The new-bug provenance family (DDL-c0a9.2) — same staged diff,
    /// additive to the close verdicts.
    pub bug_provenance: BugProvenanceReport,
}

/// The reopen fix hint (identical shape for every offender).
pub fn reopen_hint(id: &str) -> String {
    format!("bd reopen {id} && bd close {id} -r \"<commit-sha | `command` → result>\"")
}

/// Classify every ticket that transitions to closed between `old` (HEAD)
/// and `new` (the index), plus the new-bug provenance family over the
/// same diff (DDL-c0a9.2). Closes already present before this commit are
/// legacy and never re-checked; an empty `old` (first commit) checks
/// every closed record in `new` and makes every staged bug newly created.
pub fn scan_close_transitions(old: &str, new: &str, repo_root: &Path) -> CloseEvidenceReport {
    let previous = previous_closes(old);
    let mut report = CloseEvidenceReport {
        bug_provenance: scan_new_bug_provenance(old, new),
        ..CloseEvidenceReport::default()
    };
    for record in parse_issues(new) {
        if !is_newly_closed(&record, &previous) {
            continue;
        }
        report.checked += 1;
        if let Some(gap) = reason_gap(&record, repo_root) {
            report.offenders.push(close_offender(&record, gap));
        }
    }
    report
}

/// id → record for every close already present in `jsonl`.
fn previous_closes(jsonl: &str) -> HashMap<String, BeadRecord> {
    parse_issues(jsonl)
        .into_iter()
        .filter(|record| record.status.eq_ignore_ascii_case(CLOSED))
        .map(|record| (record.id.clone(), record))
        .collect()
}

/// True when the record is closed now but was not closed before this
/// commit — legacy closes are out of scope forever.
fn is_newly_closed(record: &BeadRecord, previous: &HashMap<String, BeadRecord>) -> bool {
    record.status.eq_ignore_ascii_case(CLOSED) && !previous.contains_key(&record.id)
}

/// The evidence gap for one newly-closed record, or `None` when its
/// reason passes the classifier.
fn reason_gap(record: &BeadRecord, repo_root: &Path) -> Option<EvidenceGap> {
    match classify_reason(
        record.close_reason.as_deref(),
        &record.issue_type,
        repo_root,
    ) {
        CloseEvidence::Fail { gap } => Some(gap),
        CloseEvidence::Pass { .. } => None,
    }
}

/// The structured offender row for one rejected close.
fn close_offender(record: &BeadRecord, gap: EvidenceGap) -> CloseOffender {
    CloseOffender {
        id: record.id.clone(),
        title: record.title.clone(),
        reason: record.close_reason.clone().unwrap_or_default(),
        gap,
        hint: reopen_hint(&record.id),
    }
}

/// `--staged` semantics: `.beads/issues.jsonl` at HEAD vs the index
/// (`git show HEAD:<path>` / `git show :<path>`). A side git cannot
/// produce reads as empty: a first commit has no HEAD (every staged
/// close checked); an untracked/unstaged export has no index version
/// (nothing to check → pass). Not-a-repo is rejected at the command
/// layer before this runs.
pub fn scan_staged_closes(repo_root: &Path) -> Result<CloseEvidenceReport> {
    let old = blob_at(repo_root, "HEAD")?;
    let new = blob_at(repo_root, "")?;
    Ok(scan_close_transitions(&old, &new, repo_root))
}

/// Content of the beads export at `<rev>` (`rev` empty = the index, stage
/// 0); empty when git cannot produce it. Falls back to the legacy path so
/// the commit that relocates the store diffs against its old location
/// instead of re-checking every historical close.
fn blob_at(repo_root: &Path, rev: &str) -> Result<String> {
    // `git show <rev>:<path>` wants a repo-root-relative path, never the
    // absolute one `issues_jsonl` hands back.
    for path in [issues_jsonl(repo_root), repo_root.join(ISSUES_JSONL)] {
        let relative = path.strip_prefix(repo_root).unwrap_or(&path).display();
        let output = std::process::Command::new("git")
            .args(["show", &format!("{rev}:{relative}")])
            .current_dir(repo_root)
            .stderr(std::process::Stdio::null())
            .output()?;
        if output.status.success() {
            return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
        }
    }
    Ok(String::new())
}
