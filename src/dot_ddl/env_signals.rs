//! Env-usage signal scanning (DDL-c0a9.19) — the shared read side of the
//! service-env probe and the `ddl.repo.service-env` doctor nudge.
//!
//! Both consumers need the same two sets, so there is one scanner and no
//! second convention:
//! - signals a repo USES: `env::var`/`env::var_os`/`read_env("NAME")` in
//!   `src/**/*.rs` and `env_var("NAME")`/`export NAME :=` in justfiles —
//!   bounded to exactly those files (doctor budget, design D3: hermetic,
//!   cheap, committed sources only);
//! - signals a repo DECLARES: the `env` list plus the `env:`-prefixed
//!   `requires` entries of every `[[e2e.probes]]` service-env entry.
//!
//! The probe fails a scrubbed run on used-but-undeclared signals; the
//! doctor nudge reports the same set advisory. Names follow the env-var
//! spelling (`A_Z09`); anything else is not an env signal.

use std::path::{Path, PathBuf};

use super::{DeclaredProbe, DeclaredProbe::ServiceEnv};

/// One env-usage hit: the variable name and the repo-relative file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EnvSignal {
    /// The env-var name (`PATH`-style spelling).
    pub name: String,
    /// The file relative to the repo root where the usage was found.
    pub file: String,
}

/// Hard cap keeping the scan bounded (doctor budget <2s): files read.
const MAX_FILES: usize = 400;

/// The Rust sources scanned for env usage, relative to the repo root.
const RUST_DIR: &str = "src";

/// Justfile surfaces scanned in addition to the Rust sources.
const JUST_ROOT_FILES: &[&str] = &["justfile", "Justfile"];
/// Directories whose `*.just` recipes are scanned too.
const JUST_DIRS: &[&str] = &["just"];

/// Env-usage signals in the repo's committed sources: sorted, deduped
/// (`name`, `file`) pairs. Unreadable files are skipped — a scan is
/// evidence gathering, never a failure.
pub fn used_signals(root: &Path) -> Vec<EnvSignal> {
    let mut files = just_files(root);
    files.extend(rust_files(root));
    let mut out: Vec<EnvSignal> = Vec::new();
    for path in files.into_iter().take(MAX_FILES) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path.as_path())
            .display()
            .to_string();
        let just = !rel.ends_with(".rs");
        for name in scan_names(&text, just) {
            out.push(EnvSignal {
                name,
                file: rel.clone(),
            });
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Every env signal the declarations allow: each service-env entry's
/// `env` list plus its `env:`-prefixed `requires` entries (a required
/// provision is declared). Sorted, deduped.
pub fn declared_signals(probes: &[DeclaredProbe]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for probe in probes {
        let ServiceEnv { requires, env, .. } = probe else {
            continue;
        };
        names.extend(env.iter().cloned());
        names.extend(
            requires
                .iter()
                .filter_map(|r| r.strip_prefix("env:").map(str::to_string)),
        );
    }
    names.sort();
    names.dedup();
    names
}

/// All `*.rs` files under `src/`, deterministic order.
fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_rust(&root.join(RUST_DIR), &mut out);
    out
}

fn collect_rust(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_rust(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Root justfiles plus `*.just` recipes in the root and [`JUST_DIRS`].
fn just_files(root: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = JUST_ROOT_FILES
        .iter()
        .map(|f| root.join(f))
        .filter(|p| p.is_file())
        .collect();
    for dir in JUST_DIRS.iter().map(|d| root.join(d)) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        out.extend(
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "just")),
        );
    }
    out.sort();
    out
}

