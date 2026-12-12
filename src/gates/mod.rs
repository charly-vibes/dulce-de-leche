//! `ddl init --gates` wiring — the end state users actually ask for.
//!
//! Responsibilities:
//! - lefthook.yml managed blocks: pre-commit (ah check, pretender gate,
//!   spk lint) and pre-push (ah check), plus commit-msg (commit-citation,
//!   DDL-c0a9.13), inserted *inside* `commands:`,
//!   idempotent, and self-repairing against the espectacular mangle class
//!   (markers glued to content, block outside `commands:`, duplicates)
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
mod lefthook;
mod run;
mod selftest;
#[cfg(test)]
mod tests;
mod wiring;

pub use beads::*;
pub use close_evidence::*;
pub use commit_citation::*;
pub use detect::*;
pub use lefthook::*;
pub use run::*;
pub use selftest::*;
pub use wiring::*;
