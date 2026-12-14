# Spec Delta

## Purpose

Give every repository its own declared and locked set of managed-tool versions,
served from one shared versioned store through shims, so local sessions, git
hooks and CI execute the same verified binaries.

## ADDED Requirements

### Requirement: Environment Declaration

A repository SHALL declare the managed tools it uses and their exact versions in
`.ddl/tools.toml`, keyed by the tool's registry name (`ddl`, `ah`, `bd`, …).
A declared version SHALL be an exact release version; ranges and `latest` SHALL
be rejected.

#### Scenario: Exact version accepted

- **WHEN** `.ddl/tools.toml` contains `pretender = "0.13.0"`
- **THEN** `ddl sync` accepts the entry and resolves it to that release

#### Scenario: Range rejected

- **WHEN** `.ddl/tools.toml` contains `pretender = ">=0.13"` or `pretender = "latest"`
- **THEN** ddl exits with code 2
- **AND** names the entry and states that only exact versions are accepted

#### Scenario: Legacy pins imported

- **WHEN** a repository has `versions.ddl.toml` and no `.ddl/tools.toml`
- **THEN** `ddl sync` writes `.ddl/tools.toml` with the same tool versions
- **AND** reports that the legacy file was imported and is no longer read once the new file exists

#### Scenario: Package names normalized

- **WHEN** the imported or declared file uses a crate or package name such as `dulce-de-leche`, `espectacular` or `wai-cli`
- **THEN** ddl writes the registry name (`ddl`, `ah`, `wai`) and reports each rename
- **AND** an unknown name exits with code 2 and a "did you mean" suggestion

### Requirement: Environment Lock

`ddl sync` SHALL write `.ddl/tools.lock`, a committed file recording, per tool,
the resolved version and, per supported target, the artifact source and sha256.
The lock SHALL carry an integer `schema` field.

#### Scenario: Lock records every target

- **WHEN** `ddl sync` resolves `pretender = "0.13.0"`
- **THEN** `.ddl/tools.lock` records the version and one sha256 per target the release publishes (macOS, Linux, Windows × amd64/arm64)
- **AND** records the install method, without a sha256, for targets without a release binary

#### Scenario: Locked sync refuses drift

- **WHEN** `ddl sync --locked` runs and `.ddl/tools.toml` names a version absent from `.ddl/tools.lock`
- **THEN** ddl exits with code 1 without modifying either file
- **AND** names the tool and suggests `ddl sync`

#### Scenario: Lock is deterministic

- **WHEN** `ddl sync` runs twice on an unchanged `.ddl/tools.toml`
- **THEN** the second run leaves `.ddl/tools.lock` byte-identical

### Requirement: Shared Tool Store

ddl SHALL install each locked `(tool, version, target)` once into a store under
ddl's home directory, verify it against the lock's sha256 where the lock records
one, and SHALL NOT modify a store entry after it is installed.

#### Scenario: Two repos share one artifact

- **WHEN** two repositories lock `wai = "2026.12.2"`
- **THEN** the artifact is downloaded and stored once
- **AND** both repositories execute the same stored binary

#### Scenario: Checksum mismatch refused

- **WHEN** a downloaded artifact's sha256 differs from the lock
- **THEN** ddl discards it, exits with code 1, and leaves any existing store entry untouched

#### Scenario: Offline sync with populated store

- **WHEN** the network is unavailable and every locked artifact is already in the store
- **THEN** `ddl sync` succeeds without network access

#### Scenario: Unused entries collected

- **WHEN** user runs `ddl gc`
- **THEN** ddl keeps every store entry referenced by the global default environment, or by `.ddl/tools.lock` in the working tree or on any local branch of a registered environment
- **AND** removes all other entries and reports what was removed and the space reclaimed

### Requirement: Shim Resolution

Each managed tool SHALL be reachable through a shim that resolves the nearest
`.ddl/tools.lock` by walking up from the current directory, and executes the
locked binary from the store with the original arguments, stdin, stdout,
stderr and exit code unchanged.

#### Scenario: Repository lock selects the version

- **WHEN** the cwd is inside a repository whose lock pins `bd` 1.3.4 and user runs `bd ready`
- **THEN** the shim executes the stored `bd` 1.3.4 with argument `ready`
- **AND** the exit code is the tool's exit code

#### Scenario: Nested repository wins

- **WHEN** the cwd is inside a nested repository that has its own `.ddl/tools.lock`
- **THEN** the nearest lock is used, not the outer repository's

#### Scenario: Locked version not in store

- **WHEN** the resolved lock names a version missing from the store
- **THEN** the shim exits with code 127 and a message naming the tool, the version and `ddl sync`
- **AND** does not execute any other binary for that tool

#### Scenario: Tool not in repository lock

- **WHEN** a repository lock exists and does not list the invoked tool
- **THEN** the shim exits with code 127 and suggests `ddl install <tool>`
- **AND** does not consult the global default environment

### Requirement: Dev Override

A repository SHALL be able to declare, under `[dev]` in `.ddl/tools.toml`, a
tool whose shim runs the declared incremental build and then executes the built
binary instead of the store. A dev override SHALL apply only inside that
repository and SHALL NOT write to the store.

#### Scenario: Tool repository runs its own HEAD

- **WHEN** the pretender repository declares `[dev] pretender = { bin = "target/release/pretender", build = "cargo build --release --quiet" }` and user runs `pretender check`
- **THEN** the shim runs the build command, then executes the built binary with the original arguments

#### Scenario: Build skipped on request

- **WHEN** `DDL_DEV_SKIP_BUILD=1` is set and the override binary exists
- **THEN** the shim executes the binary without running the build command

#### Scenario: Override does not leak

