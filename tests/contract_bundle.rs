//! Contract bundle verification and base caching (wild-xgd).
//!
//! Red-first spec source: openspec change `add-wild-contract-bundle-convention`
//! (wild repo) §2 tasks 2.1–2.2 — the bundle refusal law (`bundle-digest-mismatch`,
//! `bundle-commit-mismatch`, named diagnostics, never silent acceptance) and the
//! base-contract cache (`contracts/<tool>/<version>/` in the ddl state dir,
//! digest recorded, missing/corrupt → `missing-base-contract`, never fabricated).

use dulce_de_leche::contract_bundle::{
    VerifiedBundle, cache_base_bundle, load_cached_base, verify_bundle,
};
use sha2::{Digest, Sha256};
use std::path::Path;

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

const CONTRACT_JSON: &str = r#"{"kind":"contract","slots":[]}"#;

/// Materialize a bundle directory with the given manifest and contract bytes.
fn write_bundle(dir: &Path, manifest: &str, contract: &[u8]) {
    std::fs::create_dir_all(dir).expect("create bundle dir");
    std::fs::write(dir.join("manifest.toml"), manifest).expect("write manifest");
    std::fs::write(dir.join("contract.json"), contract).expect("write contract");
}

fn valid_manifest(contract: &[u8]) -> String {
    format!(
        "tool = 'testaruda'\nversion = '0.5.7'\ncommit = 'abc1234'\nprofile = 'rust-cargo-local-1'\ncontract_sha256 = '{}'\nextractor_version = 'wild 0.2.0'\nextracted_at = '2026-10-21T12:00:00Z'\n",
        sha256_hex(contract)
    )
}

// ── 2.1 refusal law ────────────────────────────────────────────────────────

#[test]
fn valid_bundle_verifies_and_returns_manifest_and_contract_bytes() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("testaruda-0.5.7-contract-bundle");
    let contract = CONTRACT_JSON.as_bytes();
    write_bundle(&dir, &valid_manifest(contract), contract);

    let verified = verify_bundle(&dir, "abc1234").expect("valid bundle must verify");
    assert_eq!(verified.manifest.tool, "testaruda");
    assert_eq!(verified.manifest.version, "0.5.7");
    assert_eq!(verified.manifest.commit, "abc1234");
    assert_eq!(verified.manifest.profile, "rust-cargo-local-1");
    assert_eq!(
        verified.contract_sha256,
        sha256_hex(contract),
        "the verified digest must be the recomputed one"
    );
    assert_eq!(verified.contract_json, contract);
}

#[test]
fn digest_mismatch_is_refused_with_named_diagnostic() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bundle");
    // Manifest stamps the digest of DIFFERENT bytes than the shipped contract.
    let manifest = valid_manifest(b"different bytes");
    write_bundle(&dir, &manifest, CONTRACT_JSON.as_bytes());

    let err = verify_bundle(&dir, "abc1234").expect_err("must refuse");
    assert!(
        err.to_string().contains("bundle-digest-mismatch"),
        "refusal must name the diagnostic, got: {err}"
    );
}

#[test]
fn commit_mismatch_is_refused_with_named_diagnostic() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bundle");
    let contract = CONTRACT_JSON.as_bytes();
    write_bundle(&dir, &valid_manifest(contract), contract);

    let err = verify_bundle(&dir, "def5678").expect_err("commit mismatch must refuse");
    assert!(
        err.to_string().contains("bundle-commit-mismatch"),
        "refusal must name the diagnostic, got: {err}"
    );
}

#[test]
fn missing_manifest_or_contract_is_refused_not_accepted() {
    let tmp = tempfile::tempdir().expect("tempdir");

    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).expect("mkdir");
    let err = verify_bundle(&empty, "abc1234").expect_err("empty bundle must refuse");
    assert!(
        err.to_string().contains("bundle-malformed"),
        "missing files must refuse with the named diagnostic, got: {err}"
    );

    // Manifest present but contract missing.
    let partial = tmp.path().join("partial");
    std::fs::create_dir_all(&partial).expect("mkdir");
    std::fs::write(partial.join("manifest.toml"), "tool = 'x'\n").expect("write");
    let err = verify_bundle(&partial, "abc1234").expect_err("missing contract must refuse");
    assert!(
        err.to_string().contains("bundle-malformed"),
        "missing contract must refuse with the named diagnostic, got: {err}"
    );
}

