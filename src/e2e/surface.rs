//! CLI surface-contract probe primitives (DDL-c0a9.9, design D9).
//!
//! Purpose: the three moving parts of the surface probe — surface
//! enumeration, invocation tracing, and the coverage verdict.
//!
//! Responsibilities:
//! - `enumerate`: derive the CLI surface from a clap `Command` tree
//!   (never a hand list) as [`SurfaceDoc`] JSON.
//! - `run_env_hooks`: the env-gated hooks `main()` arms —
//!   `DDL_E2E_DUMP_SURFACE=<file>` writes the surface JSON and exits 0;
//!   `DDL_E2E_TRACE=<file>` appends one JSONL line per invocation.
//! - `unexercised`: name every command/flag not exercised by any trace
//!   line that contains none of `-h`/`--help`/`-V`/`--version` (help and
//!   version invocations never count as exercising anything).
//! - `trace_is_dead`: a trace with zero lines, or missing the probe's
//!   `<binary> --version` control invocation, is dead and must fail —
//!   never pass vacuously.
//!
//! Rationale: both hooks are env-gated so a normal CLI run (env unset)
//! pays one `var_os` lookup and nothing else; the probe runner lives in
//! the probe-kit tickets and consumes these shapes.

use clap::{Command, CommandFactory};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::process;

/// Dump the enumerated CLI surface as JSON and exit 0.
pub const DUMP_SURFACE_ENV: &str = "DDL_E2E_DUMP_SURFACE";
/// JSONL argv trace file, one line per CLI invocation.
pub const TRACE_ENV: &str = "DDL_E2E_TRACE";

/// Surface schema version (design D9 dump shape).
const SURFACE_VERSION: u32 = 1;

/// Output formats counted as surface "formats" (genesis `CliFormat` long flags).
const FORMAT_FLAGS: &[&str] = &["--json", "--human"];

/// Tokens that taint a trace line: help/version never exercise anything.
const TAINT_TOKENS: &[&str] = &["-h", "--help", "-V", "--version"];

/// One enumerated command's surface: its path, long flags, positionals,
/// and output-format flags.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceCommand {
    /// Subcommand path from the root (root itself is `["ddl"]`), e.g.
    /// `["gates", "run"]`.
    pub path: Vec<String>,
    /// Long flags, help/version excluded (they can never be exercised).
    pub flags: Vec<String>,
    /// Positional value names, e.g. `["MSG_FILE"]`.
    pub positionals: Vec<String>,
    /// The subset of `flags` that selects an output format.
    pub formats: Vec<String>,
}

/// The full enumerated CLI surface (design D9 dump JSON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SurfaceDoc {
    pub version: u32,
    pub commands: Vec<SurfaceCommand>,
}

/// One recorded CLI invocation (JSONL trace line, design D9):
/// `{"argv": ["ddl", "gates", "run", "--json"], "cwd": "…"}`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceLine {
    pub argv: Vec<String>,
    pub cwd: String,
}

/// Enumerate the CLI surface from the clap `Command` tree.
pub fn enumerate(root: &Command) -> SurfaceDoc {
    // Build the tree first: an unbuilt Command reports no positional
    // indices (`get_index()` is None), so positionals never made it into
    // the surface (DDL-lgdo). Cloning keeps the caller's tree untouched.
    let mut built = root.clone();
    built.build();
    let mut commands = Vec::new();
    walk(&built, Vec::new(), &mut commands);
    SurfaceDoc {
        version: SURFACE_VERSION,
        commands,
    }
}

fn walk(cmd: &Command, path: Vec<String>, out: &mut Vec<SurfaceCommand>) {
    let mut path = path;
    path.push(cmd.get_name().to_string());

    let (mut flags, positionals) = collect_args(cmd);
    flags.sort();
    let formats: Vec<String> = flags
        .iter()
        .filter(|f| FORMAT_FLAGS.contains(&f.as_str()))
        .cloned()
        .collect();

    out.push(SurfaceCommand {
        path: path.clone(),
        flags,
        positionals,
        formats,
    });

    for sub in cmd.get_subcommands() {
        walk(sub, path.clone(), out);
    }
}

