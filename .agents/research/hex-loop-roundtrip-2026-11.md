# Research: /hex-loop round-trip against two hand-written goal prompts, re-run

## Metadata

**Date:** 2026-11-27 (against `97a4ff6`)
**Expires:** 2027-02-28, or earlier when `hex/hex-loop/SKILL.md`, `hex/hex-loop/assets/goal-prompt.md` or `hex/hex-init/assets/templates/goal.md` changes
**Status:** current
**Supersedes:** hex-loop-roundtrip.md
**Feeds:** adr_0018 (goal paste, grants), plan_arcana_overhaul Phase 2 (I-line rewrite)
**Method:** Track re-run. The paste template and the slot table of `SKILL.md` § The prompt were applied mechanically to the two recorded inputs, and each paste was counted with the exact `python3` one-liner of § Printed output. Coverage was judged by reading the current text against each original sentence. No worker ran `/hex-loop` as an agent, and no goal file was written. Nothing in this file needed web search: the question is about this repository's shipped text. The 4,000-character cap itself is taken from [goal-loops-2026-11.md](goal-loops-2026-11.md) (vendor docs fetched the same day), not re-fetched here.

## Question

The older file's trigger fired: `hex/hex-loop/SKILL.md` (443 lines then, 488 now), `goal-prompt.md` and `goal.md` all changed after 2026-09-23. Two questions:

1. Does the shipped hex-loop still land every sentence-level instruction of the two hand-written goal prompts (plan-sourced and PR-sourced) with `dropped: 0`?
2. Does each rendered `/goal` paste stay under 4,000 characters (2,677 and 3,057 measured on 2026-09-23)?

## Direct answer

1. **Yes, with caveats.** No instruction of either original lacks a landing spot: `dropped: 0` in both (21 and 23 rows). Eight rows per example are now `transformed`, up from 7 and 6. One transformation is a real loss of an owner number: the "every 5 min" wake-up interval became "at least every 20 min" (F25).
2. **Yes, but the headroom is thin.** Measured at `97a4ff6`:

| Example | Default render (`issues` off) | With `issues: on` | Headroom (off / on) | 2026-09-23 |
|---|---|---|---|---|
| Plan source, 3 rounds | **3,420** | 3,490 | 580 / 510 | 2,677 |
| PR source, 2 rounds | **3,768** | 3,838 | 232 / 162 | 3,057 |

Growth is +743 and +711 characters in 65 days. The measured values equal the estimates in goal-loops-2026-11 (3,420 and 3,768) to the character, which confirms them. A same-day recount in the two dogfood files after the `{branch}` slot was filled reads 2,702 and 3,069; the 2,677 and 3,057 above are the older file's figures.

## Inputs

Both inputs are the recorded ones from the older file: the six PR-example extras and the one plan-example extra verbatim, and the fixture `Goal loop:` hint (two `rule:` items, `verify-bypass`, `deep-verify: Verify Deep`; no `issues:` key).

- **Plan source.** The plan file is no longer on disk. The paste depends only on its repo-relative path, its slug and the plan-source criterion, so the render stands. The plan's own `State` and `Repo` column, which drive three printed notes, are the 2026-09-23 values and are unverified now.
- **PR source.** Public pull request 339 of `ocx-sh/ocx` was re-fetched with `gh`: still MERGED (2026-08-28), same-repo, 0 review threads, closing issue 170 CLOSED. Of the 14 issues its body references, 363 and 364 are still OPEN and the other 12 CLOSED. So the two source-derived criteria are unchanged. Branch `hex/pr-339` does not exist in the local checkout.

Render choices that differ from September, each taken from the current text:

- Plan-source criterion is `"every pipeline landed"` (was "every WP merged").
- `{branch}` is `"hex/<slug>"` for both (a MERGED PR takes the new-branch form).
- With `issues` unset, I9's `Session grant:` sentence is deleted.
- I8 now carries a retro-checkpoint sentence naming the goal file.

## Coverage

Rows 1 to 23 are numbered as in the older file. Rows not listed keep their landing spot and note unchanged.

### Example 2 (plan source)

| Row | Original | Now | Verdict |
|---|---|---|---|
| 4 | "Opus 5 subagent orchestrators" | I1 says "sub-orchestrators"; the September wording "deep-reasoning-class" is gone (`353f5da`, 2026-10-04) | transformed: the model name was always dropped; now the capability class is too. The tier of the workers is no longer in the paste. |
| 6 | "escalate and defer into a GitHub issue" | § Issue resolution step 3 routes to a § Would-be issues entry unless I9 grants issues; the default paste deletes the grant (`36a657b`, 2026-11-26) | transformed: the deferral is recorded and listed in DONE as a paste-ready issue, not filed (F26) |
| 21 | "wake-up routines that re-check state every 5 min, pull any idle subagent" | I7: "re-check at least every 20 min"; pulling idle subagents and foreground workers land unchanged | transformed: interval 5 to 20 min (F25) |
| 8 | "Fully implement the plan" | criterion `every pipeline landed`; entry unchanged | landed |
| 17 | "self-refinement loop (max. 3 turns)" | the numeric-cap row still beats the inner-loop row; I8 and § Loop shape say 3 | landed |