#[test]
fn bundle_with_extra_files_is_refused() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bundle");
    let contract = CONTRACT_JSON.as_bytes();
    write_bundle(&dir, &valid_manifest(contract), contract);
    std::fs::write(dir.join("extra.txt"), "sneaky").expect("write extra");

    let err = verify_bundle(&dir, "abc1234").expect_err("extra files must refuse");
    assert!(
        err.to_string().contains("bundle-malformed"),
        "unexpected bundle contents must refuse, got: {err}"
    );
}

#[test]
fn malformed_manifest_is_refused_not_accepted() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bundle");
    write_bundle(&dir, "not toml at all [[[", CONTRACT_JSON.as_bytes());

    let err = verify_bundle(&dir, "abc1234").expect_err("malformed manifest must refuse");
    assert!(err.to_string().contains("bundle-malformed"), "got: {err}");
}

// ── 2.2 base-contract cache ────────────────────────────────────────────────

#[test]
fn cached_base_bundle_round_trips_under_state_dir() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_dir = tmp.path().join("state");
    let bundle = tmp.path().join("bundle");
    let contract = CONTRACT_JSON.as_bytes();
    write_bundle(&bundle, &valid_manifest(contract), contract);
    let verified: VerifiedBundle = verify_bundle(&bundle, "abc1234").expect("verify");

    cache_base_bundle(&state_dir, "testaruda", "0.5.7", &verified).expect("cache");

    let cached_dir = state_dir.join("contracts/testaruda/0.5.7");
    assert!(cached_dir.join("contract.json").is_file());
    assert!(cached_dir.join("manifest.toml").is_file());

    let loaded = load_cached_base(&state_dir, "testaruda", "0.5.7", &verified.contract_sha256)
        .expect("cached base must load");
    assert_eq!(loaded.contract_sha256, verified.contract_sha256);
    assert_eq!(loaded.contract_json, contract);
}

#[test]
fn corrupt_cached_base_refuses_with_named_diagnostic_not_silent_skip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_dir = tmp.path().join("state");
    let bundle = tmp.path().join("bundle");
    let contract = CONTRACT_JSON.as_bytes();
    write_bundle(&bundle, &valid_manifest(contract), contract);
    let verified = verify_bundle(&bundle, "abc1234").expect("verify");
    cache_base_bundle(&state_dir, "testaruda", "0.5.7", &verified).expect("cache");

    // Corrupt the cached contract behind the recorded digest.
    std::fs::write(
        state_dir.join("contracts/testaruda/0.5.7/contract.json"),
        b"tampered",
    )
    .expect("tamper");

    let err = load_cached_base(&state_dir, "testaruda", "0.5.7", &verified.contract_sha256)
        .expect_err("corrupt base must not load");
    assert!(
        err.to_string().contains("cached-base-digest-mismatch"),
        "got: {err}"
    );
}

#[test]
fn missing_cached_base_yields_missing_base_contract_not_fabrication() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_dir = tmp.path().join("state");

    let err = load_cached_base(&state_dir, "testaruda", "0.5.7", "deadbeef")
        .expect_err("missing base must not fabricate");
    assert!(
        err.to_string().contains("missing-base-contract"),
        "got: {err}"
    );
}

// ── HC1 install wiring (add-integration-contract-ssot Phase A) ────────────
//
// The install flow must bind the release's contract bundle before any
// destination mutation: a refusal leaves the installed binary, the base
// cache and the lock untouched; a verified bundle lands its digest in the
// lock (`contract_sha256`, HC1). Old locks without the field stay valid
// (task 1.3).

use dulce_de_leche::installer::{
    ContractBundleLookup, bind_install_contract, record_install_identity,
};
use dulce_de_leche::manifest::{InstallLock, LockEntry};

const BUNDLE_URL: &str = "https://github.com/charly-vibes/testaruda/releases/download/v0.5.7/testaruda-0.5.7-contract-bundle.tar.gz";

/// Pack `contract.json` + `manifest.toml` into the bundle asset tar.gz —
/// the exact convention `scripts/make-contract-bundle.sh` produces.
fn bundle_tar_gz(manifest: &str, contract: &[u8]) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    for (name, bytes) in [
        ("contract.json", &contract[..]),
        ("manifest.toml", manifest.as_bytes()),
    ] {
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, name, bytes)
            .expect("append bundle entry");
    }
    builder
        .into_inner()
        .expect("finish tar")
        .finish()
        .expect("finish gzip")
}

