# ADR: probe contracts

## Metadata

**Status:** Accepted
**Date:** 2026-12-01
**Deciders:** fixture
**Domain Tags:** probes

## Context

Probes need a registry and a result record. The discussion is [the probes discussion](../discussions/probes.md).

## Decision Outcome

Chosen option: "Option 1: one registry".

## Contracts

**C-1011 Probe registry.** Each probe registers under one name.

**C-1012 Probe result.** Each probe returns one result record.
