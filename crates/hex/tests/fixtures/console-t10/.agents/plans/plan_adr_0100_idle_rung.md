# Plan: the idle wake rung

## Status

- State:   review
- Tier:    medium
- Tier-grammar: 5
- Updated: 2026-12-06
- Next:    /hex-review

---

## Overview

**Status:** In Review
**Date:** 2026-12-06
**Related ADR:** [the idle wake rung](../adrs/adr_0100_idle_wake_rung.md)
**Program:** [the probes program](plan_program.md)

## Objective

Build the wait-call rung and show its state in the console.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| W1 | Covers C-1011 (wait call) | `src/wait/` | 1 | — | | merged |
| W2 | Covers C-1012 (wake row) | `src/row/` | 2 | W1 | review | ready |

## Implementation Steps

- [ ] **Step W1.1:** Hold one wait call open.
  - Files: `src/wait/call.rs`
  - Covers: C-1011
- [ ] **Step W2.1:** Show the wake row.
  - Files: `src/row/mod.rs`
  - Covers: C-1012

## Interface changes

::::interface-change[console.idle_rung, the wake row]{#ic-plan-idle-rung surface=config kind=added compat=compatible}
| Key | Before | After |
|---|---|---|
| `console.idle_rung` | absent | `wait_call` or `none` |

:::example[Config, idle rung]{#ex-plan-idle-after mode=pseudo side=after shape=config}
```toml
[console]
idle_rung = "wait_call"
```
:::
::::

:::not-verified{#nv-plan-1}
- No shipped code reads `console.idle_rung` yet.
:::
