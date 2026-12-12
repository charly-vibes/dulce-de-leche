//! Fresh-clone probe (DDL-c0a9.7, slice 1): README quickstart step extraction.
//!
//! Extracts the install/quickstart steps a fresh clone must run from a
//! README into an ordered [`StepPlan`]. Pure extraction — no execution
//! (container runs and per-step reports are DDL-c0a9.16).
//!
//! Contract (add-e2e-probe-contract D3/D4): a fenced block qualifies via
//! the **tagged** channel (shell language + install/quickstart tag in the
//! fence info, or an install/quickstart comment marker on the block's
//! first line) or the **quickstart-section** channel (block under a
//! heading containing `quickstart`, case-insensitive, until a heading of
//! the same or higher level). No qualifying block yields
//! [`StepPlan::Empty`] — the typed empty-plan result the probe reports as
//! `skipped`, never an error.

use serde::Serialize;

/// Languages whose fenced blocks may carry executable shell steps.
const SHELL_LANGS: [&str; 7] = [
    "sh",
    "bash",
    "shell",
    "zsh",
    "console",
    "terminal",
    "shell-session",
];

/// Where an extracted step came from (tag vs quickstart section).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StepSource {
    /// Fence info carried an install/quickstart tag, or the block opened
    /// with an install/quickstart comment marker (tagged channel).
    Tagged,
    /// Block sits under a `Quickstart` heading (case-insensitive).
    Quickstart,
}

/// One extracted step: the commands a fresh clone must run, in order.
///
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QuickstartStep {
    /// Zero-based position in document order (envelope `steps[].index`).
    pub index: usize,
    /// First line of the prose paragraph before the block, or
    /// `untitled step` when there is none.
    pub title: String,
    /// Whether the block was tagged or found under a quickstart heading.
    pub source: StepSource,
    /// Command lines, prompts (`$`/`>`) stripped, blanks and the marker
    /// comment removed.
    pub commands: Vec<String>,
}

/// Ordered extraction result for a README quickstart scan.
///
/// [`StepPlan::Empty`] is the explicit empty-plan outcome (the fresh-clone
/// probe reports it as `skipped`), never an error.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "plan", rename_all = "kebab-case")]
pub enum StepPlan {
    /// At least one qualifying step was extracted.
    Steps(Vec<QuickstartStep>),
    /// No qualifying block found in the README.
    Empty,
}

impl StepPlan {
    /// Number of extracted steps (0 for [`StepPlan::Empty`]).
    pub fn len(&self) -> usize {
        match self {
            StepPlan::Steps(steps) => steps.len(),
            StepPlan::Empty => 0,
        }
    }

    /// True when no step qualified ([`StepPlan::Empty`]).
    pub fn is_empty(&self) -> bool {
        matches!(self, StepPlan::Empty)
    }
}

/// Extract the ordered install/quickstart step plan from README content.
///
/// Pure function over the README text — no I/O, no execution, so slice 2
/// can call it on the container clone's README unchanged.
pub fn extract_quickstart_plan(readme: &str) -> StepPlan {
    let mut scan = Scan::default();
    for line in readme.lines() {
        scan.feed(line);
    }
    scan.finish()
}

/// Incremental scanner over README lines.
#[derive(Default)]
struct Scan {
    steps: Vec<QuickstartStep>,
    in_quickstart: bool,
    quickstart_level: usize,
    last_prose: Option<String>,
    fence_open: bool,
    fence_len: usize,
    fence_info: String,
    block: Vec<String>,
}

impl Scan {
    fn feed(&mut self, line: &str) {
        let trimmed = line.trim_start();
        if self.fence_open {
            self.feed_fence(trimmed, line);
            return;
        }
        if let Some((len, info)) = opening_fence(trimmed) {
            self.fence_open = true;
            self.fence_len = len;
            self.fence_info = info;
            self.block.clear();
        } else if let Some((level, text)) = heading(trimmed) {
            if text.to_lowercase().contains("quickstart") {
                self.in_quickstart = true;
                self.quickstart_level = level;
            } else if level <= self.quickstart_level {
                self.in_quickstart = false;
            }
            self.last_prose = None;
        } else if !trimmed.is_empty() {
            self.last_prose = Some(trimmed.to_string());
        }
    }

