# Authored ids beside a choice

::::choice[Which?]{#idle-rung}
:::option{label="Yes" value=y}
The first option.

- Effect: it applies.
:::

:::option{label="No" value=n}
The second option.

- Effect: it applies.
:::
::::

:::tabs{#rung-l3}
```toml
x = 1
```

```toml
x = 2
```
:::

:::tabs{#idle-rung-2}
```toml
x = 1
```

```toml
x = 2
```
:::

:::tabs{#idle-free}
```toml
x = 1
```

```toml
x = 2
```
:::
