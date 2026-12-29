//! Scenarios for the root AGENTS.md instruction block (DDL-5e98.2.1):
//! one ddl-managed block merging the former `DDL`, `SESSION-PROTOCOL` and
//! `BEADS-SEMANTICS` blocks, a 4 KB render-time budget with per-section
//! sizes on failure, byte-identical prose outside managed blocks, and
//! idempotent rendering. DDL-5e98.2.3 adds the always-on sources: an
//! `agents-doc` guide's `<!-- always -->` section and, for tools ddl
//! cannot change, registry-owned lines — rendered verbatim under the
//! tool's name in the root block; a tool with neither source keeps its
//! block in the root.
//!
//! DDL-5e98.2.4 adds the block re-homing scenarios (spec § Block
//! Re-homing): identical duplicates collapse into one guide, conflicting
//! duplicates stay in place with every variant listed in
//! `<tool>.conflict.md`, a re-inserted block is re-homed on the next sync,
//! and re-homing leaves the working-tree diff without a commit — fixtures
//! copied from this repository's AGENTS.md/CLAUDE.md shapes.
//!
//! Meter filters: `root_`, `budget_`, `idempotent_`, `always_`, `sources_`,
//! `rehome_`.

use dulce_de_leche::agent_docs::{
    ToolSection, render_ddl_block, render_ddl_block_relocated, render_root_agents_md,
};
use dulce_de_leche::installer::{beads_semantics_block, ensure_agents_block};

/// A root AGENTS.md like the ones ddl's cascade produced until now: owner
/// prose, then the three separate managed blocks, then more owner prose.
fn three_block_fixture() -> String {
    let mut text =
        String::from("# Project\n\n## Behavioral Constraints\n\nNever push without asking.\n\n");
    text.push_str(&dulce_de_leche::agents_block());
    text.push('\n');
    text.push_str(&dulce_de_leche::session_protocol_block());
    text.push('\n');
    text.push_str(&beads_semantics_block());
    text.push('\n');
    text.push_str("## Primary Objective\n\nShip the thing.\n");
    text
}

// ===================== Single block after init =====================

#[test]
fn root_single_block_after_init_replaces_three_blocks() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("AGENTS.md"), three_block_fixture()).unwrap();

    ensure_agents_block(temp.path()).unwrap();

    let agents = std::fs::read_to_string(temp.path().join("AGENTS.md")).unwrap();
    assert_eq!(
        agents.matches(dulce_de_leche::DDL_AGENTS_MARKER).count(),
        1,
        "exactly one ddl-managed block:\n{agents}"
    );
    assert!(
        !agents.contains(dulce_de_leche::SESSION_PROTOCOL_MARKER),
        "SESSION-PROTOCOL block must be gone:\n{agents}"
    );
    assert!(
        !agents.contains("<!-- SESSION-PROTOCOL:END -->"),
        "SESSION-PROTOCOL block must be gone:\n{agents}"
    );
    assert!(
        !agents.contains("<!-- BEADS-SEMANTICS:START -->"),
        "BEADS-SEMANTICS block must be gone:\n{agents}"
    );
    // The merged block carries every former block's content: orientation,
    // beads storage semantics and the session-close ritual verbatim.
    assert!(
        agents.contains("## dulce-de-leche (ddl v"),
        "orientation heading missing:\n{agents}"
    );
    assert!(
        agents.contains("The live bd database is per-machine"),
        "beads storage semantics missing:\n{agents}"
    );
    assert!(
        agents.contains(
            "bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl && git commit"
        ),
        "session-close ritual export line missing verbatim:\n{agents}"
    );
}

// ===================== Budget exceeded =====================

#[test]
fn budget_budget_exceeded_names_sections_and_writes_nothing() {
    let oversized = ToolSection {
        tool: "wai".into(),
        body: "Push, deploy, or release — always get explicit authorization.\n".repeat(100),
    };
    let err = render_ddl_block(
        std::slice::from_ref(&oversized),
        &["bd: read before tracker work".into()],
    )
    .expect_err("render must fail over the 4 KB budget");
    let report = err.to_string();
    assert!(report.contains("4096"), "budget named in report: {report}");
    for section in ["ddl rules", "wai", "index"] {
        assert!(
            report.contains(section),
            "section '{section}' must be named with its size: {report}"
        );
    }

    // Writes nothing: an over-budget render never touches AGENTS.md.
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("AGENTS.md");
    let original = three_block_fixture();
    std::fs::write(&path, &original).unwrap();
    let result = dulce_de_leche::agent_docs::write_root_agents_md(&path, &[oversized], &[]);
    assert!(result.is_err(), "over-budget write must fail");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        original,
        "AGENTS.md must be untouched when the budget is exceeded"
    );
}

// ===================== Prose outside blocks preserved =====================

#[test]
fn root_prose_outside_blocks_preserved() {
    let original = three_block_fixture();
    let rendered = render_root_agents_md(Some(&original), &[], &[]).unwrap();
    assert_eq!(
        dulce_de_leche::agent_docs::prose_outside_blocks(&original),
        dulce_de_leche::agent_docs::prose_outside_blocks(&rendered),
        "prose outside managed blocks must be byte-identical after render"
    );
    assert!(
        rendered.contains("# Project\n\n## Behavioral Constraints\n\nNever push without asking.\n"),
        "opening prose intact:\n{rendered}"
    );
    assert!(
        rendered.contains("## Primary Objective\n\nShip the thing.\n"),
        "trailing prose intact:\n{rendered}"
    );
}

// ===================== Idempotent rendering =====================

#[test]
fn idempotent_second_render_is_byte_identical() {
    let first = render_root_agents_md(Some(&three_block_fixture()), &[], &[]).unwrap();
    let second = render_root_agents_md(Some(&first), &[], &[]).unwrap();
    assert_eq!(first, second, "second render must be byte-identical");

    // And through the init path: re-running changes nothing.
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("AGENTS.md"), three_block_fixture()).unwrap();
    ensure_agents_block(temp.path()).unwrap();
    let after_first = std::fs::read_to_string(temp.path().join("AGENTS.md")).unwrap();
    ensure_agents_block(temp.path()).unwrap();
    let after_second = std::fs::read_to_string(temp.path().join("AGENTS.md")).unwrap();
    assert_eq!(after_first, after_second);
}

