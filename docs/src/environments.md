# Tool Environments

Every repository declares the managed tools it uses and their **exact**
versions in `.ddl/tools.toml`. `ddl sync` reads the declaration, and later
slices install and lock the binaries so local sessions, git hooks and CI
execute the same verified bytes.

## The declaration

```toml
# .ddl/tools.toml
[tools]
ddl = "0.13.0"
ah = "0.12.3"
wai = "2026.11.17"
```

Rules:

- **Exact versions only.** A declared version must be an exact release
  (`0.13.0`). Version ranges (`>=0.13`, `~0.13`, `1.*`) and `latest` are
  rejected with exit code 2: they pin nothing.
- **Keys are registry names** (`ddl`, `ah`, `bd`, …). Crate or package
  names (`dulce-de-leche`, `espectacular`, `wai-cli`) are accepted and
  normalized to the registry name; each rename is reported. A name no
  managed tool answers to exits 2 with a closest-match suggestion.

## Legacy import

A repository that still pins tools in `versions.ddl.toml` is migrated
automatically: when `.ddl/tools.toml` does not exist, `ddl sync` writes it
from the legacy pins and reports the import. Verified entries in the legacy
`.ddl/lock.json` (the machine-local install record) merge in as the current
target's versions. Once the declaration exists, `versions.ddl.toml` is no
longer read — edit `.ddl/tools.toml` from then on.

## Resolution

`ddl sync` resolves each declared entry to that exact release. The shared
tool store, the committed `.ddl/tools.lock` and the shims that execute the
locked binaries are described in [Tool Store](./commands.md) and land in
subsequent slices of the `add-tool-environments` change.
