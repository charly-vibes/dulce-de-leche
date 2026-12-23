//! Doctor-side gates problem detection and tool-init ordering.

use super::*;

/// Input snapshot for [`detect_beads_export_problems`] (doctor-side, pure).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BeadsExportProblemsInput {
    pub beads_dir_exists: bool,
    pub config_exists: bool,
    pub config_no_db: bool,
    pub embeddeddolt_exists: bool,
    pub issues_jsonl_exists: bool,
    /// `None` = unknown (not a git repo / git failed).
    pub issues_jsonl_tracked: Option<bool>,
    pub issues_jsonl_lines: Option<usize>,
    /// `None` = bd missing or errored — staleness check skipped.
    pub bd_count: Option<u64>,
}

/// Doctor findings for the tracked-export invariant (DDLBeads):
/// `.beads/issues.jsonl` must exist, be git-tracked, and not lag the DB.
/// Empty ⇒ healthy. Each finding carries its own fix command.
pub fn detect_beads_export_problems(i: &BeadsExportProblemsInput) -> Vec<String> {
    let mut problems = Vec::new();
    if !i.beads_dir_exists {
        return problems;
    }
    if i.config_exists && !i.config_no_db {
        problems.push(
            "beads config is not in no-db mode (issues.jsonl not the source of truth)".to_string(),
        );
    }
    if i.embeddeddolt_exists && !i.issues_jsonl_exists {
        problems.push(
            "beads DB holds issues but .beads/issues.jsonl is missing — a no-db flip would hide them"
                .to_string(),
        );
    }
    if i.issues_jsonl_exists && i.issues_jsonl_tracked == Some(false) {
        problems.push(
            ".beads/issues.jsonl is not tracked by git (global gitignore excludes .beads/)"
                .to_string(),
        );
    }
    if let (Some(count), Some(lines)) = (i.bd_count, i.issues_jsonl_lines)
        && count > lines as u64
    {
        problems.push(format!(
            "stale issues.jsonl export ({lines} lines vs {count} issues in the DB)"
        ));
    }
    problems
}

/// Fix commands for the beads validation doctor findings: the stamp is
/// the only fix that can repair a missing block or a ddl-stamped span
/// missing the close gate; everything else needs a manual edit naming the
/// resolved config path.
const VALIDATION_INIT_FIX: &str = "ddl init --gates";

/// The edit fix names the resolved config — `.beads/config.yaml` in the
/// legacy layout, `.ddl/beads/config.yaml` once the store is relocated
/// (DDL-3jm9.2) — so it cannot be a constant.
fn validation_edit_fix(config_path: &str) -> String {
    format!("edit {config_path}")
}

/// Doctor findings for the beads ticket-schema validation invariant: a
/// beads repo must arm `validation.metadata` with `mode: error` and at
/// least one schema field, so bd refuses ticket creations whose metadata
/// violates the schema, must arm `validation.on-close: error` so bd
/// refuses closes with an empty or terse (< 20 char) reason (bd 1.3.0+;
/// both verified in no-db mode), and a ddl-stamped span must exempt
/// epics from the `lane`/`estimate_minutes` requirements (`required:
/// false` + `unless: epic`, DDL-c0a9.20) so epics carry no placeholder
/// metadata. `config` is the beads config.yaml content (None = file
/// missing) and `config_path` names that file the way findings and edit
/// fixes must — `.beads/config.yaml` in the legacy layout,
/// `.ddl/beads/config.yaml` once the store is relocated (DDL-3jm9.2).
/// Empty ⇒ healthy. Returns (message, fix command) pairs:
/// stamping is only ever offered for a missing block or — since the
/// additive migrations — a ddl-stamped span missing the on-close key or
/// the epic exemption; everything else gets an edit fix, so a wrong
/// diagnosis can never trigger the duplicate-`validation:`-key brick
/// (`ensure_beads_validation` also refuses to stamp there). Line-based
/// like `ensure_beads_nodb` — no yaml dependency; flow-style YAML parses
/// in bd but reads as unarmed here (advisory false warning, edit-fix
/// only).
pub fn detect_beads_validation_problems_at(
    config: Option<&str>,
    config_path: &str,
) -> Vec<(String, String)> {
    match config {
        None => vec![(
            format!(
                "ticket schema validation is not configured ({config_path} missing) — run `ddl init --gates`"
            ),
            VALIDATION_INIT_FIX.to_string(),
        )],
        Some(text) => {
            if !crate::gates::has_beads_validation_block(text) {
                vec![(
                    format!(
                        "ticket schema validation is not configured ({config_path} has no validation block) — run `ddl init --gates` to stamp the validation block"
                    ),
                    VALIDATION_INIT_FIX.to_string(),
                )]
            } else {
                let mut problems = metadata_problems(text, config_path);
                problems.extend(on_close_problem(text, config_path));
                problems.extend(epic_exempt_problem(text));
                problems
            }
        }
    }
}

