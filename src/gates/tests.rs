//! Gates wiring tests.

#[cfg(test)]
use super::*;

/// Default gate commands — the shipped rendering (`PRE_COMMIT_BLOCK`).
fn default_gates() -> GateCommands {
    GateCommands::default()
}

const COMMANDS_HOOK: &str = "\
pre-commit:
  parallel: true
  commands:
bd:
  run: bd hooks run pre-commit
fmt-check:
  glob: \"*.rs\"
  run: just fmt-check

pre-push:
  commands:
bd:
  run: bd hooks run pre-push
";

/// DDL-sl9: the pre-commit pretender gate must be armed.
///
/// `--diff-only` computes the changed-file set from the *unstaged* working
/// tree. A pre-commit hook runs after `git add`, so that set is empty by
/// construction and the gate exits 0 without scanning a single file.
/// `--staged` means "only check git-staged files", which is exactly the hook
/// context, and it keeps DDL-3fd's intent (a commit touching untouched
/// files that carry pre-existing violations is not blocked).
#[test]
fn pre_commit_pretender_gate_is_armed_against_staged_files() {
    let block = render_pre_commit_block(&default_gates());
    assert!(
        block.contains("      run: pretender check --staged --mode gate"),
        "pre-commit gate must scan staged files: {block}"
    );
    assert!(
        !block.contains("--diff-only"),
        "pre-commit gate must not read the unstaged tree: {block}"
    );
    // The default constant and the shipped block must agree, so the
    // documented default and the rendered gate cannot drift apart.
    assert!(DEFAULT_PRETENDER_GATE.contains("--staged"));
    assert!(!DEFAULT_PRETENDER_GATE.contains("--diff-only"));
}

#[test]
fn missing_lefthook_yml_is_created_with_both_managed_blocks() {
    let (out, change) = ensure_lefthook_gates(None, &default_gates()).unwrap();
    assert_eq!(change, Change::Created);
    assert!(out.contains("pre-commit:"));
    assert!(out.contains("pre-push:"));
    assert!(out.contains(PRE_COMMIT_BLOCK));
    assert!(out.contains(PRE_PUSH_BLOCK));
    // DDL-fw7: the created file must already chain the beads hooks —
    // `ddl init -y --gates` then `ddl doctor` must be clean for
    // ddl.repo.bd-hooks without a second manual pass.
    assert!(out.contains("bd hooks run pre-commit"));
    assert!(out.contains("bd hooks run pre-push"));
    // managed entries must live INSIDE commands: (indent > 2)
    for line in out.lines() {
        if line.contains("ddl-ah-check") || line.contains("ddl-pretender-gate") {
            assert!(
                line.starts_with("    "),
                "managed entry not indented under commands:: {line:?}"
            );
        }
    }
}

#[test]
fn block_is_inserted_inside_commands_preserving_existing_commands() {
    let (out, change) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);
    // existing commands preserved
    assert!(out.contains("bd hooks run pre-commit"));
    assert!(out.contains("just fmt-check"));
    // managed block after the pre-commit commands: line, before existing entries
    let cmds_pos = out.find("  commands:").unwrap();
    let managed_pos = out.find(MARKER_START_PREFIX).unwrap();
    let bd_pos = out.find("bd hooks run pre-commit").unwrap();
    assert!(cmds_pos < managed_pos && managed_pos < bd_pos);
    assert!(out.contains(PRE_COMMIT_BLOCK));
    assert!(out.contains(PRE_PUSH_BLOCK));
}

#[test]
fn rerun_is_idempotent_no_duplicates() {
    let (once, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    let (twice, change) = ensure_lefthook_gates(Some(&once), &default_gates()).unwrap();
    assert_eq!(change, Change::Unchanged);
    assert_eq!(once, twice);
    assert_eq!(twice.matches(MARKER_START_PREFIX).count(), 4); // pre-commit, pre-push, commit-msg, post-commit (DDL-12ar)
}

#[test]
fn mangled_block_outside_commands_is_repaired() {
    // espectacular mangle class: ah writer glued the managed block
    // directly under `pre-commit:` instead of inside `commands:`
    let mangled = "\
pre-commit:
# ddl:managed:start (pre-commit)
  ah-check:
    run: ah check
# ddl:managed:end (pre-commit)

  parallel: true
  commands:
spec-gates:
  run: spk lint openspec
";
    let (out, change) = ensure_lefthook_gates(Some(mangled), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);
    // stray block removed (no markers glued at top of section)
    assert!(!out.contains("\n# ddl:managed:start (pre-commit)\n"));
    // repaired inside commands:, existing commands kept
    let cmds_pos = out.find("  commands:").unwrap();
    let managed_pos = out.find(MARKER_START_PREFIX).unwrap();
    assert!(cmds_pos < managed_pos);
    assert!(out.contains("run: pretender check --staged --mode gate"));
    assert!(out.contains("run: spk lint openspec/specs || test $? -eq 2"));
    assert!(out.contains(PRE_COMMIT_BLOCK));
    // exactly one pre-commit marker pair
    assert_eq!(out.matches("(pre-commit)").count(), 2); // start + end
}

#[test]
fn hook_without_commands_gets_commands_added() {
    let bare = "pre-commit:\n  parallel: true\n";
    let (out, change) = ensure_lefthook_gates(Some(bare), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);
    let cmds_pos = out.find("  commands:").unwrap();
    let managed_pos = out.find(MARKER_START_PREFIX).unwrap();
    assert!(cmds_pos < managed_pos);
    assert!(out.contains(PRE_COMMIT_BLOCK));
}

#[test]
fn gitignore_entries_added_idempotently() {
    let (out, added) = ensure_gitignore_tool_dirs(None);
    assert_eq!(
        added,
        GITIGNORE_TOOL_DIR_ENTRIES
            .iter()
            .chain(GITIGNORE_BEADS_NEGATION.iter())
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert!(out.contains(".testaruda/"));
    // The beads tracked-export negation block (DDL-9kz.2).
    assert!(out.contains("!.beads/"));
    assert!(out.contains(".beads/embeddeddolt/"));

    let existing = "target/\n.ddl/**/*.db\n";
    let (out2, added2) = ensure_gitignore_tool_dirs(Some(existing));
    assert_eq!(added2.len(), 4);
    assert!(out2.starts_with("target/")); // existing content preserved

    let (out3, added3) = ensure_gitignore_tool_dirs(Some(&out));
    assert!(added3.is_empty(), "re-run must not duplicate: {added3:?}");
    assert_eq!(out3, out);
}

#[test]
fn wiring_report_reports_export_and_staging_fields() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".beads/embeddeddolt")).unwrap();
    std::fs::write(
        dir.path().join(".beads/config.yaml"),
        "# Beads Configuration File\nno-db: false\n",
    )
    .unwrap();
    // A JSONL pre-seeded so no bd subprocess result leaks into the assert.
    std::fs::write(dir.path().join(".beads/issues.jsonl"), "{}").unwrap();
    // No git repo here → staging is a no-op (best-effort).
    let report = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report.beads, BeadsChange::FlippedToNoDb);
    assert!(!report.beads_exported, "jsonl already present → no export");
    assert!(
        report.beads_staged.is_empty(),
        "no git repo → nothing staged"
    );
    let config = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    assert!(config.contains("no-db: true"));
}

/// The pre-DDL-c0a9.21 stamped span — what `ddl init --gates` wrote
/// before the close gate existed: ddl markers and the metadata schema,
/// no `on-close` key.
const LEGACY_SPAN: &str = "\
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

