//! Tool registry types (Tool, ToolCategory, Maturity) and MANAGED_TOOLS catalog.
//!
//! Purpose: one catalog of every managed tool in the charly-vibes
//! ecosystem — identity, distribution, guide defaults, adoption tier,
//! maturity — and, since DDL-5e98.2.3, each tool's always-on
//! instruction lines and, since DDL-5e98.3.2, its relocation data.
//!
//! Rationale: DDL-5e98.2.3 puts the always-on lines here because for
//! external tools ddl cannot change (bd, openspec) the registry is the
//! only writer (spec § Always-On Sources of add-progressive-agent-docs).
//! DDL-5e98.3.2 puts relocation here (design D3 of
//! relocate-tool-state-into-dot-ddl): the floor is checked against the
//! environment's locked version, and the phase-1 `LEGACY_CONFIGS` list is
//! derived from the same data, so the registry stays the one source of
//! relocation truth. DDL-5e98.1.4 puts the environment floor beside it —
//! the same floor-checking vocabulary, one registry, so the declaration
//! check in `commands::sync` and the shim read the same constant.
//! DDL-5e98.3.3 makes the shim read `Relocation::EnvOnly` from here: the
//! registry stays the one source of relocation truth, so the injected
//! `<TOOL>_DIR` names can never drift from what `ddl migrate` moves.

use serde::{Deserialize, Serialize};

/// Adoption tier of a managed tool (DDL-3i4, from the usage census).
///
/// Mechanics only — enforcement per tier is deliberately NOT implemented
/// here; that decision is parked behind the dogfood epic (charly-26y).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolCategory {
    /// Daily-use spine of the ecosystem.
    Core,
    /// Actively used companions worth installing by default.
    Recommended,
    /// Opt-in tools with little or no observed adoption.
    Extension,
}

impl ToolCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Core => "core",
            Self::Recommended => "recommended",
            Self::Extension => "extension",
        }
    }
}

impl std::fmt::Display for ToolCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Development maturity of a managed tool (§5 vocabulary, DDL-57e).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Maturity {
    /// Public API frozen; semver; breaking changes only via major.
    Stable,
    /// Core works, API may still shift; used in anger by ≥1 other ecosystem tool.
    Beta,
    /// Exploratory; may be renamed or sunset.
    Experimental,
    /// Maintenance mode; no new features; CI shrinks to build+test.
    Sunset,
}

impl Maturity {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
            Self::Experimental => "experimental",
            Self::Sunset => "sunset",
        }
    }
}

impl std::fmt::Display for Maturity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a managed tool's repository state relocates into `.ddl/`
/// (DDL-5e98.3.2, design D3 of relocate-tool-state-into-dot-ddl).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Relocation {
    /// ddl never moves this tool's root artifact (spec Root Artifact
    /// Policy): it is human-read content, a file the tool searches at a
    /// fixed location, or state outside the repository. The reason is
    /// what `ddl migrate` reports for a skip.
    NonRelocatable(&'static str),
    /// Relocatable at ANY locked version through the shim: the tool
    /// honours `env_var` for its state directory and ddl's shim injects
    /// it, so no native `.ddl/<dir>/` lookup must exist yet.
    EnvOnly {
        /// Directory under `.ddl/` (design D2: named after the tool,
        /// without the dot).
        dir: &'static str,
        /// Env var the tool honours; the shim injects it.
        env_var: &'static str,
        /// The tool's phase-1 legacy config path, when it has one. bd's
        /// tracked `.beads/` store is deliberately `None`: it is phase-2
        /// relocation state, not a phase-1 config.
        legacy: Option<&'static str>,
    },
    /// Relocatable once the environment's locked version meets `floor` —
    /// the first release that resolves `.ddl/<dir>/` natively. Checked
    /// against the locked version, never PATH (design D3).
    At {
        /// Directory under `.ddl/` (design D2: named after the tool,
        /// without the dot).
        dir: &'static str,
        /// Env var the tool also honours, when it has one.
        env_var: Option<&'static str>,
        /// First supporting release, semver.
        floor: &'static str,
        /// The tool's phase-1 legacy config path.
        legacy: Option<&'static str>,
    },
}