/// Legacy-layout shorthand for [`detect_beads_validation_problems_at`]:
/// the same findings with the config at `.beads/config.yaml`.
pub fn detect_beads_validation_problems(config: Option<&str>) -> Vec<(String, String)> {
    detect_beads_validation_problems_at(config, ".beads/config.yaml")
}

/// The exemption half of the invariant (DDL-c0a9.20): a ddl-stamped span
/// whose `lane`/`estimate_minutes` fields still read `required: true`
/// forces placeholder metadata onto every epic (issue-review CLRT-002).
/// Only ddl-stamped spans are judged — the additive migration is the
/// only repair and it never touches a foreign or hand-armed block, so
/// hand-configured validation without an exemption stays healthy here.
/// None when there is no span, the span is mangled (no closing marker),
/// or the span already carries the exemption.
fn epic_exempt_problem(text: &str) -> Option<(String, String)> {
    let start = text.find(VALIDATION_SPAN_START)?;
    let end = text[start..].find(VALIDATION_SPAN_END)? + start;
    if span_needs_epic_exempt(&text[start..end]) {
        Some((
            "beads ticket schema still requires lane/estimate_minutes from epics — bd keeps forcing placeholder metadata onto every epic (run `ddl init --gates`: ddl marks the stamped fields `required: false` + `unless: epic`)".to_string(),
            VALIDATION_INIT_FIX.to_string(),
        ))
    } else {
        None
    }
}

/// The metadata-schema half of the invariant: `mode: error` and at least
/// one `fields:` entry, else bd accepts non-conforming tickets.
fn metadata_problems(text: &str, config_path: &str) -> Vec<(String, String)> {
    let mut problems = Vec::new();
    if !text.lines().any(|l| l.trim() == "mode: error") {
        problems.push((
            format!(
                "beads ticket schema validation mode is not `error` — bd create/update still accept non-conforming tickets (edit {config_path}: set validation.metadata.mode: error)"
            ),
            validation_edit_fix(config_path),
        ));
    }
    if !text.lines().any(|l| l.trim() == "fields:") {
        problems.push((
            format!(
                "beads ticket schema defines no metadata fields — validation checks nothing (edit {config_path}: add validation.metadata.fields entries)"
            ),
            validation_edit_fix(config_path),
        ));
    }
    problems
}

/// The `validation.on-close` value from the nested-block form (`bd config
/// set` writes `on-close: <v>`); None when no line sets the key.
fn on_close_value(text: &str) -> Option<&str> {
    let line = text.lines().find(|l| l.trim().starts_with("on-close:"))?;
    line.trim().split_once(':').map(|(_, value)| value.trim())
}

/// The close-gate half of the invariant: missing key → the stamp can
/// repair it (the additive migration); any value but `error` → the repo
/// owns it, so the message says to edit even though the offered fix stays
/// the init command (DDL-c0a9.21).
fn on_close_problem(text: &str, config_path: &str) -> Option<(String, String)> {
    match on_close_value(text) {
        None => Some((
            "beads validation has no on-close policy — bd accepts empty or terse close reasons (run `ddl init --gates`: ddl inserts `on-close: error` into the stamped span)".to_string(),
            VALIDATION_INIT_FIX.to_string(),
        )),
        Some("error") => None,
        Some(value) => Some((
            format!(
                "beads validation on-close is `{value}`, not `error` — bd accepts empty or terse close reasons (ddl never rewrites a repo-owned value; `ddl init --gates` leaves it as is — edit {config_path}: set validation.on-close: error)"
            ),
            VALIDATION_INIT_FIX.to_string(),
        )),
    }
}