#[test]
fn fresh_stamp_carries_the_on_close_gate() {
    let (out, change) = ensure_beads_validation(None);
    assert_eq!(change, BeadsValidationChange::Written);
    assert_eq!(out.matches("on-close:").count(), 1, "{out}");
    assert!(out.contains("  on-close: error"), "{out}");
    // Sibling of `metadata:` — inside the span, right after `validation:`.
    let vpos = out.find("validation:\n").unwrap();
    let on_close = out.find("on-close: error").unwrap();
    let metadata = out.find("  metadata:").unwrap();
    assert!(vpos < on_close && on_close < metadata);
    // The fresh block's `validation:` section is exactly the legacy
    // span's after the real additive migrations — stamp and migration
    // land on the same end state (comment prose may differ between
    // generations; the keys do not).
    let (migrated, change) = ensure_beads_validation(Some(LEGACY_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    let section = |t: &str| {
        let start = t.find("validation:\n").unwrap();
        let end = t.find(VALIDATION_SPAN_END).unwrap();
        t[start..end].to_string()
    };
    assert_eq!(section(&out), section(&migrated));
}

#[test]
fn fresh_stamp_exempts_epics_from_required_metadata() {
    // CLRT-002: the stamped schema must not force placeholder
    // lane/estimate_minutes onto epics. The stamped fields are
    // `required: false` + `unless: epic` (bd 1.3.0's schema is
    // type-blind and ignores the marker, so on today's bd they are
    // check-when-present for every type); enums and bounds survive.
    let (out, change) = ensure_beads_validation(None);
    assert_eq!(change, BeadsValidationChange::Written);
    // Count field-level markers only (own line, field indent): the span's
    // comment prose also mentions `unless: epic` and `required: false`.
    assert_eq!(out.matches("\n        unless: epic\n").count(), 2, "{out}");
    assert_eq!(
        out.matches("\n        required: false\n").count(),
        2,
        "{out}"
    );
    assert!(out.contains(
        "      lane:\n        type: enum\n        required: false\n        unless: epic\n        values: [afk, hitl, design, review]\n"
    ), "{out}");
    assert!(out.contains(
        "      estimate_minutes:\n        type: int\n        required: false\n        unless: epic\n        min: 5\n        max: 240\n"
    ), "{out}");
    // Re-stamp: unchanged.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

#[test]
fn migration_adds_on_close_to_a_legacy_span_exactly_once() {
    // A pre-DDL-c0a9.21 span gains BOTH additive migrations in one run:
    // the close gate (DDL-c0a9.21) and the epic exemption (DDL-c0a9.20).
    let (out, change) = ensure_beads_validation(Some(LEGACY_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert_eq!(out.matches("on-close:").count(), 1, "{out}");
    assert!(out.contains("  on-close: error"));
    assert_eq!(out.matches("unless: epic").count(), 2, "{out}");
    assert_eq!(out.matches("required: false").count(), 2, "{out}");
    // Additive: removing the inserted lines and restoring the flipped
    // values restores the legacy span byte-identically — no other line
    // moved or changed.
    let restored = out.replace("  on-close: error\n", "").replace(
        "        required: false\n        unless: epic\n",
        "        required: true\n",
    );
    assert_eq!(restored, LEGACY_SPAN);
    // Re-run: unchanged — inserted exactly once across runs.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

/// The post-DDL-c0a9.21 stamped span — what `ddl init --gates` wrote
/// between the close gate (DDL-c0a9.21) and the epic exemption
/// (DDL-c0a9.20): the metadata schema still `required: true`.
const POST_ONCLOSE_SPAN: &str = "\
# ddl-ticket-schema:start
# Ticket metadata schema — bd refuses bd create / bd update when a
# required metadata field is missing or violates this schema, and refuses
# bd close with an empty or terse (under 20 char) reason. Write-once:
# edit this span to change the schema; `ddl init --gates` never rewrites
# an existing span.
validation:
  on-close: error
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

#[test]
fn migration_adds_epic_exempt_to_a_post_onclose_span_exactly_once() {
    // The pure DDL-c0a9.20 delta on a span that already carries the
    // close gate: only the exemption lines are added, the on-close key
    // the .21 migration inserted stays byte-identical.
    let (out, change) = ensure_beads_validation(Some(POST_ONCLOSE_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(out.contains("  on-close: error"), "{out}");
    // `unless: epic` sits right under each flipped `required:` line at
    // the same indentation; values and bounds are untouched.
    assert!(out.contains(
        "      lane:\n        type: enum\n        required: false\n        unless: epic\n        values: [afk, hitl, design, review]\n"
    ), "{out}");
    assert!(out.contains(
        "      estimate_minutes:\n        type: int\n        required: false\n        unless: epic\n        min: 5\n        max: 240\n"
    ), "{out}");
    // Additive: restoring the flipped values removes exactly what the
    // migration wrote.
    assert_eq!(
        out.replace(
            "        required: false\n        unless: epic\n",
            "        required: true\n"
        ),
        POST_ONCLOSE_SPAN
    );
    // Re-run: unchanged — inserted exactly once across runs.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

#[test]
fn migration_never_rewrites_a_repo_owned_on_close_value() {
    // A repo that set `on-close: warn` owns that key — it survives every
    // migration — while the exemption (ddl's own keys) still lands.
    let owned = LEGACY_SPAN.replace("validation:\n", "validation:\n  on-close: warn\n");
    let (out, change) = ensure_beads_validation(Some(&owned));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(out.contains("  on-close: warn"), "{out}");
    assert_eq!(out.matches("unless: epic").count(), 2, "{out}");
    // Re-run: unchanged — the repo's value and the exemption both stable.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

#[test]
fn migration_ignores_a_mangled_span() {
    // Start marker without the end marker: the repo owns the mangled
    // span — ddl does not guess where `validation:` ends.
    let mangled = "# ddl-ticket-schema:start\nvalidation:\n  metadata:\n    mode: error\n";
    let (out, change) = ensure_beads_validation(Some(mangled));
    assert_eq!(change, BeadsValidationChange::Unchanged);
    assert_eq!(out, mangled, "byte-identical: no line inserted");
}

#[test]
fn ensure_beads_validation_stamps_once_and_preserves_edits() {
    let (out, change) = ensure_beads_validation(None);
    assert_eq!(change, BeadsValidationChange::Written);
    assert!(out.contains("validation:"));
    assert!(out.contains("mode: error"));
    assert!(out.contains("estimate_minutes:"));

    // Foreign config without a validation block gets the span appended,
    // existing content untouched.
    let (out2, change2) =
        ensure_beads_validation(Some("# Beads Configuration File\nno-db: true\n"));
    assert_eq!(change2, BeadsValidationChange::Written);
    assert!(out2.starts_with("# Beads Configuration File\nno-db: true\n"));

    // Idempotent.
    let (out3, change3) = ensure_beads_validation(Some(&out));
    assert_eq!(change3, BeadsValidationChange::Unchanged);
    assert_eq!(out3, out);
}

#[test]
fn migration_exempts_a_user_extended_span_keeping_the_addition() {
    // A span predating the exemption that the user extended: the user's
    // `origin` field is theirs and survives byte-identically, while the
    // exemption lands on the stamped lane/estimate_minutes fields
    // (write-once with the additive migrations).
    let edited = POST_ONCLOSE_SPAN.replace(
        "      lane:",
        "      origin:\n        type: string\n        required: false\n      lane:",
    );
    let (out, change) = ensure_beads_validation(Some(&edited));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(
        out.contains("      origin:\n        type: string\n        required: false\n      lane:"),
        "user-added origin field byte-identical: {out}"
    );
    assert_eq!(out.matches("unless: epic").count(), 2, "{out}");
    // Re-run: unchanged.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

#[test]
fn migration_never_touches_a_repo_added_required_field() {
    // A repo-added field with its own `required: true` is the repo's —
    // the exemption flips only the stamped lane/estimate_minutes fields.
    let edited = POST_ONCLOSE_SPAN.replace(
        "# ddl-ticket-schema:end",
        "      severity:\n        type: enum\n        required: true\n        values: [low, high]\n# ddl-ticket-schema:end",
    );
    let (out, change) = ensure_beads_validation(Some(&edited));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(
        out.contains(
            "      severity:\n        type: enum\n        required: true\n        values: [low, high]\n"
        ),
        "repo-added field byte-identical: {out}"
    );
    assert_eq!(out.matches("unless: epic").count(), 2, "{out}");
}

#[test]
fn detect_healthy_when_fully_armed() {
    let (stamped, _) = ensure_beads_validation(Some("no-db: true\n"));
    assert!(detect_beads_validation_problems(Some(&stamped)).is_empty());

    // User hand-configured validation (no ddl span) with mode error and
    // the close gate armed → healthy.
    let manual = "validation:\n  on-close: error\n  metadata:\n    mode: error\n    fields:\n      lane:\n        type: enum\n        required: true\n";
    assert!(detect_beads_validation_problems(Some(manual)).is_empty());

    // CRLF line endings (Windows-authored config) still read as armed.
    let crlf = "validation:\r\n    on-close: error\r\n    metadata:\r\n        mode: error\r\n        fields:\r\n";
    assert!(detect_beads_validation_problems(Some(crlf)).is_empty());
}

#[test]
fn detect_reports_missing_on_close_with_init_fix() {
    // A ddl-stamped span missing both migrations (pre-DDL-c0a9.21 repo)
    // → exactly the two problems whose fix really is the stamp: the
    // additive migrations insert `on-close: error` and the epic
    // exemption into the span.
    let p = detect_beads_validation_problems(Some(LEGACY_SPAN));
    assert_eq!(p.len(), 2, "{p:?}");
    assert!(p[0].0.contains("on-close"), "{p:?}");
    assert_eq!(p[0].1, "ddl init --gates");
    assert!(
        p.iter()
            .any(|(m, _)| m.contains("epic") && m.contains("lane")),
        "{p:?}"
    );
    assert!(p.iter().all(|(_, f)| *f == "ddl init --gates"), "{p:?}");

    let (migrated, change) = ensure_beads_validation(Some(LEGACY_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(detect_beads_validation_problems(Some(&migrated)).is_empty());
}

#[test]
fn detect_reports_missing_epic_exempt_with_init_fix() {
    // A span that already carries the close gate but predates the epic
    // exemption → the exemption problem, with the init fix that really
    // repairs it. Hand-armed validation without a ddl span is NOT
    // flagged: the migration never touches a foreign block, so the
    // manual case stays healthy (detect_healthy_when_fully_armed).
    let p = detect_beads_validation_problems(Some(POST_ONCLOSE_SPAN));
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(
        p[0].0.contains("unless: epic") || p[0].0.contains("epic"),
        "{p:?}"
    );
    assert_eq!(p[0].1, "ddl init --gates");

    let (migrated, change) = ensure_beads_validation(Some(POST_ONCLOSE_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(detect_beads_validation_problems(Some(&migrated)).is_empty());

    // A fresh stamp already exempts epics → healthy.
    let (fresh, _) = ensure_beads_validation(None);
    assert!(detect_beads_validation_problems(Some(&fresh)).is_empty());
}

#[test]
fn detect_reports_metadata_and_on_close_gaps() {
    // Mode armed but warn (not error) → creation not refused; the fix is
    // an EDIT — stamping would duplicate the key and brick bd. The
    // non-`error` on-close value is reported too, with the INIT fix per
    // DDL-c0a9.21 (the message names the manual edit: ddl never rewrites
    // a repo-owned value).
    let warn = "validation:\n  on-close: warn\n  metadata:\n    mode: warn\n    fields:\n      lane:\n        type: enum\n";
    let p = detect_beads_validation_problems(Some(warn));
    assert!(p.iter().any(|(m, _)| m.contains("mode")), "{p:?}");
    assert!(
        p.iter()
            .any(|(m, _)| m.contains("on-close") && m.contains("never rewrites")),
        "{p:?}"
    );
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("mode") && *f == "edit .beads/config.yaml"),
        "{p:?}"
    );
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("on-close") && *f == "ddl init --gates"),
        "{p:?}"
    );
}

#[test]
fn detect_beads_validation_warn_needs_edit_and_fields_required() {
    // Mode armed but warn (not error) → creation not refused; the fix is
    // an EDIT — stamping would duplicate the key and brick bd. Since
    // DDL-c0a9.21 the config also lacks `on-close`, so detect reports a
    // second problem whose fix really is the stamp.
    let warn =
        "validation:\n  metadata:\n    mode: warn\n    fields:\n      lane:\n        type: enum\n";
    let p = detect_beads_validation_problems(Some(warn));
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("mode") && *f == "edit .beads/config.yaml"),
        "{p:?}"
    );
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("on-close") && *f == "ddl init --gates"),
        "{p:?}"
    );

    // Mode error but no fields → schema checks nothing.
    let no_fields = "validation:\n  metadata:\n    mode: error\n";
    let p = detect_beads_validation_problems(Some(no_fields));
    assert!(p.iter().any(|(m, _)| m.contains("fields")), "{p:?}");
}

#[test]
fn detect_beads_validation_crlf_and_flow_style_edge_cases() {
    // CRLF line endings (Windows-authored config) still read as armed —
    // armed means metadata AND the on-close gate (DDL-c0a9.21).
    let crlf = "validation:\r\n    on-close: error\r\n    metadata:\r\n        mode: error\r\n        fields:\r\n";
    assert!(detect_beads_validation_problems(Some(crlf)).is_empty());

    // Flow-style YAML parses in bd but is a known blind spot: reported as
    // unarmed with the EDIT fix, never the stamp.
    let flow = "validation: {metadata: {mode: error, fields: {lane: {type: enum}}}}\n";
    let p = detect_beads_validation_problems(Some(flow));
    assert!(!p.is_empty(), "{p:?}");
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("mode") && *f == "edit .beads/config.yaml"),
        "{p:?}"
    );
    assert!(
        p.iter()
            .any(|(m, f)| m.contains("on-close") && *f == "ddl init --gates"),
        "{p:?}"
    );
}

#[test]
fn ensure_beads_validation_never_duplicates_a_foreign_block() {
    // Nested-block form (what `bd config set validation.*` writes).
    let foreign = "# Beads Configuration File\nno-db: true\nvalidation:\n    metadata:\n        mode: error\n";
    let (out, change) = ensure_beads_validation(Some(foreign));
    assert_eq!(change, BeadsValidationChange::ForeignBlock);
    assert_eq!(out, foreign, "byte-identical: no second validation: key");

    // Flow-style form (hand-edited config).
    let flow = "validation: {metadata: {mode: error, fields: {lane: {type: enum}}}}\n";
    let (out2, change2) = ensure_beads_validation(Some(flow));
    assert_eq!(change2, BeadsValidationChange::ForeignBlock);
    assert_eq!(out2, flow);

    // Foreign block carrying its own on-close value: never migrated
    // (the migration only touches ddl-stamped spans) and never rewritten.
    let foreign_on_close = "# Beads Configuration File\nno-db: true\nvalidation:\n    on-close: warn\n    metadata:\n        mode: error\n";
    let (out3, change3) = ensure_beads_validation(Some(foreign_on_close));
    assert_eq!(change3, BeadsValidationChange::ForeignBlock);
    assert_eq!(out3, foreign_on_close);
}

#[test]
fn wiring_stamps_beads_validation_and_report_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let report = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report.beads_validation, BeadsValidationChange::Written);
    let config = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    assert!(config.contains("mode: error"), "{config}");
    assert!(config.contains("on-close: error"), "{config}");
    // Re-run: idempotent.
    let report2 = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report2.beads_validation, BeadsValidationChange::Unchanged);
}

#[test]
fn wiring_migrates_a_legacy_span_and_report_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".beads")).unwrap();
    std::fs::write(dir.path().join(".beads/config.yaml"), LEGACY_SPAN).unwrap();
    let report = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report.beads_validation, BeadsValidationChange::Migrated);
    let config = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    assert_eq!(config.matches("on-close:").count(), 1, "{config}");
    assert!(config.contains("on-close: error"), "{config}");
    // Re-run: idempotent — no second insertion.
    let report2 = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report2.beads_validation, BeadsValidationChange::Unchanged);
    let config2 = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    assert_eq!(config2, config, "byte-identical on re-run");
}

#[test]
fn wiring_leaves_a_foreign_validation_block_alone() {
    let dir = tempfile::tempdir().unwrap();
    let foreign =
        "# Beads Configuration File\nno-db: true\nvalidation:\n    metadata:\n        mode: warn\n";
    std::fs::create_dir_all(dir.path().join(".beads")).unwrap();
    std::fs::write(dir.path().join(".beads/config.yaml"), foreign).unwrap();
    let report = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report.beads_validation, BeadsValidationChange::ForeignBlock);
    let config = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    assert_eq!(config, foreign, "no duplicate validation: key appended");
}

// ---- real-bd probes (DDL-c0a9.20) -----------------------------------------
//
// The stamped exemption is only as real as bd's behavior, so these tests
// invoke the actual `bd` binary — the same deviation from the hermetic
// stub pattern as tests/beads_onclose_gate.rs (the integration twin of
// this block): the invariant under test is bd's own schema validation.
// Hosts without bd >= 1.3.0 report a skip instead of failing.

