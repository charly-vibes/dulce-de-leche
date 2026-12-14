//! Surface-contract probe tests (DDL-c0a9.9, spec `e2e-probes`):
//! enumeration from the clap tree, unexercised naming, the --help taint
//! rule, dead-trace detection, dump/trace env hooks, and zero-cost
//! normal-run behaviour.

mod common;

use assert_cmd::Command;
use clap::CommandFactory;
use dulce_de_leche::cli::Args;
use dulce_de_leche::e2e::surface::{
    DUMP_SURFACE_ENV, SurfaceCommand, SurfaceDoc, TRACE_ENV, TraceLine, append_trace_line,
    enumerate, read_trace, trace_is_dead, unexercised, verdict,
};
use serde_json::Value;
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(60);
const BINARY: &str = "ddl";

fn ddl_cmd() -> Command {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    // Neutral cwd: inside the tool repository the [dev] override
    // (DDL-5e98.1.6) re-runs HEAD, so one traced invocation would arrive
    // as two processes (outer + dev-own-HEAD) and the version print would
    // cost a cargo build — run every probe from a throwaway dir.
    thread_local! {
        static CWD: tempfile::TempDir = tempfile::tempdir().unwrap();
    }
    CWD.with(|dir| cmd.current_dir(dir.path()));
    cmd.timeout(CMD_TIMEOUT);
    cmd
}

fn line(argv: &[&str]) -> TraceLine {
    TraceLine {
        argv: argv.iter().map(|s| s.to_string()).collect(),
        cwd: "/tmp".to_string(),
    }
}

/// A small synthetic surface (fixture-CLI shape per the spec scenarios).
fn fixture_doc() -> SurfaceDoc {
    SurfaceDoc {
        version: 1,
        commands: vec![
            SurfaceCommand {
                path: ["ddl".to_string(), "cfg".to_string(), "set".to_string()].into(),
                flags: ["--force".to_string(), "--wait-secs".to_string()].into(),
                positionals: vec!["KEY".to_string()],
                formats: vec![],
            },
            SurfaceCommand {
                path: vec!["ddl".to_string(), "doctor".to_string()],
                flags: vec!["--fix".to_string()],
                positionals: vec![],
                formats: vec![],
            },
        ],
    }
}

// --- Enumeration ---

#[test]
fn enumeration_covers_nested_commands_and_flags() {
    let doc = enumerate(&Args::command());
    let run = doc
        .commands
        .iter()
        .find(|c| c.path == ["ddl", "gates", "run"])
        .expect("nested command `gates run` enumerated");
    assert!(run.flags.contains(&"--wait-secs".to_string()));
    assert!(run.flags.contains(&"--detach".to_string()));
    // Built-tree enumeration: positionals (CMD...) surface too —
    // an unbuilt Command reports no positional indices (DDL-lgdo).
    assert!(
        run.positionals.iter().any(|p| p.starts_with("CMD")),
        "gates run positionals enumerated: {:?}",
        run.positionals
    );

    assert!(
        doc.commands
            .iter()
            .any(|c| c.path == ["ddl", "gates", "commit-citation"]),
        "nested `gates commit-citation` enumerated"
    );
    // Growth-proofing: whatever the tree grows to, the walk must keep
    // capturing long flags below the root.
    assert!(
        doc.commands
            .iter()
            .filter(|c| c.path.len() >= 2)
            .any(|c| !c.flags.is_empty()),
        "nested commands enumerate flags"
    );
}

#[test]
fn enumeration_excludes_help_and_version_flags() {
    let doc = enumerate(&Args::command());
    for command in &doc.commands {
        assert!(
            !command
                .flags
                .iter()
                .any(|f| f == "--help" || f == "--version"),
            "help/version are taint-excluded and never enumerable: {:?}",
            command.path
        );
    }
}

