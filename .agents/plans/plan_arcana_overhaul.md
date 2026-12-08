# Arcana overhaul: hex 1.0 track, nox without pins

> Program plan, approved by the owner on 2026-11-27. The lead runs it phase by
> phase; it is not a `/hex-execute` target and carries no Status block.
> "Appendix A" in the text below is the evidence ledger of the working plan.
> It is landed as the research files dated 2026-11 under `.agents/research/`
> (entry point `INDEX.md`). Appendix B, the landing manifest, is kept at the
> end of this file.


## Summary for the owner

- Verdict: keep the lifecycle and the round 25 numbers, replace the carrier.
  Mechanism moves from prose into a small tested Python CLI (the spine).
  Guard hooks and a scripted workflow driver sit above it where a client
  has them. Text is cut to enforced budgets, numbers change only on
  measured runs, records are made true. nox keeps four adapters and loses
  its pins.
- Your hooks question: yes as hardening, no as the only enforcement. grim
  arms a hook on 4 of 19 clients: Claude Code at project and global scope;
  Codex, Copilot CLI and Qoder at global scope only. A crashed or timed-out
  handler lets the call through on Claude and Codex, and grim's docs call
  hooks "workflow automation, not a policy control". So every invariant
  keeps a check in the portable spine and the hook sits above it. The gaps
  are a ranked list of asks for grimoire (last section of the plan body).
- Your pins question: pins existed because a vendor can drop a containment
  flag without notice. Capability probes give the same refusal with no
  re-pin per release (5 of 6 re-pins changed nothing).
- Approving accepts the changed defaults listed under "Defaults that
  change".
- Yours only: push, tags and releases; grim 0.17.0 on this machine; the
  global guard install; the upstream asks.
- Size: eight phases, about 300 agent runs (the research round used about
  330) plus measurement batches capped at 780 USD equivalent in total. It
  spans several weekly quota windows; phases are the stagger points.

## Context

The owner asked (2026-11-27) to revisit hex and nox with the newest model:
refresh the dated research base, revisit every decision record, and plan a
substantial improvement. 26 research tracks ran (about 330 agents: Opus
leads, Sonnet workers and sceptics, effort high), plus first-hand reads by
the lead. The evidence is in Appendix A; the research artifacts land in
Phase 0 (Appendix B). Three critics then checked this plan (mechanism
feasibility, sequencing and risk, fit to the rulings); what they found is
folded in, and the facts they added are at the end of Appendix A.

Finding. The lifecycle (discuss, architect, plan, execute, review, finalize,
loop, retro) and the numbers of round 25 hold up against the field. What
fails is the carrier and the proof: every mechanism is prose that a model
executes by hand; nothing is measured; the records no longer say what is
true; the text is too large and too absolute for current models and for
compaction; the unattended invariants are advice. Meanwhile the platform
moved: scripted workflows, model and effort per spawn, and grim hooks,
settings and dependencies.

Outcome. hex 1.0 keeps the lifecycle and moves it onto a small tested Python
CLI (the spine), hardens it with guard hooks delivered through grim, drives
it with a scripted workflow where the client has one, cuts instruction text
to enforced budgets, gates number changes on measured runs, and makes the
records true. nox keeps four adapters, launches the natively installed CLI,
and replaces exact version pins with capability probes.

## Owner rulings and standing constraints

- Runtime: "Native-first + portable spine but why not portable? Grimoire now
  supports hooks natively!" Read as: portable spine, guards through grim
  wherever grim can arm them, native runtime on top.
- nox: "keep all four why not sure why to pin, the native launch should be
  used, users may install via ocx but not launch with it". Read as: no
  pins, no launcher wrapper inside nox, PATH decides what runs.
- Constitution: current-state constitution.
- Landing: local commits on `main` per workstream; the owner pushes.
- Width: "twice to four times of what is now - there is no cap".
- Standing: "do not release yet" (v0.6.0 on hold, three unpushed commits);
  the nox contract tier is manual-only, run when nox changes; no push to
  `main`, tag, release or publish without the owner's word; no Fable
  sub-agents and no forks; every spawn names model, effort and a
  `Model rationale:` line.

## Diagnosis

1. Mechanisms live in prose. 107.6k words carry state machines, halts,
   routing and timers that a model runs by hand; the field pains sit there
   (agents wait and poll, finalize halts misfire, plan state drifts, a bare
   `/hex-execute` can pick the wrong plan).
2. Nothing is measured. Every baseline is one run; "measured run" has no
   definition; one execution mechanism was redesigned four times in five
   weeks; the amendment bar was bent at least seven times.
3. Records are not true. Eight ADRs say Proposed while they bind; about 40%
   of the ADR text describes machinery that ADR 0020 deleted; `DESIGN.md` is
   25.9k words, about 55% history; five plans and one discussion are stale;
   no research artifact is newer than 2026-10-04.
4. Mass and absolutes. Six SKILL.md files exceed what survives compaction
   (first 5,000 tokens per skill); 874 "never"; vendor guidance for the
   current models says such text degrades output.
5. Unattended invariants are advice, and some defaults are unsafe: the
   documented adversary `codex:rescue` can write; retro in loop mode may edit
   gate files; untrusted pull-request text shares a session with push
   rights; nox tests write the real call log.
6. The platform moved: workflows up to 256 agents wide, effort per spawn,
   native worktrees, grim hooks, settings and `requires`. hex's own
   `min(8, max-workers)` is now the binding width limit.

What holds and stays: the lifecycle, contract-first pipelines, two gates
per run, at most three review calls with two fix rounds, Sonnet as the
default worker, never-merge, the cross-model adversary, lock-free retro
capture, git as state.

