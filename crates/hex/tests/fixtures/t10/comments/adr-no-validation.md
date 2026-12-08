# ADR: A new proposal without a Validation section

## Metadata

**Status:** Proposed
**Date:** 2026-12-06
**Deciders:** the owner

## Context

The console cannot wake an idle session today.

## Decision Drivers

- Wakes an idle session on this client today.
- Needs no change in grim.

## Considered Options

::::choice[Which rung?]{#rung}
:::option[Wait call]{value=w recommended=true}
The model holds one wait call open.

- Effect: a session answers within one second of an inbox item.
:::

:::option[Stop hook]{value=s}
A Stop hook wakes the session.

- Effect: nothing changes for a session that never idles.
:::
::::

## Decision Outcome

**Recommended Option:** Wait call

**Rationale:** It is the only rung with a passing probe.

### Consequences

**Positive:** v1 ships on Linux now.

**Negative:** the Stop hook entry is not built in v1.

**Risks:** a newer client may change the wait limit.

## Non-Functional Requirements

| Axis | Requirement |
|---|---|
| Performance | wake within one second |
| Scalability | one wait per session |
| Availability | not affected |
| Security | not affected |
| Cost | one MCP tool |

## Open questions

None.

## Changelog

| Date | Author | Change |
|---|---|---|
| 2026-12-06 | the owner | Created |
