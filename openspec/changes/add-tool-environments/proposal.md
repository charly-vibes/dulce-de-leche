# Proposal

## Why

Every repo resolves managed tools from one global PATH. Nothing enforces the pins
in `versions.ddl.toml`: only CI reads them.

Measured 2026-12-14 (`.wai/projects/dulce-de-leche/research/2026-12-14-presentation-redesign-90-day-error-analysis-p.md`
plus the Rule-of-5 review recorded against it):

- **Pins vs installed binaries.** In all 30 fleet repos that carry pins, the
  pins disagree with the installed binary: 162 of 215 comparable pins.
- **Shadowed and outdated binaries.** `bd` has two binaries on PATH: cargo
  1.3.0 shadows brew 1.4.0, and the pin is 1.3.4, which matches neither. The
  installed `openspec` is 1.15.0, but the pin and `ddl init`'s project-scope
  path need 2.1.
- **ddl's installer is not what runs.** `~/.ddl/bin` is not on PATH and holds
  only `wai`. Every binary that actually runs came from a hand-run
  `cargo install` into `~/.cargo/bin`, or from linuxbrew.
- **Stale binaries come from tool development.** 121 main sessions blame a
  stale binary, and 101 of them (83 %) were in the tool's own repo, working
  on HEAD against an older installed copy. 53 sessions ran
  `cargo install --path .`, which replaced the binary every other repo uses.
  Some repos hard-code `cargo run` in their gates to avoid this.
- **Agents keep checking.** In 20.7 % of the 2,615 main sessions, agents
  probe `which <tool>`: probes the session skills prescribe (`turu`) and
  `strings $(which …)` investigations are excluded from that count. 18.7 % run
  `<tool> --version`.

The pins exist so that "a broken release of any tool must not break CI of the
whole fleet" (`versions.ddl.toml` header, standardization §4). On developer
machines and agent sessions, that protection does not exist today.

## What Changes

- **New: per-repo tool environment.** `.ddl/tools.toml` declares the tool
  versions a repo uses. `.ddl/tools.lock` is committed and records each
  resolved version with a sha256 per target platform. The lock carries a
  schema version.
- **New: shared tool store.** Each `(tool, version, target)` is installed
  once into an immutable store under ddl's home directory and shared by every
  repo that locks it. Artifacts are obtained through the existing install
  methods (release download, `cargo install --root`, `npm install --prefix`).
  ddl adds no package resolution: pins are exact and tools have no
  dependency graph.
- **New: shims.** Each managed tool name is a hardlink (or copy) of the ddl
  binary in a shims directory that sits first on PATH. ddl dispatches on the
  name it was invoked as. A shim finds the nearest lock above the
  cwd and executes the locked binary from the store. Hooks, CI and
  non-interactive agent shells all reach the right version without a
  shell-activation hook. In CI, `ddl sync` adds the shims directory to PATH
  itself (`GITHUB_PATH`).
- **New: dev override.** In a tool's own repo, `[dev]` in `.ddl/tools.toml`
  runs the repo's incremental build and then its build output. Running HEAD
  never touches the store or another repo's binary.
- **New: global default environment.** An explicit lock that answers only
  when no repo lock exists. A repo lock that omits a tool fails with a
  remediation hint, so local and CI cannot disagree. The shim never silently
  falls back to "whatever is on PATH".
- **New: `ddl sync [--locked]`.** Installs everything a lock names into the
  store; offline when the store already holds it. CI calls it in place of
  per-tool pinned install steps.
- **New: environment commands always run on the resolver.** `sync`,
  `install`, `upgrade` and `gc` run in the shims' own ddl, never in an older
  repo-locked ddl. A repo cannot lock a ddl below the first environment-aware
  release.
