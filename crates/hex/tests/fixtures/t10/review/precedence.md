# Review: confidence precedence

## Black-box review

- Base: `@BASE@`
- Head: `@HEAD@`

One change has a pass at an older commit, the other a fail and a pass at Head.

::::interface-change[Old route]{#ic-old surface=gate-http kind=changed}
The route was checked once, before the source changed.
::::

::::interface-change[Both route]{#ic-both surface=gate-http kind=changed}
The route was checked twice at Head, once failing and once passing.
::::

:::evidence[Ran at an older commit]{#ev-old level=black-box source=ran result=pass covers=ic-old cmd="cargo test old_route" at=@OLD@}
The source changed after this run.
:::

:::evidence[CI failed at Head]{#ev-fail level=black-box source=ci result=fail covers=ic-both run=101 at=@HEAD@}
The first run failed.
:::

:::evidence[CI passed at Head]{#ev-pass level=black-box source=ci result=pass covers=ic-both run=102 at=@HEAD@}
The second run passed.
:::
