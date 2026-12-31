# ADR: The spine: one tested Python CLI for hex mechanisms

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day; shipped in release 0.7.0 as the Rust binary, decisions 1, 2 and 11 replaced in part by `adr_0029`)
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`../plans/plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (Components: Spine, Supervision, Goal loop, Trust boundaries; Phases 2 to 4) · [`adr_0022_runtime_stance.md`](adr_0022_runtime_stance.md) · [`adr_0023_measured_runs.md`](adr_0023_measured_runs.md) · [`adr_0024_records_regime.md`](adr_0024_records_regime.md) · [`adr_0026_instruction_budgets_agents.md`](adr_0026_instruction_budgets_agents.md) · [`adr_0027_nox_launch_capability_probes.md`](adr_0027_nox_launch_capability_probes.md) · evidence: [`../research/code-vs-prose-2026-11.md`](../research/code-vs-prose-2026-11.md), [`../research/hex-anatomy-2026-11.md`](../research/hex-anatomy-2026-11.md), [`../research/field-evidence-2026-11.md`](../research/field-evidence-2026-11.md), [`../research/supervision-2026-11.md`](../research/supervision-2026-11.md)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified in the Rationale section below (it replaces the round 24 rule that `retro.py` is the one executable)
**Domain Tags:** infrastructure | devops | security (permissions)
**Supersedes:** `hex/DESIGN.md:2499-2504` (round 24 script deviation) in whole; `hex/DESIGN.md:344-346` and `:2463` ("hex ships markdown, the client is the runtime") jointly with adr_0022; no ADR in whole

## Context

hex ships 107.6k words of markdown in 70 files and one script,
`hex-retro/scripts/retro.py` (1,712 lines, stdlib, 8 selftest cases, no
external test). Every other mechanism is prose that a model executes by
hand. Words per mechanism: `finalize.md` 7,092 (6 halts, 5 re-entry routes,
a 38-line pseudocode state machine); hex-init audit 5,131 (29 checks, one
executable); fold-back 4,254; worktrees and resources 2,694; review-fix loop
2,161; adversary liveness 1,923; forge 1,824; finalize re-entry 1,126;
pre-flight halts 943.

A large part of this is pure computation: plan State transitions and
done-marking (field bug 17); discussion State and the edit lock; backup ref
arm and inert; re-entry routing (`finalize.md:460-505`); pre-flight halts 1
to 6 (`finalize.md:677ff`); forge detection and command map
(`forge.md:21-42,131ff`); the config merge and its 7 checks; pointer
resolution; the paste-size check; about 19 of the 21 hex-loop error rows;
worktree create, merge order and remove; liveness timers.

The field pains sit there. Ranked: (1) agents wait and poll; (4) finalize
pre-flight halts misfire; (7) state bookkeeping drifts; (8) shell and
permission traps. At research time 5 of 16 plans were non-terminal and 82 to
131 days stale, the memory file had two "Active plan" lines, and a bare
`/hex-execute` could pick the wrong plan. Handoffs bury the decision: plan
and architect print 23 lines with the deferred items at line 18; review
prints its verdict at line 9 of 30; finalize puts the merge on the last of
14 lines.

Vendor guidance now calls skill prose "non-deterministic" with "no
guarantee"; a rule that must hold every time belongs in a hook, deny rule,
test or CI. One suite let a loop cap fall past the compaction cut and ran 18
fix rounds against a limit of 5. Field suites converge on prose for
judgement and small scripts that print one JSON object.

Permissions decide unattended use. `allowed-tools`
lasts one turn. `-p` denies unapproved calls. Auto mode drops broad
interpreter rules such as `Bash(python3 *)`. Compound commands need every
part allowed; env-prefixed calls do not match. A `*` before the subcommand
draws a startup warning and matches any path. `retro.py` is called today
with no allow rule (`hex-retro/SKILL.md:41`). grim packs every file at mode
0o644, so an installed script has no exec bit.

## Decision Drivers

- Mechanisms must be deterministic and testable, not re-derived by a model
  on every run (plan Principle 1).
- State must come from git and files, never from narration (Principle 6;
  C-818).
- It must work on every client grim installs skills on, at both scopes,
  with no extra install step.
- It must run under `-p` and auto mode with one narrow allow rule.
- A stateless guard (adr_0022) must be able to tell finalize's own commits
  from stray ones.

## Considered Options

**(a) Keep prose.** Rejected. The pains above are mechanism pains. Prose
has no test, drifts (the field state examples), and loses caps past the
compaction cut.

**(b) A compiled hex binary.** Rejected. grim drops exec bits, so a binary
does not run after install. It needs per-OS builds, signing on macOS and an
install and update path of its own. Round 24 kept it out of scope.

**(c) One script per skill.** Rejected. The state readers (plans,
discussions, armed refs, goal files, worktrees) serve almost every skill,
and skills already link into `hex-core` 467 times. Copies drift; the guard
must vendor its readers with a byte-identity test only because a hook
payload cannot reach a sibling skill, which shows the cost.

**(d) An MCP server.** Rejected. It is a long-lived process with a second
install and registration surface per client. adr_0013 keeps the floor that
no shipped file may require a background process. The suites that carry
the most mechanism in code use scripts; a hook handler and CI call a
script directly.

**(e) JavaScript or shell.** Rejected. Node is not guaranteed: the native
Claude Code install is a standalone binary. On native Windows Git Bash is
now optional, so a shell script may have no shell; one toolkit ships bash,
PowerShell and Python twins and its changelog is dominated by parity
fixes. (`drive.js` is a client workflow script under adr_0022 and carries
no semantics.)

**(f) Third-party Python dependencies.** Rejected. grim installs files, not
packages. uv with PEP 723 needs uv, network on first run, and its shebang
fails on Windows. nox and `retro.py` run with zero runtime dependencies.

## Decision Outcome

1. The spine is `hex/hex-core/scripts/hex.py` with modules in
   `hex/hex-core/scripts/hexlib/`. It uses the Python standard library only
   and runs on Python 3.9 or later.
2. It is called as `python3 <path>/hex.py`, never through a shebang or an
   exec bit, because grim drops exec bits.
3. It never writes into the skill directory.
4. With `--json` every command prints exactly one JSON object.
5. Tests live in `hex/tests/` and are not shipped.
6. It follows `retro.py`: stdlib subcommands, a `selftest`, atomic
   tmp-then-rename writes.
7. The command list is exactly: `status` (plans, discussions, armed refs,
   goal files, worktrees, guard state); `plan lint|transition|args`;
   `finalize preflight|arm|inert|route|recompose|verify-series|forge|git`;
   `config resolve|check`; `width`; `handoff`; `doctor`; `kb lint|index`;
   `review anchor|partition|add|dedup|verdict|ledger`;
   `goal render|start|check|pause`; `brief|next`;
   `worktree add|reap|merge-order`.
8. Prose keeps judgement. Code keeps state machines, checks, routing and
   renders. The prose a command replaces is deleted in the same change.
9. State is derived from git and files. It is never narrated and never kept
   in a journal.
10. While a finalize is armed, every mutation of that branch goes through
    the `finalize` verbs. `finalize git` is a logged pass-through with
    refname and lease-pin validation. This is what lets a stateless guard
    tell finalize's own commits from stray ones.
11. The lead resolves the script path once and hands workers the absolute
    path.
12. `doctor` reports the sandbox state, the git version against known
    fixes, and whether the forge login can merge. `doctor --fix` writes an
    exact-path allow rule for the spine with no wildcard before the script
    name, because a wildcard would also run a copy inside a checked-out pull
    request. It lists what an unattended run still lacks (`git add`,
    `git commit`, `Workflow(hex-drive)`). It copies the driver into the
    client's saved-workflow directory and checks the copy by hash.
13. Every mode ends with a block rendered by `handoff` from state: a fixed
    state token, the one decision asked of the human first, evidence as
    counts.
14. `goal render` emits the pointer paste where the Stop guard is armed and
    the shrunk `/goal` paste elsewhere. `goal start` records the client's
    session id under the git common directory. `goal check` is the one
    DONE branch: it verifies evidence the agent did not author (test and CI
    files unchanged against base, CI on the PR head) and records it.
    `goal pause` makes `paused` a real state that requires a scheduled wake.
15. Landing: Phase 2 the skeleton with `hexlib/kb.py` (`kb lint`,
    `kb index`); Phase 3 the state readers, `status`, `plan`, `finalize`,
    `config`, `width`, `handoff`, `doctor`, with the rewrite of
    hex-finalize, hex-init, hex-plan and hex-architect; Phase 4 `worktree`,
    `review`, `brief`, `next`, with the rewrite of hex-execute and
    hex-review; `goal` with the hex-loop rewrite in Phase 5 (each skill is
    rewritten in the phase where its mechanism lands).
16. Characterisation tests come before the finalize rewire. They are
    table-driven from `finalize.md:460-505` and `:677ff`, run with fake
    forge CLIs on PATH, and the prose is deleted in stages.

## Consequences

**Positive:**
- Halts, routing and transitions get tests; field pains 4 and 7 get
  regression tests.
- One narrow allow rule covers every spine call, under `-p` and auto mode.
- Handoffs lead with the decision; supervision reads a fixed token.
- `finalize.md` shrinks from 7,092 to about 2,500 words, `config.md` from
  597 to at most 200 lines; `audit.md` moves into `doctor`.

**Negative:**
- Every machine needs `python3` 3.9 or later on PATH. On native Windows it
  exists only through the Python install manager.
- A second carrier to maintain beside the prose, with its own tests.
- The exact-path rule cannot ship in a settings artifact today (no
  variable for the install directory); `doctor --fix` must write it.
- The guard vendors a copy of the state readers.

**Risks:**
- Phase 3 stalls on the finalize and config rewire; decision 16 is the
  mitigation.

**What changes for users:**
- `hex` installs as today; the spine ships inside `hex-core`.
- `doctor --fix` writes a permission rule into the client settings.
- The `hex-state` rule shrinks to at most 10 lines once spine and guards
  carry the detail.

## Supersedes and amends

- Replaces `hex/DESIGN.md:2499-2504`: `retro.py` is no longer the one
  executable. Its stdlib-only stance and the out-of-scope compiled binary
  are kept.
- Replaces, with adr_0022, `hex/DESIGN.md:344-346` (no workflow engine, no
  hook stack) and `:2463` ("the client is the runtime").
- Keeps `adr_0013_runtime_contracts.md:148`: the spine is a foreground
  call, needs no hook and no background process.
- Keeps C-818 (git as state, no journal).
- Is the mechanism behind the plan's amendments to adr_0003 (resolver in
  the spine), adr_0009 (mutations through the spine) and adr_0018
  (spine-recorded DONE, `paused`); those records carry their own notes.

## Validation

- Phase 2 exit: `kb lint` green.
- Phase 3 exit: spine tests green; the rewritten skills pass their cases;
  the prose they replace is deleted.
- Phase 4 exit: live deny probes; native path compared with the baseline.
- `task hex:verify` and `hex-ci.yml` run the spine tests and `kb lint` from
  the phase they land in.
- Before any claim of Windows support: the spine passes on the local
  Windows runner.
- Phase 7: the fixture runs discuss to finalize on the native and the
  degraded path.

## Open points

- Spike 4: the allow-rule form that matches the spine at both install
  roots, and whether rules match before or after a rewriting hook.
  Fallback: one rule per project, written at init.
- Spike 1: launch of `hex-drive` by name from the saved-workflow directory.
  Fallback: launch by `scriptPath` from the project install, interactive
  use only.
- Spike 2: whether the session id `goal start` records equals the hook
  envelope's. Fallback: no Stop gate, `goal render` emits the `/goal` paste.
- Spike 3: native execution in hex-created worktrees. Fallback: execution
  stays on `hex.py next`.
- Upstream asks 4 and 8 (an install-directory variable, keeping the exec
  bit) would remove the `doctor --fix` write and the `python3` prefix.

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | Michael Herwig | Initial record |

## Status note (2026-11-27, Phase 3 spine code)

The state readers, `status`, `plan`, `finalize`, `config`, `width`,
`handoff` and `doctor` exist as code with tests; the skill prose is not yet
rewired. Points the code had to decide where the prose is silent, each
open for the owner:

- `finalize git` writes an audit log under the git common directory; no
  route reads it, so C-818 (git is the only state) holds for routing.
- A branch the remote does not carry yet is pushed with the empty lease
  form `--force-with-lease=<branch>:`, the git form for "must not exist".
- A dirty tree that is neither armed nor a fold write halts with generic
  text, since `finalize.md` gives none.
- No `superseded` plan State: neither this record nor the plan calls for one.
- `width` assumes 2 cores, 4 GB RAM and 10 GB disk per worker until a
  measured run sets them.

## Status note (2026-11-27, Phase 4 execution spine)

`worktree`, `brief` and `next` exist as code with tests, and `hex-execute`
now calls them. Additions to the command set this record names, each open
for the owner:

- `worktree commit --worktree <abs> -m <msg> [--step <id>] -- <paths...>`
  stages only the named paths, commits with `--no-verify` and a `Hex-Step:`
  trailer, and refuses the main checkout, a non-hex worktree, a path
  outside the pipeline's declared files and an armed finalize ref. It
  replaces the contract-drift `git diff` check at each step's return.
- `brief <plan> <step>` checks the step's preconditions from git, prepares
  a dependent chain's worktree from its producers' tips, and prints the
  whole step brief; a refused step gets `ok: false` and the reason.
- `next <plan>` returns the ready batch with each entry's model and effort;
  `next --driver` returns the arguments of the optional `hex-drive`
  workflow shipped as `hex-core/workflows/drive.js`.
- `config resolve --announce --plan <plan>` prints the run's announce
  block; model classes are parsed from `models.md`, so no model name is
  written in code.
- Federated plans are refused by `worktree`, `brief` and `next` for now and
  run on the hand path.
