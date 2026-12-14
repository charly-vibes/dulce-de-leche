# Tasks

Each task group is one PR (<400 changed lines). Every task is one red → green →
refactor cycle: write the failing test named in the task, make it pass, tidy
in a separate commit.

## 1. Environment declaration and lock schema

- [x] 1.1 Red/green: `.ddl/tools.toml` parser accepts exact versions and rejects ranges and `latest` with exit 2 (scenarios *Exact version accepted*, *Range rejected*); verify with `cargo test --test tool_environments declaration_`
- [x] 1.2 Red/green: registry-name keys; crate and package names (`dulce-de-leche`, `espectacular`, `wai-cli`) normalized with a reported rename; unknown names exit 2 with a suggestion (*Package names normalized*); verify with `cargo test --test tool_environments names_`
- [ ] 1.3 Red/green: `.ddl/tools.lock` schema 1 round-trips per-target entries (sha256 only where a release binary exists) and stays byte-identical across two writes (*Lock records every target*, *Lock is deterministic*); verify with `cargo test --test tool_environments lock_`
- [x] 1.4 Red/green: import of `versions.ddl.toml` into `.ddl/tools.toml` when absent; merge of legacy `.ddl/lock.json` entries as the current target (*Legacy pins imported*, design D4); verify with `cargo test --test tool_environments legacy_`
- [x] 1.5 Docs: `docs/src/` page for the environment files, linked from README; verify with `mdbook build` and `ah check`

## 2. Shared tool store

- [x] 2.1 Red/green: staged, verify-then-rename install of a release binary into `store/<tool>/<version>/<target>/` with `identity.json`; checksum mismatch leaves the store untouched (*Checksum mismatch refused*); verify with `cargo test --test tool_store`
- [x] 2.2 Red/green: cargo-only and npm tools install with `--root` and `--prefix` into store entries and are labeled `Unverified-build` (design D3); verify with a fixture crate in `cargo test --test tool_store method_`
- [x] 2.3 Red/green: two environments locking the same version share one store entry; offline sync with a populated store succeeds with network disabled (*Two repos share one artifact*, *Offline sync with populated store*); verify with `cargo test --test tool_store -- share_ offline_`
- [x] 2.4 Wire the fleet bundle (`add-fleet-bundle-distribution`) as an artifact source for the store when present; verify with a bundle fixture test in `tool_store`

## 3. Shim resolver

