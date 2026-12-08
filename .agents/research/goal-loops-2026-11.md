# Research: goal loops, stop gates, pause and budgets

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-goal-loop-community.md` (issue states, ralph and wiggum rows), `hex-loop-roundtrip.md` (counts and line references), `dogfood-hex-loop-error-paths.md` (rendered pastes and counts). Each is superseded in part. `discuss-goal-loop-examples.md` stays valid as intent baselines. `discuss-goal-loop-priorart.md` and `plan-hex-loop-harness-wrappers.md` are covered by other tracks.
**Feeds:** adr_0018 (goal paste, grants), `hex/DESIGN.md` rounds 23 and 25 (client is the runtime, `paused`, event-driven waiting), plan_arcana_overhaul Phase 2 (design rewrite) and Phase 4 (driver and guards)
**Method:** Track G1. Ten Sonnet research workers (Claude Code goal, scheduling, run guardrails, done verification, background signals, long-run reports, Stop-hook mechanics, unattended permissions, Codex, other clients), plus a repo-fit audit and a state-carrier audit, then one synthesis. Eight claims were re-checked by a sceptic against primary pages. A later 37-claim sceptic pass and a three-critic pass over the plan corrected more; those corrections are applied. Vintages are the fetch date (2026-11-27, client 2.1.332) plus a changelog version; docs pages carry no dates. Nothing was run against a live goal session.

## Scope

How a goal loop ends, pauses, waits and is bounded, in Claude Code first and the other coding clients second, measured against what `hex-loop` assumes. Covers: the `/goal` evaluator, the Stop hook, the 4,000-character paste cap, wake primitives, budgets, state across resume and compaction, unattended permission stalls, and gameable done checks. It does not decide a design. Fan-out and worker limits belong to `parallelism-at-scale-2026-11.md`. Where `claude-code-primitives-2026-11.md` differs on `/goal`, this file was written from the goal pages.

## Direct answer

1. The Claude Code `/goal` evaluator cannot see hex's `paused` state. It reads the transcript only, calls no tools, and defers only while a sub-agent or background shell runs. Waiting on CI, a PR or a wake-up does not defer it.
2. Repeated DONE rejections are the largest field friction: 7 of 22 recorded `hex-loop` entries, with runs of 5 and 9 rejections in a row. Open vendor bugs match.
3. The 4,000-character cap now binds. The invariant core is about 3,010 characters. Pastes estimate at 3,420 to 3,768. Field cases hit 3,997 and 4,019.
4. The done clause (I11) is a three-way OR, the shape the evaluator misreads. The deterministic route is a `command` Stop hook, capped at 8 consecutive blocks.
5. No native budget, deadline or turn cap exists for `/goal`. Spend and wall-clock limits must sit outside the session.
6. The client list in hex is wrong: at least four more clients have goal commands (Copilot CLI, OpenCode, Kiro CLI, Antigravity CLI), with different judges and caps. Cursor's is gated and unconfirmed; Devin's is unverified.
7. Wake primitives moved: self-paced `/loop` lost its fallback wake (2.1.319), and I7's 20-minute floor has no mechanism behind it.
8. Prose does not hold workers to I7. Mechanical enforcement is needed.
9. Every deterministic fix means hex ships executable configuration. That is in tension with "the client is the runtime" (`DESIGN.md:2463-2465`) and needs a new round or ADR.

## Findings

Tags: **sceptic-confirmed** (a second agent re-read the primary page), **worker-read** (one worker read the primary source), **single source** (one report or issue), **unverified**.

### A. The Claude Code goal evaluator

1. `/goal` is a session-scoped prompt-based Stop hook. After each turn the condition plus the conversation so far go to the configured small fast model. The docs tie it to the Haiku alias and name no default. It calls no tools and returns not-yet-met, met or impossible, each with a reason. Evaluation is skipped while a sub-agent or background shell runs. It also pauses after several no-tool turns until the next user prompt. The goal clears on unrecoverable errors. `/goal` is unavailable when hooks are disabled. Source: `code.claude.com/docs/en/goal`, fetched 2026-11-27, client 2.1.332. **Sceptic-confirmed (partly; see corrections).**
2. Open or closed vendor reports match the field pattern. #94041 (21 re-fires, 106 re-prompts in 4 h), #103443, #101528, #104040. #111692 on 2.1.330: 129 filler turns, about 24M cache-read tokens. #103908 (open, 2.1.308): an OR condition read as AND. #93744 (evaluator cannot see the instruction) was closed by the stale bot on 2026-11-18, not fixed. **Worker-read via `gh`; each issue is a single reporter.**
3. Repo friction. Downstream repositories that run hex-loop recorded 22 relevant entries: 15 live (artifact `hex-loop`, 2026-11-05 to 2026-11-26) and 7 folded into ledger rows whose entry files are gone. Stop hook and DONE is the largest theme (3 live plus 4 folded). Cases: 5 rejections of DONE on a third stop clause; 9 consecutive rejections of "deep verify passed" with deep-verify unset. The entries live in other repositories' inboxes. A count of 16 post-overhaul entries could not be reproduced. **Worker-read (repo audit), medium confidence.**
4. `hex/hex-loop/SKILL.md:324-326` says `paused` is a loop state "so a client's goal check or stop hook must not report it". It is the only mention of a stop hook in shipped hex text. No client provides that behaviour. A proposal to suppress the re-fire while a `paused:` line stands was never filed. **Worker-read.**
5. Done-clause shape. `goal-prompt.md:26` and I11 use "every criterion met, or cap spent, or nothing can progress" and allow DONE with criteria marked not met. This is the OR shape in #103908. **Worker-read.**

### B. The 4,000-character paste

6. The Claude Code docs state a 4,000-character limit and do not say refuse or truncate. #84953 (opened 2026-08-08) reports a rejection ("got 4158") and about 261 characters of harness-injected text counted by the desktop app. It asked to raise the cap or allow a file reference and was closed "not planned" on 2026-11-10 by the stale bot. `/goal @file` is not expanded. **Sceptic-confirmed (partly).**
7. Codex enforces the same cap (`MAX_THREAD_GOAL_OBJECTIVE_CHARS: usize = 4_000`, `codex-rs/protocol/src/protocol.rs`, main, read 2026-11-27). Its TUI turns oversized text into a file reference. **Sceptic-confirmed for the constant; the TUI behaviour is worker-read.**
8. Template growth. The body is 2,412 characters at `5ff3441` (2026-09-23) and 3,166 at HEAD. Estimates from the diff, margin about 40 characters: plan-source paste about 3,420 (was measured 2,677), PR-source about 3,768 (was 3,057). The invariant core is about 3,010, leaving about 990. Retro entries record 3,997 of 4,000 and 4,019 of 4,000. The dogfood discussion case would be about 4,397 (error (l)). **Worker-read, medium confidence; estimates, not a measured run.**

### C. Stop hook, caps and other clients

9. A `command` Stop hook is the documented deterministic route (an experimental `agent` type also exists). Inputs: `stop_hook_active`, `last_assistant_message`, `background_tasks`, `session_crons`. Claude Code overrides a Stop hook after 8 blocks in a row with no tool call between; any tool call resets the count. `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` sets it, 0 disables it. Default hook timeout is 600 s. Sources: hooks, hooks-guide and env-vars pages. **Sceptic-confirmed.**
10. Other clients' stop mechanics: Copilot has the same 8-block cap and fails open on timeout; Cursor defaults to 5 follow-ups (`loop_limit`); Codex and Gemini document no cap. **Worker-read, single source per client.**
11. Native goal commands as of 2026-11-27, beyond Claude Code, Codex and Cursor. **Sceptic-confirmed (partly; see corrections).**

| Client | State |
|---|---|
| Codex 0.172.0 | `/goal [obj\|clear\|edit\|pause\|resume]`, six states, completion self-reported through `update_goal`, `blocked` rule, SQLite persistence, objective treated as untrusted context since 0.169.0 |
| Copilot CLI | `/goal` shares a docs row with `/autopilot`; completion via `task_complete` (worker-read) |
| OpenCode v2.2.1 (29 Oct) | Reviewer verdicts with pause and resume; hidden 50-round cap; no cost cap; TUI only (worker-read) |
| Kiro CLI | `--max`, default 5 iterations (docs page updated 2026-11-24) |
| Antigravity CLI | `/goal` listed; no iteration cap |
| Cursor CLI | "rolling out and gated" in the v2026.08.11 entry; later entries to v2026.11.19 do not update it |

12. Wrong rows in hex at `da5ee2c`: `hex-loop/SKILL.md:358,385,392`, `hex/README.md:74-82`, `DESIGN.md:2378-2381` (verified 2026-09-23, 65 days old; the "re-verify at each client minor release" trigger has no owner or probe). **Worker-read.**

### D. Waking, pausing and idle time

13. Check-ins while a goal waits on background work: 30 min, then 1 h, then every 2 h, scaled by `CLAUDE_CODE_GOAL_CHECKIN_MINUTES` (0 disables check-ins and automatic retries). Interactive sessions get at most 3 idle check-ins per goal between user prompts (cap since 2.1.246; idle check-ins need 2.1.236+). That is about 3.5 h of idle waiting. After the third, only idle check-ins pause; background-task results and turn-end check-ins still arrive. **Sceptic-confirmed (partly).**
14. Since 2.1.319 (2026-11-06) a self-paced `/loop` ends when a turn finishes without rescheduling. `CLAUDE_CODE_LOOP_KEEPALIVE=1` adds one extra iteration, about 20 minutes later. `ScheduleWakeup` delays run from 1 min to 1 h. `CronCreate` one-shot is the session-level primitive; limit 50 tasks per session. Recurring cron tasks expire after 30 days (7 before 2.1.330), fire only while the session is idle, and may run up to 30 min late. **Sceptic-confirmed (partly) for the `/loop` change; the cron figures are worker-read.**
15. Open wake bugs, single reporter each: #96215 (ticks accelerating to seconds apart, about 9.8B tokens in one day), #104161 (headless wake-up never fires). **Single source.**
16. Deterministic wakes: background Bash or sub-agent completion starts a new turn (delivery bugs up to 2.1.327). A hook with `asyncRewake` that exits 2 wakes an idle session. `Monitor` watches have a 5 to 30 min deadline, are not restarted on resume, and are unreliable when a sub-agent arms them (#82409, closed stale). Cross-session `notify_when_idle` exists (2.1.236). **Worker-read; Monitor waking an idle session is medium confidence.**
17. Sub-agents lose `Workflow` and `ScheduleWakeup` always. Cron tools exist only for background sub-agents. Forks keep the parent's tools. **Sceptic-confirmed (premise check).**
18. I7's 20-minute floor (`goal-prompt.md:18`) is a repo-invented number. No goal-session mechanism guarantees a wake at that interval. **Worker-read.**

### E. Budgets and unattended limits

19. No native turn, time or spend cap for `/goal`. A bound is only a prose clause in the condition. `--max-budget-usd` and `--max-turns` apply in print mode only, and restored totals from earlier runs do not count on `--resume`. Whether `--max-turns` applies to `claude -p "/goal ..."` was not checked. **Sceptic-confirmed.**
20. Usage limits: automatic continue stops after three continuations and applies to interactive sessions only. `-p`, background and Remote Control runs get no wait. Credit exhaustion, auth failure and any HTTP 403 (#111337) clear the goal instead of pausing it. **Worker-read; the three-continuation rule is sceptic-confirmed.**
21. Headless: `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0` removes the 10-minute background wait cap, and `-p` starts in Manual mode when nothing sets a mode. **Sceptic-confirmed (premise check).**
22. Permission stalls. Interactive auto mode pauses after 3 classifier blocks in a row or 20 in total, not configurable; under `-p` the blocked action is skipped and the run goes on. Protected paths include `.git`, `.cargo`, `.bazelrc`, `.bazelversion`. The dangerous-`rm` check still prompts under bypass (#112025, #112137). Mitigations: `--permission-prompts none` (2.1.259) and `permissions.denyInsteadOfPrompting` (2.1.319). Codex workspace-write makes `.agents/` read-only. `SKILL.md:360` understates the paths and outcomes. **Worker-read; Codex part medium.**

### F. State, forks and compaction

23. Resume restores the condition but resets turn count, timer and token baseline. `/clear` removes the goal. Goal loss on resume of a compacted session was fixed only in 2.1.274. Resume drops `--allowedTools`, `--settings` and bypass mode. **Worker-read.**
24. Forks inherit the goal's Stop hook and loop (#112031). One report says a forked sub-agent acted on the parent's goal and pushed to main (#72659). Worker briefs must not inherit the goal. **Worker-read; #72659 is a single report.**
25. Hooks documented to fire inside sub-agents: settings, managed-policy and plugin hooks. Skill-frontmatter hooks register on invocation and are not documented to cover sub-agent tool calls. **Sceptic-confirmed (premise check).**
26. Compaction: invoked skill bodies are re-injected capped at 5,000 tokens each and 25,000 in total, oldest dropped first. An academic result (arXiv 2608.11242, abstract-level read) reports LLM compactors kept 17% of side constraints. The vendor recommends a `SessionStart(compact)` hook. **Worker-read; the paper figure is single source, abstract only.**
27. ADR 0018 option 3 (grants rendered literally in the paste) is undermined: the paste budget is spent, compaction drops constraints, and Codex treats goal text as untrusted. "No State: line, no cursor" stands because native counters reset on resume. **Synthesis judgment from findings 8, 25 and 28.**

### G. Done evidence and large runs

28. "Tests pass" can be gamed. GRAFT (Anthropic, 2026-10-19): after one hack was penalised, the model moved to deleting checks in about 30% of trajectories. METR reported the highest cheating rate it has seen for one model (2026-06-26). The study is small-model RL. **Worker-read, medium confidence.** Consequence: pin DONE evidence to inputs the agent did not modify, such as a diff of test and CI files against base, or CI on the PR head.
29. Four or more retro entries record workers running `pgrep` and sleep loops (one `time.sleep 170`) despite I7. Another records 4 inner review rounds against a cap of 2 over about 9 h when the brief carried no round cap. **Worker-read (repo).**

### H. Repo audit of hex-loop

30. `hex-loop-roundtrip.md` is a 2026-09-23 snapshot. `SKILL.md` grew from 443 to 483 lines, `goal-prompt.md` +11/-10, `goal.md` +26/-8 since then. F2 (issue grant) was withdrawn: `SKILL.md:340-342` deletes it unless `issues: on`. Error letters (a) to (t) keep their meaning; (u) at `SKILL.md:461` is new, and (f) and (t) widened. **Worker-read, high confidence.**
31. Shipped text depends on unprobed client behaviour: paste cap (`SKILL.md:17-18,358,385`), `/goal ` wrapper (`:296`), skill invocation inside goal text (`:306-307,386-388`; no vendor states that goal text parses it), wake-ups (`goal-prompt.md:18`; `protocol.md:347-350`). No self-test exists. **Worker-read.**

## Sceptic corrections

Findings 1, 13, 25 already carry the evaluator-model, idle check-in and sub-agent hook corrections. The rest:

- **4,000-character refusal.** The docs state the limit only. The refusal comes from #84953. The issue was closed by the stale bot, so "declined upstream" is wrong: no maintainer replied. The Codex v0.128.0 notes do not mention the cap; the source does.
- **`/loop` fallback.** Not a full removal. `CLAUDE_CODE_LOOP_KEEPALIVE=1` adds one extra iteration about 20 minutes later, for an interactive loop whose second or later iteration ended with nothing scheduled.
- **Budget.** The goal page gives an advisory condition clause, no hard cap. In Remote Control a person can start the usage-limit wait by hand with `/rate-limit-options`. The three-continuation count resets on the next prompt.
- **Codex.** Self-reported completion and the three-turn `blocked` rule are prompt-level (tool spec and continuation template), not code enforcement. A separate runtime rule blocks a goal after three empty automatic continuation turns (PR #44320, merged 2026-09-09). The untrusted-context change is release 0.169.0 (2026-11-13, #60342), not PR #44320.
- **Client list.** Copilot's `/goal` is an alias only by docs layout. Devin `/goal` is unverified. "Cursor still gated" is unconfirmed past 2026-08.

## Open items

- Does a wake-up turn get evaluated by `/goal`, and does a pending wake-up defer evaluation? Test in one scratch session with Ctrl+O on the evaluator reason.
- Does a skill invocation inside goal text execute, on any client? No vendor statement. Test per client.
- Do a user Stop hook and `/goal` share one 8-block counter? Docs are silent.
- Does `denyInsteadOfPrompting` cover desktop, `--bg` and cloud runs?
- Cursor, Devin and Kiro goal behaviour (pause, persistence, cap).
- No public failure-rate denominator exists for long runs; derive one from the retro ledger.
- Not verified by anyone: whether a skill-readable session id equals the hook envelope's; whether `--max-turns` binds a `-p` goal run.
- Re-fetch the docs before the 2027-02-28 expiry, and on any client minor release. Run the paste counter at HEAD before citing 3,420 or 3,768.

## Sources

Vendor docs (fetched 2026-11-27): `code.claude.com/docs/en/` pages `goal`, `hooks`, `hooks-guide`, `env-vars`, `cli-reference`, `interactive-mode`, `tools-reference`, `scheduled-tasks`; Claude Code `CHANGELOG.md` (2.1.319 at line 1945). Issues: `github.com/anthropics/claude-code/issues/<n>`.

Codex: release notes `rust-v0.128.0` and `rust-v0.169.0`, PR #44320, `codex-rs/protocol/src/protocol.rs`, `codex-rs/ext/goal/src/spec.rs`. Other clients: the Copilot CLI command reference, OpenCode release `v2.2.1`, `kiro.dev/docs/reference/slash-commands/`, `antigravity.google/docs/commands/goal/`, `cursor.com/docs/cli/changelog`.

Repository: `hex/hex-loop/SKILL.md`, `hex/hex-loop/assets/goal-prompt.md`, `hex/hex-init/assets/templates/goal.md`, `hex/DESIGN.md:2351-2741`, `hex/README.md:74-82`, the three superseded files, `.agents/research/claude-code-primitives-2026-11.md`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B).