    fn feed_fence(&mut self, trimmed: &str, line: &str) {
        if !is_closing_fence(trimmed, self.fence_len) {
            self.block.push(line.to_string());
            return;
        }
        self.fence_open = false;
        let info = std::mem::take(&mut self.fence_info);
        let prose = self.last_prose.as_deref();
        if let Some(mut step) = classify_block(&info, &self.block, self.in_quickstart, prose) {
            step.index = self.steps.len();
            self.steps.push(step);
        }
        self.block.clear();
    }

    fn finish(self) -> StepPlan {
        if self.steps.is_empty() {
            StepPlan::Empty
        } else {
            StepPlan::Steps(self.steps)
        }
    }
}

/// `Some((backtick_count, info))` for an opening fence line.
fn opening_fence(trimmed: &str) -> Option<(usize, String)> {
    let ticks = trimmed.chars().take_while(|c| *c == '`').count();
    if ticks < 3 {
        return None;
    }
    let rest = &trimmed[ticks..];
    if rest.starts_with('`') {
        return None;
    }
    Some((ticks, rest.trim().to_string()))
}

/// True for a bare backtick run at least as long as the opening fence.
fn is_closing_fence(trimmed: &str, open_len: usize) -> bool {
    let ticks = trimmed.chars().take_while(|c| *c == '`').count();
    ticks >= open_len && trimmed[ticks..].trim().is_empty()
}

/// `(level, text)` for an ATX heading line.
fn heading(trimmed: &str) -> Option<(usize, String)> {
    let level = trimmed.chars().take_while(|c| *c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &trimmed[level..];
    if !rest.starts_with(' ') {
        return None;
    }
    Some((level, rest.trim().to_string()))
}

fn mentions_install_or_quickstart(text: &str) -> bool {
    let lower = text.to_lowercase();
    lower.contains("install") || lower.contains("quickstart")
}

/// Strip a leading `$` or `>` prompt (console blocks) from a command line.
fn strip_prompt(line: &str) -> String {
    let t = line.trim();
    for prefix in ["$", ">"] {
        if let Some(rest) = t.strip_prefix(prefix)
            && (rest.starts_with(' ') || rest.is_empty())
        {
            return rest.trim().to_string();
        }
    }
    t.to_string()
}

/// Classify a closed fenced block; `None` when it does not qualify.
fn classify_block(
    info: &str,
    lines: &[String],
    in_quickstart: bool,
    last_prose: Option<&str>,
) -> Option<QuickstartStep> {
    let (lang, tags) = lang_and_tags(info);
    if !SHELL_LANGS.contains(&lang.as_deref().unwrap_or("")) {
        return None;
    }
    let (source, marker_idx) = classify_source(&tags, lines, in_quickstart)?;
    let commands = step_commands(lines, marker_idx);
    if commands.is_empty() {
        return None;
    }
    let title = last_prose.unwrap_or("untitled step").to_string();
    Some(QuickstartStep {
        index: 0,
        title,
        source,
        commands,
    })
}

/// `(source, marker line index when the tag channel was a comment)`.
fn classify_source(
    tags: &[String],
    lines: &[String],
    in_quickstart: bool,
) -> Option<(StepSource, Option<usize>)> {
    let marker_idx = lines.iter().position(|l| !l.trim().is_empty())?;
    let marker = lines[marker_idx].trim();
    let marker_tagged = marker.starts_with('#') && mentions_install_or_quickstart(marker);
    if tags.iter().any(|t| mentions_install_or_quickstart(t)) || marker_tagged {
        return Some((StepSource::Tagged, marker_tagged.then_some(marker_idx)));
    }
    if in_quickstart {
        return Some((StepSource::Quickstart, None));
    }
    None
}

fn step_commands(lines: &[String], marker_idx: Option<usize>) -> Vec<String> {
    lines
        .iter()
        .enumerate()
        .filter(|(i, l)| Some(*i) != marker_idx && !l.trim().is_empty())
        .map(|(_, l)| strip_prompt(l))
        .collect()
}

fn lang_and_tags(info: &str) -> (Option<String>, Vec<String>) {
    let mut tokens = info.split_whitespace();
    let lang = tokens.next().map(|l| l.to_lowercase());
    let tags = tokens.map(|t| t.to_lowercase()).collect();
    (lang, tags)
}
