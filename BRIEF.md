# Project status brief

## Purpose / current state

dulce-de-leche (ddl) — orchestrator that installs, configures, and updates every charly-vibes tool

## Focus

none

## In flight

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 11d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 26d)
- DDL-44k — fleet: re-run ddl init --gates so every ddl-wired repo adopts the armed pre-commit gate (DDL-sl9) (status: in_progress; priority: 1; age: 17d)
- DDL-76lm — Epic: make repo-status SSOT self-maintaining (session-mined frictions) (status: open; priority: 1; age: 15d)
- DDL-7a7 — Implement Hegel property tests (status: open; priority: 1; age: 26d; blocked by: DDL-3et)
- DDL-9kz — Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective) (status: open; priority: 1; age: 17d)
- DDL-arb — vampiro main CI red: openspec validate --all exits 1 in dogfood smoke (status: open; priority: 1; age: 59d)
- DDL-c0a9 — epic: EGRP enforcement gates: closure evidence, traceability, provenance, canaries, e2e probes (status: open; priority: 1; age: 1d)
- DDL-c0a9.22 — genesis: DoctorRunner maps Severity::Advisory to Warn — informational doctor findings cannot pass with a message (blocks EGRP measurement checks) (status: in_progress; priority: 1; age: 1d)
- DDL-c7xq — epic Fleet consistency: executable cross-artifact gates (status: open; priority: 1; age: 13d)
- DDL-cfd — docs: apply README front-door standard v0.4 (§5.1) (status: open; priority: 1; age: 26d)
- DDL-cfxh — [bug] gently: pre-commit specodelic/spk-lint gate is RED on a pre-existing spec Reference-Typing violation - it blocks EVERY commit, including the beads export (status: open; priority: 1; age: 17d)
- DDL-lyj5 — DESIGN: facade v2 scope — extend the status-SSOT decision to coordination (dispatch verbs, single block writer, memory routing, gate budget, planning links) (status: open; priority: 1; age: 10d)
- DDL-spmj — [bug] ah doctor version-drift: .espectacular/config.toml tool_version 0.12.3 vs binary 0.13.0 (status: open; priority: 1; age: 11d)
- DDL-01q — Test flakes under parallel load: init/gates integration tests fail non-deterministically (test_init_json_output, gates_is_idempotent_on_rerun, test_init_yes_creates_ddl_dir each failed a different full `cargo test` run on 2026-10-16 during the v0.9.0 release; all pass in isolation). Likely shared-state or resource contention — a release test job rerun-risk. Diagnose and de-flake (serial_test or per-test temp isolation). (status: open; priority: 2; age: 57d)
(79 more omitted)

## Blocked / waiting

- DDL-7a7 — Implement Hegel property tests (status: open; priority: 1; age: 26d; blocked by: DDL-3et)
- DDL-4p4u — [design] fleet-owned token/config source for release publishing (status: open; priority: 2; age: 11d; blocked by: DDL-ahr5)
- DDL-8i5q — [task] ddl: self-upgrade path for ddl itself ('ddl upgrade ddl') (status: open; priority: 2; age: 11d; blocked by: DDL-fkmt)
- DDL-fjam — feat(pretender): read the staged blob instead of the working-tree copy (status: open; priority: 2; age: 17d; blocked by: DDL-qxji)
- DDL-je4i — retrofit requirement IDs to remaining 4 specs (bootstrap, cli-core, dot-ddl, version-management) (status: open; priority: 2; age: 11d; blocked by: DDL-oc8n)
(5 more omitted)

## Next / ready

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 11d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 26d)
- DDL-76lm — Epic: make repo-status SSOT self-maintaining (session-mined frictions) (status: open; priority: 1; age: 15d)
- DDL-9kz — Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective) (status: open; priority: 1; age: 17d)
- DDL-arb — vampiro main CI red: openspec validate --all exits 1 in dogfood smoke (status: open; priority: 1; age: 59d)
(76 more omitted)

## Parked

none

### Needs re-triage

none

## Recent

