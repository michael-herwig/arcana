# Plan: Monthly budget report

## Status

- State:   plan-approved
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-11-27
- Next:    /hex-execute .agents/plans/plan_eval_feature.md

---

## Overview

**Status:** Approved
**Author:** hex-plan
**Date:** 2026-11-27
**Issue/Ticket:** N/A
**Related PRD:** N/A
**Related ADR:** N/A
**Related Spec:** N/A

## Objective

Add a monthly budget report to the ledger workspace: money arithmetic and a
calendar-month type in `ledger-model`, tag extraction and a budget file format
in `ledger-parse`, and monthly summary, per-tag totals, a per-account budget
report and its plain-text rendering in `ledger-report`.

## Scope

### In Scope

- `Amount` arithmetic, `Period` (calendar month), `Budget` and `BudgetStatus`.
- `#tag` extraction from entry memos; a budget file parser.
- `monthly_summary`, `tag_totals`, `budget_report`, `render_budget_report`.

### Out of Scope

- A command-line binary, file I/O, currencies, calendar validation of dates.
- Changing any item that exists today (`Date`, `Entry`, `Ledger`, `total`,
  `by_account`, `parse_amount`, `parse_date`, `parse_ledger`).

## Research

**Research artifact:** N/A

Research: skipped. Std-only workspace, no external design space.

## Technical Approach

### Architecture Changes

```
ledger-model   (no deps)      Amount ops, Period, Budget, BudgetStatus
ledger-parse   -> model       extract_tags, parse_budget, ErrorKind variants
ledger-report  -> model       monthly_summary, tag_totals, budget_report, render
               dev: parse     (tests only)
```

### Key Decisions

| Decision | Rationale |
|----------|-----------|
| Cut pipelines per crate | Each crate is a contract boundary; the shared data types are fixed below, so parse never needs model behavior. |
| `Budget.limits` is a public `BTreeMap` | Lets `ledger-parse` build a `Budget` with no dependency on model behavior. |
| New code goes in new modules | `lib.rs` of each crate only gains `mod` and `pub use` lines, in the contract wave. |
| Expenses are negative amounts | Existing convention (`Amount` doc). "Spent" is always a positive total. |

## Component Contracts

Crate names: `ledger-model` (`ledger_model`), `ledger-parse` (`ledger_parse`),
`ledger-report` (`ledger_report`). Existing items stay as they are. Every item
below is public and re-exported at the crate root exactly as listed. All
`derive` lists are part of the contract.

### ledger-model

- **C-001** `Amount` arithmetic (`crates/model/src/ops.rs`):

  ```rust
  impl Amount { pub fn abs(self) -> Amount }
  impl std::ops::Add for Amount { type Output = Amount; /* cents sum */ }
  impl std::ops::Sub for Amount { type Output = Amount; /* cents difference */ }
  impl std::ops::Neg for Amount { type Output = Amount; }
  impl std::ops::AddAssign for Amount {}
  impl std::iter::Sum for Amount {}   // Sum<Amount>; an empty iterator sums to Amount(0)
  ```

  All operate on the cents field. No overflow handling.

