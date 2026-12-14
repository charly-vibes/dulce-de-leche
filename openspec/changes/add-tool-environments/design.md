# Design

## Context

Facts from the code:

- **Latest-only installs.** `fetch_latest_release` (`src/installer/install.rs:208`)
  installs the latest release into a single global directory, `~/.ddl/bin`
  (`src/installer/probe.rs:77-122`). `cargo install` and `npm install -g` run
  unpinned.
- **Pins are CI-only.** `versions.ddl.toml` reaches the binary only through
  `FLEET_VERSIONS_PIN` (`src/manifest.rs:26-33`), as the fleet-canonical pin
  set used for scaffolding and CI. The only runtime pin check is the e2e
  doctor-clean contract (`tests/init_canonical.rs:337`).
- **The lock is machine-local.** `.ddl/lock.json` (`InstallLock`,
  `src/manifest.rs:160-215`) records one verified artifact identity per tool
  for the current machine: version, URL, sha256, contract sha. It is not
  per-target and not shared.
- **ddl's install directory is not used.** On the measured machine
  (2026-12-14), `~/.ddl/bin` is not on PATH and holds only `wai`. The 17
  binaries that run come from `~/.cargo/bin` and linuxbrew. PATH order is
  `~/.bun/bin`, then `~/.cargo/bin`, then linuxbrew.
- **Overlap with `add-fleet-bundle-distribution`.** That change stages bundle
  archives into `.ddl/bin`. Here the bundle becomes an artifact source for the
  store, and its manifest digests feed the lock.

See proposal.md for the measured evidence.

## Goals / Non-Goals

**Goals:**
- Local sessions, git hooks and CI execute byte-identical, verified tool
  binaries for a repository.
- A tool's own repository can run its HEAD build without changing any other
  repository's binary.
- Upgrading a tool is a per-repository act that can be staged (canary repo
  first) and reverted with `git revert` of the lock.

**Non-Goals:**
- Version ranges, solvers, or transitive dependencies. Managed tools are leaf
  executables.
- Shell activation hooks (direnv/mise-activate style).
- Managing non-fleet toolchains (rustc, node, julia).

## Decisions

### D1. The mechanism is per-repository; the default policy is fleet lockstep

**Evidence on divergence.** The Rule-of-5 review (DRAFT-001) asked whether any
repo needs a different version from another. The evidence:

- A text search of 90 days of sessions for an ecosystem tool's new release
  breaking a consumer repo found no case. Only one is recorded: DDL-cxh,
  where ah 0.12.3 broke the init cascade.
- The 162 drifted pins are pins nobody bumped, not intentional divergence.

So the policy is **lockstep**: a repo lock equals the fleet pins unless
`[diverge]` says why.

**Why the mechanism is still per-repository.** Its value does not depend on
divergence:

1. Local and CI execute the same bytes. Today only CI is pinned.
2. An upgrade can be staged, one canary repo before the rest. This is
   standardization §4's "a broken release must not break the whole fleet",
   extended to developer machines.
3. The dev override gets a resolution layer to plug into.
4. Shadowing by PATH order goes away.

**Alternative considered: global lockstep only.** Keep one global binary per
tool, bump every repo's `versions.ddl.toml` together, and make doctor compare
pins to PATH (DDL-fkmt). This is cheaper, but it keeps three problems:

- every upgrade lands on every repo at the same instant;
- a tool repo's HEAD still competes with the release for the one global slot;
- CI and local can still differ.

Rejected for those reasons. Its doctor comparison survives as the
environment check.

**Where the fleet pins come from.** The fleet pins are a published file,
`fleet-pins.toml`, generated from this repository's `.ddl/tools.toml` by the
release workflow and published next to `compatibility.json`. ddl obtains it
the same way as the compatibility matrix (`src/compat.rs:27-150`): fetch,
then `<ddl home>/fleet-pins-cache.toml`, then the copy embedded at build time.

Only the resolver's view counts. A repository that locks an older ddl does not
get older fleet pins. Pins therefore move when the published file moves, not
only when ddl itself is released.

**Upgrades and canaries.**
- `ddl upgrade` moves a repository to the fleet pins, so a routine upgrade
  never creates a divergence.
