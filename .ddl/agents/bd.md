## Beads Issue Tracker

This project uses **bd (beads)** for issue tracking. Run `bd prime` to see full workflow context and commands.

### Quick Reference

```bash
bd ready              # Find available work
bd show <id>          # View issue details
bd update <id> --claim  # Claim work
bd close <id>         # Complete work
```

### Rules

- Use `bd` for ALL task tracking — do NOT use TodoWrite, TaskCreate, or markdown TODO lists
- Run `bd prime` for detailed command reference and session close protocol
- Use `bd remember` for persistent knowledge — do NOT use MEMORY.md files

**Architecture in one line:** issues live in the live per-machine bd database; `.beads/issues.jsonl` (JSONL) is the committed export. bd runs embedded (in-process Dolt, `no-db: true`): there is no Dolt remote and no `bd dolt push/pull` sync. Git itself is the sync mechanism. See https://github.com/gastownhall/beads/blob/main/docs/SYNC_CONCEPTS.md for details and anti-patterns.

**Git hooks must be wired per clone:** run `just hooks` once per checkout. The hook shims ship committed in `.beads/hooks`, but `core.hooksPath` is repo-local git config — a copied or renamed `.git/config` can lose it, silently disabling every gate (see DDL-sl9 / CORR-001). Never wire hooks by hand-editing the shims; `bd hooks install --beads` (via the recipe) is the sanctioned mechanism and refuses to overwrite tracked shims it does not own.

## Session Completion

**When ending a work session**, you MUST complete ALL steps below. Work is NOT complete until `git push` succeeds.

**MANDATORY WORKFLOW:**

1. **File issues for remaining work** - Create issues for anything that needs follow-up
2. **Run quality gates** (if code changed) - Tests, linters, builds
3. **Update issue status** - Close finished work, update in-progress items
4. **PUSH TO REMOTE** - This is MANDATORY:
   ```bash
   git pull --rebase
   git push
   git status  # MUST show "up to date with origin"
   ```
5. **Clean up** - Clear stashes, prune remote branches
6. **Verify** - All changes committed AND pushed
7. **Hand off** - Provide context for next session

**CRITICAL RULES:**
- Work is NOT complete until `git push` succeeds
- NEVER stop before pushing - that leaves work stranded locally
- NEVER say "ready to push when you are" - YOU must push
- If push fails, resolve and retry until it succeeds

---

<!-- ddl-guide-provenance
generator=ddl agents sync
tool=bd
source=captured
sha=54396e7a486fefedd3fd7fc252aa5a2ed6de95553657521292b3791ad1a2ca42
-->
