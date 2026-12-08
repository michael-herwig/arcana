# Research: supervising many agent sessions (handoffs, state, attention)

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-ux-sota.md`, `discuss-ux-community.md`, `discuss-ux-adjacent.md` (in part: report formats, decision queues, supervisor surface; the rest goes to `discussion-elicitation-2026-11.md`)
**Feeds:** plan_arcana_overhaul (handoff template, state vocabulary, unattended-profile and fan-out-cap work); adr_0009 (finalize), adr_0013 (runtime contracts), adr_0018 (goal loop), adr_0004 (federation lock); `hex/DESIGN.md` Amendment 3
**Method:** 11 research workers (8 web and vendor-doc, 2 repo audits, 1 coordination), one synthesis and 8 sceptic checks of its key claims, all on 2026-11-27. Repo facts read first-hand at commit da5ee2c; line numbers refer to that commit, and the working tree has since changed `.agents/memory/hex.md`. Vendor pages carry no dates; dates below are inferred from Claude Code v2.1.332 (2026-11-25) and GitHub release timestamps. The web-search budget ran out early, so coverage is by direct fetch, not systematic search.

## Scope

How one owner supervises many concurrent agent sessions: where the decision sits in a report, what state a supervisor can trust, which first-party surfaces exist, what limits apply to fan-out and unattended runs, and what is known about human load. External facts cover 2026-07 to 2026-11; older sources are labelled. Unattended-profile security is in `security-2026-11.md`; goal loops are in `goal-loops-2026-11.md`.

## Direct answer

1. Do not build a supervision UI. Claude Code, Codex, Devin and Antigravity all ship a state-first fleet view. hex should emit a fixed state token and a one-line ask, and let those surfaces show it.
2. Every hex handoff except discuss's buries the owner's decision: it sits at line 9 to line 18 of 14 to 30 lines, or on the last line. Discuss's 7-line block is the model. Put "state plus Needs you: N" first, use one deferred heading with an explicit `(none)`.
3. hex's state cannot feed a roll-up today. 5 of 16 plans are non-terminal and 82 to 131 days stale, and `hex.md` carries two contradictory "Active plan" entries. Derive state from plan files plus git, or have skills write a structured status record.
4. Fan-out is bounded by the harness default of 20 concurrent subagents and by a shared subscription quota that scales linearly, not by spawn depth. hex's cap of 8 (`protocol.md:317`) is below the harness limit, so a 2-4x raise needs a quota guard.
5. Unattended `claude -p` cannot ask. Gates must be decided up front or written to a decision-queue file. A peer message is never consent.
6. Auto mode pushes without a prompt. hex-finalize's "never merges" and single approval are prose only until a deny/ask snippet or PreToolUse hook ships.
7. Human attention is the binding resource, but no controlled study ties net output to the number of concurrent sessions. Keep gates few, batched, with a recommended option and checkable evidence.

## Findings

### A. hex handoffs and state (repo, read first-hand at da5ee2c, 2026-11-27)

- **Decision position.** Plan and architect handoffs are 23 lines with the deferred list at line 18 and `Next` last (`hex/hex-plan/SKILL.md:333-357`, `hex/hex-architect/SKILL.md:475-499`). Execute is 17 lines, deferred at line 12 (`hex/hex-execute/SKILL.md:198-216`). Review prints a full report whose `Deferred Findings` is the last of about 11 sections, then a 30-line handoff with the verdict at lines 9-10 (`hex/hex-review/SKILL.md:401-413, 528-559`). Finalize is 14 lines, the merge is line 14 of 14, and the block has no deferred field (`hex/hex-finalize/references/rendering.md:179-194`). Loop's DONE block has no template (`hex/hex-loop/assets/goal-prompt.md:22,26`). Retro's final message has no template; its `## Deferred` is at line 142 of 173 in the only report (`.agents/retro/reports/2026-09-23.md`). Discuss: 7 lines, State / Written / Next (`hex/hex-discuss/SKILL.md:346-354`). These are template sizes; no filled instances exist.
- **Vocabulary drift.** Plan, architect and execute say "Deferred findings (need human judgment)"; review says "Deferred Findings (human judgment required)". Only review defines `(none)` for empty (`hex-review/SKILL.md:542-544`). `protocol.md:448-457` names the handoff block but no fields.
- **Contract drift.** `protocol.md:459-464` requires a last-line `Retro inbox: <N> entries` nudge at 5 or more entries; no template carries it. `protocol.md:466-476` requires a six-figure timing rollup; the execute template has none (`hex-execute/SKILL.md:198-216`). Execute prints `Next: /hex-finalize` unconditionally (`:185-187, 203, 214`) even when the gate reads "red after 2 fix passes". Whether live sessions emit either was not observable.
- **Plan state.** 16 plans; 5 are non-terminal and all stale: adr_0003 (128 d), adr_0004 (129 d), adr_0005 (128 d), scheduling_recursion (131 d), adr_0014 (82 d, `executing`, "WP 7 blocked"). None has a live branch or worktree. The four July plans were committed with the code they plan (a4aaa34) and look landed by another route (medium confidence). Whether adr_0014 WP 7 is done or superseded by adr_0020 is undecided.
- **Memory pointer.** `.agents/memory/hex.md:81` ("Active plan", adr_0014) and `:665` ("Active plan", adr_0003) contradict each other and six "no active plan" lines. The contract is singular (`memory.md:191`). A bare `/hex-execute` resolves the pointer (`hex-execute/SKILL.md:35,57`). The only clear is a review run reaching a terminal state (`protocol.md:483-488`); plans landed via finalize never trigger it. Staleness rules cover Pointers only (`memory.md:394-412`).
- **Discussions and refs.** 9 discussions: 1 `active` (`nox-hex-init-state-split.md`, 55 days since update, inert by design under `hex/hex-state.md:13-15`), 1 parked, 7 handed-off with free-text state. No `backup/*` refs exist. `hex-state.md:17-18` names `backup/<branch>-pre-finalize`; plans record `backup/hex/<slug>-<sha>` (`plan_adr_0009_finalize_phase.md:20`). The real ref name in `finalize.md` was not checked.
- **Roll-up inputs** are free prose, not a schema. A parser plus a git freshness check is cheaper than a structured record but cannot detect "landed by another route".

