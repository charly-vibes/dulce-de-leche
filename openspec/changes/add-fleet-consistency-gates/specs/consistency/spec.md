# consistency delta

## Purpose

Fleet-wide consistency checks that need a whole repo (or the whole
fleet) in view: whether generators have converged, whether declared
artifacts have a producer and a consumer, and whether derived artifacts
report their age honestly.

## ADDED Requirements

### Requirement: consistency checks never mutate the working tree

`ddl gates consistency` SHALL run every check in a scratch copy and
SHALL leave the selected repository's working tree byte-identical. The
run SHALL be hermetic: no network access, no `bd` invocation, no writes
into nested repositories. A check that would require any of those SHALL
report `unknown` with the reason.

#### Scenario: the source tree is untouched

- **WHEN** the gate runs on a repository with any set of checks
- **THEN** a tree hash taken before and after SHALL be equal

#### Scenario: a check needing the network is unknown, not attempted

- **WHEN** a check would require network access to decide
- **THEN** it SHALL report `unknown` naming the requirement
- **AND** the run SHALL NOT attempt the access

### Requirement: a generator must converge

For each generator selected by declaration, the gate SHALL run it twice
and SHALL report a finding when the second run differs from the first.

#### Scenario: a two-pass generator is caught

- **WHEN** a generator changes an artifact on its second run
- **THEN** the gate SHALL emit one finding naming the generator and the
  artifact
- **AND** SHALL report both content hashes

#### Scenario: a declared non-idempotent generator is skipped, not passed

- **WHEN** a generator is declared non-idempotent
- **THEN** the gate SHALL report it as `skipped`
- **AND** SHALL NOT report it as passing

### Requirement: declared artifacts have one producer and reachable consumers

From the declarations carried by the discovery manifest, the gate SHALL
report an artifact with more than one producer and a consumed artifact
with no producer; absent declarations SHALL be advisory only.

#### Scenario: two producers of one artifact

- **WHEN** two registered tools declare the same produced artifact
- **THEN** the gate SHALL emit `duplicate-producer` naming both tools
  and the artifact

#### Scenario: a consumer with no producer

- **WHEN** a tool declares a consumed artifact that no tool produces
- **THEN** the gate SHALL emit `dangling-consumer` naming the tool and
  the artifact

#### Scenario: absent declarations are advisory

- **WHEN** a repository declares no artifact contracts
- **THEN** the gate SHALL emit `no-contract` advisories
- **AND** SHALL exit 0

### Requirement: a derived artifact must not predate its source

For every declared `derived_from` edge, the artifact's last change —
the commit time of the most recent commit touching its path, or mtime
for an untracked file, marked `untracked` — SHALL be at or after the
source's last change. Each edge is checked individually, so a chain
needs no separate walk.

#### Scenario: a stale derivation is reported with both times

- **WHEN** a declared artifact's last change is earlier than its
  source's last change
- **THEN** the gate SHALL emit one finding naming the artifact, the
  source, and both times

#### Scenario: an undeterminable time is unknown, never passing

- **WHEN** either side's last change cannot be determined
- **THEN** that edge SHALL report `unknown` with the reason
- **AND** SHALL NOT be counted as passing

#### Scenario: an up-to-date derivation is silent

- **WHEN** the artifact's last change is at or after its source's
- **THEN** no finding SHALL be emitted for that edge
