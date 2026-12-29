//! CLI command structure using clap derive.
//!
//! Uses genesis::guide for verbosity and output format:
//!
//! **Verbosity:** `-v`/`-vv`/`-vvv` for progressive-disclosure output (was
//! a single `--verbose` bool before the genesis adoption). `-q` for silence.
//!
//! **Output format:** `--json` / `--human` / auto-detect.
//! When neither `--json` nor `--human` is passed, the format is auto-detected:
//! human-readable for TTYs, JSON envelopes for piped/redirected stdout.
//! This means agents and CI pipelines get machine-readable output by default.
//! Use `--human` to force human output in a non-TTY context.
//!
//! The `Completions` subcommand ignores the format flags — completions are
//! always plain shell script text.
//!
//! Rationale (DDL-5e98.1.1): the `Sync` subcommand is the entry point for
//! the declared tool environment — exact versions, registry names, legacy
//! import (docs/src/environments.md). DDL-5e98.2.4 adds the `Agents`
//! subcommand group (`ddl agents sync` re-homes foreign managed blocks
//! into per-tool guides) and the `Gc` subcommand (DDL-5e98.1.11).

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use genesis::guide::{CliFormat, CliVerbosity};

/// `ddl gates` subcommands (DDL-9kz.6).
#[derive(Subcommand, Debug)]
pub enum GatesCmd {
    /// Run the repo gate detached with progress streaming — immune to the
    /// harness tool timeout
    #[command(
        after_help = "Examples:\n  ddl gates run\n  ddl gates run --detach\n  ddl gates run -- just ci"
    )]
    Run {
        /// Return the run handle immediately instead of waiting
        #[arg(long)]
        detach: bool,

        /// Seconds to wait before releasing to the run handle; 0 = now
        #[arg(long, default_value_t = 100, value_name = "SECS")]
        wait_secs: u64,

        /// Gate command to run (default: `just ci`, the repo gate)
        #[arg(last = true, value_name = "CMD...")]
        cmd: Vec<String>,
    },

    /// Gate the staged beads closes (DDL-myoo): every ticket transitioning
    /// to closed in the staged `.beads/issues.jsonl` must carry close
    /// evidence — a resolving commit SHA, a `command` → result clause, a
    /// disposition with rationale, or (typed tickets) a substantive reason
    #[command(
        after_help = "Examples:\n  ddl gates close-evidence --staged\n  ddl gates close-evidence --staged --json"
    )]
    CloseEvidence {
        /// Check the index version of `.beads/issues.jsonl` (the hook
        /// context: exactly what this commit will contain)
        #[arg(long, required = true)]
        staged: bool,
    },

    /// Validate a commit message's ticket citation against the tracked
    /// beads store — the standalone commit-msg gate (DDL-c0a9.1)
    #[command(after_help = "Examples:\n  ddl gates commit-citation .git/COMMIT_EDITMSG")]
    CommitCitation {
        /// Commit message file (git commit-msg hooks pass it as {1})
        #[arg(value_name = "MSG_FILE")]
        msg_file: std::path::PathBuf,
    },

    /// Help-snapshot drift gate (DDL-c0a9.18): the committed
    /// `docs/snapshots/ddl-help.txt` must equal the canonical dump of the
    /// root and every subcommand's `--help`. Without `--update` this IS
    /// the gate (hook context): it compares in memory against the snapshot
    /// the commit will carry — index, else HEAD, never the working tree —
    /// and exits 1 on drift. It never writes the repository.
    #[command(
        after_help = "Examples:\n  ddl gates help-snapshot --update\n  ddl gates help-snapshot"
    )]
    HelpSnapshot {
        /// Rewrite docs/snapshots/ddl-help.txt with the canonical dump
        /// (generation mode — the only mode that writes)
        #[arg(long)]
        update: bool,
    },
    /// Prove the managed gates still catch their known-bad fixtures
    /// (DDL-c0a9.4) and the test runners catch a failing test (DDL-c0a9.5
    /// canaries): each fixture/canary is materialised in a scratch repo
    /// outside the working tree and the real command runs against it. A
    /// gate or runner that passes its known-bad fixture is an error
    /// finding (non-zero exit); a missing backing tool is reported
    /// unproven and never fails the run. Verdicts land in
    /// `.ddl/gates/selftest.json`.
    #[command(after_help = "Examples:\n  ddl gates selftest\n  ddl gates selftest --json")]
    Selftest,

    /// Gate this repo against the fleet standard: a gap not accepted in
    /// `.ddl/standard.toml` fails, and so does an acceptance that expired
    /// or whose gap is fixed. Judges committed content only
    #[command(
        after_help = "Examples:\n  ddl gates standard\n  ddl gates standard --adopt --reason \"pre-standard debt\"\n  ddl gates standard --fleet ~/src/charly"
    )]
    Standard(StandardArgs),
}

