# Project status brief

## Purpose / current state

dulce-de-leche (ddl) — orchestrator that installs, configures, and updates every charly-vibes tool

## Focus

none

## In flight

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 10d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 25d)
- DDL-44k — fleet: re-run ddl init --gates so every ddl-wired repo adopts the armed pre-commit gate (DDL-sl9) (status: in_progress; priority: 1; age: 16d)
- DDL-76lm — Epic: make repo-status SSOT self-maintaining (session-mined frictions) (status: open; priority: 1; age: 14d)
- DDL-7a7 — Implement Hegel property tests (status: open; priority: 1; age: 25d; blocked by: DDL-3et)
- DDL-9gso — [bug] gently: pre-push cargo-gate is RED on clippy deny-warnings debt already on main - it blocks EVERY push (incl. the beads export) (status: open; priority: 1; age: 16d)
- DDL-9kz — Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective) (status: open; priority: 1; age: 16d)
- DDL-arb — vampiro main CI red: openspec validate --all exits 1 in dogfood smoke (status: open; priority: 1; age: 58d)
- DDL-c0a9 — epic: EGRP enforcement gates: closure evidence, traceability, provenance, canaries, e2e probes (status: open; priority: 1; age: 0d)
- DDL-c0a9.1 — gates: commit-msg ticket-citation gate — non-exempt commits must cite an existing ticket (EGRP G10 / Q4 / FM-02) (status: in_progress; priority: 1; age: 0d)
- DDL-c0a9.12 — gates: wire close-evidence into the managed pre-commit block + GatesConfig + fleet compliance (slice 2 of DDL-myoo) (status: open; priority: 1; age: 0d; blocked by: DDL-myoo)
- DDL-c0a9.13 — gates: wire commit-citation as a managed commit-msg lefthook hook (slice 2 of commit-citation) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.1)
- DDL-c0a9.14 — gates: selftest fixtures for EGRP gates (close-evidence, citation, provenance) + "every managed gate has a fixture" compliance + weekly doctor (slice 2) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.1, DDL-c0a9.12, DDL-c0a9.13, DDL-c0a9.2, DDL-c0a9.22, DDL-c0a9.4, DDL-myoo)
- DDL-c0a9.2 — gates: new-bug provenance check — found_by + escaped_from required on newly created bugs (EGRP G10 / Q5 / FM-10) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.12, DDL-myoo)
- DDL-c0a9.21 — gates: stamp bd-native validation.on-close: error into the beads validation span + additive migration for existing spans (EGRP G10 / FM-01) (status: in_progress; priority: 1; age: 0d)
(101 more omitted)

## Blocked / waiting

- DDL-7a7 — Implement Hegel property tests (status: open; priority: 1; age: 25d; blocked by: DDL-3et)
- DDL-c0a9.12 — gates: wire close-evidence into the managed pre-commit block + GatesConfig + fleet compliance (slice 2 of DDL-myoo) (status: open; priority: 1; age: 0d; blocked by: DDL-myoo)
- DDL-c0a9.13 — gates: wire commit-citation as a managed commit-msg lefthook hook (slice 2 of commit-citation) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.1)
- DDL-c0a9.14 — gates: selftest fixtures for EGRP gates (close-evidence, citation, provenance) + "every managed gate has a fixture" compliance + weekly doctor (slice 2) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.1, DDL-c0a9.12, DDL-c0a9.13, DDL-c0a9.2, DDL-c0a9.22, DDL-c0a9.4, DDL-myoo)
- DDL-c0a9.2 — gates: new-bug provenance check — found_by + escaped_from required on newly created bugs (EGRP G10 / Q5 / FM-10) (status: open; priority: 1; age: 0d; blocked by: DDL-c0a9.12, DDL-myoo)
(23 more omitted)

## Next / ready

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 10d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 25d)
- DDL-76lm — Epic: make repo-status SSOT self-maintaining (session-mined frictions) (status: open; priority: 1; age: 14d)
- DDL-9gso — [bug] gently: pre-push cargo-gate is RED on clippy deny-warnings debt already on main - it blocks EVERY push (incl. the beads export) (status: open; priority: 1; age: 16d)
- DDL-9kz — Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective) (status: open; priority: 1; age: 16d)
(74 more omitted)

