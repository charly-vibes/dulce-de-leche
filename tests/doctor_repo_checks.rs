//! Integration tests for the `ddl.repo.*` status-pipeline doctor checks
//! (DDL-852c tasks 2.2–2.4): `status-fresh` (content-diff staleness),
//! `beads-block`, `brief-drift-gate`, `unmanaged-status-artifacts`, the
//! separate `repo` JSON key / human section, tool-count separation, and
//! error-identity parity between `--json` and human output.

mod common;

use assert_cmd::Command;
use dulce_de_leche::gates::{GateCommands, render_pre_commit_block};
use serde_json::{Value, json};
use std::path::Path;
use std::time::Duration;

/// Timeout for each test.
const CMD_TIMEOUT: Duration = Duration::from_secs(120);

const ORDERING: &str = "Run `ddl status --refresh` — it updates the tracked export";

/// Committed (tracked) fixture bytes: the content side of every
/// content-diff comparison.
const FIXTURE_BRIEF_MD: &str = "# Brief\n\n## Health\n\nall clear\n";
const FIXTURE_BRIEF_JSON: &str = r#"{"ok":true,"schema_version":"brief.v1","generated_at":"2026-11-27T08:00:00Z","data":{"health":{"reason":"all clear"}}}"#;
const FIXTURE_BEADS_EXPORT: &str = "{\"id\":\"ddl-1\",\"title\":\"a\"}\n";
const FIXTURE_BD_LIST: &str = r#"{"open": 1, "blocked": 0}"#;

/// Drifting fixture content — differs from the committed bytes above, so
/// the content-diff verdict must read `stale`.
const DRIFT_BRIEF_MD: &str = "# Brief\n\n## Health\n\nCHANGED\n";
const DRIFT_BEADS_EXPORT: &str = "{\"id\":\"ddl-2\",\"title\":\"b\"}\n";

/// Fixture-isolated git (forced empty local hooks dir; no hook env).
fn git(root: &Path, args: &[&str]) {
    let hooks_dir = root.join(".githooks");
    std::fs::create_dir_all(&hooks_dir).unwrap();
    let out = std::process::Command::new("git")
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks_dir.display()))
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_exec(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg(not(unix))]
    let _ = body;
}

fn shim_path(bin: &Path) -> String {
    let system = std::env::var("PATH").unwrap_or_default();
    format!("{}:{system}", bin.display())
}

struct Fixture {
    dir: tempfile::TempDir,
    bin: Option<tempfile::TempDir>,
    drifting: bool,
}

/// Minimal git repo with a `.ddl` manifest (tools empty by default).
fn fixture() -> Fixture {
    fixture_inner(false, false)
}

fn fixture_with_drift() -> Fixture {
    fixture_inner(true, true)
}

fn fixture_with_fresh_producers() -> Fixture {
    fixture_inner(true, false)
}

fn fixture_inner(shims: bool, drifting: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init"]);
    let ddl = root.join(".ddl");
    std::fs::create_dir_all(&ddl).unwrap();
    std::fs::write(
        ddl.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "ddl_version": "0.3.0",
            "migration_state": "none",
            "tools": {},
        }))
        .unwrap(),
    )
    .unwrap();

    let bin = if shims {
        let bin = tempfile::tempdir().unwrap();
        // podras shim: `brief --json` prints the envelope; `brief --write
        // --out-dir D` renders the pair. Content is env-driven so the same
        // shim serves the fresh and the drifting fixtures.
        write_exec(
            bin.path(),
            "podras",
            r#"
dest="."
prev=""
for a in "$@"; do
  if [ "$prev" = "--out-dir" ] && [ -n "$a" ]; then dest="$a"; fi
  prev="$a"
done
case " $* " in
  *" --write "*)
    mkdir -p "$dest"
    printf '%s' "$PODRAS_FIXTURE_MD" > "$dest/BRIEF.md"
    printf '%s' "$PODRAS_FIXTURE_JSON" > "$dest/BRIEF.json"
    ;;
  *)
    printf '%s' "$PODRAS_FIXTURE_JSON"
    ;;
esac
"#,
        );
        // bd shim: `list --json` counts, `export` the export bytes.
        write_exec(
            bin.path(),
            "bd",
            r#"
case "$1" in
  list) printf '%s' "$BD_FIXTURE_LIST" ;;
  export) printf '%s' "$BD_FIXTURE_EXPORT" ;;
esac
"#,
        );
        Some(bin)
    } else {
        None
    };

    Fixture { dir, bin, drifting }
}

impl Fixture {
    fn root(&self) -> &Path {
        self.dir.path()
    }

    /// Commit tracked feed stores so the record becomes "owed" and the
    /// content-diff has committed artifacts to compare against.
    fn commit_stores(&self) {
        let root = self.root();
        std::fs::write(root.join("BRIEF.md"), FIXTURE_BRIEF_MD).unwrap();
        std::fs::write(root.join("BRIEF.json"), FIXTURE_BRIEF_JSON).unwrap();
        std::fs::create_dir_all(root.join(".beads")).unwrap();
        std::fs::write(root.join(".beads/issues.jsonl"), FIXTURE_BEADS_EXPORT).unwrap();
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "-c",
                "user.name=ddl-test",
                "-c",
                "user.email=ddl@test.local",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                "fixture stores",
            ],
        );
    }
    /// Commit everything currently on disk (the moved-store fixtures
    /// track their `.ddl/beads/` store this way).
    fn commit_all(&self, message: &str) {
        let root = self.root();
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "-c",
                "user.name=ddl-test",
                "-c",
                "user.email=ddl@test.local",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-m",
                message,
            ],
        );
    }

    /// Mark podras/bd installed in the manifest so the obtainment runs —
    /// ALWAYS with PATH shims installed (`self.bin`), never the host's real
    /// producers: the shims' content is what the verdict compares against.
    fn install_producers(&self) {
        let root = self.root();
        assert!(
            self.bin.is_some(),
            "install_producers requires the shim fixture"
        );
        std::fs::write(
            root.join(".ddl/manifest.json"),
            serde_json::to_string_pretty(&json!({
                "ddl_version": "0.3.0",
                "migration_state": "none",
                "tools": {
                    "podras": {"installed": "0.0.0", "source": "fixture", "status": "installed", "compatible": "true"},
                    "bd": {"installed": "0.0.0", "source": "fixture", "status": "installed", "compatible": "true"}
                },
            }))
            .unwrap(),
        )
        .unwrap();
    }

    /// Write a minimal tolerant record whose payloads mirror the fixture
    /// producers exactly — so the content-diff verdicts turn on the
    /// committed-repo files vs the shim output, never on this payload.
    fn write_record(&self) {
        let record = json!({
            "ok": true,
            "envelope_version": "0.1",
            "schema_version": "repo-status.v1",
            "generated_at": "2026-11-27T08:00:00Z",
            "data": {"feeds": [
                {"name":"podras","observed_at":"2026-11-27T08:00:00Z","staleness":"fresh","payload": serde_json::from_str::<Value>(FIXTURE_BRIEF_JSON).unwrap()},
                {"name":"bd","observed_at":"2026-11-27T08:00:00Z","staleness":"fresh","payload": serde_json::from_str::<Value>(FIXTURE_BD_LIST).unwrap()}
            ]}
        });
        std::fs::write(
            self.root().join(".ddl/status.json"),
            serde_json::to_string_pretty(&record).unwrap(),
        )
        .unwrap();
    }

    fn doctor_cmd(&self) -> Command {
        let mut cmd = Command::cargo_bin("ddl").unwrap();
        common::clean_git_env(&mut cmd);
        cmd.current_dir(self.root());
        if let Some(bin) = &self.bin {
            let md = if self.drifting {
                DRIFT_BRIEF_MD
            } else {
                FIXTURE_BRIEF_MD
            };
            let export = if self.drifting {
                DRIFT_BEADS_EXPORT
            } else {
                FIXTURE_BEADS_EXPORT
            };
            cmd.env("PODRAS_FIXTURE_MD", md);
            cmd.env("PODRAS_FIXTURE_JSON", FIXTURE_BRIEF_JSON);
            cmd.env("BD_FIXTURE_LIST", FIXTURE_BD_LIST);
            cmd.env("BD_FIXTURE_EXPORT", export);
            cmd.env("PATH", shim_path(bin.path()));
        }
        cmd.arg("doctor").timeout(CMD_TIMEOUT);
        cmd
    }
}

