# Plan: Console fixture with pipelines

## Status

- State:   executing
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    /hex-execute .agents/plans/plan_pipelines.md

---

## Overview

**Status:** In Progress
**Date:** 2026-12-05
**Related ADR:** [the options ADR](../adrs/adr_0099_options.md)

## Objective

Exercise pipelines, steps, ids and a marker. See [the anchor contract](../adrs/adr_0099_options.md#c-3022-anchor)
and [a decision option](../adrs/adr_0099_options.md#option-2).

## Component Contracts

### C-001 Wiring {#c-001}

The console starts and serves one record.

### C-002 Fan-out

Every subscriber sees every change.

### S-001 First open

The owner opens a record and sees its header.

[NEEDS CLARIFICATION: which port does the console bind?] Recommended: an ephemeral one — no fixed port.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | Covers C-001, S-001 (render) | `src/render/` | 1 | — | | pending |
| P2 | Covers C-002 (inbox) | `src/inbox/` | 1 | — | hard | merged |
| P3 | Covers C-002 (views) | `src/views/` | 2 | P1, P2 | review | pending |

```mermaid {title="Fixture pipeline dependencies" desc="Pipelines P1 render and P2 inbox have no dependencies. Pipeline P3 views depends on both."}
graph TD
    P1[P1 render]
    P2[P2 inbox]
    P3[P3 views]
    P1 --> P3
    P2 --> P3
```

## Implementation Steps

- [ ] **Step P1.1:** Parse the record.
  - Files: `src/render/parse.rs`
  - Covers: C-001
- [ ] **Step P1.2:** Render the header.
  - Files: `src/render/header.rs`
  - Covers: C-001, S-001
- [x] **Step P2.1:** Fan out changes.
  - Files: `src/inbox/mod.rs`
  - Covers: C-002
- [ ] **Step P3.1:** Compose the typed view.
  - Files: `src/views/mod.rs`
  - Covers: C-002
