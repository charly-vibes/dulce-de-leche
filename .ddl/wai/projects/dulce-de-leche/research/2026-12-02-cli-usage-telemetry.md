# CLI usage telemetry — evidence for the one-front-door verb surface

> **TL;DR:** Mining every omp conversation on this machine (30 projects, 20 active
> days, 34,150 fleet-CLI bash calls; 25,816 analyzed before the 10k/query cap) shows
> agents live in the tool CLIs and barely touch ddl for anything but lifecycle:
> **ddl = 1.9%** of invocations (init 148, doctor 137, status 67 — zero workflow
> verbs exist for it to dispatch). The workflow surface users actually drive is
> **bd 26.5%** (full issue lifecycle: show/update/list/close/export/create/ready),
> **wai 17.2%** (pipeline + add alone = 6,573 calls), **turu 4.3%** (recall/append),
> **openspec 9.3%** (change/archive; validate is gate-driven), **podras 1.4%**
> (brief/focus). Another 28% (pretender check ×3,270, ah check ×3,027, spk lint
> ×1,035, openspec validate ×1,865) is **gate-driven** — hooks and `just ci` invoke
> those, not users, and `ddl gates run` already owns that lane. Usage reaches well
> beyond the charly family (29 projects incl. bogart 5.6k, catherine 3.5k, alfa,
> vandelay, sunshine — all juggling the same sprawl). Evidence-ranked conclusion:
> the front door needs **issues, work (pipeline), recall, spec, brief** as dispatch
> verbs; configs/gates/init already exist or are lifecycle verbs ddl owns today.

**Date:** 2026-12-02 · **Question:** which tool commands are actually used across
conversations, so `ddl` can become the single entry (init, gates, configs, …)
without users learning 17 names?
**Method:** omp archive tool-call mining (`archive.calls` regex over bash args,
all projects, subagents included, full available history 2026-11-13 → 12-02);
per-binary and per-subcommand aggregation. Complements (not replaces) the 60-day
retro's per-session adoption numbers (DDL-9kz.7).

## Scope and limits (stated, not hidden)

- **Harnesses:** all three — omp archive (30 projects, 20 active days) + pi
  session JSONLs + codex rollout JSONLs (113 projects, 2026-04 → 2026-12,
  recursive command-payload walk). Pi/codex project attribution: codex `workdir`,
  pi path slug.
- **Window:** omp = this machine's archive depth (2026-11-13 → 12-02); pi+codex =
  full local history (2026-04-02 → 12-02).
- **Coverage:** omp 25,816 of 34,150 matched calls (10k/query cap); pi+codex
  239k command-bearing lines fully parsed, lines >100KB skipped (system
  preambles).
- **Direct invocations only:** gate-internal invocations (lefthook → ah check)
  count at the tool level but their *driver* is `just ci` / hooks — counted
  separately via `just <target>`.

## 1. What the conversations show

### Invocation share (46.6k binary occurrences across 25.8k calls)

| CLI | Calls | Share | Projects | Top subcommands |
|-----|-------|-------|----------|-----------------|
| bd | 12,369 | 26.5% | 29/29 | show 2,407 · update 2,106 · list 1,574 · close 1,382 · export 1,068 · create 1,036 · ready 657 |
| wai | 8,018 | 17.2% | 27 | pipeline 3,914 · add 2,659 · close 231 · search 178 · status 140 |
| pretender | 6,541 | 14.0% | 24 | check 3,270 (gate) |
| ah | 4,919 | 10.5% | 21 | check 3,027 (gate) · explain 349 · lint 302 |
| openspec | 4,324 | 9.3% | 25 | validate 1,865 (gate) · change 256 · archive 231 · list 171 |
| turu | 2,003 | 4.3% | 29 | recall 798 · append 506 · resolve 391 |
| spk | 1,675 | 3.6% | 22 | lint 1,035 (gate) |
| kaya | 1,338 | 2.9% | 18 | check 279 · import 122 · build 111 · publish 62 |
| sad | 1,151 | 2.5% | 10 | check 330 (gate) |
| **ddl** | **900** | **1.9%** | 20 | init 148 · doctor 137 · status 67 · upgrade 31 · install 22 |
| specodelic | 677 | 1.4% | 23 | (mostly noise/gate) |
| podras | 669 | 1.4% | 16 | brief 303 · focus 23 · roadmap 22 |
| testaruda | 560 | 1.2% | 18 | (via `just test`) |
| dont | 330 | 0.7% | 12 | (sparse) |
| vampiro / wild / gently | 224 / 190 / 155 | ≤0.5% | 7–9 | (gate/library lane) |