/// `ddl gates standard` flags.
#[derive(clap::Args, Debug)]
pub struct StandardArgs {
    /// Accept today's gaps into `.ddl/standard.toml`, enrolling the repo
    #[arg(long, requires = "reason")]
    pub adopt: bool,

    /// Why the adopted gaps are acceptable for now
    #[arg(long, requires = "adopt", value_name = "TEXT")]
    pub reason: Option<String>,

    /// Last day the adopted gaps are accepted (default: 90 days out, at
    /// most 180)
    #[arg(long, requires = "adopt", value_name = "YYYY-MM-DD")]
    pub until: Option<chrono::NaiveDate>,

    /// Report every repo directly under DIR; also fails repos that are not
    /// enrolled or whose git hooks do not run in this checkout
    #[arg(long, value_name = "DIR", conflicts_with = "adopt")]
    pub fleet: Option<std::path::PathBuf>,

    /// Skip this repo in the fleet report (repeatable)
    #[arg(long, value_name = "NAME", requires = "fleet")]
    pub exclude: Vec<String>,
}

/// `ddl agents` subcommands (DDL-5e98.2.4).
#[derive(Subcommand, Debug)]
pub enum AgentsCmd {
    /// Re-home foreign managed blocks into per-tool guides: identical
    /// duplicates collapse into one `.ddl/agents/<tool>.md`, conflicting
    /// duplicates stay in place with every variant in
    /// `<tool>.conflict.md`, nested wrappers move as one unit, and the
    /// merged ddl-managed root block is re-rendered with the guide index.
    /// Leaves the changes in the working tree for review; creates no
    /// commit.
    #[command(
        after_help = "Examples:\n  ddl agents sync\n  ddl agents sync --json\n  ddl agents sync --global"
    )]
    Sync {
        /// Install `<tool>-guide` skill stubs into every agent skill
        /// directory found on the machine (shared genesis discovery).
        /// Opt-in (spec § Global Skill Stubs): project-scope sync stays
        /// the default and the only sync `ddl init` runs. Requires
        /// DDL_ALLOW_GLOBAL_SKILL=1 (DDL-uu8) unless --dry-run.
        #[arg(long)]
        global: bool,

        /// Replace same-named files ddl does not own (no ownership stamp,
        /// or stamped by another installer); they are restamped as ddl's.
        #[arg(long)]
        force: bool,

        /// Report the intended changes without writing anything.
        #[arg(long)]
        dry_run: bool,
    },

    /// Per-tool guide-stub currency report (spec § Guide Stub Currency):
    /// re-hash the resolved tool's `agents-doc` output and compare it
    /// against the stub's stamped sha. Verdicts: current, stale, missing,
    /// captured — with a not-installed annotation when the resolved
    /// binary cannot be run. The one currency enforcement point, shared
    /// with `ddl doctor`.
    #[command(after_help = "Examples:\n  ddl agents status\n  ddl agents status --json")]
    Status,

    /// Remove only ddl-installed stubs (spec § Guide Stub Removal):
    /// project `agents-doc` guides (footer-stamped) and global
    /// `<tool>-guide` skill stubs (frontmatter-stamped). Captured guides
    /// and foreign files are never touched; `ddl gc` calls the same
    /// removal for garbage-collected tools.
    #[command(
        after_help = "Examples:\n  ddl agents remove\n  ddl agents remove --tool wai\n  ddl agents remove --json"
    )]
    Remove {
        /// Restrict removal to this one tool's stubs (registry name).
        #[arg(long, value_name = "TOOL")]
        tool: Option<String>,
    },
}

