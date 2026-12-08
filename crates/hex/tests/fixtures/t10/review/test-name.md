# Review: cited test names

## Black-box review

- Base: `0641ad8`
- Head: `981bc91`

Three cited tests: one that exists, one that only a note names, one that no
file names.

::::interface-change[GET /state]{#ic-state surface=gate-http kind=added}
The route returns the state of the gate.
::::

:::evidence[Test that exists]{#ev-exists level=black-box source=cited result=unknown covers=ic-state test=state_route_answers_ok}
The test file names it.
:::

:::evidence[Name only in a note]{#ev-note level=black-box source=cited result=unknown covers=ic-state test=only_named_in_agents_notes}
Only a file under the agent home names it.
:::

:::evidence[Name as a body line]{#ev-body level=black-box source=cited result=unknown covers=ic-state}
Test: origin::absent_test
:::

:::not-verified{#nv-1}
- Nothing ran.
:::
