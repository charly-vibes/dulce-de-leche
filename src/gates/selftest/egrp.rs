//! EGRP gate fixtures (DDL-c0a9.14): prove the three EGRP gate families
//! still catch their known-bad repo states.
//!
//! Unlike the DDL-c0a9.4 fixtures (which spawn the gate's backing binary
//! from PATH), the EGRP gates are ddl-internal — their fixtures call the
//! gate's real scan/classify functions in-process against a tiny throwaway
//! repo staged inside the harness scratch dir. No ddl subprocess, no PATH
//! probe: `tool_present` is always true and the backing tool is ddl
//! itself.
//!
//! Families (registered in [`super::builtin_fixtures`]; the names are the
//! `ddl.repo.gate-fixtures` compliance mapping's values) — red must be
//! caught, green must pass:
//!
//! - `egrp-close-evidence` (DDL-myoo): a staged close with bd's default
//!   `Closed` reason offends; a verification clause passes.
//! - `egrp-provenance` (DDL-c0a9.2): a bug created in this commit without
//!   `found_by`/`escaped_from` offends on both fields; a fully
//!   provenanced bug passes.
//! - `egrp-commit-citation` (DDL-c0a9.1): an uncited `feat:` message
//!   fails against a store that knows ids; citing a stored id passes.
//!
//! Every fixture runs ONE red and ONE green scenario — a gate that only
//! rejects (green false-positives) or only passes (red swallowed) is an
//! Error finding. The repos use first-commit semantics (staged export,
//! no HEAD — see [`stage_beads_repo`]), the gate's documented path.

use std::path::Path;

use super::{FixtureOutcome, SelftestFixture, Verdict, harness_unproven};
use crate::gates::{
    BugProvenanceReport, CloseEvidenceReport, EvidenceGap, FIELD_ESCAPED_FROM, FIELD_FOUND_BY,
    ISSUES_JSONL, ProvenanceVerdict, STATUS_FAIL, STATUS_PASS, check_commit_citation, reopen_hint,
    scan_close_transitions, scan_new_bug_provenance,
};

/// One throwaway repo staged under the harness scratch dir.
struct RepoFixture {
    /// Subdirectory name (`red` / `green`) — the two scenarios of one
    /// family never share a repo.
    name: &'static str,
    /// The `.beads/issues.jsonl` content to stage.
    export: &'static str,
    /// The id the red scenario must name as an offender; `""` marks the
    /// green scenario, which must pass cleanly.
    offender: &'static str,
}

/// One judged half of a red+green fixture.
struct Half {
    /// Scenario label (`red` / `green`) for the report detail.
    label: &'static str,
    /// True when the scenario behaved as the healthy gate must.
    held: bool,
    /// What the scenario actually did.
    detail: String,
}

/// The family verdict: FailAsExpected only when BOTH halves held — a
/// swallowed red repo or rejected green repo is an Error finding that
/// names the failing half.
fn red_green_outcome(family: &str, halves: &[Half]) -> FixtureOutcome {
    let failed: Vec<&Half> = halves.iter().filter(|half| !half.held).collect();
    let (verdict, detail) = if failed.is_empty() {
        let summary: Vec<String> = halves.iter().map(|half| half.detail.clone()).collect();
        (Verdict::FailAsExpected, summary.join("; "))
    } else {
        let named: Vec<String> = failed
            .iter()
            .map(|half| format!("{} scenario: {}", half.label, half.detail))
            .collect();
        (Verdict::Error, named.join("; "))
    };
    FixtureOutcome {
        gate: family.to_string(),
        verdict,
        detail,
    }
}

/// Stage `fixture` as a git repo with a staged `.beads/issues.jsonl`
/// (`git init` + `git add`, no commit — no git identity needed). First-
/// commit semantics: with no HEAD, every staged close is new and every
/// staged bug created here. `Some(reason)` = harness-side failure.
fn stage_beads_repo(tmp: &Path, fixture: &RepoFixture) -> Option<String> {
    let dir = tmp.join(fixture.name);
    let export = Path::new(ISSUES_JSONL);
    let beads_dir = export.parent()?;
    std::fs::create_dir_all(dir.join(beads_dir)).ok()?;
    std::fs::write(dir.join(export), fixture.export).ok()?;
    git_step(&dir, &["init"]).or_else(|| git_step(&dir, &["add", ISSUES_JSONL]))?;
    None
}