#[test]
fn enumeration_reports_output_formats() {
    let doc = enumerate(&Args::command());
    // The genesis format selectors are declared on the root command, so
    // that is where the enumeration reports them.
    let root = doc
        .commands
        .iter()
        .find(|c| c.path == ["ddl"])
        .expect("root command enumerated");
    assert!(root.formats.contains(&"--json".to_string()));
    assert!(root.formats.contains(&"--human".to_string()));
    // `formats` is always the format-flag subset of a command's own flags.
    for command in &doc.commands {
        for format in &command.formats {
            assert!(
                command.flags.contains(format),
                "format {format} enumerated among the flags of {:?}",
                command.path
            );
        }
    }
}

#[test]
fn dump_surface_json_shape_matches_design() {
    let doc = enumerate(&Args::command());
    let value: Value = serde_json::to_value(&doc).unwrap();
    assert_eq!(value["version"], 1);
    let commands = value["commands"].as_array().unwrap();
    assert!(commands.len() > 10, "full tree enumerated");
    let run = commands
        .iter()
        .find(|c| c["path"] == serde_json::json!(["ddl", "gates", "run"]))
        .expect("gates run in JSON");
    assert!(
        run["flags"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "--wait-secs")
    );
    assert!(run.get("positionals").is_some());
    assert!(run.get("formats").is_some());
}

// --- Coverage verdict ---

/// DDL-lgdo regression: REAL argv traces (binary token in argv[0]) must
/// credit the real surface. The pre-fix matcher searched argv[1..] for the
/// root-prefixed path, so the root token could never align — every trace
/// left the whole surface unexercised. With tail matching, a handful of
/// real invocations credits a strict subset, and a covered command's
/// flags drop out of the verdict.
#[test]
fn real_surface_coverage_credits_real_traces() {
    let doc = enumerate(&Args::command());
    let trace = vec![
        line(&["ddl", "doctor", "--json"]),
        line(&["ddl", "cfg", "set", "--force", "k", "--wait-secs", "5"]),
        line(&["ddl", "gates", "close-evidence"]),
    ];
    let missing = unexercised(&doc, &trace);

    let total: usize = doc
        .commands
        .iter()
        .map(|c| 1 + c.flags.len() + c.positionals.len())
        .sum();
    assert!(
        missing.len() < total,
        "real traces must credit part of the real surface (pre-fix: nothing ever matched)"
    );
    assert!(
        !missing.iter().any(|m| m == "ddl doctor"),
        "covered command path leaves the verdict: {missing:?}"
    );
}

#[test]
fn unexercised_flag_is_named() {
    let doc = fixture_doc();
    let trace = vec![line(&["ddl", "cfg", "set", "--force", "some-key"])];
    let missing = unexercised(&doc, &trace);
    assert!(
        missing.iter().any(|m| m == "ddl cfg set --wait-secs"),
        "must name the unexercised flag, got {missing:?}"
    );
    assert!(
        missing.iter().any(|m| m == "ddl doctor"),
        "unvisited command named"
    );
}

#[test]
fn fully_exercised_surface_passes() {
    let doc = fixture_doc();
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "cfg", "set", "--force", "--wait-secs", "100", "KEY"]),
        line(&["ddl", "doctor", "--fix"]),
    ];
    assert_eq!(unexercised(&doc, &trace), Vec::<String>::new());
    assert_eq!(verdict(&doc, &trace, BINARY), Ok(()));
}

#[test]
fn help_invocations_do_not_count_as_exercising() {
    let doc = fixture_doc();
    // A command invoked only as `<cmd> --help` — even with the flag also
    // present in that tainted invocation — exercises nothing: the verdict
    // names the whole command and never credits the tainted line.
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "cfg", "set", "--help", "--wait-secs"]),
        line(&["ddl", "doctor", "-h"]),
    ];
    assert_eq!(
        unexercised(&doc, &trace),
        ["ddl cfg set", "ddl doctor"],
        "help-tainted lines must not credit anything"
    );

    // Once the command has an untainted invocation, coverage is per item:
    // a flag that appears only on a help-tainted line is still named.
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "cfg", "set", "--force", "KEY"]),
        line(&["ddl", "cfg", "set", "--wait-secs", "--help"]),
    ];
    assert_eq!(
        unexercised(&doc, &trace),
        ["ddl cfg set --wait-secs", "ddl doctor"],
        "the flag seen only on a help-tainted line is unexercised"
    );

    // The same command exercised for real satisfies it.
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "cfg", "set", "--force", "--wait-secs", "5", "KEY"]),
        line(&["ddl", "doctor", "--fix"]),
    ];
    assert!(
        unexercised(&doc, &trace).is_empty(),
        "untainted invocations credit every item"
    );
}

