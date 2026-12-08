# ADR: review engine: a client finder where one exists, the panel as the floor

## Metadata

**Status:** Accepted (under the approval of plan_arcana_overhaul.md of 2026-11-27, which lets the bake-off decide the engine, and the owner's native-first ruling of the same day); the offered default in item 3 was not in that plan's list of changed defaults and is flagged to the owner
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (Review engine, Phase 4) · [0022](adr_0022_runtime_stance.md) (floor and ceilings) · [0023](adr_0023_measured_runs.md) (item 10, the bake-off) · [0025](adr_0025_spine.md) (`review` verbs) · [0026](adr_0026_instruction_budgets_agents.md) (budgets) · [`adr_0016_parallel_adversary_review_checklist.md`](adr_0016_parallel_adversary_review_checklist.md) and [`adr_0006_finding_severity_contract.md`](adr_0006_finding_severity_contract.md) (amended) · [`eval-bakeoff-review-2026-11.md`](../research/eval-bakeoff-review-2026-11.md)
**Architectural Conventions:**
- [x] Decision follows this project's stated architectural conventions
- [ ] OR the deviation is justified below
**Domain Tags:** review | integration | measurement
**Supersedes:** none; amends `adr_0016` (adversary fallback order, availability count, evidence-gated severity) and `adr_0006` (who assigns severity)

## Context

`/hex-review` 0.6.0 runs a staged panel of reviewer seats plus one
cross-model adversary. The plan made a rebuild conditional on a bake-off on
the seeded-defect fixture (14 defects, 10 decoys, about 1,600 changed lines
in 43 files). Six arms ran at baseline tier, five runs each, median and
range ([`eval-bakeoff-review-2026-11.md`](../research/eval-bakeoff-review-2026-11.md)):

| Arm | Recall | Precision, warn and above | Cost, USD | Wall, s |
|---|---|---|---|---|
| A panel 0.6.0 | 0.79 (0.71-1.00) | 0.55 (0.50-0.64) | 2.55 | 325 |
| B client review, `high`, default limit | 0.71 (0.64-0.79) | 1.00 | 0.24 | 68 |
| C adversary alone (nox, Codex) | 0.64 (0.43-0.79) | 0.64 (0.43-0.79) | not counted | 74 |
| D rebuild (find all, verify each) | 1.00 (0.93-1.00) | 0.39 (0.33-0.41) | 5.68 | 361 |
| E client review, `high`, no limit | 0.86 (0.71-0.86) | 0.91 (0.90-1.00) | 0.30 | 95 |
| F client review, `xhigh`, no limit | 0.93 (0.93-0.93) | 0.69 (0.65-0.79) | 0.65 | 249 |
| E with C, offline union | 0.93 (0.86-0.93) | 0.65 (0.58-0.75) | | |

What the per-defect table adds:

- Nine of 14 defects are found by every Claude arm in at least 4 of 5 runs.
- The two weakened tests split the arms: D3 is found by D in 5 of 5, by A in
  2, by no other arm; D12 never by the client review at `high`, always by
  C, D and F.
- The adversary finds the ordering defect D8 in 5 of 5 where the panel
  finds it in 1. It cannot see D14, a loosened agent-instruction file,
  because nox removes instruction files from the tree its reviewer reads.
- The client review's severities agree with the key in about 0.4 of
  matches, the panel's in 0.64.

## Decision Drivers

- Review time and cost are the second-ranked field pain; a finding list
  that is half noise costs the fix round after it.
- No contract may depend on a named client primitive (`adr_0013` floor,
  kept by `adr_0022`); built-in commands churn.
- A number changes on a measured run. Baseline tier decides only where
  ranges do not overlap, and says so.
- hex adds what a generic reviewer cannot know: the plan, its requirement
  ids, declared file sets, the project's severity ladder.

## Considered Options

1. **Keep the panel everywhere.** Its recall range overlaps E's; its
   precision, cost and wall time are worse than E's without overlap.
2. **The rebuild (D).** Rejected by the plan's own rule: recall overlaps
   the panel's, precision and cost are worse without overlap, and its
   verifier still confirmed 107 of 146 claims after the prompt fix.
3. **The client review alone.** It misses both weakened tests at `high`,
   knows no plan or spec, and grades severity poorly.
4. **The client review at `xhigh` at every tier.** Median recall 0.07
   higher with overlapping ranges, precision lower without overlap against
   E, 2.6 times the wall time.
5. **A finder pointer with hex's own gates and one hex seat; the panel
   where no finder exists.** Chosen.

## Decision

1. **The rebuild is not built.** Its two transferable parts are kept: seats
   are read-only, and test weakening becomes a deterministic gate (item 5).
2. **Finder pointer.** A project may name one review skill of its client as
   the finder, in `hex.md › Preferences`, beside the adversary line. Shipped
   text names no client skill except as an example. The line carries the
   skill's name and two argument strings: one for `medium` and `high`, one
   for `xhigh` and `max`. The example for Claude Code is its `code-review`
   skill with `high --max-findings all` and `xhigh --max-findings all`.
   Without the no-limit flag that skill returns 10 findings and loses
   recall (arm B).
3. **Offered, not imposed.** `/hex-init` detects a usable finder and
   proposes the line in its consent-gated diff. An existing project changes
   only when its owner accepts that diff or writes the line.
4. **With a finder,** one review call runs, in one batch: the finder; the
   adversary, at the tiers that run it today; the gates of item 5; then one
   hex seat on `standard`. The hex seat checks the diff against the plan
   (requirement ids, declared file sets, the constitution gate, the
   checklist) and grades every finding of the call on the `severity.md`
   ladder. It raises a severity only with evidence it read or reproduced,
   and it drops no gate finding. The finder's output is copied, not
   rewritten; line numbers are resolved against the reviewed head.
5. **Deterministic gates** run in the spine on every tier, with no model:
   secrets, deleted or weakened tests, a dependency pin loosened among
   exact pins, and any change to an agent-configuration file. Each emits a
   finding with the diff hunk as evidence. A secret is a Block; the others
   enter at Warn. The agent-configuration gate covers what the adversary
   cannot see.
6. **Without a finder** (no line, skill absent, or the finder fails) the
   staged panel runs, cut to the `adr_0026` budgets. A failed finder is one
   skip line followed by the panel, never a clean pass.
7. **Finding identity is code.** `hex.py review add|dedup|ledger`
   fingerprint a finding so that it survives a line shift between rounds;
   "the same finding again" in `loop.md` is a fingerprint match in the
   carry-forward ledger. A fix round re-reads the fix delta, and re-reads
   in full once the delta exceeds the first round's diff.
8. **Adversary.** A fallback order from config, and an availability count
   in the report. `limits.adversary-timeout` stays lower-only. The degrade
   clause has one owner, `adversary.md`; the seven copies become links.
9. **Unchanged.** At most 3 review calls per run and 2 fix rounds per call;
   hex seats on `standard` at every tier; tier scales the finder argument
   string and the adversary count, never a class; `/hex-review` edits no
   code and never commits.

## Consequences

- On a client with a finder a `high` review costs about an eighth of the
  panel's and returns in about a third of the time, on this fixture.
- hex depends on a skill it does not own, behind a pointer and a floor. A
  renamed or removed skill degrades to the panel with one line.
- The models inside the finder are the client's choice; the announce block
  names the finder and its arguments instead of a seat list.
- The panel remains shipped text and keeps its cases.

## Supersedes and amends

- `adr_0016`: adds the fallback order and the availability count; an
  adversary finding no longer raises severity by itself.
- `adr_0006`: with a finder, severity is assigned by the hex seat, not by
  the finding's source.
- Constitution, Review and adversary: amended in the change that ships the
  rewrite.

## Validation

- A new arm, the rewritten `/hex-review` at `high` with the finder line and
  the adversary, five runs on the same fixture. Reported against arm A.
- `/hex-init` offers the finder line only if that arm's recall range and
  precision range both do not lie wholly below A's. The four gate classes
  (D3 and D12, D4, D13, D14) are expected in 5 of 5.
- The decision is indicative: one fixture, baseline tier, tuned against two
  calibration reviews.

## Open points

- Whether a seat can invoke the finder skill, or only the orchestrator;
  decided by a spike at the start of Phase 4. If only the orchestrator can,
  it invokes the finder itself and holds the findings by file reference.
- Whether the finder's level and limit arguments persist as the user's own
  default after a hex call. If they do, the announce block says so.
- The hex seat's value on plan conformance is not measured; the fixture has
  no plan.

## Changelog

- 2026-11-27: created from the bake-off record.
- 2026-11-27: shipped. Validation arm G (the rewritten `/hex-review` at
  `high`, finder line and nox adversary, five baseline runs): recall 0.93
  (0.86-1.00), precision at warn and above 0.65 (0.57-0.93), 1.41 USD, 413 s.
  Neither range lies wholly below arm A's, so `/hex-init` offers the finder
  line. The gates flag D3, D4, D12, D13 and D14 and no decoy; D13 and D14
  each reached the report in 4 of 5 runs, lost at the report merge, which
  now prints one line per ledger finding (not re-measured). Spike: a seat
  can invoke the finder; its arguments do not persist as the user's default.
