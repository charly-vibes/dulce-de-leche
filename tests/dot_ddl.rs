//! Integration tests for `.ddl/` layout and `.ddl/.gitignore` ownership
//! (openspec change `relocate-tool-state-into-dot-ddl`, capability `dot-ddl`,
//! tasks 2.1–2.2): `ddl init` writes the ddl-owned `.ddl/.gitignore` and
//! stops editing the root `.gitignore`; `ddl migrate` removes ddl-written
//! root `.gitignore` entries and the beads negation block.

mod common;

use assert_cmd::Command;
use std::path::Path;
use std::time::Duration;

const CMD_TIMEOUT: Duration = Duration::from_secs(120);

/// The machine-local patterns `.ddl/.gitignore` must ignore at minimum
/// (spec: Gitignore creation).
const REQUIRED_PATTERNS: &[&str] = &[
    "**/*.db",
    "**/store/",
    "**/embeddeddolt/",
    "install-log.json",
    "doctor-cache.json",
    "compatibility-cache.json",
    "manifest.json.lock",
    "e2e/",
    "gates/",
];

/// Stubs for every managed tool on PATH: without them, host-installed
/// tools (dont, vampiro, …) run their own init during `ddl init` and
/// append THEIR gitignore entries, drowning the ddl behavior under test
/// (init_noninteractive.rs stub pattern, widened to the whole fleet).
const STUBBED_TOOLS: &[&str] = &[
    "wai",
    "dont",
    "ah",
    "pretender",
    "sad",
    "testaruda",
    "vampiro",
    "bd",
    "openspec",
    "specodelic",
    "funkalization",
    "turu",
    "incitaciones",
    "wild",
    "bajan",
    "podras",
    "kaya",
    "heaven",
    "signo",
];

/// A stub fleet on PATH so neither the network nor host-installed tools
/// leak into the fixture.
fn ddl_cmd(temp: &Path) -> Command {
    let bin_dir = temp.join("stub-bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    for name in STUBBED_TOOLS {
        let stub = bin_dir.join(name);
        std::fs::write(&stub, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![bin_dir];
    paths.extend(std::env::split_paths(&inherited));
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(temp);
    cmd.env("PATH", std::env::join_paths(&paths).unwrap());
    cmd
}

fn init_yes(temp: &Path) -> assert_cmd::assert::Assert {
    ddl_cmd(temp)
        .args(["--human", "init", "--yes", "--no-install"])
        .timeout(CMD_TIMEOUT)
        .assert()
        .success()
}

/// dot-ddl / Standard layout after init: `ddl init --yes` creates `.ddl/`
/// with manifest, config, the ddl-owned `.gitignore` — real files, no
/// symlink farm.
#[test]
fn layout_standard_after_init() {
    let temp = tempfile::tempdir().unwrap();
    init_yes(temp.path());
    let ddl = temp.path().join(".ddl");
    for name in ["manifest.json", "config.toml", ".gitignore"] {
        let path = ddl.join(name);
        let meta = std::fs::symlink_metadata(&path)
            .unwrap_or_else(|e| panic!(".ddl/{name} must exist: {e}"));
        assert!(
            !meta.file_type().is_symlink(),
            ".ddl/{name} must be a real file, not a symlink"
        );
    }
}

/// dot-ddl / Gitignore creation: init writes `.ddl/.gitignore` with the
/// machine-local patterns, leaves the root `.gitignore` unchanged, and
/// never ignores the committed `status.json`.
#[test]
fn gitignore_creation_writes_ddl_gitignore() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join(".gitignore"), "target/\n# mine\n").unwrap();
    init_yes(temp.path());

    let ddl_gitignore =
        std::fs::read_to_string(temp.path().join(".ddl/.gitignore")).expect(".ddl/.gitignore");
    for pattern in REQUIRED_PATTERNS {
        assert!(
            ddl_gitignore.lines().any(|l| l.trim() == *pattern),
            ".ddl/.gitignore must ignore {pattern}, got:\n{ddl_gitignore}"
        );
    }
    assert!(
        !ddl_gitignore.contains("status.json"),
        "status.json is committed — must not be ignored:\n{ddl_gitignore}"
    );

    let root = std::fs::read_to_string(temp.path().join(".gitignore")).unwrap();
    assert_eq!(
        root, "target/\n# mine\n",
        "root .gitignore must be unchanged"
    );
    assert!(
        !root.contains(".ddl/"),
        "ddl must not add .ddl/ entries to the root .gitignore:\n{root}"
    );
}

/// dot-ddl / Gitignore skip: even with `--yes` (the non-interactive path
/// that used to append to the root .gitignore) ddl writes only its own
/// `.ddl/.gitignore` and reports that root entries are no longer managed.
#[test]
fn gitignore_skip_leaves_root_gitignore() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join(".gitignore"), "# user content\n").unwrap();
    let out = init_yes(temp.path());

    assert!(
        temp.path().join(".ddl/.gitignore").exists(),
        "init --yes must still write the ddl-owned .ddl/.gitignore"
    );
    let root = std::fs::read_to_string(temp.path().join(".gitignore")).unwrap();
    assert_eq!(
        root, "# user content\n",
        "root .gitignore must be untouched"
    );
    let stdout = String::from_utf8_lossy(&out.get_output().stdout);
    assert!(
        stdout.contains("no longer managed"),
        "init must report that root .gitignore entries are no longer managed, got:\n{stdout}"
    );
}

/// dot-ddl / Legacy root entries removed: `ddl migrate` strips ddl-written
/// `.ddl/` data entries and the beads negation block from the root
/// `.gitignore`, reports each removal, and leaves every other line alone.
#[test]
fn legacy_ignore_entries_removed_by_migrate() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join(".gitignore"),
        "target/\n\
         # dulce-de-leche — data files (do not commit)\n\
         .ddl/**/*.db\n\
         .ddl/**/store/\n\
         .ddl/install-log.json\n\
         .ddl/doctor-cache.json\n\
         .ddl/compatibility-cache.json\n\
         .ddl/e2e/\n\
         \n\
         # tool data dirs (managed by `ddl init --gates`)\n\
         .testaruda/\n\
         \n\
         # ddl: tracked beads export negates the global ignore (DDL-9kz.2)\n\
         !.beads/\n\
         .beads/embeddeddolt/\n",
    )
    .unwrap();

    let out = ddl_cmd(temp.path())
        .args(["--human", "migrate"])
        .timeout(CMD_TIMEOUT)
        .assert()
        .success();

    let root = std::fs::read_to_string(temp.path().join(".gitignore")).unwrap();
    for removed in [
        "# dulce-de-leche",
        ".ddl/**/*.db",
        ".ddl/**/store/",
        ".ddl/install-log.json",
        ".ddl/doctor-cache.json",
        ".ddl/compatibility-cache.json",
        ".ddl/e2e/",
        "# ddl: tracked beads export negates",
        "!.beads/",
        ".beads/embeddeddolt/",
    ] {
        assert!(
            !root.contains(removed),
            "ddl-written root entry {removed:?} must be removed, got:\n{root}"
        );
    }
    for kept in ["target/", "# tool data dirs", ".testaruda/"] {
        assert!(
            root.contains(kept),
            "non-ddl line {kept:?} must survive migrate, got:\n{root}"
        );
    }

    let stdout = String::from_utf8_lossy(&out.get_output().stdout);
    assert!(
        stdout.contains(".gitignore"),
        "migrate must report the root .gitignore removals, got:\n{stdout}"
    );
}
