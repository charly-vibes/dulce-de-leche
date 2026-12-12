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
- DDL-c0a9.12 — gates: wire close-evidence into the managed pre-commit block + GatesConfig + fleet compliance (slice 2 of DDL-myoo) (status: in_progress; priority: 1; age: 1d)
- DDL-c0a9.13 — gates: wire commit-citation as a managed commit-msg lefthook hook (slice 2 of commit-citation) (status: in_progress; priority: 1; age: 1d)
- DDL-c0a9.14 — gates: selftest fixtures for EGRP gates (close-evidence, citation, provenance) + "every managed gate has a fixture" compliance + weekly doctor (slice 2) (status: open; priority: 1; age: 1d; blocked by: DDL-c0a9.12, DDL-c0a9.13, DDL-c0a9.2, DDL-c0a9.22)
- DDL-c0a9.2 — gates: new-bug provenance check — found_by + escaped_from required on newly created bugs (EGRP G10 / Q5 / FM-10) (status: open; priority: 1; age: 1d; blocked by: DDL-c0a9.12)
- DDL-c0a9.22 — genesis: DoctorRunner maps Severity::Advisory to Warn — informational doctor findings cannot pass with a message (blocks EGRP measurement checks) (status: in_progress; priority: 1; age: 1d)
- DDL-c7xq — epic Fleet consistency: executable cross-artifact gates (status: open; priority: 1; age: 13d)
- DDL-cfd — docs: apply README front-door standard v0.4 (§5.1) (status: open; priority: 1; age: 26d)
(93 more omitted)

## Blocked / waiting

- DDL-7a7 — Implement Hegel property tests (status: open; priority: 1; age: 26d; blocked by: DDL-3et)
- DDL-c0a9.14 — gates: selftest fixtures for EGRP gates (close-evidence, citation, provenance) + "every managed gate has a fixture" compliance + weekly doctor (slice 2) (status: open; priority: 1; age: 1d; blocked by: DDL-c0a9.12, DDL-c0a9.13, DDL-c0a9.2, DDL-c0a9.22)
- DDL-c0a9.2 — gates: new-bug provenance check — found_by + escaped_from required on newly created bugs (EGRP G10 / Q5 / FM-10) (status: open; priority: 1; age: 1d; blocked by: DDL-c0a9.12)
- DDL-4p4u — [design] fleet-owned token/config source for release publishing (status: open; priority: 2; age: 11d; blocked by: DDL-ahr5)
- DDL-8e1k — doctor: advisory ddl.repo.close-evidence — report default/vague close rate per repo (EGRP G10 baseline) (status: open; priority: 2; age: 1d; blocked by: DDL-c0a9.12, DDL-c0a9.22)
(15 more omitted)

## Next / ready

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 11d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 26d)
- DDL-76lm — Epic: make repo-status SSOT self-maintaining (session-mined frictions) (status: open; priority: 1; age: 15d)
- DDL-9kz — Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective) (status: open; priority: 1; age: 17d)
- DDL-arb — vampiro main CI red: openspec validate --all exits 1 in dogfood smoke (status: open; priority: 1; age: 59d)
(73 more omitted)

## Parked

none

### Needs re-triage

none

## Recent

- 428732e46dda2d410b1c660536a5056b19d7efc8 merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module (2026-12-12T00:55:17Z)
- 9ec8659860bfc1dc99377ebd33cde04987ed728c test(gates): span-scope close-evidence omission assert; pin fixture hooksPath (DDL-c0a9.12) (2026-12-12T00:52:53Z)
- a1fc9dd874884aba93d33ce32fcc5e3ebed61c94 fix(lint): clear clippy -D warnings debt across tests and src (DDL-9gso) (2026-12-12T00:47:52Z)
- 7e69f90e1aa87742591b6af40437d1f8fb0e94b5 merge: DDL-c0a9.12 wire close-evidence into managed pre-commit block (2026-12-12T00:42:25Z)
- 95aba2fa5f5854cad39bb2ce6214b5e93e21c521 merge: DDL-c0a9.13 wire commit-citation into managed commit-msg hook (2026-12-12T00:36:21Z)
(195 more omitted)

## Health + confidence

Health: **amber** — basis: signals — owner: charly — reason: orphan_commits: 23 commits in the 14-day window link no tracker id or open work-item path: 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks)); spec_change_without_bead: openspec changes link no tracker id: `add-e2e-probe-contract` changed 1 days ago, `add-fleet-bundle-distribution` changed 10 days ago, `add-fleet-consistency-gates` changed 13 days ago, `add-integration-contract-ssot` changed 1 days ago, `ddl-status-single-source-of-truth` changed 9 days ago
- signal: orphan commits — 23 commits in the 14-day window link no tracker id or open work-item path: 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks))
- signal: spec change without bead — openspec changes link no tracker id: `add-e2e-probe-contract` changed 1 days ago, `add-fleet-bundle-distribution` changed 10 days ago, `add-fleet-consistency-gates` changed 13 days ago, `add-integration-contract-ssot` changed 1 days ago, `ddl-status-single-source-of-truth` changed 9 days ago

## Sources & freshness

| source | status | observed_at | staleness | detail |
| --- | --- | --- | --- | --- |
| beads | present | 2026-12-12T00:48:00Z | fresh | none |
| git | present | 2026-12-12T00:55:17Z | fresh | none |
| openspec | present | 2026-12-11T21:28:40Z | fresh | none |
| whisper | present | 2026-12-11T20:12:43Z | fresh | none |
| curation | present | 2026-11-18T21:37:03Z | stale | none |

Curation: updated_at 2026-11-18T21:37:03Z; confirmed_at 2026-11-18T00:00:00Z.

Freshness: generated_at 2026-12-12T00:55:24Z; per-source observed_at and staleness are listed above.
