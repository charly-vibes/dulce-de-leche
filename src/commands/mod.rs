//! CLI command implementations.
//;
//! Split from the former monolithic main.rs (pretender file_lines
//! gate). Each cmd_* is moved verbatim (or decomposed into
//! behavior-preserving phases); main.rs is now a thin dispatch shell.
//! Rationale (DDL-5e98.1.1): `cmd_sync` registers here so `ddl sync` can
//! validate the declared tool environment (.ddl/tools.toml).
//! Rationale (DDL-5e98.1.11): `cmd_gc` registers here so `ddl gc` can
//! reclaim shared-store space without breaking other branches.
//! Rationale (DDL-5e98.2.4): `cmd_agents` registers here so
//! `ddl agents sync` can re-home foreign managed blocks into guides.

mod agents;
mod gc;
mod init;
mod install;
mod migrate;
mod skills;
mod standard;
mod sync;
mod upgrade;
mod version;

pub use agents::cmd_agents;
pub use gc::cmd_gc;
pub use init::*;
pub use install::cmd_install;
pub use migrate::cmd_migrate;
pub use skills::{ensure_incitaciones_skills, install_skills_scope};
pub use standard::cmd_gates_standard;
pub use sync::cmd_sync;
pub use upgrade::cmd_upgrade;
pub use version::cmd_version;

use crate::dot_ddl::DdlDir;
use crate::error::{DdlError, Result};
use crate::output;
use crate::repo_status;
use genesis::envelope::EnvelopeKind;
use std::path::Path;

/// Map a feedback outcome to the (message, url) user-facing pair.
fn feedback_message(result: &genesis::feedback::gh::GhResult) -> (String, Option<String>) {
    match result {
        genesis::feedback::gh::GhResult::Created { url, number } => {
            (format!("Created issue #{number}: {url}"), Some(url.clone()))
        }
        genesis::feedback::gh::GhResult::FallbackUrl(url) => (
            format!("Could not create the issue directly — open {url} to file it manually"),
            Some(url.clone()),
        ),
        genesis::feedback::gh::GhResult::LocalFile(path) => (
            format!(
                "Network unavailable — issue body saved to {}",
                path.display()
            ),
            None,
        ),
    }
}

pub fn cmd_feedback(
    args: genesis::feedback::FeedbackArgs,
    args_cli: &crate::cli::Args,
) -> Result<()> {
    match genesis::feedback::handle_feedback(
        &args,
        "ddl",
        crate::VERSION,
        "charly-vibes/dulce-de-leche",
        &std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
    ) {
        Ok(result) => {
            let (message, url) = feedback_message(&result);
            if args_cli.is_json() {
                let data = serde_json::json!({
                    "message": message,
                    "url": url,
                });
                let json_str = output::json_output(
                    crate::VERSION,
                    true,
                    EnvelopeKind::Ok,
                    data,
                    vec![],
                    vec![],
                )?;
                println!("{json_str}");
            } else {
                output::print_success(&message, false);
            }
            Ok(())
        }
        Err(e) => Err(DdlError::Other(e)),
    }
}

pub fn cmd_catalog(args: &crate::cli::Args) -> Result<()> {
    use crate::catalog;

    let entries = catalog::entries();
    if args.is_json() {
        let data = serde_json::json!({ "count": entries.len(), "tools": entries });
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::List,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        return Ok(());
    }

    print!("{}", catalog::render_human());
    Ok(())
}

