# Design

## Context

- **Blocks ddl writes today.** ddl writes three root blocks: `DDL` (a command
  list, `src/lib.rs:89-116`), `SESSION-PROTOCOL` (the close ritual,
  `src/lib.rs:61-87`) and `BEADS-SEMANTICS` (`src/installer/init.rs:301`).
  All three are appended at end of file and rewritten in place on drift.
- **Blocks other tools write.** The other root blocks come from each tool's
  own init:
  - `BEGIN BEADS INTEGRATION` from bd, which is external;
  - `WAI` and `WAI:REFLECT:REF` from wai;
  - `DONT`, `ah:managed` and `PODRAS` from dont, ah and podras.

  Genesis-built tools (wai, dont, ah, podras) end their blocks with a
  provenance footer naming generator, version and sha. bd does not: its
  markers carry only a format version and a hash (`v:1 profile:minimal
  hash:ca08a54f`). Blocks therefore cannot be ordered by version in general.
- **Always-on rules inside foreign blocks.** Several tool blocks contain rules
  that must apply in every session, for example wai's "Push, deploy, or
  release — always get explicit authorization" (`AGENTS.md:127`), podras's
  "Never silently change focus or unpark an item" (`AGENTS.md:72`) and bd's
  session-completion rules.
- **No dedup across blocks.** `ddl.repo.blocks` (`repo_checks.rs:195`) checks
  only that blocks are present, so duplicates go unnoticed. This repository
  shows the result: two BEADS blocks in `AGENTS.md` with hashes `ca08a54f` and
  `7510c1e2`, and a third copy in `CLAUDE.md`.
- **Prose outside blocks.** Hand-written sections live outside blocks
  (Behavioral Constraints, Primary Objective). They belong to the repository
  owner, not to ddl.

See proposal.md for the measurements and the measurement gate.

## Goals / Non-Goals

**Goals:**
- Root instructions small enough to read every session, holding every rule
  that must apply every session.
- Tool detail that matches the tool version which runs.
- One writer for everything under `.ddl/agents/` and the root block.

**Non-Goals:**
- Rewriting what tools say about themselves. Guides are copied or captured,
  never edited.
- Harness-specific lazy loading, such as nested `AGENTS.md` files that some
  harnesses load only when touching a subdirectory. Agents rarely open files
  under `.ddl/`, so an explicit index is the trigger instead.

## Decisions

### D1. The always-on rules stay inline; only tool detail moves out

The root block keeps:

1. orientation: `ddl status`;
2. the tracker rule: use `bd`;
3. the quality gate: `just ci`;
4. the session-close ritual, verbatim, because agents copy command lines
   literally;
5. each re-homed tool's always-on lines, verbatim, under the tool's name.

Everything else moves to guides. The retrospective numbers in proposal.md
(13 % vs 89 % commit rate) are why the ritual is not behind an index.

**Where a tool's always-on lines come from.** ddl does not decide which of a
tool's rules matter, because that would mean editing what tools say about
themselves. The rule is:

- an owned tool declares its lines in the `always` section of its
  `agents-doc` output;
- for external tools (bd, openspec), ddl's registry owns the lines, as it
  already owns `BEADS-SEMANTICS`;
- a tool with neither keeps its whole block in the root until it ships
  `agents-doc`. The root shrinks only as fast as tools declare what must stay
  visible, and that is deliberate.

**Alternative considered: an index-only root.** Rejected; it would risk
exactly that drop.

**Alternative considered: ddl extracts imperative lines (MUST, NEVER) from
captured blocks.** Rejected as a heuristic that would rewrite tool text
silently.

### D2. The guide source contract is `<tool> agents-doc`

- **Contract:** the tool prints markdown to stdout and exits 0. The output may
  start with a `trigger: <text>` line and may contain one
  `<!-- always -->` … `<!-- /always -->` section. The trigger becomes the
  index line, and the `always` section is copied into the root block.
- **Version match:** ddl calls the tool through the environment
  (`add-tool-environments`), so the guide matches the locked version.
- **Fallback:** for tools without the contract, ddl captures the block the
  tool's init wrote.