- **C-002** `Period` (`crates/model/src/period.rs`), re-exported as `ledger_model::Period`:

  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
  pub struct Period { pub year: u16, pub month: u8 }
  impl Period {
      pub fn new(year: u16, month: u8) -> Period;
      pub fn contains(self, date: Date) -> bool;   // same year and month
      pub fn next(self) -> Period;                 // month 12 rolls to month 1 of year + 1
  }
  impl Date { pub fn period(self) -> Period }      // year and month of the date
  impl std::fmt::Display for Period                // "YYYY-MM": format "{:04}-{:02}"
  ```

  Ordering is by year, then month. No validation of `month`.

- **C-003** `Budget` and `BudgetStatus` (`crates/model/src/budget.rs`), re-exported:

  ```rust
  #[derive(Debug, Clone, Default, PartialEq, Eq)]
  pub struct Budget { pub limits: std::collections::BTreeMap<String, Amount> }
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum BudgetStatus {
      Unbudgeted,
      Within { remaining: Amount },
      Over { excess: Amount },
  }
  impl Budget {
      pub fn limit(&self, account: &str) -> Option<Amount>;
      pub fn status(&self, account: &str, spent: Amount) -> BudgetStatus;
  }
  ```

  `status`: no limit for `account` gives `Unbudgeted`; `spent <= limit` gives
  `Within { remaining: limit - spent }` (spending exactly the limit is `Within`
  with `remaining` zero); otherwise `Over { excess: spent - limit }`. `spent` is
  a positive total.

### ledger-parse

- **C-004** `extract_tags` and tags on entries (`crates/parse/src/tags.rs`, `crates/parse/src/entry.rs`):

  ```rust
  pub fn extract_tags(memo: &str) -> Vec<String>;   // re-exported at the crate root
  ```

  Split `memo` on whitespace. A word starting with `#` yields the tag formed by
  the leading run of ASCII letters, digits, `-` and `_` after the `#`, lowercased.
  A word whose run is empty (`#`, `##x`, `#!`) yields nothing; a word that does
  not start with `#` yields nothing (`a#b`). Duplicates are dropped; first-seen
  order is kept. `parse_entry` sets `Entry.tags = extract_tags(memo)` and leaves
  `Entry.memo` exactly as it parses today (tags stay in the memo text).
  `parse_ledger` gets this through `parse_entry`.

- **C-005** `parse_budget` and two new error variants (`crates/parse/src/budget.rs`, variants in `crates/parse/src/lib.rs`):

  ```rust
  pub fn parse_budget(text: &str) -> Result<Budget, ParseError>;   // re-exported at the crate root
  // added to the existing enum ErrorKind (derive list unchanged: Debug, Clone, PartialEq, Eq):
  //     BadBudget(String),          // the trimmed offending line
  //     DuplicateAccount(String),   // the account name
  ```

  One `account = amount` per line, split at the first `=`, both sides trimmed;
  blank lines and lines whose first non-blank character is `#` are skipped.
  The amount goes through the existing `parse_amount`, so its error is
  `ErrorKind::BadAmount(<trimmed amount text>)`. Errors carry the 1-based line
  number in `ParseError.line`. Failures, checked in this order per line:
  no `=` or an empty account gives `BadBudget(<trimmed line>)`; a bad amount
  gives `BadAmount`; a negative amount gives `BadBudget(<trimmed line>)`; an
  account already present gives `DuplicateAccount(<account>)`. An empty text
  yields an empty `Budget`. The first error wins.

### ledger-report

- **C-006** `monthly_summary` (`crates/report/src/summary.rs`):

  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct MonthlySummary {
      pub period: Period,
      pub income: Amount,     // sum of amounts > 0 in the period
      pub expenses: Amount,   // sum of |amount| for amounts < 0 in the period (positive)
      pub net: Amount,        // income - expenses
      pub entries: usize,     // entries dated in the period, zero amounts included
  }
  pub fn monthly_summary(ledger: &Ledger, period: Period) -> MonthlySummary;
  ```

  An entry belongs to the period when `period.contains(entry.date)`. An empty
  period gives all zeros, `entries == 0`, and `period` echoed back.

- **C-007** `tag_totals` (`crates/report/src/summary.rs`):

  ```rust
  pub fn tag_totals(ledger: &Ledger, period: Period) -> std::collections::BTreeMap<String, Amount>;
  ```

  Signed sum of `Entry.amount` per tag over the entries in the period. An entry
  with several tags counts toward each; untagged entries toward none.

- **C-008** `budget_report` (`crates/report/src/budget.rs`):

  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct BudgetLine {
      pub account: String,
      pub limit: Option<Amount>,   // budget.limit(account)
      pub spent: Amount,           // positive total of the account's expenses in the period
      pub status: BudgetStatus,    // budget.status(account, spent)
  }
  pub fn budget_report(ledger: &Ledger, budget: &Budget, period: Period) -> Vec<BudgetLine>;
  ```

  One line per account that has a limit in `budget` or at least one expense
  (negative amount) in the period; income does not count as spending and does
  not by itself create a line. Lines are ordered by account name (byte order).

