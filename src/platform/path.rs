//! PATH precedence — where managed-tool binaries shadow the shims.
//!
//! Purpose: the one PATH-order predicate shared by `ddl init` (the offer)
//! and `ddl doctor` (the failure) so both answer identically.
//! Responsibilities: scan PATH in order and report the first directory
//! ahead of the shims directory that holds a managed tool binary.
//! Rationale (DDL-5e98.1.18, spec tool-environments § Shim PATH
//! Precedence): a directory with a managed binary before the shims
//! directory defeats the lock — bare tool calls resolve the stray binary.
//! The shims directory being absent from PATH entirely is the
//! not-yet-wired state `ddl init` offers to fix, so it is not a shadowing
//! finding: doctor reports only when a tool directory actually precedes
//! wired shims.

use std::path::{Path, PathBuf};

use super::MANAGED_TOOLS;

/// The first PATH directory that (a) precedes `shims_dir` and (b) holds a
/// managed tool binary — the shadowing directory. Directories after the
/// shims directory never shadow; a PATH without the shims directory
/// shadows nothing — that is the not-yet-wired state `ddl init` offers to
/// fix, so `None`.
pub fn first_shim_shadow(shims_dir: &Path) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    let mut shadow: Option<PathBuf> = None;
    let mut shims_seen = false;
    for dir in std::env::split_paths(&paths) {
        if dir == shims_dir {
            shims_seen = true;
            break;
        }
        if shadow.is_none() && dir_holds_managed_tool(&dir) {
            shadow = Some(dir);
        }
    }
    if shims_seen { shadow } else { None }
}

/// Whether `dir` contains a binary under a managed tool's registry name or
/// crate name — either spelling shadows the shim. The `.exe` suffix is
/// checked alongside the bare name, where executability is carried by the
/// extension.
fn dir_holds_managed_tool(dir: &Path) -> bool {
    MANAGED_TOOLS.iter().any(|tool| {
        let mut names = vec![tool.name];
        if tool.crate_name != tool.name {
            names.push(tool.crate_name);
        }
        names
            .iter()
            .any(|name| dir.join(name).is_file() || dir.join(format!("{name}.exe")).is_file())
    })
}
