//! New-bug provenance — the DDL-c0a9.2 verdict family over the staged
//! beads export (EGRP G10 / Q5 / FM-10).
//!
//! A bug CREATED in this commit — its id is absent from the parent
//! commit's export; an absent parent file (first commit) makes every
//! staged id new — must declare where it came from:
//!
//! - `found_by` ∈ {gate, review, agent, human, canary, e2e}
//! - `escaped_from` ∈ {a CLOSED `DDL-<id>` ticket in the staged export,
//!   `none`, `unknown`}
//!
//! Bugs that existed before this commit are never back-filled — their
//! gaps are history, not this commit's doing — and `unknown` is legal
//! (the doctor counts the unknown share later, DDL-8e1k / DDL-c0a9.3,
//! outside this gate). Verdicts: [`ProvenanceVerdict::MissingProvenance`]
//! (field absent) and [`ProvenanceVerdict::InvalidProvenance`] (value
//! outside the legal set — including an `escaped_from` ticket reference
//! that is not CLOSED in the staged export), one offender per offending
//! field, each reason naming the offending id + field. Additive to the
//! DDL-myoo close verdicts: both families scan the same staged blob and
//! both feed the gate verdict.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::classify::CLOSED;
use super::scan::{BeadRecord, parse_issues};

/// The metadata field naming the channel a bug was found through.
pub const FIELD_FOUND_BY: &str = "found_by";

/// The metadata field naming the ticket a bug escaped from.
pub const FIELD_ESCAPED_FROM: &str = "escaped_from";

/// Legal `found_by` values — every provenance channel this repo
/// recognizes.
pub const FOUND_BY_VALUES: &[&str] = &["gate", "review", "agent", "human", "canary", "e2e"];

/// `escaped_from` value: the bug did not escape a tracked ticket.
pub const ESCAPED_NONE: &str = "none";

/// `escaped_from` value: origin genuinely unknown — legal here, counted
/// later by the doctor (DDL-c0a9.3), never rejected by this gate.
pub const ESCAPED_UNKNOWN: &str = "unknown";

/// Why one provenance field on one newly created bug was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceVerdict {
    /// The field is absent from the record's metadata.
    MissingProvenance,
    /// The field is present but its value is outside the legal set.
    InvalidProvenance,
}

impl ProvenanceVerdict {
    /// One-line human description of the rejection.
    pub fn label(self) -> &'static str {
        match self {
            ProvenanceVerdict::MissingProvenance => "required provenance field absent",
            ProvenanceVerdict::InvalidProvenance => "provenance value outside the legal set",
        }
    }
}

/// One rejected provenance field on one newly created bug.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProvenanceOffender {
    pub id: String,
    pub title: String,
    /// The offending metadata field (`found_by` or `escaped_from`).
    pub field: String,
    /// The staged value; empty when the field is absent (the envelope
    /// contract forbids nulls inside `data`).
    pub value: String,
    pub verdict: ProvenanceVerdict,
    /// Why this bug was rejected — names the offending id and field.
    pub reason: String,
    /// The `bd update` line that sets this field legally.
    pub hint: String,
}

/// Outcome of the new-bug provenance pass over one staged export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct BugProvenanceReport {
    /// How many newly created bugs were inspected.
    pub checked: usize,
    pub offenders: Vec<ProvenanceOffender>,
}

/// Scan the staged export for provenance gaps on newly created bugs.
///
/// `old` is the parent commit's `.beads/issues.jsonl` (empty on a first
/// commit — every staged id counts as created here); `new` is the staged
/// export. Every bug whose id is not in `old` must carry `found_by` and
/// `escaped_from` metadata (see the module docs); every other record is
/// skipped without inspection.
pub fn scan_new_bug_provenance(old: &str, new: &str) -> BugProvenanceReport {
    let records = parse_issues(new);
    let old_records = parse_issues(old);
    let previous: HashSet<&str> = old_records
        .iter()
        .map(|record| record.id.as_str())
        .collect();
    let staged_status = staged_statuses(&records);
    let mut report = BugProvenanceReport::default();
    for record in &records {
        if previous.contains(record.id.as_str()) || !record.issue_type.eq_ignore_ascii_case("bug") {
            continue;
        }
        report.checked += 1;
        if let Some(offender) = found_by_offender(record) {
            report.offenders.push(offender);
        }
        if let Some(offender) = escaped_from_offender(record, &staged_status) {
            report.offenders.push(offender);
        }
    }
    report
}

/// id → status over the staged export — what `escaped_from` references
/// are resolved against; a ticket closed in this very commit counts
/// (the staged export IS the commit's own tree).
fn staged_statuses(records: &[BeadRecord]) -> HashMap<&str, &str> {
    records
        .iter()
        .map(|record| (record.id.as_str(), record.status.as_str()))
        .collect()
}

/// The `found_by` verdict for one bug, or `None` when it passes.
fn found_by_offender(record: &BeadRecord) -> Option<ProvenanceOffender> {
    match staged_value(record, FIELD_FOUND_BY) {
        StagedValue::Absent => Some(missing_offender(record, FIELD_FOUND_BY)),
        StagedValue::Str(value) if !FOUND_BY_VALUES.contains(&value.as_str()) => {
            Some(invalid_offender(
                record,
                FIELD_FOUND_BY,
                &value,
                format!(
                    "new bug {}: metadata.{} = {:?} is not one of {}",
                    record.id,
                    FIELD_FOUND_BY,
                    value,
                    legal_values(FIELD_FOUND_BY)
                ),
            ))
        }
        StagedValue::NonString(json) => Some(invalid_non_string(record, FIELD_FOUND_BY, &json)),
        StagedValue::Str(_) => None,
    }
}

