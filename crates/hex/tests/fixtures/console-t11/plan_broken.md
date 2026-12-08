# Plan: A source Mermaid rejects

## Status

- State:   planning
- Tier:    low
- Updated: 2026-12-07
- Next:    /hex-plan

---

## Objective

The server reads this diagram and draws nothing wrong; the engine rejects it, so the block shows the parse pill.

```mermaid {#broken title="Wrong arrow"}
flowchart TD
  A[Start] --> B[Next]
  B --> C[Fine]
  C -> D[Wrong arrow]
```
