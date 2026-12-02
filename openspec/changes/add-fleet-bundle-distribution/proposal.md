# Proposal: add-fleet-bundle-distribution

Related beads: DDL-ylv7 · Design survey: `.wai/projects/dulce-de-leche/research/2026-12-02-why-not-linking-and-what-linking-buys.md`

## Why

Installing the fleet still means 17 independent download paths (17 repos, cargo/npm
fallbacks, dont has no release, bd has no cargo fallback) — the exact
"dozen independent install paths" pre-ddl baseline the project exists to kill.
Recorded failures are all single-path fragility: DDL-ee3 (clean-room init broken
fleet-wide), DDL-3av (release tarballs without the exec bit), dont's placeholder
formula, bd's strict release-binary dependency. Users want install-once;
linking cannot deliver that (bd/openspec/incitaciones are Go/TS and can never be
libs — DDL-ylv7 analysis), but distribution can carry all 17.

## What Changes

- ddl's release gains a **fleet bundle** asset per target:
  `fleet-<ddl-version>-<target>.tar.gz` containing each managed tool's
  *original* release archive plus a `fleet-manifest.json` binding per tool:
  `{tool, version, archive_sha256, checksums_txt_sha256, provenance_json_sha256,
  contract_sha256}` (contract digest per DDL-bzdh when bundles exist; field
  optional/null until then).
- `ddl init` / `ddl install` gain a **bundle-preferred install path**: fetch the
  bundle once, verify the manifest against ddl's own provenance, then verify each
  embedded archive against its *original* per-tool checksums/provenance digests
  (unchanged trust chain, double-verified) before staging into `.ddl/bin`.
- Fallback to the current per-tool fetch path stays mandatory and labeled when
  the bundle is absent, stale, or fails verification; per-tool fetch results keep
  their existing `VerificationStatus` labels.
- `ddl upgrade [tool]` is unchanged: it continues to fetch that tool's latest
  release directly; bundle pins are defaults, not ceilings.
- A `--no-bundle` slim release variant (ddl binary only) for CI and
  bandwidth-constrained users.
- **BREAKING**: none — install CLI surface, manifest format, and verification
  statuses are unchanged: the bundle is a transport optimization, so labels
  remain exactly `verified` / `checksums-verified` / `unverified-authorized` per
  the DDL-yts / DDL-wof / DDL-9x4.11.1 policies (identical checks run on
  embedded bytes); `.ddl/manifest.json` gains no required fields.

Out of scope: no package resolution, no unified launcher, no linking, no change
to tool CLIs or identities (design.md:21/47, AGENTS.md:174 respected — this is
packaging, not architecture), no tap/scoop behavior change.

## Capabilities

### New Capabilities
- `fleet-bundle` — the bundle artifact format, its manifest schema, and the
  bundle-preferred install path with labeled fallback.

### Modified Capabilities
- `bootstrap` — install flow gains the bundle-preferred path and the labeled
  fallback ordering (bundle → per-tool fetch → cargo/npm fallback unchanged).