/// Whether the host bd can arm the stamped schema (bd 1.3.0+).
fn bd_available() -> bool {
    let Ok(out) = std::process::Command::new(bd_binary())
        .arg("--version")
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let Some(rest) = text.strip_prefix("bd version ") else {
        return false;
    };
    let core = rest.split([' ', '\n', '-']).next().unwrap_or("");
    let mut digits = core.split('.');
    let Some(major) = digits.next().and_then(|m| m.parse::<u64>().ok()) else {
        return false;
    };
    let minor = digits
        .next()
        .and_then(|m| m.parse::<u64>().ok())
        .unwrap_or(0);
    major > 1 || (major == 1 && minor >= 3)
}

/// Seed a no-db beads repo whose `.beads/config.yaml` ends up carrying
/// the fresh stamp — the exact end state `ddl init --gates` produces.
fn bd_stamped_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".beads")).unwrap();
    std::fs::write(
        dir.path().join(".beads/config.yaml"),
        ensure_beads_nodb(None).0,
    )
    .unwrap();
    let seeded = run_bd(dir.path(), &["init", "-q"]);
    assert!(
        seeded.status.success(),
        "bd init failed: {}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let config = std::fs::read_to_string(dir.path().join(".beads/config.yaml")).unwrap();
    let (stamped, change) = ensure_beads_validation(Some(&config));
    assert_eq!(change, BeadsValidationChange::Written);
    std::fs::write(dir.path().join(".beads/config.yaml"), stamped).unwrap();
    dir
}

/// The bd binary the environment provisions: the ddl shim when it
/// carries one, else PATH. CI prepends `$HOME/.ddl/shims` to PATH
/// (ci.yml), so the shim-resolved pin (bd 1.3.4) and a dev machine's
/// PATH-resolved bd (locally 1.3.0) are different binaries — resolving
/// the shim explicitly pins dev and CI to the same probe target.
/// (Mirrors tests/common/mod.rs `provisioned_binary`; unit tests can't
/// include that module.)
fn bd_binary() -> std::path::PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let shim = std::path::Path::new(&home)
            .join(".ddl")
            .join("shims")
            .join("bd");
        if shim.is_file() {
            return shim;
        }
    }
    std::path::PathBuf::from("bd")
}

/// A bd command in `dir` with the invoking shell's bd/ddl state env
/// scrubbed (`BEADS_DIR=.ddl/beads` is this repo's tracker export): the
/// probe must resolve the fixture's `.beads`, not the host session's
/// state. Deliberate per-test env would be applied after this scrub.
fn bd_command(bin: &std::path::Path, dir: &std::path::Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(bin);
    cmd.current_dir(dir);
    for var in ["BEADS_DIR", "BEADS_DB"] {
        cmd.env_remove(var);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("DDL_")) {
            cmd.env_remove(name);
        }
    }
    cmd
}

/// Dump a real-bd probe to the test's captured stdout. Runners keep
/// captured stdout but truncate process stderr to a few lines
/// (testaruda: last 5, all compile noise), so the full capture must
/// travel in println!s for a CI failure to be diagnosable.
fn report_probe(args: &[&str], out: &std::process::Output) {
    println!("probe bd {args:?} → {}", out.status);
    println!("probe stdout:\n{}", String::from_utf8_lossy(&out.stdout));
    println!("probe stderr:\n{}", String::from_utf8_lossy(&out.stderr));
}

/// Run bd with `args` in the fixture repo; returns raw output. Always
/// reports the probe to captured stdout (hidden while the test passes,
/// shown on failure).
fn run_bd(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    let out = bd_command(&bd_binary(), dir).args(args).output().unwrap();
    report_probe(args, &out);
    out
}

