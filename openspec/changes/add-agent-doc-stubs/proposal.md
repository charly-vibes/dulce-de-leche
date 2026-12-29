# Proposal

## Why

`add-progressive-agent-docs` fixed the root instruction dump — its proposal
measured root `AGENTS.md` averaging 12 KB (~3k tokens per session) across 83
files in 70 repositories, 75% of those bytes managed blocks, with duplicated
and contradicting blocks, and 359 commits touching these files in 90 days.
Its measurement gate also fixed the always-on rule: harnesses that never saw
the session-close ritual committed in 13% of edit sessions (omp) versus 89%
for one that did (pi), and sessions that ran `bd export` committed 95% versus
33% — so always-on lines must stay in the root block, in full.

What still churns is the per-tool detail: guides in `.ddl/agents/` are full
guide content committed per repository, regenerated whenever the locked tool
version changes, and verified for staleness by re-generation diff. Every tool
release rewrites files in every repository that pins it, and currency
checking needs the full re-obtain-and-diff machinery.

The bombadil CLI (Antithesis, pinned in tambor) solves this class for its own
agent skills: disk holds small ownership-stamped stubs, the binary holds the
content (`skill show`), currency is a `status` check, and setup/remove are
ownership-bound. The fleet already has the content-in-binary half — the
`agents-doc` print contract from `add-progressive-agent-docs` — and it has an
orchestrator: ddl installs tools and owns `.ddl/`. What is missing is
committing stubs instead of content, and the status/remove lifecycle.

Stub guides do not touch the root block, so the session-close measurement
gate is unaffected.

## What Changes

Vocabulary follows genesis change `add-aix-agent-stubs`: a **stub** is the
artifact; a **guide stub** is its project-scope instance (`.ddl/agents/`), a
**skill stub** its machine-scope instance (agent skill directories).

- **Modified: guides become stubs when a live source exists.** For a tool
  whose guide source is `agents-doc`, `.ddl/agents/<tool>.md` holds pointer
  prose (the command that prints the full guide) plus the provenance footer
  stamp: source, resolved version, and the content sha256 of that version's
  full guide. The full guide is obtained by running `<tool> agents-doc`.
  Guides with source `captured` keep full committed content — they have no
  live source to re-derive it from.
- **New: `ddl agents status`.** Per-tool currency report (`--json`): re-hash
  the resolved tool's `agents-doc` output and compare against the stub
  stamp; verdicts `current`, `stale`, `missing`, `captured`. This command is
  the enforcement point for stub currency: stubs are advisory pointers, and
  the check happens here and in doctor, which calls the same implementation.
- **Modified: doctor.** The instrumentation check is satisfied by a stub
  whose stamp matches; a stale stub is a warning naming `ddl agents sync`;
  captured guides behave exactly as `add-progressive-agent-docs` defined.
- **New: `ddl agents sync --global`.** Installs `<tool>-guide` stubs into the
  agent skill directories found on the machine (shared helper from genesis
  change `add-aix-agent-stubs`: claude, codex, copilot, cursor, gemini,
  opencode, pi, falling back to shared `~/.agents/skills`); `--dry-run` and
  `--json` supported; refuses to replace a same-named file ddl does not own
  unless `--force`. Project-scope `ddl agents sync` stays the default and
  what `ddl init` runs.
- **New: `ddl agents remove [--tool]`.** Removes ddl-installed stubs —
  project guides and global skills — and only those. Bound to the tool
  lifecycle: `ddl gc` removes the stubs of tools it garbage-collects, so
  uninstalling a tool cannot leave orphan pointers.
- **Modified: `ddl sync`.** Guide refresh on version change writes a stub
  (one tool call to hash the new guide) instead of committing full content.

## Capabilities

### New Capabilities

### Modified Capabilities
- `agent-docs`: adds the Guide Stub Form, Guide Stub Currency, Guide Stub
  Removal and Global Skill Stubs requirements. Guide Stub Form refines the
  Tool Guides requirement for live sources; the two are consolidated when
  `add-progressive-agent-docs` archives (task 5.4).
- `health`: the Repository Instrumentation Check — satisfied by a
  currency-current stub; stale stubs warn naming `ddl agents sync`; the
  delta carries every current base scenario plus the stub additions.

## Impact

- **Depends on:** genesis change `add-aix-agent-stubs` (stub format,
  ownership stamps, agent-dir discovery) — genesis-vibes must publish the
  minor version first; this change bumps the dependency.
- **Code:** `src/agent_docs.rs` (stub rendering + status/remove),
  `src/commands/agents.rs` (three subcommands), `src/diagnostics/repo_checks.rs`
  (instrumentation + currency check), `src/commands/gc.rs` (invokes stub
  removal; `src/store.rs` owns the tool-lifecycle facts),
  `src/commands/sync.rs` (stub refresh).
- **Compatibility:** guides under `.ddl/agents/` shrink to pointers —
  consumers that grep committed guide bodies must switch to running
  `<tool> agents-doc`. The guide index, root block, and re-homing behavior
  are unchanged. Captured guides are byte-compatible with today.
- **Out of scope:** changes to tool CLIs (each tool's `agents-doc` contract
  is untouched); replacing incitaciones' own skill installer; making `ddl
  init` install global stubs (opt-in via `ddl agents sync --global`).