Rows 10, 13, 14, 16 and 19 are still `transformed` for the September reasons (narrowed grants, reason text not in the hint). **Verdict: dropped: 0** (21 rows; 8 transformed).

### Example 5 (PR source)

| Row | Original | Now | Verdict |
|---|---|---|---|
| 1 | "Opus 5" orchestrators | as example 2 row 4 | transformed |
| 4 and 14 | "defer into a GitHub issue"; "create a follow-up issue on GitHub" | Would-be issues entries by default (step 3 and step 6) | transformed (F26) |
| 17 | "manual Deep Verify Workflow" | criterion `Deep verify passed` carries the undocumented note; reads not met | transformed as in September; the new note is F27 |
| 23 | "double check the state every 5min" | I7 "at least every 20 min" | transformed (F25) |
| 10 | "document my decision … do not change it" | first match is still the narrowing row; lands verbatim in § Autonomy and rides to workers by I6 | landed |
| 20 and 21 | oci-client fork sentence and its branch-and-PR sentence | one pair in `{grants}`, conditional fragment kept with the sentence it conditions; trailing period stripped | landed |

**Verdict: dropped: 0** (23 rows; 8 transformed).

## Findings

Findings continue the older file's numbering. F1 to F24 were not re-run; a spot check found the F19, F22, F23 and F24 fixes present in the current `SKILL.md`.

| ID | Severity | What | Proposed action |
|---|---|---|---|
| F25 | medium | The owner asked for a re-check "every 5 min". I7 now says "at least every 20 min". The 20-minute figure has no client mechanism behind it ([goal-loops-2026-11.md](goal-loops-2026-11.md) finding 18), but it is also four times looser than the instruction. Both examples carry the sentence. | Owner decision: keep 20 and say so in the row note, or let the hint set the number. |
| F26 | low | The default paste cannot honour "defer into a GitHub issue" or "create a follow-up issue on GitHub". Deferrals and follow-ups go to § Would-be issues and the DONE block. It is the deliberate fail-closed default of `36a657b`; the fixture hint has no `issues: on`. | None for hex-loop. A project that wants the originals' behaviour sets `issues: on` (+70 characters). |
| F27 | low | The PR example's target project now records that no hex skill dispatches its `Verify Deep` workflow (a project-context rule dated 2026-10-25). In September it was documented, so the criterion read as passable. Now it carries the undocumented note and reads `not met`, for the same reason as in example 2. | None: a premise change in the fixture, not a hex-loop defect. |
| F28 | low, unverified | I5 caps `/hex-review` at 3 calls per run: one after all pipelines land and others mid-run. I8 allows N outer cycles, each a review and execute pass, and names a closing `/hex-review`. With N = 3 the two caps can disagree on whether a third cycle or the closing review is allowed. The text does not say. | Reword I5 or I8 so one of them owns the review count. Not run against a live goal session. |

Two observations without a finding number. The I8 retro sentence (about 140 characters) ships in every paste, including those whose goal file has no `Retro checkpoints:` line. And at 232 characters of headroom, the PR example fails the over-budget error (l) if a hint or extras grant grows by about a quarter of a line; both fixture hint allowances are short.

## Gaps

- Not run: the full `/hex-loop` flow as an agent, the goal-file write, the printed note lines, and the error-path cases of [dogfood-hex-loop-error-paths.md](dogfood-hex-loop-error-paths.md). The paste counts are measured; the coverage verdicts are read, not executed.
- The plan source's state and repo column are unverified (file gone).
- The coverage table assumes the hint of the older file. A different hint changes the grant text and the count.
- The 4,000-character cap and the client list are not re-fetched; see goal-loops-2026-11.

## Sources

| Source | Type | Date | Relevance |
|---|---|---|---|
| `hex/hex-loop/SKILL.md`, `hex/hex-loop/assets/goal-prompt.md`, `hex/hex-init/assets/templates/goal.md` | Spec under test | `97a4ff6` | the rendered text |
| [hex-loop-roundtrip.md](hex-loop-roundtrip.md) | Older run, inputs and row numbering | 2026-09-23 | baseline |
| [discuss-goal-loop-examples.md](discuss-goal-loop-examples.md) | Hand-written originals | 2026-09-23 | coverage baseline |
| [goal-loops-2026-11.md](goal-loops-2026-11.md) | Cap, estimates, wake and issue findings | 2026-11-27 | cross-check |
| https://github.com/ocx-sh/ocx/pull/339 and issues 363, 364 | PR and issues (via `gh`) | 2026-11-27 | example 5 source |
| Commits `353f5da` (fast path), `36a657b` (issues opt-in) | Repository history | 2026-10-04, 2026-11-26 | cause of the I1, I5, I7 and I9 changes |