## Design

### Principles

1. Prose for judgement, code for mechanism.
2. Floor and ceiling. Every invariant has a spine check that works on every
   client (the floor). Hooks and the workflow driver are ceilings where the
   client arms them. No contract depends on a ceiling firing.
3. Measured or marked. A number changes on a defined measured run or on a
   dated owner override.
4. Records say what is true now.
5. Small by test: budgets are checked in CI.
6. State is derived from git and files, never narrated.
7. Width where work partitions; verification where claims are made.
8. Consent is typed and per item; grants are narrow.

### Three carriers

| Carrier | Holds | Delivered as | Reach |
|---|---|---|---|
| Spine `hex.py` | state machines, checks, routing, renders | files in the `hex-core` skill (bundle `hex`) | every client grim installs skills on, both scopes |
| Guards `hex-guard` | denials at the tool call, the goal-loop stop gate | grim `hook` artifact (bundle `hex-native`) | Claude Code (project and global); Codex, Copilot CLI and Qoder (global only) |
| Native runtime | workflow driver, agent definitions, permission rules | script in `hex-core` copied to the client's workflow directory; grim `agent` and `settings` artifacts (bundle `hex-native`) | Claude Code; elsewhere the same plan is followed by hand |

The `hex` bundle stays skills plus the rule. An older grim refuses a whole
bundle that carries a member of a kind it does not know (a settings member
on 0.15.1: exit 65, nothing installed), so the new kinds ship as a second,
opt-in bundle `hex-native` with a recorded grim floor of 0.17.

On hook portability. One `hook.toml` reaches four clients through grim, with
limits the grim sources state themselves:

- Scope: project scope arms on Claude Code only. Project consent is per
  path, so each worktree consents on its own; global scope is always
  consented.
- Failure: a handler that crashes, times out or cannot be spawned lets the
  call through on Claude and Codex (Copilot denies). An agent can also turn
  hooks off (`disableAllHooks`, deleting the dispatch file); grim calls its
  model "tamper-evidence, not tamper-resistance".
- Clients: Codex needs a human `/hooks` approval per command text and
  ignores `ask`; Qoder has not been seen firing; the Stop gate is confirmed
  live on Claude only; 15 targets have no hooks.
- Missing: context cannot be injected at session start; hooks install from
  a registry only, so arcana's own path-sourced dogfood cannot arm the
  guard (probes use a local `registry:2`); the kind is experimental.

So guards are hardening above spine checks, never the only enforcement. The
gaps are an upstream list for grimoire (last section of the plan body).

### Components

**Spine.** `hex/hex-core/scripts/hex.py` with modules in
`hex/hex-core/scripts/hexlib/`: stdlib only, Python 3.9 or later, called as
`python3 <path>` (grim drops exec bits), no writes into the skill directory,
one JSON object with `--json`, tests in `hex/tests/` (not shipped). The lead
resolves the path once and hands workers the absolute path. Commands:
`status` (plans, discussions, armed refs, goal files, worktrees, guard
state), `plan lint|transition|args`, `finalize preflight|arm|inert|route|
recompose|verify-series|forge|git`, `config resolve|check`, `width`,
`handoff`, `doctor`, `kb lint|index`,
`review anchor|partition|add|dedup|verdict|ledger`,
`goal render|start|check|pause`, `brief|next`,
`worktree add|reap|merge-order`. While a finalize is armed, every mutation
of that branch goes through `finalize` (its `git` verb is a logged
pass-through with refname and lease-pin validation); that is what lets a
stateless guard tell finalize's own commits from stray ones.
Pattern to reuse: `hex/hex-retro/scripts/retro.py` (stdlib subcommands,
`selftest`, atomic tmp-then-rename writes).

**Guards.** `hex/hex-guard/` (`hook.toml`, `guard.py`, a vendored copy of the
state readers with a byte-identity test, since a hook payload cannot reach a
sibling skill). The guard is stateless: it reads git refs and files through
the envelope `cwd` (and a `-C` path in the command), writes nothing and runs
no project command.

| Invariant | Floor, every client | Ceiling, where the guard is armed |
|---|---|---|
| No stray commit on a branch under finalize | `finalize verify-series` compares with the backup ref; `status` shows the armed ref; rule line | PreToolUse on `Bash`: deny raw git mutations on that branch |
| Never merge, never push to the default branch | the spine has no merge verb; rule line | PreToolUse on `Bash`: `ask` on Claude and Copilot, deny with a reason elsewhere (Codex ignores `ask`) |
| Discussion edit lock | `status`; plan and execute preflight refuse; rule line | PreToolUse on the edit tools: deny outside the discussions and research homes |
| Gate files during a goal loop | `goal check` fails DONE when a protected file differs from base | PreToolUse on the edit tools: deny edits to them |
| A goal loop does not stop early | the `/goal` paste | Stop gate, bound to the loop's session |

The edit tools are matched as `Edit|Write|MultiEdit|NotebookEdit` (other
globs build and then never arm). The Stop gate binds to one session:
`/hex-loop` hands the client's session id to `hex.py goal start`, which
records it under the git common directory; the gate answers only for that
session and reads `raw.stop_hook_active`. Errors: the handler fails open
until its "is this a hex project" test has passed (a global install must
never block other projects); after that a PreToolUse error prints a deny,
and a Stop error never blocks. Matching command text is evadable (`sh -c`,
wrappers), so the guard catches accidents and the floor catches the rest.
The always-on rule `hex/hex-state.md` stays as the floor and shrinks to at
most 10 lines. Recommended install for unattended use is global scope,
since project consent would be needed in every worktree.

