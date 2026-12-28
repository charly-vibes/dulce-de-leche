//! `ddl init` enforcement phase (dulce-de-leche#154): `--gates` sets up
//! architecture *enforcement*, not just the harness — pretender gate mode,
//! the canonical `[[boundaries]]` table, the `features/`/`core/` layout,
//! enforcement-current pins, and the wai-way next steps.
//!
//! Posture mirrors the rest of init: idempotent, advisory (never aborts the
//! run), and append-only toward user files — an unparseable `pretender.toml`
//! is left untouched with a named warning (the testaruda#111 clobber class;
//! init must never silently rewrite what it cannot read).

use super::*;

/// Minimum versions carrying enforcement features: pretender 0.15.0
/// (`[[boundaries]]` + gate participation), testaruda 0.5.12 (fail-closed
/// zero-inventory). Pins older than these make the wiring decorative —
/// the gate would run binaries that cannot enforce the rule.
const PRETENDER_ENFORCEMENT_MIN: &str = "0.15.0";
const TESTARUDA_ENFORCEMENT_MIN: &str = "0.5.12";

/// The canonical boundary table, verbatim as the design chat's example:
/// features may not import each other; anything may use core.
const CANONICAL_BOUNDARIES: &str = "\
# Architecture boundaries (crystal/fluid): features may not import each
# other; anything may use core. Enforced by pretender gate mode.
[[boundaries]]
from = \"src/features/*\"
may_use = [\"src/core/**\"]
";

/// Apply the enforcement phase to `repo_root`, returning the human-readable
/// step lines (empty under `--json`).
fn apply_enforcement(repo_root: &std::path::Path, args: &crate::cli::Args) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    let pretender_toml = repo_root.join("pretender.toml");
    if !pretender_toml.exists() {
        // Not a gate-stack repo (pretender not selected / not yet inited):
        // nothing to enforce on; `ddl.repo.gates` covers wiring debt.
        return Ok(lines);
    }
    let content = std::fs::read_to_string(&pretender_toml).map_err(DdlError::Io)?;
    if toml::from_str::<toml::Value>(&content).is_err() {
        lines.push(
            "⚠ pretender.toml is malformed — left untouched; fix it and rerun \
             `ddl init --gates` (enforcement step skipped, nothing clobbered)"
                .to_string(),
        );
        emit(&lines, args);
        return Ok(lines);
    }

    // 1. Gate mode: enforcement-by-default for gated repos (tiered needs an
    //    advisory lease; the design intent for new projects is strict from
    //    commit one).
    let mode_now = parsed_mode(&content);
    if mode_now.as_deref() == Some("gate") {
        lines.push("✓ pretender.toml: gate mode already set".into());
    } else {
        let updated = set_gate_mode(&content);
        std::fs::write(&pretender_toml, &updated).map_err(DdlError::Io)?;
        lines.push(format!(
            "✓ pretender.toml: check.mode {} → \"gate\"",
            mode_now
                .map(|m| format!("\"{m}\""))
                .unwrap_or_else(|| "absent".into())
        ));
    }

    // 2. The canonical [[boundaries]] table — the crystal/fluid rule. Text
    //    append preserves every byte the user wrote above it.
    let reread = std::fs::read_to_string(&pretender_toml).map_err(DdlError::Io)?;
    if reread.contains("[[boundaries]]") {
        lines.push("✓ pretender.toml: [[boundaries]] already declared".into());
    } else {
        let mut updated = reread;
        if !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push('\n');
        updated.push_str(CANONICAL_BOUNDARIES);
        std::fs::write(&pretender_toml, &updated).map_err(DdlError::Io)?;
        lines.push(
            "✓ pretender.toml: [[boundaries]] added (features ↛ features; everything may use core)"
                .into(),
        );
    }

    // 3. The layout the boundary table addresses: the folder is the
    //    solidity signal (fluid features/, crystal core/).
    let mut scaffolded = Vec::new();
    for dir in ["src/features", "src/core"] {
        let path = repo_root.join(dir);
        if !path.exists() {
            std::fs::create_dir_all(&path).map_err(DdlError::Io)?;
            std::fs::write(path.join(".gitkeep"), "").map_err(DdlError::Io)?;
            scaffolded.push(dir.to_string());
        }
    }
    lines.push(if scaffolded.is_empty() {
        "✓ src/features/ + src/core/ already present".into()
    } else {
        format!("✓ scaffolded {}", scaffolded.join(", "))
    });

    // 4. Pins: enforcement features need the minimum published versions.
    lines.extend(bump_enforcement_pins(repo_root, args)?);

    emit(&lines, args);
    Ok(lines)
}