/// Run one `git` step in a staged repo; `Some(reason)` on failure.
fn git_step(dir: &Path, args: &[&str]) -> Option<String> {
    let out = super::git_command(dir, args).output().ok()?;
    if out.status.success() {
        return None;
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err.lines().next().unwrap_or("(no stderr)");
    Some(format!("git {args:?} failed: {line}"))
}

/// One-line scan summary for a report detail.
fn close_scan_line(report: &CloseEvidenceReport) -> String {
    format!(
        "{} checked, {} offender(s)",
        report.checked,
        report.offenders.len()
    )
}

/// One close-evidence scenario: `offender` set = red half (caught only
/// when the scan rejects exactly that id with the default-close gap and
/// its reopen hint); empty = green half (the close must pass cleanly).
fn close_half(tmp: &Path, fixture: &RepoFixture) -> Half {
    let dir = tmp.join(fixture.name);
    let report = scan_close_transitions("", fixture.export, &dir);
    let red = !fixture.offender.is_empty();
    let caught = red
        && report.checked == 1
        && report.offenders.len() == 1
        && report.offenders[0].id == fixture.offender
        && report.offenders[0].gap == EvidenceGap::DefaultClosed
        && report.offenders[0].hint == reopen_hint(fixture.offender);
    let clean = !red && report.checked == 1 && report.offenders.is_empty();
    let detail = match (red, caught, report.offenders.first()) {
        (true, true, Some(offender)) => {
            format!("bd-default close rejected ({})", offender.gap.label())
        }
        (true, _, _) => format!("default close NOT caught ({})", close_scan_line(&report)),
        (false, _, Some(_)) => {
            format!(
                "verified close wrongly rejected ({})",
                close_scan_line(&report)
            )
        }
        (false, _, None) => format!("verified close passed ({})", close_scan_line(&report)),
    };
    Half {
        label: if red { "red" } else { "green" },
        held: caught || clean,
        detail,
    }
}

/// RED close export: a close staged with bd's default reason (DDL-myoo).
const CLOSE_RED: RepoFixture = RepoFixture {
    name: "red",
    export: concat!(
        r#"{"id":"DDL-egrp1","title":"still open","status":"open","issue_type":"task"}"#,
        "\n",
        r#"{"id":"DDL-egrp2","title":"evidence-free close","status":"closed","issue_type":"task","close_reason":"Closed"}"#,
        "\n",
    ),
    offender: "DDL-egrp2",
};

/// GREEN close export: the close carries a verification clause instead.
const CLOSE_GREEN: RepoFixture = RepoFixture {
    name: "green",
    export: concat!(
        r#"{"id":"DDL-egrp3","title":"evidenced close","status":"closed","issue_type":"task","close_reason":"`cargo test` green"}"#,
        "\n",
    ),
    offender: "",
};

/// `egrp-close-evidence` (DDL-myoo): the staged close-transition scan must
/// reject the default close and accept the evidenced one.
pub struct EgrpCloseEvidenceFixture;

impl SelftestFixture for EgrpCloseEvidenceFixture {
    fn name(&self) -> &'static str {
        "egrp-close-evidence"
    }

    fn backing_tool(&self) -> &'static str {
        // The gate runs in-process (this crate) — nothing on PATH to probe.
        "ddl"
    }

    fn tool_present(&self) -> bool {
        true
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(reason) = stage_beads_repo(tmp, &CLOSE_RED) {
            return harness_unproven(self.name(), reason);
        }
        if let Some(reason) = stage_beads_repo(tmp, &CLOSE_GREEN) {
            return harness_unproven(self.name(), reason);
        }
        red_green_outcome(
            self.name(),
            &[close_half(tmp, &CLOSE_RED), close_half(tmp, &CLOSE_GREEN)],
        )
    }
}

/// Does the provenance report reject `field` as missing on some bug?
fn missing_field(report: &BugProvenanceReport, field: &str) -> bool {
    report.offenders.iter().any(|offender| {
        offender.field == field && offender.verdict == ProvenanceVerdict::MissingProvenance
    })
}

/// The provenance scenario's one-line report detail.
fn provenance_detail(red: bool, held: bool, report: &BugProvenanceReport) -> String {
    match (red, held) {
        (true, true) => format!(
            "unprovenanced bug rejected ({}, {} absent)",
            FIELD_FOUND_BY, FIELD_ESCAPED_FROM
        ),
        (true, false) => format!(
            "unprovenanced bug NOT caught ({} checked, {} offender(s))",
            report.checked,
            report.offenders.len()
        ),
        (false, true) => "provenanced bug passed (1 checked, 0 offenders)".to_string(),
        (false, false) => format!(
            "provenanced bug rejected ({} checked, {} offender(s))",
            report.checked,
            report.offenders.len()
        ),
    }
}

/// One provenance scenario: `offender` set = red half (both fields named
/// missing on exactly that bug); empty = green half (must pass).
fn provenance_half(fixture: &RepoFixture) -> Half {
    let report = scan_new_bug_provenance("", fixture.export);
    let red = !fixture.offender.is_empty();
    let caught = red
        && report.checked == 1
        && report.offenders.len() == 2
        && report.offenders.iter().all(|o| o.id == fixture.offender)
        && missing_field(&report, FIELD_FOUND_BY)
        && missing_field(&report, FIELD_ESCAPED_FROM);
    let clean = !red && report.checked == 1 && report.offenders.is_empty();
    let held = caught || clean;
    Half {
        label: if red { "red" } else { "green" },
        held,
        detail: provenance_detail(red, held, &report),
    }
}

