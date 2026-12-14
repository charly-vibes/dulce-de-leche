//! dulce-de-leche (ddl) — orchestrator for the charly-vibes tool ecosystem.
//!
//! One binary, one command, any platform. Installs, configures, and updates
//! every charly-vibes tool from a single CLI.

pub mod agent_docs;
pub mod catalog;
pub mod cli;
pub mod commands;
pub mod compat;
pub mod contract_bundle;
pub mod diagnostics;
pub mod dot_ddl;
pub mod e2e;
pub mod error;
pub mod fleet_pins;
pub mod gates;
pub mod installer;
pub mod manifest;
pub mod output;
pub mod platform;
pub mod repo_status;
pub mod setup_wizard;
pub mod shim;
pub mod skills;
pub mod store;

// Re-export DdlConfig for use in tests and by downstream consumers.
pub use dot_ddl::DdlConfig;

use std::path::{Path, PathBuf};

/// Find the nearest `.ddl/` directory by walking up from CWD.
pub fn find_ddl_dir() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors()
        .map(|dir| dir.join(".ddl"))
        .find(|candidate| candidate.is_dir())
}

/// The version of ddl embedded at build time.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// START marker of ddl's own managed block in AGENTS.md, as written by
/// [`agents_block`] (genesis::aix `<!-- NAME:START -->` format). Shared
/// constant so the writer (init) and the checker (ddl.repo.blocks doctor
/// check, DDL-fw7) can never drift apart.
pub const DDL_AGENTS_MARKER: &str = "<!-- DDL:START -->";

/// START marker of the session-close protocol block (DDL-9kz.1). Same
/// genesis::aix `<!-- NAME:START -->` wrapping as [`DDL_AGENTS_MARKER`];
/// shared so the writer (gates wiring), the checker (ddl.repo.blocks), and
/// the block text can never drift apart unnoticed.
pub const SESSION_PROTOCOL_MARKER: &str = "<!-- SESSION-PROTOCOL:START -->";

/// The session-close ritual's bead-export line for a repository where bd
/// still lives at its legacy root path: the committed export is globally
/// ignored, hence the forced add.
pub const LEGACY_BD_EXPORT_LINE: &str =
    "bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl && git commit";

/// The session-close ritual's bead-export line once bd is relocated into
/// `.ddl/beads/`: no global rule ignores that path, so no `-f`.
pub const RELOCATED_BD_EXPORT_LINE: &str =
    "bd export -o .ddl/beads/issues.jsonl && git add .ddl/beads/issues.jsonl && git commit";

/// The bead-export line the session-close ritual renders for `relocated`
/// (design Risks — hard-coded legacy paths: the ritual is rendered from
/// the relocation state).
pub fn bd_export_line(relocated: bool) -> &'static str {
    if relocated {
        RELOCATED_BD_EXPORT_LINE
    } else {
        LEGACY_BD_EXPORT_LINE
    }
}

/// True when bd's state is relocated into `.ddl/beads/` in the repository
/// at `repo` — the directory the shim injects as `BEADS_DIR` for the
/// env-only tool.
pub fn bd_relocated(repo: &Path) -> bool {
    repo.join(".ddl").join("beads").is_dir()
}

/// The session-close ritual for a repository where bd IS relocated: step 4
/// names `.ddl/beads/issues.jsonl` and drops the forced add (task 6.2).
/// Kept as a separate verbatim block on purpose — agents copy command
/// lines literally, so each variant is spelled out whole and the
/// byte-identical legacy contract of [`session_protocol_block`] cannot
/// drift.
pub fn session_protocol_block_relocated() -> String {
    genesis::aix::agents_block(
        "SESSION-PROTOCOL",
        r#"
## Session-close protocol (every harness, every session)

A work session is NOT complete when the edits are done — it is complete
when the tracker and git reflect it. Close out with this ritual:

1. File issues for remaining work: `bd create <title>` (bd owns issue
   lifecycle; do not leave follow-ups in chat or TODO comments).
2. Run the quality gates: `just ci` (tests/linters/build; red -> green
   before you commit).
3. Close finished work with evidence: `bd close <id> -r "<what shipped,
   how verified>"`.
4. Export the tracker (git is the sync mechanism; bd lives under
   `.ddl/beads/`, which no global gitignore excludes):
   `bd export -o .ddl/beads/issues.jsonl && git add .ddl/beads/issues.jsonl && git commit`
5. `git pull --rebase` then `git push`. Work is NOT complete until the
   push succeeds; never say "ready to push when you are" — push.
6. `wai close` so the next session can resume cleanly.
"#,
    )
}

/// The session-close ritual for the repository at `repo`: relocated
/// tracker paths once bd is relocated, the legacy text otherwise.
pub fn session_protocol_block_for(repo: &Path) -> String {
    if bd_relocated(repo) {
        session_protocol_block_relocated()
    } else {
        session_protocol_block()
    }
}

/// Generate the harness-agnostic session-close ritual block (DDL-9kz.1).
///
/// pi traverses to the global `~/AGENTS.md` close protocol; harnesses that
/// stop at the repo root do repo work and never close it out. This block
/// carries the ritual verbatim — including the exact bead-export line,
/// because agents copy command lines literally — so every harness sees it
/// at the repo root. It is not harness-specific (no harness names) and does
/// not duplicate the wai managed block (which stays the wai reference);
/// the wai `close` step is named once as part of the ritual.
pub fn session_protocol_block() -> String {
    genesis::aix::agents_block(
        "SESSION-PROTOCOL",
        r#"
## Session-close protocol (every harness, every session)

A work session is NOT complete when the edits are done — it is complete
when the tracker and git reflect it. Close out with this ritual:

1. File issues for remaining work: `bd create <title>` (bd owns issue
   lifecycle; do not leave follow-ups in chat or TODO comments).
2. Run the quality gates: `just ci` (tests/linters/build; red -> green
   before you commit).
3. Close finished work with evidence: `bd close <id> -r "<what shipped,
   how verified>"`.
4. Export the tracker (git is the sync mechanism; the global gitignore
   excludes `.beads/`, hence the forced add):
   `bd export -o .beads/issues.jsonl && git add -f .beads/issues.jsonl && git commit`
5. `git pull --rebase` then `git push`. Work is NOT complete until the
   push succeeds; never say "ready to push when you are" — push.
6. `wai close` so the next session can resume cleanly.
"#,
    )
}

/// Generate ddl's agents block for AIX artifacts (llm.txt, AGENTS.md).
///
/// Uses genesis::aix::agents_block for consistent marker wrapping.
pub fn agents_block() -> String {
    genesis::aix::agents_block(
        "DDL",
        &format!(
            r#"
## dulce-de-leche (ddl v{version})

Orchestrator for the charly-vibes tool ecosystem. Run `ddl init` to
install and configure all tools. Run `ddl status` for a health overview.

Commands:
- init     Bootstrap the toolset
- install  Install a single tool
- status   Show health overview
- doctor   Run diagnostics
- version  Show versions
- upgrade  Update tools
- migrate  Migrate configs
- scope    Show active .ddl/
"#,
            version = VERSION
        ),
    )
}
