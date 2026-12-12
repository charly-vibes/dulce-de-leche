//! fresh-clone probe execution tests (DDL-c0a9.16).
//!
//! Deterministic without any container installed: the probe is driven
//! through the [`ContainerRuntime`] seam with an in-test fake — real
//! docker/podman are NEVER invoked. Clone, extraction, and the step
//! loop are real: each fixture is a genuine git repo cloned via
//! `file://` under a hermetic git env (tests/common pattern).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use dulce_de_leche::dot_ddl::E2eConfig;
use dulce_de_leche::e2e::freshclone_run::FreshCloneProbe;
use dulce_de_leche::e2e::freshclone_runtime::{ContainerRuntime, Exec, Start, StepRun};
use dulce_de_leche::e2e::{Applicability, ProbeStatus, RepoCtx};

mod common;

const BUDGET: Duration = Duration::from_secs(120);

/// Scripts carrying this marker fail (exit 7) in the fake runtime; the
/// fixture README's second step embeds it.
const BREAK_MARKER: &str = "echo b0rken-dependency";

/// A quickstart README with three steps; step 2 breaks in the fake.
const THREE_STEP_README: &str = r#"# Fixture

## Quickstart

Fetch:

```sh
echo fetch-step
```

Install:

```sh install
echo b0rken-dependency
```

Finish:

```sh
echo finish-step
```
"#;

/// A quickstart README whose every step succeeds.
const VALID_README: &str = r#"# Fixture

## Quickstart

```sh
echo step-one
```

Configure:

```sh
ddl init --gates
```
"#;

/// Outcome ledger of the fake runtime.
#[derive(Default)]
struct Ledger {
    image: RefCell<Option<String>>,
    workdirs: RefCell<Vec<PathBuf>>,
    scripts: RefCell<Vec<String>>,
    removed: RefCell<Vec<String>>,
}

/// The fake runtime: scripts carrying [`BREAK_MARKER`] exit 7 with a
/// recognizable stderr; everything else exits 0. No container is touched.
struct FakeRuntime {
    reachable: bool,
    ledger: Ledger,
}

impl ContainerRuntime for FakeRuntime {
    fn name(&self) -> &str {
        "fake"
    }

    fn reachable(&self) -> bool {
        self.reachable
    }

    fn image_digest(&self, _image: &str) -> Option<String> {
        Some("sha256:fake-digest".to_string())
    }

    fn start(&self, call: &Start) -> Result<String, String> {
        *self.ledger.image.borrow_mut() = Some(call.image.to_string());
        self.ledger
            .workdirs
            .borrow_mut()
            .push(call.workdir.to_path_buf());
        Ok("fake-container".to_string())
    }

    fn exec(&self, call: &Exec) -> Result<StepRun, String> {
        self.ledger
            .scripts
            .borrow_mut()
            .push(call.script.to_string());
        if call.script.contains(BREAK_MARKER) {
            return Ok(StepRun {
                exit_code: 7,
                stdout: Vec::new(),
                stderr: b"boom: dependency resolution failed".to_vec(),
            });
        }
        Ok(StepRun {
            exit_code: 0,
            stdout: format!("{}: ok", call.script).into_bytes(),
            stderr: Vec::new(),
        })
    }

    fn remove(&self, container: &str) {
        self.ledger.removed.borrow_mut().push(container.to_string());
    }
}

fn must<T>(result: std::io::Result<T>, what: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{what}: {error}"),
    }
}

/// A real git fixture repo: one commit, README.md = `readme`.
fn fixture_repo(readme: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = must(tempfile::tempdir(), "fixture tempdir");
    let root = dir.path().to_path_buf();
    must(
        std::fs::write(root.join("README.md"), readme),
        "write README",
    );
    git(&root, &["init"]);
    git(&root, &["add", "README.md"]);
    git(
        &root,
        &[
            "-c",
            "user.name=probe-test",
            "-c",
            "user.email=probe@test.invalid",
            "commit",
            "-m",
            "init",
        ],
    );
    (dir, root)
}

