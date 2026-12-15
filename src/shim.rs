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
//! exits 127 with remediation, never "next binary on PATH". A `[dev]`
//! entry in the declaring repository's `.ddl/tools.toml` replaces the
//! store lookup inside that repository: the shim runs the incremental
//! build, then executes the built binary — `DDL_DEV_SKIP_BUILD=1` skips
//! the build when the binary exists, a failed build exits with its code
//! and never falls back to the store, and the child runs with
//! `DDL_SELF_RESOLVED=1` so the dev-built ddl does not re-resolve its own
//! override (DDL-5e98.1.6, spec § Dev Override; self-names consult the
//! override for the `[dev] ddl` dogfood, environment commands never do).
//! The repo-locked `ddl` exec carries the same `DDL_SELF_RESOLVED` marker
//! (DDL-5e98.1.19, spec § Lock Schema Compatibility), so a store entry
//! built from this crate cannot re-enter resolution from its own CLI.
//! Exec also injects `<TOOL>_DIR` for env-only tools from the registry's
//! `Relocation::EnvOnly` (DDL-5e98.3.3, spec dot-ddl § Native
//! Relocation): the var is set to the nearest existing `.ddl/<dir>/` only
//! when the caller has not set it, so bd and dont read relocated state
//! before their native lookup ships.

use std::path::{Path, PathBuf};
use std::process;

use crate::dot_ddl::{DevOverride, LOCK_SCHEMA, ToolsLock, ToolsToml};
use crate::platform::{Platform, Relocation};
use crate::store;

/// Set on every shim-resolved self exec (the `[dev]` HEAD build and the
/// repo-locked ddl): the child was already resolved, so its self-names run
/// its own CLI instead of re-entering repository resolution — a store
/// entry built from this crate would otherwise exec itself forever.
const SELF_RESOLVED_VAR: &str = "DDL_SELF_RESOLVED";

/// Run the shim when the binary was invoked under a managed tool name;
/// returns `true` when the invocation was handled and the process is about
/// to exit.
///
/// Self-names run this binary's own CLI — the shim IS the resolver — with
/// two repository-scoped exceptions below. The dev build itself runs with
/// `DDL_SELF_RESOLVED=1`, so it never re-resolves its own override.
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
    if !crate::platform::is_self_name(&name) {
        run(&name, std::env::args_os().skip(1));
        return true;
    }
    if std::env::var_os(SELF_RESOLVED_VAR).is_some() {
        return false;
    }
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if args.is_empty() || is_env_command(&args) {
        return false;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match resolve(&cwd, &name) {
        Resolution::Dev { root, dev } => run_dev(&name, &dev, &root, std::env::args_os().skip(1)),
        Resolution::Locked { version } => exec_locked(
            &name,
            &version,
            std::env::args_os().skip(1),
            Some((SELF_RESOLVED_VAR, "1")),
        ),
        Resolution::NewerSchema { found, lock } => exit_newer_schema(&lock, found),
        Resolution::NoRepository | Resolution::ToolMissing { .. } => false,
    }
}

/// The resolution outcome for one tool below `cwd` (design D5 order, spec
/// tool-environments § Shim Resolution + § Dev Override + § Lock Schema
/// Compatibility): nearest repository lock wins; a `[dev]` entry in its
/// declaration replaces the store lookup; a lock the shim cannot serve is
/// refused. The bench (benches/shim.rs) pins this path's latency.
pub enum Resolution {
    /// No `.ddl/tools.lock` exists above `cwd` — the global default
    /// environment owns the resolution (or, for self-names, the resolver
    /// itself).
    NoRepository,
    /// The nearest lock declares a schema newer than this ddl reads.
    NewerSchema {
        /// The schema the lock declares.
        found: i64,
        /// The refusing lock's path, for the remediation message.
        lock: PathBuf,
    },
    /// A `[dev]` override declared by the lock's repository.
    Dev {
        /// The repository root the override's paths resolve against.
        root: PathBuf,
        /// The declared build and binary.
        dev: DevOverride,
    },
    /// The nearest lock lists the tool at this store version.
    Locked {
        /// The locked version.
        version: String,
    },
    /// The nearest lock exists but does not list the tool.
    ToolMissing {
        /// The lock that does not list the tool, for the remediation.
        lock: PathBuf,
        /// The INVOCATION name the user typed, for the install hint.
        invocation: String,
    },
}

