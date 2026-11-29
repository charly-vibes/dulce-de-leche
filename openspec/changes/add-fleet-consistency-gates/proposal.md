# Change: Fleet consistency gates — regeneration, artifact reachability, freshness chains

## Why

`ddl` is the only component that sees every repo at once, and three
fleet-wide consistency questions are currently nobody's job:

1. **Regeneration.** Managed blocks, generated docs, and tracked
   exports are rewritten in place by several tools. The gate the fleet
   actually runs is *generate, then `git diff --exit-code`*, which
   checks that one run matches what is committed — not that a second
   run matches the first. A generator that converges only on its second
   pass passes that gate today.
2. **Artifact reachability.** Nothing states which tool produces an
   artifact and which consumes it, so a repo can carry a consumer with
   no producer (a hook expecting a file nothing generates) and `ddl
   doctor` cannot say so. The declaration side is being added to
   `genesis`; the fleet-wide check has to live where the fleet is.
3. **Stale derivations.** `doctor` reports per-tool health and the
   export invariant, but staleness is per artifact. Where one artifact is
   declared derived from another, an artifact whose source moved after
   it did is stale — and today nothing compares the two, so a repo can
   carry a regenerated-but-not-rebuilt artifact with no signal.

Each of these has a cheap, deterministic check and a real failure mode.
They belong together because they share the same input — a scratch copy
of each repo — and the same output — findings with a named artifact.

## What Changes

- **`ddl gates consistency`** runs three checks over each selected repo
  in a scratch copy, and changes nothing in the working tree.
- **Regeneration check.** For each registered generator (managed
  blocks, docs, exports), run it twice and compare bytes. The second
  run must equal the first; a difference is a finding naming the
  generator and the artifact, with both hashes.
- **Artifact reachability check.** From the declarations in
  `.genesis/tools.toml`, report `duplicate-producer` (two tools write
  one artifact) and `dangling-consumer` (a consumer with no producer).
  Absent declarations are reported as `no-contract`, advisory, never
  as failure.
- **Stale-derivation check.** For each declared `derived_from` edge
  (artifact ← source), compare last-change times taken from git history
  (falling back to mtime for untracked files). The artifact SHALL NOT
  predate its source; a violation names the artifact, the source, and
  both times. Where a source's last change cannot be determined, that
  edge reports `unknown` with the reason — never `pass`. Every edge is
  checked, so a chain needs no special treatment.
- **One report, advisory-then-blocking.** Findings print with the
  existing envelope and severity vocabulary; a repo can adopt the
  advisory mode before any check blocks CI. `just ci` gains the gate
  only after a repo has passed it in advisory mode.

## Kill criteria

If, after two release cycles, the regeneration check has caught no real
two-pass generator and the reachability check has produced no
`duplicate-producer` outside a fixture, the gate is retired and the
findings become documented non-goals. Each check must earn its runtime;
the advisory-mode counts are the evidence either way.

## Out of scope

- Fixing the generators. `ddl` reports; the owning tool repairs.
- Inventing declarations. A repo with no artifact contracts gets
  `no-contract` advisories, not inferred contracts.
- Replacing per-tool `doctor` checks: this is the aggregate view, and
  it reuses their output rather than re-deriving it.
- Any change to the version-management or bootstrap surfaces.
- Network access, `bd` mutations, or writes into nested repositories
  during a scratch run: the run is hermetic, and a check that needs the
  network reports `unknown` rather than reaching for it.
