# Review: a hostile test value

## Black-box review

- Base: `0641ad8`
- Head: `981bc91`

The test value below is shell text, which the name check must refuse.

::::interface-change[GET /state]{#ic-state surface=gate-http kind=added}
The route returns the state of the gate.
::::

:::evidence[Hostile value]{#ev-hostile level=black-box source=cited result=unknown covers=ic-state test="--output=/tmp/x; rm -rf ."}
The value is data and never reaches a command line.
:::

:::not-verified{#nv-1}
- Nothing ran.
:::
