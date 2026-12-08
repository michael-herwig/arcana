# ADR: Measured runs and evals

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day; not yet implemented)
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`../plans/plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (Principles 3, Measurement, Review engine, Phase 1, spike 7) · [`adr_0022_runtime_stance.md`](adr_0022_runtime_stance.md) · [`adr_0024_records_regime.md`](adr_0024_records_regime.md) · [`adr_0025_spine.md`](adr_0025_spine.md) · [`adr_0026_instruction_budgets_agents.md`](adr_0026_instruction_budgets_agents.md) · [`adr_0027_nox_launch_capability_probes.md`](adr_0027_nox_launch_capability_probes.md) · [`adr_0020_fast_path.md`](adr_0020_fast_path.md) and [`adr_0021_contract_fixes.md`](adr_0021_contract_fixes.md) (their measured validation runs in Phase 1) · [`../research/evals-measurement-2026-11.md`](../research/evals-measurement-2026-11.md)
**Architectural Conventions:**
- [x] Decision follows this project's stated architectural conventions (it defines the term the amendment bar already uses)
- [ ] OR the deviation is justified in the Rationale section below
**Domain Tags:** devops
**Supersedes:** none; amends `hex/DESIGN.md` round 25 (the amendment bar) by definition, as stated below

## Context

`hex/DESIGN.md:2619-2621` says that changing a constitution number "takes an
ADR backed by a measured run". The term has no definition and no harness. The
record shows what follows from that.

- One execution mechanism was redesigned four times in five weeks (ADRs
  0002, 0010, 0012, 0013, 0015, 0016, 0020, 0021), each time on one traced
  run or one field report. About 40% of the ADR corpus (120k of 302k words)
  designed machinery that shipped between 08-31 and 09-06 and was deleted by
  ADR 0020 on 10-04. ADR 0020 rests on one 108-transcript run and has no
  recorded validation (`adr_0020_fast_path.md:170`).
- The amendment bar was bent at least seven times: round 1 was edited in
  place; rounds 13 and 15 shipped before their record; round 16 was an owner
  override without measurement (`hex/DESIGN.md:1400-1402`); round 26 waived
  the measured run (`hex/DESIGN.md:2653-2658`, `adr_0021_contract_fixes.md:208-212`);
  the `hex-state.md` body is 18 lines against a 14-line cap; the "frozen v1"
  config vocabulary is v5.
- Every baseline is n=1: 3h06 for a +78/-3 diff (09-05); 30m01s execute plus
  review (09-06); 28.5 h for 28 work packages with 107 sub-agents and 2.46 B
  cache-read tokens (10-03); 36 h wall with 18 h in verify (09-22). No
  measured run exists since the 0.5.1 overhaul (10-04).
- Published variance of agent runs is large. Paired runs need about 28 pairs
  to detect a 25% cost change.
- 8 of 10 skills have no eval case. No skill has an end-to-end test.
- Model routing rests on vendor data from an undisclosed subset (Opus 5.5
  at low effort costs about what Sonnet 5.5 at high does per solved task,
  about $0.11), to be re-measured on Rust and Bazel. Environment overrides
  flatten the ladder silently, and a safety fallback can reroute a seat, so
  the model asked for is not always the model that answered.

The tooling exists. `claude plugin eval` (2.1.269+) runs graded cases with a
no-plugin arm, at most 200 turns and 3,600 seconds per case, and hides
project `.claude/` and rules. Headless `claude -p` takes `--effort`,
`--allowedTools`, `--max-budget-usd` (sub-agent spend counts) and
`--output-format json`; its `result` carries `total_cost_usd` and
`modelUsage`, sub-agents included. Under `-p`, background sub-agents stop
after 10 minutes idle unless `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` is
raised.

## Decision Drivers

- Principle 3 of the plan: a number changes on a defined measured run or on
  a dated owner override.
- A change must be separable from run-to-run noise before it binds.
- Long fan-out runs exceed what `claude plugin eval` can hold.
- Quota is shared and finite: one run used about 30% of a weekly top-plan
  budget.
- Phase 0 edits must not move the baselines they are compared against.

## Considered Options

### Option A: single traced runs, as today

Rejected. Every baseline is n=1 and variance is large, so one run cannot
separate a change from noise. This is the regime under which one mechanism
was redesigned four times in five weeks.

### Option B: public benchmarks only

Rejected. Public repositories leak into training data, and public CI for
skill suites is static only (lint, schema, links). No public suite measures
hex behaviour: plans, gates, review findings, finalize.

### Option C: `claude plugin eval` only

Rejected. It caps a case at 200 turns and 3,600 seconds, so it cannot carry
a 28-work-package fan-out. It hides project `.claude/` and rules, and it
compares only with-plugin against without-plugin. It is kept for triggers
and short phases.

### Option D: decision-grade for every change

Rejected. About 28 pairs, 56 full runs, per question would exhaust the
quota for routine edits. Most changes need a case that stays green, not a
power-sized comparison.

### Option E: no measurement, owner judgement only

Rejected. This is the current state in practice: the bar was bent at least
seven times, and retro findings add rules or nothing (74 ledger rows, 6
fixed, none removed a rule). Owner judgement stays as a dated override, not
the default.

## Decision Outcome

**Chosen Option:** defined measured runs in three tiers, two instruments,
and capped batches.

1. **Measured run.** A measured run is one run of a named fixture against a
   pinned commit of the skill text, on a named harness. It records cost,
   wall time, tokens, model usage (the models that answered, from
   `modelUsage`) and outcome. The record is stored with its inputs: fixture,
   commit, harness, flags, model, effort and case. A run that lacks any of
   these is not a measured run.
2. **Tiers.**
   - Smoke: 1 run. Shows that the fixture, harness and case run end to end.
     It justifies no number and no comparison.
   - Baseline: 5 runs. Gives a range per metric for one version. It
     justifies recording the current state and checking whether a recorded
     number sits inside the observed range. Five runs give a range, not a
     proof. A baseline of two versions justifies a change only when their
     ranges do not overlap, and the change is then marked indicative.
   - Decision-grade: paired runs on the same fixture, the count sized by
     power; about 28 pairs to detect a 25% cost change. Cost is tested as a
     difference; quality as non-inferiority on a fixed case set. It
     justifies changing a constitution number where the ranges overlap.
3. **Amendment bar.** A number in the constitution changes only on a
   measured run whose record states its tier (item 2 says what each tier
   justifies), or on a dated owner override recorded as such. An override is never described as a measurement. The
   width change of ADR 0022 is recorded as an override.
4. **Runtime flip.** The Phase 7 decision to make the native driver the
   default on Claude Code rests on baseline-tier runs. It decides on large
   effects only and is marked indicative.
5. **Baseline commit.** Baselines run in a worktree at `da5ee2c`, the 0.6.0
   text, so Phase 0 edits do not move them.
6. **Fixtures.** `hex/evals/` (not a bundle member) holds a Rust workspace
   with an approved three-pipeline plan and hidden tests, and a
   seeded-defect review fixture, with `cases/`, `run.py` and `report.py`
   (the comparer).
7. **Instruments.** `claude plugin eval` runs trigger cases and short
   phases. The headless harness runs long runs: `claude -p`, JSON result,
   `--max-budget-usd`, an explicit allow list, and the background wait
   ceiling lifted.
8. **Budget caps** (USD equivalent, per batch): smoke 30, baseline 300,
   review bake-off 150, native comparison 300 (run in Phase 4); 780 in
   total. Each run carries `--max-budget-usd` within its batch cap. A batch
   that would exceed its cap stops and is reported.
9. **Baseline content.** The Phase 1 baseline records, beside the fields of
   item 1: gate time share, worker sleep and poll calls, and adversary
   availability as a count (63% in the field today). A guard
   against sleeping and polling is added only if that count stays above zero
   under the driver (ADR 0022).
10. **Review bake-off.** On the seeded-defect fixture, four arms: the 0.6.0
    panel, the built-in `/code-review`, the nox adversary, and the rebuilt
    engine (partitioned find with a ruled-out list, then a fresh-context
    verifier per finding). The rebuild replaces the panel only if it wins.
    Round 25's review counts stay until measured.
11. **Cases before rewrites.** Each skill rewrite starts by writing that
    skill's pre-rewrite cases. They pass on the old text and on the new
    text.

### Consequences

**Positive:**

- "Measured run" has a definition that a reviewer can check against a
  stored record.
- ADR 0020 and ADR 0021 get their missing validation: ADR 0021's measured
  run is the Phase 1 baseline.
- Retro findings can land as eval cases, and prior green cases replay
  before a skill edit is accepted.
- The bake-off feeds the re-pricing of the ADR 0001 ladder.

**Negative:**

- Measurement spends quota: up to 780 USD equivalent across the batches,
  over several weekly windows.
- A decision-grade question costs about 56 runs.
- The baseline tier cannot detect small effects.
- Fixtures and the harness are new code.

**What changes for users:** nothing ships to users from `hex/evals/`.
The Phase 7 default ("the native driver becomes the default on Claude Code
if it measures better") is gated by this ADR. A changed constitution number
names its run or its override.

## Supersedes and amends

- Supersedes no ADR. The plan's table of replaced rules lists no
  measurement rule; the bar "stays and gets a definition".
- Amends `hex/DESIGN.md:2619-2621` (round 25, "Changing one takes an ADR
  backed by a measured run") by defining the measured run and its tiers, and
  adding the dated owner override as the only other route.
- Relates to `hex/DESIGN.md:2653-2658` (round 26 waiver) and
  `adr_0021_contract_fixes.md:208-212`: the follow-up run is the Phase 1
  baseline. `hex/DESIGN.md:1400-1402` (round 16) is the precedent for an
  override; from now on such an override is dated and recorded as such.
- `hex/DESIGN.md` is not edited now; the Phase 2 constitution carries this
  rule (ADR 0024).

## Validation

- [ ] Phase 1 exit: five baseline runs at `da5ee2c` and the four review
  arms are recorded as measured runs per item 1; ADR 0020's numbers sit
  inside the observed range, or the deviation is recorded.
- [ ] Every batch stayed within its cap, or its stop was reported.
- [ ] The baseline record holds gate time share, worker sleep and poll
  calls, and adversary availability.
- [ ] Phase 4 exit: the native path compared with the baseline.
- [ ] Each skill rewrite in Phases 3 to 5 shows its cases green before and
  after.

## Open points

- Spike 7 (Phase 1): `claude plugin eval` loading a grim-installed skill
  directory. Fallback: all cases run on the headless harness.
- Spike 1 (gate for Phase 4): whether `claude -p` can start `hex-drive` by
  allow rule, and the headless wait ceiling. Fallback: launch by
  `scriptPath` from the project install, interactive use only. How the
  native comparison runs on that fallback is not decided here.
- Not a spike, left to Phase 1: the quality score per fixture, the
  non-inferiority margin, and the pair count. The 28-pair figure rests on an
  assumed variance and is recomputed from the baseline spread.

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | Michael Herwig / Claude | Initial record from the approved overhaul plan |
