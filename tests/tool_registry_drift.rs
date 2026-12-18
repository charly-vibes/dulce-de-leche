//! Drift detection between the tool registry and the documentation.
//!
//! Fails when `MANAGED_TOOLS`, `EMBEDDED_COMPATIBILITY`, the legacy config
//! mappings, or README.md's managed-tools block disagree — and, since
//! DDL-5e98.3.2, when the registry's relocation data does not state every
//! tool's status (design D3) or `LEGACY_CONFIGS` stops matching the data
//! derived from it.
//!
//! Added after vampiro v0.4.0 shipped without being added to the registry —
//! the registry, docs, and ecosystem had drifted apart silently.
//!
//! Meter filters: `relocation_`.

use dulce_de_leche::dot_ddl::legacy_configs;
use dulce_de_leche::manifest::EMBEDDED_COMPATIBILITY;
use dulce_de_leche::platform::MANAGED_TOOLS;

const README: &str = include_str!("../README.md");
const ECOSYSTEM_MAP: &str = include_str!("../docs/ecosystem-map.md");

/// Tools that are install-only (no legacy config to migrate).
const INSTALL_ONLY: &[&str] = &[
    "bd",
    "openspec",
    "incitaciones",
    "turu",
    "wild",
    "bajan",
    "sad",
    "podras",
    "kaya",
    "heaven",
    "signo",
];

fn registry_names() -> Vec<&'static str> {
    MANAGED_TOOLS.iter().map(|t| t.name).collect()
}

#[test]
fn readme_managed_tools_block_matches_registry() {
    let start = README
        .find("<!-- MANAGED-TOOLS:START -->")
        .expect("README.md must contain MANAGED-TOOLS markers — see tests/tool_registry_drift.rs");
    let end = README
        .find("<!-- MANAGED-TOOLS:END -->")
        .expect("README.md must contain MANAGED-TOOLS markers — see tests/tool_registry_drift.rs");
    let block = &README[start..end];

    let line = block
        .lines()
        .find(|l| l.starts_with("Managed tools ("))
        .expect("managed tools line missing from README block");
    let (count, _rest) = line
        .strip_prefix("Managed tools (")
        .and_then(|l| l.split_once(')'))
        .expect("malformed managed tools line");
    let count: usize = count.parse().expect("managed tools count not a number");
    assert_eq!(
        count,
        MANAGED_TOOLS.len(),
        "README tool count drifts from MANAGED_TOOLS"
    );
}

#[test]
fn embedded_compatibility_covers_registry_exactly() {
    let matrix: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(EMBEDDED_COMPATIBILITY)
            .expect("EMBEDDED_COMPATIBILITY must be valid JSON");
    for name in registry_names() {
        assert!(
            matrix.contains_key(name),
            "tool `{name}` missing from EMBEDDED_COMPATIBILITY"
        );
    }
    assert_eq!(
        matrix.len(),
        MANAGED_TOOLS.len(),
        "EMBEDDED_COMPATIBILITY has entries not in MANAGED_TOOLS"
    );
}

#[test]
fn every_tool_except_install_only_has_legacy_config() {
    for name in registry_names() {
        let has_entry = legacy_configs().iter().any(|(n, _)| *n == name);
        if INSTALL_ONLY.contains(&name) {
            assert!(
                !has_entry,
                "`{name}` is install-only but has a legacy config mapping"
            );
        } else {
            assert!(
                has_entry,
                "tool `{name}` lacks a legacy config mapping in dot_ddl.rs"
            );
        }
    }
}

#[test]
fn ecosystem_map_mentions_every_tool() {
    for name in registry_names() {
        assert!(
            ECOSYSTEM_MAP.contains(name),
            "tool `{name}` missing from docs/ecosystem-map.md"
        );
    }
}

// ── Book troubleshooting page (DDL-2rn) ───────────────────────────────

