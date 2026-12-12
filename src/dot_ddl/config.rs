//! DdlConfig file, gitignore entries, and legacy-config registry.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Gate command lines rendered into the lefthook managed block (DDL-1bz).
///
/// Every field is optional: absent (`None`) uses the shipped default, and
/// `Some("")` omits that command from the rendered block entirely.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GatesConfig {
    /// Command run by the `ddl-ah-check` hook entry (default `ah check`).
    #[serde(default)]
    pub ah_check: Option<String>,
    /// Command run by the `ddl-pretender-gate` hook entry.
    #[serde(default)]
    pub pretender_gate: Option<String>,
    /// Command run by the `ddl-spk-lint` hook entry (empty omits the entry).
    #[serde(default)]
    pub spk_lint: Option<String>,
    /// Command for the `ddl-brief-drift` pre-commit entry (brief-render
    /// drift gate, DDL-4jvz). Absent (`None`) = auto: arm the shipped gate
    /// when the repo has a committed podras brief render, omit otherwise
    /// (content-based, never timestamp-based). `Some("")` disables the
    /// entry even when a render is committed.
    #[serde(default)]
    pub brief_drift: Option<String>,
    /// Command for the `ddl-commit-citation` commit-msg hook entry
    /// (commit-citation gate, DDL-c0a9.13). Absent (`None`) uses the
    /// shipped default (`ddl gates commit-citation {1}`); `Some("")`
    /// omits the entry entirely. Coexists with bd's `prepare-commit-msg`
    /// hook (agent trailers) — different git hook events, no conflict.
    #[serde(default)]
    pub commit_citation: Option<String>,
}

/// ddl's own configuration, written to `.ddl/config.toml`.
///
/// Implements `genesis::config::ConfigFile` for standard read/write/validate.

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdlConfig {
    /// Installation source preference: "auto", "binary", "cargo", "brew", "scoop"
    #[serde(default = "default_install_source")]
    pub install_source: String,
    /// Automatically upgrade tools when running ddl init
    #[serde(default)]
    pub auto_upgrade: bool,
    /// Strategy for .gitignore entries: "auto", "prompt", "skip"
    #[serde(default = "default_gitignore_strategy")]
    pub gitignore_strategy: String,
    /// Command overrides for the managed lefthook gate blocks.
    #[serde(default)]
    pub gates: GatesConfig,
    /// e2e probe declarations (add-e2e-probe-contract, DDL-c0a9.10).
    #[serde(default)]
    pub e2e: E2eConfig,
}

/// e2e probe declarations (add-e2e-probe-contract, design D5).
///
/// Example `.ddl/config.toml` fragment:
///
/// ```toml
/// [e2e]
/// # Fresh-clone container image (default "fedora:latest").
/// # container_image = "ubuntu:24.04"
///
/// # Budget overrides for mandatory probes, in seconds (keys = probe ids).
/// [e2e.budgets]
/// fresh-clone = 900
/// random-order = 1800
///
/// # Declared probes — presence here IS the declaration; without an entry
/// # the probe reports not-declared (never pass).
///
/// [[e2e.probes]]
/// id = "scale"
/// fixture_cmd = "python3 scripts/gen_fixtures.py --books 10000"
/// fixture_path = "data/fixture"
/// run_cmd = "just scale-check"
/// budget_secs = 120
///
/// [[e2e.probes]]
/// id = "service-env"
/// runner = "systemd"            # or "container"
/// unit = "myproject-worker.service"
/// # image = "ghcr.io/myproject/ci:latest"
/// probe_ids = ["scale"]         # default: every other declared probe
/// ```
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct E2eConfig {
    /// Declared probes. Empty → declared-class probes report not-declared.
    #[serde(default)]
    pub probes: Vec<DeclaredProbe>,
    /// Budget overrides for mandatory probes, seconds (key = probe id).
    #[serde(default)]
    pub budgets: BTreeMap<String, u64>,
    /// Fresh-clone container image (default "fedora:latest", design D6).
    #[serde(default)]
    pub container_image: Option<String>,
}

/// The runner a `service-env` declared probe executes under (design D5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceEnvRunner {
    /// A systemd unit whose environment is used (`unit` required).
    Systemd,
    /// A container image the probes run inside (`image` required).
    Container,
}

