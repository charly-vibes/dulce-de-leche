//! Lefthook gates wiring: managed blocks, canonical template, hook idempotent wiring, gitignore tool-dir entries.

use crate::error::{DdlError, Result};

/// What a wiring step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Created,
    Updated,
    Unchanged,
}

/// lefthook marker lines, hook-specific so pre-commit and pre-push blocks
/// are independently detectable and repairable.
pub const MARKER_START_PREFIX: &str = "# ddl:managed:start (";
pub const MARKER_END_PREFIX: &str = "# ddl:managed:end (";

/// Tool data dirs that must be gitignored in the root `.gitignore` (the
/// `.ddl/` machine-local split is the ddl-owned `.ddl/.gitignore`, not
/// root entries).
pub const GITIGNORE_TOOL_DIR_ENTRIES: &[&str] = &[".testaruda/", ".pretender/"];

/// Repo-local negation of the global `.beads/` ignore (DDL-9kz.2): the
/// tracked export must be addable without `-f`, while the embedded DB dir
/// stays ignored. Repo-local .gitignore outranks the global excludesFile,
/// so `!.beads/` re-includes the directory and the later re-ignore keeps
/// the DB out. Lines appended as one managed block by
/// [`ensure_gitignore_tool_dirs`].
pub const GITIGNORE_BEADS_NEGATION: &[&str] = &["!.beads/", ".beads/embeddeddolt/"];

/// Managed pre-commit command block (4-space indent, inside `commands:`).
/// This is the default rendering — [`render_pre_commit_block`] reproduces it
/// from [`GateCommands::default`] and overlays `.ddl/config.toml` values.
/// NOTE: no leading `\`-continuation — Rust strips next-line indentation there.
///
/// The `ddl-pretender-gate` entry must scan the staged files (`--staged`); the
/// older `--diff-only` read the unstaged tree, which is empty once a commit
/// is staged, so the gate silently checked nothing (DDL-sl9).
pub const PRE_COMMIT_BLOCK: &str = "    # ddl:managed:start (pre-commit)
    ddl-ah-check:
      run: ah check
    ddl-pretender-gate:
      run: pretender check --staged --mode gate
    ddl-spk-lint:
      run: spk lint openspec/specs || test $? -eq 2
    ddl-close-evidence:
      run: |
        set -eu
        # The scan must see the POST-export index (DDL-c0a9.12): lefthook gives no
        # ordering guarantee under `parallel: true` (`priority` only orders when
        # `parallel: false` or `piped: true`), so the gate re-exports itself.
        if git ls-files --error-unmatch -- .beads/issues.jsonl >/dev/null 2>&1; then
          if command -v bd >/dev/null 2>&1; then
            if bd export -o .beads/issues.jsonl 2>/dev/null; then
              git add -f .beads/issues.jsonl 2>/dev/null || echo \"close-evidence: could not stage the refreshed export — gating the index as-is\" >&2
            else
              echo \"close-evidence: bd export failed — gating the staged export as-is\" >&2
            fi
          fi
        fi
        ddl gates close-evidence --staged
    ddl-gate-stamp:
      run: |
        set -eu
        d=\"$(git rev-parse --absolute-git-dir)/ddl\"
        mkdir -p \"$d\"
        head=\"$(git rev-parse --verify HEAD 2>/dev/null || echo none)\"
        printf '%s %s\\n' \"$(date -u +%s)\" \"$head\" > \"$d/gate-run\"
    # ddl:managed:end (pre-commit)";

/// Shipped default for the `ddl-ah-check` hook entry.
pub const DEFAULT_AH_CHECK: &str = "ah check";
/// Shipped default for the `ddl-pretender-gate` hook entry.
///
/// `--staged` (not `--diff-only`): a pre-commit hook runs after `git add`, so
/// the unstaged diff is empty by construction and `--diff-only` would scan
/// nothing and exit 0 — a silently disarmed gate (DDL-sl9). `--staged`
/// selects the staged path set but scans the **working-tree copy** of each
/// selected path: the staged blob itself is not scanned (index holds the
/// violating version, worktree the clean one — index-accurate scanning needs
/// `git show :path` support in pretender, DDL-api), and merge commits bypass
/// the gate entirely (git does not run pre-commit for `git merge`;
/// pre-merge-commit is not wired).
pub const DEFAULT_PRETENDER_GATE: &str = "pretender check --staged --mode gate";
/// Shipped default for the `ddl-spk-lint` hook entry.
pub const DEFAULT_SPK_LINT: &str = "spk lint openspec/specs || test $? -eq 2";
/// Shipped default for the `ddl-commit-citation` commit-msg hook entry
/// (DDL-c0a9.13). `{1}` is lefthook's interpolation of the commit-msg file
/// path git passes to the hook. Coexists with bd's `prepare-commit-msg`
/// hook (agent trailers): git runs the two events at different points of
/// the commit — prepare-commit-msg seeds the message before the editor,
/// commit-msg validates it after — so neither hook sees or blocks the other.
pub const DEFAULT_COMMIT_CITATION: &str = "ddl gates commit-citation {1}";