/// Task 1.1, clause 2: a valid bundle's digest lands in the lock.
#[test]
fn install_wiring_records_verified_digest_in_lock() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_dir = tmp.path().join(".ddl");
    // Real installs run under an existing .ddl (DdlDir::find_or_create).
    std::fs::create_dir_all(&state_dir).expect("state dir");
    let contract = CONTRACT_JSON.as_bytes();
    let bundle = bundle_tar_gz(&valid_manifest(contract), contract);

    let digest = bind_install_contract(
        ContractBundleLookup::Published(bundle),
        BUNDLE_URL,
        "abc1234",
        "testaruda",
        "0.5.7",
        &state_dir,
    )
    .expect("valid bundle binds");

    assert_eq!(digest.as_deref(), Some(sha256_hex(contract).as_str()));
    // The verified base is cached for the upgrade gate's shadow checks.
    assert!(
        state_dir
            .join("contracts/testaruda/0.5.7/contract.json")
            .exists(),
        "base contract must be cached under the state dir"
    );

    let lock_path = tmp.path().join(".ddl/lock.json");
    record_install_identity(
        &lock_path,
        LockEntry {
            tool: "testaruda".to_string(),
            version: "0.5.7".to_string(),
            artifact_url:
                "https://github.com/charly-vibes/testaruda/releases/download/v0.5.7/testaruda_0.5.7_linux_amd64.tar.gz"
                    .to_string(),
            sha256: "fixture-artifact-digest".to_string(),
            recorded_epoch_day: 20798,
            contract_sha256: digest.clone(),
        },
    )
    .expect("lock write");

    let lock = InstallLock::load(&lock_path).expect("reload");
    assert_eq!(
        lock.get("testaruda").expect("entry").contract_sha256,
        digest,
        "the lock records the verified contract digest"
    );
}

/// Task 1.1, clause 1: a digest mismatch refuses and nothing is mutated —
/// not the installed binary, not the cache, not the lock, no staging
/// residue.
#[test]
fn digest_mismatch_refuses_with_no_destination_or_state_mutation() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let state_dir = tmp.path().join(".ddl");
    std::fs::create_dir_all(&state_dir).expect("state dir");

    // Destination sentinel: the installed binary a real install would replace.
    let dest = tmp.path().join("bin/testaruda");
    std::fs::create_dir_all(dest.parent().unwrap()).expect("bin dir");
    std::fs::write(&dest, b"installed-binary-v1").expect("sentinel");

    // A pre-existing lock identity the refusal must not disturb.
    let lock_path = state_dir.join("lock.json");
    let pre = r#"{"entries":{"wai":{"tool":"wai","version":"2026.10.21","artifact_url":"https://example/wai.tar.gz","sha256":"aa","recorded_epoch_day":20000}}}"#;
    std::fs::write(&lock_path, pre).expect("pre-existing lock");

    let contract = CONTRACT_JSON.as_bytes();
    let bad = bundle_tar_gz(&valid_manifest(b"different bytes"), contract);

    let err = bind_install_contract(
        ContractBundleLookup::Published(bad),
        BUNDLE_URL,
        "abc1234",
        "testaruda",
        "0.5.7",
        &state_dir,
    )
    .expect_err("digest mismatch must refuse");
    assert!(
        err.to_string().contains("bundle-digest-mismatch"),
        "refusal must name the diagnostic, got: {err}"
    );

    assert_eq!(
        std::fs::read(&dest).expect("sentinel readable"),
        b"installed-binary-v1",
        "the installed binary is untouched by a refusal"
    );
    assert!(
        !state_dir.join("contracts").exists(),
        "nothing is cached on refusal"
    );
    assert_eq!(
        std::fs::read_to_string(&lock_path).expect("lock readable"),
        pre,
        "the lock is untouched by a refusal"
    );
    let residue = std::fs::read_dir(&state_dir)
        .expect("state dir readable")
        .filter_map(Result::ok)
        .any(|e| e.file_name().to_string_lossy().starts_with(".ddl-stage-"));
    assert!(!residue, "staging is cleaned up on refusal");
}

/// Task 1.3: a lock written before contract_sha256 existed loads cleanly,
/// the missing field reading as null — no migration error.
#[test]
fn lock_without_contract_field_loads_as_null() {
    let json = r#"{"entries":{"wai":{"tool":"wai","version":"2026.10.21","artifact_url":"https://example/wai.tar.gz","sha256":"aa","recorded_epoch_day":20000}}}"#;
    let lock = InstallLock::parse(json).expect("old locks stay valid");
    assert_eq!(lock.get("wai").expect("entry").contract_sha256, None);
}