/// dulce-de-leche (ddl) — orchestrate the charly-vibes tool ecosystem.
///
/// One command to install, configure, and update every charly-vibes tool.
#[derive(Parser, Debug)]
#[command(name = "ddl", version, about, long_about = None)]
#[command(propagate_version = true)]
pub struct Args {
    #[command(flatten)]
    pub verbose_quiet: CliVerbosity,

    #[command(flatten)]
    pub format: CliFormat,

    /// Non-interactive mode — use defaults for all prompts
    #[arg(short = 'y', long = "yes", global = true)]
    pub yes: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

impl Args {
    /// Whether `-q`/`--quiet` was passed: only errors should be shown.
    pub fn is_quiet(&self) -> bool {
        self.verbose_quiet.quiet
    }
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Bootstrap the charly-vibes toolset — install, configure, and init
    #[command(
        after_help = "Examples:\n  ddl init            # interactive bootstrap, all tools\n  ddl init --tools wai,dont"
    )]
    Init {
        /// Comma-separated list of tools to install (default: all)
        #[arg(long, value_name = "TOOLS")]
        tools: Option<String>,

        /// Skip tool installation, only configure existing tools
        #[arg(long)]
        no_install: bool,

        /// Wire the end state users actually ask for: lefthook hard gates
        /// (pre-commit: ah check, pretender gate, spk lint, close-evidence;
        /// pre-push: ah check), tool-data .gitignore entries, beads no-db
        /// stamping, and openspec-init-before-ah ordering. Idempotent —
        /// safe to re-run.
        #[arg(long)]
        gates: bool,
    },

    /// Apply the declared tool environment: validate `.ddl/tools.toml`
    /// (exact versions, registry names) or import it from
    /// `versions.ddl.toml`; `--locked` refuses drift without writing.
    #[command(after_help = "Examples:\n  ddl sync\n  ddl sync --json\n  ddl sync --locked")]
    Sync {
        /// Refuse drift instead of writing a changed lock.
        #[arg(long)]
        locked: bool,
    },
    /// Install a single tool by name
    #[command(
        after_help = "Examples:\n  ddl install wai\n  ddl install espectacular   # alias resolves to ah"
    )]
    Install {
        /// Name of the tool to install (all managed tools are listed below;
        /// crate-name aliases like 'espectacular' also resolve)
        tool: String,
        /// Target the global default environment instead of the nearest
        /// repository environment (tool-environments § Explicit global target)
        #[arg(long)]
        global: bool,
    },

    /// Show the charly-vibes tool catalog — what exists, what it does,
    /// how to invoke it
    #[command(after_help = "Examples:\n  ddl catalog\n  ddl catalog --json")]
    Catalog,

    /// Reclaim shared-store space no live environment references
    /// (DDL-5e98.1.11)
    #[command(after_help = "Examples:\n  ddl gc\n  ddl gc --json")]
    Gc,

    /// Agent-docs operations (DDL-5e98.2.4): re-home foreign managed
    /// blocks into per-tool guides under .ddl/agents/
    #[command(after_help = "Examples:\n  ddl agents sync\n  ddl agents sync --json")]
    Agents {
        #[command(subcommand)]
        cmd: AgentsCmd,
    },

    /// Submit a feedback issue to the ddl repository
    #[command(
        after_help = "Examples:\n  ddl feedback bug\n  ddl feedback bug --from-last-error --dry-run"
    )]
    Feedback {
        /// Kind of issue (bug|feature|question|chore)
        kind: String,

        /// Auto-populate the body from the last failed ddl command
        #[arg(long)]
        from_last_error: bool,

        /// Print the issue body and gh command without submitting
        #[arg(long)]
        dry_run: bool,

        /// Override the issue title (wins over derived titles)
        #[arg(long)]
        title: Option<String>,
    },

    /// Show cross-tool health overview
    #[command(after_help = "Examples:\n  ddl status\n  ddl status --json\n  ddl status --refresh")]
    Status {
        /// Re-obtain the repo-status feeds and rewrite `.ddl/status.json`
        /// via the write ordering (podras brief --write, bd export,
        /// record write). Requires `.ddl/manifest.json`.
        #[arg(long)]
        refresh: bool,
    },

    /// Gate operations (DDL-9kz.6)
    #[command(
        after_help = "Examples:\n  ddl gates run\n  ddl gates run --detach\n  ddl gates run -- just ci"
    )]
    Gates {
        #[command(subcommand)]
        cmd: GatesCmd,
    },

    /// Run detailed diagnostics across all tools
    #[command(after_help = "Examples:\n  ddl doctor\n  ddl doctor --fix")]
    Doctor {
        /// Attempt to auto-fix detected issues
        #[arg(long)]
        fix: bool,
        /// Exit non-zero when any repo-hygiene diagnostic (ddl.repo.*) is
        /// at warn/fail level (enforcement gate for CI and fleet sweeps;
        /// the report is still emitted first)
        #[arg(long)]
        strict: bool,
    },

    /// Show versions of ddl and all managed tools
    #[command(after_help = "Examples:\n  ddl version\n  ddl version --check")]
    Version {
        /// Check latest available versions (requires network)
        #[arg(long)]
        check: bool,
    },

    /// Update all tools to the fleet pins — or, with `--latest`, to the
    /// latest releases as declared divergences (version-management § Upgrade
    /// Command)
    #[command(
        after_help = "Examples:\n  ddl upgrade\n  ddl upgrade wai\n  ddl upgrade wai --latest --reason \"canary 2026.12.9\"\n  ddl upgrade --fleet ~/org"
    )]
    Upgrade {
        /// Optional: upgrade a specific tool only
        tool: Option<String>,
        /// Target the global default environment instead of the nearest
        /// repository environment
        #[arg(long)]
        global: bool,
        /// Lock the latest release of each tool as a declared divergence,
        /// instead of the fleet pins (requires --reason)
        #[arg(long)]
        latest: bool,
        /// The divergence reason recorded under [diverge] (required with
        /// --latest)
        #[arg(long)]
        reason: Option<String>,
        /// Upgrade every environment found under the given directories
        #[arg(long, value_name = "DIR")]
        fleet: Vec<std::path::PathBuf>,
    },

    /// Relocate tool state into .ddl/ (one reviewable commit)
    #[command(after_help = "Examples:\n  ddl migrate\n  ddl migrate --local\n  ddl migrate --undo")]
    Migrate {
        /// Undo migration — restore the phase-1 symlinked layout
        #[arg(long)]
        undo: bool,
        /// Finish the relocation in this clone (moves machine-local state,
        /// sets core.hooksPath, creates no commit)
        #[arg(long)]
        local: bool,
        /// Relocate even though git tracks paths under the migration scope
        /// (the refusal names them; the move stays one reviewable commit of
        /// pure renames — DDL-0p6t)
        #[arg(long)]
        force: bool,
    },

    /// Show which .ddl/ is active
    #[command(after_help = "Examples:\n  ddl scope\n  ddl scope --json")]
    Scope,

    /// Guided first-time setup — walk from zero to a verified-initialized
    /// repo via the wizard step machine (pre-flight → migrate → scope →
    /// delegate → verify, backed by the exact `ddl init` code paths)
    #[command(after_help = "Examples:\n  ddl setup\n  ddl setup --no-install")]
    Setup {
        /// Comma-separated list of tools to install (default: all)
        #[arg(long, value_name = "TOOLS")]
        tools: Option<String>,

        /// Skip tool installation, only configure existing tools
        #[arg(long)]
        no_install: bool,
    },

    /// Generate shell completions
    #[command(
        after_help = "Examples:\n  ddl completions bash >> ~/.local/share/bash-completion/completions/ddl\n  ddl completions zsh > \"${fpath[1]}/_ddl\""
    )]
    Completions {
        /// The shell to generate completions for
        #[arg(value_enum)]
        shell: clap_complete::Shell,
    },
}

