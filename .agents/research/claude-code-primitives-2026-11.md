# Research: native Claude Code primitives against hand-rolled hex mechanisms

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `harness-capability-landscape.md` (Claude Code rows), `nested-execution-tooling.md`, `hierarchical-orchestration-precedent.md` (depth numbers), `suborchestration-telemetry-precedent.md` (native OTel attribution), `plan-hex-loop-harness-wrappers.md` (`/goal` mechanics, Claude Code only). Each is superseded in part. Non-Claude rows in them were not re-checked.
**Feeds:** plan_arcana_overhaul (Phase 4 driver and guards, spikes 1 to 5, Phase 0 package 0.2), adr_0001 (per-spawn override, volatility ratings), adr_0013:148 (constitution constraint), adr_0020 (worktree per pipeline), adr_0018 (`/goal` cap)
**Method:** Track E2: 11 Sonnet workers (hex inventory, docs, tracker, ADR premises) plus the lead, who read the `anthropics/claude-code` CHANGELOG.md through the GitHub API and npm publish dates, and the lead's own tool schemas. Three feasibility tracks (Workflow, hooks, evals and headless runs) read code.claude.com docs only; nothing was run or tested against a live hex run. A 37-claim sceptic pass and a three-critic pass corrected several claims; those corrections are applied.

## Scope

Claude Code 2.1.332 (released 2026-11-24) against hand-built hex mechanisms: model and effort wiring, worktrees, pipelines and worker caps, waiting and waking, the goal loop, prose-only guards, telemetry mining, the review and landing tail. No Codex, Copilot, OpenCode or Cursor rows, and no design choices; those belong to the plan.

## Direct answer

1. Claude Code ships most of what hex hand-rolls: per-spawn `effort` and `model`, worktree isolation, a workflow runtime, background sub-agents, wake primitives, `/goal`, 34 hook events, per-agent OTel, and review and PR-watch skills.
2. Two hex premises are broken. `models.md:51-53` and `hex-init/SKILL.md:353` say the Agent tool has no per-spawn effort; false since 2.1.292. Under the sandbox (2.1.323), `git worktree add/move/remove` and commits in a worktree the session was not started in fail.
3. Every native primitive is main-session-only or has open bugs.
4. Guards that must survive compaction belong in permission rules or settings-level hooks, not prose. Skill-frontmatter hooks are not documented to cover sub-agent tool calls.
5. A Workflow-backed driver is feasible on paper (any readable script path, `-p` with an allow rule, `stallMs`). The public docs list only `schema`, `label` and `stallMs` as `agent()` options; `model`, `effort`, `isolation` and `agentType` rest on the lead's skill text. A spike must settle this.
6. `adr_0013:148` ("No shipped hex file may require a client hook, a background process, or a named client primitive") binds. Any native path must stay optional and capability-gated.

## Findings

Source key. **CL**: CHANGELOG.md, read by the lead 2026-11-27. **Docs**: code.claude.com pages read by workers 2026-11-27; undated pages, extracts only. **FH**: first-hand, the lead's own tool schemas and skill text. **Sceptic**: confirmed or corrected in the premise-check or critic pass.

### 1. Spawn controls

