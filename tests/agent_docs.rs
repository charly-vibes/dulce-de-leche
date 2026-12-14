//! Scenarios for the root AGENTS.md instruction block (DDL-5e98.2.1):
//! one ddl-managed block merging the former `DDL`, `SESSION-PROTOCOL` and
//! `BEADS-SEMANTICS` blocks, a 4 KB render-time budget with per-section
//! sizes on failure, byte-identical prose outside managed blocks, and
//! idempotent rendering.
//!
//! Meter filters: `root_`, `budget_`, `idempotent_`.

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
