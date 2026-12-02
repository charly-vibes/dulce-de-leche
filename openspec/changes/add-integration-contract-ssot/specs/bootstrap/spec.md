# bootstrap delta

## Purpose

Wire contract-bundle verification into the install flow (HC1) alongside the
existing fail-closed verification chain.

## ADDED Requirements

### Requirement: Contract digest recorded at install

When a tool's release bundle carries a contract digest, `ddl install` SHALL
verify it (refusal on mismatch) and record `contract_sha256` in
`.ddl/lock.json`. When no contract exists, the lock SHALL record null and the
install output SHALL carry the `Contractless` label for external origins.

#### Scenario: lock records the verified digest

- **WHEN** `ddl install testaruda` completes against a release with a valid
  contract bundle
- **THEN** the tool's lock entry SHALL contain `contract_sha256` equal to the
  manifest binding

#### Scenario: old locks stay valid

- **WHEN** `.ddl/lock.json` written by a pre-change ddl is read
- **THEN** the missing `contract_sha256` field SHALL be treated as null and no
  migration error SHALL be raised
