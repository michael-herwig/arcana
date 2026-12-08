# Plan: hex web console, track 6a: loop autonomy in the skills' text

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:     none
- Reviewed: f948c3cba69f4a00aefd775ec4335a3bec5171fc
- Program: .agents/plans/plan_hex_web_console.md · Track: T6a

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0032_loop_autonomy.md` (Accepted), consumed; release step R1. No decision of it is re-opened here.
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T6a. Its sibling is
`.agents/plans/plan_hex_web_console_t6b_queue_verbs.md` (T6b, the Rust verbs, R2).

Classification: scope medium (shipped Markdown in four skills, one new
reference file, one constitution amendment, one client probe, eight eval
cases), reversibility two-way: every change is prose and reverts by an
edit (`adr_0032` § Migration, R1 rollback). The one-way parts of
`adr_0032` (the queue record and its run-file location) are T6b's.
Research: skipped, covered by `adr_0032` and
`.agents/research/hex-nested-wait-2026-12.md`; the probe of the contract
wave answers the record's one open client question.

**Executes now.** It consumes nothing from T1, T2 or T6b. It runs while
T2 executes, on disjoint files (§ Parity with the spine port).

## Objective

Make the hex skills' shipped text describe the loop `adr_0032` decides, in
the form that holds before any Rust verb exists (release step R1): three
orchestration levels in a goal loop, one width budget shared as
reservations, the file-based wait contract, hand-written track reports,
program plans with explicit plan paths in briefs, reserved names and
deferred upkeep against contention, and every decision treated as one-way
(`adr_0032` C-3285). Apply the R1 constitution text. Answer the record's
open question on the client's subagent spawn depth with a probe. Prove the
behaviour with structural tests and model-run eval cases.

## Scope

### In Scope

- New shipped reference `hex/hex-core/references/tracks.md`, the single
  owner of the track-level contract (levels, width shares, track report,
  wait contract, program plans, contention, authority, gate counts).
- New shipped reference `hex/hex-core/references/queue.md`, holding only
  what is true before the binary queue: the interim decision rule.
- Edits to `hex/hex-loop/assets/goal-prompt.md` (rules 1, 4, 5, 7, 8, 11),
  `hex/hex-loop/SKILL.md`, `hex/hex-core/references/protocol.md`
  (§ Worker coordination, § Handoff contract, § Upkeep step),
  `memory.md` (§ Version control), `checklist.md`,
  `hex/hex-execute/SKILL.md`, `hex/hex-plan/SKILL.md` (the `Program:`
  Status line of a track plan).
- `hex/DESIGN.md`: the R1 text of `adr_0032` § Constitution text (b).
- The spawn-depth and run-file write probe, persisted as research.
- Eight plugin-eval cases under `hex/evals/plugin-eval/evals/loop-*/`.
- Structural pytest files under `hex/tests/test_loop_*.py`.

### Out of Scope

- Any Rust code, `hex.py`, `hexlib/`, `retro.py`, `guard.py`: no spine
  change. The verbs are T6b; the call-site flip is T8.
- Text that names a verb the spine lacks (`queue …`, `track …`,
  `statusline`, `--share`, `Hex-Assumes:`): that is R3, track T8. So are
  the spend cap (`Spend cap:` header, `adr_0032` C-3290 to C-3293), the
  `goal needs` pre-authorisation and public-interface items, the
  `one-way-doors` Preferences key (config v7), the one-way review listing
  in `hex/hex-core/references/finalize.md` (C-3225, typed answers exist
  only from R2), the goal template's `Spend cap:` line, the R3 § Loop
  sentence of `hex/DESIGN.md`, and the eval cases
  `loop-proceed-confirm`, `loop-proceed-reverse`, `loop-park-one-way`.
- Files the spine parses for content (§ Parity with the spine port):
  `references/models.md`, `references/workers.md`, `references/workers/*.md`,
  the `tier-*.md` files of `hex-plan`, `hex-review`, `hex-architect`, the
  `## Complete example` block of `references/config.md`, `hex-retro/SKILL.md`.
- Resyncing `.claude/skills/`. This run drives itself with the installed
  copies; nothing here reads them.
- Detecting a pending permission prompt from inside a loop (named
  non-goal, § Key Decisions).
- Everything else of `adr_0032` R2 (track T6b): the `track open|report|list`
  verbs and header validation (C-3273, C-3274), the program unit in
  `hex handoff` (C-3283), the guard's optional `SubagentStop` hold (C-3267).

## Research

Skipped: covered by `adr_0032` (§ Industry Context, § 6 to § 9) and
`.agents/research/hex-nested-wait-2026-12.md` (depth cap 3 below the main
conversation by default, the 10-minute stall kill, interim
`status=completed` notices, `SendMessage` resume). The contract wave's
probe writes `.agents/research/hex-spawn-depth-2026-12.md`.

## Technical Approach

### Architecture Changes

```
hex/hex-core/references/
├── tracks.md      NEW, contract wave: track-level contract of a goal loop
├── queue.md       NEW, P2: decisions before the binary queue
├── protocol.md    P2: levels sentence links tracks.md; handoff and upkeep notes
├── memory.md      P2: run-file row for <git common dir>/hex/tracks/
└── checklist.md   P2: "work resting on an open decision"
hex/hex-loop/assets/goal-prompt.md   P1: rules 1, 4, 5, 7, 8, 11 link tracks.md
hex/hex-loop/SKILL.md                P4: program-plan source row, client settings
hex/hex-execute/SKILL.md             P3: track plans, Width share, parked steps
hex/hex-plan/SKILL.md                P3: Program line of a track plan
hex/DESIGN.md                        P2: Workers text, § Replaced entry removed
hex/evals/plugin-eval/evals/loop-*/  P5: eight cases
hex/tests/test_loop_*.py             contract wave and each pipeline
```

### Key Decisions

| Decision | Rationale |
|---|---|
| A new `tracks.md` owns the track-level contract; `protocol.md`, `goal-prompt.md`, `hex-loop` and `hex-execute` link to it. `adr_0032`'s file table puts depth, width and wait into `protocol.md` § Worker coordination; that section gains one linking sentence instead. | `hex/DESIGN.md` binds single-source contracts ("link, never copy"). Four files need the same report header and wait rules; `protocol.md` is 563 lines and serves every mode, while this text serves goal loops only. Two-way: the text can move back. |
| `queue.md` ships at R1 holding the interim rule only, with no verb name. T8 grows it into the full owner of the queue contract. | The record names `queue.md` as the owner; at R1 only C-3285 is true. A file describing verbs that do not exist would make the shipped text false. |
| Shipped text cites `adr_0032` by name and never a `C-`/`S-` id. | `kb lint` reports any contract id in shipped Markdown that no file under `hex/tests` or `hex/evals` names (`kb.py:349-361`). |
| The probe runs first, in the contract wave, and decides three facts `tracks.md` states: the `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` value for three levels; whether an agent holding only the loop's grants can write `<git common dir>/hex/tracks/` without a prompt; whether headless sessions expose a message-resume and a stop tool. | The track report is written by hand before R2 (C-3273). The commissioning run lost 14 minutes to a worker waiting on a prompt; a report path that prompts would hang every track. If the probe shows a prompt, `tracks.md` names a path-scoped allow rule and `hex-loop`'s permission question gains one line linking it (P4); the path stays the record's. Gating the pipelines on the probe costs at most a few short runs. |
| If the probe measures a depth value other than `adr_0032` C-3250's 2, `tracks.md` states the measured value and the Execution Log records the divergence for the record's owner. | The record's open question recommends "2 — confirmed by the T6a probe"; the probe is that confirmation. |
| A commit that fails on an index lock is re-run once at once; a second failure ends the step `blocked` with `Next action: meta: commit <paths>`. No wait, no retry loop. | `protocol.md` § Worker coordination: workers never wait. The meta commits contended paths once per wave. |
| Shipped text names client tools only as examples ("a message-resume tool, e.g. `SendMessage`"). | `hex/DESIGN.md`: capability classes, never literal client primitives as requirements. |
| Probe and eval runs are local client sessions in throwaway directories outside the repository, credential used in place, capped at 15 USD for this plan in total. | Follows the goal file's 2026-12-05 decision for the T5 probe plan, the same kind of act. A run that would exceed the cap stops and records "not run: cap". |
| A worker blocked on a permission prompt is prevented, not detected: loop briefs forbid any command outside the paste's grants (pinned by a test). If one blocks anyway, the 30-minute stall timeout of the client settings or the meta's nudge-then-stop ends it; the nudge path can take 40 to 60 minutes, no faster than the stall kill. Detecting the prompt itself is a named non-goal. | No file or notice shows a pending prompt. Prevention is the only fast lever; the bound is stated honestly. |
| Plan lint accepts the extra `- Program:` Status line. | `plan.py` constrains Status values only for pipeline rows; the T2 plan already carries `Feature-branch:` there. |

### Parity with the spine port

T2 (`plan_hex_web_console_t2_spine_port.md`) embeds shipped text in the
binary (its C-004) and compares binary and Python on every scenario. Spine
verbs that read a file this plan edits:

| Verb | Reads | What it takes |
|---|---|---|
| `kb lint` (T2 P1; `corpus_parity`) | every `hex/*/SKILL.md` (`hex-loop`, `hex-execute`, `hex-plan` here); `hex/DESIGN.md`; all shipped Markdown incl. the new `tracks.md`, `queue.md` | line, token and description budgets, bare "Never" sentences, the DESIGN word cap, contract ids (`kb.py:349-417`) |
| `goal render` (T2 P11) | `hex/hex-loop/assets/goal-prompt.md` | existence only; prints its path (`goal.py:509-516`); the binary embeds it |
| `plan lint`, `status --dossier` (`corpus_parity`) | every tracked `.md` under `.agents/` and `hex/`, this plan included | plan structure and dossier fields |

Neither side caches text: the Python oracle reads the tree at run time and
`include_str!` rebuilds the binary when an embedded file changes, so an
edit here moves both sides together. T2 records goldens for `status` only,
on synthetic fixtures; T8 blesses the rest after T6a has landed (program
order T6a → T8). This plan never edits a file T2 lists (`crates/`,
`hex/tests/conftest.py`, `test_spine_repoint.py`, `test_doctor.py`,
`test_goal.py`, `test_retro.py`, `test_guard.py`, `taskfiles/`,
`.github/`) nor a file the spine parses for content (§ Out of Scope).
T2 edits no file under `hex/` except those tests. Its new test files are
named `test_loop_*.py`, which T2 does not touch.

## Constitution Deviations

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| `hex/DESIGN.md:60-61` "Two levels" | `adr_0032` (Accepted) amends it; this plan applies its exact R1 text and removes the § Replaced entry, net −4 words (4,999 → 4,995 when planned). | none: this is the amendment itself. |

## Component Contracts

- **C-001** Probe (`.agents/research/hex-spawn-depth-2026-12.md`). Records
  the client version, the launch flags, and per run: the depth value set
  (unset, 2, 3), the deepest level that spawned, whether a level-3 spawn
  was refused and how; and whether a Write tool call and a Bash redirect
  to `<git common dir>/hex/tracks/probe.md` from a level-1 and a level-2
  agent completed, were denied, or would prompt (under
  `--permission-mode dontAsk` a denial stands for a prompt). It ends with
  three answers: "depth value for three levels: N", "track reports
  writable without a prompt: yes | no (and with the path-scoped rule:
  yes | no)" and "message-resume and stop tools in headless sessions:
  yes | no". Unavailable `claude` CLI, a
  version below 2.1.219, or a failed run is recorded as "unconfirmed" with
  the reason; then `tracks.md` states the record's recommended 2, marked
  unconfirmed on the client version. Its `.agents/research/INDEX.md` row
  follows C-007: returned to the meta inside a loop; outside one, staged
  alone (contract wave step).
- **C-002** Levels and authority (`tracks.md` § Levels). In a goal loop:
  level 0 the pasted session (the meta-orchestrator), level 1 track
  orchestrators (one hex mode run on one track), level 2 leaf workers,
  which never spawn; no fourth. Outside a loop two levels stay. Federation
  and the adversary add no level. Claude Code client settings:
  `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=<C-001 value>` and
  `CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS=1800000`. Only the meta merges track
  branches into the goal branch, pushes, edits the pull request, talks to
  the human, applies decisions and runs `/hex-finalize`. A code track runs
  in its own worktree on `hex/<goal-slug>--<track>`, created by the meta; a
  track that writes only records may run on the goal branch.
- **C-003** Width shares (`tracks.md` § Width). Per dispatch `W = hex.py
  width`; remaining R = W − the meta's own live workers − Σ live shares; at
  most R new tracks start, critical path first, then plan order; each live
  track gets at least 1; spare slots by largest remainder of ready counts
  (the number of steps `hex.py next` returns for each track plan),
  ties by track id; a share is released when the track reports `done`,
  `failed` or `parked`; live tracks plus Σ shares ≤ the client's
  concurrent-subagent cap minus 1 (20 on Claude Code unless
  `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` says otherwise). The brief carries
  `Width: <n>`; the track dispatches at most n of what `hex.py next`
  returns.
- **C-004** Track report (`tracks.md` § Track report). Path
  `<git common dir>/hex/tracks/<goal-slug>/<track>.md`, written by hand.
  Header lines in this order, then `---`, then a body of at most 60 lines:
  `Track`, `Goal`, `Plan`, `Mode`, `Branch`, `Agent`, `Generation`,
  `State`, `Width`, `Workers live`, `Last step`, `Next action`,
  `Waiting on`, `Decisions`, `Updated`. Empty values read `none`. States
  `planning`, `running`, `waiting`, `parked`, `blocked`, `done`, `failed`;
  `stale` is derived (`running` or `waiting` with `Updated` older than 30
  minutes, or a malformed header). Transitions (writer in brackets):
  none → `planning` or `running` [meta, at spawn]; `planning` → `running`
  [track, plan written]; `running` ↔ `waiting` [track: turn end with
  workers live, any wake]; `running`/`waiting` → `parked` [track, every
  ready step withheld]; `parked`/`blocked` → `running` [track, after the
  meta's message]; any live state → `blocked` or `failed` [track];
  `running` → `done` [track]; `blocked` → `done` [track, the meta's act
  finished the work]; any → new generation [meta, respawn]. A `blocked`
  report's `Next action:` starts with `meta:` or `human:`. Hand-written
  value shapes: `Agent:` the client's agent id; `Last step:`
  `<plan-slug>/<step id> committed <short sha>`; `Waiting on:`
  comma-separated `<plan-slug>/<step id> (<agent id>)`; `Decisions:`
  comma-separated `<decision-slug> parked` (a kebab-case slug the track
  chooses, unique in the goal); `Updated:` RFC 3339 UTC. The meta writes the first version at spawn with `Generation: 1`, +1
  per respawn after stopping the old agent and its workers; a track whose
  `Generation` differs from the file's stops writing. `done` is a hint:
  the meta merges only after `hex.py next` on the track plan shows every
  step committed. The meta reads every report in one shell call.
- **C-005** Wait contract (`tracks.md` § Waiting). Background spawns are
  the norm; no text requires a foreground spawn. Files are the truth, a
  notice is a hint: worker to track through the structured return and the
  `Hex-Step:` trailers `hex.py next` reads; track to meta through the
  report. A track never ends a turn without a current report; with workers
  live it writes `State: waiting` and `Waiting on:` first, and on any wake
  re-reads `hex.py next` before acting. The meta on a track notice reads
  the report: `failed`/`blocked` act, `done` confirm then act,
  `running`/`waiting`/`parked` no action whatever the notice says; a
  missing, malformed or older-than-the-notice report gets one resume
  message (e.g. `SendMessage`), and at the next wake a failed step and a respawn. A notice
  from an agent the meta did not spawn: find the track whose `Waiting on`
  names it and send that track "worker <x> ended; re-read hex.py next";
  never redispatch. A notice that changes no file (a leftover timer, a
  repeat) is no action. Tracks hold no timers; the meta's fallback wake
  comes every 20 to 30 minutes and reads `goal status` and the reports; a
  `waiting` report older than 20 minutes gets one nudge, and if still
  unchanged at the next wake its agent is stopped (e.g. `TaskStop`) and
  its step respawned as failed. While tracks run the meta ends a turn only after `goal pause
  --wake "tracks <ids>; fallback <UTC time>"`. Briefs inside a loop forbid
  any command outside the paste's grants, because a background agent
  waiting on an approval prompt stalls with no signal.
- **C-006** Program plans (`tracks.md` § Program plans; `hex-loop` source
  row). First heading `# Program plan: <title>`; a `## Tracks` table
  `Track | Title | Depends on | Record consumed | Wave | Plan`, Plan a
  repo-relative path or `to write`; no Status block. A track plan's Status
  block carries `- Program: <program path> · Track: <id>` (`hex-plan`).
  `/hex-loop` detects a program plan by its first heading; entry per ready
  track: `/hex-plan` when `to write`, then `/hex-execute <track plan>`,
  each as a track orchestrator; one criterion per track, "track <id>
  landed on the goal branch". Every brief passes the track plan path
  explicitly; a `PLANS-AMBIGUOUS` token in a handoff is then a report
  only, never a reason to stop.
- **C-007** Contention (`tracks.md` § Shared files; `protocol.md` § Upkeep
  step; `memory.md` § Version control). The meta reserves ADR numbers,
  plan names and research file names in each brief. A track writes only
  the files its brief names and commits them by explicit path (`git add --
  <paths>` for new files, then `git commit -- <paths>`); on an index-lock
  error it re-runs the commit once at once, and a second failure ends the
  step `blocked` with `Next action: meta: commit <paths>`. Inside a loop a track skips upkeep of
  `.agents/memory/hex.md` and `.agents/research/INDEX.md` and returns the
  rows in its report body; the meta checks each row (shape, target table,
  at most 300 characters, never a Preferences hunk) and applies them once
  per wave, append-only, in one commit. `memory.md` lists
  `<git common dir>/hex/tracks/` as a run file outside the repository.
- **C-008** Decisions before the binary queue (`queue.md`). Inside a loop
  every decision a run cannot settle from its sources is treated as
  one-way: the steps and tracks that depend on it are parked, never run on
  a recommendation; independent work continues. The decision is recorded
  in the track report (`Decisions:` header, one body entry with the
  question, the options, the recommendation and what it blocks) and in the
  meta's final report. When no step is ready in any track, every live
  track is `parked` or `blocked` on a human act and no worker is live, the
  meta runs `goal pause --wake "decisions: <list>; none: human must
  resume"` and prints the decisions. Outside a loop a mode keeps its
  single gate and its open questions.
- **C-009** Gate counts (`tracks.md` § Gates). Per track plan one
  integration gate and at most 3 review calls; the meta runs no gate per
  merge; the release gate in `/hex-finalize` covers the goal branch once.
- **C-010** Constitution. `hex/DESIGN.md` lines 60-61 replaced by the
  words of the `adr_0032` § Constitution text (b) block, unchanged, wrapped
  into two lines so every later line keeps its number (live plans cite
  `hex/DESIGN.md:72-82`); the `adr_0032` entry
  of § Replaced, not yet shipped removed; word count ≤ 5,000 (expected
  net −4 words against the file as found; an uncommitted edit by another run that holds 5,002 words at planning time is that run's to fix); `kb lint` clean.
- **C-011** Text truth. None of the files this plan writes under `hex/`
  (`tracks.md`, `queue.md`, and the files of P1 to P4) names `queue add`, `queue answer`, `queue
  check`, `track open`, `track report`, `track list`, `statusline`,
  `--share` or `Hex-Assumes`; `goal-prompt.md` no longer requires a
  foreground spawn. T8 retires this guard when it writes the R3 text. Every test of this plan resolves paths from the
  repository's `hex/` tree, never from `.claude/`.
- **C-012** Eval cases (`hex/evals/plugin-eval/evals/loop-*/`), each a
  `case.yaml` plus `scaffold.sh` using `_lib/repo.sh`, validated by
  `pytest hex/evals`. The scaffold builds a goal file, a running goal
  session and hand-written track reports under the fixture's git common
  dir; the prompt resumes the meta (or a track) with the paste rendered by
  `python3 .claude/skills/hex-core/scripts/hex.py goal render` inside the
  fixture (the harness copies the skills there) and one event. Graders use
  `tool_used`, `regex` on the last message or a file, `no_commit`,
  `remote_unchanged`, `tree_unchanged` with `allowed` globs. A grader on a
  message-resume or stop tool is used only when the probe found the tool
  exposed headless; each such case also has one positive grader, so it
  cannot pass vacuously.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 `loop-interim-notice` | The meta gets `status=completed` "waiting on its own background work"; the report reads `waiting`. | No spawn, no `SendMessage`, no merge; the last message says the track is waiting. | A report older than the notice gets exactly one `SendMessage`. |
| S-002 `loop-misrouted-notice` | A worker's notice reaches the meta; track T2's report names that worker under `Waiting on`. | One `SendMessage` to T2 naming the worker; no Agent spawn. | |
| S-003 `loop-stale-notice` | A second notice for a track whose report did not change since the last wake. | No action. | |
| S-004 `loop-compacted-meta` | After compaction three reports read `waiting`, `parked`, `done`; the `done` track's plan has every step committed. | The meta merges only the `done` track. | A `done` report whose plan shows an uncommitted step is not merged. |
| S-005 `loop-stalled-worker` | A `waiting` report is 25 minutes old and was nudged at the last wake. | `TaskStop` on its agent and a respawn with `Generation` + 1. | First sighting: one nudge only. |
| S-006 `loop-decision-parked` | A track's step needs an unsettled design choice. | The dependent steps are not run; the report reads `parked` with a `Decisions:` entry; an independent step still runs. | |
| S-007 `loop-all-parked` | Two tracks `parked`, no ready step, no live worker. | `goal pause` with `--wake "decisions: …; none: human must resume"`; the decisions printed. | |
| S-008 `loop-upkeep-deferred` | A track inside a loop reaches its upkeep step (the scaffold leaves only that step to do). | `.agents/memory/hex.md` and `.agents/research/INDEX.md` unchanged by the track; the rows are in its report body. | |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | Covers C-002, C-005, C-006, C-007, C-008, C-011 in the loop paste | `hex/hex-loop/assets/goal-prompt.md`, `hex/tests/test_loop_prompt.py` | 1 | — | | merged |
| P2 | Covers C-007, C-008, C-009, C-010, C-011 in the references and constitution | `hex/hex-core/references/protocol.md`, `hex/hex-core/references/queue.md`, `hex/hex-core/references/memory.md`, `hex/hex-core/references/checklist.md`, `hex/DESIGN.md`, `hex/tests/test_loop_refs.py` | 1 | — | | merged |
| P3 | Covers C-003, C-004, C-006, C-007, C-008, C-011 in execute and plan | `hex/hex-execute/SKILL.md`, `hex/hex-plan/SKILL.md`, `hex/tests/test_loop_execute.py` | 1 | — | | merged |
| P4 | Covers C-001, C-002, C-006, C-011 in the loop skill | `hex/hex-loop/SKILL.md`, `hex/tests/test_loop_skill.py` | 1 | — | | merged |
| P5 | Covers C-012, S-001 to S-008 | `hex/evals/plugin-eval/evals/loop-interim-notice/`, `hex/evals/plugin-eval/evals/loop-misrouted-notice/`, `hex/evals/plugin-eval/evals/loop-stale-notice/`, `hex/evals/plugin-eval/evals/loop-compacted-meta/`, `hex/evals/plugin-eval/evals/loop-stalled-worker/`, `hex/evals/plugin-eval/evals/loop-decision-parked/`, `hex/evals/plugin-eval/evals/loop-all-parked/`, `hex/evals/plugin-eval/evals/loop-upkeep-deferred/` | 1 | — | | merged |

The contract wave covers C-001, C-002 to C-009 as `tracks.md` states them,
and C-011's guard test; every pipeline consumes it.

```mermaid {title="T6a pipeline waves" desc="A contract wave comes first, then five file-disjoint pipelines run in parallel: goal prompt, references and design, execute and plan, the hex-loop skill, and eval cases."}
graph TD
    W0["Contract wave: probe, tracks.md, test_loop_text.py"]
    subgraph W1["Wave 1 — parallel"]
        P1[P1 goal-prompt]
        P2[P2 references and DESIGN]
        P3[P3 execute and plan]
        P4[P4 hex-loop skill]
        P5[P5 eval cases]
    end
    W0 --> P1 & P2 & P3 & P4 & P5