/// docs/src/troubleshooting.md's "Tool not found" section lists the tools a
/// user can `ddl install`. It drifted (funkalization + wild missing) without
/// any test noticing — the README block and ecosystem-map were guarded, this
/// page was not. Like the ecosystem map, it must mention every registry tool.
const BOOK_TROUBLESHOOTING: &str = include_str!("../docs/src/troubleshooting.md");

#[test]
fn book_troubleshooting_mentions_every_tool() {
    for name in registry_names() {
        assert!(
            BOOK_TROUBLESHOOTING.contains(name),
            "tool `{name}` missing from docs/src/troubleshooting.md — the book's \
             tool list drifts from the registry; add it to the 'Tool not found' \
             section"
        );
    }
}

// ── Capability matrix (DDL-91a) ───────────────────────────────────────

/// docs/capability-matrix.md is generated, not hand-written. The committed
/// file must exactly match what the catalog module renders from the
/// registry — hand edits fail here until regenerated.
#[test]
fn capability_matrix_matches_generation() {
    let committed = include_str!("../docs/capability-matrix.md");
    let generated = dulce_de_leche::catalog::render_capability_matrix();
    assert_eq!(
        committed, generated,
        "docs/capability-matrix.md is out of sync with the registry — \
         regenerate it (see the catalog module) instead of hand-editing"
    );
}

// ── Registry partition (DDL-3i4) ──────────────────────────────────────

/// The draft partition from the usage census (family-evaluation §5), as
/// recorded in DDL-3i4. Category surfacing and future enforcement build on
/// this; changing the partition is a deliberate product decision, so the
/// expected mapping is locked here.
const EXPECTED_CATEGORY: &[(&str, &str)] = &[
    ("wai", "core"),
    ("testaruda", "core"),
    ("turu", "recommended"),
    ("dont", "recommended"),
    ("ah", "recommended"),
    ("pretender", "extension"),
    ("sad", "extension"),
    ("vampiro", "extension"),
    ("incitaciones", "extension"),
    ("bd", "extension"),
    ("openspec", "extension"),
    ("specodelic", "extension"),
    ("funkalization", "extension"),
    ("wild", "extension"),
    ("bajan", "extension"),
    ("podras", "extension"),
    ("kaya", "extension"),
    ("heaven", "extension"),
    ("signo", "extension"),
];

#[test]
fn registry_partition_matches_census_draft() {
    assert_eq!(
        EXPECTED_CATEGORY.len(),
        MANAGED_TOOLS.len(),
        "partition table must cover every MANAGED_TOOLS entry"
    );
    for (name, category) in EXPECTED_CATEGORY {
        let tool = MANAGED_TOOLS
            .iter()
            .find(|t| t.name == *name)
            .unwrap_or_else(|| panic!("tool `{name}` in partition table not in registry"));
        assert_eq!(
            tool.category.as_str(),
            *category,
            "tool `{name}` category drifts from the census draft partition"
        );
    }
}

#[test]
fn every_tool_has_valid_maturity() {
    // §5 vocabulary: stable | beta | experimental | sunset (DDL-57e).
    const VALID: &[&str] = &["stable", "beta", "experimental", "sunset"];
    for tool in MANAGED_TOOLS {
        assert!(
            VALID.contains(&tool.maturity.as_str()),
            "tool `{}` has invalid maturity `{}`",
            tool.name,
            tool.maturity.as_str()
        );
    }
}

