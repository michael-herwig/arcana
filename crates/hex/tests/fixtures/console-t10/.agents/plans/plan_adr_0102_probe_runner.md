# Plan: the probes track

## Status

- State:   executing
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    /hex-execute .agents/plans/plan_adr_0102_probe_runner.md

---

## Overview

**Status:** In Progress
**Date:** 2026-12-05
**Related ADR:** [the probe contracts](../adrs/adr_0101_probe_contracts.md)
**Program:** [the probes goal](../goals/probes.md)

## Objective

Build the probe runner and the probes that exercise it.

## Component Contracts

### C-1011 Probe registry {#c-1011}

Each probe registers under one name.

### C-1012 Probe result {#c-1012}

Each probe returns one result record.

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| Q1 | Covers C-1011 (registry) | `src/registry/` | 1 | — | | merged |
| Q3 | Covers C-1012 (result) | `src/result/` | 1 | — | | merged |
| Q5 | Covers C-1011, C-1012 (runner) | `src/runner/` | 2 | Q1, Q3 | review | merged |

## Implementation Steps

- [ ] **Step Q5.1:** Run one probe.
  - Files: `src/runner/run.rs`
  - Covers: C-1011
- [ ] **Step Q5.2:** Run every probe.
  - Files: `src/runner/all.rs`
  - Covers: C-1012
