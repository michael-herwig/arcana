# Plan: the deferred findings of the 2026-12-31 retrospective

## Status

- State:   executing
- Feature-branch: hex/retro-2026-12-31
- Tier:    high
- Tier-grammar: 5
- Updated: 2027-01-01
- Next:    /hex-execute .agents/plans/plan_retro_2026_12_31.md (P5, P6, P7 and P8.2 wait for the owner: queue records VGEHW7, 0MGQK5, 8YDKTK6, F65792F)
- Reviewed: e79da47f47cf5c42b704b576db58f0d70d914cf3

---

## Overview

**Author:** /hex-plan, unattended goal loop `.agents/goals/retro-2026-12-31.md`
**Date:** 2027-01-01
**Source:** `.agents/retro/reports/2026-12-31.md` § Deferred (P-2, P-7, P-11 to P-21)
**Related ADR:** [adr_0036](../adrs/adr_0036_goal_session_per_worktree.md) (P-2)

Scope medium, reversibility two-way. Design: P-2 by `adr_0036`, the rest
inline. Research: skipped, no external technology is chosen.

## Objective

Close the thirteen deferred findings. Each ends as a change with a test, as a
text rule, or as recorded proof that the fix already exists.

## Scope

### In Scope

P-2, P-7, P-12, P-13, P-14, P-15, P-17, P-18, P-19, P-20, P-21.

### Out of Scope

- P-16: fixed before this plan by `d9a6493b`. `hex/hex-core/references/tracks.md`
  § Explicit commits names `git add -- <paths>` for new files, and
  `hex/tests/test_loop_text.py` asserts it.
- P-11: fixed by `c26ec7ed` and `783b3b15` (0.7.3). On 2027-01-01 `nox review`
  under codex 0.179.0 reviewed `adr_0036` on this machine and ended
  `status: ok` with `containment: mechanism=os-sandbox write=os network=os`.
- The flaky eval case `discuss-choice-preview`: both failures come from the
  model not writing a `choice` block, with and without the P-7 text.

## Technical Approach

### Key Decisions

| Decision | Rationale |
|---|---|
| P-15: an external dependency is `<plan-slug>/<pipeline id>` and lives in a field of its own, never in `depends_on` | Every reader of `depends_on` (waves, critical path, merge order, tips, driver) keeps its meaning. The queue already writes `<plan-slug>/<step id>` |
| P-15: met only by git evidence in this feature branch | The new worktree then starts at a feature tip that holds the other plan's work |
| P-12: a taken port falls back to a free one with a warning | `hex mcp` also serves the record tools; a second session must not lose them |
| P-12: flag plus environment variable | `.mcp.json` is written by `grim`, so a hand-edited argument would not last |
| P-14: warn only on ids of steps in the same pipeline | Prose such as "before T8" names no step and stays silent |

## Component Contracts

- **C-3601 to C-3616** are defined in `adr_0036` § Component contracts.
- **C-3701** `hex plan lint`, check `plan-order`: a warning at the step's line
  when the body of a step (title and continuation lines up to the next list
  item of the same or lower indent, wrapped lines joined by one space) says it
  runs `before <step id>` and that step stands above it in the same pipeline.
  A list, `before A and B`, checks each id. An id of another pipeline, an
  unknown id, a step's own id and text inside a code fence are silent. Exit
  status and `ok` do not change.
- **C-3702** `Depends on` accepts `<plan-slug>/<pipeline id>` beside plain
  ids. The token is one token even when the slug holds `and`. The slug names a
  plan in the plans home, resolved as the queue resolves `<plan-slug>/<step id>`.
  Lint reports error `plan-deps` when the plan does not exist, when it has no
  such pipeline, or when the token names this plan itself. Waves, cycles, the
  critical path and `plan-files` overlap ignore external tokens. A cycle
  across two plans is not detected; `hex next` then reports both as waiting.
