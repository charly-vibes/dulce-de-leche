# Whisper knowledge workspace (managed by turu — regenerate with `turu sync`)

- Workspace root: `/var/home/sasha/.whisper`
- Repo key: `cv/charly-vibes/dulce-de-leche` · Branch slug: `main` · Worktree slot: `.git`
- Deterministic routing (resolve, never guess):
- global → `/var/home/sasha/.whisper/rules.md`
- repo → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/env.md`
- branch → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/branches/main/notes.md`
- worktree → `/var/home/sasha/.whisper/repos/cv/charly-vibes/dulce-de-leche/worktrees/.git/env.md`
  - append/resolve default: repo → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/env.md`, branch → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/branches/main/notes.md`
  - `--global` escape hatch: repo → `/var/home/sasha/.whisper/repos/cv/charly-vibes/dulce-de-leche/env.md`, branch → `/var/home/sasha/.whisper/repos/cv/charly-vibes/dulce-de-leche/branches/main/notes.md`
  - `--private` zone (never pushed): repo → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/private/env.md`, branch → `/var/home/sasha/para/areas/dev/gh/charly/dulce-de-leche/.whisper/private/branches/main/notes.md`
- Commands: `turu resolve <scope>` · `turu append <scope> [--global] --text ... [--topic k] [--supersedes id]` · `turu recall <scope> [--topic k] [--budget bytes]` · `turu distill <scope> --begin|--commit` · `turu bundle pack|unpack` · `turu status` · `turu doctor` · `turu feedback <kind>`
- JSON is stdout-only: never merge stderr into `--json` stdout (no `2>&1`); human/error lines go to stderr, so `turu x --json | python3 -c json.load` is safe
- --supersedes targets a live in-scope entry id (from `turu recall <scope> --json`); already-superseded or foreign ids error with the scope's live-id hints

---

<!-- ddl-guide-provenance
generator=ddl agents sync
tool=turu
source=captured
sha=2116d438eeea2d40926e1ecb91640363624fbf3006ee83de495135a12d68b556
-->