// ===================== This repository's block fits the budget =====================

#[test]
fn root_rendered_block_for_this_repo_within_budget() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let repo_agents = std::fs::read_to_string(format!("{manifest}/AGENTS.md"))
        .expect("this repository's AGENTS.md is the fixture");
    let rendered = render_root_agents_md(Some(&repo_agents), &[], &[]).unwrap();
    let start = rendered
        .find(dulce_de_leche::DDL_AGENTS_MARKER)
        .expect("rendered text must hold the ddl block");
    let end = rendered
        .find("<!-- DDL:END -->")
        .expect("ddl block END marker");
    let block = &rendered[start..=end + "<!-- DDL:END -->".len() - 1];
    assert!(
        block.len() <= 4096,
        "rendered ddl block is {} bytes, over the 4096 budget:\n{block}",
        block.len()
    );
}

use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use dulce_de_leche::agent_docs::{
    Guide, GuideSource, index_lines, parse_guide_provenance, read_guides, write_guide,
};

/// The relocated render swaps every legacy `.beads/issues.jsonl` export
/// mention for the `.ddl/beads/` path: the storage-semantics section and
/// bd's registry `always` line must match the relocated tracker state, not
/// just the session-close ritual's export command.
#[test]
fn relocated_render_swaps_beads_export_mentions() {
    let block = render_ddl_block_relocated(&[], &[], true).unwrap();
    assert!(
        block.contains("`.ddl/beads/issues.jsonl` is the committed export"),
        "storage semantics must name the relocated export: {block}"
    );
    assert!(
        !block.contains("`.beads/issues.jsonl` is the committed export"),
        "no legacy export mention may survive: {block}"
    );
    let legacy = render_ddl_block(&[], &[]).unwrap();
    assert!(
        legacy.contains("`.beads/issues.jsonl` is the committed export"),
        "the legacy render keeps the legacy path: {legacy}"
    );
}

/// A fixture `wai` on a scratch PATH that implements the `agents-doc`
/// contract (D2): `agents-doc` prints a markdown guide starting with a
/// `trigger:` line; `--version` prints the resolved version. Returns the
/// scratch bin dir so the test can resolve the tool like the cascade does
/// (environment when present, else PATH).
fn fixture_wai(temp: &std::path::Path, version: &str) -> std::path::PathBuf {
    let bin_dir = temp.join("fixture-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let stub = bin_dir.join("wai");
    let script = format!(
        "#!/bin/sh\n\
         if [ \"$1\" = --version ]; then echo {version}; exit 0; fi\n\
         if [ \"$1\" = agents-doc ]; then\n\
         echo 'trigger: Read when picking the next task or writing a plan.'\n\
         echo ''\n\
         echo '## wai'\n\
         echo 'Never park an item without saying why.'\n\
         exit 0\n\
         fi\n\
         exit 64\n",
        version = version
    );
    std::fs::write(&stub, script).unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin_dir
}

/// Resolve the fixture tool's `agents-doc` output and version the way the
/// cascade does: run `<tool>` from the fixture bin dir first, else PATH.
fn run_agents_doc(bin_dir: &std::path::Path, tool: &str) -> (String, String) {
    let output = Command::new(bin_dir.join(tool))
        .arg("agents-doc")
        .output()
        .expect("fixture tool must run");
    assert!(output.status.success(), "agents-doc must exit 0");
    let version_out = Command::new(bin_dir.join(tool))
        .arg("--version")
        .output()
        .expect("fixture tool must run");
    (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(version_out.stdout).unwrap().trim().into(),
    )
}

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    format!("{:x}", hasher.finalize())
}

// ===================== Stub guide from the tool's own contract =====================

#[test]
fn stub_guide_from_the_tools_own_contract() {
    let temp = tempfile::tempdir().unwrap();
    let bin_dir = fixture_wai(temp.path(), "0.9.3");
    let (output, version) = run_agents_doc(&bin_dir, "wai");

    let guide = Guide::from_agents_doc("wai", &output, &version);
    let path = write_guide(&temp.path().join(".ddl/agents"), &guide).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("`wai agents-doc`") && text.contains("stub"),
        "stub must carry pointer prose naming the command:\n{text}"
    );
    let footer = parse_guide_provenance(&text).expect("provenance footer must parse");
    assert_eq!(footer.tool, "wai");
    assert_eq!(footer.source, GuideSource::AgentsDoc.as_str());
    assert_eq!(footer.version.as_deref(), Some("0.9.3"));
    assert!(
        text.contains("source=agents-doc"),
        "footer must name the source literally:\n{text}"
    );
    assert_eq!(
        footer.sha,
        sha256_hex(output.trim()),
        "footer sha must be the content sha of the FULL agents-doc output"
    );
    assert!(
        !text.contains("Never park an item without saying why."),
        "the full guide content must NOT enter the tree:\n{text}"
    );
    assert!(
        text.contains("trigger: Read when picking the next task or writing a plan."),
        "declared trigger line stays for the index:\n{text}"
    );

    // The stub round-trips: index trigger preserved, pointer body read back.
    let read_back = read_guides(&temp.path().join(".ddl/agents"));
    let round_tripped = read_back.iter().find(|g| g.tool == "wai").unwrap();
    assert_eq!(
        round_tripped.trigger.as_deref(),
        Some("Read when picking the next task or writing a plan.")
    );
    assert!(round_tripped.body.contains("`wai agents-doc`"));
}

// ===================== Captured guide =====================

