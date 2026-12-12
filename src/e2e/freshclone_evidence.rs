//! Evidence plumbing for the fresh-clone probe executor
//! (`freshclone_run.rs`, DDL-c0a9.16): the envelope `steps[]` entry
//! shape (index, title, command, exit_code, duration_ms, output_tail —
//! D4), bounded combined output tails, and the mechanism evidence
//! builder. Unset fields are omitted by the evidence type's serde
//! attrs; nothing here emits a null.

use serde_json::json;

use super::ProbeEvidence;
use crate::e2e::freshclone::QuickstartStep;
use crate::e2e::freshclone_runtime::StepRun;

/// Output tail kept per step (chars) — evidence stays bounded.
const TAIL_CHARS: usize = 2000;

/// The stop-the-probe detail for a failing step: position, exit code,
/// and the step's title.
pub(crate) fn step_failed(number: usize, total: usize, exit_code: i32, title: &str) -> String {
    format!("quickstart step {number} of {total} failed (exit {exit_code}): {title}")
}

/// The probe's evidence: mechanism + per-step entries.
pub(crate) fn freshclone_evidence(mechanism: &str, steps: Vec<serde_json::Value>) -> ProbeEvidence {
    ProbeEvidence {
        mechanism: Some(mechanism.to_string()),
        steps,
        ..ProbeEvidence::default()
    }
}

/// One evidence `steps[]` entry: index, title, command, exit code,
/// duration, output tail.
pub(crate) fn step_entry(
    step: &QuickstartStep,
    script: &str,
    run: &StepRun,
    duration_ms: u64,
) -> serde_json::Value {
    json!({
        "index": step.index,
        "title": step.title,
        "command": script,
        "exit_code": run.exit_code,
        "duration_ms": duration_ms,
        "output_tail": combined_tail(run),
    })
}

/// Combined stdout+stderr, truncated to the last [`TAIL_CHARS`] chars.
fn combined_tail(run: &StepRun) -> String {
    let stderr_cow = String::from_utf8_lossy(&run.stderr);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout).trim_end(),
        stderr_cow.trim_end()
    )
    .trim()
    .to_string();
    let skip = combined.chars().count().saturating_sub(TAIL_CHARS);
    combined.chars().skip(skip).collect()
}

/// Output tail of a failed child (clone failure detail).
pub(crate) fn tail_text(output: &std::process::Output) -> String {
    combined_tail(&StepRun {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: output.stdout.clone(),
        stderr: output.stderr.clone(),
    })
}