**Runtime driver.** `hex/hex-core/workflows/drive.js`: one generic executor
for a plan graph (chains of serial steps, parallel across chains, retry
ladder, one expansion node). `hex.py doctor --fix` copies it into the
client's saved-workflow directory (`.claude/workflows/hex-drive.js`, or the
user-level one) and checks the copy by hash, so it launches by name and one
narrow allow rule, `Workflow(hex-drive)`, covers it. Semantics stay in
Python: the lead runs `hex.py plan args` and passes the graph as `args`;
each agent runs `hex.py brief <id>`, which checks its preconditions from git
and prints the brief; the agent returns `{status, sha}` by schema. A
workflow script has no shell and no file access, so state is always
re-derived from git, never taken from the script. Step agents work in
hex-created worktrees through absolute paths and `git -C`, as today; a
workflow agent has no `cwd` option, so whether that holds in every
permission mode is spike 3, a gate. The lead launches one run and gets one
notice, so nobody polls; long gates run as the lead's background commands.
The baseline counts worker sleep and poll calls, and a guard against them is
added only if that count stays above zero under the driver. Without the
Workflow tool the lead follows `hex.py next` in batches with the Agent tool
(the degraded path, same briefs).

Permissions. `hex.py doctor --fix` writes an exact-path allow rule for the
spine (no wildcard before the script name: a wildcard would also run a copy
inside a checked-out pull request) and lists what an unattended run still
lacks (`git add`, `git commit`, `Workflow(hex-drive)`).
`hex/settings/hex-permissions.toml` (grim `settings`) carries the static
part: `ask` rules for merge commands and default-branch pushes. Bash rules
do not match `git -C`, a full path or `sh -c`, so they are advice; the guard
and the spine are the controls.

**Review engine.** Correctness fixes that land in any case: finding
fingerprints and a carry-forward ledger in code, so "the same finding
again" has a definition; an adversary finding raises severity only with
evidence; deterministic gates for secrets, deleted or weakened tests,
unpinned dependencies and changes to agent-config files (`.claude/`,
`CLAUDE.md`, `AGENTS.md`, `grimoire.toml`, hook manifests). The adversary
seat gets a fallback order from config, and its availability is reported as
a count (63% in the field today). The rebuild is conditional: a partitioned
find that reports everything plus a ruled-out list, then a fresh-context
verifier per finding that reads the files or reproduces. It is built as one
arm of a bake-off on the seeded-defect fixture, beside the 0.6.0 panel, the
built-in `/code-review` and the nox adversary, and replaces the panel only
if it wins there. Review seats are read-only: `review partition` writes each
seat's diff and file list, and the brief is passed inline. Round 25's counts
stay until measured.

**Width.** Derived, not a constant. Build-bound phases: the smaller of
ready pipelines, the user's preference, and what cores, RAM and disk admit
(on WSL the disk figure comes from the Windows volume). Build-free phases
(research, review, docs, mechanical edits): the smaller of items and
preference, staggered. Width costs quota about linearly, so the announce
block prints the planned width, and a usage-limit stop is a named state
with resume, not a crash. `min(8, max-workers)` goes (`protocol.md:326`,
`config.md:73,264,269`, `hex-review/tier-high.md:88`, `tier-xhigh.md:91`);
`max-workers` becomes a preference with default `auto`.

**Verification policy.** `verify.md` gains always-select rules (changed,
failed and flaky tests), run-all triggers (lockfile, toolchain, build
config), a flake protocol, and an explicit "infeasible, report it" exit for
a step. `resources.md` gains Bazel and Cargo rows (one `--output_base` per
worktree with a shared `--disk_cache`; `build.build-dir`; no exported
`CI=1` in inner loops). Gate time share is a baseline metric, so a later
change to the gate counts has a number behind it.

**Goal loop.** Where the Stop guard is armed it carries the loop and the
paste is a plain pointer at the goal file; elsewhere the `/goal` paste
stays, shrunk to that pointer plus the done condition. `hex.py goal render`
emits the one that fits. DONE is one machine-checked branch: `hex.py goal
check` verifies evidence the agent did not author (test and CI files
unchanged against base, CI on the PR head) and records it. `paused` is a
real state that requires a scheduled wake. Budget and deadline live in the
goal file. Worker briefs never inherit the goal.

**Discuss.** Ratification needs a typed human message (a failed or synthetic
question result is not consent). Each item carries origin and status;
`hex-plan` and `hex-loop` ingest settled items only and list tentative ones
as assumptions. A question budget. Template gains Non-goals, Assumptions,
Success criteria.

**Retro.** Each ledger row gets an owner, a due date and an expiry. An
accepted finding lands as a code check, an eval case, a scoped rule or a
deletion, never as one more absolute. Gate files are protected: retro
proposes, it does not apply. Prior green eval cases replay before a skill
edit is accepted.

**Instruction budgets.** SKILL.md at most 500 lines and 5,000 tokens, caps
and halts in the first 100 lines, "never" only with scope and reason,
contract ids only where a test or lint reads them; enforced by
`hex.py kb lint` in CI. Worker returns are schema-bound and capped (about
2,000 tokens plus file references), and each brief names a writable scratch
directory. Worker roles become grim `agent` artifacts generated from
`hex/hex-core/references/workers/*.md` and shipped in `hex-native`; without
them the brief carries the role text. Model and effort are passed per spawn
from `hex.py config resolve`, so no shipped file names a model.
`claude.omit-claude-md` is limited to roles that need no project rules
(explorer, researcher), because such a worker also loses the push and state
rules. The tier files of `hex-plan` and `hex-architect` (78% to 85% the same
text) get one source.

