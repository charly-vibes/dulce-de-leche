# Project status brief

## Purpose / current state

dulce-de-leche (ddl) — orchestrator that installs, configures, and updates every charly-vibes tool

## Focus

none

## In flight

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 13d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 28d)
- DDL-5e98 — epic: per-repo tool environments, progressive agent docs, tool state under .ddl/ (status: open; priority: 1; age: 0d)
- DDL-5e98.1 — openspec add-tool-environments: per-repo lock, shared store, shims, dev override (status: open; priority: 1; age: 0d)
- DDL-5e98.1.16 — ddl upgrade moves the nearest environment to the fleet pins (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.1.8)
- DDL-5e98.1.18 — Shims lead PATH in every shell and doctor fails on shadowing (status: in_progress; priority: 1; age: 0d)
- DDL-5e98.1.19 — Shims refuse newer lock schemas and resolve within 5 ms (status: in_progress; priority: 1; age: 0d)
- DDL-5e98.1.5 — Shims and the tool store work on Windows (status: in_progress; priority: 1; age: 0d)
- DDL-5e98.1.6 — Tool repository runs its own HEAD through a dev override (status: in_progress; priority: 1; age: 0d)
- DDL-5e98.1.8 — ddl install changes only the nearest environment (status: in_progress; priority: 1; age: 0d)
- DDL-5e98.1.9 — Canary upgrades are declared divergences that doctor understands (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.1.16)
- DDL-5e98.2 — openspec add-progressive-agent-docs: one root block, per-tool guides, CLAUDE.md import (status: open; priority: 1; age: 0d)
- DDL-5e98.3 — openspec relocate-tool-state-into-dot-ddl: native relocation, .ddl/.gitignore, git-mv migrate (status: open; priority: 1; age: 0d)
- DDL-5e98.3.10 — ddl migrate no longer creates symlinks and --undo restores phase-1 links (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.3.4)
- DDL-5e98.3.11 — Session-close ritual names relocated tracker paths without git add -f (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.3.4)
(97 more omitted)

## Blocked / waiting

- DDL-5e98.1.16 — ddl upgrade moves the nearest environment to the fleet pins (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.1.8)
- DDL-5e98.1.9 — Canary upgrades are declared divergences that doctor understands (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.1.16)
- DDL-5e98.3.10 — ddl migrate no longer creates symlinks and --undo restores phase-1 links (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.3.4)
- DDL-5e98.3.11 — Session-close ritual names relocated tracker paths without git add -f (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.3.4)
- DDL-5e98.3.5 — Other clones finish relocation with ddl migrate --local (status: in_progress; priority: 1; age: 0d; blocked by: DDL-5e98.3.9)
(14 more omitted)

## Next / ready