impl Args {
    /// Comma-separated canonical tool names from MANAGED_TOOLS — the single
    /// source of truth for help examples (DDL-6zn.8). Hardcoded example
    /// lists drifted twice (fotos-mcp/fabbro stale, vampiro/specodelic
    /// missing); generated lines cannot drift.
    pub fn managed_tools_line() -> String {
        let names: Vec<&str> = crate::platform::MANAGED_TOOLS
            .iter()
            .map(|t| t.name)
            .collect();
        names.join(", ")
    }

    /// Parse CLI args; help text is GENERATED from MANAGED_TOOLS.
    pub fn parse_or_exit() -> Self {
        let mut cmd = Args::command();
        let tools_line = Self::managed_tools_line();
        // DDL-uu8 (SEC-04): the execution scopes of the install plan are
        // disclosed in the help text so their authorization requirements are
        // discoverable before running.
        let scopes_note = "Execution scopes (restricted-privilege policy): children run with \
                           an allowlisted environment; set \
                           DDL_ALLOW_UNRESTRICTED_CHILD_ENV=1 to restore the legacy \
                           inherited environment. Global skill installs write outside \
                           this project and require DDL_ALLOW_GLOBAL_SKILL=1."
            .to_string();
        cmd = cmd.mut_subcommand("install", |c| {
            c.after_help(format!(
                "Examples:\n  ddl install wai\n  ddl install espectacular   # alias resolves to ah\n\n\
                 Managed tools: {tools_line}\n\
                 Crate-name aliases resolve to their tool (e.g. \
                 'espectacular' → ah). Run `ddl catalog` for descriptions \
                 and install methods.\n\n{scopes_note}"
            ))
        });
        cmd = cmd.mut_subcommand("init", |c| {
            c.after_help(format!(
                "Examples:\n  ddl init            # interactive bootstrap, all tools\n  ddl init --tools wai,dont\n\n\
                 --tools accepts a comma-separated subset (default: all): {tools_line}\
                 \n\n{scopes_note}"
            ))
        });
        let matches = cmd.get_matches();
        Args::from_arg_matches(&matches).unwrap_or_else(|e| e.exit())
    }

