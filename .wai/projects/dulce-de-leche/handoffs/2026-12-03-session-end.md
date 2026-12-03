---
date: 2026-12-03
project: dulce-de-leche
phase: research
---

# Session Handoff

## What Was Done

<!-- Summary of completed work -->

## Key Decisions

<!-- Decisions made and rationale -->

## Gotchas & Surprises

<!-- What behaved unexpectedly? Non-obvious requirements? Hidden dependencies? -->

## What Took Longer Than Expected

<!-- Steps that needed multiple attempts. Commands that failed before the right one. -->

## Open Questions

<!-- Unresolved questions -->

## Next Steps

<!-- Prioritized list of what to do next -->

## Context

### git_status

```
 M .whisper/branches/main/notes.md
?? .beads/hooks/pre-commit.old
?? .beads/hooks/pre-push.old
```

### open_issues

```
○ DDL-0p6t P1 [bug] [bug] ddl migrate: refuse (or warn+--force) when migration would change git-tracked paths
○ DDL-3et P1 Research: Hegel property-based testing plan (antithesis-research)
○ DDL-76lm P1 [epic] Epic: make repo-status SSOT self-maintaining (session-mined frictions)
○ DDL-7a7 P1 Implement Hegel property tests
○ DDL-9gso P1 [bug] [bug] gently: pre-push cargo-gate is RED on clippy deny-warnings debt already on main - it blocks EVERY push (incl. the beads export)
○ DDL-9kz P1 [epic] Fleet close-loop: make the session-close protocol visible to every harness (60-day session retrospective)
├── ○ DDL-9kz.5 P2 ddl fleet report: ship the session-telemetry pipeline (pi + omp + codex) as a ddl command
├── ○ DDL-9kz.8 P2 Fleet: resolve one canonical skill root for every harness (agents guess ~/.pi/agent/skills, real root is ~/.agents/skills)
├── ○ DDL-9kz.9 P2 wai CLI ergonomics (cross-repo: charly-vibes/wai) - split into 4 child tickets
│   ├── ○ DDL-9kz.9.1 P2 wai: fix 'wai feedback --from-last-error' (it must not resolve the error text as an artifact/filename)
│   ├── ○ DDL-9kz.9.2 P2 wai: infer the project from cwd instead of erroring 'Multiple projects found'
│   ├── ○ DDL-9kz.9.3 P2 wai: 'did you mean' suggestions for unknown flags
│   └── ○ DDL-9kz.9.4 P2 harness (omp): todo/task tool errors name the accepted forms (NOT a wai command - 'wai todo' does not exist)
└── ○ DDL-9kz.10 P2 DESIGN: choose how to reduce pi edit exact-match friction (8.2% of edit calls fail)
○ DDL-arb P1 vampiro main CI red: openspec validate --all exits 1 in dogfood smoke
○ DDL-c7xq P1 [epic] epic Fleet consistency: executable cross-artifact gates
├── ○ DDL-d27e P2 mirror catherine: kernel laws (identities, orders, pushforwards)
├── ○ DDL-h1hp P2 mirror genesis: artifact contracts + idempotence harness
├── ○ DDL-kw2o P2 Fleet consistency gates: artifact reachability (duplicate-producer, dangling-consumer)
├── ○ DDL-wdjt P2 Fleet consistency gates: command skeleton + regeneration check
└── ○ DDL-x8i7 P2 Fleet consistency gates: stale derivations (artifact must not predate its source)
○ DDL-cfd P1 docs: apply README front-door standard v0.4 (§5.1)
○ DDL-cfxh P1 [bug] [bug] gently: pre-commit specodelic/spk-lint gate is RED on a pre-existing spec Reference-Typing violation - it blocks EVERY commit, including the beads export
○ DDL-lyj5 P1 DESIGN: facade v2 scope — extend the status-SSOT decision to coordination (dispatch verbs, single block writer, memory routing, gate budget, planning links)
○ DDL-spmj P1 [bug] [bug] ah doctor version-drift: .espectacular/config.toml tool_version 0.12.3 vs binary 0.13.0
○ DDL-01q P2 [bug] Test flakes under parallel load: init/gates integration tests fail non-deterministically (test_init_json_output, gates_is_idempotent_on_rerun, test_init_yes_creates_ddl_dir each failed a different full `cargo test` run on 2026-10-16 during the v0.9.0 release; all pass in isolation). Likely shared-state or resource contention — a release test job rerun-risk. Diagnose and de-flake (serial_test or per-test temp isolation).
○ DDL-0kff P2 [bug] wai: ah-check RED on main (417 no-tests-declared) — blocks the DDL-44k adoption push
○ DDL-0m8n P2 [bug] fleet: pin-move protocols update ci.yml/guard scripts but miss versions.ddl.toml — 2 incidents today (wai, specodelic)
○ DDL-3av P2 [bug] Fleet-wide: release tarballs ship binaries without the exec bit — curl | tar xz && ./tool fails
○ DDL-4p4u P2 [design] fleet-owned token/config source for release publishing
○ DDL-4umk P2 feat(ddl): configs — config-span and managed-block aggregation over dot-ddl (F1 seam #4)
○ DDL-4uz0 P2 [bug] fleet: beads post-checkout import validates whole export file - legacy partial-metadata rows (missing lane/estimate_minutes) fail checkout after DDL-b4x0 arming; DDL-gw1 repaired, ~40 rows remain (DDL-9kz.3.x, DDL-9kz.1/.2/.3, DDL-q9b, DDL-0yp, DDL-cbp, DDL-el9, DDL-4jvz, DDL-852c, DDL-csx.* and more) - backfill metadata or relax import to warn on unchanged rows
○ DDL-5ykw P2 [task] gates: --mode echo + machine-readable why-passed line (gate-mode observability)
○ DDL-5z53 P2 [bug] [bug] ddl init: partial failure envelope is opaque — must name the failed operations
○ DDL-85p P2 Standard: testaruda-backed just test recipes across the DDL repos
○ DDL-8i5q P2 [task] ddl: self-upgrade path for ddl itself ('ddl upgrade ddl')
○ DDL-9kz.11.1 P2 docs: fleet-incidents entry - 'session-close protocol invisible to non-pi harnesses'
○ DDL-9kz.11.2 P2 docs: standardization.md section 10 - the session-close protocol must be repo-level (harness-agnostic)
○ DDL-9lj6 P2 [bug] incitaciones: sad-check RED on main (22 blocking) — blocks the DDL-44k adoption commit
○ DDL-9x4 P2 P1 epic: fleet provenance.json rollout — make fail-closed installs actually pass (DDL-yts/wof completion)
└── ○ DDL-9x4.11 P2 DESIGN: external-tool provenance gap — bd (gastownhall) cannot publish our provenance.json
○ DDL-ahr5 P2 [bug] [bug] release pipeline: fail loudly when publish secrets are absent; fleet-owned token plumbing
○ DDL-api P2 [epic] feat(pretender): index-accurate gate - scan the staged blob, not the worktree copy
├── ○ DDL-fjam P2 feat(pretender): read the staged blob instead of the working-tree copy
├── ○ DDL-qxji P2 design(pretender): decide the semantics for an index-accurate gate scan
└── ○ DDL-wstc P2 feat(pretender): CLI surface for index-accurate scanning
○ DDL-b4x0 P2 Arm beads ticket-schema validation in this dogfood repo's .beads/config.yaml
○ DDL-bku2 P2 [bug] dont: global core.hooksPath=~/.git-hooks overrides repo hooks — global pre-commit/pre-push framework hooks (end-of-file-fixer argv bug, lint) gate every commit
○ DDL-bzdh P2 DESIGN: integration-contract SSOT — wild v1 contracts as the publish/consume surface between tools and ddl (HC1 install-binding, HC2 upgrade-accretion gate, HC3 registry-contract equivalence)
○ DDL-fkmt P2 [task] ddl doctor: check installed-binary-vs-manifest-pin skew + 'ddl upgrade ddl' self-upgrade
○ DDL-gzak P2 gates: migrate src/gates/lefthook.rs onto genesis::git_hooks
○ DDL-je4i P2 retrofit requirement IDs to remaining 4 specs (bootstrap, cli-core, dot-ddl, version-management)
○ DDL-jtgl P2 [bug] [bug] ddl doctor --json: data shape is not a versioned contract — consumers break across minors
○ DDL-klt3 P2 feat(ddl): work — dispatch to wai pipeline/add/close (F1 seam #2)
○ DDL-mp9n P2 feat(ddl): apply add-fleet-bundle-distribution — manifest schema, builder, workflow flag
○ DDL-myf P2 Fleet sweep: migrate the nine legacy openspec repos (openspec update, project.md → config.yaml)
○ DDL-oc8n P2 openspec proposal: stable requirement IDs in specs (convention + guard + health-spec tracer)
○ DDL-op4r P2 [bug] [bug] ddl upgrade: download-rejected failure gives no channel or remediation hint
○ DDL-oww9 P2 doctor beads-block check scans AGENTS.md only — CLAUDE.md beads blocks (coffee/CLAUDE.md fixed blind, tambor CLAUDE-only) and *-wt-* worktree copies (specodelic-gre-wt still claims source-of-truth) are unverified; bd upstream block-writer still emits source-of-truth wording so legacy blocks regenerate with the contradiction
○ DDL-q3ci P2 feat(ddl): apply add-integration-contract-ssot Phase A — wire contract_bundle, Contractless label
○ DDL-rox7 P2 bd footgun: in no-db mode 'bd export' streams to stdout - ticket writes never reach the tracked issues.jsonl unless exported with -o
○ DDL-s6rz P2 [bug] whisper: armed pretender gate RED on repo-wide complexity debt — blocks the DDL-44k adoption commit
○ DDL-sis5 P2 feat(ddl): brief — dispatch verb forwarding to podras brief (F1 seam #1)
○ DDL-t5r P2 ddl: manage just as a DDL tool + doctor gate for the DDL-85p test-runner recipes
○ DDL-x1t1 P2 [task] ddl init --kind: kill setup ambiguity (new-tool / foreign-repo / ecosystem repo)
○ DDL-ylv7 P2 DESIGN: fleet-bundled distribution — ddl release carries pinned tool archives (one-download install) without linking; init prefers bundle, per-tool upgrade unchanged
○ DDL-0n4x P3 seam-request issue template for cross-tool extension needs
○ DDL-2i3k P3 hygiene(fleet): deduplicate bin-side module trees — wai, testaruda, pretender
○ DDL-59k P3 chore(wai): artifact hygiene - drop the duplicate RO5U review copy and add a cleanup-round research artifact
○ DDL-6gg P3 chore(wai): doctor warnings - missing tdd-ro5-gate omp rule and projects without .state
○ DDL-6gq P3 [bug] ddl init invokes a stale wai and re-injects a duplicate ah managed block
○ DDL-7ag P3 Replicate dont CI speedup pattern (rust-cache + cargo-binstall + nightly coverage) across charly-vibes repos
○ DDL-8uiv P3 hanging_child_with_descendants_killed_within_deadline_plus_one fails deterministically on workstation
○ DDL-avmq P3 [task] harness: session-search must exclude the session currently being written
○ DDL-bij8 P3 chore(wai): add the cleanup-round research artifact
○ DDL-eblg P3 hygiene(espectacular): extract lib target — src/lib.rs + pub API separation (matrix 02)
○ DDL-ertg P3 [bug] [bug] wai: unreadable (mojibake) error output on config parse failure
○ DDL-g0oh P3 [task] gates: pre-push remote assertion as a scope fence against wrong-repo pushes
○ DDL-g6an P3 [bug] ddl doctor outside a wired repo FAILs on manifest.json not found — needs not-ddl-managed mode
○ DDL-g6w P3 Adoption/UX reframe: reduce onboarding friction (setup-wizard entry point experiment)
○ DDL-jjox P3 upstream brief-drift HEAD-churn normalization to charly-vibes/podras
○ DDL-ljk2 P3 chore(wai): initialize the missing .state for the dulce-de-leche and security-remediation projects
○ DDL-ndn P3 [bug] dont release.yml crates.io publish fails on dirty-worktree check (11 uncommitted generated files)
○ DDL-p4dw P3 [task] ddl clean + doctor disk-usage check for the ecosystem's build/cache footprint
○ DDL-uf23 P3 feat(ddl): recall — dispatch to turu recall/append/resolve (F1 seam #3)
○ DDL-y4sb P3 [task] fi/model harness: first-class model-readiness status surface

--------------------------------------------------------------------------------
Total: 86 issues (86 open, 0 in progress)

Status: ○ open  ◐ in_progress  ● blocked  ✓ closed  ❄ deferred
Priority: P0–P4 (label only; not a status icon)

```


## Decision Matrix

- Problem: How should ddl obtain tool functionality — stay subprocess-only, link tool library
- Decision: not decided yet
- Matrix: .wai/projects/dulce-de-leche/designs/matrix/ (40/40 cells filled)
