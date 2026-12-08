# Executed example without at

## Interface changes

::::interface-change[GET /x]{#ic-x surface=cli kind=added}
The call.

:::example[Run]{#ex-x mode=executed shape=cli exit=0 ev=ev-x}
```console
$ x
```
:::
::::

:::evidence[Ran]{#ev-x level=unit source=ran result=pass covers=ic-x cmd="cargo test x" at=0b9cca7}
Ran.
:::

:::not-verified{#nv-1}
- Nothing else ran.
:::