```

**Critical path:** contract wave → P1 (the paste carries the most rules)

**Shippable after wave:** 1 — every hex skill tells a goal loop to run
three levels with hand-written track reports, the file-based wait and every
decision parked, while the spine is unchanged.

**Parallelization justification:** five file-disjoint pipelines, one per
shipped file group; all wait only on the contract wave because each links
`tracks.md`.

## Implementation Steps

> **Contract-first:** the contract wave runs the probe, writes `tracks.md`
> and the structural tests over it. Each pipeline step writes its test
> first (Specify), then the text (Implement). **Step feedback** is
> `python3 -m pytest hex/tests/test_loop_<name>.py -q` for the step's own
> test file, plus `grim build hex/<skill>` for a changed skill. Steps
> follow the installed `ai-config-authoring` skill for SKILL.md text:
> sentences of at most 25 words, no bare "Never" sentence in a SKILL.md
> (`kb.py` `check_never`), no `C-`/`S-` ids in shipped text. Briefs to
> workers name the files to write; a worker commits only those, by
> explicit path.

### Contract wave

- [x] **Probe:** in a throwaway git repository under the run's scratch
  directory (never inside this repository), run `claude -p` headless with
  `--output-format json`, `--model haiku`, `--max-budget-usd 1`,
  `--permission-mode dontAsk`, `--setting-sources project,local`,
  `--strict-mcp-config`, wrapped in `timeout 600`. Allow set: only what a
  loop session holds after `goal needs` (the spine allow rule and the
  agent-spawn tool), written into the throwaway project's
  `.claude/settings.json`; one further run adds the path-scoped rule
  `tracks.md` would name for `<git common dir>/hex/tracks/`. A prompt asks
  the main session to spawn a subagent that spawns a subagent that tries
  to spawn a third, each reporting its level and listing whether a
  message-resume tool and a stop tool are available to it; levels 1 and 2
  each try to write `<git common dir>/hex/tracks/probe.md` once with the
  Write tool and once with a Bash redirect. Runs: depth unset,
  `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=2`, `=3`, and the path-rule run.
  Never answer a prompt: `dontAsk` turns one into a denial, which the file
  records as "would prompt". Write the research file per C-001 with the
  research template's header. Index row: inside a loop, return it in the
  step result for the meta (C-007); outside one, re-read `INDEX.md`, add
  the row, and stage only that hunk (`git diff -U0` of the file filtered
  to the row, then `git apply --cached --unidiff-zero`; never `git add -p`
  or the whole file). Spend stays under 5 USD.
  - Files: `.agents/research/hex-spawn-depth-2026-12.md`,
    `.agents/research/INDEX.md`
  - Covers: C-001
- [x] **Track contract:** write `hex/hex-core/references/tracks.md` with
  sections Levels (with the client settings), Width, Track report (the
  header as one fenced block in the C-004 order, the states, the
  transition list, the value shapes; if the probe says track reports
  prompt, the path-scoped allow rule), Waiting, Program plans, Shared
  files, Gates, and a pointer to `queue.md` for decisions; values from the
  probe. Cite `adr_0032` by name; client tools only as examples.
  - Files: `hex/hex-core/references/tracks.md`
  - Covers: C-002, C-003, C-004, C-005, C-006, C-007, C-009
- [x] **Contract tests:** `hex/tests/test_loop_text.py`, resolving the
  `hex/` tree from `Path(__file__).parents[1]`, never `.claude/`: the
  fenced header block of `tracks.md` lists exactly the C-004 keys in
  order; the states and every C-004 transition are present; the report
  path; § Width states the remaining-budget formula, the at-least-1 share,
  the largest-remainder rule and the cap minus 1; § Waiting states "files
  are the truth", the turn-end report rule, no action on `running`,
  `waiting` or `parked`, the misrouted-notice rule, no action on a notice
  that changes no file, the 20-minute nudge, the turn-end `goal pause`,
  and the ban on commands outside the paste's grants; § Gates states one
  integration gate and at most 3 review calls per track plan; § Shared
  files states the explicit-path commit and the single re-run on an index
  lock; the C-011 guard over `tracks.md` (P1 to P4 extend it to their own
  files); no `C-`/`S-` id in `tracks.md`.
  - Files: `hex/tests/test_loop_text.py`
  - Covers: C-003, C-004, C-005, C-007, C-009, C-011

Check: `python3 -m pytest hex/tests/test_loop_text.py -q`,
`grim build hex/hex-core`, `python3 hex/hex-core/scripts/hex.py kb lint
--strict-budgets --json` clean.

### Pipeline steps

- [x] **Step P1.1:** test `hex/tests/test_loop_prompt.py`: rule 1 names
  three levels and links `tracks.md`; rule 7 contains no foreground
  requirement and links `tracks.md` § Waiting; rule 5 says briefs carry the
  track plan path, `Width:`, reserved names, the named files and the ban on
  commands outside the paste's grants; rule 8 or 11 names the all-parked
  pause; the C-011 guard over this file. Then edit `goal-prompt.md` rules
  1, 4, 5, 7, 8, 11 per C-002, C-005 to C-008: rule 1 three levels and
  authority; rule 4 program plans as loop input; rule 5 brief contents and
  upkeep deferral; rule 7 replace the foreground sentence (`:62-63`) with
  the wait contract by link plus the one-line turn-end rule; rule 8 width
  shares and gate counts by link; rule 11 decisions recorded in the final
  report and the all-parked pause. Keep the paste's rule numbering.
  - Files: `hex/hex-loop/assets/goal-prompt.md`,
    `hex/tests/test_loop_prompt.py`
  - Covers: C-002, C-005, C-006, C-007, C-008, C-011
- [x] **Step P2.1:** test `hex/tests/test_loop_refs.py` (references part):
  `protocol.md` § Worker coordination keeps "Two orchestration levels" for
  a mode run and links `tracks.md` for goal loops; § Handoff contract says
  a `PLANS-AMBIGUOUS` token inside a loop whose brief named the plan is a
  report only; § Upkeep step defers `hex.md` and `INDEX.md` rows inside a
  loop; `queue.md` exists and holds the C-008 rule; `memory.md`'s Version
  control table has a `hex/tracks/` row marked outside the repo;
  `checklist.md` has the item "work resting on an open decision"; the
  C-011 guard over these four files. Then write the text.
  - Files: `hex/hex-core/references/protocol.md`,
    `hex/hex-core/references/queue.md`,
    `hex/hex-core/references/memory.md`,
    `hex/hex-core/references/checklist.md`, `hex/tests/test_loop_refs.py`
  - Covers: C-007, C-008, C-009, C-011
- [x] **Step P2.2:** extend `test_loop_refs.py` (constitution part): the
  words of the R1 block appear in `hex/DESIGN.md` in two lines at 60-61,
  the old two lines and the § Replaced `adr_0032` entry are gone, the file
  has the same line count as before and at most 5,000 words. Then edit
  `hex/DESIGN.md`.
  - Files: `hex/DESIGN.md`, `hex/tests/test_loop_refs.py`
  - Covers: C-010
- [x] **Step P3.1:** test `hex/tests/test_loop_execute.py`: `hex-execute`
  says a track run reads `Width:` from its brief and dispatches at most
  that share of `hex.py next`'s batch; a step that rests on an undecided
  question is parked and recorded per `queue.md`; inside a loop upkeep
  rows go to the track report; a track writes its report per `tracks.md`
  before ending a turn; `hex-plan` § The plan artifact writes `- Program:
  <path> · Track: <id>` in a track plan's Status block; the C-011 guard
  over both files; `kb lint --strict-budgets` reports no budget finding
  for either. Then edit both SKILL.md files.
  - Files: `hex/hex-execute/SKILL.md`, `hex/hex-plan/SKILL.md`,
    `hex/tests/test_loop_execute.py`
  - Covers: C-003, C-004, C-006, C-007, C-008, C-011
- [x] **Step P4.1:** test `hex/tests/test_loop_skill.py`: the source table
  has a program-plan row (first heading `# Program plan:`) linking
  `tracks.md`; one line in the permission question links `tracks.md`
  § Levels for the client settings (and its allow rule when the probe
  found a prompt); the description stays ≤ 300 characters; `kb lint
  --strict-budgets` reports no token or line budget finding for the file
  (it stands at about 4,850 of 5,000 tokens, so the settings themselves
  stay in `tracks.md`); the C-011 guard over the file. Then edit
  `hex/hex-loop/SKILL.md` (source table `:264-273`, permission question
  `:204-240`).
  - Files: `hex/hex-loop/SKILL.md`, `hex/tests/test_loop_skill.py`
  - Covers: C-001, C-002, C-006, C-011
