# Research: context engineering and memory for agent suites

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** adr_0026 (instruction budgets and agent definitions), adr_0022 (runtime stance), adr_0014 (instruction diet; line 5 reads Proposed in commit da5ee2c, an uncommitted edit sets Accepted), plan_arcana_overhaul Phase 2 (`hex/DESIGN.md`, memory file), Phase 4 (`workers.md`, `protocol.md`, hook provisioning), Phase 5 (`hex-state.md`)
**Method:** 13 research workers on track C1, 8 sceptic checks of the key claims, 1 synthesis pass; the lead then applied the plan's "Premise check" and "Critic pass". Workers read vendor pages, changelogs, arXiv pages and issues on 2026-11-27, and the repo files first-hand. Most vendor pages are undated, so dates below are fetch dates or Claude Code versions. Nothing was run. Repo line and byte counts are from commit da5ee2c; the working tree has uncommitted edits.

## Scope

How a skill and agent suite should place, size and carry context: always-on files, skills, sub-agent briefs, returns, memory and compaction survival. Window 2026-07 to 2026-11, with older Anthropic posts where nothing newer exists. Claude Code first; other clients in brief. Routing is in `model-effort-routing-2026-11.md`; wording and evals are in `authoring-guidance-2026-11.md` and `evals-measurement-2026-11.md`.

## Direct answer

1. Context size is a quality and compaction problem, not a cost problem: no long-context premium on Claude 4.6 and later (Haiku 5.5 excepted); cache reads 0.05x on Opus 5.5 and Sonnet 5.5.
2. Anthropic now publishes numbers (A1 to A3). The suite misses its own: `.agents/memory/hex.md` is 943 lines and 64,253 bytes against "small by contract"; `hex/DESIGN.md` is 2,741 lines.
3. Compaction is deterministic (C1). "A skill body is condensed first" is wrong.
4. Prose re-anchoring ("re-anchor from these files") is the weakest layer. A `SessionStart` hook matching `compact` is the designed lever.
5. A custom non-fork sub-agent loads the whole CLAUDE.md hierarchy. `omitClaudeMd: true` (v2.1.271+) drops it, so a narrow worker needs a self-contained brief.
6. Large or irrelevant memory hurts; curated current-state memory helps a little. The evidence is from single-issue coding tasks; transfer to an orchestrator ledger is unmeasured.
7. Fan-out limits are wide (20 concurrent sub-agents, depth 3; workflows 16 by default). The hex cap of 8 is a hex choice.
8. The return side is the gap: about 1,000 to 2,000 tokens plus file references; `workers.md:43` rule 6 has no cap.

## Findings

Labels: **first-hand** (a worker read the primary page), **sceptic-confirmed** (a second agent re-read it), **single source**, **unverified**.

### A. Documented size targets and placement

- **A1. CLAUDE.md.** (The older claim "official guidance is qualitative only" is obsolete; quotes at `rule-context-budgets.md:61-65` no longer appear in best-practices.) "target under 200 lines per CLAUDE.md file"; a startup warning above that, plus a warning when files each under the limit "add up past a combined limit" (number not given; each CLAUDE.md, rules file and `@path` import counts). Source: code.claude.com/docs/en/memory and features-overview, 2026-11-27 (pages cite v2.1.234 to v2.1.332). Sceptic-confirmed.
- **A2. Skills.** SKILL.md "under 500 lines". Listing budget "scales at 1% of the model's context window"; description plus `when_to_use` "capped at 1,536 characters"; least-used skills lose descriptions first. Platform spec: description at most 1,024 characters. Sceptic-confirmed.
- **A3. Memory index.** "first 200 lines or 25KB of MEMORY.md, whichever comes first"; topic files are read on demand. Sceptic-confirmed.
- **A4. Placement.** CLAUDE.md holds what Claude "couldn't work out from the code itself"; skills hold reference material needed "sometimes"; "If a rule must hold every time, make it a hook rather than a prompt instruction." First-hand. No-merge, no-push and clean-tree rules are prose in this suite. Premise check: settings, managed-policy and plugin hooks are documented to fire inside sub-agents; skill-frontmatter hooks are not, so guards ship at settings level or in agent frontmatter.
- **A5. Other clients.** All converge on a short always-on file plus progressive skills. Hard caps are rare: Codex `project_doc_max_bytes` = 32768 (codex-rs/config/defaults.toml:9); Codex skill list 2% of the window; Cursor "Keep rules under 500 lines"; Copilot custom-agent prompt 30,000 characters; Gemini and opencode state no limit. Cursor "alwaysApply 2,000 tokens" and Copilot "about 1,000 lines" appear in no vendor doc. opencode nested AGENTS.md is "nearest-first and deduplicated". Gemini CLI was replaced by Antigravity CLI on 2026-06-18 for unpaid and Google One users; Antigravity unread. First-hand.

