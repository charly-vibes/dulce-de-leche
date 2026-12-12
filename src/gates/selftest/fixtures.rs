//! Built-in selftest fixtures: one known-bad repo state per managed
//! pre-commit gate.
//!
//! Each fixture materialises its state inside the harness's scratch dir,
//! invokes the gate's real command from PATH exactly as the managed
//! lefthook block does (`DEFAULT_AH_CHECK`, `DEFAULT_PRETENDER_GATE`,
//! `DEFAULT_SPK_LINT`, and the rendered brief-drift script), and classifies
//! the completed run with [`super::gate_outcome`].

use std::path::Path;

use super::egrp::{EgrpCloseEvidenceFixture, EgrpCommitCitationFixture, EgrpProvenanceFixture};
use super::{
    FixtureOutcome, SelftestFixture, gate_outcome, git_command, harness_unproven, spawn_captured,
};

/// Minimal `.espectacular/config.toml` for the ah fixture.
///
/// Carries the fields `ah check` requires before it will look at contracts
/// at all (probe order: `tool_version`, `[paths]`, non-empty `[runners]`).
const AH_CHECK_CONFIG: &str = r#"tool_version = "0.13.0"

[paths]
specs = "openspec/specs"
changes = "openspec/changes"

[runners]
sh = ["sh", "-c"]
"#;

/// A deployed contract with no matching scenario in the spec tree.
///
/// The gate's correspondence invariant (`orphan-toml` finding) must catch
/// it and exit non-zero.
const AH_ORPHAN_CONTRACT: &str = r#"id = "orphan-scenario"
description = ""
archetype = "PF"
status = "active"
superseded_by = ""
authored_with = "0.13.0"
"#;

/// `ah check` fixture: an orphan sidecar contract.
pub struct AhCheckFixture;

impl SelftestFixture for AhCheckFixture {
    fn name(&self) -> &'static str {
        "ah-check"
    }

    fn backing_tool(&self) -> &'static str {
        "ah"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("ah").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_orphan_contract(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "ah", &["check"], &[]);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "`ah check`", res, caught)
    }
}

/// Write the orphan-contract fixture into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_orphan_contract(tmp: &Path) -> Option<String> {
    let contracts = tmp.join(".espectacular/lorem");
    if let Err(e) = std::fs::create_dir_all(&contracts) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(tmp.join(".espectacular/config.toml"), AH_CHECK_CONFIG) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(contracts.join("orphan-scenario.toml"), AH_ORPHAN_CONTRACT) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// `pretender` fixture: a staged complexity bomb.
///
/// A staged python file whose `tangled` function blows every default
/// structural threshold (30 branches → cyclomatic 31, function_lines 64) —
/// the complexity gate must fail it. Pretender's report cache is
/// redirected into the scratch dir (`XDG_CACHE_HOME`) so the run never
/// writes the user's cache.
pub struct PretenderFixture;

impl SelftestFixture for PretenderFixture {
    fn name(&self) -> &'static str {
        "pretender"
    }

    fn backing_tool(&self) -> &'static str {
        "pretender"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("pretender").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_complexity_fixture(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let cache = tmp.join(".cache").to_string_lossy().into_owned();
        let res = spawn_captured(
            tmp,
            "pretender",
            &["check", "--staged", "--mode", "gate"],
            &[("XDG_CACHE_HOME", cache)],
        );
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(
            self.name(),
            "`pretender check --staged --mode gate`",
            res,
            caught,
        )
    }
}

/// Stage the violating python file in a fresh scratch repo.
///
/// `--staged` reads the index, so no commit — and no git identity — is
/// needed. `Some(reason)` reports a harness-side failure.
fn stage_complexity_fixture(tmp: &Path) -> Option<String> {
    if let Err(e) = std::fs::write(tmp.join("complex.py"), tangled_python()) {
        return Some(format!("scratch fixture: {e}"));
    }
    for (label, args) in [
        ("git init", vec!["init", "-q"]),
        ("git add", vec!["add", "complex.py"]),
    ] {
        let out = git_command(tmp, &args).output().ok()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().next().unwrap_or("<no stderr>");
            return Some(format!("{label} failed ({line}); fixture not staged"));
        }
    }
    None
}

/// A python function far past every default structural threshold.
///
/// 30 sequential branches: cyclomatic 31, function_lines 64 — even a
/// loosened default keeps violating.
fn tangled_python() -> String {
    let mut py = String::from("def tangled(x):\n    y = x\n");
    for i in 0..30 {
        py.push_str(&format!("    if x > {i}:\n        y += {i}\n"));
    }
    py.push_str("    return y\n");
    py
}

/// `spk lint` fixture: a spec whose intent statement carries no imperative
/// `SHALL` — the EARS-syntax invariant (`linter.ears_syntax`) must flag it.
///
/// Exit 2 means "no spec files linted", which the managed command
/// explicitly tolerates (`|| test $? -eq 2`); only a finding-carrying
/// exit 1 counts as catching the fixture.
pub struct SpkLintFixture;

/// Known-bad spec: an intent statement without the imperative `SHALL`.
const SPK_BAD_SPEC: &str = r#"---
id: lorem
kind: intent
statement: "The lorem module sings, more or less."
---

# lorem Specification

## Purpose
Known-bad spec for the ddl gates selftest: the intent statement carries no
imperative `SHALL`, so `spk lint` must flag linter.ears_syntax.

## Requirements
### Requirement: Lorem sings
The lorem module sings on demand.

#### Scenario: Sing
- **WHEN** the lorem module is asked to sing
- **THEN** it sings
"#;