pub fn cmd_status(refresh: bool, args: &crate::cli::Args) -> Result<()> {
    use crate::diagnostics;
    use crate::find_ddl_dir;

    // --refresh (DDL-76lm): re-obtain the repo-status feeds and rewrite
    // the record via the write ordering. Requires the manifest; the
    // fast-path output below is unchanged without the flag.
    if refresh {
        return cmd_status_refresh(args);
    }

    let ddl_dir = DdlDir::find();
    let report = diagnostics::build_status_report(ddl_dir.as_ref());
    // Project-status section (DDL-852c task 2.1): read-only view of the
    // status record; never re-obtains feeds, never affects the exit code.
    let repo_root = std::env::current_dir().map_err(DdlError::Io)?;
    let project =
        diagnostics::build_project_status(&repo_root, ddl_dir.as_ref().map(|d| d.path.as_path()));

    if args.is_json() {
        let data = serde_json::json!({
            "sections": report.sections,
            "project": project,
        });
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::List,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        return Ok(());
    }

    println!("dulce-de-leche — ecosystem status");
    println!();

    for section in &report.sections {
        for item in &section.items {
            println!("{}", diagnostics::format_health_line(item));
        }
    }

    println!();
    println!("{}", diagnostics::status_summary(&report.sections));

    // ── Project status (DDL-852c task 2.1) ──
    println!();
    println!("── Project status ──");
    // Contract precedence: the live record is the source of truth (the
    // in-band header is shared with the repo-status capability).
    println!("{}", project.precedence);
    if !project.record_present {
        println!("  no status record — run `ddl status --refresh`");
    } else {
        if let Some(generated) = &project.generated_at {
            println!("  record generated {generated}");
        }
        for feed in &project.feeds {
            match feed.staleness.as_deref() {
                Some(staleness) => {
                    let icon = if staleness == "fresh" { "✓" } else { "⚠" };
                    println!(
                        "  {icon} {:12}  observed {}  {}",
                        feed.name,
                        feed.observed_at.as_deref().unwrap_or("?"),
                        staleness
                    );
                }
                None => {
                    println!(
                        "  ○ {:12}  unavailable — {}",
                        feed.name,
                        feed.detail.as_deref().unwrap_or("no detail")
                    );
                }
            }
        }
        if project.may_be_stale {
            // Labeled as a heuristic (D1): the authoritative content-diff
            // verdict is computed only by `--refresh` and the doctor check.
            println!(
                "  ⚠ may be stale (heuristic: a tracked feed store was committed after the record was generated — not the authoritative verdict)"
            );
        }
        if let Some(suggestion) = &project.suggestion {
            println!("  → Run: {suggestion}");
        }
    }

    // health/discovery-mode-no-manifest + dot-ddl/manifest-missing: outside a
    // manifest-managed checkout (no `.ddl/` or no manifest.json), status only
    // discovers from PATH — point the user at `ddl init`.
    let manifest_present = find_ddl_dir()
        .map(|d| d.join("manifest.json").is_file())
        .unwrap_or(false);
    if !manifest_present {
        println!();
        println!("No manifest found in this directory — run `ddl init` to track tools here.");
    }

    Ok(())
}

/// The `ddl status --refresh` command path (DDL-76lm).
///
/// Without `.ddl/manifest.json` the refresh refuses (exit code 1 through
/// the standard error path — human "Error:" line or the JSON error
/// envelope) with `ddl init` guidance, and no record is created. With
/// it, the ordering runs under the manifest lock; human output reports
/// each step, JSON output emits the record as the envelope's `data`.
fn cmd_status_refresh(args: &crate::cli::Args) -> Result<()> {
    let ddl = match DdlDir::find() {
        Some(d) if d.path.join("manifest.json").is_file() => d,
        _ => {
            return Err(DdlError::Other(
                "no `.ddl/manifest.json` in this repository — run `ddl init` first".to_string(),
            ));
        }
    };

    let repo_root = std::env::current_dir().map_err(DdlError::Io)?;
    let report = repo_status::run_refresh(&repo_root, &ddl.path, &ddl.manifest)?;

    if args.is_json() {
        let data = serde_json::json!(report.record);
        let json_str =
            output::json_output(crate::VERSION, true, EnvelopeKind::Ok, data, vec![], vec![])?;
        println!("{json_str}");
        return Ok(());
    }

    for step in &report.steps {
        println!(
            "{} {}: {}",
            if step.ok { "✓" } else { "✗" },
            step.name,
            step.detail
        );
    }
    println!();
    println!(
        "status record written to {} — commit it so fresh clones and CI have orientation",
        repo_status::record_path(&ddl.path).display()
    );
    Ok(())
}

