# Spec Delta

## MODIFIED Requirements

### Requirement: Directory Layout

The `.ddl/` directory SHALL follow a standard layout in which each relocated
tool's state lives in a real directory `.ddl/<tool>/` (or file
`.ddl/<tool>.toml`), never a symlink or junction.

#### Scenario: Standard layout after init

- **WHEN** user runs `ddl init` or `ddl init --yes`
- **THEN** the system creates `.ddl/` with the following structure:
  - `.ddl/manifest.json` — version manifest
  - `.ddl/config.toml` — ddl's own config
  - `.ddl/.gitignore` — ddl-owned split between committed and machine-local files
  - `.ddl/<tool>/` — one directory per relocated tool that the repository uses

#### Scenario: Per-tool subdirectory

- **WHEN** a tool is installed via `ddl install <tool>` and its locked version meets the tool's relocation floor
- **THEN** the system creates the corresponding real directory `.ddl/<tool>/`
- **AND** creates no legacy root path for that tool

#### Scenario: Tool below its relocation floor

- **WHEN** a tool is installed whose locked version is below its relocation floor
- **THEN** the tool keeps using its legacy root path
- **AND** no `.ddl/<tool>/` directory is created for it

### Requirement: Gitignore Convention

ddl SHALL own `.ddl/.gitignore`, which ignores machine-local data under
`.ddl/` and keeps tool state, environment files and guides committed. ddl
SHALL NOT add `.ddl/` entries to the repository's root `.gitignore`.

#### Scenario: Gitignore creation

- **WHEN** user runs `ddl init` or `ddl init --yes`
- **THEN** the system writes `.ddl/.gitignore` ignoring, at minimum:
  ```
  **/*.db
  **/store/
  **/embeddeddolt/
  install-log.json
  doctor-cache.json
  compatibility-cache.json
  manifest.json.lock
  e2e/
  gates/
  ```
- **AND** leaves the root `.gitignore` unchanged
- **AND** does not ignore `status.json`, which is committed

#### Scenario: Gitignore skip

- **WHEN** user runs `ddl init --yes`
- **THEN** the system still writes `.ddl/.gitignore`, which is ddl-owned
- **AND** does NOT modify the root `.gitignore`
- **AND** reports that root `.gitignore` entries are no longer managed by ddl

#### Scenario: Legacy root entries removed

- **WHEN** the root `.gitignore` contains ddl-written `.ddl/` data entries or the beads negation block
- **THEN** `ddl migrate` removes those ddl-written lines and reports each removal
- **AND** leaves every other line unchanged

#### Scenario: Root rule hides committed state

- **WHEN** a root or global ignore rule matches a committed `.ddl/` path such as `.ddl/beads/issues.jsonl`
- **THEN** `ddl doctor` reports a failure naming the rule and its file

## ADDED Requirements

### Requirement: Native Relocation

A relocated tool SHALL resolve its state directory as `<TOOL>_DIR`, then
`.ddl/<tool>/`, then its legacy root path with a deprecation warning. For a
tool honouring only an env var, the shim SHALL set it to `.ddl/<tool>/` when
that directory exists and the variable is unset.

#### Scenario: Env-only tool through the shim

- **WHEN** `.ddl/beads/` exists, `BEADS_DIR` is unset, and user runs `bd ready`
- **THEN** the shim executes bd with `BEADS_DIR` set to the absolute path of `.ddl/beads/`

#### Scenario: Explicit env var wins

- **WHEN** `BEADS_DIR` is already set
- **THEN** the shim does not change it

#### Scenario: Both locations present

- **WHEN** both `.ddl/wai/` and `.wai/` contain tracked files
- **THEN** `ddl doctor` reports a failure naming both paths, since the tool reads only `.ddl/wai/`

#### Scenario: Machine-local state left behind

- **WHEN** `.ddl/beads/` is tracked and `.beads/` holds only untracked or ignored files, such as `embeddeddolt/`
- **THEN** `ddl doctor` reports a failure naming the left-behind paths and `ddl migrate --local`

### Requirement: Relocation Migration