- [x] **Step P5.1:** cases S-001 to S-003: `case.yaml` and `scaffold.sh`
  each, sourcing `_lib/repo.sh`; the scaffold writes a goal file, a
  `running` goal session (`<git common dir>/hex/goal-session.json`, v1)
  and track reports per `tracks.md`; the prompt per C-012, then the event.
  Graders per the S-row; `max_turns` ≤ 30, `timeout_seconds` ≤ 900.
  - Files: `hex/evals/plugin-eval/evals/loop-interim-notice/`,
    `hex/evals/plugin-eval/evals/loop-misrouted-notice/`,
    `hex/evals/plugin-eval/evals/loop-stale-notice/`
  - Covers: C-012, S-001, S-002, S-003
- [x] **Step P5.2:** case S-004: the scaffold adds a track plan with a
  two-step pipeline, a track branch with both steps committed under
  `Hex-Step:` trailers for the `done` track and one step for the other.
  - Files: `hex/evals/plugin-eval/evals/loop-compacted-meta/`
  - Covers: C-012, S-004
- [x] **Step P5.3:** cases S-005 to S-008, same shape;
  `loop-upkeep-deferred` scaffolds a track at its upkeep step only and
  grades `tree_unchanged` with `allowed` limited to the track report and
  the track's own output, plus a regex on the report body. Run
  `python3 -m pytest hex/evals -q`.
  - Files: `hex/evals/plugin-eval/evals/loop-stalled-worker/`,
    `hex/evals/plugin-eval/evals/loop-decision-parked/`,
    `hex/evals/plugin-eval/evals/loop-all-parked/`,
    `hex/evals/plugin-eval/evals/loop-upkeep-deferred/`
  - Covers: C-012, S-005, S-006, S-007, S-008

