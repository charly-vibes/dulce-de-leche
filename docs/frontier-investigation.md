# frontier — investigation decision (DDL-4dub)

Date: 2026-12-27. Scope: shared code-facts library (`frontier`) — investigation only, no crate yet. Read-only inventory of pretender, testaruda, vampiro; paths relative to `../`.

## 1. What each tool extracts today

**pretender** — functions/branches/calls/assertions/type definitions per file, 13 languages (`languages/`: c, clojure, cpp, csharp, go, java, javascript, julia, python, r, ruby, rust, typescript), tree-sitter query driven (`src/parse/`, `languages/*/metrics.scm`), model in `pretender/src/model.rs`. Imports: captured **only for Rust** — `(use_declaration) @import` at `pretender/languages/rust/metrics.scm:24-25`; stored as raw text in `Import { module: String, .. }` (`pretender/src/model.rs:88`). Coupling (Ce/Ca/CBO/LCOM-HS) + cycles: `pretender/src/coupling.rs`, DFS in `pretender/src/coupling/cycles.rs:15`. The defect (audit pretender-psf5): `resolve_import_path` (`pretender/src/coupling.rs:212-217`) returns the raw import text unchanged while graph keys are normalized file paths (`coupling.rs:205-207`) — `use crate::b;` never equals `src/b.rs`, so the graph built by `build_graph`/`insert_module` (`coupling.rs:90,104`) has no in-project edges and `detect_cycles` never fires on real source. Unit tests pass because they feed file paths as imports. The DFS itself is correct and stays.

**testaruda** — test selection. Engine is an Ascent datalog query over a Store (`src/engine.rs:1-9`, `src/selector.rs`); edges arrive from adapters via the `static-deps` command. Three adapters, three independent import parsers, all producing **test→file edges only**:
- `adapter-typescript/src/resolver.rs:1-80` — real resolution: relative paths + extension fallback, tsconfig path aliases, barrel files, one-hop re-export following; selection flow in `adapter-typescript/src/main.rs:408-560` maps resolved source files → tests, emits `unresolved`.
- `src/bin/adapter-python.rs:142-262` — module-name matching of test-file imports (`build_import_map`), self-edge fallback, `unresolved` list.
- `adapter-clojure/src/main.rs:1-63` — `:require/:use/:import` static-deps; per header, only handshake + static-deps are implemented.
Plus a **fourth parser set**: `scripts/validate_imports/{ts,julia,clj,rust}_backend.py` replicate adapter parsing as validation "ground truth" (`rust_backend.py` calls it "adapter-replica parsing").

**vampiro** — per-file CIR: `CirNode { id: StableId, domain/codomain: Shape, effect: EffectChannel, span: SourceSpan, trust_provenance }` (`crates/vampiro-cir/src/cir.rs:31-80`); frontends for rust, python, clojure, julia (`crates/*-frontend/src/extract.rs`; extension registry `crates/vampiro-cli/src/scan/mod.rs:17-24`). Git-scoped per-file scan with a versioned extraction cache (`crates/vampiro-cli/src/scan/mod.rs:1-3,488+`). **No import concept exists in the CIR** (zero hits in `crates/vampiro-cir/src/`); no cross-file graph export. Closest to a boundary fact: the Rust frontend extracts visibility + facades/re-exports (`crates/vampiro-rust-frontend/src/extract.rs:5,48`).

Shared gap: **no tool links file→file**. Import semantics are owned by three parsers (+1 replica set), none of which produces a graph a consumer can gate on. pretender's import capture covers 1 of 13 languages.

## 2. Candidate fact format (draft — facts only, no verdicts, scores, thresholds)

One JSON document per scan. Top level: `schema_version` (from day one — versions already drifted: genesis-vibes 0.15 in `pretender/pretender/Cargo.toml:19`, 0.17 in `testaruda/Cargo.toml:61`, 0.13 in `vampiro/crates/vampiro-cli/Cargo.toml:23`), `commit` (HEAD sha scanned), `generated_by` (tool + version), `coverage`.

Fact records:
- **files**: `{ path, language, status: read | skipped(reason) | unresolved_parse(reason) }` — every file the scanner touched, including failures. Unknown stays unknown; a missing record is not "clean".
- **symbols**: `{ name, kind, span{file, start, end}, visibility }` — span shape already exists in both worlds (`Import.span` pretender model.rs:88; `SourceSpan` vampiro `crates/vampiro-cir/src/provenance.rs:43`; `CirNode` vampiro `crates/vampiro-cir/src/cir.rs:39`).
- **imports**: `{ from_file, to, status: resolved | external | unresolved, reason, to_file? }` — `resolved` carries the target file; `external` carries why (std, external crate/package, outside scan set); `unresolved` carries why (not found, ambiguous, dynamic/eval). This is the fact pretender and testaruda each compute wrongly or narrowly today.
- **boundaries**: declared, not inferred — facade/re-export entries (vampiro `FacadeDecl`), generated/vendor roles (excluded upstream per `pretender/src/coupling.rs:46`), declared visibility. Consumers decide what boundaries mean; frontier only records them.
- **co_change**: `{ a, b, shared_commits, last_commit }` — computed by frontier from git history, so no tool re-walks git.
- **dependents** (reverse import edges): `{ of_file, dependents[], completeness: complete | lower-bound }` — `lower-bound` required when coverage can't prove the set (dynamic imports, unparsed languages, skipped files).

