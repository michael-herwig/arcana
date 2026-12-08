# A winner that is not the chosen option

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

:::matrix{#m for=pick}

| Criterion | Weight | a | b |
|---|---|---|---|
| Cost | 0.50 | 3 | 5 |
| Risk | 0.50 | 3 | 4 |

:::

## Decision Outcome

**Chosen Option:** a