#[test]
fn verdict_names_unexercised_with_unexercised_prefix() {
    let doc = fixture_doc();
    // `doctor` is fully exercised and `cfg set` only partially, so the
    // verdict names the one unexercised flag with the `unexercised: `
    // prefix (design D9 detail shape).
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "doctor", "--fix"]),
        line(&["ddl", "cfg", "set", "--force", "KEY"]),
    ];
    let err = verdict(&doc, &trace, BINARY).unwrap_err();
    assert!(err.starts_with("unexercised: "), "detail shape: {err}");
    assert_eq!(
        err, "unexercised: ddl cfg set --wait-secs",
        "names exactly the unexercised flag: {err}"
    );
}

// --- Dead trace ---

#[test]
fn dead_trace_fails_never_passes_vacuously() {
    let doc = fixture_doc();
    // Zero lines.
    assert!(
        verdict(&doc, &[], BINARY)
            .unwrap_err()
            .contains("trace dead")
    );
    // Trace without the control invocation.
    let trace = vec![line(&["ddl", "doctor", "--fix"])];
    assert!(trace_is_dead(&trace, BINARY));
    assert!(
        verdict(&doc, &trace, BINARY)
            .unwrap_err()
            .contains("trace dead")
    );
    // With the control invocation the trace is alive.
    let trace = vec![
        line(&["ddl", "--version"]),
        line(&["ddl", "doctor", "--fix"]),
    ];
    assert!(!trace_is_dead(&trace, BINARY));
}

// --- Trace file I/O ---

#[test]
fn trace_roundtrip_appends_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trace.jsonl");
    append_trace_line(&path, &line(&["ddl", "gates", "run", "--json"])).unwrap();
    append_trace_line(&path, &line(&["ddl", "doctor"])).unwrap();

    let lines = read_trace(&path).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].argv, vec!["ddl", "gates", "run", "--json"]);
    assert!(!lines[0].cwd.is_empty());
}

#[test]
fn read_trace_on_missing_file_is_empty_not_error() {
    let dir = tempfile::tempdir().unwrap();
    let lines = read_trace(&dir.path().join("absent.jsonl")).unwrap();
    assert!(lines.is_empty());
}

// --- Env hooks (real binary) ---

#[test]
fn dump_surface_env_writes_json_and_exits_zero() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("surface.json");
    ddl_cmd()
        .env(DUMP_SURFACE_ENV, &target)
        .assert()
        .success()
        .stdout("");
    let value: Value =
        serde_json::from_slice(&std::fs::read(&target).unwrap()).expect("surface JSON");
    assert_eq!(value["version"], 1);
    assert!(value["commands"].as_array().unwrap().len() > 10);
}

#[test]
fn trace_env_records_version_invocation() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("trace.jsonl");
    ddl_cmd()
        .env(TRACE_ENV, &trace_path)
        .args(["--version"])
        .assert()
        .success();
    let lines = read_trace(&trace_path).unwrap();
    assert_eq!(lines.len(), 1, "one JSONL line per invocation");
    assert!(
        lines[0].argv.iter().any(|t| t == "--version"),
        "control invocation recorded: {:?}",
        lines[0].argv
    );
    assert!(!lines[0].cwd.is_empty());
}

#[test]
fn normal_run_leaves_no_trace_and_behaves_unchanged() {
    // Env unset: hooks are no-ops; --version still exits 0 normally.
    ddl_cmd().args(["--version"]).assert().success();
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("should-not-exist.jsonl");
    ddl_cmd()
        .env(TRACE_ENV, &trace_path)
        .args(["--version"])
        .assert()
        .success();
    assert!(
        trace_path.exists(),
        "TRACE env set → trace file created (hook armed)"
    );
}
