> *"Remando en dulce de leche"*
> — Dicho popular

# dulce-de-leche (ddl)

[![tracked with wai](https://img.shields.io/badge/tracked%20with-wai-blue)](https://github.com/charly-vibes/wai)
[![CI](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/ci.yml/badge.svg)](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/ci.yml)
[![Release](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/release.yml/badge.svg)](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/release.yml)
[![Docs](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/docs.yml/badge.svg)](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/docs.yml)
[![Record](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/record.yml/badge.svg)](https://github.com/charly-vibes/dulce-de-leche/actions/workflows/record.yml)
[![crates.io](https://img.shields.io/crates/v/dulce-de-leche.svg)](https://crates.io/crates/dulce-de-leche)
[![Homebrew](https://img.shields.io/badge/brew-charly/dulce--de--leche-blue)](https://github.com/charly-vibes/homebrew-charly)
[![Scoop](https://img.shields.io/badge/scoop-charly/dulce--de--leche-blue)](https://github.com/charly-vibes/scoop-charly)
[![docs.rs](https://img.shields.io/docsrs/dulce-de-leche)](https://docs.rs/dulce-de-leche)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**One command to install, configure, and update every charly-vibes tool.**

**dulce-de-leche (ddl)** will enable **agents and human maintainers of charly-vibes repositories** to **install, configure, diagnose, and upgrade the full 19-tool charly-vibes ecosystem with zero manual per-tool steps** by **collapsing install, config migration, health diagnosis, and version upgrades into the single commands `ddl init`, `ddl install`, `ddl migrate`, `ddl status`, `ddl doctor`, `ddl upgrade`, and `ddl scope`** within **one `ddl init` run under 30 minutes for a clean machine and one `ddl upgrade` run under 5 minutes for the whole fleet**, as measured by **`ddl doctor` reporting 19/19 managed tools healthy with zero drift findings**, compared to **the pre-ddl baseline of a dozen independent install paths, per-tool config formats, and untracked version drift across the ecosystem**. **Kill criteria:** if by **2027-03-01** `ddl doctor` cannot reach ≥15/17 managed tools healthy on clean macOS, Linux, and Windows machines in under 30 minutes from bare `ddl init`, or a routine `ddl upgrade` still requires more than 15 minutes of documented manual intervention per release cycle, the ecosystem-orchestrator value proposition is falsified and **charly** (project owner) must either re-scope ddl to the subset that works or archive the tool.

> **Why:** a dozen independent CLI tools mean a dozen install paths, config
> formats, and version drifts — `ddl` collapses that into one install, one
> config directory (`.ddl/`), and one health check across the ecosystem.
> **Status:** [stable](docs/src/status.md) · core commands (init/status/migrate/upgrade) shipped · [Ecosystem & motivation](docs/src/ecosystem.md) · [charly-vibes Tool Ecosystem](https://charly-vibes.github.io/dulce-de-leche/ecosystem-map.html)
> **Research record:** kaya ledger (`.kaya/`) → generated [research](docs/research/index.md) and [publication](docs/public/knowledge-index.md) projections; nightly `Record` workflow captures snapshots; record gates run in CI (warn on PRs, fail on main).

```
   ddl init     →  installs & configures the whole toolset
   ddl status   →  shows health of all tools at a glance
   ddl migrate  →  moves existing configs under .ddl/
   ddl upgrade  →  updates everything to latest compatible versions
```

Repo root stays clean — everything lives under `.ddl/`.

Every repo in the fleet carries the `charly-vibes` + `dulce-de-leche` GitHub
topics — browse the whole set at
[topic:charly-vibes topic:dulce-de-leche](https://github.com/search?q=topic%3Acharly-vibes+topic%3Adulce-de-leche&type=repositories).

<!-- MANAGED-TOOLS:START -->
Managed tools (19):
- Core (2): wai, testaruda.
- Recommended (3): turu, dont, ah.
- Extension (14): pretender, sad, vampiro, incitaciones, bd, openspec, specodelic, funkalization, wild, bajan, podras, kaya, heaven, signo.
Run `ddl version` for the full picture. Additions and removals must update this block
(enforced by `tests/tool_registry_drift.rs`).
<!-- MANAGED-TOOLS:END -->

Canonical names and aliases — binary vs crate vs repo (agents: install by either
spelling, but the repo is always the third column):

| binary | crate | repository |
|---|---|---|
| `wai` | `wai-cli` | `charly-vibes/wai` |
| `dont` | `dont-cli` | `charly-vibes/dont` |
| `ah` | `espectacular` | `charly-vibes/espectacular` |
| `turu` | `whisper-vibes` | `charly-vibes/whisper` |
| `wild` | `wild-vibes` | `charly-vibes/wild` |
| `bajan` | `bajan` | `charly-vibes/bajan` |
| `kaya` | `kaya-vibes` | `charly-vibes/kaya` |
| `heaven` | `heaven-cli` | `charly-vibes/heaven` |
| `openspec` | `@fission-ai/openspec` (npm) | `fission-ai/openspec` |
| `ddl` (this tool) | `dulce-de-leche` | `charly-vibes/dulce-de-leche` |

`charly-vibes/ddl` does not exist — the repository is `charly-vibes/dulce-de-leche`.
This table lists only the tools whose binary and crate names mismatch and is
drift-tested in `tests/tool_registry_drift.rs`.

## When to use

- Use `ddl` when you set up or maintain charly-vibes tool repos and want one
  command to install, configure, diagnose, and upgrade the whole 19-tool
  fleet.
- Use `ddl` when onboarding a clean macOS, Linux, or Windows machine:
  `ddl init` installs every tool at its pinned version and wires its config.
- Use `ddl` in CI to keep installs pinned and drift-checked
  (`ddl doctor --strict`).

**Don't use it when** you only need one specific tool — install that tool
directly (`brew install <tool>` / `cargo install <crate>`). `ddl` assumes
your repos adopt the charly-vibes conventions: a `.ddl/` directory, managed
agent-doc blocks in `AGENTS.md`, and pinned CI installs (§4 of
[standardization](docs/standardization.md)).

## Installation

```bash
# macOS (Homebrew)
brew tap charly-vibes/charly
brew install dulce-de-leche

# macOS & Linux (curl — stable bootstrap; verifies the release sha256
# against the release's checksums.txt BEFORE extraction/execution —
# fail-closed: a tampered or unverified archive is never installed)
curl -fsSL https://raw.githubusercontent.com/charly-vibes/dulce-de-leche/main/install.sh | bash

# Pin a specific version instead of latest:
curl -fsSL https://raw.githubusercontent.com/charly-vibes/dulce-de-leche/main/install.sh | DDL_VERSION=0.14.3 bash

# Verify it runs
ddl --version

# Windows (Scoop)
scoop bucket add charly https://github.com/charly-vibes/scoop-charly.git
scoop install dulce-de-leche

# Any platform (Cargo)
cargo install dulce-de-leche
```

## Quick start

```bash
# Bootstrap the whole toolset
ddl init

# Check the ecosystem
ddl status

# Update everything
ddl upgrade

# See full documentation
ddl --help
```

## Common workflows

1. **Bootstrap a clean machine** — `ddl init --yes` → every managed tool
   installed at its locked version and configured; `ddl status` renders the
   health matrix and writes the repo status record.
2. **Diagnose drift** — `ddl doctor` → one finding per problem, each naming
   a fix command; `ddl doctor --strict` exits non-zero so CI and fleet
   sweeps can gate on it.
3. **Upgrade the fleet** — `ddl upgrade` → the lock moves to the fleet pins;
   `ddl upgrade <tool> --latest --reason "canary …"` locks a newer release
   as a declared divergence instead.

## The problem

Eleven independent CLI tools — each with its own config directory, init
command, and install path — mean a new user runs 5+ install and 5+ init
commands before seeing value, with configs scattered across the repo root.
Full story: [Introduction](https://charly-vibes.github.io/dulce-de-leche/introduction.html).

## The solution

**dulce-de-leche** (`ddl`) is a thin orchestrator — the "brew bundle" for
charly-vibes — that **installs** every tool (prebuilt binaries first, cargo
fallback, npm for incitaciones), **configures** them under a single `.ddl/`
directory, **migrates** legacy configs into it, **reports** status in one
command, and **upgrades** everything in one step.

It is **not** a package manager or a reimplementation of any tool: each tool
keeps its own identity and CLI grammar; `ddl` just orchestrates them.

## The `.ddl/` directory

```
.ddl/
  manifest.json          # tool versions, migration state, ddl version
  config.toml            # ddl's own config (not tool configs)
  wai/                   # wai config files live here
  dont/                  # dont config files live here
  ah/                    # ah config files live here
  agents/                # per-tool guide stubs (or captured guides)
  pretender.toml         # pretender config file
  testaruda/             # testaruda config files
  vampiro/               # vampiro config files
  specodelic/            # specodelic config files
```

For tools that publish their instructions via `<tool> agents-doc`,
`.ddl/agents/<tool>.md` holds a **guide stub**: pointer prose plus a footer
stamp (version, content sha) — the full guide comes from running
`<tool> agents-doc`. Captured guides keep full committed content.

Four tools are **install-only** — their state lives outside `.ddl/`, so there
is nothing to migrate: `bd` (manages repo-local `.beads/` itself), `openspec`
(manages `openspec/` itself), `incitaciones` (skills land in
`~/.agents/skills/`), and `turu` (state in `~/.whisper/`).

Legacy directories (`.wai/`, `.dont/`, etc.) become symlinks pointing to `.ddl/`:

```
.wai/            -> .ddl/wai/            # symlink to .ddl/
.dont/           -> .ddl/dont/           # symlink to .ddl/
.espectacular/   -> .ddl/ah/             # symlink to .ddl/
.pretender.toml  -> .ddl/pretender.toml  # symlink to .ddl/
.testaruda/      -> .ddl/testaruda/     # symlink to .ddl/
.vampiro/        -> .ddl/vampiro/        # symlink to .ddl/
.specs/          -> .ddl/specodelic/     # symlink to .ddl/
```

## Documentation

Full documentation is available at [charly-vibes.github.io/dulce-de-leche](https://charly-vibes.github.io/dulce-de-leche) (mdBook).

- [Introduction](https://charly-vibes.github.io/dulce-de-leche/introduction.html)
- [Installation](https://charly-vibes.github.io/dulce-de-leche/installation.html)
- [Quick Start](https://charly-vibes.github.io/dulce-de-leche/quick-start.html)
- [Commands](https://charly-vibes.github.io/dulce-de-leche/commands.html)
- [Architecture](https://charly-vibes.github.io/dulce-de-leche/architecture.html)
- [Development](https://charly-vibes.github.io/dulce-de-leche/development.html)
- [Ecosystem standard](docs/standardization.md) — README front-door and release contract

## Contract bundle

Every release ships `ddl-<version>-contract-bundle.tar.gz` — the extracted
structural contract (`contract.json`) plus a digest-bound `manifest.toml`,
consumed by the wild contract checker. The manifest is the trust-chain head:
verify the bundle before use with

```sh
tar xzf ddl-<version>-contract-bundle.tar.gz
test "sha256:$(sha256sum contract.json | cut -d' ' -f1)" = \
  "$(grep contract_sha256 manifest.toml | cut -d'"' -f2)" && echo verified
```

A `contract_sha256` mismatch means the bundle was tampered with or corrupted —
refuse it (diagnostic `bundle-digest-mismatch` at the consumer side).

## Documentation provenance

Rendered docs are generated artifacts; the repository sources are
authoritative — edit the repo sources, not the rendered output.

## Status

**v0.8.0** — orchestrator shipped and published (crates.io, GitHub
releases); installs are binary-first on every platform with `cargo install`
fallback, and the registry holds 12 managed tools (bd and openspec joined).
Brew/scoop no longer influence ddl's install
decisions ([DDL-ei3]). Upstream release coverage is tracked in
[`docs/ecosystem-map.md`](docs/ecosystem-map.md). Notes:

- Real tap formulas exist for manual installs: wai, testaruda, vampiro,
  turu — dont is still a placeholder.
- Tools without published release binaries fall back to `cargo install`
  automatically.
- **`bd` has no cargo fallback** (the `beads` crate on crates.io is an
  unrelated package) — it installs strictly from gastownhall/beads release
  binaries.

## Commands

| Command | Description |
|---------|-------------|
| `ddl init` | Interactive or non-interactive bootstrap |
| `ddl install <tool>` | Install a single tool |
| `ddl catalog` | Show the tool catalog — what exists, what it does, how to invoke |
| `ddl feedback <kind>` | File a feedback issue (bug|feature|question|chore) via `gh` |
| `ddl status` | Cross-tool health overview |
| `ddl doctor` | Detailed diagnostics |
| `ddl version` | Show versions of ddl and all managed tools |
| `ddl upgrade` | Update all tools to latest compatible versions |
| `ddl migrate` | Move existing configs under `.ddl/` |
| `ddl scope` | Show which `.ddl/` is active |
| `ddl agents status` | Stub currency report (`current`/`stale`/`missing`/`captured`, `--json`) |
| `ddl agents sync` | Refresh guide stubs under `.ddl/agents/` (`--global` installs skill stubs machine-wide) |
| `ddl agents remove` | Remove ddl-installed guide and skill stubs only |

## FAQ

### Do I need this if I only use one charly-vibes tool?
No — install that tool directly. `ddl` pays off once you maintain several
fleet repos or bring up fresh machines.

### What does ddl write or modify?
`.ddl/` (manifest, lock, relocated tool state, agent guides), per-tool
config directories, managed blocks in `AGENTS.md`, and — on
`ddl init --gates` — lefthook/git gate wiring. Legacy root state moves into
`.ddl/` via `ddl migrate`; `ddl migrate --undo` rolls a relocation back.

### How do I run it in CI?
Pin the version (`.ddl/tools.toml`), install it in the workflow, and gate on
`ddl doctor --strict`. `just ci` remains the single quality gate per repo.

### Why does `ddl doctor` fail on a fresh clone?
The bd database is machine-local and never committed. Run `just hooks` once
per checkout to re-wire `core.hooksPath`, and `ddl migrate --local` after
pulling a relocation commit. See
[troubleshooting](docs/src/troubleshooting.md).

### How do I disable a tool or opt out of the gates?
`ddl init --tools <subset>` selects the toolset; the gates are plain
lefthook config — remove the managed block in `lefthook.yml` to opt out.

## Project structure

```
.github/workflows/
  ci.yml          # CI: fmt, lint, test, build
  release.yml     # Release: cross-platform binaries, crates.io, brew, scoop
  docs.yml        # Docs: build and deploy mdBook to GitHub Pages

docs/
  book.toml       # mdBook configuration
  src/            # Documentation source files
  design.md       # Full design document (adversarial evaluation)
  ecosystem-map.md # Tool family overview

scripts/
  update-homebrew.py  # Homebrew formula updater (for CI)
  update-scoop.py     # Scoop manifest updater (for CI)

src/
  main.rs         # CLI entry point
  lib.rs          # Library root with module exports
  cli.rs          # Command structure (clap derive)
  error.rs        # Error types (miette + thiserror)
  manifest.rs     # Manifest management (.ddl/manifest.json)
  platform.rs     # Platform detection and tool registry

openspec/
  specs/          # Capability specifications
  changes/        # Change proposals and implementation plans
```

## Related repos

- [homebrew-charly](https://github.com/charly-vibes/homebrew-charly) — Homebrew tap
- [scoop-charly](https://github.com/charly-vibes/scoop-charly) — Scoop bucket
- [genesis-vibes](https://github.com/charly-vibes/genesis) — Shared infrastructure crate

## License

Apache 2.0 — see [LICENSE](LICENSE).

[DDL-ei3]: https://github.com/charly-vibes/dulce-de-leche/issues/DDL-ei3