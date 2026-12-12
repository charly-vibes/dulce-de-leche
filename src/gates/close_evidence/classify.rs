//! The close-reason classifier — the four evidence channels and the four
//! gap kinds, shared by the gate and the doctor measurement
//! (DDL-myoo gate, DDL-8e1k G10 baseline).
//!
//! Channel order matters only for the verdict, never the message: a
//! reason passes through the first channel it satisfies. The gap kinds
//! name the earliest, most specific failure so the fix hint can be
//! mechanical.

use std::path::Path;

use serde::Serialize;

/// bd's closed status in the export.
pub const CLOSED: &str = "closed";

/// The close reason bd writes when none is given — never evidence.
const DEFAULT_CLOSE_REASON: &str = "Closed";

/// Evidence-free one-word closes (DDL-myoo) — kept as ONE list so new
/// vague words land in exactly one place.
pub const VAGUE_WORDS: &[&str] = &[
    "done",
    "fixed",
    "completed",
    "implemented",
    "resolved",
    "ok",
    "shipped",
];

/// Result words that turn a backticked command into a verification clause
/// (channel b): "`cargo test` green", "`just ci` → pass", "`just ci` ok".
const RESULT_WORDS: &[&str] = &["pass", "passed", "green", "ok", "success", "succeeded"];

/// Disposition prefixes that cite another ticket — the id IS the
/// rationale (`duplicate-of:DDL-9kz.6`).
const REFERENCE_PREFIXES: &[&str] = &["duplicate-of:", "superseded-by:"];

/// Disposition prefixes that carry prose rationale, floored at
/// [`DISPOSITION_MIN_RATIONALE`] chars (`obsolete: replaced by …`).
const TERMINATION_PREFIXES: &[&str] = &["obsolete:", "wontfix:"];

/// (c) minimum rationale after an `obsolete:`/`wontfix:` prefix.
const DISPOSITION_MIN_RATIONALE: usize = 15;

/// (d) minimum reason length for typed tickets (epic|decision|spike|
/// event|gate): any non-default non-vague reason of this length passes.
const TYPED_MIN_REASON: usize = 20;

/// (d) ticket types that close on narrative: a substantive reason counts
/// as evidence without a commit SHA or command result.
const TYPED_TICKETS: &[&str] = &["epic", "decision", "spike", "event", "gate"];

/// SHA citation bounds: 7 (git's default short length) ..= 40 (full hex).
const MIN_SHA_LEN: usize = 7;
const MAX_SHA_LEN: usize = 40;

/// How a close reason passes the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceVia {
    /// (a) the reason cites a commit SHA that resolves in this repo.
    CommitSha,
    /// (b) a backticked command plus a result word.
    VerifiedCommand,
    /// (c) a disposition prefix with rationale (or a cited ticket id).
    Disposition,
    /// (d) a typed ticket (epic|decision|spike|event|gate) closing on a
    /// substantive reason.
    TypedRationale,
}

impl EvidenceVia {
    /// One-line human description of the evidence channel.
    pub fn label(self) -> &'static str {
        match self {
            EvidenceVia::CommitSha => "resolving commit SHA",
            EvidenceVia::VerifiedCommand => "verification clause (`command` → result)",
            EvidenceVia::Disposition => "disposition prefix with rationale",
            EvidenceVia::TypedRationale => "typed-ticket rationale",
        }
    }
}

/// Why a close reason fails the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceGap {
    /// The `close_reason` key is absent, null, or whitespace.
    MissingReason,
    /// The reason is exactly bd's default "Closed" (case-insensitive).
    DefaultClosed,
    /// Every word of the reason is a vague one-liner.
    VagueOnly,
    /// Prose, but none of the evidence channels match.
    Insufficient,
}

impl EvidenceGap {
    /// One-line human description of why the close was rejected.
    pub fn label(self) -> &'static str {
        match self {
            EvidenceGap::MissingReason => "close_reason key missing or empty",
            EvidenceGap::DefaultClosed => "bd's default 'Closed' is not evidence",
            EvidenceGap::VagueOnly => "vague-only close reason",
            EvidenceGap::Insufficient => {
                "no resolving commit SHA, `command` → result clause, or disposition"
            }
        }
    }
}

