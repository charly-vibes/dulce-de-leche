# dot-ddl delta

## ADDED Requirements

### Requirement: e2e Probe Declarations

`.ddl/config.toml` SHALL support an `[e2e]` section in `DdlConfig` carrying:
`[[e2e.probes]]` — the declared-probe list, each entry tagged by `id`
(`scale` with `fixture_cmd`, `fixture_path`, `run_cmd`, `budget_secs`;
`service-env` with `runner` ("systemd" | "container") and exactly one of
`unit`/`image`, plus optional `probe_ids` defaulting to every other declared
probe); `[e2e.budgets]` — per-probe budget overrides in seconds keyed by
probe id; and `container_image` — the fresh-clone container image override
(default "fedora:latest"). Presence of a declaration SHALL be the
declaration: a declared-kind probe without an entry reports `not-declared`,
and no separate opt-in list SHALL exist to drift against the parameter
tables. Config validation SHALL warn on: unknown or duplicate probe ids, a
`service-env` entry with neither or both of `unit`/`image`, runner/unit
mismatches, `probe_ids` naming undeclared or unknown probes, and
`budget_secs` of 0.

#### Scenario: declared scale probe parses and runs

- **WHEN** `.ddl/config.toml` contains a `[[e2e.probes]]` entry with
  `id = "scale"`, a `fixture_cmd`, a `fixture_path`, a `run_cmd`, and a
  positive `budget_secs`
- **THEN** the config SHALL load and the scale probe SHALL execute
  `run_cmd` against the materialized fixture, reporting `pass` within
  `budget_secs` and `fail` with "budget exceeded" past it

#### Scenario: invalid service-env declaration warns

- **WHEN** a `service-env` entry sets `runner = "systemd"` without `unit`
- **THEN** config validation SHALL emit a warning naming the entry, and the
  service-env probe SHALL NOT be reported as `pass`

#### Scenario: absent e2e section keeps every declared probe not-declared

- **WHEN** `.ddl/config.toml` has no `[e2e]` section
- **THEN** the config SHALL load with defaults and both declared probes
  SHALL report `not-declared`
