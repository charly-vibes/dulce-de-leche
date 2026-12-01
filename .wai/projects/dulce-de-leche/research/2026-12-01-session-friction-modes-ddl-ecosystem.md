# Session friction modes — using ddl and the charly-vibes ecosystem (pi / omp / codex mining)

**Date:** 2026-12-01 · **Question:** what failure modes do agents hit *while using* ddl and the
ecosystem, and what should improve next?
**Sources:** `~/.pi/agent/sessions` (3,248 sessions; 126 triaged, ~20 deep-read),
`~/.omp/agent/sessions` (archive transcripts, all projects, 167 `ddl`-command bash calls),
`~/.codex/sessions` (152 sessions; 49 charly-cwd read). Extraction + triage artifacts in
`/tmp/ddl-invest/` (`pi-findings.md`, `codex-findings.md`, `omp-findings.md`).
**Relation to prior retros:** complements `2026-11-25-fleet-session-retrospective-60d.md`
(close protocol, edit friction, skill roots) and `2026-11-27-status-ssot-friction.md`
(status drift, bd semantics). Both excluded; nothing here re-reports them.
**Deduped against beads:** DDL-9kz.\*, DDL-76lm\*, DDL-wv0r, DDL-t5r, DDL-3av, DDL-rod
(closed), DDL-6zn.6 (closed — `ddl feedback` shipped), the migrate P0/P1 closed set, DDL-2zu.

---

## Failure modes (ranked by frequency × cost, all verbatim-quoted in the per-store reports)

### M1. Repair commands that are not trustworthy (init/migrate/upgrade)
The commands that exist to *fix* state introduce new failure states.

- `ddl migrate` phase-1 symlinks broke git-tracked config dirs in `ak/finanzas`
  (2026-09-29): "git status showed **22 deletions across 3 tracked dirs**" → full rollback.
  Tracked as dulce-de-leche#30 (the single-file/idempotency P0s DDL-q9b/0yp/cbp/el9/40e are
  closed; the *tracked-dir* class is not covered by any closed ticket).
- `ddl init --gates` re-run appended a duplicate `validation:` span → bd config parse error
  (2026-11-30; foreign-block guard shipped 2026-12-01). Re-running a repair corrupted bd.
- `ddl init` partial failure is opaque: `{"error":"Partial failure — some operations completed,
  some failed"}` with **no list of what failed** (sad repo, 2026-11-21) — agents re-run the
  whole init to find out.
- `ddl upgrade vampiro`: `upgrade failed: Download rejected` with no remediation hint
  (pin? URL? checksum?) (sunshine, 2026-11-16).
- `ddl install` recording gaps (2026-09-28): tools already on PATH not recorded in manifest;
  binary installs record version `unknown` when `.ddl/bin` is not on PATH (DDL-6pm).

### M2. Spec / docs / binary skew — the installed tool is older than the contract
- `ddl status --refresh` (documented by the shipped openspec change and the brief-drift gate
  hint) → `error: unexpected argument '--refresh'` on the 0.10.0 dogfood binary; root cause
  binary skew, filed DDL-wv0r (2026-12-01).
- `ddl doctor --json` shape churn (`data.checks` → `data.diagnostics`) broke scripted
  consumers (`KeyError: 'checks'`, 2026-11-25) and **33 pi sessions** hand-roll one-shot
  `ddl doctor | python3 -c` parsers instead of trusting the JSON. The envelope carries
  `cli_version` but consumers have no stability guarantee.
- `versions.ddl.toml` pin sync trips CI (vandelay, 2026-11-30) — a multi-repo ritual with no
  fleet command; binary skew is its recurring consequence (see M2 first bullet).

### M3. Gates as the failure frontier
- Gates that never gate: 2026-10-01 audit found vampiro/whisper/wai gates "fully inert" or
  silent warnings (planted-violation verification); `vampiro-7se` — exclude pipe-syntax
  matched nothing, so hygiene gates ran on excluded files.
