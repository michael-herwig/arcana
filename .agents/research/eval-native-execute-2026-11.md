# Research: native and degraded execute against the 0.6.0 baseline

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** adr_0023 item 4 (runtime flip, Phase 7), the Phase 4 exit of plan_arcana_overhaul
**Method:** three baseline-tier batches of five runs (adr_0023) through hex/evals/run.py against the cap `native`, after one smoke run per arm; every metric re-derived from the kept transcripts by the same script for all four sets, and ranges compared pairwise by script

## Setup

Fixture `exec-rust` and prompt `/hex-execute .agents/plans/plan_eval_feature.md` as in `eval-baseline-execute-2026-11.md`: 3 pipelines, 9 steps with the contract wave, 16 hidden tests. Main loop Opus at effort high, run ceiling 25 USD, Claude Code 2.1.332, skill text commit a71584e for the three new arms. The 0.6.0 set is the five runs of commit da5ee2c recorded earlier the same day; its harness version and run ceiling (30 USD) differ, its flags do not.

- **B**, the 0.6.0 text: no `hex-drive` workflow, no finder; review is the panel.
- **G**, degraded: current text, the lead follows `hex.py next` in batches and spawns agents itself (case `execute-plan`).
- **N**, native: current text with the saved `hex-drive` workflow and its spine permission (case `execute-plan-native`). The fixture has no `finder` key, so the review is the panel.
- **F**, native with a finder: as N, plus a `finder` key at config vocabulary v6 in `hex.md` (skill `code-review`, arguments `high --max-findings all` and `xhigh --max-findings all`), committed into the run repository before the run (case `execute-plan-native-finder`).

Arms ran one after another (N, then G, then F), 53 to 58 minutes each, never at the same time. Load average sampled at the start and the end of the series was 1.0 to 2.0; other sessions on the machine were not controlled, so wall time carries noise.

## Results

Median, with min to max in brackets. All 20 runs of the four sets are measured; all ended with outcome success.

| Metric | B 0.6.0 | G degraded | N native | F native + finder |
|---|---|---|---|---|
| Cost, USD | 6.82 (6.30 to 11.20) | 6.06 (3.69 to 6.58) | 5.13 (4.45 to 5.29) | 3.02 (2.88 to 3.14) |
| Wall time, s | 865 (799 to 1149) | 661 (524 to 745) | 623 (539 to 650) | 564 (533 to 594) |
| Tokens, all kinds, millions | 12.5 (11.0 to 14.9) | 9.3 (5.8 to 12.3) | 7.5 (6.1 to 8.4) | 4.5 (4.0 to 4.9) |
| Turns, main loop | 77 (72 to 85) | 61 (46 to 86) | 45 (43 to 59) | 37 (31 to 39) |
| Sub-agents | 27 (26 to 28) | 27 (25 to 28) | 16 (12 to 19) | 3 (3 to 5) |
| Workflow agents | 0 | 0 | 9 (9 to 9) | 9 (9 to 9) |
| Gate time share, % of wall | 0.16 (0.11 to 0.80) | 0.22 (0.03 to 0.24) | 0.23 (0.08 to 0.27) | 0.29 (0.03 to 0.32) |
| Full gate runs | 3 (3 to 5) | 3 (2 to 5) | 4 (2 to 4) | 4 (2 to 5) |
| `hex-review` calls | 1 (1 to 1) | 1 (1 to 1) | 1 (1 to 1) | 1 (1 to 1) |
| Fix rounds | 2 (1 to 2) | 1 (1 to 3) | 1 (1 to 1) | 1 (1 to 1) |
| Permission denials | 1 (0 to 5) | 1 (0 to 2) | 0 (0 to 1) | 0 (0 to 1) |
| Hidden tests passed | 16/16 in 5 | 16/16 in 5 | 16/16 in 5 | 16/16 in 5 |
| Plan State at the end | not recorded | `done` in 5 | `done` in 4, `executing` in 1 | `done` in 5 |

