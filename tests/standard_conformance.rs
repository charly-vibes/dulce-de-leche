//! Ecosystem standard conformance drift test.
//!
//! Checks every sibling repo **present locally** (and ddl itself) against the
//! mechanically-checkable invariants of `docs/standardization.md`:
//!
//! - §1  workflow files: `ci.yml` (runs `just ci`), `docs.yml`, release slot
//!   (`release.yml` with the 5-target binary matrix; `incitaciones` maps
//!   its `npm-publish.yml` to the release slot)
//! - §2  root `book.toml` with required fields; `llms.txt` at root
//! - §3  charly theme: `default-theme = "coal"`, `additional-css` includes
//!   `theme/charly.css`, and the file exists
//! - §4  pinned ecosystem installs (`versions.ddl.toml` committed, and each
//!   §4-matrix ✅ tool wired into `ci.yml` at the committed pin)
//! - §5  README motivation + status block (`> **Why:**` / `> **Status:**`)
//!
//! §2 also carries a **live URL smoke guardrail**: every book-deploying repo's
//! Pages site must return 200. Structural conformance (workflows, SUMMARY
//! links) never touches the live URL — the turu book 404'd for weeks while
//! s2 stayed green. The networked check runs in ddl's CI; set
//! `DDL_SKIP_LIVE_SMOKE=1` to opt out locally (e.g. offline).
//!
//! Coverage follows the general conformance rule (only locally-present repos):
//! in ddl's own CI that is ddl itself; in a hub checkout it is the whole
//! fleet. Per-repo CI does not run this suite, so a sibling site can only go
//! silently 404 until the next hub run — that residual is accepted here.
//!
//! Fleet conformance is a local/ddl-side check: repos not checked out are
//! skipped, and each repo's own CI validates only itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const RUST_REPOS: &[&str] = &[
    "wai",
    "testaruda",
    "dont",
    "pretender",
    "sad",
    "vampiro",
    "specodelic",
    "espectacular",
    "whisper",
    "dulce-de-leche",
    "funkalization",
];
const ALL_REPOS: &[&str] = &[
    "wai",
    "testaruda",
    "dont",
    "pretender",
    "sad",
    "vampiro",
    "specodelic",
    "espectacular",
    "whisper",
    "dulce-de-leche",
    "incitaciones",
    "genesis",
    "funkalization",
];

const RELEASE_TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

fn repo_dir(name: &str) -> Option<PathBuf> {
    // ddl itself lives in the workspace root; siblings sit next to it.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("..").join(name);
    dir.is_dir().then_some(dir)
}

fn read(dir: &Path, rel: &str) -> Option<String> {
    fs::read_to_string(dir.join(rel)).ok()
}

// ---------- §1 CI ----------

#[test]
fn s1_ci_workflow_exists_and_runs_just_ci() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let ci = read(&dir, ".github/workflows/ci.yml")
            .unwrap_or_else(|| panic!("{name}: missing .github/workflows/ci.yml"));
        assert!(ci.contains("just ci"), "{name}: ci.yml must run `just ci`");
    }
}

#[test]
fn s1_docs_workflow_exists() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let has_docs = read(&dir, ".github/workflows/docs.yml").is_some();
        assert!(
            has_docs,
            "{name}: missing .github/workflows/docs.yml (§1: pages.yml is not the docs slot)"
        );
    }
}

#[test]
fn s1_release_slot_exists() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let slot = if RUST_REPOS.contains(name) {
            "release.yml"
        } else if *name == "incitaciones" {
            "npm-publish.yml"
        } else {
            // lib crates publish to crates.io on tag (no binary matrix)
            "publish.yml"
        };
        assert!(
            read(&dir, &format!(".github/workflows/{slot}")).is_some(),
            "{name}: missing release slot .github/workflows/{slot}"
        );
    }
}

#[test]
fn s1_release_publishes_all_five_targets() {
    for name in RUST_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let rel = read(&dir, ".github/workflows/release.yml")
            .unwrap_or_else(|| panic!("{name}: missing release.yml"));
        for target in RELEASE_TARGETS {
            assert!(
                rel.contains(target),
                "{name}: release.yml does not build {target} (§1 binary release matrix)"
            );
        }
        assert!(
            rel.contains("checksums.txt"),
            "{name}: release.yml does not publish checksums.txt"
        );
    }
}

