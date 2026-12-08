# Review: evidence that breaks the model

## Black-box review

- Base: `0641ad8`
- Head: `981bc91`

Four faults: a planned pass, a ran result of unknown, an executed example
with no `at`, and no `not-verified` block.

::::interface-change[GET /state]{#ic-state surface=gate-http kind=added}
The route returns the state of the gate.

:::example[State call]{#ex-state mode=executed side=after shape=http exit=0 ev=ev-state-ran}
```http
GET /state HTTP/1.1
```
:::
::::

:::evidence[Planned yet passing]{#ev-state-planned level=black-box source=planned result=pass covers=ic-state test=state_route_answers step=D1.1}
A planned block may only say not-run.
:::

:::evidence[Ran yet unknown]{#ev-state-ran level=black-box source=ran result=unknown covers=ic-state cmd="curl http://127.0.0.1/state" at=981bc91}
A ran block must say pass or fail.
:::