#[test]
fn captured_guide_from_tool_written_block() {
    let temp = tempfile::tempdir().unwrap();
    let guide = Guide::from_captured(
        "bd",
        "The live bd database is per-machine; never merge stores by hand.",
        Some("0.14.2"),
    );
    let path = write_guide(&temp.path().join(".ddl/agents"), &guide).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    assert!(
        text.contains("never merge stores by hand."),
        "captured guide holds the block content:\n{text}"
    );
    let footer = parse_guide_provenance(&text).expect("provenance footer must parse");
    assert_eq!(footer.source, GuideSource::Captured.as_str());
    assert_eq!(footer.version.as_deref(), Some("0.14.2"));
    assert!(
        text.contains("source=captured"),
        "footer names the source:\n{text}"
    );

    // Version unknown: the footer names the source without a version.
    let unknown = Guide::from_captured("bd", "never merge stores by hand.", None);
    let unknown_path = write_guide(&temp.path().join(".ddl/agents2"), &unknown).unwrap();
    let unknown_text = std::fs::read_to_string(unknown_path).unwrap();
    let unknown_footer = parse_guide_provenance(&unknown_text).unwrap();
    assert_eq!(unknown_footer.source, "captured");
    assert_eq!(unknown_footer.version, None);
}

// ===================== Captured guide keeps full content =====================

#[test]
fn captured_guide_keeps_full_content() {
    let temp = tempfile::tempdir().unwrap();
    let guide = Guide::from_captured(
        "bd",
        "The live bd database is per-machine; never merge stores by hand.",
        Some("0.14.2"),
    );
    let path = write_guide(&temp.path().join(".ddl/agents"), &guide).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    // Byte-identical to the pre-stub renderer: full body, then the
    // provenance footer. No tool subprocess is involved — a captured
    // guide has no live source.
    let body = "The live bd database is per-machine; never merge stores by hand.";
    assert_eq!(
        text,
        format!(
            "{body}\n\n---\n\n<!-- ddl-guide-provenance\ngenerator=ddl agents sync\ntool=bd\n\
             version=0.14.2\nsource=captured\nsha={}\n-->\n",
            sha256_hex(body)
        )
    );
    assert!(text.contains("never merge stores by hand."));
}
// ===================== Index matches guides =====================

#[test]
fn index_matches_guides_present_in_ddl_agents() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join(".ddl/agents");
    let wai = Guide::from_agents_doc(
        "wai",
        "trigger: Read when planning.\n\n## wai\nPlan first.",
        "0.9.3",
    );
    write_guide(&dir, &wai).unwrap();
    let bd = Guide::from_captured("bd", "Live bd database is per-machine.", Some("0.14.2"));
    write_guide(&dir, &bd).unwrap();

    let guides = read_guides(&dir);
    let lines = index_lines(&guides);
    assert_eq!(lines.len(), 2, "index lists exactly the guides present");
    let joined = lines.join("\n");
    assert!(
        joined.contains("wai") && joined.contains(".ddl/agents/wai.md"),
        "{joined}"
    );
    assert!(
        joined.contains("bd") && joined.contains(".ddl/agents/bd.md"),
        "{joined}"
    );
    assert!(
        !joined.contains("openspec"),
        "no guide that does not exist: {joined}"
    );

    // The rendered root block lists exactly those lines.
    let root = render_root_agents_md(Some("# Prose\n"), &[], &lines).unwrap();
    for line in &lines {
        assert!(root.contains(line), "index line in root block: {line}");
    }

    // A guide removed from disk disappears from the index on the next read.
    std::fs::remove_file(dir.join("wai.md")).unwrap();
    let lines_after = index_lines(&read_guides(&dir));
    assert_eq!(lines_after.len(), 1);
    assert!(lines_after[0].contains("bd"));
}

// ===================== Version change refreshes guide =====================

#[test]
fn refresh_guide_when_locked_version_changes() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join(".ddl/agents");
    let old = Guide::from_agents_doc(
        "wai",
        "trigger: Read when planning.\n\n## wai\nPlan first.",
        "0.9.0",
    );
    let path = write_guide(&dir, &old).unwrap();
    let old_text = std::fs::read_to_string(&path).unwrap();

    // Matching locked version: not stale.
    assert!(!dulce_de_leche::agent_docs::guide_is_stale(
        &old_text, "0.9.0"
    ));
    // Locked version changed: stale, the next sync regenerates.
    assert!(dulce_de_leche::agent_docs::guide_is_stale(
        &old_text, "0.9.1"
    ));

    let new = Guide::from_agents_doc(
        "wai",
        "trigger: Read when planning.\n\n## wai\nPlan first.",
        "0.9.1",
    );
    write_guide(&dir, &new).unwrap();
    let new_text = std::fs::read_to_string(&path).unwrap();
    let footer = parse_guide_provenance(&new_text).unwrap();
    assert_eq!(footer.version.as_deref(), Some("0.9.1"));
    assert_ne!(old_text, new_text, "regenerated guide differs");
    assert!(!dulce_de_leche::agent_docs::guide_is_stale(
        &new_text, "0.9.1"
    ));
}

// ===================== Version change refreshes a stub / source upgrade =====================

#[test]
fn refresh_version_change_refreshes_a_stub() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join(".ddl/agents");
    let (old_output, _) = {
        let bin_dir = fixture_wai(temp.path(), "0.9.0");
        run_agents_doc(&bin_dir, "wai")
    };
    let path = write_guide(&dir, &Guide::from_agents_doc("wai", &old_output, "0.9.0")).unwrap();
    let old_text = std::fs::read_to_string(&path).unwrap();
    assert!(dulce_de_leche::agent_docs::guide_is_stale(
        &old_text, "0.9.1"
    ));

    // The next sync runs the tool once for the new version, hashes the
    // output, and writes the stub — full content never enters the tree.
    let new_output = format!("{old_output}\n## New in 0.9.1\nPlan harder.\n");
    let new_text = {
        let path = write_guide(&dir, &Guide::from_agents_doc("wai", &new_output, "0.9.1")).unwrap();
        std::fs::read_to_string(&path).unwrap()
    };
    let footer = parse_guide_provenance(&new_text).unwrap();
    assert_eq!(footer.version.as_deref(), Some("0.9.1"));
    assert_eq!(footer.sha, sha256_hex(new_output.trim()));
    assert!(!new_text.contains("Plan harder."));
    assert!(!dulce_de_leche::agent_docs::guide_is_stale(
        &new_text, "0.9.1"
    ));
}