/// No managed release resolves `.ddl/<dir>/` natively yet — the upstream
/// lookup tickets (relocate-tool-state-into-dot-ddl § Migration Plan
/// step 2) have not landed. Each tool's floor drops to its first
/// supporting release when that ships; until then no locked version
/// meets the floor and every tool keeps its legacy root path.
const FLOOR_UNRELEASED: &str = "999.0.0";

/// The lowest `ddl` version an environment may pin (spec tool-environments
/// § Environment Commands Run on the Resolver): the first release that
/// implements the environment capability — the `.ddl/tools.toml`
/// declaration, the `tools.lock` schema, the shared store and the
/// resolver-owned `sync`/`install`/`upgrade`/`gc` commands — so ordinary
/// ddl commands always understand the lock they read (design D5).
pub const ENVIRONMENT_FLOOR: &str = "0.13.0";

/// Is `version` below [`ENVIRONMENT_FLOOR`]? A version semver cannot
/// parse counts as below: an unparseable pin proves nothing about the
/// binary's capability.
pub fn below_environment_floor(version: &str) -> bool {
    match (
        semver::Version::parse(version),
        semver::Version::parse(ENVIRONMENT_FLOOR),
    ) {
        (Ok(version), Ok(floor)) => version < floor,
        _ => true,
    }
}

/// Tools that are not registry rows and are never relocated, with the
/// reason `ddl migrate` reports (spec Root Artifact Policy). lefthook is
/// a gates tool — its config is searched at a fixed repository-root
/// location — so it has no registry row; its marking lives here so the
/// registry stays the one source of relocation truth.
pub const NON_RELOCATABLE_TOOLS: &[(&str, &str)] = &[(
    "lefthook",
    "lefthook.yml is searched at its fixed repository-root location",
)];

impl Relocation {
    /// The tool's phase-1 legacy config path, when it has one — the data
    /// the derived `LEGACY_CONFIGS` list (dot_ddl) is built from.
    pub fn legacy(self) -> Option<&'static str> {
        match self {
            Self::NonRelocatable(_) => None,
            Self::EnvOnly { legacy, .. } | Self::At { legacy, .. } => legacy,
        }
    }

    /// The `.ddl/` directory name the tool relocates to, when relocatable
    /// at all.
    pub fn dir(self) -> Option<&'static str> {
        match self {
            Self::NonRelocatable(_) => None,
            Self::EnvOnly { dir, .. } | Self::At { dir, .. } => Some(dir),
        }
    }
}

/// A managed tool in the charly-vibes ecosystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub crate_name: &'static str,
    pub formula_name: &'static str,
    pub repo: &'static str,
    /// npm package name when the tool is npm-distributed; `None` for
    /// brew/cargo/scoop/binary tools. Drives install method, version
    /// detection, and upgrade behavior.
    #[serde(default)]
    pub npm_package: Option<&'static str>,
    /// Repo-status feed capability (DDL-76lm): the feed this tool
    /// contributes to `.ddl/status.json`, or `None` when it contributes
    /// none. Carries the feed's name; the obtainers themselves live in
    /// `dulce_de_leche::repo_status` behind the `FeedObtainer` trait.
    /// git is a feed source without being a managed tool, so it has no
    /// descriptor here — its obtainer is standalone.
    #[serde(default)]
    pub status_feed: Option<&'static str>,
    /// Default read-when trigger for the tool's guide index line
    /// (DDL-5e98.2.2, spec § Guide Index / Trigger source): used when a
    /// guide is captured (the tool does not implement `agents-doc` and so
    /// declares no trigger of its own). A tool's declared `trigger:` line
    /// in its `agents-doc` output takes precedence.
    pub trigger: &'static str,
    /// Registry-owned always-on lines (DDL-5e98.2.3, spec § Always-On
    /// Sources): for tools ddl cannot change, the lines ddl's registry
    /// owns, rendered verbatim under the tool's name in the root block
    /// (design D1 of add-progressive-agent-docs). Empty for tools that
    /// declare their own lines in `agents-doc` or have no always-on
    /// source at all — a tool with neither keeps its block in the root.
    pub always: &'static str,
    /// How the tool's repository state relocates into `.ddl/`
    /// (DDL-5e98.3.2, design D3): directory name, env var, version floor
    /// or `env-only`, non-relocatable with a reason.
    pub relocation: Relocation,
    /// Adoption tier (core/recommended/extension) from the usage census.
    pub category: ToolCategory,
    /// Development maturity (stable/beta/experimental/sunset, §5).
    pub maturity: Maturity,
}