/// Run `ddl doctor --json` and return the full data payload.
fn doctor_data(cmd: &mut Command) -> Value {
    cmd.arg("--json");
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value = serde_json::from_slice(&out).expect("valid JSON envelope");
    envelope["data"].clone()
}

fn repo_checks(data: &Value) -> Vec<Value> {
    data["repo"]["checks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn find<'a>(checks: &'a [Value], name: &str) -> Option<&'a Value> {
    checks.iter().find(|c| c["check"] == json!(name))
}

/// Assert no null values inside `value`.
fn assert_no_nulls(value: &Value, path: &str) {
    match value {
        Value::Null => panic!("unexpected null at {path}"),
        Value::Object(map) => {
            for (k, v) in map {
                assert_no_nulls(v, &format!("{path}/{k}"));
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                assert_no_nulls(v, &format!("{path}[{i}]"));
            }
        }
        _ => {}
    }
}

// ===================== status-fresh =====================

/// Missing record + tracked brief/beads stores → FAIL, with the ordering
/// sentence and the exact refresh fix.
#[test]
fn status_fresh_fails_when_record_missing_but_stores_tracked() {
    let fixture = fixture();
    fixture.commit_stores();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let fresh = find(&checks, "ddl.repo.status-fresh").expect("status-fresh finding");
    assert_eq!(fresh["level"], json!("fail"));
    let detail = fresh["detail"].as_str().unwrap();
    assert!(
        detail.contains("no status record"),
        "detail must name the missing record: {detail}"
    );
    assert!(
        detail.contains(ORDERING),
        "detail must carry the ordering sentence: {detail}"
    );
    assert_eq!(fresh["fix"], json!("ddl status --refresh"));
}

/// Missing record + nothing tracked → PASS (nothing to orient on).
#[test]
fn status_fresh_passes_when_nothing_tracked() {
    let fixture = fixture();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let fresh = find(&checks, "ddl.repo.status-fresh").expect("status-fresh runs in a repo");
    assert_eq!(fresh["level"], json!("pass"));
}

/// A feed stale by CONTENT DIFF (shim output differs from the committed
/// bytes after volatile-field normalization) → FAIL naming the feeds.
#[test]
fn status_fresh_fails_on_content_diff_staleness() {
    let fixture = fixture_with_drift();
    fixture.commit_stores();
    fixture.install_producers();
    fixture.write_record();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let fresh = find(&checks, "ddl.repo.status-fresh").expect("status-fresh finding");
    assert_eq!(fresh["level"], json!("fail"));
    let detail = fresh["detail"].as_str().unwrap();
    assert!(
        detail.contains("stale by content diff"),
        "detail must state the content-diff verdict: {detail}"
    );
    assert!(
        detail.contains("podras"),
        "stale podras feed named: {detail}"
    );
    assert!(detail.contains("bd"), "stale bd feed named: {detail}");
    assert!(
        detail.contains(ORDERING),
        "detail carries the ordering sentence: {detail}"
    );
}

/// Byte-identical content (the whisper-class case): the tracked store
/// unchanged means fresh, whatever the timestamps say.
#[test]
fn status_fresh_passes_when_content_matches() {
    let fixture = fixture_with_fresh_producers();
    fixture.commit_stores();
    fixture.install_producers();
    fixture.write_record();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let fresh = find(&checks, "ddl.repo.status-fresh").expect("status-fresh runs");
    assert_eq!(
        fresh["level"],
        json!("pass"),
        "identical content must be fresh: {fresh}"
    );
}

// ===================== beads-block =====================

/// A beads block claiming the export is the source of truth → FAIL, with
/// the file and the incorrect claim named, fix `ddl init --gates`.
#[test]
fn beads_block_contradiction_is_flagged() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "<!-- BEADS-SEMANTICS:START -->\n## Beads storage semantics\n\n- `.beads/issues.jsonl` is the source of truth for issues.\n<!-- BEADS-SEMANTICS:END -->\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block finding");
    assert_eq!(block["level"], json!("fail"));
    let detail = block["detail"].as_str().unwrap();
    assert!(
        detail.contains("AGENTS.md"),
        "detail must name the file: {detail}"
    );
    assert!(
        detail.contains("source of truth"),
        "detail must name the incorrect claim: {detail}"
    );
    assert_eq!(block["fix"], json!("ddl init --gates"));
}

/// The canonical block (states export/sync semantics) → PASS.
#[test]
fn beads_block_canonical_passes() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        dulce_de_leche::installer::beads_semantics_block(),
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block runs");
    assert_eq!(block["level"], json!("pass"), "{block}");
}

/// No beads block at all → PASS (writing the block is the wiring's job).
#[test]
fn beads_block_absent_passes() {
    let fixture = fixture();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block runs");
    assert_eq!(block["level"], json!("pass"), "{block}");
}

/// A bd-generated `BEADS INTEGRATION v:1` block claiming the export is
/// the source of truth — with no managed span at all — must FAIL too
/// (DDL-os27): that legacy block is where the live contradiction class
/// (genesis, coffee, testaruda) actually lives, and scanning only the
/// managed span PASSed all fleet repos carrying it. The fix hint must
/// point at a manual/bd-side edit, NOT `ddl init --gates` (init appends
/// the managed span but cannot rewrite a bd-owned block).
#[test]
fn beads_block_legacy_claim_is_flagged_with_manual_fix() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "# Agents\n\n<!-- BEGIN BEADS INTEGRATION v:1 profile:minimal hash:7510c1e2 -->\n## Beads Issue Tracker\n\nissues live in `.beads/issues.jsonl` (JSONL, committed to git — the source of truth). bd runs embedded.\n<!-- END BEADS INTEGRATION -->\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block finding");
    assert_eq!(block["level"], json!("fail"), "{block}");
    let detail = block["detail"].as_str().unwrap();
    assert!(
        detail.contains("source of truth"),
        "detail must name the incorrect claim: {detail}"
    );
    assert!(
        detail.contains("outside the ddl-managed span"),
        "detail must say the claim is not in the managed span: {detail}"
    );
    let fix = block["fix"].as_str().unwrap();
    assert_ne!(
        fix, "ddl init --gates",
        "init cannot rewrite a bd-owned block: {fix}"
    );
    assert!(
        fix.contains("bd-generated"),
        "fix must name the block owner: {fix}"
    );
}

/// A legacy-style line that correctly NEGATES the claim ("issues.jsonl
/// is an export, not the source of truth" — wording bd repos already
/// carry) must PASS: the widened scan flags the claim, not the
/// disclaimer.
#[test]
fn beads_block_negated_claim_passes() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "<!-- BEGIN BEADS INTEGRATION v:1 -->\n`.beads/issues.jsonl` is an export, not the source of truth; the live bd database is the store, git is the sync.\n<!-- END BEADS INTEGRATION -->\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block runs");
    assert_eq!(block["level"], json!("pass"), "{block}");
}

/// A claim soft-wrapped across two lines (specodelic style: the subject
/// ends one line, "is the source of truth" starts the next) must FAIL
/// too — a line-by-line scan silently PASSes it.
#[test]
fn beads_block_wrapped_claim_is_flagged() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "- **Issue tracking**: `bd` (beads) in no-db mode — `.beads/issues.jsonl`\n  is the source of truth, tracked in git. No Dolt database.\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block finding");
    assert_eq!(block["level"], json!("fail"), "{block}");
}

/// A negated disclaimer wrapped across two lines (fleet style: "don't
/// treat JSONL as the / source of truth") must PASS — the wrap must not
/// resurrect a contradiction the joined sentence does not contain.
#[test]
fn beads_block_wrapped_negated_claim_passes() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "> for the one-screen overview and anti-patterns (don't treat JSONL as the\n> source of truth; don't `bd import` during normal operation; don't\n> reach for third-party Dolt hosting before trying the default).\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let block = find(&checks, "ddl.repo.beads-block").expect("beads-block runs");
    assert_eq!(block["level"], json!("pass"), "{block}");
}