#[test]
fn maturity_matches_ratified_assignments() {
    // DDL-57e ratification: stable = frozen-API cores; beta = core works,
    // used in anger by ≥1 ecosystem tool; experimental = exploratory.
    let ratified: &[(&str, &str)] = &[
        ("wai", "stable"),
        ("dont", "beta"),
        ("ah", "beta"),
        ("pretender", "beta"),
        ("sad", "experimental"),
        ("testaruda", "stable"),
        ("vampiro", "beta"),
        ("bd", "stable"),
        ("openspec", "beta"),
        ("incitaciones", "experimental"),
        ("turu", "beta"),
        ("specodelic", "experimental"),
        ("funkalization", "experimental"),
        ("wild", "experimental"),
        ("bajan", "experimental"),
        ("podras", "experimental"),
        ("kaya", "experimental"),
        ("heaven", "experimental"),
        ("signo", "experimental"),
    ];
    assert_eq!(
        ratified.len(),
        MANAGED_TOOLS.len(),
        "ratified map must cover the whole registry"
    );
    for (name, maturity) in ratified {
        let tool = MANAGED_TOOLS
            .iter()
            .find(|t| t.name == *name)
            .unwrap_or_else(|| panic!("tool `{name}` not in registry"));
        assert_eq!(
            tool.maturity.as_str(),
            *maturity,
            "tool `{name}` maturity drifts from the DDL-57e ratification"
        );
    }
}

#[test]
fn readme_category_blocks_match_registry() {
    let start = README
        .find("<!-- MANAGED-TOOLS:START -->")
        .expect("README.md must contain MANAGED-TOOLS markers");
    let end = README
        .find("<!-- MANAGED-TOOLS:END -->")
        .expect("README.md must contain MANAGED-TOOLS markers");
    let block = &README[start..end];

    let mut seen: Vec<&str> = Vec::new();
    for (heading, category) in [
        ("Core", "core"),
        ("Recommended", "recommended"),
        ("Extension", "extension"),
    ] {
        let prefix = format!("- {heading} (");
        let line = block
            .lines()
            .find(|l| l.starts_with(&prefix))
            .unwrap_or_else(|| panic!("README block missing `{heading}` category line"));
        let (count, list) = line[prefix.len()..]
            .split_once("): ")
            .unwrap_or_else(|| panic!("malformed `{heading}` category line"));
        let count: usize = count.parse().expect("category count not a number");
        let listed: Vec<&str> = list
            .trim_end_matches('.')
            .split(", ")
            .map(|s| s.trim())
            .collect();
        assert_eq!(
            listed.len(),
            count,
            "`{heading}` count does not match listed names"
        );
        for name in &listed {
            let tool = MANAGED_TOOLS
                .iter()
                .find(|t| t.name == *name)
                .unwrap_or_else(|| panic!("README lists `{name}` which is not in the registry"));
            assert_eq!(
                tool.category.as_str(),
                category,
                "README lists `{name}` under {heading} but registry says {}",
                tool.category.as_str()
            );
        }
        seen.extend(listed);
    }

    seen.sort();
    let mut expected = registry_names();
    expected.sort();
    assert_eq!(
        seen, expected,
        "README category blocks drift from MANAGED_TOOLS"
    );
}

/// DDL-6zn.8: binary-vs-crate confusion (ah vs espectacular) caused a real
/// CI exit-127 (cargo install espectacular@0.9.2 has no `ah` binary), and
/// 'ddl' vs 'dulce-de-leche' 404'd `gh repo view charly-vibes/ddl` twice.
/// Every tool whose crate name differs from its binary must appear with
/// BOTH spellings in the alias documentation (README + book commands page).
#[test]
fn docs_document_binary_crate_alias_pairs() {
    const COMMANDS: &str = include_str!("../docs/src/commands.md");

    let mismatched: Vec<(&str, &str)> = MANAGED_TOOLS
        .iter()
        .filter(|t| !t.crate_name.is_empty() && t.crate_name != t.name)
        .map(|t| (t.name, t.crate_name))
        .collect();
    assert!(
        mismatched.contains(&("ah", "espectacular")),
        "the ah⇄espectacular pair must exist in the registry for this test"
    );

    for (doc_name, doc_src) in [("README.md", README), ("docs/src/commands.md", COMMANDS)] {
        for (name, crate_name) in &mismatched {
            assert!(
                doc_src.contains(name) && doc_src.contains(crate_name),
                "{doc_name} must document the binary/crate alias pair {name}⇄{crate_name}"
            );
        }
        // The most-confused name of all is ddl itself: the canonical repo
        // path must be stated so agents stop guessing charly-vibes/ddl.
        assert!(
            doc_src.contains("charly-vibes/dulce-de-leche"),
            "{doc_name} must state ddl's canonical repository"
        );
    }
}

