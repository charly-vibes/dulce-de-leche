# Change: Fleet-standard gate with expiring acceptances

## Why

No repo passes `ddl doctor --strict` and nothing runs it: it mixes committed
gaps with machine-local state and cannot carry known debt, so arming it would
block every repo at once. The standard is therefore advisory in practice.

## What Changes

- Add `ddl gates standard`: runs the repo checks that committed content
  decides and compares them with acceptances in `.ddl/standard.toml`.
- `--adopt` enrolls a repo with its current gaps; `--fleet <dir>` reports
  every repo under a directory.
- An enrolled repo gets a managed pre-push entry.
- `ddl.repo.hooks-path` reports hooks declared in `lefthook.yml` that have no
  live shim.

## Impact

- Affected specs: `health`
- Not enrolled, nothing changes: the hook entry appears only where
  `.ddl/standard.toml` exists.
- Separate from `add-fleet-consistency-gates`, which compares artifacts
  across repos; this change judges one repo against the standard.