/// One entry of `[[e2e.probes]]`, tagged by `id` (design D5). Presence in
/// this list IS the declaration: a declared-kind probe without an entry
/// reports `not-declared`, never `pass`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "id", rename_all = "kebab-case")]
pub enum DeclaredProbe {
    /// The scale probe: verify the repo's own scale budget on a declared
    /// fixture (DDL-c0a9.10).
    Scale {
        /// Idempotent command that materializes the fixture (design D-r5:
        /// run once, never cleaned up by the probe).
        fixture_cmd: String,
        /// Path relative to repo root; must exist after `fixture_cmd`.
        fixture_path: String,
        /// The measured command; its wall clock is compared to `budget_secs`.
        run_cmd: String,
        /// Wall-clock budget for `run_cmd`, in seconds; must be > 0.
        budget_secs: u64,
    },
    /// The service-env probe: run other declared probes under a declared
    /// service environment (runner implementation ships in DDL-c0a9.19).
    ServiceEnv {
        /// "systemd" | "container".
        runner: ServiceEnvRunner,
        /// systemd runner: unit whose environment is used (required then).
        unit: Option<String>,
        /// container runner: image (required then).
        image: Option<String>,
        /// Probes executed under this environment
        /// (default: every other declared probe).
        #[serde(default)]
        probe_ids: Vec<String>,
    },
}

impl DeclaredProbe {
    /// The entry's probe id (the `id` tag in TOML).
    pub fn id(&self) -> &'static str {
        match self {
            DeclaredProbe::Scale { .. } => "scale",
            DeclaredProbe::ServiceEnv { .. } => "service-env",
        }
    }
}

fn default_install_source() -> String {
    "auto".to_string()
}

fn default_gitignore_strategy() -> String {
    "prompt".to_string()
}

impl Default for DdlConfig {
    fn default() -> Self {
        Self {
            install_source: "auto".to_string(),
            auto_upgrade: false,
            gitignore_strategy: "prompt".to_string(),
            gates: GatesConfig::default(),
            e2e: E2eConfig::default(),
        }
    }
}

impl genesis::config::ConfigFile for DdlConfig {
    /// The config lives at `<ddl_dir>/config.toml`.
    ///
    /// Although the genesis `ConfigFile` trait calls this `repo_root`,
    /// ddl passes its `.ddl/` directory path here (not the project root).
    fn path(repo_root: &Path) -> PathBuf {
        repo_root.join("config.toml")
    }

    fn validate(
        &self,
    ) -> std::result::Result<Vec<genesis::config::ConfigValidation>, genesis::config::ConfigError>
    {
        let mut results = Vec::new();
        Self::warn_unknown_choice(
            "install_source",
            &self.install_source,
            &["auto", "binary", "cargo", "brew", "scoop"],
            &mut results,
        );
        Self::warn_unknown_choice(
            "gitignore_strategy",
            &self.gitignore_strategy,
            &["auto", "prompt", "skip"],
            &mut results,
        );
        for (field, value) in [
            ("gates.ah_check", &self.gates.ah_check),
            ("gates.pretender_gate", &self.gates.pretender_gate),
            ("gates.spk_lint", &self.gates.spk_lint),
            ("gates.commit_citation", &self.gates.commit_citation),
        ] {
            self.warn_multiline_command(field, value.as_deref(), &mut results);
        }
        self.validate_e2e(&mut results);
        Ok(results)
    }
}

impl DdlConfig {
    /// An enum-like config value must be one of its documented choices.
    fn warn_unknown_choice(
        field: &str,
        value: &str,
        allowed: &[&str],
        results: &mut Vec<genesis::config::ConfigValidation>,
    ) {
        if !allowed.contains(&value) {
            results.push(genesis::config::ConfigValidation::warning(
                field,
                format!(
                    "unknown {field} '{value}', expected one of: {}",
                    allowed.join(", ")
                ),
            ));
        }
    }

    /// A managed gate command must be a single line: a newline would
    /// corrupt the rendered lefthook block.
    fn warn_multiline_command(
        &self,
        field: &str,
        value: Option<&str>,
        results: &mut Vec<genesis::config::ConfigValidation>,
    ) {
        if value.is_some_and(|v| v.contains('\n')) {
            results.push(genesis::config::ConfigValidation::warning(
                field,
                format!("{field} must be a single line (a newline would corrupt the managed lefthook block)"),
            ));
        }
    }

    /// Validation warnings for the `[e2e]` section (design D5): unknown or
    /// duplicate probe ids, `service-env` with neither/both of `unit` and
    /// `image`, runner/unit mismatches, `probe_ids` naming undeclared or
    /// unknown probes, and `budget_secs` of 0.
    fn validate_e2e(&self, results: &mut Vec<genesis::config::ConfigValidation>) {
        self.warn_probe_identities(results);
        for probe in &self.e2e.probes {
            self.warn_probe_params(probe, results);
        }
    }