// ── Guide trigger defaults (DDL-5e98.2.2) ─────────────────────────────

/// Every registry tool needs a default read-when trigger for its guide
/// index line: captured guides (tools without `agents-doc`) fall back to
/// it (spec § Guide Index / Trigger source). An empty trigger would emit a
/// blank index line that no drift test noticed.
#[test]
fn every_tool_has_default_guide_trigger() {
    for tool in MANAGED_TOOLS {
        assert!(
            !tool.trigger.trim().is_empty(),
            "tool `{}` lacks a default guide trigger — captured guides need \
             a registry-owned read-when line",
            tool.name
        );
        assert!(
            tool.trigger.starts_with("Read "),
            "tool `{}` default trigger should be a read-when line: `{}`",
            tool.name,
            tool.trigger
        );
    }
}

// ── Relocation registry data (DDL-5e98.3.2, design D3) ───────────────

/// Every registry tool states its relocation status (DDL-5e98.3.2): bd
/// and dont are env-only through their env vars; openspec is marked
/// non-relocatable in the registry (its root directory is human-read
/// content), and lefthook — a gates tool without a registry row — in the
/// const beside it. Floors are semver.
#[test]
fn relocation_registry_states_every_tool() {
    use dulce_de_leche::platform::{NON_RELOCATABLE_TOOLS, Relocation};

    let bd = MANAGED_TOOLS.iter().find(|t| t.name == "bd").unwrap();
    assert_eq!(
        bd.relocation,
        Relocation::EnvOnly {
            dir: "beads",
            env_var: "BEADS_DIR",
            legacy: None
        },
        "bd relocates only through the shim-injected BEADS_DIR; its tracked \
         .beads/ store is phase-2 state, not a phase-1 config"
    );
    let dont = MANAGED_TOOLS.iter().find(|t| t.name == "dont").unwrap();
    assert_eq!(
        dont.relocation,
        Relocation::EnvOnly {
            dir: "dont",
            env_var: "DONT_DIR",
            legacy: Some(".dont")
        },
        "dont relocates only through the shim-injected DONT_DIR"
    );
    let openspec = MANAGED_TOOLS.iter().find(|t| t.name == "openspec").unwrap();
    assert!(
        matches!(openspec.relocation, Relocation::NonRelocatable(_)),
        "openspec/ is human-read content — the registry marks it non-relocatable"
    );
    assert!(
        NON_RELOCATABLE_TOOLS.iter().any(|(n, _)| *n == "lefthook"),
        "lefthook.yml is searched at a fixed root location — the registry \
         marks lefthook non-relocatable with a reason"
    );
    for tool in MANAGED_TOOLS {
        if let Relocation::At { floor, .. } = tool.relocation {
            semver::Version::parse(floor).unwrap_or_else(|e| {
                panic!("tool `{}` floor `{floor}` is not semver: {e}", tool.name)
            });
        }
    }
}

/// The phase-1 migration list is DERIVED from the registry's relocation
/// data (design D3) — one source of truth, unchanged mapping: the 8
/// tools phase-1 always handled. bd's tracked `.beads/` store stays out
/// (phase-2 relocation state, not a phase-1 config).
#[test]
fn legacy_configs_derived_from_relocation_data() {
    let expected: &[(&str, &str)] = &[
        ("wai", ".wai"),
        ("dont", ".dont"),
        ("ah", ".espectacular"),
        ("pretender", ".pretender.toml"),
        ("testaruda", ".testaruda"),
        ("vampiro", ".vampiro"),
        ("specodelic", ".specs"),
        ("funkalization", ".funkalization"),
    ];
    let derived = legacy_configs();
    assert_eq!(
        derived, expected,
        "LEGACY_CONFIGS must stay the derived phase-1 mapping"
    );
    for (name, path) in &derived {
        let tool = MANAGED_TOOLS.iter().find(|t| t.name == *name).unwrap();
        assert_eq!(
            tool.relocation.legacy(),
            Some(*path),
            "tool `{name}` derived legacy path must come from its relocation data"
        );
    }
}

