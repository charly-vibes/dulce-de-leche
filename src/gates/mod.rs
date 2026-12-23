//! `ddl init --gates` wiring — the end state users actually ask for.
//!
//! Responsibilities:
//! - lefthook.yml managed blocks: pre-commit (ah check, pretender gate,
//!   spk lint, close-evidence, gate stamp) and pre-push (ah check), plus
//!   post-commit (gate-guard), inserted *inside*
//!   `commands:`, idempotent, and self-repairing against the espectacular
//!   mangle class (markers glued to content, block outside `commands:`,
//!   duplicates)
//! - sad gate: invoke `sad hooks install` when sad is on PATH (sad owns
//!   its markers and gate command); advisory skip or refusal note otherwise
//! - .gitignore entries for tool data dirs (.testaruda/, .pretender/)
//! - beads no-db and ticket-schema validation stamping in .beads/config.yaml
//!   (metadata schema + `on-close: error`, with additive migrations for
//!   spans predating the close gate and the epic lane/estimate exemption)
//! - canonical AGENTS.md blocks: session-close protocol (DDL-9kz.1) and
//!   beads storage semantics (DDL-4jvz) — both self-repairing managed spans
//! - brief-render drift gate (DDL-4jvz): a self-contained `ddl-brief-drift`
//!   pre-commit command armed, content-based, only where a podras brief
//!   render is committed
//! - close-evidence gate (DDL-c0a9.12): a self-contained `ddl-close-evidence`
//!   pre-commit command, armed by default, that re-exports the tracked
//!   beads export before gating the staged closes — so the scan sees the
//!   post-export index under any lefthook execution order
//! - silent-skip guard (DDL-12ar): a `ddl-gate-stamp` pre-commit tail
//!   writes `<git-dir>/ddl/gate-run` (timestamp + pre-commit HEAD) after
//!   the gates, and a `ddl-gate-guard` post-commit command verifies the
//!   marker against the new HEAD — absence/mismatch prints a LOUD
//!   non-fatal warning (post-commit cannot undo the commit) and appends
//!   to `<git-dir>/ddl/gate-warn.log`, which `ddl doctor` surfaces
//! - init ordering: openspec init BEFORE ah init (ah needs openspec/)
//!
//! Read-only counterpart (DDL-6zn.5): `detect_lefthook_gates_problems`
//! inspects the on-disk wiring without mutating it — the repo-aware doctor
//! uses it as the single source of truth for "gates wired".

mod beads;
mod citation_scan;
mod citation_store;
mod close_evidence;
mod commit_citation;
mod detect;
mod help_snapshot;
mod lefthook;
mod run;
mod selftest;
mod standard;
#[cfg(test)]
mod tests;
mod wiring;

pub use beads::*;
pub use close_evidence::*;
pub use commit_citation::*;
pub use detect::*;
pub use help_snapshot::*;
pub use lefthook::*;
pub use run::*;
pub use selftest::*;
pub use standard::*;
pub use wiring::*;