/// Run bd with `args`, asserting success, and parse its `--json` output.
fn bd_json(dir: &std::path::Path, args: &[&str]) -> serde_json::Value {
    let out = run_bd(dir, args);
    assert!(
        out.status.success(),
        "bd {args:?} failed: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("bd --json output parses")
}

/// `bd create ... --json` in the fixture repo, returning the new id.
fn bd_create(dir: &std::path::Path, args: &[&str]) -> String {
    bd_json(dir, args)["id"]
        .as_str()
        .expect("bd create --json carries an id")
        .to_string()
}

/// Placeholder metadata a legacy epic carries (the pre-DDL-c0a9.20
/// schema-gaming values).
const PLACEHOLDER_METADATA: &str = r#"{"lane":"design","estimate_minutes":5}"#;

/// A stamped no-db repo, or None when the host lacks bd >= 1.3.0 (the
/// caller reports a skip instead of failing).
fn bd_repo_or_skip() -> Option<tempfile::TempDir> {
    if !bd_available() {
        eprintln!("skipping: bd >= 1.3.0 not found (shim or PATH)");
        return None;
    }
    Some(bd_stamped_repo())
}

#[test]
fn bd_epic_create_without_metadata_succeeds() {
    let Some(dir) = bd_repo_or_skip() else { return };
    // A bare epic create — no --metadata flag at all — must not be
    // refused by the stamped schema (no placeholder values).
    let out = run_bd(
        dir.path(),
        &["create", "-t", "epic", "epic exemption probe", "--json"],
    );
    assert!(
        out.status.success(),
        "bd must not refuse a bare epic create: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `bd update --unset-metadata` of both placeholder keys on `id`.
fn drop_epic_placeholders(dir: &std::path::Path, id: &str) {
    let out = run_bd(
        dir,
        &[
            "update",
            id,
            "--unset-metadata",
            "lane",
            "--unset-metadata",
            "estimate_minutes",
        ],
    );
    assert!(
        out.status.success(),
        "bd must let an epic drop the placeholders: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn bd_epic_drops_placeholder_metadata() {
    let Some(dir) = bd_repo_or_skip() else { return };
    // A legacy epic carrying the old placeholders can drop them.
    let id = bd_create(
        dir.path(),
        &[
            "create",
            "-t",
            "epic",
            "placeholder-drop probe",
            "--metadata",
            PLACEHOLDER_METADATA,
            "--json",
        ],
    );
    drop_epic_placeholders(dir.path(), &id);
    // And the dropped state survives re-validation (bd show re-reads).
    let issues = bd_json(dir.path(), &["show", &id, "--json"]);
    let metadata = &issues[0]["metadata"];
    assert!(
        metadata.is_null() || metadata == &serde_json::json!({}),
        "epic metadata must be empty after the drop: {metadata}"
    );
}

/// `bd create` args violating the stamped lane enum (the value is
/// present, so check-when-present enforcement must refuse it).
const ENUM_PROBE: &[&str] = &[
    "create",
    "-t",
    "task",
    "enum probe",
    "--metadata",
    r#"{"lane":"bogus","estimate_minutes":15}"#,
];
/// `bd create` args violating the stamped estimate floor.
const RANGE_PROBE: &[&str] = &[
    "create",
    "-t",
    "task",
    "range probe",
    "--metadata",
    r#"{"lane":"review","estimate_minutes":1}"#,
];

/// Run bd with `args`, asserting refusal, and return the stderr text
/// (bd's schema-violation message names the offending field).
fn bd_refusal_stderr(dir: &std::path::Path, args: &[&str]) -> String {
    let out = run_bd(dir, args);
    assert!(
        !out.status.success(),
        "bd must refuse {args:?}: {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn bd_task_schema_still_refuses_violating_values() {
    // Check-when-present: a lane outside the enum is refused, and so is
    // an estimate below the stamped floor.
    let Some(dir) = bd_repo_or_skip() else { return };
    let stderr = bd_refusal_stderr(dir.path(), ENUM_PROBE);
    assert!(
        stderr.contains("metadata.lane"),
        "must name the field: {stderr}"
    );
    let stderr = bd_refusal_stderr(dir.path(), RANGE_PROBE);
    assert!(
        stderr.contains("estimate_minutes"),
        "must name the field: {stderr}"
    );
}

#[test]
fn bd_task_without_metadata_is_accepted_until_bd_learns_unless() {
    // Documented capability boundary (DDL-c0a9.20): bd 1.3.0's metadata
    // schema is type-blind — it cannot scope a requirement by issue
    // type and silently ignores the `unless: epic` marker — so the
    // stamped fields are check-when-present for EVERY type. A task
    // without metadata is therefore accepted on today's bd; the
    // actionable-ticket requirement lives in the agent convention, not
    // the schema. TRIPWIRE: when a future bd honors `unless`, this
    // create starts failing — flip the stamp's `required` back to true
    // and delete this test (bd_epic_create_without_metadata_succeeds
    // pins the exemption half that keeps working).
    let Some(dir) = bd_repo_or_skip() else { return };
    let out = run_bd(
        dir.path(),
        &["create", "-t", "task", "type-blind probe", "--json"],
    );
    assert!(
        out.status.success(),
        "bd 1.3.0 accepts a task without metadata (type-blind schema): {} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn beads_nodb_created_flipped_and_stable() {
    let (out, change) = ensure_beads_nodb(None);
    assert_eq!(change, BeadsChange::Created);
    assert!(out.contains("no-db: true"));

    let (out2, change2) = ensure_beads_nodb(Some("# Beads Configuration File\nno-db: false\n"));
    assert_eq!(change2, BeadsChange::FlippedToNoDb);
    assert!(out2.contains("no-db: true"));
    assert!(!out2.contains("no-db: false"));

    let (out3, change3) = ensure_beads_nodb(Some("# Beads Configuration File\nno-db: true\n"));
    assert_eq!(change3, BeadsChange::Unchanged);
    assert_eq!(out3, "# Beads Configuration File\nno-db: true\n");
}

#[test]
fn detect_beads_export_problems_covers_invariant() {
    // No .beads at all → healthy (nothing to check).
    let base = BeadsExportProblemsInput {
        beads_dir_exists: false,
        ..Default::default()
    };
    assert!(detect_beads_export_problems(&base).is_empty());

    // Healthy no-db repo: tracked, fresh export.
    let healthy = BeadsExportProblemsInput {
        beads_dir_exists: true,
        config_exists: true,
        config_no_db: true,
        embeddeddolt_exists: false,
        issues_jsonl_exists: true,
        issues_jsonl_tracked: Some(true),
        issues_jsonl_lines: Some(41),
        bd_count: Some(41),
    };
    assert!(detect_beads_export_problems(&healthy).is_empty());

    // db-mode config without the flip.
    let db_mode = BeadsExportProblemsInput {
        beads_dir_exists: true,
        config_exists: true,
        config_no_db: false,
        ..healthy
    };
    let p = detect_beads_export_problems(&db_mode);
    assert!(p.iter().any(|m| m.contains("no-db mode")), "{p:?}");

    // DB with data but no export (funkalization trap).
    let no_export = BeadsExportProblemsInput {
        beads_dir_exists: true,
        embeddeddolt_exists: true,
        issues_jsonl_exists: false,
        issues_jsonl_tracked: None,
        config_exists: true,
        config_no_db: true,
        ..Default::default()
    };
    let p = detect_beads_export_problems(&no_export);
    assert!(
        p.iter().any(|m| m.contains("issues.jsonl is missing")),
        "{p:?}"
    );

    // Export present but untracked (gently trap).
    let untracked = BeadsExportProblemsInput {
        beads_dir_exists: true,
        config_exists: true,
        config_no_db: true,
        issues_jsonl_exists: true,
        issues_jsonl_tracked: Some(false),
        ..healthy
    };
    let p = detect_beads_export_problems(&untracked);
    assert!(p.iter().any(|m| m.contains("not tracked")), "{p:?}");

    // Stale export (uarup/titi/XAct trap).
    let stale = BeadsExportProblemsInput {
        beads_dir_exists: true,
        embeddeddolt_exists: false,
        config_exists: true,
        config_no_db: true,
        issues_jsonl_exists: true,
        issues_jsonl_tracked: Some(true),
        issues_jsonl_lines: Some(3),
        bd_count: Some(7),
    };
    let p = detect_beads_export_problems(&stale);
    assert!(p.iter().any(|m| m.contains("stale")), "{p:?}");

    // bd absent → staleness skipped, other checks still run.
    let no_bd = BeadsExportProblemsInput {
        beads_dir_exists: true,
        embeddeddolt_exists: false,
        config_exists: true,
        config_no_db: true,
        issues_jsonl_exists: true,
        issues_jsonl_tracked: Some(true),
        issues_jsonl_lines: Some(3),
        bd_count: None,
    };
    assert!(detect_beads_export_problems(&no_bd).is_empty());
}

#[test]
fn beads_export_needs_export_only_when_db_exists_and_jsonl_missing() {
    let input = |db: bool, jsonl: bool| BeadsExportInput {
        embeddeddolt_exists: db,
        issues_jsonl_exists: jsonl,
    };
    // DB with no export → the funkalization trap: flipping no-db would
    // hide every issue. Export must happen first.
    assert!(beads_export_needs_export(&input(true, false)));
    // No DB (pure no-db repo or pre-init) → nothing to export.
    assert!(!beads_export_needs_export(&input(false, false)));
    assert!(!beads_export_needs_export(&input(false, true)));
    // Export already present → no-op.
    assert!(!beads_export_needs_export(&input(true, true)));
}

#[test]
fn detect_flags_missing_file_and_clean_wiring() {
    assert_eq!(
        detect_lefthook_gates_problems(None, &default_gates()),
        vec!["lefthook.yml not found — run `ddl init --gates`"]
    );
    // The fixture fixture has the managed blocks wired by hand? No — the
    // plain COMMANDS_HOOK fixture has no managed blocks at all.
    let problems = detect_lefthook_gates_problems(Some(COMMANDS_HOOK), &default_gates());
    assert_eq!(problems.len(), 4, "all four hooks missing: {problems:?}");
    assert!(problems[0].contains("pre-commit managed block missing"));
    assert!(problems[1].contains("pre-push managed block missing"));
    assert!(problems[2].contains("commit-msg managed block missing"));
    assert!(problems[3].contains("post-commit managed block missing"));

    // Fully wired (idempotent output of ensure) → no problems.
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert!(detect_lefthook_gates_problems(Some(&wired), &default_gates()).is_empty());

    // A file that merely exists but has no managed blocks still counts
    // as unwired — existence alone is not "gates wired".
    let bare_header = "# lefthook.yml — ddl-managed gates (created by `ddl init --gates`)\n";
    assert_eq!(
        detect_lefthook_gates_problems(Some(bare_header), &default_gates()).len(),
        4,
        "all four hooks flagged"
    );
}

#[test]
fn detect_flags_mangled_duplicate_and_mismatched_blocks() {
    // Block glued outside commands: (espectacular mangle class)
    let mangled = "pre-commit:\n# ddl:managed:start (pre-commit)\n  ah-check:\n    run: ah check\n# ddl:managed:end (pre-commit)\n\n  commands:\n    spec-gates:\n      run: spk lint openspec\n";
    let problems = detect_lefthook_gates_problems(Some(mangled), &default_gates());
    assert!(
        problems.iter().any(|p| p.contains("outside commands:")),
        "mangled block flagged: {problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.contains("pre-push managed block missing"))
    );

    // Duplicate blocks
    let (once, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    let duplicated = format!("{once}\n{}\n", PRE_COMMIT_BLOCK);
    let problems = detect_lefthook_gates_problems(Some(&duplicated), &default_gates());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("pre-commit managed block duplicated")),
        "duplicate flagged: {problems:?}"
    );

    // Mismatched markers: start without end
    let mismatched = format!("{once}\n# ddl:managed:start (pre-commit)\n");
    let problems = detect_lefthook_gates_problems(Some(&mismatched), &default_gates());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("pre-commit managed block has mismatched start/end")),
        "mismatch flagged: {problems:?}"
    );
}

#[test]
fn default_render_matches_the_canonical_pre_commit_block() {
    assert_eq!(render_pre_commit_block(&default_gates()), PRE_COMMIT_BLOCK);
}

/// DDL-12ar: the post-commit guard block ships as a literal and renders
/// identically — the documented default and the emitted hook cannot drift.
#[test]
fn default_render_matches_the_canonical_post_commit_block() {
    assert_eq!(render_post_commit_block(), POST_COMMIT_BLOCK);
}

/// DDL-12ar: the stamp entry is the LAST command in the managed pre-commit
/// block (after the gates — under sequential lefthook mode a failed gate
/// aborts before the stamp) and is not config-omittable.
#[test]
fn gate_stamp_is_last_in_the_pre_commit_block_and_always_armed() {
    let block = render_pre_commit_block(&default_gates());
    let stamp = block
        .find("    ddl-gate-stamp:")
        .unwrap_or_else(|| panic!("stamp entry present: {block}"));
    let end = block
        .find("    # ddl:managed:end (pre-commit)")
        .unwrap_or_else(|| panic!("end marker present"));
    assert!(
        stamp > block.find("ddl-close-evidence").unwrap(),
        "stamp runs after the gates"
    );
    assert!(stamp < end, "stamp sits inside the managed span");
    // Every command disabled → the stamp still arms.
    let empty = GateCommands {
        ah_check: String::new(),
        pretender_gate: String::new(),
        spk_lint: String::new(),
        brief_drift: String::new(),
        help_snapshot: String::new(),
        close_evidence: String::new(),
        commit_citation: String::new(),
        standard: String::new(),
    };
    assert!(
        render_pre_commit_block(&empty).contains("    ddl-gate-stamp:"),
        "no config value may disarm the stamp"
    );
}

/// DDL-12ar: wiring an existing three-hook lefthook.yml gains the
/// post-commit guard section (the rollout path for pre-guard repos), and
/// detect flags its absence until then.
#[test]
fn wiring_adds_post_commit_guard_and_detect_flags_its_absence() {
    let three_hooks = "pre-commit:\n  commands:\n    bd:\n      run: bd hooks run pre-commit\n\npre-push:\n  commands:\n    bd:\n      run: bd hooks run pre-push\n\ncommit-msg:\n  commands:\n    bd:\n      run: bd hooks run commit-msg\n";
    let problems = detect_lefthook_gates_problems(Some(three_hooks), &default_gates());
    assert!(
        problems
            .iter()
            .any(|p| p.contains("post-commit managed block missing")),
        "absence is drift until wired: {problems:?}"
    );
    let (wired, change) = ensure_lefthook_gates(Some(three_hooks), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);
    assert!(wired.contains(POST_COMMIT_BLOCK), "{wired}");
    assert!(wired.contains("post-commit:"));
    assert!(
        detect_lefthook_gates_problems(Some(&wired), &default_gates()).is_empty(),
        "wired file passes its own drift check: {wired}"
    );
}

#[test]
fn armed_brief_drift_renders_a_multi_line_entry_inside_the_pre_commit_span() {
    // DDL-4jvz: the gate command is a self-contained script rendered as a
    // YAML block scalar inside the managed span, so drift detection (span
    // comparison) covers it with no extra arm.
    let commands = GateCommands {
        brief_drift: DEFAULT_BRIEF_DRIFT.to_string(),
        ..default_gates()
    };
    let block = render_pre_commit_block(&commands);
    assert!(block.contains("    ddl-brief-drift:\n      run: |\n"));
    assert!(block.contains("        set -eu\n"));
    // Unarmed commands omit the entry entirely.
    assert!(!render_pre_commit_block(&default_gates()).contains("ddl-brief-drift"));
}

#[test]
fn brief_drift_script_embeds_the_shared_ordering_sentence() {
    // One source of truth (design D4): the gate's failure message must
    // state the same ordering as `ddl status --refresh`
    // (crate::repo_status::STATUS_ORDERING_MESSAGE, task 1.5).
    let rendered = super::lefthook::render_brief_drift_command();
    assert!(
        rendered.contains(crate::repo_status::STATUS_ORDERING_MESSAGE),
        "emitted gate command must embed the shared ordering sentence verbatim"
    );
    // The splice is shell-single-quoted: the sentence's backticks must
    // never be parsed as command substitution at gate runtime.
    assert!(!rendered.contains("\"Run `ddl status --refresh`"));
    assert!(rendered.contains("'Run `ddl status --refresh`"));
}

#[test]
fn default_render_matches_the_canonical_pre_push_block() {
    assert_eq!(render_pre_push_block(&default_gates()), PRE_PUSH_BLOCK);
}

#[test]
fn default_render_matches_the_canonical_commit_msg_block() {
    // DDL-c0a9.13: the shipped commit-msg entry invokes the standalone
    // citation gate with lefthook's `{1}` = the message file.
    assert_eq!(render_commit_msg_block(&default_gates()), COMMIT_MSG_BLOCK);
    assert!(COMMIT_MSG_BLOCK.contains("run: ddl gates commit-citation {1}"));
}

#[test]
fn ensure_appends_the_commit_msg_section_to_a_two_hook_file() {
    // COMMANDS_HOOK has no commit-msg section: wire_hook appends the whole
    // hook section with its managed block, detect then reports clean.
    let (wired, change) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);
    assert!(wired.contains(COMMIT_MSG_BLOCK), "{wired}");
    assert!(wired.contains("commit-msg:"));
    assert_eq!(wired.matches("(commit-msg)").count(), 2);
    assert!(
        detect_lefthook_gates_problems(Some(&wired), &default_gates()).is_empty(),
        "the appended commit-msg span must round-trip through detect"
    );
    // Idempotent: a second ensure is a no-op.
    let (out, change) = ensure_lefthook_gates(Some(&wired), &default_gates()).unwrap();
    assert_eq!(change, Change::Unchanged);
    assert_eq!(out, wired);
}

#[test]
fn detect_flags_drifted_and_missing_commit_msg_blocks() {
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();

    // Missing span (a pre-c0a9.13 two-hook file) → one reported problem.
    let no_commit_msg = wired.replace(COMMIT_MSG_BLOCK, "");
    let problems = detect_lefthook_gates_problems(Some(&no_commit_msg), &default_gates());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("commit-msg managed block missing"),
        "{problems:?}"
    );

    // Drifted span (hand-edited run line) → drift, with the init fix named.
    let drifted = wired.replace(
        "run: ddl gates commit-citation {1}",
        "run: ddl gates commit-citation",
    );
    assert_ne!(drifted, wired);
    let problems = detect_lefthook_gates_problems(Some(&drifted), &default_gates());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("commit-msg managed block has drifted"),
        "{problems:?}"
    );
}

#[test]
fn empty_commit_citation_omits_the_entry() {
    // `Some("")` in GatesConfig → empty command → bare marker pair.
    let config = crate::dot_ddl::GatesConfig {
        commit_citation: Some(String::new()),
        ..Default::default()
    };
    let commands = GateCommands::from_config(&config);
    assert_eq!(
        render_commit_msg_block(&commands),
        "    # ddl:managed:start (commit-msg)\n    # ddl:managed:end (commit-msg)"
    );
    // Round-trip: detect sees the empty span as clean, not missing.
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &commands).unwrap();
    assert!(detect_lefthook_gates_problems(Some(&wired), &commands).is_empty());
}

#[test]
fn ah_check_override_changes_both_rendered_spans() {
    let commands = GateCommands {
        ah_check: "python3 scripts/ah_check_ratchet.py".to_string(),
        ..default_gates()
    };
    assert_eq!(
        render_pre_push_block(&commands),
        "    # ddl:managed:start (pre-push)\n    ddl-ah-check:\n      run: python3 scripts/ah_check_ratchet.py\n    # ddl:managed:end (pre-push)"
    );

    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    let (out, change) = ensure_lefthook_gates(Some(&wired), &commands).unwrap();
    assert_eq!(change, Change::Updated);
    assert_eq!(
        out.matches("run: python3 scripts/ah_check_ratchet.py")
            .count(),
        2,
        "pre-commit and pre-push both carry the ratchet: {out}"
    );
    assert!(!out.contains("run: ah check\n"), "{out}");
    assert!(!out.contains(PRE_PUSH_BLOCK), "{out}");
}

#[test]
fn empty_ah_check_omits_the_entry_from_both_spans() {
    let commands = GateCommands {
        ah_check: String::new(),
        ..default_gates()
    };
    assert_eq!(
        render_pre_push_block(&commands),
        "    # ddl:managed:start (pre-push)\n    # ddl:managed:end (pre-push)"
    );
    assert!(!render_pre_commit_block(&commands).contains("ddl-ah-check"));
}

