# Ran evidence with an unknown result

## Interface changes

::::interface-change[GET /x]{#ic-x surface=cli kind=added}
The call.
::::
:::evidence[Ran]{#ev-x level=unit source=ran result=unknown covers=ic-x cmd="cargo test x" at=0b9cca7}
Unknown.
:::

:::not-verified{#nv-1}
- Nothing else ran.
:::
