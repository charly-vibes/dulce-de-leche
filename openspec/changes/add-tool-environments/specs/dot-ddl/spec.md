# Spec Delta

## ADDED Requirements

### Requirement: Environment Files

`.ddl/tools.toml` and `.ddl/tools.lock` SHALL be committed repository files;
ddl SHALL never add them to any ignore file, and `ddl doctor` SHALL report a
failure when an ignore rule matches them.

#### Scenario: Environment files are tracked

- **WHEN** `ddl sync` writes `.ddl/tools.toml` and `.ddl/tools.lock` in a git repository
- **THEN** `git check-ignore` reports neither path as ignored

#### Scenario: Ignore rule hides the lock

- **WHEN** a repository, global, or `.ddl/` ignore rule matches `.ddl/tools.lock`
- **THEN** `ddl doctor` reports a failure naming the matching rule and its file