/// The `escaped_from` verdict for one bug, or `None` when it passes.
fn escaped_from_offender(
    record: &BeadRecord,
    staged_status: &HashMap<&str, &str>,
) -> Option<ProvenanceOffender> {
    match staged_value(record, FIELD_ESCAPED_FROM) {
        StagedValue::Absent => Some(missing_offender(record, FIELD_ESCAPED_FROM)),
        StagedValue::NonString(json) => Some(invalid_non_string(record, FIELD_ESCAPED_FROM, &json)),
        StagedValue::Str(value) => escaped_reference_offender(record, &value, staged_status),
    }
}

/// `none`/`unknown` pass; a `DDL-<id>` reference must name a ticket
/// CLOSED in the staged export (closed in this very commit counts), and
/// an absent id fails closed — the staged export is the only tree this
/// gate can vouch for.
fn escaped_reference_offender(
    record: &BeadRecord,
    value: &str,
    staged_status: &HashMap<&str, &str>,
) -> Option<ProvenanceOffender> {
    if value == ESCAPED_NONE || value == ESCAPED_UNKNOWN {
        return None;
    }
    if !is_escaped_ticket_id(value) {
        return Some(not_an_escaped_id(record, value));
    }
    let closed = staged_status
        .get(value)
        .is_some_and(|status| status.eq_ignore_ascii_case(CLOSED));
    (!closed).then(|| not_closed_escaped(record, value))
}

/// The rejection for a value outside the `escaped_from` set: not
/// `none`, not `unknown`, and not a `DDL-<id>` ticket reference.
fn not_an_escaped_id(record: &BeadRecord, value: &str) -> ProvenanceOffender {
    invalid_escaped(
        record,
        value,
        format!(
            "new bug {}: metadata.{} = {:?} is not {}, {}, or a DDL-<id> ticket",
            record.id, FIELD_ESCAPED_FROM, value, ESCAPED_NONE, ESCAPED_UNKNOWN
        ),
    )
}

/// The rejection for a well-shaped `DDL-<id>` reference whose ticket is
/// open or absent from the staged export.
fn not_closed_escaped(record: &BeadRecord, value: &str) -> ProvenanceOffender {
    invalid_escaped(
        record,
        value,
        format!(
            "new bug {}: metadata.{} = {:?} — {value} is not a CLOSED ticket in the staged export",
            record.id, FIELD_ESCAPED_FROM, value
        ),
    )
}

fn invalid_escaped(record: &BeadRecord, value: &str, reason: String) -> ProvenanceOffender {
    invalid_offender(record, FIELD_ESCAPED_FROM, value, reason)
}

/// `^DDL-[a-z0-9.]+$` — the ticket-id shape `escaped_from` may reference.
/// Hand-rolled like the close classifier's `is_ticket_id` (no regex dep).
fn is_escaped_ticket_id(value: &str) -> bool {
    match value.strip_prefix("DDL-") {
        Some(rest) => {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.')
        }
        None => false,
    }
}

/// A provenance field as the staged export carries it.
enum StagedValue {
    /// Key absent, metadata absent, or JSON null — reads as absent.
    Absent,
    /// Present as a string with this value.
    Str(String),
    /// Present as a non-string JSON value (rendered compactly) — outside
    /// every legal set by type.
    NonString(String),
}

/// Read one metadata field off a record. A non-object `metadata` reads as
/// absent: the export is bd-owned output and is never gated on its shape.
fn staged_value(record: &BeadRecord, field: &str) -> StagedValue {
    let Some(metadata) = record.metadata.as_ref() else {
        return StagedValue::Absent;
    };
    match metadata.get(field) {
        None | Some(serde_json::Value::Null) => StagedValue::Absent,
        Some(value) => value
            .as_str()
            .map(|s| StagedValue::Str(s.to_string()))
            .unwrap_or_else(|| StagedValue::NonString(value.to_string())),
    }
}

fn missing_offender(record: &BeadRecord, field: &str) -> ProvenanceOffender {
    ProvenanceOffender {
        id: record.id.clone(),
        title: record.title.clone(),
        field: field.to_string(),
        value: String::new(),
        verdict: ProvenanceVerdict::MissingProvenance,
        reason: format!("new bug {}: metadata.{field} is absent", record.id),
        hint: update_hint(&record.id, field),
    }
}

fn invalid_offender(
    record: &BeadRecord,
    field: &str,
    value: &str,
    reason: String,
) -> ProvenanceOffender {
    ProvenanceOffender {
        id: record.id.clone(),
        title: record.title.clone(),
        field: field.to_string(),
        value: value.to_string(),
        verdict: ProvenanceVerdict::InvalidProvenance,
        reason,
        hint: update_hint(&record.id, field),
    }
}

fn invalid_non_string(record: &BeadRecord, field: &str, json: &str) -> ProvenanceOffender {
    invalid_offender(
        record,
        field,
        json,
        format!(
            "new bug {}: metadata.{field} = {json} is not a string — one of {}",
            record.id,
            legal_values(field)
        ),
    )
}

/// The legal value set for `field`, rendered for reason lines and hints.
fn legal_values(field: &str) -> String {
    if field == FIELD_FOUND_BY {
        FOUND_BY_VALUES.join("|")
    } else {
        format!("{ESCAPED_NONE}|{ESCAPED_UNKNOWN}|DDL-<id>")
    }
}

/// The mechanical fix: one `bd update` setting the offending field.
fn update_hint(id: &str, field: &str) -> String {
    format!(
        "bd update {id} --set-metadata {field}=<{}>",
        legal_values(field)
    )
}