#[test]
fn refresh_source_upgrade_rewrites_the_guide_as_a_stub() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join(".ddl/agents");
    let captured_text = {
        let path = write_guide(
            &dir,
            &Guide::from_captured("wai", "wai plans and tracks work sessions.", Some("0.9.0")),
        )
        .unwrap();
        std::fs::read_to_string(&path).unwrap()
    };
    assert!(
        captured_text.contains("wai plans and tracks work sessions.")
            && captured_text.contains("source=captured"),
        "pre-upgrade guide is captured full content:\n{captured_text}"
    );

    // The tool newly implements `agents-doc` and its locked version
    // changes: the same path is rewritten as a stub and the full content
    // leaves the tree.
    let (output, version) = {
        let bin_dir = fixture_wai(temp.path(), "0.9.1");
        run_agents_doc(&bin_dir, "wai")
    };
    let path = write_guide(&dir, &Guide::from_agents_doc("wai", &output, &version)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(path, dir.join("wai.md"), "rewritten on the same path");
    assert!(
        text.contains("`wai agents-doc`") && text.contains("source=agents-doc"),
        "upgraded to a stub:\n{text}"
    );
    assert!(
        !text.contains("wai plans and tracks work sessions."),
        "captured full content leaves the tree (retained in git history):\n{text}"
    );
    assert_eq!(
        parse_guide_provenance(&text).unwrap().sha,
        sha256_hex(output.trim())
    );
}

// ===================== Stub currency and removal contract =====================

#[test]
fn status_verdicts_current_stale_missing_captured_not_installed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let bin_dir = fixture_wai(temp.path(), "0.9.3");
    let bin = bin_dir.join("wai");
    let (output, version) = run_agents_doc(&bin_dir, "wai");

    // Missing: no guide file, no run.
    let status = dulce_de_leche::agent_docs::guide_status(root, "wai", Some(&bin)).unwrap();
    assert_eq!(
        status.verdict,
        dulce_de_leche::agent_docs::GuideVerdict::Missing
    );
    assert_eq!(status.version, None);

    // Current: stub stamped with the resolved tool's own hash.
    write_guide(
        &root.join(".ddl/agents"),
        &Guide::from_agents_doc("wai", &output, &version),
    )
    .unwrap();
    let status = dulce_de_leche::agent_docs::guide_status(root, "wai", Some(&bin)).unwrap();
    assert_eq!(
        status.verdict,
        dulce_de_leche::agent_docs::GuideVerdict::Current
    );
    assert_eq!(status.version.as_deref(), Some("0.9.3"));

    // Stale: stamped sha differs from the resolved output's hash.
    let other = format!("{output}\n## Drift\nNew guidance.\n");
    write_guide(
        &root.join(".ddl/agents"),
        &Guide::from_agents_doc("wai", &other, "0.9.3"),
    )
    .unwrap();
    let status = dulce_de_leche::agent_docs::guide_status(root, "wai", Some(&bin)).unwrap();
    assert_eq!(
        status.verdict,
        dulce_de_leche::agent_docs::GuideVerdict::Stale
    );
    assert_eq!(status.version.as_deref(), Some("0.9.3"));

    // Captured: no tool subprocess, the stamped version is reported.
    write_guide(
        &root.join(".ddl/agents"),
        &Guide::from_captured("bd", "Live bd database is per-machine.", Some("0.14.2")),
    )
    .unwrap();
    let status = dulce_de_leche::agent_docs::guide_status(root, "bd", Some(&bin)).unwrap();
    assert_eq!(
        status.verdict,
        dulce_de_leche::agent_docs::GuideVerdict::Captured
    );
    assert_eq!(status.version.as_deref(), Some("0.14.2"));

    // NotInstalled: binary unresolvable — stamped state, never a fix hint
    // requiring the binary.
    let missing_bin = temp.path().join("nope/wai");
    let status = dulce_de_leche::agent_docs::guide_status(root, "wai", Some(&missing_bin)).unwrap();
    assert_eq!(
        status.verdict,
        dulce_de_leche::agent_docs::GuideVerdict::NotInstalled
    );
    assert_eq!(status.version.as_deref(), Some("0.9.3"));
}

#[test]
fn remove_removes_stub_keeps_captured_and_missing() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let dir = root.join(".ddl/agents");

    // Missing: Ok(false), nothing to retain either.
    assert_eq!(
        dulce_de_leche::agent_docs::remove_guide_stub(root, "wai").unwrap(),
        false
    );

    // Captured: retained.
    write_guide(
        &dir,
        &Guide::from_captured("bd", "Live bd database is per-machine.", Some("0.14.2")),
    )
    .unwrap();
    assert_eq!(
        dulce_de_leche::agent_docs::remove_guide_stub(root, "bd").unwrap(),
        false,
        "captured guide is never removed"
    );
    assert!(dir.join("bd.md").exists());

    // Agents-doc stub: deleted.
    write_guide(
        &dir,
        &Guide::from_agents_doc(
            "wai",
            "trigger: Read when planning.\n\n## wai\nPlan.",
            "0.9.3",
        ),
    )
    .unwrap();
    assert_eq!(
        dulce_de_leche::agent_docs::remove_guide_stub(root, "wai").unwrap(),
        true
    );
    assert!(!dir.join("wai.md").exists());
}
// ===================== Trigger source =====================

#[test]
fn index_trigger_source_declared_line_beats_registry_default() {
    let declared = Guide::from_agents_doc(
        "wai",
        "trigger: Read when planning.\n\n## wai\nPlan first.",
        "0.9.3",
    );
    let declared_line = declared.index_line();
    assert!(
        declared_line.contains("Read when planning."),
        "agents-doc trigger wins: {declared_line}"
    );

    let captured = Guide::from_captured("bd", "Live bd database is per-machine.", Some("0.14.2"));
    let captured_line = captured.index_line();
    let default = dulce_de_leche::platform::find_tool("bd")
        .expect("bd in registry")
        .trigger;
    assert!(
        captured_line.contains(default),
        "captured guide uses the registry default trigger:\n{captured_line}\ndefault: {default}"
    );
    assert_ne!(
        captured_line, declared_line,
        "declared and default triggers differ for this fixture"
    );
}