#[test]
fn stale_pre_push_span_is_replaced_with_the_configured_command() {
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert!(wired.contains(PRE_PUSH_BLOCK));

    let commands = GateCommands {
        ah_check: "python3 scripts/ah_check_ratchet.py".to_string(),
        ..default_gates()
    };
    let (out, change) = ensure_lefthook_gates(Some(&wired), &commands).unwrap();
    assert_eq!(
        change,
        Change::Updated,
        "stale pre-push span is not a no-op"
    );
    assert!(out.contains(&render_pre_push_block(&commands)), "{out}");
    assert!(!out.contains(PRE_PUSH_BLOCK), "{out}");
    // Replacement, not duplication: one marker pair per hook.
    assert_eq!(out.matches("(pre-push)").count(), 2);
    assert_eq!(out.matches("(pre-commit)").count(), 2);
}

#[test]
fn detect_reports_drift_for_hand_mutated_pre_push_command() {
    let configured = GateCommands {
        ah_check: "ah check --all".to_string(),
        ..default_gates()
    };
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &configured).unwrap();
    // Hand-revert only the pre-push span to the old bare `ah check`.
    let mutated = wired.replace(&render_pre_push_block(&configured), PRE_PUSH_BLOCK);
    assert_ne!(mutated, wired);

    let problems = detect_lefthook_gates_problems(Some(&mutated), &configured);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("pre-push managed block has drifted"),
        "{problems:?}"
    );
    assert!(problems[0].contains("ddl init --gates"), "{problems:?}");

    // A span matching the configured rendering is clean.
    assert!(detect_lefthook_gates_problems(Some(&wired), &configured).is_empty());
}

#[test]
fn configured_command_overrides_change_the_rendered_line() {
    let commands = GateCommands {
        ah_check: "ah check --strict".to_string(),
        ..default_gates()
    };
    let block = render_pre_commit_block(&commands);
    assert!(block.contains("      run: ah check --strict"), "{block}");
    assert!(!block.contains("      run: ah check\n"), "{block}");
    // Untouched overrides keep their defaults.
    assert!(block.contains("      run: pretender check --staged --mode gate"));
    assert!(block.contains("      run: spk lint openspec/specs || test $? -eq 2"));
}

#[test]
fn empty_spk_lint_omits_the_managed_entry() {
    let commands = GateCommands {
        spk_lint: String::new(),
        ..default_gates()
    };
    let block = render_pre_commit_block(&commands);
    assert!(!block.contains("ddl-spk-lint"), "{block}");
    assert!(!block.contains("spk lint"), "{block}");
    assert!(block.contains("ddl-ah-check"));
    assert!(block.contains("ddl-pretender-gate"));
    assert!(block.contains("# ddl:managed:end (pre-commit)"));
}

// ---- close-evidence entry (DDL-c0a9.12): default arming, config override,
// ordering, doctor drift detection.

#[test]
fn close_evidence_entry_is_armed_by_default() {
    let block = render_pre_commit_block(&default_gates());
    // Block scalar inside the managed span, invoking the gate verb …
    assert!(
        block.contains("    ddl-close-evidence:\n      run: |\n"),
        "{block}"
    );
    assert!(
        block.contains("        ddl gates close-evidence --staged\n"),
        "{block}"
    );
    // … self-exporting (see DEFAULT_CLOSE_EVIDENCE) before scanning.
    assert!(
        block.contains("        if git ls-files --error-unmatch -- .beads/issues.jsonl"),
        "{block}"
    );
    assert!(
        block.contains("        if bd export -o .beads/issues.jsonl 2>/dev/null; then"),
        "{block}"
    );
    let spk = block.find("ddl-spk-lint").expect("spk-lint entry");
    let close = block
        .find("ddl-close-evidence")
        .expect("close-evidence entry");
    let end = block
        .find("ddl:managed:end (pre-commit)")
        .expect("end marker");
    assert!(spk < close && close < end, "{block}");
}

#[test]
fn empty_close_evidence_omits_the_managed_entry() {
    let commands = GateCommands {
        close_evidence: String::new(),
        ..default_gates()
    };
    let block = render_pre_commit_block(&commands);
    assert!(!block.contains("ddl-close-evidence"), "{block}");
    assert!(!block.contains("close-evidence --staged"), "{block}");
    assert!(block.contains("ddl-ah-check"), "{block}");
    assert!(block.contains("# ddl:managed:end (pre-commit)"), "{block}");
}

#[test]
fn close_evidence_config_overrides_resolve() {
    use crate::dot_ddl::GatesConfig;
    // None = shipped default (present).
    let commands = GateCommands::from_config(&GatesConfig::default());
    assert_eq!(commands.close_evidence, DEFAULT_CLOSE_EVIDENCE);
    // `Some("")` disables the entry.
    let disabled = GateCommands::from_config(&GatesConfig {
        close_evidence: Some(String::new()),
        ..Default::default()
    });
    assert_eq!(disabled.close_evidence, "");
    assert!(!render_pre_commit_block(&disabled).contains("ddl-close-evidence"));
    // A custom command replaces the shipped script.
    let custom = GateCommands::from_config(&GatesConfig {
        close_evidence: Some("my-close-gate".to_string()),
        ..Default::default()
    });
    assert_eq!(custom.close_evidence, "my-close-gate");
    assert!(render_pre_commit_block(&custom).contains("      run: my-close-gate"));
}

#[test]
fn canonical_template_orders_gates_after_bd_and_documents_parallel() {
    // DDL-c0a9.12 ordering: the managed block sits after the `bd` entry so
    // the default sequential mode runs the gates after bd's export; and
    // because lefthook's `priority` cannot order anything under
    // `parallel: true`, the template must state that — the rendered
    // `ddl-close-evidence` re-exports itself instead of relying on order.
    let template = CANONICAL_LEFTHOOK_TEMPLATE;
    let bd = template
        .find("    bd:\n      run: bd hooks run pre-commit")
        .expect("template chains bd hooks run pre-commit");
    let block = template
        .find("{pre_commit}")
        .expect("template interpolates the pre-commit block");
    assert!(
        bd < block,
        "managed block must come after the bd entry: {template}"
    );
    assert!(
        template.contains("`parallel: false` or `piped: true`")
            && template.contains("ddl-close-evidence"),
        "template must document the parallel/priority semantics: {template}"
    );
}

#[test]
fn detect_flags_a_missing_close_evidence_entry() {
    // DDL-c0a9.12: the close-evidence entry lives inside the pre-commit
    // managed span, so a hand-removed entry is pre-commit-span drift for
    // the doctor's `ddl.repo.gates` check — pinned here because the span
    // comparison is the only arm.
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert!(
        detect_lefthook_gates_problems(Some(&wired), &default_gates()).is_empty(),
        "fresh wiring is clean: {wired}"
    );
    let start = wired
        .find("    ddl-close-evidence:")
        .expect("wired block carries the entry");
    let end = wired[start..]
        .find("    # ddl:managed:end (pre-commit)")
        .expect("end marker after the entry")
        + start;
    let stripped = format!("{}{}", &wired[..start], &wired[end..]);
    assert_ne!(stripped, wired);
    let problems = detect_lefthook_gates_problems(Some(&stripped), &default_gates());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("pre-commit managed block has drifted"),
        "{problems:?}"
    );
    assert!(problems[0].contains("ddl init --gates"), "{problems:?}");
}

#[test]
fn stale_span_is_replaced_with_the_configured_commands() {
    let (wired, change) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert_eq!(change, Change::Updated);

    let commands = GateCommands {
        ah_check: "ah check --strict".to_string(),
        ..default_gates()
    };
    let (out, change) = ensure_lefthook_gates(Some(&wired), &commands).unwrap();
    assert_eq!(change, Change::Updated, "stale span is not a no-op");
    assert!(out.contains(&render_pre_commit_block(&commands)), "{out}");
    assert!(
        !out.contains(PRE_COMMIT_BLOCK),
        "stale canonical span replaced: {out}"
    );
    // Exactly one marker pair per hook — replacement, not duplication.
    assert_eq!(out.matches("(pre-commit)").count(), 2);
    assert_eq!(out.matches("(pre-push)").count(), 2);
    // The pre-push span follows the same ah_check override.
    assert!(out.contains(&render_pre_push_block(&commands)), "{out}");
    assert!(!out.contains(PRE_PUSH_BLOCK), "{out}");
}

#[test]
fn detect_reports_drift_for_hand_mutated_command_inside_correct_span() {
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    let mutated_block = PRE_COMMIT_BLOCK.replace("run: ah check", "run: ah check --all");
    let mutated = wired.replace(PRE_COMMIT_BLOCK, &mutated_block);
    assert_ne!(mutated, wired);

    let problems = detect_lefthook_gates_problems(Some(&mutated), &default_gates());
    assert!(
        problems.iter().any(|p| p.contains("drifted")),
        "hand-mutated command flagged as drift: {problems:?}"
    );
    // Placement is fine — the only reported defect is the drift.
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("ddl init --gates"),
        "fix command named: {problems:?}"
    );

    // A wiring produced from the configured rendering is clean.
    let configured = GateCommands {
        ah_check: "ah check --all".to_string(),
        ..default_gates()
    };
    let (wired_configured, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &configured).unwrap();
    assert!(detect_lefthook_gates_problems(Some(&wired_configured), &configured).is_empty());
}

#[test]
fn fresh_canonical_template_contains_both_managed_blocks() {
    let (out, change) = ensure_lefthook_gates(None, &default_gates()).unwrap();
    assert_eq!(change, Change::Created);
    assert!(out.contains(PRE_COMMIT_BLOCK));
    assert!(out.contains(PRE_PUSH_BLOCK));
    assert!(detect_lefthook_gates_problems(Some(&out), &default_gates()).is_empty());
}

#[test]
fn init_wiring_renders_spans_from_ddl_config() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".ddl")).unwrap();
    std::fs::write(
        dir.path().join(".ddl/config.toml"),
        "[gates]\nah_check = \"ah check --strict\"\nspk_lint = \"\"\n",
    )
    .unwrap();
    // Existing canonical wiring is stale against this config.
    let (wired, _) = ensure_lefthook_gates(None, &default_gates()).unwrap();
    std::fs::write(dir.path().join("lefthook.yml"), &wired).unwrap();

    let report = apply_gates_wiring(dir.path()).unwrap();
    assert_eq!(report.lefthook, Change::Updated, "stale span rewritten");
    let out = std::fs::read_to_string(dir.path().join("lefthook.yml")).unwrap();
    assert_eq!(
        out.matches("      run: ah check --strict").count(),
        2,
        "both spans rendered from config: {out}"
    );
    assert!(
        !out.contains("ddl-spk-lint"),
        "empty spk_lint omitted: {out}"
    );
}

#[test]
fn openspec_inits_before_ah() {
    assert_eq!(tool_init_order(&["ah", "openspec"]), vec!["openspec", "ah"]);
    assert_eq!(tool_init_order(&["ah"]), vec!["ah"]);
    assert_eq!(
        tool_init_order(&["bd", "ah", "openspec", "wai"]),
        vec!["bd", "openspec", "ah", "wai"]
    );
    assert!(tool_init_order(&[]).is_empty());
}

// ---- sad gate wiring (sad-8ov): ddl invokes `sad hooks install`; advisory otherwise.

