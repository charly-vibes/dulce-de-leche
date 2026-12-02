# integration-contracts delta

## Purpose

Make the wire protocol between ddl and managed tools machine-checked: tools
publish their integration surface as wild v1 contracts in release bundles; ddl
consumes them into a fleet snapshot (the SSOT) and enforces three fail-closed
constraints — install binding, upgrade accretion, registry equivalence.

## ADDED Requirements

### Requirement: Integration contract publishing convention

A managed tool's release bundle MAY carry an integration contract: a wild v1
`contract` document whose slots encode commands, flags, JSON envelope shapes,
config spans, status feed, and managed blocks, with removed surface recorded as
tombstones. The contract SHALL validate against the wild v1 schema; a release
whose contract fails `wild v1` validation SHALL fail the release.

#### Scenario: pilot contract validates

- **WHEN** testaruda's release pipeline validates its hand-authored integration
  contract with `wild v1`
- **THEN** validation SHALL pass and the bundle SHALL contain the contract with
  its digest bound in the bundle manifest

#### Scenario: invalid contract fails the release

- **WHEN** a contract declares a slot with an unknown facet or a duplicate name
- **THEN** `wild v1` SHALL refuse it and the release SHALL fail before publish

### Requirement: Demand record

ddl SHALL maintain a per-tool demand record naming the slots ddl actually
invokes and parses (subcommands, flags, envelope keypaths), stored under
`contracts/demand/` in the ddl repo and embedded into the binary with the fleet
pins.

#### Scenario: demand drives the accretion check

- **WHEN** an upgrade check runs for a tool
- **THEN** only demanded slots SHALL be judged; non-demanded removed surface
  SHALL NOT block the upgrade but SHALL be reported

### Requirement: HC1 — install binding

`ddl install` SHALL verify a contract bundle's digest against the release
manifest and record `contract_sha256` in `.ddl/lock.json`. A digest mismatch
SHALL refuse the install (fail-closed). A tool with no contract bundle SHALL
install with a labeled `Contractless` status for every origin in this change;
charly-vibes origins are expected to publish contracts as the fleet rollout
proceeds (a hard-refuse flip is out of scope), and external origins remain
labeled-only per DDL-9x4.11.1.

#### Scenario: digest mismatch refuses install

- **WHEN** the bundle's contract digest differs from the manifest binding
- **THEN** the install SHALL be refused with the offending tool named and no
  destination mutation performed

#### Scenario: contractless external tool is labeled, not blocked

- **WHEN** bd (external origin) installs without a contract bundle
- **THEN** the install SHALL succeed with the `Contractless` label in output
  and lock.json

### Requirement: HC2 — base contract resolution

The upgrade gate SHALL resolve the base contract document from the snapshot
(`.ddl/contracts/<tool>.json`) whose recomputed digest matches the locked
`contract_sha256`, with both contracts pre-filtered to the demanded slots before
the accretion call. An absent or mismatched base SHALL yield
`contract-unknown` (labeled skip) — the gate SHALL NOT fabricate a base.

#### Scenario: missing base document labels and proceeds

- **WHEN** the lock records a contract digest but the snapshot document is
  absent, or its digest disagrees with the lock
- **THEN** the upgrade SHALL proceed labeled `contract-unknown` with a `ddl
  status --refresh` remediation hint, and the result SHALL NOT be reported as
  contract-verified

### Requirement: HC2 — upgrade accretion gate

`ddl upgrade [tool]` SHALL compare the candidate contract against the resolved
base using wild's three-valued accretion relation. Verdict `Break` SHALL
refuse the upgrade with the wild report and a remediation hint; verdict
`Unknown` SHALL be reported as a labeled skip and SHALL NOT count as pass. An
explicit per-invocation override flag MAY force the upgrade; the override SHALL
be logged in the lock record.

#### Scenario: demanded slot removed refuses upgrade

- **WHEN** the candidate contract tombstones a slot the demand record demands
- **THEN** the upgrade SHALL be refused, the wild report SHALL name the slot,
  and the installed version SHALL remain unchanged

#### Scenario: unknown verdict labels and proceeds

- **WHEN** the accretion verdict is Unknown (honest gap)
- **THEN** the upgrade SHALL proceed labeled `contract-unknown` in output and
  lock.json, never reported as verified

#### Scenario: override is explicit and logged

- **WHEN** an upgrade is refused and the user passes the override flag
- **THEN** the upgrade SHALL proceed and the lock record SHALL record the
  override with the refused verdict summary

### Requirement: HC3 — registry-contract equivalence and the fleet snapshot

`ddl status --refresh` SHALL maintain the fleet contract snapshot under
`.ddl/contracts/` (one canonical contract document per tool; the SSOT for
integration surface). Registry drift tests and the doctor check
`ddl.repo.contract-fresh` SHALL verify: every registry entry with a declared
contract matches its snapshot (name, feed command, block markers), and no
snapshot references an unregistered tool.

#### Scenario: registry and contract disagree fails CI

- **WHEN** a registry entry's feed command differs from the tool's contract slot
- **THEN** the drift test SHALL fail naming both sources

#### Scenario: snapshot freshness is reported

- **WHEN** a tool releases a new contract and the snapshot is older
- **THEN** `ddl doctor` SHALL report `contract-fresh` as warn (advisory) and
  `ddl status --refresh` SHALL update the snapshot
