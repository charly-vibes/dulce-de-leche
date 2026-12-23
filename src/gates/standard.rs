//! Fleet-standard gate (`ddl gates standard`, DDL-khio).
//!
//! Purpose: make docs/standardization.md enforceable. `ddl doctor
//! --strict` cannot be armed as a gate: it mixes committed gaps with
//! machine-local state and offers no way to carry known debt, so every
//! repo fails it and no hook runs it.
//!
//! Responsibilities:
//! - [`StandardFile`]: the committed acceptances (`.ddl/standard.toml`),
//!   one per known gap, each with a reason and an expiry date
//! - [`judge`]: the ratchet. A gap nobody accepted, an acceptance past its
//!   date, and an acceptance for a gap that no longer exists all fail
//! - [`adopt`]: accept today's gaps so a repo with debt can arm the gate
//!   now and block new gaps from the first run
//!
//! Rationale: acceptance is per check id, not per finding text — finding
//! texts carry counts and versions that change without the gap changing.
//! The cost: a second defect under an already accepted check stays
//! hidden until the acceptance expires, which is why expiry is mandatory
//! and capped at [`MAX_ACCEPT_DAYS`].

use std::path::Path;

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::diagnostics::DiagnosticItem;
use crate::error::{DdlError, Result};

/// The committed acceptances, relative to the repo root. Its presence
/// arms the managed pre-push entry.
pub const STANDARD_FILE: &str = ".ddl/standard.toml";

/// The managed pre-push command for an enrolled repo.
pub const DEFAULT_STANDARD: &str = "ddl gates standard";

/// Furthest an acceptance may run from today.
pub const MAX_ACCEPT_DAYS: u64 = 180;

/// Default lifetime of an acceptance written by `--adopt`.
pub const DEFAULT_ACCEPT_DAYS: u64 = 90;

const FILE_HEADER: &str = "\
# Accepted gaps against the fleet standard (`ddl gates standard`).
# A gap not listed here fails the gate; so does an entry past `until` or
# one whose gap is fixed. Delete entries as you fix them.
";

/// One accepted gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Acceptance {
    /// Doctor check id, e.g. `ddl.repo.license`.
    pub check: String,
    pub reason: String,
    /// Last day the acceptance holds (`YYYY-MM-DD`).
    pub until: NaiveDate,
}

/// `.ddl/standard.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandardFile {
    #[serde(default)]
    pub accept: Vec<Acceptance>,
}

impl StandardFile {
    /// `None` when the repo is not enrolled. A malformed file is an error,
    /// never an empty acceptance list.
    pub fn read(repo_root: &Path) -> Result<Option<Self>> {
        let text = match std::fs::read_to_string(repo_root.join(STANDARD_FILE)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        toml::from_str(&text)
            .map(Some)
            .map_err(|e| DdlError::Other(format!("{STANDARD_FILE}: {e}")))
    }

    pub fn write(&self, repo_root: &Path) -> Result<()> {
        let body = toml::to_string(self).map_err(|e| DdlError::Other(e.to_string()))?;
        std::fs::create_dir_all(repo_root.join(".ddl"))?;
        std::fs::write(
            repo_root.join(STANDARD_FILE),
            format!("{FILE_HEADER}\n{body}"),
        )?;
        Ok(())
    }
}

/// Why one check fails the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProblemKind {
    /// A gap nobody accepted.
    Gap,
    /// The gap is accepted, but the date has passed.
    Expired,
    /// The entry accepts a gap that does not exist (any more).
    Stale,
    /// The entry has no reason, or runs past [`MAX_ACCEPT_DAYS`].
    Invalid,
}

/// One reason the gate fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub kind: ProblemKind,
    pub check: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// The verdict on one repo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct StandardReport {
    pub problems: Vec<Problem>,
    /// Gaps carried by a valid acceptance.
    pub accepted: Vec<Acceptance>,
}