// ===================== Tool always-on lines inline =====================

/// The exact always-on line the spec's scenario names (design D1: ddl
/// never rewrites what a tool says about itself — the section is copied
/// verbatim).
const WAI_ALWAYS_LINE: &str = "Push, deploy, or release — always get explicit authorization";

/// An `agents-doc` output with a `trigger:` line and one `<!-- always -->
/// … <!-- /always -->` section (design D2's contract).
fn wai_agents_doc_with_always() -> String {
    format!(
        "trigger: Read when picking the next task or writing a plan.\n\
         \n\
         ## wai\n\
         \n\
         <!-- always -->\n\
         {WAI_ALWAYS_LINE}\n\
         <!-- /always -->\n\
         \n\
         ## Sessions\n\
         \n\
         Plan every session before running tools.\n"
    )
}

#[test]
fn always_always_section_renders_verbatim_under_tool_name() {
    let guide = Guide::from_agents_doc("wai", &wai_agents_doc_with_always(), "0.13.1");

    // The always section is extracted for the root block...
    let section = dulce_de_leche::agent_docs::always_section("wai", Some(&guide))
        .expect("an agents-doc always section is an always-on source");
    assert_eq!(section.tool, "wai");
    assert_eq!(section.body, WAI_ALWAYS_LINE);

    // ...while the guide itself stays the tool's output verbatim, markers
    // included (ddl never rewrites tool text).
    assert!(
        guide.body.contains(WAI_ALWAYS_LINE),
        "guide body keeps the tool's own text:\n{}",
        guide.body
    );

    // Rendered verbatim under the tool's name in the root block.
    let block = render_ddl_block(std::slice::from_ref(&section), &[]).unwrap();
    let heading = format!("## wai\n\n{WAI_ALWAYS_LINE}");
    assert!(
        block.contains(&heading),
        "always-on line must sit verbatim under the tool heading:\n{block}"
    );

    // And the section survives the guide's round-trip through disk, so a
    // later sync re-renders it from the written guide.
    let temp = tempfile::tempdir().unwrap();
    write_guide(&temp.path().join(".ddl/agents"), &guide).unwrap();
    let read_back = read_guides(&temp.path().join(".ddl/agents"));
    let round_tripped = read_back.iter().find(|g| g.tool == "wai").unwrap();
    let section = dulce_de_leche::agent_docs::always_section("wai", Some(round_tripped))
        .expect("always section survives the round-trip");
    assert_eq!(section.body, WAI_ALWAYS_LINE);
}

// ===================== Always-on sources =====================

#[test]
fn sources_external_tool_with_registry_lines() {
    // WHEN root AGENTS.md holds a BEGIN BEADS INTEGRATION block (bd is
    // external — ddl cannot change it, the registry owns its lines).
    let mut root = String::from("# Repo\n\n");
    root.push_str(
        "<!-- BEADS:START -->\n\
         <!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:ca08a54f -->\n\
         bd is the tracker. `bd ready` lists available work.\n\
         <!-- END BEADS INTEGRATION -->\n\
         <!-- BEADS:END -->\n\n",
    );
    root.push_str("## Owner prose\n\nKeep this.\n");

    // bd implements no agents-doc, so its always-on lines come from the
    // registry (spec § Always-On Sources).
    let bd = dulce_de_leche::platform::find_tool("bd").expect("bd in registry");
    assert!(
        !bd.always.trim().is_empty(),
        "the registry owns bd's always-on lines"
    );
    let section = dulce_de_leche::agent_docs::always_section("bd", None).expect("registry source");

    // THEN the block moves to .ddl/agents/bd.md as the captured guide...
    let temp = tempfile::tempdir().unwrap();
    let agents_dir = temp.path().join(".ddl/agents");
    let block_start = root.find("<!-- BEGIN BEADS INTEGRATION").unwrap();
    let block_end = root.find("<!-- END BEADS INTEGRATION").unwrap();
    let body = root[block_start..block_end]
        .split_once("-->\n")
        .expect("block body")
        .1;
    write_guide(
        &agents_dir,
        &Guide::from_captured("bd", body, Some("0.14.2")),
    )
    .unwrap();
    assert!(agents_dir.join("bd.md").exists(), "guide written");

    // ...and the root block carries ddl's registry-owned bd lines.
    let index = index_lines(&read_guides(&agents_dir));
    let stripped = dulce_de_leche::agent_docs::remove_block_spans(
        &root,
        "<!-- BEADS:START -->",
        "<!-- BEADS:END -->",
    );
    let rendered =
        render_root_agents_md(Some(&stripped), std::slice::from_ref(&section), &index).unwrap();
    assert!(
        !rendered.contains("BEGIN BEADS INTEGRATION"),
        "the foreign block is re-homed out of the root:\n{rendered}"
    );
    assert!(
        rendered.contains("## bd\n\n") && rendered.contains(bd.always.trim()),
        "registry-owned bd lines under the tool heading:\n{rendered}"
    );
    assert!(
        rendered.contains("the live bd database is per-machine"),
        "tracker storage semantics among bd's registry lines:\n{rendered}"
    );
    assert!(
        rendered.contains("bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl"),
        "session-close export among bd's registry lines:\n{rendered}"
    );
    assert!(
        rendered.contains(".ddl/agents/bd.md"),
        "the guide is indexed:\n{rendered}"
    );
    assert!(
        rendered.contains("## Owner prose\n\nKeep this."),
        "owner prose intact:\n{rendered}"
    );
}

mod common;

/// The bd block shape from this repository's AGENTS.md history (DDL-5e98.2.4
/// fixtures): a `BEADS:START` wrapper around bd's own `BEGIN BEADS
/// INTEGRATION` marker pair, tracker rules inside.
fn wrapped_beads_block(hash: &str) -> String {
    format!(
        "<!-- BEADS:START -->\n\
         <!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:{hash} -->\n\
         \n\
         ## Beads Issue Tracker\n\
         \n\
         This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.\n\
         \n\
         ### Rules\n\
         \n\
         - Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists\n\
         - Run `bd prime` for detailed command reference and session close protocol\n\
         - Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files\n\
         \n\
         <!-- END BEADS INTEGRATION -->\n\
         <!-- BEADS:END -->\n"
    )
}