- Gate-tightening churn: pretender 0.10 left **2 of 23 repos passing**; days of fleet
  refactoring; opaque per-repo semantics ("some repos exit 1 with zero violations… `sunset`
  passes with 462 violations — likely baselined"); a `--no-verify` workaround was codified
  in the orchestrator addendum.
- RED pre-commit gates freeze repos on pre-existing debt (DDL-07z2 catherine,
  DDL-9gso, DDL-cfxh — three open P1s) — the beads export itself cannot land.

### M4. Observer tools that lie or add noise
- `ddl doctor` warn-noise: `summary {pass: 12, warn: 27}` where a tool answering its own
  doctor (`"detail": "doctor: ran"`) counts as a warn (specodelic, 2026-11-30); every pass
  classified as warning in older versions (`pass: 0, warn: 29`).
- `ddl doctor` outside a wired repo FAILs on `manifest.json not found` (specodelic,
  2026-11-30) — no "this repo is not ddl-managed" mode.
- wai binary emits **mojibake** on config parse errors:
  `/var/home/sasha/.cargo/bin/wai:6669:config parse error: \ufffd: \ufffdfailed to write
  manifest:` (specodelic, 2026-11-27 + 11-30).

### M5. Setup ambiguity — one phrase, three meanings
- "setup this repo with 'ddl' cli" → agent researched naming a **new binary** `ddl`
  (specodelic, 2026-09-28); "wait, why is ddl the cli?".
- `ddl init` on non-Rust repos (uarup, 2026-09-05): agent guessed intent and scaffolded.
- Fleet-standard gaps resurface per repo: gently missing the entire just/LICENSE/rustfmt/
  hook-chain surface (DDL-rod filed 2026-10-13; wild a day later); `just test` does not route
  through testaruda anywhere (DDL-t5r open, DDL-85p standard).

### M6. Release/publish remains a manual tax
- Lost CARGO_REGISTRY_TOKEN recovered by grepping agent sessions (2026-07-30);
  `TAP_GITHUB_TOKEN` absent → tap/scoop steps **skip silently** (DDL-2um); users answer is
  "dismiss scoop and homebrew" (2026-10-08); tarballs without exec bit (DDL-3av, still open);
  incitaciones installer "despite reporting success, the installer left the old skills in
  place" (2026-10-29) + upgrade needed a manual terminal step and a session restart.

### M7. bd runtime state (largely historical post-no-db, but the lesson stands)
- Codex-era (April, Dolt): auto-start timeout, server port change → `database not found`,
  silent flip to embedded mode invalidating issue IDs; agent sandbox could not run bd at all.
  The no-db migration removed the class; the residual lesson: `ddl doctor` never owned
  tracker health, and nothing distinguished transient from fatal.

### M8. Agent-in-environment frictions (harness-adjacent, recurring)
- Session-search self-pollution: agents searching past sessions match the session currently
  being written (evallerina 2026-09-28, nix 2026-10-08) → user re-steering.
- Repo-scope drift: pushes from the wrong repo ("why are you pushing dulce-de-leche?",
  funkalization 2026-10-13); wandering into other repos (tambor 2026-10-08); ticket-batch
  turning into execution ("wait what are you doing? werent you creating tickets??").
- Docs staleness ambiguity: user cannot tell deployed-docs staleness from uncommitted work
  (ecosystem-map, 2026-10-13 — 179 uncommitted insertions).
- Ecosystem cache sprawl: `/var/tmp` at 130 GB, cargo caches cleaned by hand (2026-10-28);
  no `ddl clean`, no doctor size check.

## Already addressed (verify before re-filing)
- `ddl feedback` subcommand: DDL-6zn.6 / DDL-isi closed (shipped via genesis::feedback).
- `ah feedback` Rust-cwd failure: surfaced 2026-10-01; fixed in ah releases since.
- migrate single-file/idempotency P0/P1s: closed set DDL-q9b/0yp/cbp/el9/40e/mfq.
- doctor repo-mutating probe, warn inflation: DDL-2zu (filed), status-SSOT change covers
  doctor checks.
- skill-paste token bloat: incitaciones v0.14.3 shipped the fix.
- bd Dolt runtime class: removed by the fleet-wide no-db migration.
- specodelic `specs/` duplication P0: completed + fleet cleanup (2026-10-08).

## Improvement directions (candidates; dedupe before filing)

**ddl core**
1. `ddl doctor --json` schema stability: pin `data.diagnostics` as a versioned contract,
   document it, add a conformance test that shape changes require a minor bump — kills the
   hand-rolled-parser pattern (M2).
2. `ddl init` partial failure must list failed operations (names + exit codes) in the
   envelope `data`, not a nested string (M1).
3. `ddl upgrade` download-rejected must say which channel failed (pin/url/checksum) and the
   exact retry (M1).
4. `ddl migrate` refuses (or warns + requires `--force`) when it would change git-tracked
   paths; land the #30 fix class (M1).
5. Installed-vs-spec skew: doctor check comparing installed binary version vs manifest pin
   (generalizes DDL-wv0r); `ddl upgrade ddl` path for the orchestrator itself (M2).
6. `ddl clean` (+ doctor disk check) for the ecosystem's cargo/target/cache footprint (M8).
7. Release pipeline: loud failure when secrets are absent; a fleet-owned token/plumbing
   command; exec-bit CI test (M6; DDL-3av covers the exec bit).
8. `ddl init --kind` (new-tool repo / foreign-repo / ecosystem repo) to kill setup ambiguity;
   doctor encodes the full standardization surface per kind (M5).
9. Gate mode observability: `--mode` echo + machine-readable "why passed (baseline?
   fail-closed?)" line in gate tools (M3).

**Fleet / cross-repo (file in the owning repo, or as DDL cross-repo tickets per DDL-9kz.9
pattern)**
10. wai: readable (non-mojibake) error output (M4).
11. Harness: session-search self-pollution guard (M8).
12. Agent-scope fence: pre-push `remote get-url` assertion in the managed gate chain (M8).
13. Model-readiness status surface for `fi`/experiment harness (codex E7–E9) — per-arm
    last-probe result, quota headroom, timeout profile; recorded blocker evidence goes stale.

## Reproduce

```bash
# per-store reports with verbatim quotes
cat /tmp/ddl-invest/{pi,omp,codex}-findings.md
# omp: ddl command usage + failures (archive)
# archive.calls(tool="bash", match=r"\bddl (init|install|migrate|status|doctor|upgrade)\b", project="*")
# pi: extraction + triage inputs
# /tmp/ddl-invest/extract.py, friction_pi.txt (126), friction_codex.txt (8)
```

## Resolution (2026-12-01)

- ALIGN-001 decided as FILE (not deferred): improvement #8 -> DDL-x1t1; improvement #9 -> DDL-5ykw.
- ALIGN-002 -> DDL-g6an.
- Reviewer verdict: issue-review 2026-12-01, NEEDS_UPDATES; remediation round applied 2026-12-01.