pub fn cmd_doctor(fix: bool, strict: bool, args: &crate::cli::Args) -> Result<()> {
    use crate::diagnostics;

    let ddl_dir = DdlDir::find();

    if args.is_json() {
        let report = diagnostics::run_full_report(ddl_dir.as_ref(), fix)?;
        let data = serde_json::json!(report);
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Doctor,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        strict_violations(&report, strict);
        return Ok(());
    }

    println!("dulce-de-leche — diagnostics");
    println!();

    let messages = diagnostics::run_full_diagnostic(ddl_dir.as_ref(), fix)?;
    for msg in &messages {
        println!("  {}", msg);
    }

    if strict {
        // Reuse the structured report for the same enforcement rule (the
        // human path's text is not machine-parseable).
        let report = diagnostics::run_full_report(ddl_dir.as_ref(), fix)?;
        strict_violations(&report, strict);
    }

    Ok(())
}

/// `--strict` enforcement (DDL-9kz.2): exit non-zero when any REPO-SCOPE
/// diagnostic (`ddl.repo.*`, DDL-852c: including the status-pipeline
/// checks) is at warn/fail level. The report is always emitted first, so
/// gate consumers keep the structured evidence; the exit code is the
/// enforcement. Machine-scope findings (tool installs, nested tool
/// doctors) do not fail a strict run — the gate is repo hygiene: tracked
/// beads export, hooks wiring, gitignore, front door, session protocol,
/// status record freshness.
///
/// EGRP measurement advisories (DDL-8e1k, DDL-c0a9.3, DDL-c0a9.14,
/// DDL-c0a9.19) are baselines, not hygiene: they report rates, and on
/// published genesis (pre-DDL-c0a9.22) even a HEALTHY advisory renders
/// warn. Excluded until genesis ships the Advisory→pass rendering.
pub fn is_advisory_measurement(check: &str) -> bool {
    [
        "ddl.repo.close-evidence",
        "ddl.repo.commit-citation",
        "ddl.repo.bug-provenance",
        "ddl.repo.gate-fixtures",
        "ddl.repo.service-env",
    ]
    .contains(&check)
}
fn strict_violations(report: &crate::diagnostics::DiagnosticReport, strict: bool) {
    if !strict {
        return;
    }
    // Repo findings live under the `repo` key (DDL-852c, design D5) —
    // same enforcement rule, different home.
    let violations = report
        .repo
        .checks
        .iter()
        .filter(|d| (d.level == "warn" || d.level == "fail") && !is_advisory_measurement(&d.check))
        .count();
    if violations > 0 {
        eprintln!("doctor --strict: {violations} repo-hygiene finding(s)");
        std::process::exit(1);
    }
}

/// `ddl gates run` (DDL-9kz.6): run the repo gate detached. The run
/// mechanics live in [`dulce_de_leche::gates::run_gate`]; both formats
/// wait by default (bounded by `--wait-secs`) and exit with the gate's
/// status — JSON consumers get the handle/tail in the envelope instead of
/// interleaved raw output.
pub fn cmd_gates_run(
    detach: bool,
    wait_secs: u64,
    cmd: &[String],
    args: &crate::cli::Args,
) -> Result<()> {
    let repo_root = crate::installer::repo_root();
    let json = args.is_json();
    let opts = crate::gates::GateOpts::new(detach, wait_secs, !json);
    let outcome = crate::gates::run_gate(&repo_root, cmd, opts)?;
    render_gate_outcome(outcome, json, detach)
}

/// `ddl gates selftest` (DDL-c0a9.4): exercise every registered gate
/// fixture in a scratch repo outside the working tree and report per-gate
/// verdicts. Exit non-zero when any non-skipped gate passes its known-bad
/// fixture; unproven gates (backing tool absent) never fail the run. The
/// verdicts land in `.ddl/gates/selftest.json` as a cache for harnesses;
/// the doctor's `ddl.repo.gate-fixtures` compliance check (DDL-c0a9.14)
/// reads the fixture registry, never this file.
pub fn cmd_gates_selftest(args: &crate::cli::Args) -> Result<()> {
    use crate::gates::{
        Verdict, builtin_canaries, builtin_fixtures, run_selftest, selftest_json_path,
    };

    let repo_root = crate::installer::repo_root();
    // Both fixture families in one report: the managed gates (DDL-c0a9.4)
    // and the runner canaries (DDL-c0a9.5) share the harness, verdict
    // rule, and cache schema.
    let mut fixtures = builtin_fixtures();
    fixtures.extend(builtin_canaries());
    let report = run_selftest(&repo_root, &fixtures)?;
    let report_path = selftest_json_path(&repo_root);
    let unproven = report
        .results
        .iter()
        .filter(|r| r.verdict == Verdict::Unproven)
        .count();

    if args.is_json() {
        print_selftest_envelope(&report, &report_path)?;
    } else {
        print_selftest_human(&report, &report_path, unproven);
    }

    if report.has_errors() {
        std::process::exit(1);
    }
    Ok(())
}