`just` targets: **ci 652** · test 192 · gates 99 · record-check 71 · docs 40 —
`just ci` remains the one gate entry (per standard §"exactly one entry point").

### The three structural facts

1. **ddl is lifecycle-only today** — its 900 calls are init/doctor/status/
   upgrade/install. Every workflow verb agents need lives in other CLIs. The 1.9%
   is not disinterest; it is the missing surface (DDL-9kz.7: "the registry is not
   self-justifying").
2. **The workflow hot zone is four tools**: bd (issues), wai (pipeline/sessions),
   turu (memory), openspec (spec changes) — 57% of all invocations, all
   agent-driven, all candidates for dispatch verbs.
3. **~28% is gate-driven** — pretender/ah/spk/sad/openspec-validate are invoked
   by lefthook and `just ci`, not by users. Users never need those names; `ddl
   gates run` + `just ci` already own them.

### Reach beyond the family

29 of 30 projects with sessions ran fleet CLIs — including non-charly projects
(bogart 5,601 calls, catherine 3,531, alfa 1,553, vandelay 1,448, sunshine 1,606,
aleandro 1,178). The sprawl tax is paid by real users outside charly too; a
single front door helps them without any fork.

## 2b. pi + codex corpora (second pass — 3× the omp evidence)

Parsed every `command`/`cmd` tool-call payload in `~/.pi/agent/sessions` and
`~/.codex/sessions` (rg prefilter → recursive JSON walk; project from codex
workdir / pi path slug). **140,581 invocations, 113 projects, 2026-04 → 2026-12**
(peak month October: 107k):

| CLI | Calls | Share | Projects | Top subcommands |
|-----|-------|-------|----------|-----------------|
| bd | 51,576 | 36.7% | **113** | update 9,619 · show 8,782 · list 6,770 · create 5,339 · close 4,618 · export 3,403 |
| wai | 23,829 | 17.0% | 89 | pipeline 7,111 · add 5,759 · search 2,644 · status 1,809 · close 1,025 |
| openspec | 11,112 | 7.9% | 75 | validate 4,555 (gate) · list 894 · change 687 · archive 425 |
| ah | 10,920 | 7.8% | 80 | check 6,383 (gate) |
| pretender | 9,826 | 7.0% | 75 | check 5,113 (gate) |
| turu | 8,692 | 6.2% | 64 | recall 2,670 · append 2,519 · key 957 · resolve 862 |
| spk | 7,337 | 5.2% | 47 | lint 4,073 (gate) |
| testaruda | 4,210 | 3.0% | 59 | exec 498 · select 495 (via `just test`: 2,722 runs) |
| dont | 3,046 | 2.2% | 45 | prime 244 · check 154 · init 134 · ground 93 |
| **ddl** | **1,918** | **1.4%** | 46 | **init 296 · doctor 244 · status 150 · install 100** — lifecycle only |
| podras / kaya / sad | 286 / 313 / 254 | ≤0.2% | ≤11 | (omp-era tools) |

`just ci` 2,751 · `just test` 2,722 · `just gates` 530 · `just spec-check` 523.

**Three-harness convergence:** omp (20 days, 46.6k), pi+codex (9 months, 140.6k) —
identical shape. bd is universal (113 projects — more projects than charly has);
the workflow hot zone is exactly bd + wai + openspec + turu; the gate lane is
exactly ah + pretender + spk + testaruda; and **ddl stays 1.4–1.9% everywhere,
lifecycle-only, with zero workflow verbs to dispatch**. The ranking in §2 is not
a local artifact — it is the fleet's stable usage shape across nine months.

## 3. The front-door design (evidence-ranked, owner-refined)

Principle: **users learn one CLI (ddl) + one gate entry (just ci)**. Dispatch
verbs forward to owning tools over the existing subprocess `--json` protocol
(F1 seams in DDL-lyj5); nothing is absorbed; identity preserved.

**Owner decision 2026-12-02: external tools are NOT hidden behind ddl.** bd and
openspec stay first-class, invoked directly — they are external tools with broad
model training coverage; models already emit `bd ready` / `openspec change`
correctly, and wrapping them would force a NEW grammar onto the one surface
models already know. This matches the registry's own boundary (bd, openspec =
install-only, external). ddl still aggregates their state as *feeds* for the
status SSOT (read-only, already built) — feeds are not hiding.

