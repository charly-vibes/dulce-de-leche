# Presentation redesign — 90-day error analysis (pi / omp / codex) + fleet state

**Date:** 2026-12-14 · **Window:** 2026-09-14 → 2026-12-14
**Question:** does the evidence support (1) per-repo versioned tool environments, (2) a minimal
root AGENTS.md with per-tool progressive disclosure, (3) moving all tool configs under `.ddl/`?
**Reproduce:** `python3 ~/tmp/sess_analysis/err90.py` (extractor, ~7 s) → `~/tmp/sess_analysis/err90/`
(sessions/errors/cmds JSONL); classification = TypeSafe jev-1.14 single-label `judge_batch`
over the 7,916 ecosystem-touching failures (11 root-cause labels, $0.39). Fleet probes: bash loops
over `~/para/areas/dev/gh/{charly,at,ak}/*` (versions.ddl.toml vs `<tool> --version`, AGENTS.md
block counts, root entry counts).

## Corpus

| harness | main sessions | subagent sessions | coverage |
|---|---|---|---|
| pi | 2,537 | (5 flagged) | 2026-09-14 → 12-14 |
| omp | 477 | 3,093 | 2026-11-11 → 12-14 (older omp sessions no longer on disk) |
| codex | 126 | 0 | 2026-10-06 → 11-05 |

542,588 tool calls · 22,331 failed calls · 7,916 touch an ecosystem tool/path (classified).
Caveats: failure detection = `isError` or an exit-code marker; `cmd | head` pipelines mask exit
codes (undercount). Labels are single-choice from command + error text only; spot-checked by
signature listing per label, not hand-validated per row.

## Root-cause distribution (7,916 ecosystem-touching failures)

| label | errors | share | sessions |
|---|---|---|---|
| harness_tool (edit mismatch, timeouts, bad args) | 3,300 | 41.7 % | 1,601 |
| gate_caught_real_issue (gates working) | 2,156 | 27.2 % | 957 |
| config_location | 616 | 7.8 % | 449 |
| cli_guess | 601 | 7.6 % | 438 |
| other_env | 566 | 7.2 % | 457 |
| tool_bug | 330 | 4.2 % | 240 |
| gate_infra_broken | 193 | 2.4 % | 152 |
| binary_missing | 100 | 1.3 % | 84 |
| version_skew | 29 | 0.4 % | 28 |
| install_failure | 13 | 0.2 % | 10 |
| instructions_or_block | 12 | 0.2 % | 12 |

**Key reading:** the three redesign themes are mostly *silent* failures. Version skew and
managed-block bloat rarely produce an error line; their cost shows up as probing overhead, wrong
gate behaviour, and drift — measured below.

## T1 — Global binaries: silent skew, not loud errors

Fleet state (live probe, 2026-12-14):
- **30 of 30** repos with `versions.ddl.toml` disagree with the single global binary;
  **162 of 215** comparable pins (75 %) ≠ installed version.
- Distinct pinned versions in the fleet: wai 6, pretender 5, openspec 4, espectacular 4, ddl 4,
  testaruda 3, specodelic 3. One global binary cannot satisfy them.
- `bd`: two binaries on PATH — `~/.cargo/bin/bd` 1.3.0 shadows brew 1.4.0; the pin is 1.3.4
  (neither). `openspec` global 1.15.0 vs 2.1.0 pinned in most repos — *older* than the pin that
  ddl init's `--scope project` path requires (2.1+).
- ddl today: installs latest-only into global `~/.ddl/bin`; `versions.ddl.toml` is read by CI
  only; doctor never compares pins vs PATH (DDL-fkmt); `.ddl/manifest.json` `compatible` is
  always `>=0.0.0`.

Agent behaviour (main sessions, n = 3,140):
- 29.8 % run `which`/`command -v <eco-tool>`; 16.9 % run `<eco-tool> --version`.
- Stale/old binary named as cause in 190 main sessions ("ran with the stale installed binary",
  "hook resolved stale crates.io spk 0.1.0", "installed ah binary is stale (0.12.3)").
- 54 sessions `cargo install --path .` — a tool's dev HEAD replaces the global binary every
  other repo uses. 9.4 % of sessions use `cargo run`; specodelic/sunshine hard-code
  `cargo run` in justfile gates "so the gate can never hit a stale installed binary".

