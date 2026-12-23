//! Digest-boundary tests (DDL-ajw): the validated lock-identity
//! constructor, the SHA-256 parse boundary, and old-format lock
//! compatibility.

use super::*;

fn recorded() -> RecordedTool {
    RecordedTool {
        tool: "wai".to_string(),
        version: "2026.10.3".to_string(),
        artifact_url: "https://example.test/wai.tar.gz".to_string(),
    }
}

#[test]
fn lock_entry_construction_refuses_malformed_sha256() {
    // DDL-ajw: a recorded identity is built through a validated
    // constructor — wrong length, uppercase, and non-hex digits are
    // refused at construction, never stored.
    let refusals = [
        ("abc".to_string(), None, "a 3-char digest must be refused"),
        (
            "A".repeat(64),
            None,
            "uppercase hex must be refused, not normalized",
        ),
        (
            "a".repeat(64),
            Some("cafecode".into()),
            "a malformed contract digest must be refused",
        ),
    ];
    for (sha256, contract, why) in refusals {
        assert!(
            LockEntry::new(recorded(), sha256, 20_470, contract).is_err(),
            "{why}"
        );
    }
    let ok = LockEntry::new(recorded(), "a".repeat(64), 20_470, Some("c".repeat(64)))
        .expect("well-formed digests must construct");
    assert_eq!(ok.sha256, "a".repeat(64));
    assert_eq!(ok.contract_sha256.as_deref(), Some("c".repeat(64).as_str()));
}

#[test]
fn lock_sha256_boundary_refuses_wrong_length_uppercase_and_non_hex() {
    let refusals = [
        ("a".repeat(63), "short digest refused"),
        ("a".repeat(65), "long digest refused"),
        ("a".repeat(64).to_uppercase(), "uppercase refused"),
        (format!("{}zz", "a".repeat(62)), "non-hex digits refused"),
    ];
    for (digest, why) in refusals {
        assert!(lock_sha256(&digest).is_err(), "{why}");
    }
    assert!(
        lock_sha256(&"a".repeat(64)).is_ok(),
        "64 lowercase hex digits accepted"
    );
}

#[test]
fn old_bare_hex_lock_still_loads_and_round_trips_byte_identically() {
    // The persisted lock format is bare hex — no `sha256:` prefix. A
    // 0.15.x-era lock (both digests present) must parse unchanged, and
    // parse → serialize must not move a byte.
    let old = format!(
        r#"{{"entries":{{"wai":{{"tool":"wai","version":"2026.10.3","artifact_url":"https://example.test/wai.tar.gz","sha256":"{}","recorded_epoch_day":20470,"contract_sha256":"{}"}}}}}}"#,
        "a".repeat(64),
        "c".repeat(64),
    );
    let lock = InstallLock::parse(&old).expect("an old-format lock must still load");
    let entry = lock.get("wai").expect("entry present");
    assert_eq!(entry.sha256, "a".repeat(64));
    let serialized = serde_json::to_string(&lock).expect("serialize");
    assert_eq!(serialized, old, "parse → serialize must be byte-identical");
}

#[test]
fn old_lock_without_contract_digest_parses_and_reloads_identically() {
    // Locks recorded before bundle caching (wild-xgd) carry no
    // contract_sha256; serde's default keeps them loading, and the
    // round-trip stays semantically identical.
    let old = format!(
        r#"{{"entries":{{"wai":{{"tool":"wai","version":"2026.10.3","artifact_url":"https://example.test/wai.tar.gz","sha256":"{}","recorded_epoch_day":20470}}}}}}"#,
        "a".repeat(64),
    );
    let lock = InstallLock::parse(&old).expect("old lock must load");
    let entry = lock.get("wai").expect("entry present");
    assert!(entry.contract_sha256.is_none());
    let reloaded =
        InstallLock::parse(&serde_json::to_string(&lock).expect("serialize")).expect("reload");
    assert_eq!(lock, reloaded);
}
