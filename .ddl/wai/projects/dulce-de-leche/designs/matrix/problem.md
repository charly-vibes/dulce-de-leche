# Problem

How should ddl obtain tool functionality — stay subprocess-only, link tool library
crates, absorb top verbs natively, or a hybrid — for the v0.13 scope cut?

**Anchors:** design ticket DDL-lyj5; decision record + crate survey in
`research/2026-12-02-why-not-linking-and-what-linking-buys.md`; facade program in
`research/2026-12-02-facade-consolidation-survey.md`. Owner: charly. Decide via
`wai matrix decide <approach> "<rationale>"`. Facts as of **2026-12-02**.

**Scope note — two decisions kept apart.** The fleet bin+lib split is a hygiene
workstream recommended independently of this decision (espectacular lib
extraction; wai/testaruda/pretender dedup — own tickets, finish regardless).
Approach 02 exists to show that the split alone does not change ddl's
functionality-obtaining profile; selecting it means "status quo + hygiene ships
in v0.13".

**Decision procedure.**

- **Gating:** 01-release-decoupling, 02-version-skew-safety — red on either
  disqualifies (AGENTS.md:174 is a persistent constraint; reversal is an
  openspec-governed act — research doc §4).
- **Preference:** 03-contract-drift-visibility, 05-never-linkable-coverage,
  06-maintenance-cost, 07-fault-isolation, 08-standalone-testability.
- **Informational:** 04-user-install-surface — installs are already collapsed by
  `ddl init` (docs/src/status.md); the criterion records whether an architecture
  adds or removes surface, it is not the primary goal.

**Judgment markers:** green = serves the criterion · yellow = mixed/conditional,
read the fact · red = violates · neutral = no effect.

**Re-open condition.** Revisit linking (03/04) when genesis pins converge
fleet-wide (today: seven mutually-incompatible versions across 15 Rust repos)
AND a measured fragility/perf need appears (cxh-class incidents; 1 recorded as
of 2026-12-02).
