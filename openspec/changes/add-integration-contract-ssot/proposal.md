# Proposal: add-integration-contract-ssot

Related beads: DDL-bzdh · Survey: `.wai/projects/dulce-de-leche/research/2026-12-02-wild-contract-ssot.md`

## Why

The wire protocol between ddl and the 17 managed tools is today constrained only
by prose and runtime surprises: when a tool changes its CLI/envelope contract,
ddl discovers it at runtime in a user's repo (DDL-cxh: ah 0.12.3 init-contract
change broke the init cascade in a bare temp dir; 1 recorded in the trailing
60 days). Meanwhile the machinery to make wire contracts machine-checked is mostly
built: wild's slot/accretion contract model ships, 8/8 fleet releases publish
provenance.json (contract bundles piloted in wild and testaruda, rollout open),
and ddl's refusal-law bundle
consumer (`src/contract_bundle.rs`) is implemented and tested but wired to
nothing (`contract_sha256` is `None` everywhere).

## What Changes

- Each managed tool PUBLISHES an **integration contract** — a wild v1 contract
  document in its release bundle declaring its agent-facing surface as typed
  slots: commands (`behavior` facet), flags/args, JSON envelope shapes
  (`serialization` facet), config spans (`layout`), status feed + schema
  version, and managed blocks it owns (`environment`); removed surface recorded
  as tombstones. Authoring starts hand-written (validated by `wild v1` as a
  release gate); automated extraction (`cli-local-1` profile, seeded by wild's
  `experiments/cli_extract.py`) is follow-up, out of scope here.
- **HC1 — install binding**: `ddl install` verifies the bundle digest (existing
  refusal law, now wired) and records `contract_sha256` in `.ddl/lock.json`.
  A tool without a contract bundle installs with a **labeled** weaker status
  (`Contractless`), mirroring the DDL-9x4.11.1 checksum-channel precedent:
  charly-vibes origins are expected to publish contracts (labeled gaps until the
  fleet rollout completes — a hard-refuse flip is explicitly out of scope for
  this change); external origins (bd, openspec) are labeled, never silently
  trusted.
- **HC2 — upgrade accretion gate**: `ddl upgrade` runs `wild v1 accretes` of the
  candidate bundle vs the locked base against **ddl's demand record** (the
  slots ddl actually invokes and parses, declared per tool in ddl's repo under
  `contracts/demand/`). Verdict `Break` → refuse the upgrade with the wild
  report and a remediation hint; `Unknown` → labeled skip, never pass.
  Overridable once per upgrade via explicit flag, logged.
- **HC3 — registry-contract equivalence**: `tests/tool_registry_drift.rs` and a
  new doctor check (`ddl.repo.contract-fresh`) verify ddl's fleet contract
  snapshot (the SSOT, stored under `.ddl/contracts/` and refreshed by `ddl
  status --refresh`) against registry entries: names, feed command, block
  markers. The generated capability matrix keeps rendering from the registry —
  now verified against published contracts.
- Convergence rule: `.genesis/tools.toml` remains the artifact-contract
  DECLARATION surface (DDL-kw2o: "never a second manifest"); integration
  contracts make those declarations checked. `ddl gates consistency` (DDL-c7xq)
  consumes the same snapshot when it lands.
- **BREAKING**: `.ddl/lock.json` gains a `contract_sha256` field (additive,
  default null — old locks stay valid); `VerificationStatus` gains the
  `Contractless` variant (additive). Install/upgrade CLI surface unchanged.

Out of scope: no linking (the matrix DDL-lyj5 governs functionality; this
constrains the wire), no grammar absorption (design.md:21), no behavior-tier
verification (wild law execution — later program), no automated extraction
profile (wild openspec), no non-Rust auto-publishing (bd/openspec contracts are
hand-authored by the fleet or run `Contractless`). Apply order: this change
lands before `add-fleet-bundle-distribution` — both edit
`src/installer/install.rs`, and the HC1 wiring is the smaller diff.

## Capabilities

### New Capabilities
- `integration-contracts` — the contract publishing convention, the demand
  record, the fleet snapshot (SSOT), and the three enforcement constraints
  (HC1/HC2/HC3).

### Modified Capabilities
- `bootstrap` — install flow wires bundle digest verification and
  `contract_sha256` recording; `Contractless` labeled status for external
  origins.
- `version-management` — upgrade path gains the accretion gate with
  refuse/label/override semantics.