- A canary runs `ddl upgrade <tool> --latest --reason …`, which writes the
  `[diverge]` entry.
- Once the fleet pins catch up, sync removes that entry.

This removes the contradiction between "latest per repo" and "equal to the
fleet pins".

### D2. Shims, not shell activation

Agent harnesses run non-interactive bash, which does not run prompt hooks.
lefthook, git hooks and CI resolve tools through PATH. A shim on PATH is the
only mechanism that reaches all of them.

- **Form:** the shim is the global ddl binary itself, not a second binary
  target. `src/main.rs` dispatches on the name it was invoked as: as any
  managed tool name other than `ddl`, it runs the resolver (`src/shim.rs`)
  before parsing any CLI arguments.
  - **Placement:** one entry per tool name in the shims directory, hardlinked
    where the filesystem allows (including NTFS without developer mode) and
    copied otherwise. Never a symlink. A copy costs about 7 MB per tool.
  - **Why not a separate small binary:** it would be a second release
    artifact, which could drift from the ddl that writes the lock schema.
- **Speed:** lock resolution is a directory walk plus a TOML parse, budgeted
  at under 5 ms. The CLI constraint is under 100 ms. Dev overrides are
  outside this budget (D6). It is measured with a criterion benchmark
  (`benches/shim.rs`, `[[bench]] harness = false`).
- **CI:** `ddl sync` installs the shims and, when `GITHUB_PATH` is set,
  appends the shims directory to it. Otherwise a non-interactive run prints
  an `export PATH=` line. CI runners never source a shell profile.
- **Alternatives:**
  - mise/asdf as an external dependency: rejected, it would add a non-fleet
    prerequisite to "one binary".
  - `ddl exec <tool>` only: rejected, because hooks and agents call bare tool
    names.

### D3. The store layout is content-addressed by tool, version and target

- **Layout:** `<ddl home>/store/<tool>/<version>/<target>/`, holding the
  binary plus an `identity.json` (sha256, source, provenance and contract
  digests). This reuses the `LockEntry` fields.
- **Immutable once verified:** the store is never written in place. An
  install goes to a staging directory and is renamed into place, which reuses
  `src/installer/staging.rs`.
- **Per-method store entries:**
  - cargo-only tools: `cargo install --root <entry> --version <v> --locked`;
  - npm tools: `npm install --prefix <entry> <pkg>@<v>`, and the shim executes
    `<entry>/bin/<name>`.
- **Lock targets:** for cargo and npm tools, the lock records the method and
  version per target, with no sha256, because those builds are not
  reproducible across machines. Doctor labels them `Unverified-build`,
  mirroring the existing `VerificationStatus` labels.

### D4. The committed lock replaces `.ddl/lock.json`

- **Schema:** `.ddl/tools.lock` is TOML with `schema = 1`, plus one table per
  tool and one sub-table per target holding `source`, `sha256`, `provenance`
  and `contract_sha256`.
- **Migration:** `.ddl/lock.json` is read once and its entries are merged as
  the current machine's target. After that, the store's `identity.json` holds
  the machine-local install record.
- **Format:** TOML over JSON because the repo already edits `versions.ddl.toml`
  and `.ddl/config.toml` by hand, and diffs of the lock are reviewed in PRs.

### D5. Resolution order inside the shim

1. A `[dev]` entry in the nearest `.ddl/tools.toml`.
2. The nearest `.ddl/tools.lock`. If it exists, it is authoritative: a tool
   it does not list exits 127. Falling back to the global environment would
   let local and CI run different versions.
3. Only when no repository lock exists: the global default environment's
   lock.
4. Otherwise exit 127 with remediation.

Never "next binary on PATH": a silent fallback is exactly the failure this
change removes.

- **Shims are global:** they are not themselves selected by any repo lock.
  The `ddl` entry chooses which `ddl` the `ddl` shim executes for ordinary
  commands.
- **Environment commands run on the resolver.** `sync`, `install`, `upgrade`
  and `gc` are handled by the resolver's own ddl, whatever the lock says.
  Every repository today pins a ddl from before this change (0.7–0.13), which
  could not run them.
