# A YAML source with an anchor and an alias

:::formats{#cfg label="Config"}
```yaml
base: &b
  retries: 3
other: *b
```
:::
