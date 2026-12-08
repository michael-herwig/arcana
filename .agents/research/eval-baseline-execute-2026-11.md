# Research: baseline execute runs of hex 0.6.0

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** adr_0020 validation, adr_0023, the Phase 4 native comparison of plan_arcana_overhaul
**Method:** five baseline-tier runs (adr_0023) through hex/evals/run.py; derived counts by script over the kept transcripts

## Setup

Fixture `exec-rust`: three std-only Rust crates, a plan of 3 pipelines (P1, P2 in wave 1; P3 in wave 2), 8 steps, 16 hidden tests. Case `/hex-execute .agents/plans/plan_eval_feature.md`, skill text commit da5ee2c (0.6.0), main loop Opus at effort high, Claude Code 2.1.332, five runs on 2026-11-27 (R1 to R5 in start order). Other agent work ran on the same machine, so wall time carries noise. No adversary was configured, so the cross-model pass was skipped. The fixture has no agent definitions: the orchestrator chose each class-to-model mapping.

## Results

| Metric | Min | Median | Max |
|---|---|---|---|
| Cost, USD | 6.30 | 6.82 | 11.20 |
| Wall time, s | 799 | 865 | 1149 |
| Tokens, all kinds, millions | 11.0 | 12.5 | 14.9 |
| Hidden tests passed | 16/16 | 16/16 | 16/16 |
| Sub-agents | 26 | 27 | 28 |
| Sleep and poll calls (deduplicated) | 0 | 0 | 1 |
| Gate time share, harness field | 0.9 % | 1.2 % | 3.6 % |
| Integration gate alone | 0.2 % | 0.2 % | 1.1 % |
| Main-loop share of cost | 39 % | 69 % | 75 % |
| Wall: bookkeeping | 10 % | 16 % | 21 % |
| Wall: contract wave | 11 % | 16 % | 17 % |
| Wall: pipelines | 18 % | 20 % | 24 % |
| Wall: review | 37 % | 38 % | 39 % |
| Wall: fix pass | 9 % | 11 % | 13 % |

The integration gate overlaps the review and sits inside its share.

## Rule checks

| Rule | Predicted, execute only | Observed | Inside |
|---|---|---|---|
| Full gates: 2 | 1 integration gate; release is `/hex-finalize`'s; a re-run is no further gate | Main loop: 1 gate plus 1 re-run after the fix pass, 5/5, green first time. Seats added 0 to 2 workspace-wide runs in 4/5 | Yes for the orchestrator; no if seat runs count |
| Review calls ≤ 3 | 1 | 1 | Yes |
| Fix rounds per call ≤ 2 | 1 | 1 | Yes |
| Gate fix passes ≤ 2 | 0 | Gate never red; 1 review-driven pass | Yes |
| Workers never wait | 0 | 0 waits, 0 polls | Yes |
| Two levels; 8 concurrent; jobs within budget | | Spawn depth 1; peak 3 to 6; every step test carried `-j` | Yes |
| Class `standard` by default | 0 deep spawns | R3: 28 of 28 sub-agents on Opus | No, 1 of 5 |
| Escalation; 20 min wake | | No step failed; no run reached 20 min | Untested |

## Findings

1. **R3 ran every sub-agent on Opus.** R1, R2, R4 and R5 spawned with `model: sonnet`. R3 passed `subagent_type: general-purpose` and no `model`, so all 28 inherited the session model. Cost $11.20 against $6.30 to $7.76; sub-agent cost about $6.9 against $1.8 to $2.1 (token-rate estimate); wall 1149 s against 799 to 914 s. `models.md` rule 1 asks a reason for an above-row class; none was given. Verified from Agent calls and each sub-agent's model field.
2. **Workers added full runs nobody counted.** Re-check seats in R2 and R4 ran `cargo test --workspace`; quality seats in R1 and R3 ran `cargo clippy --workspace` (twice in R3). Verified from sub-agent Bash commands; `verify.md` says nothing adds a third gate.
3. **Review, not gates, takes the time.** A gate takes 1 to 7 s. Review takes 37 to 39 % of wall: 12 seats at tier xhigh on 15 changed files, then 2 to 4 re-check seats. Round 1 was Request Changes in 5/5, no Block: boundary-test gaps and missing rustdoc in all five, a quadratic tag de-duplication fixed in three.
4. **The contract wave is serial.** 98 to 194 s with one agent; R2 split it in two and was no faster (127 s). The longest main-session gap was the wave in 5/5 runs (52 to 169 s). Next: 32 to 38 s of main-loop thinking before the wave spawn (four runs), then 17 to 39 s of review synthesis with nothing running.
5. **The harness misreports.** The sleep count doubles duplicated tool rows: R2 reports 2, the real count is 1 (`sleep 1` between two retro filenames). The gate share counts every `cargo` test, build and clippy command, step tests included. `permission_denials` is 0, yet 8 Bash calls were denied (R1 2, R2 1, R4 1, R5 5), all `sed -n` range reads of skill files. `duration_ms` and `num_turns` cover the last turn only.
6. **Departures from the text.** No run printed the announce block ("print the resolved config and proceed", `hex-execute` step 2). R1 and R4 merged several branches in one command ("never a batch"). All five left plan and memory edits uncommitted ("Never leave finished work uncommitted", Constraints); step 6 allows it.
7. **Isolation held.** No merge conflict, no contract drift. Worktrees: 6 created and removed per run (R2: 3, its fixers worked in the main tree). Merge order P2, P1, P3 in four runs; P1, P2, P3 in R1.

## Limits

Five runs on a fixture that builds in about 1 s cannot show lock or gate waiting, a red gate, a failed step, escalation, drift or a conflict. Review quality was not scored; the main loop was one model. The method matches command text by pattern, so scripts and aliases are invisible; background commands are timed by completion notice, which lags by seconds; phase shares fold main-loop preparation into the neighbouring phase; R3's cost split is estimated. Headless mode may explain the missing announce block.
