//! Hook-env hygiene for dulce tests (testaruda-c64 pattern, generalized).
//!
//! When tests run under a git hook from a linked WORKTREE, git exports
//! GIT_DIR (pointing at the outer repo's worktree gitdir); fixtures that
//! `git init` a temp dir then race on the outer repo's config lock
//! ("could not lock config file … File exists"). The strip runs at binary
//! init (.init_array), before any test thread starts, so it does not race
//! parallel test threads.

#[cfg(unix)]
#[used]
#[unsafe(link_section = ".init_array")]
static STRIP_HOOK_GIT_ENV: extern "C" fn() = strip_hook_git_env;

#[cfg(unix)]
extern "C" fn strip_hook_git_env() {
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
        "GIT_CONFIG_PARAMETERS",
        "GIT_QUARANTINE_PATH",
        "GIT_CONFIG",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_NAMESPACE",
    ] {
        // Safe: called once at process init, before test threads spawn.
        unsafe { std::env::remove_var(var) };
    }
}

/// Strip hook-exported git env from a spawned tool command (assert_cmd) —
/// children of `ddl` (git init, bd init) must not target the OUTER repo.
#[allow(dead_code)] // not every test binary that includes this module spawns ddl
pub fn clean_git_env(cmd: &mut assert_cmd::Command) {
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
        "GIT_CONFIG_PARAMETERS",
        "GIT_QUARANTINE_PATH",
        "GIT_CONFIG",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_SYSTEM",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(var);
    }
}

/// Strip ddl/bd state env from a spawned command — the shim contract
/// makes the real tools honour `BEADS_DIR`/`BEADS_DB`, and the `DDL_*`
/// prefix covers the ddl knobs (`DDL_HOME`, `DDL_DEV_SKIP_BUILD`, …). A
/// developer shell exporting them (this repo's tracker export is
/// literally `BEADS_DIR=.ddl/beads`) must not redirect fixture children
/// away from their fixture-local state, so gate results cannot depend on
/// the invoking shell. Apply BEFORE any deliberate `.env()` — the last
/// env mutation wins, so a test that deliberately sets one still does.
#[allow(dead_code)] // not every test binary that includes this module spawns bd
pub fn clean_ddl_env(cmd: &mut std::process::Command) {
    for var in ["BEADS_DIR", "BEADS_DB"] {
        cmd.env_remove(var);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("DDL_")) {
            cmd.env_remove(name);
        }
    }
}

/// assert_cmd variant (assert_cmd::Command wraps std's but is a distinct
/// type, so it needs its own env application).
#[allow(dead_code)] // not every test binary that includes this module spawns ddl/bd
pub fn clean_ddl_env_assert(cmd: &mut assert_cmd::Command) {
    for var in ["BEADS_DIR", "BEADS_DB"] {
        cmd.env_remove(var);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("DDL_")) {
            cmd.env_remove(name);
        }
    }
}

/// The provisioned binary for `tool`: the ddl shim when the environment
/// carries one (CI prepends `$HOME/.ddl/shims` to PATH — ci.yml — so the
/// shimmed pin, bd 1.3.4, is NOT whatever a dev machine's PATH resolves
/// first, e.g. bd 1.3.0), else the PATH-resolved name. Resolving the
/// shim explicitly pins real-tool probes to the environment's own binary
/// on both.
#[allow(dead_code)] // not every test binary probes a real tool
pub fn provisioned_binary(tool: &str) -> std::path::PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let shim = std::path::Path::new(&home)
            .join(".ddl")
            .join("shims")
            .join(tool);
        if shim.is_file() {
            return shim;
        }
    }
    std::path::PathBuf::from(tool)
}

/// With bd gone the fixture must not inherit the host's hooks either: a
/// host-global `core.hooksPath` (e.g. a lefthook shim dir) would run real
/// gates on fixture commits, and lefthook v2.3.2 refuses to run its
/// commands at all when it sees any hooksPath (local OR global — it just
/// skips them). So: hide the global config (an empty stand-in file) and
/// drop the local pin bd init set (`.beads/hooks`); commits then execute
/// no hooks (.git/hooks is empty) while `lefthook run` reads
/// lefthook.yml directly regardless.
pub fn hermetic_global_config() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ddl-test-gitconfig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("global config dir: {e}"));
    let path = dir.join("config");
    if !path.exists() {
        std::fs::write(&path, "").unwrap_or_else(|e| panic!("global config write: {e}"));
    }
    path
}

/// Point a spawned command's global git config at the empty stand-in, so
/// host-global settings (core.hooksPath, commit templates, …) never leak
/// into fixture commits (fleet_compliance.rs pattern).
#[allow(dead_code)] // not every test binary that includes this module spawns git
pub fn with_hermetic_git_env(cmd: &mut std::process::Command) {
    cmd.env("GIT_CONFIG_GLOBAL", hermetic_global_config());
}

/// assert_cmd variant (assert_cmd::Command wraps std's but is a distinct
/// type, so it needs its own env application).
#[allow(dead_code)] // not every test binary that includes this module spawns ddl
pub fn with_hermetic_git_env_assert(cmd: &mut assert_cmd::Command) {
    cmd.env("GIT_CONFIG_GLOBAL", hermetic_global_config());
}

/// Remove the fixture repo's LOCAL `core.hooksPath` (bd init sets
/// `.beads/hooks`); pair with [`with_hermetic_git_env`] on every spawned
/// command to hide the host-global hooksPath. Result: `git commit` runs
/// no hooks, and `lefthook run` executes the wired commands instead of
/// skipping them over the hooksPath detection.
#[allow(dead_code)] // not every test binary that includes this module wires gates
pub fn strip_local_hooks_path(repo: &std::path::Path) {
    let _ = std::process::Command::new("git")
        .args(["config", "--unset-all", "core.hooksPath"])
        .current_dir(repo)
        .env("GIT_CONFIG_GLOBAL", hermetic_global_config())
        .status();
}