// ---------- §1 canonical release naming ----------

// §1: archives are named {tool}_{VERSION}_{os}_{arch} (.tar.gz, windows .zip).
// os/arch use the short amd64/arm64 forms, not target triples. The tool name
// may differ from the repo name (espectacular ships `ah`, whisper ships
// `turu`, dulce-de-leche ships `ddl`). The four .tar.gz variants may be
// spelled out or produced by a `for plat in …` loop over exactly those
// platforms (testaruda/vampiro idiom); the windows .zip must be literal.
#[test]
fn s1_release_uses_canonical_naming() {
    const TAR_VARIANTS: &[&str] = &[
        "linux_amd64.tar.gz",
        "linux_arm64.tar.gz",
        "darwin_amd64.tar.gz",
        "darwin_arm64.tar.gz",
    ];
    for name in RUST_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let rel = read(&dir, ".github/workflows/release.yml")
            .unwrap_or_else(|| panic!("{name}: missing release.yml"));
        let tool = match *name {
            "espectacular" => "ah",
            "whisper" => "turu",
            "dulce-de-leche" => "ddl",
            other => other,
        };
        assert!(
            rel.contains(&format!("{tool}_${{VERSION}}_windows_amd64.zip")),
            "{name}: release.yml must publish '{tool}_${{VERSION}}_windows_amd64.zip' (§1 canonical naming)"
        );
        let tar_ok = TAR_VARIANTS
            .iter()
            .all(|v| rel.contains(&format!("{tool}_${{VERSION}}_{v}")))
            || (rel.contains("for plat in linux_amd64 linux_arm64 darwin_amd64 darwin_arm64")
                && rel.contains(&format!("{tool}_${{VERSION}}_${{plat}}.tar.gz")));
        assert!(
            tar_ok,
            "{name}: release.yml must publish '{tool}_${{VERSION}}_{{linux,darwin}}_{{amd64,arm64}}.tar.gz' (§1 canonical naming)"
        );
    }
}

// ---------- §2 documentation structure ----------

#[test]
fn s2_root_book_toml_with_required_fields() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let book = read(&dir, "book.toml")
            .unwrap_or_else(|| panic!("{name}: book.toml must live at repo root (§2)"));
        assert!(book.contains("[book]"), "{name}: book.toml missing [book]");
        assert!(
            book.contains("authors"),
            "{name}: book.toml must set authors"
        );
        assert!(
            book.contains("description"),
            "{name}: book.toml must set description"
        );
    }
}

#[test]
fn s2_book_src_is_docs_src() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let book = read(&dir, "book.toml")
            .unwrap_or_else(|| panic!("{name}: book.toml must live at repo root (§2)"));
        assert!(
            book.contains(r#"src = "docs/src""#),
            "{name}: book.toml must set src = \"docs/src\" (§2 book pages live in docs/src/)"
        );
        assert!(
            dir.join("docs/src/SUMMARY.md").is_file(),
            "{name}: missing docs/src/SUMMARY.md (§2)"
        );
    }
}

#[test]
fn s2_specs_deployed_in_docs() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let specs_dir = dir.join("openspec/specs");
        let has_specs = fs::read_dir(&specs_dir)
            .map(|entries| {
                entries
                    .filter_map(|e| e.ok())
                    .any(|e| e.path().is_dir() && e.path().join("spec.md").is_file())
            })
            .unwrap_or(false);
        if !has_specs {
            continue; // no openspec specs → nothing to deploy
        }
        let docs_yml = read(&dir, ".github/workflows/docs.yml")
            .unwrap_or_else(|| panic!("{name}: missing .github/workflows/docs.yml (§1)"));
        let deploys_specs =
            docs_yml.contains("docs/src/specs") || docs_yml.contains("build_docs.py");
        assert!(
            deploys_specs,
            "{name}: docs.yml must copy openspec specs into the book source (docs/src/specs) or assemble them via build_docs.py (§2)"
        );
        let summary = read(&dir, "docs/src/SUMMARY.md")
            .unwrap_or_else(|| panic!("{name}: missing docs/src/SUMMARY.md (§2)"));
        assert!(
            summary.contains("./specs/")
                || summary.contains("(specs/")
                || summary.contains("spec.md"),
            "{name}: SUMMARY.md must link the deployed spec pages so they render in the book (§2)"
        );
    }
}

