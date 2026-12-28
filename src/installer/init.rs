//! Tool init commands, PATH wiring, and install reconciliation.
//!
//! Rationale (DDL-5e98.2.4): the repo-setup block writer and the per-tool
//! init step both run `agent_docs::sync_agents`, so a managed block any
//! tool (re-)writes into root `AGENTS.md`/`CLAUDE.md` is re-homed into its
//! guide before the cascade ends (spec § Tool re-inserts its block).

use super::*;
use crate::dot_ddl::DdlDir;
use crate::error::{DdlError, Result};
use crate::platform::{MANAGED_TOOLS, Os, Platform, Tool};
use std::path::{Path, PathBuf};
use std::process::Command;

/// A tool-init step that failed during the cascade.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitFailure {
    pub tool: String,
    pub detail: String,
}

/// The init command for a tool, if it has one.
///
/// `non_interactive` selects prompt-free variants: wizards (pretender) would
/// otherwise leak interactive prompt text into `--yes` output, and config
/// prompts (openspec, bd) would hang CI.
///
/// Tools without an init command (fotos-mcp, incitaciones, turu) return None
/// — ddl must skip them silently, never invoke a bogus `init` subcommand.
pub fn init_command(
    tool_name: &str,
    non_interactive: bool,
) -> Option<(&'static str, Vec<&'static str>)> {
    let (cmd, args): (&'static str, &[&'static str]) = match tool_name {
        "wai" => ("wai", &["init"]),
        // `dont init` first: `prime` fails when no .dont/ project exists yet.
        "dont" => ("dont", &["init"]),
        "ah" => ("ah", &["init"]),
        "pretender" if non_interactive => ("pretender", &["init", "--non-interactive"]),
        "pretender" => ("pretender", &["init"]),
        "testaruda" => ("testaruda", &["init"]),
        "vampiro" => ("vampiro", &["init"]),
        // bd init is interactive by default; --non-interactive skips prompts
        // (auto-skips Claude hooks when stdout is not a TTY).
        "bd" => ("bd", &["init", "--non-interactive"]),
        // openspec init scaffolds openspec/ and prompts for AI-tool config;
        // --tools none is the prompt-free artifact-only fallback. The
        // version-aware variant (`openspec_init_args`, DDL-qfv) is selected in
        // `run_tool_init`, which alone knows the installed version. openspec
        // 1.0.0 (PR #578) retired the `OPENSPEC:START` managed block, so ddl
        // does not expect it and never re-creates it. Do NOT run `openspec
        // update` from this cascade: it rewrites the repo's committed
        // `.agents/skills/openspec-*` files and prints tool-detection output,
        // so migration stays an explicit, per-repo step (DDL-ehu).
        "openspec" => ("openspec", &["init", "--tools", "none"]),
        "specodelic" => ("specodelic", &["doctor"]),
        _ => return None,
    };
    Some((cmd, args.to_vec()))
}

/// Arguments for `openspec init`, chosen from the *installed* openspec
/// version (DDL-qfv).
///
/// openspec 2.1 added `--scope project`, the only mode that installs project
/// skills inside the repo. An unscoped `--tools agents` init on 2.1 writes
/// machine-global skills under `~/.config/agents/skills`, so ddl refuses to
/// ever emit one: `--tools agents` and `--scope project` travel together
/// here by construction. Older (2.0 has no `--scope`) or unparseable
/// versions keep the prompt-free artifact-only `--tools none` init.
pub fn openspec_init_args(version: Option<&str>) -> Vec<&'static str> {
    openspec_init_args_for(version.and_then(parse_major_minor))
}

/// Core of [`openspec_init_args`] over an already-parsed `major.minor`, so
/// the single `--version` probe is parsed once per init.
fn openspec_init_args_for(parsed: Option<(u64, u64)>) -> Vec<&'static str> {
    if parsed.is_some_and(openspec_supports_project_scope) {
        vec!["init", "--tools", "agents", "--scope", "project"]
    } else {
        vec!["init", "--tools", "none"]
    }
}

/// Whether `major.minor` is 2.1 or newer — the first openspec releases
/// whose `init` accepts `--scope project`.
fn openspec_supports_project_scope((major, minor): (u64, u64)) -> bool {
    major > 2 || (major == 2 && minor >= 1)
}