/// bd's bare block shape (no `BEADS:START` wrapper) from the same history
/// (hash 7510c1e2): the outermost marker pair IS the bd marker pair.
fn bare_beads_block(hash: &str) -> String {
    format!(
        "<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:{hash} -->\n\
         \n\
         ### Beads\n\
         \n\
         bd stores issues in the per-machine database; `.beads/issues.jsonl` is the committed export.\n\
         <!-- END BEADS INTEGRATION -->\n"
    )
}

/// The dont block shape from this repository's AGENTS.md, including its
/// genesis provenance footer (generator, version, source, sha).
fn dont_block() -> String {
    "<!-- DONT:START -->\n\
     <!-- dont: managed block -->\n\
     See .dont/ for grounded-claim workflow.\n\
     \n\
     <!-- provenance: generator=pretender version=0.12.3 source=DONT sha=62570e95 -->\n\
     <!-- DONT:END -->\n"
        .to_string()
}

/// The podras block shape from this repository's AGENTS.md: podras has
/// neither an agents-doc always section nor registry lines, so its block
/// must stay in the root.
fn podras_block() -> String {
    "<!-- PODRAS:START -->\n\
     ## Brief\n\
     \n\
     Never silently change focus or unpark an item\n\
     <!-- PODRAS:END -->\n"
        .to_string()
}

/// The wai block shape from this repository's AGENTS.md, where the block
/// content starts on the SAME line as the START marker.
fn wai_block() -> String {
    "<!-- WAI:START --># Workflow Tools\n\
     wai plans and tracks work sessions.\n\
     <!-- WAI:END -->\n"
        .to_string()
}

/// A root AGENTS.md copied from this repository's real multi-block shape:
/// owner prose, the wrapped bd block (twice — the duplicate this repo
/// carried), the dont/podras/wai foreign blocks, then more prose and the
/// duplicate at the end.
fn duplicate_beads_fixture() -> String {
    let mut text =
        String::from("# Project\n\n## Behavioral Constraints\n\nNever push without asking.\n\n");
    text.push_str(&wrapped_beads_block("ca08a54f"));
    text.push('\n');
    text.push_str(&dont_block());
    text.push('\n');
    text.push_str(&podras_block());
    text.push('\n');
    text.push_str(&wai_block());
    text.push('\n');
    text.push_str("## Primary Objective\n\nShip the thing.\n\n");
    text.push_str(&wrapped_beads_block("ca08a54f"));
    text
}

#[test]
fn rehome_duplicate_identical_blocks_collapse_into_one_guide() {
    // Same determinism pin as distinct_blocks_of_one_tool_never_conflict.
    dulce_de_leche::agent_docs::disable_live_agentsdoc_for_test();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("AGENTS.md"), duplicate_beads_fixture()).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(
        report.rehomed.iter().any(|t| t == "bd"),
        "bd re-homed: {report:?}"
    );
    assert!(
        !report.rehomed.iter().any(|t| t == "podras"),
        "podras has no always-on source, its block stays: {report:?}"
    );

    let agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(
        !agents.contains("BEADS:START"),
        "both identical copies are removed from the root:\n{agents}"
    );
    assert!(
        !agents.contains("BEGIN BEADS INTEGRATION"),
        "no bd marker survives:\n{agents}"
    );
    assert_eq!(
        agents.matches("## Primary Objective").count(),
        1,
        "owner prose intact:\n{agents}"
    );

    let guide = std::fs::read_to_string(root.join(".ddl/agents/bd.md")).unwrap();
    assert!(
        guide.contains("Use `bd` for ALL task tracking"),
        "one copy becomes the bd guide:\n{guide}"
    );
    assert!(
        !guide.contains("BEGIN BEADS INTEGRATION") && !guide.contains("BEADS:START"),
        "the unit's own markers are not guide content:\n{guide}"
    );
    assert!(
        guide.contains("source=captured"),
        "captured footer:\n{guide}"
    );

    assert!(
        agents.contains("## bd\n\n- Tracker storage"),
        "registry-owned bd lines under the tool heading:\n{agents}"
    );

    // Tools without an always-on source keep their blocks byte-identical
    // in the root, captured into guides and indexed.
    for (marker, body) in [
        ("<!-- DONT:START -->", dont_block()),
        ("<!-- PODRAS:START -->", podras_block()),
        ("<!-- WAI:START --># Workflow Tools", wai_block()),
    ] {
        assert!(
            agents.contains(marker),
            "{marker} stays in the root:\n{agents}"
        );
        assert!(
            agents.contains(body.trim_end()),
            "kept block byte-identical:\n{}",
            body
        );
    }
    let dont_guide = std::fs::read_to_string(root.join(".ddl/agents/dont.md")).unwrap();
    assert!(
        dont_guide.contains("See .dont/ for grounded-claim workflow."),
        "captured copy of the staying block:\n{dont_guide}"
    );
    assert!(
        dont_guide.contains("version=0.12.3"),
        "the tool version that wrote the block is captured when known:\n{dont_guide}"
    );
    let wai_guide = std::fs::read_to_string(root.join(".ddl/agents/wai.md")).unwrap();
    assert!(
        wai_guide.contains("# Workflow Tools\nwai plans and tracks work sessions."),
        "content on the START marker line is part of the block:\n{wai_guide}"
    );
    assert!(root.join(".ddl/agents/podras.md").exists());
    for tool in ["bd", "dont", "podras", "wai"] {
        assert!(
            agents.contains(&format!(".ddl/agents/{tool}.md")),
            "index lists the guide: {tool}"
        );
    }
    assert_eq!(
        agents.matches(".ddl/agents/").count(),
        4,
        "index lists exactly the guides present:\n{agents}"
    );

    // Second run produces no diff (fixture idempotency).
    let before = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    let second = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(!second.changed(), "second sync changes nothing: {second:?}");
    assert_eq!(
        std::fs::read_to_string(root.join("AGENTS.md")).unwrap(),
        before,
        "second run must be byte-identical"
    );
}

