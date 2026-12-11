# Proposal: add-e2e-probe-contract

Related beads: DDL-c0a9.6 (this ticket) · EGRP v0.3 G11/G12, grill Q8 · Consumers: DDL-c0a9.7/.8/.9/.10 (probe slices 1) and DDL-c0a9.16/.17/.18/.19 (slices 2)

## Why

Human-found bugs (~15% of escapes) are mostly real-use defects: broken
fresh-clone quickstarts (PARANOID-065), order- and full-suite-only failures
(bogart-83mz, DDL-01q), advertised-but-unimplemented CLI surface
(pretender-597, dont-182b, DDL-02a), scale and service-environment defects
(bajan-9pm, el-mundo). EGRP v0.3 moves this class into an agent-built `just e2e`
tier (G12): mandatory probes — fresh-clone + README quickstart, full suite in
random order, CLI surface contract (G11) — and declared probes (scale budget,
service environment), run at feature ship by the wai Arbiter and nightly on
main, with failures filed `found_by: e2e`.

No probe contract exists yet. Nothing defines the probe interface, the results
envelope the Arbiter consumes, or the `.ddl/config.toml` keys that declare
probes. Eight implementation tickets (DDL-c0a9.7–.10, .16–.19) build against
this contract, so it is fixed here first — this change is design-only, no
`src/` changes.

## What Changes

- **Probe kit lives in ddl** (`src/e2e/`, invoked as `ddl e2e run`) — probes
  are Rust and unit-tested by `cargo test` (the red gates in DDL-c0a9.7–.19
  are Rust tests). Each repo's `just e2e` recipe is a thin pass-through;
  ddl ships the probes, repos declare only what is repo-specific.
- **Probe interface** (D2): stable probe id, applicability rule per repo type,
  wall-clock budget, `ProbeResult` — one Rust trait, six built-in probes.
- **Mandatory-probe detection** (D3): per repo type — fresh-clone everywhere
  a README yields steps; random-order when a supported runner is detected;
  surface + help-snapshot in CLI repos; scale/service-env declared-only.
- **Results envelope** (D4): the genesis envelope (`envelope_version 0.1`),
  one entry per probe with `status: pass|fail|not-declared|skipped`,
  `duration_ms`, `detail`, and probe-specific evidence (`seed`, `runner`,
  per-step reports). `not-declared` is distinct from `pass` — an undeclared
  scale probe reports `not-declared`, never pass. No nulls inside `data`
  (envelope discipline, tests/envelope_contract.rs); optional fields are
  omitted, never null.
- **Exit-code policy** (D4): 0 no probe failed; 1 ≥1 probe failed; 2 harness
  error. `--strict` makes `not-declared` fail (Arbiter ship-close ≥L1).
- **`.ddl/config.toml` schema** (D5): an `[e2e]` section in `DdlConfig`
  (`src/dot_ddl/config.rs`) — `[[e2e.probes]]` declared-probe list tagged by
  `id` (`scale`: fixture + budget; `service-env`: systemd unit or container
  image), `[e2e.budgets]` overrides, `container_image` override. Presence of
  a declaration IS the declaration — no second opt-in list to drift.
- **Container discipline** (D6): fresh-clone runs in a container — podman
  first, docker fallback — baseline image `fedora:latest`; the clone
  materializes outside the developer checkout; the checkout is only read.
- **Seed recording** (D7): the random-order probe records seed, mechanism, and
  an exact reproduction command in the envelope and the per-run report;
  stable-Rust fallback is a seed-driven `--exact` permutation (libtest
  `--shuffle` is nightly-only — grounding note, DDL-c0a9.8).
- **Help snapshots** (D8): `tests/help-snapshots/<command-path>.txt`; drift
  fails unless the snapshot file is updated in the same commit (staged or
  HEAD) — and the updated content must match the rendered help.
- **Surface trace** (D9): `DDL_E2E_TRACE` argv trace armed for the suite run;
  every enumerated command/flag/format must appear in ≥1 trace line;
  `--help`/`--version` never count; a liveness canary fails a dead trace.

Out of scope: recipe wiring into `ddl init --gates` and the Arbiter gate
(EGRP phase-4 tickets), vitest/bun/julia runner support (DDL-c0a9.17), doctor
nudges for undeclared signals (DDL-c0a9.19), mutation testing (Q9 canaries).

## Capabilities

### New Capabilities
- `e2e-probes` — the probe interface, mandatory-probe detection per repo type,
  the results envelope and exit-code policy, the per-probe contracts (container,
  seed, snapshot, trace, declared scale/service-env), and the `just e2e` recipe
  contract.

### Modified Capabilities
- `dot-ddl` — `.ddl/config.toml` gains the `[e2e]` section (declared probes,
  budget overrides, container image) with config validation.