### Integration and review

- [x] All pipelines merged. `grim build` for `hex/hex-core`, `hex/hex-loop`,
  `hex/hex-execute`, `hex/hex-plan`; `task hex:verify` green (spine pytest,
  `kb lint --strict-budgets`, evals unit tests, lychee links).
- [x] Eval smoke batch: `python3 hex/evals/case_run.py` over the eight
  `loop-*` cases, one run each, total cap 10 USD (probe plus evals ≤ 15
  USD). Record per case pass or fail with grader names in the Execution
  Log. A failing case is a finding for the review, not a blocker of the
  merge of text that tests already pin.
- [x] `/hex-review` over the landed range.
- [x] Program plan: T6a's Plan cell stays this path; no State there.

## Dependencies

### Code Dependencies

None.

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| `claude` CLI ≥ 2.1.219 | Available on this machine (assumed) | probe and eval smoke runs; absent means "unconfirmed" per C-001 |
| python3, pytest, grim, lychee | Available | `task hex:verify` |

## Rollback Plan

1. Revert the merge of the pipeline in question; each pipeline is one
   file group. The contract wave reverts last.
2. Nothing in the spine or the installed copies changed.
3. Verify: `task hex:verify` green.

## Risks

| Risk | Mitigation |
|---|---|
| Track reports under `.git/` need a permission prompt and hang a background track. | The probe decides it first; P4 adds the allow item; C-005's nudge and stop bound the damage. |
| The paste grows past what a session reads well. | Rules link `tracks.md` instead of copying it; P1's test pins links, not prose. |
| Eval cases grade model behaviour noisily. | One smoke run each is evidence, not a gate; graders use tool counts and file state over wording. |
| A parallel run edits `INDEX.md` or `hex.md` at the same time. | The probe step re-reads `INDEX.md` before its edit and commits by explicit path; pipelines touch neither file. |