// ===================== beads-validation =====================

/// A beads repo with no validation armed → WARN, fix `ddl init --gates`.
#[test]
fn beads_validation_unarmed_warns() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("warn"), "{v}");
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains("init --gates"),
        "detail must carry the fix: {detail}"
    );
    assert_eq!(v["fix"], json!("ddl init --gates"));
}

/// The stamped ddl span arms validation → PASS.
#[test]
fn beads_validation_stamped_passes() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    std::fs::write(
        fixture.root().join(".beads/config.yaml"),
        dulce_de_leche::gates::BEADS_VALIDATION_BLOCK,
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("pass"), "{v}");
}

/// A beads repo whose user hand-armed validation (no ddl span) → PASS:
/// the check reports armed-ness, not the ddl stamp.
#[test]
fn beads_validation_user_armed_passes() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    std::fs::write(
        fixture.root().join(".beads/config.yaml"),
        "no-db: true\nvalidation:\n  on-close: error\n  metadata:\n    mode: error\n    fields:\n      lane:\n        type: enum\n        required: true\n        values: [afk, hitl]\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("pass"), "{v}");
}

/// A ddl-stamped span predating both migrations (no `on-close` key, no
/// epic exemption) → WARN with the `ddl init --gates` fix: this is the
/// existing-block case the stamp can actually repair (the additive
/// migrations insert the key and the exemption inside the span,
/// DDL-c0a9.21 + DDL-c0a9.20).
#[test]
fn beads_validation_legacy_span_warns_with_migration_fix() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    let legacy = dulce_de_leche::gates::BEADS_VALIDATION_BLOCK
        .replace("  on-close: error\n", "")
        .replace(
            "        required: false\n        unless: epic\n",
            "        required: true\n",
        );
    std::fs::write(fixture.root().join(".beads/config.yaml"), legacy).unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("warn"), "{v}");
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains("on-close"),
        "detail must name the missing key: {detail}"
    );
    assert_eq!(v["fix"], json!("ddl init --gates"));
}

/// A ddl-stamped span that predates only the epic exemption (DDL-c0a9.20,
/// post-DDL-c0a9.21 repo) → WARN naming the exemption, fix `ddl init
/// --gates`: the migration flips the stamped fields to `required: false`
/// + `unless: epic` so epics carry no placeholder metadata.
#[test]
fn beads_validation_span_without_epic_exempt_warns() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    let legacy = dulce_de_leche::gates::BEADS_VALIDATION_BLOCK.replace(
        "        required: false\n        unless: epic\n",
        "        required: true\n",
    );
    std::fs::write(fixture.root().join(".beads/config.yaml"), legacy).unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("warn"), "{v}");
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains("epic"),
        "detail must name the missing exemption: {detail}"
    );
    assert_eq!(v["fix"], json!("ddl init --gates"));
}

/// A foreign (bd-written) validation block that is not armed → WARN, but
/// the fix is an EDIT: recommending the stamp here would append a second
/// top-level `validation:` key and brick bd's config parsing.
#[test]
fn beads_validation_foreign_unarmed_suggests_edit() {
    let fixture = fixture();
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    std::fs::write(
        fixture.root().join(".beads/config.yaml"),
        "no-db: true\nvalidation:\n    metadata:\n        mode: warn\n",
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("warn"), "{v}");
    assert_eq!(v["fix"], json!("edit .beads/config.yaml"));
}

/// A moved store: the tracked export and its config live under
/// `.ddl/beads/` (bd relocated) and the config carries NO validation
/// block → WARN naming the REAL config path. The check must read the
/// store the repo actually uses, never a hard-coded legacy `.beads/`
/// where a moved repo with its validation block removed would pass
/// vacuously (DDL-3jm9.2).
#[test]
fn beads_validation_moved_store_names_real_config_path() {
    let fixture = fixture();
    let beads = fixture.root().join(".ddl/beads");
    std::fs::create_dir_all(&beads).unwrap();
    std::fs::write(beads.join("issues.jsonl"), FIXTURE_BEADS_EXPORT).unwrap();
    std::fs::write(beads.join("config.yaml"), "no-db: true\n").unwrap();
    fixture.commit_all("moved beads store");
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("warn"), "{v}");
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains(".ddl/beads/config.yaml"),
        "detail must name the real store path: {detail}"
    );
    assert_eq!(v["fix"], json!("ddl init --gates"));
}

/// The same moved store WITH the stamped validation block, plus a stray
/// legacy `.beads/` dir left on disk → PASS: the stray (untracked, the
/// ignored leftovers a fresh clone never has) must not resurrect a
/// verdict about the relocated store (DDL-3jm9.2, the
/// working-copy-vs-clone divergence DDL-3jm9.4 gates on).
#[test]
fn beads_validation_moved_store_ignores_stray_legacy_dir() {
    let fixture = fixture();
    let beads = fixture.root().join(".ddl/beads");
    std::fs::create_dir_all(&beads).unwrap();
    std::fs::write(beads.join("issues.jsonl"), FIXTURE_BEADS_EXPORT).unwrap();
    std::fs::write(
        beads.join("config.yaml"),
        dulce_de_leche::gates::BEADS_VALIDATION_BLOCK,
    )
    .unwrap();
    fixture.commit_all("moved beads store");
    // Stray legacy dir, written after the commit so it stays untracked.
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    std::fs::write(fixture.root().join(".beads/config.yaml"), "no-db: true\n").unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let v = find(&checks, "ddl.repo.beads-validation").expect("beads-validation runs");
    assert_eq!(v["level"], json!("pass"), "{v}");
}

// ===================== brief-drift-gate =====================

