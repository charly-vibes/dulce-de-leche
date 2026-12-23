//! Close-evidence gate (`ddl gates close-evidence --staged`, DDL-myoo).
//!
//! Purpose: a commit that closes beads tickets must carry the evidence IN
//! the close reason — a resolving commit SHA, a verification clause, or a
//! disposition with rationale — so `git log` can always answer "why is
//! this closed?" without reopening bd. Vague closes ("done", bd's default
//! "Closed") fail the gate and name the reopen fix.
//!
//! Responsibilities:
//! - [`classify`]: the reusable close-reason classifier. Sibling tickets
//!   (lefthook wiring, config arming) import it — the rules live ONLY
//!   here, never duplicated as loose regexes downstream
//! - [`scan`]: staged diff semantics — parse `.beads/issues.jsonl` at
//!   HEAD vs the index; only tickets transitioning to closed in this
//!   commit are checked (legacy closes are never re-checked; a first
//!   commit — no HEAD — checks every closed record in the index)
//! - [`provenance`]: the new-bug provenance family (DDL-c0a9.2) over the
//!   same staged diff — bugs CREATED in this commit must declare
//!   `found_by` and `escaped_from`; pre-existing bugs are never
//!   back-filled
//! - the report: offending id + title + gap + a `bd reopen`/`bd close -r`
//!   fix hint; the command layer (src/commands) renders human/JSON and
//!   owns the exit code, per the gates-run split
//!
//! Rationale: EGRP v0.3 requires close evidence at the moment of closing;
//! gating the staged export (not the working tree) makes the check
//! hook-exact — it sees precisely what the commit will contain.

mod classify;
mod provenance;
mod scan;

pub use classify::{
    CLOSED, CloseEvidence, EvidenceGap, EvidenceVia, VAGUE_WORDS, classify_reason, classify_with,
    is_default_or_vague, sha_candidates, sha_resolves_in_repo,
};
pub use provenance::{
    BugProvenanceReport, ESCAPED_NONE, ESCAPED_UNKNOWN, FIELD_ESCAPED_FROM, FIELD_FOUND_BY,
    FOUND_BY_VALUES, ProvenanceOffender, ProvenanceVerdict, scan_new_bug_provenance,
};
pub use scan::{
    BeadRecord, CloseEvidenceReport, CloseOffender, ISSUES_JSONL, RELOCATED_ISSUES_JSONL,
    issues_jsonl, parse_issues, reopen_hint, scan_close_transitions, scan_staged_closes,
};
