//! `.ddl/tools.toml` — the repository's declared tool environment.
//!
//! Purpose: the typed model and validation rules of the environment
//! declaration (openspec add-tool-environments § Environment Declaration).
//! Responsibilities: parse the `[tools]` table, normalize crate/package
//! names to registry names, enforce exact versions.
//! Rationale (DDL-5e98.1): the declaration is hand-edited and committed, so
//! it is validated at read time — only exact release versions are accepted
//! (ranges, globs and `latest` are rejected), and keys must name managed
//! tools; crate names (`espectacular`) are normalized to registry names
//! (`ah`) with a reported rename so every consumer of the declaration sees
//! the same canonical keys.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The declared tools: registry name → exact version. Sorted for
/// deterministic, reviewable writes.
pub type Declarations = BTreeMap<String, String>;

/// One `[dev]` entry (DDL-5e98.1.6, spec § Dev Override): the incremental
/// build to run and the binary it must produce. Keys are invoked names —
/// not registry-normalized — because a tool repository declares its own
/// binary under whatever name it ships (`[dev] spk` in specodelic), and
/// the override applies only inside the declaring repository.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DevOverride {
    /// The built binary, relative to the repository root.
    pub bin: String,
    /// The incremental build command, run in the repository root.
    pub build: String,
}

/// The parsed `.ddl/tools.toml` (the `[tools]` and `[dev]` tables).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolsToml {
    #[serde(default)]
    pub tools: Declarations,
    /// Dev overrides (spec § Dev Override): tool → build + binary. The
    /// shim consults them instead of the store, inside the declaring
    /// repository only, and they never reach the lock.
    #[serde(default)]
    pub dev: BTreeMap<String, DevOverride>,
}

impl ToolsToml {
    /// Parse the declaration from its TOML text. An empty or absent
    /// `[tools]` table parses as an empty declaration (fresh-creation
    /// window, matching manifest/lock parse semantics).
    pub fn parse(contents: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(contents)
    }

    /// Render the declaration back to TOML text, sorted by key. A
    /// non-empty `[dev]` table round-trips — a re-render must never drop a
    /// committed override.
    pub fn render(&self) -> String {
        let mut out = String::from("# Declared tool environment — exact versions only.\n");
        out.push_str("# Edit deliberately; `ddl sync` applies it.\n\n[tools]\n");
        for (name, version) in &self.tools {
            out.push_str(&format!("{name} = \"{version}\"\n"));
        }
        for (name, dev) in &self.dev {
            out.push_str(&format!(
                "\n[dev]\n{name} = {{ bin = \"{}\", build = \"{}\" }}\n",
                dev.bin, dev.build
            ));
        }
        out
    }
}

/// Normalize a declared key to the tool's registry name. Crate/package
/// names (`espectacular`, `wai-cli`) and self-names (`dulce-de-leche`)
/// normalize with a rename report; unknown names fail with the closest
/// registry-name suggestion.
///
/// `Ok((registry_name, Some(report)))` when the key was renamed, `(name,
/// None)` when it already was the registry name.
///
/// Self-names (`ddl` itself) are legal declaration keys, unlike in the
/// install-command resolution where they are an error.
pub fn normalize_name(key: &str) -> Result<(&'static str, Option<String>), String> {
    let resolved = if crate::platform::is_self_name(key) {
        Some(("ddl", "dulce-de-leche"))
    } else {
        crate::platform::find_tool(key).map(|t| (t.name, t.crate_name))
    };
    let (registry, alias) = resolved.ok_or_else(|| unknown_name_message(key))?;
    if registry.eq_ignore_ascii_case(key) {
        return Ok((registry, None));
    }
    let report = format!("renamed '{key}' to '{registry}'");
    let _ = alias;
    Ok((registry, Some(report)))
}

/// The exit-2 message for a key no managed tool answers to.
fn unknown_name_message(key: &str) -> String {
    let candidates: Vec<&str> = crate::platform::MANAGED_TOOLS
        .iter()
        .map(|t| t.name)
        .collect();
    match crate::platform::did_you_mean(key, &candidates) {
        Some(s) => {
            format!("Unknown tool '{key}' in the environment declaration. Did you mean '{s}'?")
        }
        None => format!(
            "Unknown tool '{key}' in the environment declaration — it is not a managed tool name, crate or package name."
        ),
    }
}

/// Validate one declared version: exact releases only. Ranges (cargo-style
/// req operators, globs), and `latest`, are rejected. The semver parse is
/// the exactness check: range operators, globs and prefixes are not valid
/// exact versions.
pub fn validate_version(tool: &str, version: &str) -> Result<(), String> {
    if version.eq_ignore_ascii_case("latest") {
        return Err(format!(
            "{tool} = \"{version}\": only exact versions are accepted — 'latest' pins nothing. Declare an exact release, e.g. {tool} = \"0.13.0\"."
        ));
    }
    if semver::Version::parse(version).is_err() {
        return Err(format!(
            "{tool} = \"{version}\": only exact versions are accepted — version ranges are not. Declare an exact release, e.g. {tool} = \"0.13.0\"."
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tools_table() {
        let t = ToolsToml::parse("[tools]\npretender = \"0.13.0\"\n").unwrap();
        assert_eq!(t.tools.get("pretender").map(String::as_str), Some("0.13.0"));
    }

    #[test]
    fn normalizes_crate_and_self_names() {
        assert_eq!(normalize_name("wai").unwrap(), ("wai", None));
        let (name, report) = normalize_name("wai-cli").unwrap();
        assert_eq!(name, "wai");
        assert!(report.unwrap().contains("wai-cli"));
        let (name, _) = normalize_name("espectacular").unwrap();
        assert_eq!(name, "ah");
        let (name, report) = normalize_name("dulce-de-leche").unwrap();
        assert_eq!(name, "ddl");
        assert!(report.is_some());
    }

    #[test]
    fn unknown_name_suggests_closest() {
        let err = normalize_name("pretendr").unwrap_err();
        assert!(err.contains("pretender"), "got: {err}");
    }

    #[test]
    fn exact_versions_pass_ranges_and_latest_fail() {
        validate_version("pretender", "0.13.0").unwrap();
        validate_version("wai", "2026.11.17").unwrap();
        assert!(validate_version("pretender", ">=0.13").is_err());
        assert!(validate_version("pretender", "~0.13").is_err());
        assert!(validate_version("pretender", "1.*").is_err());
        assert!(validate_version("pretender", "latest").is_err());
    }
}
