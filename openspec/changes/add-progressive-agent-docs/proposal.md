# Proposal

## Why

Root `AGENTS.md` has become a dump of every tool's managed block. Measured
2026-12-14 across the fleet:

- **Size.** Root `AGENTS.md` averages 12 KB, about 3k tokens injected into
  every session (83 files).
- **Mostly managed blocks.** 75 % of those bytes are managed blocks: 6 blocks
  on average, up to 13 (70 git repositories).
- **Duplicates and contradictions.** 16 repositories carry duplicated block
  markers. This repository has two BEADS blocks with different hashes, and a
  third copy in `CLAUDE.md` that contradicts them on sync semantics.
- **Churn.** 75 repositories keep a separate, divergent `CLAUDE.md`, and 359
  commits touched these files in 90 days.

Each tool writes its own block into the root (bd, wai, dont, ah, podras, plus
ddl's three). The text is whatever the globally installed version wrote at
init time, which may differ from the version that runs.

**Constraint.** Instructions that are always in view change behaviour, so
progressive disclosure must not hide the always-on rules. In the 60-day
retrospective:

- omp, which never saw the close ritual, committed in 13 % of edit sessions;
  pi committed in 89 %.
- Sessions that ran `bd export` committed 95 % of the time; sessions that did
  not, 33 %.

## What Changes

- **New: one root block.**
  - `AGENTS.md` keeps a single ddl-managed block, under a size budget.
  - The block holds ddl's always-on rules: orientation (`ddl status`),
    tracker (`bd`), the session-close ritual verbatim, and the quality gate.
  - It also holds each re-homed tool's always-on lines under the tool's name.
    Examples are wai's "Push, deploy, or release — always get explicit
    authorization" and podras's "Never silently change focus".
  - It ends with an index of tool guides, each with a read-when trigger, such
    as "before creating or closing issues → `.ddl/agents/bd.md`".
  - The `DDL`, `SESSION-PROTOCOL` and `BEADS-SEMANTICS` blocks merge into it.
- **New: per-tool guides.** `.ddl/agents/<tool>.md` holds each tool's agent
  instructions with a provenance footer (tool, version, sha).
  - Each guide is produced by the version of the tool the repository's
    environment resolves (`add-tool-environments`), so guide and binary
    match.
  - Tools gain an `agents-doc` contract: print the guide to stdout, with an
    `always` section for the lines that must stay in the root.
  - Until a tool implements it, ddl captures the block the tool writes and
    labels the guide `captured`.
- **New: always-on sources gate re-homing.** A block leaves the root only
  when its tool's always-on lines have a source:
  - the tool's `agents-doc` `always` section; or
  - for external tools (bd, openspec), lines ddl's registry owns, as ddl
    owns `BEADS-SEMANTICS` today.

  A tool with neither keeps its block in the root, and its guide is only
  captured. Moving behind the index never hides a rule that has to apply in
  every session.
- **New: `ddl agents sync`.** It moves eligible foreign blocks out of root
  `AGENTS.md`/`CLAUDE.md` into guides, renders the root block, and leaves the
  changes uncommitted for review; `ddl init` runs it.
  - It collapses identical duplicates.
  - It leaves conflicting duplicates in place, with every variant written to
    a conflict file.
  - It never touches prose outside managed blocks.
  - It is separate from `ddl migrate`, which relocates tool state as one
    commit (`relocate-tool-state-into-dot-ddl`).
- **New: harness entry files.** `CLAUDE.md` becomes `@AGENTS.md`, Claude
  Code's import syntax. A `CLAUDE.md` that has prose not present in
  `AGENTS.md` is reported, not overwritten.
- **Modified: init cascade.** ddl still runs only each tool's own init
  command, but it now re-homes any block that command wrote into the root
  (**BREAKING** for the "leave other tools' artifacts alone" requirement).
- **Modified: instrumentation check.** A block-publishing tool is satisfied by
  its guide in `.ddl/agents/`. A foreign managed block in root `AGENTS.md`
  whose tool has an always-on source becomes a doctor warning that names
  `ddl agents sync`.

**Measurement gate.** Fleet rollout ships only if pilot repositories show no
drop in session-close compliance. "No drop" means two numbers:

- the share of edit sessions that commit;
- the share of sessions that run `bd export`.

How it is measured:
- **Tool:** `ddl fleet report` (DDL-9kz.5). If that command has not shipped
  by the end of the pilot, the rollout waits for it.
- **Windows:** one before the pilot and one after, each at least two weeks
  long and holding at least 100 edit sessions across the pilot repositories.
  A window is extended (up to six weeks) until it reaches that sample.
- **Control:** non-pilot repositories over the same windows. The gate is the
  difference-in-differences: for each number, the pilot change minus the
  control change must not fall by more than 5 percentage points.
- **No confounders:** no other change from epic DDL-5e98 lands in a pilot
  repository during either window.

Affects every block-publishing tool: bd, wai, dont, ah, podras and ddl. It
also affects openspec and incitaciones skills only by linking to them from
the index.

**Out of scope:**
- a `ddl close` command (filed separately);
- changes to tool CLIs beyond the `agents-doc` print contract (filed
  per-tool);
- relocating tool state directories (`relocate-tool-state-into-dot-ddl`);
- no package resolution and no unified launcher: guides describe each tool's
  own CLI.

## Capabilities

### New Capabilities
- `agent-docs`: the root instruction block and its budget, per-tool guides
  and their source contract, the guide index, block re-homing, and harness
  entry files.

### Modified Capabilities
- `bootstrap`: "Init Leaves Other Tools' Instruction Artifacts Alone" now
  allows re-homing published blocks into guides. ddl still runs no tool
  migration commands and still re-creates no retired blocks.
- `health`: "Repository Instrumentation Check" accepts guides in place of
  root blocks and reports foreign root blocks.

## Impact

- **Code:**
  - `src/lib.rs`: the three block generators merge into one root-block
    renderer.
  - `src/installer/init.rs:205-380`: block writers become a re-homing pass
    that runs after the cascade.
  - `src/diagnostics/repo_checks.rs:195`: `ddl.repo.blocks`.
  - New module for guide generation and the index.
- **Tests:** block idempotency and drift tests for the merged block; fixtures
  with duplicated and conflicting BEADS blocks (this repository is one).
- **Upstream tickets:** an `agents-doc` print command in wai, dont,
  espectacular, podras, pretender, testaruda, specodelic, kaya, sad and turu.
  bd and openspec are external: their guides are captured.
- **Depends on:** `add-tool-environments` for the version-matched guide
  source. Without it, guides come from the PATH binary and are labeled with
  that version.
