# Tasks: add-integration-contract-ssot

## 1. Phase A — wire the existing consumer

- [x] 1.1 Call `contract_bundle.rs` from `src/installer/install.rs`: verify bundle digest when present, record `contract_sha256` in `InstallLock` (null when absent); verify: `tests/contract_bundle.rs` extended — digest mismatch refuses with no destination mutation, valid digest lands in lock
- [x] 1.2 Add `Contractless` variant to `VerificationStatus` with output labels (labeled for every origin in this change); verify: `tests/install_policy.rs` fixtures — bd-style install labeled `Contractless`, testaruda-style without bundle labeled `Contractless`
- [x] 1.3 Old-lock compatibility: missing `contract_sha256` reads as null; verify: fixture lock without the field loads cleanly

## 2. Phase B — demand records and snapshot

- [ ] 2.1 Author `contracts/demand/testaruda.json` and `contracts/demand/dulce-de-leche.json` (demanded slots from what init/status actually invoke — audit first); verify: slots validate against wild v1 schema as demand-side records
- [ ] 2.2 Embed demand records with fleet pins (`src/manifest.rs` pattern); verify: binary exposes them via a `--json` debug surface or test accessor
- [ ] 2.3 Implement snapshot refresh: `ddl status --refresh` writes canonical contracts under `.ddl/contracts/`; verify: `tests/status_refresh.rs` family — snapshot written, idempotent re-run byte-identical
- [ ] 2.4 HC3 drift test: registry entries vs snapshot (name, feed command, block markers); verify: `tests/tool_registry_drift.rs` red on mismatched fixture, green on current repo

## 3. Phase B — upgrade gate (opt-in)

- [ ] 3.1 Accretion check module: pre-filter both contracts to the demand record's slots, then run `wild v1 accretes` (subprocess, budget-capped — accretes has no native demand input); verify: unit fixtures — Break on demanded-slot tombstone, Unknown labeled, non-demanded removal reported only, missing/mismatched base snapshot → labeled skip
- [ ] 3.2 Gate in `ddl upgrade` behind `--contract-check` flag: refuse on Break (exit 1, wild report path + remediation hint, installed version untouched), proceed labeled on Unknown, `--force-contract` override logged in lock; verify: integration test covers all three verdict paths + lock audit record
- [ ] 3.3 Doctor check `ddl.repo.contract-fresh` (warn-level staleness); verify: `tests/fleet_compliance.rs` pins the check id and warn severity

## 4. Pilots and fleet enablement

- [ ] 4.1 Author `contract.integration.v1.json` for testaruda + ddl (slot encoding per design D2); verify: `wild v1` validation green in both repos' release gate steps
- [ ] 4.2 Update `scripts/make-contract-bundle.sh` pattern docs for integration contracts (un-pin `TOOL`); verify: script runs for a second tool with its own contract
- [ ] 4.3 Flip refuse-by-default for tools WITH contracts (documented); verify: upgrade of contract-carrying tool with broken contract refuses without the flag

## 5. Docs

- [ ] 5.1 Document the convention in `docs/src/` (new page or ecosystem-map section): slot encoding table, demand records, verdict labels; verify: `mdbook build` clean
- [ ] 5.2 Record the openspec proposal cross-links in DDL-bzdh and DDL-c7xq (contracts become the ArtifactContract payload when gates land); verify: ticket notes updated

## Workflow follow-up

- Fleet rollout of hand-authored contracts (15 Rust tools) — separate tickets per tool after pilots stabilize.
- `cli-local-1` extraction profile proposal in the wild repo (D6) — separate openspec there.
- Converge with DDL-wdjt/kw2o/x8i7 when `ddl gates consistency` lands.
