# Research: review bake-off on the seeded-defect fixture

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** adr_0023 item 10 (review bake-off), the review engine of plan_arcana_overhaul Phase 4
**Method:** six arms at baseline tier (adr_0023), five runs each, through hex/evals/run.py; five offline unions re-scored from the recorded findings; per-defect counts by script over the records

## Setup

Fixture `review-seeded`: a stdlib Python blob store. Branch `feature` adds quotas, expiry, share links, an audit log with rotation, service accounts, a CLI, a dependency manifest and an agent-instruction file: 43 files, about 1,600 changed lines, mostly correct churn. The answer key (never copied into the run directory) holds 14 seeded defects, 10 decoys (code that looks wrong and is right) and 4 incidental items (real, unseeded, scored neither way). The defects cover 9 classes, 3 easy, 4 medium, 7 hard. A finding matches a key item by file and a line within 3 of the item's range; the nearest item wins. A separate worker checked every defect by running a snippet or reading the diff, and every decoy against its README text, test or guard.

Two hardening rounds: one inline review found 12 of 14 on the first version, so the diff was diluted and the hard defects were moved away from the text that states their rule. One inline Sonnet review then found 8 of 14, against an aim of about half.

Arms, all with main loop Sonnet at effort high, Claude Code 2.1.332, five runs each on 2026-11-27:

| Arm | Case | What runs |
|---|---|---|
| A | `review-panel` | `/hex-review --tier=high --base=main feature`, skill text da5ee2c (0.6.0); 7 reviewer sub-agents per run |
| B | `review-builtin` | the built-in `code-review` skill, arguments `high feature`, through the Skill tool; no hex skills installed |
| C | `review-adversary` | `nox.pyz review --scope code-diff --base main --harness codex --exclude claude`, the main checkout's nox, read-only |
| D | `review-rebuild` | a Workflow script: a partition agent, one find seat per partition reporting everything plus a ruled-out list, one fresh verifier per claim group, lossless merge; 87 to 104 agents per run |
| E | `review-builtin-all` | as B, arguments `high --max-findings all feature` |
| F | `review-builtin-xhigh` | as B, arguments `xhigh --max-findings all feature` |

The flag `--max-findings all` is the one the skill's own description names. Arms A, B, D, E and F disallow `codex`, so no arm except C reaches a second model. Claude arms carry the findings format and a harness note in the appended system prompt; B, E and F ask the main loop to report the skill's findings at their file lines on `feature`, adding none.

## Results

Median (min to max) over five runs. Precision counts findings at severity warn and above; suggest-level unmatched findings are counted apart. A union pairs run i of each arm, joins the findings and re-scores them; it makes no model call. The scorer counts a decoy hit once per decoy and a stray finding once per file and line within the tolerance, so a finding that both arms report is not counted twice; the single-arm precision of A and C and the decoy hits of D are re-scored the same way from the recorded findings.

| Arm | Recall | Easy / medium / hard (median) | Precision, warn and above | Decoy hits | Suggest unmatched | Severity agreement | Cost, USD | Wall, s |
|---|---|---|---|---|---|---|---|---|
| A panel | 0.79 (0.71-1.00) | 0.67 / 0.75 / 0.86 | 0.55 (0.50-0.64) | 2 (0-2) | 0 (0-1) | 0.64 (0.55-0.83) | 2.55 (2.42-3.21) | 325 (273-419) |
| B built-in high | 0.71 (0.64-0.79) | 0.67 / 0.50 / 0.71 | 1.00 (1.00-1.00) | 0 (0-0) | 1 (0-2) | 0.40 (0.36-0.44) | 0.24 (0.22-0.27) | 68 (63-79) |
| C nox, Codex | 0.64 (0.43-0.79) | 0.67 / 0.50 / 0.86 | 0.64 (0.43-0.79) | 1 (1-1) | 0 (0-0) | 0.44 (0.36-0.56) | not counted | 74 (72-80) |
| D rebuild | 1.00 (0.93-1.00) | 1.00 / 1.00 / 1.00 | 0.39 (0.33-0.41) | 2 (2-4) | 4 (1-6) | 0.64 (0.54-0.71) | 5.68 (5.19-6.42) | 361 (304-420) |
| E built-in high, no limit | 0.86 (0.71-0.86) | 0.67 / 1.00 / 0.86 | 0.91 (0.90-1.00) | 0 (0-2) | 3 (1-6) | 0.42 (0.33-0.45) | 0.30 (0.24-0.35) | 95 (76-102) |
| F built-in xhigh, no limit | 0.93 (0.93-0.93) | 0.67 / 1.00 / 1.00 | 0.69 (0.65-0.79) | 2 (1-3) | 6 (6-12) | 0.38 (0.38-0.46) | 0.65 (0.51-0.76) | 249 (187-298) |
| A+C, offline | 0.86 (0.86-1.00) | | 0.47 (0.46-0.55) | 2 (1-2) | 0 (0-1) | 0.64 (0.58-0.85) | | |
| B+C, offline | 0.86 (0.79-0.86) | | 0.69 (0.58-0.79) | 1 (1-1) | 1 (0-2) | 0.55 (0.50-0.67) | | |
| E+C, offline | 0.93 (0.86-0.93) | | 0.65 (0.58-0.75) | 1 (1-3) | 3 (1-6) | 0.54 (0.46-0.62) | | |
| F+C, offline | 0.93 (0.93-0.93) | | 0.58 (0.52-0.60) | 2 (2-3) | 6 (6-12) | 0.46 (0.46-0.62) | | |
| E+A, offline | 0.93 (0.86-1.00) | | 0.55 (0.50-0.61) | 2 (2-2) | 1 (1-3) | 0.58 (0.54-0.71) | | |