/// The close-evidence verdict for one close reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum CloseEvidence {
    /// The reason carries evidence through one of the four channels.
    Pass { via: EvidenceVia },
    /// The reason fails; `gap` says why and drives the fix hint.
    Fail { gap: EvidenceGap },
}

impl CloseEvidence {
    /// True when the reason passes the gate.
    pub fn is_pass(&self) -> bool {
        matches!(self, CloseEvidence::Pass { .. })
    }
}

/// Classify a close reason against the repo at `repo_root` (channel (a)
/// resolves candidate SHAs with `git cat-file`).
///
/// `reason` is the record's `close_reason` value — `None` when the key is
/// absent or null, which counts as empty. `issue_type` is the record's
/// `issue_type` (bd defaults to "task").
pub fn classify_reason(reason: Option<&str>, issue_type: &str, repo_root: &Path) -> CloseEvidence {
    classify_with(reason, issue_type, &mut |sha: &str| {
        sha_resolves_in_repo(repo_root, sha)
    })
}

/// The classifier with the SHA resolver injected — the seam unit tests
/// (and consumers without a repo handle) use to stand in for
/// `git cat-file`.
pub fn classify_with(
    reason: Option<&str>,
    issue_type: &str,
    resolves: &mut dyn FnMut(&str) -> bool,
) -> CloseEvidence {
    if let Some(gap) = reject_gap(reason) {
        return CloseEvidence::Fail { gap };
    }
    let trimmed = reason.unwrap_or_default().trim();
    match pass_via(trimmed, issue_type, resolves) {
        Some(via) => CloseEvidence::Pass { via },
        None => CloseEvidence::Fail {
            gap: EvidenceGap::Insufficient,
        },
    }
}

/// The reject half: missing/empty, bd's default, vague-only — in that
/// order, so the gap names the earliest, most specific failure.
fn reject_gap(reason: Option<&str>) -> Option<EvidenceGap> {
    let Some(text) = reason else {
        // No close_reason key at all: most specific gap, not a fallthrough.
        return Some(EvidenceGap::MissingReason);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(EvidenceGap::MissingReason);
    }
    if trimmed.eq_ignore_ascii_case(DEFAULT_CLOSE_REASON) {
        return Some(EvidenceGap::DefaultClosed);
    }
    is_vague_only(trimmed).then_some(EvidenceGap::VagueOnly)
}

/// The doctor measurement's default/vague half (DDL-8e1k, EGRP G10
/// baseline): a close "carries a reason" unless the gate's reject half
/// fires (missing/empty, bd's default [`DEFAULT_CLOSE_REASON`],
/// vague-only) or the reason falls under [`TYPED_MIN_REASON`] chars —
/// nothing that short names a commit, a verified command, or a
/// disposition. One implementation with the gate, so a new vague word
/// lands in [`VAGUE_WORDS`] exactly once.
pub fn is_default_or_vague(reason: Option<&str>) -> bool {
    reject_gap(reason).is_some()
        || reason.is_some_and(|text| text.trim().chars().count() < TYPED_MIN_REASON)
}

/// The pass half: the four evidence channels in priority order.
fn pass_via(
    trimmed: &str,
    issue_type: &str,
    resolves: &mut dyn FnMut(&str) -> bool,
) -> Option<EvidenceVia> {
    if cited_resolving_commit(trimmed, resolves).is_some() {
        return Some(EvidenceVia::CommitSha);
    }
    if has_verification_clause(trimmed) {
        return Some(EvidenceVia::VerifiedCommand);
    }
    if has_disposition_rationale(trimmed) {
        return Some(EvidenceVia::Disposition);
    }
    let typed = TYPED_TICKETS.contains(&issue_type.to_ascii_lowercase().as_str());
    (typed && trimmed.chars().count() >= TYPED_MIN_REASON).then_some(EvidenceVia::TypedRationale)
}