/// Whether a parsed openspec version predates project-scoped skill installs.
/// Unparseable output is not a version gap: it takes the same safe
/// `--tools none` fallback without claiming the tool is old.
fn openspec_predates_project_scope((major, minor): (u64, u64)) -> bool {
    major < 2 || (major == 2 && minor < 1)
}

/// Minimal `major.minor` parse for `<tool> --version` output: the first run
/// of ASCII digits starts the version, so prefixes (`openspec `, `v`) and
/// suffixes (`-beta`, trailing words) are tolerated. Deliberately not a
/// semver dependency — only the 2.1 threshold is needed.
fn parse_major_minor(version: &str) -> Option<(u64, u64)> {
    let rest = &version[version.find(|c: char| c.is_ascii_digit())?..];
    let mut fields = rest.split('.');
    let major = leading_digits(fields.next()?)?;
    let minor = leading_digits(fields.next().unwrap_or(""))?;
    Some((major, minor))
}

/// Parse the leading ASCII-digit run of a version field without allocating.
fn leading_digits(field: &str) -> Option<u64> {
    let len = field.bytes().take_while(|b| b.is_ascii_digit()).count();
    if len == 0 {
        None
    } else {
        field[..len].parse().ok()
    }
}

/// `dir` prepended to an inherited PATH (so freshly downloaded binaries in
/// `~/.ddl/bin` can be initialized and find their own siblings).
pub fn prepend_path(
    dir: &std::path::Path,
    existing: Option<&std::ffi::OsStr>,
) -> std::ffi::OsString {
    let mut paths = vec![dir.to_path_buf()];
    if let Some(rest) = existing
        .filter(|p| !p.is_empty())
        .map(std::env::split_paths)
    {
        paths.extend(rest);
    }
    std::env::join_paths(paths).unwrap_or_else(|_| dir.as_os_str().to_os_string())
}

/// Human-readable resume lines for failed init steps: what failed and the
/// exact command(s) to finish manually (or via a selective re-run).
pub fn resume_summary(failures: &[InitFailure]) -> Vec<String> {
    failures
        .iter()
        .map(|f| {
            let (cmd, args) =
                init_command(&f.tool, false).unwrap_or((f.tool.as_str(), Vec::new()));
            let manual = args.iter().fold(cmd.to_string(), |acc, a| format!("{acc} {a}"));
            format!(
                "  ✗ {} init failed: {}\n      finish with: {}\n      or re-run: ddl init --tools {}",
                f.tool, f.detail, manual, f.tool
            )
        })
        .collect()
}

// ── Init-side repo setup (DDL-fw7) ────────────────────────────────────

/// Make `ddl init` the canonical per-repo setup entry point.
///
/// Three idempotent pieces the doctor used to only *hint* at (DDL-6zn.5):
///
/// 1. write ddl's own managed block into AGENTS.md (`agents_block()`,
///    genesis::aix provenance-aware format) — agents_hand-wiring what init
///    should wire was the dominant setup friction;
/// 2. reconcile pre-existing tool installs into `.ddl/manifest.json` —
///    doctor flagged "not tracked in manifest" with no fix;
/// 3. scaffold `versions.ddl.toml` from the fleet pin
///    ([`crate::manifest::FLEET_VERSIONS_PIN`]) when absent and not
///    superseded — doctor hinted "CI installs are unpinned" but never
///    created it. A repo that already declares `.ddl/tools.toml` gets no
///    scaffold: the declaration supersedes the legacy file (DDL-abwi), and
///    re-scaffolding after `ddl migrate` retired it would resurrect the
///    file on every init pass.
///
/// The repo root is the enclosing git root (the `ddl.repo.*` doctor checks
/// key off the same boundary); a plain directory without git falls back to
/// the cwd, matching `DdlDir::find_or_create`. Failures are reported but
/// never abort the whole init: they are advisory setup gaps, not install
/// failures.
pub fn init_repo_setup(ddl_dir: &mut DdlDir, verbose: bool) {
    let repo_root = repo_root();

    match ensure_agents_block(&repo_root) {
        Ok(true) => eprintln!("  ✓ AGENTS.md: DDL managed block written"),
        Ok(false) => verbose_print(verbose, "AGENTS.md: DDL managed block already present"),
        Err(e) => eprintln!("  ⚠ could not write DDL managed block to AGENTS.md: {e}"),
    }

    match scaffold_versions_pin(&repo_root) {
        Ok(true) => eprintln!("  ✓ versions.ddl.toml: scaffolded from the fleet pin"),
        Ok(false) => verbose_print(
            verbose,
            "versions.ddl.toml: already present or superseded by .ddl/tools.toml",
        ),
        Err(e) => eprintln!("  ⚠ could not scaffold versions.ddl.toml: {e}"),
    }

    match reconcile_existing_installs(ddl_dir) {
        Ok(reconciled) if reconciled.is_empty() => {
            verbose_print(verbose, "manifest: no pre-existing installs to reconcile")
        }
        Ok(reconciled) => eprintln!(
            "  ✓ manifest: reconciled pre-existing installs ({})",
            reconciled.join(", ")
        ),
        Err(e) => eprintln!("  ⚠ could not reconcile manifest: {e}"),
    }
}

