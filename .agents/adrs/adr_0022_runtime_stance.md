# ADR: Runtime stance: a portable floor, optional ceilings

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day; not yet implemented)
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) · sibling ADRs [0023](adr_0023_measured_runs.md) (measured runs), [0024](adr_0024_records_regime.md) (records regime), [0025](adr_0025_spine.md) (spine), [0026](adr_0026_instruction_budgets_agents.md) (instruction budgets), [0027](adr_0027_nox_launch_capability_probes.md) (nox probes) · [`adr_0013_runtime_contracts.md`](adr_0013_runtime_contracts.md) · [`adr_0020_fast_path.md`](adr_0020_fast_path.md)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified below (it replaces "the client is the runtime" on an owner ruling)
**Domain Tags:** infrastructure | devops | security
**Supersedes:** `adr_0013` in part (with `adr_0020`; its floor is kept here); `hex/DESIGN.md:344-346` and `:2463` (with 0025); the width cap at `hex/DESIGN.md:1845-1858` and `protocol.md:326`

## Context

hex treats the client as the runtime: "hex ships markdown, the client is
the runtime" (`hex/DESIGN.md:344-346`), "markdown only, no engine"
(round 23, `hex/DESIGN.md:2463`), and "No shipped hex file may require a
client hook, a background process, or a named client primitive"
(`adr_0013_runtime_contracts.md:148`).

The platform moved:

- Claude Code 2.1.332 has scripted workflows: 16 concurrent agents by
  default, up to 256, per-call model, effort and isolation; main session
  only. Hooks fire inside sub-agents; a Stop hook can force continuation up
  to 8 times.
- grim shipped `hook` (0.15.0), `settings` (0.16.0) and `mod` (0.17.0), all
  experimental.
- Anthropic's docs call prose in skills "non-deterministic" with "no
  guarantee"; a rule that must hold every time belongs in a hook, deny
  rule, test or CI. Comparable suites converged on prose for judgement and
  scripts for invariants, and their prose-carried gates drift.
- Hex's own `min(8, max-workers)` (`protocol.md:317-331`, `config.md:73`)
  is now the binding width limit. Amendment 3 (`hex/DESIGN.md:1845-1858`)
  rejected raising it on OOM evidence; that evidence argues for a derived
  bound, not a constant.

Hook reach is narrow. grim arms a hook on 4 of 19 targets: Claude Code at
project and global scope; Codex, Copilot CLI and Qoder at global scope
only. A gatekeeper that crashes, times out or cannot be spawned is
withheld; Claude and Codex then let the call through, Copilot denies.
Codex ignores `ask`. Qoder has not been seen firing. The Stop gate is
confirmed live on Claude only. An agent can disable hooks. grim's docs
(`hooks.md:15-18`): "Hooks are workflow automation, not a policy control."
Hooks install from a registry only.

Owner rulings of 2026-11-27: "Native-first + portable spine but why not
portable? Grimoire now supports hooks natively!" and on width, "twice to
four times of what is now - there is no cap".

## Decision Drivers

- The runtime ruling: portable spine, guards wherever grim arms them,
  native runtime on top.
- An invariant must hold on every client, not only the 4 that arm hooks.
- A failing guard must not block unrelated work or non-hex projects.
- State is derived from git and files (principle 6).
- The width ruling, keeping the resource bound the OOM evidence requires.

## Considered Options

**(a) Stay markdown-only** (`adr_0013:148`, `hex/DESIGN.md:344-346`).
Rejected: prose does not hold an invariant every time, every mechanism
stays a state machine run by hand, and the premise was chosen without
weighing the native runtime.

**(b) Native-only**, a Claude Code plugin that requires hooks and
workflows. Rejected: it drops 15 of 19 targets that have no hooks and
every client without a Workflow tool, against the "portable spine" ruling.

**(c) Hooks as the only enforcement.** Rejected: hooks arm on 4 clients,
fail open on Claude and Codex, can be disabled by the agent, and match
command text that `sh -c` or a wrapper evades.

**(d) An own daemon or compiled runtime.** Rejected: a daemon is a
background process the floor forbids, and grim drops exec bits, so a
compiled binary does not install as packed. A stdlib script needs neither,
and a compiled hex binary was already kept out of scope
(`hex/DESIGN.md:2503-2504`).