/// Long flags and positional value names of one command node.
/// help/version are clap-injected and taint-excluded downstream; enumerating
/// them would demand the impossible (exercising `--help`), which the spec
/// forbids counting.
fn collect_args(cmd: &Command) -> (Vec<String>, Vec<String>) {
    let mut flags = Vec::new();
    let mut positionals = Vec::new();
    for arg in cmd.get_arguments() {
        if let Some(long) = arg.get_long() {
            if long == "help" || long == "version" {
                continue;
            }
            flags.push(format!("--{long}"));
        } else if arg.get_index().is_some() {
            for name in arg.get_value_names().unwrap_or_default() {
                positionals.push(name.to_string());
            }
        }
    }
    (flags, positionals)
}

/// The env-gated hooks `main()` arms before parsing. Env unset → no-op
/// (zero cost beyond one `var_os` lookup each).
pub fn run_env_hooks() {
    if let Some(target) = std::env::var_os(DUMP_SURFACE_ENV) {
        dump_and_exit(Path::new(&target));
    }
    if let Some(target) = std::env::var_os(TRACE_ENV) {
        let line = TraceLine {
            argv: std::env::args().collect(),
            cwd: std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        };
        // Best-effort: a trace write must never break a real command.
        let _ = append_trace_line(Path::new(&target), &line);
    }
}

/// Write the enumerated surface JSON to `path` and exit 0 (exit 2 —
/// harness error — when the file is unwritable).
fn dump_and_exit(path: &Path) {
    let doc = enumerate(&crate::cli::Args::command());
    let json = serde_json::to_string_pretty(&doc).expect("surface doc serializes");
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut w = BufWriter::new(std::fs::File::create(path)?);
        writeln!(w, "{json}")
    };
    if let Err(e) = write() {
        eprintln!(
            "ddl: {DUMP_SURFACE_ENV}: cannot write {}: {e}",
            path.display()
        );
        process::exit(2);
    }
    process::exit(0);
}

/// Append one invocation as a JSONL line (create the file if absent).
pub fn append_trace_line(path: &Path, line: &TraceLine) -> std::io::Result<()> {
    let json = serde_json::to_string(line)?;
    let mut w = BufWriter::new(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?,
    );
    writeln!(w, "{json}")
}

/// Read all JSONL trace lines; lines that fail to parse are skipped
/// (best-effort read, the verdict names what it could not see as
/// unexercised — fail-closed).
pub fn read_trace(path: &Path) -> std::io::Result<Vec<TraceLine>> {
    let mut lines = Vec::new();
    if !path.exists() {
        return Ok(lines);
    }
    for line in BufReader::new(std::fs::File::open(path)?).lines() {
        let line = line?;
        if let Ok(parsed) = serde_json::from_str::<TraceLine>(&line) {
            lines.push(parsed);
        }
    }
    Ok(lines)
}

/// The probe's control invocation token: proves the trace is alive.
const CONTROL_TOKEN: &str = "--version";

/// A trace is dead when it has zero lines or lacks the control invocation
/// (`<binary> --version`); a dead trace must fail, never pass vacuously.
pub fn trace_is_dead(trace: &[TraceLine], binary: &str) -> bool {
    !trace.iter().any(|l| {
        l.argv.first().is_some_and(|a| a.ends_with(binary))
            && l.argv.iter().any(|t| t == CONTROL_TOKEN)
    })
}

/// Name every surface item no untainted trace line exercised
/// (design D9 verdict): e.g. `"gates run --wait-secs"`,
/// `"gates commit-citation <MSG_FILE>"`, `"doctor"`.
pub fn unexercised(doc: &SurfaceDoc, trace: &[TraceLine]) -> Vec<String> {
    let mut missing = Vec::new();
    for command in &doc.commands {
        missing.extend(command_missing(command, trace));
    }
    missing
}