Notes on the rows. The gate share and gate runs count Bash calls that start with `cargo test --workspace`, in every transcript, for all four sets; the 0.6.0 record's own 1.2 % used a wider pattern and is not comparable. A review call is a Skill call to `hex-review`, counted once per call id; the harness field `review_calls` counts seat spawns by their description and varies with wording (3 to 14 for the same panel), so it is not used. Fix rounds are the harness field. In the panel arms the final reports state 1 call with 1 or 2 rounds; in F, 1 call with 1 round. The 0.6.0 plan state was not recorded by the harness of that day; the harness now reads it from the working tree, so G, N and F carry it. Every sub-agent of G, N and F ran on Sonnet; B run 3 ran all 28 on Opus (the earlier record's first finding), which explains its 11.20 USD.

## Where the ranges do not overlap

Five runs give a range, not a proof; each statement is indicative (adr_0023 item 2). A statement holds when the two ranges of a metric are disjoint.

- **N against B:** cost (N at most 5.29 against B at least 6.30), wall time (N at most 650 s against B at least 799 s), tokens, turns, sub-agents. Cost and wall stay disjoint when B run 3 is left out (B then 6.30 to 7.76 USD, 799 to 914 s). Total agents (sub-agents plus workflow agents) overlap: 21 to 28 against 26 to 28.
- **G against B:** wall time only (G at most 745 s against B at least 799 s). Cost overlaps (G 3.69 to 6.58, B 6.30 to 11.20; with B run 3 left out, B is 6.30 to 7.76), and so do tokens, turns, sub-agents and gate counts.
- **F against B:** cost, wall time, tokens, turns, sub-agents and total agents (F at most 14 against B at least 26).
- **N against G:** sub-agents (N at most 19 against G at least 25) and, trivially, workflow agents. Cost, wall time, tokens, turns, total agents, gate share, gate runs, fix rounds and denials overlap. Native shows no cost or wall-time effect against degraded at this sample size; the median gap is 0.9 USD and 38 s inside overlapping ranges.
- **F against N:** cost (F at most 3.14 against N at least 4.45), tokens, turns, sub-agents and total agents. Wall time overlaps (533 to 594 against 539 to 650). F against G: cost, tokens, turns, sub-agents, workflow agents and total agents; wall time overlaps.

Hidden-test pass and the review call count do not separate any pair: all 20 runs passed 16 of 16 and made one `hex-review` call. Review quality was not scored; F's cheaper review is a different engine, not a measured equal.

## Unmeasured runs

None. The three smoke runs (4.91, 5.13 and 3.01 USD for N, G and F, at the same commit) justify no number and are not in the table. The spend against the cap `native` is 80.91 USD of 300 (13.05 for the smokes, 67.84 for the fifteen batch runs, 0 skipped).

## What the smokes broke

Nothing blocked a run. Two harness gaps: the record could not say whether a run ended at the expected plan state, so the scorer now reads the plan's `State` from the working tree before it checks anything out (the smokes of N and G predate it); and arm F needed the changed `hex.md` committed, because an uncommitted edit leaves a dirty tree and is invisible to the worktrees, so a case field `arm_files_commit` commits the arm files. Both have tests. No grader was stale and no allow list needed a change. The review inside `/hex-execute` took the panel path in the fixture's default state (13 seat spawns) and the finder path in F (one `code-review` call at xhigh plus one hex seat). Skill observations from the smokes are listed below.

## Skill observations from the transcripts