## Parked

none

### Needs re-triage

none

## Recent

- be561d0dee2650947f3ba86798bc8bee7f14f1a7 merge: DDL-tloe gates --help examples + derived ALL_COMMANDS check (2026-12-11T21:23:22Z)
- 390e3b456036b385cda20a08587dd5179c70a336 fix(test): import CommandFactory for derived ALL_COMMANDS check (DDL-tloe) (2026-12-11T21:01:36Z)
- f11b852ff4be6bc7d7af3476031212e9569210e2 fix(cli): gates --help examples + derived ALL_COMMANDS check (DDL-tloe) (2026-12-11T20:34:09Z)
- 84f8efc3a6395506479222b812550d489111f152 feat(gates): add Examples to gates --help and lock ALL_COMMANDS to derived subcommands (DDL-tloe) (2026-12-11T20:34:06Z)
- 79d5f0e7489d3ec7539c99e74f6d34e82d657dc0 beads: claim wave-1 EGRP tickets + refresh BRIEF render (DDL-c0a9) (2026-12-11T20:28:58Z)
(195 more omitted)

## Health + confidence

Health: **amber** — basis: signals — owner: charly — reason: orphan_commits: 39 commits in the 14-day window link no tracker id or open work-item path: 02c4ed06c7413d7d728c38e169f247301510851e (openspec: apply Rule-of-5 fixes to ddl-status-single-source-of-truth (staleness semantics, paths, meter)); 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 322f5cf1748e74ce591748d32e8cf2e216d78fb9 (chore(wai): session close handoff 2026-11-27); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 433be43606f47a1b280c020629da0b8601d6ccfc (Merge pull request #112 from charly-vibes/chore/hooks-recipe); 459dbfa31d47a2c35b5277a30ca475d2962888a7 (beads: grounding round 2026-11-27 — close 7 stale tickets, reprioritize 8, close retro-corrections epic); 62b9e70f4e7b768ddf4a533ed98a7e4c2ba5cc24 (chore(record): capture scheduled snapshot); 671f2003bfc4770a9bae4092a58c7e526689bd66 (fix(status): suggest ddl init when no manifest manages this checkout; cargo fmt); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 71189dfcecab9fa502aa6011788914122ac9cfe3 (whisper: record 2026-11-25 session handoff (main notes)); 7f6388883b4db3a195eb64d305ffb91e47264e11 (refactor(git): batched tracked/ignored queries onto genesis::git 0.14 (genesis-tpf.7, genesis-jxg.2)); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 8578dad656e7a74ec69b3b446029045a2763df37 (Merge pull request #113 from charly-vibes/chore/self-wire-gates); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); a1d14811c849bbad3c718805e7c46d1a95d12b27 (openspec: ddl-status-single-source-of-truth change (ddl owns repo-status SSOT, obtains feeds); research fixes from Ro5 review); ad0f861497478fbecfb22423b2f63d52f37b92f5 (beads: file local-env upgrade_command timing test failure); af3dd4cb0613be9d3b5e51ff7a05877200c1915f (feat(doctor): hooks-path/just-ci/readme-frontdoor checks, session-protocol block, --strict gate, beads gitignore negation (#114)); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); bcfe98d2f9dff83e6ce4bfe27fa6785999e203cb (wai: session-end handoff — v0.11.0 release close loop); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d218a728a9fab239af14c145d327330dff05b954 (chore(podras): regenerate brief after grounding round); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); d9e5a08717e01d477cbf72889e5e0147c633bf15 (chore(deps): clear the RustSec advisories blocking the 0.11.0 release (#120)); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f8eaff745b37c8691ad9adb28212b0621e5fcf89 (whisper: record 2026-11-27 remediation-round-2 session handoff); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks)); fef3837bb94b2cfbe3be2cc85cdbb7744bbbbfaf (release: 0.11.0 — repo-status SSOT, born doctor-clean gated repos (#119)); spec_change_without_bead: openspec changes link no tracker id: `add-fleet-bundle-distribution` changed 9 days ago, `add-fleet-consistency-gates` changed 12 days ago, `add-integration-contract-ssot` changed 0 days ago, `ddl-status-single-source-of-truth` changed 8 days ago
- signal: orphan commits — 39 commits in the 14-day window link no tracker id or open work-item path: 02c4ed06c7413d7d728c38e169f247301510851e (openspec: apply Rule-of-5 fixes to ddl-status-single-source-of-truth (staleness semantics, paths, meter)); 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 322f5cf1748e74ce591748d32e8cf2e216d78fb9 (chore(wai): session close handoff 2026-11-27); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 433be43606f47a1b280c020629da0b8601d6ccfc (Merge pull request #112 from charly-vibes/chore/hooks-recipe); 459dbfa31d47a2c35b5277a30ca475d2962888a7 (beads: grounding round 2026-11-27 — close 7 stale tickets, reprioritize 8, close retro-corrections epic); 62b9e70f4e7b768ddf4a533ed98a7e4c2ba5cc24 (chore(record): capture scheduled snapshot); 671f2003bfc4770a9bae4092a58c7e526689bd66 (fix(status): suggest ddl init when no manifest manages this checkout; cargo fmt); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 71189dfcecab9fa502aa6011788914122ac9cfe3 (whisper: record 2026-11-25 session handoff (main notes)); 7f6388883b4db3a195eb64d305ffb91e47264e11 (refactor(git): batched tracked/ignored queries onto genesis::git 0.14 (genesis-tpf.7, genesis-jxg.2)); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 8578dad656e7a74ec69b3b446029045a2763df37 (Merge pull request #113 from charly-vibes/chore/self-wire-gates); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 8fbca3a5f0e0d6da38cf62c7f1aa3ac719ab79e4 (whisper/wai: session 2026-11-29 knowledge routing + wai close handoff); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); a1d14811c849bbad3c718805e7c46d1a95d12b27 (openspec: ddl-status-single-source-of-truth change (ddl owns repo-status SSOT, obtains feeds); research fixes from Ro5 review); ad0f861497478fbecfb22423b2f63d52f37b92f5 (beads: file local-env upgrade_command timing test failure); af3dd4cb0613be9d3b5e51ff7a05877200c1915f (feat(doctor): hooks-path/just-ci/readme-frontdoor checks, session-protocol block, --strict gate, beads gitignore negation (#114)); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); bcfe98d2f9dff83e6ce4bfe27fa6785999e203cb (wai: session-end handoff — v0.11.0 release close loop); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); d218a728a9fab239af14c145d327330dff05b954 (chore(podras): regenerate brief after grounding round); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); d9e5a08717e01d477cbf72889e5e0147c633bf15 (chore(deps): clear the RustSec advisories blocking the 0.11.0 release (#120)); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); df7e8af174f963062c6e186fb59c69b7689fc6d7 (chore(record): capture scheduled snapshot); f8eaff745b37c8691ad9adb28212b0621e5fcf89 (whisper: record 2026-11-27 remediation-round-2 session handoff); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks)); fef3837bb94b2cfbe3be2cc85cdbb7744bbbbfaf (release: 0.11.0 — repo-status SSOT, born doctor-clean gated repos (#119))
- signal: spec change without bead — openspec changes link no tracker id: `add-fleet-bundle-distribution` changed 9 days ago, `add-fleet-consistency-gates` changed 12 days ago, `add-integration-contract-ssot` changed 0 days ago, `ddl-status-single-source-of-truth` changed 8 days ago

## Sources & freshness

| source | status | observed_at | staleness | detail |
| --- | --- | --- | --- | --- |
| beads | present | 2026-12-11T20:21:25Z | fresh | none |
| git | present | 2026-12-11T21:23:22Z | fresh | none |
| openspec | present | 2026-12-11T19:21:52Z | fresh | none |
| whisper | present | 2026-12-11T20:12:43Z | fresh | none |
| curation | present | 2026-11-18T21:37:03Z | stale | none |

Curation: updated_at 2026-11-18T21:37:03Z; confirmed_at 2026-11-18T00:00:00Z.

Freshness: generated_at 2026-12-11T21:23:45Z; per-source observed_at and staleness are listed above.
