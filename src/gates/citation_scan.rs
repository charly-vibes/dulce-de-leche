//! Scanning primitives behind the commit-citation gate (DDL-c0a9.1).
//!
//! Extract id-shaped citation tokens and `Refs:` trailer values from a
//! commit message; shared by the gate and the DDL-c0a9.3 doctor advisory.

/// The trailer carrying citations, parsed case-insensitively (`Refs:`).
pub const CITATION_TRAILER: &str = "Refs";

/// Push the id-shaped tokens of `line` onto `out`, deduped, order kept.
pub(super) fn scan_citation_tokens(line: &str, out: &mut Vec<String>) {
    let mut tok = String::new();
    for c in line.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
            tok.push(c);
        } else if !tok.is_empty() {
            flush_token(&tok, out);
            tok.clear();
        }
    }
}

/// Trim trailing sentence dots and keep the token when it is id-shaped.
fn flush_token(tok: &str, out: &mut Vec<String>) {
    let tok = tok.trim_end_matches('.');
    if is_candidate_id(tok) && !out.iter().any(|s| s == tok) {
        out.push(tok.to_string());
    }
}

/// Shape test for a ticket-id token (existence is a separate caller check).
///
/// Prefix: letter first, 2–10 alnum total (rejects `e-mail`, `2024-01-15`).
/// Suffix: alnum with inner dots allowed, ending alnum (`DDL-9kz.3.10`).
fn is_candidate_id(tok: &str) -> bool {
    let Some((prefix, suffix)) = tok.split_once('-') else {
        return false;
    };
    let prefix_ok = matches!(prefix.chars().next(), Some(c) if c.is_ascii_alphabetic())
        && (2..=10).contains(&prefix.chars().count())
        && prefix.chars().all(|c| c.is_ascii_alphanumeric());
    let suffix_ok = matches!(suffix.chars().next(), Some(c) if c.is_ascii_alphanumeric())
        && suffix
            .chars()
            .skip(1)
            .all(|c| c.is_ascii_alphanumeric() || c == '.')
        && suffix.ends_with(|c: char| c.is_ascii_alphanumeric());
    prefix_ok && suffix_ok
}

/// Values of `Refs:` trailers in the message's last (trailer) paragraph.
///
/// Trailer lines match git trailer syntax: `Key: value` with a bare key.
pub(super) fn ref_trailer_values(msg: &str) -> Vec<&str> {
    let mut paras: Vec<Vec<&str>> = vec![Vec::new()];
    for line in msg.lines() {
        let t = line.trim();
        if t.is_empty() {
            if !paras.last().unwrap().is_empty() {
                paras.push(Vec::new());
            }
        } else if !t.starts_with('#') {
            paras.last_mut().unwrap().push(t);
        }
    }
    let Some(trailer_block) = paras.into_iter().rev().find(|p| !p.is_empty()) else {
        return Vec::new();
    };
    trailer_block
        .iter()
        .filter_map(|line| trailer_value(line))
        .collect()
}

/// The value of `line` when it is a `Refs:` trailer, else `None`.
fn trailer_value(line: &str) -> Option<&str> {
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    key.eq_ignore_ascii_case(CITATION_TRAILER)
        .then_some(value.trim())
}
