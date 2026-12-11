# e2e-probes delta

## Purpose

Give every repo an agent-built `just e2e` probe tier (EGRP G11/G12): probes
that catch real-use defects — broken fresh-clone quickstarts, order- and
full-suite-only failures, advertised-but-unimplemented CLI surface, scale and
service-environment regressions — with results the wai Arbiter can consume as
evidence. Probes live in ddl (`ddl e2e run`); repos declare only what is
repo-specific.

## ADDED Requirements

### Requirement: Probe kit and `just e2e` recipe contract

The probe kit SHALL live in ddl as `ddl e2e run` (options: `--only <ids>`,
`--skip <ids>`, `--seed <n>`, `--strict`, `--report <path>`, `--json`) plus
`ddl e2e probes` (detection dry-run listing each probe's applicability for the
current repo without running). A repo adopts the tier via a pass-through
`just e2e` recipe (`ddl e2e run {{args}}`); the recipe SHALL forward flags and
the runner's exit code unchanged. Probes SHALL NEVER run in the developer
checkout where the checkout is the execution subject (container probes read
the checkout, execute in a clone + container); probe artifacts SHALL be
written only under `.ddl/e2e/` and temp dirs.

#### Scenario: recipe passes flags and exit code through

- **WHEN** `just e2e --only random-order --json` runs and the random-order
  probe fails
- **THEN** the process SHALL exit 1 and the JSON envelope SHALL name only the
  probes that ran

#### Scenario: detection dry-run without execution

- **WHEN** `ddl e2e probes` runs in a repo with a Cargo.toml and no declared
  probes
- **THEN** it SHALL list random-order/surface as applicable, scale and
  service-env as not-declared, and SHALL NOT execute any probe

### Requirement: Probe interface

Probes SHALL implement one trait exposing: stable probe id
(`fresh-clone`, `random-order`, `surface`, `help-snapshot`, `scale`,
`service-env`), probe kind (`mandatory` | `declared`), a default wall-clock
budget overridable per probe id from `[e2e.budgets]`, an applicability rule,
and a run function returning a `ProbeResult` (status `pass|fail|
not-declared|skipped`, detail, evidence). The runner SHALL catch probe panics
and report them as `fail` with the crash detail. The runner SHALL enforce
`not-declared` structurally: a declared-kind probe without a matching
`[[e2e.probes]]` declaration SHALL report `not-declared` without the probe's
run function being invoked — an undeclared probe SHALL NEVER report `pass`.
A probe whose budget expires SHALL be killed and reported `fail` with detail
"budget exceeded".

#### Scenario: probe honors its budget

- **WHEN** a probe runs longer than its budget
- **THEN** the probe process SHALL be killed and the probe SHALL be reported
  `fail` with detail "budget exceeded", and the run SHALL continue with the
  remaining probes

#### Scenario: undeclared scale probe cannot pass

- **WHEN** the runner evaluates the `scale` probe in a repo whose
  `.ddl/config.toml` declares no `scale` entry
- **THEN** the probe SHALL report `not-declared` and its run function SHALL
  NOT have been invoked

### Requirement: Mandatory-probe detection per repo type

Mandatory probes SHALL be detected from repo evidence, never from config:
`fresh-clone` runs when the README quickstart extractor yields ≥1 step,
otherwise `skipped` with the explicit empty-plan reason; `random-order` runs
when a supported runner is detected (Cargo.toml; pytest config files or
conftest.py; vitest/bun in package.json; Project.toml), otherwise `skipped`;
`surface` and `help-snapshot` run in CLI repos (Cargo.toml with a clap
dependency and a binary target), otherwise `skipped`. Multiple runners
detected SHALL produce one result per runner; the worst status wins.
`scale` and `service-env` SHALL never be mandatory — they run only when
declared and report `not-declared` otherwise.

#### Scenario: CLI repo gets surface probes

- **WHEN** the repo's Cargo.toml declares a clap dependency and a binary
  target
- **THEN** `surface` and `help-snapshot` SHALL run and `ddl e2e probes`
  SHALL list them as applicable

#### Scenario: repo without a test runner skips random-order

