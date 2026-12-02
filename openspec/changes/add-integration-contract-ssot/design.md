# Design: add-integration-contract-ssot

## Context

Everything consumes existing pieces: wild v0.2.1 (`wild v1` validates/compares
hand-authored v1 contracts today; `../wild/src/v1.rs`), the fleet bundle convention
(8 repos publish provenance + bundles; testaruda is the pilot), ddl's
implemented-but-unwired `src/contract_bundle.rs` (refusal law + base cache,
tested in `tests/contract_bundle.rs`), the demand concept proven by wild's
`experiments/cli_extract.py` (specodelic 197→218 CLI slots across releases,
accretions verified). Registry drift machinery exists (`tests/tool_registry_drift.rs`,
9 tests) — HC3 extends it.

Constraints honored: subprocess doctrine untouched (this constrains the wire,
not the caller — design.md:21/47, AGENTS.md:174); `.genesis/tools.toml` stays
the artifact-contract declaration (DDL-kw2o "never a second manifest");
per-tool release cycles untouched (publishing a contract is a release-asset
convention, not a coordinated change).

## Goals / Non-Goals

- Goal: wire-contract drift becomes visible at upgrade time (kills the DDL-cxh
  runtime-surprise class) and install binds artifacts to declared surface.
- Non-Goal: behavior verification (wild law tiers — later), automated
  extraction (`cli-local-1` — wild openspec), non-Rust auto-publishing,
  linking, launching.

## Decisions

### D1 — Hand-authored contracts first, validated in CI
Each pilot tool (testaruda, ddl) carries `openspec-contract.json`… rather
`contract.integration.v1.json` authored by hand, validated by `wild v1` as a
release-gate step in the existing bundle job. Rationale: works today, zero
extractor work; the automated profile (D6) replaces authoring later without
format change.

### D2 — Slot encoding (the mapping)
`cmd:<path>` (behavior), `flag:<path>:--flag` with value/default slots
(behavior), `json:<cmd>.<keypath>` records (serialization; envelope `data`
open-by-default — closing requires documented `closed_reason`), 
`config:<tool>.<key>` (layout), `feed:<tool>` + `schema_version` (serialization),
`block:<marker>` (environment). Tombstones for removed commands/flags. This
mapping is the contract between this spec and wild's IR; it is data, not code.

### D3 — Demand record is ddl-side data, embedded like the pins
`contracts/demand/<tool>.json` in ddl's repo: demanded slots per tool (what
ddl's installer/init/status/refresh actually invoke and parse — e.g. for
openspec: `cmd:init`, `cmd:list`, `json:list.changes[].id`). Embedded into the
binary next to `FLEET_VERSIONS_PIN` (`src/manifest.rs` pattern) so the upgrade
gate works offline. Demand changes are ddl-owned and reviewed like code.

### D4 — Snapshot = derived cache, not authority
`.ddl/contracts/` (per tool, canonical v1 JSON) is refreshed from release
bundles by `ddl status --refresh`. The SSOT chain is: tool's release bundle
(author) → ddl's snapshot (cache) → drift tests (consumer). Snapshot staleness
is a warn-level doctor finding (`ddl.repo.contract-fresh`), never a silent
pass — mirrors the brief-drift discipline. Upgrade-gate base resolution: the
locked `contract_sha256` selects the snapshot document whose recomputed digest
matches; absent or mismatched → labeled `contract-unknown` skip with a `ddl
status --refresh` remediation hint — the gate never fabricates a base.

### D5 — Verdict mapping (honest, fail-closed where cheap)
- `Break` on a demanded slot → refuse (HC2), exit unchanged (1) with remediation
  ("pin `<old-version>` via versions.ddl.toml or override with `--force-contract`").
- `Unknown` → proceed, labeled `contract-unknown` in output + lock. Never pass.
- No contract at all → `Contractless` (HC1), labeled for every origin in this
  change; a hard-refuse flip for charly-vibes origins is gated on fleet rollout
  completion and out of scope here (DDL-9x4.11.1 symmetry for externals).
- Override flag: explicit, per-invocation, logged in lock with the verdict
  summary (audit trail).

### D6 — Automation later, same format
`cli-local-1` extraction (wild openspec; seeded by `cli_extract.py`) drafts
contracts from `--help`/envelope crawling; hand-authored files remain the
semantic authority (meanings, laws, closures). Demand extraction from ddl source
is a follow-up ddl-side task.

## Risks / Trade-offs

- Unknown-heavy verdicts early (wild honesty ceiling, 0/4 held-out) — accepted:
  labeled skip is strictly more information than today's silent drift.
- Shape ≠ behavior: HC2 catches surface breaks only; behavior flips (3/7 in the
  specodelic pilot) need wild law tiers — explicitly deferred.
- Fleet authoring burden: 15 Rust tools + 2 externals hand-authoring contracts;
  mitigated by piloting 2, templating, and D6 automation later.
- `contract_sha256` in lock: additive field, old locks read as null (no
  migration).

## Migration Plan

1. Phase A (this change, no external deps): wire `contract_bundle.rs` into
   install → `contract_sha256` recorded; `Contractless` label.
2. Phase B (same change): demand records for 2 pilots + snapshot + drift tests +
   doctor check; upgrade gate behind an opt-in flag.
3. Phase C (fleet): pilot authors publish contracts; opt-in flag flips to
   refuse-by-default for tools WITH contracts; `Contractless` remains for the
   rest.

## Open Questions

- Should HC2 apply to `ddl init` (fresh installs always latest-pin) or upgrades
  only? (Default: upgrades only — init has no base contract to accrete from;
  revisit when install binds pins.)