- **WHEN** a dev override exists in the pretender repository and the cwd is any other repository
- **THEN** `pretender` resolves to that repository's locked version

#### Scenario: Override build fails

- **WHEN** the dev override's build command exits non-zero
- **THEN** the shim exits with that code, prints the build output, and does not fall back to the store

### Requirement: Global Default Environment

ddl SHALL maintain an explicit global default environment, a lock under ddl's
home directory, used only when no `.ddl/tools.lock` exists in the cwd or any
ancestor. It SHALL be initialized from the fleet pins.

#### Scenario: Outside any repository

- **WHEN** the cwd has no `.ddl/tools.lock` in any ancestor and user runs `wai status`
- **THEN** the shim executes the version locked in the global default environment

#### Scenario: Explicit global target

- **WHEN** user runs `ddl install --global wai` or `ddl upgrade --global wai` from any directory
- **THEN** ddl changes only the global default environment's declaration and lock

#### Scenario: Tool absent everywhere

- **WHEN** no repository lock applies and the global default environment does not list the invoked tool
- **THEN** the shim exits with code 127 and suggests `ddl install --global <tool>`

### Requirement: Lock Schema Compatibility

Shims SHALL read every lock schema up to the newest they know and SHALL refuse a
newer schema with a remediation message. Shims SHALL NOT be selected by a
repository lock: the `ddl` entry in a lock selects the `ddl` binary a shim runs,
never the resolver itself.

#### Scenario: Newer lock schema

- **WHEN** a shim built for lock schema 1 reads a lock declaring `schema = 2`
- **THEN** it exits with code 1, names both schema numbers and suggests `ddl upgrade --global ddl`, which refreshes the shims

#### Scenario: Repository locks a different ddl

- **WHEN** a repository locks `ddl = "0.14.0"` and user runs `ddl status`
- **THEN** the shim resolves the lock with its own resolver and executes stored ddl 0.14.0

### Requirement: Environment Commands Run on the Resolver

`ddl sync`, `ddl install`, `ddl upgrade` and `ddl gc` SHALL always execute in
the resolver's own ddl, whatever `ddl` version the repository locks. A lock's
`ddl` entry SHALL NOT be below the first release that implements this
capability.

#### Scenario: Older ddl locked

- **WHEN** a repository locks an older `ddl` and user runs `ddl sync`
- **THEN** the resolver's ddl performs the sync; the locked ddl is not executed

#### Scenario: ddl below the environment floor

- **WHEN** `.ddl/tools.toml` declares a `ddl` version below the environment floor
- **THEN** `ddl sync` exits with code 1 without writing the lock, naming the floor and `ddl upgrade ddl`

### Requirement: Shim PATH Precedence

`ddl init` and `ddl sync` SHALL install the shims and ensure the shims directory
precedes every other directory that contains a managed tool binary on PATH, in
interactive shells and in CI, and ddl SHALL report when it does not.

#### Scenario: Shadowing directory ahead of shims

- **WHEN** PATH lists `~/.cargo/bin` before the shims directory and `~/.cargo/bin` contains `pretender`
- **THEN** `ddl doctor` reports a failure naming both directories and the line to add to the shell profile

#### Scenario: Init offers the profile line

- **WHEN** user runs `ddl init` and the shims directory is not first among tool directories on PATH
- **THEN** ddl prints the exact PATH line for the detected shell and, with `--yes`, appends it to the shell profile idempotently

#### Scenario: CI runner

- **WHEN** `ddl sync --locked` runs with `GITHUB_PATH` set
- **THEN** ddl appends the shims directory to the file named by `GITHUB_PATH`, so later steps resolve tools through the shims
- **AND** without `GITHUB_PATH` in a non-interactive run, ddl prints an `export PATH=` line on stderr

### Requirement: Fleet Pins Source

ddl SHALL obtain the fleet pins from the published fleet pins file, falling back
to a cached copy and then to the copy embedded in the resolver's ddl. The
resolver's view is the reference; a repository-locked ddl never defines it.

#### Scenario: Published pins newer than embedded

- **WHEN** the published fleet pins name `wai = "2026.12.9"` and the resolver's embedded copy names `2026.12.2`
- **THEN** ddl uses `2026.12.9` and refreshes the cache

#### Scenario: Offline

- **WHEN** the network is unavailable
- **THEN** ddl uses the cached fleet pins, or the embedded copy when no cache exists, and labels the source in `--json` output

### Requirement: Fleet Lockstep Policy

A repository lock SHALL equal the fleet pins for every tool both list, unless
`.ddl/tools.toml` declares the divergence under `[diverge]` with a reason.
`ddl upgrade` SHALL move tools to the fleet pins unless `--latest` is given.

#### Scenario: Undeclared divergence

- **WHEN** a repository locks `wai = "2026.11.17"` and the fleet pins name `2026.12.2` with no `[diverge]` entry
- **THEN** `ddl doctor` warns, naming the tool, both versions and `ddl upgrade wai`

#### Scenario: Declared divergence

- **WHEN** `.ddl/tools.toml` contains `[diverge] wai = "pipeline schema change pending DDL-xyz"`
- **THEN** doctor reports the divergence as informational with the recorded reason

#### Scenario: Canary upgrade

- **WHEN** user runs `ddl upgrade wai --latest --reason "canary 2026.12.9"`
- **THEN** ddl locks the latest wai release and writes `[diverge] wai = "canary 2026.12.9"`
- **AND** `ddl upgrade wai --latest` without `--reason` exits with code 2

#### Scenario: Divergence resolved

- **WHEN** the fleet pins reach the version a `[diverge]` entry locks
- **THEN** the next `ddl upgrade` or `ddl sync` removes the `[diverge]` entry and reports it
