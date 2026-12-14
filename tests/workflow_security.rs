// Purpose: Regression fixtures for SEC-06 / DDL-bas — publish only tested
//          releases with narrowly scoped credentials.
// Responsibilities: Parse `.github/workflows/release.yml` and
//   `.github/workflows/ci.yml` as text and assert the security invariants:
//   (1) every third-party action is pinned to a full 40-hex commit SHA,
//   (2) only the publish job holds contents:write and publication
//       credentials, (3) publish depends on test + security jobs for the
//       exact tagged commit, (4) the bd bootstrap archive is checksum
//       verified before extraction.
// Rationale: These invariants are the verifiable value claim of DDL-bas;
//   keeping them as executable fixtures (not prose) means any workflow edit
//   that re-widens credentials or unpins actions fails `just ci`.

use std::path::Path;

fn read(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// A line at two-space indent (but not deeper) that names a job key.
fn at_job_indent(line: &str) -> bool {
    line.starts_with("  ") && !line.starts_with("   ")
}

fn is_job_key(line: &str) -> bool {
    at_job_indent(line) && line.contains(':') && !line.trim_start().starts_with('-')
}

fn left_jobs_block(line: &str) -> bool {
    !line.starts_with("  ") && !line.is_empty()
}

fn flush_job<'a>(
    current: &mut Option<(String, Vec<&'a str>)>,
    jobs: &mut Vec<(String, Vec<&'a str>)>,
) {
    if let Some(j) = current.take() {
        jobs.push(j);
    }
}

fn enter_jobs(line: &str) -> bool {
    line == "jobs:"
}

fn job_name(line: &str) -> String {
    line.trim_end().trim_end_matches(':').trim().to_string()
}

fn absorb_line<'a>(
    line: &'a str,
    current: &mut Option<(String, Vec<&'a str>)>,
    jobs: &mut Vec<(String, Vec<&'a str>)>,
) {
    if is_job_key(line) {
        flush_job(current, jobs);
        *current = Some((job_name(line), Vec::new()));
    } else if let Some((_, body)) = current.as_mut() {
        body.push(line);
    }
}

fn leave_or_absorb<'a>(
    line: &'a str,
    current: &mut Option<(String, Vec<&'a str>)>,
    jobs: &mut Vec<(String, Vec<&'a str>)>,
) {
    if left_jobs_block(line) {
        flush_job(current, jobs);
        return;
    }
    absorb_line(line, current, jobs);
}

fn jobs_line<'a>(
    line: &'a str,
    current: &mut Option<(String, Vec<&'a str>)>,
    jobs: &mut Vec<(String, Vec<&'a str>)>,
    in_jobs: bool,
) -> bool {
    if !in_jobs {
        return enter_jobs(line);
    }
    leave_or_absorb(line, current, jobs);
    in_jobs
}

/// Split a workflow document into (job_name, body) sections keyed on the
/// two-space-indented job keys under `jobs:`. Returns them in file order.
fn job_sections(doc: &str) -> Vec<(String, Vec<&str>)> {
    let mut jobs: Vec<(String, Vec<&str>)> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let mut in_jobs = false;
    for line in doc.lines() {
        in_jobs = jobs_line(line, &mut current, &mut jobs, in_jobs);
    }
    flush_job(&mut current, &mut jobs);
    jobs
}

/// Assert every `uses:` spec in `doc` is pinned to a full 40-hex SHA.
/// Returns the number of actions checked, or an error describing the first
/// violation — shared by the positive and negative fixtures.
fn is_full_sha(version: &str) -> bool {
    version.len() == 40 && version.chars().all(|c| c.is_ascii_hexdigit())
}

fn pin_violation(spec: &str) -> Option<String> {
    let Some((_, version)) = spec.split_once('@') else {
        return Some(format!("action without pin: {spec}"));
    };
    if !is_full_sha(version) {
        return Some(format!(
            "action `{spec}` must use a full 40-hex commit SHA, got `{version}`"
        ));
    }
    None
}

/// Extract the action spec from a `uses:` line; `None` for local actions.
fn uses_spec(line: &str) -> Option<&str> {
    let idx = line.find("uses:")?;
    let spec = line[idx + 5..]
        .trim()
        .trim_matches('"')
        .split('#')
        .next()
        .unwrap()
        .trim();
    if spec.starts_with("./") {
        return None; // local action, no pin needed
    }
    Some(spec)
}

/// Assert every `uses:` spec in `doc` is pinned to a full 40-hex SHA.
/// Returns the number of actions checked, or an error describing the first
/// violation — shared by the positive and negative fixtures.
fn assert_all_actions_pinned(doc: &str) -> Result<usize, String> {
    let specs: Vec<&str> = doc.lines().filter_map(uses_spec).collect();
    for spec in &specs {
        if let Some(err) = pin_violation(spec) {
            return Err(err);
        }
    }
    Ok(specs.len())
}

#[test]
fn every_third_party_action_is_pinned_to_full_commit_sha() {
    for wf in ["release.yml", "ci.yml"] {
        let doc = read(&format!(".github/workflows/{wf}"));
        let pinned = assert_all_actions_pinned(&doc).unwrap_or_else(|e| panic!("{wf}: {e}"));
        assert!(pinned > 0, "{wf}: fixture found no actions to check");
    }
}

/// Negative fixture: the shared pin checker must REJECT mutable refs.
#[test]
fn negative_pinning_checker_rejects_mutable_refs() {
    for bad in [
        "- uses: actions/checkout@v4",
        "- uses: actions/checkout@main",
        "- uses: Swatinem/rust-cache@82a92a6e8fbeee089604da2575dc567ae9ddea", // 39 hex
    ] {
        let err = assert_all_actions_pinned(&format!("steps:\n{bad}\n"))
            .expect_err("checker must reject mutable ref");
        assert!(err.contains("must use a full 40-hex commit SHA") || err.contains("without pin"));
    }
    // Full SHAs (with or without a version comment) still pass.
    assert_all_actions_pinned(
        "steps:\n  - uses: actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4.4.0\n",
    )
    .expect("full SHA must pass");
}

fn check_job_credentials(name: &str, body: &str) {
    if name != "publish" {
        assert!(
            !body.contains("contents: write"),
            "{name}: non-publish job must not hold contents:write"
        );
        for cred in ["CARGO_REGISTRY_TOKEN", "TAP_GITHUB_TOKEN"] {
            assert!(
                !body.contains(cred),
                "{name}: publication credential {cred} must be scoped to the publish job only"
            );
        }
    } else {
        assert!(
            body.contains("contents: write"),
            "publish job must explicitly hold contents:write"
        );
        assert!(
            body.contains("CARGO_REGISTRY_TOKEN"),
            "publish job must hold CARGO_REGISTRY_TOKEN"
        );
    }
}

#[test]
fn only_publish_job_has_contents_write_or_publication_credentials() {
    let doc = read(".github/workflows/release.yml");
    let jobs = job_sections(&doc);
    assert!(
        jobs.iter().any(|(n, _)| n == "publish"),
        "release.yml must define a publish job"
    );
    for (name, body) in &jobs {
        let text = body.join("\n");
        check_job_credentials(name, &text);
    }
    // Workflow-level default must be read-only so build jobs inherit least
    // privilege even if they gain new steps.
    assert!(
        doc.contains("permissions:\n  contents: read"),
        "release.yml must default the workflow to contents: read"
    );
}

#[test]
fn publish_depends_on_test_and_security_jobs_for_the_tagged_commit() {
    let doc = read(".github/workflows/release.yml");
    let jobs = job_sections(&doc);
    let publish = &jobs
        .iter()
        .find(|(n, _)| n == "publish")
        .expect("publish job")
        .1;
    let needs = publish
        .iter()
        .find(|l| l.trim_start().starts_with("needs:"))
        .expect("publish job must declare needs");
    for dep in [
        "build-linux",
        "build-darwin",
        "build-windows",
        "test",
        "security",
    ] {
        assert!(
            needs.contains(dep),
            "publish must need `{dep}`; failed/skipped/cancelled prerequisites must prevent publication"
        );
    }
    for (name, required) in [
        ("test", "cargo test --locked"),
        ("security", "just advisory"),
    ] {
        let job = jobs
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("release.yml must define a `{name}` job"));
        assert!(
            job.1.iter().any(|l| l.contains(required)),
            "`{name}` job must run `{required}` on the exact tagged commit"
        );
    }
    // The security job must also run a secret scan.
    let security = &jobs
        .iter()
        .find(|(n, _)| n == "security")
        .expect("security")
        .1;
    assert!(
        security.iter().any(|l| l.contains("just secret-scan")),
        "security job must run `just secret-scan`"
    );
}

#[test]
fn bd_bootstrap_archive_is_checksum_verified_before_extraction() {
    let doc = read(".github/workflows/ci.yml");
    // bd provisions through `ddl install` (the checksum-verified release
    // channel — DDL-yts verification runs inside ddl before any
    // extraction), so the YAML no longer carries the archive steps; what
    // the security property needs is that the pinned channel is used and
    // that the one remaining manual archive install (kaya, whose release
    // has no checksums.txt) verifies its digest BEFORE extraction.
    let bd_idx = doc
        .find("target/release/ddl install bd")
        .expect("ci.yml must provision bd via the checksum-verified ddl install channel");
    let verify_idx = doc
        .find("sha256sum -c")
        .expect("ci.yml must verify manually downloaded archives (kaya) against a pinned digest");
    let extract_idx = doc
        .find("tar -xzf")
        .expect("ci.yml must extract the manually downloaded archive");
    assert!(
        bd_idx < verify_idx,
        "the ddl-install channel must come before any manual archive install"
    );
    assert!(
        verify_idx < extract_idx,
        "the manual archive (kaya) must be checksum-verified BEFORE extraction/execution"
    );
}