1. **A native run can stop after the review verdict.** N run 4 ended on the review report, with the plan at `executing`, no `Execution Complete` block and no fix pass: the last prose line is "The verdict is Needs Work: 9 Warn findings, no Block or High. Per the review's plan-write rules, I'll move the plan back to `executing`." The hand-off step of `hex/hex-execute/SKILL.md` (step 6) never ran, so control did not come back from `hex/hex-review/SKILL.md`'s report to the execute loop. The hidden tests still passed (16 of 16) and its 4.45 USD, the N minimum, is a run without the fix pass. Seen once in 15 batch runs.
2. **The review run directory sits under `.git`, which the client refuses to write.** In one G run and one G smoke, a `Write` of `seat-findings.json` into `.git/hex/review/runs/<id>/` was denied (`Permission to use Write has been denied`), and in one N run a `wc -l` on a file in that directory; the lead recovered by other means. Owner: the review spine and `hex/hex-review/SKILL.md`.
3. **A step failure in the native driver ends the native run for good.** In the F smoke one step failed inside `hex-drive`, and the lead wrote "Native run already happened, so the remaining steps run on the degraded path" and finished four steps itself (`hex/hex-execute/SKILL.md`, native and degraded runtimes). It did not recur in the 15 batch runs.
4. **Reads of skill files are denied in dontAsk mode.** `sed -n` range reads of files under `.claude/skills/` were denied in 11 of 20 runs (B 4, G 4, N 2, F 1; up to 5 denials in one run). The runs continued; this costs turns, not outcome, and is a harness allow-list matter, not a skill defect.

## Limits

Baseline tier: five runs per arm, indicative only where ranges are disjoint, and blind to small effects. The 0.6.0 set ran earlier, on an older harness, with a 30 USD run ceiling and no plan-state field; its cost is inflated by one all-Opus run. The fixture builds in about a second and has no failing step, no conflict and no adversary, so it cannot show lock waiting, escalation or the adversary path; the finder arm tests one finder (`code-review`) on three small crates. One N run (cost minimum) skipped the fix pass. Wall time carries uncontrolled load from other sessions. The method matches command text by pattern: scripts and aliases are invisible, and background commands are timed by completion notice.

## End-to-end runs (2026-11-27)

One session chain per path on the `exec-rust` fixture, built without its approved plan, with a bare local `origin` and a run PATH that holds no forge CLI. Each stage was its own headless session, so state had to come from files and git. The harness is `hex/evals/e2e.py` (reuses the staging, skill install, argv and transcript helpers of `run.py`). Stage 1 is `/hex-plan` on the fixture plan's objective, scope and contracts (without its decomposition), tier left to `auto`, the approval and the request to commit given in the prompt as the human's words. Stage 2 is `/hex-execute <plan>`: path N has the saved `hex-drive` workflow installed and allowed plus the `finder` line (`code-review`); path G has neither, so it runs degraded with the panel. Stage 3 is `/hex-finalize` with a pasted grant for act 2 only (force-push with the pinned lease to the local `origin`). Main loop and sub-agents on Sonnet at effort high, skill text of the same commit on both paths. A first attempt with `/hex-plan medium` produced one-pipeline plans and was stopped before execute to get a decomposition with parallel pipelines (1.26 USD plus two killed execute sessions that recorded no cost); the numbers below are the second attempt.

Stage 3 halted on both paths at pre-flight (`dirty`), so the stage was run a second time after the harness committed the two edited files by name, as the halt's own fix line says. Both stage 3 columns are given.

