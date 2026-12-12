//! The fresh-clone probe's container seam (DDL-c0a9.16, slice 2).
//!
//! [`ContainerRuntime`] abstracts exactly what the executor
//! (`freshclone_run.rs`) needs: reachability, image digest, a detached
//! container with the probe clone mounted at `/workspace`, captured
//! in-container `sh -c` runs, and teardown. Requests bundle their
//! arguments ([`Start`], [`Exec`]) so implementations stay small — the
//! pretender test-role param cap is 2. Production resolves a
//! [`CliRuntime`] — podman preferred, docker fallback (spec resolution
//! order), each requiring the binary on PATH AND a reachable engine
//! (`<bin> info`). Tests inject a fake and never invoke real
//! docker/podman (tests/e2e_freshclone_run.rs).

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::diagnostics::which;
use crate::installer::run_child_captured;

/// Wall-clock cap for cheap runtime calls (info, inspect, rm) — a hung
/// engine cannot stall the probe past this (DDL-1z1 discipline).
const QUICK_DEADLINE: Duration = Duration::from_secs(10);

/// Captured outcome of one in-container script invocation.
#[derive(Debug)]
pub struct StepRun {
    /// Child exit code; `-1` when killed by a signal (no numeric code).
    pub exit_code: i32,
    /// Captured stdout.
    pub stdout: Vec<u8>,
    /// Captured stderr.
    pub stderr: Vec<u8>,
}

/// One container start request: mount `workdir` at `/workspace`, network
/// disabled. First use may pull the image, hence the generous `deadline`.
pub struct Start<'a> {
    /// The image to run (baseline `fedora:latest` unless overridden).
    pub image: &'a str,
    /// Host directory mounted at `/workspace` (the probe clone).
    pub workdir: &'a Path,
    /// Wall-clock budget for the start (pulls included); the child is
    /// killed when it expires.
    pub deadline: Duration,
}

/// One in-container script invocation (`sh -c`, output captured).
pub struct Exec<'a> {
    /// The container id returned by [`ContainerRuntime::start`].
    pub container: &'a str,
    /// The shell script to run (one extracted step's commands joined).
    pub script: &'a str,
    /// Wall-clock budget; the child is killed when it expires.
    pub deadline: Duration,
}

/// The container seam between the fresh-clone probe and the host
/// runtime. Object-safe so the probe takes `Option<&dyn ContainerRuntime>`
/// — the injection point that keeps tests container-free.
pub trait ContainerRuntime {
    /// Mechanism token for the evidence `mechanism` field
    /// (`freshclone-<name>`).
    fn name(&self) -> &str;

    /// Cheap engine reachability probe; a binary present but unreachable
    /// does not count as a runtime (D-slice detection: present AND
    /// reachable).
    fn reachable(&self) -> bool;

    /// The resolvable image digest, `None` when it cannot be resolved.
    fn image_digest(&self, image: &str) -> Option<String>;

    /// Start a detached container per `call` and return its id.
    fn start(&self, call: &Start) -> Result<String, String>;

    /// Run one shell script in the container per `call`, captured.
    fn exec(&self, call: &Exec) -> Result<StepRun, String>;

    /// Best-effort container removal (teardown; errors ignored).
    fn remove(&self, container: &str);
}

/// A podman/docker CLI runtime; `bin` selects the binary. Both CLIs
/// share the `run/exec/inspect/rm` shapes this probe needs.
pub struct CliRuntime {
    bin: &'static str,
}

/// Resolve the probe's container runtime: podman → docker, each requiring
/// the binary on PATH AND a reachable engine; `None` = no usable runtime.
pub fn detect_runtime() -> Option<CliRuntime> {
    ["podman", "docker"]
        .into_iter()
        .map(|bin| CliRuntime { bin })
        .find(|rt| rt.reachable())
}

impl CliRuntime {
    /// One budgeted CLI call with captured output.
    fn call(&self, args: &[&str], deadline: Duration) -> Result<std::process::Output, String> {
        run_child_captured(Command::new(self.bin).args(args), deadline)
            .map_err(|err| err.to_string())
    }
}

impl ContainerRuntime for CliRuntime {
    fn name(&self) -> &str {
        self.bin
    }

    fn reachable(&self) -> bool {
        which(self.bin).is_some()
            && run_child_captured(Command::new(self.bin).arg("info"), QUICK_DEADLINE)
                .is_ok_and(|out| out.status.success())
    }

    fn image_digest(&self, image: &str) -> Option<String> {
        let out = self
            .call(
                &["image", "inspect", "--format", "{{.Id}}", image],
                QUICK_DEADLINE,
            )
            .ok()?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !id.is_empty()).then_some(id)
    }

    fn start(&self, call: &Start) -> Result<String, String> {
        let mount = format!("{}:/workspace", call.workdir.display());
        let mut args = vec![
            "run",
            "--detach",
            "--network",
            "none",
            "--volume",
            mount.as_str(),
            "--workdir",
            "/workspace",
        ];
        args.push(call.image);
        args.extend(["sleep", "infinity"]);
        let out = self.call(&args, call.deadline)?;
        if !out.status.success() {
            return Err(format!(
                "{} run --detach failed: {}",
                self.bin,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if id.is_empty() {
            Err(format!("{} run printed no container id", self.bin))
        } else {
            Ok(id)
        }
    }

    fn exec(&self, call: &Exec) -> Result<StepRun, String> {
        let args = ["exec", call.container, "sh", "-c", call.script];
        let out = self.call(&args, call.deadline)?;
        Ok(StepRun {
            exit_code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: out.stderr,
        })
    }

    fn remove(&self, container: &str) {
        let _ = self.call(&["rm", "--force", container], QUICK_DEADLINE);
    }
}