### B. Cost and caching

- **B1. Prices (USD/MTok: in / 5m write / 1h write / cache read / out).** Opus 5.5 4 / 5 / 8 / 0.20 / 20. Sonnet 5.5 2 / 2.50 / 4 / 0.10 / 10. Fable 5.2 8 / 10 / 16 / 0.20 / 40. Haiku 5.5 up to 100k prompt 0.10 / 0.125 / 0.20 / 0.01 / 0.50; above 100k 0.50 / 0.625 / 1 / 0.05 / 2.50. All have 1M context; batch is 50% off. Pricing page, release notes (newest entry 2026-11-23). Sceptic-confirmed.
- **B2.** No long-context premium for Claude 4.6 and later except Haiku 5.5. Sceptic-confirmed.
- **B3. Arithmetic: 34,000 tokens, one reader** (list prices, no output, no batch). Cold: Opus 5.5 $0.136, Sonnet 5.5 $0.068. Cached hit: $0.0068 and $0.0034. A 5-minute write costs $0.170 and $0.085, so one reader that caches pays more. On Opus 5.5 with N readers inside the TTL: 0.170 + (N-1) x 0.0068 against N x 0.136; N=10 gives $0.231 against $1.36.
- **B4. Cache scope.** Per machine and directory, so each git worktree pays its own cold read. Non-fork sub-agents, workflows, forks and compaction get a 5-minute TTL unless `CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL` is set (v2.1.242+). Workflow agents share a prefix only when model, effort, agent type, tools, schema and cwd match. First-hand.

### C. Compaction

- **C1. What survives** (context-window, skills, hooks pages; sceptic-confirmed). Re-injected from disk: project-root CLAUDE.md, unscoped rules, auto memory, the plan-mode plan; up to 5 recent files re-read. Skill bodies: 5,000 tokens each, 25,000 total, oldest dropped, "Truncation keeps the start of the file". Summarised away: `paths:` rules, nested CLAUDE.md, "Context that hooks added earlier". `SessionStart` hooks matching `compact` add their output. Task-list survival is not stated.
- **C2. Trigger and levers.** No fixed percent; about 967K on native-1M models, 200K on 4.6 models without `[1m]`. Levers: `/autocompact <n>` (minimum 100K, v2.1.288+), `autoCompactWindow`, `CLAUDE_CODE_AUTO_COMPACT_WINDOW` (highest precedence). Per-sub-agent `autoCompactWindow` frontmatter, at least 100000 as a plain integer ("200k" is read as 200 and ignored); v2.1.296, and it lowers the env value from v2.1.312. First-hand.
- **C3. Hooks.** `PreCompact` stdout (10,000 characters per hook) steers the summary. Blocking a recovery compaction makes the request fail, a hazard in unattended runs. From v2.1.323 (2026-11-12) these hooks receive `agent_id` and `agent_type` when a sub-agent compacts. First-hand.
- **C4. Open issues** (anthropics/claude-code, all open, read 2026-11-27). #89733 (2026-08-26) rules stop applying after compaction. #95745 (2026-09-20) CLAUDE.md ignored; a `SessionStart` hook was obeyed. #112529, #112525, #112522, #112520 (2026-11-26) protocol files not reloaded. #97665, #96619 (2026-09) sub-agent transcript fidelity. #91984 (2026-09-04) auto-compact never fires for agent-team teammates. User reports, mostly single-reporter; medium confidence. No report found of a worker losing its brief at compaction.
- **C5. Repo reading.** `hex/hex-state.md:25` is re-injected as an unscoped rule but depends on the model acting. The lead's synthesis said `hex/hex-execute/SKILL.md` is 38.5 KB; that is wrong. It is 12,684 bytes (about 3k tokens, inside the 5,000-token cap). Bodies likely over the cap (above roughly 20 KB): `hex-loop` 32.5 KB, `hex-review` 31.6, `hex-init` 30.7, `hex-architect` 28.1, `hex-discuss` 26.2, `hex-finalize` 24.9, `hex-retro` 23.0. Their tails are cut after compaction, so hard rules belong in the first 5,000 tokens. `hex/DESIGN.md:656` and ADR 0008 still say a skill body "is condensed first at compaction". The rule-over-skill choice holds, now because of the cap and truncation.

