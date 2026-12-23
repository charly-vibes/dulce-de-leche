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