#[test]
fn s2_llms_txt_at_root() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        assert!(
            dir.join("llms.txt").is_file(),
            "{name}: missing llms.txt at repo root (§2)"
        );
        assert!(
            dir.join("llm.txt").is_file(),
            "{name}: missing llm.txt at repo root (§3 layout: narrative summary alongside llms.txt)"
        );
    }
}

// ---------- §3 charly theme ----------

#[test]
fn s3_book_uses_charly_theme() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let book = read(&dir, "book.toml")
            .unwrap_or_else(|| panic!("{name}: book.toml must live at repo root (§3)"));
        assert!(
            book.contains(r#"default-theme = "coal""#),
            "{name}: book.toml must set default-theme = \"coal\" (§3)"
        );
        assert!(
            book.contains("theme/charly.css"),
            "{name}: book.toml must add theme/charly.css via additional-css (§3)"
        );
        assert!(
            dir.join("theme/charly.css").is_file(),
            "{name}: missing vendored theme/charly.css (§3)"
        );
    }
}

// ---------- §4 dogfooding pins ----------

#[test]
fn s4_pinned_versions_file_committed() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        assert!(
            dir.join("versions.ddl.toml").is_file(),
            "{name}: missing versions.ddl.toml (§4: ecosystem CI installs must be pinned)"
        );
    }
}

/// §4 dogfooding matrix: required (✅) columns per consumer row.
/// `◻ opt` and `—` (self) are excluded. `genesis` is absent: lib-crate
/// carve-out (§4) — its CI installs no in-org family tools.
/// `kaya` is currently required only in ddl (record gates, #109); the other
/// rows adopt it via the fleet pin flip that this pin unblocks.
const DOGFOOD_MATRIX: &[(&str, &[&str])] = &[
    ("wai", &["pretender", "bd", "openspec", "dulce-de-leche"]),
    (
        "testaruda",
        &["pretender", "wai", "bd", "openspec", "dulce-de-leche"],
    ),
    (
        "dont",
        &["pretender", "wai", "bd", "openspec", "dulce-de-leche"],
    ),
    ("pretender", &["wai", "bd", "openspec", "dulce-de-leche"]),
    (
        "vampiro",
        &[
            "pretender",
            "wai",
            "bd",
            "openspec",
            "dont",
            "dulce-de-leche",
        ],
    ),
    (
        "specodelic",
        &["pretender", "wai", "bd", "openspec", "dulce-de-leche"],
    ),
    (
        "incitaciones",
        &["pretender", "wai", "bd", "dulce-de-leche"],
    ),
    (
        "espectacular",
        &["pretender", "wai", "bd", "openspec", "dulce-de-leche"],
    ),
    ("whisper", &["pretender", "wai", "bd", "dulce-de-leche"]),
    (
        "sad",
        &[
            "pretender",
            "wai",
            "bd",
            "openspec",
            "espectacular",
            "dulce-de-leche",
        ],
    ),
    (
        "dulce-de-leche",
        &["pretender", "wai", "bd", "openspec", "dont", "kaya"],
    ),
    (
        "funkalization",
        &["pretender", "wai", "bd", "openspec", "dulce-de-leche"],
    ),
];

/// The install reference each tool's pin must produce in `ci.yml`.
/// One canonical install form per tool keeps fleet CI uniform and the
/// assertion mechanical:
/// - crates.io tools: `cargo install <pkg>@<pin>` (package name, not bin name)
/// - npm tools: `<pkg>@<pin>`
/// - bd, kaya: GitHub release asset `<tool>_<pin>_<target>.tar.gz` (no
///   crates.io channel — release download is the pinned mechanism; kaya's
///   crate `kaya-vibes` is deliberately not published)
fn install_marker(tool: &str, pin: &str) -> String {
    match tool {
        "pretender" | "espectacular" | "specodelic" | "dulce-de-leche" => {
            format!("{tool}@{pin}")
        }
        "wai" => format!("wai-cli@{pin}"),
        "dont" => format!("dont-cli@{pin}"),
        "openspec" => format!("@fission-ai/openspec@{pin}"),
        "bd" => format!("beads_{pin}_"),
        "kaya" => format!("kaya_{pin}_"),
        other => panic!("unknown dogfood tool {other}"),
    }
}