/// A committed render without the gate entry → FAIL.
#[test]
fn brief_drift_gate_absent_where_render_committed_fails() {
    let fixture = fixture();
    fixture.commit_stores();
    // A managed pre-commit span WITHOUT the ddl-brief-drift entry.
    std::fs::write(
        fixture.root().join("lefthook.yml"),
        format!(
            "pre-commit:\n  commands:\n{}\n",
            render_pre_commit_block(&GateCommands::default())
        ),
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let gate = find(&checks, "ddl.repo.brief-drift-gate").expect("brief-drift-gate finding");
    assert_eq!(gate["level"], json!("fail"));
    let detail = gate["detail"].as_str().unwrap();
    assert!(
        detail.contains("brief render is committed"),
        "detail must state the committed render: {detail}"
    );
    assert!(
        detail.contains("ddl-brief-drift"),
        "detail must name the missing gate: {detail}"
    );
    assert_eq!(gate["fix"], json!("ddl init --gates"));
}

/// With the gate entry armed in the managed span → PASS.
#[test]
fn brief_drift_gate_armed_passes() {
    let fixture = fixture();
    fixture.commit_stores();
    let commands = GateCommands {
        brief_drift: "test -f BRIEF.md".to_string(),
        ..Default::default()
    };
    std::fs::write(
        fixture.root().join("lefthook.yml"),
        format!(
            "pre-commit:\n  commands:\n{}\n",
            render_pre_commit_block(&commands)
        ),
    )
    .unwrap();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let gate = find(&checks, "ddl.repo.brief-drift-gate").expect("brief-drift-gate runs");
    assert_eq!(gate["level"], json!("pass"), "{gate}");
}

/// No committed render → PASS ("no render, no gate", DDL-4jvz).
#[test]
fn brief_drift_gate_passes_without_render() {
    let fixture = fixture();
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let gate = find(&checks, "ddl.repo.brief-drift-gate").expect("brief-drift-gate runs");
    assert_eq!(gate["level"], json!("pass"), "{gate}");
}

// ===================== unmanaged-status-artifacts =====================

/// A hand-written root status artifact → WARN listing it with its
/// last-commit date; never a failure.
#[test]
fn unmanaged_artifacts_warn_with_last_commit_date() {
    let fixture = fixture();
    std::fs::write(fixture.root().join("AGENT-SUMMARY.md"), "# notes\n").unwrap();
    git(fixture.root(), &["add", "-A"]);
    git(
        fixture.root(),
        &[
            "-c",
            "user.name=ddl-test",
            "-c",
            "user.email=ddl@test.local",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "artifact",
        ],
    );
    let data = doctor_data(&mut fixture.doctor_cmd());
    let checks = repo_checks(&data);
    let artifact =
        find(&checks, "ddl.repo.unmanaged-status-artifacts").expect("unmanaged-artifacts finding");
    assert_eq!(
        artifact["level"],
        json!("warn"),
        "WARN, never fail: {artifact}"
    );
    let detail = artifact["detail"].as_str().unwrap();
    assert!(
        detail.contains("AGENT-SUMMARY.md"),
        "detail must list the artifact: {detail}"
    );
    assert!(
        detail.contains("last commit"),
        "detail must carry the last-commit date: {detail}"
    );
}

// ===================== separation + strict =====================

/// Repo findings live ONLY under `repo.checks`; introducing one leaves
/// the tool diagnostics and their summary untouched.
#[test]
fn repo_failures_do_not_alter_tool_counts() {
    let fixture = fixture();
    let clean = doctor_data(&mut fixture.doctor_cmd());
    // Introduce a repo finding (contradictory beads block).
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "<!-- BEADS-SEMANTICS:START -->\n- `.beads/issues.jsonl` is the source of truth.\n<!-- BEADS-SEMANTICS:END -->\n",
    )
    .unwrap();
    let with_failure = doctor_data(&mut fixture.doctor_cmd());

    // Tool diagnostics identical between the two runs.
    assert_eq!(
        clean["diagnostics"], with_failure["diagnostics"],
        "tool diagnostics must not change with repo findings"
    );
    assert_eq!(
        clean["summary"], with_failure["summary"],
        "tool summary must not change with repo findings"
    );
    // WHY: repo findings are keyed under repo.checks — assert that key
    // directly to prove nothing leaked into the tool sections.
    let dirty_repo = repo_checks(&with_failure);
    let block = find(&dirty_repo, "ddl.repo.beads-block").expect("beads-block finding");
    assert_eq!(block["level"], json!("fail"));
    // WHY: repo.summary is the roll-up of repo.checks only — a tool finding
    // must not move it.
    let repo_summary = &with_failure["repo"]["summary"];
    let count = |level: &str| {
        dirty_repo
            .iter()
            .filter(|c| c["level"] == json!(level))
            .count()
    };
    assert_eq!(repo_summary["fail"], json!(count("fail")));
    assert_eq!(repo_summary["warn"], json!(count("warn")));
    assert_eq!(repo_summary["pass"], json!(count("pass")));
}

/// `--strict` keeps treating ddl.repo.* warn/fail as failures (exit 1)
/// even though the findings moved under the `repo` key.
#[test]
fn strict_exits_nonzero_on_repo_finding() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "<!-- BEADS-SEMANTICS:START -->\n- `.beads/issues.jsonl` is the source of truth.\n<!-- BEADS-SEMANTICS:END -->\n",
    )
    .unwrap();
    let mut cmd = fixture.doctor_cmd();
    cmd.arg("--json").arg("--strict");
    cmd.assert().failure();
}

// ===================== --fix refresh =====================

/// `doctor --fix` on a stale/missing record runs the obtain-and-write
/// ordering and reports it as an applied fix; the record file exists
/// afterwards.
#[test]
fn doctor_fix_refreshes_missing_record() {
    let fixture = fixture();
    fixture.commit_stores();
    assert!(
        !fixture.root().join(".ddl/status.json").exists(),
        "fixture starts without a record"
    );
    let mut fix_cmd = fixture.doctor_cmd();
    fix_cmd.arg("--fix");
    let data = doctor_data(&mut fix_cmd);
    let record_path = fixture.root().join(".ddl/status.json");
    assert!(
        record_path.exists(),
        "--fix must write the status record via run_refresh"
    );
    let checks = repo_checks(&data);
    let fresh = find(&checks, "ddl.repo.status-fresh").expect("status-fresh entry");
    assert_eq!(
        fresh["level"],
        json!("pass"),
        "record exists and no feed is stale after the refresh: {fresh}"
    );
    assert!(
        fresh["detail"]
            .as_str()
            .unwrap()
            .contains("status record refreshed"),
        "the applied fix must be reported: {fresh}"
    );
    assert_no_nulls(&data, "doctor.data");
}

// ===================== human section + parity =====================

/// Repo checks render under their own `── Repo checks ──` section, and a
/// failing repo check carries the SAME check name, detail, and fix in the
/// human output and in the JSON items (error-identity parity, task 2.4).
#[test]
fn error_identity_parity_between_human_and_json() {
    let fixture = fixture();
    std::fs::write(
        fixture.root().join("AGENTS.md"),
        "<!-- BEADS-SEMANTICS:START -->\n- `.beads/issues.jsonl` is the source of truth.\n<!-- BEADS-SEMANTICS:END -->\n",
    )
    .unwrap();

    let data = doctor_data(&mut fixture.doctor_cmd());
    let json_items: Vec<Value> = repo_checks(&data)
        .into_iter()
        .filter(|c| c["level"] != json!("pass"))
        .collect();
    assert!(
        json_items
            .iter()
            .any(|c| c["check"] == json!("ddl.repo.beads-block")),
        "fixture must produce a beads-block failure: {json_items:?}"
    );

    let mut human = fixture.doctor_cmd();
    human.arg("--human"); // auto-format picks JSON under a piped TTY
    let human_out = human.assert().get_output().stdout.clone();
    let text = String::from_utf8_lossy(&human_out);
    let repo_header = text
        .find("── Repo checks ──")
        .unwrap_or_else(|| panic!("repo section present: {text}"));
    let diag_header = text
        .find("── Diagnostics ──")
        .expect("diagnostics section present");
    assert!(
        diag_header < repo_header,
        "repo section renders after the diagnostics section"
    );

    for item in &json_items {
        let check = item["check"].as_str().unwrap();
        let detail = item["detail"].as_str().unwrap();
        assert!(
            text.contains(check),
            "human output must carry the check name {check}: {text}"
        );
        assert!(
            text.contains(detail),
            "human output must carry the same detail for {check}: {detail}"
        );
        if let Some(fix) = item["fix"].as_str() {
            assert!(
                text.contains(fix),
                "human output must carry the same fix for {check}: {fix}"
            );
        }
    }
}

// ===================== close-evidence (DDL-8e1k) =====================

/// One `.beads/issues.jsonl` record line: `spec` is `status type` with an
/// optional `| close reason` suffix (no reason field when absent).
fn bead(id: &str, spec: &str) -> String {
    let (meta, reason) = spec.split_once('|').unwrap_or((spec, ""));
    let (status, issue_type) = meta.split_once(' ').unwrap_or((meta, "task"));
    let close_reason = if reason.is_empty() {
        String::new()
    } else {
        format!(r#""close_reason":"{reason}","#)
    };
    format!(
        r#"{{"id":"{id}","title":"t","status":"{status}","issue_type":"{issue_type}",{close_reason}"labels":[]}}"#
    )
}

/// Write the measurement fixture export into the repo.
fn write_export(fixture: &Fixture, lines: &[String]) {
    std::fs::create_dir_all(fixture.root().join(".beads")).unwrap();
    std::fs::write(
        fixture.root().join(".beads/issues.jsonl"),
        lines.join("\n") + "\n",
    )
    .unwrap();
}

fn close_evidence_finding(data: &Value) -> Value {
    let checks = repo_checks(data);
    find(&checks, "ddl.repo.close-evidence")
        .cloned()
        .unwrap_or_else(|| panic!("ddl.repo.close-evidence must run in a repo: {checks:?}"))
}

/// The ticket's red gate: 5 closed tasks with 2 default/vague reasons →
/// 40%, rendered as a PASS-level item whose detail carries the numbers
/// (advisory measurements never warn, so --strict stays green).
#[test]
fn close_evidence_advisory_reports_40_percent() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("t1", "closed task|Closed"),
            bead("t2", "closed task|done"),
            bead("t3", "closed bug|rolled back the flag after the smoke run"),
            bead("t4", "closed bug|superseded-by:DDL-t9"),
            bead(
                "t5",
                "closed task|fixed by trimming the buffer before decode",
            ),
        ],
    );
    let finding = close_evidence_finding(&doctor_data(&mut fixture.doctor_cmd()));
    assert_eq!(finding["tool"], json!("ddl"));
    // genesis 0.17.1 (DDL-c0a9.22) renders Severity::Advisory as a
    // pass-level entry carrying the measurement message.
    assert_eq!(finding["level"], json!("pass"));
    // 40% sits over the 30% warn line: the numbers still lead the detail.
    assert_eq!(
        finding["detail"],
        json!(
            "close evidence: 3/5 closes carry a reason (40% default/vague) — over the 30% warn line"
        )
    );
    assert!(
        finding.get("fix").is_none(),
        "a measurement carries no fix command: {finding}"
    );
}