/// The repo root for init's repo-scoped setup files: the enclosing git
/// root, or the cwd when there is none (same fallback semantics as
/// `DdlDir::find_or_create`).
pub(crate) fn repo_root() -> PathBuf {
    crate::diagnostics::find_git_root(Path::new(".")).unwrap_or_else(|| PathBuf::from("."))
}

/// Run `ddl agents sync` at `repo_root` (DDL-5e98.2.4): re-home foreign
/// managed blocks into `.ddl/agents/<tool>.md` guides, collapse identical
/// duplicates, park conflicting variants in `<tool>.conflict.md`, and
/// render the merged ddl-managed block (DDL-5e98.2.1) with the guide
/// index. Returns `Ok(false)` when nothing changed (idempotent); every
/// file content is rendered before writing, so an over-budget render
/// writes nothing and returns `Err`.
pub fn ensure_agents_block(repo_root: &Path) -> Result<bool> {
    Ok(crate::agent_docs::sync_agents(repo_root)?.changed())
}

/// Locate the session-protocol span in AGENTS.md text: `(text, begin,
/// byte-len of the span body up to (exclusive) the END marker's start)`.
/// `None` when the START or END marker is absent.
fn find_session_span(text: Option<&str>) -> Option<(&str, usize, usize)> {
    let text = text?;
    let begin = text.find(crate::SESSION_PROTOCOL_MARKER)?;
    let end_idx = text[begin..].find("<!-- SESSION-PROTOCOL:END -->")?;
    Some((text, begin, end_idx))
}

/// What [`ensure_session_protocol_block`] did to the AGENTS.md span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionProtocolChange {
    /// Block appended (no AGENTS.md before, or no span in it).
    Written,
    /// A drifted span was rewritten in place (DDL-9kz.1 drift contract).
    Rewritten,
    /// Span present and byte-identical to the canonical block.
    Unchanged,
}

/// Write the harness-agnostic session-close protocol block (DDL-9kz.1)
/// into AGENTS.md at `repo_root`.
///
/// Managed-block discipline: idempotent (byte-identical re-runs change
/// nothing), drift-detectable (the ddl.repo.blocks doctor check flags a
/// span whose body no longer matches [`crate::session_protocol_block`]),
/// self-owned — a drifted span is rewritten in place on the next wiring
/// run. When no AGENTS.md exists the file is created; otherwise the block
/// is appended at the end of the file, next to the other managed blocks.
pub fn ensure_session_protocol_block(repo_root: &Path) -> Result<SessionProtocolChange> {
    let path = repo_root.join("AGENTS.md");
    let existing = path
        .exists()
        .then(|| std::fs::read_to_string(&path))
        .transpose()
        .map_err(DdlError::Io)?;
    // The ritual follows the repository's relocation state (task 6.2):
    // `.ddl/beads/` present renders the relocated tracker paths.
    let block = crate::session_protocol_block_for(repo_root);

    if let Some((text, begin, end_idx)) = find_session_span(existing.as_deref()) {
        let end = "<!-- SESSION-PROTOCOL:END -->";
        let span_end = begin + end_idx + end.len();
        let current = &text[begin..span_end];
        if current == block {
            return Ok(SessionProtocolChange::Unchanged);
        }
        // Self-owned: rewrite the drifted span in place.
        let mut rewritten = String::with_capacity(text.len());
        rewritten.push_str(&text[..begin]);
        rewritten.push_str(&block);
        rewritten.push_str(&text[span_end..]);
        std::fs::write(&path, rewritten).map_err(DdlError::Io)?;
        return Ok(SessionProtocolChange::Rewritten);
    }

    // Absent span: create the file or append the block at the end.
    let mut text = existing.unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&block);
    text.push('\n');
    std::fs::write(&path, text).map_err(DdlError::Io)?;
    Ok(SessionProtocolChange::Written)
}