/// Shipped default for the `ddl-close-evidence` hook entry (DDL-c0a9.12).
///
/// Self-exporting by design: bd's pre-commit hook re-exports
/// `.beads/issues.jsonl`, but lefthook gives no execution-order guarantee
/// under `parallel: true` (its `priority` field only orders commands when
/// `parallel: false` or `piped: true` — lefthook docs), and ddl's own
/// lefthook.yml runs pre-commit with `parallel: true`. So the gate
/// refreshes the tracked export itself before scanning the staged index:
/// the scan (HEAD vs index) then always sees the post-export state,
/// whichever order lefthook picked. The refresh runs only when the export
/// is part of this commit's tree (`git ls-files` — tracked, or staged for
/// a first commit); a staged deletion removes the index entry, so the
/// guard implicitly respects it and never resurrects the file (bd
/// GH#3838). A failed `bd export` is an advisory note — the gate then
/// scans the export the commit actually carries, never silently passing
/// on a tool gap.
pub const DEFAULT_CLOSE_EVIDENCE: &str = r##"set -eu
# The scan must see the POST-export index (DDL-c0a9.12): lefthook gives no
# ordering guarantee under `parallel: true` (`priority` only orders when
# `parallel: false` or `piped: true`), so the gate re-exports itself.
if git ls-files --error-unmatch -- .beads/issues.jsonl >/dev/null 2>&1; then
  if command -v bd >/dev/null 2>&1; then
    if bd export -o .beads/issues.jsonl 2>/dev/null; then
      git add -f .beads/issues.jsonl 2>/dev/null || echo "close-evidence: could not stage the refreshed export — gating the index as-is" >&2
    else
      echo "close-evidence: bd export failed — gating the staged export as-is" >&2
    fi
  fi
fi
ddl gates close-evidence --staged
"##;

/// Shipped default for the `ddl-gate-stamp` pre-commit entry (DDL-12ar).
///
/// The marker is the evidence the post-commit guard verifies (see
/// [`DEFAULT_POST_COMMIT_GUARD`]): one line `<unix-ts> <pre-commit-HEAD>`
/// in `<git-dir>/ddl/gate-run`. `HEAD` at pre-commit time is exactly the
/// parent of the commit about to be created (or `none` for a root commit),
/// so the guard matches it against `HEAD@{1}` — the value HEAD held before
/// this commit's ref update — with no clock comparison at all (commit
/// timestamps have second granularity; consecutive scripted commits and
/// `--amend` would defeat any freshness check). `--absolute-git-dir`
/// resolves the real git dir (worktrees included), so each worktree
/// verifies its own HEAD. Runs last in the managed block: under
/// lefthook's default sequential mode a failed gate aborts before the
/// stamp, so the marker only exists when the gates passed (a `parallel:
/// true` repo races its commands — a failed gate alongside a written
/// marker leaves a stale marker that self-heals on the next chained
/// commit). Fail-closed: an unwritable marker fails the hook, so the
/// chain never reports a run it could not record.
pub const DEFAULT_GATE_STAMP: &str = r##"set -eu
d="$(git rev-parse --absolute-git-dir)/ddl"
mkdir -p "$d"
head="$(git rev-parse --verify HEAD 2>/dev/null || echo none)"
printf '%s %s\n' "$(date -u +%s)" "$head" > "$d/gate-run"
"##;

/// Shipped default for the `ddl-gate-guard` post-commit entry (DDL-12ar):
/// verifies the pre-commit marker matches the commit that just landed.
///
/// Match rule: the marker's HEAD must equal `HEAD@{1}` (what HEAD held
/// before this commit's ref update — the parent for a normal commit, the
/// amended commit for `--amend`). On absence or mismatch it prints a LOUD
/// stderr warning naming the failure mode and appends one line to
/// `<git-dir>/ddl/gate-warn.log` (surfaced by `ddl doctor`'s
/// `ddl.repo.gate-guard` check). Post-commit can never undo the commit, so
/// the guard is a non-fatal advisory: it always exits 0 (a nonzero
/// post-commit exit would make the already-landed commit look failed to
/// scripts). Merge commits override the message with the known git bypass
/// (git never runs pre-commit for merges). Fail-open where verification is
/// impossible: no reflog (`HEAD@{1}` unresolvable on a non-root commit)
/// stays silent rather than warn on every commit of a reflog-disabled
/// repo. Root commits pass when the marker records `none` (HEAD unborn at
/// pre-commit) and HEAD has no parent.
pub const DEFAULT_POST_COMMIT_GUARD: &str = r##"set -u
gd="$(git rev-parse --absolute-git-dir 2>/dev/null)" || exit 0
marker="$gd/ddl/gate-run"
log="$gd/ddl/gate-warn.log"
head="$(git rev-parse HEAD 2>/dev/null)" || head="?"
prev="$(git rev-parse --verify --quiet 'HEAD@{1}' 2>/dev/null)" || prev=""
ts=""; mhead=""
if [ -f "$marker" ]; then
  read -r ts mhead < "$marker" 2>/dev/null || true
fi
mode=""
if [ ! -f "$marker" ]; then
  mode="gate marker ABSENT — the pre-commit chain did not run for this commit"
elif [ "$mhead" = "$prev" ] || { [ "$mhead" = "none" ] && [ "$(git rev-list --count HEAD 2>/dev/null || echo 0)" = "1" ]; }; then
  exit 0
elif [ "$mhead" = "none" ]; then
  mode="gate marker STALE — records no HEAD, but HEAD already has parents"
elif [ -z "$prev" ]; then
  exit 0
else
  mode="gate marker STALE — written for $mhead, but this commit's pre-commit HEAD was $prev"