Grammar-error check (complete set, all harnesses, this session): error rates are
uniformly low and do NOT discriminate — bd 0.16%, kaya 0.20%, spk 0.11%, ddl
0.09%, openspec 0.07%, wai 0.04%, turu/podras/dont/ah/sad/testaruda/vampiro/
wild/gently 0.00% (sad: 1,370 calls, 0 errors). Dispatch is therefore justified
for in-house tools by **name/identity sprawl** (wai↔wai-cli, ah↔espectacular,
turu↔whisper-vibes three-alias, spk↔specodelic — the canonical-names table in
commands.md), not by error reduction; and for externals by nothing — so they
stay visible.

| Proposed verb | Dispatches to | Tier | Evidence | Seam status |
|---------------|---------------|------|----------|-------------|
| `ddl init` | — (exists) | native | universal | shipped |
| `ddl gates run [-- CMD]` | gate runner | native | `just ci` 652/2,751, gates 99/530 | shipped (PR #115) |
| `ddl configs` (get/set/migrate/doctor over config spans + managed blocks) | dot-ddl + F2 block writer | native | user-requested | migrate exists; F2 planned |
| `ddl brief` | podras | in-house | 303 briefs (omp) | **exists-partial** (PodrasFeed — cheapest) |
| `ddl work start/update/close` | wai pipeline/add/close | in-house | 17% share; pipeline+add 12.9k (pi+codex) | needs-new |
| `ddl recall <topic>` | turu | in-house | 6.2%; recall+append 5.2k | needs-new (zero touchpoints) |
| `ddl ground / claims` | dont | in-house (low priority) | 2.2%, sparse | needs-new; defer |
| **NOT `ddl issues`** | bd | **external — direct** | 36.7%, 113 projects; models know it | feeds only (BdFeed) |
| **NOT `ddl spec`** | openspec | **external — direct** | 7.9%; models know it | feeds only (OpenspecFeed) |
| `ddl status / doctor / version / upgrade` | — (exists) | native | ddl's own 900/1,918 | shipped |

Anti-set (evidence says DON'T dispatch): pretender/ah/spk/sad/testaruda checks
(gate-driven — `ddl gates`/`just ci` own them), kaya record gates, vampiro/wild/
gently (library/gate lane), **bd and openspec (external, model-known — owner
decision)**.

## 3b. Recommendation

1. Sequence F1 dispatch verbs by this table: **brief (cheapest) → work → recall
   → configs**; `issues`/`spec` dispatch dropped (external tools stay direct);
   ground/claims deferred (sparse).
2. bd/openspec visibility contract: their AGENTS.md ritual blocks stay the
   teaching surface (retro: bd-export present → 95% commit rate); ddl's feeds
   keep aggregating their state for the status SSOT — never wrap their grammar.
3. The verb table above IS the decision surface the matrix lacked — record it in
   DDL-lyj5's F1 scope.
4. Keep `just ci` as the sole gate entry; `ddl gates run` for long/detached runs
   only — two gate entries maximum, both documented.
5. Measure again post-launch: the same mining answers whether dispatch verbs
   move ddl's 1.9% (closes DDL-9kz.7's telemetry loop).

## Sources

- omp archive mining (this session): `archive.stats` (34,150 matched calls,
  30 projects), `archive.calls` (25,816 retrieved; windows 2026-11-12 → 12-03,
  subagents included). Query patterns in session transcript.
- Complementary adoption stats: DDL-9kz.7 (60-day retro, pi+omp).
- Seam status: DdlInternals survey (this session, agent://DdlInternals).
- Limits: omp-only corpus, 20-day window, 75% retrieval (10k cap), direct
  invocations only.
