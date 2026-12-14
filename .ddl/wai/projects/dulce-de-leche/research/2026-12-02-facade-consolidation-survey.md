# Facade consolidation survey — what should "ddl as the one tool" absorb?

> **TL;DR:** The thesis "ddl as a facade so agents stop juggling 17 tools" splits in
> half against the record. A **unified CLI launcher** (agents stop using tool CLIs)
> was explicitly **rejected** (`docs/design.md:21,47`; README standard via DDL-cfd:
> "it is an orchestrator, not a package manager; tools keep their own CLI"). But
> **coordination consolidation** — ddl as the single writer of protocol, status,
> gate templates, and machine-readable feeds — is already the decided, half-built
> direction (owner decision 2026-11-27, DDL-76lm + openspec
> `ddl-status-single-source-of-truth`; kaya research SSOT DDL-csx; `ddl gates run`
> shipped PR #115). Surveying all 17 tools plus the friction record finds five
> overlap clusters; four already have consolidation work in flight, one (agent
> memory, 4–5 competing owners) has none. Recommendation: extend the status-SSOT
> decision from *status* to *coordination* — dispatch verbs, single managed-block
> writer, memory routing, gate budget, planning links — and do **not** revive the
> rejected launcher.

**Date:** 2026-12-02 · **Question:** given the recorded anti-evidence, what should
"ddl as facade" mean, and which consolidations remove the most friction? Feeds a
facade-scope design decision.
**Method:** three parallel read-only surveys (this session): (a) ddl's own source —
`src/cli.rs`, `src/platform/tool.rs`, `src/repo_status.rs`, `src/gates/`,
`src/diagnostics/`; (b) per-tool purpose/footprint/overlap across the 17-tool
registry against canonical docs (`docs/capability-matrix.md`, `docs/ecosystem-map.md`,
glossary, dot-dirs, `lefthook.yml`); (c) friction mining across
`.beads/issues.jsonl` (75 open), `docs/src/fleet-incidents.md`, the `.wai` research
corpus, and `.whisper` notes.

## 1. What the record already decided (do not re-litigate)

Rejected / forbidden:
- **Unified CLI launcher** — rejected at `docs/design.md:47` ("would break identity
  and docs"); `docs/design.md:21` "Each tool keeps its own CLI grammar and identity."
- **Orchestrator ≠ package manager** — DDL-cfd writes the boundary into the README
  standard itself.
- **Library linking** — subprocess-only rule (D3, `src/repo_status.rs:387-391`);
  `docs/adversarial-evaluation-addendum.md:39`; genesis-coupling would lock ddl's
  release cycle to every tool's (`docs/adversarial-evaluation.md:125`).
- **Gate content** stays in tools; ddl owns mechanics only (`docs/ecosystem-map.md`
  genesis `git_hooks` row; `gates/run.rs` anti-goal comment). Per-repo entry point
  stays `just ci` (`docs/src/ecosystem.md`).

Decided / in flight (the facade already exists in these places):
- **ddl = unique repo-status SSOT** — owner decision 2026-11-27 (DDL-76lm; openspec
  `ddl-status-single-source-of-truth`, implemented on `feat/ddl-status-ssot`);
  `.ddl/status.json` is the contract; committed renders/exports are pipeline outputs.
- **kaya = research-record SSOT** — DDL-csx closed; duplicate hand-maintained docs
  retired.
- **Gate templates emitted by ddl** — hand-rolled per-repo drift gates migrated to
  ddl-emitted templates (DDL-852c, DDL-4jvz closed).
- **Hook mechanics consolidation** — DDL-gzak: move `src/gates/lefthook.rs` onto
  `genesis::git_hooks`.
- **Protocol distribution via ddl-managed blocks** — DDL-9kz epic (SESSION-PROTOCOL
  block DDL-9kz.1, canonical skill root DDL-9kz.8, fleet telemetry `ddl fleet
  report` DDL-9kz.5).
- **Detached gate runner** — `ddl gates run` shipped (PR #115) after 306
  command-timeout kills in 60 days (DDL-9kz.6).

## 2. ddl's current surface vs the facade claim

- 13 subcommands (`src/cli.rs:63-229`), README documents 7 (`README.md:214-223`);
  undocumented: `catalog`, `gates run`, `setup`, `completions`.
- Existing mediation machinery: `FeedObtainer` trait with podras/bd/git/openspec
  feeds (`src/repo_status.rs`), nested per-tool doctor dispatch
  (`src/diagnostics/checks.rs:214-231`), generic detached pass-through
  (`ddl gates run -- CMD...`, `src/gates/run.rs`), pinned envelope `0.1`
  (`src/output.rs:70`), version-aware arg mediation (openspec init, `installer/init.rs`).
- All tool contact is subprocess `--json` with deadlines, output caps, process-group
  kill — the facade pattern is already how ddl touches every tool.
- Adoption reality check: `ddl status/doctor` appear in **1.3%** of 3,812 mined
  sessions; "The registry is not self-justifying" (DDL-9kz.7). A facade nobody
  calls is decoration; daily-use dispatch verbs would change that equation.

## 3. The five overlap clusters (evidence)

| # | Cluster | Owners today | Live pain | Consolidation status |
|---|---------|--------------|-----------|----------------------|
| 1 | **Agent persistent memory** | `bd remember`, wai reflections/`wai search`, turu `.whisper/` notes, dont claims+vocab (`.dont/db.cozo`), bajan claims graph (aspirational) — **4–5 owners** | Every AGENTS.md tells agents a different memory home; turu has **no managed block** in this repo at all;bajan would add a fifth store | **None in flight.** Needs a routing decision, not new code |
| 2 | **One spec corpus, 3–4 gates** | `openspec/specs/` checked by `ah check` (×2 lefthook variants) AND `spk lint`; wild queued | Live RED freeze: DDL-cfxh (spk lint blocks every commit), DDL-0kff (ah-check 417 findings); bypasses codified | ddl already emits both gate blocks — it can dedupe and budget them; no owner decision taken |
| 3 | **Planning split 4 ways** | bd issue + openspec `tasks.md` checkbox + wai phase/pipeline + podras focus item | Manual sync protocol documented in `.wai/AGENTS.md` ("when closing a beads ticket linked to a task, also check the box", ref `add-why-command:7.1`) | DDL-c7xq (cross-artifact gates) adjacent; no link-layer design |
| 4 | **Hook stack, 3 layers** | lefthook shims installed inside **beads'** `.beads/hooks` (`core.hooksPath`); genesis `git_hooks` serves wai/ah/pretender; each tool self-wires | DDL-0tp (lefthook shim replaces beads hooks), DDL-sl9 (`.git/config` loss silently disables every gate), DDL-bku2 (dont hooksPath hijack) | Mechanics consolidation in flight (DDL-gzak); hooksPath **ownership** still ambiguous |
| 5 | **Status computed 4×** | `ddl status/doctor`, podras BRIEF health (own signals), `wai status`, kaya dossier | Agents reconcile contradictory health verdicts at orientation time | **Decided + mostly built**: `.ddl/status.json`; the brief-drift gate's own remediation is "run `ddl status --refresh`" (`lefthook.yml`) |

Bonus drift class — harness-facing docs contradict each other **today**:
AGENTS.md carries **two** BEADS managed blocks (hashes `ca08a54f` and `7510c1e2`);
CLAUDE.md's beads block still claims Dolt `refs/dolt/data` sync while AGENTS.md says
git-only sync; `.genesis/tools.toml` is a parallel tool registry. Agents execute
what these blocks say, so block duplication is a correctness bug, not a cosmetic one.

## 4. Facade seams, ranked by existing plumbing

| Seam | Status | Evidence |
|------|--------|----------|
| `ddl brief` → podras | exists-partial | `PodrasFeed` capture/normalize/refresh ordering + brief-drift gate already in `repo_status.rs`; command is a thin forwarder |
| `ddl issues` → bd | exists-partial | `BdFeed` (`bd list --json`, export, validation wiring in `gates/beads.rs`); query/mutation verbs would be new forwarding |
| `ddl spec` → openspec | exists-partial | `OpenspecFeed` read path + version-aware init args; proposal-verb dispatch new |
| `ddl doctor` as fleet diagnostic facade | exists-partial | Nested-doctor dispatch already classifies per-tool JSON; incremental extension |
| `ddl run` generic detached pass-through | exists-partial | `gates/run.rs` is already a generic `CMD...` detached runner; drop the one-per-repo gate lock |
| `ddl log`/workspace → turu | needs-new | turu has zero touchpoints (no init, no feed, no checks — registry entry only); FeedObtainer is the ready template |
| `ddl skills` → incitaciones | needs-new | `src/skills.rs` has detect/install logic but exports no CLI subcommand |
| `ddl test` → testaruda / `ddl kaya` | hard | ddl only renders their commands into lefthook blocks; mediating their results is protocol negotiation, not plumbing reuse |

## 5. Facade v2 — what to absorb, what not to

**SHOULD absorb (extends decided direction; each envelope/manifest/config-span
change goes through an openspec proposal per repo rule):**

- **F1 — Executable capability matrix.** `docs/capability-matrix.md` is generated
  from the registry but is dead documentation. Make intent→tool routing executable:
  dispatch verbs (`ddl brief`, `ddl issues`, `ddl spec`, `ddl run`) that forward to
  the owning tool's own CLI with envelope-normalized output. Identity preserved:
  agents may still call `bd`/`podras`/`openspec` directly; dispatch is a convenience
  layer over the subprocess protocol, not a replacement. Cheapest high-visibility
  win (top 4 seams exist-partial).
- **F2 — Single managed-block writer.** Generalize DDL-9kz.1: `ddl init` owns
  placement, dedup, and version-stamping of ALL tool managed blocks in
  AGENTS.md/CLAUDE.md. Kills the two-BEADS-blocks class and the CLAUDE.md Dolt
  contradiction; makes genesis `managed_block` provenance footers (already
  machine-checkable) the enforcement surface. Highest correctness leverage.
- **F3 — Memory routing decision (design, then one block).** One canonical lane per
  memory kind — e.g. session/episodic → turu branch notes; durable decisions/why →
  wai research/reflections; grounded claims → dont; task-adjacent knowledge →
  `bd remember`; bajan admitted only as a projection of the others, never a fifth
  primary. Declare the routing in ONE managed block; F2 stamps it. Needs an owner
  decision before code.
- **F4 — Gate consolidation and budget.** One budgeted pass over `openspec/specs`
  per hook phase (order ah check / spk lint, share findings, enforce a failure
  budget instead of hard-freeze); finish DDL-gzak; decide hooksPath single-owner.
  Directly unblocks the DDL-cfxh / DDL-9gso every-commit-blocked class.
- **F5 — Planning link layer.** Machine-checkable bd ↔ openspec `tasks.md` ↔
  podras focus sync — or, following the status-SSOT precedent, declare `tasks.md`
  checkboxes and focus items *renders* of the bd issue and let `ddl status
  --refresh` (or a `ddl work` verb) regenerate/check them. Extends DDL-c7xq.

**SHOULD NOT absorb:** tool CLI grammars; library linkage; gate content; the
per-repo gate verb (`just ci` stays the one entry point); install-only tools' state
(bd/openspec/incitaciones/turu/sad stay outside `.ddl/` — their migration path is
proven fragile per fleet-incidents symlink records).

## 6. Prerequisites — the facade must be trustworthy first

> "ddl's reliability is bounded by the worst-behaved subprocess" and "a facade
> whose repair paths corrupt state is worse than sprawl"
> — `docs/adversarial-evaluation.md:43`, friction doc M1.

Before or alongside F1–F5, the facade's own debt:
- Repair paths: DDL-5z53 (migrate deleted tracked files), DDL-0p6t (tracked-dir
  migrate refuses), DDL-op4r (`init --gates` re-run duplicated a validation span,
  corrupting bd), DDL-fkmt (upgrade rejects without remediation hint).
- Hygiene: DDL-p4dw (no `ddl clean`; /var/tmp at 130 GB), DDL-01q (init/gates test
  flakes), DDL-wv0r/DDL-rox7.
- Dogfood: DDL-4uz0 (schema validation blocks bd usage on ~40 legacy rows in this
  very repo — the facade's own tracker is degraded on its home turf).
- Discovery: 6 of 13 subcommands undocumented in README — a facade that hides its
  own surface (feeds DDL-9kz.9's CLI-discoverability findings).

## 7. Recommendation

1. **Decide scope first** (design lane): which of F1–F5 enter the next minor
   (v0.13). Recommendation: **F2 + F4 first** (correctness + unblocks daily work),
   F1 immediately after (cheap, visible), F3/F5 as design tickets, F5 only after
   DDL-c7xq's contract work lands.
2. Treat this as **extending the 2026-11-27 SSOT decision**, not a new direction:
   "ddl is the unique SSOT for repo *coordination state* (status → protocol blocks
   → planning links), and manages obtaining each from the owning tool over the
   subprocess protocol."
3. Every F-item that touches managed config spans, the manifest, or the envelope
   needs an openspec proposal before code (repo rule; precedent: the status-SSOT
   change).

## Sources

- Surveys (this session): ddl internals (`src/cli.rs:63-229`, `src/platform/tool.rs:96-314`,
  `src/repo_status.rs`, `src/gates/run.rs`, `src/diagnostics/checks.rs:214-231`,
  `src/installer/init.rs:26-58`); tool surface (dot-dirs, `lefthook.yml`,
  `docs/capability-matrix.md`, `docs/ecosystem-map.md`, `versions.ddl.toml`);
  friction (`.beads/issues.jsonl` lines per FrictionHistory survey,
  `docs/src/fleet-incidents.md`, `.wai/.../2026-11-27-status-ssot-friction.md`,
  `.wai/.../2026-12-01-session-friction-modes-ddl-ecosystem.md`,
  `.whisper/branches/main/notes.md`).
- Key ticket ids: DDL-76lm(+.1/.2/.3, js72, qfc5, kk9), DDL-9kz(+.1–.10), DDL-csx,
  DDL-c7xq, DDL-gzak, DDL-852c, DDL-4jvz, DDL-44k, DDL-cfxh, DDL-9gso, DDL-0kff,
  DDL-0tp, DDL-sl9, DDL-bku2, DDL-01q, DDL-4uz0, DDL-5z53, DDL-0p6t, DDL-op4r,
  DDL-fkmt, DDL-p4dw, DDL-cfd, DDL-9kz.7, DDL-d0um.
- Design boundaries: `docs/design.md:21,47,427,433`;
  `docs/adversarial-evaluation.md:43,55,125`; `docs/adversarial-evaluation-addendum.md:39`;
  `docs/src/architecture.md:13`.