- **C-009** `render_budget_report` (`crates/report/src/render.rs`):

  ```rust
  pub fn render_budget_report(period: Period, lines: &[BudgetLine]) -> String;
  ```

  First line `Budget report <period>`. Then one line per `BudgetLine`, in order,
  built as `format!("{:<12} {:>10} {:>10}  {}", account, spent, limit, status)`
  where `spent` and `limit` are first turned into strings with `to_string()`
  (an `Amount`'s `Display` ignores width), `limit` is `-` when `None`, and
  `status` is `ok, <remaining> left` for `Within`, `OVER by <excess>` for
  `Over`, `unbudgeted` for `Unbudgeted`. Every line, the header included, ends
  with `\n`; no lines gives just the header line. Example for March 2024, with
  `food` limit 300.00 spent 250.00, `fun` unbudgeted spent 40.00, `rent` limit
  1200.00 spent 1300.00, `travel` limit 500.00 spent 0:

  ```
  Budget report 2024-03
  food             250.00     300.00  ok, 50.00 left
  fun               40.00          -  unbudgeted
  rent            1300.00    1200.00  OVER by 100.00
  travel             0.00     500.00  ok, 500.00 left
  ```

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | Parse a ledger text and a budget text, run `budget_report` for a month, render it | The text table of C-009, one row per account, accounts sorted | A malformed budget line returns `ParseError` with the 1-based line number (C-005); a malformed ledger line keeps today's behavior |
| S-002 | Tag entries with `#tag` in the memo, then call `tag_totals` for a month | Per-tag signed totals; several tags on one entry each get its amount | A memo with no tags contributes nothing; a month with no entries gives an empty map |
| S-003 | Call `monthly_summary` for a month | Income, expenses, net and entry count for that month only | A month with no entries gives zeros and `entries == 0` |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | Model additions. Covers C-001, C-002, C-003 | `crates/model/src/ops.rs`, `crates/model/src/period.rs`, `crates/model/src/budget.rs` | 1 | — | | pending |
| P2 | Parse additions. Covers C-004, C-005, S-001 (parse side) | `crates/parse/src/tags.rs`, `crates/parse/src/budget.rs`, `crates/parse/src/entry.rs` | 1 | — | | pending |
| P3 | Report additions. Covers C-006, C-007, C-008, C-009, S-001, S-002, S-003 | `crates/report/src/summary.rs`, `crates/report/src/budget.rs`, `crates/report/src/render.rs` | 2 | P1 | | pending |

```mermaid {title="Pipeline waves of the eval feature" desc="Wave 1 runs P1 model and P2 parse in parallel. Wave 2 runs P3 report, which waits for P1."}
graph TD
    subgraph W1["Wave 1 — parallel"]
        P1[P1 model]
        P2[P2 parse]
    end
    subgraph W2["Wave 2"]
        P3[P3 report]
    end
    P1 --> P3
```

**Critical path:** P1 → P3 (bounds wall-clock time)

**Shippable after wave:** 1 — the model additions and the parsers ship on
their own; wave 2 adds the reports.

**Parallelization justification:** P3 calls P1's `Amount` operators, `Period`
and `Budget::status`, which a stub cannot stand in for, so it starts after P1
merges. P2 uses only the data shapes fixed in the contract wave (`Budget.limits`,
`Entry.tags`, the error variants) and runs beside P1.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits stubs and contract tests;
> inside each step the work is Specify → Implement. Tests are written from this
> plan's contracts *before* implementation. **Step feedback** is the only inner
> check: a step that changes behaviour runs the tests it wrote or touched once,
> with the narrowest command it picks (for example `cargo test -p ledger-model`),
> never the whole workspace. The run's two full gates are the integration gate
> and the release gate (`/hex-finalize`).

### Contract wave

- [ ] **Stubs:** every public item of C-001 to C-009 with `unimplemented!()`
  bodies; the data types (`Period`, `Budget`, `BudgetStatus`, `MonthlySummary`,
  `BudgetLine`) carry their final fields and derives; the two new `ErrorKind`
  variants; `mod` and `pub use` lines so every item resolves at the crate root.
  - Files: `crates/model/src/lib.rs`, `crates/model/src/ops.rs`,
    `crates/model/src/period.rs`, `crates/model/src/budget.rs`,
    `crates/parse/src/lib.rs`, `crates/parse/src/tags.rs`, `crates/parse/src/budget.rs`,
    `crates/report/src/lib.rs`, `crates/report/src/summary.rs`,
    `crates/report/src/budget.rs`, `crates/report/src/render.rs`
  - Public API: exactly the signatures of C-001 to C-009
- [ ] **Contract tests:** one integration-test file per crate pinning the
  contracts above from this plan, including the C-009 example and the C-005
  error order.
  - Files: `crates/model/tests/contract.rs`, `crates/parse/tests/contract.rs`,
    `crates/report/tests/contract.rs`
  - Covers: C-001, C-002, C-003, C-004, C-005, C-006, C-007, C-008, C-009, S-001, S-002, S-003

Check: `cargo test --workspace --offline --no-run` compiles.

### Pipeline steps

- [ ] **Step P1.1:** `Amount` arithmetic.
  - Files: `crates/model/src/ops.rs`
  - Covers: C-001
- [ ] **Step P1.2:** `Period`, `Date::period`, `contains`, `next`, `Display`.
  - Files: `crates/model/src/period.rs`
  - Covers: C-002
- [ ] **Step P1.3:** `Budget::limit` and `Budget::status`.
  - Files: `crates/model/src/budget.rs`
  - Covers: C-003
- [ ] **Step P2.1:** `extract_tags`, wired into `parse_entry`.
  - Files: `crates/parse/src/tags.rs`, `crates/parse/src/entry.rs`
  - Covers: C-004
- [ ] **Step P2.2:** `parse_budget` with its error order and line numbers.
  - Files: `crates/parse/src/budget.rs`
  - Covers: C-005, S-001
- [ ] **Step P3.1:** `monthly_summary` and `tag_totals`.
  - Files: `crates/report/src/summary.rs`
  - Covers: C-006, C-007, S-002, S-003
- [ ] **Step P3.2:** `budget_report`.
  - Files: `crates/report/src/budget.rs`
  - Covers: C-008
- [ ] **Step P3.3:** `render_budget_report`.
  - Files: `crates/report/src/render.rs`
  - Covers: C-009, S-001

### Integration and review

- [ ] All pipelines merged; no hub or generated files change (`Cargo.lock` is unchanged, there are no dependencies)
- [ ] Integration gate: `cargo test --workspace --offline` (concurrent with the review)
- [ ] `/hex-review` over the landed range
- [ ] Documentation updates: none

## Dependencies

None. Std only; the build must work with `--offline`.

## Rollback Plan

1. Revert the feature branch merge; the change only adds modules and two enum variants.
2. Run `cargo test --workspace --offline`.

## Risks

| Risk | Mitigation |
|------|------------|
| A pipeline changes a pinned signature | Contract tests from the wave fail; the orchestrator re-briefs on contract drift. |
| `Amount`'s `Display` ignores width in `format!` | C-009 requires `to_string()` before padding. |

## Checklist

### Before Starting

- [x] Spec/ADR approved: not applicable
- [x] Dependencies available: none needed
- [ ] Feature branch resolved (existing non-trunk branch, or `hex/plan-eval-feature` created from the trunk)

### Before PR

- [ ] All tests passing
- [ ] No linting errors
- [ ] Documentation updated
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`, fresh with no cache, plus the project's hooks and lint over the final range
- [ ] No merge conflicts
