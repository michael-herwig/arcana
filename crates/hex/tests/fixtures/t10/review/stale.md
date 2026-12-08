# Review: freshness of a record

## Black-box review

- Base: `@BASE@`
- Head: `@HEAD@`

A review record that ages only when a path other than itself changes.

::::interface-change[GET /state]{#ic-state surface=gate-http kind=added}
The route returns the state of the gate.
::::

:::not-verified{#nv-1}
- Nothing ran.
:::