/// Read-only inspection of the on-disk lefthook gates wiring (DDL-6zn.5).
/// Returns one problem message per defect; an empty Vec means the gates are
/// fully wired: all managed blocks (pre-commit, pre-push, commit-msg)
/// present, inside `commands:`, no
/// duplicates, no mangled markers, and each managed span matching the
/// rendering derived from `commands` (DDL-1bz drift check). This is the
/// single source of truth for "gates wired" shared by `init --gates` and
/// the repo-aware doctor.
///
/// The `ddl-brief-drift` entry (DDL-4jvz) needs no separate arm of this
/// check: it lives inside the pre-commit managed span, so a drifted or
/// missing brief-drift command is reported by the same span comparison —
/// `commands.brief_drift` is armed (content-based) exactly when the repo
/// has a committed render. The same spans cover the `ddl-close-evidence`
/// entry (DDL-c0a9.12): a drifted, hand-removed, or stale close-evidence
/// command is pre-commit-span drift, flagged with the `ddl init --gates`
/// fix.
pub fn detect_lefthook_gates_problems(
    content: Option<&str>,
    commands: &GateCommands,
) -> Vec<String> {
    const HOOKS: &[&str] = &["pre-commit", "pre-push", "commit-msg", "post-commit"];
    let Some(text) = content else {
        return vec!["lefthook.yml not found — run `ddl init --gates`".to_string()];
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut problems = Vec::new();
    for hook in HOOKS {
        let start_marker = format!("{MARKER_START_PREFIX}{hook})");
        let end_marker = format!("{MARKER_END_PREFIX}{hook})");
        let starts: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains(&start_marker))
            .map(|(i, _)| i)
            .collect();
        let ends: Vec<usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains(&end_marker))
            .map(|(i, _)| i)
            .collect();
        if starts.is_empty() {
            problems.push(format!("{hook} managed block missing"));
            continue;
        }
        if starts.len() > 1 {
            problems.push(format!(
                "{hook} managed block duplicated ({} blocks)",
                starts.len()
            ));
        }
        if ends.len() != starts.len() {
            problems.push(format!(
                "{hook} managed block has mismatched start/end markers"
            ));
            continue;
        }
        // The block must sit inside the hook's `commands:` — there must be a
        // two-space `commands:` line between the hook section start and the
        // first start marker (the espectacular mangle class glues the block
        // directly under the hook line, outside commands:).
        let hook_line = format!("{hook}:");
        let Some(h) = lines.iter().position(|l| l.trim_end() == hook_line) else {
            problems.push(format!(
                "{hook} managed block present but no '{hook}:' section"
            ));
            continue;
        };
        let commands_before = starts[0] > h
            && lines[h..starts[0]]
                .iter()
                .any(|l| l.trim_end() == "  commands:");
        if !commands_before {
            problems.push(format!(
                "{hook} managed block is outside commands: (mangled) — run `ddl init --gates`"
            ));
            continue;
        }
        // DDL-1bz: the span text must equal the effective rendering —
        // hand-edited or stale command lines are drift, not a clean wiring.
        if starts.len() == 1 && ends[0] > starts[0] {
            let expected = match *hook {
                "pre-commit" => render_pre_commit_block(commands),
                "pre-push" => render_pre_push_block(commands),
                "post-commit" => render_post_commit_block(),
                _ => render_commit_msg_block(commands),
            };
            let span = lines[starts[0]..=ends[0]].join("\n");
            if span.trim_end() != expected.trim_end() {
                problems.push(format!(
                    "{hook} managed block has drifted from the configured gate commands — run `ddl init --gates`"
                ));
            }
        }
    }
    problems
}

/// Read-only drift check for the canonical beads-semantics AGENTS.md block
/// (DDL-4jvz task 3.3): a `<!-- BEADS-SEMANTICS:START -->` span whose body
/// no longer matches `crate::installer::beads_semantics_block()` — e.g.
/// one edited to claim `.beads/issues.jsonl` is the source of truth — is
/// reported with the writer that repairs it. An absent span (or a missing
/// AGENTS.md) is NOT reported here: writing the block is the wiring's job;
/// the doctor's beads-block check (later phase) owns absence and
/// free-standing contradiction policy.
pub fn detect_beads_semantics_block_problems(text: Option<&str>) -> Vec<String> {
    let Some(text) = text else {
        return Vec::new();
    };
    let Some(begin) = text.find(crate::installer::BEADS_SEMANTICS_MARKER) else {
        return Vec::new();
    };
    let end_marker = "<!-- BEADS-SEMANTICS:END -->";
    let Some(end_idx) = text[begin..].find(end_marker) else {
        return vec![format!(
            "beads-semantics block has a start marker but no end marker ({end_marker}) — run `ddl init --gates`"
        )];
    };
    let span_end = begin + end_idx + end_marker.len();
    if text[begin..span_end] != crate::installer::beads_semantics_block() {
        vec![
            "beads-semantics block has drifted from the canonical storage-semantics statement — run `ddl init --gates` to rewrite it"
                .to_string(),
        ]
    } else {
        Vec::new()
    }
}

/// Canonical tool-init order (always applied): openspec before ah (ah init
/// exits 1 without openspec/ — the bajan 9/28 cascade failure), everything
/// else stable.
pub fn tool_init_order<'a>(tools: &[&'a str]) -> Vec<&'a str> {
    let has_openspec = tools.contains(&"openspec");
    let has_ah = tools.contains(&"ah");
    if !has_openspec || !has_ah {
        return tools.to_vec();
    }
    // Pull `ah` out and re-insert immediately after `openspec`;
    // everything else keeps its original relative order.
    let mut ordered: Vec<&'a str> = tools.iter().copied().filter(|t| *t != "ah").collect();
    let pos = ordered
        .iter()
        .position(|t| *t == "openspec")
        .expect("openspec checked above")
        + 1;
    ordered.insert(pos, "ah");
    ordered
}
