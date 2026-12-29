# Ecosystem Standardization Proposal

> **Status:** RATIFIED v0.4 (2026-11-15, adds §5.1 README front-door contract;
> v0.3 ratified 2026-09-30, bd `DDL-u8x`). Rollout is tracked in bd under this epic:
> Applies to every in-org tool repo managed by `ddl`: wai, testaruda, dont, pretender,
> vampiro, specodelic, incitaciones, espectacular (the `ah` binary), whisper (the `turu`
> binary), and dulce-de-leche itself — plus any future charly-vibes CLI tool. External
> consumers (`bd`, `openspec`) appear in the dogfood matrix but are not rollout targets.
> `microdancing` (blog), `jams`, and non-CLI artifacts are out of scope except as the
> source of the visual theme.

## 0. Principles

1. **One way to evaluate a tool:** clone it, run `just ci`, read `README.md`
   top block, read `docs/`. Every repo answers *why does this exist* and *how
   mature is it* in the same place, the same way.
2. **Dogfood by default:** every tool is exercised by the rest of the
   ecosystem in its own CI. A tool that the ecosystem doesn't use on itself
   must say why in its status page.
3. **Rust-CLI shaped:** the standard assumes Cargo + `just` + mdBook. Tools
   that genuinely differ (e.g. `incitaciones`, a skill/pnpm package) follow
   the closest applicable sections and must document the deviation in their
   status page.

## 1. CI standard

Every tool repo has exactly three workflow files (plus tool-specific extras
only when unavoidable):

| File        | Jobs                                                                     |
|-------------|--------------------------------------------------------------------------|
| `ci.yml`    | single job `ci`, name `Test & Build`, `timeout-minutes: 10`, runs `just ci` |
| `docs.yml`  | builds the mdBook from `book.toml`, deploys to gh-pages                  |
| `release.yml` | tag-triggered build + crates.io / brew / scoop / npm publish as applicable |

Binary release matrix — every Rust tool repo (all except `incitaciones`, which
publishes to npm instead) must publish **all five targets**:

| OS      | Arch  | Target triple                | Archive   |
|---------|-------|------------------------------|-----------|
| linux   | amd64 | `x86_64-unknown-linux-gnu`   | `.tar.gz` |
| linux   | arm64 | `aarch64-unknown-linux-gnu`  | `.tar.gz` |
| darwin  | amd64 | `x86_64-apple-darwin`        | `.tar.gz` |
| darwin  | arm64 | `aarch64-apple-darwin`       | `.tar.gz` |
| windows | amd64 | `x86_64-pc-windows-msvc`     | `.zip`    |

Naming: `{tool}_{VERSION}_{os}_{arch}` (e.g., `ddl_0.4.0_linux_arm64.tar.gz`),
plus a single `checksums.txt` (`sha256sum`) covering all archives — this is the
canonical scheme seven repos already follow. After publishing, release.yml must
auto-update the `homebrew-charly` tap and `scoop-charly` bucket (ddl's release
workflow is the reference implementation). Current conformance (2026-11-15):
every in-scope Rust binary repo has a `release.yml`; verify the asset list per
release with the checks below. `fabbro` (Go) and `gently` (Rust) have release
workflows but no published GitHub Release yet; `wild` has no release workflow
— all three are tracked for rollout.

**Prebuilt binaries on GitHub Releases are the primary install path.** Every
tag that ships a binary MUST publish the five archives plus `checksums.txt` to
the repository's GitHub Releases. `cargo install` is a fallback, never the only
path: a user without a Rust toolchain must be able to install and run the tool.
The README install section must point at the release asset or at a
package-manager tap/bucket that serves it. A repo that genuinely cannot meet
this (library crate, npm-only package) MUST record the deviation and its
substitute install path in `docs/src/status.md`.

Verification per release:

- `gh release view <tag> --json assets` lists all five archives and
  `checksums.txt`.
- `https://github.com/charly-vibes/<repo>/releases/latest` resolves.
- The README install block works on a machine with no Rust toolchain.

Rules:

- `ci.yml` steps, in order: `Checkout` → `Set up Rust` (or Node) → `Cache cargo`
  → `Install just` → *dogfood installs (see §4)* → `Run CI pipeline` (`just ci`).
- No repo invents its own job names. `dont`'s `quality` job and `vampiro`'s
  `pages.yml`/`planning` job are migrated onto the standard names.