/// Hermetic git in a fixture repo (tests/common pattern).
fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir);
    common::with_hermetic_git_env(&mut cmd);
    let output = must(cmd.output(), "git run");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn ctx_for(root: &Path) -> RepoCtx {
    RepoCtx {
        repo_root: root.to_path_buf(),
        ..RepoCtx::default()
    }
}

fn ctx_with_image(root: &Path, image: &str) -> RepoCtx {
    RepoCtx {
        repo_root: root.to_path_buf(),
        e2e: E2eConfig {
            container_image: Some(image.to_string()),
            ..E2eConfig::default()
        },
        ..RepoCtx::default()
    }
}

/// Red gate (DDL-c0a9.16 notes): a broken quickstart fails at the right
/// step — the entry names the failing step with exit code and output
/// tail, later steps never run, the checkout stays untouched, and the
/// container mounted the clone rather than the checkout.
#[test]
fn fresh_clone_probe_fails_at_broken_quickstart_step() {
    let (_dir, root) = fixture_repo(THREE_STEP_README);
    let readme_before = must(
        std::fs::read_to_string(root.join("README.md")),
        "read README",
    );
    let ctx = ctx_with_image(&root, "ubuntu:24.04");
    let fake = FakeRuntime {
        reachable: true,
        ledger: Ledger::default(),
    };

    let result = FreshCloneProbe.run_with(&ctx, BUDGET, Some(&fake));

    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("2 of 3"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("Install"),
        "detail: {}",
        result.detail
    );
    assert_eq!(
        *fake.ledger.image.borrow(),
        Some("ubuntu:24.04".to_string()),
        "[e2e] container_image override must reach the runtime"
    );
    let steps = &result.evidence.steps;
    assert_eq!(steps.len(), 2, "steps 3 must not run nor appear: {steps:?}");
    assert_eq!(steps[0]["index"], 0);
    assert_eq!(steps[0]["exit_code"], 0);
    assert_eq!(steps[1]["index"], 1);
    assert_eq!(steps[1]["exit_code"], 7);
    assert_eq!(steps[1]["command"], BREAK_MARKER);
    assert_eq!(
        steps[1]["output_tail"],
        "boom: dependency resolution failed"
    );
    assert_eq!(
        result.evidence.mechanism.as_deref(),
        Some("freshclone-fake"),
        "mechanism must be freshclone-<runtime>"
    );
    assert_eq!(
        *fake.ledger.scripts.borrow(),
        vec!["echo fetch-step".to_string(), BREAK_MARKER.to_string()]
    );
    assert_eq!(
        *fake.ledger.removed.borrow(),
        vec!["fake-container".to_string()]
    );
    // The checkout was only read; the container saw the temp clone.
    assert_eq!(
        must(
            std::fs::read_to_string(root.join("README.md")),
            "reread README"
        ),
        readme_before
    );
    assert_ne!(fake.ledger.workdirs.borrow()[0], root);
}

