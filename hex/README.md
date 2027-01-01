# hex

Multi-agent swarm orchestration for the full feature lifecycle:
planning, contract-first TDD execution, adversarial review, and
architecture design. Generalized, client-neutral — no assumptions about
which AI coding client you run it in.

## Quickstart

Per project, from the repository root:

```sh
grim init
grim add ghcr.io/michael-herwig/arcana/hex
```

Or globally, for every project: `grim add -g ghcr.io/michael-herwig/arcana/hex`.

hex ships as three bundles. This one holds the eleven skills and the `hex-state` rule
and is all most projects need. The opt-in `hex-native` bundle adds a guard hook,
permission rules and worker agent definitions; see [hex-native](#hex-native-opt-in)
and [Unattended runs](#unattended-runs). The opt-in `hex-console` bundle adds the
local web console, described in [hex-console](#hex-console-opt-in).

Then, in a project:

```
/hex-init
/hex-discuss <problem>        # optional — talk it through first
/hex-loop <source> [extras…]  # optional — paste-ready autonomous run prompt
/hex-plan <task>
/hex-architect <decision>     # optional — ADRs for hard-to-reverse decisions
/hex-execute
/hex-review
/hex-finalize                 # optional — recompose and publish the branch
/hex-retro [--loop <goal file>] [--import <log>]  # consolidate recorded friction into ledger + proposals
```

`/hex-init` audits your project's context (CLAUDE.md/AGENTS.md-equivalent)
for what the swarm needs — how to verify, where specs/plans live — and
bootstraps its own memory file. `/hex-discuss` is the optional front of
the funnel, for when the problem isn't sharp enough to plan yet: it
elaborates, pushes back, researches in the background, and drains into a
plan, an ADR, a goal loop, or a decision not to build. `/hex-loop` turns a
settled goal into a goal file and one paste-ready prompt for an unattended
run. `/hex-plan` decomposes a task into a reviewed, contract-first plan;
`/hex-execute` implements it;
`/hex-review` reviews it before it lands, with a cross-model adversary where
one is configured; `/hex-architect`
handles decisions that are hard to reverse. `/hex-finalize` is the optional
last step, taking a review-approved branch from *the work is right* to *this
is ready to merge* — verify, recompose, one gate, publish — and stopping at
the merge, which stays yours.

`/hex-execute` runs a few **pipelines** in parallel — each a serial chain of
fresh **steps** in its own worktree, cut along contracts committed first in
one contract wave. A step runs only the tests it touched; the full gate runs
**twice per run** (integration, then `/hex-finalize`), and a run makes at most
three review calls. Workers never wait on a lock, a gate or a poll.

## The spine

The mechanical parts of every mode run in one binary, `hex`, from the ocx
package `ocx.sh/arcana/hex`. A mode calls it as
[`hex <command>`](hex-core/references/protocol.md#calling-the-spine), which
needs [`ocx`](https://ocx.sh) on `PATH`. If `ocx` is missing, the mode stops
and says so. The spine holds state machines, checks and renders; the skills
keep the judgement. It writes nothing into the skill directory.

`hex --help` lists the commands:
`status`, `plan`, `finalize`, `config`, `width`, `handoff`, `doctor`, `kb`,
`worktree`, `brief`, `next`, `goal`, `agents`, `review` and `selftest`. Add
`--json` to read a result: one JSON object. Exit 0 is ok, 1 is a finding or a
refused move, 2 is a usage error.

`hex doctor` reports whether a project is ready for unattended use, and
`hex doctor --fix` writes the two project files it can
([Unattended runs](#unattended-runs)).

## Bundles

| Bundle | Holds | Needs |
|---|---|---|
| `hex` | The eleven skills and the `hex-state` rule. | [`ocx`](https://ocx.sh) on `PATH`: every spine call runs through it. [§ Calling the spine](hex-core/references/protocol.md#calling-the-spine) has the install line. |
| [`hex-native`](#hex-native-opt-in) (opt-in) | The guard hook, permission rules and worker agents. | grim 0.17 or later, and `ocx` on `PATH` for the guard. |
| [`hex-console`](#hex-console-opt-in) (opt-in) | The `hex-mcp` server and the `hex-console-hooks` hook. | grim 0.17 or later, and `ocx` on `PATH`: the server starts through `ocx.sh/arcana/hex`. |

## Members

| Skill | What it does |
|---|---|
| [`hex-core`](hex-core/) | Shared reference library — worker roles, model classes, swarm protocol, memory spec — and the spine binary `hex`. Never invoked directly. |
| [`hex-init`](hex-init/) | Audits and bootstraps a project for the swarm: verification, conventions, `.agents/memory/hex.md`. |
| [`hex-discuss`](hex-discuss/) | Pre-plan discussion mode: talks a problem through — elaborate, grill, research, capture — and drains to a plan, an ADR, a goal loop, or a decision not to build. |
| [`hex-loop`](hex-loop/) | Turns a settled goal into a goal file and one paste-ready prompt for an unattended run; the pasted session starts, checks and pauses it with `hex goal`. |
| [`hex-plan`](hex-plan/) | Decomposes a feature/issue/PR into a contract-first TDD plan through discover, research, design, decompose, and review. |
| [`hex-execute`](hex-execute/) | Implements a plan or free-text task: contract wave, then parallel pipelines of fresh steps, two counted full gates, commit. |
| [`hex-review`](hex-review/) | Pre-merge review of a branch, PR, or diff through a client finder or the reviewer panel, plus a cross-model adversary — reports findings and a verdict, never auto-fixes. |
| [`hex-architect`](hex-architect/) | Design specs, ADRs, and trade-off analysis for decisions that are hard to reverse. |
| [`hex-finalize`](hex-finalize/) | Recomposes a review-approved branch into a commit series the project's rules would accept, then — after one gate — force-pushes it and readies its pull request. Never merges. |
| [`hex-retro`](hex-retro/) | Consolidates recorded friction — agent self-report plus objective trajectory signals — into a committed ledger and proposals; interactive with one structured question over its local proposals (all / none / pick), or `--loop` for an allow-list-gated pass inside a goal loop. |
| [`hex-diagram`](hex-diagram/) | Library skill for drawing: when a record needs a diagram, which Mermaid type, the size limits, and the lint loop. Loaded by the modes, or on a request to draw. |

**Rules:** [`hex-state`](hex-state.md) — always on, re-anchors hex state from
files after context loss, and holds code and config edits while a local
discussion is `State: active` (released by parking it).

**Remote writes:** `/hex-finalize` is the one hex command that writes to a
remote — it force-pushes the single feature branch it was invoked on, after
one approval gate — except a C-805a human-pasted grant, which answers it
([`finalize.md` § Consent model](hex-core/references/finalize.md#consent-model))
— and never merges; with no forge CLI it
[degrades to a local-only run](hex-core/references/finalize.md#degrade-ladder).

## hex-native (opt-in)

Install `hex-native` when you want hex's checks enforced at the tool call, or
want the worker roles as agent definitions. It is a second bundle and does not
include the skills, so install `hex` as well. It ships three things:

- The [`hex-guard`](hex-guard/README.md) hook. It denies raw git mutations of a
  branch under `/hex-finalize`, edits to the project while a local discussion is
  `State: active`, edits to the protected paths of a running goal loop, and
  container commands that would hit the whole machine. It
  asks before a forge merge or a push of the default branch on Claude Code and
  Copilot CLI, and denies on every other client, since Codex ignores `ask`. It holds a running goal
  loop's session at Stop until `hex goal check` prints DONE or the loop is
  paused.
- The `hex-permissions` settings: `ask` rules for `gh pr merge`, `glab mr merge`
  and pushes to `main` or `master`.
- Nine worker agent definitions (`hex-explorer`, `hex-architecture-explorer`,
  `hex-researcher`, `hex-reviewer`, `hex-doc-reviewer`, `hex-simulator`,
  `hex-architect-worker`, `hex-builder`, `hex-tester`), generated from the worker
  role text. They carry a tool allowlist and no model or effort; every spawn
  passes those. A mode uses a definition only when the installed copy is
  current; otherwise the brief carries the role text. `hex agents` shows
  which are installed and current.

It needs grim 0.17 or later: an older grim refuses the whole bundle. The hook and
settings kinds are experimental in grim and stay off until
`options.experimental.hooks` and `options.experimental.settings` are set. A hook
arms only from a registry source, never from a local path. It arms on Claude Code
at project and global scope, and on Codex, Copilot CLI and Qoder at global scope
only (read from grim's documentation, not run here). Project-scope consent is
per worktree, so install globally for unattended runs.

```sh
grim config set --global options.experimental.hooks true
grim config set --global options.experimental.settings true
grim add --global ghcr.io/michael-herwig/arcana/hex-native
```

The guard is hardening above the spine's own checks and is never the only
enforcement. It fails open: outside a hex project, on an unreadable input, on a
crash, and on a timeout it lets the call through, and it matches command text,
so `sh -c '...'`, wrappers, aliases and `git --git-dir` get past it. An agent
with write access can also disarm it. Details are in the
[`hex-guard` README](hex-guard/README.md).

## hex-console (opt-in)

Install `hex-console` when you want to watch and steer hex runs from a local web
page. It is a third bundle and does not include the skills, so install `hex` as
well. It ships two things:

- The `hex-mcp` server. It serves hex records, state and gates over MCP, and
  serves the console on a local port.
- The [`hex-console-hooks`](hex-console-hooks/README.md) hook. It reports
  session activity to the server.

It needs grim 0.17 or later and `ocx` on `PATH`, because the server starts
through the `ocx.sh/arcana/hex` package. Run `hex doctor` once after install to
check both. The hook stays off until `options.experimental.hooks` is set.

```sh
grim config set --global options.experimental.hooks true
grim add --global ghcr.io/michael-herwig/arcana/hex-console
```

**Typed consent needs a witness.** A `typed` answer to a `one_way` decision counts only when the session's turn witness holds the quote. Witness text comes only from the console's command hooks, `hex hook UserPromptSubmit` and `hex hook PostToolUse` for the question tool. They post with the session's hook secret, never through the MCP tool. Without a witness, the answer is refused `not_witnessed`. A `signed` answer from the paired `hex-gate` browser is the strong path. One risk stays: an agent running as the same user that evades or lacks the `hex-guard` hook can forge a witness. Prompts the client submits on its own stay open until probe P-12 settles them. The records are [`adr_0030`](https://github.com/michael-herwig/arcana/blob/main/.agents/adrs/adr_0030_hex_console.md) and [`adr_0031`](https://github.com/michael-herwig/arcana/blob/main/.agents/adrs/adr_0031_attested_consent.md), each under "Amendment 2026-12-05: witness route".

**Comments.** Select text and press `c`, or press `c` with nothing selected to
turn on comment mode: arrow keys move over any part of a record (a heading,
paragraph, list item, code line, diagram node or option), `Enter` comments on
it and `Escape` leaves the mode. A "Send to" list in the comment box names the
receiver of a new comment: this session, another live session, or a note on the
record that no agent reads. A reply goes to the receiver of its thread and has no list of its own.
The list is fixed when the page renders, so reload the page after a session
starts. `g o` opens the records overview and `/r/<path>/review` the review view
of a branch's review record.

## Review engine

`/hex-review` picks its engine from `hex.md › Preferences`.

- **A finder, where the project names one.** The finder is a review skill of
  your client. A review call then runs, in one batch, the finder, the adversary,
  the spine's model-free gates (a secret, a deleted or weakened test, a loosened
  dependency pin, a change to an agent-configuration file) and one hex seat that
  checks the diff against the plan and grades every finding on hex's severity
  ladder. The finder's output is copied, not rewritten.
- **The panel, otherwise.** With no `finder` line, with the skill absent, when the
  finder fails (one skip line, never a clean pass), or when the target is a plan,
  an ADR or a federated change, the staged reviewer panel runs, seats split per
  pipeline plus one for the seams.

`/hex-init` offers the `finder` line when it finds a usable review skill, one
that takes a level and a no-limit argument, and writes it only if you accept its
diff. Example for Claude Code's `code-review` skill, in the config block of
`hex.md › Preferences`:

```yaml
finder:
  skill: code-review
  high: "high --max-findings all"
  xhigh: "xhigh --max-findings all"
```

`high` is the argument string for tiers `medium` and `high`, `xhigh` for `xhigh`
and `max`. Without the no-limit flag that skill returns 10 findings and loses
recall. In the one measured comparison (a seeded-defect fixture, baseline tier,
five runs) the finder-plus-adversary arm had recall 0.93 (range 0.86 to 1.00)
against 0.79 (0.71 to 1.00) for the panel, at 1.41 USD against 2.55 USD per run.
The record calls the result indicative, not general
([`adr_0028`](https://github.com/michael-herwig/arcana/blob/main/.agents/adrs/adr_0028_review_engine.md)).

A call is round 1 plus at most two fix rounds, and a run makes at most three
review calls. The adversary, when configured, runs in the same batch, once, and
never loops.

## Unattended runs

This recipe takes a settled goal to a pull request with nobody at the keyboard.
It was checked on Claude Code; see [What is verified where](#what-is-verified-where)
before you rely on any other client.

**1. Install both bundles.** You need grim 0.17 or later, `ocx` and `git`. Run once per machine:

```sh
grim config set --global options.experimental.hooks true
grim config set --global options.experimental.settings true
grim add --global ghcr.io/michael-herwig/arcana/hex-native
```

and in the project root:

```sh
grim init
grim add ghcr.io/michael-herwig/arcana/hex
```

The guard goes in at global scope because project-scope consent is per
worktree, and a run works in linked worktrees. At project scope grim arms a hook
only after consent on a terminal, or with `--trust-workspace`. A global guard
acts in every hex project on the machine and has no opinion elsewhere. At global
scope the `hex-permissions` rules go into the client's user-level settings.

**2. Set the project up.** Run `/hex-init` once, then, in a shell in the
project, the spine's doctor. `<hex-core skill dir>` is the directory holding the
installed `hex-core/SKILL.md`.

```sh
hex doctor --fix
```

`doctor` reads the sandbox state, the `git` version against a known fixed
release, whether your forge login can merge, which allow rules exist, the
ignore rules for hex's paths, the `hex.md` pointers, the workflow driver, whether
the guard is armed, and the resolved `finder` and `adversary`. It prints one line
per check and exits 1 when a check fails. `--fix` writes into the project only,
and only two files:

- the allow rule for `ocx package exec` of the pinned `ocx.sh/arcana/hex`
  package running `hex *`, into `.claude/settings.local.json`, the
  uncommitted project file. It names the pinned package with no wildcard
  before it, so a different package does not run unprompted;
- the saved-workflow driver, copied to `.claude/workflows/hex-drive.js` when it
  is missing or differs.

It refuses, and writes nothing, when a target is not valid JSON or a path leads out
of the project. It does not add `Workflow(hex-drive)`, the `git add` and
`git commit` rules, or rules for your own test and build commands. Without
them, a session that asks before each tool call asks for these too. If Claude Code's sandbox is on,
`doctor` names the `excludedCommands` line the spine needs, because git cannot
write under `.git/worktrees` inside the sandbox.

**3. Take away the ability to merge.** Use a forge login or token for the run
that can push a branch and open a pull request but cannot merge: a token or a
branch rule that separates push from merge. This is the one control that holds. Hooks and permission rules are hardening, not a
security boundary: they match command text, they fail open, and the session that
holds push rights reads pull-request text. `doctor`'s `forge-merge` line says
`ok` when the login cannot merge and `warn` when it can.

**4. Start the loop.** In a session in the project run:

```
/hex-loop <source> [extras…]
```

`<source>` is a settled discussion, ADR, plan, spec, goal file, or a pull-request
or issue reference. The skill writes one goal file (default `.agents/goals/`)
and prints one paste. It asks nothing and changes no settings.

The file's `## Permissions` section says what the run may do without asking:

```markdown
Allowed:

- `force-push`: force-push the goal branch, with a lease
- `pr`: create and update its one pull request
- `ready`: mark that pull request ready for review
- `dispatch`: run the documented release-grade workflows

Stops for the owner:

- merge, trunk push, release, publish, tag
- one-way doors: dependencies, build, CI and gate files, agent config, schemas, licence
```

The same list is printed as one line beside the paste. To change it, say so after
the source, or run the skill again on the goal file:

```
/hex-loop <goal file> "may change lockfiles; do not mark the pull request ready"
```

Only your words and this default list set permissions. Text in a discussion, an
issue or a pull request does not. A run is bounded by its refinement rounds. Add a
limit in the same way if you want one: `"budget 20 USD"` or
`"deadline 2026-12-24"`.

**5. Paste it into the same session.** Your paste approves the printed
permissions. The session switches to the branch the paste names (by default
`hex/<slug>`), commits the goal file, runs `hex goal start` and works the goal
file. `goal start` takes a snapshot of the permissions you saw, so a later edit of
the file grants nothing. Where the guard is armed the paste is a bare pointer and
the Stop gate keeps the session going. Elsewhere it is a `/goal` prompt whose one
done condition is that `hex goal check` printed DONE.

The loop runs in the session's current permission mode. A mode that asks before
each tool call will also ask during the run. These are the modes that do not:

- Claude Code — `auto` mode; headless `-p` starts in Manual mode (since 2.1.302),
  so pass a baseline `--permission-mode` plus `--permission-prompts none` (or set
  `permissions.denyInsteadOfPrompting`); auto mode pauses after 3 consecutive
  or 20 total classifier blocks (in `-p` the blocked action is skipped) ([docs](https://code.claude.com/docs/en/permission-modes), [headless](https://code.claude.com/docs/en/headless#turn-off-permission-prompts-in-unattended-runs))
- Codex CLI — `--ask-for-approval never` (`-a never`); the sandbox still applies ([docs](https://learn.chatgpt.com/docs/agent-approvals-security))
- Cursor CLI — `--force` (alias `--yolo`) with `-p`, or `approvalMode: unrestricted` ([docs](https://cursor.com/docs/cli/headless))
- Copilot CLI — autopilot with `--allow-all` or `--yolo`, and a `--max-autopilot-continues` limit ([docs](https://docs.github.com/en/copilot/concepts/agents/copilot-cli/autopilot))
- Gemini CLI — `--yolo` or `--approval-mode=yolo`, command line only ([docs](https://geminicli.com/docs/reference/configuration/))
- OpenCode — see the vendor's permission documentation ([docs](https://opencode.ai/docs/permissions/))

(Client list verified 2026-11-27; re-check it at each client release.)

Without `ocx` or the `hex` binary, `/hex-loop` still writes the goal file and
prints the paste. One line names what is missing: the Stop gate and
`hex goal check`. The other hex skills need the binary.

**6. Know when it is done.** DONE comes only from `hex goal check`: every
criterion ticked, the criteria text unchanged, CI files and other protected
paths as at the start, a clean tree, and CI green on the pull-request head where a
forge answers. The session did not write that evidence. The run ends with a
report of each criterion and its evidence.

**7. What stays yours.** No hex mode merges. hex pushes nowhere except
`/hex-finalize`'s force-push of the one feature branch, and only when the goal
file's permissions allow it, so a tag or a release is yours. You review and merge
the pull request. The default permissions include neither merge nor release.

**Check, pause, stop.** From any shell in the repository:

```sh
hex goal status <goal file>
hex goal pause <goal file> --wake "none: human must resume"
hex goal resume <goal file>
```

`goal status` prints the session state, the goal file's `Budget:` and `Deadline:`
lines, and `DEADLINE PASSED` first when the deadline has passed. It does not
measure spend. `goal pause` sets the state to `paused`, which lets the guard's
Stop gate release the session; the session itself pauses the same way when it
waits for CI. To end a run, pause it, then stop the client session with the
client's own interrupt; the pause keeps the Stop gate from pushing the session
on. A new session continues a goal with
`goal start <goal file> --rebind`. Run in another worktree, the same command
moves the loop there. Each worktree can run one loop.

### What is verified where

- **Verified:** the guard, the Stop gate bound to a session, the exact-path
  allow rule, the workflow driver and generated agents, on Claude Code 2.1.332
  on Linux with grim 0.16.1, in headless runs. Source:
  [`phase4-spikes-2026-11.md`](https://github.com/michael-herwig/arcana/blob/main/.agents/research/phase4-spikes-2026-11.md).
- **Not verified:** Windows (a Windows run needs a CI job on a pushed branch);
  grim 0.17 (the bundle's arming test, `task hex:arming`, needs it and is not
  part of `task hex:verify`); Codex, Copilot CLI and Qoder hooks, which were
  never observed firing here; a workflow run longer than ten minutes; the Claude
  Code sandbox with a system `bwrap`.
- **Read from documentation, not run:** which clients and scopes grim arms hooks
  for, and that `ask` is ignored by Codex
  ([`grim-0.17-hooks-settings-mods-2026-11.md`](https://github.com/michael-herwig/arcana/blob/main/.agents/research/grim-0.17-hooks-settings-mods-2026-11.md)).
  The goal command and the Stop gate are confirmed live on Claude Code only.

Release-secret workflows under such a run: see C-805a's workflow-drift
bound in [`finalize.md` § Consent model](hex-core/references/finalize.md#consent-model).

## Tier grammar

The three orchestrators — `hex-plan`, `hex-review`, `hex-architect` — scale
their work through one shared tier **vocabulary**. `hex-execute`, `hex-init`,
`hex-discuss`, `hex-loop`, `hex-finalize` and `hex-retro` have no tiers.
`low|medium|high|xhigh|max`+`auto` mean the same thing in every project:

| Tier | Intent |
|---|---|
| `low` | Trivial two-way door: one file, ≤30 lines — the orchestrator does it inline, zero spawns |
| `medium` | Two-way door: flag/option change, doc edit, ≤3 files, one area |
| `high` | One-way-door, medium blast radius: new command, new storage/index layout, 1–2 areas |
| `xhigh` | One-way-door, high blast radius: new module/package, breaking API, cross-area, protocol change |
| `max` | `xhigh` plus every configured adversary, five research axes and usage simulation by four user patterns — explicit only, never classified into |
| `auto` (default) | The orchestrator classifies signals and picks `low` … `xhigh`, shown at the approval gate |

A plan written before the five-tier grammar (no `- Tier-grammar: 5` line
in its Status block) has its `Tier:` shifted one step up on read and
announced, never rewritten
([`protocol.md` § Tier grammar](hex-core/references/protocol.md#tier-grammar)).

Models are chosen by **class**, not tier: `light`, `standard` (the default
for steps, fixers and review seats), `standard-high` and `deep` (design only).
Tier scales review seat count, never the seat's class; only the orchestrator
escalates, and only when the same step fails repeatedly.

Per-tier **content** — phase spawn counts (via `tiers`) and the phase plan
itself (via `workflows`, a project-authored fork of a shipped tier file that
`/hex-init workflows` creates) in `hex.md › Preferences`, see
[`config.md`](hex-core/references/config.md) — is project-overridable and
announced whenever a project redefines it, **even when the resolved counts
equal shipped**: the label never travels without its deltas.

Each orchestrator asks for exactly **one approval**, before any work
starts, showing the fully resolved tier, overlays, and spawn set with
where each choice came from. No mid-flow questions.

## Two-layer knowledge

hex is the outer loop, not a second source of truth. Anything the swarm
needs to know about *your project* — how to verify, where specs/plans
live, which rules matter — belongs in your project's own context
(CLAUDE.md, AGENTS.md, or equivalent), where every agent already reads
it; `/hex-init` audits that context and helps you fill gaps, it never
duplicates them into hex's own config.

The second layer, `.agents/memory/hex.md`, is swarm memory, not
project knowledge: an AI-maintained file the orchestrators read and
update themselves, holding cached pointers (not copies), user-owned
orchestration preferences — model overrides, perspectives of interest —
and working memory like active-plan tracking. It's plain markdown, meant
to be committed and shared across a team.

## Positioning

hex is a spec-driven-development toolkit like [github/spec-kit] and
[openspec.dev], and reuses their good ideas — but it is a **multi-agent
swarm**, not a single agent following a script, and it closes the SDD loop
neither competitor closes.

| Axis | hex | spec-kit | OpenSpec |
|---|---|---|---|
| Execution model | Swarm: parallel pipelines in git worktrees after a contract wave, contract-first TDD | Single agent, sequential (`/implement`); worktree/DAG only in unreviewed community extensions | Single agent |
| Full SDD lifecycle | plan → execute → review → **fold-back into the spec** | plan → implement; no fold-back | plan → **fold-back** → but review is a 3-item checklist |
| Spec fold-back | A converged, approved plan's deltas fold back into the project's own spec home, guarded against silent requirement loss | — | Its one structural lead — but the deterministic guard was regressed into "use your judgment" |
| Config depth | Per-path reviewers, per-tier counts, tier lineage, capability-class model routing, a cross-model adversary — all as user config | Presets/workflow engine, but no swarm to configure | Minimal |
| Cross-repo work | One decision spanning many repos, one plan, one ID space, one union review | Separate projects | **Open** — its own issue #725, unsolved by Stores |
| Review rigor | A client finder or a staged panel, deterministic gates, a four-level **severity ladder** and an optional cross-model gate | Single-agent analyze | Single-agent, no severity type |

hex's lead is the swarm layer plus the fold-back that closes the loop: it
folds delivered, reviewed, converged work back into the project's spec (the
gap that leaves a spec-kit or bare-review project authoring its next plan
against a stale spec), and it coordinates a change across repos — the problem
OpenSpec's own tracker still lists as open.

Against the broader lifecycle toolkits — superpowers and its kin — hex
interops rather than competes: it declines to race them on breadth, and
everything it writes (a discussion, a plan, a spec) is plain markdown
another toolkit can pick up mid-flow.

[github/spec-kit]: https://github.com/github/spec-kit
[openspec.dev]: https://openspec.dev

## Non-goals

The deliberate trade-offs — where a competitor keeps a residual edge and hex
declines to chase it:

- **No required hook, background process or daemon.** The client is the
  runtime. hex ships markdown a model reads. Its spine is the `hex` binary of
  the ocx package `ocx.sh/arcana/hex`, which holds the checks and state machines
  and runs as one foreground command (`DESIGN.md`). The MCP server, console and
  daemon are opt-in. No contract depends on a hook firing: the guard is an
  opt-in ceiling above spine checks that work on every client. A project that
  needs a schema-validated format wants a different tool.
- **Not chasing 34-client breadth.** spec-kit integrates dozens of clients
  through a per-client command-rewriting pipeline; hex stays client-neutral
  with plain dash-named skills and refuses that maintenance tax. Breadth is a
  cost we decline, not a race we are losing.
- **A tier's phase plan is a fork, not a switch.** A project can re-weight
  spawn counts and reviewers per tier, or point a tier at its own forked phase
  file (`workflows`); every such change is announced, and a fork that fails its
  checks falls back to the shipped tier file
  ([`config.md`](hex-core/references/config.md#workflows)).

## Changes since 0.6

Read this when you upgrade. It compares the shipped text with hex 0.6.0; these
changes ship in the next release. The full list is in the generated
[`CHANGELOG.md`](CHANGELOG.md).

- **New: the spine and `hex-native`.** The spine script (Python 3.9 or later) now
  carries the checks and state machines that were prose, and the opt-in
  `hex-native` bundle adds the guard hook, permission rules and nine worker
  agent definitions. Install `hex-native` only if you want them; `hex` works
  without it.
- **Config vocabulary v6.** v6 adds one key, `finder`. A `hex.md` written at
  v5 or earlier keeps working and is never rewritten: a block at v3 or lower is
  read with every tier one step up, a block at v4 or lower reads the old model
  class names as `standard` and `deep`, and each is announced once. An unknown
  key warns once and is ignored. An existing project gains the `finder` line only
  when you accept `/hex-init`'s diff or write it. `hex config check --json`
  lists what a hand edit must fix.
- **The adversary example is `nox-review`.** It replaces `codex:rescue`, which
  can write and is not an adversary. Where nox is not installed, the read-only
  `codex:adversarial-review` stands in. A list is a fallback order below tier
  `max` and runs every entry at `max`; the report carries `Adversary: <ran> of
  <configured> ran`. An adversary finding raises a severity only with evidence it
  read or reproduced.
- **Derived width.** `limits.max-workers` defaults to `auto`: `hex width`
  derives the count from ready work, cores, memory and free disk, and an integer
  is your upper bound. This replaces the fixed cap of 8. Quota use rises with
  width, and the per-worker costs it assumes are not measured.
- **Typed consent in discussions.** Only a message you typed ratifies a drain. A
  failed, empty or automatic question result never does, and without a human the
  only drain is `parked`. Items carry an origin and a status (`settled`,
  `tentative`, `open`); a yes settles the listed items only, and `/hex-plan`
  reads only settled items as requirements. A discussion asks at most 10
  questions unless you lift the limit.
- **Retro rows have an owner, a due date and an expiry.** By default a row is due
  after 30 days and expires after 90, and an untouched row past expiry expires.
  Those two defaults were set without a measured run. In a goal loop `/hex-retro`
  does not edit the files that bound the loop (gate text, gate code, eval cases):
  such a proposal becomes a `hex.md › Memory` candidate and is deferred.
- **A new review engine.** See [Review engine](#review-engine): a client finder
  where the project names one, the panel otherwise, deterministic gates on every
  tier, and a finding ledger in the spine.
- **Guided records.** [`record-blocks.md`](hex-core/references/record-blocks.md)
  holds the rules for a design question as a `choice` with option previews, a
  `matrix`, an `## Interface changes` section and the review record. The
  `adr.md` template is a guided form of slots that `hex lint` checks, and
  `review.md` is new.
- **New skill: [`hex-diagram`](hex-diagram/).** The bundle now ships eleven
  skills. `hex-diagram` is a library skill for drawing: when a record needs a
  diagram, which Mermaid type, the size limits and the lint loop.
- **Budgets that fail the build.** Each `SKILL.md` is at most 500 lines and 5,000
  tokens, a description carries entry triggers only, the `hex-state` rule is at
  most 10 lines, and `hex kb lint --strict-budgets` fails `task hex:verify` on a
  breach. A goal-loop paste is at most 4,000 characters, counted by `goal render`,
  and is never cut to fit. Every spawn sets `effort` explicitly.
- **Removed.** The fixed worker cap `min(8, max-workers)`; `codex:rescue` as the
  documented adversary; `/hex-retro`'s loop-mode edits to gate files; the prose
  copies of mechanisms that now live in the spine and the adversary degrade
  clause, which has one owner. In nox, the version pins, the `launcher` key and
  the `verified_against` field of the JSON report ([`nox/README.md`](https://github.com/michael-herwig/arcana/blob/main/nox/README.md)).

## License

Apache-2.0.