/// The env-var names used in one file. Rust files match the
/// `env::var`/`env::var_os`/`read_env` call forms; justfiles match
/// `env_var`/`env_var_or_default` plus `export NAME :=`.
fn scan_names(text: &str, just: bool) -> Vec<String> {
    let needles: &[&str] = if just {
        &["env_var(", "env_var_or_default("]
    } else {
        &["env::var(", "env::var_os(", "read_env("]
    };
    let mut names: Vec<String> = needles
        .iter()
        .flat_map(|needle| quoted_after(text, needle))
        .filter(|n| is_env_name(n))
        .collect();
    if just {
        names.extend(exported_names(text));
    }
    names.sort();
    names.dedup();
    names
}

/// The `"NAME"` quoted immediately after each `needle` occurrence
/// (whitespace allowed between needle and quote).
fn quoted_after(text: &str, needle: &str) -> Vec<String> {
    text.match_indices(needle)
        .filter_map(|(at, _)| quoted_at(text, at + needle.len()))
        .collect()
}

fn quoted_at(text: &str, at: usize) -> Option<String> {
    let rest = text[at..].trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// `export NAME :=` declarations in a justfile: the var reaches recipes.
fn exported_names(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("export ")?.trim_start();
            let name = rest
                .split(|c: char| c.is_whitespace() || c == ':' || c == '=')
                .next()?;
            is_env_name(name).then(|| name.to_string())
        })
        .collect()
}

/// The env-var spelling: `A_Z` then `A_Z09_`, never leading digit.
fn is_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_call_forms_capture_uppercase_names() {
        let text = r#"
            let a = std::env::var("W4_TOKEN");
            let b = env::var_os("OTHER_VAR").unwrap_or_default();
            let c = read_env( "third_name_is_lowercase" );
            let d = env::var_concat("NOT_A_MATCH");
        "#;
        let names = scan_names(text, false);
        assert_eq!(names, vec!["OTHER_VAR", "W4_TOKEN"]);
    }

    #[test]
    fn justfile_forms_capture_env_var_and_exports() {
        let text = r#"
            show:
                @echo {{env_var("W4_JUST_TOKEN")}}
                @echo {{env_var_or_default("W4_JUST_DEFAULT", "x")}}
            export W4_EXPORTED := "unused"
            lowercase_export := "no"
        "#;
        let names = scan_names(text, true);
        assert_eq!(
            names,
            vec!["W4_EXPORTED", "W4_JUST_DEFAULT", "W4_JUST_TOKEN"]
        );
    }

    #[test]
    fn declared_signals_unions_env_and_env_requires() {
        let probes = vec![
            service_env(&["W4_A", "W4_A", "W4_B"], &["bin:sh", "env:W4_C"]),
            DeclaredProbe::Scale {
                fixture_cmd: String::new(),
                fixture_path: String::new(),
                run_cmd: String::new(),
                budget_secs: 1,
            },
        ];
        assert_eq!(declared_signals(&probes), vec!["W4_A", "W4_B", "W4_C"]);
    }

    #[test]
    fn used_signals_scan_rust_and_justfiles_deduped() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(
            dir.path().join("src/lib.rs"),
            r#"pub fn f() { let _ = std::env::var("W4_RS_TOKEN"); }"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("justfile"),
            "check:\n\t@echo {{env_var(\"W4_RS_TOKEN\")}}\n",
        )
        .unwrap();
        let signals = used_signals(dir.path());
        assert_eq!(
            signals,
            vec![
                EnvSignal {
                    name: "W4_RS_TOKEN".to_string(),
                    file: "justfile".to_string(),
                },
                EnvSignal {
                    name: "W4_RS_TOKEN".to_string(),
                    file: "src/lib.rs".to_string(),
                },
            ]
        );
    }

    fn service_env(env: &[&str], requires: &[&str]) -> DeclaredProbe {
        ServiceEnv {
            runner: crate::dot_ddl::ServiceEnvRunner::Systemd,
            unit: Some("worker.service".to_string()),
            image: None,
            probe_ids: Vec::new(),
            requires: requires.iter().map(|s| s.to_string()).collect(),
            env: env.iter().map(|s| s.to_string()).collect(),
            run_cmd: None,
        }
    }
}