### B. First-party Claude Code surfaces (docs read first-hand by workers; sceptic-checked where noted)

- **Agent view** (`claude agents`, `claude --bg`, `/bg`): research preview since v2.1.139 (release 2026-05-11), still changing at v2.1.332. Rows show a one-line summary, age and PR badge; a blocked row shows its question; `claude agents --json` exposes `state` (working, blocked, done, failed, stopped) and `waitingFor`. No per-session cost, branch or model on the row (open requests #109497, #105315). Sessions run under a background supervisor in worktrees under `.claude/worktrees/`; an idle process stops after about 1 hour unless pinned. Sceptic-confirmed.
- **Notification hooks** offer `permission_prompt` (after about 6 s), `idle_prompt` (about 60 s), `elicitation_dialog`, `agent_needs_input`, `agent_completed` (hook type added v2.1.198). The docs pages disagree on whether the last two fire only while agent view is open. Notification hook exit codes are ignored.
- **Status line** stdin JSON carries `rate_limits.five_hour` and `.seven_day` (`used_percentage`, `resets_at`; account-wide), `cost.total_cost_usd`, `worktree.*`, PR `review_state`. It has no "waiting for input" field, and percentages are whole numbers only (#101232).
- **Cross-session messaging** (v2.1.224, 2026-08-07; native Windows v2.1.234): `ListAgents` and `SendMessage` over a per-session Unix socket, plain text, no Anthropic servers, no durable mailbox. At most 50 queued and 100 held messages; held messages expire after 5 minutes by default. See Corrections for the consent rules.
- **Remote Control** server mode: up to 32 sessions (`--capacity`, default 32); answers permission prompts and `AskUserQuestion` from phone; other forwarded dialogs expire after 5 minutes. Needs a claude.ai subscription; server mode exits after about 10 minutes offline. Push payload and delivery guarantee are undocumented; a model-callable `PushNotification` tool exists.
- **Projects** (public beta, Pro/Max/Ultra only): coordinator conversation, cloud threads, "Waiting on you" pane, Pause-all, 500 new threads per day. **Approvals** and **PR Steward**: Team/Enterprise only, so the two sets exclude each other on one plan tier. **Scheduled tasks** (research preview): "Succeeded" means only that the session ended; 100 runs per hour per account. **Artifacts**: republish to one URL, off under `-p`.
- **Agent teams**: experimental, off by default. Shared task list with file-locked claims, JSON mailbox; no locking of source files (give each teammate its own files), no resume of in-process teammates, no nesting, fixed lead; docs advise 3-5 teammates. `CLAUDE_CODE_TASK_LIST_ID` shares one task list across sessions. Unfit for hex's orchestrator-of-coordinators shape.
- **Background-session side effects**: since v2.1.198 a background session in a worktree commits, pushes and opens a draft PR on finish. This collides with finalize's PR step if pipelines run as `--bg` sessions. Single reports: `--bg` sessions get the daemon's environment, not the shell's (#111889); `--bg` rewrote `settings.json` permissions (#103043).

### C. Fan-out and quota

- Concurrent-subagent default 20 (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`, v2.1.217); nested depth default 3 (v2.1.219, `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`). Depth went from 5 to off to 3 in five weeks (2026-06-17 to 2026-07-24). Sceptic-confirmed, with corrections below.
- "running ten agents in parallel uses quota roughly ten times as fast as running one" (`agent-view.md`, Limitations). Sceptic-confirmed. No session-count cap found; absence not verified docs-wide.
- One public report, anthropics/claude-code#110418 (2026-11-16, open): a concurrent builder and reviewer pipeline used about 67% of a top-plan weekly allowance overnight. Single source, medium confidence.
- Implication for hex: the owner's 2-4x ask means 16-32 workers. That is above `protocol.md:317` (cap 8; `hex.md` can only lower it, `:326`) and, at the upper end, above the harness 20. DESIGN.md Amendment 3 (`DESIGN.md:1845`, a blocked agent holds no slot) is a hex rule; whether the harness counts a waiting nested parent is undocumented.

### D. Other vendors and open-source tools (checked 2026-11-27)

- **State vocabulary is converging.** Codex: Running / Needs input / Ready / Blocked, with push, email, SMS and OSC777 (0.168.0-0.172.0, 2026-11-13 to 11-24). Devin: Working / Ready / Blocked / Inactive plus a "blocked because" card (2026-10-26), per-type inbox toggles (2026-10-09), batched approval cards (2026-11-12). Antigravity v2.28.0 (2026-10-27): "waiting on your answer" icon; v2.34.0 (2026-11-20): no banner when you already view the conversation. The PR or diff is the universal handoff unit. No vendor documents a numeric concurrency cap for paid tiers or a summary length.
- **Vendor churn.** Jules winds down 2026-12-31. Copilot's docs show an agents panel; "mission control" and "agent HQ" were not found in current docs.
- **Multiplexers.** Active (release in last 6 months): Paradev (16.8k stars, desktop v2.0.12, 2026-11-25), cmux, ccmanager, agent-of-empires, workmux, worktrunk. Abandoned: uzi (2025-06), Crystal (deprecated 2026-02). claude-squad is slowing (last release 2026-08-20); dmux has no commits since 2026-08-27. Attention indicators are the differentiator.
- **Queues and notifiers.** Vibe Kanban (28.8k stars) announced shutdown 2026-04-10; Task Master's last release is 2026-03-31. Users report missed "needs attention" pushes and subagent floods; pushes are tap-to-open text with no Allow/Deny (slopus/happy#1383, #1908). No tool shows workflow-level state (plan step, gate, PR) across sessions (researcher's inference, low confidence).
- **Scraping for state is fragile**: agent-of-empires#5990 (usage limit read as "prompt complete"); ccmanager#227.
- **Worktree build cost** (medium confidence). Bazel: ~300 GB of outputs with every agent worktree rebuilding; a maintainer says a disk cache on a reflink-capable filesystem shares outputs (bazelbuild/bazel#31836, 2026-10-18). Cargo: a 3-agent session filled a 246 GB home directory with `target/` dirs; a shared `CARGO_TARGET_DIR` can run another worktree's stale test binary. Only worktrunk addresses build output (`wt step copy-ignored`, reflink on APFS, btrfs, XFS, ReFS; ext4 and NTFS copy in full). No surveyed multiplexer is Bazel- or Cargo-aware.

### E. Human attention and report formats

- **Interrupt only for decisions.** Google SRE book: "Every page should be actionable"; paging a human is "a quite expensive use of an employee's time"; use a dashboard for subcritical problems. Strong support.
- **Approval fatigue.** Users accept 93% of manual permission prompts; auto-mode classifier false-negative rate 17% on real overeager actions (n=52), 0.4% false positive on n=10,000. Anthropic engineering, 2026-03-25 (before the window). Sceptic-confirmed.
- **Why Claude Code stops** (Anthropic telemetry, 2026-02-18, summary read): 35% present a choice between approaches, 21% gather diagnostics, 13% clarify requests.
- **Explanations do not by themselves help.** Bansal et al. (CHI 2021) and Bucinca et al. (2021): explanations raise acceptance regardless of correctness. Vasconcelos et al. (CSCW 2023, N=731): overreliance falls when checking gets cheaper. Abstracts read only. Evidence lines should be counts, test results and diff size, not reasoning prose.
- **BLUF has no controlled test.** Nielsen (1997-09-30): 79% of web users scan; half the word count improved measured usability by 58%. BLUF itself rests on expert opinion. The owner's decision-first rule is a judgement call; the interrupt-only part has strong support.
- **Load evidence.** METR (2026-02-24): its time measurement is "unreliable" for users running agents concurrently. Anthropic internal (2026-10-16): about 80% of interactive-session wall clock is spent waiting for human input; meta-work rose from 10% to 22% of sessions (fall 2025 to spring 2026). Faros (vendor, correlational, 22,000 developers): median time in review +441.5%; PRs merged with no review 76.3% (newer post, low confidence). AIDev reviewer study (arXiv 2606.22721, 2026-06-21, abstract only): approvals 30.1% to 36.8%, inline comments -22%. Automation-bias RCT (Anthropic, 2026-10-27, 50 analysts): matched the agent's lean 86% of the time. DORA 2025: AI adoption still negatively associated with delivery stability (2025-09-24, outside window). No controlled study ties throughput, defects or review quality to the number of concurrent sessions per person.
- **Agent-side concurrency.** Unconstrained parallel agents passed 23.3% of feature pairs; admission control raised that to 50.0% but serialised 96.7% of executions (arXiv 2608.00947, 2026-08-02, abstract, small models). Medium confidence; supports contract-first decomposition.

### F. Coordination primitives

- `git update-ref <ref> <new> <zero-oid>` is a create-only compare-and-swap that could serve as a claim. No shipping tool uses git-ref claims (limited search; the CAS use is inference).
- MCP Agent Mail uses advisory glob leases with TTL; agents can override. hex's federation lead lock has no TTL or owner check (`memory.md:126-135`). Medium confidence.
- git worktree refuses a second checkout of a branch unless `--force`; refs are shared, only HEAD and index are per worktree (git 2.56.0 docs).

## Sceptic corrections

- **Peer messages (partly right).** The docs never say "best-effort"; "no read or reply guarantee" is an inference. True: a message "never counts as your consent" and cannot answer a permission prompt. A bypass-mode receiver holds each message unless the sender also identifies as bypassing; held messages drop after `dialogExpiry` (5 minutes by default; `never` keeps them). An unattended `-p` worker should start with `crossSessionInbound: accept` (documented route, not the only one); a prompting one already receives from non-bypass senders. Bare-mode sessions cannot receive.
- **Subagent cap (partly right).** Since 2.1.217 the cap is 20 concurrent; `ultracode` sessions are exempt; `/subtask` forks and resumes can exceed it. A spawning subagent waits for nested children in interactive sessions, but only for foreground ones in `claude -p` and the SDK; 2.1.329 puts a background subagent and what it waits for under one 10-minute wait. The older `suborchestration-telemetry-precedent.md` "parent never blocks" holds only for top-level subagents.
- **Headless (partly right).** `--permission-prompts none` (v2.1.259+) removes `AskUserQuestion`; `--permission-mode dontAsk` denies it (not removes). The March 2026 auto-mode post said headless runs terminate after repeated denials; the current docs say the run continues. `claude -p` starts in Manual mode when nothing sets a mode (v2.1.302+).
- **80% wait figure (partly right).** Neither it nor the 10% to 22% meta-work figure is specific to Claude Code, and meta-work is broader than agent management. Read via summary, not full text.
- **Auto mode pushes (confirmed, nuance).** PRs open without a prompt only when the task asks for one. Force-push, secret-leaking pushes and cross-repo PRs are blocked; deploy-named branches go to the classifier.
- **Agent-view group names (unreconciled).** One doc section lists Pinned, Ready for review, Needs input, Working, Completed; another, and the lead's ledger, list Working, Needs input, Idle, Completed, Failed. `--json` `state` values read as working, blocked, done, failed, stopped. Do not encode group names; encode the `--json` state only after a probe.
- **Older research files.** `discuss-ux-sota.md` is partly stale: spec-kit now gates implement on unchecked checklist items; Kiro's feature-spec page no longer describes its approval gate; Devin's megaplan page returns 404; the Cursor 4-question cap is unverified. `discuss-ux-community.md`: sentiment valid, all sources predate the window, the Nielsen "negotiated exchange" paraphrase is overstated. `discuss-ux-adjacent.md`: the Horvitz core is valid; hermes-agent#35298 is closed; the 49.7% / 680k-user and Iqbal and Bailey claims are unverified; it covers turn timing, not report formats. `suborchestration-telemetry-precedent.md`: applies `PIPE_BUF` (a pipe rule) to regular-file appends; OTel GenAI moved to `semantic-conventions-genai` (v0.1.0 on 2026-11-21, still Development) with renames (`cache_creation` to `cache_write`, `invoke_workflow` merged into `invoke_agent`, `gen_ai.agent.id` dropped).

## Open items

- Does a waiting nested spawner hold one of the 20 slots? Probe run.
- Full `claude agents --json` schema; whether Stop hooks fire in `--bg` sessions; whether `agent_needs_input` fires with agent view closed. Read-only command and hook probe.
- Push payload and delivery guarantee: undocumented. No cap on background or cloud session count found.
- The owner's plan tier decides between Approvals/PR Steward (Team/Enterprise) and Projects (Pro/Max/Ultra).
- Span-of-control studies (for example Cummings 2008): paywalled, not read. Throughput or defects per concurrent session are unmeasured; track interrupt precision and rework in the retro ledger.
- adr_0014 WP 7: done or superseded by adr_0020? Needs an owner call. The other nine projects' `hex.md` and plan state were not audited.
- Not read: whether finalize's PR ledger carries review-deferred findings; whether `hex-core/references/loop.md` and tier overlays other than `tier-high.md` follow the handoff shape.
- Decisions touched: `protocol.md:317` cap and Amendment 3; adr_0013 telemetry premises; adr_0020 (supported by the disjointness evidence); adr_0009 pre-push gate; adr_0018 DONE block and `-p` asks; adr_0004 lock TTL.
- Preview features change weekly. Re-check the changelog before encoding any number.

## Sources

Repo (commit da5ee2c): the files cited inline, the five non-terminal plans under `.agents/plans/`, `.agents/retro/reports/2026-09-23.md`, and the four older research files named above.

Claude Code docs (undated, read 2026-11-27), under https://code.claude.com/docs/en/: agent-view.md, cross-session-messaging.md, hooks.md, hooks-guide.md, statusline, sub-agents, agent-teams.md, headless, permission-modes, auto-mode-config, remote-control.md, claude-projects.md, routines.md. Changelog: https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md. Issues: anthropics/claude-code #110418, #111889, #103043, #109497, #105315, #101232.

Anthropic: https://www.anthropic.com/engineering/claude-code-auto-mode; https://www.anthropic.com/research/measuring-agent-autonomy; https://www.anthropic.com/research/employment-at-anthropic; https://www.anthropic.com/research/agents-judgment-calls.

Vendors and OSS: https://learn.chatgpt.com/docs/changelog; https://docs.devin.ai/release-notes/overview; https://antigravity.google/docs/changelog/; https://worktrunk.dev/step/; https://github.com/bazelbuild/bazel/issues/31836; https://github.com/open-telemetry/semantic-conventions-genai/releases/tag/v0.1.0.

Human factors: https://sre.google/sre-book/monitoring-distributed-systems/; arXiv 2006.14779, 2102.09692, 2212.06823, 2606.22721, 2608.00947; https://www.nngroup.com/articles/how-users-read-on-the-web/; https://metr.org/blog/2026-02-24-uplift-update/; https://www.faros.ai/blog/ai-speed-trap-takeaways.
