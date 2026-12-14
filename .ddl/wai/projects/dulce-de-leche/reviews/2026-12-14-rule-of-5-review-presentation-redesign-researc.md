---
reviews: 2026-12-14-presentation-redesign-90-day-error-analysis-p.md
---

# Rule-of-5 review — presentation redesign research + proposal v1 (2026-12-14)

Verdict: NEEDS_REVISION. TypeSafe verification run (jev): 5/5 HIGH verified, 0 dropped,
4 below the 0.8 confidence gate → REVIEW_REQUIRED (DRAFT-001, CORR-001, CORR-002, EDGE-001).
META-001: first CORR-002 quote elided text and failed the Stage A exact-match check; re-quoted.

HIGH
- DRAFT-001 per-repo environments chosen without comparing the incumbent fleet-lockstep design
  (src/manifest.rs:26-30 fleet-canonical pins; tests/init_canonical.rs:337 doctor-clean contract).
- CORR-001 "190 main sessions" stale binary → recount on assistant text: 121 main, 101 (83 %)
  inside the tool's own repo (dev dogfood), 20 in consumer repos.
- CORR-002 "One global binary cannot satisfy them" — pin diversity = unbumped pins, not divergent need.
- EDGE-001 .ddl/ is ignored wholesale in ddl's own .gitignore:40 and partly in ~/.gitignore:50-51;
  moving .beads under .ddl/ can recreate the git add -f tax.
- EDGE-002 no lock schema version / shim compatibility rule; ddl is itself a pinned tool.

MEDIUM: DRAFT-002 confirmatory framing; CORR-003 which-probes include 327 turu-skill sessions and
273 investigative commands; CORR-004 ~530 pi subagents in "main" n=3,140; CORR-005 AGENTS.md
denominators 83 vs 70; CORR-007 ~/.ddl/bin off PATH (only wai), real binaries from ~/.cargo/bin +
linuxbrew; CLAR-001 unvalidated classifier shown as root-cause shares; EDGE-003 capability floor
for old pins; EDGE-004 PATH precedence / out-of-repo cwd / fixtures; EDGE-005 no pre-registered
metric, ddl close vs push-authorization conflict in AGENTS.md.

LOW: CORR-006 extractor non-error rows (3/24 sampled); CLAR-002 guide-emitting contract unnamed;
EXCL-001 ~/tmp reproduction vs DDL-9kz.5.