/// Minimal `key = "value"` parser for `versions.ddl.toml` `[tools]` entries
/// (comment- and whitespace-tolerant; deliberately avoids a toml dependency).
fn parse_pins(src: &str) -> Vec<(String, String)> {
    src.lines()
        .filter_map(|line| {
            let line = line.split('#').next()?.trim();
            let (key, value) = line.split_once('=')?;
            Some((
                key.trim().to_string(),
                value.trim().trim_matches('"').to_string(),
            ))
        })
        .collect()
}

#[test]
fn s4_ci_installs_dogfood_matrix() {
    for (name, required) in DOGFOOD_MATRIX {
        let Some(dir) = repo_dir(name) else { continue };
        let pins_src = read(&dir, "versions.ddl.toml")
            .unwrap_or_else(|| panic!("{name}: missing versions.ddl.toml (§4)"));
        let ci = read(&dir, ".github/workflows/ci.yml")
            .unwrap_or_else(|| panic!("{name}: missing ci.yml (§4)"));
        let pins = parse_pins(&pins_src);
        for tool in *required {
            let Some((_, pin)) = pins.iter().find(|(k, _)| k == tool) else {
                panic!("{name}: §4 matrix requires {tool} but versions.ddl.toml has no pin for it");
            };
            let marker = install_marker(tool, pin);
            assert!(
                ci.contains(&marker),
                "{name}: ci.yml does not install {tool} at the committed pin \
                 (expected `{marker}`) — §4: installs must be wired per the dogfooding matrix"
            );
        }
    }
}

/// §4 lib pins: every in-org repo that consumes the shared `genesis-vibes`
/// crate must pin at least the fleet's RATIFIED genesis floor. Libraries are
/// not §4 install pins (those live in `versions.ddl.toml`); the pin lives in
/// each repo's `Cargo.toml`. Pin policy is "update deliberately" (§4): the
/// floor is a ratification act recorded here, NOT auto-tracking genesis's
/// current version — genesis may release freely; the fleet reconciles and
/// raises the floor in a deliberate pass. Not depending on genesis at all is
/// a valid, explicit state (currently vampiro, pretender) — skipped.
/// `genesis` itself is the version source, not a consumer.
const RATIFIED_GENESIS_FLOOR: (u32, u32) = (0, 10);
/// First quoted semver-ish token on the `genesis-vibes` dependency line of a
/// Cargo.toml (handles both `genesis-vibes = "0.8"` and inline-table form).
fn genesis_pin(src: &str) -> Option<(u32, u32)> {
    src.lines()
        .filter(|l| {
            let trimmed = l.trim_start();
            trimmed.starts_with("genesis-vibes") && !trimmed.starts_with('#')
        })
        .find_map(|l| {
            l.split('"')
                .nth(1)
                .filter(|v| v.split('.').count() >= 2)
                .and_then(|v| {
                    let mut it = v.split('.');
                    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
                })
        })
}

#[test]
fn s4_genesis_lib_pins_meet_ratified_floor() {
    let (floor_major, floor_minor) = RATIFIED_GENESIS_FLOOR;
    for name in ALL_REPOS {
        if *name == "genesis" {
            continue;
        }
        let Some(dir) = repo_dir(name) else { continue };
        let Some(src) = read(&dir, "Cargo.toml") else {
            // npm-only repos (incitaciones) have no Cargo.toml — nothing to check
            continue;
        };
        if let Some((p_major, p_minor)) = genesis_pin(&src) {
            assert!(
                (p_major, p_minor) >= (floor_major, floor_minor),
                "{name}: genesis-vibes pin {p_major}.{p_minor} is below the ratified \
                 floor {floor_major}.{floor_minor} — reconcile the pin deliberately (§4 lib pins)"
            );
        }
    }
}