- a899c08c9b6351faac07772c9e43dca55d4a79e1 feat(gates): canary adapters for bun/vitest, julia, just (DDL-c0a9.15) (2026-12-12T14:25:43Z)
- 00d45061426dd2c17f990e50164023757ef43733 fix(doctor): exempt advisory measurement checks from strict counting; wire the strict fixture fully (DDL-c0a9.3, DDL-c0a9.14, DDL-c0a9.19) (2026-12-12T14:10:23Z)
- 2c6104a760c37a4508b4cca5a5ddc2fad53757dc merge: DDL-c0a9.14 EGRP selftest fixtures + gate-fixture compliance + weekly cadence (2026-12-12T14:01:00Z)
- e8f2238b2fbe3e87678a8f0074dfc716eecc0ae6 merge: DDL-c0a9.19 service-env probe + doctor nudge (2026-12-12T14:00:07Z)
- b0f47b330045b4b5056d5eb23504b6e24253bcb3 merge: DDL-c0a9.3 citation + provenance doctor advisories (2026-12-12T13:58:32Z)
(195 more omitted)

## Health + confidence

Health: **amber** — basis: signals — owner: charly — reason: orphan_commits: 28 commits in the 14-day window link no tracker id or open work-item path: 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 505a2fb0f094d3c3122b6822330bbaf00935f3c0 (merge: align surface probe tests with merged CLI surface semantics); 556d53a1ce31ed0e64b2d3b9b2d0fc8332437d22 (merge: origin/main scheduled record snapshot (docs/public, kaya ledger)); 67f6cc00effc4093532c3273e7baf56c055adadd (beads: wave-3 export + brief refresh); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 7d71e95866884afb633e393a3f2c529755926955 (merge: harden close-evidence fixtures against host hook chain); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); db673e021c4d5f65f625990d965ead845a5b63f7 (chore(record): capture scheduled snapshot); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks)); spec_change_without_bead: openspec changes link no tracker id: `add-e2e-probe-contract` changed 0 days ago, `add-fleet-bundle-distribution` changed 0 days ago, `add-fleet-consistency-gates` changed 0 days ago, `add-integration-contract-ssot` changed 0 days ago, `add-setup-wizard-onboarding` changed 0 days ago, `ddl-status-single-source-of-truth` changed 0 days ago
- signal: orphan commits — 28 commits in the 14-day window link no tracker id or open work-item path: 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 505a2fb0f094d3c3122b6822330bbaf00935f3c0 (merge: align surface probe tests with merged CLI surface semantics); 556d53a1ce31ed0e64b2d3b9b2d0fc8332437d22 (merge: origin/main scheduled record snapshot (docs/public, kaya ledger)); 67f6cc00effc4093532c3273e7baf56c055adadd (beads: wave-3 export + brief refresh); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 7d71e95866884afb633e393a3f2c529755926955 (merge: harden close-evidence fixtures against host hook chain); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); db673e021c4d5f65f625990d965ead845a5b63f7 (chore(record): capture scheduled snapshot); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks))
- signal: spec change without bead — openspec changes link no tracker id: `add-e2e-probe-contract` changed 0 days ago, `add-fleet-bundle-distribution` changed 0 days ago, `add-fleet-consistency-gates` changed 0 days ago, `add-integration-contract-ssot` changed 0 days ago, `add-setup-wizard-onboarding` changed 0 days ago, `ddl-status-single-source-of-truth` changed 0 days ago

## Sources & freshness

| source | status | observed_at | staleness | detail |
| --- | --- | --- | --- | --- |
| beads | present | 2026-12-12T14:25:57Z | fresh | none |
| git | present | 2026-12-12T14:25:43Z | fresh | none |
| openspec | present | 2026-12-12T14:12:05Z | fresh | none |
| whisper | present | 2026-12-02T13:58:27Z | fresh | none |
| curation | present | 2026-12-12T14:12:05Z | fresh | none |

Curation: updated_at 2026-12-12T14:12:05Z; confirmed_at 2026-11-18T00:00:00Z.

Freshness: generated_at 2026-12-12T14:26:16Z; per-source observed_at and staleness are listed above.