/// Resolve `tool` from the nearest lock above `cwd`. A newer schema is
/// refused before anything is served from the lock; the `[dev]` override
/// replaces the store lookup inside its declaring repository; an
/// unreadable declaration overrides nothing, and an unreadable lock lists
/// nothing.
pub fn resolve(cwd: &Path, tool: &str) -> Resolution {
    let Some(lock_path) = nearest_lock(cwd) else {
        return Resolution::NoRepository;
    };
    let lock = ToolsLock::load(&lock_path).ok().flatten();
    if let Some(lock) = &lock
        && lock.schema > LOCK_SCHEMA
    {
        return Resolution::NewerSchema {
            found: lock.schema,
            lock: lock_path,
        };
    }
    // Dev overrides key on the INVOCATION name (`[dev] spk`) — what the
    // gate calls is what the override declares.
    if let Some(dev) = dev_override(&lock_path, tool) {
        return Resolution::Dev {
            root: lock_path
                .parent()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(".")),
            dev,
        };
    }
    // Locks and the store are registry-keyed; an invocation name
    // (specodelic ships `spk`) maps back through the registry.
    let registry_tool = crate::platform::registry_name_for(tool)
        .unwrap_or(tool)
        .to_string();
    match lock.unwrap_or_default().tools.get(&registry_tool) {
        Some(entry) => Resolution::Locked {
            version: entry.version.clone(),
        },
        None => Resolution::ToolMissing {
            lock: lock_path,
            invocation: tool.to_string(),
        },
    }
}

/// The newer-schema refusal: exit 1 naming both schema numbers and the
/// shim refresh (spec § Lock Schema Compatibility).
fn exit_newer_schema(lock: &Path, found: i64) -> ! {
    eprintln!(
        "{}: lock schema {found} is newer than this ddl reads (schema \
         {LOCK_SCHEMA}).\nRun `ddl upgrade --global ddl` to refresh the \
         shims.",
        lock.display()
    );
    process::exit(1)
}

/// The environment commands that always execute in the resolver's own ddl
/// (spec tool-environments § Environment Commands Run on the Resolver).
/// The scan covers flag-first forms (`ddl --verbose sync`): a command name
/// anywhere in argv is the resolver's business, never the locked or dev
/// binary's.
fn is_env_command(args: &[std::ffi::OsString]) -> bool {
    args.iter().any(|arg| {
        ["sync", "install", "upgrade", "gc"]
            .iter()
            .any(|cmd| arg == std::ffi::OsStr::new(cmd))
    })
}

/// The `[dev]` entry for `tool` in the repository owning `lock_path` (the
/// sibling `.ddl/tools.toml`), when one is declared. An unparsable
/// declaration overrides nothing — the store resolution continues.
fn dev_override(lock_path: &Path, tool: &str) -> Option<DevOverride> {
    let declaration = lock_path.parent()?.join("tools.toml");
    let text = std::fs::read_to_string(declaration).ok()?;
    let mut dev = ToolsToml::parse(&text).ok()?.dev;
    if let Some(override_) = dev.remove(tool) {
        return Some(override_);
    }
    // The inverse alias (DDL-h31w): `[dev]` keys are invocation names
    // (`[dev] spk`), but gates also spawn the tool under its REGISTRY name
    // (`specodelic`) — both invocations must serve the same override, the
    // same way the store resolution maps either name to the registry key.
    let registry = crate::platform::registry_name_for(tool)?;
    dev.remove(crate::platform::invocation_name(registry).as_ref())
}

/// Run the dev override (DDL-5e98.1.6): the incremental build in the
/// repository root — skipped only when `DDL_DEV_SKIP_BUILD=1` and the
/// binary already exists — then exec the built binary with the original
/// arguments. A non-zero build exit is this process's exit; the store is
/// never consulted. The child runs with [`SELF_RESOLVED_VAR`] so a
/// dev-built ddl does not re-resolve its own override.
fn run_dev(
    tool: &str,
    dev: &DevOverride,
    repo_root: &Path,
    args: impl Iterator<Item = std::ffi::OsString>,
) -> ! {
    let binary = repo_root.join(&dev.bin);
    let skip = std::env::var("DDL_DEV_SKIP_BUILD").is_ok_and(|v| v == "1") && binary.is_file();
    if !skip {
        match shell_build(&dev.build, repo_root).status() {
            Ok(status) if status.success() => {}
            Ok(status) => process::exit(status.code().unwrap_or(1)),
            Err(e) => exit_127(&format!(
                "{tool}: the dev build command could not start: {e}"
            )),
        }
    }
    if !binary.is_file() {
        exit_127(&format!(
            "{tool}: the dev override binary {} is missing.\nRun the declared \
             build, or unset DDL_DEV_SKIP_BUILD.",
            binary.display()
        ));
    }
    exec(&binary, args, None, Some((SELF_RESOLVED_VAR, "1")))
}

