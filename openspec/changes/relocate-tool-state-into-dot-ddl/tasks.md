# Tasks

Each task group is one PR (<400 changed lines). Every task is one red → green →
refactor cycle: write the failing test named in the task, make it pass, tidy
in a separate commit. Groups 2–4 depend on `add-tool-environments` groups 1–3.

## 1. Registry relocation data

- [ ] 1.1 Red/green: `relocation` field (dir name, env var, floor or `env-only`) on `MANAGED_TOOLS`; bd and dont `env-only`, openspec and lefthook marked non-relocatable; `LEGACY_CONFIGS` derived from it (design D3); verify with `cargo test --test tool_registry_drift` and `cargo test relocation_`
- [ ] 1.2 Docs: regenerate `docs/capability-matrix.md` with a relocation column; verify that the registry drift test is green

## 2. `.ddl/.gitignore` ownership

- [ ] 2.1 Red/green: `ddl init` and `ddl init --yes` write `.ddl/.gitignore` (including `e2e/` and `gates/`, not `status.json`) and leave the root `.gitignore` unchanged (*Standard layout after init*, *Gitignore creation*, *Gitignore skip*); verify with `cargo test --test dot_ddl gitignore_`
- [ ] 2.2 Red/green: `ddl migrate` removes ddl-written root `.ddl/` lines and the beads negation block, reporting each (*Legacy root entries removed*); verify with `cargo test --test dot_ddl legacy_ignore_`
- [ ] 2.3 Red/green: doctor fails when a root or global rule hides committed `.ddl/` state (*Root rule hides committed state*); verify with `cargo test --test doctor_root ignore_`

## 3. Shim env injection

- [ ] 3.1 Red/green: the shim sets `<TOOL>_DIR` to `.ddl/<tool>/` for env-only tools when unset, and leaves an explicit value alone (*Env-only tool through the shim*, *Explicit env var wins*); verify with `cargo test --test shim_resolution env_inject_`

## 4. Relocation migration

- [ ] 4.1 Red/green: `ddl migrate` relocates a tracked `.wai/` with `git mv` in one commit, history preserved, no tracked deletions; this is the DDL-0p6t fixture (*Tracked state relocated*); verify with `cargo test --test migrate_relocate tracked_`
- [ ] 4.2 Red/green: dirty tree refused; tools below floor or non-relocatable skipped with reasons (*Dirty tree refused*, *Tool below its relocation floor*, *Non-relocatable tool reported*, *Content stays visible*); verify with `cargo test --test migrate_relocate -- refuse_ skip_`
- [ ] 4.3 Red/green: `core.hooksPath` rewritten from `.beads/hooks` to `.ddl/beads/hooks` before the relocation commit, which itself runs the hooks; a hook rejecting the commit rolls back moves and `core.hooksPath` (*Beads hooks path rewritten*, *Relocation commit fails*); verify with `cargo test --test migrate_relocate -- hooks_ rollback_`
- [ ] 4.4 Red/green: untracked and ignored state (a fixture `embeddeddolt/` and a SQLite file) moved in the same run; `bd ready` lists the same issues after (*Machine-local state moved with it*); verify with `cargo test --test migrate_relocate local_state_`
- [ ] 4.5 Red/green: `ddl migrate --local` in a second clone moves its per-machine state, sets `core.hooksPath`, creates no commit, and refuses per tool on a conflicting destination (*Other clone completes the move*); verify with a two-clone fixture in `cargo test --test migrate_relocate second_clone_`
- [ ] 4.6 Red/green: `versions.ddl.toml` removed with `git rm` when `.ddl/tools.toml` matches, kept and reported when it differs (*Legacy pins file retired*); verify with `cargo test --test migrate_relocate legacy_pins_`
- [ ] 4.7 Red/green: re-run is a no-op; revert restores legacy resolution (*Re-run is a no-op*, *Revert restores the layout*); verify with `cargo test --test migrate_relocate -- idempotent_ revert_`
- [ ] 4.8 Red/green: tracked text files mentioning moved legacy paths are listed, not rewritten (design risk on hard-coded paths); verify with `cargo test --test migrate_relocate references_`
- [ ] 4.9 Remove the phase-1 symlink farm code, keeping `ddl migrate --undo` for existing symlinks (REMOVED requirement migration); verify with `cargo test --test migrate_command undo_`
- [ ] 4.10 Windows: migrate and relocation run on the `windows-latest` CI job with no junctions created; verify in the CI run linked from the PR

## 5. Doctor root-clean check

- [ ] 5.1 Red/green: warn for relocatable legacy paths and a leftover `versions.ddl.toml`, informational below floor, pass when clean (health *Root Clean Check* scenarios); verify with `cargo test --test doctor_root clean_`
- [ ] 5.2 Red/green: both-locations failure for tracked state; left-behind machine-local state fails naming `ddl migrate --local` (*Both locations present*, *Machine-local state left behind*, design D5); verify with `cargo test --test doctor_root -- both_ leftover_`
- [ ] 5.3 Extend the DDL-sl9 check: a `core.hooksPath` pointing at a missing directory fails with `ddl migrate --local` as the fix; update the `just hooks` recipe to the relocated path; verify with `cargo test --test doctor_root hooks_path_`

## 6. Pilot and docs

- [ ] 6.1 Pilot in this repository: relocate bd and dont, then verify:
  - `bd ready` works;
  - a commit runs the beads hooks;
  - `bd export -o .ddl/beads/issues.jsonl && git add .ddl/beads/issues.jsonl` works without `-f`.
- [ ] 6.2 Red/green: the session-close ritual in ddl's root block names `.ddl/beads/issues.jsonl` and drops `-f` once bd is relocated, and keeps the legacy text otherwise (design Risks, hard-coded legacy paths); verify with `cargo test --test init_artifacts ritual_`
- [ ] 6.3 Docs: fleet-incidents entry closing the phase-1 symlink record; `docs/ecosystem-map.md:247` install-only exemption updated; README layout section; verify with `mdbook build` and `ah check`

## Workflow follow-up

- File one upstream ticket per owned tool for native `.ddl/<tool>/` lookup, in the order of design § Migration Plan step 2. Raise the registry floor on each tool's release.
- Fleet relocation through per-repository PRs as floors are met.
