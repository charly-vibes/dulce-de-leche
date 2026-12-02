# wild-backed contract SSOT — hard constraints for publish/consume integration

> **TL;DR:** The ask — "hard constraints on the code, wild for publish/consume, ddl
> as SSOT owner, ready for more tools" — maps onto machinery that is mostly already
> built but not connected. wild's contract model (typed slots, three-valued
> accretion verdicts, digest-bound release bundles) is shipped and fleet-published
> (8/8 repos emit provenance.json + contract bundles in release CI); ddl's
> refusal-law bundle consumer is implemented and tested but **wired to nothing** —
> `.ddl/lock.json` `contract_sha256` is `None` everywhere. The CLI-surface contract
> prototype (commands/flags/JSON keypaths as slots) exists in wild's experiments
> and verified real accretions across specodelic releases. What's missing is a
> designed **tool-integration contract** (commands, envelope shapes, config spans,
> feeds as v1 slots), the ddl demand record, and the wiring. This is the missing
> hard-constraint layer for the *wire protocol* — it directly mitigates the
> status-quo RED in the DDL-lyj5 matrix (contract-drift-visibility) **without
> linking**, so it composes with whatever the owner decides there. Phased plan
> below; phases B/C need openspec proposals (install/manifest protocol rule).

**Date:** 2026-12-02 · **Question:** how should tools publish integration contracts
and ddl consume them as SSOT, with fail-closed hard constraints, at fleet scale?
**Method:** two read-only surveys — wild's model (repo survey, facts vs inference
separated) and ddl's existing contract/provenance machinery (inventory); no prior
art found (`wai search` empty for wild-contract-publish-consume).

## 1. What exists today (facts)

### wild (v0.2.1, experimental, `wild-vibes`)
- Contract = named slots with polarity (`out`/`in`), one of 8 facets (`api, abi,
  layout, serialization, behavior, dialect, environment, license`), recursive
  types, required/default, tombstones, laws, relations, sunsets
  (`docs/wild-formats-v1.md:27-61`). Identity = hash of canonical form, never
  edited.
- Verdicts are three-valued (`Holds / Breaks / Unknown` — unknown never becomes a
  break); accretion rule: B provides ≥ A's outputs, requires ≤ A's inputs —
  verdicts chain transitively (`docs/wild-manual.md:29-57`).
- Shipped commands: `extract` (one profile: `rust-cargo-local-1`), `check`
  (consumer-demand-scoped, sandboxed law execution), `v1` (canonical read +
  **`v1 accretes` — validates and compares ANY two hand-authored v1 contract
  documents today**, no source needed), `update plan`, `bump`, `feedback`.
  (`publish/resolve/certify/verify` are designed-only, `docs/wild-manual.md:216-228`.)
- Publish convention: release CI extracts over a digest-committed checkout →
  `contract.json` + digest-bound `manifest.toml` (`tool, version, commit,
  contract_sha256, …`) attached to the release; honest-refuse exit 1 attaches
  the incomplete bundle, error exit 2 fails the release (`make-contract-bundle.sh:37-79`).
- **CLI-contract proof of concept**: `experiments/cli_extract.py` models
  `cmd:<path>`, `flag:<path>:--flag` (+values/defaults/aliases), and
  `json:<cmd>.<keypath>` shape slots; specodelic v0.2.0→v0.4.0 = 197→218 CLI
  slots, 438 identical JSON keypath slots, both transitions verified accretions —
  but behavior flipped in 3/7 command/corpus pairs despite identical shapes
  (`experiments/RESULTS.md:31-45`). Prototype only — not a shipped profile.
- Known honesty ceiling: held-out eval scored 0/4 coverage, 4 Unknown —
  conservative refusal rather than invented completeness (`experiments/RESULTS.md:55-57`).

