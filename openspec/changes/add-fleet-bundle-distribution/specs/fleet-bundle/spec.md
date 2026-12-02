# fleet-bundle delta

## Purpose

One-download distribution of the managed fleet: ddl's release carries each tool's
original release archive plus a digest-binding manifest, so `ddl init` / `ddl
install` can provision every tool from a single verified artifact — without
changing the trust chain, the subprocess architecture, or per-tool release
cycles.

## ADDED Requirements

### Requirement: Fleet bundle contents

A fleet bundle SHALL be released per target triple alongside the ddl binary,
named `fleet-<ddl-version>-<target>.tar.gz`. It SHALL contain the original
per-tool release archives for every managed tool that publishes a release binary
at the pinned version, plus `fleet-manifest.json` binding, per tool: `version`,
`archive_sha256`, `checksums_txt_sha256`, `provenance_json_sha256` (charly-vibes
origins only), and `contract_sha256` (nullable until contract bundles exist —
DDL-bzdh).

#### Scenario: manifest binds every archived tool

- **WHEN** the bundle is built from the pinned fleet
- **THEN** `fleet-manifest.json` SHALL contain one entry per archived tool with
  all fields populated (`contract_sha256` may be null), and no entry for tools
  provisioned via cargo/npm

#### Scenario: external-origin tools carry checksums only

- **WHEN** a bundled tool is published outside charly-vibes (e.g. bd)
- **THEN** its manifest entry SHALL omit `provenance_json_sha256` and the
  installer SHALL apply the origin-scoped policy of DDL-9x4.11.1 unchanged

### Requirement: Bundle verification is fail-closed

The installer SHALL verify, in order: the manifest against ddl's own release
provenance (the bundle digest is hashed into it), then each embedded archive
against its manifest digests, then each charly-vibes-origin embedded
provenance.json against its digest and its DDL-wof identity fields. Any mismatch
SHALL refuse the bundle entry naming the tool; a manifest-level mismatch SHALL
refuse the whole bundle. Embedded archives SHALL be byte-identical to the
tool's published release artifacts.

#### Scenario: tampered archive refused with fallback

- **WHEN** an embedded archive's sha256 differs from its manifest binding
- **THEN** that tool's bundle entry SHALL be refused, the tool SHALL fall back to
  direct per-tool fetch, and remaining tools SHALL continue from the bundle

#### Scenario: tampered manifest refuses the whole bundle

- **WHEN** the manifest fails ddl-provenance verification
- **THEN** the bundle SHALL be refused entirely and every tool SHALL use the
  direct fetch path

### Requirement: Manifest pins agree with the binary

The bundle manifest's per-tool versions SHALL agree with ddl's embedded fleet
pins (versions.ddl.toml) of the same ddl release. Disagreement SHALL refuse the
bundle entry (fail-closed) and fall back to direct fetch for that tool.

#### Scenario: cross-release bundle refused per tool

- **WHEN** a bundle from a different ddl release presents a version that
  disagrees with the running binary's embedded pin
- **THEN** that tool's entry SHALL be refused and direct fetch SHALL be used

### Requirement: Bundle pins are defaults, not ceilings

Bundle presence SHALL NOT constrain `ddl upgrade [tool]`: single-tool upgrades
SHALL fetch that tool's latest release directly through the existing path,
regardless of bundle pin.

#### Scenario: upgrade bypasses the bundle

- **WHEN** `ddl upgrade wai` runs with a bundle present pinning wai older than
  latest
- **THEN** wai SHALL be fetched directly at latest, and the bundle SHALL be
  ignored for this operation

### Requirement: Bundle absence and fetch failure are honest

When no bundle exists (slim `--no-bundle` release, missing asset, unsupported
target) or the bundle fetch fails in transport (timeout, truncation, HTTP
error), install SHALL proceed entirely via the existing per-tool paths. The two
cases SHALL be distinguishable in output: absence is an informational note;
transport failure is a labeled warning (`bundle-fetch-failed`) — never silent,
never a hard failure.

#### Scenario: slim release installs normally

- **WHEN** the running ddl release was installed from a slim variant
- **THEN** `ddl init` SHALL use direct per-tool fetch for every tool and exit
  identically to today's behavior on success

#### Scenario: transport failure falls back labeled

- **WHEN** the bundle asset fetch times out mid-download
- **THEN** install SHALL fall back to direct per-tool fetch for every tool,
  carry the `bundle-fetch-failed` warning in output, and exit per the direct
  path's own result

### Requirement: Deterministic manifest build

Building the bundle twice from the same pin set and release assets SHALL produce
a byte-identical `fleet-manifest.json` (canonical JSON, sorted keys).

#### Scenario: rebuild reproduces the manifest

- **WHEN** the bundle build runs twice against the same tool releases
- **THEN** the two manifests SHALL be byte-identical
