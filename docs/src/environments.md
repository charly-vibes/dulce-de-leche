# Tool Environments

Every repository declares the managed tools it uses and their **exact**
versions in `.ddl/tools.toml`. The committed `.ddl/tools.lock` pins what
resolution produced, the shared tool store holds the verified artifacts, and
shims make local sessions, git hooks and CI execute the same bytes.

## The declaration

```toml
# .ddl/tools.toml
[tools]
ah = "0.13.0"
bajan = "0.1.0"
bd = "1.3.4"
ddl = "0.15.1"
wai = "2026.11.17"

[dev]
spk = { bin = "target/release/specodelic", build = "cargo build --release --quiet" }

[diverge]
wai = "pilot branch needs the newer workflow verbs"
```

Rules:

- **Exact versions only.** A declared version must be an exact release
  (`0.15.1`). Version ranges (`>=0.14`, `~0.14`, `1.*`) and `latest` are
  rejected with exit code 2: they pin nothing.
- **Keys are registry names** (`ddl`, `ah`, `bd`, …). Crate or package
  names (`dulce-de-leche`, `espectacular`, `wai-cli`) are accepted and
  normalized to the registry name; each rename is reported. A name no
  managed tool answers to exits 2 with a closest-match suggestion.
- **Repo-local rows are fine.** A repository that consumes a managed tool
  beyond the fleet pins adds it as another row (kaya and wild declare
  `specodelic = "0.16.0"` because their gates call `spk`; specodelic and
  sunshine declare `ah = "0.13.0"` for `ah check`).
- **`[dev]` overrides** (optional): inside the declaring repository the
  shim runs the declared incremental build and executes the built binary
  instead of the store — the tool-repository dogfood. Keys are invoked
  names (`[dev] spk`), overrides never reach the lock, and
  `DDL_DEV_SKIP_BUILD=1` skips the build when the binary exists.
- **`[diverge]` reasons** (optional): a tool locked away from the fleet
  pins must declare why, or `ddl doctor` warns. `ddl upgrade <tool>
  --latest --reason` records the entry; `ddl sync` removes it once the
  pins catch up; `ddl upgrade --fleet` skips declared divergences.

## The lock

`ddl sync` (plain) validates the declaration, resolves each entry to the
exact release and writes `.ddl/tools.lock` — commit it; it is the CI
source (§4 of the standardization doc). `ddl sync --locked` verifies the
committed lock still matches the declaration and refuses to write when
they drift (`run ddl sync to apply`) — that is the form CI uses. Because
of that refusal, a version bump is always **edit the declaration, run
plain `ddl sync`, commit both files**.

## The store and shims

Artifacts live in the shared store under the ddl home
(`~/.ddl/store/<tool>/<version>/<target>/`) with an `identity.json`
carrying the verified archive digest; cargo- and npm-channel installs
build with `--root`/`--prefix` into the same layout and are labeled
`Unverified-build` (an advisory, never a failure). `ddl install <tool>`
writes the store entry of the version the nearest environment declares
and links the shim; `ddl gc` reclaims entries no live environment
references. See [Commands](./commands.md) for the store mechanics.

Shims live in `~/.ddl/shims/`, lead `PATH`, and dispatch on argv[0]:

- **Registry-keyed locks, natural invocations.** A tool whose binary name
  differs from its registry name (specodelic ships `spk`) is linked under
  the invocation name, and resolution maps the invocation back to the
  registry-keyed lock and store.
- **The self row.** A lock may name `ddl` (the fleet pins include it).
  ddl's install guard refuses self store-writes, so the store never holds
  ddl; the running resolver serves the invocation (spec: environment
  commands always run on the resolver) with an advisory when the locked
  version differs.
- **npm launches in place.** npm-channel binds write a two-line stub that
  execs the package's own launcher inside `node_modules`, so ESM
  launchers' relative imports resolve. Re-running `ddl install <tool>`
  after upgrading ddl re-binds the entry.

## Install precedence

`ddl install <tool>` installs the version the **nearest environment
declares**, even when the tool is already on PATH with a manifest entry —
the declaration wins over a recorded install. Tools the nearest
environment does not declare keep the recorded-only fast path (`ddl
install --global` targets the global default environment).

## Fleet pins

The fleet pins are generated from dulce-de-leche's own
`.ddl/tools.toml` and published at
`https://charly-vibes.github.io/dulce-de-leche/fleet-pins.toml` on every
push that touches the declaration. A **pin flip** is: edit the pilot
declaration to the released version, run plain `ddl sync`, commit both
files, push — the pages republish and the fleet adopts with `ddl upgrade`
(`--fleet` for lockstep). Repos declare the pins as served; `ddl doctor`
compares the lock against the offline pins and warns on undeclared
divergence.

## CI conversion (§4)

The standard CI block (Standardization §4; live in every fleet repo since
the DDL-5f0m rollout):

```yaml
- name: Bootstrap ddl (pinned release, checksum-verified)
  run: |
    tmp=$(mktemp -d)
    cd "$tmp"
    # sha256sum -c checks the checksums.txt entry against the file
    # NAME, so download under the published names.
    curl -fsSLO https://github.com/charly-vibes/dulce-de-leche/releases/download/v0.15.1/ddl_0.15.1_linux_amd64.tar.gz
    curl -fsSLO https://github.com/charly-vibes/dulce-de-leche/releases/download/v0.15.1/checksums.txt
    grep 'linux_amd64' checksums.txt | sha256sum -c -
    tar -xzf ddl_0.15.1_linux_amd64.tar.gz
    rm -f "$HOME/.cargo/bin/ddl"   # rust-cache restores stale cargo-installed ddl that shadows the bootstrap
    sudo mv ddl /usr/local/bin/ddl

- name: Verify locked environment (§4, from .ddl/tools.lock)
  run: ddl sync --locked

- name: Provision the declared environment (store + shims)
  env:
    DDL_ALLOW_UNVERIFIED_RELEASE: "1"
  run: |
    for t in <declared tools except ddl>; do
      ddl install "$t"
    done
    echo "$HOME/.ddl/shims" >> "$GITHUB_PATH"
```

Notes:

- `ddl sync --locked` verifies; `ddl install` provisions. Both are
  required.
- `rm -f "$HOME/.cargo/bin/ddl"` matters on any runner with a Rust cache:
  a stale cargo-installed ddl otherwise shadows the bootstrapped one.
- `DDL_ALLOW_UNVERIFIED_RELEASE=1` is the documented DDL-yts escape for
  legacy releases that predate checksummed releases (bajan 0.1.0, kaya
  0.4.1, podras 0.3.0). Their store entries carry `Unverified-build`
  advisories until those tools cut verified releases.

## Legacy import

A repository that still pins tools in `versions.ddl.toml` is migrated
automatically: when `.ddl/tools.toml` does not exist, `ddl sync` writes it
from the legacy pins and reports the import. Verified entries in the legacy
`.ddl/lock.json` (the machine-local install record) merge in as the current
target's versions. Once the declaration exists, `versions.ddl.toml` is no
longer read — edit `.ddl/tools.toml` from then on. (Several fleet repos
keep a `versions.ddl.toml` on disk only because their standard-conformance
test requires the file to exist; the declaration is the source that is
read.)
