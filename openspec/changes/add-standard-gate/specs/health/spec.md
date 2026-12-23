## ADDED Requirements

### Requirement: Fleet-standard gate

`ddl gates standard` SHALL fail when the repository has a gap against the
fleet standard that `.ddl/standard.toml` does not validly accept. It SHALL
judge only checks decided by committed content.

#### Scenario: Unaccepted gap

- **WHEN** a repo check reports a gap with no acceptance
- **THEN** the gate names the check and its fix and exits with code 1

#### Scenario: Expired or excessive acceptance

- **WHEN** an acceptance is past its `until` date, runs more than 180 days
  out, or has an empty reason
- **THEN** the gate exits with code 1

#### Scenario: Fixed gap still listed

- **WHEN** an acceptance names a check that passes
- **THEN** the gate exits with code 1 and asks for the entry to be deleted

#### Scenario: Malformed file

- **WHEN** `.ddl/standard.toml` does not parse
- **THEN** the gate reports an error instead of assuming no acceptances

#### Scenario: Fleet report

- **WHEN** user runs `ddl gates standard --fleet <dir>`
- **THEN** every git checkout directly under the directory is reported
- **AND** a repo that is not enrolled, has a problem, or has a declared git
  hook that does not run makes the command exit with code 1

### Requirement: Dead hook detection

`ddl doctor` SHALL warn when a hook declared in `lefthook.yml` has no
executable shim that calls lefthook in the effective hooks directory.

#### Scenario: Shim owned by another tool

- **WHEN** the hooks directory holds a shim that never calls lefthook
- **THEN** doctor names the hook as not running and suggests
  `lefthook install --force`

## MODIFIED Requirements

### Requirement: Repository Instrumentation Check

The `ddl doctor` repository checks SHALL verify that each tool used by the
repository publishes its own agent-instruction artifact, and SHALL NOT require
any tool to reproduce an artifact that tool has retired.

Each check entry SHALL declare what the tool publishes — a managed block in
`AGENTS.md` or a published artifact path — and SHALL be evaluated only when
the repository uses that tool, defined entirely by COMMITTED content: git
tracks a file under the tool's own directory (`openspec/`, `.wai/`,
`.beads/`) or under its `.ddl/` store, or the tool is pinned in a TRACKED
`versions.ddl.toml` or `.ddl/tools.toml`. Usage SHALL NEVER be decided by
untracked machine-local directories or files, so a working copy and a fresh
clone of the same commit produce identical findings (DDL-3jm9.4).

#### Scenario: Block-publishing tool is missing its block

- **WHEN** the repository uses a tool that owns a managed block (ddl, wai,
  beads) and `AGENTS.md` does not contain that tool's block markers
- **THEN** doctor reports a warning naming the tool and the command that
  writes the block
- **AND** the finding stays a warning; `ddl doctor`'s exit code is unchanged

#### Scenario: Artifact-publishing tool is present

- **WHEN** the repository contains `openspec/config.yaml`
- **THEN** the openspec instrumentation check passes with no warning
- **AND** no managed block is required

#### Scenario: Legacy openspec layout is reported as migration, not failure

- **WHEN** `openspec/project.md` exists and `openspec/config.yaml` does not
- **THEN** doctor reports a warning stating that the layout is legacy, naming
  `openspec update` and the `project.md` → `config.yaml` migration
- **AND** the fix hint does not name `ddl init`

#### Scenario: Hybrid openspec layout

- **WHEN** both `openspec/project.md` and `openspec/config.yaml` exist
- **THEN** the instrumentation check passes on the artifact
- **AND** doctor emits an advisory that `config.yaml` is authoritative and
  `project.md` is stale migration input

#### Scenario: Tool not used by this repository

- **WHEN** git tracks neither a file under the tool's directory or `.ddl`
  store, nor a tracked pin for it
- **THEN** doctor emits no finding for that tool

#### Scenario: Untracked tool directory does not scope a check

- **WHEN** the working copy contains the tool's directory (e.g. an ignored
  `.beads/`) but git tracks no file under it and no tracked pin names the tool
- **THEN** doctor emits no finding for that tool, matching a fresh clone

#### Scenario: Tracked pin scopes a check

- **WHEN** `versions.ddl.toml` is tracked and pins a tool whose directory is
  absent
- **THEN** the instrumentation check for that tool is evaluated (and reports
  the missing artifact)

#### Scenario: Tool used but not installed

- **WHEN** the repository uses openspec and the `openspec` binary is not
  reachable on PATH
- **THEN** doctor reports the artifact state together with "tool not
  installed"
- **AND** emits no fix hint that requires the missing binary

#### Scenario: A retired block is never demanded

- **WHEN** the repository's `AGENTS.md` contains no `OPENSPEC:START` block
- **THEN** no warning is produced for its absence, whether the repository is
  on the legacy or the artifact openspec layout
