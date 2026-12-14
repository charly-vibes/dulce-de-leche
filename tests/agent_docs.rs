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
//! Meter filters: `root_`, `budget_`, `idempotent_`, `always_`, `sources_`.

use dulce_de_leche::agent_docs::{ToolSection, render_ddl_block, render_root_agents_md};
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

// ===================== Guide from the tool's own contract =====================

#[test]
fn guide_from_the_tools_own_contract_via_path_fixture() {
    let temp = tempfile::tempdir().unwrap();
    let bin_dir = fixture_wai(temp.path(), "0.9.3");
    let (output, version) = run_agents_doc(&bin_dir, "wai");

    let guide = Guide::from_agents_doc("wai", &output, &version);
    let path = write_guide(&temp.path().join(".ddl/agents"), &guide).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("Never park an item without saying why."),
        "guide must hold the agents-doc body:\n{text}"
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
        sha256_hex(guide_body_of(&text)),
        "footer sha must be the content sha"
    );
    assert!(
        text.contains("trigger: Read when picking the next task or writing a plan."),
        "declared trigger line stays in the guide:\n{text}"
    );
}

/// Body of a written guide: everything before the provenance footer,
/// trimmed — the text the footer's sha covers.
fn guide_body_of(text: &str) -> &str {
    let end = text
        .find(dulce_de_leche::agent_docs::GUIDE_FOOTER_SEPARATOR)
        .expect("footer separator present");
    text[..end].trim_end()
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