`ddl migrate` SHALL relocate every eligible tool, tracked files with `git mv`
and untracked or ignored files with a filesystem move, and commit the result
as one commit. It SHALL refuse a dirty tree and SHALL skip tools below their
floor or marked non-relocatable, reporting each skip. `ddl migrate --local`
SHALL complete the relocation in a clone that received the relocation commit.

#### Scenario: Tracked state relocated

- **WHEN** `.wai/` is git-tracked, wai's locked version meets its floor, and the tree is clean
- **THEN** `ddl migrate` moves `.wai/` to `.ddl/wai/` with `git mv`
- **AND** `git log --follow` on a moved file shows its pre-move history
- **AND** no tracked file is deleted from the repository

#### Scenario: Machine-local state moved with it

- **WHEN** `.beads/` is relocated and `.beads/embeddeddolt/` holds the live, ignored bd database
- **THEN** `ddl migrate` moves `embeddeddolt/` to `.ddl/beads/embeddeddolt/` in the same run
- **AND** `bd ready` after migration lists the same issues as before

#### Scenario: Other clone completes the move

- **WHEN** a clone pulls the relocation commit and still has untracked state under `.beads/`
- **THEN** `ddl migrate --local` moves that state into `.ddl/beads/`, sets `core.hooksPath` to `.ddl/beads/hooks`, and creates no commit
- **AND** when a destination path already exists, it moves nothing for that tool and names the conflicting path

#### Scenario: Legacy pins file retired

- **WHEN** `versions.ddl.toml` exists and `.ddl/tools.toml` declares the same tool versions
- **THEN** `ddl migrate` removes `versions.ddl.toml` with `git rm` in the relocation commit
- **AND** when the versions differ, it keeps the file and names each differing tool

#### Scenario: Dirty tree refused

- **WHEN** `git status --porcelain` is non-empty
- **THEN** `ddl migrate` exits with code 1 without moving anything

#### Scenario: Beads hooks path rewritten

- **WHEN** `.beads/` is relocated and `core.hooksPath` is `.beads/hooks`
- **THEN** `core.hooksPath` is set to `.ddl/beads/hooks` after the moves and before the relocation commit is created
- **AND** the relocation commit and every later commit run the same hooks as before

#### Scenario: Relocation commit fails

- **WHEN** creating the relocation commit fails, for example because a hook rejects it
- **THEN** ddl restores `core.hooksPath`, moves every path back, and leaves the tree as before the run
- **AND** exits with code 1 and prints the hook output

#### Scenario: Re-run is a no-op

- **WHEN** `ddl migrate` runs again after a successful relocation
- **THEN** it reports nothing to relocate and creates no commit

#### Scenario: Revert restores the layout

- **WHEN** user runs `git revert` on the relocation commit and resets `core.hooksPath` as `ddl migrate` printed
- **THEN** every tool resolves its legacy path again

### Requirement: Root Artifact Policy

ddl SHALL relocate only tool state. It SHALL NOT move human-read content
artifacts (`openspec/`, `BRIEF.md`, `BRIEF.json`, `docs/`, `CHANGELOG.md`,
`justfile`), files whose tool searches fixed locations (`lefthook.yml`), or
harness directories (`.agents/`, `.claude/`).

#### Scenario: Content stays visible

- **WHEN** `ddl migrate` runs in a repository with `openspec/` and `BRIEF.md`
- **THEN** both remain at the repository root

#### Scenario: Non-relocatable tool reported

- **WHEN** `ddl migrate` runs in a repository with `lefthook.yml`
- **THEN** it reports lefthook as non-relocatable with the reason, and does not move it

## REMOVED Requirements

### Requirement: Phase 1 Symlink Convention

**Reason**: Symlinks cannot relocate git-tracked configs (gh#30 guard; forcing it deleted 22 tracked files in DDL-0p6t), fail on Windows without developer mode, and produced the symlink incidents in `docs/src/fleet-incidents.md`. Native relocation (Phase 2) replaces it.
**Migration**: Run `ddl migrate --undo` to restore any phase-1 symlinked configs, then `ddl migrate` to relocate natively once each tool meets its relocation floor.
