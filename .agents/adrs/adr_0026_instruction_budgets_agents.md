# ADR: Instruction budgets and generated agent definitions

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day; not yet implemented)
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`../plans/plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (components "Instruction budgets", "Retro", "Discuss"; Phase 5; spike 5) · [`adr_0022`](adr_0022_runtime_stance.md) (runtime stance) · [`adr_0023`](adr_0023_measured_runs.md) (measured runs and evals) · [`adr_0024`](adr_0024_records_regime.md) (records regime) · [`adr_0025`](adr_0025_spine.md) (spine) · [`adr_0027`](adr_0027_nox_launch_capability_probes.md) (nox launch and capability probes)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified below (agent artifacts ship as an opt-in ceiling beside the portable brief; a budget gains a CI check)
**Domain Tags:** infrastructure | devops
**Supersedes:** none; continues `adr_0014`, amends `adr_0001` and `adr_0017` in part, as stated below

## Context

hex carries its mechanisms in prose that a model runs by hand. The anatomy
track ([`hex-anatomy-2026-11.md`](../research/hex-anatomy-2026-11.md))
measured it:

- 107.6k words of markdown in 70 files. Words loaded before work starts:
  hex-execute 17.7k, hex-review 15.0k, hex-discuss 13.7k, hex-finalize 10.6k;
  hex-plan 3.9k (14k to 24k with tier files), hex-architect 5.8k (15k to 25k).
- Three SKILL.md files exceed 500 lines at `da5ee2c` (hex-architect 504,
  hex-init 549, hex-review 564). Seven exceed 20 KB; the plan's diagnosis
  counts six past the 5,000-token line.
- 874 "never" (8.1 per 1,000 words; 57 in hex-discuss's 3.8k words).
  346 contract-id mentions, 95 unique, two defined only in plans.
- hex-plan and hex-architect share about 40% of their text; their
  `tier-max.md` files are 78% to 85% the same.
- Churn, as rewrites of a file's own size: `protocol.md` 6.4, `decompose.md`
  13.7, `resources.md` 13.6, hex-execute's SKILL.md 7.5.

The diet of `adr_0014` did not hold. Shipped markdown went from 61.5k words
(2026-08-01) to 129.9k (2026-10-01) and is 107.6k now. Its target (C-975)
missed three rows: `/hex-review` 72.0%, `/hex-plan` 70.5%, `coordinator`
70.5%. `hex/DESIGN.md:2052-2053` records why: "Nothing enforces it — the
budget is a review criterion". The review track
([`review-verify-land-learn-2026-11.md`](../research/review-verify-land-learn-2026-11.md))
adds that rules are advice: a context file raised cost about 20% with no
significant gain in resolution, and the vendor removed over 80% of its system
prompt with no measured loss.

Compaction sets a hard limit. After compaction only the first 5,000 tokens of
each invoked skill come back (25k shared across skills); tier files opened
with Read do not
([`authoring-guidance-2026-11.md`](../research/authoring-guidance-2026-11.md),
[`context-memory-2026-11.md`](../research/context-memory-2026-11.md)). A cap
or halt below that line is lost on exactly the long runs that need it. The
current prompting guidance calls skills written for older models often too
prescriptive and says "never" is read as absolute, so each needs scope and
reason. Instruction sets grow about 4.7 instructions per commit; a
reason attached to a rule slows that growth.

The worker side has three gaps:

- Returns have no cap (`hex-core/references/workers.md:43-44`, rule 6). At 2x
  to 4x width the returns dominate the lead's context; the field condenses
  them to 1k to 2k tokens plus file references (C1).
- No brief names a place to write. Research workers of the overhaul round
  left stray files in temporary directories despite a read-only rule (plan,
  Appendix B).
- Effort is not set per spawn. Claude Code defaults current models to medium
  effort, and medium makes long agentic tasks stop and check in
  ([`model-effort-routing-2026-11.md`](../research/model-effort-routing-2026-11.md)).
  The Agent tool takes `effort` per spawn since 2.1.292; `models.md:50-53` at
  `da5ee2c` still said it does not.

Workers inherit the whole CLAUDE.md hierarchy unless an agent definition sets
`omitClaudeMd`; that cost scales with width, but such a worker also loses the
project's push and state rules. A read-only reviewer has no shell, so its
brief is passed inline. grim 0.17 ships an `agent` kind: one `.md` per agent, a `claude.*`
key set including `effort`, `tools` and `omit-claude-md`, and `model` passed
verbatim with no alias translation; 12 targets render agents and 7 decline.

## Decision drivers

- What a model must obey survives compaction.
- A budget nobody checks regrows.
- Absolutes without scope degrade output on current models.
- The lead's context stays bounded as width rises.
- No shipped file names a literal model (`hex/DESIGN.md:237-238`); model
  names churn quarterly (`adr_0001`).
- The brief works where no agent kind renders.
- Each skill is rewritten once, so its budget is known first.

## Considered options

**(a) Another one-time diet without enforcement.** Rejected. It is what
`adr_0014` did; the text regrew from 61.5k to 129.9k words and three targets
missed, with "nothing enforces it" written into the constitution.

**(b) Hand-written agent files with literal model names.** Rejected. grim
passes `model` verbatim, so a literal name is wrong on other vendors' clients
and stale at the next model release. It breaks the no-literal-model rule and
copies each role beside `workers/*.md`.

**(c) `omitClaudeMd` for every worker.** Rejected. It cuts the per-worker
tax, but a builder or reviewer then loses the project's push and state
rules. Each brief would have to restate them, which is the copying this ADR
removes.

**(d) Merge hex-plan and hex-architect into one skill.** Rejected. The
overlap is in the tier files (78% to 85% at `tier-max`, about 40% overall).
hex-architect's SKILL.md alone (504 lines, 3,808 words) is already over the
budget; one body for both modes would be further over, and would merge two
lifecycle modes the plan keeps. One source for the tier files removes the
duplicate without that cost.

**(e) No budgets; rely on larger context windows.** Rejected. The window
does not change what returns after compaction (5,000 tokens per skill).
Large irrelevant context measurably hurts (C1), and more instruction text
bought no measured gain (E3b).

## Decision

1. Every SKILL.md is at most 500 lines and at most 5,000 tokens. Its caps
   and halts are in its first 100 lines, so they are inside what returns
   after compaction.
2. "never" appears only with its scope and its reason.
3. A contract id appears only where a test or a lint reads it.
4. `hex.py kb lint` checks these budgets and runs in CI through
   `task hex:verify`. It reports only until Phase 5; from the Phase 5 exit it
   fails the build.
5. A worker return is bound to a schema and capped at about 2,000 tokens
   plus file references.
6. Every brief names a writable scratch directory.
7. Worker roles are generated as grim `agent` artifacts from
   `hex/hex-core/references/workers/*.md` (output `hex/agents/*.md`) and ship
   in the opt-in bundle `hex-native`. Without them, the brief carries the
   role text from the same source.
8. Model and effort are passed on every spawn from `hex.py config resolve`.
   No shipped file names a model; effort is never left to the client
   default.
9. `claude.omit-claude-md` is set only for roles that need no project rules:
   `explorer` and `researcher`.
10. A read-only reviewer seat gets its brief inline, since it has no shell
    to run the spine.
11. The tier files of hex-plan and hex-architect have one source.
12. Each skill is rewritten exactly once, in the phase where its mechanism
    lands, and to these budgets. The rewrite starts with that skill's
    pre-rewrite cases (`adr_0023`) and deletes the prose it replaces.
13. An accepted retro finding lands as a code check, an eval case, a scoped
    rule or a deletion, never as one more absolute.
14. hex-discuss carries a total question budget per discussion.

## Consequences

**Good.**

- Caps and halts survive compaction by position.
- From Phase 5 a budget breach fails CI, so regrowth shows per commit.
- Role text has one source for both paths, agent artifact and brief.
- Returns are bounded and detail stays in files, so width does not flood the
  lead.
- The effort ladder holds on every spawn; no client default flattens it.

**Bad.**

- Every skill is cut to fit, and a cut can drop behaviour. The pre-rewrite
  cases guard that; 8 of 10 skills have none today.
- Generated agents add a build step and a second bundle to keep in step.
- Until Phase 5 the lint only reports, so a Phase 3 or 4 rewrite can pass CI
  over budget.
- `explorer` and `researcher` lose project rules by design, so their briefs
  must carry any rule they need.

**For users** (from the plan's "Defaults that change").

- `hex` installs as today. Agent definitions come only with the opt-in
  `hex-native` bundle, which needs grim 0.17 or later.
- Every hex spawn sets effort explicitly, so cost follows the resolved
  ladder, not the client's medium default.
- The `hex-state` rule shrinks to at most 10 lines once the spine and guards
  carry the detail.

## Supersedes and amends

| Record | Change |
|---|---|
| `adr_0014` | Continued. Its "Load only what runs" rule stays; budgets gain the CI check its round lacked. No part is reversed. |
| `adr_0001` | Amended in part. Effort per spawn exists and is always set, with model and effort from `config resolve` (decision 8). The re-pricing of the ladder waits for the review bake-off and is not decided here. |
| `adr_0017` | Amended in part: one source for the tier files of hex-plan and hex-architect (decision 11). The five-tier grammar is unchanged. |
| `hex/DESIGN.md:2052-2053` | "Nothing enforces it" is replaced by `kb lint` in CI. |
| `hex/DESIGN.md:355-357` | "markdown prompt blocks ... not shipped agent artifacts" stays as the floor; generated agent artifacts are an opt-in ceiling beside it. |
| `hex/DESIGN.md:237-238` | Upheld and made checkable: no literal model in a shipped file. |
| `hex/DESIGN.md:763-771` | The rule-body cap of at most 14 lines (`adr_0009`) goes to at most 10 once spine and guards carry the detail. |
| `hex/DESIGN.md:656` | Stale rationale ("condensed first at compaction"); the mechanism is the 5,000-token re-attach. The rule-over-skill choice holds. |

`hex/DESIGN.md` is frozen in this phase; the Phase 2 constitution
(`adr_0024`) carries these positions.

## Validation

- Phase 2 exit: `hex.py kb lint` exists, runs in CI and is green in report
  mode.
- Phase 3 exit: the rewritten skills (hex-finalize, hex-init, hex-plan,
  hex-architect) pass their cases; the prose they replace is deleted.
- Phase 5 exit: budgets are enforced in CI (a breach fails
  `task hex:verify`), and each rewritten skill's cases are green before and
  after its rewrite.
- `grim build` passes for every generated agent artifact.

## Open points

- **Spike 5.** Whether `claude.omit-claude-md`, tool limits and `agentType`
  arrive through a grim agent, and whether per-spawn model and effort take
  precedence over the definition. Fallback: the brief carries the role text
  and no agent artifact is relied on.
- The value of the hex-discuss question budget is set in its Phase 5
  rewrite.
- How `kb lint` counts tokens and recognises a cap, a halt and a scoped
  "never" is settled when it is written in Phase 2.

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | overhaul lead | Initial record, from the approved plan |
| 2026-11-27 | overhaul lead | Shipped: generated agents in `hex-native`, budgets in `kb lint` behind `--strict-budgets`. The reviewer role keeps a shell to reproduce a finding; item 10 holds for its brief, passed inline. The description cap is the platform limit of 1,024 characters |
