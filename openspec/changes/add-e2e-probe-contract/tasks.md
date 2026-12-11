# Tasks: add-e2e-probe-contract

This change is design-only — the interface decisions D1–D9 are the tasks'
definition of done. The rows map each downstream ticket to the exact
interface elements it consumes; no code tasks belong to this change.

## 1. Contract ratification

- [x] 1.1 Fix D1–D9 in design.md with exact struct/enum shapes, TOML and
      envelope examples, and the rule-of-5 review pass; verify: every
      `Decision:` line answers one numbered decision from DDL-c0a9.6; every
      mandatory probe has ≥2 scenarios in `specs/e2e-probes/spec.md`
- [x] 1.2 Map downstream tickets to consumed interface elements (table
      below); verify: each ticket's red-gate name appears in its row

## 2. Downstream ticket → interface map

| Ticket | Consumes (from design.md) |
|---|---|
| DDL-c0a9.7 (fresh-clone extraction) | `Probe` trait, `ProbeId::FreshClone`, `Applicability` (D2); the empty-plan → `Skipped` rule (D3 row 1); step entries `{index, command, exit_code, duration_ms, output_tail}` in the envelope (D4) |
| DDL-c0a9.8 (random-order cargo+pytest) | `ProbeId::RandomOrder`; runner detection signals (D3 row 2); seed/mechanism/`seed_reproduction_cmd` envelope fields and the stable-cargo `exact-permutation` fallback (D7); shared suite-run handle in `RepoCtx` (review item 4) |
| DDL-c0a9.9 (surface coverage) | `ProbeId::Surface`; CLI-repo detection = Cargo.toml + clap + binary target (D3 row 3); `DDL_E2E_DUMP_SURFACE` dump schema and `DDL_E2E_TRACE` JSONL trace, help/version exclusion, trace-dead canary (D9) |
| DDL-c0a9.10 (scale probe + config) | `E2eConfig`/`DeclaredProbe::Scale` fields and validation rules (D5); `ProbeId::Scale`; runner-enforced `NotDeclared` for declared-class probes without a declaration (D2, D4) |
| DDL-c0a9.16 (fresh-clone container run) | podman→docker→fail resolution, `fedora:latest` baseline + `container_image` override, digest recording, clone-outside-the-checkout rule, `.ddl/e2e/runs/<run_id>/` layout (D6, D4); exit 2 on harness error (D4) |
| DDL-c0a9.17 (remaining runners) | runner-detection table extension slots (D3 row 2), mechanism extension list and the `Skipped`-when-no-mechanism rule (D7); `runner` field per result (D3/D4) |
| DDL-c0a9.18 (help snapshots) | snapshot path convention `tests/help-snapshots/<command-path>.txt`, same-commit-staged-update rule with content-based acceptance, missing-snapshot bootstrap hint, `help-snapshot --write` (D8) |
| DDL-c0a9.19 (service-env + nudges) | `DeclaredProbe::ServiceEnv` (runner/unit/image/`probe_ids`) and its validation rules (D5); `ddl e2e probes` dry-run as the nudge's data source (D1); doctor signal list = `*.service`/`*.timer` files + large data dirs (D3 declared-only rows) |

## 3. Later phases (not this change's tickets)

- `ddl init --gates` ships the recipe (D1) + `.ddl/e2e/` gitignore entry
  (`GITIGNORE_ENTRIES`) — EGRP phase-4 wiring tickets.
- wai Arbiter consumes `report.json` / `--report` output at ship-close
  (G12, phase 3→4); `--strict` flip decided there (open question 2).