fi
if git rev-parse --verify --quiet 'HEAD^2' >/dev/null 2>&1; then
  mode="MERGE commit — git never runs pre-commit for merges (known bypass)"
fi
{
  echo "ddl-gate-guard: GATE-FREE COMMIT — $mode."
  echo "  Commit $head landed without the pre-commit gate chain running"
  echo "  (silent lefthook skip, stale core.hooksPath, missing hook shim,"
  echo "  LEFTHOOK=0, --no-verify, or a merge). Post-commit cannot undo the"
  echo "  commit — advisory only: re-run the gates (or \`ddl doctor\`) and"
  echo "  amend, or land a follow-up commit."
  echo "  Logged to $log (surfaced by \`ddl doctor\`)."
} >&2
mkdir -p "$gd/ddl" 2>/dev/null || true
printf '%s ddl-gate-guard: %s (head=%s marker_ts=%s marker_head=%s)\n' \
  "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$mode" "$head" "$ts" "$mhead" >>"$log" 2>/dev/null || true
exit 0
"##;

/// The brief-drift ordering sentence, shared with `ddl status --refresh`
/// (task 1.5). The emitted gate script embeds this constant so the gate
/// message and the refresh flow can never drift apart (design D4: one
/// source of truth for the ordering).
use crate::repo_status::STATUS_ORDERING_MESSAGE;

/// The emitted `ddl-brief-drift` pre-commit gate command (DDL-4jvz task
/// 3.1, design D6). Self-contained shell — ddl owns no external script
/// file — rendered as a YAML block scalar under `run: |`.
///
/// Semantics ("renders must be determined modulo content"): regenerate the
/// render pair into a temp dir at the committed render's own `as_of`
/// (`podras brief --write --as-of --out-dir` — verified against podras's
/// CLI; it never touches the working tree), normalize the volatile
/// envelope fields (`generated_at`, `as_of`, `cli_version`, per-source
/// `observed_at`) and the HEAD-churn sections (`## Recent`,
/// `orphan_commits`, `head_sha` — they describe the current HEAD and churn
/// on every commit; found 2026-11-25 in the dulce fork this replaces), then
/// diff. On drift the failure names the committed envelope's producing
/// podras version (`cli_version`, so a version bump is distinguishable
/// from real drift) and states the ordering. `PODRAS_BIN` overrides the
/// binary; a missing podras is an advisory skip, not a pass.
pub const DEFAULT_BRIEF_DRIFT: &str = r##"set -eu
root=$(git rev-parse --show-toplevel 2>/dev/null) || { echo "brief-drift: not inside a git repository" >&2; exit 2; }
cd "$root"
md=BRIEF.md
json=BRIEF.json
tracked() { git ls-files --error-unmatch -- "$1" >/dev/null 2>&1; }
if ! tracked "$md" && ! tracked "$json"; then
  # No render, no gate (DDL-4jvz): beads-only repos are covered by the
  # export-drift guard instead.
  exit 0
fi
if ! tracked "$md" || ! tracked "$json"; then
  echo "brief-drift: incomplete committed renders: $md and $json must exist together" >&2
  exit 1
fi
command -v jq >/dev/null 2>&1 || { echo "brief-drift: jq is required to normalize renders" >&2; exit 2; }
podras_bin=${PODRAS_BIN:-podras}
command -v "$podras_bin" >/dev/null 2>&1 || {
  echo "brief-drift: podras not found (set PODRAS_BIN) — render gate skipped, not passed" >&2
  exit 0
}
as_of=$(jq -r '(.data.as_of // (.data.generated_at | .[0:10])) // empty' "$json" 2>/dev/null) || as_of=
as_of=${as_of:-$(date -u +%F)}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/ddl-brief-drift.XXXXXX")
trap 'rm -rf "$tmp"' EXIT
tree_before=$(git status --porcelain)
"$podras_bin" brief --write --as-of "$as_of" --out-dir "$tmp" >/dev/null 2>&1 || {
  echo "brief-drift: podras brief --write failed for as-of $as_of — run it manually to see the error" >&2
  exit 1
}
for f in "$md" "$json"; do
  [ -e "$tmp/$f" ] || { echo "brief-drift: regeneration produced no $f" >&2; exit 1; }