/// A stub `sad` executable whose `hooks install` emulates sad's marker
/// wiring idempotently, keeping the assertions deterministic without the
/// real binary on PATH. sad owns the marker and gate command (boundary
/// rule) — the stub only stands in for the binary ddl invokes.
fn write_stub_sad(bin_dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(bin_dir).unwrap();
    let stub = bin_dir.join("sad");
    std::fs::write(&stub, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    stub
}

const STUB_INSTALL: &str = "\
# test stub: emulates `sad hooks install` marker wiring
set -eu
f=lefthook.yml
[ -f \"$f\" ] || { echo 'no lefthook.yml: sad never creates a config' >&2; exit 1; }
if ! grep -q 'sad:managed:start' \"$f\"; then
  printf '%s\\n' '# sad:managed:start' '    sad-check:' '      run: sad check' '# sad:managed:end' >> \"$f\"
fi
echo wired
";

#[test]
fn sad_gate_wired_via_hooks_install_and_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let stub = write_stub_sad(bin.path(), STUB_INSTALL);

    let report = apply_gates_wiring_with_sad(dir.path(), Some(&stub)).unwrap();
    assert_eq!(report.sad, SadGateOutcome::Wired("wired".into()));

    let out = std::fs::read_to_string(dir.path().join("lefthook.yml")).unwrap();
    assert!(
        out.contains("# sad:managed:start"),
        "sad block wired: {out}"
    );
    assert!(out.contains("run: sad check"));
    // ddl-managed blocks unaffected: separate markers, no clobber.
    assert!(out.contains(PRE_COMMIT_BLOCK));
    assert!(out.contains(PRE_PUSH_BLOCK));

    // Second run: idempotent — no duplicated sad block, byte-identical file.
    let report2 = apply_gates_wiring_with_sad(dir.path(), Some(&stub)).unwrap();
    let out2 = std::fs::read_to_string(dir.path().join("lefthook.yml")).unwrap();
    assert_eq!(out, out2, "re-run must not change the file");
    assert_eq!(out.matches("# sad:managed:start").count(), 1);
    assert!(
        matches!(report2.sad, SadGateOutcome::Wired(_)),
        "stub re-run stays exit 0 (already wired)"
    );
}

#[test]
fn sad_gate_skipped_with_advisory_when_absent() {
    let dir = tempfile::tempdir().unwrap();
    let report = apply_gates_wiring_with_sad(dir.path(), None).unwrap();
    assert_eq!(report.sad, SadGateOutcome::NotInstalled);
    let out = std::fs::read_to_string(dir.path().join("lefthook.yml")).unwrap();
    assert!(
        !out.contains("sad:managed"),
        "nothing wired without sad: {out}"
    );
    assert!(out.contains(PRE_COMMIT_BLOCK), "ddl wiring unaffected");
}

#[test]
fn sad_gate_refusal_is_advisory_not_fatal() {
    // Refuses unconditionally (as real sad does without a git repo or
    // lefthook config): ddl's own wiring must still land, run stays green.
    let dir = tempfile::tempdir().unwrap();
    let bin = tempfile::tempdir().unwrap();
    let stub = write_stub_sad(
        bin.path(),
        "echo 'no lefthook.yml: sad never creates a config' >&2\nexit 1\n",
    );

    let report = apply_gates_wiring_with_sad(dir.path(), Some(&stub)).unwrap();
    assert!(matches!(report.sad, SadGateOutcome::Refused(_)));

    let out = std::fs::read_to_string(dir.path().join("lefthook.yml")).unwrap();
    assert!(out.contains(PRE_COMMIT_BLOCK), "ddl wiring landed: {out}");
    assert!(!out.contains("sad:managed"));
}

// ---- close-evidence gate (DDL-myoo): classifier + staged close diff.

use super::close_evidence::{VAGUE_WORDS, classify_with, sha_candidates};
use std::path::Path;

/// One issues.jsonl record line for the scan tests (`close_reason` key
/// omitted when `None`).
fn issue_line(id: &str, title: &str, status: &str, close_reason: Option<&str>) -> String {
    let mut record = serde_json::json!({
        "_type": "issue",
        "id": id,
        "title": title,
        "status": status,
        "issue_type": "task",
    });
    if let Some(reason) = close_reason {
        record["close_reason"] = serde_json::json!(reason);
    }
    record.to_string()
}

/// Run the classifier with a resolver that resolves nothing — every SHA
/// citation falls through, exactly as in a repo without that commit.
fn classify_no_repo(reason: Option<&str>, issue_type: &str) -> CloseEvidence {
    let mut resolves_nothing = |_sha: &str| false;
    classify_with(reason, issue_type, &mut resolves_nothing)
}

/// One git invocation in `dir` with hook-exported GIT_* env stripped
/// (this test binary has no tests/common init strip), so fixture repos
/// never target the outer repo.
fn isolated_git(dir: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = std::process::Command::new("git");
    cmd.args(args).current_dir(dir);
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(var);
    }
    cmd.output().expect("git runs")
}

/// A temp git repo with one commit; returns (dir, commit sha).
fn temp_repo_with_commit() -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    isolated_git(dir.path(), &["init", "-q"]);
    isolated_git(dir.path(), &["config", "user.email", "test@test"]);
    isolated_git(dir.path(), &["config", "user.name", "test"]);
    std::fs::write(dir.path().join("f.txt"), "x").unwrap();
    isolated_git(dir.path(), &["add", "f.txt"]);
    isolated_git(dir.path(), &["commit", "-q", "-m", "base"]);
    let sha = String::from_utf8_lossy(&isolated_git(dir.path(), &["rev-parse", "HEAD"]).stdout)
        .trim()
        .to_string();
    assert_eq!(sha.len(), 40, "full commit sha");
    (dir, sha)
}

// (a) commit SHA citations.

#[test]
fn close_reason_with_resolving_commit_sha_passes() {
    let (dir, sha) = temp_repo_with_commit();
    let reason = format!("landed in {sha}; parser port verified");
    assert_eq!(
        classify_reason(Some(&reason), "task", dir.path()),
        CloseEvidence::Pass {
            via: EvidenceVia::CommitSha
        }
    );
}

#[test]
fn close_reason_sha_must_resolve_in_this_repo() {
    let (dir, _sha) = temp_repo_with_commit();
    // Well-formed short SHA, but no such commit here.
    assert_eq!(
        classify_reason(Some("landed in dead123; parser port"), "task", dir.path()),
        CloseEvidence::Fail {
            gap: EvidenceGap::Insufficient
        }
    );
}

#[test]
fn sha_resolves_in_repo_checks_commit_objects() {
    let (dir, sha) = temp_repo_with_commit();
    assert!(sha_resolves_in_repo(dir.path(), &sha));
    assert!(sha_resolves_in_repo(dir.path(), &sha[..7]));
    assert!(!sha_resolves_in_repo(dir.path(), "dead123"));
    assert!(!sha_resolves_in_repo(dir.path(), "zzzzzzz"));
}

#[test]
fn sha_candidates_are_maximal_hex_runs() {
    assert_eq!(
        sha_candidates("landed in abc1234"),
        vec!["abc1234".to_string()]
    );
    assert_eq!(
        sha_candidates("ABC1234 shipped"),
        vec!["abc1234".to_string()]
    );
    assert_eq!(
        sha_candidates("0123456789012345678901234567890123456789"),
        vec!["0123456789012345678901234567890123456789".to_string()]
    );
    // A 64-char digest is not a commit citation and yields no slices.
    assert!(
        sha_candidates(
            "sha256 e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 ok"
        )
        .is_empty()
    );
    // 41 chars: over the full-SHA bound; 6 chars: below the short floor.
    assert!(sha_candidates("0123456789012345678901234567890123456789a").is_empty());
    assert!(sha_candidates("123456").is_empty());
}

// (b) verification clauses.

#[test]
fn verification_clauses_pass() {
    for reason in [
        "`cargo test` green",
        "`just ci` → pass",
        "`cargo test foo` exit 0",
        "`ddl doctor --strict` exit code 0",
        "verified locally: `just fmt-check` ✓",
    ] {
        assert_eq!(
            classify_no_repo(Some(reason), "task"),
            CloseEvidence::Pass {
                via: EvidenceVia::VerifiedCommand
            },
            "reason: {reason}"
        );
    }
}

#[test]
fn command_without_result_word_is_insufficient() {
    assert_eq!(
        classify_no_repo(Some("ran `just ci` locally"), "task"),
        CloseEvidence::Fail {
            gap: EvidenceGap::Insufficient
        }
    );
}

#[test]
fn bare_exit_zero_without_a_command_is_insufficient() {
    assert_eq!(
        classify_no_repo(Some("exit 0"), "task"),
        CloseEvidence::Fail {
            gap: EvidenceGap::Insufficient
        }
    );
}

// (c) dispositions.

#[test]
fn disposition_prefixes_with_rationale_pass() {
    for reason in [
        "obsolete: replaced by the genesis wiring rewrite last sprint",
        "wontfix: upstream rejects the patch; revisit with gh/xyz#12",
        "duplicate-of:DDL-9kz.6",
        "superseded-by:catherine-36q",
    ] {
        assert_eq!(
            classify_no_repo(Some(reason), "task"),
            CloseEvidence::Pass {
                via: EvidenceVia::Disposition
            },
            "reason: {reason}"
        );
    }
}

#[test]
fn thin_dispositions_are_rejected() {
    for reason in [
        "obsolete: no",
        "wontfix: nah",
        "duplicate-of:",
        "duplicate-of: not a ticket id",
        // The prefix must open the reason — prose mentioning it counts
        // for nothing.
        "obsoleted by the genesis rewrite",
    ] {
        assert_eq!(
            classify_no_repo(Some(reason), "task"),
            CloseEvidence::Fail {
                gap: EvidenceGap::Insufficient
            },
            "reason: {reason}"
        );
    }
}

// (d) typed tickets close on narrative.

#[test]
fn typed_tickets_close_on_substantive_reason() {
    let reason = "carried the whole EGRP rollout across six repos to landing";
    for issue_type in ["epic", "decision", "spike", "event", "gate"] {
        assert_eq!(
            classify_no_repo(Some(reason), issue_type),
            CloseEvidence::Pass {
                via: EvidenceVia::TypedRationale
            },
            "type: {issue_type}"
        );
    }
}

#[test]
fn untyped_tickets_still_need_hard_evidence() {
    let reason = "carried the whole EGRP rollout across six repos to landing";
    for issue_type in ["task", "bug", "feature"] {
        assert_eq!(
            classify_no_repo(Some(reason), issue_type),
            CloseEvidence::Fail {
                gap: EvidenceGap::Insufficient
            },
            "type: {issue_type}"
        );
    }
}

#[test]
fn short_typed_reason_is_insufficient() {
    assert_eq!(
        classify_no_repo(Some("wrapped up"), "epic"),
        CloseEvidence::Fail {
            gap: EvidenceGap::Insufficient
        }
    );
}

// Rejects: empty, default, vague-only.

#[test]
fn missing_or_empty_close_reason_counts_as_empty() {
    assert_eq!(
        classify_no_repo(None, "task"),
        CloseEvidence::Fail {
            gap: EvidenceGap::MissingReason
        }
    );
    assert_eq!(
        classify_no_repo(Some(""), "task"),
        CloseEvidence::Fail {
            gap: EvidenceGap::MissingReason
        }
    );
    assert_eq!(
        classify_no_repo(Some("   \t"), "task"),
        CloseEvidence::Fail {
            gap: EvidenceGap::MissingReason
        }
    );
}

#[test]
fn the_default_close_reason_is_rejected() {
    for reason in ["Closed", "closed", "  Closed  "] {
        assert_eq!(
            classify_no_repo(Some(reason), "task"),
            CloseEvidence::Fail {
                gap: EvidenceGap::DefaultClosed
            },
            "reason: {reason:?}"
        );
    }
}

#[test]
fn every_vague_word_alone_is_rejected() {
    for word in VAGUE_WORDS {
        assert_eq!(
            classify_no_repo(Some(word), "task"),
            CloseEvidence::Fail {
                gap: EvidenceGap::VagueOnly
            },
            "vague word: {word}"
        );
    }
}

#[test]
fn punctuation_and_vague_piles_are_still_vague_only() {
    for reason in ["done.", "fixed!", "done, fixed, shipped"] {
        assert_eq!(
            classify_no_repo(Some(reason), "task"),
            CloseEvidence::Fail {
                gap: EvidenceGap::VagueOnly
            },
            "reason: {reason:?}"
        );
    }
}

// Record parsing + staged close diff.

#[test]
fn parse_issues_reads_the_fields_the_gate_needs() {
    let records = parse_issues(&issue_line(
        "DDL-x1",
        "fix it",
        "closed",
        Some("`just ci` green"),
    ));
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].id, "DDL-x1");
    assert_eq!(records[0].title, "fix it");
    assert_eq!(records[0].status, "closed");
    assert_eq!(records[0].issue_type, "task");
    assert_eq!(records[0].close_reason.as_deref(), Some("`just ci` green"));
}

#[test]
fn a_record_without_close_reason_parses_as_none() {
    let records = parse_issues(&issue_line("DDL-x2", "open one", "open", None));
    assert_eq!(records[0].close_reason, None);
    let explicit_null = serde_json::json!({
        "_type": "issue", "id": "DDL-x3", "title": "t",
        "status": "closed", "issue_type": "task", "close_reason": null,
    });
    let records = parse_issues(&format!("{explicit_null}\n"));
    assert_eq!(records[0].close_reason, None);
}