- The Agent tool takes per-spawn `effort` (low to max) since 2.1.292 (2026-10-06). `CLAUDE_CODE_SUBAGENT_EFFORT` came in 2.1.316. Since 2.1.317 a sub-agent on a different model uses that model's own default effort. Source: CL, FH schema; sceptic-confirmed that `models.md:51-53` and `hex-init/SKILL.md:353` were stale at commit `da5ee2c` (uncommitted edits already rewrite both).
- `model` takes aliases only (sonnet, opus, haiku, fable). Forks ignore both `model` and `effort`. Source: CL, FH.
- Default effort is `medium` for Fable 5.2, Opus 5.5, Sonnet 5.5 and Haiku 5.5 (`high` for Opus 5 and Sonnet 5), so hex must set effort on every spawn. Source: Docs (`model-config`), single worker. The claude-api skill suggests `high` for Sonnet 5.5; unresolved, see Open items.
- Open bugs: [#80902](https://github.com/anthropics/claude-code/issues/80902) (sub-agents default to Fable while the session runs Opus), [#97403](https://github.com/anthropics/claude-code/issues/97403) (`effortLevel` ignored on Opus 5.5). [#90929](https://github.com/anthropics/claude-code/issues/90929) (model parameter ignored) closed 2026-11-03.
- Prices per MTok in/out: Haiku 5.5 0.10/0.50 (tiered: 0.50/2.50 above 100k-token prompts, sceptic); Sonnet 5.5 2/10; Opus 5.5 4/20; Fable 5.2 8/40. Source: claude-api skill text cached 2026-11-03. Sub-agent, workflow and fork requests get a 5-minute cache TTL.

### 2. Worktrees and the sandbox

- 2.1.323 (2026-11-12): "`git worktree add`, `move` and `remove` now fail read-only, as do commits in a worktree the session wasn't started in or given." 2.1.325 and 2.1.326 add refusals of branch-rewriting git commands in worktree-isolated agents. Source: CL. Not tested against hex's flow. It applies only when the sandbox is on (default off; Seatbelt on macOS, bubblewrap on Linux and WSL2, none on native Windows).
- Native isolation: `isolation: "worktree"` per spawn and in agent frontmatter, under `.claude/worktrees/`. Base is the origin default branch unless `worktree.baseRef: head`. Kept when git shows changes or new commits, otherwise removed. The periodic sweep (`cleanupPeriodDays`) skips worktrees with changes or unpushed commits, so hex must still reap its own. `WorktreeCreate` and `WorktreeRemove` hooks can replace creation. `EnterWorktree({path})` enters an existing worktree without a prompt only under `.claude/worktrees/`; elsewhere it prompts, and from an isolated sub-agent the target must be under that directory. Hex puts its worktrees in `.agents/worktrees/`. Source: Docs; sub-agents only, not workflow agents.
- Hex branches each pipeline from the contract-wave commit as `hex/<slug>--<pipeline>`; native defaults need `baseRef: head` or a `WorktreeCreate` hook to match.
- Open: [#77268](https://github.com/anthropics/claude-code/issues/77268) (recycling destroyed sibling worktrees, uncommitted work included), [#95820](https://github.com/anthropics/claude-code/issues/95820) (stale cached worktree path), [#99895](https://github.com/anthropics/claude-code/issues/99895) (the isolation guard refuses git commands that a PreToolUse hook wrapped in a launcher such as rtk), [#86036](https://github.com/anthropics/claude-code/issues/86036) and [#100806](https://github.com/anthropics/claude-code/issues/100806) (guard false positives). No issue was found for the 2.1.323 block.

### 3. Workflow runtime

- Introduced 2.1.154 (2026-05-28). Docs name it "dynamic workflows", with no preview label on the page. Available on all paid plans, Bedrock, Vertex and Foundry; Pro opts in via `/config`. Source: CL, Docs.
- Body globals: `agent()`, `pipeline()`, `parallel()`, `phase()`, `log()`, `args`. `Date.now()`, `Math.random()`, no-arg `new Date()` and `import()` throw. The script has no shell or file access (Docs).
- `agent(prompt, {schema, model, effort, isolation, agentType, phase, label})`, `budget` and nested `workflow()` (one level) come from FH skill text only. Docs list `schema`, `label`, `stallMs` only. Single source (FH); the docs worker could not confirm `workflow()` or `budget`.
- Limits (Docs table, quoted): "Up to 16 concurrent agents by default, fewer when Claude Code has fewer CPUs available" (1 to 256 through `CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS`, 2.1.269+); "1,000 agents total per run"; 4,096 items per `parallel()` or `pipeline()` call; "No mid-run user input". Stalled agents restart up to 5 times (`stallMs`, default 600 s, own tool-call time not counted).
- Resume: same session only (`resumeFromRunId`). After exit, `claude --resume` and a relaunch reuse saved results; a fresh session starts over (`nothing to resume`). The first changed prompt reruns every later agent. Journal format undocumented.
- At a usage limit, interactive sessions pause (2.1.271+, `autoContinueAtUsageLimit`); `-p`, SDK, background and scheduled runs fail the affected agents.
- Permissions: a script runs from any path the session may read (`scriptPath`; elsewhere needs `/add-dir` or a `Read` rule). "Don't ask again" exists only for named, saved workflows (`Workflow`, `Workflow(<name>)` rules). Under `-p` the call goes through normal evaluation: add an allow rule, or use auto or bypass mode, a PreToolUse hook, or `--permission-prompt-tool`. Agents use the session's permission rules, so under `-p` an unapproved `git commit` is denied (critic pass). A relaunch from outside `~/.claude/projects/` fails in a background session (critic pass). Saved workflows live in `.claude/workflows/`, `~/.claude/workflows/` or a plugin `workflows/` directory. No page describes a skill starting a workflow.
- Only the main session can call `Workflow` (sceptic; see corrections).
- Open: [#65796](https://github.com/anthropics/claude-code/issues/65796) (resume restarts after compaction), [#103316](https://github.com/anthropics/claude-code/issues/103316) (replays count against the 1,000 cap), [#100034](https://github.com/anthropics/claude-code/issues/100034), [#100404](https://github.com/anthropics/claude-code/issues/100404), [#103657](https://github.com/anthropics/claude-code/issues/103657) (resume and cache faults), [#66023](https://github.com/anthropics/claude-code/issues/66023) (46 Opus agents, about 3M tokens, no gate). Tracker verdict: immature.

### 4. Sub-agents, nesting, waking

- Depth default is 3 (`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`): 1 in 2.1.217, 3 from 2.1.219. Concurrency cap 20 (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`, 2.1.217+, ultracode sessions exempt). The 200-per-session cap was removed in 2.1.224. Docs: "no limit on the total number of subagents Claude can spawn over a session." Source: CL, Docs. The hex 8-worker cap (`protocol.md:317`) stays compatible.
- Background by default since 2.1.198; fork default 2.1.232, every surface from 2.1.302. In `-p` a 10-minute wait ceiling applies (2.1.328); `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0` removes it (Sceptic). `-p` starts in Manual mode since 2.1.302.
- Wake primitives, main session only: Monitor (default 5 minutes, at most 30), background Bash with one completion notice (unattended: 30 minutes default, 10 in `-p` text mode, 2 hours at most; a background sub-agent is notified when its own background command ends), `/loop` with ScheduleWakeup (1 minute to 1 hour), CronCreate (50 tasks per session; expiry 7 to 30 days since 2.1.330), cross-session `notify_when_idle`. No native stall detector outside workflows. Open: [#104161](https://github.com/anthropics/claude-code/issues/104161) (headless wake-up never fires), [#96215](https://github.com/anthropics/claude-code/issues/96215) (ticks accelerate), [#104194](https://github.com/anthropics/claude-code/issues/104194) (Monitor missing from the tool list).
- `/goal`: a session-scoped Stop hook; a Haiku-class model judges the condition from the transcript only. Cap 4,000 characters (confirmed). Check-ins at 30 minutes, 1 hour, then every 2 hours; one goal per session. Open: [#98066](https://github.com/anthropics/claude-code/issues/98066) (infinite loop when auto mode denies a required action).

### 5. Hooks, permissions, enforcement

- 34 hook events including `SubagentStart`, `SubagentStop`, `PostToolBatch`, `SubagentHandback`. Source: Docs, CL.
- PreToolUse input carries `session_id`, `cwd`, `permission_mode`, `agent_id`, `agent_type`, `tool_name`, `tool_input`. No field identifies a workflow agent beyond `agent_id` and `agent_type`. A JSON deny blocks "even in `bypassPermissions` mode", and PreToolUse hooks "fire before any permission-mode check". Exit 2 blocks. Matching hooks run in parallel; deny beats defer, ask and allow; rewrites are not merged. `if: "Bash(git commit *)"` narrows a handler, best effort. Source: Docs, single read.
- Sceptic: hooks are documented to fire inside sub-agents for settings, managed-policy and plugin hooks. Skill-frontmatter hooks register on invocation and are not documented to cover sub-agent tool calls. Guards therefore ship at settings level or in agent frontmatter. Whether a settings hook fires for a workflow agent is not documented.
- Under `-p` no trust dialog appears, so hooks committed in a repository's `.claude/settings.json` run. SessionStart stdout becomes context (10,000-character cap).
- Stop hooks: top-level `decision: "block"` or exit 2. After eight consecutive continuations Claude Code ends the turn ("after stop hooks have continued the turn eight times in a row"); the count resets on each tool call; `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` raises it. `onFailure: "block"` (2.1.295+) has no effect on Stop, SubagentStop or TaskCompleted.
- Auto mode allows `git push` to any branch including the default. It blocks force push, `git reset --hard`, `git clean -fd`, amending a pushed commit, and merging a PR no human approved; it pauses after 3 consecutive or 20 total blocks. Prose limits can be lost to compaction; durable limits need deny rules. `permissions.denyInsteadOfPrompting` (2.1.319) and `--permission-prompts none` (2.1.259) deny prompts for unattended runs. Source: Docs. `Agent(model:*)` rule semantics are unverified; only a 2.1.331 changelog line mentions it.

### 6. Built-in skills that overlap the tail

- `/code-review [low|...|max|ultra] [--fix] [--comment] [--max-findings n|all]`: one background fork locally, foreground under `-p`; never commits or pushes; findings tool caps at 32. `ultra` runs in the cloud (research preview; 3 free runs, then about $5 to $25 each; unavailable on Bedrock, Vertex, Foundry, ZDR, HIPAA and CMEK). `claude -p '/code-review ultra'` exits without findings; use `claude ultrareview`. `/simplify` runs four parallel agents and applies fixes; `/security-review` reads the branch diff (internals not read).
- `/ship` and `/steward` (2.1.330+): bundled skills. `/ship` commits, pushes and opens a PR with only a few seconds of "Esc to cancel", then reviews and watches for up to 7 days. `/steward` is the same watch without the review. Neither runs in background sessions or on native Windows. Merge, approve, auto-merge and force-push are blocked only while Claude acts unprompted; the docs say a watch can still lead to a merge. Kill switches: `skillOverrides`, `CLAUDE_CODE_DISABLE_SHIP=1`.
- Claude Approvals (Team and Enterprise beta): `seats: 0` or `1` can let a bot-written PR merge with no human review. Background sessions (`claude --bg`, `claude agents --json`) supervise from above hex; no overlap. Agent teams stay experimental; a named spawn becomes a teammate, so hex spawns should avoid the `name` parameter.

### 7. Telemetry, cost and measured runs

- OTel events carry `agent_id`, `parent_agent_id` (2.1.310+), `workflow.run_id` (prefix `wf_`), `workflow.name`, and `api_request.cost_usd`, tokens and `effort`. `subagent_completed.duration_ms` gives duration; its `total_tokens` covers the final request only. Metrics carry no `agent_id`. No `phase` attribute exists. Traces are beta. Console exporters exist; no file exporter. Source: Docs; single worker, partial read of the OTel page.
- Headless result JSON: `total_cost_usd` and `modelUsage` include sub-agents; `usage` "Counts only the top-level agent loop". `--max-budget-usd` counts sub-agent spend and can be overshot. Workflow agents in `modelUsage`: inferred. Per-agent transcripts sit under the session's `subagents/` directory (format internal). Source: Docs (`agent-sdk/cost-tracking`, `agent-sdk/typescript`).
- `claude plugin eval <target>`: target is a plugin directory or a skills-directory plugin; cases are `prompt.md` or `case.yaml`; fixtures through `context.scaffold_script` (120 s); nothing personal or project-level loads. Comparison is with-plugin against without-plugin only (`--ablation`); two versions compare by diffing two result JSONs (inferred). No `effort` key. Whether `Workflow` runs inside an eval, or under `--bare`, is undocumented. `claude plugin details` prints a plugin's always-on token cost.

### 8. Overlap map

| Hex mechanism | Native primitive | State |
|---|---|---|
| Class agent definitions because "no per-spawn effort" | Agent `effort` and `model` | Premise false; keep definitions as fallback (forks ignore effort) |
| One orchestrator-made worktree per pipeline (`hex/DESIGN.md` round 25 item 1, adr_0020) | `isolation: "worktree"`, `EnterWorktree` | Sandbox documented to block the hex flow (untested); native base differs |
| Pipelines and 8-worker cap | Workflow `pipeline()`, 16 agents | Feasible, main session only, resume bugs |
| Event-driven wait, 20-minute fallback (`protocol.md:347-352`) | Completion notices, Monitor, wake-ups | Confirmed; fallback native in main session only |
| Prose "never push", merge is human | Permission deny rules, PreToolUse hooks | Mechanical option exists; conflicts with `adr_0013:148` unless optional |
| `hex-retro` transcript mining | OTel events | Needs a collector; no phase attribute |
| `hex-finalize` tail, review panel | `/code-review`, `/steward`, `/ship` | Partial; `/ship` pushes unasked |

### 9. Older files re-verified

Stale in the superseded files: depth 5 (now 3), the 200-spawn cap (removed), "no per-spawn effort", workflow availability. Still valid: same-session resume, no fork-of-fork, the `/goal` cap. [#18405](https://github.com/anthropics/claude-code/issues/18405) closed 2026-04-01; [#32275](https://github.com/anthropics/claude-code/issues/32275) closed 2026-03-09 as a duplicate (cause: a missing ripgrep binary).

## Sceptic corrections

Applied inline: sub-agents always lose `Workflow` and `ScheduleWakeup` (cron tools only in background sub-agents; forks keep the parent's tools); only settings, managed-policy and plugin hooks are documented in sub-agents; Haiku 5.5 pricing is tiered; the stale effort claim is at `hex-init/SKILL.md:353`, not 352; the headless ceiling is removable and `-p` starts in Manual mode. Also:

- "Depth 5 since 2.1.172" is not in the changelog. Default is 3. ADR-0013 lines 305-307 ("5, disabled, 3") and ADR-0002 ("Claude 5") disagree; 3 is current.
- "`/ship` and `/steward` never merge" is not absolute (auto-merge, or a user message in auto mode). The "user-typed only" invocation claim comes from the skill listing; the docs show only kill switches.
- Workflow `agent()` has no `cwd` option (critic pass). A guard hook's cwd is the payload directory, so it must read the envelope `cwd`; a JSON deny counts at any exit status; a Bash rule does not match `git -C . push`, a full path or `sh -c`.
- `adr_0013:147` in the plan and ledger is `:148` on disk; the quoted sentence starts there.
- "Ultracode renamed from workflow in 2.1.160" (ADR-0001:94-97) is not verifiable from the docs or changelog reads.

## Open items

1. Which `agent()` options exist (`isolation`, `agentType`, `maxTurns`) and which agent-definition frontmatter fields apply under `agentType`. Plan spikes 3 and 5.
2. Whether settings-level hooks fire for workflow agents, and whether a sub-agent's hook `session_id` equals the id a skill can read. Plan spike 2.
3. Whether a workflow agent can commit in a hex-created worktree through absolute paths and `git -C`, sandbox on and off, interactive and `-p`. Plan spike 3.
4. Whether permission rules match before or after a rewriting hook. Plan spike 4.
5. Sub-agent worktree branch naming and submodule initialisation.
6. Sonnet 5.5 default effort: `medium` (docs worker) against `high` (claude-api skill).
7. Whether grim can install `.claude/workflows/*.js` or a plugin-shaped bundle. Not checked.
8. `Agent(model:*)` rule semantics; `-p` at a usage limit; `Workflow` inside `plugin eval` and under `--bare`.
9. Non-Claude harness rows were not re-verified (newest repo check 2026-09-23). Recheck at expiry; the surface moves fast (depth 1 to 3 within days in July).

## Sources

- Docs, under https://code.claude.com/docs/en/: workflows, sub-agents, hooks, hooks-guide, headless, permission-modes, permissions, sandboxing, env-vars, model-config, costs, monitoring-usage, agent-sdk (typescript, cost-tracking), plugin-evals, goal, ship-command, code-review-local, ultrareview, approvals, commands
- https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md (through 2.1.332); issue numbers cited inline
- Repo: `hex/hex-core/references/models.md:51-53`, `hex/hex-init/SKILL.md:353`, `hex/DESIGN.md` (rounds 23 to 26), `hex/hex-core/references/protocol.md:317,347-352`, `.agents/adrs/` ADR-0001, 0002, 0009, 0011, 0013 (line 148), 0018, 0020, `.agents/plans/plan_arcana_overhaul.md` (Appendix B, spikes)
- Research-round source dumps for track E2 and the three feasibility checks (not retained)