/// Over the 30% warn line the wording names the excess — but the item
/// stays pass-level: the measurement is advisory, never blocking.
#[test]
fn close_evidence_names_excess_when_over_threshold() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("t1", "closed task|Closed"),
            bead("t2", "closed task|done"),
            bead("t3", "closed bug|rolled back the flag after the smoke run"),
        ],
    );
    let finding = close_evidence_finding(&doctor_data(&mut fixture.doctor_cmd()));
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    assert_eq!(
        finding["detail"],
        json!(
            "close evidence: 1/3 closes carry a reason (67% default/vague) — over the 30% warn line"
        )
    );
}

/// Missing export → skip with a reason, not a warning (the tracked-export
/// invariant is `ddl.repo.beads-export`'s job).
#[test]
fn close_evidence_skips_missing_export() {
    let fixture = fixture();
    let finding = close_evidence_finding(&doctor_data(&mut fixture.doctor_cmd()));
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no .beads/issues.jsonl"),
        "skip must say why: {detail}"
    );
}

/// Epics, other types, and open tickets are outside the G10 denominator —
/// default-closed epics/features do not move the rate.
#[test]
fn close_evidence_denominator_is_closed_bugs_and_tasks() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("t1", "closed task|Closed"),
            bead("t2", "closed task|done"),
            bead("t3", "closed bug|rolled back the flag after the smoke run"),
            bead("t4", "closed bug|superseded-by:DDL-t9"),
            bead(
                "t5",
                "closed task|fixed by trimming the buffer before decode",
            ),
            bead("e1", "closed epic|Closed"),
            bead("f1", "closed feature|Closed"),
            bead("o1", "open task|Closed"),
        ],
    );
    let finding = close_evidence_finding(&doctor_data(&mut fixture.doctor_cmd()));
    assert_eq!(
        finding["detail"],
        json!(
            "close evidence: 3/5 closes carry a reason (40% default/vague) — over the 30% warn line"
        )
    );
}

/// A repo whose only closes are outside the denominator skips rather than
/// reporting a 0/0 line.
#[test]
fn close_evidence_skips_without_closes_in_scope() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("o1", "open task"),
            bead("e1", "closed epic|shipped the whole epic"),
        ],
    );
    let finding = close_evidence_finding(&doctor_data(&mut fixture.doctor_cmd()));
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no closed bug/task closes"),
        "empty denominator is a skip: {detail}"
    );
}

// ===================== citation & provenance advisories (DDL-c0a9.3) =====================

/// One repo check's finding from the doctor JSON, by name.
fn named_finding(data: &Value, check: &str) -> Value {
    let checks = repo_checks(data);
    find(&checks, check)
        .cloned()
        .unwrap_or_else(|| panic!("{check} must run in a repo: {checks:?}"))
}

/// `bead` plus a `metadata` object — a second `|` suffix on `spec`
/// carries the raw JSON body (the provenance fixtures read `found_by`
/// inside it).
fn bead_with_meta(id: &str, spec: &str) -> String {
    let (spec, meta) = spec.rsplit_once('|').unwrap_or((spec, ""));
    let mut line = bead(id, spec);
    if !meta.is_empty() {
        line.pop();
        line.push_str(&format!(",\"metadata\":{{{meta}}}}}"));
    }
    line
}

/// The red gate: 5 closed tasks, 2 reasons citing a ticket that exists
/// in the export → 40%, under the 50% warn line, numbers leading the
/// detail. A prose hyphen (`no-db`) and an unknown id (`DDL-zz`) never
/// count as citations — the gate's own qualification.
#[test]
fn citation_advisory_reports_rate() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead(
                "DDL-x1",
                "closed task|resolved by the lefthook rewire (DDL-x1)",
            ),
            bead("DDL-x2", "closed task|superseded-by:DDL-x2"),
            bead("DDL-x3", "closed bug|closed after the no-db flip"),
            bead("DDL-x4", "closed bug|rolled into DDL-zz"),
            bead("DDL-x5", "closed task"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.commit-citation",
    );
    assert_eq!(finding["tool"], json!("ddl"));
    // genesis 0.17.1 (DDL-c0a9.22) renders Severity::Advisory as a
    // pass-level entry carrying the measurement message.
    assert_eq!(finding["level"], json!("pass"));
    assert_eq!(
        finding["detail"],
        json!("commit citations: 2/5 closes cite a ticket (40% cite) — under the 50% warn line")
    );
    assert!(
        finding.get("fix").is_none(),
        "a measurement carries no fix command: {finding}"
    );
}

/// At/over the 50% line the wording disappears — the measurement stays
/// advisory, never blocking.
#[test]
fn commit_citation_at_threshold_names_nothing() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("DDL-y1", "closed task|resolved by the retry loop (DDL-y1)"),
            bead("DDL-y2", "closed bug|superseded-by:DDL-y2"),
            bead("DDL-y3", "closed task|tracked in DDL-y3"),
            bead("DDL-y4", "closed task"),
            bead("DDL-y5", "closed bug|done after the smoke pass"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.commit-citation",
    );
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    assert_eq!(
        finding["detail"],
        json!("commit citations: 3/5 closes cite a ticket (60% cite)")
    );
}

/// Missing export → skip with a reason, not a warning (the tracked-export
/// invariant is `ddl.repo.beads-export`'s job).
#[test]
fn commit_citation_skips_missing_export() {
    let fixture = fixture();
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.commit-citation",
    );
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no .beads/issues.jsonl"),
        "skip must say why: {detail}"
    );
}

/// Epics, other types, and open tickets are outside the denominator —
/// three citing decoys outside it do not move the rate.
#[test]
fn commit_citation_denominator_is_closed_bugs_and_tasks() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("DDL-z1", "closed task|resolved by the parser fix (DDL-z1)"),
            bead("DDL-z2", "closed bug|superseded-by:DDL-z2"),
            bead("DDL-z3", "closed task|tracked in DDL-z3"),
            bead("DDL-z4", "closed task|handled on the call"),
            bead("DDL-z5", "closed bug"),
            bead("e1", "closed epic|tracked by DDL-z1"),
            bead("f1", "closed feature|see DDL-z2"),
            bead("o1", "open task|for DDL-z3"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.commit-citation",
    );
    assert_eq!(
        finding["detail"],
        json!("commit citations: 3/5 closes cite a ticket (60% cite)")
    );
}

/// A repo whose only closes are outside the denominator skips rather
/// than reporting a 0/0 line.
#[test]
fn commit_citation_skips_without_closes_in_scope() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("o1", "open task"),
            bead("e1", "closed epic|shipped the whole epic"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.commit-citation",
    );
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no closed bug/task closes"),
        "empty denominator is a skip: {detail}"
    );
}