/// Valid fixture: every step passes, the plan maps 1:1 onto the
/// extractor output (each step's commands joined into one script, in
/// order), default image used, digest recorded in the detail.
#[test]
fn fresh_clone_probe_passes_valid_fixture() {
    let (_dir, root) = fixture_repo(VALID_README);
    let ctx = ctx_for(&root);
    let fake = FakeRuntime {
        reachable: true,
        ledger: Ledger::default(),
    };

    let result = FreshCloneProbe.run_with(&ctx, BUDGET, Some(&fake));

    assert_eq!(
        result.status,
        ProbeStatus::Pass,
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("all 2 quickstart steps passed"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("fedora:latest"),
        "detail: {}",
        result.detail
    );
    assert!(
        result.detail.contains("sha256:fake-digest"),
        "detail: {}",
        result.detail
    );
    assert_eq!(result.evidence.steps.len(), 2);
    assert_eq!(result.evidence.steps[0]["exit_code"], 0);
    assert_eq!(result.evidence.steps[1]["exit_code"], 0);
    assert_eq!(result.evidence.steps[0]["duration_ms"], 0);
    assert_eq!(
        *fake.ledger.scripts.borrow(),
        vec!["echo step-one".to_string(), "ddl init --gates".to_string()]
    );
    assert_eq!(
        *fake.ledger.image.borrow(),
        Some("fedora:latest".to_string())
    );
}

/// Skip paths, deterministic on any host: no runtime and unreachable
/// engine skip with the no-container-runtime reason (applies AND run),
/// an empty plan skips with the explicit empty-plan reason, and a fake
/// runtime makes the probe apply.
#[test]
fn fresh_clone_probe_skips_without_runtime_or_plan() {
    let (_dir, root) = fixture_repo(VALID_README);
    let ctx = ctx_for(&root);
    let probe = FreshCloneProbe;
    let fake = FakeRuntime {
        reachable: true,
        ledger: Ledger::default(),
    };
    let unreachable = FakeRuntime {
        reachable: false,
        ledger: Ledger::default(),
    };

    match probe.applies_with(&ctx, None) {
        Applicability::Skips(reason) => {
            assert!(reason.contains("no container runtime"), "reason: {reason}")
        }
        Applicability::Applies(_) => panic!("must skip without a runtime"),
    }
    match probe.applies_with(&ctx, Some(&unreachable)) {
        Applicability::Skips(reason) => assert!(reason.contains("unreachable"), "reason: {reason}"),
        Applicability::Applies(_) => panic!("must skip an unreachable engine"),
    }
    match probe.applies_with(&ctx, Some(&fake)) {
        Applicability::Applies(reason) => {
            assert!(reason.contains("quickstart"), "reason: {reason}");
            assert!(reason.contains("fake"), "reason: {reason}");
        }
        Applicability::Skips(reason) => panic!("fake runtime must apply, skipped: {reason}"),
    }
    let run_skip = probe.run_with(&ctx, BUDGET, None);
    assert_eq!(run_skip.status, ProbeStatus::Skipped);
    assert!(run_skip.detail.contains("no container runtime"));

    let (_empty_dir, empty_root) = fixture_repo("# Just prose\n\nNo steps here.\n");
    let empty_ctx = ctx_for(&empty_root);
    match probe.applies_with(&empty_ctx, Some(&fake)) {
        Applicability::Skips(reason) => assert!(reason.contains("empty plan"), "reason: {reason}"),
        Applicability::Applies(_) => panic!("empty plan must skip"),
    }
    let run_empty = probe.run_with(&empty_ctx, BUDGET, Some(&fake));
    assert_eq!(run_empty.status, ProbeStatus::Skipped);
    assert!(run_empty.detail.contains("empty plan"));
    assert!(
        fake.ledger.scripts.borrow().is_empty(),
        "skips never execute steps"
    );
}

/// A repo that cannot be cloned fails honestly — never a checkout run,
/// never a vacuous pass — and the fake never sees a step.
#[test]
fn fresh_clone_probe_fails_when_clone_fails() {
    let dir = must(tempfile::tempdir(), "tempdir");
    let not_a_repo = dir.path().join("plain");
    must(std::fs::create_dir_all(&not_a_repo), "mkdir plain");
    let fake = FakeRuntime {
        reachable: true,
        ledger: Ledger::default(),
    };

    let result = FreshCloneProbe.run_with(&ctx_for(&not_a_repo), BUDGET, Some(&fake));

    assert_eq!(result.status, ProbeStatus::Fail);
    assert!(
        result.detail.contains("git clone failed"),
        "detail: {}",
        result.detail
    );
    assert!(
        fake.ledger.scripts.borrow().is_empty(),
        "no step may run without a clone"
    );
    assert!(
        fake.ledger.removed.borrow().is_empty(),
        "no container was started"
    );
}
