# Design: add-fleet-bundle-distribution

## Context

ddl's installer is already binary-first with a verified-download pipeline
(`src/installer/{download,staging,provenance,install}.rs`): tag-pinned URLs,
budget-capped streaming, checksum policy (DDL-yts), publisher identity via
provenance.json (DDL-wof), origin-scoped channels (DDL-9x4.11.1), safe
extraction to `.ddl/bin`. Eight fleet repos already emit provenance.json plus a
wild contract bundle in their release workflows (DDL-9x4.2–.9). The bundle
reuses all of it; nothing here changes trust semantics.

Constraints honored: subprocess protocol untouched (no linking — design.md:21/47,
AGENTS.md:174); tool identities/CLIs untouched; per-tool release cadence
untouched (bundle pins are defaults); install idempotence preserved
(`src/commands/init.rs` skip-if-pinned logic).

## Goals / Non-Goals

- Goal: one-fetch provisioning; fewer network dependencies at bootstrap; a
  single vouching artifact per ddl release.
- Non-Goal: replacing per-tool releases (they remain the source of truth);
  offline installs; unified launcher; any version-resolution logic beyond the
  existing pins.

## Decisions

### D1 — Reference archives, do not repack
The bundle contains each tool's release archive **byte-for-byte** (downloaded
from the tool's own release into the bundle at build time). Consequence: every
existing per-tool check (checksums.txt, provenance.json, contract digest)
verifies identically on embedded bytes. No tool-format knowledge is added.

### D2 — Manifest is canonical, minimal, and provenance-covered
`fleet-manifest.json`: `{"bundle_version": 1, "ddl_version": …, "target": …,
"tools": {"<tool>": {"version", "archive_sha256", "checksums_txt_sha256",
"provenance_json_sha256"?, "contract_sha256"?}}}` — canonical JSON (sorted keys),
hashed into ddl's release provenance.json so manifest tampering is caught by the
existing DDL-wof check before any per-tool work. Deterministic build: digests
are computed from fetched artifacts; two builds over identical inputs yield
identical manifests.

### D3 — Verification order (fail-closed, per-tool isolation)
1. ddl provenance check on the whole bundle asset (existing DDL-wof code path,
   `verify_release_bytes`).
2. Manifest-pin agreement with the binary's `FLEET_VERSIONS_PIN`
   (`src/manifest.rs`); disagreement → refuse that tool's entry.
3. Per tool: archive sha256 → checksums.txt digest → provenance.json digest +
   identity fields (charly-vibes origins) → contract digest (nullable).
   Failure → refuse that entry only, fall back to direct fetch for that tool,
   continue the rest (matches partial-failure semantics of init cascade).

### D4 — Build side lives in ddl's release workflow
A new job step downloads each pinned tool's release artifacts (via `gh release
download` at the pinned tag, reusing DDL-9x4's ported provenance pattern),
assembles `fleet/`, tars per target. Omitted entries: tools without release
binaries (cargo/npm provisioned) appear nowhere in the manifest — the
installer's existing fallback chain covers them (the spec is normative here;
there is no `source` field).

### D5 — Slim variant
`--no-bundle` build flag omits the bundle job and the installer treats
bundle-absence as normal (informational note only). CI consumes slim; humans get
the default.

### D6 — Installer integration point
`src/installer/install.rs` gains a pre-step: if bundle asset exists for
(ddl_version, target), fetch + verify it once, cache extracted archives in the
existing staging dir, and treat "bundle-provided archive" as the input to the
*existing* per-tool verify+stage flow (D3 per-tool checks still run). No new
verification status; labels come from the unchanged checks.

## Risks / Trade-offs

- Release size grows (~17 tool archives per target; measured before enabling by
  default — slim variant mitigates).
- ddl maintainers vouch for distribution: mitigated by D1/D2 (every byte still
  chains to the tool's own release artifacts and digests).
- Build-time cost: downloading 17 releases in the ddl release job (parallel
  fetch, budget-capped, fails the release on error — honest).

## Migration Plan

1. Land manifest format + builder behind a workflow flag; publish bundles
   without consuming them (observability release).
2. Enable installer bundle-preference in ddl's own dogfood repo first.
3. Flip default on after one clean cycle; slim variant documented.

## Open Questions

- Should `ddl upgrade --all` also prefer bundles at the pinned set when no
  tool has a newer release? (Default: no — direct fetch; revisit with real
  latency data.)