/// The red gate: 5 closed bugs, 3 with no usable `found_by` (absent
/// metadata, the literal `unknown`, metadata without the field) → 60%,
/// over the 40% warn line, numbers leading the detail.
#[test]
fn bug_provenance_reports_unknown_share() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead_with_meta("b1", r#"closed bug|"found_by":"gate""#),
            bead("b2", "closed bug"),
            bead_with_meta("b3", r#"closed bug|"found_by":"unknown""#),
            bead_with_meta("b4", r#"closed bug|"found_by":"review""#),
            bead_with_meta("b5", r#"closed bug|"priority":"high""#),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.bug-provenance",
    );
    assert_eq!(finding["tool"], json!("ddl"));
    // genesis 0.17.1 (DDL-c0a9.22) renders Severity::Advisory as a
    // pass-level entry carrying the measurement message.
    assert_eq!(finding["level"], json!("pass"));
    assert_eq!(
        finding["detail"],
        json!("bug provenance: 2/5 bugs declare found_by (60% unknown) — over the 40% warn line")
    );
    assert!(
        finding.get("fix").is_none(),
        "a measurement carries no fix command: {finding}"
    );
}

/// Under the 40% line the wording disappears — the measurement stays
/// advisory, never blocking.
#[test]
fn bug_provenance_under_warn_line_names_nothing() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead_with_meta("p1", r#"closed bug|"found_by":"gate""#),
            bead_with_meta("p2", r#"closed bug|"found_by":"review""#),
            bead_with_meta("p3", r#"closed bug|"found_by":"agent""#),
            bead_with_meta("p4", r#"closed bug|"found_by":"human""#),
            bead("p5", "closed bug"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.bug-provenance",
    );
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    assert_eq!(
        finding["detail"],
        json!("bug provenance: 4/5 bugs declare found_by (20% unknown)")
    );
}

/// Missing export → skip with a reason, not a warning.
#[test]
fn bug_provenance_skips_missing_export() {
    let fixture = fixture();
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.bug-provenance",
    );
    // Advisory renders pass-level since genesis 0.17.1 (DDL-c0a9.22).
    assert_eq!(finding["level"], json!("pass"));
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no .beads/issues.jsonl"),
        "skip must say why: {detail}"
    );
}

/// Only CLOSED bugs are in the denominator — closed tasks with unknown
/// `found_by`, closed epics, and open bugs do not move the rate, and a
/// value outside the gate's legal set (`banana`) reads as unknown.
#[test]
fn bug_provenance_denominator_is_closed_bugs() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[
            bead("q1", "closed bug"),
            bead_with_meta("q2", r#"closed bug|"found_by":"canary""#),
            bead_with_meta("q3", r#"closed bug|"found_by":"banana""#),
            bead("t1", "closed task"),
            bead("e1", "closed epic"),
            bead("ob1", "open bug"),
        ],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.bug-provenance",
    );
    assert_eq!(
        finding["detail"],
        json!("bug provenance: 1/3 bugs declare found_by (67% unknown) — over the 40% warn line")
    );
}

/// A repo with no closed bugs skips rather than reporting a 0/0 line.
#[test]
fn bug_provenance_skips_without_closed_bugs() {
    let fixture = fixture();
    write_export(
        &fixture,
        &[bead("ob1", "open bug"), bead("t1", "closed task|done")],
    );
    let finding = named_finding(
        &doctor_data(&mut fixture.doctor_cmd()),
        "ddl.repo.bug-provenance",
    );
    let detail = finding["detail"].as_str().unwrap();
    assert!(
        detail.starts_with("skipped: no closed bugs"),
        "empty denominator is a skip: {detail}"
    );
}

// ===================== instrumentation & conflict (DDL-5e98.2.6) =====================

/// A git repo with a `.ddl` manifest and a conforming root AGENTS.md: the
/// merged DDL block carrying the session-close ritual, nothing else.
struct InstFixture(tempfile::TempDir);

fn inst_fixture_agents_md() -> String {
    format!(
        "<!-- DDL:START -->\n{}\n<!-- DDL:END -->\n",
        dulce_de_leche::session_protocol_block()
    )
}

/// Usage signals are judged from COMMITTED content (DDL-3jm9.4), so a
/// fixture's tool state counts only once it is tracked: add and commit
/// everything present.
fn commit_all(root: &Path) {
    git(
        root,
        &[
            "-c",
            "user.name=ddl-test",
            "-c",
            "user.email=ddl@test.local",
            "-c",
            "commit.gpgsign=false",
            "add",
            "-A",
        ],
    );
    git(
        root,
        &[
            "-c",
            "user.name=ddl-test",
            "-c",
            "user.email=ddl@test.local",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "fixture",
        ],
    );
}

fn inst_fixture() -> InstFixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init"]);
    let ddl = root.join(".ddl");
    std::fs::create_dir_all(&ddl).unwrap();
    std::fs::write(
        ddl.join("manifest.json"),
        serde_json::to_string_pretty(&json!({
            "ddl_version": "0.3.0",
            "migration_state": "none",
            "tools": {},
        }))
        .unwrap(),
    )
    .unwrap();
    std::fs::write(root.join("AGENTS.md"), inst_fixture_agents_md()).unwrap();
    InstFixture(dir)
}

impl InstFixture {
    fn root(&self) -> &Path {
        self.0.path()
    }
}

/// Every `ddl.repo.blocks` entry of one doctor run, in report order.
fn inst_blocks(root: &Path) -> Vec<Value> {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(root)
        .arg("doctor")
        .arg("--json")
        .timeout(CMD_TIMEOUT);
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value = serde_json::from_slice(&out).expect("valid JSON envelope");
    repo_checks(&envelope["data"])
        .into_iter()
        .filter(|c| c["check"] == json!("ddl.repo.blocks"))
        .collect()
}

/// A PATH string with every directory holding `tool` removed, so
/// `which(tool)` finds nothing regardless of what this machine has
/// installed.
fn path_without(tool: &str) -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::env::split_paths(&path).filter(|dir| !dir.join(tool).is_file());
    std::env::join_paths(dirs)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

/// Block-publishing tool is missing its block: a scoped block tool with
/// neither a guide nor its block warns, naming the tool and `ddl init`.
#[test]
fn instrumentation_missing_block_warns_naming_tool_and_init() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join(".wai")).unwrap();
    // git tracks no empty directories: usage needs a tracked file inside.
    std::fs::write(f.root().join(".wai/config.json"), "{}\n").unwrap();
    commit_all(f.root());
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai")))
        .unwrap_or_else(|| panic!("expected a wai finding: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    assert_eq!(hit["fix"], json!("ddl init"));
}

/// Foreign block still in root: a re-homable bd block (the registry owns
/// bd's always-on lines) warns, naming bd and `ddl agents sync`.
#[test]
fn instrumentation_foreign_rehomable_block_warns_sync() {
    let f = inst_fixture();
    let agents = inst_fixture_agents_md()
        + "\n<!-- BEGIN BEADS INTEGRATION -->\n- beads notes\n<!-- END BEADS INTEGRATION -->\n";
    std::fs::write(f.root().join("AGENTS.md"), agents).unwrap();
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| {
            e["detail"]
                .as_str()
                .is_some_and(|d| d.contains("bd") && d.contains("AGENTS.md"))
        })
        .unwrap_or_else(|| panic!("expected a bd re-home finding: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    assert!(
        hit["detail"].as_str().unwrap().contains("ddl agents sync"),
        "the warning names the re-home command: {hit}"
    );
    assert_eq!(hit["fix"], json!("ddl agents sync"));
}

/// Block kept for lack of an always-on source: a foreign block whose tool
/// has no registry lines and no guide `always` section is informational
/// (pass-level), naming the tool and the missing section.
#[test]
fn instrumentation_foreign_block_without_always_on_source_is_informational() {
    let f = inst_fixture();
    let agents = inst_fixture_agents_md() + "\n<!-- WAI:START -->\n- wai rules\n<!-- WAI:END -->\n";
    std::fs::write(f.root().join("AGENTS.md"), agents).unwrap();
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai")))
        .unwrap_or_else(|| panic!("expected a wai informational: {entries:?}"));
    assert_eq!(hit["level"], json!("pass"));
    assert!(
        hit["detail"].as_str().unwrap().contains("always"),
        "the note names the missing agents-doc always section: {hit}"
    );
    assert!(
        hit.get("fix").is_none(),
        "informational carries no fix: {hit}"
    );
}

/// Artifact-publishing tool is present: `openspec/config.yaml` alone
/// passes — no managed block or guide required.
#[test]
fn instrumentation_artifact_present_passes() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join("openspec")).unwrap();
    std::fs::write(f.root().join("openspec/config.yaml"), "schema: v1\n").unwrap();
    let entries = inst_blocks(f.root());
    assert!(
        entries.iter().all(|e| !e["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("openspec")),
        "artifact present must not warn: {entries:?}"
    );
}

/// A retired block is never demanded: no `OPENSPEC:START` in AGENTS.md
/// produces no absence warning, on the legacy AND the artifact layout.
#[test]
fn instrumentation_retired_block_is_never_demanded() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join("openspec")).unwrap();
    std::fs::write(f.root().join("openspec/project.md"), "# legacy\n").unwrap();
    let entries = inst_blocks(f.root());
    assert!(
        entries.iter().all(|e| !e["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("OPENSPEC")),
        "legacy layout must not demand the retired block: {entries:?}"
    );
    std::fs::remove_file(f.root().join("openspec/project.md")).unwrap();
    std::fs::write(f.root().join("openspec/config.yaml"), "schema: v1\n").unwrap();
    let entries = inst_blocks(f.root());
    assert!(
        entries.iter().all(|e| !e["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("OPENSPEC")),
        "artifact layout must not demand the retired block: {entries:?}"
    );
}

/// Legacy openspec layout is reported as migration, not failure: the
/// warning names `openspec update` and the project.md → config.yaml
/// migration; the fix hint never names `ddl init`.
#[test]
fn openspec_legacy_layout_reported_as_migration() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join("openspec")).unwrap();
    std::fs::write(f.root().join("openspec/project.md"), "# legacy\n").unwrap();
    commit_all(f.root());
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("legacy")))
        .unwrap_or_else(|| panic!("expected a legacy-layout warning: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    let detail = hit["detail"].as_str().unwrap();
    assert!(detail.contains("project.md"), "{hit}");
    assert!(detail.contains("config.yaml"), "{hit}");
    // The fix hint exists only when openspec is actually on PATH (the
    // check omits it otherwise, suffixing "not installed") — the release
    // runner has no openspec, so assert the env-independent property:
    // whichever form appears never names `ddl init`.
    let fix = hit["fix"].as_str().unwrap_or_default();
    if dulce_de_leche::diagnostics::which("openspec").is_some() {
        assert!(fix.contains("openspec update"), "{hit}");
    } else {
        assert!(
            detail.contains("not installed"),
            "the uninstalled variant must say so: {hit}"
        );
        assert!(fix.is_empty(), "no fix hint without the binary: {hit}");
    }
    assert!(!fix.contains("ddl init"), "{hit}");
}

/// Hybrid openspec layout: the artifact passes and doctor names
/// `config.yaml` as authoritative with `project.md` as stale input.
#[test]
fn openspec_hybrid_layout_names_authoritative_artifact() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join("openspec")).unwrap();
    std::fs::write(f.root().join("openspec/project.md"), "# legacy\n").unwrap();
    std::fs::write(f.root().join("openspec/config.yaml"), "schema: v1\n").unwrap();
    commit_all(f.root());
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| {
            e["detail"]
                .as_str()
                .is_some_and(|d| d.contains("authoritative"))
        })
        .unwrap_or_else(|| panic!("expected a hybrid-layout advisory: {entries:?}"));
    assert!(
        hit["detail"].as_str().unwrap().contains("project.md"),
        "{hit}"
    );
}

