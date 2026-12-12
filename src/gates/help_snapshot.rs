//! Help-snapshot drift gate (DDL-c0a9.18, EGRP G11 / FM-05).
//!
//! Purpose: the committed `--help` snapshot must equal the CLI's canonical
//! dump — a CLI change (command, flag, ArgGroup, help copy) committed
//! without refreshing `docs/snapshots/ddl-help.txt` is surface drift the
//! pre-commit gate blocks with the regenerate fix.
//!
//! Responsibilities:
//! - [`generate_help_snapshot`]: the canonical dump — root plus every
//!   subcommand's `--help` output, walked from the clap tree (never a hand
//!   list), normalized (ANSI stripped, version line dropped, trailing
//!   whitespace trimmed, fixed render width). A pure function of the
//!   compiled-in CLI: byte-identical across runs, independent of repo
//!   state, terminal size, and color support.
//! - [`check_help_snapshot`]: fresh/stale/missing verdict of one snapshot
//!   content against the canonical dump.
//! - [`committed_snapshot`]: hook-exact read — the index version when
//!   staged, else HEAD, else none — so the gate judges exactly what the
//!   commit will contain, never the working tree.
//! - [`DEFAULT_HELP_SNAPSHOT`]: the opt-in pre-commit hook command; the
//!   shipped default omits the entry (`GateCommands` empty string), arming
//!   is `gates.help_snapshot = "ddl gates help-snapshot"` in
//!   `.ddl/config.toml`.
//!
//! Rationale: FM-05 ("renders must be determined modulo content") applied
//! to help: generation happens only in `--update` mode; the gate always
//! runs in-memory and never writes, so a hook can never mutate the tree
//! it is gating (the brief-drift gate's tree-untouched invariant).

use clap::CommandFactory;

/// The committed snapshot file, relative to the repo root.
pub const HELP_SNAPSHOT_PATH: &str = "docs/snapshots/ddl-help.txt";

/// The drift failure the gate prints (hook stderr).
///
/// Names the one fix, mirroring the brief-drift gate's ordering sentence
/// convention.
pub const HELP_SNAPSHOT_DRIFT: &str = "help snapshot stale — run ddl gates help-snapshot --update";

/// The failure when the snapshot file is not in the commit at all.
pub const HELP_SNAPSHOT_MISSING: &str =
    "help snapshot missing — run ddl gates help-snapshot --update";

/// The pass line (informational; hooks render it only with the entry armed).
pub const HELP_SNAPSHOT_FRESH: &str = "help snapshot fresh";

/// The opt-in pre-commit hook command (`ddl-help-snapshot` entry).
///
/// Empty default omits the entry; arming is a `.ddl/config.toml`
/// `gates.help_snapshot` override set to this value.
pub const DEFAULT_HELP_SNAPSHOT: &str = "ddl gates help-snapshot";

/// Fixed render width for every help dump. `wrap_help` would otherwise
/// wrap at the terminal's real width, making the dump TTY-dependent and
/// the gate flaky across environments (fixture CI vs. laptop hook).
const HELP_TERM_WIDTH: usize = 100;

/// File header: identifies the artifact and the regeneration command.
const SNAPSHOT_HEADER: &str = "# ddl --help snapshot (DDL-c0a9.18) — regenerate with: ddl gates help-snapshot --update\n# One `$ <path> --help` marker per command, followed by its normalized help.\n";

/// The drift verdict for one committed snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HelpSnapshotVerdict {
    /// Snapshot present and byte-equal to the canonical dump.
    Fresh,
    /// Snapshot present but different — surface changed without a refresh.
    Stale,
    /// Snapshot absent from the commit (untracked or deleted).
    Missing,
}

/// Outcome of one help-snapshot check: verdict plus the one-line message
/// (fresh pass line, or the stale/missing failure naming the fix).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HelpSnapshotReport {
    /// The verdict.
    pub verdict: HelpSnapshotVerdict,
    /// The one-line human message for the verdict.
    pub message: String,
}

/// The canonical, normalized dump of the whole CLI.
///
/// Root plus every subcommand path in clap tree order, one
/// `$ <path> --help` marker per command followed by its help;
/// deterministic across runs and machines.
pub fn generate_help_snapshot() -> String {
    let root = crate::cli::Args::command();
    std::iter::once(SNAPSHOT_HEADER.to_string())
        .chain(walk_help(&root, "ddl"))
        .collect()
}

