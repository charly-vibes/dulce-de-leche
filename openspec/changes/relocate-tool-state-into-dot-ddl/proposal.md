# Proposal

## Why

`.ddl/` was meant to consolidate every tool's root config, as specified in
`openspec/specs/dot-ddl/spec.md` § Problem Statement. Phase 1 used symlinks,
which never consolidated anything that matters:

- **Tracked configs are skipped.** Phase 1 skips git-tracked configs (gh#30
  guard), and most tool configs are committed.
- **Forcing it broke the repo.** Forcing the move deleted 22 tracked files
  (DDL-0p6t).
- **Symlinks are fragile.** The fleet-incident log records symlink failures,
  and on Windows symlinks need developer mode.

The root therefore stayed cluttered. Measured 2026-12-14:

- **Root size.** Repositories that pin tools have 29–71 root entries, 8–19 of
  them dot-entries. This repository has 15 tool-state entries at the root:

  > `.beads/ .dont/ .espectacular/ .genesis/ .kaya/ .podras/ .pretender/
  > .testaruda/ .vampiro/ .wai/ .whisper/ pretender.toml
  > pretender-baseline.json testaruda.toml versions.ddl.toml`

- **The `.beads/` ignore tax.** The global `~/.gitignore` swallows `.beads/`.
  That caused 366 of the 616 config-location failures in 90 days of sessions.
  The workaround `git add -f .beads…` ran 1,813 times in 717 sessions, and
  still runs 74–227 times a week.

Phase 2, native relocation, is already anticipated in that spec's Design
Rationale. This change delivers it.

## What Changes

- **New: native relocation.** Each relocatable tool resolves its state
  directory in this order:
  1. its own env var (`<TOOL>_DIR`);
  2. `.ddl/<tool>/`;
  3. the legacy root path, with a deprecation warning.

  No symlinks. For tools that honour only an env var (bd with `BEADS_DIR`,
  dont with `DONT_DIR`), the shim from `add-tool-environments` sets it when
  `.ddl/<tool>/` exists.
- **New: per-tool relocation floor.** The tool registry records each tool's
  relocated directory name, env var, and the first version that supports
  relocation. `ddl migrate` relocates a tool only when the locked version
  meets its floor.
- **New: relocation as a reviewable commit.** `ddl migrate` moves each
  eligible tool in one commit. Tracked files move with `git mv`; untracked
  and ignored state, such as bd's live database, moves with a filesystem
  rename.
  - It refuses a dirty tree.
  - It rewrites `core.hooksPath` before committing, so the commit runs the
    relocated hooks, and rolls everything back if the commit fails.
  - It updates ignore rules.
  - It retires `versions.ddl.toml` once `.ddl/tools.toml` holds the same pins.
  - It is undone with `git revert`.
- **New: `ddl migrate --local`.** Other clones that pull the relocation
  commit run it to move their own per-machine state and set
  `core.hooksPath`. It creates no commit.
- **New: ddl-owned `.ddl/.gitignore`.** It splits `.ddl/` into committed
  state (tool state, `tools.toml`, `tools.lock`, `status.json`, guides) and
  machine-local data (databases, stores, caches, locks, `e2e/` and gate run
  logs). ddl stops editing the root `.gitignore` for `.ddl/` entries, and
  stops needing `git add -f`.
- **New: root artifact policy.** Human-read content stays visible at the root:
  `openspec/`, `BRIEF.md`/`BRIEF.json`, docs, `CHANGELOG.md`, `justfile`.
  Tools that cannot be relocated stay too: `lefthook.yml` (lefthook only
  searches the root and `.config/`), and harness directories (`.agents/`,
  `.claude/`).
- **New: doctor root-clean check.** It warns for each legacy state path whose
  tool supports relocation at its locked version, and is informational for
  the others.
- **REMOVED: Phase 1 symlink convention (BREAKING).** `ddl migrate` no longer
  creates symlinks. `ddl migrate --undo` remains only to restore phase-1
  symlinks before relocating.

**Affected tools:**
- relocatable now through env vars: bd, dont;
- relocatable after upstream support: wai, espectacular (ah), pretender,
  testaruda, vampiro, specodelic, funkalization, podras (`.podras/` only),
  kaya, sad, turu (repo `.whisper/`), genesis (`.genesis/`);
- never moved: openspec (content), lefthook (search path), harness
  directories.

Linux, macOS and Windows behave the same: no symlinks or junctions.

**Out of scope:**
- moving content artifacts;
- relocating external tools beyond their env vars;
- the global `~/.gitignore` itself;
- package resolution or a unified launcher;
- generating agent guides (`add-progressive-agent-docs`).

## Capabilities

### New Capabilities
<!-- none: relocation belongs to the existing dot-ddl capability -->

### Modified Capabilities
- `dot-ddl`:
  - the directory layout becomes native, with no symlinks;
  - the phase-1 symlink convention is removed;
  - the gitignore convention moves to a ddl-owned `.ddl/.gitignore`;
  - adds native relocation, relocation migration and the root artifact
    policy.
- `health`: adds the root-clean check.

## Impact

- **Code:**
  - `src/dot_ddl/{config,migrate,dir}.rs`: `LEGACY_CONFIGS` becomes registry
    data; the symlink farm is replaced by a git-mv relocation.
  - `src/commands/migrate.rs`
  - `src/platform/tool.rs`: relocation fields.
  - `src/gates/lefthook.rs`: tool-dir ignore entries move to
    `.ddl/.gitignore`; beads negation is no longer needed after relocation.
  - `src/diagnostics/repo_checks.rs`
- **Tests:** migrate fixtures with tracked configs (the DDL-0p6t case),
  per-machine state and second-clone fixtures, `core.hooksPath` rewrite and
  rollback, Windows CI.
- **Upstream tickets:** native `.ddl/<tool>/` lookup in 12 owned tools (dont
  is already env-only through `DONT_DIR`).
- **Depends on:** `add-tool-environments` (shim env injection and the locked
  version for the floor check).
- **Docs:** fleet-incidents entry closing the phase-1 symlink record,
  `docs/ecosystem-map.md` install-only exemption (`:247`), README layout
  section.
