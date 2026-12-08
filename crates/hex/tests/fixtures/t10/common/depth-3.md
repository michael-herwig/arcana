# A choice at depth 3

:::::choice[Which?]{#pick}
::::option{label="Yes" value=y recommended=true}
Body of the first option.

- Effect: it applies.

:::compare{#cmp label="Before and after"}
```toml
x = 1
y = 1
z = 1
```

```toml
x = 2
y = 2
z = 2
```
:::
::::

::::option{label="No" value=n}
Body of the second option.

- Effect: it applies.
::::
:::::
