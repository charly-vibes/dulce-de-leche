//! Beads no-db stamping and tracked-export policy decision (DDL.repo.beads-export).

/// Beads no-db stamp outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeadsChange {
    Created,
    FlippedToNoDb,
    Unchanged,
}

/// Stamp `no-db: true` into .beads/config.yaml `content` (None = missing).
/// - missing → created with no-db: true
/// - present with `no-db: false` → flipped to true
/// - present with `no-db: true` → unchanged
pub fn ensure_beads_nodb(content: Option<&str>) -> (String, BeadsChange) {
    match content {
        None => (
            "# Beads Configuration File\n\
             # Stamped by `ddl init --gates`. no-db keeps the issue store in\n\
             # .beads/issues.jsonl; on bd 1.x Dolt remains the storage backend\n\
             # and agents must never run dolt commands.\nno-db: true\n"
                .to_string(),
            BeadsChange::Created,
        ),
        Some(text) => {
            let key_present = text.lines().any(|l| l.trim_start().starts_with("no-db:"));
            if !key_present {
                let mut out = text.to_string();
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("# stamped by `ddl init --gates`\nno-db: true\n");
                return (out, BeadsChange::FlippedToNoDb);
            }
            let mut out = String::new();
            let mut flipped = false;
            for line in text.lines() {
                if line.trim_start().starts_with("no-db:") {
                    let value = line.split(':').nth(1).unwrap_or("").trim();
                    if value == "true" {
                        out.push_str(line);
                    } else {
                        out.push_str("no-db: true");
                        flipped = true;
                    }
                } else {
                    out.push_str(line);
                }
                out.push('\n');
            }
            (
                out,
                if flipped {
                    BeadsChange::FlippedToNoDb
                } else {
                    BeadsChange::Unchanged
                },
            )
        }
    }
}

/// Outcome of the beads ticket-schema validation stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeadsValidationChange {
    /// The validation span was appended to .beads/config.yaml.
    Written,
    /// A ddl-stamped span predating a stamp generation gained the key(s)
    /// it was missing additively — DDL-c0a9.21 inserts `on-close: error`,
    /// DDL-c0a9.20 exempts epics from the `lane`/`estimate_minutes`
    /// requirements (`required: false` + `unless: epic` on the stamped
    /// fields). Each migration inserts/flips only what ddl itself
    /// stamped; an on-close value the repo set is never rewritten.
    Migrated,
    /// A span already exists — left untouched (write-once policy).
    Unchanged,
    /// A foreign (non-ddl) top-level `validation:` block exists — left
    /// untouched: appending a second top-level key would make bd's yaml
    /// parser reject the whole config (duplicate-key detection), bricking
    /// every bd command in the repo.
    ForeignBlock,
}

/// Managed-span marker for the stamped ticket-schema block (write-once:
/// presence alone gates stamping; there is no rewrite path).
pub const VALIDATION_SPAN_START: &str = "# ddl-ticket-schema:start";

/// The closing marker of the ddl-stamped ticket-schema span; the
/// additive on-close migration only inserts between the two markers.
pub const VALIDATION_SPAN_END: &str = "# ddl-ticket-schema:end";

/// The default ticket-schema block stamped by `ddl init --gates`: bd
/// validates issue metadata against these fields on `bd create`/`bd
/// update` (a value violating the type, enum or range is refused) and
/// refuses `bd close` with an empty or terse (< 20 char) reason
/// (`validation.on-close: error`, bd 1.3.0+, verified in no-db mode).
/// The `lane`/`estimate_minutes` fields carry `required: false` +
/// `unless: epic`: epics are exempt from declaring them (no placeholder
/// `lane=design`/`estimate=5` schema-gaming — issue-review CLRT-002).
/// bd 1.3.0's schema is type-blind — it has no per-type scoping and
/// ignores the `unless` marker — so on today's bd those fields are
/// check-when-present for every type: the schema still refuses violating
/// values, and agents still declare them on actionable tickets.
/// Write-once: a repo that edits the span (extra fields, different
/// enums) owns it — ddl never rewrites an existing span (the exception
/// is the additive migrations below), unlike the AGENTS.md managed
/// blocks; the doctor check (`ddl.repo.beads-validation`) reports
/// armed-ness, not drift.
pub const BEADS_VALIDATION_BLOCK: &str = "\
# ddl-ticket-schema:start
# Ticket metadata schema — bd validates issue metadata against these
# fields on bd create / bd update (a value violating the type, enum or
# range is refused) and refuses bd close with an empty or terse (under
# 20 char) reason. Fields marked `unless: epic` are not required for
# issue_type=epic (epics carry no placeholder lane/estimate): bd 1.3.0's
# schema is type-blind, so those fields are check-when-present for every
# type and agents still declare them on actionable tickets. Write-once:
# edit this span to change the schema; `ddl init --gates` never rewrites
# an existing span.
validation:
  on-close: error
  metadata:
    mode: error
    fields:
      lane:
        type: enum
        required: false
        unless: epic
        values: [afk, hitl, design, review]
      estimate_minutes:
        type: int
        required: false
        unless: epic
        min: 5
        max: 240