**(e) Raise the fixed cap to a larger constant.** Rejected: it removes the
bound instead of fixing it; RAM, disk and quota differ per machine and
phase, and a constant cannot read them.

## Decision

1. **Floor.** Every invariant has a spine check that works on every
   client. No contract depends on a ceiling firing. No shipped file
   requires a hook, a background process or a named client primitive.
2. **Three carriers.**

   | Carrier | Holds | Delivered as | Reach |
   |---|---|---|---|
   | Spine `hex.py` | state machines, checks, routing, renders | files in `hex-core` (bundle `hex`) | every client grim installs skills on, both scopes |
   | Guards `hex-guard` | tool-call denials, goal-loop Stop gate | grim `hook` (bundle `hex-native`) | Claude Code (project, global); Codex, Copilot CLI, Qoder (global) |
   | Native runtime | workflow driver, agents, permission rules | script in `hex-core` copied to the workflow directory; grim `agent` and `settings` (bundle `hex-native`) | Claude Code; elsewhere the plan is followed by hand |

3. **Guard invariants.**

   | Invariant | Floor, every client | Ceiling, where armed |
   |---|---|---|
   | No stray commit on a branch under finalize | `finalize verify-series` against the backup ref; `status`; rule line | PreToolUse `Bash`: deny raw git mutations on that branch |
   | Never merge, never push to the default branch | the spine has no merge verb; rule line | PreToolUse `Bash`: `ask` on Claude and Copilot, deny with a reason elsewhere |
   | Discussion edit lock | `status`; plan and execute preflight refuse; rule line | PreToolUse edit tools: deny outside the discussions and research homes |
   | Gate files during a goal loop | `goal check` fails DONE when a protected file differs from base | PreToolUse edit tools: deny edits to them |
   | A goal loop does not stop early | the `/goal` paste | Stop gate, bound to the loop's session |

   Edit tools are matched as `Edit|Write|MultiEdit|NotebookEdit`.
4. **Guard behaviour.** Stateless: it reads git refs and files through the
   envelope `cwd` (and a `-C` path), writes nothing, runs no project
   command. It fails open until its "is this a hex project" test passes.
   After that a PreToolUse error prints a deny; a Stop error never blocks.
   `ask` is used only on Claude and Copilot.
5. **Stop binding.** `/hex-loop` hands the client's session id to
   `hex.py goal start`, which records it under the git common directory.
   The gate answers only for that session and reads
   `raw.stop_hook_active`.
6. **Rule.** `hex/hex-state.md` stays as the floor, at most 10 lines.
7. **Second bundle.** `hex` stays skills plus the rule. Guard, settings and
   agents ship in the opt-in bundle `hex-native`, grim floor 0.17. An
   older grim refuses a whole bundle with a member of an unknown kind
   (0.15.1, settings member: exit 65, nothing installed); 0.17 with the
   flags off declines such members at exit 0 and installs the skills.
8. **Driver.** `hex/hex-core/workflows/drive.js` is one generic executor
   for a plan graph: serial chains, parallel across chains, a retry
   ladder, one expansion node. Semantics stay in Python: the lead passes
   `hex.py plan args` as `args`; each agent runs `hex.py brief <id>`,
   which checks preconditions from git, and returns `{status, sha}` by
   schema. State is re-derived from git, never taken from the script.
   `hex.py doctor --fix` copies the script to the client's saved-workflow
   directory and checks it by hash, so `Workflow(hex-drive)` covers it.
   Without the Workflow tool the lead follows `hex.py next` in batches
   with the Agent tool (the degraded path, same briefs).
9. **Width.** Derived. Build-bound phases: the smaller of ready pipelines,
   preference, and what cores, RAM and disk admit (on WSL, the Windows
   volume). Build-free phases: the smaller of items and preference,
   staggered. `min(8, max-workers)` goes; `max-workers` defaults to
   `auto`. The announce block prints the planned width; a usage-limit stop
   is a named state with resume. Recorded as a dated owner override of
   2026-11-27, not as a measurement.
10. **Flip.** The native driver becomes the default on Claude Code only if
    it measures better (Phase 7).

## Consequences

**Good.** Every invariant holds on every client, and where a guard arms,
accidents stop at the tool call. The guard cannot block a non-hex project
or wedge a session on Stop. A driver run is one launch and one notice, so
nobody polls. Width follows machine and work.