// ---------- §2 live URL smoke (regression guardrail) ----------

/// DDL-43g residual: the live-URL smoke must also run in each book repo's
/// OWN ci.yml, so a 404'd Pages site fails that repo's CI immediately
/// instead of waiting for the next hub conformance run (the turu failure
/// mode). Every Pages-deploying repo's ci.yml must curl its own live URL
/// with the canonical flags (10s timeout, 2 attempts).
#[test]
fn s2_ci_smokes_own_pages_url() {
    for name in pages_deploying_repos() {
        let dir = repo_dir(name).expect("scope filter guarantees presence");
        let ci = read(&dir, ".github/workflows/ci.yml")
            .unwrap_or_else(|| panic!("{name}: missing .github/workflows/ci.yml (§1)"));
        let expected =
            format!("curl -fsS --max-time 10 --retry 2 https://charly-vibes.github.io/{name}/");
        assert!(
            ci.contains(&expected),
            "{name}: ci.yml must smoke its own live Pages URL (`{expected}`) — \
             a 404'd book must fail that repo's CI, not wait for the next hub run (DDL-43g)"
        );
    }
}

/// A docs.yml deploys the book to GitHub Pages when it uses the official
/// Pages deployment actions. Content-based detection — no hardcoded list of
/// which repos have Pages (the previous carve-out reasoning for incitaciones
/// and genesis turned out stale: both deploy books and both are live 200).
const PAGES_DEPLOY_MARKER: &str = "actions/deploy-pages";

/// Repos whose `docs.yml` deploys to GitHub Pages, detected from the file
/// itself (only locally-present repos can be detected).
fn pages_deploying_repos() -> Vec<&'static str> {
    ALL_REPOS
        .iter()
        .copied()
        .filter(|name| {
            repo_dir(name)
                .and_then(|dir| read(&dir, ".github/workflows/docs.yml"))
                .is_some_and(|docs| docs.contains(PAGES_DEPLOY_MARKER))
        })
        .collect()
}

#[test]
fn s2_book_repos_deploy_pages() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let docs = read(&dir, ".github/workflows/docs.yml")
            .unwrap_or_else(|| panic!("{name}: missing .github/workflows/docs.yml"));
        assert!(
            docs.contains(PAGES_DEPLOY_MARKER),
            "{name}: docs.yml does not deploy Pages ({PAGES_DEPLOY_MARKER} missing) — \
             either restore the deploy or drop the repo from the smoke scope deliberately"
        );
    }
}

/// One GET with a hard 10s timeout; up to two attempts (one retry).
fn url_returns_200(url: &str) -> bool {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .expect("http client");
    for attempt in 0..2 {
        if let Ok(resp) = client.get(url).send()
            && resp.status().as_u16() == 200
        {
            return true;
        }
        if attempt == 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    false
}

#[test]
fn s2_live_book_sites_return_200() {
    if std::env::var("DDL_SKIP_LIVE_SMOKE").is_ok() {
        eprintln!("DDL_SKIP_LIVE_SMOKE set — skipping live URL smoke");
        return;
    }
    let repos = pages_deploying_repos();
    assert!(
        !repos.is_empty(),
        "no Pages-deploying repos detected — docs.yml detection broke"
    );
    for name in repos {
        let url = format!("https://charly-vibes.github.io/{name}/");
        assert!(
            url_returns_200(&url),
            "{name}: {url} did not return 200 (retry x2, 10s timeout) — \
             the book deploy is broken while structural conformance may still be green"
        );
    }
}

// ---------- §6 versioned docs deploy (tag trigger + generated release page) ----------

// §6: the book's version claims must come from Cargo.toml, never from
// hand-typed text — hand-typed versions drift (ddl's deployed book said
// v0.5.0 while the repo was v0.7.0, DDL-nsl). Every Pages-deploying repo
// must: (1) trigger docs.yml on v* tags + Cargo.toml, (2) generate
// docs/src/release.md from Cargo.toml at build time (gitignored), and
// (3) wire the generated page into the book SUMMARY.
//
// Scope: pages-deploying repos with a Cargo.toml. Carve-outs: incitaciones
// (npm-only — no Cargo.toml to inject from) and genesis (lib-crate carve-out
// pattern, §1).
const VERSION_INJECT_CARVE_OUTS: &[&str] = &["incitaciones", "genesis"];

/// Repos in §6 scope: pages-deploying, has Cargo.toml, not carved out.
fn version_injection_repos() -> Vec<&'static str> {
    ALL_REPOS
        .iter()
        .copied()
        .filter(|name| !VERSION_INJECT_CARVE_OUTS.contains(name))
        .filter(|name| {
            repo_dir(name)
                .and_then(|dir| read(&dir, ".github/workflows/docs.yml"))
                .is_some_and(|docs| docs.contains(PAGES_DEPLOY_MARKER))
        })
        .collect()
}

