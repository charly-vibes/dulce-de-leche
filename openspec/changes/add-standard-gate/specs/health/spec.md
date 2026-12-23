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

#### Scenario: Untracked tool directory does not scope a check

- **WHEN** the working copy contains the tool's directory (e.g. an ignored
  `.beads/`) but git tracks no file under it and no tracked pin names the tool
- **THEN** doctor emits no finding for that tool, matching a fresh clone

#### Scenario: Tracked pin scopes a check

- **WHEN** `versions.ddl.toml` is tracked and pins a tool whose directory is
  absent
- **THEN** the instrumentation check for that tool is evaluated (and reports
  the missing artifact)
