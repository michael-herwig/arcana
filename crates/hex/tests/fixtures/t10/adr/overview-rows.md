# ADR: Two open choices, one open marker and nine agent defaults

## Metadata

**Status:** Proposed
**Date:** 2026-12-06
**Deciders:** the owner

## Context

The overview of this record lists three questions that wait for the owner.

## Considered Options

::::choice[Which rung does the console use?]{#rung}
:::option[Wait call]{value=w recommended=true}
The model holds one wait call open.

- Effect: a session answers within one second of an inbox item.
- Pro: ten of ten wakes.
:::

:::option[Stop hook]{value=s}
A Stop hook wakes the session.

- Effect: nothing changes for a session that never idles.
- Pro: no polling.
:::
::::

## Decision Outcome

**Recommended Option:** Wait call

**Rationale:** It is the only rung with a passing probe.

## Sub-choices

| Axis | Chosen | Rejected, with reason |
|---|---|---|
| Highlighter | syntect | tree-sitter, larger binary |
| YAML | yaml_serde | serde_yaml, deprecated |
| Diff | similar | diff-match-patch-rs |
| Option form | container | a second directive |
| Previews | formats attribute | nested formats |
| Review name | review | exhibit |
| Producer | authored directives | computed view |
| Finding growth | optional fields | new classes |
| Line comments | derived range | stored field |

## Open questions

::::choice[What does the fallback rung read on a platform with no run?]{#fallback}
:::option[None]{value=n recommended=true}
The row reads none.

- Effect: the owner sees why nothing wakes.
:::

:::option[Wait call]{value=w}
The row tries the wait call anyway.

- Effect: a turn may hang.
:::
::::

[NEEDS CLARIFICATION: does the console show the rung as none or hide the wake row?] Recommended: show none — the owner sees why.