impl Tool {
    /// Release-asset prefix used by binary downloads. Defaults to the tool
    /// name; overridden when a project publishes assets under a different
    /// prefix (e.g. beads ships `beads_<ver>_<target>` archives containing
    /// the `bd` binary).
    pub fn binary_asset_prefix(&self) -> &'static str {
        match self.name {
            "bd" => "beads",
            _ => self.name,
        }
    }

    /// Whether this tool can be installed with `cargo install <crate_name>`.
    /// False when `crate_name` is not a crates.io package (Go tools, npm
    /// tools) — the cargo fallback must never run for these, or it would
    /// install an unrelated crate.
    pub fn cargo_installable(&self) -> bool {
        !self.crate_name.is_empty()
    }

    /// The `.ddl/` directory to relocate this tool's state into at
    /// `locked_version`, or `None` when the tool keeps its legacy root
    /// path: non-relocatable tools never relocate, floored tools only at
    /// or above their floor. `locked_version` is the environment's LOCKED
    /// version (`.ddl/tools.lock`) — never whatever happens to be on PATH
    /// (design D3); a version semver cannot parse never meets a floor.
    pub fn relocation_dir(&self, locked_version: &str) -> Option<&'static str> {
        match self.relocation {
            Relocation::NonRelocatable(_) => None,
            Relocation::EnvOnly { dir, .. } => Some(dir),
            Relocation::At { dir, floor, .. } => {
                let floor = semver::Version::parse(floor).ok()?;
                let locked = semver::Version::parse(locked_version).ok()?;
                (locked >= floor).then_some(dir)
            }
        }
    }
}

