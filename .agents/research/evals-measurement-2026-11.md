# Research: evals and measurement for agent skill suites

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `hex-inner-loop-overhaul.md` (in part: its baselines and "no measurement" framing), `parity-oracle-gate.md` (in part: the gate-without-measurement gap)
**Feeds:** adr_0023 (measured runs and evals), adr_0020 and adr_0021 (measured validation), plan_arcana_overhaul Phase 1 (Measurement) and Phase 4 (native path compared with the baseline)
**Method:** Track E4 of a 26-track round. The source dump lists twelve worker launch attempts (eleven topics; one was retried). Six hit the "concurrent subagent limit reached" notice and six launched, but the dump holds no findings from any of them. This file therefore rests on the lead's condensed evidence ledger for E4, the plan's "Feasibility checks" section (docs read on 2026-11-27, nothing run), and the premise-check pass (37 sceptics: 22 confirmed, 14 partly, 1 stale-repo-text). No worker finding was re-read at source. Where a claim is only in the ledger it is marked "ledger only".

## Scope

How to measure whether a change to the hex or nox skill suites is better, equal or worse. Covers the Claude Code eval tooling, headless runs, cost and telemetry, run counts, fixtures, and prior art. It does not cover what to change in the skills (other tracks) or CI for publishing (E5).

## Direct answer

1. "Measured run" has no definition and no harness today. Every recorded baseline is n=1.
2. Build two instruments, not one. `claude plugin eval` for triggers and short phases. A headless `claude -p` harness for long runs (fan-out, review, finalize).
3. `claude plugin eval` cannot carry the long runs: it caps a case at 200 turns and 3,600 seconds and hides project `.claude/` and rules.
4. Cost per run is native. The `result` message carries `total_cost_usd` and `modelUsage`, sub-agents included. Per-agent cost needs OTel (`agent_id` needs Claude Code 2.1.310+).
5. Run counts: about 28 pairs (56 runs) to detect a 25% cost change. Quality is judged only as non-inferiority on a fixed set. Five baseline runs give a range, not a proof.
6. Fixtures must be private or sealed: hidden tests, sealed history, seeded and decoy defects. Public CI for skill suites runs static checks only.
7. A headless harness must lift the background wait ceiling and set a permission mode, or long runs stop at 10 minutes idle and start in Manual mode.

## Findings

### F1. State of measurement in this repository

- Baselines, each n=1: 3h06 for a +78/-3 diff (2026-09-05); 30m01s execute plus review (2026-09-06); 28.5 h for 28 work packages with 107 sub-agents and 2.46 B cache-read tokens (2026-10-03); 36 h wall with 18 h in verify (2026-09-22). No measured run since the 0.5.1 overhaul (2026-10-04). Source: lead's ledger (field evidence, track O4). Verification: ledger only; the 09-06 figure matches `.agents/research/dogfood-benchmark-2026-09-06.md`, which states the 3h06 reference and 30m01s result and its own deviations (scoped proxy measurement, a larger diff of +147/-3).
- `hex/DESIGN.md:2621` and `:2654` require "an ADR backed by a measured run" for a constitution number change. `:2657` records that round 26 accepted its change on a field report that was not a measured run, and that a measured run is a recorded follow-up (`adr_0021` § Validation). Lines checked against the file on 2026-11-27. Source: read first-hand by the lead (ledger, O2). Verification: ledger only.
- ADRs 0016, 0017 and 0020 say `Status: Proposed` at commit `da5ee2c`, although 0020 has been in effect since 0.5.1. Source: critic pass, lead's own read, 2026-11-27; re-checked against `git show` of that commit. The working tree has since been edited to Accepted (Phase 0 status fix, uncommitted when checked), so re-read the files before citing either state.
- Today 93% of about 190 logged spawns are Sonnet. Source: ledger (O4). Verification: ledger only.

### F2. `claude plugin eval`

