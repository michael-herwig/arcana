# ADR: idle wake rung for the console

## Metadata

**Status:** Proposed
**Date:** 2026-12-05
**Deciders:** the owner, /hex-architect
**Related:** [probe contracts](adr_0101_probe_contracts.md)

One-way door: two-way, the config key `console.idle_rung`.

## Context

P-1 failed: no wake in 10 runs. The hook launcher of grim never exits 2 and
discards stderr, so an `asyncRewake` entry cannot wake a session.

P-2 passed: 10 of 10 wakes and 10 of 10 re-arms, p95 84 ms against 5 s.

## Decision Drivers

- Wakes an idle session on this client today.
- Risk: the client moves a wait past about 120 s to the background.
- Cost: no change in grim.

## Considered Options

::::choice[Which idle wake rung does the console use in v1?]{#idle-rung}
:::option[I1 Stop hook rewake]{value=i1 effort=M door=two-way}
A Stop hook exits 2 and its stderr wakes the idle session.

- Effect: nothing changes for a session that never idles.
- Con: P-1 had no wake in 10 runs; blocked on a grim change.

```json {title=".claude/settings.json" hl=3}
{
  "Stop": [
    {"type": "command", "asyncRewake": true}
  ]
}
```
:::

:::option[I2 wait call]{value=i2 recommended=true effort=S door=two-way}
The model holds one wait call open; a new inbox item ends it.

- Effect: an idle session answers within one second of an inbox item.
- Pro: P-2 woke 10 of 10 runs and re-armed 10 of 10.
- Con: a wait past about 120 s moves to the background.
- Touches: C-XX01 and `crates/hex/src/console/inbox/mod.rs`.

```toml {title="hex.md › console" hl=2}
[console]
idle_rung = "wait_call"
```
:::

:::option[I3 messaging socket]{value=i3 effort=M door=two-way}
A socket carries the owner's answer into the session.

- Effect: the owner answers through a local socket.
- Pro: P-3 woke 3 of 3.
- Con: needs the hidden flag `--messaging-socket-path`.

```pseudo
on owner_answer(item):
  write socket item
  wake session
```
:::
::::

:::matrix[Idle rung, weighted]{#idle-matrix for=idle-rung}
| Criterion | Weight | i1 | i2 | i3 |
|---|---|---|---|---|
| Wakes an idle session today | 0.35 | 1 | 5 | 4 |
| No hidden client flag | 0.25 | 5 | 5 | 1 |
| Wake latency | 0.15 | 5 | 4 | 5 |
| Cross-platform confidence | 0.25 | 4 | 3 | 2 |
:::

Scores are illustrative; the probe figures in Context are measured.

::::choice[On a platform with no passing run, what is idle_rung?]{#fallback}
:::option[None]{value=a recommended=true}
The row reads none.

- Effect: the owner sees why nothing wakes.

```toml
[console]
idle_rung = "none"
```
:::

:::option[Wait call]{value=b}
The row tries the wait call anyway.

- Effect: a turn may hang.

```toml
[console]
idle_rung = "wait_call"
```
:::
::::

## Decision Outcome

**Recommended Option:** I2 wait call

**Rationale:** It is the only rung with a passing probe and needs no change in grim.

### Consequences

**Positive:**
- No client flag and no grim change: v1 ships on Linux now.

**Negative:**
- The `Stop` `asyncRewake` entry of C-3040 is not built in v1.

**Risks:**
- A client newer than 2.1.337 may change the 120 s move.

**Confirmation:** P-2 re-run on each client upgrade.

## Sub-choices

| Axis | Chosen | Rejected, with reason |
|---|---|---|
| Wake row | shown as none | hidden, the owner cannot see why |
| Probe cadence | each client upgrade | each run, too slow |

## Interface changes

::::interface-change[console.idle_rung, the wake row]{#ic-idle-rung surface=config kind=added compat=compatible option=i2}
| Key | Before | After |
|---|---|---|
| `console.idle_rung` | absent | `wait_call` or `none` |

:::example[Config, idle rung]{#ex-idle-after mode=pseudo side=after shape=config}
```toml
[console]
idle_rung = "wait_call"
```
:::
::::

:::not-verified{#nv-1}
- The config key `console.idle_rung` is read by no shipped code yet.
:::

## Non-Functional Requirements

| Axis | Requirement |
|---|---|
| Performance | wake within one second |
| Scalability | one wait per session |
| Availability | falls back to none |
| Security | not affected |
| Cost | one MCP tool |
| Operability | none names the missing run |

## Validation

- [ ] The P-2 probe passes on each client upgrade.

## Open questions

- [NEEDS CLARIFICATION: does the console show the rung as none or hide the wake row?] Recommended: show none — the owner sees why.
- [NEEDS CLARIFICATION: does a wait past 120 s count as a wake?] Recommended: no — the client moved it to the background.

## Changelog

| Date | Author | Change |
|---|---|---|
| 2026-12-05 | /hex-architect | Amendment: contract decisions |
| 2026-12-05 | the owner | Created |