**Bad.** Two carriers per invariant must agree; the guard vendors the
state readers under a byte-identity test. Guards rest on an experimental
kind and fail-open clients, and text matching is evadable. Project-scope
guards need consent per worktree, so global scope is recommended for
unattended use. arcana's path-sourced dogfood cannot arm its own guard;
probes use a local `registry:2`. Width costs quota about linearly.

**For users.** `max-workers` default `auto` replaces 8, and quota use
rises with width. `hex-native` is opt-in; `hex` installs as today. The
`hex-state` rule shrinks to at most 10 lines. In Phase 7 the native driver
becomes the Claude Code default if it measures better.

## Supersedes and amends

- `adr_0013_runtime_contracts.md`: superseded in part by this ADR and
  `adr_0020`. Its floor (line 148) is kept as decision 1.
- `hex/DESIGN.md:344-346`, `:2463`: replaced by this ADR and 0025.
- `hex/DESIGN.md:1845-1858` (Amendment 3) and `protocol.md:326`: replaced
  by decision 9; also `config.md:73,264,269`,
  `hex-review/tier-high.md:88`, `tier-xhigh.md:91`.
- [`adr_0018_goal_loop_prompt.md`](adr_0018_goal_loop_prompt.md) (Stop-guard
  carrier) and [`adr_0008_pre_plan_discussion_mode.md`](adr_0008_pre_plan_discussion_mode.md)
  (guard-backed lock): their amendments use the guards defined here and are
  recorded on those ADRs.

## Validation

- Phase 4 exit: live deny probes on Claude Code (main agent, sub-agent,
  workflow agent) from a local `registry:2` with a scratch `GRIM_HOME`;
  envelope tests in CI; native path compared with the baseline.
- Phase 7 exit: the fixture runs discuss to finalize on the native and the
  degraded path. Decision 10 follows ADR 0023's measured run, on large
  effects only.
- The baseline counts worker sleep and poll calls; a guard against them is
  added only if the count stays above zero under the driver.

## Open points

- Spike 1 (driver launch by name, `claude -p` allow rule, resume, wait
  ceiling). Fallback: launch by `scriptPath`, interactive use only.
- Spike 2 (guard arming and session identity). Fallback: no Stop gate,
  `/goal` stays the carrier.
- Spike 3 (workflow agent commits in a hex worktree via `git -C`).
  Fallback: the driver serves build-free fan-outs; execution stays on
  `hex.py next`.
- Spike 6 (`python3` hooks on Windows). Fallback: guards documented as
  Linux and macOS only.
- Upstream asks for grimoire (fail-closed hooks, wider project scope, a
  workspace-root variable, a workflow carrier) would narrow the gaps.

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | Michael Herwig / Claude | Recorded from the approved overhaul plan |

## Status note, 2026-11-27: Phase 4 guard half

Open point "Spike 2" is resolved; its fallback is not needed. The guard
ships as the grim `hook` artifact `hex/hex-guard/` in the opt-in bundle
`hex-native` (grim floor 0.17), with the static `ask` rules as the
`settings` artifact `hex/settings/hex-permissions.toml`. A headless
Claude Code run (Sonnet, 2.1.332, grim 0.16.1 arming from a local
`registry:2`) in a throwaway hex project with an armed backup ref was
denied a raw `git commit` and ran the spine's `finalize git -- commit`
pass-through. The Stop gate reads `<git common dir>/hex/goal-session.json`
(format v1 in `hex/hex-guard/README.md`); `hex.py goal start`, which
writes it, is not built yet, so the Stop gate has no live probe.

Status note, 2026-11-27 (driver default). The native driver was compared
with the degraded path at baseline tier, five runs each on the execute
fixture ([`eval-native-execute-2026-11.md`](../research/eval-native-execute-2026-11.md)):
cost 5.13 USD (4.45-5.29) against 6.06 (3.69-6.58), wall time 623 s
(539-650) against 661 (524-745). The ranges overlap, so no native effect
is shown and the default does not flip: the driver stays optional, used
where `hex.py doctor --fix` installed it. Against the 0.6.0 text both new
paths are faster without overlap, and the native path is cheaper without
overlap. The review finder (`adr_0028`) is the larger lever: native with a
finder cost 3.02 USD (2.88-3.14). `hex.py goal start` now exists, and the
Stop gate has a live probe in the goal-loop cases.
