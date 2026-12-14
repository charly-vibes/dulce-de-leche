//! Purpose: argv[0]-dispatched tool shim — runs a bare tool call against the
//! nearest repository's locked store version.
//! Responsibilities: find the nearest `.ddl/tools.lock` by walking up from
//! the cwd, resolve the invoked tool's version and store binary, and exec it
//! with argv, stdio and exit code unchanged; exit 127 with remediation when
//! the tool or version is not resolvable, never consulting PATH.
//! Rationale: design D2 — the shim is the global ddl binary itself, so a
//! hardlink (or copy) named `<tool>` behaves as that tool's shim without a
//! second binary target (DDL-5e98.1.3). Self-names (`ddl`, …) fall through
//! to this binary's own CLI: the shim IS the resolver, so the environment
//! commands (`sync`, `install`, `upgrade`, `gc`) always execute in the
//! resolver's ddl — a repository's locked `ddl` entry is never executed
//! for them (DDL-5e98.1.4, design D5). Resolution order inside the shim is
//! design D5 verbatim: nearest repository lock, then — only when no lock
//! exists anywhere above the cwd — the global default environment, seeded
//! from the fleet pins on first use (DDL-5e98.1.15); everything else
//! exits 127 with remediation, never "next binary on PATH". Exec also
//! injects `<TOOL>_DIR` for env-only tools from the registry's
//! `Relocation::EnvOnly` (DDL-5e98.3.3, spec dot-ddl § Native
//! Relocation): the var is set to the nearest existing `.ddl/<dir>/` only
//! when the caller has not set it, so bd and dont read relocated state
//! before their native lookup ships.

use std::path::{Path, PathBuf};
use std::process;

use crate::dot_ddl::ToolsLock;
use crate::platform::{Platform, Relocation};
use crate::store;

/// Run the shim when the binary was invoked under a managed tool name;
/// returns `true` when the invocation was handled and the process is about
/// to exit.
///
/// Self-names fall through to normal CLI parsing: this binary is the
/// resolver, so every `ddl` invocation — in particular the environment
/// commands `sync`, `install`, `upgrade` and `gc` — runs on the resolver's
/// own ddl, never on the repository's locked `ddl` entry (DDL-5e98.1.4,
/// design D5). The floor itself is enforced where the declaration is read,
/// in `commands::sync`.
pub fn dispatch_if_shim() -> bool {
    let Some(name) = invoked_name() else {
        return false;
    };
    if crate::platform::is_self_name(&name) {
        return false;
    }
    run(&name, std::env::args_os().skip(1));
    true
}

/// The basename the binary was invoked as, without a Windows `.exe` suffix.
fn invoked_name() -> Option<String> {
    let argv0 = std::env::args_os().next()?;
    let name = Path::new(&argv0).file_name()?.to_string_lossy().to_string();
    Some(name.strip_suffix(".exe").unwrap_or(&name).to_string())
}

/// The nearest `.ddl/tools.lock`, walking up from `start`.
fn nearest_lock(start: &Path) -> Option<PathBuf> {
    let mut dir = Some(start);
    while let Some(d) = dir {
        let candidate = d.join(".ddl").join("tools.lock");
        if candidate.is_file() {
            return Some(candidate);
        }
        dir = d.parent();
    }
    None
}

/// Resolve `tool` from the nearest lock and exec the store binary with
/// `args`; exit 127 with remediation on any miss. A repository lock is
/// authoritative: a tool it does not list never consults the global
/// environment or PATH (design D5 step 2).
fn run(tool: &str, args: impl Iterator<Item = std::ffi::OsString>) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(lock_path) = nearest_lock(&cwd) else {
        global_run(tool, args);
    };
    let lock = ToolsLock::load(&lock_path)
        .ok()
        .flatten()
        .unwrap_or_default();
    let Some(entry) = lock.tools.get(tool) else {
        exit_127(&format!(
            "{tool}: not in this repository's lock ({}).\nRun `ddl install \
             {tool}` to add it — the global environment is not consulted.",
            lock_path.display()
        ));
    };
    exec_locked(tool, &entry.version, args);
}

