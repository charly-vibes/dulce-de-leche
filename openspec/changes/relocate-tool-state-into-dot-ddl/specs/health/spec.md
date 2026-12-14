# Spec Delta

## ADDED Requirements

### Requirement: Root Clean Check

`ddl doctor` SHALL report each legacy root state path whose tool can be
relocated at its locked version, and SHALL report non-relocatable tool paths
only as informational.

#### Scenario: Relocatable legacy path

- **WHEN** `.wai/` exists at the root and wai's locked version meets its relocation floor
- **THEN** doctor warns, naming `.wai/` and `ddl migrate`
- **AND** the finding does not change doctor's exit code

#### Scenario: Tool below floor

- **WHEN** `.vampiro/` exists and vampiro's locked version is below its relocation floor
- **THEN** doctor reports an informational finding naming the floor version

#### Scenario: Legacy pins file

- **WHEN** `versions.ddl.toml` exists at the root and `.ddl/tools.toml` exists
- **THEN** doctor warns, naming `versions.ddl.toml` and `ddl migrate`

#### Scenario: Clean root

- **WHEN** every relocatable tool's state is under `.ddl/` and `versions.ddl.toml` is absent
- **THEN** the root-clean check passes
