# ADR: Fixture decision with options

## Metadata

**Status:** Proposed
**Date:** 2026-12-05
**Deciders:** fixture
**Domain Tags:** frontend

## Context

An ADR whose options carry anchors.

## Considered Options

### Option 1: Poll

Poll the server every second.

### Option 2: Push {#option-2}

Push over a WebSocket.

### Option 3: Long poll

Hold the request open.

## Decision Outcome

Chosen option: "Option 2", because it needs no polling.

## Contracts

### C-3022 Anchor

Anchors address the record's projection. Linked from the pipelines plan.