/// Does `sha` resolve to a commit object in the repo at `repo_root`?
/// `git cat-file -e <sha>^{commit}`: exit 0 = resolvable commit; any
/// other outcome (missing, ambiguous, malformed, no repo) is a
/// non-resolve. Exit status only — no output is read or shown.
pub fn sha_resolves_in_repo(repo_root: &Path, sha: &str) -> bool {
    std::process::Command::new("git")
        .args(["cat-file", "-e", &format!("{sha}^{{commit}}")])
        .current_dir(repo_root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

/// The first SHA candidate in the reason that resolves as a commit, if
/// any (candidates appear in text order — any resolving citation passes).
fn cited_resolving_commit(reason: &str, resolves: &mut dyn FnMut(&str) -> bool) -> Option<String> {
    sha_candidates(reason)
        .into_iter()
        .find(|sha| resolves(sha.as_str()))
}

/// Maximal hex runs of length 7..=40 — SHA citations. Maximal runs keep a
/// 64-char digest (or any longer hex blob) from contributing false
/// short-SHA slices.
pub fn sha_candidates(reason: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, byte) in reason.bytes().chain([0]).enumerate() {
        let is_hex = i < reason.len() && byte.is_ascii_hexdigit();
        if is_hex {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            let len = i - s;
            if (MIN_SHA_LEN..=MAX_SHA_LEN).contains(&len) {
                out.push(reason[s..i].to_ascii_lowercase());
            }
        }
    }
    out
}

/// Channel (b): a backticked command followed by a result word — the text
/// after the closing backtick, up to the next backtick, must carry one
/// ("`just ci` → pass", "`cargo test` green", "`cargo test` exit 0").
fn has_verification_clause(reason: &str) -> bool {
    let mut scan = 0;
    while let Some(open_rel) = reason[scan..].find('`') {
        let open = scan + open_rel;
        let body = &reason[open + 1..];
        let Some(close_rel) = body.find('`') else {
            break; // unbalanced backtick — no clause
        };
        let command = body[..close_rel].trim();
        let after = &body[close_rel + 1..];
        let follow = match after.find('`') {
            Some(next) => &after[..next],
            None => after,
        };
        if !command.is_empty() && clause_has_result_word(follow) {
            return true;
        }
        scan = open + close_rel + 2;
    }
    false
}

/// A result word in the text following a backticked command: "exit 0"
/// / "exit code 0", a checkmark, or one of [`RESULT_WORDS`].
fn clause_has_result_word(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.contains("exit 0") || lower.contains("exit code 0") || lower.contains('✓') {
        return true;
    }
    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| RESULT_WORDS.contains(&token))
}

/// Channel (c): the reason opens with a disposition prefix. References
/// (`duplicate-of:`, `superseded-by:`) need a ticket id — the id IS the
/// rationale; terminations (`obsolete:`, `wontfix:`) need
/// [`DISPOSITION_MIN_RATIONALE`] chars of prose after the prefix.
fn has_disposition_rationale(reason: &str) -> bool {
    let lower = reason.to_ascii_lowercase();
    for prefix in REFERENCE_PREFIXES {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return is_ticket_id(rest);
        }
    }
    for prefix in TERMINATION_PREFIXES {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return rest.trim().chars().count() >= DISPOSITION_MIN_RATIONALE;
        }
    }
    false
}

/// A bd-style ticket id: starts and ends alphanumeric, with `-`, `.`, `_`
/// inside ("DDL-9kz.6", "catherine-36q").
fn is_ticket_id(text: &str) -> bool {
    let id = text.trim();
    let Some(first) = id.chars().next() else {
        return false;
    };
    first.is_ascii_alphanumeric()
        && id.chars().last().is_some_and(|c| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// True when every word of the reason is one of [`VAGUE_WORDS`] —
/// trailing punctuation ("done.", "fixed!") does not rescue it.
fn is_vague_only(reason: &str) -> bool {
    let words: Vec<String> = reason
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_ascii_lowercase())
        .collect();
    !words.is_empty()
        && words
            .iter()
            .all(|word| VAGUE_WORDS.contains(&word.as_str()))
}