/// START marker of the canonical beads-semantics block in AGENTS.md
/// (DDL-4jvz task 3.3). Same genesis::aix `<!-- NAME:START -->` wrapping
/// as the other managed blocks; shared so the writer (gates wiring), the
/// drift check (`detect_beads_semantics_block_problems`), and the block
/// text can never drift apart unnoticed.
pub const BEADS_SEMANTICS_MARKER: &str = "<!-- BEADS-SEMANTICS:START -->";

/// Generate the canonical beads storage-semantics block (DDL-4jvz task
/// 3.3). The wording is binding: the live bd database is per-machine;
/// `.beads/issues.jsonl` is the committed export (an output of `bd
/// export`); git is the sync mechanism — no dolt remote, no `bd dolt
/// push/pull`. It deliberately does NOT say the export is the "source of
/// truth" — the doctor's beads-block check (later phase) flags that
/// phrasing as contradictory.
pub fn beads_semantics_block() -> String {
    genesis::aix::agents_block(
        "BEADS-SEMANTICS",
        r#"
## Beads storage semantics

- The live bd database is per-machine — it is never committed.
- `.beads/issues.jsonl` is the committed export, an output of `bd export`.
- Git is the sync mechanism: commit and pull/push the export like any
  tracked file. There is no dolt remote and no `bd dolt push`/`bd dolt pull`.
"#,
    )
}

/// What [`ensure_beads_semantics_block`] did to the AGENTS.md span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeadsSemanticsChange {
    /// Block appended (no AGENTS.md before, or no span in it).
    Written,
    /// A drifted span was rewritten in place (e.g. one edited to claim
    /// `.beads/issues.jsonl` is the source of truth).
    Rewritten,
    /// Span present and byte-identical to the canonical block.
    Unchanged,
}

/// Locate the beads-semantics span in AGENTS.md text: `(text, begin,
/// byte-len of the span body up to (exclusive) the END marker's start)`.
/// `None` when the START or END marker is absent.
fn find_beads_semantics_span(text: Option<&str>) -> Option<(&str, usize, usize)> {
    let text = text?;
    let begin = text.find(BEADS_SEMANTICS_MARKER)?;
    let end_idx = text[begin..].find("<!-- BEADS-SEMANTICS:END -->")?;
    Some((text, begin, end_idx))
}

/// Write the canonical beads storage-semantics block (DDL-4jvz task 3.3)
/// into AGENTS.md at `repo_root`.
///
/// Managed-block discipline, identical to
/// [`ensure_session_protocol_block`]: idempotent (byte-identical re-runs
/// change nothing), drift-detectable
/// (`detect_beads_semantics_block_problems`), self-owned — a drifted span
/// (including one claiming the export is the source of truth) is rewritten
/// in place on the next wiring run. When no AGENTS.md exists the file is
/// created; otherwise the block is appended at the end of the file, next
/// to the other managed blocks.
pub fn ensure_beads_semantics_block(repo_root: &Path) -> Result<BeadsSemanticsChange> {
    let path = repo_root.join("AGENTS.md");
    let existing = path
        .exists()
        .then(|| std::fs::read_to_string(&path))
        .transpose()
        .map_err(DdlError::Io)?;
    let block = beads_semantics_block();

    if let Some((text, begin, end_idx)) = find_beads_semantics_span(existing.as_deref()) {
        let end = "<!-- BEADS-SEMANTICS:END -->";
        let span_end = begin + end_idx + end.len();
        let current = &text[begin..span_end];
        if current == block {
            return Ok(BeadsSemanticsChange::Unchanged);
        }
        // Self-owned: rewrite the drifted span in place.
        let mut rewritten = String::with_capacity(text.len());
        rewritten.push_str(&text[..begin]);
        rewritten.push_str(&block);
        rewritten.push_str(&text[span_end..]);
        std::fs::write(&path, rewritten).map_err(DdlError::Io)?;
        return Ok(BeadsSemanticsChange::Rewritten);
    }

    // Absent span: create the file or append the block at the end.
    let mut text = existing.unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&block);
    text.push('\n');
    std::fs::write(&path, text).map_err(DdlError::Io)?;
    Ok(BeadsSemanticsChange::Written)
}