- `incitaciones` gains a `ci.yml` (lint + link-check of skills/content); its
  existing `npm-publish.yml` is the §1 `release.yml` slot under that name
  (registry-specific publish workflows map to the release slot).
- `genesis` (shared lib crate, in scope for §2–§5 and the conformance test)
  has no binary matrix: its release slot is `publish.yml` (CI checks →
  crates.io on tag). The 5-target/canonical-naming §1 assertions apply only
  to binary repos (`RUST_REPOS` in the conformance test).
- README badges must mirror actual workflow files — a badge for a workflow
  that doesn't exist is a bug.

## 2. Documentation structure

```
book.toml            # repo root
docs/
  src/
    SUMMARY.md       # mdBook TOC
    specs/           # OpenSpec specs copied here at build time (never committed)
    index.md         # what it is, 30-second pitch, install
    getting-started.md
    configuration.md
    cli.md           # every command, every flag
    status.md        # §5 status page (see below)
  adr/               # architecture decision records (optional)
  research/          # raw research, evaluations, JSON artifacts (never in src/)
llms.txt             # root; llm-oriented summary
llm.txt
```

Rules:

- `docs/src/` contains only book pages. Generated artifacts (validation JSON,
  stress-test candidate dumps, review reports) move to `docs/research/`.
- `book.toml` must live at the **repo root** (ddl currently keeps it at `docs/book.toml`
  and migrates first — the standard's home dogfoods the standard). It must set:
  `title` (tool name, lowercase), `authors = ["charly vibes"]`, `language = "en"`,
  `description`, `default-theme = "coal"` (mdBook only supports built-in theme names
  for `default-theme`; `additional-css` restyles coal into the charly theme — see §3),
  and `additional-css = ["theme/charly.css"]`.
- Every tool ships `llms.txt` at root.
- OpenSpec specs deploy into the book: `docs.yml` copies
  `openspec/specs/*/spec.md` → `docs/src/specs/<name>.md` at build time (or a
  docs-assembly script generates them, e.g. vampiro's `build_docs.py`), and
  `docs/src/SUMMARY.md` links every spec page under a `# Design Specs`
  heading. Copies are build artifacts — never committed; raw copies without
  SUMMARY links do not render. Enforced by the `s2_specs_deployed_in_docs`
  conformance test.
- README badge row is standardized (order fixed): wai-tracked → CI → Release
  → Docs → registry (crates/brew/scoop/npm) → docs.rs → License.

## 3. Documentation theme — "microdancing"

New shared mdBook theme derived from `microdancing/templates/assets/style.css`.
Shipped as a single vendored file per repo at `theme/charly.css` (small, no
build step, survives mdBook upgrades — no theme crate/repo needed). It restyles
the built-in `coal` theme (set as `default-theme`); mdBook cannot register a
selectable custom theme name without vendoring a full `theme/index.hbs`, which
we avoid.

Palette (from microdancing CSS custom properties):

| Token      | Dark (default, restyles `coal`) | Light (restyles `light`) |
|------------|---------------|-------|
| `--bg`     | `#1e1c32` (card-bg) | `#82B1FF` |
| `--bg-alt` | `#2C2A4A` | `#F5F5F5` (card-bg) |
| `--fg`     | `#EAE1DF` | `#2D1B14` |
| `--accent` (links, highlights) | `#FF007F` | `#E91E63` |
| `--highlight` | `#FFC107` | `#FFC107` |
| `--muted`  | `#B392AC` | `#6b5d58` |
| `--ok`     | `#2E7D32` | `#2E7D32` |

Dark is the default (`default-theme = "coal"` restyled by the vendored CSS); the
light theme reuses the same tokens. Applied per-repo by vendoring
`theme/charly.css` — no submodule, no network fetch in CI.

## 4. Dogfooding matrix

Every in-org tool repo's CI installs and runs a defined subset of the ecosystem
on itself. **Installs are pinned:** each repo declares exact versions in
`.ddl/tools.toml` (hand-edited, committed), and `ddl sync` resolves them into
the committed `.ddl/tools.lock`, which replaces `versions.ddl.toml` as the CI
source — CI runs the canonical three-step block (see the book's
[Tool Environments](../src/environments.md) chapter): bootstrap ddl from its
checksum-verified release, `ddl sync --locked` to verify the environment
applies without drift, then `ddl install` per declared tool to provision the
shared store and shims (never `latest`, so a broken release of any tool
cannot break CI of the whole fleet). The resolved fleet pins are published as
`fleet-pins.toml` next to `compatibility.json` on the release pages, generated
from this repository's `.ddl/tools.toml`; repos upgrade to them with
`ddl upgrade` (`--fleet` for the lockstep rollout). Legacy releases that
predate checksummed releases (bajan 0.1.0, kaya 0.4.1, podras 0.3.0)
provision under the documented `DDL_ALLOW_UNVERIFIED_RELEASE=1` escape until
those tools cut verified releases.

Rows are in-org repos only; external consumers (bd, openspec, turu) appear as
**columns** and are installed only where a repo genuinely consumes them.

| Consumer ↓ runs | pretender (lint/complexity) | wai (workflow) | bd (issues) | openspec (proposals) | dont (grounding) | testaruda (test selection) | ddl (status) | podras (status brief) | kaya (record) |
|---|---|---|---|---|---|---|---|---|---|
| wai          | ✅ (already) | — | ✅ | ✅ | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| testaruda    | ✅ (has pretender.toml) | ✅ | ✅ | ✅ | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| dont         | ✅ | ✅ (already) | ✅ | ✅ | — | ◻ opt | ✅ | ◻ opt | ◻ opt |
| pretender    | — | ✅ | ✅ | ✅ | ◻ opt | ◻ opt | ✅ | ◻ opt | ◻ opt |
| vampiro      | ✅ | ✅ | ✅ | ✅ (already) | ✅ (already) | ◻ opt | ✅ | ◻ opt | ◻ opt |
| specodelic   | ✅ | ✅ | ✅ | ✅ | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| incitaciones | ✅ | ✅ | ✅ | — | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| espectacular (`ah`) | ✅ | ✅ | ✅ | ✅ | ◻ opt | ◻ opt | ✅ | ◻ opt | ◻ opt |
| whisper (`turu`) | ✅ | ✅ | ✅ | — | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| funkalization | ✅ | ✅ | ✅ | ✅ | ◻ opt | — | ✅ | ◻ opt | ◻ opt |
| ddl          | ✅ | ✅ | ✅ | ✅ | ◻ opt | — | — | ◻ opt | ✅ (#109) |
| podras       | ◻ opt | ◻ opt | ◻ opt | ◻ opt | ◻ opt | ◻ opt | ◻ opt | — | ◻ opt |

`✅` = required in `ci.yml` (unless the section says otherwise); `◻ opt` = opt-in;
`—` = self/not applicable.
`kaya` installs are pinned release downloads (`<tool>_<pin>_<target>.tar.gz`,
mirroring bd — the `kaya-vibes` crate is deliberately not on crates.io); other
rows adopt it via the fleet pin flip unblocked by ddl's cutover (DDL-csx.7).
`ddl status` is the runtime check: the registry drift test enforces the
README block, and each tool's status page links back to ddl.
`podras` (registered 2026-11-18) is pre-release — no crates.io publish or
GitHub Release yet — so every cell is `◻ opt` until its first publish;
ddl dogfoods it locally (`BRIEF.md`/`BRIEF.json` committed at the repo root).

### 4.1 Per-repo `ddl init --gates` rollout (DDL-d73)

Fleet sweep running `ddl init --gates -y --no-install` per repo (one PR each,
branch `ddl/init-gates-sweep`) and wiring lefthook gates, DDL managed blocks,
tool-data `.gitignore` entries, and the `versions.ddl.toml` pin. Closure
per repo: `ddl doctor --json` reports zero `ddl.repo.*` warnings.

| Repo | Swept | `ddl.repo.*` residual | PR |
|---|---|---|---|
| wai | ✅ | none | charly-vibes/wai#49 |
| espectacular (`ah`) | ✅ | `ddl.repo.bd-hooks` (lefthook not chaining `bd hooks run`) | charly-vibes/espectacular#45 |
| testaruda | ✅ | `ddl.repo.license` (LICENSE text vs declared Apache-2.0) | charly-vibes/testaruda#72 |
| specodelic | ✅ | `ddl.repo.bd-hooks`, `ddl.repo.changelog` | charly-vibes/specodelic#14 |
| genesis | ✅ | `ddl.repo.blocks` (openspec legacy layout: `openspec/project.md`, migrate with `openspec update`) | charly-vibes/genesis#14 |
| dont | ✅ | `ddl.repo.bd-hooks` (lefthook not chaining `bd hooks run`); main's `ah check` has 4 pre-existing slug-collisions | charly-vibes/dont#27 |
| pretender | ✅ | `ddl.repo.license` (Cargo.toml declares no license field), `ddl.repo.bd-hooks` | charly-vibes/pretender#49 |
| vampiro | ✅ | none | charly-vibes/vampiro#46 |
| incitaciones | ✅ | `ddl.repo.bd-hooks` (lefthook not chaining `bd hooks run`) | charly-vibes/incitaciones#2 |
| whisper (`turu`) | ✅ | none | charly-vibes/whisper#4 |

Continuation run (2026-10-14, post-#81): the original partial-failure blocker
was fixed — tool-config failures are now advisory and gates wiring always
completes — so all five previously-skipped repos were swept with
`ddl init --gates -y --no-install` against each repo's `main` (throwaway
worktrees).

### 4.2 Instrumentation is published by the tool, checked by presence

Agent instrumentation belongs to the tool that writes it. `ddl.repo.blocks`
verifies that a tool's **published** surface is present in a repo that uses
the tool; it never re-creates, and never demands, an artifact the writer
retired.

| Tool | Surface | Presence signal | Scope ("this repo uses the tool") |
|---|---|---|---|
| ddl | block | `<!-- DDL:START -->` … `<!-- DDL:END -->` in `AGENTS.md` | always — ddl owns the repo it checks |
| wai | block | `<!-- WAI:START -->` … `<!-- WAI:END -->` in `AGENTS.md` | `.wai/` exists **or** `wai` pinned |
| beads | block | `BEGIN BEADS INTEGRATION` … `END BEADS INTEGRATION` in `AGENTS.md` | `.beads/` exists **or** `bd` pinned |
| openspec | artifact | `openspec/config.yaml` | `openspec/` exists **or** `openspec` pinned |

"Pinned" means an entry in the repo's own `versions.ddl.toml` `[tools]` table.
Scope is per repo: fleet membership is not a scope signal (genesis uses
openspec without pinning it, and many repos host no beads dir). Every finding
is `warning` — `ddl doctor`'s exit code is unchanged.

**Ownership.** The writer owns the artifact. ddl names the writer's command as
the fix (`ddl init`, `wai init`, `bd init --non-interactive`, `openspec
update`); it never writes another tool's block.

**Retirement.** When a tool retires a surface, its writer removes it and ddl
stops expecting it. openspec 1.0.0 ("The OPSX Release", PR #578) retired the
`OPENSPEC:START` block: later releases write no `AGENTS.md`, and `openspec
update` removes authentic legacy copies (fingerprint-gated; hand-edited text
survives). openspec findings are therefore:

- `openspec/config.yaml` present → pass; no managed block is required;
- `openspec/project.md` only → warning naming the legacy layout and the
  `project.md` → `config.yaml` migration (`openspec update`);
- both present → warning that `config.yaml` is authoritative and the stale
  `project.md` should be deleted after migrating;
- `openspec/` scoped but neither file → warning, fix `openspec update`;
- a legacy `OPENSPEC:START` block, wherever it remains → one warning that it is
  retired and `openspec update` removes it.

A retired block is **never** re-created by ddl, and no `ddl.repo.blocks`
finding demands one. `ddl init` keeps invoking `openspec init --tools none`
for tools not yet recorded in `.ddl/manifest.json`; it never runs `openspec
update` — that rewrites the repo's committed `.agents/skills/openspec-*`
files and is an explicit, pin-driven per-repo migration.

**Placement — the writer owns the artifact, ddl owns where it lives.** A
tool's instructions are split by ddl into two artifacts it maintains: the
root block's always-on lines (the rules that must apply every session,
rendered verbatim under the tool's name) and the tool's guide
`.ddl/agents/<tool>.md` (everything else, reached through the index in the
root block).

**The `agents-doc` contract.** A tool publishes both through one command:
`<tool> agents-doc` prints markdown to stdout and exits 0 (the
subprocess-protocol rule — ddl never links tools and never asks them to know
ddl's paths). The output may start with a `trigger: <text>` line, which
becomes the guide's index line, and may contain one
`<!-- always -->` … `<!-- /always -->` section, whose content is copied
verbatim into the root block under the tool's name. ddl calls the tool
through the environment (`add-tool-environments`), so the guide matches the
locked version; the guide ends in a provenance footer (generator, tool
version, source, content sha) and is regenerated when the locked version
changes. ddl never edits what a tool says about itself — guides are copied
or captured, never rewritten.

**Guide stubs** (add-agent-doc-stubs). When a guide's source is `agents-doc`,
the committed guide becomes a stub: pointer prose naming the
`<tool> agents-doc` command plus the provenance footer stamp, which carries
the resolved version and the content sha256 of that version's full guide.
The full guide is not committed — an agent that needs it runs
`<tool> agents-doc`. A guide whose source is `captured` keeps full committed
content: it has no live source to re-derive it from. On a version change,
`ddl sync` runs the tool's `agents-doc` once, computes the new content sha,
and writes a stub stamped with the new version and sha; the stub replaces a
captured guide the same way once the tool implements `agents-doc`.

Stub currency is checked by `ddl agents status` (`--json` supported): it
re-hashes the resolved tool's `agents-doc` output and compares against the
stamp, reporting one verdict per tool — `current`, `stale`, `missing` (no
guide file), or `captured` (no subprocess is run) — or a not-installed
annotation when the resolved binary cannot be run. Stubs are advisory
pointers; this check, shared by `ddl doctor` (a stale stub is a warning
naming `ddl agents sync`), is the only enforcement point.

`ddl agents remove [--tool]` deletes only ddl-installed stubs — project
guides and global skill stubs — never captured guides, foreign skill files,
or prose. It is bound to the tool lifecycle: `ddl gc` removes the stubs of
the tools it garbage-collects, so uninstalling a tool cannot leave orphan
pointers. `ddl agents sync --global` opt-in installs `<tool>-guide` stubs
into the agent skill directories found on the machine (`--dry-run`,
`--json`; refuses to replace a same-named file ddl does not own unless
`--force`). Project-scope sync stays the default, and it is all `ddl init`
runs. The root block and the session-close ritual are unchanged — stub
guides never hold always-on lines, so the measurement gate is unaffected.

**Always-on sources.** A tool's always-on lines come from the `always`
section of its `agents-doc` output or, for tools ddl cannot change, from
lines ddl's registry owns (`src/platform/tool.rs`): bd's registry lines are
the tracker storage semantics and the session-close export; openspec's is
the spec-change workflow rule. A tool with neither source keeps its whole
block in the root, reported as informational — the root shrinks only as
fast as tools declare what must stay visible, and that is deliberate
(add-progressive-agent-docs design D1).

## 5. Motivation & status block (the "why / how mature")

Every tool README starts with the standard block, immediately after the
title/tagline and before badges:

```markdown
> **Why:** <one paragraph — the problem, who has it, why existing tools fail>
> **Status:** [stable|beta|experimental|sunset](docs/status.md) · <one-line> · [Motivation & design](docs/src/index.md)
```

Status definitions:

- **stable** — public API frozen; semver; breaking changes only via major.
- **beta** — core works, API may still shift; used in anger by ≥1 other
  ecosystem tool.
- **experimental** — exploratory; may be renamed or sunset.
- **sunset** — maintenance mode; no new features. CI shrinks to build+test only
  (no new dogfood requirements); docs frozen except status page.

Transitions are proposed by the tool's owner via an openspec change in the
tool's repo and recorded in ddl's capability matrix in the same commit.

`docs/src/status.md` standardizes on the pretender table format (command ×
status × notes), plus sections: *Implemented*, *In progress*, *Mapped to
specs* (dont's format), and a *Dogfooding* section listing which ecosystem
tools consume this one and how.

### 5.1 README front-door contract

> Added in v0.4 (2026-11-15) after the fleet README audit
> (`reports/readme-eval-2026-11-15` in the umbrella checkout). **Mandatory for
> every ddl-managed tool; recommended for every other charly-vibes repo.**

The README is the front door: a cold reader must be able to decide whether to
use the tool, run it once, and find answers to recurring questions without
opening another file.

Required order for the front-door section, before deep reference material:

1. Title + one-line *what it is and who it is for*.
2. The §5 `Why:` / `Status:` block.
3. `## When to use` — 2–4 use bullets, 2–3 "use `<sibling>` instead" bullets,
   and one sentence naming the assumption the tool makes. Tools with overlapping
   scope (verification, testing, specs) MUST name their nearest alternative.
4. `## Install` — one primary install path (package manager or binary);
   "from source" optional.
5. `## Quick start` — install → first meaningful command → **expected result**.
6. `## Common workflows` — the 2–3 jobs the tool exists for, each as
   command → result.
7. `## Commands` — table, or a link to `docs/src/cli.md`.
8. `## FAQ` — 5–7 inline questions or a link to `docs/src/faq.md` /
   `docs/src/troubleshooting.md`, reachable from the first screen.
9. Docs / status / license links.

Canonical skeleton:

````markdown
# <tool>

> One sentence: what it is, for whom.
> **Why:** <problem, who has it, why existing tools fail>
> **Status:** [beta](docs/src/status.md) · <one-line> · [Motivation & design](docs/src/index.md)

## When to use

- Use `<tool>` when …
- Use `<tool>` when …

**Don't use it when** … (use `<sibling>` instead) — <assumption this tool makes>.

## Install

```sh
<one install command>
```

## Quick start

```sh
<first command>
# → <expected output / exit code / file>
```

## Common workflows

1. **<task>** — `<command>` → `<result>`
2. **<task in CI>** — `<command>` → `<result>`

## Commands

| Command | What it does | When |
|---|---|---|

## FAQ

### Do I need this if I already use `<sibling>`?
### What does it write or modify?
### How do I run it in CI?
### Why is it failing on a clean checkout?
### How do I disable it?

## Docs / status / license
````

Rules:

- Every command shown MUST exist in `<tool> --help` (or the relevant subcommand
  `--help`). A command that only exists in the source tree is not a quick start.
- The first code block MUST run after the documented install and MUST state the
  expected result — exit code, output snippet, or created file — so success is
  distinguishable from failure.
- `## Quick start` MUST NOT contain repository-development recipes (`just ci`,
  `just setup`, `mdbook build`). Those belong in `## Development`.
- `docs/src/faq.md` or `docs/src/troubleshooting.md` is required for every
  ddl-managed tool, and the README links it from the first screen.
- No relative README link may be broken. Link-checking runs in CI.
- Reference examples: `tambor` for *When NOT to use*, `gently` for a quickstart
  with expected output, `specodelic/docs/src/specs/USAGE.md` for positioning.

Acceptance checklist:

- [ ] A reader can answer *should I use this?* without opening another file.
- [ ] The first code block runs after the documented install and states the
      expected result.
- [ ] Every documented command exists in `--help`.
- [ ] FAQ or troubleshooting is one click from the README.
- [ ] Repository-development recipes are under `## Development`.
- [ ] No relative links are broken.

## 6. Rollout order (each step = separate bd issues, red→green where testable)

0. **ddl dogfoods first**: move `docs/book.toml` → root `book.toml`, vendor
   `theme/charly.css`.
1. **ddl**: ratify this doc; add a `tests/standard_conformance.rs` drift test
   that checks sibling repos **when present locally** (fleet conformance is a
   ddl-side/local check; each repo's own CI only validates itself — the test
   skips absent siblings rather than failing). It checks the §1–§5 invariants
   that are mechanically checkable (workflow files exist, book.toml fields,
   README §5 block and §5.1 front-door sections present, FAQ/troubleshooting
   page present, badge↔workflow match, `versions.ddl.toml` present).
   TDD: write the test first against current repos — it will fail; each fix
   turns one assertion green.
2. **Theme**: write `theme/charly.css`, dogfood it in ddl's own book first.
3. **CI migration**: dont, vampiro, incitaciones (worst offenders) → then
   badge fixes everywhere.
4. **Docs restructure**: move artifacts to `docs/research/`, add missing
   `llms.txt`, backfill `status.md` per §5 for all 8 tools.
5. **Dogfooding matrix**: add missing ✅ entries repo by repo.
6. **Statuses**: owner assigns stable/beta/experimental per tool in ddl's
   capability matrix; README blocks updated in the same commit.
7. **Front-door READMEs (§5.1)**: one ticket per ddl-managed repo applies the
   contract; the fleet audit and per-repo gaps live in
   `reports/readme-eval-2026-11-15` (umbrella epic `charly-o1j`). Once the first
   pass lands, add a `ddl.repo.readme-frontdoor` doctor check for the
   mechanically checkable parts (section presence, FAQ link, broken relative
   links).

## 7. New-tool onboarding checklist

A new charly-vibes CLI tool is conformant when it has: the three
workflow files (§1) with `just ci`; root `book.toml` + `theme/charly.css` + the
five §2 book pages; `llms.txt` + `llm.txt`; the §5 README block; the §5.1
front-door contract (when-to-use, quickstart with expected output, FAQ link); a
`versions.ddl.toml` pin file; prebuilt GitHub Release binaries for the five §1
targets plus `checksums.txt` on every tag (or a deviation recorded in
`docs/src/status.md`); a row in ddl's registry + capability matrix
(enforced by `tests/tool_registry_drift.rs`); an entry in the §4 dogfood
matrix; and an ecosystem landing link in the book SUMMARY and README status
block (§7 — the fleet's front door, enforced by the `s7_ecosystem_landing_*`
conformance tests). Deviations must be documented in the tool's
`docs/src/status.md`.

## 8. Reproducible environments — Nix/devenv (spike DDL-irv)

> **Status:** DECIDED (2026-10-13, spike `DDL-irv`). Spike evidence lives in the
> per-repo files listed below; wai way tracks the Reproducible-environments
> check under `wai-bvn7`.

ddl's promise is collapsing "a dozen install paths, config formats, and
version drifts" into one install — but the one install itself spans
homebrew/scoop/crates/cargo/npm, each with its own drift (PATH precedence
conflicts, bd needing a pinned GitHub release because no versioned
homebrew-core formula exists, tarball exec-bit issues, MSRV drift). Nix via
[devenv.sh](https://devenv.sh) was evaluated as an additional fleet install
path.

### 8.1 Decision — granularity: per-repo devenv

**Adopted: one `devenv.nix` + `devenv.yaml` per repo**, pinning that repo's
toolchain from its own `versions.ddl.toml` values. **One fleet flake in ddl is
deferred** until cross-repo duplication of tool pins becomes real pain.

Evidence: the pattern is already proven in four repos — `gently`, `wanna`,
`tambor`, and `wild` each carry a hand-written `devenv.nix`/`devenv.yaml`
(see `gently/devenv.nix` for the annotated template). All four CI workflows
ran green on first run (53s–1m13s, cachix devenv cache), and the local loop
resolved every tool in all repo shells via distrobox (nix 2.35 single-user +
devenv 2.4.0). Fleet pins are few and stable; a central flake would add a
single point of coupling without removing real duplication yet.

`versions.ddl.toml` remains the source of truth for versions; a repo's
`devenv.nix` mirrors it declaratively for humans, CI, and ephemeral agent
sandboxes. Tools unavailable at pinned versions in nixpkgs (crates.io pins,
bd's GitHub-release pin) stay provisioned by ddl and are noted in the
`devenv.nix` comment rather than duplicated — drift is caught by review, and
by the §4 pin file as the canonical reference.

### 8.2 Decision — nix in `versions.ddl.toml` `[tools]`: not now

Nix/devenv is **not** added to `[tools]` at this time. It is an environment
*provider*, not an installed dependency of the fleet; per §4, `[tools]` pins
what CI installs. Revisit when either: (a) a repo's `devenv.nix` pins drift
from `versions.ddl.toml` more than once (mechanize the mirror then), or
(b) nix becomes a real install path for a fleet binary (e.g. a
`flake.nix` packaging `ddl` itself), at which point an entry like
`nix = "2.35"` would pin the provider.

### 8.3 Constraints and the local loop

- **Additive, macOS/Linux only.** Nix has no native Windows support; scoop
  stays canonical on Windows. The devenv path never replaces brew/crates
  install paths — it is one more reproducible consumer of the same pins.
- **No host-level nix on Bluefin 44** (atomic/ublue; maintainers explicitly
  do not support Nix — ublue-os/bluefin#3606). The canonical local loop is
  **distrobox**: a `devenv` container (`quay.io/fedora/fedora:41`, isolated
  home under `~/.dbx-homes/devenv`) with nix single-user + devenv; `/var/home`
  is bind-mounted so repos work in place. A devcontainer with devenv is the
  documented alternative; CI-only verification is the fallback. Repo CI uses
  `determinate-systems/nix-installer-action` on runners, where nix installs
  cleanly.
- Every devenv environment must verify honestly: `devenv shell -- just gates`
  (or the repo's QA entry point) fails loudly on pin mismatch instead of
  silently succeeding on nixpkgs versions (see gently's Graph::Easy comment).

## 9. Fleet-standard compliance checks (DDL-rod)

> **Status:** DECIDED (2026-10-13, bd `DDL-rod`). The gently compliance audit
> surfaced four mechanically detectable fleet gaps; they are now doctor
> checks instead of hand-assembled audit steps. Every check below is
> implemented as a `ddl.repo.*` `ddl doctor` check in
> `src/diagnostics.rs` (`register_repo_checks`) and pinned by
> `tests/fleet_compliance.rs`.

Machine-readable checklist — one row per gap class, with the exact
mechanical predicate so member-repo audits are scriptable:

| Check id | Gap class (from the gently audit) | Mechanical predicate | Fix |
|---|---|---|---|
| `ddl.repo.license` | no LICENSE at root; published crate effectively license-less | `LICENSE` (or `LICENSE.md`/`LICENSE.txt`) exists at repo root; if `Cargo.toml` exists it declares `license = "…"` and the LICENSE text matches the declared SPDX id (MIT/Apache-2.0/GPL-2.0/GPL-3.0 recognized; `OR`/`WITH` expressions and unknown ids are accepted as unverifiable) | add/reconcile LICENSE with `Cargo.toml` |
| `ddl.repo.fmt` | no rustfmt anywhere: repo silently opted out of the fmt gate | Rust repo's `justfile` contains a `fmt-check` recipe | add `fmt`/`fmt-check` recipes (+ CI rustfmt component + lefthook fmt gate) |
| `ddl.repo.bd-hooks` | lefthook replaced the bd shim without chaining it (the DDL-0tp failure mode) | `lefthook.yml` contains `bd hooks run pre-commit` **and** `bd hooks run pre-push` | `ddl init --gates` (block wiring) + chain `bd hooks run` |
| `ddl.repo.changelog` | no CHANGELOG.md | `CHANGELOG.md` exists at repo root | add CHANGELOG.md (Keep a Changelog format) |

Run the whole set anywhere: `ddl doctor` (human) or `ddl doctor --json`
(envelope contract: `tests/envelope_contract.rs`). Checks only fire inside a
git repository; the presence of `ddl.repo.*` items in a JSON report is the
signal, absent items mean "not in a repo".

**Enforcement — `ddl gates standard`** (DDL-khio). The gate runs every
`ddl.repo.*` check that committed content decides; machine-local state
(`env`, `path`, `hooks-path`, `beads-export`), feed freshness
(`status-fresh`) and the advisory measurements stay doctor-only. Known debt
lives in the committed `.ddl/standard.toml`:

```toml
[[accept]]
check = "ddl.repo.readme-frontdoor"
reason = "front door lands with the 0.6 docs pass"
until = "2027-03-01"
```

The gate fails on a gap that is not accepted, on an acceptance past `until`
or more than 180 days out, and on an acceptance whose gap is fixed, so the
file only shrinks. An acceptance covers the whole check, not one finding.

1. Enroll: `ddl gates standard --adopt --reason "<why>"`.
2. Arm: `ddl init --gates` adds `ddl-standard` to the managed pre-push
   block of an enrolled repo; `lefthook install --force` makes it run.
   Then adopt again (`ddl gates standard --adopt`): init fixes freshly
   accepted gaps (wiring, gitignore), and a fixed gap makes its
   acceptance stale, so the gate fails on stale entries until the
   second adopt clears them.
3. CI: run `ddl gates standard`. A hook can be dead or bypassed, CI cannot.
4. Fleet: `ddl gates standard --fleet <dir>` fails on any repo that is not
   enrolled, has a problem, or whose declared git hooks do not run in this
   checkout. Linked worktrees and submodule checkouts (`.git` is a file)
   are named as skipped, never judged.

### 9.1 Upstream-license-compliance (recorded, not implemented)

The LICENSE-matches-Cargo.toml predicate would NOT have caught gently's real
failure: a self-declared Rust port of an upstream that is GPL-2.0-or-later
must itself ship GPL-2.0-or-later — a declared `MIT` was a copyright issue,
not a formatting one. Detecting that class mechanically needs upstream
license metadata per repo (e.g. a registry field like `upstream =
"Graph::Easy 0.69 (gpl)"` + an SPDX-compatibility judgment). That judgment is
not mechanical without a curated mapping, so it is recorded here as a
follow-up idea (candidate: a `ddl doctor` check keyed off registry metadata,
or a fleet-standard README/manifest convention declaring the port's upstream
and inherited license) rather than a silently-wrong automatic check.

### 9.2 Gate generator chains `bd hooks run`

Fixed (DDL-9kz.4): `ddl init --gates` renders the canonical template
(`CANONICAL_LEFTHOOK_TEMPLATE`), which chains `bd hooks run pre-commit`
**and** `bd hooks run pre-push` outside the managed blocks, so a repo
wired purely by `ddl init --gates` passes `ddl.repo.bd-hooks` and the fix
hint agrees with the generator. Regression test:
`gates_wiring_generated_blocks_chain_bd_hooks` (tests/fleet_compliance.rs).
