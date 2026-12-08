# ADR: Which wake rung does the console use

## Metadata

**Status:** Accepted
**Date:** 2026-12-06
**Deciders:** the owner

## Context

The console cannot wake an idle session today. Probe P-2 woke 10 of 10 runs.

## Decision Drivers

- Wakes an idle session on this client today.
- Needs no change in grim.
- Falls back to a visible "none" where no run passed.

## Considered Options

::::choice[Which rung?]{#rung}
:::option[Wait call]{value=w recommended=true}
The model holds one wait call open.

- Effect: a session answers within one second of an inbox item.
- Pro: ten of ten wakes.
- Con: a long wait moves to the background.
:::

:::option[Stop hook]{value=s}
A Stop hook wakes the session.

- Effect: nothing changes for a session that never idles.
- Pro: no polling.
- Con: blocked on a grim change.
:::

:::option[Messaging socket]{value=m}
A socket carries the answer.

- Effect: the session needs a second listener.
- Pro: no tool call.
- Con: a port to guard.
:::
::::

## Decision Outcome

**Chosen Option:** Wait call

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

## Validation

- [ ] The wait call test passes.

## Open questions

None.

## Changelog

| Date | Author | Change |
|---|---|---|
| 2026-12-06 | the owner | Created |