/// Scaffold `versions.ddl.toml` at `repo_root` from the fleet pin when the
/// repo has none. Returns `Ok(false)` when a pins file already exists —
/// a repo's committed pins are its own source of truth and are never
/// overwritten by init — or when `.ddl/tools.toml` declares the pins
/// already (DDL-abwi: the declaration supersedes the legacy file, so a
/// repo that retired it keeps it retired).
pub fn scaffold_versions_pin(repo_root: &Path) -> Result<bool> {
    let path = repo_root.join("versions.ddl.toml");
    if path.exists() || repo_root.join(".ddl/tools.toml").exists() {
        return Ok(false);
    }
    std::fs::write(&path, crate::manifest::FLEET_VERSIONS_PIN).map_err(DdlError::Io)?;
    Ok(true)
}

/// Reconcile pre-existing tool installs into the per-repo manifest.
///
/// For every managed tool that is installed (on PATH) but not tracked in
/// `.ddl/manifest.json`, record an `installed` entry with the probed
/// version and a reconciled source. Returns the reconciled tool names.
/// This is inventory bookkeeping only — it never touches the install or
/// verification protocol (DDL-yts/5bs/uu8 territory).
pub fn reconcile_existing_installs(ddl_dir: &mut DdlDir) -> Result<Vec<String>> {
    let mut reconciled = Vec::new();
    for tool in MANAGED_TOOLS {
        if !is_tool_installed(tool.name) || ddl_dir.manifest.is_installed(tool.name) {
            continue;
        }
        let version = get_installed_version(tool.name).unwrap_or_else(|| "unknown".to_string());
        ddl_dir.record_installed(
            tool.name,
            &version,
            "pre-existing install (reconciled by ddl init)",
        )?;
        reconciled.push(tool.name.to_string());
    }
    Ok(reconciled)
}

/// Run a tool's init command after installation.
/// Prepare the init child command: resolve PATH vs .ddl/bin destination,
/// apply args, and enforce the restricted child environment with the ddl
/// bin dir prepended (DDL-uu8: downloaded tools see their siblings;
/// override wins over the allowlist).
fn build_tool_init_command<S: AsRef<std::ffi::OsStr>>(
    tool: &Tool,
    cmd: &str,
    args: &[S],
    on_path: bool,
    at_dest: Option<std::path::PathBuf>,
) -> Result<Command> {
    let mut command = if on_path {
        Command::new(cmd)
    } else {
        Command::new(at_dest.expect("checked at_dest_exists above"))
    };
    command.args(args);
    // DDL-3jm9.3: a repo whose store moved to `.ddl/beads/` must not gain a
    // second store — point bd's init subprocess at the relocated store.
    // Passed as a child-policy OVERRIDE: apply_child_policy replaces the
    // inherited environment with its allowlist, so `command.env(...)` set
    // beforehand is silently dropped.
    let mut overrides: Vec<(&str, std::ffi::OsString)> = Vec::new();
    if tool.name == "bd"
        && let Some(cwd) = std::env::current_dir().ok()
        && let Some(dest) = bd_store_birth_override(&cwd)
    {
        overrides.push(("BEADS_DIR", dest.into_os_string()));
    }
    if let Some(bin_dir) = ddl_bin_dir() {
        overrides.push((
            "PATH",
            prepend_path(&bin_dir, std::env::var_os("PATH").as_deref()),
        ));
    }
    apply_child_policy(&mut command, ExecutionScope::ToolInit, &overrides).map_err(|e| {
        DdlError::InstallFailed(format!("{} init rejected by child policy: {e}", tool.name))
    })?;
    Ok(command)
}