/// Tool not used by this repository: no dir and no pin → no finding;
/// `.ddl/<tool>/` and a `.ddl/tools.toml` pin DO count as "used".
#[test]
fn instrumentation_tool_not_used_emits_no_finding() {
    let f = inst_fixture();
    let entries = inst_blocks(f.root());
    assert!(
        entries
            .iter()
            .all(|e| e["detail"] == json!("no issues found")),
        "an unscoped repo has no block findings: {entries:?}"
    );
    // `.ddl/wai/` scopes wai even without `.wai/` — committed, since usage
    // is judged from tracked content.
    std::fs::create_dir_all(f.root().join(".ddl/wai")).unwrap();
    std::fs::write(f.root().join(".ddl/wai/notes.md"), "# wai\n").unwrap();
    commit_all(f.root());
    let entries = inst_blocks(f.root());
    assert!(
        entries
            .iter()
            .any(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai"))),
        "`.ddl/wai/` counts as used: {entries:?}"
    );
    // A `.ddl/tools.toml` pin scopes wai too.
    std::fs::remove_dir_all(f.root().join(".ddl/wai")).unwrap();
    std::fs::write(
        f.root().join(".ddl/tools.toml"),
        "[tools]\nwai = \"1.0.0\"\n",
    )
    .unwrap();
    let entries = inst_blocks(f.root());
    assert!(
        entries
            .iter()
            .any(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai"))),
        "a `.ddl/tools.toml` pin counts as used: {entries:?}"
    );
}

/// Tool used but not installed: the artifact state is reported together
/// with "not installed", and no fix hint requires the missing binary.
#[test]
fn instrumentation_tool_used_but_not_installed() {
    let f = inst_fixture();
    std::fs::create_dir_all(f.root().join("openspec")).unwrap();
    std::fs::write(f.root().join("openspec/config.yaml"), "schema: v1\n").unwrap();
    // Track it (usage is judged from committed content), then remove the
    // artifact so the scoped-but-missing warning is the one under test,
    // and hide the binary.
    commit_all(f.root());
    std::fs::remove_file(f.root().join("openspec/config.yaml")).unwrap();
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(f.root())
        .env("PATH", path_without("openspec"))
        .arg("doctor")
        .arg("--json")
        .timeout(CMD_TIMEOUT);
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value = serde_json::from_slice(&out).unwrap();
    let entries: Vec<Value> = repo_checks(&envelope["data"])
        .into_iter()
        .filter(|c| c["check"] == json!("ddl.repo.blocks"))
        .collect();
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("openspec")))
        .unwrap_or_else(|| panic!("expected an openspec finding: {entries:?}"));
    assert!(
        hit["detail"].as_str().unwrap().contains("not installed"),
        "{hit}"
    );
    assert!(
        hit.get("fix").is_none(),
        "no fix hint may require the missing binary: {hit}"
    );
}

/// Doctor warns while a `<tool>.conflict.md` holds more than one variant,
/// and stays silent once a single variant remains.
#[test]
fn conflict_file_with_multiple_variants_warns() {
    let f = inst_fixture();
    let agents_dir = f.root().join(".ddl/agents");
    std::fs::create_dir_all(&agents_dir).unwrap();
    std::fs::write(
        agents_dir.join("bd.conflict.md"),
        "# bd — conflicting block variants\n\nVariants:\n\n## AGENTS.md:3\n\n- one\n\n## CLAUDE.md:7\n\n- two\n",
    )
    .unwrap();
    let entries = inst_blocks(f.root());
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("conflict")))
        .unwrap_or_else(|| panic!("expected a conflict warning: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    assert!(hit["detail"].as_str().unwrap().contains("bd"), "{hit}");
    assert_eq!(hit["fix"], json!("ddl agents sync"));
    // A single remaining variant stops the warning.
    std::fs::write(
        agents_dir.join("bd.conflict.md"),
        "# bd — conflicting block variants\n\nVariants:\n\n## AGENTS.md:3\n\n- one\n",
    )
    .unwrap();
    let entries = inst_blocks(f.root());
    assert!(
        entries.iter().all(|e| !e["detail"]
            .as_str()
            .unwrap_or_default()
            .contains("conflict")),
        "one variant is resolved: {entries:?}"
    );
}
/// `ddl.repo.blocks` usage must be decidable from TRACKED files alone
/// (DDL-3jm9.4): an ignored, untracked `.beads/` directory in the working
/// copy must not scope the bd check — a fresh clone of the same commit has
/// no such directory, so the findings must be identical.
#[test]
fn blocks_check_ignores_untracked_tool_dir() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init"]);
    std::fs::write(root.join("README.md"), "# fixture\n").unwrap();
    std::fs::write(root.join(".gitignore"), ".beads/\n").unwrap();
    git(root, &["add", "-A"]);
    git(
        root,
        &[
            "-c",
            "user.name=ddl-test",
            "-c",
            "user.email=ddl@test.local",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-m",
            "init",
        ],
    );

    let findings = |root: &Path| {
        // `doctor_data` appends `--json` itself.
        let data = doctor_data(
            Command::cargo_bin("ddl")
                .unwrap()
                .arg("doctor")
                .current_dir(root)
                .timeout(CMD_TIMEOUT),
        );
        find(&repo_checks(&data), "ddl.repo.blocks")
            .cloned()
            .unwrap_or(json!(null))
    };

    let before = findings(root);

    // The working copy gains a machine-local, git-ignored `.beads/` store;
    // usage signals must not change.
    std::fs::create_dir_all(root.join(".beads")).unwrap();
    std::fs::write(root.join(".beads/issues.jsonl"), FIXTURE_BEADS_EXPORT).unwrap();

    let after = findings(root);
    assert_eq!(
        before, after,
        "an untracked ignored .beads/ changed ddl.repo.blocks findings"
    );
}
// ===================== guide stub currency (add-agent-doc-stubs group 4) =====================

