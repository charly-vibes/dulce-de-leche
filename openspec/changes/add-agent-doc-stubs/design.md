# Design

## Context

See proposal.md — Why. Current state, after `add-progressive-agent-docs`:

- `src/agent_docs.rs` renders guides in `.ddl/agents/` as full committed
  content with a provenance footer (generator, version, source, content
  sha). Sources: the tool's own `agents-doc` print contract, or capture of
  the block the tool wrote.
- `src/diagnostics/repo_checks.rs` verifies guides by comparing committed
  content against re-generation.
- `src/repo_status.rs` runs content-state staleness diffs for committed
  artifacts.
- The bombadil CLI (pinned in tambor) splits this differently: stubs on
  disk carry ownership stamps; the binary prints content; `skill status`
  checks currency; setup/remove are ownership-bound.

Dependency: genesis change `add-aix-agent-stubs` (stub format, ownership
stamps, agent-dir discovery, collision policy). This change consumes it; the
genesis-vibes dependency bump lands first.

## Goals / Non-Goals

**Goals:**
- Zero committed-content churn for live-source tools: a tool release no
  longer rewrites guide bodies in every repository pinning it.
- One currency enforcement point, shared by `ddl agents status` and doctor.
- No orphan stubs: removal is ownership-bound and bound to the tool
  lifecycle (gc).
- The session-close measurement gate is untouched: the root block keeps its
  full always-on content.

**Non-Goals:**
- Changing any tool's CLI (`agents-doc` stays the only tool contract).
- Extending the stub model to `captured` guides (no live source to re-derive
  content from; full content stays committed).
- Replacing incitaciones' own skill installer.
- `ddl init` installing global stubs (stays opt-in).
- A registry field for tool-owned skill commands (deferred until a second
  genesis-built tool ships its own skills).

## Decisions

### D1: ddl installs stubs, tools stay content sources

The orchestrator owns stub installation (`ddl agents sync`/`sync --global`);
tools only print their guide (`agents-doc`), as today.

**Alternative rejected:** each tool gains a bombadil-style `skill
setup/status/remove` CLI. That means 9+ tool CLIs shipping parallel
implementations of discovery, stamps, and collision policy, plus a new
registry field and per-tool init arms. ddl already owns tool installation
and `.ddl/`; duplicating the installer inside every tool buys nothing.
Genesis-built tools can still adopt `genesis::aix::stubs` for their own
skill installers later; incitaciones keeps its installer unchanged.

### D2: the stamp carries the full guide's content sha

The stub footer's content sha is the hash of the resolved version's full
`agents-doc` output. `ddl sync` runs the tool once on version change to
compute the sha, writes the stub, and discards the content. Currency checks
re-hash and compare — the same tool call today's re-generation makes, minus
the committed-content rewrite.

**Alternative rejected:** stamping without hashing (version-only currency).
Version stamps miss content drift within a version (tool patch releases
re-cutting binaries); the content sha catches both, and it reuses the
provenance-footer hash contract genesis already defines.

### D3: stub-by-default for live sources, captured unchanged

An `agents-doc` source can always regenerate its guide, so committing its
content duplicates the binary. A captured guide has no live source — its
content cannot be re-derived once the tool version changes — so it keeps
full committed content.

**Compatibility:** repositories that grep committed guide bodies must switch
to running `<tool> agents-doc`. The index, root block, and re-homing
behavior are unchanged; captured guides are byte-compatible with today.

### D4: currency enforcement lives in one implementation

`ddl agents status` and the doctor check call the same function. Stubs are
never read as truth at runtime — an agent wanting the guide runs
`<tool> agents-doc`; the stub's job is discovery and the pointer prose.
Currency validates the stamp, not the stub file's own integrity — a
hand-edited stub still reports `current` and is regenerated at the next sync.

**Alternative rejected:** checking currency only in doctor. `ddl agents
status` gives agents and humans the verdict without a full doctor run, and
doctor's warning needs the same verdict anyway.

### D5: removal is ownership-bound and lifecycle-bound

`ddl agents remove` deletes only ddl-stamped stubs (genesis helper enforces
ownership); captured guides and foreign files are never touched. `ddl gc`
calls the same removal for garbage-collected tools, so uninstalling a tool
cannot strand pointers. This closes the orphan-stub failure mode.

### D6: global install is opt-in and tool-prefixed

`ddl agents sync --global` writes `<tool>-guide` stubs into discovered agent
directories; project-scope sync stays the default and the only thing `ddl
init` runs. Tool-prefixed naming comes from the genesis collision policy,
which also refuses same-name foreign files without `--force`.

### D7: two stamp forms, one dispatcher

Project guides keep the provenance-footer format
`add-progressive-agent-docs` established (generator, version, source,
content sha) — the index and doctor already read that surface. Global skill
stubs use the genesis frontmatter stamp, whose ownership semantics
(remove-only-owned, foreign refusal) matter in shared agent directories.
`ddl agents status` and `ddl agents remove` dispatch on the guide source:
footer-stamped guides go through the currency implementation,
frontmatter-stamped skills through the genesis helper.

**Alternative rejected:** converting project guides to frontmatter stamps —
it would break the footer contract the active change specifies and the
tooling checks against.

## Risks / Trade-offs

- **One extra tool call per doctor run** for each `agents-doc` tool
  (hashing). Accepted: doctor already runs nested `doctor --json` per tool;
  the marginal cost is one stdout capture per tool.
- **Stub-only guides are not greppable in git** for the full content.
  Accepted: the pinned binary is the content's history; captured guides
  keep their committed bodies.
- **Stacked changes.** `add-progressive-agent-docs` (unarchived) introduces
  the `agent-docs` capability and the `agents-doc` contract this change
  builds on; it must archive first. Validation today runs against the
  pre-guide base specs: the health delta carries every current base
  scenario, and the agent-docs delta is ADDED-only. At archive time, Tool
  Guides and Guide Stub Form are consolidated into one guide-form statement
  (task 5.4).

## Migration Plan

1. Land and publish genesis `add-aix-agent-stubs` (genesis-vibes minor
   bump); bump the ddl dependency.
2. Implement groups 1–2 (stubs, status/remove/gc) in ddl.
3. Run `ddl agents sync` in this repository; verify stubs replace
   full-content guides for `agents-doc` tools and doctor stays green.
4. Pilot `--global` on one machine; verify agent discovery and foreign
   refusals behave.

## Open Questions

None.