- **C-3703** An external dependency is met only by git evidence in this plan's
  feature branch: the tip of the other pipeline's branch is an ancestor of it
  and all its steps are committed, or, with that branch gone, the commits of
  all its steps (by `Hex-Plan:` and `Hex-Step:`) are reachable from it. The
  other plan's Status cell and State prove nothing, because they speak of its
  own feature branch. `hex next` does not list a pipeline with an unmet one as
  ready; it lists it under `waiting` with the token. When nothing is ready and
  nothing else is open, `state` is `waiting`, never `stranded`. An external
  pipeline whose row says `failed` strands its dependents like a local one. A
  plan that cannot be read or parsed counts as unmet, with the reason. Reading
  the other plan never follows that plan's own external tokens. The `ready`
  list of `hex plan args` leaves such pipelines out. The driver's chain list
  leaves out a waiting chain and every chain that depends on it, directly or
  not, because the driver reads an id outside its list as complete. JSON
  carries `external` and `waiting` only when there is something to say.
- **C-3704** `hex worktree add` and `hex brief` refuse a pipeline with an
  unmet external dependency and name the token. With all met, the base is
  computed as if the external token were the feature branch.
- **C-3705** `hex mcp --port <1-65535>` binds the console to that port on
  127.0.0.1. Without the flag `HEX_CONSOLE_PORT` sets it, and an empty
  variable counts as unset. The flag wins. A value outside the range is a
  usage error that names its source. Without both the system picks the port,
  as today. When binding a wanted port fails for any reason (taken, or below
  1024 without the right), the console binds a free port, and one
  `warning:` line on stderr names the wanted port, the reason and the real port. Every link and
  descriptor carries the real port.
- **C-3706** a mismatch in the parity report shows the name of the invocation
  when it has no arguments. With arguments the text is unchanged, and the
  `argv` field of the error is unchanged.
- **C-3707** `container-test.sh` and `gate-e2e.sh` stop before any build with
  exit 1, one `Error:` line and one `Fix:` line when
  `crates/hex-ui/node_modules` is a symlink.
- **C-3708** `record-blocks.md` § Console links says that the id of a `choice`
  takes the prefix `x-`: `{#port}` is linked as `#x-port`.
- **C-3709** `resources.md` § Worktree cleanup says: one temp directory per
  worktree, passed as `TMPDIR`, and a worker or row end empties only its own.
- **C-3710** the pytest tasks of `taskfiles/hex.taskfile.yml` and
  `taskfiles/rust.taskfile.yml` run from one environment under `target/` that
  is created once and reused. Two parallel runs pass. The `python3 -m pytest`
  fallback stays. Held for the owner: gate files.
- **C-3711** `crates/hex-ui/build.rs` prints `cargo::rerun-if-changed` for
  `assets` and `gallery`, so a new asset file is embedded by the next build.
  Held for the owner: build configuration.
- **C-3712** `nox/CLAUDE.md` says that parallel workers format only the files
  they own and that the lead runs `task nox:format` once at the end. Held for
  the owner: agent configuration.

## User-Experience Scenarios

S-3601 to S-3626 are defined in `adr_0036`.

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-3701 | `hex plan lint` on a plan whose step P1.3 says "runs before P1.2" | one `plan-order` warning at P1.3, exit 0 | "before P2.1" or an unknown id: silent |
| S-3702 | `hex next` while `plan_b/P2` is not in this feature branch | the dependent and its local dependents wait on `plan_b/P2` and are absent from the driver list; other chains are ready | `plan_b/P2` failed: stranded; `plan_b` missing: lint error |
| S-3703 | `hex next` after `plan_b/P2` merged | the dependent is ready and its worktree starts at the feature tip | not merged: `worktree add` refuses and names the token |
| S-3704 | `hex mcp --port 39611` with the port free | the console listens on 39611 | taken: a free port and one warning; `--port 0`: usage error |
| S-3705 | `task web:test:container:light` in a worktree with a linked `node_modules` | exit 1 with the fix, no build, no container | a real directory: runs as today |

## Interface changes

