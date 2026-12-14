//! DdlConfig file, gitignore entries, and the legacy-config list derived
//! from the tool registry.
//!
//! Rationale: DDL-5e98.3.2 (design D3) makes the registry's relocation
//! data the one source of truth — the phase-1 `LEGACY_CONFIGS` mapping is
//! derived from it instead of drifting beside it.

use crate::platform::MANAGED_TOOLS;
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
    /// Command for the `ddl-help-snapshot` pre-commit entry (help-snapshot
    /// drift gate, DDL-c0a9.18): the committed
    /// `docs/snapshots/ddl-help.txt` must equal the canonical dump of the
    /// root and every subcommand's `--help`. Empty default omits the
    /// entry — opt-in, unlike close-evidence, because the gate only makes
    /// sense where a snapshot is committed (`ddl gates help-snapshot
    /// --update` writes it). Set to `crate::gates::DEFAULT_HELP_SNAPSHOT`
    /// (`"ddl gates help-snapshot"`) to arm; `Some("")` omits.
    #[serde(default)]
    pub help_snapshot: Option<String>,
    /// Command run by the `ddl-close-evidence` pre-commit entry
    /// (DDL-c0a9.12; default: the shipped gate verb
    /// `ddl gates close-evidence --staged`, self-exporting — see
    /// [`crate::gates::DEFAULT_CLOSE_EVIDENCE`]). Unlike `brief_drift`
    /// there is no content-based arming: a gated repo always owes the
    /// entry. Absent (`None`) = shipped default (present), `Some("")`
    /// omits the entry.
    #[serde(default)]
    pub close_evidence: Option<String>,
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
/// requires = ["bin:systemd-run", "env:CI"]  # hermetic runnability gate
/// env = ["MYPROJECT_DB_URL"]    # declared env signals the scrub keeps
/// run_cmd = "just check"        # run in the scrubbed declared-only env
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
    /// The service-env probe: run the repo's own command in a scrubbed,
    /// declared-only environment (DDL-c0a9.19).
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
        /// Runnability gate (hermetic, D3): `bin:<name>` must resolve on
        /// PATH, `env:<VAR>` must be set; a bare entry is a binary.
        #[serde(default)]
        requires: Vec<String>,
        /// Declared env signals — the only vars the scrubbed run keeps
        /// (plus PATH/HOME). `env:`-prefixed `requires` are declared too.
        #[serde(default)]
        env: Vec<String>,
        /// The repo's own test/start command run in the scrubbed env; a
        /// failure there IS the undeclared-signal detection.
        #[serde(default)]
        run_cmd: Option<String>,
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
}

/// The content of the ddl-owned `.ddl/.gitignore` (spec `dot-ddl` § Gitignore
/// Convention): patterns are relative to `.ddl/` and ignore machine-local
/// data only — committed state (`status.json`, `tools.*`, tool dirs'
/// tracked files) is deliberately absent. ddl never writes these entries to
/// the repository's root `.gitignore`.
pub const DDL_GITIGNORE: &str = r##"# dulce-de-leche — machine-local data under .ddl/ (do not commit)
**/*.db
**/store/
**/embeddeddolt/
install-log.json
doctor-cache.json
compatibility-cache.json
manifest.json.lock
e2e/
gates/
"##;

/// The legacy tool config directories, as `(binary name, legacy path)`
/// pairs — derived from the registry's relocation data (design D3 of
/// relocate-tool-state-into-dot-ddl): every registry tool whose
/// relocation carries a phase-1 legacy config path. Used by `ddl migrate`
/// to detect existing configs.
///
/// Tools without a legacy config are absent: bd (its tracked `.beads/`
/// store is phase-2 relocation state, not a phase-1 config), openspec
/// (manages `openspec/` itself), incitaciones (skills are home-global)
/// and turu (state is home-dir global). See docs/ecosystem-map.md.
pub(crate) fn legacy_config_pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    MANAGED_TOOLS
        .iter()
        .filter_map(|t| t.relocation.legacy().map(|p| (t.name, p)))
}

/// The legacy tool config directories, as `(binary name, legacy path)` pairs.
/// Tools without a legacy config (e.g. `bd`, `openspec`) are absent.
pub fn legacy_configs() -> Vec<(&'static str, &'static str)> {
    legacy_config_pairs().collect()
}