/// A tool may legitimately ship several distinct managed blocks (wai's
/// main + `WAI:REFLECT:REF`): their bodies differ by design, so the
/// identical-check applies per marker name — no conflict is reported, and
/// the duplicate copies in CLAUDE.md are removed while both AGENTS.md
/// blocks stay.
#[test]
fn distinct_blocks_of_one_tool_never_conflict() {
    // The capture path under test requires the tool's `agents-doc`
    // contract to be unreachable; disable the live lookup so the test
    // stays deterministic on machines with the fleet installed.
    dulce_de_leche::agent_docs::disable_live_agentsdoc_for_test();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut agents = String::from("# Repo\n\n");
    agents.push_str(
        "<!-- WAI:START --># Workflow Tools\n\nmain block body\n\n\
         <!-- provenance: generator=wai version=0.13.0 source=WAI sha=a -->\n\
         <!-- WAI:END -->\n\n",
    );
    agents.push_str(
        "<!-- WAI:REFLECT:REF:START -->\n## Accumulated Project Patterns\n\n\
         reflect body\n\n\
         <!-- provenance: generator=wai version=0.13.0 source=WAI:REFLECT:REF sha=b -->\n\
         <!-- WAI:REFLECT:REF:END -->\n\n",
    );
    std::fs::write(root.join("AGENTS.md"), &agents).unwrap();
    let mut claude = String::from("## Claude notes\n\n");
    claude.push_str(
        "<!-- WAI:START --># Workflow Tools\n\nmain block body\n\n\
         <!-- provenance: generator=wai version=0.13.0 source=WAI sha=a -->\n\
         <!-- WAI:END -->\n\n",
    );
    claude.push_str(
        "<!-- WAI:REFLECT:REF:START -->\n## Accumulated Project Patterns\n\n\
         reflect body\n\n\
         <!-- provenance: generator=wai version=0.13.0 source=WAI:REFLECT:REF sha=b -->\n\
         <!-- WAI:REFLECT:REF:END -->\n\n",
    );
    std::fs::write(root.join("CLAUDE.md"), &claude).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(
        report.conflicted.is_empty(),
        "distinct blocks of one tool never conflict: {report:?}"
    );
    assert!(
        !root.join(".ddl/agents/wai.conflict.md").exists(),
        "no conflict file for distinct blocks"
    );

    let agents_after = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(
        agents_after.contains("main block body") && agents_after.contains("reflect body"),
        "both AGENTS.md blocks stay:\n{agents_after}"
    );
    // CLAUDE.md keeps its copies: the D5 import reduction strips managed
    // blocks only when the whole file is subsumed by AGENTS.md, and this
    // fixture's unique prose blocks the reduction. Identical duplicates
    // never warn.
    let claude_after = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(
        claude_after.contains("WAI:START") && claude_after.contains("Claude notes"),
        "CLAUDE.md copies and prose untouched:\n{claude_after}"
    );
}

fn rehome_conflicting_duplicates_stay_in_place_with_variants_listed() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut agents = String::from("# Repo\n\n");
    agents.push_str(&wrapped_beads_block("ca08a54f"));
    agents.push_str("\n## Owner prose\n\nKeep this.\n");
    std::fs::write(root.join("AGENTS.md"), &agents).unwrap();
    let mut claude = String::from("## Claude notes\n\n");
    claude.push_str(&bare_beads_block("7510c1e2"));
    claude.push_str("\nHarness-specific notes stay.\n");
    std::fs::write(root.join("CLAUDE.md"), &claude).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(
        report.conflicted.iter().any(|t| t == "bd"),
        "conflicting variants are recorded: {report:?}"
    );
    assert!(
        report.rehomed.is_empty(),
        "nothing is re-homed while variants differ: {report:?}"
    );

    let agents_after = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    let claude_after = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert!(
        agents_after.contains("hash:ca08a54f"),
        "the wrapped copy stays in place:\n{agents_after}"
    );
    assert!(
        claude_after.contains("hash:7510c1e2"),
        "the bare copy stays in place:\n{claude_after}"
    );
    assert!(
        claude_after.contains("Harness-specific notes stay."),
        "CLAUDE.md prose untouched:\n{claude_after}"
    );

    let conflict = std::fs::read_to_string(root.join(".ddl/agents/bd.conflict.md")).unwrap();
    assert!(
        conflict.contains("AGENTS.md:3"),
        "file:line label:\n{conflict}"
    );
    assert!(conflict.contains("CLAUDE.md:3"), ":\n{conflict}");
    assert!(
        conflict.contains("Use `bd` for ALL task tracking"),
        "every variant is listed:\n{conflict}"
    );
    assert!(
        conflict.contains("bd stores issues in the per-machine database"),
        ":\n{conflict}"
    );

    assert!(
        !root.join(".ddl/agents/bd.md").exists(),
        "no guide while the conflict stands"
    );
    assert!(
        !agents_after.contains("## bd\n"),
        "no bd section while its block stays in the root:\n{agents_after}"
    );
    assert!(
        !agents_after.contains(".ddl/agents/bd.md"),
        "no index entry for a guide that does not exist:\n{agents_after}"
    );
}

#[test]
fn rehome_tool_re_inserts_its_block_is_rehomed_on_next_sync() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("AGENTS.md"), "# Repo\n\nOwner prose.\n").unwrap();
    dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(!root.join(".ddl/agents/bd.md").exists());

    // The tool's init re-inserts its block into the root; the next sync
    // re-homes it (self-healing, design D3).
    let mut agents = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    agents.push('\n');
    agents.push_str(&wrapped_beads_block("ca08a54f"));
    std::fs::write(root.join("AGENTS.md"), &agents).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(
        report.rehomed.iter().any(|t| t == "bd"),
        "re-inserted block re-homed: {report:?}"
    );
    let after = std::fs::read_to_string(root.join("AGENTS.md")).unwrap();
    assert!(
        !after.contains("BEGIN BEADS INTEGRATION"),
        "block gone from the root:\n{after}"
    );
    assert!(
        after.contains("## bd\n\n- Tracker storage"),
        "registry lines rendered:\n{after}"
    );
    assert!(root.join(".ddl/agents/bd.md").exists(), "guide written");
}