- **New: fleet lockstep by default.**
  - The fleet pins are a published file, fetched like the compatibility
    matrix, cached, with a copy embedded in ddl as the last fallback.
  - A repo's lock equals the fleet pins unless the repo declares a divergence
    with a reason, and doctor warns on an undeclared divergence.
  - `ddl upgrade` moves a repo to the fleet pins.
  - `ddl upgrade --latest --reason …` is the canary path: it records the
    divergence. The next sync drops that record once the fleet pins catch
    up.
- **New: `ddl gc`.** Removes store entries that no registered environment
  locks, in its working tree or on any local branch. `ddl sync` registers
  each environment it writes.
- **Lock keys are registry names** (`ddl`, `ah`, `bd`). Crate and package
  names (`dulce-de-leche`, `espectacular`) are normalized on import.
- **Modified: `ddl install` / `ddl upgrade`.** Both write to the store and to
  the repo's lock. They no longer replace a binary that other repos use.
  `--global` targets the global default environment; `ddl upgrade --fleet`
  applies one upgrade across many repos.
- **Modified: doctor.** A new environment check covers four cases:
  - a lock entry is missing from the store;
  - shims are not ahead of other tool directories on PATH;
  - a managed tool on PATH was installed from a local checkout
    (`cargo install --list` shows a path);
  - a repo diverges from the fleet pins without declaring it.
- **Legacy input:** `versions.ddl.toml` stays readable. `ddl sync` imports it
  into `.ddl/tools.toml` when that file is absent. Removing it from the root
  is the job of `relocate-tool-state-into-dot-ddl`.

Affects every managed tool (all 17) and all three platforms. **BREAKING** for
anyone relying on `ddl install`/`ddl upgrade` replacing a global binary.

**Out of scope:**
- package resolution, version ranges and dependency solving;
- a unified launcher: shims are transparent and each tool keeps its own CLI
  grammar;
- relocating tool config (separate change);
- agent-doc generation (separate change);
- the fleet bundle channel (`add-fleet-bundle-distribution`), which becomes
  one artifact source for the store and is not redesigned here.

**Boundary amendment:** `docs/design.md:403` ("ddl … does NOT reimplement
package resolution. This is a hard boundary") remains true. Version selection
plus a store is new scope, and the design records it explicitly.

## Capabilities

### New Capabilities
- `tool-environments`: per-repo declared and locked tool versions, the shared
  versioned store, shim resolution (nearest lock, dev override, global
  default), lock schema compatibility, `ddl sync`, and the fleet-lockstep
  policy.

### Modified Capabilities
- `bootstrap`: `ddl install` installs into the store and records the version
  in the repo lock instead of replacing a global binary.
- `version-management`: `ddl upgrade` advances lock entries and installs into
  the store; other repos keep their locked versions.
- `health`: adds a doctor environment check covering lock, store and PATH
  precedence, local-checkout installs, and undeclared divergence.
- `dot-ddl`: adds `.ddl/tools.toml` and `.ddl/tools.lock` as committed
  environment files.

## Impact

- **Code:**
  - `src/installer/{install,method,probe,staging}.rs`: destination becomes the
    store; cargo and npm installs gain `--root`/`--prefix`.
  - `src/manifest.rs`: `InstallLock` evolves into the committed lock schema;
    `parse_fleet_pins` becomes the legacy import.
  - New modules: shim resolver, store, sync command.
  - `src/diagnostics/repo_checks.rs`: the environment check.
  - `src/cli.rs`: `sync` subcommand.
- **Tests:** `tests/init_canonical.rs` (its doctor-clean pin contract becomes
  a lock check); `tests/standard_conformance.rs` (pins file location);
  envelope contract for `ddl sync --json`.
- **Docs:** `docs/design.md` boundary section, `docs/standardization.md` §4,
  README install section.
- **Fleet:**
  - Every repo gains a committed `.ddl/tools.lock`.
  - CI install steps collapse to `ddl sync --locked`.
  - Users add the shims directory to PATH once (`ddl init` prints the line
    and can write it to the shell profile).
