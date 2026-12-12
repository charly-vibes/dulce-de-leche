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

/// Pin a fixture repo's local `core.hooksPath` to its own (empty)
/// `.git/hooks` — after `git init`, and after any `bd init` (bd sets
/// `.beads/hooks`).
///
/// A host-global hooksPath (e.g. a lefthook shim dir) or bd's `.beads/hooks`
/// would otherwise run the fixture's freshly wired lefthook.yml on setup
/// commits (`ddl init --gates` writes it) — `ah check` alone fails them.
/// Setup commits must run plain; where a test wants lefthook itself, it
/// invokes `lefthook run` directly, which reads lefthook.yml regardless of
/// hooksPath.
#[allow(dead_code)] // not every test binary that includes this module wires gates
pub fn pin_local_hooks_path(repo: &std::path::Path) {
    std::process::Command::new("git")
        .args(["config", "core.hooksPath", ".git/hooks"])
        .current_dir(repo)
        .status()
        .expect("git config core.hooksPath runs");
}