#[test]
fn rehome_re_homing_leaves_no_commit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let git = |args: &[&str]| {
        let mut cmd = std::process::Command::new("git");
        cmd.args(args)
            .current_dir(root)
            .env("GIT_CONFIG_GLOBAL", common::hermetic_global_config());
        cmd
    };
    assert!(git(&["init"]).status().unwrap().success());
    std::fs::write(root.join("AGENTS.md"), duplicate_beads_fixture()).unwrap();
    assert!(git(&["add", "-f", "AGENTS.md"]).status().unwrap().success());
    assert!(
        git(&[
            "-c",
            "user.email=ddl@example.test",
            "-c",
            "user.name=ddl test",
            "commit",
            "--no-verify",
            "-q",
            "-m",
            "fixture"
        ])
        .status()
        .unwrap()
        .success()
    );
    let head_before = {
        let out = git(&["rev-parse", "HEAD"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    dulce_de_leche::agent_docs::sync_agents(root).unwrap();

    let head_after = {
        let out = git(&["rev-parse", "HEAD"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    assert_eq!(head_before, head_after, "sync must not create a commit");
    let log = {
        let out = git(&["log", "--oneline"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    assert_eq!(log.lines().count(), 1, "exactly the fixture commit: {log}");
    let status = {
        let out = git(&["status", "--porcelain"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    assert!(
        status.contains(" M AGENTS.md"),
        "the changes stay in the working tree for review: {status:?}"
    );
}

// ===================== CLAUDE.md becomes an @AGENTS.md import =====================

/// A CLAUDE.md made only of managed blocks, copied from this repository's
/// shape (the same bd and dont blocks AGENTS.md carries).
fn blocks_only_claude_fixture() -> String {
    let mut text = String::new();
    text.push_str(&wrapped_beads_block("ca08a54f"));
    text.push('\n');
    text.push_str(&dont_block());
    text
}

#[test]
fn claude_md_reduced_to_import() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("AGENTS.md"), duplicate_beads_fixture()).unwrap();
    std::fs::write(root.join("CLAUDE.md"), blocks_only_claude_fixture()).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    let claude = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert_eq!(claude, "@AGENTS.md\n", "reduced to the one-line import");
    assert!(
        report.claude_reduced,
        "report names the reduction: {report:?}"
    );
    assert!(
        report.modified.iter().any(|f| f == "CLAUDE.md"),
        "modified files list CLAUDE.md: {report:?}"
    );

    // Idempotent: a second run changes nothing further.
    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    assert!(
        !report.claude_reduced,
        "already an import, no further change: {report:?}"
    );
    assert!(
        !report.modified.iter().any(|f| f == "CLAUDE.md"),
        "CLAUDE.md untouched on the second run: {report:?}"
    );
    let claude = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert_eq!(claude, "@AGENTS.md\n");
}

#[test]
fn claude_unique_prose_protected() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::write(root.join("AGENTS.md"), duplicate_beads_fixture()).unwrap();
    let mut claude = blocks_only_claude_fixture();
    claude.push_str("\n## Claude-Only Notes\n\n- DON'T push directly to main\n");
    std::fs::write(root.join("CLAUDE.md"), &claude).unwrap();

    let report = dulce_de_leche::agent_docs::sync_agents(root).unwrap();
    let after = std::fs::read_to_string(root.join("CLAUDE.md")).unwrap();
    assert_eq!(after, claude, "CLAUDE.md is left unchanged");
    assert!(
        !report.claude_reduced,
        "unique prose blocks the reduction: {report:?}"
    );
    assert!(
        report
            .unique_prose_headings
            .iter()
            .any(|h| h.contains("Claude-Only Notes")),
        "the differing section heading is reported: {report:?}"
    );
}

#[test]
fn sources_owned_tool_without_agents_doc_keeps_block_in_root() {
    // WHEN podras does not implement agents-doc and its PODRAS block
    // carries an always-on rule, it has NEITHER source: no agents-doc
    // always section (captured guides have none) and no registry lines.
    let podras = dulce_de_leche::platform::find_tool("podras").expect("podras in registry");
    assert!(
        podras.always.trim().is_empty(),
        "podras owns no registry always lines — it must declare them itself"
    );

    let mut root = String::from("# Repo\n\n");
    root.push_str(
        "<!-- PODRAS:START -->\n\
         ## Brief\n\
         \n\
         Never silently change focus or unpark an item\n\
         <!-- PODRAS:END -->\n\n",
    );
    root.push_str("## Owner prose\n\nKeep this.\n");

    // The block is captured into the guide...
    let temp = tempfile::tempdir().unwrap();
    let agents_dir = temp.path().join(".ddl/agents");
    let start = root.find("<!-- PODRAS:START -->").unwrap();
    let end = root.find("<!-- PODRAS:END -->").unwrap();
    let body = root[start..end].split_once("-->\n").expect("block body").1;
    write_guide(&agents_dir, &Guide::from_captured("podras", body, None)).unwrap();

    // ...but there is no always-on section to render.
    let captured = read_guides(&agents_dir);
    let podras_guide = captured.iter().find(|g| g.tool == "podras").unwrap();
    assert!(
        dulce_de_leche::agent_docs::always_section("podras", Some(podras_guide)).is_none(),
        "a tool with neither source renders no root section"
    );

    // THEN the sync leaves the PODRAS block in root AGENTS.md unchanged,
    // and the captured copy is listed in the index.
    let index = index_lines(&captured);
    let rendered = render_root_agents_md(Some(&root), &[], &index).unwrap();
    let span = &root[start..=end + "<!-- PODRAS:END -->".len() - 1];
    assert!(
        rendered.contains(span),
        "PODRAS block stays in the root byte-identical:\n{rendered}"
    );
    assert!(
        rendered.contains("Never silently change focus or unpark an item"),
        "the always-on rule stays visible in the root:\n{rendered}"
    );
    assert!(
        rendered.contains(".ddl/agents/podras.md"),
        "the captured guide is listed in the index:\n{rendered}"
    );
}
