# Tasks: add-fleet-bundle-distribution

Apply order: run `add-integration-contract-ssot` first — both changes edit
`src/installer/install.rs`; the HC1 contract wiring is the smaller diff and the
bundle path builds on the same verify+stage flow.

## 1. Manifest format and builder

- [ ] 1.1 Define `fleet-manifest.json` schema (canonical JSON, sorted keys; fields per design D2) with a schema test fixture; verify: `cargo test -p dulce-de-leche fleet_manifest` parses golden manifest
- [ ] 1.2 Implement bundle builder module: fetch pinned tool releases (`versions.ddl.toml` pins), compute digests, emit `fleet/` dir + manifest; verify: builder run against two fixture tool releases produces byte-identical manifests (determinism test)
- [ ] 1.3 Add release workflow job behind a workflow flag that assembles `fleet-<ver>-<target>.tar.gz` and attaches it (ddl consumes nothing yet); verify: tag a staging release (tagging is a release act — explicit user authorization required before this task runs), bundle asset present with provenance covering the manifest digest

## 2. Installer bundle path

- [ ] 2.1 Add bundle fetch + ddl-provenance verification pre-step in `src/installer/install.rs` (design D3 step 1–2, manifest-pin agreement against `FLEET_VERSIONS_PIN`); verify: `tests/install_policy.rs` negative fixtures — tampered manifest refuses whole bundle, mid-fetch transport failure falls back labeled (`bundle-fetch-failed`), absence stays informational
- [ ] 2.2 Per-tool embedded verification reusing existing checks (archive sha256 → checksums.txt → provenance identity → contract digest when present), per-entry refusal with fallback to direct fetch (design D3 step 3); verify: policy fixtures — tampered archive isolates fallback to that tool, others continue from bundle
- [ ] 2.3 Cache extracted archives into the existing staging dir so the unchanged per-tool verify+stage flow consumes them; no new verification status; verify: `tests/install_policy.rs` — labels remain `verified` / `checksums-verified` / `unverified-authorized`
- [ ] 2.4 Honest absence: slim/no-bundle path proceeds via direct fetch with an informational note; verify: integration test with bundle asset removed — init completes via direct fetch, exit code unchanged

## 3. Init idempotence and UX

- [ ] 3.1 Re-run skip logic honors bundle-installed tools (no re-download when versions match pins); verify: `tests/` init integration (`gates_is_idempotent_on_rerun` family) passes with bundle-sourced install
- [ ] 3.2 Surface bundle provenance in `ddl install` output (bundle version + per-tool status lines as today); verify: human + `--json` snapshot tests updated

## 4. Fleet conformance

- [ ] 4.1 Extend `tests/tool_registry_drift.rs` or add `tests/fleet_bundle.rs`: manifest tool set ⊆ registry, versions agree with `EMBEDDED_COMPATIBILITY` pins; verify: drift test red on a manifest/registry mismatch fixture
- [ ] 4.2 Dogfood: publish one staging ddl release with bundle; run `ddl init` clean-room (temp $HOME) in CI smoke — all bundle-eligible tools install from one fetch, labels correct; verify: smoke log shows single bundle fetch + per-tool verify lines

## 5. Docs and rollout

- [ ] 5.1 Document bundle behavior in `docs/src/commands.md` (install/init) + `docs/src/installation.md`; verify: `mdbook build` clean, book pages render new section
- [ ] 5.2 Flip bundle build to default (keep `--no-bundle` slim) after the 4.2 dogfood cycle is clean; tagging the flipping release requires explicit user authorization; verify: release workflow default run produces bundle; slim flag produces none

## Workflow follow-up

- After archive: dogfood sweep `ddl init --gates` in fleet repos to exercise bundle path per platform (macOS arm64 at minimum), file per-platform findings under DDL-ylv7.
- Revisit open question (upgrade --all bundle preference) with real latency data.
