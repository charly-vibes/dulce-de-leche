//! `ddl gates standard` (DDL-khio): gate one repo, enroll it, or report
//! every repo under a directory. The rules live in
//! [`crate::gates::judge`]; this file renders and owns the exit code.

use std::path::{Path, PathBuf};

use chrono::{Days, NaiveDate, Utc};
use genesis::envelope::EnvelopeKind;
use serde::Serialize;

use crate::cli::StandardArgs;
use crate::diagnostics::{hook_gaps, standard_gaps};
use crate::error::{DdlError, Result};
use crate::gates::{
    DEFAULT_ACCEPT_DAYS, Problem, STANDARD_FILE, StandardFile, StandardReport, adopt, judge,
};
use crate::output;

pub fn cmd_gates_standard(opts: &StandardArgs, args: &crate::cli::Args) -> Result<()> {
    let today = Utc::now().date_naive();
    if let Some(dir) = &opts.fleet {
        return fleet(dir, &opts.exclude, today, args);
    }
    let root = crate::diagnostics::find_git_root(Path::new(".")).ok_or_else(|| {
        DdlError::Other("ddl gates standard: not inside a git repository".to_string())
    })?;
    let gaps = standard_gaps(&root)?;
    let mut accepts = StandardFile::read(&root)?.unwrap_or_default().accept;
    if let (true, Some(reason)) = (opts.adopt, &opts.reason) {
        let until = opts.until.unwrap_or(today + Days::new(DEFAULT_ACCEPT_DAYS));
        let file = adopt(&gaps, &accepts, reason, until, today);
        let verdict = judge(&gaps, &file.accept, today);
        if let Some(p) = verdict.problems.first() {
            return Err(DdlError::Other(format!("--adopt: {}", p.detail)));
        }
        file.write(&root)?;
        accepts = file.accept;
    }
    let report = judge(&gaps, &accepts, today);
    let ok = report.problems.is_empty();
    if args.is_json() {
        print_envelope(
            ok,
            serde_json::json!({ "adopted": opts.adopt, "report": report }),
        )?;
    } else {
        print_report(&report);
        if opts.adopt {
            println!(
                "  → wrote {STANDARD_FILE}; run `ddl init --gates` to arm the pre-push \
                 hook, then `ddl gates standard --adopt` again to accept the gaps init fixes"
            );
        }
    }
    exit(ok)
}

/// One repo's line in the fleet report.
#[derive(Serialize)]
struct FleetRow {
    repo: String,
    ok: bool,
    /// The repo commits [`STANDARD_FILE`]; without it no hook runs the gate.
    enrolled: bool,
    problems: Vec<Problem>,
    accepted: usize,
    /// This checkout's git hooks do not run (machine-local).
    dead_hooks: Vec<String>,
}

fn fleet(dir: &Path, exclude: &[String], today: NaiveDate, args: &crate::cli::Args) -> Result<()> {
    let found = checkouts_under(dir)?;
    let mut rows = Vec::new();
    for root in found.repos {
        let repo = root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if !exclude.contains(&repo) {
            rows.push(fleet_row(repo, &root, today)?);
        }
    }
    // A linked checkout repeats work another checkout already judges; it
    // is named, not judged, so it cannot fail the fleet.
    let skipped: Vec<String> = found
        .skipped
        .into_iter()
        .filter(|name| !exclude.contains(name))
        .collect();
    if rows.is_empty() {
        return Err(DdlError::Other(format!(
            "--fleet: no git repositories directly under {}",
            dir.display()
        )));
    }
    let failing = rows.iter().filter(|r| !r.ok).count();
    if args.is_json() {
        let data = serde_json::json!({
            "repos": rows.len(),
            "failing": failing,
            "fleet": rows,
            "skipped": skipped,
        });
        print_envelope(failing == 0, data)?;
    } else {
        for row in &rows {
            print_row(row);
        }
        for name in &skipped {
            println!("○ {name} skipped (linked checkout)");
        }
        println!(
            "{failing} of {} repo(s) fail the fleet standard",
            rows.len()
        );
    }
    exit(failing == 0)
}

fn fleet_row(repo: String, root: &Path, today: NaiveDate) -> Result<FleetRow> {
    let file = StandardFile::read(root).map_err(|e| DdlError::Other(format!("{repo}: {e}")))?;
    let enrolled = file.is_some();
    let report = judge(
        &standard_gaps(root)?,
        &file.unwrap_or_default().accept,
        today,
    );
    let dead_hooks: Vec<String> = hook_gaps(root)?.into_iter().map(|g| g.detail).collect();
    Ok(FleetRow {
        ok: enrolled && report.problems.is_empty() && dead_hooks.is_empty(),
        repo,
        enrolled,
        accepted: report.accepted.len(),
        problems: report.problems,
        dead_hooks,
    })
}

/// The checkouts directly under `dir`, split by how they hold their git
/// data: a `.git` directory judges as a repo of its own, a `.git` file is
/// a linked worktree or submodule checkout repeating a repo judged
/// elsewhere, so the fleet reports it as skipped instead of judging it
/// twice.
struct Checkouts {
    repos: Vec<PathBuf>,
    skipped: Vec<String>,
}

fn checkouts_under(dir: &Path) -> Result<Checkouts> {
    let mut found = Checkouts {
        repos: Vec::new(),
        skipped: Vec::new(),
    };
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let git = path.join(".git");
        if git.is_dir() {
            found.repos.push(path);
        } else if git.is_file() {
            found.skipped.push(
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    found.repos.sort();
    found.skipped.sort();
    Ok(found)
}

fn print_report(report: &StandardReport) {
    println!(
        "gates standard: {} problem(s), {} accepted gap(s)",
        report.problems.len(),
        report.accepted.len()
    );
    for p in &report.problems {
        println!("  ✗ {} {} — {}", kind(p), p.check, p.detail);
        if let Some(fix) = &p.fix {
            println!("      fix: {fix}");
        }
    }
    for a in &report.accepted {
        println!("  ~ {} accepted until {} — {}", a.check, a.until, a.reason);
    }
}

fn print_row(row: &FleetRow) {
    let mut notes = Vec::new();
    if !row.enrolled {
        notes.push("not enrolled".to_string());
    }
    if !row.problems.is_empty() {
        let ids: Vec<String> = row
            .problems
            .iter()
            .map(|p| format!("{}:{}", kind(p), p.check.trim_start_matches("ddl.repo.")))
            .collect();
        notes.push(ids.join(" "));
    }
    notes.extend(row.dead_hooks.iter().cloned());
    if row.accepted > 0 {
        notes.push(format!("{} accepted", row.accepted));
    }
    let mark = if row.ok { "✓" } else { "✗" };
    println!("{mark} {:<20} {}", row.repo, notes.join("; "));
}

fn kind(p: &Problem) -> &'static str {
    use crate::gates::ProblemKind;
    match p.kind {
        ProblemKind::Gap => "gap",
        ProblemKind::Expired => "expired",
        ProblemKind::Stale => "stale",
        ProblemKind::Invalid => "invalid",
    }
}

fn print_envelope(ok: bool, mut data: serde_json::Value) -> Result<()> {
    data["command"] = serde_json::json!("gates standard");
    data["ok"] = serde_json::json!(ok);
    let kind = if ok {
        EnvelopeKind::Ok
    } else {
        EnvelopeKind::Warning
    };
    println!(
        "{}",
        output::json_output(crate::VERSION, true, kind, data, vec![], vec![])?
    );
    Ok(())
}

/// The gate's verdict is its exit code; the report is already printed.
fn exit(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { std::process::exit(1) }
}