# ddl-ticket-schema:end
";

/// Stamp the ticket-schema validation span into .beads/config.yaml
/// `content` (None = missing). Appends when no span and no foreign
/// `validation:` block exist. Write-once with two additive migrations
/// over a ddl-stamped span: DDL-c0a9.21 gains `on-close: error` inside
/// the span, and DDL-c0a9.20 exempts epics from the `lane` /
/// `estimate_minutes` requirements (each stamps its own keys, exactly
/// once; re-runs are unchanged). An on-close value the repo set (e.g.
/// `on-close: warn`) is never rewritten, a mangled span is never guessed
/// at, and a foreign block is returned unchanged.
pub fn ensure_beads_validation(content: Option<&str>) -> (String, BeadsValidationChange) {
    let Some(text) = content else {
        return (
            BEADS_VALIDATION_BLOCK.to_string(),
            BeadsValidationChange::Written,
        );
    };
    if text.contains(VALIDATION_SPAN_START) {
        return match migrate_stamped_span(text) {
            Some(out) => (out, BeadsValidationChange::Migrated),
            None => (text.to_string(), BeadsValidationChange::Unchanged),
        };
    }
    if has_beads_validation_block(text) {
        return (text.to_string(), BeadsValidationChange::ForeignBlock);
    }
    let mut out = text.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(BEADS_VALIDATION_BLOCK);
    (out, BeadsValidationChange::Written)
}

/// The two additive migrations over a ddl-stamped span, DDL-c0a9.21
/// first. Each migration owns exactly the keys ddl itself stamps and
/// keeps what the repo set; None when neither has anything to do. A
/// pre-.21 span gains both in one run.
fn migrate_stamped_span(text: &str) -> Option<String> {
    let close_migrated = insert_span_on_close(text);
    let base = close_migrated.as_deref().unwrap_or(text);
    let exempt_migrated = insert_span_epic_exempt(base);
    exempt_migrated.or(close_migrated)
}

/// The DDL-c0a9.21 additive migration: insert `  on-close: error` into the
/// ddl-stamped span right after its `validation:` line (a sibling of
/// `metadata:`). Returns None when there is nothing to do and the span
/// must stay byte-identical — no closing marker or no `validation:` line
/// (mangled span: the repo owns it, ddl does not guess), or an
/// `on-close` key already inside the span (the repo's value is never
/// rewritten, so `on-close: warn` survives every run).
fn insert_span_on_close(text: &str) -> Option<String> {
    let start = text.find(VALIDATION_SPAN_START)?;
    let end = text[start..].find(VALIDATION_SPAN_END)? + start;
    let span = &text[start..end];
    if span
        .lines()
        .any(|l| l.trim_start().starts_with("on-close:"))
    {
        return None;
    }
    let rel = span.find("\nvalidation:")?;
    let line_end = span[rel + 1..].find('\n')?;
    let after = start + rel + 1 + line_end + 1;
    Some(format!(
        "{}  on-close: error\n{}",
        &text[..after],
        &text[after..]
    ))
}

/// The DDL-c0a9.20 additive migration: exempt `issue_type=epic` from the
/// stamped span's `lane`/`estimate_minutes` requirements — each of those
/// fields' `required: true` line becomes `required: false` with an
/// `unless: epic` marker inserted right below it (same indentation).
/// Returns None — the span stays byte-identical — when there is nothing
/// to do: no closing marker (mangled span: ddl does not guess), a span
/// already carrying an `unless:` key (the repo's exemption shape is
/// never rewritten), a span not ending in a newline, or no stamped
/// `required: true` left under `lane:`/`estimate_minutes:`. Only keys
/// ddl itself stamped are touched: repo-added fields, changed enums and
/// any other hand edit survive verbatim. Composes with the on-close
/// migration — each inserts what it owns, keeps what exists.
fn insert_span_epic_exempt(text: &str) -> Option<String> {
    let start = text.find(VALIDATION_SPAN_START)?;
    let end = text[start..].find(VALIDATION_SPAN_END)? + start;
    let span = &text[start..end];
    if !span_needs_epic_exempt(span) || !span.ends_with('\n') {
        return None;
    }
    let flipped = flip_required_fields(span)?;
    let mut full = String::with_capacity(text.len() + 64);
    full.push_str(&text[..start]);
    full.push_str(&flipped);
    full.push_str(&text[end..]);
    Some(full)
}

