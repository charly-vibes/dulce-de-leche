# version-management delta

## Purpose

Add the upgrade-time accretion gate (HC2) to the existing upgrade decision flow.

## ADDED Requirements

### Requirement: Upgrade consults the contract gate before replacing a binary

`ddl upgrade [tool]` SHALL run the accretion check (candidate vs locked base
under the demand record) after download verification and before staging. Refusal
SHALL leave the installed version unchanged; proceeding requires the explicit
override flag, which SHALL be recorded in the lock record with the refused
verdict summary.

#### Scenario: refused upgrade leaves state untouched

- **WHEN** the accretion verdict is Break
- **THEN** no staging, no swap, and no lock mutation SHALL occur; stderr SHALL
  carry the wild report path and the remediation hint

#### Scenario: direct-fetch upgrades are gated equally

- **WHEN** an upgrade fetches outside any bundle (direct per-tool path)
- **THEN** the same gate SHALL apply with the contract fetched from the tool's
  own release assets

### Requirement: Fleet upgrades isolate per tool

`ddl upgrade --all` SHALL apply the contract gate per tool: one tool's `Break`
verdict SHALL refuse only that tool's upgrade; remaining tools SHALL continue,
and the run summary SHALL name the refused tools.

#### Scenario: one refusal does not block the fleet

- **WHEN** `ddl upgrade --all` runs where one tool's contract verdict is Break
  and the rest are Holds
- **THEN** the non-refused tools SHALL be upgraded, the refused tool SHALL keep
  its installed version, and the summary SHALL list it as refused