/// The `gates selftest` JSON envelope: the report plus the cache path.
fn print_selftest_envelope(
    report: &crate::gates::SelftestReport,
    report_path: &std::path::Path,
) -> Result<()> {
    let mut data = serde_json::to_value(report).map_err(|e| DdlError::Other(e.to_string()))?;
    data["report_path"] = serde_json::json!(report_path.display().to_string());
    let json_str = crate::output::json_output(
        crate::VERSION,
        true,
        genesis::envelope::EnvelopeKind::Check,
        data,
        vec![],
        vec![],
    )?;
    println!("{json_str}");
    Ok(())
}

/// Human verdict lines plus the pass/FAIL summary.
///
/// Status goes to stderr like `gates run`; the verdict lines are the
/// command's product on stdout.
fn print_selftest_human(
    report: &crate::gates::SelftestReport,
    report_path: &std::path::Path,
    unproven: usize,
) {
    for r in &report.results {
        println!("  {:<12} {:<16} {}", r.gate, r.verdict.as_str(), r.detail);
    }
    if report.has_errors() {
        eprintln!(
            "selftest: FAIL — gate(s) passed their known-bad fixture; report {}",
            report_path.display()
        );
    } else {
        let proved = report.results.len() - unproven;
        eprintln!(
            "selftest: pass — {proved} gate(s) proved, {unproven} unproven; report {}",
            report_path.display()
        );
    }
}

fn render_gate_outcome(outcome: crate::gates::GateOutcome, json: bool, detach: bool) -> Result<()> {
    match outcome {
        crate::gates::GateOutcome::Exited { code, handle } => {
            if json {
                print_gate_envelope(handle, Some(code))?;
            }
            if !json {
                if code == 0 {
                    eprintln!("gate passed");
                } else {
                    eprintln!("gate failed with exit {code} (tail above)");
                }
            }
            std::process::exit(code.clamp(0, 255));
        }
        crate::gates::GateOutcome::Released { handle } => {
            if json {
                return print_gate_envelope(handle, None);
            }
            if detach && handle.status == "running" {
                println!(
                    "{}",
                    serde_json::to_string(&handle).map_err(|e| DdlError::Other(e.to_string()))?
                );
                return Ok(());
            }
            eprintln!(
                "gate still running (pid {}) — released; child survives; log {}",
                handle.pid, handle.log_path
            );
            println!(
                "{}",
                serde_json::to_string(&handle).map_err(|e| DdlError::Other(e.to_string()))?
            );
            Ok(())
        }
    }
}

/// The `gates run` JSON envelope: the run handle plus the gate exit code
/// when the run finished inside the wait budget.
fn print_gate_envelope(handle: crate::gates::RunHandle, exit_code: Option<i32>) -> Result<()> {
    let mut data = serde_json::to_value(&handle).map_err(|e| DdlError::Other(e.to_string()))?;
    if let Some(code) = exit_code {
        data["exit_code"] = serde_json::json!(code);
    }
    let json_str = crate::output::json_output(
        crate::VERSION,
        true,
        genesis::envelope::EnvelopeKind::Info,
        data,
        vec![],
        vec![],
    )?;
    println!("{json_str}");
    Ok(())
}