### ddl (0.12.0) — three working verification layers + one specced
1. **Install-time fail-closed** (runs before any mutation): checksum policy
   (DDL-yts — missing ≠ authorized, mismatch never bypassed), publisher identity
   (DDL-wof provenance.json: repo/workflow/tag/artifact digests), origin-scoped
   channels (DDL-9x4.11.1 — charly-vibes origins demand full provenance; external
   origins like bd get labeled `ChecksumsVerified` weaker channel — owner decision
   2026-10-21), download budget, extraction safety, child sandbox, tag-pinned URLs
   (`src/installer/provenance.rs`, `download.rs`, `staging.rs`, `child.rs`).
2. **Publish-time emission** in release CI (ddl is reference impl, ported to 8
   fleet repos, DDL-9x4.2–.9): archives + checksums.txt + **wild contract bundle**
   (release.yml:236-247) + provenance.json hashing every artifact.
3. **Drift gates**: 9 registry-drift tests (`tests/tool_registry_drift.rs`),
   fleet conformance, brief drift, gate suite (`lefthook.yml`).
4. **Specced, unimplemented**: c7xq cross-artifact gates — `.genesis/tools.toml`
   already declares 6 tools' artifact producers/consumers (kw2o's rule: read it
   "via the ArtifactContract surface — never a second manifest");
   `src/gates/consistency.rs` does not exist yet.

### The unwired middle
- `src/contract_bundle.rs` (255 lines): bundle digest refusal law + base-contract
  cache, fully tested (`tests/contract_bundle.rs`: digest mismatch, commit
  mismatch, empty/partial/extra/malformed, cache round-trip) — **not called from
  any command**; `InstallLock.contract_sha256` recorded as `None` everywhere
  (shadow `wild check` in upgrade also landed-in-principle, tracked wild-xgd).

## 2. The scaling cost this addresses

Adding one tool today ≈ **38 concrete artifacts** (26 in the tool repo incl. 6
release assets + 3 release.yml steps; **12 in ddl**, 9 of them registry-side:
MANAGED_TOOLS entry, EMBEDDED_COMPATIBILITY, config mapping, README block,
capability matrix, ecosystem map, troubleshooting mention, category census,
maturity map — held together by `tool_registry_drift.rs`). The drift tests check
*consistency*, not *identity*: nothing binds a tool's install artifact to its
declared surface. That is the gap contracts close — and the 9-edit fan-out is
what a contract SSOT eventually collapses to one validated entry.

## 3. Design: the integration-contract SSOT

**Principle:** each tool PUBLISHES its integration surface as a wild v1 contract
in its release bundle; ddl CONSUMES and aggregates them into the fleet contract
snapshot — the SSOT — and enforces three fail-closed constraints. The wire
protocol stays subprocess (matrix decision unaffected; this constrains the wire,
not the caller).

### Contract content mapping (needs openspec — Phase B)
| Integration surface | v1 slot encoding | Facet |
|---|---|---|
| Commands | `cmd:<path>` slots | `behavior` |
| Flags/args | `flag:<path>:--flag` with values/default | `behavior` |
| JSON envelope shape | `json:<cmd>.<keypath>` record types; envelope `data` open-by-default with documented closure policy | `serialization` |
| Config spans | `config:<tool>.<key>` | `layout` |
| Status feed | `feed:<tool>` + schema version | `serialization` |
| Managed blocks owned | `block:<marker>` | `environment` |
| Removed surface | tombstones (removed commands/flags) | — |

Authoring starts hand-written (v1 JSON per tool repo, validated by `wild v1` as a
release gate — works today); `cli-local-1` extraction profile (seeded by
`cli_extract.py`) automates it later.

### The three hard constraints (new)
- **HC1 — install-binding:** `ddl install` verifies the bundle digest (refusal
  law, code exists) and records `contract_sha256` in lock.json. An install
  without a bundle gets a **labeled weaker status** — `Contractless`, mirroring
  the DDL-9x4.11.1 checksum precedent: charly-vibes origins require it; external
  origins (bd, openspec) are labeled, never silently trusted.
