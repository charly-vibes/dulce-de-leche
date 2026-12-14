# Spec Delta

## MODIFIED Requirements

### Requirement: Install Command

The CLI SHALL provide `ddl install <tool>` to install a single tool into the
shared tool store and record it in the current environment's lock.

#### Scenario: Install known tool

- **WHEN** user runs `ddl install wai`
- **THEN** the system detects the platform
- **AND** looks up the tool in the name mapping table (crate name)
- **AND** installs the version the environment declares (or the fleet pin when undeclared) into the shared tool store via binary download, falling back to cargo install into the store when no release binary is available
- **AND** records the version in `.ddl/tools.toml` and `.ddl/tools.lock` of the nearest environment (the global default environment outside a repository)
- **AND** updates `.ddl/manifest.json`

#### Scenario: Install unknown tool

- **WHEN** user runs `ddl install unknown-tool`
- **THEN** the system displays a "did you mean" suggestion if a similar tool name exists
- **AND** exits with code 2

#### Scenario: Reinstall already installed tool

- **WHEN** user runs `ddl install wai` and the locked version is already in the store
- **THEN** the system verifies the stored artifact against the lock
- **AND** reports "wai <version> is already installed"
- **AND** if a newer release exists, suggests `ddl upgrade wai`

#### Scenario: Install does not affect other environments

- **WHEN** user runs `ddl install wai` in repository A while repository B locks a different wai version
- **THEN** repository B's lock and the store entry it references are unchanged
- **AND** `wai` invoked in repository B still resolves to B's locked version

#### Scenario: Windows binary placement

- **WHEN** user runs `ddl install wai` on Windows
- **THEN** the release binary (`.exe`) is downloaded from GitHub releases
- **AND** placed in the shared tool store under `%LOCALAPPDATA%\ddl\`
- **AND** the `wai` shim is placed in the shims directory, with a suggestion to add that directory to `%PATH%` if not already present