    /// Warn on unknown and duplicate `[[e2e.probes]]` ids.
    fn warn_probe_identities(&self, results: &mut Vec<genesis::config::ConfigValidation>) {
        let mut seen: Vec<&str> = Vec::new();
        for probe in &self.e2e.probes {
            let id = probe.id();
            if !matches!(id, "scale" | "service-env") {
                results.push(genesis::config::ConfigValidation::warning(
                    "e2e.probes",
                    format!("unknown probe id '{id}', expected one of: scale, service-env"),
                ));
            }
            if seen.contains(&id) {
                results.push(genesis::config::ConfigValidation::warning(
                    "e2e.probes",
                    format!("duplicate probe id '{id}'"),
                ));
            }
            seen.push(id);
        }
    }

    /// Per-entry warnings, dispatched on the declared probe's variant.
    fn warn_probe_params(
        &self,
        probe: &DeclaredProbe,
        results: &mut Vec<genesis::config::ConfigValidation>,
    ) {
        match probe {
            DeclaredProbe::Scale { budget_secs, .. } if *budget_secs == 0 => {
                results.push(genesis::config::ConfigValidation::warning(
                    "e2e.probes.scale.budget_secs",
                    "budget_secs must be greater than 0",
                ));
            }
            DeclaredProbe::Scale { .. } => {}
            DeclaredProbe::ServiceEnv {
                runner,
                unit,
                image,
                probe_ids,
            } => {
                Self::warn_service_env_runner(*runner, unit.as_deref(), image.as_deref(), results);
                self.warn_service_env_probe_ids(probe_ids, results);
            }
        }
    }

    /// Warn when a `service-env` runner is missing its required parameter.
    fn warn_service_env_runner(
        runner: ServiceEnvRunner,
        unit: Option<&str>,
        image: Option<&str>,
        results: &mut Vec<genesis::config::ConfigValidation>,
    ) {
        if unit.is_some() && image.is_some() {
            results.push(genesis::config::ConfigValidation::warning(
                "e2e.probes.service-env",
                "service-env entry must set exactly one of `unit` or `image`, not both",
            ));
            return;
        }
        let required = match runner {
            ServiceEnvRunner::Systemd if unit.is_none() => Some("`unit`"),
            ServiceEnvRunner::Container if image.is_none() => Some("`image`"),
            _ => None,
        };
        if let Some(field) = required {
            let runner = format!("{runner:?}").to_lowercase();
            results.push(genesis::config::ConfigValidation::warning(
                "e2e.probes.service-env",
                format!("runner = \"{runner}\" requires {field}"),
            ));
        }
    }

    /// Warn on `probe_ids` naming an unknown or undeclared probe.
    fn warn_service_env_probe_ids(
        &self,
        probe_ids: &[String],
        results: &mut Vec<genesis::config::ConfigValidation>,
    ) {
        for probe_id in probe_ids {
            let known = matches!(probe_id.as_str(), "scale" | "service-env");
            if !known {
                results.push(genesis::config::ConfigValidation::warning(
                    "e2e.probes.service-env.probe_ids",
                    format!("probe_ids names unknown probe '{probe_id}'"),
                ));
            } else if !self.e2e.probes.iter().any(|p| p.id() == probe_id) {
                results.push(genesis::config::ConfigValidation::warning(
                    "e2e.probes.service-env.probe_ids",
                    format!("probe_ids names undeclared probe '{probe_id}'"),
                ));
            }
        }
    }
}

/// The .gitignore entries to add for .ddl/ data files.
pub const GITIGNORE_ENTRIES: &str = r##"
# dulce-de-leche — data files (do not commit)
.ddl/**/*.db
.ddl/**/store/
.ddl/install-log.json
.ddl/doctor-cache.json
.ddl/compatibility-cache.json
.ddl/e2e/
"##;

/// Legacy tool config directories mapped to their binary names.
/// Used by `ddl migrate` to detect existing configs.
pub(crate) const LEGACY_CONFIGS: &[(&str, &str)] = &[
    ("wai", ".wai"),
    ("dont", ".dont"),
    ("ah", ".espectacular"),
    ("pretender", ".pretender.toml"),
    ("testaruda", ".testaruda"),
    ("vampiro", ".vampiro"),
    ("specodelic", ".specs"),
    ("funkalization", ".funkalization"),
    // Note: bd, openspec, incitaciones, and turu are intentionally absent —
    // they are install-only (bd manages repo-local `.beads/` itself, openspec
    // manages `openspec/` itself, skills land in `~/.agents/skills/`, and
    // turu's state is home-dir global). See docs/ecosystem-map.md.
];

/// The legacy tool config directories, as `(binary name, legacy path)` pairs.
/// Tools without a legacy config (e.g. `bd`, `openspec`) are absent.
pub fn legacy_configs() -> &'static [(&'static str, &'static str)] {
    LEGACY_CONFIGS
}
