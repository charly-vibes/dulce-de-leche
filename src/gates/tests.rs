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
    assert_eq!(twice.matches(MARKER_START_PREFIX).count(), 2); // one per hook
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
    // span's plus the one line the migration inserts — stamp and
    // migration land on the same end state (comment prose may differ
    // between generations; the keys do not).
    let migrated = LEGACY_SPAN.replace("validation:\n", "validation:\n  on-close: error\n");
    let section = |t: &str| {
        let start = t.find("validation:\n").unwrap();
        let end = t.find(VALIDATION_SPAN_END).unwrap();
        t[start..end].to_string()
    };
    assert_eq!(section(&out), section(&migrated));
}

#[test]
fn migration_adds_on_close_to_a_legacy_span_exactly_once() {
    let (out, change) = ensure_beads_validation(Some(LEGACY_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert_eq!(out.matches("on-close:").count(), 1, "{out}");
    assert!(out.contains("  on-close: error"));
    // Additive: removing the inserted line restores the legacy span
    // byte-identically — no other line moved or changed.
    assert_eq!(out.replace("  on-close: error\n", ""), LEGACY_SPAN);
    // Re-run: unchanged — inserted exactly once across runs.
    let (out2, change2) = ensure_beads_validation(Some(&out));
    assert_eq!(change2, BeadsValidationChange::Unchanged);
    assert_eq!(out2, out);
}

#[test]
fn migration_never_rewrites_a_repo_owned_on_close_value() {
    let owned = LEGACY_SPAN.replace("validation:\n", "validation:\n  on-close: warn\n");
    let (out, change) = ensure_beads_validation(Some(&owned));
    assert_eq!(change, BeadsValidationChange::Unchanged);
    assert_eq!(out, owned, "byte-identical: the repo's value survives");
    assert!(out.contains("on-close: warn"), "{out}");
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

    // User-edited span (extra field) is left alone — write-once policy.
    let edited = out.replace(
        "      lane:",
        "      origin:\n        type: string\n        required: false\n      lane:",
    );
    let (out4, change4) = ensure_beads_validation(Some(&edited));
    assert_eq!(change4, BeadsValidationChange::Unchanged);
    assert_eq!(out4, edited);
}

#[test]
fn detect_flags_missing_validation_entirely() {
    // No config at all → the armed invariant is missing; fix is the stamp.
    let p = detect_beads_validation_problems(None);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].0.contains("init --gates"), "{p:?}");
    assert_eq!(p[0].1, "ddl init --gates");

    // Config without a validation block → not armed; fix is the stamp.
    let p = detect_beads_validation_problems(Some("no-db: true\n"));
    assert_eq!(p.len(), 1, "{p:?}");
    assert_eq!(p[0].1, "ddl init --gates");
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
    // A ddl-stamped span missing the close gate (pre-DDL-c0a9.21 repo) →
    // exactly the one problem whose fix really is the stamp: the additive
    // migration inserts `on-close: error` into the span.
    let p = detect_beads_validation_problems(Some(LEGACY_SPAN));
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].0.contains("on-close"), "{p:?}");
    assert_eq!(p[0].1, "ddl init --gates");

    let (migrated, change) = ensure_beads_validation(Some(LEGACY_SPAN));
    assert_eq!(change, BeadsValidationChange::Migrated);
    assert!(detect_beads_validation_problems(Some(&migrated)).is_empty());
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

    // Mode error but no fields → schema checks nothing.
    let no_fields = "validation:\n  metadata:\n    mode: error\n";
    let p = detect_beads_validation_problems(Some(no_fields));
    assert!(p.iter().any(|(m, _)| m.contains("fields")), "{p:?}");
}

#[test]
fn detect_flow_style_blind_spot_stays_advisory() {
    // Flow-style YAML parses in bd but is a known blind spot: the
    // metadata invariants read as unarmed with the EDIT fix (stamping
    // cannot fix a foreign block), and the missing on-close key reads as
    // the migration case — never a clean bill of health.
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
    assert_eq!(problems.len(), 2, "both hooks missing: {problems:?}");
    assert!(problems[0].contains("pre-commit managed block missing"));
    assert!(problems[1].contains("pre-push managed block missing"));

    // Fully wired (idempotent output of ensure) → no problems.
    let (wired, _) = ensure_lefthook_gates(Some(COMMANDS_HOOK), &default_gates()).unwrap();
    assert!(detect_lefthook_gates_problems(Some(&wired), &default_gates()).is_empty());

    // A file that merely exists but has no managed blocks still counts
    // as unwired — existence alone is not "gates wired".
    let bare_header = "# lefthook.yml — ddl-managed gates (created by `ddl init --gates`)\n";
    assert_eq!(
        detect_lefthook_gates_problems(Some(bare_header), &default_gates()).len(),
        2,
        "both hooks flagged"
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