/// Unexercised items of one command: the whole path when never invoked
/// untainted, else each flag/positional absent from every such invocation.
fn command_missing(command: &SurfaceCommand, trace: &[TraceLine]) -> Vec<String> {
    let matching: Vec<&[String]> = trace
        .iter()
        .filter(|l| !is_tainted(&l.argv) && matches_command(&l.argv, &command.path))
        .map(|l| l.argv.as_slice())
        .collect();

    if matching.is_empty() {
        return vec![display_path(&command.path)];
    }

    let mut missing = flag_missing(command, &matching);
    missing.extend(positional_missing(command, &matching));
    missing
}

/// Flags absent from every untainted invocation of the command.
fn flag_missing(command: &SurfaceCommand, matching: &[&[String]]) -> Vec<String> {
    let path = display_path(&command.path);
    command
        .flags
        .iter()
        .filter(|flag| !matching.iter().any(|argv| argv.iter().any(|t| t == *flag)))
        .map(|flag| format!("{path} {flag}"))
        .collect()
}

/// Positionals with no bare operand in any untainted invocation.
fn positional_missing(command: &SurfaceCommand, matching: &[&[String]]) -> Vec<String> {
    let path = display_path(&command.path);
    command
        .positionals
        .iter()
        .filter(|_| {
            !matching.iter().any(|argv| {
                operands_after_path(argv, &command.path)
                    .iter()
                    .any(|t| !t.starts_with('-'))
            })
        })
        .map(|positional| format!("{path} <{positional}>"))
        .collect()
}

fn is_tainted(argv: &[String]) -> bool {
    argv.iter().any(|t| TAINT_TOKENS.contains(&t.as_str()))
}

/// Whether the argv invokes this command path. The enumerated path is
/// root-prefixed (`["ddl", "gates", "run"]`) while a real trace spends
/// `argv[0]` on the binary — so matching compares the path TAIL (every
/// token past the root) against `argv[1..]`. The root-level command
/// (tail empty) matches any invocation, crediting its root-level flags.
fn matches_command(argv: &[String], path: &[String]) -> bool {
    let tail = path_tail(path);
    if tail.is_empty() {
        return true;
    }
    let rest = &argv[argv.len().min(1)..];
    rest.windows(tail.len()).any(|w| w == tail)
}

/// The command path minus its root token.
fn path_tail(path: &[String]) -> &[String] {
    path.get(1..).unwrap_or(&[])
}

/// Operand tokens after the command-path position (flag values included —
/// the trace cannot distinguish them, so a flag with a value credits the
/// command's positional only if a bare non-flag operand follows).
fn operands_after_path<'a>(argv: &'a [String], path: &[String]) -> &'a [String] {
    let tail = path_tail(path);
    let rest = &argv[argv.len().min(1)..];
    if tail.is_empty() {
        return rest;
    }
    for (i, w) in rest.windows(tail.len()).enumerate() {
        if w == tail {
            return &rest[i + tail.len()..];
        }
    }
    &[]
}

fn display_path(path: &[String]) -> String {
    path.join(" ")
}

/// Full probe verdict (design D9/D4): `Ok(())` when every surface item is
/// exercised; `Err(detail)` naming the violations — `"trace dead"` for a
/// dead trace, else `"unexercised: a, b"` listing each unexercised
/// command/flag/positional. The probe runner maps `Err` to status `fail`.
pub fn verdict(doc: &SurfaceDoc, trace: &[TraceLine], binary: &str) -> Result<(), String> {
    if trace_is_dead(trace, binary) {
        return Err("trace dead".to_string());
    }
    let missing = unexercised(doc, trace);
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("unexercised: {}", missing.join(", ")))
    }
}