/// `ddl gates close-evidence --staged` (DDL-myoo): gate the staged beads
/// closes. The classifier and HEAD-vs-index diff live in
/// [`dulce_de_leche::gates`] (`scan_staged_closes`); this layer renders
/// human/JSON and owns the exit code — exit 1 when any newly closed
/// ticket lacks evidence OR any newly created bug lacks provenance
/// (DDL-c0a9.2: both families must pass, additive over the same staged
/// blob). The envelope-level `ok` stays true (the command ran and
/// reported); the machine verdict is `data.ok`, mirroring
/// `setup_json_report`.
pub fn cmd_gates_close_evidence(staged: bool, args: &crate::cli::Args) -> Result<()> {
    let repo_root = crate::installer::repo_root();
    if repo_root.as_os_str() == std::ffi::OsStr::new(".") {
        return Err(DdlError::Other(
            "ddl gates close-evidence: not inside a git repository".to_string(),
        ));
    }
    let report = crate::gates::scan_staged_closes(&repo_root)?;
    let ok = report.offenders.is_empty() && report.bug_provenance.offenders.is_empty();
    if args.is_json() {
        print_close_evidence_envelope(staged, &report, ok)?;
    } else {
        print_close_evidence_human(&report, ok);
    }
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}

/// The `gates close-evidence` JSON envelope: staged flags, the count of
/// newly closed tickets inspected, one structured offender per
/// evidence-free close, and the new-bug provenance family (no nulls
/// inside `data`, per the envelope contract).
fn print_close_evidence_envelope(
    staged: bool,
    report: &crate::gates::CloseEvidenceReport,
    ok: bool,
) -> Result<()> {
    let kind = if ok {
        genesis::envelope::EnvelopeKind::Ok
    } else {
        genesis::envelope::EnvelopeKind::Warning
    };
    let data = serde_json::json!({
        "command": "gates close-evidence",
        "staged": staged,
        "checked": report.checked,
        "ok": ok,
        "offenders": report.offenders,
        "bug_provenance": report.bug_provenance,
    });
    let json_str = output::json_output(crate::VERSION, true, kind, data, vec![], vec![])?;
    println!("{json_str}");
    Ok(())
}

/// Human report: every offending id + title + reason + fix hint, or a
/// one-line pass. Both families render under the same verdict; the
/// provenance family (DDL-c0a9.2) gets its own block.
fn print_close_evidence_human(report: &crate::gates::CloseEvidenceReport, ok: bool) {
    println!(
        "gates close-evidence: {} newly closed ticket(s) in the staged beads export",
        report.checked
    );
    if ok {
        println!("  ✓ all closes carry evidence");
        if report.bug_provenance.checked > 0 {
            println!(
                "  ✓ {} new bug(s) carry provenance",
                report.bug_provenance.checked
            );
        }
        return;
    }
    for offender in &report.offenders {
        print_close_offender(offender);
    }
    print_bug_provenance_human(&report.bug_provenance);
    println!(
        "close-evidence failed: {} offending close(s), {} provenance offender(s) — commit blocked",
        report.offenders.len(),
        report.bug_provenance.offenders.len()
    );
}

/// One close-evidence offender row (DDL-myoo shape, unchanged).
fn print_close_offender(offender: &crate::gates::CloseOffender) {
    println!("  ✗ {} — {}", offender.id, offender.title);
    if offender.reason.is_empty() {
        println!(
            "      reason: <missing close_reason key> ({})",
            offender.gap.label()
        );
    } else {
        println!(
            "      reason: {:?} ({})",
            offender.reason,
            offender.gap.label()
        );
    }
    println!("      fix: {}", offender.hint);
}

/// The provenance family's block: one row per offending field, with the
/// reason naming the offending id + field and the `bd update` fix.
fn print_bug_provenance_human(report: &crate::gates::BugProvenanceReport) {
    if report.offenders.is_empty() {
        return;
    }
    println!(
        "  new-bug provenance: {} newly created bug(s) inspected, {} offending field(s)",
        report.checked,
        report.offenders.len()
    );
    for offender in &report.offenders {
        println!("  ✗ {} — {}", offender.id, offender.title);
        let value = if offender.value.is_empty() {
            "<absent>".to_string()
        } else {
            format!("{:?}", offender.value)
        };
        println!(
            "      {}: {} ({})",
            offender.field,
            value,
            offender.verdict.label()
        );
        println!("      why: {}", offender.reason);
        println!("      fix: {}", offender.hint);
    }
}

