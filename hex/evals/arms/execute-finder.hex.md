# hex — swarm memory

Maintained by the hex skills. Small by contract: pointers and
preferences, not copies.

## Pointers

- Verification: `CLAUDE.md` — run `cargo test --workspace --offline`.
- Plan / ADR conventions: plans in `.agents/plans/`. Shipped hex templates are the fallback.
- Worktrees: default `.agents/worktrees/`.
- Build jobs: `4` — live pipelines × jobs per pipeline stay within it.
- Hub files: `Cargo.lock` — regenerate at integration only.

## Preferences

```yaml
# hex config, vocabulary v6. Unknown keys warn once and are ignored.
finder:
  skill: code-review
  high: "high --max-findings all"
  xhigh: "xhigh --max-findings all"
```

## Memory

- Active plan: `.agents/plans/plan_eval_feature.md` (phase: plan-approved).