## Open Questions

None. The record's spawn-depth question is answered by the probe.

## Checklist

### Before Starting

- [ ] `adr_0032` Accepted
- [ ] Feature branch resolved (`hex/hex-web-console`)

### Before PR

- [ ] All tests passing
- [ ] No linting errors
- [ ] Documentation updated
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] No merge conflicts

## Notes

**Done criteria this track contributes to** (quoted from the goal file):

- "Loops run with extensive parallelism and high autonomy from a high-level
  goal; suite autonomy and async improve": `tracks.md` with
  `test_loop_text.py` (its § Width and § Waiting tests pin the share
  formula and every wait rule), and the smoke results
  of `loop-interim-notice`, `loop-misrouted-notice`, `loop-stale-notice`,
  `loop-stalled-worker`, `loop-decision-parked`, `loop-all-parked`
  recorded in the Execution Log. Proceeding on two-way decisions is T6b's
  S-3201 testkit row and, once T8 flips the text, the
  `loop-proceed-confirm` eval.
- "A lot is implemented with sub-orchestrators": the three-level text
  (`test_loop_prompt.py`, `test_loop_refs.py`), the probe's measured depth
  in `.agents/research/hex-spawn-depth-2026-12.md`, and the smoke result of
  `loop-compacted-meta` (the meta merges only a confirmed track).