impl SelftestFixture for SpkLintFixture {
    fn name(&self) -> &'static str {
        "spk-lint"
    }

    fn backing_tool(&self) -> &'static str {
        "spk"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("spk").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_bad_spec(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let res = spawn_captured(tmp, "spk", &["lint", "openspec/specs"], &[]);
        let caught = res.as_ref().is_ok_and(|o| o.status.code() == Some(1));
        gate_outcome(self.name(), "`spk lint openspec/specs`", res, caught)
    }
}

/// Write the known-bad spec into the scratch dir.
///
/// `Some(reason)` reports a harness-side failure.
fn stage_bad_spec(tmp: &Path) -> Option<String> {
    let spec_dir = tmp.join("openspec/specs/lorem");
    if let Err(e) = std::fs::create_dir_all(&spec_dir) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(spec_dir.join("spec.md"), SPK_BAD_SPEC) {
        return Some(format!("scratch fixture: {e}"));
    }
    None
}

/// `brief-drift` fixture: tracked (staged) renders no fresh podras render
/// would produce — the drift gate must catch them.
///
/// The gate script is ddl-internal (`render_brief_drift_command`, the
/// exact command armed in the managed pre-commit block) and needs podras
/// AND jq.
pub struct BriefDriftFixture;

/// Committed-shape render whose content predates any real render.
const STALE_BRIEF_MD: &str = "# BRIEF\n\nSTALE CONTENT no podras render would produce\n";

const STALE_BRIEF_JSON: &str = r#"{"generated_at":"2020-01-01T00:00:00Z","cli_version":"9.9.9","data":{"as_of":"2020-01-01"}}"#;

impl SelftestFixture for BriefDriftFixture {
    fn name(&self) -> &'static str {
        "brief-drift"
    }

    fn backing_tool(&self) -> &'static str {
        "podras"
    }

    fn tool_present(&self) -> bool {
        crate::diagnostics::which("podras").is_some() && crate::diagnostics::which("jq").is_some()
    }

    fn run(&self, tmp: &Path) -> FixtureOutcome {
        if let Some(fail) = stage_stale_renders(tmp) {
            return harness_unproven(self.name(), fail);
        }
        let script = crate::gates::render_brief_drift_command();
        let res = spawn_captured(tmp, "sh", &["-c", &script], &[]);
        let caught = res.as_ref().is_ok_and(|o| !o.status.success());
        gate_outcome(self.name(), "the brief-drift gate script", res, caught)
    }
}

/// Stage the stale renders in a fresh scratch repo.
///
/// Tracked-but-uncommitted is enough: the gate probes `git ls-files`
/// (index) and regenerates into a temp dir of its own.
/// `Some(reason)` reports a harness-side failure.
fn stage_stale_renders(tmp: &Path) -> Option<String> {
    if let Err(e) = std::fs::write(tmp.join("BRIEF.md"), STALE_BRIEF_MD) {
        return Some(format!("scratch fixture: {e}"));
    }
    if let Err(e) = std::fs::write(tmp.join("BRIEF.json"), STALE_BRIEF_JSON) {
        return Some(format!("scratch fixture: {e}"));
    }
    for (label, args) in [
        ("git init", vec!["init", "-q"]),
        ("git add", vec!["add", "BRIEF.md", "BRIEF.json"]),
    ] {
        let out = git_command(tmp, &args).output().ok()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().next().unwrap_or("<no stderr>");
            return Some(format!("{label} failed ({line}); renders not staged"));
        }
    }
    // The gate's not-tracked branch exits 0 silently, so verify the index
    // really carries both renders: a healthy gate must never be blamed for
    // a fixture that failed to arm itself.
    let tracked = git_command(tmp, &["ls-files", "BRIEF.md", "BRIEF.json"])
        .output()
        .ok()?;
    let names = String::from_utf8_lossy(&tracked.stdout);
    (!names.contains("BRIEF.md") || !names.contains("BRIEF.json"))
        .then(|| format!("renders not tracked after add: {names:?}"))
}

/// The built-in fixture list: the managed pre-commit gates (DDL-c0a9.4)
/// plus the EGRP gate families (DDL-c0a9.14, defined in `egrp.rs`).
///
/// Extension point: implement [`SelftestFixture`], add a `Box::new(...)`
/// entry, done — the harness (scratch dir, verdict rule, cache) is shared.
/// Runner canaries keep their own registry alongside, in canaries.rs; the
/// `ddl.repo.gate-fixtures` doctor check (DDL-c0a9.14) walks this registry
/// through [`builtin_fixture`].
///
/// The DDL-c0a9.4 fixtures invoke the sibling binary from PATH exactly as
/// the managed lefthook block does (`DEFAULT_AH_CHECK`,
/// `DEFAULT_PRETENDER_GATE`, `DEFAULT_SPK_LINT`, and the rendered
/// brief-drift script); the DDL-c0a9.14 EGRP fixtures call the in-process
/// gate functions (see `egrp.rs`).
pub fn builtin_fixtures() -> Vec<Box<dyn SelftestFixture>> {
    vec![
        Box::new(AhCheckFixture),
        Box::new(PretenderFixture),
        Box::new(SpkLintFixture),
        Box::new(BriefDriftFixture),
        Box::new(EgrpCloseEvidenceFixture),
        Box::new(EgrpProvenanceFixture),
        Box::new(EgrpCommitCitationFixture),
    ]
}

/// One built-in fixture by gate name (`ah-check`, `pretender`, `spk-lint`,
/// `brief-drift`, `egrp-close-evidence`, `egrp-provenance`,
/// `egrp-commit-citation`); `None` for unknown names.
pub fn builtin_fixture(name: &str) -> Option<Box<dyn SelftestFixture>> {
    builtin_fixtures().into_iter().find(|f| f.name() == name)
}