## T2 — Root AGENTS.md: context cost and contradiction, not errors

- 83 AGENTS.md: avg 12 KB (~3k tokens) per session start; **75 % of bytes are managed blocks**;
  avg 6 blocks, max 13; 16 repos carry duplicated block markers; 75 repos also carry a
  divergent CLAUDE.md; 359 commits touched AGENTS.md/CLAUDE.md in 90 d.
- Only 12 failures (0.2 %) trace to block content directly.
- **Constraint (60-d retro F1/F3):** instruction presence drives outcomes — omp without the
  close ritual committed in 13 % of edit sessions vs pi 89 %; sessions running `bd export`
  commit 95 % vs 33 %. Progressive disclosure must not hide the always-on rules.
- ddl usage: 7.7 % of main sessions run any `ddl` command; `ddl status/doctor` 3.9 %.
  A root that "only calls ddl" makes ddl the critical path.

## T3 — Root clutter and config location

- Pinned repos: 29–71 root entries, 8–19 dot-entries (excluding .git/.github/.gitignore).
- config_location = 616 failures; **366 are `.beads/` swallowed by the global `~/.gitignore`**;
  workaround `git add -f .beads…` = 1,813 commands in 717 sessions (11.5 %), still 74–227/week
  in December. Others: tool dot-dir absent in cwd 39, beads export/db location 37, openspec 26,
  lefthook config not found 13, wai project ambiguity 13.
- Relocation feasibility (binary `strings` probe): bd honours `BEADS_DIR`/`BEADS_DB`; dont
  `DONT_DIR`; spk only `SPECODELIC_TOOL_PATH`; wai, ah, pretender, testaruda, podras, kaya, sad,
  turu expose no location override → upstream changes needed. openspec dir not relocatable.
- Prior art fails: `ddl migrate` symlink farm skips tracked configs (gh#30); DDL-0p6t moved
  tracked `.beads/.wai/.espectacular` → 22 tracked deletions, rolled back; fleet-incidents
  symlink records; Windows symlinks need developer mode.

## Other findings (outside the three themes)

- cli_guess: bd 168 (`--text`, `--note`, `--labels` — absent in both bd 1.3.0 and 1.4.0 →
  guessing, not skew), wai 60, just 58, ah 40.
- tool_bug: testaruda 56, bd 50, ah 38, spk 27, wai 25, turu 22; `<tool> feedback bug
  --from-last-error` itself fails (ah 28, wai 7+24).
- harness_tool: edit exact-match 452, nonexistent-path reads 378, timeouts 221, arg validation 147.

## Design implications

1. **Environments (Julia model):** `.ddl/tools.toml` (requested) + `.ddl/tools.lock` (exact
   version + per-platform artifact URL + sha256; reuse the InstallLock schema) per repo; shared
   immutable store `~/.ddl/store/<tool>/<version>/`; **shims** on PATH resolve the nearest lock
   (agent bash is non-interactive → shell-hook activation à la direnv/mise-activate never fires;
   git hooks, lefthook and CI also go through PATH). `[dev]` override (Pkg.develop) points a
   tool's own repo at its build output, ending `cargo install --path` pollution. Shim injects
   per-tool location env (BEADS_DIR, DONT_DIR, …) — the carrier for T3.
2. **Docs:** root AGENTS.md = one DDL block (always-on rules + `ddl close` + an index of tool
   guides with read-when triggers); guides at `.ddl/agents/<tool>.md` generated by the *pinned*
   tool so docs match the executing binary; CLAUDE.md = `@AGENTS.md`; ddl is the single writer.
3. **Configs:** native relocation (`$<TOOL>_DIR` → `.ddl/<tool>/` → legacy + warning), `git mv`
   in one commit, no symlinks; human-read content (openspec/specs, BRIEF.md, docs) stays visible.
4. All three amend recorded boundaries (`docs/design.md:403` "not a package manager", the
   install-only exemption at `src/dot_ddl/config.rs:275-278`, gh#30 tracked-skip) → openspec
   changes against `bootstrap`, `version-management`, `dot-ddl`, `health` specs.

