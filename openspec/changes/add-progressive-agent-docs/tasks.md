# Tasks

Each task group is one PR (<400 changed lines). Every task is one red → green →
refactor cycle: write the failing test named in the task, make it pass, tidy
in a separate commit.

## 1. Root block renderer

- [x] 1.1 Red/green: one ddl block renderer merging `DDL`, `SESSION-PROTOCOL` and `BEADS-SEMANTICS` content; the old blocks are removed on render (*Single block after init*); verify with `cargo test --test agent_docs root_`
- [x] 1.2 Red/green: tools' always-on lines rendered verbatim under the tool name (*Tool always-on lines inline*); verify with `cargo test --test agent_docs always_`
- [x] 1.3 Red/green: render fails with exit 1 and per-section sizes over 4 KB, writing nothing (*Budget exceeded*); verify with `cargo test --test agent_docs budget_`
- [x] 1.4 Red/green: prose outside blocks byte-identical; second run byte-identical (*Prose outside blocks preserved*, *Idempotent rendering*); verify with `cargo test --test agent_docs idempotent_`

## 2. Guides, always-on sources and index

- [x] 2.1 Red/green: `agents-doc` guide generation through the environment with a provenance footer, an optional `trigger:` line and an optional `always` section (*Guide from the tool's own contract*, *Trigger source*); verify with a fixture tool in `cargo test --test agent_docs guide_`
- [x] 2.2 Red/green: captured guide from a tool-written block with `source=captured` (*Captured guide*); verify with `cargo test --test agent_docs captured_`
- [x] 2.3 Red/green: registry-owned always-on lines for bd and openspec; a tool with no always-on source keeps its block in the root (*External tool with registry lines*, *Owned tool without agents-doc*); verify with `cargo test --test agent_docs sources_`
- [x] 2.4 Red/green: index lists exactly the guides present (*Index matches guides*); verify with `cargo test --test agent_docs index_`
- [x] 2.5 Red/green: guide regenerated when the locked version changes; doctor warns on a footer/resolved version mismatch (*Version change refreshes guide*); verify with `cargo test --test agent_docs refresh_`
- [x] 2.6 Registry: add a default trigger line per managed tool and the bd/openspec always-on lines in `src/platform/tool.rs`; keep `tests/tool_registry_drift.rs` green

## 3. `ddl agents sync` and harness entry files

- [x] 3.1 Red/green: `ddl agents sync` command; identical duplicates collapse into one guide; conflicting duplicates stay in place with every variant in `<tool>.conflict.md`; nested `BEADS:START` wrappers move as one unit; no commit is created (*Duplicate identical blocks*, *Conflicting duplicates*, *Re-homing leaves no commit*); verify with a fixture copied from this repository's AGENTS.md and CLAUDE.md
- [x] 3.2 Red/green: `ddl init` runs `ddl agents sync` after each tool's init; a re-inserted block is re-homed before the cascade ends (*Tool re-inserts its block*, bootstrap *Init re-homes a block the tool wrote*); verify with a fake tool that appends a block in `cargo test --test init_cascade rehome_`
- [ ] 3.3 Red/green: `CLAUDE.md` reduced to `@AGENTS.md`; unique prose blocks the rewrite and is reported (*CLAUDE.md reduced to import*, *Unique prose protected*); verify with `cargo test --test agent_docs claude_`
- [ ] 3.4 Idempotency: `ddl init` and `ddl agents sync` twice on the duplicate-block fixture, second run no diff (config.yaml apply guidance)

## 4. Doctor

- [ ] 4.1 Red/green: instrumentation check accepts guides, warns on missing guide and on re-homable foreign root blocks naming `ddl agents sync`, reports blocks without an always-on source as informational, honours `.ddl/<tool>/` as "tool used" (health *Block-publishing tool is missing its block*, *Foreign block still in root*, *Block kept for lack of an always-on source*); verify with `cargo test --test doctor_repo_checks instrumentation_`
- [ ] 4.2 Red/green: doctor warns while a `<tool>.conflict.md` lists more than one variant; verify with `cargo test --test doctor_repo_checks conflict_`
- [ ] 4.3 Keep the unchanged openspec scenarios green; verify with `cargo test --test doctor_repo_checks openspec_`

## 5. Upstream, pilot and measurement gate

- [ ] 5.1 Upstream: `agents-doc` with an `always` section shipped in wai and podras (tickets in those repos); verify that `wai agents-doc` and `podras agents-doc` output contains the always markers
- [ ] 5.2 Run `ddl agents sync` in this repository; verify one ddl block in AGENTS.md holding the wai and podras always-on lines, `CLAUDE.md` = `@AGENTS.md` (or a reported prose diff), and guides for bd, wai and podras
- [ ] 5.3 Pilot in wai and one consumer repository that is not an `add-tool-environments` canary, via PRs; record the pilot start date and the control repository set in the change's design Migration Plan
- [ ] 5.4 Gate: with `ddl fleet report` (DDL-9kz.5), compute the difference-in-differences of edit-session commit share and `bd export` session share, pilot vs control, over windows of at least two weeks and 100 pilot edit sessions each; verify neither falls by more than 5 points; record the numbers and sample sizes in a wai research artifact
- [ ] 5.5 Docs: `docs/standardization.md` §4.2 (writer owns the artifact → ddl owns placement; the `agents-doc` contract and its `always` section), README agent section; verify with `mdbook build` and `ah check`

## Workflow follow-up

- File `agents-doc` tickets in dont, espectacular, pretender, testaruda, specodelic, kaya, sad and turu.
- Fleet rollout through per-repository PRs after the gate passes.
- File a `ddl close` ticket that collapses the session-close ritual into one command. It must resolve the AGENTS.md contradiction between "Push… always get explicit authorization" and "NEVER stop before pushing".
