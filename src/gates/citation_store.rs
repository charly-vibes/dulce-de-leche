//! The tracked beads store behind the commit-citation gate (DDL-c0a9.1).
//!
//! Load `.beads/issues.jsonl`, expose the id set for existence checks and
//! the distinct id prefixes for citation qualification, and rank existing
//! ids by edit distance for the FAIL output's nearest-id suggestions.

use std::collections::HashSet;
use std::path::Path;

/// The tracked beads store: known ids plus the distinct id prefixes accepted
/// as citation targets.
///
/// Foreign prefixes found in the store are valid targets too — but a foreign
/// id must still exist locally to satisfy the gate (any status).
pub(super) struct BeadsStore {
    /// Every id in `.beads/issues.jsonl`, in file order (suggestion ranking).
    pub(super) ids: Vec<String>,
    /// The id set, for existence checks.
    pub(super) id_set: HashSet<String>,
    /// Distinct uppercased prefixes (`DDL` from `DDL-9kz.3.10`).
    pub(super) prefixes: HashSet<String>,
}

impl BeadsStore {
    /// Parse the tracked beads export under `repo_root`; `None` when missing.
    ///
    /// A missing store fails closed upstream: no store, no verification.
    pub(super) fn load(repo_root: &Path) -> Option<BeadsStore> {
        let path = repo_root.join(super::issues_jsonl(repo_root));
        let text = std::fs::read_to_string(path).ok()?;
        let ids: Vec<String> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .filter_map(|v| {
                v.get("id")
                    .and_then(|i| i.as_str())
                    .filter(|id| !id.is_empty())
                    .map(String::from)
            })
            .collect();
        let id_set = ids.iter().cloned().collect();
        let prefixes = ids
            .iter()
            .filter(|id| id.contains('-'))
            .map(|id| id.split('-').next().unwrap().to_ascii_uppercase())
            .collect();
        Some(BeadsStore {
            ids,
            id_set,
            prefixes,
        })
    }

    /// Does `candidate` carry a prefix the store knows (case-insensitively)?
    pub(super) fn qualifies(&self, candidate: &str) -> bool {
        candidate
            .split('-')
            .next()
            .map(|p| self.prefixes.contains(&p.to_ascii_uppercase()))
            .unwrap_or(false)
    }
}

/// Plain Levenshtein distance (two-row DP; ticket ids are short).
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let (mut prev, mut cur): (Vec<usize>, Vec<usize>) =
        ((0..=b.len()).collect(), vec![0usize; b.len() + 1]);
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Top-`top` existing ids nearest (smallest edit distance) to any target,
/// ties broken by id for determinism.
pub(super) fn nearest_ids(targets: &[String], ids: &[String], top: usize) -> Vec<String> {
    let mut ranked: Vec<(usize, &String)> = ids
        .iter()
        .map(|id| {
            (
                targets
                    .iter()
                    .map(|t| edit_distance(t, id))
                    .min()
                    .unwrap_or(usize::MAX),
                id,
            )
        })
        .collect();
    ranked.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(right.1)));
    ranked.truncate(top);
    ranked.into_iter().map(|(_, id)| id.clone()).collect()
}