/// Judge `gaps` (the failing checks) against `accepts` as of `today`.
pub fn judge(gaps: &[DiagnosticItem], accepts: &[Acceptance], today: NaiveDate) -> StandardReport {
    let mut report = StandardReport::default();
    for gap in gaps {
        let problem = |kind, detail| Problem {
            kind,
            check: gap.check.clone(),
            detail,
            fix: gap.fix.clone(),
        };
        match accepts.iter().find(|a| a.check == gap.check) {
            None => report
                .problems
                .push(problem(ProblemKind::Gap, gap.detail.clone())),
            Some(a) if a.until < today => report.problems.push(problem(
                ProblemKind::Expired,
                format!("accepted until {}: {}", a.until, gap.detail),
            )),
            Some(a) => match invalid(a, today) {
                Some(why) => report.problems.push(problem(ProblemKind::Invalid, why)),
                None => report.accepted.push(a.clone()),
            },
        }
    }
    for a in accepts {
        if !gaps.iter().any(|gap| gap.check == a.check) {
            report.problems.push(Problem {
                kind: ProblemKind::Stale,
                check: a.check.clone(),
                detail: "accepted, but the check passes".to_string(),
                fix: Some(format!("delete the entry from {STANDARD_FILE}")),
            });
        }
    }
    report
}

/// Why an unexpired acceptance does not count, if it does not.
fn invalid(a: &Acceptance, today: NaiveDate) -> Option<String> {
    if a.reason.trim().is_empty() {
        return Some("acceptance has no reason".to_string());
    }
    (a.until > today + Days::new(MAX_ACCEPT_DAYS)).then(|| {
        format!(
            "acceptance runs to {}, more than {MAX_ACCEPT_DAYS} days out",
            a.until
        )
    })
}

/// The file that makes `gaps` pass as of `today`: valid entries keep their
/// own reason and date, every other gap gets `reason` until `until`, and
/// entries without a gap are dropped.
pub fn adopt(
    gaps: &[DiagnosticItem],
    accepts: &[Acceptance],
    reason: &str,
    until: NaiveDate,
    today: NaiveDate,
) -> StandardFile {
    let mut accept = judge(gaps, accepts, today).accepted;
    for gap in gaps {
        if !accept.iter().any(|a| a.check == gap.check) {
            accept.push(Acceptance {
                check: gap.check.clone(),
                reason: reason.to_string(),
                until,
            });
        }
    }
    accept.sort_by(|a, b| a.check.cmp(&b.check));
    StandardFile { accept }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn gap(check: &str) -> DiagnosticItem {
        DiagnosticItem {
            tool: "ddl".into(),
            check: check.into(),
            level: "warn".into(),
            detail: "missing".into(),
            fix: None,
            cadence: None,
        }
    }

    fn accept(check: &str, reason: &str, until: &str) -> Acceptance {
        Acceptance {
            check: check.into(),
            reason: reason.into(),
            until: day(until),
        }
    }

    fn kinds(report: &StandardReport) -> Vec<ProblemKind> {
        report.problems.iter().map(|p| p.kind).collect()
    }

    #[test]
    fn the_ratchet_fails_new_expired_stale_and_invalid_entries() {
        let today = day("2026-06-10");
        let cases = [
            (accept("other", "why", "2026-07-01"), ProblemKind::Gap),
            (accept("a", "why", "2026-06-09"), ProblemKind::Expired),
            (accept("a", " ", "2026-07-01"), ProblemKind::Invalid),
            (accept("a", "why", "2099-01-01"), ProblemKind::Invalid),
        ];
        for (entry, want) in cases {
            let got = judge(&[gap("a")], std::slice::from_ref(&entry), today);
            assert_eq!(kinds(&got)[0], want, "{entry:?}");
        }
        let last_day = judge(&[gap("a")], &[accept("a", "why", "2026-06-10")], today);
        assert_eq!(kinds(&last_day), [], "the until day itself still counts");
        let fixed = judge(&[], &[accept("a", "why", "2026-07-01")], today);
        assert_eq!(kinds(&fixed), [ProblemKind::Stale]);
    }

    #[test]
    fn adopt_keeps_valid_entries_renews_expired_and_drops_fixed() {
        let today = day("2026-06-10");
        let file = adopt(
            &[gap("new"), gap("kept"), gap("old")],
            &[
                accept("kept", "mine", "2026-07-01"),
                accept("old", "past", "2026-01-01"),
                accept("fixed", "gone", "2026-07-01"),
            ],
            "baseline",
            day("2026-09-01"),
            today,
        );
        assert_eq!(
            file.accept,
            [
                accept("kept", "mine", "2026-07-01"),
                accept("new", "baseline", "2026-09-01"),
                accept("old", "baseline", "2026-09-01"),
            ]
        );
        let gaps = [gap("new"), gap("kept"), gap("old")];
        assert!(judge(&gaps, &file.accept, today).problems.is_empty());
    }
}
