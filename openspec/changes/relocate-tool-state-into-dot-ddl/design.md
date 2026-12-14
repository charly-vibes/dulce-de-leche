# Design

## Context

- **Legacy map.** `LEGACY_CONFIGS` (`src/dot_ddl/config.rs:302-315`) maps 8
  tools to their legacy paths. bd, openspec, incitaciones and turu are
  deliberately absent (`config.rs:311-314`), as is sad (`sad.toml`,
  `docs/ecosystem-map.md:247`).
- **Phase-1 migrate.** `ddl migrate` (`src/commands/migrate.rs`) moves only
  untracked configs and symlinks them back. Undo restores copies.
- **Tool support today.** A binary-string probe on 2026-12-14 found location
  overrides only in bd (`BEADS_DIR`, `BEADS_DB`), dont (`DONT_DIR`) and spk
  (`SPECODELIC_TOOL_PATH`, which is a tool path, not a state dir). wai, ah,
  pretender, testaruda, podras, kaya, sad and turu expose none.
- **Ignore rules.**
  - The global `~/.gitignore` ignores `.beads/` and `.ddl/**/*.db`,
    `.ddl/**/store/`.
  - This repository's `.gitignore:39-40` ignores all of `.ddl/`.
  - `src/gates/lefthook.rs:20-28` writes root `.gitignore` tool-dir entries
    and a beads negation.
- **Beads hooks.** The beads hooks live under `core.hooksPath=.beads/hooks`,
  wired per clone by `just hooks` (DDL-sl9).
- **Per-machine state.** Some tool state is never committed:
  - bd's live database (`.beads/embeddeddolt/`, ignored through
    `src/gates/lefthook.rs:28`, "The live bd database is per-machine");
  - testaruda's SQLite history;
  - pretender's caches.

  `git mv` does not see these files, and other clones hold their own copies.
- **Legacy pins file.** `versions.ddl.toml` sits at the root. After
  `add-tool-environments` it is only an import source for `.ddl/tools.toml`.

See proposal.md for motivation.

## Goals / Non-Goals

**Goals:**
- One `.ddl/` holds all relocatable tool state, as real files tracked by git
  with full history.
- No `git add -f` for any tool state.
- The same behaviour on every platform.

**Non-Goals:**
- Changing tools' internal file formats.
- Moving content or harness directories (see the Root Artifact Policy
  requirement).
- Editing the user's global gitignore.

## Decisions

### D1. Native lookup, not symlinks or ddl-mediated paths

Each owned tool adds one lookup step, in its genesis-based config resolution:
`<TOOL>_DIR` → `.ddl/<tool>/` → legacy path with a warning.

**Alternatives considered:**
- Junctions or symlinks: rejected (see the REMOVED requirement).
- ddl passing `--dir` on every call: rejected, because agents and hooks call
  tools directly. The shim covers only tools whose CLI already honours an env
  var.

### D2. The directory is named after the tool, without the dot

`.ddl/beads/` contains no `.beads` path segment, so the global `.beads/`
ignore rule no longer matches. That removes the `git add -f` tax without
touching the user's global file.

For `.ddl/`'s own data patterns, `.ddl/.gitignore` is authoritative inside
the repository. Doctor flags any outer rule that hides a committed path.

### D3. Relocation floors live in the tool registry

Each relocatable tool gains a `relocation` field in `MANAGED_TOOLS`
(`src/platform/tool.rs`) recording:

- the `.ddl/` directory name;
- an optional env var;
- the first version that supports `.ddl/<tool>/`, or `env-only` for tools
  relocatable only through the shim.

The floor is checked against the locked version from `add-tool-environments`,
never against whatever happens to be on PATH. A repository therefore never
relocates a tool whose locked binary cannot find the moved state.

The bd floor is `env-only`, so it is satisfied by any version with
`BEADS_DIR`, because the shim injects the variable.

### D4. One git commit, created by ddl

The commit is created only after every move succeeds. It contains:

