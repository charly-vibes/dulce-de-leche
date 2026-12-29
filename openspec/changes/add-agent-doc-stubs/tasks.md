# Tasks

Requires genesis-vibes with `add-aix-agent-stubs` published; bump the
dependency before group 1. Each task group is one PR (<400 changed lines).
Every task is one red → green → refactor cycle: write the failing test named
in the task, make it pass, tidy in a separate commit.

## 1. Stub guides

- [ ] 1.1 Red/green: an `agents-doc`-source guide renders as a stub — pointer prose naming `<tool> agents-doc`, footer with `source=agents-doc`, resolved version, and content sha of the full guide (*Stub guide from the tool's own contract*); verify with a fixture tool in `cargo test --test agent_docs stub_`
- [ ] 1.2 Red/green: captured guides render byte-identical to the pre-change renderer; no tool subprocess is run for them (*Captured guide keeps full content*); verify with `cargo test --test agent_docs captured_`
- [ ] 1.3 Red/green: version change refresh writes a stub stamped with the new version and sha; full content never enters the tree (*Version change refreshes a stub*); a captured tool that newly implements `agents-doc` flips to a stub on the same path (*Source upgrade rewrites the guide as a stub*); verify with `cargo test --test agent_docs refresh_`

## 2. Currency and removal

- [ ] 2.1 Red/green (creates `tests/agents_cmd.rs`): `ddl agents status` reports `current`, `stale`, `missing`, `captured` per tool against the resolved tool's `agents-doc` hash, with a not-installed annotation when the binary cannot run; `--json` emits the same outcomes (*Current stub*, *Stale stub*, *Tool binary missing*, *Missing and captured*); verify with `cargo test --test agents_cmd status_`
- [ ] 2.2 Red/green: `ddl agents remove` deletes ddl-installed `agents-doc` stubs and global `<tool>-guide` stubs, lists them, and retains captured guides (*Owned stubs removed*, *Captured guide survives*); verify with `cargo test --test agents_cmd remove_`
- [ ] 2.3 Red/green: `ddl gc` removes project and global stubs of tools it garbage-collects in the same pass (*Gc removes orphaned stubs*); verify with `cargo test --test store_gc stubs_`

## 3. Global skill stubs

- [ ] 3.1 Red/green: `ddl agents sync --global` installs `<tool>-guide` stubs into each discovered agent directory via the genesis helper; foreign same-name skipped without `--force`, replaced with it (*Global install writes tool-prefixed stubs*, *Foreign same-name refusal*); verify with `cargo test --test agents_cmd global_`
- [ ] 3.2 Red/green: `--dry-run` changes nothing while reporting intended changes; `--json` emits structured outcomes (*Dry-run and json*); verify with `cargo test --test agents_cmd dryrun_`
- [ ] 3.3 Red/green: `ddl init` runs project-scope sync only; no global directories written (*Init stays project-scoped*); verify with `cargo test --test init_cascade global_scope_`

## 4. Doctor

- [ ] 4.1 Red/green: currency-current stub satisfies the instrumentation check; stale stub warns naming the tool and `ddl agents sync`; exit code unchanged (*Currency-current stub passes*, *Stale stub warns*); verify with `cargo test --test doctor_repo_checks stubs_`
- [ ] 4.2 Keep the captured-guide and foreign-block scenarios of the base check green (*Captured guide unchanged*, *Block-publishing tool is missing its guide*); verify with `cargo test --test doctor_repo_checks instrumentation_`

## 5. Dependency and docs

- [ ] 5.1 Bump genesis-vibes to the release carrying `aix::stubs`; keep `tests/tool_registry_drift.rs` green (registry unchanged)
- [ ] 5.2 Docs: `docs/standardization.md` §4.2 — guide stub form, currency command, global opt-in; README agent section; verify with `mdbook build` and `ah check`
- [ ] 5.3 Run `ddl agents sync` in this repository; verify every `agents-doc` tool's guide is a stub, captured guides unchanged, doctor green
- [ ] 5.4 After `add-progressive-agent-docs` archives: consolidate its Tool Guides requirement with this change's Guide Stub Form into one guide-form statement in `openspec/specs/agent-docs/spec.md`; verify `openspec validate --strict` stays green