#[test]
fn scan_checks_only_closes_new_in_this_commit() {
    let old = format!(
        "{}\n{}\n{}\n",
        issue_line("DDL-l1", "legacy close", "closed", Some("`just ci` green")),
        issue_line("DDL-o1", "still open", "open", None),
        issue_line("DDL-o2", "opens now", "open", None),
    );
    let new = format!(
        "{}\n{}\n{}\n",
        // Stays closed — legacy, never re-checked even with a bad reason.
        issue_line("DDL-l1", "legacy close", "closed", Some("Closed")),
        issue_line("DDL-o1", "still open", "open", None),
        // New close with no close_reason key: counts as empty.
        issue_line("DDL-o2", "opens now", "closed", None),
    );
    let report = scan_close_transitions(&old, &new, Path::new("."));
    assert_eq!(report.checked, 1);
    assert_eq!(report.offenders.len(), 1);
    assert_eq!(report.offenders[0].id, "DDL-o2");
    assert_eq!(report.offenders[0].title, "opens now");
    assert_eq!(report.offenders[0].gap, EvidenceGap::MissingReason);
    assert!(report.offenders[0].hint.contains("bd reopen DDL-o2"));
    assert!(report.offenders[0].hint.contains("bd close DDL-o2 -r"));
}

#[test]
fn first_commit_checks_every_staged_close() {
    let new = format!(
        "{}\n{}\n{}\n",
        issue_line("DDL-f1", "seed the tracker", "closed", Some("done")),
        issue_line(
            "DDL-f2",
            "bootstrap export",
            "closed",
            Some("`just ci` green")
        ),
        issue_line("DDL-f3", "triage queue", "open", None),
    );
    // Empty old side = no HEAD yet: every staged close is new.
    let report = scan_close_transitions("", &new, Path::new("."));
    assert_eq!(report.checked, 2);
    assert_eq!(report.offenders.len(), 1);
    assert_eq!(report.offenders[0].id, "DDL-f1");
    assert_eq!(report.offenders[0].gap, EvidenceGap::VagueOnly);
}

#[test]
fn reopen_hint_names_both_bd_commands() {
    let hint = reopen_hint("DDL-z9");
    assert!(hint.contains("bd reopen DDL-z9"));
    assert!(hint.contains("bd close DDL-z9 -r"));
}

// ---- new-bug provenance gate (DDL-c0a9.2): found_by + escaped_from.

use super::close_evidence::{FIELD_ESCAPED_FROM, FIELD_FOUND_BY, ProvenanceVerdict};

/// One bug record line (`metadata` omitted when `None`).
fn bug_line(id: &str, metadata: Option<serde_json::Value>) -> String {
    let mut record = serde_json::json!({
        "_type": "issue", "id": id, "title": "a bug", "status": "open",
        "issue_type": "bug",
    });
    if let Some(meta) = metadata {
        record["metadata"] = meta;
    }
    record.to_string()
}

/// One non-bug record line.
fn typed_line(id: &str, issue_type: &str) -> String {
    serde_json::json!({
        "_type": "issue", "id": id, "title": "x", "status": "open",
        "issue_type": issue_type,
    })
    .to_string()
}

#[test]
fn provenance_checks_only_bugs_created_in_this_commit() {
    let old = format!("{}\n", bug_line("DDL-old", None));
    let new = format!(
        "{}\n{}\n{}\n{}\n",
        bug_line("DDL-old", None),
        typed_line("DDL-t1", "task"),
        typed_line("DDL-e1", "epic"),
        bug_line("DDL-new", None),
    );
    let report = scan_new_bug_provenance(&old, &new);
    // The pre-existing bug and the non-bug records are skipped; only the
    // newly created bug is inspected — and it misses both fields.
    assert_eq!(report.checked, 1);
    assert_eq!(report.offenders.len(), 2);
    assert_eq!(report.offenders[0].id, "DDL-new");
    assert_eq!(report.offenders[0].field, FIELD_FOUND_BY);
    assert_eq!(
        report.offenders[0].verdict,
        ProvenanceVerdict::MissingProvenance
    );
    assert_eq!(report.offenders[1].field, FIELD_ESCAPED_FROM);
}

#[test]
fn first_commit_makes_every_staged_bug_new() {
    let new = format!("{}\n{}\n", bug_line("DDL-a", None), bug_line("DDL-b", None));
    let report = scan_new_bug_provenance("", &new);
    assert_eq!(report.checked, 2);
    assert_eq!(report.offenders.len(), 4);
}

#[test]
fn found_by_accepts_every_declared_value() {
    for value in FOUND_BY_VALUES {
        let new = format!(
            "{}\n",
            bug_line(
                "DDL-n",
                Some(serde_json::json!({"found_by": value, "escaped_from": "none"})),
            )
        );
        let report = scan_new_bug_provenance("", &new);
        assert_eq!(report.offenders, vec![], "found_by={value}");
    }
}

#[test]
fn found_by_outside_the_enum_is_invalid() {
    let new = format!(
        "{}\n",
        bug_line(
            "DDL-n",
            Some(serde_json::json!({"found_by": "dog", "escaped_from": "none"})),
        )
    );
    let report = scan_new_bug_provenance("", &new);
    assert_eq!(report.offenders.len(), 1);
    let offender = &report.offenders[0];
    assert_eq!(offender.field, FIELD_FOUND_BY);
    assert_eq!(
        offender.verdict,
        ProvenanceVerdict::InvalidProvenance,
        "value: {offender:?}"
    );
    assert_eq!(offender.value, "dog");
    assert!(offender.reason.contains("DDL-n") && offender.reason.contains("dog"));
    assert!(
        offender
            .hint
            .contains("bd update DDL-n --set-metadata found_by=")
    );
}

#[test]
fn escaped_from_accepts_none_unknown_and_closed_ids() {
    // `none` and `unknown` pass without a reference…
    for value in ["none", "unknown"] {
        let new = format!(
            "{}\n",
            bug_line(
                "DDL-n",
                Some(serde_json::json!({"found_by": "gate", "escaped_from": value})),
            )
        );
        let report = scan_new_bug_provenance("", &new);
        assert_eq!(report.offenders, vec![], "escaped_from={value}");
    }
    // …and a DDL-<id> reference passes when the staged export closes it —
    // including a ticket closed in this very commit.
    let new = format!(
        "{}\n{}\n",
        serde_json::json!({
            "_type": "issue", "id": "DDL-sink", "title": "t",
            "status": "closed", "issue_type": "task",
        }),
        bug_line(
            "DDL-n",
            Some(serde_json::json!({"found_by": "canary", "escaped_from": "DDL-sink"})),
        ),
    );
    let report = scan_new_bug_provenance("", &new);
    assert_eq!(report.offenders, vec![], "{report:?}");
}

#[test]
fn escaped_from_open_or_absent_ids_are_invalid() {
    for (escaped, staged) in [
        // An open ticket in the staged export.
        ("DDL-open", "open"),
        // An id the staged export does not contain at all — fail closed.
        ("DDL-absent", ""),
    ] {
        let new = format!(
            "{}\n{}\n{}\n",
            serde_json::json!({
                "_type": "issue", "id": "DDL-open", "title": "t",
                "status": "open", "issue_type": "task",
            }),
            staged,
            bug_line(
                "DDL-n",
                Some(serde_json::json!({"found_by": "gate", "escaped_from": escaped})),
            ),
        );
        let report = scan_new_bug_provenance("", &new);
        assert_eq!(report.offenders.len(), 1, "escaped_from={escaped}");
        assert_eq!(report.offenders[0].field, FIELD_ESCAPED_FROM);
        assert_eq!(
            report.offenders[0].verdict,
            ProvenanceVerdict::InvalidProvenance
        );
        assert!(report.offenders[0].reason.contains(escaped));
    }
}

#[test]
fn escaped_from_outside_the_value_set_is_invalid() {
    // Not none/unknown and not a DDL-<id>: outside the enum by shape.
    for value in ["irc", "ddl-open", "DDL-OPEN", "DDL-", "DDL-a1 "] {
        let new = format!(
            "{}\n",
            bug_line(
                "DDL-n",
                Some(serde_json::json!({"found_by": "gate", "escaped_from": value})),
            )
        );
        let report = scan_new_bug_provenance("", &new);
        assert_eq!(report.offenders.len(), 1, "escaped_from={value:?}");
        assert_eq!(
            report.offenders[0].verdict,
            ProvenanceVerdict::InvalidProvenance
        );
    }
}

#[test]
fn non_string_metadata_values_are_invalid_not_missing() {
    let new = format!(
        "{}\n",
        bug_line(
            "DDL-n",
            Some(serde_json::json!({"found_by": 7, "escaped_from": true})),
        )
    );
    let report = scan_new_bug_provenance("", &new);
    assert_eq!(report.offenders.len(), 2, "{report:?}");
    assert!(
        report
            .offenders
            .iter()
            .all(|o| o.verdict == ProvenanceVerdict::InvalidProvenance)
    );
}

#[test]
fn metadata_null_and_missing_object_read_as_absent() {
    for metadata in [
        None,
        Some(serde_json::json!({"found_by": null, "escaped_from": null})),
        Some(serde_json::json!("not-an-object")),
    ] {
        let new = format!("{}\n", bug_line("DDL-n", metadata));
        let report = scan_new_bug_provenance("", &new);
        assert_eq!(report.offenders.len(), 2, "{report:?}");
        assert!(
            report
                .offenders
                .iter()
                .all(|o| o.verdict == ProvenanceVerdict::MissingProvenance)
        );
    }
}

// ---- commit-citation gate (DDL-c0a9.1): standalone `ddl gates commit-citation`.

/// A citation fixture repo: the tracked beads store knows DDL-c0a9,
/// DDL-q3ci (closed) and a foreign GT-abc123 import.
fn citation_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let beads = dir.path().join(".beads");
    std::fs::create_dir_all(&beads).unwrap();
    std::fs::write(
        beads.join("issues.jsonl"),
        concat!(
            r#"{"_type":"issue","id":"DDL-c0a9","title":"EGRP epic","status":"open"}"#,
            "\n",
            r#"{"_type":"issue","id":"DDL-q3ci","title":"contract bundle channel","status":"closed"}"#,
            "\n",
            r#"{"_type":"issue","id":"GT-abc123","title":"foreign-imported ticket","status":"open"}"#,
            "\n",
        ),
    )
    .unwrap();
    dir
}

#[test]
fn exempt_conventional_types_are_pinned() {
    for &ty in EXEMPT_CONVENTIONAL_TYPES {
        let msg = format!("{ty}(scope)!: subject");
        assert_eq!(
            classify_exemption(&msg),
            Some(ExemptKind::ConventionalType(ty)),
            "{ty} must be exempt"
        );
    }
    for ty in ["feat", "fix", "test", "refactor", "perf"] {
        assert_eq!(
            classify_exemption(&format!("{ty}: subject")),
            None,
            "{ty} must NOT be exempt"
        );
    }
    assert_eq!(
        classify_exemption("standardization v0.3: turu/whisper is in-org"),
        None,
        "prose before a colon is never a conventional type"
    );
    assert_eq!(classify_exemption("no colon at all"), None);
}

#[test]
fn merge_and_revert_subjects_are_pinned() {
    assert_eq!(
        classify_exemption("Merge pull request #129 from charly-vibes/x"),
        Some(ExemptKind::Merge)
    );
    assert_eq!(
        classify_exemption("Merge branch 'ddl-heaven-18th-tool'"),
        Some(ExemptKind::Merge)
    );
    assert_eq!(
        classify_exemption("Revert \"feat(gates): x (DDL-9kz)\""),
        Some(ExemptKind::Revert)
    );
    assert_eq!(
        classify_exemption("# Please enter the commit message\n\nMerge branch 'x'\n"),
        Some(ExemptKind::Merge),
        "comment banner and blank lines never change the verdict"
    );
}

