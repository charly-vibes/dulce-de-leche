<!-- DONT:START -->
<!-- dont: managed block -->
See .dont/ for grounded-claim workflow.

<!-- provenance: generator=pretender version=0.12.3 source=DONT sha=62570e95 -->
<!-- DONT:END -->

<!-- ah:managed:start -->
## espectacular

Run `ah check` to verify spec-test correspondence before committing.

- `ah check` — validate all deployed specs
- `ah check --changes <name>` — validate with a change overlay
- `ah init` — set up or refresh espectacular project files
- `ah doctor` — diagnose setup issues
- `ah explain <topic>` — playbook guidance for finding kinds and suggested actions
- `ah doctor --enable <adapter>` — write adapter config into .espectacular/config.toml
- `ah signals` — emit dont drift signals
<!-- ah:managed:end -->


<!-- WAI:START --># Workflow Tools

This project uses **wai** to track the *why* behind decisions — research,
reasoning, and design choices that shaped the code. Run `wai status` first
to orient yourself.

Detected workflow tools:
- **wai** — research, reasoning, and design decisions
- **beads** — issue tracking (tasks, bugs, dependencies). CLI command: **`bd`** (not `beads`)
- **openspec** — specifications and change proposals (see `openspec/config.yaml` and the `openspec-*` skills in `.agents/skills/`)

> **CRITICAL**: Apply TDD and Tidy First throughout — not just when writing code:
> - **Planning/task creation**: each ticket should map to a red→green→refactor cycle; refactoring tasks must be separate tickets from feature tasks.
> - **Design**: define the test shape (inputs/outputs) before designing the implementation.
> - **Implementation**: write the failing test first, then make it pass, then tidy in a separate commit.

> **When beginning research or creating a ticket**: run `wai search "<topic>"` to check for existing patterns before writing new content.

## Quick Start

1. `wai sync` — ensure agent tools are projected
2. `wai status` — see active projects, phase, and suggestions
3. `bd ready` — find available work items

When context reaches ~40%: stop and tell the user — responses degrade past
this point. Recommend `wai close` then `/clear` to resume cleanly.
Do NOT skip `wai close` — it enables resume detection.

## Available Pipelines

| Pipeline | When to Use | Start |
|----------|-------------|-------|
| tdd-ro5 | Autonomous feature, bugfix, or refactor work where tests and review must gate progress | `wai pipeline start tdd-ro5 --topic=<topic>` |

> Pipeline steps may have gates that enforce artifact creation, review coverage, and oracle checks before advancement. Run `wai pipeline gates <name>` for details.
> **Before any edit**: run `wai pipeline current --json`; if a run is active for this project, resume it (`wai pipeline next`) rather than starting ad-hoc work.

## Autonomous Work Policy

Proceed without routine confirmation when the next step is clear.
Do not ask to continue, fix, or commit — just do it.

**Stop and ask** only when:
- Conflicting requirements or ambiguous intent
- Destructive actions (data loss, force-push, drop table)
- Credentials, secrets, or external services not yet authorized
- Unresolved test failures after two attempts
- Push, deploy, or release — always get explicit authorization
- Context approaching 40% — recommend `wai close` then `/clear`

## Detailed Instructions

Full workflow reference — session lifecycle, capturing work, command cheat
sheets, cross-tool sync, and PARA structure — lives in **`.wai/AGENTS.md`**.
Read it at the start of your first session or when you need detailed guidance.

Keep this managed block so `wai init` can refresh the instructions.


<!-- provenance: generator=wai version=0.13.0 source=WAI sha=a0fa2c64 -->
<!-- WAI:END -->

# dulce-de-leche — Agent Context

## What this is

`dulce-de-leche` (CLI: `ddl`) is a cross-platform orchestrator for the charly-vibes tool ecosystem. It is implemented and available on crates.io. The repository contains:

- `README.md` — concept overview and quick start vision
- `docs/design.md` — full design document with architecture, commands, migration model, and open questions
- `docs/ecosystem-map.md` — survey of all charly-vibes tools and their config conventions

## Key decisions (documented in design.md)

- **Phase 1**: Symlink farm — no tool patches needed. `.ddl/<tool>/` → `.<tool>/` symlinks.
- **Phase 2**: Native config proxy — each tool learns to check `.ddl/<tool>/` first via genesis.
- **ddl depends on genesis-vibes** — it uses `ConfigFile`, `StatusContributor`, `DoctorRunner`, `Scaffold` etc.
- **ddl is NOT a package manager** — it invokes brew/cargo/scoop. It does not resolve packages.
- **ddl is NOT a unified CLI launcher** — it does not replace `wai`, `dont`, `ah`. Each tool retains its own identity.

## Open questions

See `docs/design.md#10-open-questions` for the full list. The most important ones:

1. Should ddl support installation profiles (minimal, full)?
2. Should `ddl status` use subprocesses or genesis trait linking?
3. Should ddl manage non-Rust tools (fabbro, atril, etc.)?

## References

- [charly-vibes ecosystem](https://github.com/charly-vibes) — umbrella org
- [genesis-vibes](https://github.com/charly-vibes/genesis) — shared infrastructure crate
- [wai](https://github.com/charly-vibes/wai) — workflow manager
- [dont](https://github.com/charly-vibes/dont) — epistemic discipline
- [espectacular](https://github.com/charly-vibes/espectacular) — behavioral verification
- [pretender](https://github.com/charly-vibes/pretender) — code quality
- [testaruda](https://github.com/charly-vibes/testaruda) — test selection
- [vampiro](https://github.com/charly-vibes/vampiro) — composition checking
- [fotos](https://github.com/charly-vibes/fotos) — screenshot tool
<!-- WAI:REFLECT:REF:START -->
## Accumulated Project Patterns

Project-specific conventions, gotchas, and architecture notes live in
`.wai/resources/reflections/`. Run `wai search "<topic>"` to retrieve relevant
context before starting research or creating tickets.

> **Before research or ticket creation**: always run `wai search "<topic>"` to
> check for known patterns. Do not rediscover what is already documented.


<!-- provenance: generator=wai version=0.13.0 source=WAI:REFLECT:REF sha=73879972 -->
<!-- WAI:REFLECT:REF:END -->