- **WHEN** no supported test runner is detected
- **THEN** `random-order` SHALL report `skipped` with reason "no supported
  test runner" and SHALL NOT be reported as `pass`

#### Scenario: README without quickstart skips fresh-clone

- **WHEN** the quickstart extractor finds no install/quickstart steps
- **THEN** `fresh-clone` SHALL report `skipped` with the explicit empty-plan
  reason, never `pass`

### Requirement: Results envelope and exit-code policy

`ddl e2e run --json` SHALL emit the genesis envelope
(`envelope_version "0.1"`) whose `data` carries `run_id`, `started_at`,
`duration_ms`, `summary` ({pass, fail, not_declared, skipped}), and one entry
per probe with `id`, `kind`, `status`, `duration_ms`, `budget_secs`,
`detail`, plus probe-specific evidence (`steps` for fresh-clone;
`runner`, `mechanism`, `seed`, `seed_reproduction_cmd` for random-order).
There SHALL be no null values inside `data` — optional fields are omitted.
The summary SHALL agree with the probe entries. Exit codes: 0 when no probe
failed, 1 when ≥1 probe failed (or, with `--strict`, when any
`not-declared`), 2 on harness error. The latest report SHALL always be
written atomically to `.ddl/e2e/report.json`; per-run copies and per-probe
logs SHALL be written under `.ddl/e2e/runs/<run_id>/`; `--report <path>`
SHALL additionally write the report to the given path.

#### Scenario: undeclared scale is reported, never passed

- **WHEN** the scale probe is undeclared and the run completes
- **THEN** the envelope SHALL contain a `scale` entry with status
  `not-declared`, the summary SHALL count it under `not_declared`, and the
  entry SHALL NOT count as `pass`

#### Scenario: failing probe exits 1 with the report persisted

- **WHEN** any probe reports `fail`
- **THEN** `ddl e2e run` SHALL exit 1, `.ddl/e2e/report.json` SHALL contain
  the full envelope, and the run's copy SHALL exist under
  `.ddl/e2e/runs/<run_id>/report.json`

#### Scenario: strict mode escalates undeclared probes

- **WHEN** `ddl e2e run --strict` runs and any probe is `not-declared`
- **THEN** the run SHALL exit 1 while the entry status remains
  `not-declared`

#### Scenario: harness error is distinguishable

- **WHEN** the report cannot be written (e.g. `.ddl/e2e/` is not writable)
- **THEN** `ddl e2e run` SHALL exit 2 with a harness-error message, distinct
  from a probe failure's exit 1

### Requirement: Fresh-clone probe container contract

The fresh-clone probe SHALL execute the extracted README install/quickstart
steps in a container: runtime resolved podman → docker → fail (no runtime →
`fail` with an install remediation, never a checkout run); baseline image
`fedora:latest` overridable via `[e2e] container_image`; the clone SHALL
materialize outside the developer checkout and the checkout SHALL only be
read. The container image digest SHALL be recorded in the envelope when
resolvable. The result SHALL carry per-step entries: step index, command,
exit code, duration, output tail — and the probe SHALL stop at (and report)
the first failing step.

#### Scenario: broken quickstart fails at the right step

- **WHEN** a fixture repo's quickstart step 3 of 6 fails
- **THEN** the probe SHALL report `fail` and the step entry SHALL identify
  step 3 with its exit code and output tail; steps 4–6 SHALL NOT run

#### Scenario: probe never mutates the developer checkout

- **WHEN** the fresh-clone probe runs against a dirty developer checkout
- **THEN** the checkout's working tree SHALL be unmodified after the run and
  the executed steps SHALL have operated on the container clone

#### Scenario: no container runtime fails closed

- **WHEN** neither podman nor docker is on PATH
- **THEN** the fresh-clone probe SHALL report `fail` with the install
  remediation and SHALL NOT run the steps in the checkout

### Requirement: Random-order probe seed contract