/// Where `bd init` should birth its store, if ddl must steer it
/// (dulce-de-leche#157 posture: migration should not be necessary on
/// setup — fresh repos are born relocated).
///
/// - relocated repo → `.ddl/beads` (DDL-3jm9.3: never gain a second store)
/// - fresh repo (no store anywhere) → `.ddl/beads`: nothing is tracked
///   yet, so birthing relocated costs nothing and a later `ddl migrate
///   --force` becomes unnecessary
/// - existing root store (`.beads/` present, not relocated) → `None`: the
///   user's store is where it is; creating `.ddl/beads` beside it would
///   manufacture the second-store hazard this override exists to prevent
///   (relocation of that repo stays `ddl migrate`'s reviewable commit)
fn bd_store_birth_override(cwd: &std::path::Path) -> Option<std::path::PathBuf> {
    let dest = cwd.join(".ddl").join("beads");
    if crate::bd_relocated(cwd) || !cwd.join(".beads").exists() {
        Some(dest)
    } else {
        None
    }
}

/// Print the success line for a finished init child.
fn report_init_success(tool_name: &str, output: &std::process::Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let first_line = stdout.lines().next().unwrap_or("");
    if !first_line.is_empty() {
        eprintln!("  ✓ {} initialized: {}", tool_name, first_line);
    } else {
        eprintln!("  ✓ {} initialized", tool_name);
    }
}

/// DDL-6zn.3: init failures are no longer advisory warnings — the cascade
/// collects them and the run exits with a resume summary, instead of
/// silently leaving the repo half-configured.
fn init_exit_code_error(tool_name: &str, output: &std::process::Output) -> DdlError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    eprintln!(
        "  ✗ {} init exited with code {}: {}",
        tool_name,
        output.status.code().unwrap_or(-1),
        stderr.lines().next().unwrap_or("unknown error")
    );
    DdlError::InstallFailed(format!(
        "{} init exited with code {}: {}",
        tool_name,
        output.status.code().unwrap_or(-1),
        stderr.lines().next().unwrap_or("unknown error")
    ))
}

/// Read the resolved init binary's `--version` first line. Runs under the
/// same restricted child policy and output/time budgets as the init itself;
/// a missing or unparseable probe degrades to the safe `--tools none` args.
fn probe_tool_init_version(
    tool: &Tool,
    cmd: &str,
    on_path: bool,
    at_dest: Option<PathBuf>,
) -> Option<String> {
    let mut probe = build_tool_init_command(tool, cmd, &["--version"], on_path, at_dest).ok()?;
    let output = run_child_captured(&mut probe, child_deadline()).ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.lines().next().map(|line| line.trim().to_string())
}

pub fn run_tool_init(tool: &Tool, verbose: bool, non_interactive: bool) -> Result<()> {
    let Some((cmd, default_args)) = init_command(tool.name, non_interactive) else {
        return Ok(()); // tool has no init command — skip silently
    };

    // Check if tool is on PATH; if not, probe its .ddl/bin destination
    // directly (DDL-6zn.3: freshly downloaded binaries are not on PATH yet —
    // the old code skipped their init with only a hint).
    let on_path = is_tool_installed(cmd);
    let at_dest = Platform::detect().map(|p| binary_dest_path(tool, &p));
    let at_dest_exists = at_dest.as_ref().is_some_and(|p| p.is_file());
    if !on_path && !at_dest_exists {
        eprintln!("  ⚠ {} not found on PATH — skipping init", cmd);
        return Ok(());
    }

    // openspec is version-aware (DDL-qfv): only 2.1+ gets project skills,
    // and only ever explicitly scoped to the project — an unscoped init on
    // 2.1 writes machine-global `~/.config/agents/skills`.
    let mut args = default_args;
    if tool.name == "openspec" {
        let version = probe_tool_init_version(tool, cmd, on_path, at_dest.clone());
        let parsed = version.as_deref().and_then(parse_major_minor);
        if let (Some(v), Some(parsed)) = (version.as_deref(), parsed)
            && openspec_predates_project_scope(parsed)
        {
            let shown = v.strip_prefix("openspec").map_or(v, str::trim);
            eprintln!(
                "  ⚠ openspec {shown} has no project-scoped skill install: project \
                 skills need openspec 2.1+ (2.0 has no --scope); running \
                 `openspec init --tools none`. ddl never runs the command \
                 unscoped because an unscoped 2.1 init writes machine-global \
                 ~/.config/agents/skills."
            );
        }
        args = openspec_init_args_for(parsed);
    }

    verbose_print(verbose, &format!("running: {} init", cmd));

    let mut command = build_tool_init_command(tool, cmd, &args, on_path, at_dest)?;

    // DDL-1z1: the init child runs under the runtime and captured-output
    // budgets — a hung or flooding init child is killed (with its process
    // group) and the budget is named in the failure, which feeds the resume
    // summary and JSON diagnostics.
    let output = run_child_captured(&mut command, init_deadline_for(tool.name))?;

    // DDL-5e98.2.4: the tool's init may have (re-)written its managed block
    // into root AGENTS.md/CLAUDE.md — re-home it before the cascade moves
    // on. Advisory like the repo-setup pass: a sync failure never fails the
    // tool's init.
    if let Err(e) = crate::agent_docs::sync_agents(&repo_root()) {
        eprintln!(
            "  ⚠ agents sync after {} init failed (advisory): {e}",
            tool.name
        );
    }

    if output.status.success() {
        report_init_success(tool.name, &output);
        Ok(())
    } else {
        Err(init_exit_code_error(tool.name, &output))
    }
}

