# Spec Delta

## Purpose

Keep a repository's root agent instructions to one small ddl-owned block of
always-on rules, and serve each tool's detailed instructions on demand from
version-matched per-tool guides.

## ADDED Requirements

### Requirement: Root Instruction Block

Root `AGENTS.md` SHALL contain one ddl-managed block, at most 4 KB, holding
ddl's always-on rules (orientation, tracker, quality gate, session-close ritual
verbatim), each re-homed tool's always-on lines under the tool's name, and the
guide index.

#### Scenario: Single block after init

- **WHEN** user runs `ddl init` in a repository whose `AGENTS.md` has `DDL`, `SESSION-PROTOCOL` and `BEADS-SEMANTICS` blocks
- **THEN** `AGENTS.md` contains one ddl-managed block that includes the session-close ritual text
- **AND** the three former blocks are gone

#### Scenario: Tool always-on lines inline

- **WHEN** wai's guide source declares an always-on section containing "Push, deploy, or release — always get explicit authorization"
- **THEN** that line appears verbatim in the root block under a `wai` heading

#### Scenario: Budget exceeded

- **WHEN** the rendered root block would exceed 4 KB
- **THEN** `ddl agents sync` exits with code 1, names each section by size (ddl rules, each tool's always-on lines, index), and writes nothing

#### Scenario: Prose outside blocks preserved

- **WHEN** `AGENTS.md` contains hand-written sections outside managed blocks
- **THEN** those sections are byte-identical after `ddl agents sync`

#### Scenario: Idempotent rendering

- **WHEN** `ddl agents sync` runs twice
- **THEN** the second run leaves `AGENTS.md` byte-identical

### Requirement: Tool Guides

For each managed tool the repository uses, ddl SHALL maintain
`.ddl/agents/<tool>.md` ending with a provenance footer naming the generator,
the tool version, the guide source (`agents-doc` or `captured`) and a content
sha.

#### Scenario: Guide from the tool's own contract

- **WHEN** the environment resolves `wai` to a version that implements `wai agents-doc`
- **THEN** `.ddl/agents/wai.md` holds that command's guide section plus a footer with `source=agents-doc` and the resolved version

#### Scenario: Captured guide

- **WHEN** a tool does not implement `agents-doc` and its init wrote a managed block
- **THEN** the guide holds that block's content with `source=captured` and the tool version that wrote it, when known

#### Scenario: Version change refreshes guide

- **WHEN** the environment's locked version of a tool changes
- **THEN** the next `ddl sync` or `ddl agents sync` regenerates that tool's guide
- **AND** `ddl doctor` warns while a guide's footer version differs from the resolved version

### Requirement: Always-On Sources

A tool's always-on lines SHALL come from the `always` section of its
`agents-doc` output or, for tools ddl cannot change (bd, openspec), from lines
ddl's registry owns for that tool. A tool with neither source SHALL keep its
block in the root.

#### Scenario: Owned tool without agents-doc

- **WHEN** podras does not implement `agents-doc` and its `PODRAS` block contains "Never silently change focus or unpark an item"
- **THEN** `ddl agents sync` leaves the `PODRAS` block in root `AGENTS.md` unchanged
- **AND** `.ddl/agents/podras.md` is a captured copy listed in the index

#### Scenario: External tool with registry lines

- **WHEN** root `AGENTS.md` holds a `BEGIN BEADS INTEGRATION` block
- **THEN** the block moves to `.ddl/agents/bd.md`
- **AND** the root block carries ddl's registry-owned bd lines (tracker storage semantics, session-close export)

### Requirement: Guide Index

The root block SHALL list every guide in `.ddl/agents/` with a one-line
read-when trigger and its path, and SHALL list no guide that does not exist.

#### Scenario: Index matches guides

- **WHEN** `.ddl/agents/` contains `bd.md`, `wai.md` and `openspec.md`
- **THEN** the index lists exactly those three with their triggers

#### Scenario: Trigger source

- **WHEN** a guide is produced by `agents-doc`
- **THEN** its index trigger is the tool's declared trigger line; for captured guides it is ddl's registry default for that tool

### Requirement: Block Re-homing

`ddl agents sync`, which `ddl init` runs, SHALL move each foreign managed block
in root `AGENTS.md` or `CLAUDE.md` into its tool's guide when the tool has an
always-on source, keep one copy per tool, and SHALL NOT re-home conflicting
duplicates.

#### Scenario: Duplicate identical blocks

- **WHEN** root `AGENTS.md` contains two identical BEADS blocks
- **THEN** both are removed from the root and one copy becomes the `bd` guide

#### Scenario: Conflicting duplicates

- **WHEN** two BEADS blocks with different content exist in `AGENTS.md` and `CLAUDE.md`
- **THEN** ddl leaves both blocks in place and writes every variant, labeled with its file and line, to `.ddl/agents/bd.conflict.md`
- **AND** `ddl doctor` warns until only one variant remains

#### Scenario: Tool re-inserts its block

- **WHEN** a tool's init command writes its block into root `AGENTS.md` during the init cascade
- **THEN** ddl re-homes it before the cascade finishes, provided the tool has an always-on source

#### Scenario: Re-homing leaves no commit

- **WHEN** `ddl agents sync` changes files
- **THEN** it leaves the changes in the working tree for review and creates no commit

### Requirement: Harness Entry Files

ddl SHALL make `CLAUDE.md` consist of the single line `@AGENTS.md`, unless
`CLAUDE.md` holds content outside managed blocks that is absent from
`AGENTS.md`; then ddl SHALL leave it unchanged and report the differing lines.

#### Scenario: CLAUDE.md reduced to import

- **WHEN** `CLAUDE.md` contains only managed blocks, all of them re-homed or duplicated in `AGENTS.md`
- **THEN** after `ddl agents sync` it contains exactly `@AGENTS.md` and a trailing newline

#### Scenario: Unique prose protected

- **WHEN** `CLAUDE.md` contains a hand-written section not present in `AGENTS.md`
- **THEN** `ddl agents sync` leaves `CLAUDE.md` unchanged
- **AND** reports the section heading and suggests moving it into `AGENTS.md`