/// All managed tools.
pub const MANAGED_TOOLS: &[Tool] = &[
    Tool {
        name: "wai",
        description: "Workflow manager for AI-driven development",
        crate_name: "wai-cli",
        formula_name: "wai",
        repo: "charly-vibes/wai",
        npm_package: None,
        status_feed: None,
        trigger: "Read when picking the next task, parking, or writing a session plan.",
        always: "",
        relocation: Relocation::At {
            dir: "wai",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".wai"),
        },
        category: ToolCategory::Core,
        maturity: Maturity::Stable,
    },
    Tool {
        name: "dont",
        description: "Epistemic discipline for AI-driven development",
        crate_name: "dont-cli",
        formula_name: "dont",
        repo: "charly-vibes/dont",
        npm_package: None,
        status_feed: None,
        trigger: "Read before claiming a task is done or skipping verification.",
        always: "",
        relocation: Relocation::EnvOnly {
            dir: "dont",
            env_var: "DONT_DIR",
            legacy: Some(".dont"),
        },
        category: ToolCategory::Recommended,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "ah",
        description: "Behavioral specification testing",
        crate_name: "espectacular",
        formula_name: "ah",
        repo: "charly-vibes/espectacular",
        npm_package: None,
        status_feed: None,
        trigger: "Read when writing or validating behavioral scenarios and change bindings.",
        always: "",
        relocation: Relocation::At {
            dir: "ah",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".espectacular"),
        },
        category: ToolCategory::Recommended,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "pretender",
        description: "Code quality automation",
        crate_name: "pretender",
        formula_name: "pretender",
        repo: "charly-vibes/pretender",
        npm_package: None,
        status_feed: None,
        trigger: "Read before running quality gates or fixing lint failures.",
        always: "",
        relocation: Relocation::At {
            dir: "pretender.toml",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".pretender.toml"),
        },
        category: ToolCategory::Extension,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "sad",
        description: "Documentation gate — code should speak for itself; prose means refactor",
        // crates.io `sad` is owned by an unrelated 2021 placeholder project,
        // so there is no cargo-install fallback; sad ships release binaries.
        crate_name: "",
        formula_name: "sad",
        repo: "charly-vibes/sad",
        npm_package: None,
        status_feed: None,
        trigger: "Read before writing documentation prose or naming a file *.md.",
        always: "",
        relocation: Relocation::NonRelocatable(
            "sad reads repo-local sad.toml directly; there is no state directory to relocate",
        ),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "testaruda",
        description: "Test selection and prioritization",
        crate_name: "testaruda",
        formula_name: "testaruda",
        repo: "charly-vibes/testaruda",
        npm_package: None,
        status_feed: None,
        trigger: "Read when choosing which tests to run for a change.",
        always: "",
        relocation: Relocation::At {
            dir: "testaruda",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".testaruda"),
        },
        category: ToolCategory::Core,
        maturity: Maturity::Stable,
    },
    Tool {
        name: "vampiro",
        description: "Cross-language composition checking at call boundaries",
        crate_name: "vampiro",
        formula_name: "vampiro",
        repo: "charly-vibes/vampiro",
        npm_package: None,
        status_feed: None,
        trigger: "Read when crossing a composition boundary between languages.",
        always: "",
        relocation: Relocation::At {
            dir: "vampiro",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".vampiro"),
        },
        category: ToolCategory::Extension,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "bd",
        description: "Issue tracker with first-class dependency support (beads)",
        crate_name: "",
        formula_name: "beads",
        repo: "gastownhall/beads",
        status_feed: Some("issues"),
        npm_package: None,
        trigger: "Read before any tracker work: creating, updating, or exporting issues.",
        always: "- Tracker storage: the live bd database is per-machine and never committed; \
                 `.beads/issues.jsonl` is the committed export — commit and pull/push it \
                 like any tracked file; never merge stores by hand.\n\
                 - Session close exports the tracker:\n  \
                 `bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl && git commit`",
        relocation: Relocation::EnvOnly {
            dir: "beads",
            env_var: "BEADS_DIR",
            legacy: None,
        },
        category: ToolCategory::Extension,
        maturity: Maturity::Stable,
    },
    Tool {
        name: "openspec",
        description: "Spec-driven development workflow for AI coding agents",
        crate_name: "@fission-ai/openspec",
        formula_name: "openspec",
        repo: "fission-ai/openspec",
        status_feed: Some("changes"),
        npm_package: Some("@fission-ai/openspec"),
        trigger: "Read before proposing, changing, or archiving a spec change.",
        always: "- Work from an openspec change: propose in `openspec/changes/<id>/` before \
                 building, keep tasks ticked as you go, and run `ah check --changes <id>` \
                 before declaring done.",
        relocation: Relocation::NonRelocatable(
            "openspec/ is human-read content, not tool state (Root Artifact Policy)",
        ),
        category: ToolCategory::Extension,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "incitaciones",
        description: "Reusable prompts and skills for CLI LLM tools",
        crate_name: "incitaciones",
        formula_name: "incitaciones",
        repo: "charly-vibes/incitaciones",
        npm_package: Some("incitaciones"),
        status_feed: None,
        trigger: "Read when looking for an existing prompt or skill before writing one.",
        always: "",
        relocation: Relocation::NonRelocatable(
            "skills are home-global (~/.agents/skills), not repository state",
        ),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "turu",
        description: "Deterministic knowledge workspace management (whisper-vibes)",
        crate_name: "whisper-vibes",
        formula_name: "turu",
        repo: "charly-vibes/whisper",
        npm_package: None,
        status_feed: None,
        trigger: "Read before recalling or appending to the knowledge workspace.",
        always: "",
        relocation: Relocation::NonRelocatable(
            "its state is home-dir global, not repository state",
        ),
        category: ToolCategory::Recommended,
        maturity: Maturity::Beta,
    },
    Tool {
        name: "specodelic",
        description: "Markdown spec format (Intent/Constraints/Model/Properties) and the CLI that lints, compiles, verifies, and refactors it",
        crate_name: "specodelic",
        formula_name: "specodelic",
        repo: "charly-vibes/specodelic",
        npm_package: None,
        status_feed: None,
        trigger: "Read when writing or refactoring a Markdown spec.",
        always: "",
        relocation: Relocation::At {
            dir: "specodelic",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".specs"),
        },
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "funkalization",
        description: "Visual semantic design workspace — versioned design semantics, obligations, scoped evidence, loss-reporting adapters",
        crate_name: "funkalization",
        formula_name: "funkalization",
        repo: "charly-vibes/funkalization",
        npm_package: None,
        status_feed: None,
        trigger: "Read when working with design semantics or scoped evidence.",
        always: "",
        relocation: Relocation::At {
            dir: "funkalization",
            env_var: None,
            floor: FLOOR_UNRELEASED,
            legacy: Some(".funkalization"),
        },
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "wild",
        description: "Contract-based compatibility checking for software updates",
        crate_name: "wild-vibes",
        formula_name: "wild",
        repo: "charly-vibes/wild",
        npm_package: None,
        status_feed: None,
        trigger: "Read before checking a software update against contracts.",
        always: "",
        relocation: Relocation::NonRelocatable("no legacy repository state to relocate"),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "bajan",
        description: "Spec-driven knowledge-graph pipeline CLI — ingest sources, extract claims, human-gated adoption and entity review",
        crate_name: "bajan",
        formula_name: "bajan",
        repo: "charly-vibes/bajan",
        npm_package: None,
        status_feed: None,
        trigger: "Read when ingesting sources into or reviewing the knowledge graph.",
        always: "",
        relocation: Relocation::NonRelocatable("no legacy repository state to relocate"),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "podras",
        description: "Per-repository project-status brief for humans and AI agents — fixed-section brief, focus/park verbs, typed agent envelope",
        crate_name: "podras",
        formula_name: "podras",
        repo: "charly-vibes/podras",
        status_feed: Some("brief"),
        npm_package: None,
        trigger: "Read at session start for the project brief, focus, and parked items.",
        always: "",
        relocation: Relocation::NonRelocatable(
            "BRIEF.md and BRIEF.json are human-read content at the root (Root Artifact Policy)",
        ),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "kaya",
        description: "Research-record compiler — captures wai/git/test events into an append-only ledger and compiles a self-hosted research dossier",
        crate_name: "kaya-vibes",
        formula_name: "kaya",
        repo: "charly-vibes/kaya",
        npm_package: None,
        status_feed: None,
        trigger: "Read when compiling or querying the research ledger and dossier.",
        always: "",
        relocation: Relocation::NonRelocatable("no legacy repository state to relocate"),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "heaven",
        description: "SkillNet skill checker — model, check, and enforce agent skills as typed Petri nets",
        crate_name: "heaven-cli",
        formula_name: "heaven",
        repo: "charly-vibes/heaven",
        npm_package: None,
        status_feed: None,
        trigger: "Read when modeling or checking a skill as a typed Petri net.",
        always: "",
        relocation: Relocation::NonRelocatable("no legacy repository state to relocate"),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
    Tool {
        name: "signo",
        description: "Time management CLI — timestamps, durations, and time-zone arithmetic",
        crate_name: "signo",
        formula_name: "signo",
        repo: "charly-vibes/signo",
        npm_package: None,
        status_feed: None,
        trigger: "Read when converting, comparing, or projecting moments in time (epoch stamps, spans, deadlines, zones).",
        always: "",
        relocation: Relocation::NonRelocatable("no legacy repository state to relocate"),
        category: ToolCategory::Extension,
        maturity: Maturity::Experimental,
    },
];