/// The shells `ddl init` wires PATH for (DDL-5e98.1.18, spec
/// tool-environments § Shim PATH Precedence).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
}

/// The shell whose profile receives PATH lines: `$SHELL` on unix (the
/// basename decides), PowerShell always on Windows, and a `.zshrc`-exists
/// fallback when `$SHELL` is unset or unrecognized.
pub fn detect_shell() -> Shell {
    if cfg!(windows) {
        return Shell::PowerShell;
    }
    if let Ok(shell) = std::env::var("SHELL") {
        let base = shell.rsplit('/').next().unwrap_or(&shell);
        if base.contains("zsh") {
            return Shell::Zsh;
        }
        if base.contains("fish") {
            return Shell::Fish;
        }
        if base.contains("pwsh") || base.contains("powershell") {
            return Shell::PowerShell;
        }
        if base.contains("bash") {
            return Shell::Bash;
        }
    }
    if dirs::home_dir().is_some_and(|h| h.join(".zshrc").exists()) {
        Shell::Zsh
    } else {
        Shell::Bash
    }
}

/// The shell's profile file, anchored on the home directory (bash/zsh rc,
/// fish config, PowerShell `$PROFILE`).
pub fn profile_path(shell: Shell) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    Some(match shell {
        Shell::Bash => home.join(".bashrc"),
        Shell::Zsh => home.join(".zshrc"),
        Shell::Fish => home.join(".config").join("fish").join("config.fish"),
        Shell::PowerShell => home
            .join("Documents")
            .join("PowerShell")
            .join("Microsoft.PowerShell_profile.ps1"),
    })
}

/// The exact PATH line that puts `dir` ahead of every other tool directory
/// on PATH — the line doctor names and `ddl init --yes` appends.
pub fn path_line(shell: Shell, dir: &Path) -> String {
    let dir = dir.to_string_lossy();
    match shell {
        Shell::Bash | Shell::Zsh => format!("export PATH=\"{dir}:$PATH\""),
        Shell::Fish => format!("fish_add_path --prepend \"{dir}\""),
        Shell::PowerShell => format!("$env:PATH = \"{dir};$env:PATH\""),
    }
}

/// Shim PATH precedence at init time (DDL-5e98.1.18): whenever the shims
/// directory does not lead the tool directories on PATH, print the exact
/// PATH line for the detected shell (human output) — and with `--yes`,
/// append it to the shell's profile idempotently in every output mode, so
/// a non-interactive `ddl init --yes` still wires the profile. The append
/// only fires once the shims directory exists, so a profile line never
/// points at a directory that is not there yet.
pub fn ensure_shims_lead_path(args: &crate::cli::Args) -> Result<()> {
    let Ok(home) = crate::store::ddl_home() else {
        return Ok(());
    };
    let shims = crate::store::shims_dir(&home);
    let shadow = crate::platform::first_shim_shadow(&shims);
    let on_path = std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir == shims));
    if shadow.is_none() && on_path {
        return Ok(());
    }
    let shell = detect_shell();
    let line = path_line(shell, &shims);
    if !args.is_json() {
        match &shadow {
            Some(dir) => println!(
                "  ⚠ {} holds managed tools ahead of the shims directory {} — \
                 bare tool calls resolve the stray binary, not the locked one",
                dir.display(),
                shims.display()
            ),
            None => println!(
                "  ⚠ the shims directory {} is not on PATH — managed tools \
                 resolve without the lock",
                shims.display()
            ),
        }
        println!("     add: {line}");
    }
    if args.yes
        && shims.is_dir()
        && let Some(profile) = profile_path(shell)
    {
        append_profile_line(&profile, &line)?;
        if !args.is_json() {
            println!("  ✓ PATH line added to {}", profile.display());
        }
    }
    Ok(())
}

