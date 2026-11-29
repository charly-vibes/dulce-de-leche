# Tasks: add-fleet-consistency-gates

Depends on `genesis`'s `add-artifact-contracts` (declaration surface)
and `add-regeneration-idempotence-harness` (the per-generator
guarantee); this change is the fleet-side runner.

Split into three tickets so none exceeds the one-session ceiling, and so
the check with a proven bug class lands first:

- `DDL-wdjt` — command skeleton + regeneration check (sections 1, 2)
- `DDL-kw2o` — artifact reachability (section 3)
- `DDL-x8i7` — stale derivations (section 4)
Meter: `just ci`, `ah check`, plus a timed run over the local fleet.

## 1. The command and the scratch harness

- [ ] 1.1 RED: `ddl gates consistency --repo <fixture>` runs in a temp
      copy and leaves the source tree byte-identical (asserted by a tree
      hash before/after); `--check` filters select a subset; an unknown
      check name is a usage error; a check that would need the network
      reports `unknown` and attempts no access; no `bd` invocation and no
      write into a nested repository occurs (asserted).
- [ ] 1.2 GREEN: command skeleton, scratch-copy harness, envelope
      output with per-check sections.
- [ ] 1.3 Refactor: one repo-selection path shared with `ddl doctor`.

## 2. Regeneration check

- [ ] 2.1 RED: fixture repo whose generator appends on each run yields
      one finding naming generator + artifact + both hashes; an
      idempotent generator yields none; a generator declared
      non-idempotent is reported `skipped` and never `passed`.
- [ ] 2.2 GREEN: run-twice-compare using the genesis harness; per-repo
      budget with `unknown` on expiry.
- [ ] 2.3 Docs: `docs/src/commands.md` entry; a note stating plainly
      which property this checks and which it does not.

## 3. Artifact reachability

- [ ] 3.1 RED: fixture manifest with two producers → `duplicate-producer`
      naming both; consumer with no producer → `dangling-consumer`; no
      contracts → `no-contract` advisories only, exit 0.
- [ ] 3.2 GREEN: read declarations through genesis; malformed manifest
      is a labeled error, not a finding.
- [ ] 3.3 Refactor: findings constructed through the shared finding
      builder so severity and envelope stay uniform.
- [ ] 3.4 RED/GREEN for `stale-contract` pass-through: a manifest whose
      entries predate the installed tools yields `stale-contract` here
      too (the declaration-staleness signal must reach the person
      running the gate, not only a manifest reader).

## 4. Stale derivations

- [ ] 4.1 RED: fixture where a declared artifact's last change predates
      its source's → one finding naming artifact, source and both times;
      an up-to-date edge yields none; an untracked side yields `unknown`
      for that edge (never a pass); a cycle in `derived_from` is the
      declaration error, not a finding.
- [ ] 4.2 GREEN: per-edge comparison over the defined clock (commit time,
      mtime fallback marked untracked); no chain walk needed.
- [ ] 4.3 Promotion: document the advisory→blocking procedure and wire
      it for this repo (`just ci`) first, then the fleet.