::::interface-change[hex goal start in a second worktree]{#ic-goal-worktree surface=hex-cli kind=changed compat=compatible}
:::example[Two loops]{#ex-goal-worktree mode=pseudo shape=cli}
```console
$ git -C ../other worktree list && hex goal start .agents/goals/other.md
started: .agents/goals/other.md (base 0123456789ab)
session file: <git dir of this worktree>/hex/goal-session.json
```
:::
::::

::::interface-change[Depends on names a pipeline of another plan]{#ic-external surface=hex-cli kind=added compat=compatible}
:::example[Waiting on another plan]{#ex-external mode=pseudo shape=cli}
```console
$ hex next .agents/plans/plan_a.md
waiting: P3 (after plan_b/P2)
```
:::
::::

::::interface-change[hex mcp --port]{#ic-port surface=hex-cli kind=added compat=compatible}
:::example[Port taken]{#ex-port mode=pseudo shape=cli}
```console
$ hex mcp --port 39611
warning: port 39611 is taken; the console listens on 40123
```
:::
::::

::::interface-change[plan-order warning]{#ic-order surface=hex-cli kind=added compat=compatible}
:::example[Step order]{#ex-order mode=pseudo shape=cli}
```console
$ hex plan lint plan_a.md
WARN plan-order plan_a.md:88: step P1.3 says it runs before P1.2, which stands above it: move the step
```
:::
::::

:::evidence[Two worktrees]{#ev-goal level=black-box source=planned result=not-run covers=ic-goal-worktree step=P1.2}
Test: two_worktrees_each_run_a_loop
:::

:::evidence[External dependency]{#ev-external level=black-box source=planned result=not-run covers=ic-external step=P2.2}
Test: an_external_dependency_holds_a_pipeline
:::

:::evidence[Fixed port]{#ev-port level=black-box source=planned result=not-run covers=ic-port step=P3.1}
Test: a_taken_port_falls_back_with_a_warning
:::

:::evidence[Step order]{#ev-order level=unit source=planned result=not-run covers=ic-order step=P2.1}
Test: a_step_that_runs_before_an_earlier_step_warns
:::

:::not-verified{#nv-1}
- Nothing is built yet. Windows and macOS run in the weekly tier only.
:::

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|---|---|---|---|---|---|---|
| P1 | C-3601, C-3602, C-3603, C-3604, C-3605, C-3606, C-3607, C-3608, C-3609, C-3610, C-3611, C-3612, C-3613, C-3614, C-3615, C-3616, S-3601 to S-3626 | `crates/hex/src/queue/`, `crates/hex/src/goal/`, `crates/hex/src/guard/`, `crates/hex/src/consent/`, `crates/hex/src/console/gate/`, `crates/hex/src/worktree/doors.rs`, `crates/hex/src/worktree/commit.rs`, `crates/hex/src/rundir.rs`, `crates/hex/src/paths.rs`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `crates/hex/tests/goal_sessions.rs`, `crates/hex/tests/console_t10_comments.rs`, `crates/hex/tests/console_t10_queue.rs`, `crates/hex/tests/loop_contract.rs`, `crates/hex/tests/loop_goal.rs`, `hex/hex-guard/README.md`, `hex/hex-core/references/queue.md`, `hex/hex-core/references/tracks.md`, `hex/hex-loop/assets/goal-prompt.md`, `hex/DESIGN.md`, `.agents/adrs/adr_0032_loop_autonomy.md` | 1 | — | hard | merged |
| P2 | C-3701, C-3702, C-3703, C-3704, S-3701, S-3702, S-3703 | `crates/hex/src/plan/`, `crates/hex/src/brief/`, `crates/hex/src/worktree/graph.rs`, `crates/hex/src/worktree/add.rs`, `crates/hex/src/worktree/order.rs`, `crates/hex/src/console/views/plan.rs`, `crates/hex/src/console/records/state.rs`, `crates/hex/tests/plan_external.rs`, `hex/hex-core/references/decompose.md`, `hex/hex-init/assets/templates/plan.md`, `hex/hex-execute/SKILL.md` | 1 | — | | merged |
| P3 | C-3705, S-3704 | `crates/hex/src/mcp/mod.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/src/console/server.rs`, `crates/hex/src/console/http/conn.rs`, `crates/hex/tests/console_port.rs`, `packaging/hex/README.md` | 1 | — | | merged |
| P4 | C-3706, C-3707, C-3708, C-3709, S-3705 | `crates/hex-testkit/src/compare.rs`, `crates/hex-ui/scripts/container-test.sh`, `crates/hex-ui/scripts/gate-e2e.sh`, `hex/hex-core/references/record-blocks.md`, `hex/hex-core/references/resources.md`, `hex/tests/test_retro_followups.py` | 1 | — | | merged |
| P5 | C-3710 | `taskfiles/hex.taskfile.yml`, `taskfiles/rust.taskfile.yml` | 1 | — | | pending |
| P6 | C-3711 | `crates/hex-ui/build.rs` | 1 | — | | pending |
| P7 | C-3712 | `nox/CLAUDE.md` | 1 | — | | pending |
| P8 | C-3601, C-3702, C-3705 | `hex/CHANGELOG.md`, `.claude/skills/`, `grimoire.lock` | 2 | P1, P2, P3, P4 | | pending |

```mermaid
graph TD
    accTitle: Pipeline waves
    accDescr: P1 to P7 run in parallel, P8 waits for P1 to P4
    subgraph W1["Wave 1"]
        P1[P1 goal sessions]
        P2[P2 plan graph]
        P3[P3 console port]
        P4[P4 small fixes]
        P5[P5 pytest env, held]
        P6[P6 build script, held]
        P7[P7 nox text, held]
    end
    subgraph W2["Wave 2"]
        P8[P8 changelog and installed copies]
    end
    P1 --> P8
    P2 --> P8
    P3 --> P8
    P4 --> P8
```

**Critical path:** P1 → P8

**Shippable after wave:** 1 — every code and text change; wave 2 adds the changelog and the installed copies.

**Contract wave:** none. No pipeline uses a type or function that another one adds.

P5, P6, P7 and step P8.2 change files the goal leaves to the owner. Each has
a parked record in the decision queue and runs only on the owner's answer.

## Implementation Steps

Every cargo call uses `CARGO_PROFILE_DEV_DEBUG=0` and a `TMPDIR` of its own
under `/dev/shm`. Each worktree runs one cargo command at a time.

### Pipeline steps

- [ ] **Step P1.1:** the lock, the slots and the resolver
  - Files: `crates/hex/src/queue/session.rs`, `crates/hex/src/rundir.rs`, `crates/hex/src/paths.rs`, `crates/hex/src/goal/file.rs`, `crates/hex/tests/goal_sessions.rs`
  - Covers: C-3601, C-3602, C-3603, C-3605, C-3613, S-3607, S-3608, S-3617, S-3626
  - Details: `slots`, `current`, `of_goal`, the client id helper, the filter helper and `RunDir::lock`. `read` stays until step P1.4 removes its last caller.
- [ ] **Step P1.2:** the goal verbs
  - Files: `crates/hex/src/goal/`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `crates/hex/tests/goal_sessions.rs`
  - Covers: C-3609, C-3610, C-3611, C-3612, C-3614, C-3615, S-3601, S-3602, S-3603, S-3604, S-3614, S-3615, S-3616, S-3620, S-3621, S-3622, S-3623, S-3624
- [ ] **Step P1.3:** the guard, the answers and the consent check
  - Files: `crates/hex/src/guard/`, `crates/hex/src/queue/`, `crates/hex/src/consent/`, `crates/hex/tests/goal_sessions.rs`
  - Covers: C-3604, C-3605, C-3616, S-3605, S-3606, S-3609, S-3613, S-3618, S-3619
- [ ] **Step P1.4:** the queue scope, the policy reads and the console gate list
  - Files: `crates/hex/src/queue/`, `crates/hex/src/goal/queue_status.rs`, `crates/hex/src/worktree/doors.rs`, `crates/hex/src/worktree/commit.rs`, `crates/hex/src/console/gate/`, `crates/hex/tests/goal_sessions.rs`
  - Covers: C-3606, C-3607, C-3608, S-3610, S-3611, S-3612, S-3625
- [ ] **Step P1.5:** the shipped text and the record pointers
  - Files: `hex/hex-guard/README.md`, `hex/hex-core/references/queue.md`, `hex/hex-core/references/tracks.md`, `hex/hex-loop/assets/goal-prompt.md`, `hex/DESIGN.md`, `.agents/adrs/adr_0032_loop_autonomy.md`
  - Covers: C-3601, C-3603, C-3606
  - Details: `hex/DESIGN.md` is at its 5,000-word ceiling, so an added sentence needs a cut. `adr_0032` is edited line-neutrally.
- [ ] **Step P2.1:** the `plan-order` warning
  - Files: `crates/hex/src/plan/graph.rs`, `crates/hex/src/plan/mod.rs`
  - Covers: C-3701, S-3701
- [ ] **Step P2.2:** external dependencies in lint, next, brief and worktree add
  - Files: `crates/hex/src/plan/`, `crates/hex/src/brief/`, `crates/hex/src/worktree/graph.rs`, `crates/hex/src/worktree/add.rs`, `crates/hex/src/worktree/order.rs`, `crates/hex/src/console/views/plan.rs`, `crates/hex/src/console/records/state.rs`, `crates/hex/tests/plan_external.rs`
  - Covers: C-3702, C-3703, C-3704, S-3702, S-3703
- [ ] **Step P2.3:** the grammar and the `waiting` state in the shipped text
  - Files: `hex/hex-core/references/decompose.md`, `hex/hex-init/assets/templates/plan.md`, `hex/hex-execute/SKILL.md`
  - Covers: C-3702, C-3703
  - Details: on `waiting`, `/hex-execute` ends the run as waiting on the named plan, not as landed.
- [ ] **Step P3.1:** the console port
  - Files: `crates/hex/src/mcp/mod.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/src/console/server.rs`, `crates/hex/src/console/http/conn.rs`, `crates/hex/tests/console_port.rs`, `packaging/hex/README.md`
  - Covers: C-3705, S-3704
- [ ] **Step P4.1:** the parity label, the symlink check and the two text rules
  - Files: `crates/hex-testkit/src/compare.rs`, `crates/hex-ui/scripts/container-test.sh`, `crates/hex-ui/scripts/gate-e2e.sh`, `hex/hex-core/references/record-blocks.md`, `hex/hex-core/references/resources.md`, `hex/tests/test_retro_followups.py`
  - Covers: C-3706, C-3707, C-3708, C-3709, S-3705
- [ ] **Step P5.1:** one persistent pytest environment
  - Files: `taskfiles/hex.taskfile.yml`, `taskfiles/rust.taskfile.yml`
  - Covers: C-3710
  - Details: check by two `task hex:evals` runs at once, both green, twice.
- [ ] **Step P6.1:** the build script of hex-ui
  - Files: `crates/hex-ui/build.rs`
  - Covers: C-3711
  - Details: a new file. Check: build, add `assets/probe.css`, build again, and see the crate recompile; remove the probe.
- [ ] **Step P7.1:** the formatting rule for parallel workers
  - Files: `nox/CLAUDE.md`
  - Covers: C-3712
- [ ] **Step P8.1:** the changelog
  - Files: `hex/CHANGELOG.md`
  - Covers: C-3601, C-3702, C-3705
- [ ] **Step P8.2:** the installed copies, by `grim update`
  - Files: `.claude/skills/`, `grimoire.lock`
  - Covers: C-3601

### Integration and review

- [ ] All pipelines merged
- [ ] Integration gate beside the review: `task rust:verify`, `task hex:verify`, `task web:check`
- [ ] `/hex-review` over the landed range

## Rollback Plan

Revert the merge commit of the pipeline. After a revert of P1, a loop in a
linked worktree must be started again; the main checkout's loop goes on.

## Risks

| Risk | Mitigation |
|---|---|
| A golden changes because of the session key `worktree` | A golden diff is a defect; the testkit masks declare the key as binary-only |
| This run itself uses the released 0.7.3 binary | Its session sits in the main checkout's slot, which the design leaves in place |
| A 0.7.3 binary ignores the new lock | Recorded in `adr_0036`; ends when the installed version moves |