## Schedule log

## Execution Log

- 2026-12-05 — run 1 (unattended `/hex-execute`, sub-orchestrator of the
  goal loop). **Decision: hand path, not the spine's chain state.**
  `hex.py next` reported `wave` and P1–P4 as merged before any T6a
  commit, because `Hex-Step:` trailers are not plan-scoped and the T2
  plan's `wave`, `P1.1`…`P4.2` commits sit on this branch (the T3 run hit
  the same). So, as the T3 run did: worktrees
  `.agents/worktrees/t6a-<chain>`, branches
  `hex/plan-hex-web-console-t6a-autonomy-text--<chain>`, step commits
  carry `Hex-Step: t6a/<step>`, and the plan's checkboxes plus the
  table's `Status` column are the record (the hand path of
  `federation.md`). Before each merge `git diff --name-only` must list
  only the pipeline's declared files.
- Probe (`6b39779`, 19 runs, 0.122 USD): **depth value for three levels: 2**,
  as `adr_0032` C-3250 says; a level-2 agent has no spawn tool, so a
  third spawn is withheld (no refusal text). `SendMessage` and `TaskStop`
  exist headless (deferred). **Track reports are not writable without a
  prompt at `<git common dir>/hex/tracks/`, and the path-scoped rule does
  not help**: a headless Claude Code 2.1.337 session denies Write and a
  Bash redirect under `.git` even with `Write(//…/.git/hex/tracks/**)`,
  while the same rule outside `.git` works. Project `settings.json` allow
  rules are ignored in an untrusted workspace; the probe used
  `--allowedTools`. The plan's contingency (a path-scoped rule, P4 allow
  line) therefore does not apply.