    /// Convenience: is JSON output requested or auto-detected?
    pub fn is_json(&self) -> bool {
        self.format.is_json()
    }

    /// Comma-separated, trimmed, non-empty tool names from a `--tools`
    /// value (shared shape with `Init::tools` parsing).
    fn parse_tools(tools: Option<&str>) -> Vec<String> {
        tools
            .map(|raw| {
                raw.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// SetupWizard entry point (openspec add-setup-wizard-onboarding §2.2).
    ///
    /// Runs the five-step machine from `src/setup_wizard.rs` (pre-flight →
    /// migrate? → scope → delegate to init/install paths → verify) through
    /// the production [`crate::setup_wizard::InitPathsDelegate`] — the same
    /// code paths `ddl init` uses, never a fork. The JSON envelope carries
    /// the per-step outcomes plus the machine verdict and resume summary,
    /// still identifying itself via `data.command == "setup"` with the
    /// JSON envelope for the setup wizard: one document with per-step outcomes.
    /// Envelope-level ok stays true: the command ran and reported. The machine
    /// verdict lives in data.ok; the exit code carries failure (below) and main
    /// routes the error envelope to stderr, so stdout keeps exactly one JSON
    /// document.
    fn setup_json_report(
        report: &crate::setup_wizard::WizardReport,
        parsed_tools: Vec<String>,
        no_install: bool,
        yes: bool,
    ) -> crate::error::Result<()> {
        let steps: Vec<serde_json::Value> = report
            .steps
            .iter()
            .map(|s| {
                serde_json::json!({
                    "step": s.step.label(),
                    "status": s.status,
                    "failures": s.failures,
                    "detail": s.detail,
                })
            })
            .collect();
        let data = serde_json::json!({
            "command": "setup",
            "tools": parsed_tools,
            "no_install": no_install,
            "yes": yes,
            "steps": steps,
            "ok": report.ok,
            "resume_summary": report.resume_summary,
        });
        let json_str = crate::output::json_output(
            crate::VERSION,
            true,
            genesis::envelope::EnvelopeKind::Info,
            data,
            vec![],
            vec![],
        )?;
        println!("{json_str}");
        Ok(())
    }

    /// Human report for the setup wizard: per-step ✓/✗ plus the resume summary.
    fn setup_human_report(report: &crate::setup_wizard::WizardReport) {
        println!("ddl setup — guided setup wizard");
        for step in &report.steps {
            if step.status == "ok" {
                println!("  ✓ {}", step.step.label());
            } else {
                println!("  ✗ {}", step.step.label());
                for f in &step.failures {
                    println!("      {} — {}", f.subject, f.message);
                }
            }
        }
        if !report.resume_summary.is_empty() {
            println!();
            println!("Setup did not finish — resume manually or re-run:");
            for line in &report.resume_summary {
                println!("{line}");
            }
        }
    }

    /// Run the guided setup wizard.
    ///
    /// Orchestrates the five wizard steps via
    /// the production [`crate::setup_wizard::InitPathsDelegate`] — the same
    /// code paths `ddl init` uses, never a fork. The JSON envelope carries
    /// the per-step outcomes plus the machine verdict and resume summary,
    /// still identifying itself via `data.command == "setup"` with the
    /// flag passthrough (pinned by tests/setup_command.rs). Step failures
    /// keep init's exit-non-zero contract.
    pub fn cmd_setup(
        tools: Option<String>,
        no_install: bool,
        yes: bool,
        args: &Args,
    ) -> crate::error::Result<()> {
        use crate::setup_wizard::{InitPathsDelegate, SetupWizard, WizardConfig};

        let platform = crate::platform::Platform::detect().ok_or_else(|| {
            crate::error::DdlError::UnsupportedPlatform("Could not detect platform".to_string())
        })?;

        let parsed_tools = Self::parse_tools(tools.as_deref());
        let verbose = args.verbose_quiet.raw_count() >= 1;
        // Same non-interactive rule as cmd_init's init cascade: -y or JSON.
        let non_interactive = yes || args.is_json();

        let ddl_dir = crate::dot_ddl::DdlDir::find_or_create()?;
        let mut delegate =
            InitPathsDelegate::new(ddl_dir, platform, no_install, verbose, non_interactive);
        let config = WizardConfig {
            tools: parsed_tools.clone(),
            no_install,
            yes,
        };
        let report = SetupWizard::new(config, &mut delegate).run();

        if args.is_json() {
            Self::setup_json_report(&report, parsed_tools, no_install, yes)?;
        } else {
            Self::setup_human_report(&report);
        }

        if !report.ok {
            return Err(crate::error::DdlError::PartialFailure);
        }
        Ok(())
    }

    /// Convenience: is human output requested or auto-detected?
    pub fn is_human(&self) -> bool {
        self.format.is_human()
    }
}