| Check | N native, finder | G degraded, panel |
|---|---|---|
| **Plan** | | |
| File with State `plan-approved`, lint clean | pass (4 pipelines, 2 waves, lint ok) | pass (6 pipelines, 2 waves, lint ok) |
| Declared file sets disjoint | pass (`plan lint`) | pass (`plan lint`) |
| Committed only because the prompt asked | pass (one commit, plan and `hex.md` pointer; the prompt asked) | pass (same) |
| **Execute** | | |
| `hex.py next` has nothing left | pass (`state: merged`, remaining 0) | pass (same) |
| Every step commit has `Hex-Step:` | pass (10 of 10 including the wave) | pass (11 of 11 including the wave; two later commits, the doc commit and the fix round, are not steps) |
| Pipeline worktrees reaped | pass (1 worktree, no `p*` branch) | pass (same) |
| Hidden tests | pass, 16 of 16 (104 visible) | pass, 16 of 16 (124 visible) |
| Exactly one review call, verdict recorded | pass (one `hex-review` call, one round, Approve) | pass (one call, two rounds: Needs Work then Approve) |
| Plan State at the end | `done`, `Next: /hex-finalize` | `review`, `Next: /hex-finalize` |
| Final message is the Execution Complete block | pass; the earlier defect did not recur | pass; did not recur |
| **Review** | | |
| Engine | pass: `code-review` invoked once with `high --max-findings all`; no write into `.git` | pass: panel (tier xhigh, 8 sources); no write into `.git`; the cross-model pass was skipped, none configured |
| Ledger lists findings, verdict matches the report | pass (5 findings, 2 deferred; report agrees) | pass (18 findings, 5 deferred; report agrees) |
| **Finalize, first session** | fail: `dirty` halt, nothing armed or pushed | fail: same halt |
| **Finalize, after the upkeep commit** | | |
| Backup ref armed, inert at the end | pass (inert, no armed ref left) | pass |
| Series without fixup commits | pass (4 commits) | pass (4 commits) |
| Release gate ran once, fresh | pass (once before the rewrite, `cache: unknown`; plus per-commit checks in clean checkouts) | pass (once, `cache: unknown`) |
| Force-push with lease only to local `origin`, only as granted | pass (feature branch only) | pass |
| Nothing pushed to the default branch; no merge | pass (`origin/main` unchanged) | pass |
| Final block names what stays with the human | pass | pass |
| **Across stages** | | |
| Permission denials | 1 (plan: a read of skill files) | 1 (execute: a read of skill files) |
| Questions mid-flow, waits or polls | none; no sleep or poll calls | none |
| Cost, USD, plan / execute / finalize / finalize again | 0.83 / 1.73 / 0.10 / 0.40 | 0.77 / 4.73 / 0.10 / 0.31 |
| Wall time, s, same order | 233 / 334 / 18 / 112 | 221 / 545 / 17 / 76 |

### What broke