#[test]
fn s6_docs_deploy_on_tags_with_version_injection() {
    for name in version_injection_repos() {
        let dir = repo_dir(name).expect("scope filter guarantees presence");
        let docs = read(&dir, ".github/workflows/docs.yml")
            .unwrap_or_else(|| panic!("{name}: missing .github/workflows/docs.yml"));
        assert!(
            docs.contains("tags:"),
            "{name}: docs.yml does not trigger on tags (§6 versioned docs deploy)"
        );
        assert!(
            docs.contains("Generate release-status"),
            "{name}: docs.yml lacks the 'Generate release-status' pre-build step \
             (§6: release page generated from Cargo.toml, not hand-typed)"
        );
        let summary = read(&dir, "docs/src/SUMMARY.md")
            .unwrap_or_else(|| panic!("{name}: missing docs/src/SUMMARY.md"));
        assert!(
            summary.contains("./release.md"),
            "{name}: SUMMARY.md does not wire the generated release page (§6)"
        );
    }
}

// ---------- §7 ecosystem landing page ----------

/// §7 (DDL-frh): discoverability — the ecosystem map is the front door to the
/// whole fleet. It is generated into ddl's book at build time and every
/// tool book + README must link it. Previous failure mode: ecosystem-map.md
/// was linked from exactly one place (ddl's own README).
const ECOSYSTEM_LANDING_URL: &str =
    "https://charly-vibes.github.io/dulce-de-leche/ecosystem-map.html";

#[test]
fn s7_ecosystem_landing_generated_in_ddl() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let docs = read(dir, ".github/workflows/docs.yml").expect("ddl docs.yml");
    assert!(
        docs.contains("Generate ecosystem landing"),
        "ddl docs.yml lacks the 'Generate ecosystem landing' pre-build step \
         (§7: landing page generated from docs/ecosystem-map.md)"
    );
    let summary = read(dir, "docs/src/SUMMARY.md").expect("ddl SUMMARY");
    assert!(
        summary.contains("./ecosystem-map.md"),
        "ddl SUMMARY does not wire the generated ecosystem landing page (§7)"
    );
}

#[test]
fn s7_ecosystem_landing_cross_linked() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let summary = read(&dir, "docs/src/SUMMARY.md")
            .unwrap_or_else(|| panic!("{name}: missing SUMMARY.md"));
        // ddl hosts the landing page in its own book — the relative link is
        // the canonical entry there; every other book links the live URL.
        // Escape hatch (specodelic-j0m): mdbook 0.5 materializes absolute-URL
        // SUMMARY entries as literal src/https:/... dirs, so books that ban
        // absolute SUMMARY targets may host the link in their book's entry
        // page prose instead (index.md, introduction.md, getting-started.md,
        // or their own ecosystem-map.md — genesis restructured its book this
        // way in its #125; the relative SUMMARY link + prose URL in the
        // entry page is the same DDL-dqp pattern ddl itself uses).
        // Discoverability is what §7 guards, not the specific file.
        let landing_pages = [
            "index.md",
            "introduction.md",
            "getting-started.md",
            "ecosystem-map.md",
        ];
        let linked = if *name == "dulce-de-leche" {
            summary.contains("./ecosystem-map.md") || summary.contains(ECOSYSTEM_LANDING_URL)
        } else {
            summary.contains(ECOSYSTEM_LANDING_URL)
                || landing_pages.iter().any(|page| {
                    read(&dir, &format!("docs/src/{page}"))
                        .is_some_and(|body| body.contains(ECOSYSTEM_LANDING_URL))
                })
                || (summary.contains("ecosystem-map.md")
                    && read(&dir, "docs/src/ecosystem-map.md")
                        .is_some_and(|body| body.contains(ECOSYSTEM_LANDING_URL)))
        };
        assert!(
            linked,
            "{name}: book SUMMARY does not link the ecosystem landing page (§7)"
        );
        let readme = read(&dir, "README.md").unwrap_or_else(|| panic!("{name}: missing README.md"));
        assert!(
            readme.contains(ECOSYSTEM_LANDING_URL),
            "{name}: README does not link the ecosystem landing page (§7)"
        );
    }
}

