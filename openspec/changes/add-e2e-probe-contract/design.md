# Design: add-e2e-probe-contract

## Context

Grounding @3a8ac2e (ticket notes): no `e2e` recipe exists in the justfile;
`scripts/measure-ttfif.sh` already builds a fresh-HOME / minimal-PATH clean
room; podman and docker are both on the dev host; libtest `--shuffle` is
nightly-only; `DdlConfig` (`src/dot_ddl/config.rs:36`) already carries a
typed config section pattern (`GatesConfig`); the doctor's repo checks
(`src/diagnostics/repo_checks.rs`) are the nudge channel for undeclared
signals; `ddl gates run` (`src/gates/run.rs`) established the detached-run /
status-file discipline for long repo commands. The implementation tickets
write Rust red-gate tests (`cargo test`), so probes are Rust in ddl, not
shell recipes.

Consumers and their exact needs (from the tickets): .7 needs the step-plan
shape; .16 needs the container contract and per-step report; .8/.17 need the
seed contract and runner detection; .9 needs the trace contract; .18 needs the
snapshot convention and same-commit rule; .10/.19 need the config schema and
the `not-declared` status; the wai Arbiter (G12 consumer) needs the JSON
envelope and exit codes.

## Goals / Non-Goals

- Goal: fix the probe interface, envelope, config schema, and per-probe
  contracts precisely enough that .7–.10/.16–.19 implement without further
  design rounds; make `not-declared`/`skipped` structurally distinct from
  `pass` (EGRP honesty rule — no self-reported passes).
- Non-Goal: running anything in this change; Arbiter integration;
  runner support beyond cargo+pytest (slice 1); doctor nudges (–.19);
  mutation testing; probe wiring into `ddl init --gates`.

## Decisions

### D1 — Probes are `ddl e2e` subcommands; `just e2e` is a recipe contract