/// `$ <label> --help` section for this command, then every subcommand's.
fn walk_help(cmd: &clap::Command, label: &str) -> Vec<String> {
    let section = format!("\n$ {label} --help\n{}", render_help(cmd));
    std::iter::once(section)
        .chain(
            cmd.get_subcommands()
                .flat_map(|sub| walk_help(sub, &format!("{label} {}", sub.get_name()))),
        )
        .collect()
}

/// One command's normalized `--help` output.
///
/// ANSI stripped, the version header line dropped (the `$` marker already
/// identifies the command; the version would churn the snapshot on every
/// release bump), trailing whitespace trimmed, single trailing newline.
fn render_help(cmd: &clap::Command) -> String {
    let rendered = {
        let mut built = cmd.clone().term_width(HELP_TERM_WIDTH);
        built.build();
        built.render_help().to_string()
    };
    normalize_help(&rendered)
}

/// The volatile-output normalizer: ANSI escapes and clap's `name version`
/// header line are stripped outright; every line loses trailing
/// whitespace; trailing blank lines collapse to one newline.
pub(crate) fn normalize_help(rendered: &str) -> String {
    let plain = strip_ansi(rendered);
    let version_suffix = format!(" {}", crate::VERSION);
    let lines: Vec<&str> = plain
        .lines()
        .map(str::trim_end)
        .skip_while(|l| l.ends_with(&version_suffix))
        .collect();
    let body = lines.len() - lines.iter().rev().take_while(|l| l.is_empty()).count();
    format!("{}\n", lines[..body].join("\n"))
}

/// Remove CSI (ANSI) escape sequences defensively.
///
/// `ESC [` followed by params and a final byte, in case a clap build
/// renders styled help.
fn strip_ansi(text: &str) -> String {
    text.split('\x1b')
        .enumerate()
        .map(|(i, seg)| {
            if i == 0 {
                seg.to_string()
            } else {
                after_csi(seg)
            }
        })
        .collect()
}

/// The segment right after an ESC: a CSI sequence (`[` + params + final
/// byte) is dropped entirely, keeping the remainder; any other escape
/// keeps its ESC and the segment verbatim (no more ESCs remain — the
/// split consumed them).
fn after_csi(seg: &str) -> String {
    let params = match seg.strip_prefix('[') {
        None => return format!("\x1b{seg}"),
        Some(params) => params,
    };
    match params
        .char_indices()
        .find(|(_, c)| ('\x40'..='\x7e').contains(c))
    {
        Some((i, c)) => params[i + c.len_utf8()..].to_string(),
        None => String::new(),
    }
}

/// Judge one snapshot content against the canonical dump.
///
/// Fresh on byte equality, stale on any difference, missing when the
/// commit carries no snapshot. Pure — the hook context reads the commit
/// via [`committed_snapshot`] and passes the content here.
pub fn check_help_snapshot(committed: Option<&str>) -> HelpSnapshotReport {
    let (verdict, message) = match committed {
        None => (HelpSnapshotVerdict::Missing, HELP_SNAPSHOT_MISSING),
        Some(text) if text == generate_help_snapshot() => {
            (HelpSnapshotVerdict::Fresh, HELP_SNAPSHOT_FRESH)
        }
        Some(_) => (HelpSnapshotVerdict::Stale, HELP_SNAPSHOT_DRIFT),
    };
    HelpSnapshotReport {
        verdict,
        message: message.to_string(),
    }
}

/// The snapshot content the commit will carry, for hook-exact gating.
///
/// The index (stage 0) version when the file is staged, else the HEAD
/// version, else none — an untracked or deleted snapshot is `Missing`,
/// never the working tree's content (a pre-commit hook judges the commit,
/// not the tree). Best-effort reads: a git failure reads as none.
pub fn committed_snapshot(repo_root: &std::path::Path) -> Option<String> {
    blob_at(repo_root, "").or_else(|| blob_at(repo_root, "HEAD"))
}

/// Content of `<rev>:<path>`; none when git cannot produce it (unstaged,
/// untracked, no HEAD, not a repo — `ddl` runs git, never parses it).
fn blob_at(repo_root: &std::path::Path, rev: &str) -> Option<String> {
    let spec = format!("{rev}:{HELP_SNAPSHOT_PATH}");
    let output = std::process::Command::new("git")
        .args(["show", &spec])
        .current_dir(repo_root)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}
