# Changelog

All notable changes to dulce-de-leche (ddl) are documented here.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- **Beads store back at `.beads/`**: the `.ddl/beads/` relocation
  (DDL-3jm9.1–.6) is reverted — bd's native layout returns, and with it the
  DDL-3jm9 bug class disappears. Doctor's beads checks, the instrumentation
  scoping and the hook chain judge `.beads/` directly; the tracked export is
  `.beads/issues.jsonl` (force-added past the global ignore), and the
  committed `.ddl/beads/` shims and export are gone. `just hooks` wires
  `core.hooksPath` to `.beads/hooks`.

### Removed

- **`ddl gates standard`** (the DDL-khio machinery): the command, the
  `.ddl/standard.toml` acceptance store, the `ddl-standard` pre-push hook,
  the `standard` CI recipe, and the standardization section that specified
  them. The doctor `ddl.repo.*` checks all stay; `ddl.repo.gates` no longer
  consults acceptances. The guide-stub form (`add-agent-doc-stubs`) and the
  session-close ritual are unchanged.

## [0.16.0] - 2026-12-28

### Added

- **Architecture enforcement on `ddl init --gates`** (#154): gates wiring
  now sets up enforcement, not just the harness. `pretender.toml` flips to
  `mode = "gate"` (surgical text edit — comments and unrelated tables
  survive byte-for-byte), the canonical `[[boundaries]]` table is appended
  when undeclared (features may not import features; everything may use
  core), `src/features/` + `src/core/` are scaffolded, and
  `versions.ddl.toml` pins move to the enforcement minimums (pretender
  0.15.0, testaruda 0.5.12) with rationale comments preserved. Idempotent:
  a rerun prints already-set lines and touches nothing. An unparseable
  `pretender.toml` is left untouched with a named warning — init never
  clobbers what it cannot read. Init prints the wai way as next steps:
  spec first in openspec (intent + 2–3 examples + one "not now"), `wai
  add research` / `wai add design` for decisions, `bd ready` for work.

- **`ddl.repo.enforcement` doctor check** (#154): raises notifications
  when architecture enforcement needs change — malformed `pretender.toml`,
  `mode` other than `gate`, no `[[boundaries]]` table, boundaries declared
  without the `features`/`core` layout, pins predating the enforcement
  minimums. Silent on live setups.

### Changed

- Fleet pins: pretender 0.15.0 (boundary enforcement, gate participation,
  baseline bypass), testaruda 0.5.12 (fail-closed zero-inventory exit 21,
  fail-closed genesis init).

## [0.15.2] - 2026-12-23

### Added

- **`ddl gates standard`** (DDL-khio): an enforceable gate for the fleet
  standard. `--adopt --reason <why>` records today's gaps in
  `.ddl/standard.toml` with an expiry; from then on a new gap, an expired
  acceptance or an acceptance for a fixed gap fails. Enrolled repos get a
  managed `ddl-standard` pre-push entry from `ddl init --gates`.
  `--fleet <dir>` reports every repo and fails on unenrolled ones and on
  dead git hooks.
- **Dead hooks are reported** (DDL-khio): `ddl.repo.hooks-path` warns when
  a hook declared in `lefthook.yml` has no live lefthook shim.

### Fixed

- **The hook activation hint works** (DDL-khio): `ddl init --gates` now
  says `lefthook install --force`; without it lefthook refuses while
  `core.hooksPath` is set, which bd does.

- **Beads gates follow the store into `.ddl/beads/`** (DDL-2zi8): in a
  relocated repo `ddl gates close-evidence` scanned the old
  `.beads/issues.jsonl`, found nothing and passed every close, while
  `ddl gates commit-citation` rejected every citation for lack of a store.
  Both gates, the emitted `ddl-close-evidence` hook and the doctor
  measurements now resolve the store's real location. Relocated repos see
  `ddl.repo.gates` drift until `ddl init --gates` re-renders the hook.

- **The store is resolved by tracked file, not directory** (DDL-3jm9.1):
  an empty `.ddl/beads/` directory no longer shadows a tracked `.beads`
  store, and `git show` reads repo-root-relative paths.

- **`ddl init --gates` keeps a moved repo on one ticket store**
  (DDL-3jm9.3): config, export and staging follow `.ddl/beads/`; the
  `bd init` in the tool cascade gets `BEADS_DIR` as a child-policy
  override, so a relocated repo never gains a second `.beads/`.

- **The standard gate judges committed content only** (DDL-3jm9.2,
  DDL-3jm9.4): beads-validation/beads-export read the real store and stay
  advisory to the gate; root-clean disk leftovers are advisory;
  instrumentation usage is decided by tracked files. A repo and its fresh
  clone now get the same verdict (fleet parity: 0 of 53 differ, was 10).

- **The documented enrollment order ends green** (DDL-3jm9.5): adopt →
  `ddl init --gates` → adopt again; `--adopt` prints both steps. The
  fleet report lists linked worktree/submodule checkouts as skipped
  (DDL-3jm9.6).

## [0.15.1] - 2026-12-15

### Fixed

- **checksums.txt entries with `./`-prefixed names resolve** (found
  provisioning kaya 0.4.2 in the fleet pass): `sha256sum ./dist/...`
  writes `./name` lines; shasum semantics treat `./name` and `name` as
  the same file, and the lookup now normalizes to the plain asset name.

## [0.15.0] - 2026-12-15

### Added

- **Post-commit gate guard against silent hook-chain skips**
  (DDL-12ar): the managed pre-commit chain ends with `ddl-gate-stamp`
  (marker `<git-dir>/ddl/gate-run` = `timestamp pre-commit-HEAD`) and a
  new managed `post-commit` hook verifies the marker matches the commit's
  parent. On absence or mismatch it prints a loud `GATE-FREE COMMIT`
  warning (the failure mode that motivated it: a commit landed once with
  the whole pre-commit chain silently skipped) and appends to
  `<git-dir>/ddl/gate-warn.log`, surfaced by the new `ddl.repo.gate-guard`
  doctor check. Post-commit is advisory by nature — the residual window
  is documented.

- **`[dev]` and dual-name shims on sync** (DDL-h31w): `ddl sync` now
  hardlinks a shim for every `[dev]` key (the dev override works right
  after sync, no hand-linking), and installs BOTH the invocation name and
  the registry name for tools whose binary name differs (specodelic
  ships `spk`; wild's corpus gate spawns `specodelic` — either spelling
  resolves to the same lock). Declared-tool shims are written only when
  the lock's store entry is actually installed — `ddl sync` verifies,
  `ddl install` provisions; a shim without bytes would shadow whatever
  PATH already serves (surfaced by CI's smoke step, exit 127).

### Fixed

- **`ddl migrate` refuses to relocate git-tracked paths without
  `--force`** (DDL-0p6t): a tracked file under the migration scope made
  phase-1 symlinking look like 22 deletions across 3 tracked dirs (rolled
  back via `--undo`). The refusal names the tracked blast radius before
  anything moves; `--force` announces the paths it relocates. `--local`
  stages a tracked leftover via `git mv` instead of orphaning it.

- **Legacy `versions.ddl.toml` retirement** (DDL-abwi): once a
  declaration exists, `ddl migrate` removes the legacy pins file
  (announced, `git rm`-ed when tracked), `ddl init` no longer scaffolds
  beside a declaration, and the `ddl.repo.pins` doctor check accepts the
  declaration as a pin source. The standard-conformance template asserts
  `.ddl/tools.toml` and treats the legacy file as absent-ok.

## [0.14.3] - 2026-12-15

### Fixed

- **npm store binds exec the launcher in place** (DDL-5f0m fleet
  rollout, four independent finds): npm's `.bin` entry is a symlink to
  the package's own launcher, and ESM launchers resolve imports
  relative to themselves (`dist/` beside `bin/`) — the bare copy into
  `bin/<tool>` broke every npm-channel store entry with
  ERR_MODULE_NOT_FOUND (`ddl install openspec` was dead on arrival).
  POSIX now binds a two-line stub that execs the real launcher in
  place; the package tree under `node_modules` keeps every relative
  path intact. Windows npm shims keep the copy behavior.

## [0.14.2] - 2026-12-15

### Fixed

- **Invocation-name shims** (DDL-5f0m fleet rollout): a tool whose
  binary name differs from its registry name (specodelic ships `spk`)
  got its shim linked under the registry key, so every gate that calls
  `spk` exited 127. Shims now link under the invocation name and the
  shim's resolution maps invocations back to the registry-keyed lock
  and store; dev overrides keep keying on invocation names, and the
  install hint names the invocation the user typed.

## [0.14.1] - 2026-12-15

### Fixed

- **Install precedence** (DDL-5e98.1.13 canary): the DDL-zw4 fast path
  (a tool already on PATH with a manifest entry was only recorded)
  short-circuited `ddl install` before the environment install, so on
  machines with pre-existing fleet tools the store never received the
  declared version and `ddl.repo.env` could never pass. The fast path
  now yields when the nearest environment declares the tool — the
  declaration wins over the pin; undeclared tools keep the
  recorded-only behavior.
- **Self row in locks**: a lock naming ddl exits cleanly. ddl's own
  install guard refuses self store-writes, so the store can never hold
  ddl; the shim now serves the running resolver for self names (spec:
  environment commands run on the resolver; the resolver's view is the
  reference) with an advisory when the locked version differs, and the
  environment check treats the running binary as the row's proof —
  silent on match, advisory on mismatch. Found blocking the canary
  meter on every machine with the fleet's own tools installed.

## [0.14.0] - 2026-12-14

### Added

- **Per-repo tool environments** (DDL-5e98 epic): `.ddl/tools.toml`
  declaration (exact versions, registry names) resolved into a
  deterministic, byte-stable `.ddl/tools.lock` with per-target sha256;
  `ddl sync` applies it, `ddl sync --locked` refuses drift without
  writing (CI installs run `ddl sync --locked` — §4 amended), `ddl
  install` changes only the nearest environment (`--global` supported,
  digest machine-verified, reinstall identity-checked), `ddl upgrade`
  moves the nearest environment to the offline pins (cache → embedded,
  never network on resolve), canary upgrades are declared divergences
  (`ddl upgrade <tool> --latest --reason`, `--fleet` skips declared
  divergences), and `ddl gc` reclaims shared-store space no live
  environment references.
- **Shared store and shims**: tools resolve through the nearest lock,
  falling back to a global default environment outside any repository
  (offline pins chain, 127 + install hint when absent everywhere);
  environment floor 0.13.0 (older declarations must `ddl upgrade ddl`);
  shims lead PATH in every shell and refuse newer lock schemas; resolve
  ~90µs on the 17-tool lock (bench-asserted 5ms budget); Windows
  shims/store paths; a tool repository runs its own HEAD through a
  `[dev]` override while environment commands always run the resolver.
- **Progressive agent docs**: one ddl-managed root `AGENTS.md` block
  (≤4KB, always rendered), per-tool guides under `.ddl/agents/<tool>.md`
  via `ddl agents sync` — foreign root blocks re-home, conflicting
  duplicates land in `<tool>.conflict.md`, `CLAUDE.md` reduces to an
  `@AGENTS.md` import (unique prose protected with a heading report);
  doctor flags missing guides, re-homable foreign blocks, conflicting
  conflict files, missing store entries, local-checkout installs and
  lock divergence; relocated `.ddl/<tool>/` state counts as tool use.
- **Tool state relocation** (replaces the phase-1 symlink farm):
  `ddl migrate` relocates tracked state with `git mv` and machine-local
  state with `rename` in one reviewable commit — `core.hooksPath`
  re-pointed before the commit so the commit itself runs the moved
  hooks; a failed commit rolls back hooks, moves, staging, gitignores
  and the pins file; `ddl migrate --local` finishes pulled clones;
  `--undo` restores phase-1 layouts; the session-close ritual renders
  the relocated variant (`git add .ddl/beads/issues.jsonl`, no `-f`).
  Dogfooded in this repository: wai, dont and bd state now live under
  `.ddl/`.

### Changed

- CI installs the declared tool environment via `ddl sync --locked`
  instead of per-tool pin installs; the dogfood-matrix CI pin is
  superseded by the lock (standardization §4 amendment).
- Migration no longer creates symlinks; repositories still on phase-1
  links run `ddl migrate --undo` first (restores the legacy layout, then
  migrate relocates in one commit).

## [0.13.0] - 2026-12-12

### Added

- **EGRP enforcement gates** (DDL-c0a9 epic, 26 tickets): close-evidence
  gate (staged beads closes must carry evidence — resolving SHA,
  `command` → `result`, disposition, or typed substantive reason; new
  bugs must declare `found_by`/`escaped_from` provenance),
  commit-citation gate (commit-msg must cite a ticket that exists in the
  tracked store), help-snapshot drift gate, selftest framework with
  runner canaries (cargo, pytest, vitest, bun, julia, just; swallowed
  failures detected), `ddl gates help-snapshot --update`.
- **beads ticket-schema stamping** (DDL-c0a9.21/.20): `ddl init --gates`
  stamps an on-close validation span into `.beads/config.yaml` with
  additive migrations; epics exempt from lane/estimate requirements.
- **E2E probe family** (DDL-c0a9.6): fresh-clone (README step extraction
  + container executor with per-step evidence), random-order suite probe
  (cargo nightly-shuffle, pytest-randomly fail-closed, vitest/bun seeds,
  julia offline; recorded seed + repro command), CLI surface-contract
  probe (built-tree enumeration, env-gated dump/trace hooks, verdict),
  declared scale probe, service-env probe with scrubbed-env detection.
- **Doctor repo checks** (DDL-8e1k, DDL-c0a9.3/.14/.19): close-evidence,
  commit-citation, bug-provenance, service-env, gate-fixtures measurement
  advisories (numbers-first details, skip-with-reason semantics) plus the
  wired-repo strict fixture.
- **Fleet rollout**: `ddl init --gates` arms the managed hook blocks,
  beads validation span, and status records across the fleet (10 repos
  armed 2026-12-12).

### Changed

- **genesis-vibes 0.17.1** (DDL-c0a9.22): advisory doctor measurements
  render pass-level entries carrying the measurement; doctor `--strict`
  counts plain warn/fail again. clap-tree surface enumeration builds the
  tree before walking (positionals surface) and matches trace tails
  against `argv[1..]` so real traces credit coverage (DDL-lgdo).
- clippy `-D warnings` debt cleared (DDL-9gso); stale post-union gate
  assertions fixed.

## [0.12.0] - 2026-12-01

### Added

- Release contract bundles (bd wild-twd): every GitHub release now attaches
  `ddl-<version>-contract-bundle.tar.gz` — the `wild extract` contract of the
  exact tagged checkout plus a digest-bound `manifest.toml` (tool, version,
  commit, profile, contract_sha256, extractor_version, extracted_at). The
  release publish job runs the pinned `wild-vibes` extractor before provenance
  generation, so the bundle digest is bound into `provenance.json`. Exit-1
  extractions (honest Unknown gap accounting) still attach; error-class exit 2
  fails the release. See the README "Contract bundle" section for the
  verification one-liner.

## [0.11.0] - 2026-11-27

### Added

- **repo-status single source of truth: `.ddl/status.json`** (DDL-76lm) —
  `ddl status` reads and refreshes a versioned status record (in-flight
  summary, tracker counts, per-feed `observed_at`/`staleness`) from real
  feeds (versions.ddl.toml, `.beads/issues.jsonl`, last git commit,
  openspec); per-feed staleness is content-diff based (volatile fields
  normalized out), never timestamps. `ddl status --refresh` runs the
  obtain → `podras brief --write` → `bd export` → atomic record-write
  ordering under the dot-ddl lock; the record's contract-precedence
  header resolves contradictory status claims from briefs, summaries,
  and exports. New `ddl.repo.*` doctor checks — `status-fresh`
  (record owed and fresh wherever a tracked brief/beads store exists),
  `beads-block` (canonical beads storage-semantics AGENTS.md block,
  written by `ddl init`), `brief-drift-gate` (emitted by
  `ddl init --gates` for repos with a committed brief render,
  replacing the hand-rolled `scripts/guards/brief-drift.sh` fork), and
  `unmanaged-status-artifacts` (hand-written root status narratives)
  — with error-identity parity between `--json` and human output.
  `ddl init` refreshes the record, so freshly gated repos are born
  doctor-clean

- **`ddl gates run`** — timeout-immune repo gate runner: spawns the gate
  (`just ci` by default) detached under `setsid`, so a killed ddl never
  kills the gate; waits with live output streaming, releases to a run
  handle (pid + log + status path) past `--wait-secs` (default 100s, below
  the common 120s harness timeout), refuses concurrent gate runs, and
  re-attaches to a live run (`DDL-9kz.6`)

- **`ddl doctor --strict`** — exits non-zero when any repo-hygiene
  diagnostic (`ddl.repo.*`) is at warn/fail level; the full report is
  emitted first, so gate consumers keep the structured evidence.
  Machine-scope findings (tool installs, nested tool doctors) do not fail
  a strict run (`DDL-9kz.2`)
- **repo-local `.gitignore` negation for `.beads/`** — `ddl init --gates`
  appends `!.beads/` + `.beads/embeddeddolt/`, so the tracked export is
  addable without `-f` while the embedded DB stays ignored (`DDL-9kz.2`)
- **three new `ddl.repo.*` doctor checks** — `ddl.repo.hooks-path` flags a
  `core.hooksPath` that points nowhere at error severity (the per-clone
  recurrence class behind DDL-uce: no git hook runs in such a checkout);
  `ddl.repo.just-ci` warns when a repo has no justfile or no `ci` recipe
  (silently opting out of the standard gate); `ddl.repo.readme-frontdoor`
  warns when README.md is missing any §5.1 front-door section, naming all
  misses in one finding
- **session-close protocol block** (DDL-9kz.1) — `ddl init --gates` now
  writes a second ddl-owned managed block (`SESSION-PROTOCOL`) into the
  repo-local AGENTS.md carrying the close ritual verbatim (quality gates,
  `bd close` with evidence, the exact `bd export -o .beads/issues.jsonl &&
  git add -f .beads/issues.jsonl && git commit` line, rebase + `git push`,
  `wai close`), so harnesses that stop at the repo root still see it.
  Idempotent, self-owned (a drifted span is rewritten in place), and
  drift-detectable (`ddl.repo.blocks` flags a missing or drifted span)

- **`podras` joins the managed registry** (16th tool, extension/experimental) —
  per-repository project-status brief for humans and AI agents
  (`charly-vibes/podras`). Capability matrix, README block, ecosystem map,
  troubleshooting list, and the §4 dogfood matrix updated; `ddl install podras`
  works once podras publishes its first crates.io/GitHub Release. ddl
  dogfoods it locally: `BRIEF.md`/`BRIEF.json` committed at the repo root.

### Fixed

- `ddl init --gates` no longer leaves a freshly gated repo doctor-RED:
  the status record is written as part of the init tail (advisory on
  failure; `ddl status --refresh` names the remaining step)

### Changed

- **the managed pre-commit pretender gate is armed** — the ddl-managed
  `ddl-pretender-gate` hook now runs `pretender check --staged --mode gate`
  instead of `--diff-only`. `--diff-only` computes the changed-file set from
  the *unstaged* tree, which is empty by construction at pre-commit time
  (everything is already staged), so the gate exited 0 without scanning a
  single file in every ddl-wired repo. `--staged` selects the staged path
  set and scans the **working-tree copy** of each selected path — a commit
  that does not touch files carrying pre-existing violations is not blocked
  (DDL-3fd intent). Known residual gaps: the *staged blob* itself is not
  scanned (index holds the violating version, worktree the clean one —
  index-accurate scanning needs `git show :path` support, tracked as
  DDL-api), and merge commits bypass the gate entirely (git does not run
  pre-commit for `git merge`; pre-merge-commit is not wired). Repos can
  override the command via `.ddl/config.toml` (`gates.pretender_gate`)
  (`DDL-sl9`). **Upgrading repos:** re-run `ddl init --gates` to adopt the
  armed gate. First blocked commit? `pretender check --adopt` adopts every
  current violation into the gate baseline (`pretender-baseline.json`);
  afterwards gate mode fails only on genuinely new findings — without a
  baseline, gate mode fails on any violation (`DDL-3zm`)
- **`ddl init` installs openspec project skills** — on openspec 2.1+ it runs
  `openspec init --tools agents --scope project`; older (2.0 has no `--scope`)
  or unparseable versions keep the artifact-only `init --tools none` with a
  warning, so an older or unscoped install never touches machine-global
  `~/.config/agents/skills`. Fleet pin bumped to 2.1.0 (`DDL-qfv`)
- **`ddl doctor`'s `ddl.repo.blocks` verifies what each tool publishes** —
  managed blocks for ddl/wai/beads, `openspec/config.yaml` for openspec —
  instead of requiring the `OPENSPEC:START` block openspec retired in 1.0.0;
  legacy and hybrid openspec layouts now report a migration warning pointing
  at `openspec update` (`DDL-ehu`)

## [0.10.0] - 2026-11-16

Provenance verification that accepts the fleet's own releases, the `ddl setup`
wizard, and the installer/module decomposition.

### Added

- **`ddl setup` — setup wizard step machine** — pre-flight → migrate → scope →
  delegate → verify, wired to the `setup` subcommand, with JSON failure events
  matching `init`'s emission contract and a TTFIF measurement harness
  (`DDL-g6w.1`–`DDL-g6w.8`)
- **URL-derived provenance identity** — the expected repository is read from
  the archive URL instead of a hardcoded ddl-own constant, so tools published
  from their own repositories verify (`DDL-9x4.1`)
- **Checksums-only channel for external origins** — third-party releases that
  cannot publish `provenance.json` (bd from gastownhall/beads) verify through
  their published `checksums.txt` / per-asset digest as a distinct, weaker
  status; charly-vibes origins still require checksum *and* provenance
  (`DDL-9x4.11.1`)
- **bajan in the managed registry** (`bajan-23s`)
- **Test-runner standard** — `just test` is the testaruda exec loop across the
  DDL repos (`DDL-85p`)
- **Contract bundle refusal law + base-contract cache core** (`wild-xgd`)

### Changed

- **Installer, diagnostics, gates, platform, `dot_ddl`, and commands split into
  modules**, with functions decomposed to the complexity budgets — behavior and
  public entry points preserved
- **Seed pins refreshed** in `versions.ddl.toml` and this repo's CI:
  pretender 0.11.1, wai-cli 2026.11.11, testaruda 0.5.9, openspec 2.0.0,
  bd 1.3.4 (checksum-verified)
- **zip 2 → 9** — every zip 2.x release is yanked on crates.io (#92)
- **CI installs testaruda and pytest 9.0.3** — the `just test` recipe cannot
  run without them

### Fixed

- **Reap child status after pipe EOF** in `run_child_captured`
- **`init` doctor-clean e2e skips with a named drift reason** when PATH tools
  differ from the fleet pins (`DDL-gef`)
- **Troubleshooting tool list matches the registry**, covered by the drift
  test (`DDL-2rn`)
- **`ddl setup` runs the wizard step machine** instead of the placeholder
  (`DDL-g6w.8`)

### Documentation

- Ecosystem standard gains the README front-door contract and the requirement
  that releases ship prebuilt binaries; ddl's README conformance status
  corrected; `llms.txt`/`llm.txt` book sync for the wizard.

## [0.9.0] - 2026-10-16

Security-hardening release (SEC-01 through SEC-07 remediation) plus
init/gates reliability and fleet-standard compliance.

### Added

- **`install.sh` — checksum-verified stable bootstrap** — the curl\|bash path
  verifies a published SHA256 before installing ([DDL-1ay], SEC-03 green)
- **Bounded downloads, extraction, and child execution** — timeouts, size
  limits, and process groups across the install/upgrade paths ([DDL-1z1],
  SEC-02 green)
- **Stage-then-atomically-replace binary upgrades** — no more half-written
  binaries on interrupted upgrades ([DDL-4oi], SEC-01 green)
- **Install lock with artifact identities** — locked replay policy and
  deterministic release-age upgrade policy ([DDL-5bs])
- **Reject release downloads when verification is unavailable** — fail-closed
  instead of silently skipping checksums ([DDL-yts])
- **lefthook template chains bd hooks** — `init` writes the DDL block,
  reconciles the manifest, and scaffolds pins ([DDL-fw7])
- **Beads tracked-export invariant** — new `ddl.repo.beads-export` doctor
  check plus a pre-flip export guard in gates wiring
- **Fleet-standard compliance doctor checks** ([DDL-rod])
- **Managed tool registry growth** — `wild` and `funkalization` (#12,
  experimental); `dot_ddl` tracked check migrated onto `genesis::git`
- **CI recipes** — advisory + secret-scan recipes backing the release
  security gate

### Fixed

- **Atomic manifest replacement with dedicated lock file** ([DDL-8u8],
  SEC-01) and **race-free no-follow manifest opens** closing the
  check-then-open swap window; refuse manifest writes redirected by links
  outside the project ([DDL-sg8], SEC-05)
- **Reject artifacts from unexpected publisher/build identity** ([DDL-wof],
  SEC-03/06)
- **Surface and retry failed channel propagation** ([DDL-9e7], SEC-07)
- **Release credentials scoped** — publish gated on tests + security (SEC-06)
- **init UX** — config-step failures are advisory so gates wiring always
  completes ([DDL-6ox]); skills-scope select only on interactive stdio;
  `bd init` gets a 300s budget for the embedded Dolt bootstrap on loaded CI
  runners
- **Gates** — pre-commit template tolerates nothing-to-lint and gates
  pretender diff-only ([DDL-3fd])

## [0.8.0] - 2026-10-08

### Added

- **`ddl init --gates`** — wires lefthook pre-commit/pre-push managed blocks
  (`ah check`, `pretender check --mode gate`, `spk lint openspec`), `.gitignore`
  entries, and beads no-db mode; idempotent and self-repairing against the
  espectacular managed-block mangle class ([DDL-6zn.2])
- **Versioned structured envelope contract for `doctor`/`status`/`init` JSON**
  — `data = {summary, diagnostics: [{tool, check, level, detail, fix?}]}`;
  summary is recomputed from the items so counts can never contradict them,
  `fix` is omitted-never-null, and informational detail moved out of doctor
  into `ddl status` (envelope_version 0.1, pinned by CI contract tests)
  ([DDL-6zn.4])
- **Repo-aware doctor** — four machine-checkable repo-scope checks
  (`ddl.repo.gates`, `ddl.repo.blocks`, `ddl.repo.gitignore`, `ddl.repo.pins`)
  defining "this repo is ddl-initialized/conformant"; checks register only
  inside a git repo so their presence is the signal ([DDL-6zn.5])
- **Generated help examples + canonical tool alias resolution** —
  install/init help examples are generated from the registry (no more stale
  hand-written lists); one shared resolution entry point accepts canonical
  names and aliases uniformly across `init` and `install`, with guidance when
  ddl self-references are passed as tools ([DDL-6zn.8])

### Fixed

- **Init cascade failures are hard failures** — a failed tool-init step no
  longer exits 0; the run fails with a resume summary naming the exact
  finish command and selective re-run (`ddl init --tools <failed>`), with
  prerequisite ordering (openspec before ah) and idempotent-until-green
  semantics ([DDL-6zn.3])
- **`ddl migrate` git-tracked safety** — phase-1 symlink migration no longer
  corrupts git-tracked config dirs (tracked files no longer show as deleted);
  `--undo` is non-destructive and clears stuck `migration_state: "phase1"`
  residue ([DDL-6zn.7])

### Documentation

- Book documents the `ddl feedback` subcommand ([DDL-6zn.6])

## [0.7.0] - 2026-09-29

### Added

- **`ddl catalog` command** — one command answering "what tools exist, what
  does each do, how to invoke" from the tool registry. Human table grouped
  by adoption category; `--json` emits a genesis `List` envelope. Generated
  `docs/capability-matrix.md` is drift-checked against the registry in CI
  ([DDL-91a])
- **`ddl feedback` subcommand** — files an issue to
  `charly-vibes/dulce-de-leche` via `gh` (`bug|feature|question|chore`);
  piped stdin (multi-line input promotes the first line to the title),
  `--title` override, `--dry-run`, and `--from-last-error`. Failed ddl
  commands are now recorded to the genesis scratch store so
  `--from-last-error` auto-reports the last failure ([DDL-isi])
- **Checksum verification for binary installs** — downloaded release
  binaries are sha256-verified against the release's published
  `checksums.txt` (per-asset `.sha256` fallback) before extraction; a
  mismatch aborts naming the tool, an absent checksums file warns and
  proceeds ([DDL-5ph])
- **Registry partition surfaces adoption tiers** — every managed tool is
  tagged `core`/`recommended`/`extension` plus a maturity level
  (stable/working/tracer-bullet/spec-stage), rendered in `ddl status` and
  version JSON ([DDL-3i4])

### Fixed

- Binary installs no longer record `unknown` (or `vunknown`) as the
  installed version: the just-downloaded binary in `.ddl/bin` is probed
  directly when it is not yet on the current process's PATH ([DDL-x0m])
- `ddl install` on a PATH-but-untracked tool now records a manifest entry
  instead of silently skipping the record ([DDL-zw4])
- CI flake: init tests no longer hit the network for real `npx` skill
  installs — `incitaciones` is stubbed on PATH in tests

### Docs

- `docs/capability-matrix.md` — generated intent → tool table, drift-
  checked against the registry ([DDL-91a])
- openspec specs and project.md synced to the current 11-tool registry;
  stale `fotos-mcp`/`fabbro` references removed ([DDL-gap])

## [0.6.0] - 2026-09-28

### Changed

- **Removed `fotos-mcp` and `fabbro` from the managed toolset** — the fotos
  desktop app repo and the fabbro Go CLI are out of scope for ddl's
  registry, compat matrix, legacy-config migration, and post-install init.
  Their tap formulas remain published for manual installs.

### Added

- **`bd` (beads) joins the managed toolset** — binary download from
  `gastownhall/beads` releases (assets named `beads_*` shipping the `bd`
  binary, via the new `binary_asset_prefix` override). No cargo fallback:
  the `beads` crate on crates.io is an unrelated package, so the cargo
  fallback is now gated on the tool actually having a crates.io package
  (`cargo_installable`). Install-only — bd manages repo-local `.beads/`
  itself; post-install init runs `bd init --non-interactive`.
- **`openspec` joins the managed toolset** — npm-distributed
  (`@fission-ai/openspec`); npm install/version/upgrade paths now use
  `npm_package` so scoped packages work. GitHub releases at
  `fission-ai/openspec` serve the binary-first path. Install-only —
  openspec manages the repo-local `openspec/` directory itself;
  post-install init runs `openspec init --tools none`.
- Corrected specodelic's legacy config mapping: `.specs/` (its spec
  corpus), not `.beads/` (which belongs to bd).

## [0.5.0] - 2026-09-15

### Changed

- Simplified install chain to **binary-first on every platform** with `cargo
  install` as the runtime fallback (when a release binary is unavailable and
  cargo is present); Homebrew and Scoop leave ddl's install decision path
  entirely — the tap and bucket remain published for manual installs
  ([DDL-ei3], openspec `simplify-install-chain`)
- Removed `InstallMethod::Brew`/`InstallMethod::Scoop`, placeholder-formula
  detection, and brew/scoop install paths (dead code after the decision change)

## [0.4.0] - 2026-09-15

### Added

- `whisper` joins the managed toolset as `turu` (`whisper-vibes` crate) —
  install-only; its state is home-dir global (`~/.whisper/`), not repo-local
  config ([DDL-9c2])
- `incitaciones` joins the managed toolset — npm-distributed (`InstallMethod::Npm`),
  install-only like fotos-mcp ([DDL-b33])
- `ddl init` checks for globally installed incitaciones skills (`~/.agents/skills/`,
  detected via the `installed-from: incitaciones` frontmatter marker) and prompts
  to install them globally, locally, or skip when missing; `--yes` installs
  globally, `--json` is check-only ([DDL-b33])
- `ddl doctor` reports incitaciones skill installation state (global, local-only,
  or missing) ([DDL-b33])
- 3-platform smoke gate (macOS, Linux, Windows) validating real release binaries
  end-to-end ([DDL-ei3])

### Changed

- `ddl init` now always runs `wai init` — even when wai was already installed —
  so every init guarantees the `.wai/` PARA structure exists ([DDL-b33])

### Fixed

- Windows: manifest writes now retry through AV file-lock contention with
  exponential backoff, and a single writer handle eliminates the `LockFileEx`
  self-deadlock ([DDL-71i])
- GitHub API calls now send `GITHUB_TOKEN` and surface a distinct rate-limit
  error ([DDL-2rb])

## [0.3.0] - 2026-08-05

### Added

- `--verbose` flag now works: emits trace messages to stderr during install,
  upgrade, and init across all install methods (binary, cargo, brew, scoop)
  ([DDL-02a])
- 33 new integration tests across doctor, install, scope, status, and version
  commands ([DDL-1n7], [DDL-4xc], [DDL-8z4], [DDL-kl3], [DDL-nj1])

### Fixed

- `init --json` now emits multiple separate JSON objects instead of one
  concatenated blob ([DDL-xhy])
- `status`, `doctor`, `version` no longer silently create `.ddl/` directory
  ([DDL-3dq])
- JSON error envelope now shows the actual error message instead of Rust
  Debug format ([DDL-tvm])
- `status_summary` reports the correct installed tool count ([DDL-2o3])
- `migrate` is now idempotent — re-running produces the same result
  ([DDL-40e])
- `doctor --fix` now actually applies the documented fixes ([DDL-9ge])
- Prevent concurrent manifest updates from losing entries ([DDL-h1l])
- Three P0 migrate bugs: single-file config corruption, symlink path
  normalization, edge cases ([DDL-cbp], [DDL-0yp], [DDL-el9])
- P3 bugs: user_agent, banner, fotos-mcp, network warning leak

### Changed

- Adopted genesis v0.6.0 envelope API — all 9 `json_output` call sites
  updated with `cli_version` arg ([DDL-iqv])

### Documentation

- Updated `docs/design.md` and `CLAUDE.md` from "Design phase" to "Implemented"
- Fixed symlink direction in `README.md` and `docs/src/architecture.md`
  (legacy → `.ddl/`, not `.ddl/` → legacy)
- Documented `-v`/`-vv`/`-vvv` progressive verbosity levels
- Fixed exit code table in `docs/src/commands.md` (all errors exit 1)
- Added footnote for `--profile minimal` as a reserved future feature

## [0.2.0] - 2026-07-31

### Added

- Adopted 6 genesis v0.4.0 modules: `guide` (CliVerbosity, CliFormat),
  `cli` (completions, version-json), `config` (DdlConfig), `fixture`
  (test helpers), `aix` (agents block generation)
- Interactive `ddl init` with cliclack multi-select tool picker
- `--yes` non-interactive mode for CI
- `--json` output on all commands (genesis-vibes envelope format)
- Health diagnostics: subprocess calls to each tool's status/doctor
- Version compatibility matrix with dynamic fetch + embedded fallback
- Cross-platform CI: fmt + lint + test + build on push
- Release workflow: cross-compile 5 platforms → crates.io → Homebrew → Scoop
- Docs workflow: mdBook → GitHub Pages

### Fixed

- Homebrew/Scoop placeholder detection before install

## [0.1.0] - 2026-07-30

### Added

- Initial crate scaffold with CLI (clap derive)
- Platform detection (macOS, Linux, Windows, ARM/AMD64)
- Binary download, cargo install, brew install, scoop install
- `ddl init`, `ddl install`, `ddl status`, `ddl doctor`, `ddl version`,
  `ddl upgrade`, `ddl migrate`, `ddl scope` commands
- Dot-ddl directory management (create, find, migrate, undo)
- Error types with miette diagnostics
- 21 tests, CI pipeline

[DDL-02a]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-02a
[DDL-1n7]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-1n7
[DDL-4xc]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-4xc
[DDL-8z4]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-8z4
[DDL-kl3]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-kl3
[DDL-nj1]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-nj1
[DDL-xhy]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-xhy
[DDL-3dq]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-3dq
[DDL-tvm]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-tvm
[DDL-2o3]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-2o3
[DDL-40e]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-40e
[DDL-9ge]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-9ge
[DDL-h1l]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-h1l
[DDL-cbp]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-cbp
[DDL-0yp]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-0yp
[DDL-el9]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-el9
[DDL-iqv]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-iqv
[DDL-b33]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-b33
[DDL-9c2]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-9c2
[DDL-2rb]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-2rb
[DDL-71i]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-71i
[DDL-ei3]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-ei3[DDL-91a]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-91a
[DDL-isi]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-isi
[DDL-5ph]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-5ph
[DDL-3i4]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-3i4
[DDL-x0m]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-x0m
[DDL-zw4]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-zw4
[DDL-gap]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-gap
[DDL-6zn.2]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.2
[DDL-6zn.3]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.3
[DDL-6zn.4]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.4
[DDL-6zn.5]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.5
[DDL-6zn.6]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.6
[DDL-6zn.7]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.7
[DDL-6zn.8]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-6zn.8