- the `git mv` of each eligible tool's tracked files;
- the `.ddl/.gitignore` write;
- the removal of ddl-written root `.gitignore` lines;
- `git rm versions.ddl.toml` when `.ddl/tools.toml` declares the same
  versions. When they differ, the file stays and is reported; ddl never
  guesses which pin is right.

ddl creates the commit with message `chore(ddl): relocate tool state into
.ddl/` and a body listing tools and skips, so reviewers see a pure rename
diff (`git diff -M`).

**Order of operations.**
1. Run `git mv` on tracked files.
2. Move untracked and ignored files with a filesystem rename, which keeps a
   live database intact on the same volume.
3. Write `.ddl/.gitignore`.
4. Set `core.hooksPath` to the new hooks directory.
5. Commit.

Because step 4 precedes step 5, the relocation commit itself runs the hooks
from their new location, so no window exists in which hooks are silently
skipped (the DDL-12ar class). If the commit fails, ddl undoes steps 4 to 1 in
reverse and exits 1. `core.hooksPath` is repository-local config, not part of
the commit; ddl prints the revert command.

**Alternative considered: leave the changes staged.** Rejected; a
half-reviewed staged rename is how DDL-0p6t lost files.

### D4a. Other clones finish with `ddl migrate --local`

A clone that pulls the relocation commit receives the tracked files under
`.ddl/<tool>/`, but its own per-machine state and `core.hooksPath` still sit
at the legacy path. `ddl migrate --local` completes the move:

- it moves untracked and ignored legacy state into `.ddl/<tool>/` and sets
  `core.hooksPath`;
- it creates no commit, because nothing tracked changes;
- it refuses per tool when a destination path already exists, because
  merging databases is out of scope (D5).

Doctor's "Machine-local state left behind" failure names this command, and
the relocation commit body tells clones to run it. It replaces the
`just hooks` instruction; the `hooks` recipe is updated to the new path.

### D5. Both-locations is a failure, not a merge

If a tool's legacy and `.ddl/` directories both exist, ddl does not merge
them. Doctor fails and names both paths. Merging tool state (databases,
ledgers) is out of scope, and guessing would corrupt it.

## Risks / Trade-offs

- **[Risk] Other clones are out of date after the relocation commit.** A clone
  that pulls the commit still has the old `core.hooksPath` and its
  per-machine state at the legacy path. → `ddl migrate --local` (D4a). The
  relocation commit body names it. `ddl doctor` on the clone fails on
  left-behind state and on a `core.hooksPath` that points at a missing
  directory (an existing DDL-sl9 check, extended).
- **[Risk] Unexported bd issues in a clone.** → `--local` moves the live
  database instead of recreating it, so unexported issues survive. A
  conflicting destination stops the move for that tool instead of
  overwriting.
- **[Risk] A tool's upstream lookup ships late.** → The floor gates relocation
  per tool, so repositories relocate tool by tool as floors are met; nothing
  waits for all 12.
- **[Risk] Scripts and docs hard-code legacy paths** (`git add -f
  .beads/issues.jsonl` in the session-close ritual, justfile recipes). →
  `ddl migrate` greps tracked text files for the moved legacy paths and lists
  every hit, without rewriting them. The ritual text in ddl's root block
  (`add-progressive-agent-docs`) is rendered from the relocation state.
- **[Trade-off] Content artifacts stay at the root**, so the root is not
  minimal. It is limited to what humans read and what external tools can
  find.

## Migration Plan

1. **Pilot in this repository.** Relocate bd and dont first: they are
   env-only and work through the shim today. Verify that `bd ready`, the beads
   hooks and the session-close ritual work, and that `git add -f` is no
   longer needed.
2. **Owned tools.** Ship native lookup in owned tools in order of root
   footprint (wai, espectacular, testaruda, pretender, podras, kaya, vampiro,
   specodelic, sad, turu, genesis, funkalization). Each release raises its
   floor in ddl's registry.
3. **Fleet.** Relocate per repository through PRs as floors are met.
   `ddl doctor`'s root-clean check lists the remaining work.
4. **Rollback.** Per repository, run `git revert` on the relocation commit and
   reset `core.hooksPath`. Tools fall back to legacy paths with a warning.