/// The transform half of the DDL-c0a9.20 migration: rewrite each stamped
/// `lane:`/`estimate_minutes:` `required: true` line to `required: false`
/// and insert an `unless: epic` marker right below it (same
/// indentation). None when no line qualified — the caller's
/// `span_needs_epic_exempt` guard already filtered every other case out.
fn flip_required_fields(span: &str) -> Option<String> {
    let lines: Vec<&str> = span.lines().collect();
    let mut out = String::with_capacity(span.len() + 32);
    let mut changed = false;
    for (idx, line) in lines.iter().enumerate() {
        if line.trim_start() == "required: true"
            && matches!(
                owning_field(&lines, idx),
                Some("lane:") | Some("estimate_minutes:")
            )
        {
            let lead = &line[..line.len() - line.trim_start().len()];
            out.push_str(lead);
            out.push_str("required: false\n");
            out.push_str(lead);
            out.push_str("unless: epic\n");
            changed = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    changed.then_some(out)
}

/// Whether the ddl-stamped span still requires `lane`/`estimate_minutes`
/// from every ticket: one of those two fields declares `required: true`
/// and the span carries no `unless:` exemption marker (DDL-c0a9.20).
/// Shared by the migration guard and the doctor's exemption check so the
/// offered fix can never disagree with what the migration would do; a
/// span showing an `unless:` key of its own reads as exempt and is never
/// touched.
pub(crate) fn span_needs_epic_exempt(span: &str) -> bool {
    if span.lines().any(|l| l.trim_start().starts_with("unless:")) {
        return false;
    }
    let lines: Vec<&str> = span.lines().collect();
    lines.iter().enumerate().any(|(idx, line)| {
        line.trim_start() == "required: true"
            && matches!(
                owning_field(&lines, idx),
                Some("lane:") | Some("estimate_minutes:")
            )
    })
}

/// The nearest key line above `idx` with strictly smaller indentation
/// (blank lines skipped) — the YAML mapping key a property line belongs
/// to. Scopes the exemption migration to the `lane:` and
/// `estimate_minutes:` field blocks so a repo-added required field is
/// never flipped.
fn owning_field<'a>(lines: &[&'a str], idx: usize) -> Option<&'a str> {
    let indent = lines[idx].len() - lines[idx].trim_start().len();
    lines[..idx].iter().rev().find_map(|line| {
        if line.trim().is_empty() {
            return None;
        }
        let lead = line.len() - line.trim_start().len();
        (lead < indent).then(|| line.trim())
    })
}

/// A line starting with `validation:` after trimming — matches both the
/// nested-block form `bd config set validation.*` writes and the
/// flow-style form a hand-edited config may use. Used by the stamp guard
/// (never duplicate the key — bd's yaml parser rejects duplicate
/// top-level keys) and by the doctor's armed-ness check.
pub fn has_beads_validation_block(text: &str) -> bool {
    text.lines().any(|l| l.trim().starts_with("validation:"))
}

/// Snapshot of the beads export state `apply_gates_wiring` needs to decide
/// whether a pre-flip export is required (DDLBeads: the funkalization trap —
/// stamping `no-db: true` over an embedded-Dolt repo with no export makes
/// every existing issue invisible to bd).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BeadsExportInput {
    /// `.beads/embeddeddolt/` exists (a Dolt database holds issues).
    pub embeddeddolt_exists: bool,
    /// `.beads/issues.jsonl` exists.
    pub issues_jsonl_exists: bool,
}

/// True when the repo has beads data in a Dolt database but no JSONL export:
/// the export must happen BEFORE `no-db: true` is stamped, otherwise bd
/// (reading only the JSONL in no-db mode) reports an empty tracker.
pub fn beads_export_needs_export(input: &BeadsExportInput) -> bool {
    input.embeddeddolt_exists && !input.issues_jsonl_exists
}
