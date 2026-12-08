# Plan: hex web console, track 9: delete the Python spine, the last commit

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-07
- Next:     none
- Reviewed: 6aa1e5f402ec17c78d06b8aff60b1a62a766f794
- Program: .agents/plans/plan_hex_web_console.md · Track: T9

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0029_rust_spine_runtime_floor.md` (Accepted; decisions 11, 16, 19, 20, S-2903, § Implementation Plan row T9), consumed.
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T9. Predecessor: `.agents/plans/plan_hex_web_console_t8_flip_release.md` (T8).

Classification: scope medium (deletions and test rewiring in three
areas), reversibility two-way: one revert restores Python while no
release has shipped the deletion. Architect: inline, citing
`adr_0029`. Research: skipped.

**Executes after** T8 is `done`, all of T10
(`plan_hex_web_console_t10_component_set_ii.md`, T10P14 included) stands
at `State: review` or later, and T11 (`plan_hex_web_console_t11_diagrams.md`)
stands at `State: review` or later or its Execution Log records the
double engine fail of T11P1; and only when the precondition gate below
passes. Its deletion commit is the last commit of the program. (Amended
2026-12-05 in place: T10P1 edits `hexlib/state.py` and
`hex/tests/test_state.py`, and T11P13 edits `taskfiles/hex.taskfile.yml`,
all files T9 deletes or edits; § Files T10 and T11 add.)

## Objective

Remove the Python spine from the shipped tree. After T9, no shipped
skill, rule or hook needs Python; the Rust testkit and the pytest suite
run against the binary and the goldens only. `nox/` stays Python, and so
does the unshipped dev tooling in `hex/tests/` and `hex/evals/`
(decision 19).

## Scope

### In Scope

- Deleting exactly the files of § Deletion set.
- The testkit's default oracle becomes `golden`, and the Python and bless
  oracles go.
- The pytest suite runs every spine call against the binary; tests that
  import the spine in process go.
- The binary's three runtime strings that still name `hex.py`, and the
  `hex/agents/` headers generated from one of them.
- Tasks and workflows stop calling what is deleted.

### Out of Scope

- `.claude/skills/`, `.claude/rules/`, `.claude/settings.local.json`:
  installed copies that drive this loop (`.claude/skills/hex-core/scripts/hex.py`,
  `goal check`, the allow rule). T9 deletes only sources under `hex/`, so
  none of them changes. They are resynced by the owner's post-release
  chore (T8 § Owner acts, item 10).
- `nox/`; `hex/evals/` and `hex/tests/arming.py` (T8 C-014 and C-020
  moved them to the binary and the shim); `hex/tests/test_drive.py`,
  `test_loop_text.py`, `test_loop_refs.py`, `test_loop_prompt.py`.
- Any other shipped text: T8 flipped it.
- Publishing or tagging anything.

## Precondition gate

The execute run checks these before any pipeline starts, and stops with
the failing line if one fails.

1. Every other track is `done`: `python3 .claude/skills/hex-core/scripts/hex.py status --json`
   shows `state: done` for `plan_hex_web_console_m1_skeleton.md`,
   `_t2_spine_port.md`, `_t3_components.md` (it carries T4's icons, T3
   P11; T4 has no plan file), `_t5_probes.md`, `_t5_console.md`,
   `_t6a_autonomy_text.md`, `_t6b_queue_verbs.md`, `_t7_probes.md`,
   `_t7_gate.md`, `_t8_flip_release.md`; the program plan's track table
   shows T1 to T8 done.
2. The last differential, while Python still exists:
   `HEX_ORACLE=python cargo nextest run -p hex --locked --test status_parity --test corpus_parity --test 'parity_*'`
   passes. The goldens are then checked to carry what Python answered.
3. Goldens are committed for every verb:
   `HEX_ORACLE=golden cargo nextest run -p hex --locked --test status_parity --test 'parity_*'`
   passes, and `cargo nextest run -p hex-testkit --locked` passes, whose
   `scenarios/mod.rs` test asserts `needs_python()` is empty (T8 C-016).
4. The flip is complete: `cargo nextest run -p hex --locked --test call_sites --test pin_sites`
   passes (T8 C-002, C-003).
5. `git status --porcelain -- hex crates taskfiles .github` is empty.
6. T10 and T11 per § Executes after: `hex.py status --json` shows
   `plan_hex_web_console_t10_component_set_ii.md` at `review` or later,
   and `plan_hex_web_console_t11_diagrams.md` at `review` or later or its
   Execution Log holds the T11P1 double fail.
7. The eval cases T10 and T11 add call no Python spine:
   `git grep -nE 'hex\.py|retro\.py|hexlib' -- hex/evals/plugin-eval/evals/architect-option-previews hex/evals/plugin-eval/evals/discuss-choice-preview hex/evals/plugin-eval/evals/plan-interface-changes hex/evals/plugin-eval/evals/review-record-honest 'hex/evals/plugin-eval/evals/diagram-*'`
   prints nothing (they landed after T8 C-020 moved scaffolds to the
   C-2901 form).

The testkit default oracle is flipped by T9P1 itself (program plan
§ Track inputs T9), and checked again before the deletion: T9P4's first
action reruns line 3 with no `HEX_ORACLE` set.

## Deletion set

Spine sources (19 files):

- `hex/hex-core/scripts/hex.py`
- `hex/hex-core/scripts/hexlib/__init__.py`, `agents.py`, `brief.py`,
  `config.py`, `doctor.py`, `finalize.py`, `forge.py`, `goal.py`,
  `handoff.py`, `kb.py`, `plan.py`, `review.py`, `state.py`, `width.py`,
  `worktree.py`
- `hex/hex-retro/scripts/retro.py`
- `hex/hex-guard/guard.py`, `hex/hex-guard/hexstate.py`

The directories `hex/hex-core/scripts/` and `hex/hex-retro/scripts/` are
then empty and disappear. `hex/hex-guard/` keeps `hook.toml` and
`README.md`. Any `__pycache__` is untracked and ignored.

Python tests that only test them, whole files (each imports the spine in
process and has no `hex_run` call): `hex/tests/test_forge.py`,
`hex/tests/test_kb.py`, `hex/tests/test_guard.py`. `test_guard.py` also
holds the hook payload and `hook.toml` shape test (lines 548-593); after
T9 `pin_sites`, `grim build` and the arming run cover `hook.toml`, which
is accepted.

Python tests removed function by function (T9P2): the in-process tests
of the files below, which import `hexlib`, `guard` or `hexstate`, or read
or run `hex.py` directly. Their `hex_run` tests stay and run against the
binary. A file left with no test is deleted too.
`test_agents.py`, `test_brief.py`, `test_config.py`, `test_doctor.py`,
`test_feature_branch.py`, `test_finalize.py`, `test_goal.py`,
`test_handoff.py`, `test_plan.py`, `test_review.py`, `test_state.py`,
`test_width.py`, `test_worktree.py`.

Rewritten to the binary: `test_retro.py` (its `Sandbox` copies
`retro.py` and runs it with `sys.executable`; it runs `$HEX_SPINE_BIN
retro` instead, keeping the cases the binary answers and dropping those
that test `retro.py` internals), `test_spine_repoint.py`,
`test_loop_skill.py`, `test_loop_execute.py` (their `hex.py kb lint`
runs become `hex_run`).

Rust code deleted: the `Python` and `Bless` oracle variants and their
callers, `scenarios::needs_python` and `CheckError::NeedsPython`, the
fake Python oracle tree in `crates/hex-testkit/tests/testkit_contract.rs`,
and `crates/hex/tests/corpus_parity.rs`.

### Files T10 and T11 add or change under `hex/`

Checked 2026-12-05 against both plans' Parallelization tables, so T9
neither deletes their work nor misses a Python path:

- T10P1 edits `hex/hex-core/scripts/hexlib/state.py` (in § Deletion set;
  the binary carries the same `reviews` home, `crates/hex/src/state/homes.rs`)
  and `hex/tests/test_state.py` (T9P2.2 trims it by the same rule: its
  in-process tests go, its `hex_run` tests stay).
- T10's four eval cases (`architect-option-previews`,
  `discuss-choice-preview`, `plan-interface-changes`,
  `review-record-honest`) and T11's eight `diagram-*` cases under
  `hex/evals/plugin-eval/evals/`: kept (decision 19); precondition 7.
- T11P13's `lint` grader in `hex/evals/case_run.py` and its self-test in
  `hex/evals/tests/test_case_run.py`: kept. The grader is Python 3 eval
  tooling that runs the `hex` binary's `hex lint` (S-3548: with `hex`
  off `PATH` it reports "hex binary missing"); it imports no spine
  module. `adr_0029`'s Python-free floor covers shipped skills, rules and
  hooks, and `hex/evals/` is unshipped dev tooling, so the floor holds.
- `hex/hex-diagram/` (T11P13): skill text and references, no script; not
  in § Deletion set; inside S-003's grep scope, which it already passes
  through T8P1's `call_sites` gate.
- `taskfiles/hex.taskfile.yml`: T11P13 adds a `hex lint` run over the
  templates; T9P2.1 edits the same file after it and keeps that line.
- T10 and T11 skill text (`hex-core`, `hex-plan`, `hex-review`,
  `hex-execute`, `hex-discuss`, `hex-architect`, templates,
  `hex/DESIGN.md`, `hex/README.md`, `hex/CHANGELOG.md`): no T9 file.

## Technical Approach

### Key Decisions

| Decision | Rationale |
|---|---|
| **Hazard 5, last commit.** T9P4 is the only pipeline that deletes spine sources and depends on every other T9 pipeline. "Last" means: after T9 lands, `git log -1 --format=%H -- hex crates taskfiles .github` names the T9P4 deletion commit or the merge commit that brings it in. Plan and goal bookkeeping commits under `.agents/` do not count. Review fixes are `fixup!` commits that `/hex-finalize`'s tidy folds below the deletion; the release gate runs the check. | `adr_0029` decision 19 and the program plan make the deletion the last commit. T9P1 to T9P3 keep every gate green while Python still exists, so the deletion commit only removes files. |
| **Delete the Python oracle, not only flip the default.** | After the deletion `HEX_ORACLE=python` and `HEX_BLESS=1` can only fail. `adr_0029` C-2919: after T9 a golden changes only by a reviewed hand edit, so the bless path has no user. |
| **Keep the bare-name normaliser.** `compare.rs`'s `SCRIPTS` table maps `hex.py`, `retro.py`, `guard.py` to `<HEX>`. | 135 goldens recorded from Python carry `hex.py` text in hints; the normaliser keeps them comparable. |
| **Delete `corpus_parity.rs` after a last Python run.** | It compares binary and Python over the live tracked corpus (C-2921); the corpus changes with every commit, so it cannot become a golden. Precondition line 2 runs it once more. |
| **Runtime strings change in T9, not T8.** `agents/mod.rs:228` (the generated header), `brief/announce.rs:69,182` say `hex agents render`, `hex agents`, `hex doctor --fix`. | In T8 the Python oracle still prints `hex.py`, and a binary-only wording would need declared divergences for a line T9 can simply change. The affected goldens are edited by hand and reviewed (C-2919). |
| **`hex/tests/` stays Python and runs the binary.** `conftest.py` drops `HEX_PY` and `repointed()`; `hex_run` always runs `HEX_SPINE_BIN`; `spine_expect` returns the binary value; a `hex_prefix` fixture gives the binary's compiled invocation (`ocx package exec ocx.sh/hex/core:<V> -- hex`, `<V>` from `hex version --json`) for tests that assert it. No task exports `HEX_INVOCATION`. | Decision 19 keeps `hex/tests/` as dev tooling; about 700 `hex_run` tests still test the binary end to end. |
| **pytest and the tasks that run it are one pipeline.** | `conftest.py` requiring `HEX_SPINE_BIN` and the tasks exporting it must land together, or `task hex:spine` is red between merges. |
| **Hazard 2.** No file under `.claude/` is touched. | The loop runs its installed copy until the post-release resync. |

## Component Contracts

- **C-001 Golden-only testkit.** `Oracle` has the single variant
  `Golden { dir }`; `Oracle::from_env()` returns it for an unset
  `HEX_ORACLE` or `golden`, and panics with `HEX_ORACLE=<v> is not
  supported: the Python oracle was removed` for any other value or for
  `HEX_BLESS=1`. Every parity target and `cargo nextest run -p
  hex-testkit` pass with no variable set.
- **C-002 Python paths in Rust.** After T9, `git grep -n 'hex\.py' -- crates`
  matches only: the `SCRIPTS` normaliser in
  `crates/hex-testkit/src/compare.rs` and its tests in
  `crates/hex-testkit/tests/testkit_contract.rs`; legacy allow-rule
  detection in `crates/hex/src/doctor/fix.rs` and its legacy-rule
  fixtures in `crates/hex-testkit/src/scenarios/verbs/doctor.rs`; fixture
  strings in `crates/hex/src/invocation.rs` and
  `crates/hex/tests/cli_contract.rs`; and `crates/hex/tests/golden/`. The
  Python script path in `scenarios/verbs/doctor.rs:37` goes with the
  Python setup path in T9P1.1. `corpus_parity.rs` is
  gone.
- **C-003 pytest against the binary.** With `HEX_SPINE_BIN` set,
  `uv run --no-project --with pytest python -m pytest hex/tests -q`
  passes; with it unset, every spine test fails at setup with
  `HEX_SPINE_BIN is not set: build with cargo build -p hex`.
  `git grep -nE 'hex\.py|HEX_PY|hexlib|hexstate|import guard|retro\.py' -- hex/tests`
  matches only data strings (`test_drive.py` fixtures, `test_retro.py`
  route paths), each listed in the step's commit body.
- **C-004 Tasks.** `taskfiles/hex.taskfile.yml`: `verify` no longer runs
  `selftest`, and the `selftest` task goes; `spine` builds the binary,
  exports `HEX_SPINE_BIN`, runs pytest and kb lint through cargo.
  `taskfiles/rust.taskfile.yml`: `parity:pytest` drops the
  `HEX_INVOCATION` export (line 142) and `HEX_SPINE_VERBS`; the
  `parity:verb` task and `EXTRA_VERB` go (lines 111-127); line 63's
  `corpus_parity` exclusion goes; `parity` runs `status_parity` and
  `parity_*` in golden mode.
- **C-005 Workflows.** `rust-ci.yml`: path filters drop
  `hex/hex-core/scripts/**`, the `hex/hex-retro/**` and `hex/hex-guard/**`
  Python paths; the `pytest-windows` job (added by T8 C-019) drops its
  `--ignore` list and `HEX_INVOCATION`. `hex-ci.yml`: its header comment
  stops naming `selftest` (the Rust toolchain is T8 C-019's). `.gitignore`
  drops the `retro.py` comment.
- **C-006 Deletion and final grep** (S-2903 after T9). The § Deletion
  set's spine sources are gone; `call_sites.rs`'s exclusion constant
  keeps only `hex/tests/`, `hex/evals/` and `hex/CHANGELOG.md`; it passes.
  `task hex:build` and `task hex:publish-dry-run` pass without the
  `scripts/` directories.
- **C-007 Runtime strings.** `crates/hex/src/agents/mod.rs` writes the
  header `# Generated from hex-core/references/workers/{role}.md by hex
  agents render; edit the source, not this file.`;
  `crates/hex/src/brief/announce.rs` names `hex agents` and `hex doctor
  --fix`. `hex/agents/hex-*.md` are regenerated by the binary, and
  `test_agents.py`'s drift check passes. Every golden holding the old
  strings is edited by hand in the same commit (`git grep -l 'by hex.py
  agents render\|(hex.py agents)\|hex.py doctor --fix installs' --
  crates/hex/tests/golden` lists them).

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | A contributor runs `task rust:verify` after T9 | green, golden mode, no `python3` spine call | `HEX_ORACLE=python` set: a panic naming the removed oracle |
| S-002 | A contributor runs `task hex:verify` after T9 | green; pytest runs against the built binary | `HEX_SPINE_BIN` unset outside the task: one setup error per test naming the variable |
| S-003 | `git grep -nE 'hex\.py|retro\.py|guard\.py|hexstate\.py|hexlib/' -- hex CLAUDE.md taskfiles ':!hex/tests' ':!hex/evals' ':!hex/CHANGELOG.md'` | no output | a line is a T9 defect |
| S-004 | `hex agents render` regenerates `hex/agents/` | headers name `hex agents render`; the drift test passes | a stale golden fails its parity scenario by name |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T9P1 | Covers C-001, C-002, S-001 (golden-only testkit) | `crates/hex-testkit/src/`, `crates/hex-testkit/tests/`, `crates/hex/tests/corpus_parity.rs`, `crates/hex/tests/status_parity.rs`, `crates/hex/tests/parity_agents.rs`, `crates/hex/tests/parity_brief.rs`, `crates/hex/tests/parity_config.rs`, `crates/hex/tests/parity_doctor.rs`, `crates/hex/tests/parity_finalize.rs`, `crates/hex/tests/parity_goal.rs`, `crates/hex/tests/parity_guard.rs`, `crates/hex/tests/parity_handoff.rs`, `crates/hex/tests/parity_kb.rs`, `crates/hex/tests/parity_plan.rs`, `crates/hex/tests/parity_retro.rs`, `crates/hex/tests/parity_review.rs`, `crates/hex/tests/parity_width.rs`, `crates/hex/tests/parity_worktree.rs` | 1 | — | | merged |
| T9P2 | Covers C-003, C-004, C-005, S-002 (pytest, tasks, workflows) | `hex/tests/conftest.py`, `hex/tests/test_forge.py`, `hex/tests/test_kb.py`, `hex/tests/test_guard.py`, `hex/tests/test_agents.py`, `hex/tests/test_brief.py`, `hex/tests/test_config.py`, `hex/tests/test_doctor.py`, `hex/tests/test_feature_branch.py`, `hex/tests/test_finalize.py`, `hex/tests/test_goal.py`, `hex/tests/test_handoff.py`, `hex/tests/test_plan.py`, `hex/tests/test_review.py`, `hex/tests/test_state.py`, `hex/tests/test_width.py`, `hex/tests/test_worktree.py`, `hex/tests/test_retro.py`, `hex/tests/test_spine_repoint.py`, `hex/tests/test_loop_skill.py`, `hex/tests/test_loop_execute.py`, `taskfiles/hex.taskfile.yml`, `taskfiles/rust.taskfile.yml`, `.github/workflows/rust-ci.yml`, `.github/workflows/hex-ci.yml`, `.gitignore` | 1 | — | | merged |
| T9P3 | Covers C-007, S-004 (runtime strings) | `crates/hex/src/agents/mod.rs`, `crates/hex/src/brief/announce.rs`, `hex/agents/`, `crates/hex/tests/golden/` | 2 | T9P1, T9P2 | | merged |
| T9P4 | Covers C-006, S-003 (the deletion, last commit) | `hex/hex-core/scripts/`, `hex/hex-retro/scripts/`, `hex/hex-guard/guard.py`, `hex/hex-guard/hexstate.py`, `crates/hex/tests/call_sites.rs` | 3 | T9P1, T9P2, T9P3 | review | merged |

```mermaid {title="T9 pipeline waves" desc="The golden-only test kit and the pytest, task and workflow changes run in parallel in wave 1, then runtime strings in wave 2, then the Python deletion as the last commit."}
graph TD
    subgraph W1["Wave 1 — parallel"]
        T9P1[T9P1 golden-only testkit]
        T9P2[T9P2 pytest, tasks, workflows]
    end
    subgraph W2["Wave 2"]
        T9P3[T9P3 runtime strings]
    end
    subgraph W3["Wave 3"]
        T9P4[T9P4 deletion, last commit]
    end
    T9P1 --> T9P3
    T9P2 --> T9P3
    T9P3 --> T9P4
    T9P1 --> T9P4
    T9P2 --> T9P4
```

**Critical path:** T9P2 (the largest test rewrite) → T9P3 → T9P4.

**Shippable after wave:** 2 — every gate runs without the Python oracle
and the binary's text names no Python file, while the sources still
exist; wave 3 removes them.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits stubs and contract
> tests; inside each step the work is Specify → Implement. Tests are
> written from this plan's design record *before* implementation, and
> validate the contract, not implementation details. **Step feedback** is
> the only inner check: a step that changes behaviour runs the tests it
> wrote or touched once, with the narrowest command it picks, never the
> project's gate wrapper; a step with no behavioural effect runs nothing.
> The run's two full gates are the integration gate and the release gate
> (`/hex-finalize`). See `/hex-execute` and `/hex-review`.

### Contract wave

None: the pipelines share no new interface. T9P3 needs T9P1's
golden-only comparison and T9P2's binary-only pytest; T9P4 needs all
three merged green.

### Pipeline steps

- [ ] **Step T9P1.1:** a testkit unit test for C-001 (unset, `golden`,
  `python`, `HEX_BLESS=1`), then reduce `Oracle` to `Golden`, delete the
  Python setup path, `needs_python` and `NeedsPython`, the "python oracle
  answers each invocation" tests in `scenarios/verbs/*.rs`, and the fake
  Python oracle in `testkit_contract.rs`. Keep the `SCRIPTS` normaliser.
  - Files: `crates/hex-testkit/src/`, `crates/hex-testkit/tests/`
  - Covers: C-001, C-002
- [ ] **Step T9P1.2:** parity targets use `Oracle::from_env()` in golden
  mode only; delete `corpus_parity.rs`; run `cargo nextest run -p hex --locked --test status_parity --test 'parity_*'`
  and C-002's grep.
  - Files: `crates/hex/tests/corpus_parity.rs`, `crates/hex/tests/status_parity.rs`, `crates/hex/tests/parity_*.rs`
  - Covers: C-001, C-002, S-001
- [ ] **Step T9P2.1:** `conftest.py` per C-003 and the Key Decision
  (`hex_run`, `spine_expect`, `hex_prefix`), with a test that `hex_run`
  without `HEX_SPINE_BIN` fails with the named line; the tasks of C-004,
  keeping T11P13's `hex lint` template run in `taskfiles/hex.taskfile.yml` where present (absent after a T11P1 double fail).
  - Files: `hex/tests/conftest.py`, `hex/tests/test_spine_repoint.py`, `taskfiles/hex.taskfile.yml`, `taskfiles/rust.taskfile.yml`
  - Covers: C-003, C-004, S-002
- [ ] **Step T9P2.2:** delete `test_forge.py`, `test_kb.py`,
  `test_guard.py`; remove the in-process and direct-`hex.py` tests of the
  thirteen mixed files (`test_goal.py:16,110-112,505,529,634`,
  `test_review.py:19,763`, `test_agents.py:40` among them); rewrite
  `test_retro.py`, `test_loop_skill.py`, `test_loop_execute.py`. Run
  pytest with `HEX_SPINE_BIN` set and C-003's grep.
  - Files: the T9P2 test files
  - Covers: C-003
- [ ] **Step T9P2.3:** workflows and `.gitignore` per C-005; actionlint
  and zizmor over the changed workflows.
  - Files: `.github/workflows/rust-ci.yml`, `.github/workflows/hex-ci.yml`, `.gitignore`
  - Covers: C-005
- [ ] **Step T9P3.1:** the three strings per C-007, `hex agents render`
  into `hex/agents/`, hand-edited goldens; `cargo nextest run -p hex
  --locked --test parity_agents --test parity_brief` and pytest over
  `test_agents.py`.
  - Files: `crates/hex/src/agents/mod.rs`, `crates/hex/src/brief/announce.rs`, `hex/agents/`, `crates/hex/tests/golden/`
  - Covers: C-007, S-004
- [ ] **Step T9P4.1:** rerun precondition line 3 with no `HEX_ORACLE`
  set. Then, in one commit, delete the spine sources and shrink the
  `call_sites.rs` exclusion constant (C-006). Run `call_sites`,
  `pin_sites`, S-003's grep, `task hex:build`.
  - Files: `hex/hex-core/scripts/`, `hex/hex-retro/scripts/`, `hex/hex-guard/guard.py`, `hex/hex-guard/hexstate.py`, `crates/hex/tests/call_sites.rs`
  - Covers: C-006, S-003

### Integration and review

- [ ] All pipelines merged, T9P4 last; nothing regenerated at
      integration (no lockfile change; T9P3 already committed its goldens).
- [ ] Integration gate: `task hex:verify`, `task rust:verify`,
      `task web:verify`, `task nox:verify`, `task hex:publish-dry-run`.
- [ ] `/hex-review` over the T9 range; any fix commit is a `fixup!` so
      `/hex-finalize` folds it below the deletion.
- [ ] Program plan: T9 row to `review`.

## Rollback Plan

1. `git revert` the T9P4 commit restores the Python spine; reverting
   T9P1 to T9P3 restores the oracle, the strings and the tasks.
2. No release carries T9 until the owner dispatches one, so no user is
   affected before that.
3. Verification: precondition lines 2 to 4 green again.

## Risks

| Risk | Mitigation |
|------|------------|
| A mixed test file keeps a hidden in-process import (a helper inside a function) | C-003's grep over `hex/tests/` in T9P2.2 |
| A scenario still needs Python after the deletion | Precondition line 3 and T9P4.1's rerun stop the deletion first |
| A hand-edited golden hides a real change | T9P3 edits only lines C-007's grep lists; the review checks the golden diff is those strings alone |
| A review fix lands after the deletion commit | `fixup!` commits, folded by `/hex-finalize` tidy; the release gate runs the Key Decision's `git log` check |

## Checklist

### Before Starting

- [ ] Precondition gate lines 1 to 5 pass
- [ ] Feature branch `hex/hex-web-console` checked out

### Before PR

- [ ] All tests passing
- [ ] No linting errors
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`, fresh with no cache, plus the
      project's hooks and lint over the final range
- [ ] `git log -1 --format=%H -- hex crates taskfiles .github` names the
      T9P4 deletion commit or its merge commit
- [ ] No merge conflicts

## Notes

- Review (2026-12-05, spec reviewer, one round plus one re-validation):
  five Blocks fixed (C-002 allow-list, `testkit_contract.rs`, T8-owned
  Windows job and Rust toolchain, `arming.py`), the re-validation's
  C-002 gap (doctor scenario fixtures) fixed inline; runtime strings
  moved here as T9P3; last-commit check made runnable.
- Pipeline ids carry the `T9P` prefix, unique in the repository.
- Discover counts (2026-12-05): 32,478 Python lines under `hex/`,
  14,696 of them the spine; `hex/tests/` has 25 files.

## Execution Log

- 2026-12-07 — `/hex-execute` started by the T9 sub-orchestrator inside
  the goal loop, runtime degraded (Agent tool). Precondition gate: line 1
  fails (T8 at `executing`, its finalize is the meta-orchestrator's) and
  line 6 fails (T10, T11 at `executing`, in review fix rounds). Decision,
  by the meta-orchestrator's order (Hazard 5, `adr_0029` decision 19):
  T9P1 to T9P3 run now, merging the trunk before each row merge; T9P4
  waits for the meta-orchestrator's go after T10's and T11's last fix
  row, and reruns the gate then. Line 2 (last Python differential) runs
  in the T9P1 worktree before its first edit.
- 2026-12-07 — Meta ruling on precondition line 1: T8's execution and
  review are finished (hand-off commit 4d070084, `Next: /hex-finalize`),
  and its finalize is the program's single finalize, run after T9P4;
  requiring `State: done` first would deadlock. For T9, T8 counts as
  done, all its work being merged into `hex/hex-web-console`. T9P4 waits
  only for the meta-orchestrator's go after T10's and T11's final fix
  rows (line 6 unchanged).
- 2026-12-07 — Precondition lines 2 to 4, run in the T9P1 worktree
  before its first edit: line 2 (`HEX_ORACLE=python`, 35 tests) green,
  the last Python differential; line 3 golden mode 29 of 30, the
  `parity_width` scenario `width-costs-int-and-float` differs at
  `/bound_by/1` (`disk`): it runs the default per-worker costs, so its
  bounds come from the host (fixture under `/dev/shm`, about 29 GB free,
  disk bound 2). Host-dependent once golden is the only oracle; the fix
  (mask that scenario's `/width` and `/bound_by`, goldens unchanged) was
  added to T9P1.1. `hex-testkit` 197 green; line 4 (`call_sites`,
  `pin_sites`) 15 green.
- 2026-12-07 — T9P2 merged (3beb1d61; steps 737e2f17, 438df56d,
  a5970777, plus 704b3517, a stale "Python oracle" comment in
  `rust-ci.yml`). pytest against the binary: 481 passed. Beyond the
  plan's whole-file list, `test_feature_branch.py` went (its last test
  was in-process; § Deletion set: a file left with no test is deleted),
  and three `hex_run` tests that also called spine code in process went
  with the in-process set (`test_cli_lists_state`,
  `test_cli_verify_series_json`, `test_status_dossier_cli`, plus the
  in-process `goal.render` tests). `task rust:test` runs
  `corpus_parity` until T9P1 deletes it.
- 2026-12-07 — T9P1 merged (f994eae7; steps 811b3414, c62f6b22).
  `hex-testkit` 170 green; parity targets 30 of 30 with no `HEX_ORACLE`,
  `width-costs-int-and-float` included. The bless round-trip tests went;
  the fixture-root-name round trip and the retro import-digest test went
  with them (each needed a live Python run); the git-spelling,
  gitignore and mtime tests run on hand-written snapshots. `verbs/goal.rs`
  and `verbs/doctor.rs` now use the fixed legacy path
  `/legacy/hex-core/scripts/hex.py`. C-002's grep also matches, as data,
  outside its allow-list: `scenarios/model.rs:33` (doc comment),
  `scenarios/verbs/goal.rs:1427`, `verbs/guard.rs:416-417` and
  `crates/hex/src/guard/queue.rs:461` (legacy command fixtures),
  `verbs/retro.rs:1624` (a gate path fixture), `crates/hex/tests/text_mode_calls.rs`
  (fixtures), `crates/hex/tests/fixtures/adr-shapes/` (frozen records);
  accepted as fixture strings. `agents/mod.rs:228` and `announce.rs`
  are T9P3's, `call_sites.rs` T9P4's.
- 2026-12-07 — T9P3 merged (f030c3e9; step 1e94e3cf). Three strings
  changed, 14 `announce-plan*` goldens hand-edited on those lines only,
  `hex/agents/` regenerated by the binary; `parity_agents`,
  `parity_brief`, `call_sites` and the `hex` lib tests 1217 green,
  `test_agents.py` 2 green. `call_sites.rs:29` (`GENERATED_HEADER`) and
  its fixture at line 121 still name the old header: T9P4 shrinks that
  file. Wave 2 done; T9P4 waits for the meta-orchestrator's go after
  T10's and T11's final fix rows.
- 2026-12-07 — T9P4 prepared, not merged, by the meta-orchestrator's
  order: worktree `t9p4` (base b198e495), step commit 3723e4f1. Line 3
  rerun with no `HEX_ORACLE`: parity 30 of 30, `hex-testkit` 170. The
  commit deletes the 19 spine sources and shrinks `call_sites.rs`'s
  exclusion to `hex/tests/`, `hex/evals/`, `hex/CHANGELOG.md`; its
  `GENERATED_HEADER` special case went (the binary's header no longer
  matches the call-site pattern), and the test now asserts the old
  header and the deleted paths are not excluded. `call_sites` and
  `pin_sites` 15 green, S-003's grep empty, `task hex:build` and
  `task hex:publish-dry-run` green, pytest over `hex/tests` 481 passed.
  On the go: merge the trunk into `t9p4`, rerun the gates the merge
  touches and S-003's grep, then merge as the last commit touching
  `hex crates taskfiles .github`.
- 2026-12-07 — Meta note for the go: `tools/list` stands at 7,999 of
  8,000 B (T10's TF18 trims it to about 7,900). After the trunk merge
  into `t9p4`, the rerun also covers `console_contract_mcp` c3070
  (`crates/hex/tests/console_contract_mcp.rs:549`). T9P4 changes no tool
  text: its commit touches only the spine sources and `call_sites.rs`.
- 2026-12-07 — Go from the meta-orchestrator (T11's last fix 4130b166,
  T10's TF22 adab59ff). Trunk merged into `t9p4` (d8fdd69e); reruns there:
  `call_sites`, `pin_sites`, `console_contract_mcp` (c3070 included),
  `status_parity`, `parity_*` 70 green, pytest 481, `task hex:build`
  green, S-003's grep empty. T9P4 merged (5d2d32eb; deletion 3723e4f1).
  `git log -1 --first-parent --format=%H -- hex crates taskfiles .github`
  names 5d2d32eb; without `--first-parent` history simplification names
  d8fdd69e, whose first parent is the deletion. Ignored `__pycache__`
  left in the main checkout's `scripts/` dirs removed. Spine calls now
  go through the installed copy (`.claude/skills/hex-core/scripts/hex.py`).
  Stale doc comment seen: `crates/hex/src/lib.rs:1` still says the Python
  spine lives under `hex/hex-core/scripts/`; for the review.
- 2026-12-07 — Integration gate (worktree `t9gate` at 94753808): red.
  `hex:verify` 3 failed in `hex:evals` (`test_case_run.py:483` imports
  `hexlib`); `rust:verify` stopped at `fmt:check` (`call_sites.rs:12`);
  `web:verify` stopped at `web:check`, `tsc: not found` (no
  `node_modules` in a fresh worktree: environment); `nox:verify` 2780
  passed, 4 failed, none T9's: `test_version_literal_equals_pyproject`
  (`0.6.0` against `0.7.0`, from T8's release prep 99599c70) and three
  `test_release_gate.py` cases that need a checkout on `main`;
  `hex:publish-dry-run` green. Review call 1 round 1 (tier high, panel,
  7 seats; ledger `plan-hex-web-console-t9-python-deletion`): Needs Work,
  2 high, 8 warn, 2 suggest; 461 deferred: the 459 `test-weakened` gate
  findings are the planned removals (the p2-quality seat classified all
  596 removed tests: in-process, or covered by named Rust goldens),
  plus the owner calls on C-2921's live-corpus successor and S-002's
  subprocess proof. Fix round: two `standard` fixers (`t9fxr` Rust,
  `t9fxp` Python and docs), every fix a `fixup!` commit.
- 2026-12-07 — Fix round (owner directive 19:55 applied: fixes verified
  by their covering tests, one final gate, this call is the last).
  Merged: 67b59e88 (Rust fixes), 6aa1e5f4 (Python and docs fixes),
  be495078 and 544bd677 (meta rulings: nox version carriers to 0.7.0,
  missed by 99599c70; nox release-gate guard tests rewritten to the
  f5e0ceff workflow_call design, mutation cases kept as tests),
  7268ad6c (`cli_contract.rs` retro usage-error test ran `retro.py` live;
  it now reads expectations recorded from the retired `retro.py`). Every
  T9 code fix is a `fixup!` commit. Gate on 6aa1e5f4: `hex:verify`,
  `nox:verify` (2796 passed) green; `web:verify` 1730 passed, 1 failed,
  `header.spec.ts:138` [forced-colors], passed alone (18 of 18), a
  flake under load; `rust:verify` red on the `cli_contract` test, then
  green on the final tip 7268ad6c (whose only change from 6aa1e5f4 is
  that file). Review call 1 round 2: Approve, gate green, converged;
  open: 4 suggest (would-be issues: `call_sites.rs` unused `_line`
  parameter and self-restating assert, two doc lines over 100 columns,
  the `_tagged_versions` docstring in `test_release_gate.py`). Deferred
  for the owner: C-2921's live-corpus successor (accept `kb lint`, or a
  crash-only smoke run), S-002's subprocess proof, the 459 planned
  `test-weakened` removals and two reviewed gate items. The verdict set
  `State: done`; finalize stays the program's single `/hex-finalize`.
  Program plan T9 row: the meta-orchestrator's edit.