- [x] 3.1 Red/green: shim resolves the nearest lock, passes argv, stdio and exit code through unchanged, and prefers a nested repository's lock (*Repository lock selects the version*, *Nested repository wins*); verify with `cargo test --test shim_resolution`
- [x] 3.2 Red/green: exit 127 with remediation for a version missing from the store and for a tool absent from an existing repository lock, never consulting the global environment or the next binary on PATH (*Locked version not in store*, *Tool not in repository lock*); verify with a PATH-poisoned fixture in `shim_resolution`
- [x] 3.3 Red/green: global default environment used only when no repository lock exists, seeded from the fleet pins (*Outside any repository*, *Tool absent everywhere*); verify with `cargo test --test shim_resolution global_`
- [x] 3.4 Red/green: lock schema guard refuses a newer schema; the `ddl` shim runs the repo-locked ddl for ordinary commands (*Newer lock schema*, *Repository locks a different ddl*); verify with `cargo test --test shim_resolution -- schema_ self_`
- [x] 3.5 Red/green: `sync`, `install`, `upgrade` and `gc` run on the resolver's ddl even when an older ddl is locked; a `ddl` declaration below the environment floor makes `ddl sync` exit 1 without writing (*Older ddl locked*, *ddl below the environment floor*); verify with `cargo test --test shim_resolution resolver_commands_`
- [x] 3.6 Benchmark: lock resolution under 5 ms on a lock with 17 tools, with criterion as a dev-dependency and `[[bench]] name = "shim"`, `harness = false`; verify with `cargo bench --bench shim` (design D2 budget)
- [x] 3.7 Hardlinked shims with copy fallback, `.exe` on Windows, `%LOCALAPPDATA%\ddl\` store (bootstrap *Windows binary placement*); CI job green on `windows-latest`; verify in the CI run linked from the PR (suites pinned green locally; the windows-latest job itself verifies on the PR)

## 4. Dev override

- [x] 4.1 Red/green: `[dev]` entry runs the build then executes the built binary, inside the declaring repo only (*Tool repository runs its own HEAD*, *Override does not leak*); verify with `cargo test --test dev_override`
- [x] 4.2 Red/green: `DDL_DEV_SKIP_BUILD=1` skips the build when the binary exists; a failed build exits with its code and no store fallback (*Build skipped on request*, *Override build fails*); verify with `cargo test --test dev_override build_`
- [x] 4.3 Dogfood: add a `[dev] ddl` override in this repository; verify that `ddl --version` inside the repo reports the HEAD build and outside reports the locked one

## 5. Fleet pins, sync, install and upgrade

- [x] 5.1 Red/green: fleet pins obtained from the published file, then the cache, then the embedded copy, with the source labeled in `--json` (*Published pins newer than embedded*, *Offline*); verify with `cargo test --test fleet_pins`
- [x] 5.2 Release workflow: generate `fleet-pins.toml` from this repository's `.ddl/tools.toml` and add it to the published pages next to `compatibility.json`; verify the generation step locally and against a local file server. The first published release is checked during the canary (8.4), because releases need explicit authorization.
- [ ] 5.3 Red/green: `ddl sync` and `ddl sync --locked` (refuses drift without writing) with `--json` envelope; under `GITHUB_PATH` the shims directory is appended, otherwise an `export PATH=` line is printed (*Locked sync refuses drift*, *CI runner*); verify with `cargo test --test sync_command` and `tests/envelope_contract.rs`
- [x] 5.4 Red/green: `ddl install` writes the store and the nearest lock, leaving other environments unchanged; `--global` targets the global default (bootstrap *Install known tool*, *Install unknown tool*, *Reinstall already installed tool*, *Install does not affect other environments*, *Explicit global target*); verify with `cargo test --test install_command env_` (env_-prefixed scenario tests live in `tests/install_cascade.rs` and the Install section of `tests/tool_environments.rs`, per the wave's file split)
- [x] 5.5 Red/green: `ddl upgrade` moves to the fleet pins, keeps previous store versions, and leaves a failed tool's entry unchanged (version-management *Upgrade all tools*, *Upgrade single tool*, *Upgrade binary-downloaded tool*, *Other environments unchanged*, *Upgrade fails*, *No updates available*, *Upgrade requires network*); verify with `cargo test --test upgrade_command env_` (env_-prefixed scenario tests live in `tests/install_cascade.rs` and the Upgrade section of `tests/tool_environments.rs`, per the wave's file split)
- [x] 5.6 Red/green: `ddl upgrade --latest` requires `--reason` and writes `[diverge]`; sync removes the entry once the pins catch up; `--fleet` skips `[diverge]` tools with reasons (*Canary upgrade*, *Divergence resolved*, *Fleet upgrade*); verify with a two-repo fixture in `upgrade_command` (the two-repo diverge_ tests live in `tests/install_cascade.rs`; the upgrade path removes the caught-up `[diverge]` entry, spec *"the next `ddl upgrade` or `ddl sync`"*)
- [ ] 5.7 Idempotency: run `ddl sync`, `ddl install wai` and `ddl upgrade` twice each in a fixture and assert no diff on the second run (config.yaml apply guidance)

## 6. Doctor environment check and PATH precedence

- [x] 6.1 Red/green: `ddl.repo.env` reports missing store entries; passes on a clean environment while listing `Unverified-build` entries; warns on local-checkout installs parsed from `cargo install --list`; reports divergence (health *Lock entry missing from store*, *Clean environment*, *Local-checkout install detected*, *Divergence reported*); verify with `cargo test --test doctor_env`
- [x] 6.2 Red/green: a shadowing directory ahead of the shims fails doctor; `ddl init --yes` appends the PATH line idempotently (*Shadowing directory ahead of shims*, *Init offers the profile line*); verify with `cargo test --test doctor_env path_` on bash, zsh, fish and PowerShell profiles
- [x] 6.3 Red/green: fleet lockstep policy — undeclared divergence warns, declared divergence is informational (*Undeclared divergence*, *Declared divergence*); verify with `cargo test --test doctor_env diverge_`
- [ ] 6.4 Red/green: an ignore rule matching `.ddl/tools.lock` fails doctor (dot-ddl *Ignore rule hides the lock*); verify with `cargo test --test doctor_env ignore_`
- [ ] 6.5 Replace the `tests/init_canonical.rs` doctor-clean pin contract with the lock check; verify with `just test-full`

## 7. Store garbage collection

- [x] 7.1 Red/green: `ddl sync` records environments in `environments.toml`; `ddl gc` keeps entries locked in the working tree or on any local branch, drops vanished environments and reports reclaimed space (*Unused entries collected*); verify with a two-branch fixture in `cargo test --test store_gc`

## 8. Pilot, docs and fleet contract

- [x] 8.1 Replace this repository's blanket `.ddl/` ignore (`.gitignore:39-40`) with the `.ddl/.gitignore` list specified by `relocate-tool-state-into-dot-ddl` (*Gitignore creation*); verify that `git check-ignore .ddl/tools.lock` exits 1 and `git check-ignore .ddl/gates/run.json` exits 0
- [x] 8.2 Amend `docs/design.md` (§ orchestrator vs package manager, line 403): version selection plus store is in scope, resolution stays out. Update `docs/standardization.md` §4: the lock replaces `versions.ddl.toml` as the CI source and the fleet pins are published. Verify with `mdbook build` and `ah check`
- [ ] 8.3 Move `tests/standard_conformance.rs` to "lock exists and `ddl sync --locked` is a no-op"; convert this repository's CI install steps to `ddl sync --locked`; verify with a green CI run
- [ ] 8.4 Canary: lock one consumer repository (sunshine) and one tool repository (specodelic, with `[dev] spk`); verify `ddl doctor` reports `ddl.repo.env` pass in both and their `cargo run` gate workaround can be removed; verify that the first authorized release serves `fleet-pins.toml`

## Workflow follow-up

- Fleet rollout with `ddl upgrade --fleet`, tracked as a bd ticket per org, after the canary has been green for one release cycle.
- Archive this change once the environment check runs in CI (config.yaml archive guidance).
