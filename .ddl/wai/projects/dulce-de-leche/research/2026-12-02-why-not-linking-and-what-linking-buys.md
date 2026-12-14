# Why no linking, and what linking would buy — the decision analysis

> **TL;DR:** The subprocess-only doctrine was born in a **survivability de-scoping
> review** (late July 2026), not a performance study: the adversarial evaluation's
> biggest finding was "ddl is a solution in search of a problem" (:55), and the
> addendum bought survival by dropping scope — including the Phase-2 genesis link
> that design.md itself had planned with a "re-evaluate after 3 months" clause that
> **was never executed**. The record's anti-link reasons (version skew, release
> lockstep, silent rot, orchestrator purity) have since been *empirically
> validated* — DDL-iqv (envelope-only coupling broke same-day), DDL-l5m (5 tools
> stale on genesis pins, ground-verified), DDL-cxh (even wire-contract drift
> surprises ddl at runtime). The proposed remedy — "refactor all tools to expose
> CLI and lib crates" — is **already 14/15 done**: only espectacular lacks a lib
> target; wai/testaruda/pretender need dedup work. Crate structure was never the
> blocker; the blocker is the coupling cost, which linking would *concentrate*,
> not remove: today the fleet pins seven different genesis versions (0.13 → 0.15,
> plus two renamed and one tool that ported its own) — a linked ddl would compile
> against that whole matrix. Recommendation: finish the bin+lib split for its
> standalone engineering value; keep ddl subprocess-only for v0.13; keep a
> linkable-subset row alive in the decision matrix (DDL-lyj5), gated on the
> version check design.md always specified.