- **HC2 — upgrade-accretion gate:** on `ddl upgrade`, run `wild v1 accretes` (or
  scoped `wild check` once demand exists) of candidate bundle vs locked base
  against **ddl's demand record** (the subcommands/fields ddl actually invokes
  and parses). Verdict Break → refuse with the wild report; Unknown → labeled
  skip, never pass (fleet precedent: brief-drift gate's honest skip).
- **HC3 — registry-contract equivalence:** extend `tool_registry_drift.rs`:
  MANAGED_TOOLS entries must match the tool's published contract (names, feed
  command, block markers). ddl's fleet snapshot of contracts becomes the SSOT
  the capability matrix renders from — docs stay generated, registry stays
  hand-curated, contracts make both *verified*.

### c7xq convergence, not duplication
The integration contract becomes the payload behind the ArtifactContract surface:
`.genesis/tools.toml` keeps declaring producers/consumers (kw2o reads it "never a
second manifest"); contracts make those declarations *checked*. Phases align
with DDL-wdjt (regeneration), DDL-kw2o (reachability), DDL-x8i7 (stale
derivations).

## 4. Phasing

| Phase | Content | Status of pieces |
|---|---|---|
| A — wire (no spec needed) | call `contract_bundle.rs` from install; set `contract_sha256`; refuse digest mismatch | consumer + tests exist; wiring small |
| B — spec the integration contract (openspec) | mapping above; author 2 pilot contracts (testaruda fleet pilot already; ddl itself) | `wild v1` validation works today |
| C — consume + enforce | HC1/HC2/HC3; demand record; doctor `ddl.repo.contract-fresh` check | needs Phase B + openspec (install/manifest protocol) |
| D — automate | `cli-local-1` extract profile in wild (openspec there); demand extraction from ddl source | cli_extract.py is the seed |
| E — converge c7xq | contracts feed consistency gates | c7xq children open |

## 5. Risks, stated plainly

1. **wild is experimental** — honesty ceiling is real (0/4 held-out coverage).
   At fleet scale expect Unknown-heavy verdicts; the design must treat Unknown as
   labeled-skip, never pass, and budget for the report noise.
2. **Shape ≠ behavior** — specodelic pilot: identical shapes, 3/7 behaviors
   flipped. Law/evidence tiers are unimplemented in the binary; until then HC2
   catches *surface* breaks only (still strictly better than today's runtime
   surprise — DDL-cxh class).
3. **Non-Rust tools can't auto-extract** — hand-authored contracts or
   `Contractless` labeled status (symmetric with the checksum-channel decision).
4. **Bundle convention is young** (script pins `TOOL="wild"`); fleet rollout of
   rung-2 bundles is partial (wild-xgd in progress) — Phase A depends on it.
5. **Scope guard:** this program constrains the wire; it must NOT become the
   linking revival (matrix gating still applies) nor absorb tool grammars
   (design.md:21).

## 6. Recommendation

File the design ticket; execute Phase A immediately (wiring exists, no protocol
change); draft the Phase-B openspec proposal in parallel with the DDL-lyj5
decision — whichever lands first, they compose: the matrix fixes *how ddl calls*,
contracts fix *what the call can rely on*.

## Sources

- wild survey (this session): `docs/wild-manual.md`, `docs/wild-formats-v1.md`,
  `docs/wild-local-v1.md`, `src/{v1,check,extract,genesis}.rs`,
  `scripts/make-contract-bundle.sh`, `experiments/{cli_extract.py,RESULTS.md}`,
  `openspec/specs/wild-{extract,registry}/spec.md`, CHANGELOG.
- ddl survey (this session): `src/contract_bundle.rs`, `src/installer/{provenance,
  download,staging,child,method,install}.rs`, `src/manifest.rs:132-244`,
  `src/platform/tool.rs`, `tests/{tool_registry_drift,install_policy,
  contract_bundle,standard_conformance}.rs`, `.github/workflows/release.yml:216-330`,
  `docs/standardization.md` §7 (`:479-493`), `.genesis/tools.toml`,
  `openspec/changes/{ddl-status-single-source-of-truth,add-wild-contract-bundle-convention,
  add-fleet-consistency-gates}/`.
- Tickets: DDL-9x4(+.11/.11.1/.2-.9), DDL-yts, DDL-wof, DDL-c7xq(+wdjt/kw2o/x8i7),
  DDL-57e, DDL-rod, DDL-cxh, wild-xgd.