**Records.** `hex/DESIGN.md` becomes the current-state constitution (at most
5,000 words, a numbers table with a source per row). The old file is frozen
whole and verbatim as `.agents/history/hex-design-2026-11.md`, which gates
do not read. About 150 `DESIGN.md:NNN` citations in ADRs, plans and research
keep their meaning because the line numbers are the same there; one line in
the new file says so, and no citation is rewritten. ADR status is linted.
Research keeps the template header (`Date`, `Expires`) and gains `Status`
and `Supersedes`; a refresh is a new dated file; `INDEX.md` is the entry
point. Edits to a file that others cite by line are line-neutral: a field
value changes in place, notes go at the end.

**Measurement.** `hex/evals/` (not a bundle member): a Rust fixture
workspace with an approved three-pipeline plan and hidden tests, a
seeded-defect review fixture, `claude plugin eval` cases for triggers and
short phases, a headless harness (`claude -p`, JSON result, budget cap, an
explicit allow list, the background wait ceiling lifted) and a comparer.
Tiers: smoke (1 run), baseline (5 runs), decision-grade (paired, sized by
power). Baselines run in a worktree at `da5ee2c` (the 0.6.0 text), so
Phase 0 edits do not move them. Five runs give a range, not a proof: the
runtime flip decides on large effects only and is marked indicative. Each
skill rewrite starts by writing that skill's pre-rewrite cases (8 of 10
skills have none today).

**Trust boundaries.** External text (pull-request, issue and review
comments, fetched pages) is read by a read-only agent that returns typed
fields; the session that holds push rights does not read it raw. That
reduces the exposure, it does not isolate it: the binding control stays on
the forge side (a login that cannot merge). Repo-committed agent config is
input, not instruction: a diff that touches it is a deterministic review
finding. `hex.py doctor` reports the sandbox state, the git version against
known fixes, and whether the forge login can merge.

**nox.** Delete the four `VERIFIED_AGAINST` pins, the `verified_against`
report field and the equality tests. Each adapter declares the flags it
needs per spawned subcommand; a probe matches them against the live
`--help`. A missing containment flag refuses with a new public reason,
`INCOMPATIBLE` (never skipped, never reported as absent); a missing
correctness flag warns. Where a CLI ignores unknown input, a bogus-value
probe shows the flag is honoured (Codex `--strict-config`, OpenCode
`debug config`). Version floors only for known containment fixes. The probe
cache key is path, file hash and version string, because a shim's hash does
not change when the tool behind it does. `nox doctor` prints the matrix
without a model call, and a weekly CI job runs it against the latest CLIs:
the drift detector the pins used to be. Checks that need a model call stay
in the manual contract tier, run when nox changes.

Launch: the `launcher` key and the instructions to wire `ocx exec` with a
pinned coordinate go. nox runs what PATH resolves and records the path. On
this machine PATH `opencode` is an ocx toolchain shim
(`exec ocx --global exec -- opencode`), so an ocx install still passes
through ocx underneath; nox neither configures nor detects that.

Adapters: OpenCode gains a 2.x profile (new permission schema, variant in
the model string, new error object), chosen by probe; the tested 1.x
profile stays while that line is live upstream (1.19.6 on 2026-11-17). If
2.x cannot be shown to honour the env deny map it is refused as
`INCOMPATIBLE` and reported to the owner, which would leave three working
adapters on 2.x machines. Copilot gets `--no-auto-update`. Model tables use
vendor aliases where the CLI has them (`adapters/claude.py:168-169` is a
generation behind); the Codex effort fixture (0.144.1 vintage) is
regenerated. Git hardening adds keys to the existing `GIT_CONFIG_COUNT`
overrides (`core.sshCommand`, `core.pager`, an empty `credential.helper`);
the global config stays loaded unless the reason recorded for C-1031 no
longer holds.