done
normalize_json() {
  jq 'del(.generated_at, .cli_version, .data.generated_at, .data.as_of, .data.cli_version, .data.source_hash, .data.warnings, .meta.author)
      | del(.data.curation.updated_at)
      | del(.data.recent)
      | del(.data.head_sha)
      | (.data.sources[]? |= del(.observed_at, .staleness, .detail))
      | (.data.health.signals = ((.data.health.signals // []) | map(select(.kind != "orphan_commits"))))
      | (.data.health.reason = ((.data.health.reason // "") | sub("orphan_commits:.*"; "orphan_commits: <head-churn omitted>")))' "$1"
}
normalize_markdown() {
  awk '
      /^## Sources & freshness/ { exit }
      /^## Recent$/ { skip = 1; next }
      /^## / { skip = 0 }
      skip { next }
      /orphan[-_ ]?commits/ { next }
      { print }
  ' "$1"
}
drift=0
for artifact in "$md" "$json"; do
  if [ "$artifact" = "$json" ]; then norm=normalize_json; else norm=normalize_markdown; fi
  "$norm" "$artifact" >"$tmp/$artifact.committed.norm"
  "$norm" "$tmp/$artifact" >"$tmp/$artifact.fresh.norm"
  diff -u --label "$artifact (committed)" --label "$artifact (regenerated)" "$tmp/$artifact.committed.norm" "$tmp/$artifact.fresh.norm" >"$tmp/$artifact.diff" || drift=$((drift + 1))
done
tree_after=$(git status --porcelain)
if [ "$tree_before" != "$tree_after" ]; then
  echo "brief-drift: the gate changed the working tree; it must never write the repository" >&2
  exit 1
fi
if [ "$drift" -gt 0 ]; then
  for artifact in "$md" "$json"; do
    if [ -s "$tmp/$artifact.diff" ]; then
      echo "brief-drift: $artifact drifted from a fresh render at $as_of" >&2
      cat "$tmp/$artifact.diff" >&2
    fi
  done
  cli_version=$(jq -r '.cli_version // .data.cli_version // empty' "$json" 2>/dev/null) || cli_version=
  if [ -n "$cli_version" ]; then
    echo "brief-drift: committed render was produced by podras $cli_version; re-running the ordering regenerates it with the installed podras, so a version bump alone is self-healing, not real drift" >&2
  fi
  # Spliced by render_brief_drift_command: the shared ordering sentence,
  # shell-single-quoted so its backticks are never command substitution.
  printf 'brief-drift: %s\n' $STATUS_ORDERING_MESSAGE >&2
  exit 1
fi
echo "brief-drift: $md and $json match a fresh render at $as_of"
"##;

/// Inline the shared ordering sentence into the gate script: the script is
/// a static string, so the sentence is spliced at render time by
/// [`GateCommands::for_repo`] when arming. The splice is shell-single-
/// quoted so backticks in the sentence are never command substitution at
/// gate runtime. The rendered command must never be built from
/// [`DEFAULT_BRIEF_DRIFT`] directly.
pub(crate) fn render_brief_drift_command() -> String {
    let quoted = format!("'{}'", STATUS_ORDERING_MESSAGE.replace('\'', r"'\''"));
    DEFAULT_BRIEF_DRIFT.replace("$STATUS_ORDERING_MESSAGE", &quoted)
}

/// Gate command lines rendered into the managed pre-commit block (DDL-1bz).
///
/// Built from [`crate::dot_ddl::GatesConfig`]; an empty string omits that
/// command id from the rendered block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateCommands {
    pub ah_check: String,
    pub pretender_gate: String,
    pub spk_lint: String,
    /// Brief-render drift gate command (`ddl-brief-drift` pre-commit
    /// entry, DDL-4jvz). Empty string omits the entry — the default, since
    /// arming is content-based: [`GateCommands::for_repo`] sets it only
    /// when the repo has a committed podras brief render.
    pub brief_drift: String,
    /// Help-snapshot drift gate command (`ddl-help-snapshot` pre-commit
    /// entry, DDL-c0a9.18). Empty string omits the entry — the shipped
    /// default: opt-in via `.ddl/config.toml`
    /// `gates.help_snapshot = "ddl gates help-snapshot"` (see
    /// [`crate::gates::DEFAULT_HELP_SNAPSHOT`]), because the gate only
    /// makes sense where `docs/snapshots/ddl-help.txt` is committed.
    pub help_snapshot: String,
    /// Close-evidence gate command (`ddl-close-evidence` pre-commit entry,
    /// DDL-c0a9.12). Self-contained script: re-exports the tracked beads
    /// export before scanning the staged index, so the gate sees the
    /// post-export state under any lefthook execution order (see
    /// [`DEFAULT_CLOSE_EVIDENCE`]). Empty string omits the entry — what a
    /// `gates.close_evidence = ""` config opt-out resolves to.
    pub close_evidence: String,
    /// Commit-msg citation gate command (`ddl-commit-citation` entry,
    /// DDL-c0a9.13). Empty string omits the entry.
    pub commit_citation: String,
    /// Fleet-standard gate command (`ddl-standard` pre-push entry,
    /// DDL-khio). [`GateCommands::for_repo`] sets it where
    /// `.ddl/standard.toml` is committed. No config key: the way out is an
    /// acceptance with a date, not a switch.
    pub standard: String,
}

impl Default for GateCommands {
    fn default() -> Self {
        Self {
            ah_check: DEFAULT_AH_CHECK.to_string(),
            pretender_gate: DEFAULT_PRETENDER_GATE.to_string(),
            spk_lint: DEFAULT_SPK_LINT.to_string(),
            brief_drift: String::new(),
            help_snapshot: String::new(),
            close_evidence: DEFAULT_CLOSE_EVIDENCE.to_string(),
            commit_citation: DEFAULT_COMMIT_CITATION.to_string(),
            standard: String::new(),
        }
    }
}

impl GateCommands {
    /// Resolve the effective commands from config overrides: `None` keeps
    /// the shipped default, `Some("")` disables that entry. The brief-drift
    /// gate has no shipped default here — arming is content-based and
    /// happens in [`GateCommands::for_repo`], which has the repo root.
    pub fn from_config(config: &crate::dot_ddl::GatesConfig) -> Self {
        let pick = |value: &Option<String>, default: &str| match value {
            Some(v) => v.clone(),
            None => default.to_string(),
        };
        Self {
            ah_check: pick(&config.ah_check, DEFAULT_AH_CHECK),
            pretender_gate: pick(&config.pretender_gate, DEFAULT_PRETENDER_GATE),
            spk_lint: pick(&config.spk_lint, DEFAULT_SPK_LINT),
            brief_drift: pick(&config.brief_drift, ""),
            help_snapshot: pick(&config.help_snapshot, ""),
            close_evidence: pick(&config.close_evidence, DEFAULT_CLOSE_EVIDENCE),
            commit_citation: pick(&config.commit_citation, DEFAULT_COMMIT_CITATION),
            standard: String::new(),
        }
    }

    /// Load `.ddl/config.toml` under `repo_root`; missing or unreadable
    /// config falls back to the defaults.
    pub fn for_repo(repo_root: &std::path::Path) -> Self {
        use genesis::config::ConfigFile;
        let config = crate::dot_ddl::DdlConfig::read(&repo_root.join(".ddl")).unwrap_or_default();
        let mut commands = Self::from_config(&config.gates);
        if config.gates.brief_drift.is_none() {
            // Auto-arming is content-based, never timestamp-based
            // (DDL-4jvz "no render, no gate"): the gate exists only where
            // a render is committed; beads-only repos keep the
            // export-drift guard instead.
            commands.brief_drift = if Self::brief_render_tracked(repo_root) {
                render_brief_drift_command()
            } else {
                String::new()
            };
        }
        if config.gates.close_evidence.is_none() && crate::bd_relocated(repo_root) {
            // The shipped script names the legacy store; once bd state is
            // under .ddl/beads/ both the path and bd's own lookup move.
            commands.close_evidence = DEFAULT_CLOSE_EVIDENCE
                .replace(super::ISSUES_JSONL, super::RELOCATED_ISSUES_JSONL)
                .replace("if bd export", "if BEADS_DIR=\"$PWD/.ddl/beads\" bd export");
        }
        if repo_root.join(super::STANDARD_FILE).is_file() {
            commands.standard = super::DEFAULT_STANDARD.to_string();
        }
        commands
    }

    /// Content-based gate-arming test (DDL-4jvz): a podras brief render is
    /// committed — BRIEF.md or BRIEF.json is git-tracked. Never
    /// timestamp-based, so a repo whose render was merely touched but not
    /// committed never arms or disarms the gate.
    pub fn brief_render_tracked(repo_root: &std::path::Path) -> bool {
        let candidates = ["BRIEF.md", "BRIEF.json"];
        let tracked: Vec<String> =
            genesis::git::tracked_paths(repo_root, &candidates).unwrap_or_default();
        candidates.iter().any(|c| {
            tracked
                .iter()
                .any(|t| std::path::Path::new(t.as_str()) == std::path::Path::new(c))
        })
    }
}

/// Render one entry's `run:` value under its key: an inline scalar for a
/// single-line command, a YAML block scalar for a multi-line command so
/// ddl owns no external script file. The scalar body must be stable — no
/// blank lines (a blank line would render as bare indentation).
fn render_entry_run(lines: &mut Vec<String>, run: &str) {
    if run.lines().nth(1).is_none() {
        lines.push(format!("      run: {run}"));
        return;
    }
    lines.push("      run: |".to_string());
    for l in run.lines() {
        if l.is_empty() {
            lines.push(String::new());
        } else {
            lines.push(format!("        {l}"));
        }
    }
}

/// Render the managed pre-commit block for `commands`, in the canonical
/// shape (4-space indent, marker pair, one entry per non-empty command).
/// A single-line command renders as an inline scalar; a multi-line command
/// (close-evidence, armed brief-drift) renders as a YAML block scalar.
pub fn render_pre_commit_block(commands: &GateCommands) -> String {
    let mut lines = vec![format!("    {MARKER_START_PREFIX}pre-commit)")];
    let entry = |lines: &mut Vec<String>, id: &str, run: &str| {
        let run = run.trim();
        if run.is_empty() {
            return;
        }
        lines.push(format!("    {id}:"));
        render_entry_run(lines, run);
    };
    entry(&mut lines, "ddl-ah-check", &commands.ah_check);
    entry(&mut lines, "ddl-pretender-gate", &commands.pretender_gate);
    entry(&mut lines, "ddl-spk-lint", &commands.spk_lint);
    // Close-evidence gate (DDL-c0a9.12): always armed by default; the
    // command re-exports the tracked beads export itself (see
    // DEFAULT_CLOSE_EVIDENCE), so it needs no ordering guarantee against
    // the `bd` entry even under `parallel: true`.
    entry(&mut lines, "ddl-close-evidence", &commands.close_evidence);
    // Brief-drift gate (DDL-4jvz): armed only when a brief render is
    // committed.
    entry(&mut lines, "ddl-brief-drift", &commands.brief_drift);
    // Help-snapshot drift gate (DDL-c0a9.18): opt-in via
    // .ddl/config.toml gates.help_snapshot; the empty default omits it.
    entry(&mut lines, "ddl-help-snapshot", &commands.help_snapshot);
    // Gate-guard stamp (DDL-12ar): always armed, LAST in the block, and
    // not a GateCommands field — the marker is the guard's evidence, not a
    // repo-selectable gate, so no config value can disarm it.
    entry(&mut lines, "ddl-gate-stamp", DEFAULT_GATE_STAMP);
    lines.push(format!("    {MARKER_END_PREFIX}pre-commit)"));
    lines.join("\n")
}

/// Managed post-commit command block (default rendering, matching
/// [`render_post_commit_block`]): the `ddl-gate-guard` entry verifying the
/// pre-commit stamp against the commit that just landed (DDL-12ar).
pub const POST_COMMIT_BLOCK: &str = r#"    # ddl:managed:start (post-commit)
    ddl-gate-guard:
      run: |
        set -u
        gd="$(git rev-parse --absolute-git-dir 2>/dev/null)" || exit 0
        marker="$gd/ddl/gate-run"
        log="$gd/ddl/gate-warn.log"
        head="$(git rev-parse HEAD 2>/dev/null)" || head="?"
        prev="$(git rev-parse --verify --quiet 'HEAD@{1}' 2>/dev/null)" || prev=""
        ts=""; mhead=""
        if [ -f "$marker" ]; then
          read -r ts mhead < "$marker" 2>/dev/null || true
        fi
        mode=""
        if [ ! -f "$marker" ]; then
          mode="gate marker ABSENT — the pre-commit chain did not run for this commit"
        elif [ "$mhead" = "$prev" ] || { [ "$mhead" = "none" ] && [ "$(git rev-list --count HEAD 2>/dev/null || echo 0)" = "1" ]; }; then
          exit 0
        elif [ "$mhead" = "none" ]; then
          mode="gate marker STALE — records no HEAD, but HEAD already has parents"
        elif [ -z "$prev" ]; then
          exit 0
        else
          mode="gate marker STALE — written for $mhead, but this commit's pre-commit HEAD was $prev"
        fi
        if git rev-parse --verify --quiet 'HEAD^2' >/dev/null 2>&1; then
          mode="MERGE commit — git never runs pre-commit for merges (known bypass)"
        fi
        {
          echo "ddl-gate-guard: GATE-FREE COMMIT — $mode."
          echo "  Commit $head landed without the pre-commit gate chain running"
          echo "  (silent lefthook skip, stale core.hooksPath, missing hook shim,"
          echo "  LEFTHOOK=0, --no-verify, or a merge). Post-commit cannot undo the"
          echo "  commit — advisory only: re-run the gates (or \`ddl doctor\`) and"
          echo "  amend, or land a follow-up commit."
          echo "  Logged to $log (surfaced by \`ddl doctor\`)."
        } >&2
        mkdir -p "$gd/ddl" 2>/dev/null || true
        printf '%s ddl-gate-guard: %s (head=%s marker_ts=%s marker_head=%s)\n' \
          "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$mode" "$head" "$ts" "$mhead" >>"$log" 2>/dev/null || true
        exit 0
    # ddl:managed:end (post-commit)"#;

/// Render the managed post-commit block (DDL-12ar): the `ddl-gate-guard`
/// entry compares the pre-commit stamp against the new HEAD. Not
/// config-gated — the guard is ddl-owned infrastructure, not a
/// repo-selectable gate.
pub fn render_post_commit_block() -> String {
    let mut lines = vec![format!("    {MARKER_START_PREFIX}post-commit)")];
    lines.push("    ddl-gate-guard:".to_string());
    render_entry_run(&mut lines, DEFAULT_POST_COMMIT_GUARD);
    lines.push(format!("    {MARKER_END_PREFIX}post-commit)"));
    lines.join("\n")
}

/// Managed pre-push command block (default rendering, matching
/// [`render_pre_push_block`] for the default gate commands).
pub const PRE_PUSH_BLOCK: &str = "    # ddl:managed:start (pre-push)
    ddl-ah-check:
      run: ah check
    # ddl:managed:end (pre-push)";

/// Render the managed pre-push block for `commands`. The pre-push gate runs
/// the same `ah_check` command as pre-commit (repos with a ratchet wrapper
/// must gate pushes on it too); an empty value omits the entry.
pub fn render_pre_push_block(commands: &GateCommands) -> String {
    let mut lines = vec![format!("    {MARKER_START_PREFIX}pre-push)")];
    if !commands.ah_check.is_empty() {
        lines.push("    ddl-ah-check:".to_string());
        lines.push(format!("      run: {}", commands.ah_check));
    }
    if !commands.standard.is_empty() {
        lines.push("    ddl-standard:".to_string());
        lines.push(format!("      run: {}", commands.standard));
    }
    lines.push(format!("    {MARKER_END_PREFIX}pre-push)"));
    lines.join("\n")
}

/// Managed commit-msg command block (default rendering, matching
/// [`render_commit_msg_block`] for the default gate commands).
pub const COMMIT_MSG_BLOCK: &str = "    # ddl:managed:start (commit-msg)
    ddl-commit-citation:
      run: ddl gates commit-citation {1}
    # ddl:managed:end (commit-msg)";

/// Render the managed commit-msg block for `commands` (DDL-c0a9.13): the
/// citation gate runs on every commit message; an empty value omits the
/// entry. Coexists with bd's `prepare-commit-msg` hook (agent trailers):
/// different git hook events, no conflict.
pub fn render_commit_msg_block(commands: &GateCommands) -> String {
    let mut lines = vec![format!("    {MARKER_START_PREFIX}commit-msg)")];
    if !commands.commit_citation.is_empty() {
        lines.push("    ddl-commit-citation:".to_string());
        // Interpolated as a value, never a format string: the command
        // carries lefthook's literal `{1}` placeholder.
        lines.push(format!("      run: {}", commands.commit_citation));
    }
    lines.push(format!("    {MARKER_END_PREFIX}commit-msg)"));
    lines.join("\n")
}

/// The canonical lefthook.yml template written when a repo has none
/// (DDL-fw7): managed gate blocks plus the beads hook chaining the
/// ddl.repo.bd-hooks doctor check demands — a fresh `ddl init -y --gates`
/// must leave `ddl doctor` clean with no second manual pass.
/// `{pre_commit}` / `{pre_push}` / `{commit_msg}` interpolate the managed blocks.
///
/// Ordering (DDL-c0a9.12): lefthook's `priority` field only orders
/// commands when `parallel: false` or `piped: true` (lefthook docs) —
/// under `parallel: true` every command races. The managed block sits
/// after the `bd` entry, so the default sequential mode runs the gates
/// after bd's pre-commit export; `ddl-close-evidence` additionally
/// re-exports `.beads/issues.jsonl` itself before scanning, so a default
/// close is caught under any execution order.
/// `{pre_commit}` / `{pre_push}` / `{commit_msg}` interpolate the managed blocks.
///
/// Ordering (DDL-c0a9.12): lefthook's `priority` field only orders
/// commands when `parallel: false` or `piped: true` (lefthook docs) —
/// under `parallel: true` every command races. The managed block sits
/// after the `bd` entry, so the default sequential mode runs the gates
/// after bd's pre-commit export; `ddl-close-evidence` additionally
/// re-exports `.beads/issues.jsonl` itself before scanning, so a default
/// close is caught under any execution order.
pub const CANONICAL_LEFTHOOK_TEMPLATE: &str = "# lefthook.yml — ddl-managed gates (created by `ddl init --gates`)\n# Managed blocks: markers `# ddl:managed:start/end (hook)` — edit around them.\n#\n# Ordering: lefthook's `priority` field only orders commands when\n# `parallel: false` or `piped: true` (lefthook docs) — under `parallel: true`\n# every command races. This block sits after the `bd` entry, so the default\n# sequential mode runs the gates after bd's pre-commit export;\n# `ddl-close-evidence` additionally re-exports .beads/issues.jsonl itself\n# before scanning, so a default close is caught under any execution order.\n# Optional gate (opt-in, DDL-c0a9.18): help-snapshot drift — set\n# `gates.help_snapshot = \"ddl gates help-snapshot\"` in .ddl/config.toml\n# and re-run `ddl init --gates` (requires docs/snapshots/ddl-help.txt).\n\npre-commit:\n  commands:\n    bd:\n      run: bd hooks run pre-commit\n{pre_commit}\n\npre-push:\n  commands:\n    bd:\n      run: bd hooks run pre-push\n{pre_push}\n\ncommit-msg:\n  commands:\n{commit_msg}\n\npost-commit:\n  commands:\n{post_commit}\n";
/// Ensure lefthook gates exist in `content` (None = file missing).
/// Returns the new content and what changed.
///
/// Rules:
/// - missing file → create with all managed blocks (Created)
/// - managed block absent → insert inside `commands:` of the hook section
///   (adding `commands:` if the hook exists without one) (Updated)
/// - managed block present inside `commands:` → no-op (Unchanged) when its
///   text matches `commands`; stale text is re-rendered (Updated)
/// - managed block present but OUTSIDE `commands:` (mangle class) →
///   remove the stray block and re-insert inside `commands:` (Updated)
pub fn ensure_lefthook_gates(
    content: Option<&str>,
    commands: &GateCommands,
) -> Result<(String, Change)> {
    let pre_commit = render_pre_commit_block(commands);
    let pre_push = render_pre_push_block(commands);
    let commit_msg = render_commit_msg_block(commands);
    let post_commit = render_post_commit_block();
    let hooks: &[(&str, &str)] = &[
        ("pre-commit", pre_commit.as_str()),
        ("pre-push", pre_push.as_str()),
        ("commit-msg", commit_msg.as_str()),
        ("post-commit", post_commit.as_str()),
    ];

    let mut lines: Vec<String> = match content {
        // format! needs a literal first argument — the template is a
        // public const, so interpolate with targeted replaces instead.
        None => CANONICAL_LEFTHOOK_TEMPLATE
            .replace("{pre_commit}", &pre_commit)
            .replace("{pre_push}", &pre_push)
            .replace("{commit_msg}", &commit_msg)
            .replace("{post_commit}", &post_commit)
            .lines()
            .map(|l| l.to_string())
            .collect(),
        Some(text) => text.lines().map(|l| l.to_string()).collect(),
    };
    let created = content.is_none();
    let mut changed = created;

    for (hook, block) in hooks {
        changed |= wire_hook(&mut lines, hook, block)?;
    }

    let mut out = lines.join("\n");
    out.push('\n');
    Ok((
        out,
        if created {
            Change::Created
        } else if changed {
            Change::Updated
        } else {
            Change::Unchanged
        },
    ))
}

/// Wire one hook's managed block. Returns true if the content changed.
fn wire_hook(lines: &mut Vec<String>, hook: &str, block: &str) -> Result<bool> {
    let start_marker = format!("{MARKER_START_PREFIX}{hook})");
    let end_marker = format!("{MARKER_END_PREFIX}{hook})");

    // Locate the top-level hook section, if any.
    let hook_line = format!("{hook}:");
    let hook_pos = lines.iter().position(|l| l.trim_end() == hook_line);

    let Some(h) = hook_pos else {
        // No hook section — append one with commands: + managed block.
        if lines.iter().any(|l| l.contains(&start_marker)) {
            return Err(DdlError::Other(format!(
                "lefthook.yml has a managed block for '{hook}' but no '{hook}:' section — manual fix required"
            )));
        }
        lines.push(String::new());
        lines.push(hook_line);
        lines.push("  commands:".to_string());
        for l in block.lines() {
            lines.push(l.to_string());
        }
        return Ok(true);
    };

    // Section spans until the next top-level key (or EOF).
    let end = lines[h + 1..]
        .iter()
        .position(|l| !l.trim().is_empty() && !l.starts_with([' ', '#']) && l.contains(':'))
        .map_or(lines.len(), |off| h + 1 + off);

    let section = &lines[h..end];
    let marker_start = section
        .iter()
        .position(|l| l.contains(&start_marker))
        .map(|i| h + i);
    let marker_end = section
        .iter()
        .position(|l| l.contains(&end_marker))
        .map(|i| h + i);

    // Managed block already present *inside* commands:? → compare text.
    // `commands:` must appear in the section before the marker start.
    if let (Some(s), Some(e)) = (marker_start, marker_end) {
        if e < s {
            return Err(DdlError::Other(format!(
                "lefthook.yml managed block for '{hook}' has its end marker before its start marker — manual fix required"
            )));
        }
        let commands_before = section
            .iter()
            .take(s - h)
            .any(|l| l.trim_end() == "  commands:");
        if commands_before {
            // DDL-1bz: a stale span (old command text, hand-edited line) is
            // drift, not a no-op — re-render it from the effective config.
            if lines[s..=e].join("\n").trim_end() == block.trim_end() {
                return Ok(false);
            }
            let block_lines: Vec<String> = block.lines().map(|l| l.to_string()).collect();
            lines.splice(s..=e, block_lines);
            return Ok(true);
        }
        // Mangle class: markers glued outside `commands:` — remove the stray
        // block and re-insert properly. Malformed markers (no end) are an error.
        lines.drain(s..=e);
    } else if marker_start.is_some() ^ marker_end.is_some() {
        return Err(DdlError::Other(format!(
            "lefthook.yml managed block for '{hook}' has mismatched start/end markers — manual fix required"
        )));
    }

    // Re-locate section (drain may have shifted indices) and insert.
    let end = lines[h + 1..]
        .iter()
        .position(|l| !l.trim().is_empty() && !l.starts_with([' ', '#']) && l.contains(':'))
        .map_or(lines.len(), |off| h + 1 + off);
    let commands_pos = lines[h..end]
        .iter()
        .position(|l| l.trim_end() == "  commands:")
        .map(|i| h + i);

    match commands_pos {
        Some(c) => {
            let block_lines: Vec<String> = block.lines().map(|l| l.to_string()).collect();
            let insert_at = c + 1;
            for (off, l) in block_lines.iter().enumerate() {
                lines.insert(insert_at + off, l.clone());
            }
        }
        None => {
            // Hook exists without `commands:` — add it right after the hook line.
            let block_lines: Vec<String> = block.lines().map(|l| l.to_string()).collect();
            let insert_at = h + 1;
            lines.insert(insert_at, "  commands:".to_string());
            for (off, l) in block_lines.iter().enumerate() {
                lines.insert(insert_at + 1 + off, l.clone());
            }
        }
    }
    Ok(true)
}

/// Ensure tool data dir entries are in the .gitignore `content`
/// (None = file missing). Returns new content and the entries actually added.
/// Idempotent: entries already present are not duplicated. Includes the
/// beads negation block (legacy `.beads/` stores).
pub fn ensure_gitignore_tool_dirs(content: Option<&str>) -> (String, Vec<String>) {
    ensure_gitignore_tool_dirs_beads(content, true)
}

/// [`ensure_gitignore_tool_dirs`] with the beads negation block optional
/// (DDL-3jm9.3): a repo whose store moved to `.ddl/beads/` has no `.beads/`
/// dir, so `!.beads/` would re-include a path that must never become a
/// second ticket store.
pub fn ensure_gitignore_tool_dirs_beads(
    content: Option<&str>,
    include_beads_negation: bool,
) -> (String, Vec<String>) {
    let existing: Vec<String> = content
        .unwrap_or("")
        .lines()
        .map(|l| l.trim().to_string())
        .collect();
    let mut to_add: Vec<String> = GITIGNORE_TOOL_DIR_ENTRIES
        .iter()
        .filter(|e| !existing.contains(&e.to_string()))
        .map(|e| e.to_string())
        .collect();
    // Beads tracked-export negation (DDL-9kz.2): a whole-block check, not
    // per-line — either the block is absent (both lines added) or the
    // negation is already in place (nothing added). A partial block
    // (negation present, DB re-ignore absent) is not produced by ddl and
    // must not be "fixed" by duplicating lines.
    let negation_absent = !existing.contains(&"!.beads/".to_string());
    if include_beads_negation && negation_absent {
        to_add.extend(GITIGNORE_BEADS_NEGATION.iter().map(|e| e.to_string()));
    }
    if to_add.is_empty() {
        // Nothing to add — content is returned byte-identical.
        return (content.unwrap_or_default().to_string(), to_add);
    }
    let mut out = String::new();
    if let Some(text) = content {
        out.push_str(text);
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    out.push_str("\n# tool data dirs (managed by `ddl init --gates`)\n");
    for e in &to_add {
        if e == "!.beads/" {
            out.push_str("\n# ddl: tracked beads export negates the global ignore (DDL-9kz.2)\n");
        }
        out.push_str(e);
        out.push('\n');
    }
    (out, to_add)
}