- **Why stdout:** the subprocess-protocol rule. ddl never links tools and
  never asks them to know ddl's paths.
- **Alternative considered: an env var such as `DDL_AGENTS_DIR`** that tools
  write into. Rejected; it spreads path knowledge into every tool and cannot
  be applied to bd.

### D3. Re-homing is `ddl agents sync`, which init runs after each tool's init

- **Command:** `ddl agents sync`. It parses root `AGENTS.md`/`CLAUDE.md` with
  the genesis managed-block parser, extracts the eligible blocks it does not
  own, writes them to the tool's guide, and renders the root block.
  `ddl init` calls it after each tool's init command in the cascade.
- **Separate from `ddl migrate`.** `ddl migrate` relocates tool state as one
  commit on a clean tree (`relocate-tool-state-into-dot-ddl`). Re-homing
  edits text that a human should review before committing, so it leaves a
  working-tree diff. One command with both contracts could not satisfy
  either.
- **Nested markers:** bd's `BEGIN BEADS INTEGRATION` block sits inside a
  `BEADS:START` wrapper in some repositories. The outermost marker pair owned
  by the tool is the unit moved.
- **Self-healing:** a tool that re-inserts its block (`bd init`, `wai init`)
  is re-homed on the next ddl run, and doctor flags it in between.
- **Conflicts:** blocks cannot be ordered by version (bd has none), so ddl
  picks no winner. Conflicting duplicates stay where they are, and every
  variant goes to `<tool>.conflict.md` labeled with its file and line.
  Doctor warns until a human deletes all but one.

### D4. The budget is 4 KB, enforced at render time

- **Why 4 KB:** today's `SESSION-PROTOCOL` block is about 1 KB. Four always-on
  sections plus an index of about 12 guides fit in about 3 KB. That leaves
  about 1 KB for tools' always-on lines, enough for a few lines each from
  wai, podras and bd.
- **Enforcement:** failing at render time stops the block from regrowing. The
  error lists each section's size, so the owning tool can trim its `always`
  section.
- **Blocks kept in the root** (tools without an always-on source) are outside
  the budget, like prose. They are reported by doctor as informational.
- **Repository prose:** it is not counted. It belongs to the repository owner,
  and doctor reports only total file size as advisory.

### D5. `CLAUDE.md` becomes an import, never a copy

Claude Code resolves `@AGENTS.md` imports. Other harnesses that read
`CLAUDE.md` see a harmless one-line reference. Unique prose in `CLAUDE.md`
blocks the rewrite, because deleting owner-written text without a review is
the DDL-0p6t failure class.

## Risks / Trade-offs

- **[Risk] Agents skip guides they should read.** → Index triggers are
  phrased as actions ("before creating or closing issues"). The measurement
  gate catches regressions before fleet rollout.
- **[Risk] External tools keep re-inserting blocks** (bd on every
  `bd init`/`bd setup`). → Re-homing in the cascade plus a doctor warning.
  Upstream bd is out of our control.
- **[Risk] Guides go stale if `ddl sync` is not run after a manual lock
  edit.** → Doctor compares the footer version with the resolved version.
- **[Trade-off] Captured guides carry the version that wrote the block, not
  necessarily the locked version.** → The footer label says so (`captured`),
  and the version-change rule regenerates it.

## Migration Plan

1. **Upstream first.** Ship the `agents-doc` `always` section in wai and
   podras, and the registry-owned bd lines in ddl. Without them, re-homing
   moves almost nothing.
2. **Pilot repositories.** Run `ddl agents sync` in dulce-de-leche (which has
   the duplicate BEADS blocks), wai and one consumer repository that is not an
   `add-tool-environments` canary. Commit the result for review.
3. **Measure.** Apply the gate defined in proposal.md: minimum sample, a
   control group, and no other DDL-5e98 change in pilot repositories during
   either window.
4. **Fleet.** If the gate passes, run `ddl agents sync` per repository
   through the normal PR flow. If it fails, revert the pilot commits; the old
   blocks are restorable from git.
5. **Remaining tools.** File `agents-doc` tickets for the other owned tools;
   as each ships, its block leaves the root and its guide flips from
   `captured` to `agents-doc` on the next sync.
