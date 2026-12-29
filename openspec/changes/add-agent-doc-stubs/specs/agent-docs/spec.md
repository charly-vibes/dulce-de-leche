# Spec Delta: agent-docs

## ADDED Requirements

### Requirement: Guide Stub Form

For a managed tool whose guide source is `agents-doc`, the guide
`.ddl/agents/<tool>.md` SHALL be a stub: pointer prose naming the
`<tool> agents-doc` command plus the provenance footer stamp carrying the
resolved version and the content sha256 of that version's full guide. The
full guide SHALL NOT be committed; it is obtained by running
`<tool> agents-doc`.

#### Scenario: Stub guide from the tool's own contract

- **WHEN** the environment resolves `wai` to a version that implements
  `wai agents-doc`
- **THEN** `.ddl/agents/wai.md` holds pointer prose plus a footer with
  `source=agents-doc`, the resolved version, and the content sha256 of that
  version's full guide
- **AND** the full guide content is not present in the repository

#### Scenario: Captured guide keeps full content

- **WHEN** a tool does not implement `agents-doc` and its init wrote a
  managed block
- **THEN** the guide holds that block's content with `source=captured` and
  the tool version that wrote it, when known

#### Scenario: Version change refreshes a stub

- **WHEN** the environment's locked version of an `agents-doc` tool changes
- **THEN** the next `ddl sync` or `ddl agents sync` runs that tool's
  `agents-doc` once, computes the new content sha, and writes a stub stamped
  with the new version and sha

#### Scenario: Source upgrade rewrites the guide as a stub

- **WHEN** a tool whose guide was captured newly implements `agents-doc` and
  its locked version changes
- **THEN** the next `ddl sync` or `ddl agents sync` rewrites the guide as a
  stub stamped with the new version and sha
- **AND** the full content leaves the tree, retained in git history

### Requirement: Guide Stub Currency

`ddl agents status` SHALL report per-tool currency for guides with source
`agents-doc`: run the resolved tool's `agents-doc`, hash the output, and
compare against the stub's stamped sha. Each tool SHALL report one verdict —
`current`, `stale`, `missing`, `captured` — or a not-installed annotation
when the resolved binary cannot be run. `--json` SHALL emit the same
outcomes as structured data. Stubs are advisory pointers; this check, shared
with `ddl doctor`, is the only enforcement point.

#### Scenario: Current stub

- **WHEN** the resolved tool's `agents-doc` hash equals the stamped sha
- **THEN** the tool reports `current`

#### Scenario: Stale stub

- **WHEN** the resolved tool's `agents-doc` hash differs from the stamped sha
- **THEN** the tool reports `stale`, naming the tool and the resolved version

#### Scenario: Tool binary missing

- **WHEN** the resolved tool's binary cannot be run
- **THEN** the tool is reported with its stamped state and a not-installed
  annotation instead of a currency verdict
- **AND** no fix hint requires the missing binary

#### Scenario: Missing and captured

- **WHEN** a tool has no guide file, or its guide source is `captured`
- **THEN** the verdicts are `missing` and `captured` respectively
- **AND** no tool subprocess is run for `captured` verdicts

### Requirement: Guide Stub Removal

`ddl agents remove [--tool]` SHALL remove only ddl-installed stubs: project
guides with source `agents-doc` (footer-stamped) and global skill stubs
(frontmatter-stamped). It
SHALL NOT remove captured guides, foreign skill files, or prose. `ddl gc`
SHALL remove the stubs — project and global — of every tool it
garbage-collects, so uninstalling a tool cannot leave orphan pointers.

#### Scenario: Owned stubs removed

- **WHEN** `ddl agents remove` runs
- **THEN** ddl-installed `agents-doc` stubs and global `<tool>-guide` stubs
  are deleted and the result lists them

#### Scenario: Captured guide survives

- **WHEN** a tool's guide source is `captured`
- **THEN** `ddl agents remove` leaves that guide in place and reports it as
  retained

#### Scenario: Gc removes orphaned stubs

- **WHEN** `ddl gc` garbage-collects a tool version that is the tool's last
  reference
- **THEN** the tool's stubs are removed in the same gc pass

### Requirement: Global Skill Stubs

`ddl agents sync --global` SHALL install one `<tool>-guide` stub per managed
tool with an `agents-doc` guide into each agent skill directory found on the
machine, using the shared stub helper's discovery, ownership stamps, and
collision policy. `--dry-run` and `--json` SHALL be supported. Installation
SHALL refuse to replace a same-named file ddl does not own unless `--force`
is set. Project-scope sync remains the default, and `ddl init` SHALL run only
project-scope sync.

#### Scenario: Global install writes tool-prefixed stubs

- **WHEN** `ddl agents sync --global` runs on a machine with existing agent
  directories
- **THEN** each such directory receives `<tool>-guide` stubs for every
  managed tool with an `agents-doc` guide

#### Scenario: Foreign same-name refusal

- **WHEN** a skill directory already holds `<tool>-guide` that ddl did not
  install and `--force` is not set
- **THEN** that directory is skipped and reported as foreign
- **AND** with `--force`, the file is replaced and restamped

#### Scenario: Dry-run and json

- **WHEN** `--dry-run` or `--json` is set
- **THEN** dry-run changes no files while reporting intended changes, and
  json emits the same outcomes as structured data

#### Scenario: Init stays project-scoped

- **WHEN** `ddl init` runs its agents sync step
- **THEN** only project-scope sync executes; no global skill directories are
  written