/// Find a tool by name (case-insensitive; matches the canonical name or
/// the crate/binary alias — e.g. both `ah` and `espectacular` resolve to
/// the espectacular tool).
pub fn find_tool(name: &str) -> Option<&'static Tool> {
    MANAGED_TOOLS.iter().find(|t| {
        t.name.eq_ignore_ascii_case(name)
            || (!t.crate_name.is_empty() && t.crate_name.eq_ignore_ascii_case(name))
    })
}

/// The name a tool's binary is invoked under (argv[0]), which differs
/// from the registry name only for tools whose crate ships a differently
/// named binary — `specodelic` ships `spk`. Shims link under the
/// invocation name (what gates call, `install_shim`); the shim's
/// resolution maps the invocation back to the registry-keyed lock
/// ([`registry_name_for`]), so locks and the store stay registry-keyed
/// while invocations stay natural (DDL-5f0m fleet rollout: kaya's gates
/// call `spk` while the lock lists `specodelic`).
pub fn invocation_name(registry_name: &str) -> std::borrow::Cow<'static, str> {
    match registry_name {
        "specodelic" => std::borrow::Cow::Borrowed("spk"),
        other => std::borrow::Cow::Owned(other.to_string()),
    }
}

/// The registry name an INVOCATION name resolves to — the inverse of
/// [`invocation_name`], accepting the registry name and the crate name
/// as well ([`find_tool`] semantics plus the invocation mapping).
pub fn registry_name_for(invoked: &str) -> Option<&'static str> {
    if let Some(tool) = find_tool(invoked) {
        return Some(tool.name);
    }
    MANAGED_TOOLS
        .iter()
        .find(|t| invocation_name(t.name) == invoked)
        .map(|t| t.name)
}
