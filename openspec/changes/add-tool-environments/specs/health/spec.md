# Spec Delta

## ADDED Requirements

### Requirement: Environment Check

`ddl doctor` SHALL verify that the nearest environment is executable as locked:
every lock entry is present in the store and verified where the lock records a
sha256, shims precede other
managed-tool binaries on PATH, no managed tool on PATH was installed from a
local checkout, and fleet divergence is declared.

#### Scenario: Lock entry missing from store

- **WHEN** `.ddl/tools.lock` names a version absent from the store
- **THEN** doctor reports a failure naming the tool and version and suggests `ddl sync`

#### Scenario: Clean environment

- **WHEN** every lock entry is stored, every entry with a recorded sha256 matches it, shims lead PATH, and no divergence is undeclared
- **THEN** the environment check passes
- **AND** entries without a sha256 (cargo- or npm-built) are listed as `Unverified-build`, which does not fail the check

#### Scenario: Local-checkout install detected

- **WHEN** `cargo install --list` reports a managed tool installed from a local path
- **THEN** doctor warns, naming the tool and path, and suggests a `[dev]` override in that tool's repository plus `cargo uninstall <crate>`

#### Scenario: Divergence reported

- **WHEN** the repository lock differs from the fleet pins without a `[diverge]` declaration
- **THEN** doctor warns as specified by the fleet lockstep policy
- **AND** the finding does not change doctor's exit code