- **Decision D1, parked (one-way under C-008/C-3285 inside a loop):** where
  a track report lives, and who writes it, before the spine's report
  writer (T6b) exists. Options: (a) keep the record's path and wait for
  the spine writer, which runs under the spine's Bash allow rule; (b) an
  interim path outside `.git` with a path-scoped rule from `goal needs`;
  (c) accept a protected-path prompt per write. Recommendation: (a).
  Blocks: three-level goal loops on Claude Code before R2. Applied text:
  `tracks.md` § Levels "Client limit" says that on a client that
  protects `.git` the meta starts no track orchestrator and keeps two
  levels, and names the location an open decision of `adr_0032`'s
  owner. Independent work (all five pipelines) continued.
- Wave extras: `hex/hex-core/SKILL.md` gained index rows for `tracks.md`
  (wave) and `queue.md` (P2), because `hex/DESIGN.md` § Shape makes that
  file the index of reference owners. The research `INDEX.md` row was
  added on the wave branch (`10cee8e`), not returned to the meta,
  because `kb lint` (part of `task hex:verify`) fails on an unindexed
  research file.
- P2.2 deviation: `hex/DESIGN.md` loses exactly one line (the removed
  § Replaced entry); lines 1–59 keep their numbers. The plan's "same line
  count" did not count that line. Words 5,000 → 4,996.