**Date:** 2026-12-02 · **Question:** why did the ecosystem decide against library
linking; what benefits would linking bring; and should every tool expose CLI +
lib crates? Decision matrix: `.wai/projects/dulce-de-leche/designs/matrix/`.
**Method:** decision-record mining (design docs, adversarial evaluation +
addendum, tickets, reflog) + crate-structure survey of all local sibling
checkouts. Two gaps flagged, not guessed: exact commit dates for the design docs
(predate this checkout's reflog), and the addendum's date (no date in file).

## 1. The decision timeline

| Date | Source | Stance |
|------|--------|--------|
| ≤ 2026-07-30 | `docs/design.md` (design phase) | **Split doctrine**: Genesis-first principle (:22), Phase 2 genesis link planned (:427), "Start with Phase 1. Re-evaluate after 3 months of real usage" (:250) |
| ~2026-07-30 (pre-code) | `docs/adversarial-evaluation.md` | Anti-link: "stable, versioned wire protocol… decouples ddl's release cycle entirely" (:49); "should not share a dependency chain with those tools" (:47); biggest risk: "a solution in search of a problem" (:55) |
| 2026-07-30 | DDL-2te.1/.2/.3 (first impl tickets) | Hardened at crate bootstrap: "genesis-envelope only… NOT genesis::config/status/doctor" |
| ≤ 2026-07-31 | `docs/adversarial-evaluation-addendum.md` | De-scoping review (trigger: owner's "places where brew is not available" question). Drop list: "**genesis dependency — use subprocess calls instead of shared library linking**" (:81); Phase-2 config proxy dropped (:71) |
| 2026-08-05 | DDL-iqv + CHANGELOG 0.3.0 | **Skew evidence #1**: genesis v0.6.0 broke even envelope-only usage; 9 call sites fixed same-day |
| 2026-09-29 → 10-08 | DDL-0p6t + whisper notes | Phase-1 costs surface (migrate deleted tracked files); no 3-month re-evaluation happens |
| 2026-10-01 | DDL-l5m | **Skew evidence #2**: "wai, dont, testaruda, espectacular, specodelic all pin genesis-vibes = 0.8 while genesis is at 0.9.0" |
| 2026-11-21 | DDL-cxh (PR #103) | **Wire-contract drift**: ah 0.12.3 changed init contract; ddl absorbed it (scaffolds openspec/ pre-init). Subprocess coupling mode in the wild |
| 2026-11-27 | DDL-76lm owner decision | Subprocess **promoted**: becomes the status-SSOT mechanism (FeedObtainer, openspec D3: "no library linking, release cycles stay decoupled") |
| 2026-12-02 | facade survey + DDL-lyj5 | Doctrine declared "do not re-litigate" (this doc corrects that: the record is contested, and here is the contest) |

## 2. Why the record says no (each with its evidence)

1. **Version skew between shared libraries** — design.md:427's original fear;
   validated twice (DDL-iqv, DDL-l5m).
2. **Release lockstep** — "a single genesis change blocks the entire ecosystem"
   (adversarial-evaluation.md:47); "coordinated release of all 7 crates" (:125;
   now would be 10+).
3. **Silent rot of a low-priority dependent** — Elephant #3: ddl "cannot compile
   against the current genesis… the repo rots silently."
4. **Orchestrator purity** — "should not share a dependency chain with those
   tools" (:47); AGENTS.md:174 persistent constraint; D3 in code
   (src/repo_status.rs:387-391).
5. **De-scoping origin** — the addendum dropped linking *to make ddl shippable at
   all* ("solution in search of a problem" was the #1 stakeholder risk, :55).
   Linking lost as much because it was expensive as because it was risky.
6. **Counterweight the record also keeps**: the wire protocol has its own
   coupling mode (DDL-cxh: contract drift absorbed at runtime, discovered in a
   bare temp dir at init time — invisible until it fires).

**The never-executed re-evaluation:** design.md:250 scheduled a 3-month
review; no ticket, note, or doc marks it. Phase 2 lapsed via the addendum's Drop
list, then the 2026-11-27 SSOT decision *reinforced* subprocess as the mechanism.
The doctrine is real — but its "re-evaluate" clause is an open obligation, which
is exactly what this analysis and the DDL-lyj5 matrix discharge.

## 3. What linking would buy (benefits, honestly sized)

| Benefit | Real size | Why |
|---------|-----------|-----|
| **Compile-time contract drift** | Real | DDL-cxh-class breakage becomes a ddl-CI build error at a deliberate dep-bump, not a runtime surprise during a user's init cascade |
| **Typed integration** | Real | No JSON parsing of 14 dialects; genesis's `StatusContributor`/`DoctorRunner` native aggregation (the "deep integration that justifies its existence", :125) |
| **Fragility removal** | Partial | No PATH resolution, no timeouts, no output-cap truncation, no hang kills (DDL-9kz.6's 306 timeouts were *gates*, not status calls — unlinkable anyway) |
| **Speed** | Marginal | design.md:427's "faster" is process-spawn overhead (~ms) against status calls; gates take minutes in-process regardless |
| **Fewer installs for users** | **None** | Linking changes ddl's internals only. Users still install 17 CLIs because tools keep their identities (design.md:21). The install-count goal is already served by `ddl init` |

## 4. What linking would cost (with today's numbers)

1. **The genesis version matrix, compiled in.** Current pins across siblings:
   genesis-vibes 0.13 (testaruda, vampiro, specodelic, sad*, bajan*), 0.13.2
   (podras), 0.13.4 (sad), 0.14/0.14.0 (dont, bajan), 0.15 (wai, pretender,
   espectacular, whisper, kaya, ddl); sad and bajan *rename* the dep; wild
   **ported its own `wild::genesis` module** and depends on nothing. Semver: 0.13
   vs 0.14 vs 0.15 are mutually incompatible — a linked ddl pulls multiple
   genesis copies, and their trait types (`StatusContributor`) do not unify.
   *This is the DDL-l5m incident, permanently, inside ddl's build graph.*
2. **Semver surface × 14 crates.** Every tool's lib becomes a public API needing
   stability discipline none of the repos signed up for.
3. **Fault isolation loss** — a panicking tool lib kills ddl in-process;
   today `FeedObtainer` captures tool failure as data (`src/repo_status.rs:395-411`).
4. **Coverage gap that cannot close** — bd (Go), openspec (TS), incitaciones
   (TS) are never linkable. The core loop (issues 46% adoption, openspec 52%,
   DDL-9kz.7) stays subprocess regardless, so linking fragments the
   architecture instead of unifying it.
5. **Governance disruption** — AGENTS.md:174 (persistent constraint), openspec
   D3, `docs/src/architecture.md:9-16`, `docs/ecosystem-map.md:176`, plus the
   neighbors a reversal disturbs (design.md:47 launcher rejection, DDL-cfd).
   Reversal is a documented, multi-artifact act — appropriately HITL.

## 5. The refactor question: "should all tools expose CLI + lib crates?"

**Fact: 14 of 15 Rust repos already have a linkable lib target** (10 declared
`[lib]`; 4 implicit via src/lib.rs). Per-repo state:

| Repo | Lib today | Split work |
|------|-----------|------------|
| espectacular (ah) | **none** — ~29 private mods in main.rs | **M**: extract lib.rs, pub-ify, separate CLI layer |
| wai | declared | **M**: main.rs (195 ln) re-declares a private mod tree parallel to the lib — duplicate compilation to dedup |
| testaruda | implicit | **M**: main.rs 1,089 lines with bin-only commands/doctor modules |
| pretender | implicit | **M**: bin carries its own cli/check/events/init/report layer |
| vampiro, podras, wild, whisper, kaya, dont, specodelic, sad, ddl, funkalization, bajan, genesis | declared or trivially complete | **S**: none / cosmetic |

So the honest answer: **the refactor is 90% done and was never the blocker.**
The remaining M-work has *standalone* value regardless of any linking decision:
- bin/lib dedup removes parallel compilation (wai) and bin-only logic (testaruda,
  pretender) — better unit-testability (several test suites already assume the
  lib), fuzzability, and reuse.
- But finishing it should be sold as *tool-repo hygiene*, not as a ddl-linking
  enabler — the linking decision is orthogonal (the matrix holds both).

## 6. Recommendation (owner decision pending — matrix in designs/matrix/)

1. **Finish the bin+lib split** (espectacular extract; wai/testaruda/pretender
   dedup) as fleet hygiene tickets — independent of linking.
2. **Keep ddl subprocess-only for v0.13** — the 2026-11-27 SSOT decision is
   built on it and the genesis matrix (§4.1) makes linking strictly worse today.
3. **Discharge the stale design.md:250 obligation formally**: record in the
   matrix that the 3-month re-evaluation is superseded by *this* analysis (a
   4-month-late, evidence-based version of it), with a named re-open condition:
   genesis pins converging fleet-wide + a proven perf/fragility need.
4. **Do not revive Phase 2 as written** — "genesis link" today would mean
   *tool-crate* linkage, and the never-linkable trio caps its ceiling anyway.

## Sources

- Decision record: `docs/design.md:22,47,250,398,427`;
  `docs/adversarial-evaluation.md:47,49,55,125`;
  `docs/adversarial-evaluation-addendum.md:39,62,69-83`; DDL-2te.1/.2/.3,
  DDL-iqv, DDL-l5m, DDL-0p6t, DDL-cxh, DDL-76lm, DDL-9kz.6/.7.
- Code/doctrine: `src/repo_status.rs:383-411`, `src/commands/status.rs:4`,
  `src/dot_ddl/config.rs:69`, `Cargo.toml:66`; openspec
  `ddl-status-single-source-of-truth` design.md D3 (:79-85);
  `docs/src/architecture.md:9-16`.
- Crate survey (this session): all sibling `Cargo.toml` + `src/lib.rs` reads,
  genesis pin table per repo; `versions.ddl.toml`.
- Gaps flagged: design-doc commit dates predate reflog (≥2026-10-20); addendum
  undated (late-July window is inference from content, genesis-ntg audit
  citation).
