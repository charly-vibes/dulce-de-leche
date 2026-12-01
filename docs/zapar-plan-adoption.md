# Zapar plan-maestro adoption — provenance and registry

Provenance for the tickets filed on 2026-12-01 adopting practices from the
*Plan maestro — Reimplementación UX-first de las features zapar desde main*
(zapar/Koel fork; PDF reviewed in session, canonical plan maintained in the
zapar repo). This note is the committed pointer for ticket bodies that cite
plan sections, so a fresh agent session never needs the PDF.

## What the source plan is

A 45-page master plan that rebuilds a product's features UX-first on a clean
trunk, executed entirely through agent delegation. Key mechanisms: requirement-ID
tables as the definition of done ("an implementation that does not cover them is
not complete, even if it compiles"), a decision log with owner-approved ACP
entries, trunk-based development with an ephemeral local preview branch, and a
four-lane delegation architecture (inspection / exploration / editing / testing
as zero-context subagents, editor never equals tester, ≤15-line compact
reports).

## Adoption mapping (post-review)

| Practice | Ticket | Governance route |
|---|---|---|
| ah/espectacular version-drift fix (prerequisite) | DDL-spmj | direct fix |
| Stable requirement IDs in specs (§5 contract style) | DDL-oc8n + retrofit child | openspec proposal |
| Seam-request template (§6.6) | DDL-0n4x | bd template + docs |
| Editor≠tester gate (§6.5, ACP-15) | wai-2how | wai pipeline ticket |
| Compact-report constraint (§6.5.3) | wai-tekt | wai pipeline ticket |
| Requirement-ID convention decision upstream | specodelic-c9x7 | HITL decision |
| ACP-style ledger, ephemeral preview branch | — not ticketed | needs human call (podras) |
| dont-ground records of the review | — action, not ticket | done in-session |

## Investigation record: why specodelic has no requirement IDs

Per-requirement pairing (`requirement_drift` + `dual_format_valid`) existed and
was deliberately retired:

- **Rev 18** (`ac91e4e6`, 2026-10-08, issue specodelic-mcy): spec id moved from
  explicit frontmatter (`id:` == filename stem) to derived-from-parent-directory,
  killing the two-tree architecture (real-id corpus + deployed `openspec/specs/`
  copies whose per-repo deploy transforms had drifted).
- **Rev 19** (`378058b9`, 2026-10-19): the pairing rules were retired because
  their subject — the dual-format `## Requirements` mirror + delta pairing — no
  longer existed after Rev 18; plain deltas cannot carry that shape without failing
  openspec validation. Commit: "both per-requirement rules have no subject left."

Heading IDs (`### Requirement: HEA-01 …`) are compatible with the Rev 19+
format; whether specodelic blesses the convention upstream is specodelic-c9x7's
question.