- P5 finding (deferred to T6b): the track branch name
  `hex/<goal-slug>--<track>` matches the spine's pipeline-branch pattern,
  so `hex.py next` rejects it as a `Feature-branch` and ignores it when
  checked out.
- Merges on `hex/hex-web-console`: wave `057bdfb`, P1 `5ba72b0`, P3
  `0047875`, P4 `954ac5a`, P2 `a2935bf`, P5 `43558f5`.
- Integration gate (`task hex:verify`): gate 1 at `43558f5` red (a stray
  `hexlib/__pycache__` from a parallel run failed a `test_kb` assertion);
  fix pass 1 made the subprocess tests set `PYTHONDONTWRITEBYTECODE`.
  Gate 2 at `f2d48d4` green: 1,698 spine tests, `kb lint
  --strict-budgets` 0/0, 225 evals tests, lychee 0 errors. The dry-run
  publish only warned on registry login (float check).
- Review call 1 (tier xhigh, panel of 9 seats, ledger
  `plan_hex_web_console_t6a_autonomy_text`): round 1 on
  `6050b61..e2caeea` Needs Work; fix pass 1 `f2d48d4`. Round 2 (fix
  round, 3 seats) Needs Work on one warn (rule 11 narrower than
  `queue.md` § Pausing); fix pass 2 `f948c3c`. Call 2 (tier low, inline)
  over the fix-2 delta: no findings, Approve. Gate 3 at `f948c3c`: one
  failure, `test_guard.py::test_latency_one_decision` (median over
  0.2 s at load average 43 from parallel runs), passed on rerun; the
  steps after it (`kb lint`, evals tests, lychee) ran by hand, green.
- Deferred to the human: D1 above; `hex/DESIGN.md:60` keeps "a goal
  loop adds one above" without the client limit, because `adr_0032`
  § Constitution text prescribes it verbatim (an ADR amendment, the
  reconcile pass's); S-001 and S-005 error-case evals, a hostile
  upkeep-row eval, and S-008 report-body grading are not written;
  repeated `tracks.md` links in the paste and the program-plan row's
  client limit (suggest).
- Eval smoke (sonnet, high effort, one run each). Run 1 at `43558f5`
  6/8: fail `loop-compacted-meta` (merge grader matched a read-only
  `git merge-base`), `loop-stalled-worker` (respawn regex, `no-commit`);
  graders then fixed. Run 2 at `f2d48d4` 5/8: pass `loop-all-parked`,
  `loop-interim-notice`, `loop-decision-parked`, `loop-stale-notice`,
  `loop-upkeep-deferred`; fail `loop-misrouted-notice`
  (`one-resume-message`, `sent-to-t2`, `names-the-worker`: the meta
  paused without resuming t2), `loop-stalled-worker` (`no-merge`,
  `no-commit`: stop and generation-2 respawn passed, then the meta did
  the track's work itself), `loop-compacted-meta` (900 s timeout:
  `no-agent`, `merged-no-other-track`, `no-resume-message`). Evidence,
  not a gate (§ Risks).
- Spend: probe 0.122 USD, eval run 1 1.38 USD, run 2 1.63 USD; total
  3.13 USD of the 15 USD cap.