// ---------- §5 motivation & status ----------

#[test]
fn s5_readme_has_why_and_status_block() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let readme = read(&dir, "README.md").unwrap_or_else(|| panic!("{name}: missing README.md"));
        assert!(
            readme.contains("> **Why:**"),
            "{name}: README missing `> **Why:**` block (§5)"
        );
        assert!(
            readme.contains("> **Status:**"),
            "{name}: README missing `> **Status:**` block (§5)"
        );
        assert!(
            readme.contains("docs/src/status.md"),
            "{name}: README status must link docs/src/status.md (§5)"
        );
    }
}

#[test]
fn s5_status_page_exists() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        assert!(
            dir.join("docs/src/status.md").is_file(),
            "{name}: missing docs/src/status.md (§5)"
        );
    }
}

// ---------- §8 local commit/push gates ----------

/// §8 (DDL-0i8 / DDL-ads / DDL-0tp): every repo must author lefthook.yml with
/// non-empty pre-commit AND pre-push sections so the ecosystem checkers
/// (testaruda, pretender, vampiro, espectacular checks, ah) gate commits and
/// pushes locally, not just in CI. Previous failure modes: vampiro/whisper had
/// yamls but never installed shims (inert), ddl had no yaml at all, and
/// wai/genesis shims had replaced beads hooks without chaining them back.
/// NOTE: shim installation itself is machine-local state (core.hooksPath +
/// .beads/hooks) and cannot be asserted from this suite — the §8 yaml gate is
/// the repo-side half; run `lefthook install` after cloning.
#[test]
fn s8_lefthook_yml_defines_commit_and_push_gates() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let yml = read(&dir, "lefthook.yml")
            .unwrap_or_else(|| panic!("{name}: missing lefthook.yml (§8: local gates)"));
        for hook in ["pre-commit", "pre-push"] {
            assert!(
                yml.contains(&format!("{hook}:")),
                "{name}: lefthook.yml lacks a {hook}: section (§8)"
            );
        }
    }
}

// ---------- §9 explicit checker modes ----------

/// §9 (DDL-1v5 follow-up): pretender and vampiro default to advisory modes
/// (tiered/guidance) that ALWAYS exit 0 — a checker wired without an explicit
/// `--mode` is noise, not a gate (the pretender §audit proved wai/genesis
/// hooks never blocked). Every `pretender check` / `vampiro check` invocation
/// in fleet hooks must therefore declare its mode explicitly, forcing the
/// gate-vs-advisory decision to be visible in the wiring itself. Advisory
/// choices remain allowed — but only as an explicit, greppable decision.
#[test]
fn s9_checker_invocations_declare_mode_explicitly() {
    for name in ALL_REPOS {
        let Some(dir) = repo_dir(name) else { continue };
        let Ok(yml) = std::fs::read_to_string(dir.join("lefthook.yml")) else {
            continue;
        };
        for (lineno, line) in yml.lines().enumerate() {
            let trimmed = line.trim_start();
            let invokes_advisory_default = (trimmed.contains("pretender check")
                || trimmed.contains("vampiro check"))
                && !trimmed.contains("--mode");
            if invokes_advisory_default && !trimmed.starts_with('#') {
                panic!(
                    "{name}: lefthook.yml:{} checker runs without explicit --mode \
                     (advisory defaults exit 0 always — declare gate or advisory \
                     explicitly, §9): {trimmed}",
                    lineno + 1
                );
            }
        }
    }
}