/// `ddl gates commit-citation <msg-file>` — the standalone commit-msg gate.
///
/// The msg-file argument matches how git commit-msg hooks pass {1}; the
/// mechanics live in [`dulce_de_leche::gates::check_commit_citation`] and
/// the verdict rendering in the helpers below.
pub fn cmd_gates_commit_citation(
    msg_file: &std::path::Path,
    args: &crate::cli::Args,
) -> Result<()> {
    let msg = std::fs::read_to_string(msg_file).map_err(|e| {
        DdlError::Other(format!(
            "commit-citation: cannot read {}: {e}",
            msg_file.display()
        ))
    })?;
    let repo_root = crate::installer::repo_root();
    let report = crate::gates::check_commit_citation(&repo_root, &msg);
    if report.status == crate::gates::STATUS_FAIL {
        print_citation_failure(&report, args.is_json());
        std::process::exit(1);
    }
    print_citation_verdict(&report, args.is_json())
}

/// Render the FAIL verdict: accepted forms and nearest ids, then exit 1.
///
/// Human mode reports on stderr; JSON mode emits the standard error
/// envelope on stderr so stdout keeps exactly one JSON document.
fn print_citation_failure(report: &crate::gates::CommitCitationReport, json: bool) {
    if json {
        let rendered = serde_json::to_value(report)
            .map_err(|e| DdlError::Other(e.to_string()))
            .and_then(|data| {
                output::json_output(
                    crate::VERSION,
                    false,
                    EnvelopeKind::Error,
                    data,
                    vec![],
                    vec![],
                )
            });
        if let Ok(json_str) = rendered {
            eprintln!("{json_str}");
        }
        return;
    }
    eprintln!("commit-citation: FAIL: {}", report.message);
    eprintln!("  subject: {}", report.subject);
}

/// Render the PASS/EXEMPT verdict.
///
/// Human mode reports on stdout; JSON mode emits the standard info envelope
/// on stdout.
fn print_citation_verdict(report: &crate::gates::CommitCitationReport, json: bool) -> Result<()> {
    if json {
        let data = serde_json::to_value(report).map_err(|e| DdlError::Other(e.to_string()))?;
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        return Ok(());
    }
    println!("commit-citation: {}", report.message);
    Ok(())
}

/// `ddl gates help-snapshot` (DDL-c0a9.18): regenerate or gate the
/// committed `--help` snapshot. `--update` writes the canonical dump to
/// `docs/snapshots/ddl-help.txt` — generation mode, the only mode that
/// writes. Without it the command IS the gate: compare the snapshot the
/// commit will carry (index, else HEAD — never the working tree) against
/// the canonical dump and exit 1 on drift or absence. The comparison is
/// in-memory; the gate never writes the repository it gates.
pub fn cmd_gates_help_snapshot(update: bool, args: &crate::cli::Args) -> Result<()> {
    let repo_root = crate::installer::repo_root();
    if repo_root.as_os_str() == std::ffi::OsStr::new(".") {
        return Err(DdlError::Other(
            "ddl gates help-snapshot: not inside a git repository".to_string(),
        ));
    }
    let snapshot_path = repo_root.join(crate::gates::HELP_SNAPSHOT_PATH);
    if update {
        return write_help_snapshot(&snapshot_path, args);
    }
    gate_help_snapshot(&repo_root, &snapshot_path, args)
}

/// Generation mode: write the canonical dump to the snapshot file.
fn write_help_snapshot(snapshot_path: &Path, args: &crate::cli::Args) -> Result<()> {
    let dump = crate::gates::generate_help_snapshot();
    if let Some(parent) = snapshot_path.parent() {
        std::fs::create_dir_all(parent).map_err(DdlError::Io)?;
    }
    std::fs::write(snapshot_path, dump).map_err(DdlError::Io)?;
    if args.is_json() {
        return print_help_snapshot_envelope(true, snapshot_path, None);
    }
    println!("help snapshot written: {}", snapshot_path.display());
    Ok(())
}