/// Spec dot-ddl § Directory Layout / Per-tool subdirectory.
#[test]
fn relocation_per_tool_subdirectory() {
    use dulce_de_leche::platform::Relocation;

    // WHEN a tool is installed via `ddl install <tool>` and its locked
    // version meets the tool's relocation floor, THEN the system creates
    // the corresponding real directory `.ddl/<tool>/` — env-only tools
    // meet any floor through the shim, even at an ancient locked version.
    for (name, dir, env_var) in [("bd", "beads", "BEADS_DIR"), ("dont", "dont", "DONT_DIR")] {
        let tool = MANAGED_TOOLS.iter().find(|t| t.name == name).unwrap();
        let Relocation::EnvOnly {
            dir: declared,
            env_var: var,
            ..
        } = tool.relocation
        else {
            panic!("`{name}` must be env-only");
        };
        assert_eq!((declared, var), (dir, env_var));
        assert_eq!(
            tool.relocation_dir("0.0.1"),
            Some(dir),
            "`{name}` relocates at any locked version through the shim"
        );
    }

    // Floored tools relocate exactly at their floor — the first release
    // that resolves `.ddl/<dir>/` natively — into a real directory named
    // after the tool, never a dot-prefixed legacy path or a symlink.
    for tool in MANAGED_TOOLS {
        if let Relocation::At { dir, floor, .. } = tool.relocation {
            assert_eq!(
                tool.relocation_dir(floor),
                Some(dir),
                "tool `{}` relocates at its own floor `{floor}`",
                tool.name
            );
            assert!(
                !dir.starts_with('.'),
                "`.ddl/{dir}/` must be named after the tool without a dot (design D2)"
            );
        }
    }

    // AND the registry directs creation at the `.ddl/` path only: for
    // every floored tool the decision is the `.ddl/<dir>/` name, never
    // the tool's legacy root path — legacy paths are migration-detection
    // data, never a creation target.
    for tool in MANAGED_TOOLS {
        if let Relocation::At { dir, .. } = tool.relocation {
            assert_ne!(
                Some(dir),
                tool.relocation.legacy(),
                "tool `{}`: the .ddl directory is never the legacy root path",
                tool.name
            );
        }
    }
}

/// Spec dot-ddl § Directory Layout / Tool below its relocation floor.
#[test]
fn relocation_tool_below_floor() {
    use dulce_de_leche::platform::Relocation;

    // WHEN a tool is installed whose locked version is below its
    // relocation floor, THEN the tool keeps using its legacy root path
    // AND no `.ddl/<tool>/` directory is created for it. No managed
    // release resolves `.ddl/<dir>/` natively yet, so every floored tool
    // is below its floor today.
    for tool in MANAGED_TOOLS {
        if let Relocation::At { floor, .. } = tool.relocation {
            assert_eq!(
                tool.relocation_dir("0.0.1"),
                None,
                "tool `{}` below its floor `{floor}` must keep its legacy root path",
                tool.name
            );
            assert!(
                tool.relocation.legacy().is_some(),
                "tool `{}` keeps a legacy root path while below its floor",
                tool.name
            );
        }
    }

    // Non-relocatable tools never relocate, at any version.
    let openspec = MANAGED_TOOLS.iter().find(|t| t.name == "openspec").unwrap();
    assert_eq!(openspec.relocation_dir("999.0.0"), None);
    // Env-only tools have no floor to fall below.
    let bd = MANAGED_TOOLS.iter().find(|t| t.name == "bd").unwrap();
    assert_eq!(bd.relocation_dir("0.0.1"), Some("beads"));
}