- DDL-0p6t — [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths (status: open; priority: 1; age: 13d)
- DDL-3et — Research: Hegel property-based testing plan (antithesis-research) (status: open; priority: 1; age: 28d)
- DDL-5e98 — epic: per-repo tool environments, progressive agent docs, tool state under .ddl/ (status: open; priority: 1; age: 0d)
- DDL-5e98.1 — openspec add-tool-environments: per-repo lock, shared store, shims, dev override (status: open; priority: 1; age: 0d)
- DDL-5e98.2 — openspec add-progressive-agent-docs: one root block, per-tool guides, CLAUDE.md import (status: open; priority: 1; age: 0d)
(79 more omitted)

## Parked

none

### Needs re-triage

none

## Recent

- 0931b8ee320582289a976c4ce1fdfa642aa7b352 feat(wave-6): dev override + PATH-lead shims + schema guard/bench, windows shims, install/upgrade/diverge chains, migrate relocation (2026-12-14T19:41:49Z)
- 83be67bac16b7930ba034a76f56734b06528c29c beads: wave-5 closure — 7 tickets closed with evidence, DDL-5e98 at 17/38 children (2026-12-14T18:19:21Z)
- b1ed48082ce7e368d1830077d524d64c6df589a8 feat(wave-5): resolver ddl + global env + shim env injection, doctor env + instrumentation, CLAUDE.md import, CI locked sync (2026-12-14T18:16:22Z)
- cff3f6b7d8392bac9a968131699c5d276f938fe9 feat(wave-4): shim resolver, store gc, agents sync re-homing, doctor root-clean, repo dogfood (2026-12-14T17:27:34Z)
- dd314a33739f1ff4cf50bc12dccd65eb3cb7455f feat(wave-3): shared verified tool store, always-on lines, relocation registry data (2026-12-14T16:43:05Z)
(195 more omitted)

## Health + confidence

Health: **amber** — basis: signals — owner: charly — reason: orphan_commits: 31 commits in the 14-day window link no tracker id or open work-item path: 0931b8ee320582289a976c4ce1fdfa642aa7b352 (feat(wave-6): dev override + PATH-lead shims + schema guard/bench, windows shims, install/upgrade/diverge chains, migrate relocation); 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 1f66b85b0c214dd702ec567987f3e49b5c440cf1 (feat(wave-2): deterministic tools.lock, fleet pins chain, per-tool agent guides + index); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 505a2fb0f094d3c3122b6822330bbaf00935f3c0 (merge: align surface probe tests with merged CLI surface semantics); 556d53a1ce31ed0e64b2d3b9b2d0fc8332437d22 (merge: origin/main scheduled record snapshot (docs/public, kaya ledger)); 67f6cc00effc4093532c3273e7baf56c055adadd (beads: wave-3 export + brief refresh); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 7d71e95866884afb633e393a3f2c529755926955 (merge: harden close-evidence fixtures against host hook chain); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b1ed48082ce7e368d1830077d524d64c6df589a8 (feat(wave-5): resolver ddl + global env + shim env injection, doctor env + instrumentation, CLAUDE.md import, CI locked sync); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); cff3f6b7d8392bac9a968131699c5d276f938fe9 (feat(wave-4): shim resolver, store gc, agents sync re-homing, doctor root-clean, repo dogfood); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); db673e021c4d5f65f625990d965ead845a5b63f7 (chore(record): capture scheduled snapshot); dd314a33739f1ff4cf50bc12dccd65eb3cb7455f (feat(wave-3): shared verified tool store, always-on lines, relocation registry data); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks)); spec_change_without_bead: openspec changes link no tracker id: `add-e2e-probe-contract` changed 0 days ago, `add-fleet-bundle-distribution` changed 0 days ago, `add-fleet-consistency-gates` changed 0 days ago, `add-integration-contract-ssot` changed 0 days ago, `add-progressive-agent-docs` changed 0 days ago, `add-setup-wizard-onboarding` changed 0 days ago, `add-tool-environments` changed 0 days ago, `ddl-status-single-source-of-truth` changed 0 days ago, `relocate-tool-state-into-dot-ddl` changed 0 days ago
- signal: orphan commits — 31 commits in the 14-day window link no tracker id or open work-item path: 0931b8ee320582289a976c4ce1fdfa642aa7b352 (feat(wave-6): dev override + PATH-lead shims + schema guard/bench, windows shims, install/upgrade/diverge chains, migrate relocation); 163429352061465b55f49e9c1651e1a8ccf999ef (chore(record): capture scheduled snapshot); 196dd56d6431745cf381e5432d9ed5f0795e520d (chore(release): v0.12.0 — contract bundles attached to GitHub releases (bd wild-twd); self-pin + changelog dated); 1ddebfbe4bfc868159052e61aac144a315cbac10 (chore(record): capture scheduled snapshot); 1dfcf322b657752b2ceadf94b02953c7cdcfa13a (docs: zapar plan-maestro adoption provenance + registry (ALIGN-001 pointer for ticket bodies)); 1f66b85b0c214dd702ec567987f3e49b5c440cf1 (feat(wave-2): deterministic tools.lock, fleet pins chain, per-tool agent guides + index); 20a37b226ab745ba1bae777c94026c582542c531 (beads: file EGRP v0.3 implementation tickets (epic + children, phase-ordered)); 22a5291e863f25884ffc8d456b25fbbc1e1faaa6 (wai: session-end handoff 2026-12-01 (zapar-plan adoption + issue-review remediation)); 2d1f4364253d51278a418852927af246834e347e (gates: stamp beads ticket-schema validation; doctor check ddl.repo.beads-validation); 2e72510055751399ac1f1df503806b231bfb707a (chore(record): file facade implementation tickets (8) — brief/work/recall/configs dispatch, contract-ssot Phase A, fleet bundle, bin+lib hygiene); 3a8ac2e56075398773c6d2caf44c20d1ae2d8fdb (Merge pull request #129 from charly-vibes/feat/contract-ssot-phase-a); 428732e46dda2d410b1c660536a5056b19d7efc8 (merge: fix wave-2 close-evidence test fixtures + restore untracked e2e_validation module); 505a2fb0f094d3c3122b6822330bbaf00935f3c0 (merge: align surface probe tests with merged CLI surface semantics); 556d53a1ce31ed0e64b2d3b9b2d0fc8332437d22 (merge: origin/main scheduled record snapshot (docs/public, kaya ledger)); 67f6cc00effc4093532c3273e7baf56c055adadd (beads: wave-3 export + brief refresh); 6c74c99a63e2226d5e6f2934bc610d812f0a754d (feat(release): attach the contract bundle to ddl releases (bd wild-twd) (#122)); 6d14deedb9290430fb28a26cd31cf9be02849526 (beads: apply the 2026-12-01 issue-review remediation round on the 11 session-mined tickets); 6f44cd13cba2069e8b15d1086bb6392cf462b36f (research: session friction modes for ddl + ecosystem (pi/omp/codex mining) — artifact + 11 session-mined tickets); 7d71e95866884afb633e393a3f2c529755926955 (merge: harden close-evidence fixtures against host hook chain); 84d241d895576805899ce0414e6e35b54de47775 (gates: never duplicate a foreign validation: key; CRLF-safe detect; per-finding doctor fixes); 87cf4b7776e52eddc5d7fb9ff6c3ee676f4d4813 (facade program: telemetry, decision matrix, integration-contract + fleet-bundle proposals (#125)); 91a4c5bba770ce9b06b506a903f25bf0269b632c (chore(record): capture scheduled snapshot); b1ed48082ce7e368d1830077d524d64c6df589a8 (feat(wave-5): resolver ddl + global env + shim env injection, doctor env + instrumentation, CLAUDE.md import, CI locked sync); b31fbc5918b5e3c2e46053cb9e1b28caec01aa48 (beads: EGRP tickets — files metadata as JSON lists, issue-review source prompt, release+reinstall ticket); cf14391b77c8303f501f9eefc8786c4d5c368490 (beads: file the pin-move-misses-versions.ddl.toml fleet class (wai + specodelic incidents today; s4 matrix caught both)); cff3f6b7d8392bac9a968131699c5d276f938fe9 (feat(wave-4): shim resolver, store gc, agents sync re-homing, doctor root-clean, repo dogfood); d464607b7a840afe88858b8e2199534f9ebc7924 (whisper: session close routing — brief-drift new-tickets trigger (repo), zapar-adoption handoff (branch main)); db673e021c4d5f65f625990d965ead845a5b63f7 (chore(record): capture scheduled snapshot); dd314a33739f1ff4cf50bc12dccd65eb3cb7455f (feat(wave-3): shared verified tool store, always-on lines, relocation registry data); de742c8037150fb3518c1523b0b28f7ca55dbab7 (beads: issue-review PASS 0 remediation on the 11 session-mined tickets (metadata.files, estimates, base_commit, lane/complexity tags)); f9473e2a5422e04b57de3ff18d04d28b9b11ed8a (beads: apply issue-review fixes to EGRP tickets (splits ≤120m, deps, red gates, files, base_commit, x-repo blocks))
- signal: spec change without bead — openspec changes link no tracker id: `add-e2e-probe-contract` changed 0 days ago, `add-fleet-bundle-distribution` changed 0 days ago, `add-fleet-consistency-gates` changed 0 days ago, `add-integration-contract-ssot` changed 0 days ago, `add-progressive-agent-docs` changed 0 days ago, `add-setup-wizard-onboarding` changed 0 days ago, `add-tool-environments` changed 0 days ago, `ddl-status-single-source-of-truth` changed 0 days ago, `relocate-tool-state-into-dot-ddl` changed 0 days ago

## Sources & freshness

| source | status | observed_at | staleness | detail |
| --- | --- | --- | --- | --- |
| beads | present | 2026-12-14T19:41:58Z | fresh | none |
| git | present | 2026-12-14T19:41:49Z | fresh | none |
| openspec | present | 2026-12-14T19:14:53Z | fresh | none |
| whisper | present | 2026-12-14T15:36:24Z | fresh | none |
| curation | present | 2026-11-18T21:37:03Z | stale | none |

Curation: updated_at 2026-11-18T21:37:03Z; confirmed_at 2026-11-18T00:00:00Z.

Freshness: generated_at 2026-12-14T19:42:40Z; per-source observed_at and staleness are listed above.