Decision: the probe kit lives in ddl under `src/e2e/` and is invoked as
`ddl e2e run [--only <ids>] [--skip <ids>] [--seed <n>] [--strict]
[--report <path>] [--json]` plus `ddl e2e probes` (detection dry-run: lists
each probe's applicability for the current repo without running — the channel
DDL-c0a9.19's doctor nudge reuses). Repos adopt via a one-line justfile
recipe; the recipe contract is pass-through:

```just
# e2e probe tier (EGRP G11/G12): pass-through to the ddl probe kit.
# Exit codes: 0 no probe failed · 1 a probe failed · 2 harness error.
e2e *args:
    ddl e2e run {{args}}
```

Rationale: the red gates for .7–.19 are Rust tests; shell recipes would push
probe logic into per-repo justfiles, which is exactly the drift EGRP forbids
(agents build and maintain the harness as afk tickets — Q8). The recipe stays
thin so `just e2e` remains the stable entry point the Arbiter invokes.

### D2 — Probe interface: one trait, six probes, runner-enforced statuses

Decision: probes implement one trait; the runner (mod.rs) owns discovery,
budgets, statuses, and the envelope.

```rust
/// Stable probe ids — envelope `probes[].id`, `--only`/`--skip` keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeId { FreshClone, RandomOrder, Surface, HelpSnapshot, Scale, ServiceEnv }

pub enum ProbeKind { Mandatory, Declared }
pub enum ProbeStatus { Pass, Fail, NotDeclared, Skipped }

/// Whether and why a probe applies to this repo (D3).
pub enum Applicability { Applies(String), NotApplicable(String) }

/// One e2e probe (`src/e2e/<id>.rs`, registered in `src/e2e/mod.rs`).
pub trait Probe {
    fn id(&self) -> ProbeId;
    fn kind(&self) -> ProbeKind;
    /// Default wall-clock budget; `[e2e.budgets]` overrides per id.
    fn default_budget_secs(&self) -> u64;
    fn applies(&self, ctx: &RepoCtx) -> Applicability;
    /// Run within `budget`; returns a result, never panics past the runner
    /// (the runner catches panics → status Fail, detail "probe crashed: …").
    fn run(&self, ctx: &RepoCtx, budget: Duration) -> ProbeResult;
}

pub struct ProbeResult { pub status: ProbeStatus, pub detail: String, pub evidence: ProbeEvidence }
```

Status semantics are runner-enforced, not probe-honored: for a
`ProbeKind::Declared` probe with no matching `[[e2e.probes]]` entry the runner
reports `NotDeclared` and never calls `run` — an undeclared probe cannot
structurally reach `Pass` (the Q8 honesty rule). `Skipped` = applicable class
but nothing to do, with the reason recorded in `detail` (empty quickstart
plan, no supported runner, runner without a random-order mechanism).
`RepoCtx` carries: repo root, parsed `E2eConfig`, resolved container runtime +
image, run log dir, and a memoized shared suite-run handle (see performance
budget in the review section).

### D3 — Mandatory-probe detection per repo type

Decision: detection is evidence-based off repo files, never off config
("every repo hosts every probe" is the anti-pattern the doctor checks
already avoid, src/diagnostics/repo_checks.rs):

| Probe | Mandatory when (detection) | Otherwise |
|---|---|---|
| `fresh-clone` | Always evaluated; README quickstart extractor (DDL-c0a9.7) yields ≥1 step | `Skipped` ("no quickstart steps extracted" — the explicit empty-plan result) |
| `random-order` | A supported runner is detected: `Cargo.toml`; pytest config (`pytest.ini` / `pyproject.toml [tool.pytest.ini_options]` / `setup.cfg [tool:pytest]` / `conftest.py`); vitest or bun in `package.json`; `Project.toml` | `Skipped` ("no supported test runner") |
| `surface` | CLI repo: `Cargo.toml` with a `clap` dependency and a binary target (slice 1 is clap-only, per grounding) | `Skipped` ("not a CLI repo") |
| `help-snapshot` | Same detection as `surface` | `Skipped` |
| `scale` | Never mandatory — runs only when declared | `NotDeclared` |
| `service-env` | Never mandatory — runs only when declared | `NotDeclared` |

Multiple runners detected → one `random-order` result per runner (the envelope
entry's `runner` field names it; the worst status wins, details per runner
recorded). DDL-c0a9.17 extends the runner table (vitest `--sequence.shuffle`,
bun, julia) without changing any interface element.

### D4 — Results envelope and exit-code policy

Decision: `ddl e2e run --json` emits the genesis envelope
(`envelope_version "0.1"`, same discipline as tests/envelope_contract.rs —
summary always agrees with items, **no nulls anywhere inside `data`**;
optional fields are omitted, never null). Report files land in
`.ddl/e2e/` (gitignored data dir, added to `GITIGNORE_ENTRIES` by the
implementing ticket): latest report always at `.ddl/e2e/report.json`
(atomic write, temp+rename), per-run copy + per-probe logs under
`.ddl/e2e/runs/<run_id>/` (`run_id` = `<UTC compact timestamp>-<6 hex>`).
`--report <path>` redirects the latest-report copy (the Arbiter directs it
into its evidence tree).

Exact envelope (`data` payload):

```json
{
  "repo_root": "/home/dev/myproject",
  "run_id": "20261211T204301Z-a1b2c3",
  "started_at": "2026-12-11T20:43:01Z",
  "duration_ms": 51234,
  "container": {"runtime": "podman", "image": "fedora:latest",
                "image_digest": "sha256:…"},
  "summary": {"pass": 1, "fail": 1, "not_declared": 1, "skipped": 1},
  "probes": [
    {"id": "fresh-clone", "kind": "mandatory", "status": "pass",
     "duration_ms": 41200, "budget_secs": 900,
     "detail": "6/6 quickstart steps passed",
     "steps": [{"index": 0, "command": "cargo install --path .",
                "exit_code": 0, "duration_ms": 38200, "output_tail": "…"}]},
    {"id": "random-order", "kind": "mandatory", "status": "fail",
     "duration_ms": 8300, "budget_secs": 1800,
     "detail": "1 test failed (order-dependent); suite exit code 101",
     "runner": "cargo", "mechanism": "libtest-shuffle-nightly",
     "seed": 424242,
     "seed_reproduction_cmd": "cargo +nightly test -- -Zunstable-options --shuffle-seed 424242"},
    {"id": "surface", "kind": "mandatory", "status": "fail",
     "duration_ms": 8300, "budget_secs": 300,
     "detail": "unexercised: gates --wait-secs"},
    {"id": "scale", "kind": "declared", "status": "not-declared",
     "detail": "no [[e2e.probes]] entry with id \"scale\" in .ddl/config.toml; declare it to have the scale budget verified (doctor nudges when scale signals are present)"}
  ]
}
```

Field rules: `container` present only when a container was used; `steps`
only for fresh-clone; `runner`/`mechanism`/`seed`/`seed_reproduction_cmd`
only for random-order; `seed` is a number; `skipped` entries carry their
reason in `detail` and omit budget fields. Exit codes of `ddl e2e run` /
`just e2e`: **0** no probe `fail`; **1** ≥1 `fail` (or, with `--strict`,
any `not-declared`); **2** harness error (cannot find repo root, report
unwritable, probe runner itself broken — distinguishable from probe failure).
`not-declared`/`skipped` exit 0 by default: adoption is incremental, and the
Arbiter reads the summary, not the exit code, when gating ship-close — the
honest statuses stay visible without punishing repos that have declared
nothing yet (doctor nudges close that gap, DDL-c0a9.19).

### D5 — `.ddl/config.toml` schema additions (DdlConfig)

Decision: `DdlConfig` (`src/dot_ddl/config.rs`) gains `#[serde(default)] pub
e2e: E2eConfig` with:

```rust
/// e2e probe declarations (add-e2e-probe-contract).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct E2eConfig {
    /// Declared probes. Empty → declared-class probes report not-declared.
    #[serde(default)]
    pub probes: Vec<DeclaredProbe>,
    /// Budget overrides for mandatory probes, seconds (key = probe id).
    #[serde(default)]
    pub budgets: BTreeMap<String, u64>,
    /// Fresh-clone container image (default "fedora:latest", D6).
    #[serde(default)]
    pub container_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "id", rename_all = "kebab-case")]
pub enum DeclaredProbe {
    Scale {
        /// Idempotent command that materializes the fixture (D-r5: run once,
        /// never cleaned up by the probe).
        fixture_cmd: String,
        /// Path relative to repo root; must exist after fixture_cmd.
        fixture_path: String,
        /// The measured command; its wall clock is compared to budget_secs.
        run_cmd: String,
        budget_secs: u64,
    },
    ServiceEnv {
        /// "systemd" | "container".
        runner: ServiceEnvRunner,
        /// systemd runner: unit whose environment is used (required then).
        unit: Option<String>,
        /// container runner: image (required then).
        image: Option<String>,
        /// Probes executed under this environment
        /// (default: every other declared probe).
        #[serde(default)]
        probe_ids: Vec<String>,
    },
}
```

Exact example TOML (validated by `ConfigFile::validate`, the existing
`GatesConfig` pattern):

```toml
# .ddl/config.toml — e2e probe declarations (EGRP G11/G12)

[e2e]
# Fresh-clone container image (default "fedora:latest").
# container_image = "ubuntu:24.04"

# Budget overrides for mandatory probes, in seconds (keys = probe ids).
[e2e.budgets]
fresh-clone = 900
random-order = 1800

# Declared probes — presence here IS the declaration; without an entry the
# probe reports not-declared (never pass).

[[e2e.probes]]
id = "scale"
fixture_cmd = "python3 scripts/gen_fixtures.py --books 10000"
fixture_path = "data/fixture"
run_cmd = "just scale-check"
budget_secs = 120

[[e2e.probes]]
id = "service-env"
runner = "systemd"            # or "container"
unit = "myproject-worker.service"
# image = "ghcr.io/myproject/ci:latest"
probe_ids = ["scale"]         # default: every other declared probe
```

Validation rules (warn level, matching `install_source` handling): unknown
`id` values; duplicate probe ids; `service-env` with neither `unit` nor
`image` or with both; `service-env` runner/unit/image mismatch
(`runner = "systemd"` without `unit`); `probe_ids` naming an undeclared or
unknown probe; `budget_secs` of 0. The tagged enum keeps the declared-probe
list and each probe's parameters in one place — no separate opt-in flag to
drift out of sync with the parameter tables.

### D6 — Container runtime for the fresh-clone probe

Decision: runtime resolution order **podman → docker → fail** (podman first:
rootless, no daemon/socket permission surprises in sandboxed CI, matches the
Fedora dev host; docker keeps non-Fedora contributors working; neither found →
`fresh-clone` status `fail` with remediation "install podman or docker —
mandatory probes never fall back to running in the developer checkout").
Baseline image **`fedora:latest`**, overridable via `[e2e] container_image`
— the container starts bare and the extracted README install steps bring
their own toolchain, so the baseline needs only bash/curl/git/ca-certificates
(the `measure-ttfif.sh` clean-room insight: preinstalled fleet tools bias
the probe). The resolved image digest is recorded in the envelope
(`container.image_digest`) so a floating-tag change is visible when diffing
a pass against a fail.

**The checkout rule**: probes NEVER run in the developer checkout. The
fresh-clone probe clones via `git clone --local <repo_root>` (or the origin
remote when set) into a tmpdir outside the checkout, copies it into the
container, and executes the step plan there. The checkout is only ever read;
probe artifacts go to `.ddl/e2e/` and the tmpdir (removed on exit). The same
rule binds the other probes: scale fixture and suite runs execute the repo's
own commands in the repo (that is what they measure) but never write outside
`.ddl/`/target; container probes never execute host-side.

### D7 — Random-seed recording contract

Decision: seed sources are OS entropy when not given (`--seed <n>` forces
reproduction); the envelope records `seed` (number), `mechanism`, and
`seed_reproduction_cmd` — the exact command an engineer pastes to reproduce.
Mechanisms:

- **cargo, nightly present** (`cargo +nightly -vV` succeeds):
  `cargo +nightly test -- -Zunstable-options --shuffle-seed <seed>`
  (`mechanism: "libtest-shuffle-nightly"`; libtest `--shuffle` is
  nightly-only — grounding note).
- **cargo, stable-only host**: enumerate via
  `cargo test -- --list --format terse`, shuffle the test list with the seed,
  run each as `cargo test -- --exact <name>` in shuffled order, sequentially
  (`mechanism: "exact-permutation"`; deterministic, slow — nightly is the
  primary path, this is the fallback that keeps the probe honest on hosts
  without nightly).
- **pytest**: `pytest -p randomly --randomly-seed=<seed>`
  (`mechanism: "pytest-randomly"`). Plugin absent → status `fail` with
  remediation "add pytest-randomly" (fail-closed: the probe cannot verify
  the invariant otherwise).
- vitest/bun/julia: DDL-c0a9.17 extends this list; any runner that ends up
  without a mechanism reports `Skipped` ("runner has no random-order
  mechanism") — labeled, never `pass`.

The seed persists twice: in the envelope and in
`.ddl/e2e/runs/<run_id>/report.json`. Re-running with the recorded seed:
`ddl e2e run --only random-order --seed <n>` — same seed, same mechanism →
same order (cargo nightly shuffle and exact-permutation are both
seed-deterministic; pytest-randomly seeds per-process order).

### D8 — Help-snapshot contract (DDL-c0a9.18)

Decision: snapshots live at **`tests/help-snapshots/<command-path>.txt`** —
one file per enumerated command, nested commands flattened with `-`
(`ddl.txt` for the root, `gates-run.txt`, `e2e-run.txt`). Content is the
byte-exact rendered `--help` for that command path (clap
`Args::command()` walk, per grounding — never hand lists;
`tests/cli_conventions.rs:15-28` is the cautionary hand list). The probe
fails when rendered help ≠ snapshot **and** the snapshot path is not updated
in the same commit; "updated in the same commit" = the path appears in
`git diff --cached --name-only` (pre-commit context) or
`git show --name-only --format= HEAD` (CI context). The acceptance is
**content-based**: drift is only forgiven when the staged/HEAD snapshot
content byte-equals the rendered help — touching the file without updating
content still fails. No snapshot committed at all → `fail` with bootstrap
hint "`ddl e2e help-snapshot --write` then commit `tests/help-snapshots/`"
(fail-closed: a CLI repo without snapshots has an unverifiable G11
invariant). The write flag renders all snapshots; the probe never writes
during check runs (checkout rule, D6).

### D9 — CLI-surface coverage contract (DDL-c0a9.9)

Decision: three moving parts, all env-gated so nothing changes the repo's
normal CLI surface:

1. **Enumeration** — the repo's binary, invoked with
   `DDL_E2E_DUMP_SURFACE=<file>`, writes its CLI surface as JSON and exits 0:
   `{"version": 1, "commands": [{"path": ["gates", "run"],
   "flags": ["--wait-secs", "--json"], "positionals": ["cmd"],
   "formats": ["--json"]}]}`. The hook is a copyable ~15-line clap walker
   (`Command::get_arguments()`/subcommand recursion over long flags and
   possible values); ddl ships it built-in and documented. A binary without
   the hook → `surface` fails with the integration hint (canary discipline —
   a probe that cannot see the surface must not pass it).
2. **Trace** — the suite runs with `DDL_E2E_TRACE=<file>` armed; the binary
   appends one JSONL line per invocation:
   `{"argv": ["ddl", "gates", "run", "--json"], "cwd": "…"}`. Same hook
   family, same copyable snippet. A test invocation exercises a surface item
   iff a trace line contains the command path tokens AND the flag (and, for
   an enumerated format, the format value) **and** the argv contains none of
   `-h`/`--help`/`-V`/`--version`. `--help` therefore never counts as
   exercising (AC, DDL-c0a9.9); the probe's own control invocation
   (`<binary> --version`) proves the trace is alive but exercises nothing.
3. **Verdict** — every enumerated item (command path, each long flag, each
   format value) must appear in ≥1 trace line; items absent from the trace
   are named in `detail` ("unexercised: gates --wait-secs") and the probe
   fails. Trace file with zero lines (or without the control invocation) →
   `fail` "trace dead" (the G8 exit-guard lesson: a trace that logs nothing
   must fail, not pass vacuously).

The suite run backing the trace is shared with the random-order probe (one
`cargo test` invocation with both the trace env and the shuffle flag — see
performance budget, review item 4).

## Rule-of-5 review (recorded pass)

1. **Failure modes** — probe panic is caught by the runner → `Fail`
   ("probe crashed: …"), never a silent omission from the envelope; container
   runtime absent → `fresh-clone` `Fail` (fail-closed, D6 — the fallback IS
   the refusal, never "run it in the checkout"); missing dump/trace hooks →
   `Fail` with the integration hint, not `pass`; shared suite-run crash fails
   both `random-order` and `surface` with the same evidence pointer; report
   write failure → exit 2 (harness error), never a green exit with lost
   results; budget overrun kills the probe's process group and reports
   `Fail` "budget exceeded" (mirrors the `ddl gates run` timeout discipline).
2. **Idempotence** — re-running `ddl e2e run` overwrites
   `.ddl/e2e/report.json` atomically (temp+rename); run dirs are append-only
   under unique `run_id`s (UTC + 6 hex — collisions effectively impossible);
   `fixture_cmd` is contractually idempotent and run once per invocation,
   never cleaned up; the container is `--rm`; probes write only to
   `.ddl/e2e/` and tmp (checkout rule holds across all probes).
3. **Determinism** — seeds recorded + reproducible (`--seed` replay, D7);
   exact-permutation fallback is deterministic; container digest recorded so
   floating-tag drift is detectable; snapshots byte-compared; budgets are the
   only wall-clock-dependent pass/fail inputs and they are declared, not
   ambient.
4. **Performance budget** — default budgets: fresh-clone 900s (container +
   toolchain install), random-order 1800s (full suite), surface 300s
   (enumeration + trace analysis), help-snapshot 60s, scale/service-env
   declared. When `random-order` and `surface` both apply, the suite runs
   **once** (`cargo test` with trace env + shuffle flag), both probes consume
   the same `SuiteRunOutcome` (memoized in `RepoCtx`); the shared run's
   budget is the max of the two. `--only`/`--skip` support iteration; G12
   cadence is feature-ship + nightly, never per-commit.
5. **Adoption cost** — minimum adoption = one justfile recipe line + committed
   help snapshots + the copyable dump/trace hook in `main()`; declared probes
   are optional and doctor-nudged (DDL-c0a9.19), `not-declared`/`skipped`
   never block (exit 0) without `--strict`; no repo-side dependency changes
   for cargo repos (pytest repos add pytest-randomly — a dev-dep, disclosed
   cost).

## Risks / Trade-offs

- Container runs are slow and network-bound (registry pulls, `cargo install`)
  → budgets + digest recording + nightly cadence; `container_image` override
  for repos whose quickstart needs a specific distro.
- Stable-only hosts pay the exact-permutation cost (sequential `--exact`)
  → nightly is the documented primary path; the fallback is correctness over
  speed and hosts keep full parallelism in normal `just test`.
- The same-commit snapshot rule can be gamed by touching the snapshot file →
  content-based acceptance (D8): touch-without-update still fails.
- Probe-kit surface creep (one trait, six probes) → new probes are new tickets
  extending `ProbeId` + the detection table; the trait and envelope are the
  frozen parts of this contract.

## Migration Plan

1. This change: contract only (no src/). Interfaces above are the API the
   implementation tickets build.
2. Slice 1 (DDL-c0a9.7/.8/.9/.10): probe trait + runner + envelope in
   `src/e2e/`; fresh-clone extraction, random-order cargo+pytest, surface
   trace, scale probe + `E2eConfig`.
3. Slice 2 (DDL-c0a9.16/.17/.18/.19): container execution + per-step report,
   remaining runners, help snapshots, service-env probe + doctor nudges.
4. Phase 4 (EGRP): `ddl init --gates` ships the recipe + gitignore entry;
   the wai Arbiter consumes `report.json` at ship-close (G12).

## Open Questions

- Should `surface` extend beyond clap in slice 1 (argparse/typer/click)?
  Default: no — grounding pins clap (`Args::command()`); extensions are
  follow-up tickets following the same dump/trace contract.
- Should the Arbiter's ship-close run `just e2e` with `--strict` from day
  one? Default: no — EGRP phase 3 starts labeled-only; `--strict` flips at
  phase 4 with the levels work (Q7).
