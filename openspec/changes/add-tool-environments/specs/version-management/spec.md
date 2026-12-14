# Spec Delta

## MODIFIED Requirements

### Requirement: Upgrade Command

The CLI SHALL provide `ddl upgrade` to advance the current environment's locked tool versions to the fleet pins (or, with `--latest`, to the latest compatible releases as a declared divergence), installing them into the shared tool store without changing any other environment.

#### Scenario: Upgrade all tools

- **WHEN** user runs `ddl upgrade`
- **THEN** the system reads `.ddl/tools.toml` and `.ddl/tools.lock` of the nearest environment
- **AND** obtains the fleet pins and the latest compatibility matrix
- **AND** for each tool, resolves its fleet pin version (the latest compatible release with `--latest`) and installs it into the shared tool store using the tool's install method:
  - binary-downloaded: downloads the release binary for every locked target and records its sha256
  - cargo-installed: `cargo install <crate> --version <v> --locked --root <store entry>`
  - npm-installed: `npm install <package>@<v> --prefix <store entry>`
- **AND** verifies the new version
- **AND** rewrites `.ddl/tools.toml` and `.ddl/tools.lock`
- **AND** updates `.ddl/manifest.json`
- **AND** reports which tools were upgraded and which were already up to date

#### Scenario: Upgrade single tool

- **WHEN** user runs `ddl upgrade wai`
- **THEN** the system upgrades only the specified tool's lock entry and store entry

#### Scenario: Upgrade binary-downloaded tool

- **WHEN** user runs `ddl upgrade` and a tool was installed via binary download
- **THEN** ddl fetches the release tag for the resolved version from the tool's GitHub repo
- **AND** downloads the binary for each locked target
- **AND** adds the new version to the store without removing the previous version
- **AND** updates the lock and `.ddl/manifest.json`

#### Scenario: Other environments unchanged

- **WHEN** user runs `ddl upgrade wai` in repository A
- **THEN** every other repository's lock and the store entries they reference are unchanged

#### Scenario: Fleet upgrade

- **WHEN** user runs `ddl upgrade --fleet <dir>...`
- **THEN** ddl applies the same upgrade to every environment found under the given directories
- **AND** skips tools a repository declares under `[diverge]`, reporting each skip with its recorded reason

#### Scenario: No updates available

- **WHEN** user runs `ddl upgrade` and all tools are at their resolved versions
- **THEN** the system reports "All tools are up to date"
- **AND** exits with code 0

#### Scenario: Upgrade fails

- **WHEN** an upgrade command fails for a tool
- **THEN** ddl reports the failure with the error output
- **AND** leaves that tool's lock entry at its previous version
- **AND** continues upgrading remaining tools
- **AND** exits with code 1 (partial failure)

#### Scenario: Upgrade requires network

- **WHEN** user runs `ddl upgrade` and network is unavailable
- **THEN** the system reports "⚠ Network unavailable — cannot upgrade"
- **AND** suggests `ddl version` to view installed versions
- **AND** exits with code 1