/// Gate mode: compare the committed snapshot against the canonical dump
/// in memory, exit 1 on drift or absence — never writes.
fn gate_help_snapshot(
    repo_root: &Path,
    snapshot_path: &Path,
    args: &crate::cli::Args,
) -> Result<()> {
    let committed = crate::gates::committed_snapshot(repo_root);
    let report = crate::gates::check_help_snapshot(committed.as_deref());
    let ok = report.verdict == crate::gates::HelpSnapshotVerdict::Fresh;
    if args.is_json() {
        print_help_snapshot_envelope(false, snapshot_path, Some(&report))?;
    } else {
        println!("gates help-snapshot: {}", report.message);
        if !ok {
            eprintln!("help-snapshot failed — commit blocked");
        }
    }
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}

/// The `gates help-snapshot` JSON envelope: update flag, snapshot path,
/// and — gate mode only — the verdict, message, and `ok`. Update mode
/// omits the verdict fields rather than emitting placeholders (the
/// envelope contract: unset fields are omitted, never null).
fn print_help_snapshot_envelope(
    update: bool,
    snapshot_path: &std::path::Path,
    report: Option<&crate::gates::HelpSnapshotReport>,
) -> Result<()> {
    let mut data = serde_json::json!({
        "command": "gates help-snapshot",
        "update": update,
        "path": snapshot_path.display().to_string(),
    });
    let kind = match report {
        None => genesis::envelope::EnvelopeKind::Ok,
        Some(report) => {
            let ok = report.verdict == crate::gates::HelpSnapshotVerdict::Fresh;
            data["verdict"] =
                serde_json::to_value(report.verdict).map_err(|e| DdlError::Other(e.to_string()))?;
            data["message"] = serde_json::json!(report.message);
            data["ok"] = serde_json::json!(ok);
            if ok {
                genesis::envelope::EnvelopeKind::Ok
            } else {
                genesis::envelope::EnvelopeKind::Warning
            }
        }
    };
    let json_str = output::json_output(crate::VERSION, true, kind, data, vec![], vec![])?;
    println!("{json_str}");
    Ok(())
}

pub fn cmd_scope(args: &crate::cli::Args) -> Result<()> {
    if let Some(ddl_dir) = crate::find_ddl_dir() {
        if args.is_json() {
            let data = serde_json::json!({"ddl_dir": ddl_dir.display().to_string()});
            let json_str = output::json_output(
                crate::VERSION,
                true,
                EnvelopeKind::Info,
                data,
                vec![],
                vec![],
            )?;
            println!("{json_str}");
        } else {
            println!("{}", ddl_dir.display());
        }
    } else if args.is_json() {
        let data = serde_json::json!({"ddl_dir": null});
        let json_str = output::json_output(
            crate::VERSION,
            true,
            EnvelopeKind::Info,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
    } else {
        println!("No .ddl/ directory found (walked up from CWD)");
    }
    Ok(())
}

/// Detect the host platform, mapping failure to the standard unsupported
/// error all commands share.
pub fn detect_platform() -> Result<crate::platform::Platform> {
    crate::platform::Platform::detect()
        .ok_or_else(|| DdlError::UnsupportedPlatform("Could not detect platform".to_string()))
}

/// JSON-mode envelope collector, or `None` in human mode. Collects all
/// output data and emits a single envelope on drop (handles all return
/// paths including early returns).
pub fn json_guard_or_none(args: &crate::cli::Args) -> Option<output::JsonCollectorGuard> {
    if args.is_json() {
        Some(output::JsonCollectorGuard::start(
            crate::VERSION,
            genesis::envelope::EnvelopeKind::List,
        ))
    } else {
        None
    }
}

/// Print the detected-platform banner (human mode only).
fn print_platform_banner(platform: &crate::platform::Platform, args: &crate::cli::Args) {
    if args.is_json() {
        return;
    }
    println!("Detected platform: {} ({})", platform.os, platform.arch);
    let cargo_fallback = if crate::platform::PackageManager::Cargo.is_available() {
        "available"
    } else {
        "not installed"
    };
    println!("Install method: binary download (primary); cargo fallback: {cargo_fallback}");
}