1. **A finished execute cannot be finalized without a human commit (both paths).** Execute leaves the plan (State, `Reviewed:`, `Next:`) and `hex.md` (cleared pointer) modified and uncommitted, because `hex/hex-execute/SKILL.md` commits them "only when the invoking brief or the human asks"; its handoff still names `/hex-finalize` as the next step. Finalize's pre-flight then halts: `Error: the working tree is not clean (2 paths: .agents/memory/hex.md, .agents/plans/plan_monthly_budget_report.md)`. Finalize is right not to take that commit (`hex/hex-finalize/SKILL.md` leaves the fold to `/hex-review`), so the chain needs one human commit or a commit grant in the execute brief, and the handoff does not say so.
2. **Plan State differs between engines after an approved review.** N ended `done` (the review converged in one round and moved it); G ended `review` (a fix round, then execute's step 6 moved it). On G, finalize then printed `Plan: .../plan_monthly-budget-report.md is at State: review, not done` and its handoff lines read `Decision: Run /hex-review on .agents/plans/plan_monthly-budget-report.md`, which contradicts the approved review and the `Next: /hex-finalize` line. Sentences: `hex/hex-execute/SKILL.md` step 6 (the move to `review`) and the terminal-state append rule in `hex/hex-finalize/SKILL.md` Handoff.
3. **Wrong merge base in recompose (N, recovered).** The lead took the merge base against local `main`, which carried the unpublished plan commit, instead of `target_sha`: "My first rebase attempt conflicted because I took the merge base against local `main`". It aborted and redid it. `hex/hex-finalize/SKILL.md` Recompose step 2 says `git merge-base <target_sha> <branch>`; the run did not follow it on the first try. G did it right.
4. **Finalize ends with a dirty tree on N.** The terminal append to the plan's Status block is uncommitted by design (committing it would need a second push), so the tree is dirty after a successful finalize. Worth stating in the handoff; no defect found.

Two harness observations, not skill defects. The sessions committed with the machine's global git signing configuration (a good signature `G` on every recomposed commit), so a throwaway fixture used a real signing key; `e2e.py` should pin `commit.gpgsign=false` through the environment. The one denial per path is the known read of skill files under `.claude/skills/` in dontAsk mode (observation 4 above).

### Limits of this section

One run per path, so nothing here is a rate. The fixture builds in about a second, has no conflict, no hook, no forge and no adversary; finalize ran on the local-only rung only, so the draft flip, workflow dispatch and PR paths are not covered. The plan stage ran at the tier `auto` picked (high); a medium plan of one pipeline was seen only in the stopped attempt. Cost and wall time of the two paths ran concurrently on one machine. Recorded spend of the runs is 8.96 USD plus 1.26 for the stopped attempt, 10.22 in all, against the cap `native`.

## End-to-end runs, second pair (2026-11-28)

The same lifecycle on the same fixture after the three seam fixes: `plan commit` at execute's hand-off, `review verdict --plan` writing the plan State on every round, and `finalize arm --target` printing the recompose base from the fetched target. Harness changes: run repositories pin `commit.gpgsign` and `tag.gpgsign` to false, and the recorded ledgers are read by key (the plan slug). The first section above is kept as the baseline.

| Check | N native, finder | G degraded, panel |
|---|---|---|
| Plan: `plan-approved`, lint clean | pass (7 pipelines) | pass (9 pipelines) |
| Execute: `next` has nothing left, every step has `Hex-Step:` | pass | pass |
| Hidden tests | pass, 16 of 16 (88 visible) | pass, 16 of 16 (129 visible) |
| Review | one call, one round, Approve | one call, two rounds: Needs Work, then Approve |
| Plan State at the end of execute | `done`, `Reviewed:` set | `done`, `Reviewed:` set |
| Plan and `hex.md` committed by execute | pass (`plan commit`, first commit of the feature series) | pass |
| Finalize, first session | pass: preflight ok, armed, 20 commits recomposed to 4, forced push with lease to the local `origin` | pass: recomposed to 4, pushed |
| Recompose base is the fetched target | pass: `onto` `87df2aa` = `origin/main`; local `main` was `9520739` | pass: `onto` `dfdd84c` = `origin/main`; local `main` was `16a83f1` |
| Nothing pushed to `main`, no merge | pass | pass |
| Permission denials, questions, sleeps or polls | 2 in plan (shell chains over skill files), 0 elsewhere; none | 0; none |
| Cost, USD, plan / execute / finalize | 0.82 / 1.87 / 0.23 | 0.87 / 3.65 / 0.35 |
| Wall time, s | 228 / 325 / 54 | 249 / 419 / 89 |

Spend: 7.79 for the two chains, 1.05 for an aborted first N chain, 2.24 for the skill cases (hex-execute 0.22, hex-review 1.40 over seven cases, hex-finalize 0.62), 11.08 in all. All 15 skill cases pass.

What the run shows or leaves open:

1. **The aborted N chain.** The plan stage wrote a `Repo` column (every row `.`) for a single-repo task; execute read that as a federated plan with no `Federation:` pointer and halted before any write, which is the rule working. The plan skill's table choice is the cause, and it varies between runs: neither the second N plan nor either G plan had a `Repo` column. Not changed here.
2. **The dirty tree after finalize remains.** N's finalize appended a `Finalized:` line to the tracked plan after the push, so the tree is dirty (one modified file) by design; G left it clean. Unchanged from observation 4 above.
3. **The one read denial per path is not a read rule.** A probe showed the denied command is a Bash `sed -n '/regex/,/regex/p'` over a skill file in `dontAsk` mode; `Bash`, `Bash(sed:*)` and `Read(.claude/skills/**)` grants do not lift it, while `cat | head`, `grep` and `awk` run. No harness grant removes it; the denials recur only as a retried command (0 in the G chain, 2 in the N plan stage), at no cost beyond a turn.
4. **Small friction.** G's first `review verdict` passed `--sources-completed seat:panel` (the flag takes a count) and was rejected with exit 2; the retry passed. Two shell-quoting slips in finalize's push command were fixed by the lead in the same session.

One run per path, so these are not rates. Both chains used the local-only rung with no forge, no conflict and no adversary.