fn emit(lines: &[String], args: &crate::cli::Args) {
    if args.is_json() {
        return;
    }
    for line in lines {
        println!("  {line}");
    }
    if lines.iter().any(|l| l.starts_with("✓ pretender.toml")) {
        println!("  → Architecture enforcement next steps (the wai way):");
        println!(
            "      1. Spec first: openspec/ — one-sentence intent + 2-3 examples + one \"not now\" (zero examples = failure)."
        );
        println!("      2. Decisions: `wai add research` / `wai add design` as you explore.");
        println!(
            "      3. Work: `bd ready` claims the next ticket; the gate stays red until it is green."
        );
    }
}

/// The `check.mode` value, if the config declares one. Owned, because the
/// parsed `toml::Value` is a temporary.
fn parsed_mode(content: &str) -> Option<String> {
    toml::from_str::<toml::Value>(content)
        .ok()?
        .get("check")?
        .get("mode")?
        .as_str()
        .map(str::to_owned)
}

/// Rewrite `check.mode` to `"gate"` with a surgical text edit so comments
/// and unrelated tables survive byte-for-byte.
fn set_gate_mode(content: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_check = false;
    let mut replaced = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_check = trimmed == "[check]";
            out.push(line.to_string());
            continue;
        }
        if in_check && !replaced && trimmed.starts_with("mode") {
            out.push("mode = \"gate\"".into());
            replaced = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !replaced {
        // No mode line inside [check] (or no [check] at all): insert under
        // the [check] header, or append a new [check] section.
        if let Some(pos) = out.iter().position(|l| l.trim() == "[check]") {
            out.insert(pos + 1, "mode = \"gate\"".into());
        } else {
            if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push("[check]".into());
            out.push("mode = \"gate\"".into());
        }
    }
    let mut joined = out.join("\n");
    if content.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

/// Bump `versions.ddl.toml` pins that predate the enforcement minimums.
/// Line-surgical: the trailing `# …` rationale comments survive.
fn bump_enforcement_pins(
    repo_root: &std::path::Path,
    args: &crate::cli::Args,
) -> Result<Vec<String>> {
    let pins_path = repo_root.join("versions.ddl.toml");
    let Ok(content) = std::fs::read_to_string(&pins_path) else {
        return Ok(vec![]);
    };
    let minimums = [
        ("pretender", PRETENDER_ENFORCEMENT_MIN),
        ("testaruda", TESTARUDA_ENFORCEMENT_MIN),
    ];
    let mut bumped = Vec::new();
    let mut updated = Vec::new();
    for line in content.lines() {
        let mut line = line.to_string();
        for (tool, min) in minimums {
            let Some(new_line) = bump_pin_line(&line, tool, min) else {
                continue;
            };
            bumped.push(format!("{tool} → {min}"));
            line = new_line;
            break;
        }
        updated.push(line);
    }
    if bumped.is_empty() {
        return Ok(vec![
            "✓ versions.ddl.toml: pins already enforcement-current".into(),
        ]);
    }
    let mut joined = updated.join("\n");
    if content.ends_with('\n') {
        joined.push('\n');
    }
    std::fs::write(&pins_path, joined).map_err(DdlError::Io)?;
    let lines = vec![format!(
        "✓ versions.ddl.toml: enforcement pins bumped ({})",
        bumped.join(", ")
    )];
    if !args.is_json() {
        for line in &lines {
            println!("  {line}");
        }
    }
    Ok(lines)
}

/// One pin line: `tool = "old"   # comment` → `"min"` in place when the
/// parsed version is below `min`. `None` leaves the line alone (other tool,
/// already at/above `min`, or unparseable — never guess).
fn bump_pin_line(line: &str, tool: &str, min: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix(tool)?.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quoted = rest.strip_prefix('"')?;
    let end = quoted.find('"')?;
    let current = &quoted[..end];
    let current = semver::Version::parse(current).ok()?;
    let min = semver::Version::parse(min).ok()?;
    if current >= min {
        return None;
    }
    Some(line.replacen(&format!("\"{current}\""), &format!("\"{min}\""), 1))
}

/// Entry point: run the enforcement phase from `init_tail_phase`.
pub fn enforcement_phase(args: &crate::cli::Args) -> Result<()> {
    let repo_root = std::env::current_dir().map_err(DdlError::Io)?;
    apply_enforcement(&repo_root, args).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn quiet_args() -> crate::cli::Args {
        <crate::cli::Args as clap::Parser>::parse_from(["ddl"])
    }

    fn seeded() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(
            root.join("pretender.toml"),
            "[check]\nmode = \"tiered\"\n\n[[limits]]\nmax_fn = 40\n",
        )
        .unwrap();
        std::fs::write(
            root.join("versions.ddl.toml"),
            "testaruda = \"0.5.11\"        # crates.io — DDL-85p test runner\npretender = \"0.12.0\"       # crates.io — complexity gate\n",
        )
        .unwrap();
        (dir, root)
    }

    #[test]
    fn gates_mode_boundaries_layout_and_pins_land_together() {
        let (_dir, root) = seeded();
        let lines = apply_enforcement(&root, &quiet_args()).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("→ \"gate\""), "{text}");
        assert!(text.contains("[[boundaries]] added"), "{text}");
        assert!(text.contains("scaffolded src/features, src/core"), "{text}");
        assert!(text.contains("pretender → 0.15.0"), "{text}");
        assert!(text.contains("testaruda → 0.5.12"), "{text}");

        let toml_text = std::fs::read_to_string(root.join("pretender.toml")).unwrap();
        assert!(toml_text.contains("mode = \"gate\""), "{toml_text}");
        // The unrelated table survives the surgical edit.
        assert!(toml_text.contains("[[limits]]"), "{toml_text}");
        assert!(toml_text.contains("max_fn = 40"), "{toml_text}");
        assert!(toml_text.contains("[[boundaries]]"), "{toml_text}");
        let pins = std::fs::read_to_string(root.join("versions.ddl.toml")).unwrap();
        assert!(pins.contains("pretender = \"0.15.0\""), "{pins}");
        assert!(pins.contains("testaruda = \"0.5.12\""), "{pins}");
        // Trailing rationale comments survive the bump.
        assert!(pins.contains("# crates.io — DDL-85p test runner"), "{pins}");
        assert!(root.join("src/features/.gitkeep").exists());
        assert!(root.join("src/core/.gitkeep").exists());
    }

    #[test]
    fn rerun_is_idempotent() {
        let (_dir, root) = seeded();
        apply_enforcement(&root, &quiet_args()).unwrap();
        let first = std::fs::read_to_string(root.join("pretender.toml")).unwrap();
        let lines = apply_enforcement(&root, &quiet_args()).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("gate mode already set"), "{text}");
        assert!(text.contains("already declared"), "{text}");
        assert!(text.contains("already present"), "{text}");
        let second = std::fs::read_to_string(root.join("pretender.toml")).unwrap();
        assert_eq!(first, second, "rerun must not churn the file");
        assert_eq!(first.matches("[[boundaries]]").count(), 1);
    }

    #[test]
    fn malformed_config_is_left_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let malformed = "[check\nmode = \"tiered\"\n";
        std::fs::write(root.join("pretender.toml"), malformed).unwrap();
        let lines = apply_enforcement(&root, &quiet_args()).unwrap();
        let text = lines.join("\n");
        assert!(text.contains("malformed"), "{text}");
        assert_eq!(
            std::fs::read_to_string(root.join("pretender.toml")).unwrap(),
            malformed,
            "init must never clobber what it cannot parse"
        );
        assert!(!root.join("src/features").exists());
    }

    #[test]
    fn absent_config_is_a_silent_skip() {
        let dir = tempfile::tempdir().unwrap();
        let lines = apply_enforcement(dir.path(), &quiet_args()).unwrap();
        assert!(lines.is_empty());
        assert!(!dir.path().join("src/core").exists());
    }

    #[test]
    fn missing_check_section_appends_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::write(root.join("pretender.toml"), "other = true\n").unwrap();
        apply_enforcement(&root, &quiet_args()).unwrap();
        let text = std::fs::read_to_string(root.join("pretender.toml")).unwrap();
        assert!(text.contains("[check]\nmode = \"gate\""), "{text}");
        assert!(text.contains("other = true"), "{text}");
    }

    #[test]
    fn pin_lines_at_or_above_minimum_stay_put() {
        assert!(bump_pin_line("pretender = \"0.15.0\" # x", "pretender", "0.15.0").is_none());
        assert!(bump_pin_line("wai = \"1.2.3\"", "wai", "0.5.12").is_none());
        assert!(bump_pin_line("garbage line", "pretender", "0.15.0").is_none());
        let bumped =
            bump_pin_line("pretender = \"0.13.2\"  # gate", "pretender", "0.15.0").unwrap();
        assert_eq!(bumped, "pretender = \"0.15.0\"  # gate");
    }

    #[test]
    fn set_gate_mode_handles_every_shape() {
        assert_eq!(
            set_gate_mode("[check]\nmode = \"advisory\"\n"),
            "[check]\nmode = \"gate\"\n"
        );
        assert_eq!(set_gate_mode("[check]\n"), "[check]\nmode = \"gate\"\n");
        assert_eq!(
            set_gate_mode("[[limits]]\nmax_fn = 40\n"),
            "[[limits]]\nmax_fn = 40\n\n[check]\nmode = \"gate\"\n"
        );
        // A `mode` key outside [check] must not be hijacked.
        let with_foreign = "[[limits]]\nmode = \"fast\"\n\n[check]\nmode = \"tiered\"\n";
        let out = set_gate_mode(with_foreign);
        assert!(out.contains("mode = \"fast\""), "{out}");
        assert_eq!(out.matches("mode = \"gate\"").count(), 1, "{out}");
    }
}