/// RED provenance export: a created bug with neither provenance field.
const PROV_RED: RepoFixture = RepoFixture {
    name: "red",
    export: concat!(
        r#"{"id":"DDL-egrpb1","title":"unprovenanced bug","status":"open","issue_type":"bug"}"#,
        "\n",
    ),
    offender: "DDL-egrpb1",
};

/// GREEN provenance export: the bug declares `found_by: gate` and
/// `escaped_from: none`.
const PROV_GREEN: RepoFixture = RepoFixture {
    name: "green",
    export: concat!(
        r#"{"id":"DDL-egrpb2","title":"provenanced bug","status":"open","issue_type":"bug","metadata":{"found_by":"gate","escaped_from":"none"}}"#,
        "\n",
    ),
    offender: "",
};

/// `egrp-provenance` (DDL-c0a9.2): the new-bug scan must reject the
/// unprovenanced bug on both fields and accept the provenanced one.
pub struct EgrpProvenanceFixture;

impl SelftestFixture for EgrpProvenanceFixture {
    fn name(&self) -> &'static str {
        "egrp-provenance"
    }

    fn backing_tool(&self) -> &'static str {
        // In-process (this crate) — nothing on PATH to probe.
        "ddl"
    }

    fn tool_present(&self) -> bool {
        true
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(reason) = stage_beads_repo(tmp, &PROV_RED) {
            return harness_unproven(self.name(), reason);
        }
        if let Some(reason) = stage_beads_repo(tmp, &PROV_GREEN) {
            return harness_unproven(self.name(), reason);
        }
        red_green_outcome(
            self.name(),
            &[provenance_half(&PROV_RED), provenance_half(&PROV_GREEN)],
        )
    }
}

/// One commit-citation scenario: a message and the healthy gate's status.
struct CitationScenario {
    label: &'static str,
    msg: &'static str,
    /// The healthy gate's status for `msg` (`fail` / `pass`).
    expected: &'static str,
}

/// RED citation message: a feat commit citing nothing (must FAIL).
const CITE_RED: CitationScenario = CitationScenario {
    label: "red",
    msg: "feat: silent fix\n",
    expected: STATUS_FAIL,
};

/// GREEN citation message: citing the stored id in the subject (PASS).
const CITE_GREEN: CitationScenario = CitationScenario {
    label: "green",
    msg: "feat(DDL-c0a9): wire the citation gate\n",
    expected: STATUS_PASS,
};

/// The tracked beads store: one known id, any status.
const CITE_STORE: &str = r#"{"id":"DDL-c0a9","title":"EGRP epic","status":"open"}"#;

/// The id the citation scenarios are judged against.
const CITE_ID: &str = "DDL-c0a9";

/// Stage the citation store under `dir` — the gate reads the file
/// directly (a missing store fails closed). `Err(reason)` = harness-side
/// failure.
fn stage_citation_store(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir.join(".beads")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(ISSUES_JSONL), CITE_STORE).map_err(|e| e.to_string())
}

/// One citation scenario: the gate must report exactly `expected` with
/// the store provably loaded (one known id) and the citation
/// present/absent as the status demands.
fn citation_half(dir: &Path, scenario: &CitationScenario) -> Half {
    let report = check_commit_citation(dir, scenario.msg);
    let cites_id = report.citations.first().map(String::as_str) == Some(CITE_ID);
    let held = report.status == scenario.expected
        && report.known_id_count == 1
        && if scenario.expected == STATUS_FAIL {
            report.citations.is_empty()
        } else {
            cites_id
        };
    let detail = if held {
        format!(
            "status {} with the store loaded ({} known id(s))",
            report.status, report.known_id_count
        )
    } else {
        format!("status {} ({})", report.status, report.message)
    };
    Half {
        label: scenario.label,
        held,
        detail,
    }
}

/// `egrp-commit-citation` (DDL-c0a9.1): an uncited feat message must be
/// rejected, a message citing the store accepted. No git plumbing.
pub struct EgrpCommitCitationFixture;

impl SelftestFixture for EgrpCommitCitationFixture {
    fn name(&self) -> &'static str {
        "egrp-commit-citation"
    }

    fn backing_tool(&self) -> &'static str {
        // In-process (this crate) — nothing on PATH to probe.
        "ddl"
    }

    fn tool_present(&self) -> bool {
        true
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        let dir = tmp.join("store");
        if let Err(e) = stage_citation_store(&dir) {
            return harness_unproven(self.name(), format!("staging the store failed: {e}"));
        }
        red_green_outcome(
            self.name(),
            &[
                citation_half(&dir, &CITE_RED),
                citation_half(&dir, &CITE_GREEN),
            ],
        )
    }
}