**Packaging, dogfood, CI.** Two bundles: `hex` (skills and the rule, as
today) and the opt-in `hex-native` (guard, permission settings, agents;
grim 0.17 or later). One local command, `task hex:verify`, which CI also
calls: `grim build` per artifact, `grim publish --dry-run`, `retro.py
selftest` and a link check now; spine tests, `kb lint` and budgets as they
land. New `.github/workflows/hex-ci.yml` runs it on push and pull request.
The render gate (`grim install`, then an empty
`git status --porcelain -- .claude grimoire.lock`) is added once local and
CI grim are both 0.17.0; it covers skills and the rule only. Hook and
settings artifacts are covered by `grim build`, handler tests on envelope
fixtures and an arming test against a `registry:2` service. `publish.yml`:
the exit-69 branch reads `items[].status`; a dry run before the push.
`pin = true` on the bundles as soon as a dry run shows members publish
before the bundle; `grim.requires` on `hex-core` and `announce = false` on
library members at 1.0. Cascading tags stay mutable (grim's convention);
consumers hold digests in `grimoire.lock`.

**Supervision.** Every mode ends with a block rendered by `hex.py handoff`
from state: a fixed state token, the one decision asked of the human first,
evidence as counts.

## Decision records

| ADR | Disposition |
|---|---|
| 0001 model matrix | Amend: effort per spawn exists and is always set; ladder re-priced after the bake-off |
| 0002 scheduling | Superseded in part by 0020; the DAG launch stays |
| 0003 config | Amend: resolver in the spine; surface cut to used keys |
| 0004 federation | Keep, loaded on demand |
| 0005 fold-back | Dormant (no receipts); loaded only when a spec home exists |
| 0006 severity | Keep; fix the cutoff wording; adversary severity needs evidence |
| 0007 milestone driver | Rejected (never built; hex-loop took the role) |
| 0008 discussion mode | Amend: typed consent, per-item status, guard-backed lock |
| 0009 finalize | Keep; record the C-801 flip; per-repo agent-contribution policy; mutations through the spine |
| 0010, 0012, 0015 | Superseded by 0020 (0010's last-reviewed anchor stays) |
| 0011 nox | Amend the premise layer; record the C-1032 flip; pins, launcher and the release-blocking contract tier superseded by 0027 |
| 0013 runtime contracts | Superseded by 0020 and 0022; its floor (no contract requires a hook) is kept in 0022 |
| 0014 instruction diet | Accepted as shipped; continued by 0026 |
| 0016 adversary and checklist | Accepted as shipped; amend: fallback order, availability count, evidence-gated severity |
| 0017 five-tier grammar | Accepted as shipped; amend: one source for the tier files |
| 0018 goal loop | Amend: Stop-guard carrier, pointer paste, spine-recorded DONE, paused, budget |
| 0019 retro | Accepted as shipped; amend: owner, due, expiry, protected gates |
| 0020 fast path | Accepted, in effect since 0.5.1; measured validation recorded in Phase 1 |
| 0021 contract fixes | Accepted; its measured run is the Phase 1 baseline |

The four system designs get status notes that mirror their ADRs. New ADRs,
written first (package 0.1) so that later records can point at them: 0022
runtime stance (floor and ceilings, guards, driver, derived width); 0023
measured runs and evals; 0024 records regime (constitution format,
amendment rule, research header and index); 0025 spine; 0026 instruction
budgets and agent definitions; 0027 nox launch and capability probes. They
are Accepted on the owner's rulings and this plan's approval; a point that
waits for a spike is marked open inside the ADR. The consent model is an
amendment to 0008 and 0018. A review-engine rebuild gets its own ADR only
if the bake-off says build. Records cited by line are never shifted: header
values change in place, notes are appended.

Rules of the current constitution that this plan replaces (the gate
result):

| Rule | Where | Fate | Authority |
|---|---|---|---|
| "hex ships markdown, the client is the runtime"; no workflow engine, no hook stack | `hex/DESIGN.md:344-346`, `:2463` | replaced by 0022 and 0025 | runtime ruling |
| `retro.py` is the one executable | `hex/DESIGN.md:2499-2504` | replaced by 0025 | this plan |
| No shipped file may require a hook, a background process or a named client primitive | `adr_0013_runtime_contracts.md:148` | kept as the floor; optional ceilings now ship | runtime ruling |
| Cap `min(8, max-workers)`; raising it rejected on OOM evidence | `hex/DESIGN.md:1845-1858`, `protocol.md:326` | replaced by derived width, which reads RAM | width ruling |
| Exact pins and a release-blocking contract tier | ADR 0011 C-1020, C-1032, C-1037 | replaced by 0027 | nox ruling |

The amendment bar stays and gets a definition (0023). The width change is
recorded as a dated owner override, not as a measurement. The twelve open
contradictions the constitution audit found are each resolved in the
rewrite or listed open with an owner (Phase 2 exit).

## Phases

| Phase | Content | Needs | Exit check |
|---|---|---|---|
| 0 Truth and safety net | stance ADRs; research landing; record status; safety and fact fixes; nox test fixes; `task hex:verify` and CI | none | `task hex:verify` and `task nox:verify` green; every ADR status true that day |
| 1 Measurement | fixtures; harness; plugin-eval spike; baselines at `da5ee2c`; review bake-off | 0 | five baseline runs and the review arms recorded; ADR 0020's numbers inside the observed range, or the deviation recorded |
| 2 Records regime | constitution rewrite; history freeze; spine skeleton with `kb lint` and `kb index` | 0 | each live rule of the old file maps to the new one or to a recorded deletion; the twelve contradictions resolved or listed; `kb lint` green |
| 3 Spine | state readers; `status`, `plan`, `finalize`, `config`, `width`, `handoff`, `doctor`; rewrite of hex-finalize, hex-init, hex-plan, hex-architect | 1, 2 | spine tests green; rewritten skills pass their cases; the prose they replace is deleted |
| 4 Guards and native runtime | spikes as gates; `hex-guard`; settings; driver; `worktree`, `review`, `brief`, `next`; rewrite of hex-execute, hex-review | 3 | live deny probes; native path compared with the baseline |
| 5 Contracts and diet | rewrite of hex-discuss, hex-retro, hex-loop; verification policy; trust boundaries; agents; rule; prune | 3 (4 for hex-loop) | budgets enforced in CI; cases green before and after |
| 6 nox | probes; `INCOMPATIBLE`; doctor; pins and launcher removed; OpenCode 2.x; hardening | 0 | `task nox:verify`; one manual contract-tier run; OpenCode 2.x env deny shown or refused |
| 7 Flip and 1.0 | native default where measured better; `requires`; unattended recipe | 4, 5, 6 | the fixture runs discuss to finalize on the native and on the degraded path |

Each skill is rewritten once, in the phase where its mechanism lands, and to
the budgets of ADR 0026. Phases 1, 2 and 6 run side by side after 0;
hex-discuss and hex-retro of Phase 5 may run beside Phase 3. Releases at the
owner's word: 0.7 after phases 0 to 2 and 6, 0.8 after 3, 0.9 after 4, 1.0
after 5 and 7.

### Phase 0 packages

- 0.1 Stance ADRs 0022 to 0027, from the Design section and the rulings.
  The lead writes each ADR's decision, numbers and rejected options; an Opus
  lead expands it; the lead reviews before commit.
- 0.2 Research landing per Appendix B (26 files plus `INDEX.md`). Runs
  beside 0.1; the file names are fixed by the manifest.
- 0.3 Record truth: Status and Superseded-By values of 21 ADRs and 4 system
  designs per the table, line-neutral; true states for the stale plans in
  `.agents/plans/`; park `.agents/discussions/nox-hex-init-state-split.md`.
- 0.4 Safety and fact fixes, each with `grim build` of the touched skill:
  adversary default from `codex:rescue` to `nox-review`, else the read-only
  `/codex:adversarial-review` (`hex-core/references/config.md:489`,
  `hex-init/SKILL.md:541`, `.agents/memory/hex.md:32`; examples at
  `adversary.md:117,133` and `hex-init/references/audit.md:420`); retro in
  loop mode proposes edits to gate files and no longer applies them
  (`hex-retro/SKILL.md:258-264,282-294`); GitLab required-checks row
  (`forge.md:149`); no `Next: /hex-finalize` after a red gate
  (`hex-execute/SKILL.md:187,203,214`); stale facts (`models.md:52`,
  `hex-init/SKILL.md:353`, the unattended list in `hex/README.md:74-82`, the
  goal client list in `hex-loop/SKILL.md`, the `../DESIGN.md` links in
  `hex-execute/SKILL.md:42` and `config.md:532` that are dead once
  installed, class vocabulary and duplicate "Active plan" lines in
  `.agents/memory/hex.md`); changelog defects (`hex/CHANGELOG.md:75-123`).
  Finalize's `--end-of-options` and pin validation land in the Phase 3
  spine code, not here.
- 0.5 nox test fixes (verify with `task nox:verify`): find the test that
  writes the six `stub-model-1` rows into the real call log and isolate the
  state directory with an autouse fixture; an OpenCode probe failure is no
  longer reported as ABSENT (`adapters/opencode.py:645-649`) and
  `scripts/manual_smoke.py:198` stops skipping it. Containment code is not
  touched here; the git hardening and the `.gemini` directory are Phase 6.
- 0.6 CI and publishing: `task hex:verify` and `hex-ci.yml`; `publish.yml`
  grim `v0.11.1` to `v0.17.0`, exit-69 fix, dry run before push,
  repository-wide concurrency, the canary comment; `.gitattributes` with
  `text eol=lf`; `taskfiles/release.taskfile.yml` (the `git add -A` hint at
  line 101, `--version` in prepare); actions in `nox-ci.yml` pinned by SHA.

### Later phases, critical files

- Phase 1: `hex/evals/{fixtures,cases,run.py,report.py}`. Caps in USD
  equivalent: smoke 30, baseline 300, review bake-off 150, native comparison
  (run in Phase 4) 300. A batch that would exceed its cap stops and is
  reported.
- Phase 2: `hex/DESIGN.md`, `.agents/history/hex-design-2026-11.md`,
  `hex/hex-core/scripts/hex.py` and `hexlib/kb.py`, `hex/tests/`,
  `.agents/research/INDEX.md`, the expiry reader in
  `hex-architect/tier-high.md:112-125`, the constitution gate in
  `hex-architect`, `hex-plan`, `hex-review`.
- Phase 3: `hex/hex-core/scripts/hexlib/`, `hex/tests/`;
  `hex-core/references/finalize.md` (7,092 words to about 2,500),
  `hex-finalize/`, `hex-init/` with `references/audit.md` (to `doctor`),
  `config.md` (597 lines to at most 200), `hex-plan/`, `hex-architect/`.
  The stall risk is the finalize and config rewire: table-driven
  characterisation tests from `finalize.md:460-505` and `:677ff` come
  first, with fake forge CLIs on PATH, and prose is deleted in stages.
- Phase 4: `hex/hex-guard/`, `hex/settings/hex-permissions.toml`,
  `hex/hex-core/workflows/drive.js`, `hex/hex-native.toml`,
  `hex/publish.toml`, `hex-execute/`, `hex-review/`,
  `hex-core/references/{protocol,worktree,loop,severity,workers}.md`.
- Phase 5: `hex-discuss/`, `hex-retro/` with `scripts/retro.py`,
  `hex-loop/` with `assets/goal-prompt.md`, `hex-init/assets/templates/`,
  `hex-core/references/{verify,resources}.md`, `hex/hex-state.md`,
  generated `hex/agents/*.md`, `hex/README.md`.
- Phase 6: `nox/src/nox/{harness,config,capability,cli,outcome,api}.py`
  (`api.py` holds `verified_against`, the launcher plumbing and the reason
  table), `nox/src/nox/__init__.py` (public `FailureReason`),
  `nox/src/nox/adapters/*.py`, `nox/tests/` (`verified_against` in about
  eight files), `nox/scripts/manual_smoke.py`,
  `nox/tests/manual/README.md`, `nox/README.md`, `nox/nox-review/SKILL.md`
  (closed reason table at `:232-247`), `.github/workflows/nox-ci.yml`
  (weekly doctor job), and hex's `adversary.md` where it reads nox reasons.
- Phase 7: frontmatter `grim.requires` in nine skills, `hex/hex.toml`,
  `nox/nox.toml`, both `publish.toml`, READMEs.

### Spikes (one Sonnet agent each; 1 to 3 gate Phase 4)

1. Gate for the driver: `hex-drive` launched by name from the saved-workflow
   directory; the allow rule that lets `claude -p` start it; resume; the
   headless wait ceiling. Fail: launch by `scriptPath` from the project
   install, interactive use only.
2. Gate for the guards: a hook armed from a local `registry:2` with a
   scratch `GRIM_HOME`, firing for the main agent, a sub-agent and a
   workflow agent; `session_id` for a sub-agent, a resume and `/clear`, and
   whether it equals the id a skill can read; the fields in `raw`; whether
   the guard sees a command before or after a rewriting hook; Python latency
   through the launcher. Fail on session identity: no Stop gate, `/goal`
   stays the carrier.
3. Gate for native execution: a workflow agent commits in a hex-created
   worktree through absolute paths and `git -C`, with the sandbox off and
   on, interactively and under `-p` with the allow list; `EnterWorktree`
   with a path as the alternative. Fail: the driver serves build-free
   fan-outs only and execution stays on `hex.py next`.
4. The allow-rule form that matches the spine at both install roots, and
   whether rules match before or after a rewriting hook. Fail: one rule per
   project, written at init.
5. `claude.omit-claude-md`, tool limits and `agentType` arriving through a
   grim agent; per-spawn model and effort over the definition. Fail: the
   brief carries the role text.
6. `python3` for hooks on the Windows host (reuse the pattern of
   the local Windows test runner used for grimoire). Fail: guards are documented as
   Linux and macOS only.
7. In Phase 1: `claude plugin eval` loading a grim-installed skill
   directory. Fail: all cases run on the headless harness.
8. In Phase 7: absolute `requires` beside arcana's path sources in a
   throwaway project. Fail: `requires` is deferred.

## How the work runs

- The lead (this session) designs, decides and integrates. It writes the
  decision content of every ADR and of the constitution and reviews both
  before commit.
- Per workstream: one Opus lead at effort high expands the contract (tests
  first); Sonnet implementers at effort high work in isolated worktrees on
  disjoint file sets; Sonnet reviewers find and verify, with the Codex
  adversary through `nox-review`; Haiku does mechanical edits. Every spawn
  names model, effort and a `Model rationale:` line.
- Width: scripted workflows, 10 agents per run on this machine, two to four
  runs side by side (20 to 40 concurrent against the old cap of 8) for
  build-free work; implementation width is bounded by disjoint file sets.
  The persisted research script is the pattern. The lead states the size of
  a wave above 10 agents before it starts; a usage-limit pause is resumed by
  run id, not restarted.
- Renders: workers never run `grim install`. The lead resyncs `.claude/`
  once per workstream in its own commit. `hex-guard` enters the dogfood
  `grimoire.toml` only after it is published.
- Integration: the lead merges worktree branches onto local `main` as one
  commit series per workstream, runs the verification below, and removes
  the worktrees and branches in the same turn. Nothing is pushed.
- Before any edit: check discussions and armed refs (the hex state rule).
- Measurement runs carry `--max-budget-usd` within the caps of Phase 1.

## Verification

- Every commit series: `task hex:verify` (`grim build` per changed artifact,
  the dry-run publish, selftests, link check); `task nox:verify` when `nox/`
  changed; spine tests and `hex.py kb lint` once they exist.
- Behaviour: cases green before and after each skill rewrite; a measured
  run per ADR 0023 for any number change and for the runtime flip.
- Guards: envelope tests in CI; live deny probes on Claude Code (main agent,
  sub-agent, workflow agent) from a local `registry:2` with a scratch
  `GRIM_HOME`, so no global install is needed to probe.
- nox: one manual contract-tier run after Phase 6 (Claude, Codex and
  OpenCode here; Copilot is marked unverified on this machine).
- Windows: guard and spine through the local Windows runner before any
  claim of Windows support.
- Before 1.0: the fixture runs discuss to finalize (dry run) on the native
  path and on the degraded path.

## Defaults that change

- Width: `max-workers` default `auto` replaces 8. Quota use rises with
  width.
- Adversary: `nox-review` replaces `codex:rescue`.
- Retro in loop mode proposes edits to gate files and no longer applies
  them.
- The `hex-state` rule shrinks to at most 10 lines once spine and guards
  carry the detail.
- A second, opt-in bundle `hex-native`; `hex` installs as today.
- Phase 7: the native driver becomes the default on Claude Code if it
  measures better.
- nox: no version warning; a missing containment flag refuses with
  `INCOMPATIBLE`; a config that still has `launcher` gets an error with the
  migration line; the JSON report loses `verified_against`; OpenCode 2.x
  works and 1.x stays.

## What waits for the owner's word

- Push to `origin/main`, tags, releases (v0.6.0 is still on hold), publish.
- On this machine, outside the repo: grim 0.16.1 to 0.17.0 through ocx and
  `grim update` for the three stale grim skills (the render gate waits for
  it); deleting the stale hand copy `~/.claude/rules/hex-state.md`; the
  global install of `hex-guard` and `hex-permissions` in Phase 4, which
  writes `~/.claude/settings.json` (it acts in every hex project on the
  machine and answers nothing elsewhere); git 2.43.0 to a release with the
  CVE-2026-111760 fix.
- Forge side: a token or branch rule that separates push from merge.
- Dates: `nox-security.md` and `plan0011-domain.md` expire on 2026-11-30;
  package 0.2 replaces them.

## Upstream asks for grimoire (ranked)

1. A fail-closed option per hook entry (or writing Claude's
   `onFailure: "block"`).
2. Project scope for hooks beyond Claude Code, where the client reads
   project hooks.
3. Context from a hook at SessionStart.
4. A variable naming the workspace root and each required artifact's
   install directory, for hook handlers and for settings values (an
   exact-path allow rule cannot be shipped today).
5. Path-source hooks for development.
6. A carrier for saved workflow scripts.
7. From now on, a bundle member of a kind the installed grim does not know
   is skipped with a warning instead of refusing the whole bundle.
8. Keep the exec bit when packing.
9. A warning for a same-name rule at the other scope, managed or not.
10. Docs: `ask` is ignored on Codex, the Codex hook cell, the Copilot Stop
    row, pack limits.

# Appendix B

## Research landing manifest (Phase 0, package 0.2)

One dated file per track under `.agents/research/`, each at most about
2,500 words: scope, findings with source, source date and how verified,
sceptic corrections, which older files it supersedes in part, open items.
Header: the template's `Date` and `Expires` (the one reader,
`hex-architect/tier-high.md:112-125`, needs them) plus `Status: current`,
`Supersedes` and `Feeds`. Old files get at most one line-neutral change (ADR
0011 and a nox test cite `nox-security.md` by line): where a new file
supersedes an old one whose `Expires` still lies in the future, that value
is replaced in place by the supersession date and the new file's name.
Files that were only inventoried keep their dates; nothing is re-dated
without a re-check. Everything else lives in `INDEX.md`. Sources: the workflow journals named
under "Research tracks", the Agent-track transcripts in the session's
`subagents/` directory, and Appendix A.

| New file | From | Supersedes in part |
|---|---|---|
| `adr-audit-2026-11.md` | O1 | none |
| `constitution-audit-2026-11.md` | O2 | none |
| `hex-anatomy-2026-11.md` | O3 | none |
| `field-evidence-2026-11.md` | O4 | `dogfood-benchmark-2026-09-06.md` |
| `nox-landscape-2026-11.md` | N | `discuss-nox-priorart.md`, `discuss-nox-vendor.md`, `nox-tech-tooling.md` |
| `nox-security-2026-11.md` | N, S1, NX | `nox-security.md`, `plan0011-domain.md` (both expire 2026-11-30) |
| `nox-pins-and-launch-2026-11.md` | NX | `plan0011-tooling.md` |
| `authoring-guidance-2026-11.md` | E1 | `rule-context-budgets.md`, `discuss-anthropic.md`, `discuss-openai.md`, `swarm-customization-and-config.md` |
| `claude-code-primitives-2026-11.md` | E2, feasibility checks | `harness-capability-landscape.md`, `nested-execution-tooling.md`, `hierarchical-orchestration-precedent.md`, `suborchestration-telemetry-precedent.md`, `plan-hex-loop-harness-wrappers.md` |
| `evals-measurement-2026-11.md` | E4 | `hex-inner-loop-overhaul.md`, `parity-oracle-gate.md` |
| `distribution-enforcement-2026-11.md` | E5 | `discuss-nox-bundle-priorart.md` |
| `parallelism-at-scale-2026-11.md` | P1 | `parallel-resource-pitfalls.md`, `semaphore-containment-portability.md`, `hierarchical-execution-performance.md`, `liveness-heartbeat-precedent.md`, `discuss-exec-perf-adjacent-buildsystems.md` |
| `code-vs-prose-2026-11.md` | T1 | `retro-technology.md`, `openspec-framework-analysis.md` |
| `research-governance-2026-11.md` | R1 | `adr0009-remote-rights.md`, `discuss-finalize-detection-recipe.md`, `discuss-goal-loop-priorart.md`, `discuss-exec-perf-competitive-sdd.md` |
| `context-memory-2026-11.md` | C1 | none |
| `model-effort-routing-2026-11.md` | M1 | `adr0012-precedent.md` (lines 51, 57, 59) |
| `agentic-lifecycles-2026-11.md` | E3a | its eleven charter files (listed in the journal), among them `discuss-finalize-teams-oss-landscape.md` |
| `review-verify-land-learn-2026-11.md` | E3b | the review-loop, incremental-review, test-time, verification-levels, changelog, rewrite-timing and retro files named in the journal; `discuss-retro-recon.md` and `discuss-verification-levels-{archaeology,recon,council}.md` become superseded |
| `security-2026-11.md` | S1 | `adr0009-failure-modes.md` (section 2, by C-812) |
| `supervision-2026-11.md` | U1 | `discuss-ux-sota.md`, `discuss-ux-community.md`, `discuss-ux-adjacent.md` |
| `goal-loops-2026-11.md` | G1 | `discuss-goal-loop-community.md`, `hex-loop-roundtrip.md`, `dogfood-hex-loop-error-paths.md` |
| `discussion-elicitation-2026-11.md` | D1 | `discuss-skills-field.md`, `discuss-grill-mechanics.md`, `discuss-mode-mechanics.md` |
| `grim-0.17-kinds-and-clients-2026-11.md` | GR1, GR5 | `rule-artifacts-grim.md` (hook half) |
| `grim-0.17-hooks-settings-mods-2026-11.md` | GR2 | `rule-artifacts-grim.md`, `retro-technology.md` (grim sections) |
| `grim-0.17-packaging-and-dogfood-2026-11.md` | GR3, GR4 | `discuss-nox-bundle-statemap.md` (adds: status writes) |
| `premise-check-2026-11.md` | 37-claim sceptic pass | none |
| `INDEX.md` | R1 inventory | one row per file: date, status (record, current, superseded-by, archived), decisions fed, decision outcome |

R1's verdicts for the 96 existing files (54 record, 30 superseded in part,
11 archived, 1 re-run) go into `INDEX.md`, which maps each of the 30 to
its replacement or marks it stale with the reason; the one re-run is done
in this package. Research workers left stray
files despite the read-only rule (`/tmp/cc-changelog.md`; `cnt.sh`,
`nums.txt` and `x_*.json` in the session scratchpad); they are removed in
this package.