The random-order probe SHALL run the detected suite in randomized order and
record `seed` (number), `mechanism`, and `seed_reproduction_cmd` (the exact
reproduction command) in the envelope and the per-run report. Cargo uses
`cargo +nightly test -- -Zunstable-options --shuffle-seed <seed>` when
nightly is available, else a seed-driven shuffle of per-test `--exact`
invocations enumerated from `cargo test -- --list --format terse` (stable
fallback, sequential and deterministic). pytest uses
`pytest -p randomly --randomly-seed=<seed>`; a missing pytest-randomly
plugin SHALL fail with the remediation. `ddl e2e run --only random-order
--seed <n>` SHALL replay the recorded seed. A runner with no random-order
mechanism SHALL report `skipped` with that reason, never `pass`.

#### Scenario: seed recorded and reproducible

- **WHEN** the random-order probe runs without `--seed`
- **THEN** the envelope SHALL record a fresh seed, the mechanism used, and a
  reproduction command, and re-running with `--seed <recorded>` SHALL replay
  the same order for the same mechanism

#### Scenario: order-dependent fixture fails under the recorded seed

- **WHEN** the suite contains an order-dependent test
- **THEN** the randomized run SHALL fail and the failure SHALL reproduce
  with the recorded seed

#### Scenario: pytest without the plugin fails with remediation

- **WHEN** a pytest repo lacks pytest-randomly
- **THEN** the probe SHALL report `fail` with detail naming pytest-randomly
  as the missing dependency

### Requirement: CLI surface probe trace contract

The surface probe SHALL enumerate the CLI surface via the repo binary's
dump hook (`DDL_E2E_DUMP_SURFACE=<file>` → JSON with per-command paths,
flags, positionals, formats) and SHALL arm the argv trace
(`DDL_E2E_TRACE=<file>`, one JSONL line per invocation) for the suite run.
A command path, flag, or format SHALL count as exercised only if some trace
line contains it while containing none of `-h`/`--help`/`-V`/`--version` —
`--help` and `--version` invocations SHALL NEVER count as exercising
anything. Unexercised items SHALL be named in `detail` and fail the probe.
A trace with zero lines, or missing the probe's own control invocation,
SHALL fail as "trace dead"; a binary without the dump hook SHALL fail with
the integration hint rather than pass.

#### Scenario: unexercised flag named

- **WHEN** a fixture CLI exposes a flag exercised by no test invocation
- **THEN** the probe SHALL fail and `detail` SHALL name that flag
  (e.g. "unexercised: gates --wait-secs")

#### Scenario: help invocations do not count

- **WHEN** the trace shows a command invoked only as `<cmd> --help`
- **THEN** that command and any flags it lists SHALL NOT be credited as
  exercised

#### Scenario: dead trace fails

- **WHEN** the trace file ends the suite run with zero lines or without the
  control invocation
- **THEN** the probe SHALL report `fail` with detail "trace dead", never
  `pass`

### Requirement: Help-snapshot drift contract

The help-snapshot probe SHALL compare the rendered `--help` of every
enumerated command against byte-exact snapshots at
`tests/help-snapshots/<command-path>.txt` (nested commands flattened with
`-`). Drift SHALL fail unless the differing snapshot file is updated in the
same commit — its path in `git diff --cached --name-only` or
`git show --name-only --format= HEAD` — AND the staged/HEAD content
byte-equals the rendered help (touching the file without updating content
still fails). No snapshot committed for an enumerated command SHALL fail
with the bootstrap hint `ddl e2e help-snapshot --write` then commit
`tests/help-snapshots/`; the probe SHALL never write snapshots during check
runs.

#### Scenario: drift without same-commit snapshot update fails

- **WHEN** rendered help differs from the committed snapshot and the
  snapshot path is neither staged nor in HEAD
- **THEN** the probe SHALL fail naming the drifted command

#### Scenario: drift with same-commit update passes

- **WHEN** rendered help differs from HEAD's snapshot but the staged snapshot
  content byte-equals the rendered help
- **THEN** the probe SHALL report `pass`

#### Scenario: missing snapshot fails with bootstrap hint

- **WHEN** a CLI repo has no `tests/help-snapshots/` at all
- **THEN** the probe SHALL fail with the `--write`-and-commit bootstrap hint