/// The fixture `wai`'s `agents-doc` stdout: the exact bytes the shim below
/// prints, and the content side of every stub-currency comparison.
const WAI_AGENTS_DOC: &str =
    "trigger: Read when picking the next task.\n\n## wai\nNever park an item without saying why.\n";

/// Pointer prose of a stub, standing in for the real sync output.
const WAI_STUB_PROSE: &str = "The wai guide is generated — run `wai agents-doc` for its full text.";

/// sha256 hex of `text`, the same hashing the provenance footer uses.
fn stub_sha(text: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(text.trim().as_bytes());
    format!("{:x}", hasher.finalize())
}

/// A scratch dir holding a `wai` shim that implements the agents-doc
/// contract: `--version` prints a fixed version, `agents-doc` prints
/// [`WAI_AGENTS_DOC`].
fn wai_shim(temp: &Path) -> std::path::PathBuf {
    let bin = temp.join("fixture-bin");
    std::fs::create_dir_all(&bin).unwrap();
    write_exec(
        &bin,
        "wai",
        r#"if [ "$1" = --version ]; then echo 9.9.9; exit 0; fi
if [ "$1" = agents-doc ]; then
printf 'trigger: Read when picking the next task.\n\n## wai\nNever park an item without saying why.\n'
exit 0
fi
exit 64"#,
    );
    bin
}

/// Write `.ddl/agents/<tool>.md` as sync would: pointer prose plus the
/// provenance footer carrying `source`, a version, and `sha`.
fn write_stub(root: &Path, tool: &str, source: &str, sha: &str) {
    let dir = root.join(".ddl/agents");
    std::fs::create_dir_all(&dir).unwrap();
    let text = format!(
        "{WAI_STUB_PROSE}\n\n---\n\n<!-- ddl-guide-provenance\ngenerator=ddl \
         agents sync\ntool={tool}\nversion=9.9.9\nsource={source}\nsha={sha}\n-->\n"
    );
    std::fs::write(dir.join(format!("{tool}.md")), text).unwrap();
}

/// Scope `wai` to the fixture via `.ddl/wai/` (health § Repository
/// Instrumentation Check).
fn scope_wai(root: &Path) {
    // git tracks no empty directories: usage needs a tracked file inside.
    let dir = root.join(".ddl/wai");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.md"), "# wai\n").unwrap();
}

/// Every `ddl.repo.blocks` entry of one doctor run with `path` as PATH.
fn inst_blocks_on_path(root: &Path, path: &str) -> Vec<Value> {
    let mut cmd = Command::cargo_bin("ddl").unwrap();
    common::clean_git_env(&mut cmd);
    cmd.current_dir(root)
        .env("PATH", path)
        .arg("doctor")
        .arg("--json")
        .timeout(CMD_TIMEOUT);
    let out = cmd.assert().success().get_output().stdout.clone();
    let envelope: Value = serde_json::from_slice(&out).expect("valid JSON envelope");
    repo_checks(&envelope["data"])
        .into_iter()
        .filter(|c| c["check"] == json!("ddl.repo.blocks"))
        .collect()
}

/// Currency-current stub passes: the stamped sha matches the resolved
/// tool's `agents-doc` output, so doctor emits no wai finding at all.
#[test]
fn stubs_currency_current_stub_passes() {
    let f = inst_fixture();
    let bin = wai_shim(f.0.path());
    scope_wai(f.root());
    write_stub(f.root(), "wai", "agents-doc", &stub_sha(WAI_AGENTS_DOC));
    commit_all(f.root());
    let entries = inst_blocks_on_path(f.root(), &shim_path(&bin));
    assert!(
        entries
            .iter()
            .all(|e| !e["detail"].as_str().is_some_and(|d| d.contains("wai"))),
        "a current stub must pass silently: {entries:?}"
    );
}

/// Stale stub warns: the stamped sha differs from the resolved tool's
/// output, so doctor warns naming wai and `ddl agents sync`, and the run
/// still exits 0 (warnings stay warnings).
#[test]
fn stubs_stale_stub_warns_naming_tool_and_sync() {
    let f = inst_fixture();
    let bin = wai_shim(f.0.path());
    scope_wai(f.root());
    write_stub(f.root(), "wai", "agents-doc", &"0".repeat(64));
    commit_all(f.root());
    let entries = inst_blocks_on_path(f.root(), &shim_path(&bin));
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai")))
        .unwrap_or_else(|| panic!("expected a stale-stub warning: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    assert!(
        hit["detail"].as_str().unwrap().contains("ddl agents sync"),
        "{hit}"
    );
    assert_eq!(hit["fix"], json!("ddl agents sync"));
}

/// Captured guide is evaluated on committed content: with `source=captured`
/// doctor runs no tool subprocess, so a shim that fails everything still
/// leaves the committed guide passing.
#[test]
fn stubs_captured_guide_is_evaluated_on_committed_content() {
    let f = inst_fixture();
    // A shim that exits 64 for every invocation: any subprocess run would
    // surface as a finding or an unverified annotation.
    let bin = f.0.path().join("broken-bin");
    std::fs::create_dir_all(&bin).unwrap();
    write_exec(&bin, "wai", "exit 64");
    scope_wai(f.root());
    write_stub(f.root(), "wai", "captured", &stub_sha(WAI_STUB_PROSE));
    commit_all(f.root());
    let entries = inst_blocks_on_path(f.root(), &shim_path(&bin));
    assert!(
        entries
            .iter()
            .all(|e| !e["detail"].as_str().is_some_and(|d| d.contains("wai"))),
        "a captured guide passes on its committed content, no subprocess: {entries:?}"
    );
}

/// Not-installed annotation path: an `agents-doc` stub in a repo whose
/// `wai` binary is unreachable is reported together with "not installed"
/// and carries no fix hint that would need the missing binary.
#[test]
fn stubs_not_installed_stub_reports_state_without_binary_fix() {
    let f = inst_fixture();
    scope_wai(f.root());
    write_stub(f.root(), "wai", "agents-doc", &stub_sha(WAI_AGENTS_DOC));
    commit_all(f.root());
    let entries = inst_blocks_on_path(f.root(), &path_without("wai"));
    let hit = entries
        .iter()
        .find(|e| e["detail"].as_str().is_some_and(|d| d.contains("wai")))
        .unwrap_or_else(|| panic!("expected a not-installed finding: {entries:?}"));
    assert_eq!(hit["level"], json!("warn"));
    assert!(
        hit["detail"].as_str().unwrap().contains("not installed"),
        "{hit}"
    );
    assert!(
        hit.get("fix").is_none(),
        "no fix hint may require the missing binary: {hit}"
    );
}