### D. Sub-agent isolation, inheritance and returns

- **D1. Inheritance.** A custom non-fork sub-agent starts with its system prompt, the delegation message, the CLAUDE.md hierarchy (user, project, local, rules, managed policy, AGENTS.md), a git-status snapshot, preloaded skills and a sibling roster. Not inherited: parent history, invoked skills, files read, main-session auto memory (forks inherit it). "If a rule must [reach a subagent]... restate it in the prompt". Built-in Explore, Plan and web-fetch skip CLAUDE.md. Sceptic-confirmed; caveats in the corrections table.
- **D2.** `omitClaudeMd: true` (v2.1.271+): "for subagents that take everything they need from the delegation prompt". grim validator support for the field is unchecked.
- **D3. Caps.** 20 concurrent sub-agents (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` raises it; ultracode exempt). No lifetime cap (the 200 cap was removed in v2.1.224). Depth 3 by default since v2.1.219 (`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`; 1 turns nesting off). Sceptic-confirmed. Single source: fork mode is the default, so the orchestrator cannot block on a sub-agent.
- **D4. Workflows.** "Intermediate results stay in script variables"; "up to 16" concurrent agents by default, fewer on fewer CPUs (1 to 256, v2.1.269+); runs pause for permission prompts; 4,096 items per `parallel()`; 1,000 agents per run; schema failure "after five attempts"; "No mid-run user input". Sceptic-confirmed. Sub-agents always lose the `Workflow` tool (Premise check).
- **D5. Brief.** Each sub-agent needs "an objective, an output format, guidance on the tools and sources to use" and task boundaries; vague briefs produced duplicate work (multi-agent-research-system). First-hand.
- **D6. Returns.** "a condensed, distilled summary of its work (often 1,000-2,000 tokens)" (effective-context-engineering, 2025-09-29); research sub-agents "pass lightweight references back to the coordinator". Claude Code docs warn many detailed returns "can consume significant context" and state no cap. Sources predate the window. `hex/hex-core/references/workers.md:43` rule 6 ("Return a structured result") has no size cap; worker output contracts were not checked.
- **D7. Width.** In the 16-agent C-compiler run (building-c-compiler, 2026-02-05) "Every agent would hit the same bug, fix that bug, and then overwrite each other's changes"; width helped only after the work was partitioned. Nothing measured exists for fan-out above 20 or for withholding parent rules.

### E. Memory

- **E1. Native memory** (docs read 2026-11-27). Claude Code: MEMORY.md index plus topic files, machine-local, shared across worktrees, a `modified` stamp, no expiry; per-agent `memory: user|project|local` (project scope can be committed). Codex: off by default, background-generated, per machine; a memory unused for 30 days (`memories.max_unused_days`) becomes ineligible for consolidation; docs say keep required guidance in AGENTS.md. Copilot: server-side, shared with collaborators, 90-day default expiry, citations checked before use. Gemini CLI: Markdown files plus an experimental review-gated inbox (page dated 2026-05-13). Cursor and Windsurf memories unverified. First-hand.
- **E2. Coverage of the repo design.** Native mechanisms cover index plus on-demand files, keep-small enforcement, an age signal, per-agent memory, expiry and citation checks. None covers a committed team-shared file, consented user preferences, the self-healing pointer cache with verify-on-consumption (`hex/hex-core/references/memory.md:398-405`) or cross-repo federation. `hex.md` is read by skills, not the native loader, so the 200-line cap does not truncate it.
- **E3. Volume harms.** VibeMemBench (arXiv 2609.23570, 2026-09-20; 111 targets, 3,634 trajectories): 11 of 12 retrieval-memory solver-system pairs at or below the memory-off baseline (deltas -0.2 to -5.5 points). Injected frozen, verified experience added +0.0 to +4.5 points; all five intervals cross zero; targets were selected because history helped. Injected records averaged 65 lines (max 414). Sceptic-confirmed; single preprint.
- **E6. Per-writer state.** Anthropic (components-of-agent-memory, 2026-11-06): one page per writer kept 57 of 57 facts, one shared table 41 of 57. Read through a summariser; single source; medium confidence.
- **E7. Repo anchor.** `.agents/memory/hex.md` at commit da5ee2c: 943 lines, 64,253 bytes, 8,168 words, Memory section from line 39 to the end; 4.7x the lines and about 2.6x the bytes of the native index cap. `memory.md:182-185` says skills read the whole file; `memory.md:266-268` says keep it small; no size check found. First-hand.

### F. Instruction load and duplicates

- **F1.** User-level `~/.claude/rules` load before project `.claude/rules`; "Neither set overrides the other". Sceptic-confirmed.
- **F2.** The user-scope `hex-state.md` lacks the hex-project gate the repo copies carry (the Premise check counts three missing items). A session in this repo loads both. Resync commit d5d3636 covers only the project copy. First-hand by diff.

### G. Instruction adherence

- **G1. arXiv 2607.19257** (2026-07-21). Perfect-response rate (all N rules satisfied). Sonnet 5 pooled 0.938 / 0.750 / 0.238 / 0.000 at N = 10 / 20 / 40 / 80; Haiku 0.850 / 0.594 / 0.119 / 0.000. Synthetic mechanical rules.
- **G2. arXiv 2608.02639** (2026-07-31). Follow rate k=1 to k=20: Sonnet 4.6 .964 to .604; GPT-5-mini .964 to .200; Gemini 2.5 Flash .959 to .433. Format and length constraints fail first; lexical ones survive. The "triggering versus execution error" framing appears in neither paper. No Claude 5.x data.
- **G3. Vendor guidance** (qualitative, undated). Fable 5: skills for prior models "are often too prescriptive ... and can degrade output quality". Fable 5.2: "never" is absolute, so give scope and reason. Opus 5: remove carried-over verification instructions. Sonnet 5: literal instruction following; positive examples beat negative ones. Opus 4.5 and 4.6 overtrigger on "CRITICAL: You MUST"; soften. "Only report high-severity" lowers recall: find everything, filter in a separate step. No independent measurement of negation or emphasis on Claude 4.5+ was found.

### H. Load maps

- **H1.** ADR 0014 measured `protocol.md` at 123,031 bytes, found no imperative Read of it, and concluded the file is the unit of reading. After execution, `hex.md:93-108` records plan 70.5% and review 72.0% of mode bytes against targets, with execute at 94.0% an explicit non-goal. The first load map (C-971) was false and was corrected; the corrected map at `protocol.md:19-47` stands. No external study of prose load-map adherence exists. First-hand.

## Sceptic corrections

| Claim as first stated | What is true | Source |
|---|---|---|
| Identical user and project rule copies are both loaded, with no dedupe. | Docs say only "Neither set overrides the other; ... Claude may follow either one". They are silent on identical copies; "both loaded" is inference plus a session observation. | memory page |
| Every sub-agent loads all CLAUDE.md levels. | Custom ones do; built-in Explore, Plan, web-fetch skip them. `omitClaudeMd` leaves managed policy loaded (none for sub-agents defined in managed settings). Subdirectory CLAUDE.md and path-scoped rules still load when the sub-agent touches those files. Ignored when the agent is the main session. Fork case unverified. | sub-agents page |
| VibeMemBench shows volume drives the harm. | A strip ablation points at raw transcript volume, but the paper's case analysis says anchoring to the target, not length, predicts the outcome. Harm depends on solver headroom. | arXiv 2609.23570 sec. 4.3, 4.4 |
| "Compliance goes to zero by 80 instructions." | 2607.19257 measures perfect-response rate; each rule may still be followed about 95% of the time. | arXiv 2607.19257 |
| "96% to 20% under stacking." | Only GPT-5-mini falls to 20%; Sonnet 4.6 falls to about 60%. | arXiv 2608.02639 Table 4 |
| Cache read is 0.10x; break-even after one hit. | Write 1.25x (5m) and 2x (1h) hold. Read is 0.05x on Opus 5.5 and Sonnet 5.5, 0.025x on Fable 5.1 and 5.2, 0.10x on Haiku 5.5. The 1h tier breaks even after two reads. | pricing page |

## Open items

- Value of the instruction-file "combined limit": run `/status` or `/context` with oversized rules.
- Whether `claudeMdExcludes` and `CLAUDE_CODE_DISABLE_CLAUDE_MDS` reach user rules and sub-agents; whether nested CLAUDE.md and `paths:` rules load inside sub-agents: test in a scratch project.
- Docs silent on: Agent-tool output schemas outside workflows; task-list survival across compaction; a sub-agent's task message at its own compaction.
- No source for "workers died at auto-compaction": collect local transcripts with `compact_boundary` markers.
- No measurement for fan-out above 20, withholding parent rules, negation or emphasis on Claude 5.x, stale memory versus success, or an append-only ledger against a curated brief. A local eval is the only route.
- E6 numbers came through a summariser: re-read the raw page.
- Unverified: Cursor and Windsurf memory, Codex injected-memory size, Copilot Memory GA status, Antigravity CLI behaviour, whether other hex rules carry `paths:` frontmatter. Re-check undated vendor pages before this file expires.

## Sources

Claude Code docs, fetched 2026-11-27, under https://code.claude.com/docs/en/ : memory, context-window, skills, hooks, sub-agents, env-vars, model-config, prompt-caching, workflows, agent-teams, best-practices, features-overview; plus the anthropics/claude-code CHANGELOG. Claude platform: pricing, release-notes, agent-skills best-practices, per-model prompting pages. Anthropic posts: effective-context-engineering-for-ai-agents, multi-agent-research-system, building-c-compiler, components-of-agent-memory. Other vendors: learn.chatgpt.com (agents-md, build-skills, memories), geminicli.com, cursor.com/docs/context/rules, docs.github.com Copilot memory, opencode.ai/docs/rules, agents.md, cognition.com/blog/dont-build-multi-agents. Papers (arxiv.org/abs/): 2609.23570, 2602.11988, 2610.17616, 2607.19257, 2608.02639. Issues: anthropics/claude-code as listed in C4 and #37446.

Repo: `.agents/research/rule-context-budgets.md`, `.agents/research/discuss-mode-mechanics.md`, `.agents/memory/hex.md`, `.agents/adrs/adr_0014_instruction_diet.md`, `hex/DESIGN.md:656`, `hex/hex-state.md:25`, `hex/hex-core/references/{memory,workers,protocol}.md`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B).