- **Floor for the ddl entry.** A lock's `ddl` entry must be at least the first
  environment-aware release, so ordinary ddl commands such as `doctor` (which
  owns the environment check) understand the lock.
- **Schema guard:** a resolver that sees a newer lock schema refuses rather
  than guessing.

### D6. Dev override freshness

- **Rule:** the shim runs the declared incremental build (for example
  `cargo build --release --quiet`) on every call, then executes the output.
  Freshness is delegated to the build tool, whose no-op check is what
  `cargo run` costs today in the repos that already use it in their gates
  (specodelic, sunshine).
- **Opt-out:** `DDL_DEV_SKIP_BUILD=1` skips the build when the binary exists,
  for hot loops.
- **Alternatives:**
  - mtime comparison against `git ls-files`: rejected. It is a full-tree
    stat on every call, misses untracked new files, and breaks the 5 ms
    budget anyway.
  - never rebuild: rejected; that is the stale-binary failure this change
    targets.

### D7. CI uses the same lock

`ddl sync --locked` replaces per-tool pinned install steps. The lock then
becomes the single source for CI pins. `tests/standard_conformance.rs` moves
from "`versions.ddl.toml` exists" to "`.ddl/tools.lock` exists and
`ddl sync --locked` is a no-op".

## Risks / Trade-offs

- **[Risk] Shims are not first on PATH**, for example a harness that snapshots
  PATH. → `ddl doctor` fails on shadowing directories, and `ddl init` writes
  the profile line. The shim also sets `DDL_SHIM=1`, so `ddl doctor` can tell
  whether the running tool came through a shim.
- **[Risk] Disk growth from many versions.** → `ddl gc` over registered
  environments. `ddl sync` records each lock path in
  `<ddl home>/environments.toml`, and gc drops records whose path no longer
  exists. gc also reads `.ddl/tools.lock` on every local branch
  (`git for-each-ref refs/heads` plus `git show <ref>:.ddl/tools.lock`), so
  switching to an unmerged branch offline still finds its versions.
- **[Risk] Some tools call other tools by name** (ddl calls bd and podras;
  lefthook calls everything). → They hit the shim and get the same repo's
  locked versions. That is the intended behaviour, and integration tests
  cover it.
- **[Risk] Agents keep running `cargo install --path`**, putting binaries
  into `~/.cargo/bin`. → The shims precede it, so the agent's binary is
  shadowed. Doctor warns about local-checkout installs and names the `[dev]`
  override.
- **[Trade-off] npm and cargo-built tools cannot carry a cross-machine
  sha256.** → They are labeled `Unverified-build`, not refused, like existing
  contractless installs. The environment check passes with them listed.
- **[Trade-off] Dev overrides pay the build tool's no-op check on every
  call**, including inside git hooks in the tool's own repository. →
  Accepted; it is today's `cargo run` cost, and `DDL_DEV_SKIP_BUILD` opts
  out.
- **[Risk] Windows:** the shim is an `.exe` hardlink or copy and there is no exec bit;
  the store path is under `%LOCALAPPDATA%\ddl\`. → Covered by a Windows CI
  job before rollout (repo rule: test on all three platforms).

## Migration Plan

1. **Ship in ddl, inactive by default.** No shims are installed until
   `ddl init` or `ddl sync`. The existing global binaries keep working.
2. **Pilot.** Run `ddl sync` in dulce-de-leche first. Its `.gitignore:40`
   ignores all of `.ddl/`; replace that with a ddl-owned `.ddl/.gitignore`
   that keeps `tools.toml` and `tools.lock` tracked. Then add the dev override
   for `ddl` itself.
3. **Tool repos.** Add `[dev]` overrides in the tool repos with the most
   stale-binary sessions first: specodelic, espectacular, wild, testaruda,
   wai, pretender.
4. **Fleet rollout.** Run `ddl upgrade --fleet` to write locks equal to the
   fleet pins, and convert CI to `ddl sync --locked`.
5. **Rollback.** Remove the shims directory from PATH, then revert the lock
   commit. The store is inert without shims.

## Open Questions

- Should `ddl gc` run automatically after `ddl upgrade --fleet`, or stay
  manual? This does not change the specs: gc behaviour is specified either
  way.