Source: ledger E4 and the plan's feasibility section; Claude Code 2.1.269+ for the command; the lead's machine runs 2.1.332. Verification: docs read, command not run. Plan spike 7 will run it in Phase 1.

- Cases are `prompt.md` or `case.yaml`. `context.scaffold_script` (120 s) builds a fixture.
- Graders: `regex`, `tool_used`, `tool_order`, `file_exists`, `llm`, `baseline`.
- Three runs per case. A no-plugin arm is built in.
- Flags and limits: `--max-cost-usd`, `--threshold`; at most 200 turns and 3,600 seconds per case.
- Isolation: nothing personal or project-level loads. Project `.claude/` and rules are hidden.
- Comparison is only with-plugin against without-plugin. To compare two versions, diff two result JSONs.
- Output: `aggregate-result.json` with scores, `costUsd` and per-run arms. Exit codes 0, 1, 2.
- Target: a plugin directory or a skills-directory plugin.
- Fit: trigger tests and short phases. Poor fit for a long fan-out run.
- Unknown: whether it loads a skill directory installed by `grim install`. This gates the use of grim-installed artifacts in evals (plan spike 7; fail path: all cases run on the headless harness).

### F3. Headless `claude -p` as the long-run harness

Source: ledger E4, feasibility checks, premise check. Verification: docs read; the two items marked sceptic are sceptic-checked.

- Useful flags: `--model`, `--effort`, `--permission-mode`, `--allowedTools` (include `Workflow`), `--max-budget-usd` (sub-agent spend counts), `--output-format json`.
- `-p` starts in Manual permission mode when nothing sets a mode. Sceptic-confirmed.
- Background sub-agents stop after 10 minutes idle unless `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` is raised. `=0` removes the cap. Sceptic-confirmed.
- Under `-p` an unapproved `git commit` is denied: agents use the session's permission rules. Critic pass, single source.
- Under `-p`, repo hooks run with no trust dialog. Docs read.
- A workflow script has no shell or file access, and `agent()` has no `cwd` option. Critic pass, single source. A harness must therefore set the working directory at launch.
- `claude plugin details` prints the always-on token cost of a plugin. Docs read.

### F4. Cost and telemetry

Source: ledger E4 and feasibility checks. Verification: docs read; `agent_id` version sceptic-confirmed (claim c12).

- The `result` message has `total_cost_usd` and `modelUsage`. Both include sub-agents.
- OTel attributes: `agent_id` (needs 2.1.310+), `parent_agent_id`, `skill.name`, `workflow.run_id`. Console exporters are the documented local route; whether their output is usable without a collector is untested (open item 5).
- Per-agent transcripts exist at `~/.claude/projects/<project>/<session>/subagents/agent-<id>.jsonl`. Format is internal and may change; treat as a fallback.
- Cost figures in this file are never tied to an account. Caps in the plan are USD-equivalent: smoke 30, baseline 300, review bake-off 150, native comparison 300 (plan, Phase 1 critical files).

### F5. Run counts and variance

Source: ledger E4 ("published variance is large"; "about 28 pairs to detect a 25% cost change; quality only as non-inferiority on a fixed set"). Verification: ledger only. The worker's derivation and the cited variance figures were not re-read; the 28-pair number depends on an assumed variance and should be recomputed from the Phase 1 baseline spread.

- Single runs cannot separate a change from noise. Paired runs on the same fixture cut variance.
- Cost can be tested as a difference. Quality is tested as non-inferiority on a fixed case set, not as an improvement claim.
- The plan's tiers follow this: smoke (1 run), baseline (5 runs), decision-grade (paired, sized by power). Five runs give a range.

### F6. Fixtures and reusable benchmarks

Source: ledger E4. Verification: ledger only.