#[test]
fn beads_and_brief_subjects_are_pinned() {
    assert_eq!(
        classify_exemption("beads: ground EGRP tickets (DDL-c0a9)"),
        Some(ExemptKind::BeadsExport)
    );
    assert_eq!(
        classify_exemption("beads+openspec: DDL-76lm re-scope notes"),
        Some(ExemptKind::BeadsExport)
    );
    assert_eq!(
        classify_exemption("chore(podras): regenerate brief after grounding round"),
        Some(ExemptKind::BriefRender)
    );
    assert_eq!(
        classify_exemption("docs(brief): pretender debt fix brief (wai)"),
        Some(ExemptKind::BriefRender)
    );
    assert_eq!(
        classify_exemption("brief: regenerate committed brief renders"),
        Some(ExemptKind::BriefRender)
    );
}

#[test]
fn feat_and_fix_without_id_fail() {
    let dir = citation_repo();
    for msg in [
        "feat: x\n",
        "fix(parser): x\n",
        "feat(gates): subject with no-db prose\n",
    ] {
        let report = check_commit_citation(dir.path(), msg);
        assert_eq!(report.status, STATUS_FAIL, "{msg}");
        assert!(report.citations.is_empty());
        assert!(report.message.contains(ACCEPTED_FORMS));
    }
}

#[test]
fn exempt_kinds_pass_without_citation() {
    let dir = citation_repo();
    for msg in [
        "chore: capture scheduled snapshot\n",
        "docs(brief): render\n",
        "beads: issue-review remediation round\n",
        "Merge pull request #129 from charly-vibes/x\n",
        "Revert \"feat: x\"\n",
    ] {
        let report = check_commit_citation(dir.path(), msg);
        assert_eq!(report.status, STATUS_EXEMPT, "{msg}");
        assert!(report.exempt.is_some());
    }
}

#[test]
fn subject_and_trailer_citations_pass() {
    let dir = citation_repo();
    let subject = check_commit_citation(dir.path(), "feat(parser): fix x (DDL-q3ci)\n");
    assert_eq!(subject.status, STATUS_PASS);
    assert_eq!(subject.citations, vec!["DDL-q3ci".to_string()]);

    let trailer = check_commit_citation(dir.path(), "feat: fix x\n\nRefs: DDL-c0a9\n");
    assert_eq!(
        trailer.status, STATUS_PASS,
        "Refs: trailer is a citation source"
    );
    assert_eq!(trailer.citations, vec!["DDL-c0a9".to_string()]);

    assert_eq!(
        check_commit_citation(dir.path(), "feat: x\n\nrefs: DDL-q3ci\n").status,
        STATUS_PASS,
        "trailer key is case-insensitive; closed status still counts"
    );
}

#[test]
fn unknown_id_fails_with_nearest_suggestions() {
    let dir = citation_repo();
    let report = check_commit_citation(dir.path(), "feat(DDL-c0a8): x\n");
    assert_eq!(report.status, STATUS_FAIL);
    assert_eq!(report.citations, vec!["DDL-c0a8".to_string()]);
    assert!(
        report.suggestions.contains(&"DDL-c0a9".to_string()),
        "nearest ids include the one-char typo DDL-c0a9: {:?}",
        report.suggestions
    );
    assert!(report.suggestions.len() <= 3);
    assert!(report.message.contains("nearest ids"));
}

#[test]
fn foreign_prefix_rules_are_pinned() {
    let dir = citation_repo();
    let known = check_commit_citation(dir.path(), "fix(GT-abc123): x\n");
    assert_eq!(
        known.status, STATUS_PASS,
        "a foreign prefix found in the store is a valid target"
    );

    let unknown = check_commit_citation(dir.path(), "fix(GT-zzz999): x\n");
    assert_eq!(
        unknown.status, STATUS_FAIL,
        "a foreign id absent locally does NOT satisfy"
    );

    let foreign = check_commit_citation(dir.path(), "feat(HC-42): x\n");
    assert_eq!(foreign.status, STATUS_FAIL);
    assert!(
        foreign.citations.is_empty(),
        "a prefix absent from the store never qualifies"
    );
}

#[test]
fn extract_citations_trims_trailing_dot_and_keeps_inner_dots() {
    assert_eq!(
        extract_citations("beads: close DDL-eki4."),
        vec!["DDL-eki4".to_string()],
        "trailing sentence dots are trimmed"
    );
    assert_eq!(
        extract_citations("feat: x (DDL-9kz.3.10)"),
        vec!["DDL-9kz.3.10".to_string()],
        "inner dots are kept (sub-tickets)"
    );
    let prose = extract_citations("handle no-db mode since 2024-01-15");
    assert!(
        prose.contains(&"no-db".to_string()),
        "hyphenated prose yields candidates the gate must qualify"
    );
    assert!(
        !prose.contains(&"2024-01-15".to_string()),
        "date tokens never match the id shape (prefix must start with a letter)"
    );
    assert_eq!(extract_citations("no id here at all"), Vec::<String>::new());
}

#[test]
fn extract_citations_merges_subject_and_trailer_deduped() {
    assert_eq!(
        extract_citations(
            "tickets: x [DDL-spmj] DDL-spmj, DDL-oc8n\n\nRefs: DDL-oc8n, GT-abc123\n"
        ),
        vec![
            "DDL-spmj".to_string(),
            "DDL-oc8n".to_string(),
            "GT-abc123".to_string(),
        ],
        "subject and trailer merge in order, deduped"
    );
}

#[test]
fn missing_beads_store_fails_closed() {
    let dir = tempfile::tempdir().unwrap();
    let report = check_commit_citation(dir.path(), "feat: x\n");
    assert_eq!(report.status, STATUS_FAIL);
    assert_eq!(report.known_id_count, 0);
    assert!(report.message.contains("not found"));
    let exempt = check_commit_citation(dir.path(), "chore: x\n");
    assert_eq!(
        exempt.status, STATUS_EXEMPT,
        "exemption still wins without a store"
    );
}

// ---------------------------------------------------------------------------
// Help-snapshot drift gate (DDL-c0a9.18, EGRP G11 / FM-05).
// ---------------------------------------------------------------------------

/// FM-05 ("renders must be determined modulo content") applied to help:
/// the canonical dump is a pure function of the compiled-in CLI, so two
/// generations are byte-identical regardless of repo state or environment.
#[test]
fn help_snapshot_generation_is_byte_identical() {
    let first = generate_help_snapshot();
    let second = generate_help_snapshot();
    assert_eq!(first, second, "generation must be deterministic");
    assert!(
        first.starts_with("# ddl --help snapshot"),
        "snapshot must carry the identifying header"
    );
    assert!(first.contains("$ ddl --help"), "root section required");
}

/// The dump covers the root and every node of the clap tree — exactly one
/// `$ <path> --help` section per command node, in tree order.
#[test]
fn help_snapshot_covers_every_clap_tree_node() {
    use clap::CommandFactory;
    let snap = generate_help_snapshot();
    for marker in [
        "$ ddl --help",
        "$ ddl gates --help",
        "$ ddl gates run --help",
        "$ ddl gates help-snapshot --help",
    ] {
        assert!(snap.contains(marker), "snapshot must contain `{marker}`");
    }
    let nodes = count_command_nodes(&crate::cli::Args::command());
    let sections = snap.matches("\n$ ").count();
    assert_eq!(sections, nodes, "one `$` section per clap tree node");
}

fn count_command_nodes(cmd: &clap::Command) -> usize {
    1 + cmd
        .get_subcommands()
        .map(count_command_nodes)
        .sum::<usize>()
}

/// Normalization strips the volatile fields — ANSI escapes, the clap
/// `name version` header line (the version churns on every release bump),
/// and trailing whitespace — leaving the drift-checked payload stable.
#[test]
fn help_snapshot_normalization_strips_ansi_version_and_trailing_ws() {
    let rendered = format!(
        "\x1b[1mddl {}\x1b[0m\ncharly vibes\nUsage: ddl \n\nddl init \n",
        crate::VERSION
    );
    let normalized = normalize_help(&rendered);
    assert_eq!(normalized, "charly vibes\nUsage: ddl\n\nddl init\n");
}

/// Detect verdicts: fresh (byte-equal), stale (any difference), missing
/// (no snapshot in the commit) — stale/missing name the regenerate fix.
#[test]
fn help_snapshot_check_reports_fresh_stale_missing() {
    let fresh = check_help_snapshot(Some(&generate_help_snapshot()));
    assert_eq!(fresh.verdict, HelpSnapshotVerdict::Fresh);
    assert_eq!(fresh.message, HELP_SNAPSHOT_FRESH);

    let stale = check_help_snapshot(Some("# header\n$ ddl --help\nUsage: drifted\n"));
    assert_eq!(stale.verdict, HelpSnapshotVerdict::Stale);
    assert_eq!(
        stale.message, "help snapshot stale — run ddl gates help-snapshot --update",
        "the drift message must name the one fix"
    );

    let missing = check_help_snapshot(None);
    assert_eq!(missing.verdict, HelpSnapshotVerdict::Missing);
    assert_eq!(
        missing.message,
        "help snapshot missing — run ddl gates help-snapshot --update"
    );
}

/// Hook-exact read, staged half: the index version wins over HEAD, and an
/// unstaged working-tree edit is invisible (the commit would carry HEAD's
/// version).
#[test]
fn committed_snapshot_prefers_index_over_head() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    run_git_quiet(root, &["init", "-q"]);
    let snap_dir = root.join("docs/snapshots");
    std::fs::create_dir_all(&snap_dir).unwrap();
    let path = snap_dir.join("ddl-help.txt");
    std::fs::write(&path, "head-content").unwrap();
    run_git_quiet(root, &["add", "."]);
    run_git_quiet(root, &["commit", "-q", "-m", "snap"]);

    // Unstaged working-tree edit: the commit would carry HEAD's version.
    std::fs::write(&path, "worktree-content").unwrap();
    assert_eq!(
        committed_snapshot(root).as_deref(),
        Some("head-content"),
        "unstaged edits must be invisible to the hook read"
    );

    // Staged edit: the index version wins — exactly what the commit carries.
    std::fs::write(&path, "staged-content").unwrap();
    run_git_quiet(root, &["add", "."]);
    assert_eq!(committed_snapshot(root).as_deref(), Some("staged-content"));
}

/// Hook-exact read, absent half: a never-added path in a fresh repo reads
/// as none — the gate verdict is Missing, never a working-tree peek.
#[test]
fn committed_snapshot_missing_when_never_added() {
    let fresh = tempfile::tempdir().unwrap();
    run_git_quiet(fresh.path(), &["init", "-q"]);
    assert_eq!(committed_snapshot(fresh.path()), None);
}

fn run_git_quiet(dir: &std::path::Path, args: &[&str]) {
    // Commit identity is injected on every call: harmless `-c` flags for
    // init/add, and it keeps fixture commits single-line.
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@e"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The `ddl-help-snapshot` entry is opt-in: the shipped default omits it
/// from the rendered block and the default wiring stays healthy.
#[test]
fn help_snapshot_entry_omitted_by_default() {
    let rendered_default = render_pre_commit_block(&default_gates());
    assert!(
        !rendered_default.contains("ddl-help-snapshot"),
        "empty default must omit the entry:\n{rendered_default}"
    );
    let (default_wired, _) = ensure_lefthook_gates(None, &default_gates()).unwrap();
    assert!(!default_wired.contains("ddl-help-snapshot"));
    assert!(
        detect_lefthook_gates_problems(Some(&default_wired), &default_gates()).is_empty(),
        "default wiring must stay healthy with the entry omitted"
    );
}

/// A `gates.help_snapshot` config override arms the entry: the wiring
/// renders it and passes its own managed-span drift check; the canonical
/// template carries the commented-out mention.
#[test]
fn help_snapshot_entry_arms_via_config() {
    let config = crate::dot_ddl::GatesConfig {
        help_snapshot: Some(DEFAULT_HELP_SNAPSHOT.to_string()),
        ..Default::default()
    };
    let commands = GateCommands::from_config(&config);
    let (wired, change) = ensure_lefthook_gates(None, &commands).unwrap();
    assert_eq!(change, Change::Created);
    assert!(
        wired.contains("ddl-help-snapshot:"),
        "armed config must render the entry:\n{wired}"
    );
    assert!(wired.contains("run: ddl gates help-snapshot"));
    assert!(
        detect_lefthook_gates_problems(Some(&wired), &commands).is_empty(),
        "armed wiring must pass its own span comparison"
    );
    assert!(
        CANONICAL_LEFTHOOK_TEMPLATE.contains("gates.help_snapshot"),
        "canonical template must mention the opt-in"
    );
}