## 3. Reuse vs build: SCIP vs own format

SCIP (protobuf, occurrence-level symbols per file document) has indexers for Rust, Python, TS, Java, C/C++, Ruby, C# — none for Clojure, Julia, R. Tradeoff, plainly:

- **Reuse wins on**: proven symbol/occurrence semantics; seven languages for free; existing tooling (index → inspect → convert).
- **Reuse loses on**: (a) Clojure/Julia/R have no indexer, and those are languages testaruda and vampiro serve today — we would still write and maintain our own indexers for them, so "reuse" covers at best part of the fleet; (b) each indexer is a separate binary with heavy runtime requirements (JVM for scip-java, pip environments for scip-python, a cargo build for rust-analyzer's scip output) — wrong shape for gate-time tools that must run fast and offline; (c) SCIP's unit is the token-level occurrence, and it has no first-class representation for the facts that actually drive decisions here: import resolution *reason*, coverage record, declared boundaries, co-change, dependents completeness. Those would be bolted on as custom extensions anyway.

**Decision: build the minimal own format** (serde structs + JSON, schema_version from day one, sized to §2). The language coverage burden already exists and is paid (pretender's 13 query sets, vampiro's 4 frontends); frontier centralizes it instead of adding a parallel protocol. Revisit SCIP only if a consumer genuinely needs token-level symbol navigation.

## 4. Smallest first step

Scope: **file→file import facts for Rust + Python only**. frontier exposes one entry point: repo root + file set → facts JSON per §2.

Release tests (both must pass before adoption):
- **(a) pretender catches the two-file cycle it misses today**: two real `.rs` files — `a.rs` with `use crate::b;`, `b.rs` with `use crate::a;` — must fail the gate with a cycle finding and matching cycle count (closes pretender-psf5 / regression pretender-7nq3). `coupling.rs` consumes frontier's resolved edges; `resolve_import_path` and the text-vs-path comparison are deleted, not patched.
- **(b) testaruda selects test_a when only b.py breaks**: change `b.py` alone; the engine must select the test that imports `b` (the `adapter-python.rs:142-262` path), with the import edge supplied by frontier instead of the adapter's own module-name matching.
- **Deletion check (part of this step, not a follow-up)**: once frontier owns file→file edges, the duplicated import code must be DELETED — pretender's raw-text resolution + the Rust-only `@import` capture used for coupling, and testaruda's replica parsers where superseded (`scripts/validate_imports/*_backend.py` cross-check logic, `adapter-python.rs` import map). Net-line rule: frontier must be smaller than what it deletes.

Non-goals for step 1: no TS/Clojure/Julia/R producers, no co-change/boundary producers (fields exist in the format), no crate in genesis (excluded by rule — analysis logic has no home there).

## 5. Kill rule

If release tests (a) and (b) pass but the duplicated import code in pretender and testaruda **cannot be deleted** (ownership fights, protocol coupling, behavior regressions), **stop**: do not migrate further, and treat frontier as a failed spike. A fourth parser is worse than the duplication it replaces. The deletion check in §4 is the gate between step 1 and any broader rollout.

## 6. Go/no-go

**GO — on the smallest step in §4 only.** The duplication is real (three parsers + one replica set, one of thirteen languages captured, zero working file→file edges anywhere), and the first step is small enough to validate the deletion rule cheaply.

Main risk, stated: **one fact source is one shared failure mode** — a frontier bug silently poisons pretender's coupling gates and testaruda's test selection at the same time, and every consumer inherits the same blind spots. That risk is managed, not eliminated, by the ecosystem's own rules: the coverage record makes blind spots explicit and unknown never passes as OK — results start as unknown and OK must be earned by positive evidence (the railway track-circuit rule; fail-closed is already filed as pretender-7ykn) — plus `schema_version` + `commit` on every document, and release tests (a)/(b) pinning consumer behavior before the switch. Flip to no-go if the kill rule (§5) fires or if frontier cannot produce the two facts the release tests need within the deletion budget.

Home: a new sibling crate/repo next to pretender, testaruda, vampiro (genesis excludes analysis logic by rule; vampiro's own design notes already reserved the name `frontier` for a shared parser crate).
