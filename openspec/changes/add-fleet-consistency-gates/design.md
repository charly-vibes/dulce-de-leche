# Design: add-fleet-consistency-gates

## Decisions

**Decision 1 — scratch copy, never the working tree.** Every check runs
in a temp clone. Idempotence checking mutates files by definition, and
a gate that dirties the tree it is gating is unusable in CI and in a
developer loop. Cost: one copy per repo per run, bounded by the
existing budget.

**Decision 2 — second-run-equals-first-run, not diff-against-HEAD.**
The two properties are different and the fleet currently conflates
them. Diffing against HEAD answers "is the committed artifact current";
running twice answers "has the generator converged". Both are useful;
only the second catches a two-pass generator, and it is the one this
gate owns. The existing diff-against-HEAD behavior stays where it is.

**Decision 3 — declarations come from genesis, not from ddl.** `ddl`
reads `.genesis/tools.toml` through the `ArtifactContract` surface
rather than defining a second manifest. If the parse fails, the failure
is reported as the manifest's labeled error, never as a finding — the
same discipline as model documents: a broken declaration is an error,
not a violation.

**Decision 4 — staleness is a per-EDGE comparison with a defined
clock.** With no `derived_from` edge there is no claim to check, so
there is no finding — the check never guesses a relationship from
timestamps or file order. The clock is defined once: an artifact's
last change is the author/commit time of its most recent commit touching
that path, with untracked files falling back to mtime and marked
`untracked`. The rule is `artifact.last_change ≥ source.last_change`
for every declared edge; a chain therefore needs no separate walk,
because its edges are checked individually. Undeterminable times report
`unknown` with the reason — the same honesty the kernel applies to a
bounded search.

**Decision 5 — the run is hermetic.** No network, no `bd` invocation, no
writes into nested repositories, and nothing outside the scratch copy.
A check that would need any of those reports `unknown` instead. This is
what makes the gate safe to run in a pre-commit hook and in CI.

**Decision 6 — advisory first, blocking after a repo has passed.** A
new fleet gate that blocks on day one gets disabled on day one. Each
check reports advisory findings until a repo passes a full run; the
promotion to blocking is recorded in the repo's gate configuration, so
"this repo is enforced" is a fact in the tree, not in someone's
memory.

## Risks

- Runtime: a twice-run of every generator across 18 repos is minutes,
  not seconds. Mitigation: `--repo` selection, per-repo concurrency
  bounded by the existing budget, and a `--check` filter so a repo can
  run only the checks it has declared artifacts for.
- False positives from generators whose second run legitimately
  differs (changelogs, counters). Mitigation: the declaration carries
  an `idempotent = true|false|warm-up` field; a generator declared
  non-idempotent is skipped and *reported as skipped*, never silently
  passed.
- Contract rot making reachability checks vacuous. Mitigation:
  `no-contract` advisories surface exactly that, and the count is
  printed in the summary.

## Alternatives rejected

- **Put the checks in each repo's CI.** That is 18 implementations of
  the same comparison, which is the drift `genesis` exists to prevent —
  and none of them could see the fleet-wide two-producer case.
- **Make it part of `ddl doctor`.** `doctor` answers "is this tool
  healthy"; these checks mutate a scratch copy and answer "is this repo
  internally consistent". Different runtime, different failure
  semantics, different cadence.
