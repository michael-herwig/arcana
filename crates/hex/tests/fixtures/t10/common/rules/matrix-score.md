# A score of 6 at scale 5

## Considered Options

::::choice[Which?]{#pick}
:::option{label="A" value=a}
The first option.

- Effect: it applies.
:::

:::option{label="B" value=b}
The second option.

- Effect: it applies.
:::
::::

:::matrix{#m for=pick scale=5}

| Criterion | Weight | a | b |
|---|---|---|---|
| Cost | 0.60 | 6 | 2 |
| Risk | 0.40 | 3 | 4 |

:::
