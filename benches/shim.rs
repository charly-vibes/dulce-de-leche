//! Lock-resolution latency bench (DDL-5e98.1.19, tasks 3.6, design D2).
//!
//! Purpose: hold the shim's lock resolution to the design-D2 budget —
//! under 5 ms on a 17-tool lock.
//! Responsibilities: build a repository fixture whose `.ddl/tools.lock`
//! pins 17 tools, measure [`dulce_de_leche::shim::resolve`] from a nested
//! cwd with criterion, and enforce the 5 ms budget with a hard assertion
//! so a regression fails the bench, not just a slower number in a report.
//! Rationale: `harness = false` because the budget is part of the
//! contract; criterion reports the distribution, the timed loop at the end
//! turns "budget exceeded" into a non-zero exit.

use std::path::Path;
use std::time::{Duration, Instant};

use criterion::{Criterion, black_box, criterion_group, criterion_main};

/// The 17 tools the budget names (tasks 3.6): the fleet's declared set
/// plus its remainder — any names resolve, the lock is schema-keyed.
const LOCK_TOOLS: [&str; 17] = [
    "bajan",
    "bd",
    "bog",
    "ddl",
    "dont",
    "funkalization",
    "heaven",
    "incitaciones",
    "kaya",
    "openspec",
    "podras",
    "pretender",
    "sad",
    "specodelic",
    "turu",
    "testaruda",
    "wai",
];

/// The repository fixture: a lock pinning every tool at a distinct exact
/// version, plus the sibling declaration (the dev-override probe the shim
/// consults on every resolution). Resolution starts six nested directories
/// below the repository, so the walk-up does real work.
fn write_repo_fixture(root: &Path) {
    let ddl = root.join(".ddl");
    std::fs::create_dir_all(&ddl).unwrap();
    let mut lock = String::from("# Tool lock — bench fixture.\nschema = 1\n");
    for (index, tool) in LOCK_TOOLS.iter().enumerate() {
        lock.push_str(&format!(
            "\n[tools.{tool}]\nversion = \"1.{index}.0\"\n\n[tools.{tool}.targets.linux-amd64]\n\
             source = \"https://example.invalid/{tool}.tar.gz\"\nsha256 = \"{}\"\n",
            "a".repeat(64)
        ));
    }
    std::fs::write(ddl.join("tools.lock"), lock).unwrap();
    let mut declaration = String::from("[tools]\n");
    for tool in LOCK_TOOLS {
        declaration.push_str(&format!("{tool} = \"1.0.0\"\n"));
    }
    std::fs::write(ddl.join("tools.toml"), declaration).unwrap();
}

/// The criterion group for the 17-tool resolution plus the budget
/// enforcement: the worst of 50 real passes must stay under 5 ms (design
/// D2) — a regression exits the bench non-zero.
fn bench_lock_resolution(c: &mut Criterion) {
    let root = tempfile::tempdir().unwrap();
    let repo = root.path().join("repo");
    write_repo_fixture(&repo);
    let mut deep = repo.clone();
    for hop in ["a", "b", "c", "d", "e", "f"] {
        deep = deep.join(hop);
    }
    std::fs::create_dir_all(&deep).unwrap();

    let mut group = c.benchmark_group("shim");
    group.bench_function("resolve_17_tool_lock", |b| {
        b.iter(|| {
            let resolution =
                dulce_de_leche::shim::resolve(black_box(deep.as_path()), black_box("pretender"));
            assert!(
                matches!(resolution, dulce_de_leche::shim::Resolution::Locked { .. }),
                "the fixture must resolve to a locked version"
            );
        })
    });
    group.finish();

    let mut worst = Duration::ZERO;
    for _ in 0..50 {
        let start = Instant::now();
        let resolution = dulce_de_leche::shim::resolve(&deep, "pretender");
        worst = worst.max(start.elapsed());
        assert!(
            matches!(resolution, dulce_de_leche::shim::Resolution::Locked { .. }),
            "the fixture must resolve to a locked version"
        );
    }
    assert!(
        worst < Duration::from_millis(5),
        "lock resolution took {worst:?} — the design-D2 budget is 5 ms on a \
         17-tool lock"
    );
}

criterion_group!(benches, bench_lock_resolution);
criterion_main!(benches);