/// The global default environment (DDL-5e98.1.15, design D5 step 3):
/// answers only when no repository lock exists anywhere above the cwd.
/// Seeded from the fleet pins on first use; a tool it does not list exits
/// 127 suggesting the global install — the lock replaces "whatever is on
/// PATH" as the fallback that does not exist.
fn global_run(tool: &str, args: impl Iterator<Item = std::ffi::OsString>) -> ! {
    let home = store_dir();
    let lock = match store::ensure_global_lock(&home) {
        Ok(lock) => lock,
        Err(e) => exit_127(&format!(
            "{tool}: the global default environment ({}) cannot be read: \
             {e}.\nRun `ddl sync` to repair it.",
            store::global_lock_path(&home).display()
        )),
    };
    let Some(entry) = lock.tools.get(tool) else {
        exit_127(&format!(
            "{tool}: not in the global default environment ({}).\nRun `ddl \
             install --global {tool}` to add it.",
            store::global_lock_path(&home).display()
        ));
    };
    exec_locked(tool, &entry.version, args);
}

/// Exec the locked version's store binary, or exit 127 naming the missing
/// store entry.
fn exec_locked(tool: &str, version: &str, args: impl Iterator<Item = std::ffi::OsString>) -> ! {
    let target = Platform::detect().map(|p| p.as_str());
    let binary = target
        .map(|t| store::entry_path(&store::store_root(&store_dir()), tool, version, &t))
        .map(|entry_path| store::entry_binary(&entry_path, tool));
    match binary.filter(|b| b.is_file()) {
        Some(binary) => exec(&binary, args, env_injection(tool)),
        None => exit_127(&format!(
            "{tool} {version}: the locked version is missing from the tool \
             store.\nRun `ddl sync` to install it."
        )),
    }
}

/// The env-only relocation injection (DDL-5e98.3.3, spec dot-ddl § Native
/// Relocation): for a tool whose state lives only behind an env var — the
/// registry's `Relocation::EnvOnly` — the var to set and the nearest
/// `.ddl/<dir>/` to set it to, when that directory exists and the caller
/// has not set the var. An explicit value (even an empty one) is never
/// changed; tools without env-only relocation inject nothing.
fn env_injection(tool: &str) -> Option<(String, PathBuf)> {
    let (dir_name, var) = match crate::platform::find_tool(tool)?.relocation {
        Relocation::EnvOnly { dir, env_var, .. } => (dir, env_var),
        _ => return None,
    };
    if std::env::var_os(var).is_some() {
        return None;
    }
    let cwd = std::env::current_dir().ok()?;
    let mut dir = Some(cwd);
    while let Some(d) = dir {
        let candidate = d.join(".ddl").join(dir_name);
        if candidate.is_dir() {
            return Some((var.to_string(), candidate));
        }
        dir = d.parent().map(Path::to_path_buf);
    }
    None
}

/// The shim's own store root: `DDL_HOME` when set, else the default home.
fn store_dir() -> PathBuf {
    std::env::var("DDL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| store::ddl_home().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Exec the tool binary with inherited stdio and its exit code; the
/// env-only relocation injection (if any) is applied on top of the
/// inherited environment.
fn exec(
    binary: &Path,
    args: impl Iterator<Item = std::ffi::OsString>,
    injection: Option<(String, PathBuf)>,
) -> ! {
    let mut command = process::Command::new(binary);
    command.args(args);
    if let Some((var, dir)) = injection {
        command.env(var, dir);
    }
    let status = command.status();
    match status {
        Ok(status) => process::exit(status.code().unwrap_or(1)),
        Err(e) => exit_127(&format!("{}: failed to execute: {e}", binary.display())),
    }
}

/// Print remediation text to stderr and exit 127.
fn exit_127(message: &str) -> ! {
    eprintln!("{message}");
    process::exit(127)
}
