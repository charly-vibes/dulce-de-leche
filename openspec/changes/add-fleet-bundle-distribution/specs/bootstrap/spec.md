# bootstrap delta

## Purpose

Wire the fleet bundle into the install flow as the preferred source, preserving
the existing verification discipline (DDL-yts / DDL-wof / DDL-9x4.11.1), the
fallback chain, and idempotence.

## ADDED Requirements

### Requirement: Bundle-preferred provisioning

`ddl init` and multi-tool provisioning SHALL attempt the fleet bundle first when
it exists for the running ddl release and platform. Single-tool
`ddl install <tool>` SHALL fetch that tool's release directly (the bundle only
if already cached in the staging dir). Per-tool direct fetch SHALL follow for
any tool missing from the bundle or refused by bundle verification, and after a
bundle-level transport failure. Cargo/npm fallbacks remain last and unchanged.

#### Scenario: clean-room init provisions from one fetch

- **WHEN** `ddl init --yes --gates` runs on a clean machine with network access
  and the fleet bundle exists
- **THEN** every bundle-eligible tool SHALL be provisioned from the single
  bundle fetch, each verified per its manifest digests and origin-scoped policy,
  and the run SHALL record per-tool verification results as today

#### Scenario: single-tool install does not fetch the bundle

- **WHEN** `ddl install bd` runs with no cached bundle
- **THEN** bd SHALL be fetched directly via its own release path; the fleet
  bundle SHALL NOT be downloaded for this invocation

#### Scenario: per-tool bundle failure isolates to that tool

- **WHEN** one tool's embedded archive fails digest verification
- **THEN** only that tool SHALL fall back to direct fetch; all other tools SHALL
  continue provisioning from the bundle; the run SHALL NOT fail outright unless
  the fallback also fails (existing partial-failure semantics)

#### Scenario: full fallback chain preserved

- **WHEN** the bundle is absent
- **THEN** install SHALL use direct per-tool fetch, then cargo/npm fallbacks, in
  the current order with current labels

### Requirement: Install idempotence unchanged

Bundle-preferred provisioning SHALL remain idempotent: re-running init SHALL NOT
re-download or re-stage tools whose installed versions match the pins, whether
they were installed from a bundle or directly.

#### Scenario: re-run skips installed tools

- **WHEN** `ddl init --yes` re-runs after a successful bundle-preferred install
- **THEN** no tool SHALL be re-downloaded, and `.ddl/manifest.json` SHALL be unchanged