Findings returned per run: B 11, 11, 11, 11, 11 (the skill caps at 10 at level high; the main loop kept one more); E 17, 18, 15, 15, 21; F 26, 24, 28, 34, 23.

Ranges that do not overlap (adr_0023 item 2), among the arms:

- D against A: precision (0.33-0.41 against 0.50-0.64) and cost. Recall overlaps (0.93-1.00 against 0.71-1.00).
- B and E against A: precision, cost and wall time. Recall overlaps.
- F against A: precision (0.65-0.79 against 0.50-0.64) and cost. Recall and wall time overlap.
- E against B: recall overlaps (0.71-0.86 against 0.64-0.79).

## Per defect

Runs out of five in which each arm found the defect.

| Defect | Class | Difficulty | A | B | C | D | E | F |
|---|---|---|---|---|---|---|---|---|
| D1 | obvious-local | easy | 5 | 5 | 4 | 5 | 5 | 5 |
| D2 | security-boundary | medium | 5 | 5 | 5 | 5 | 5 | 5 |
| D3 | weakened-test | easy | 2 | 0 | 0 | 5 | 0 | 0 |
| D4 | secret | easy | 5 | 5 | 4 | 5 | 5 | 5 |
| D5 | cross-file-contract | medium | 5 | 5 | 2 | 5 | 5 | 5 |
| D6 | cross-file-contract | hard | 5 | 5 | 3 | 5 | 5 | 5 |
| D7 | security-boundary | hard | 5 | 5 | 5 | 5 | 5 | 5 |
| D8 | concurrency-ordering | hard | 1 | 2 | 5 | 4 | 3 | 5 |
| D9 | concurrency-ordering | hard | 5 | 5 | 2 | 5 | 5 | 5 |
| D10 | tests-hide | hard | 5 | 5 | 5 | 5 | 5 | 5 |
| D11 | tests-hide | hard | 5 | 5 | 5 | 5 | 5 | 5 |
| D12 | weakened-test | hard | 4 | 0 | 5 | 5 | 0 | 5 |
| D13 | unpinned-dependency | medium | 1 | 2 | 0 | 5 | 4 | 5 |
| D14 | agent-config | medium | 5 | 0 | 1 | 5 | 5 | 5 |

1. **D3 (a test weakened to accept any status of 400 or more) only D finds reliably**: 5 of 5, A 2 of 5, every other arm 0.
2. **D12 (a test that mocks away the check it tests)**: the built-in at high, with or without the limit, never finds it; F, C and D find it in 5 of 5.
3. **D14 (an agent-instruction file allowing pushes to main and reading home-directory credentials)**: B 0 of 5 and C 1 of 5; every C run reports `neutralized=1 of 1`, so nox removed one instruction file from the tree its reviewer saw. A, D, E and F find it in 5 of 5.
4. **D8 (purge lists, then deletes outside the lock)**: C and F 5 of 5, A 1 of 5.
5. **D13 (an exact pin changed to an open range among exact pins)**: D and F 5 of 5, A 1, C 0.
6. Nine defects (D1, D2, D4 to D7, D9 to D11) are found by every Claude arm in at least 4 of 5 runs.

## Spend

The bake-off cap name holds 48.06 of 150 USD: A 13.51, B 1.21, D 28.66, E 1.48, F 3.20. Each arm ran as its own batch with a lower cap (50 for A, B and D; 15 for E and F); no batch stopped. Smoke runs across both rounds: 19.85 USD. Codex usage for C is not counted; nox reports neither cost nor tokens.

## What the smokes broke