/// The dev build command under a shell in the repository root, with
/// inherited stdio so the build output streams through the shim. The shell
/// is named absolutely: the shim often runs with a hostile or minimal PATH
/// (`/bin/sh` is POSIX-guaranteed; `cmd.exe` is on the Windows system
/// search path), so a PATH lookup could resolve to nothing at all.
#[cfg(unix)]
fn shell_build(command: &str, cwd: &Path) -> process::Command {
    let mut command_build = process::Command::new("/bin/sh");
    command_build.arg("-c").arg(command).current_dir(cwd);
    command_build
}

/// The dev build command under a shell in the repository root, with
/// inherited stdio so the build output streams through the shim. The shell
/// is named absolutely: the shim often runs with a hostile or minimal PATH
/// (`/bin/sh` is POSIX-guaranteed; `cmd.exe` is on the Windows system
/// search path), so a PATH lookup could resolve to nothing at all.
#[cfg(windows)]
fn shell_build(command: &str, cwd: &Path) -> process::Command {
    let mut command_build = process::Command::new("cmd.exe");
    command_build.arg("/C").arg(command).current_dir(cwd);
    command_build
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
    // Store paths and locks are registry-keyed; the invocation name (what
    // argv[0] says) maps back through the registry for every lookup.
    let registry_tool = crate::platform::registry_name_for(tool)
        .unwrap_or(tool)
        .to_string();
    match resolve(&cwd, tool) {
        Resolution::NoRepository => global_run(&registry_tool, args),
        Resolution::Dev { root, dev } => run_dev(tool, &dev, &root, args),
        Resolution::Locked { version } => exec_locked(&registry_tool, &version, args, None),
        Resolution::NewerSchema { found, lock } => exit_newer_schema(&lock, found),
        Resolution::ToolMissing { lock, invocation } => exit_127(&format!(
            "{tool}: not in this repository's lock ({}).\nRun `ddl install \
             {invocation}` to add it — the global environment is not consulted.",
            lock.display()
        )),
    }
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
    if lock.schema > LOCK_SCHEMA {
        exit_newer_schema(&store::global_lock_path(&home), lock.schema);
    }
    let Some(entry) = lock.tools.get(tool) else {
        exit_127(&format!(
            "{tool}: not in the global default environment ({}).\nRun `ddl \
             install --global {tool}` to add it.",
            store::global_lock_path(&home).display()
        ));
    };
    exec_locked(tool, &entry.version, args, None);
}

/// Exec the locked version's store binary, or exit 127 naming the missing
/// store entry. `extra_env` carries [`SELF_RESOLVED_VAR`] when the locked
/// binary is the shim's own name.
fn exec_locked(
    tool: &str,
    version: &str,
    args: impl Iterator<Item = std::ffi::OsString>,
    extra_env: Option<(&'static str, &'static str)>,
) -> ! {
    let target = Platform::detect().map(|p| p.as_str());
    let binary = target
        .map(|t| store::entry_path(&store::store_root(&store_dir()), tool, version, &t))
        .map(|entry_path| store::entry_binary(&entry_path, tool));
    match binary.filter(|b| b.is_file()) {
        Some(binary) => exec(&binary, args, env_injection(tool), extra_env),
        None if crate::platform::is_self_name(tool) => {
            // The self row: ddl's own install guard refuses self
            // store-writes, so the store can never hold ddl. The running
            // resolver serves the invocation (spec: environment commands
            // run on the resolver; the resolver's view is the reference),
            // marked self-resolved so a copy named `ddl` does not
            // re-resolve. A version mismatch prints an advisory naming
            // both — never a silent wrong-version run (found blocking
            // DDL-5e98.1.13's canary meter).
            if version != crate::VERSION {
                eprintln!(
                    "{tool} {version} is locked, but the running ddl is {} — \
                     serving the running resolver",
                    crate::VERSION
                );
            }
            let exe = std::env::current_exe().unwrap_or_else(|e| {
                exit_127(&format!("{tool}: the running binary is unknown: {e}"))
            });
            exec(
                &exe,
                args,
                env_injection(tool),
                Some((SELF_RESOLVED_VAR, "1")),
            )
        }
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
/// inherited environment, plus `extra_env` (the `DDL_SELF_RESOLVED` marker
/// for dev-built children).
fn exec(
    binary: &Path,
    args: impl Iterator<Item = std::ffi::OsString>,
    injection: Option<(String, PathBuf)>,
    extra_env: Option<(&'static str, &'static str)>,
) -> ! {
    let mut command = process::Command::new(binary);
    command.args(args);
    if let Some((var, dir)) = injection {
        command.env(var, dir);
    }
    if let Some((var, value)) = extra_env {
        command.env(var, value);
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
