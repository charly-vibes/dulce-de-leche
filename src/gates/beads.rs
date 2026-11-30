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

/// The default ticket-schema block stamped by `ddl init --gates`: bd
/// refuses `bd create`/`bd update` when `metadata.lane` or
/// `metadata.estimate_minutes` is missing or violates the schema (bd
/// 1.3.0+, verified in no-db mode). Write-once: a repo that edits the span
/// (extra fields, different enums) owns it — ddl never rewrites an
/// existing span, unlike the AGENTS.md managed blocks; the doctor check
/// (`ddl.repo.beads-validation`) reports armed-ness, not drift.
pub const BEADS_VALIDATION_BLOCK: &str = "\
# ddl-ticket-schema:start
# Ticket metadata schema — bd refuses bd create / bd update when a
# required metadata field is missing or violates this schema. Write-once:
# edit this span to change the schema; `ddl init --gates` never rewrites
# an existing span.
validation:
  metadata:
    mode: error
    fields:
      lane:
        type: enum
        required: true
        values: [afk, hitl, design, review]
      estimate_minutes:
        type: int
        required: true
        min: 5
        max: 240
# ddl-ticket-schema:end
";

/// Stamp the ticket-schema validation span into .beads/config.yaml
/// `content` (None = missing). Appends when no span and no foreign
/// `validation:` block exist; an existing span — ddl-stamped or
/// user-edited — or a foreign block is returned unchanged.
pub fn ensure_beads_validation(content: Option<&str>) -> (String, BeadsValidationChange) {
    let Some(text) = content else {
        return (
            BEADS_VALIDATION_BLOCK.to_string(),
            BeadsValidationChange::Written,
        );
    };
    if text.contains(VALIDATION_SPAN_START) {
        return (text.to_string(), BeadsValidationChange::Unchanged);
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