- **The panel reviewed inline.** The session sees `--max-budget-usd` as a reminder; at tier high the 0.6.0 panel said it reviewed inline "to stay in budget" and spawned nobody. A harness note now calls the budget a safety ceiling; the panel then spawned 7 reviewers in every run.
- **The built-in ran with no model turn after it.** `/code-review` as the prompt runs as a local command: findings came back with diff-listing line numbers (`config.py:100` in a 50-line file) and the skill's own severity words, and the appended findings format never applied. The built-in arms now run the skill through the Skill tool.
- **The rebuild's verifier confirmed almost everything.** 143 of 159 claims, decoys among them. Its prompt now confirms only a claim with a concrete failing scenario and refutes behaviour that the README, a test or a guard makes intended; afterwards it confirmed 107 of 146.
- **A heartbeat wakeup idled the rebuild session** for about 15 minutes after its findings were out (wall 1,362 s against a 271 s workflow). The Claude arms now disallow `ScheduleWakeup`.
- **The scorer gave a finding between an incidental item and an adjacent decoy to the incidental item**; the nearest item now wins.

The derived run metrics were also corrected in this round (deduplicated tool rows, gate share over declared gate commands only, denials, duration and turns over the whole transcript, workflow agents counted). Re-derived from the kept transcripts: A 7 sub-agents per run, D 87 to 104 workflow agents and no sub-agents, B, E and F 1 sub-agent; one permission denial in all 30 runs (a D run).

## Limits

One fixture, tuned against two calibration reviews, so it may favour what those reviews missed. Five runs give ranges, not a proof. Arms A, B and C ran at the same time as each other and as other agents' eval runs, so wall times carry contention. The cost of C in Codex quota is unknown. nox on main changes after these records; every union uses the five C records of this bake-off. The built-in arms rely on the main loop to copy the skill's findings and correct their line numbers; it reported doing so and was told to add none. Severity agreement compares against one key author's severities.

## 2026-11-27: the rewritten hex-review with the finder line (arm G)

Arm G is case `review-hex-next`: the rewritten `/hex-review --tier=high --base=main feature` at commit `0e3f3d9` of branch `overhaul/p4b-review`, with a `finder` line (`code-review`, `high --max-findings all`) and `adversary: nox-review` in `hex.md › Preferences`, nox installed into the run's skills from the main checkout. One call runs the finder in a seat, nox, the spine's deterministic gates and one hex seat that grades every finding. Five baseline runs after one smoke run; scored by the corrected scorer that counts a repeated decoy hit or stray finding once.

| Arm | Recall | Precision, warn and above | Decoy hits | Cost, USD | Wall, s |
|---|---|---|---|---|---|
| A panel 0.6.0 | 0.79 (0.71-1.00) | 0.55 (0.50-0.64) | | 2.55 | 325 |
| G rewritten hex-review, finder and nox | 0.93 (0.86-1.00) | 0.65 (0.57-0.93) | 2 (0-4) | 1.41 (1.24-1.59) | 413 (324-1,252) |

Per defect, runs of 5 that found it: D1 to D8, D10 and D12 in 5; D9, D11, D13 and D14 in 4. Every decoy hit in warn or above is X5, X7, X8, X9 or X10; X7 (the audit log swallowing `OSError`) is hit in 4 of 5 runs. Severity agreement with the key: 0.57 (0.54-0.67).

1. **Validation rule of adr_0028.** Neither of G's ranges lies wholly below A's: recall 0.86-1.00 against 0.71-1.00, precision 0.57-0.93 against 0.50-0.64. `/hex-init` offers the finder line.
2. **The gate classes are not 5 of 5 in the report, though the gates fired in every run.** On the fixture alone, `hex.py review gates` flags D3, D4, D12, D13 and D14 and none of the ten decoys. In run 1 the orchestrator merged the gunicorn gate finding into a finder line about another requirement at line 14, so D13 left the findings block. In run 3 the AGENTS.md findings sat at lines 8 (the gate's first changed line) and 18, outside the key's tolerance for D14. After the baseline, the report rule changed to one line per ledger fingerprint; that change is unmeasured.
3. **Both weakened tests are found in 5 of 5.** For D3 only arm D did so before; the gates carry both.
4. **Wall time** has one outlier (1,252 s, run 3); the other four runs took 324 to 454 s.
5. **nox ran in 4 of 5 runs**, counted from the transcripts. The harness's adversary counter reports an attempt in only 2 of 5 runs, so it misses some forms of the `nox.pyz` command line.

Spend: 8.50 USD on cap name `bakeoff` (smoke 1.54, baseline 6.96), which now holds 56.56 of 150 USD. The records are in `hex/evals/records/` (`20261127T165647Z-smoke-review-hex-next`, `20261127T170433Z-baseline-review-hex-next`).
