# consistency delta

## Purpose

Fleet-wide consistency checks that need a whole repo (or the whole
fleet) in view: whether generators have converged, whether declared
artifacts have a producer and a consumer, and whether derived artifacts
report their age honestly.

## ADDED Requirements

### Requirement: consistency checks never mutate the working tree

`ddl gates consistency` SHALL run every check in a scratch copy and
SHALL leave the selected repository's working tree byte-identical.

#### Scenario: the source tree is untouched

- **WHEN** the gate runs on a repository with any set of checks
- **THEN** a tree hash taken before and after SHALL be equal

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

### Requirement: a derived artifact must not appear fresher than its sources

For declared derivation edges, the gate SHALL report an artifact that
appears fresher than a chain of its sources allows, naming the artifact
and the segment that hides the age.

#### Scenario: a chain that hides age is reported

- **WHEN** a declared derived artifact appears fresher than a chain of
  its sources allows
- **THEN** the gate SHALL emit one finding naming the artifact and the
  segment that hides the age

#### Scenario: an exhausted chain walk is not clean

- **WHEN** the chain walk reaches its depth or time budget
- **THEN** the gate SHALL report `unknown` with the explored scope
- **AND** SHALL NOT report the chain as passing
