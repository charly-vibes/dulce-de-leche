//! Purpose: argv[0]-dispatched tool shim — runs a bare tool call against the
//! nearest repository's locked store version.
//! Responsibilities: find the nearest `.ddl/tools.lock` by walking up from
//! the cwd, resolve the invoked tool's version and store binary, and exec it
//! with argv, stdio and exit code unchanged; exit 127 with remediation when
//! the tool or version is not resolvable, never consulting PATH.
//! Rationale: design D2 — the shim is the global ddl binary itself, so a
//! hardlink (or copy) named `<tool>` behaves as that tool's shim without a
//! second binary target (DDL-5e98.1.3).

use std::path::{Path, PathBuf};
use std::process;

use crate::dot_ddl::ToolsLock;
use crate::platform::Platform;
use crate::store;

/// Run the shim when the binary was invoked under a managed tool name;
/// returns `true` when the invocation was handled and the process is about
/// to exit (self-names like `ddl` fall through to normal CLI parsing).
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
/// `args`; exit 127 with remediation on any miss. Never falls back to PATH
/// or the global default environment.
fn run(tool: &str, args: impl Iterator<Item = std::ffi::OsString>) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(lock_path) = nearest_lock(&cwd) else {
        exit_127(&format!(
            "{tool}: no repository environment found (no .ddl/tools.lock in \
             any parent directory).\nRun `ddl install {tool}` in your \
             repository to pin and install it."
        ));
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
    let version = &entry.version;
    let target = Platform::detect().map(|p| p.as_str());
    let binary = target
        .map(|t| store::entry_path(&store::store_root(&store_dir()), tool, version, &t))
        .map(|entry_path| store::entry_binary(&entry_path, tool));
    match binary.filter(|b| b.is_file()) {
        Some(binary) => exec(&binary, args),
        None => exit_127(&format!(
            "{tool} {version}: the locked version is missing from the tool \
             store.\nRun `ddl sync` to install it."
        )),
    }
}

/// The shim's own store root: `DDL_HOME` when set, else the default home.
fn store_dir() -> PathBuf {
    std::env::var("DDL_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| store::ddl_home().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Exec the tool binary with inherited stdio and its exit code.
fn exec(binary: &Path, args: impl Iterator<Item = std::ffi::OsString>) {
    let status = process::Command::new(binary).args(args).status();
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