- Public repositories leak into training data. Use private repositories, sealed history, hidden tests, seeded defects and decoy defects.
- Plan design: a Rust fixture workspace with an approved three-pipeline plan and hidden tests, plus a seeded-defect review fixture (`hex/evals/{fixtures,cases,run.py,report.py}`, not a bundle member).
- Baselines run in a worktree at `da5ee2c` (the 0.6.0 text), so Phase 0 edits do not move them. Five runs give a range, not a proof: the runtime flip decides on large effects only and is marked indicative. Phase 1 exit: five baseline runs and the review arms recorded, and ADR 0020's numbers inside the observed range or the deviation recorded. Each skill rewrite starts with that skill's pre-rewrite cases (8 of 10 skills have none today; plan).

### F7. Prior art

Source: ledger E4. Verification: ledger only; not opened first-hand in this round.

- The `superpowers` plugin has scenario tests and `analyze-token-usage.py`.
- Skill-creator ships grading and benchmark schemas.
- Public CI for skill suites is static only (lint, schema, link checks). No public suite measures behaviour per release.
- Cross-model review: one same-model plus one cross-model call found 56.7% of planted errors against 42.7% for two same-model calls (arXiv 2610.01471 v2, abstract only). A nine-model panel behaves like about two votes. Source: ledger, track N. See sceptic corrections: the paper is weak evidence.

## Sceptic corrections

| Claim | What is true |
|---|---|
| Headless runs have a fixed 10-minute background limit | The limit is an idle ceiling; `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0` removes it. |
| `-p` runs in the project's configured mode | It starts in Manual mode when nothing sets a mode. |
| Cross-model review clearly beats same-model review | Single run, unaudited matcher, and the gain over two cross-model reviews is not significant (capability and difference are confounded). |
| Cost per agent needs transcript parsing | Native OTel attributes exist; `agent_id` needs 2.1.310+. |
| Skill-frontmatter hooks guard sub-agents | Not documented. Guards used in a measured harness ship at settings level or in agent frontmatter. |
| A workflow script can run a shell or set `cwd` | Neither. The harness sets the directory at launch. |
| ADRs 0016, 0017, 0020 are Accepted | At `da5ee2c` the text says Proposed (critic pass); the overhaul plan's status fix is moving them to Accepted. |

## Open items

1. Does `claude plugin eval` load a grim-installed skill directory? Spike 7, Phase 1. Fail path: headless harness only.
2. Recompute the 28-pair figure from Phase 1 baseline variance. Until then it is a planning number.
3. Define "measured run" in adr_0023: tiers, caps, paired design, non-inferiority margin, what counts as a quality score.
4. Pick the quality score for hex runs: hidden tests passed, seeded defects found, decoys rejected. Not yet specified.
5. Per-agent attribution under a `-p` harness: confirm the OTel exporter output is usable without a collector. Not tested.
6. Whether hooks and `Workflow` fire the same under `-p` as interactively (spikes 1 to 3). Unverified.
7. No worker finding for E4 reached the dump. If first-hand detail is needed, re-run the topics that hit the limit (re-verify four research artifacts; map the measured-run rule and nox tiers; community practice for testing prompt assets; orchestration telemetry; telemetry standards) and re-read the six that launched (eval and headless tooling; skill-creator eval loop; eval frameworks survey; version-comparison methodology; fixture repos; CI practice).

## Sources

Repository files:
- `.agents/plans/plan_arcana_overhaul.md` (Measurement design, Phase 1, Phase 4, spike 7, Appendix B)
- `.agents/research/dogfood-benchmark-2026-09-06.md`
- `.agents/research/hex-inner-loop-overhaul.md`, `.agents/research/parity-oracle-gate.md` (superseded in part)
- `hex/DESIGN.md:2621`, `:2654`, `:2657`

Round evidence (not public paths): the lead's evidence ledger section "E4 evals and measurement", the "Premise check" and "Critic pass" sections, and "Feasibility checks" (docs read 2026-11-27); the E4 source dump (launch records only).

Public: arXiv 2610.01471 v2 (abstract only, as cited by the ledger); Claude Code documentation for `claude plugin eval`, headless mode and OpenTelemetry monitoring (versions 2.1.269+, 2.1.310+, 2.1.332; no URLs were recorded in the round, so none are listed).