/// Append `line` to the shell profile, creating the file (and its parent
/// directories) when absent, and leaving a profile that already carries
/// the line byte-identical.
fn append_profile_line(profile: &Path, line: &str) -> Result<()> {
    if let Some(parent) = profile.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let existing = std::fs::read_to_string(profile).unwrap_or_default();
    if existing.lines().any(|l| l.trim() == line) {
        return Ok(());
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile)?;
    if !existing.is_empty() && !existing.ends_with('\n') {
        writeln!(file)?;
    }
    writeln!(file, "{line}")?;
    Ok(())
}

pub(crate) fn ensure_on_path(dir: &Path, platform: &Platform) -> Result<()> {
    let dir_str = dir.to_string_lossy().to_string();

    if let Some(paths) = std::env::var_os("PATH") {
        for path in std::env::split_paths(&paths) {
            if path == dir {
                return Ok(());
            }
        }
    }

    match platform.os {
        Os::Windows => {
            eprintln!("  ⚠ Add {} to your PATH environment variable", dir_str);
            eprintln!("     set PATH=%PATH%;{}", dir_str);
        }
        _ => {
            let rc_file = if dirs::home_dir().is_some_and(|h| h.join(".zshrc").exists()) {
                "~/.zshrc"
            } else if dirs::home_dir().is_some_and(|h| h.join(".bashrc").exists()) {
                "~/.bashrc"
            } else {
                "your shell config"
            };
            eprintln!("  ⚠ Add {} to your PATH", dir_str);
            eprintln!("     export PATH=\"{}:$PATH\"", dir_str);
            eprintln!("     Add the above to {rc_file}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod openspec_init_args_tests {
    use super::*;

    #[test]
    fn openspec_2_1_and_newer_install_project_scoped_skills() {
        for version in ["openspec 2.1.0", "2.1.0", "openspec 2.10.3", "v2.1.0-beta"] {
            assert_eq!(
                openspec_init_args(Some(version)),
                vec!["init", "--tools", "agents", "--scope", "project"],
                "openspec `{version}` must install project-scoped skills"
            );
        }
    }

    #[test]
    fn old_or_unparseable_openspec_keeps_artifact_only_init() {
        for version in ["openspec 2.0.0", "openspec 0.19.0", "openspec unknown"] {
            assert_eq!(
                openspec_init_args(Some(version)),
                vec!["init", "--tools", "none"],
                "openspec `{version}` must keep the artifact-only init"
            );
        }
        assert_eq!(openspec_init_args(None), vec!["init", "--tools", "none"]);
    }
}

#[cfg(test)]
mod bd_store_birth_override_tests {
    use super::*;

    #[test]
    fn fresh_repo_births_relocated() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            bd_store_birth_override(dir.path()),
            Some(dir.path().join(".ddl").join("beads")),
            "a fresh repo must be born relocated — migration should never be needed on setup"
        );
    }

    #[test]
    fn relocated_repo_stays_pointed_at_the_relocated_store() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ddl/beads")).unwrap();
        assert_eq!(
            bd_store_birth_override(dir.path()),
            Some(dir.path().join(".ddl").join("beads")),
            "DDL-3jm9.3: a relocated repo must never gain a second store"
        );
    }

    #[test]
    fn existing_root_store_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".beads")).unwrap();
        assert_eq!(
            bd_store_birth_override(dir.path()),
            None,
            "an existing root store must not gain a relocated twin — that repo's move belongs to ddl migrate"
        );
    }
}
