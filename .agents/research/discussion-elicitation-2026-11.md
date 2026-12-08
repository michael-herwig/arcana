# Research: discussion and requirement elicitation with agents: consent and hardening of tentative remarks

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-skills-field.md`, `discuss-grill-mechanics.md`, `discuss-mode-mechanics.md` (each in part; section "Verdicts on superseded files"). The three `discuss-ux-*` files go to `supervision-2026-11.md`.
**Feeds:** adr_0008 (amendment: typed consent, per-item status, guard-backed lock; C-703, C-707, C-710, C-714, C-730), adr_0018 (hex-loop consumer rule, goal-prompt I2 and I4), adr_0022 (guards), adr_0026 (instruction budgets), plan_arcana_overhaul Phase 4 (guards) and Phase 5 (hex-discuss rewrite)
**Method:** Track D1 of the 2026-11-27 research round. 12 research workers (10 external, 2 repo-only), one synthesis agent, 8 sceptic checks of its key claims (2 confirmed, 6 partly), then a lead premise pass. Workers hit web-search and GitHub API limits and read primary pages directly. arXiv figures come from abstracts or HTML tables read through a summarising fetch.

Tags: **first-hand** (re-read in the repo), **worker-read**, **sceptic-confirmed**, **single source**, **unverified**.

## Scope

How agents elicit requirements, record answers and hand them on, with emphasis on consent: when does a tentative user remark become a decision, a requirement or a mandate. Covers hex-discuss and its consumers, plan and question tools in Claude Code and other clients, enforcement of "discuss, do not edit", spec and skill frameworks, benchmarks on asking, write-up escalation and tentativeness marking. Out of scope: goal loops (`goal-loops-2026-11.md`), supervision UX (`supervision-2026-11.md`).

## Direct answer

1. Tentative remarks harden in hex: no per-item status or origin, one `Ratified:` line for the file, and hex-loop turns each Requirements bullet into an unattended `/hex-plan` run (A1, A3, A4).
2. Consent by absence is real in Claude Code. Ratification must accept only a typed human message (B1).
3. The field has item-level consent (OpenSpec, BMad) and records guesses as guesses. That these are lock-in guards is the synthesis's reading. No study shows tentativeness tagging helps: a hypothesis (D1).
4. Agent write-ups strengthen claims (PASB: 38.8%). Prevent it at write time (C1).
5. A mechanical lock is feasible now. C-730's reasons 1 and 3 no longer hold; reason 2 (Claude-only reach) does (F1, F2).
6. Ask fewer, better questions: a detector step and a total budget beat "always ask". hex-discuss has 57 "never" and loads about 13.7k words; the Fable 5.2 guide says the model reads "never" as absolute (A5, E1, E5).
7. AskUserQuestion is absent in subagents: every run needs a no-human path (B4).
8. The template lacks Non-goals, Assumptions and Success criteria (D4).

## Findings

### A. Hardening inside hex

- **A1. No per-item status; one consent event.** `discussion.md:49-55`: Requirements "Provisional prose only", Decisions "Working positions taken with the user"; no status, date or origin. `SKILL.md:270-273`: one `Ratified:` line, optional `Confidence:` header (provenance only). `SKILL.md:261-264`: "Answering a clarifying question is never consent", but the gate does not require the yes to be a typed human message. Word counts "tentative" 0, "unconfirmed" 0, "provisional" 1. **first-hand**.
- **A2.** The only per-item device is the optional `[NEEDS CLARIFICATION]` plus `Recommended:` pair in Open questions (`SKILL.md:229-235`, "may carry"). "Captured requirement" is undefined (`SKILL.md:201-204`): the skill alone decides a remark is a requirement, with no read-back before the drain. **worker-read**.
- **A3. Consumers read Decisions at different strength.** hex-loop `SKILL.md:313`: one `/hex-plan` run per Requirements bullet, under goal-prompt I2 "never prompt" and I4 "no feature cutting" (**first-hand**). hex-architect steelmans `## Decisions` only at high tier and above (`tier-high.md:219-221`, **first-hand**). hex-plan has no ingest rule: only suppression text at `classify.md:56`, `SKILL.md:296`, `tier-high.md:88` (grep-based; open item).
- **A4. Case study, nine discussions (14,905 words), all repo files.** Each file has one commit, so history cannot show how Decisions changed. Downstream artifacts are 4x to 48x the discussion's size. Hedged wording ("~12 workers", "maybe", "working position") hardened: about 2 of 6 hedges were flagged by hand. "Hard total cap 12" became "per expansion" in ADR 0008 C-707. 5 of 14 "Settled" items in one nox discussion were reversed, corrected or widened downstream. Only 3 of 15 UX Decisions carry owner attribution. ADRs 0009, 0010 and 0019 call Decisions a "constraint" and then narrow them; one plan skipped architecture review as "ratified" and its panel found 3 Block and 7 High. Hedge counts are inferred from wording; no transcripts exist. **worker-read**, medium.
- **A5. Absolutes.** `SKILL.md`: 3,812 words, "never" 57, 67 absolute tokens in all (never 57, must 3, always 5, hard 2), 45 bold spans, 2 "contract violation" and 1 "hard prohibition" declarations (`:65`, `:127-128`, `:212`). Loaded before the first reply: 13,731 words (SKILL.md 3,812, protocol 4,683, workers 1,075, models 410, memory 3,751; models.md was 395 when first counted) plus 397 for the hex-state rule. Words, not tokens. **first-hand** for the SKILL.md counts, **worker-read** for the rest.
- **A6. Friction data.** The ten friction entries named in the brief are not in this repo. The retro ledger has 13 rows, none on hex-discuss. **worker-read**.

### B. Consent by absence in Claude Code

- **B1.** A failed or unanswered question and a plan-mode exit notice read as approval (main plan-mode session, 2.1.233; an Anthropic engineer reproduced it 2026-08-16; open, labelled "reproduced"; planned fix "fail closed", no such changelog entry found). Reports that a fork's or subagent's AskUserQuestion returned the "(Recommended)" option with no human: the fork report (2.1.207) was closed "not planned" by a stale bot 2026-10-04 and never reproduced; the subagent report is open and stale. Issues 85095, 87369, 88790 in anthropics/claude-code, read 2026-11-27. **sceptic-confirmed (partly)**.
- **B2.** A 60 s AskUserQuestion auto-continue shipped silently in 2.1.198 (2026-07-01) and was reverted in 2.1.200 (2026-07-03); lead issue 73125 has 388 thumbs-up. Issue 100189 (2026-10, open) reports an auto-answer despite the "never" timeout. **worker-read**.
- **B3.** Recommendation bias in ordinary use: issues 96621 (2026-09-24) and 102273 (2026-10-15, open). Most issues close by stale bot within 30 to 60 days, so do not plan on upstream fixes. **worker-read**, medium.
- **B4.** AskUserQuestion, EnterPlanMode and ExitPlanMode (unless `permissionMode: plan`) are removed from every subagent (sub-agents docs, 2026-11-27). **sceptic-confirmed (partly)**.
- **B5.** Unattended: `--permission-prompts none` (2.1.259) removes the tool; `dontAsk` denies it; a PreToolUse hook can answer via `updatedInput` (2.1.85). Practitioners use a deny hook carrying the fallback policy (issue 111322). Auto mode and the Proactive style dampen asking unless a skill explicitly relies on the tool (2.1.147). Answers are not persisted as structured data. **worker-read**, medium.

### C. How remarks and write-ups harden (research)

- **C1. PASB** (arXiv 2607.10526, v1 2026-07-12, v5 2026-10-10; 16 models, 1,600 tasks): a saved note states the claim more strongly than the user did in 38.8% of runs; downstream failure 68.1% when saved against 35.6% when not; editing the note afterwards helped little (36.3% to 30.3%, 37.9% to 31.6%); a strong "do not save" instruction restored the baseline, tested on one model only; a weak warning did not. The 38.8% denominator is unclear (the body uses it for save rate too). **sceptic-confirmed (partly)**.
- **C2. Anchoring and caving** (abstract-level, **single source** each, medium-low). XYEval (2609.23939): up to 46.7% relative loss when the user frames a flawed solution; one instruction gave partial relief. Judge anchoring (2608.25869): a "disregard" warning did not reduce the effect, so keep researchers blind. Claim framing (2610.18159): confident and "shared we" framing drives caving.
- **C3.** No paper in the window tests restating a remark as a question, a steelman gate or commitment confirmation: **unverified**. No vendor sycophancy rate for current models was found; system-card PDFs were not read.

### D. Field practice in elicitation and recording

| Tool | Questions | Record | Tentativeness | Source (read 2026-11-27) |
|---|---|---|---|---|
| spec-kit clarify and specify | clarify: 5 per session, one at a time; specify: at most 3 `[NEEDS CLARIFICATION]` | dated `## Clarifications` bullets; `## Assumptions` | "yes"/"recommended" binds the stated recommendation | clarify.md, specify.md; edits 2026-07-28, 2026-09-15 |
| OpenSpec 2.x explore | one at a time with a "why it matters"; no cap | conversation only | "Answers to design or clarifying questions are never consent to write" | explore.ts, last touched 2026-10-14 |
| BMad facilitate (v7, preview on main) | at most 2 asks per message | `[ASSUMPTION]` tags, open questions with owner, needed-by, blocks | "a yes to a group ... accepts nothing" | SKILL.md, module regroup 2026-11-11 |
| superpowers brainstorming v7 | only when the answer changes what is built | committed design doc | "Only what they said goes in as theirs" | SKILL.md, 2026-11-03 |
| mattpocock grilling | whole unblocked frontier per round, recommended answer each | none | "Word each question so yes accepts your recommended answer" | 333 words, 1 "never"; 2026-10-29 |
| interview-me (addyosmani) | one at a time, guess and confidence number | optional intent file | "hollow yes" list; bans unattended use | 2,512 words; 2026-08-19 |
| GSD spec-phase | up to 6 rounds, 2 to 3 questions | SPEC.md | computed ambiguity score, gate at 0.20; unmet dimensions flagged as assumptions | archived repo, file undated |

- **D1.** No tool uses a "tentative" flag. Guards are form (recommended answer, "yes" binds one item), item-level consent, thinking separate from capture, persistent unresolved markers and draft-then-approve: the workers' own pattern reading. **worker-read**.
- **D3. Recording schemes.** MADR 4.0 status, KEP `provisional`, NASA TBR with owner and date, one-way and two-way doors, Shape Up no-gos. Newest source 2024-09; no effect evidence for any. Best fit for a markdown artifact (judgement): a per-decision status word with a date; open items with owner, resolve-by and what they block; a reversibility tag. Numeric confidence scores are not recommended (Zhang 2020: no performance gain). **single source** per scheme.
- **D4.** Field templates carry Non-goals, Assumptions and Success criteria; hex's has none (`discussion.md:45-81`). BMad aims at about 2,000 words; hex discussions run 896 to 2,203. Evidence on loss and inflation is anecdotal (a 2025-10-15 review of spec tools; an Anthropic harness post, 2026-03-24). **worker-read**.

### E. Question volume and calibration

- **E1.** Ask-or-Assume (2603.26233, v3 2026-09-07): prompted to ask, Sonnet 4.5 asked on 496 of 500 tasks (resolve 70.4%); a separate detection step asked on 344 of 500 (69.4%); hidden-spec baseline 54.8%. **sceptic-confirmed**.
- **E2.** AM-Bench (2610.18090, 2026-10-13): mean request rate per model 6.8% to 18.2% (by harness 8.5% to 26.6%); on Constraint-Missing variants compliance was 4.7% (pooled). Asking recovers about 15.3 points on goal gaps but 3.1 on constraint gaps. **sceptic-confirmed**.
- **E3.** ICAE-Bench (2607.21217): for one model (GLM-5.1) the overall score peaked at a budget of 16 queries, then fell. No over-ask rate on fully specified tasks was found.
- **E5.** Vendor pages (undated, 2026-08 or later): the Fable 5.2 guide says the model "treats an instruction that contains 'never' as absolute" and cautions accumulate across multi-agent runs; Sonnet 5.5 at low effort "sometimes checks in"; Sonnet 5 and Opus 4.8 say positive examples beat prohibitions. The CRITICAL/MUST softening advice is for Opus 4.5 and 4.6. Vendor tests, not controlled studies. **worker-read**, medium.
- **E6.** Clarification is an injection surface (ASPI, 2605.17324: attack success for one model rose from 1.8% to 34.0% when it sought clarification; abstract only). Answers must come from the human. **single source**, low.

### F. Mechanical lock and platform facts

- **F1.** grim tagged `hook` in v0.15.0 (2026-10-23); installed 0.16.1; local clone at v0.17.0 (2026-11-24). Experimental, off by default, per-workspace `grim hook allow`, events PreToolUse, PostToolUse, SessionStart, Stop only, fails open ("workflow automation, not a policy control"). **worker-read** of CLI and clone.
- **F2.** Routes to "write one directory only" (all cover built-in Write, Edit, NotebookEdit; Bash and MCP need a sandbox):

| Route | Scoped write | Note |
|---|---|---|
| PreToolUse path-check hook | yes | settings, managed and plugin hooks fire inside subagents; skill-frontmatter hooks are not documented to |
| `dontAsk` plus `permissions.allow` `Edit(path)` | yes | user-selected mode; project-scope support disputed |
| `permissions.blockWritesOutsideWorkingDirectories` (2.1.314+) | yes | one directory as working directory |
| plan mode, deny rules, skill `disallowed-tools` | no | whole-tool only; plan mode writes only its own plan file |

  **sceptic-confirmed (partly)**. A deny rule cannot be carved out by an allow rule. #37446 (skill enters plan mode) was closed "not planned" 2026-04-30 by a stale bot.
- **F3.** After compaction Claude Code re-attaches the first 5,000 tokens of each skill, 25,000 combined, newest first (skills docs). **sceptic-confirmed**. hex-discuss is 3,812 words; not measured in tokens. Stance and consent rules should sit early.
- **F4.** Question tool: 1 to 4 questions per call, 2 to 4 options, 12-character header, native "Other" row; hex's batch cap of 3 is a house choice. Gemini ask_user is 1 to 4 by 2 to 4. Codex 0.172.0 and Cursor questions are async; Codex Default mode says "strongly prefer making reasonable assumptions" (from binary strings). A skill can enter a plan mode only through a Copilot prompt file or an OpenCode command (`agent: plan`). **worker-read**, medium.
- **F5.** 20 concurrent subagents by default (env-raisable, 2.1.217+), depth 3, no lifetime cap; unattended, background permission prompts are the real limit. Sonnet 5 and 5.5 terminal sessions start in auto mode when no mode is set (2.1.332); `-p` starts in Manual. **worker-read**, medium.

## Sceptic corrections

- **Synthetic answers.** The Anthropic-reproduced case (#85095) is a main plan-mode session, not a fork. The fork report (#87369) was never reproduced and closed stale; the subagent report (#88790) is open and stale. Issue 73125 is the 60 s timeout, a different bug. Both failure shapes are reported; only one is vendor-confirmed.
- **Consent, PASB.** spec-kit's "yes" rule is a convenience shortcut, not a consent guard. The "do not save" test used MiniMax-M3 only.
- **Scoped writes.** Three routes, not two (add `blockWritesOutsideWorkingDirectories`); `!` negation carves exceptions inside same-source deny lists. Shell, MCP and hook-run programs are outside all three.
- **Plan mode.** #37446 was closed by a stale bot, not a maintainer. The built-in `EnterPlanMode` tool needs no permission, so a skill body can ask for it but nothing guarantees it. Plan mode still runs shell commands; the edit block does not hold in interactive sessions with bypass permissions available.
- **Headless.** Docs do not say plain `-p` withholds AskUserQuestion; that is an inference. Design as if absent.
- **Premise pass.** Settings, managed and plugin hooks fire inside subagents; skill-frontmatter hooks are not documented to, so guards ship at settings level or in agent frontmatter. Prompting guidance is split per model page.
- **Dropped.** The 200-subagents-per-session cap in `discuss-mode-mechanics.md` is false.

## Open items

1. Count `hex-discuss/SKILL.md` in tokens against the 5,000-token re-attach cut.
2. Read hex-plan and hex-execute fully: do they consume Decisions or Requirements at all.
3. Test whether `dontAsk` applies at project scope (Claude docs say yes; grim's settings ADR line 281 says no).
4. Check whether PostToolUse carries structured AskUserQuestion answers.
5. Verify arXiv figures against the PDFs; read the Claude 5.x system cards; check whether Antigravity CLI replaced Gemini CLI.
6. A/B tentativeness tagging on real discussions.
7. Supply the ten friction entries named in the brief, if they exist elsewhere.
8. Not checked: Copilot, Gemini CLI and Aider issue trackers; Kiro enforcement; BMad v7 release status; skill star counts.
9. Whether the UX rework's dogfood step (plan Step 5.3) ran: no evidence either way.

## Verdicts on superseded files

- `discuss-mode-mechanics.md` (2026-08-27): partly stale. grim now ships hook, settings and mod kinds; #37446 is closed; the 200-per-session cap is false; AskUserQuestion is removed from all subagents; skills are re-attached after compaction, not summarised away.
- `discuss-grill-mechanics.md` (2026-08-28): partly stale. Rebuttal classifier and devils-advocate bullets hold (v3.4.0, 2026-09-25). The BMAD path 404s; that skill is now three cold-reader pushes fed a settled list. Adaptive structure has two precedents (superpowers "Size the Work", domain-modeling "Create files lazily").
- `discuss-skills-field.md` (2026-08-27): headline obsolete. superpowers was rebuilt in v7.0.0 (2026-10-09); grill-me is a 22-word wrapper over frontier batching; background research has precedent; "one question at a time" is no longer the consensus.
- `discuss-ux-*.md`: corrections go to `supervision-2026-11.md`.

## Sources

Repo: `hex/hex-discuss/SKILL.md`; `hex/hex-init/assets/templates/discussion.md`; `hex/hex-loop/SKILL.md` and `assets/goal-prompt.md`; `hex/hex-architect/tier-high.md`; `hex/hex-plan/classify.md`; `.agents/adrs/adr_0008_pre_plan_discussion_mode.md`; `.agents/discussions/`; `hex/CHANGELOG.md`; the superseded `.agents/research/discuss-*.md` files.

Claude Code: https://code.claude.com/docs/en/ (permission-modes, permissions, hooks, skills, sub-agents, headless, agent-sdk/user-input, tools-reference); the changelog at https://raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md; issues in https://github.com/anthropics/claude-code/issues/ numbered 85095, 87369, 88790, 73125, 96621, 102273, 100189, 111322, 37446.

Frameworks (GitHub main, read 2026-11-27): github/spec-kit `templates/commands/clarify.md`, `specify.md`; Fission-AI/OpenSpec `src/core/templates/workflows/explore.ts`; bmad-code-org/BMAD-METHOD `skills/core-tools/bmad-facilitate/SKILL.md`; obra/superpowers `skills/brainstorming/SKILL.md`; mattpocock/skills `skills/productivity/grilling/SKILL.md`; addyosmani/agent-skills `skills/interview-me/SKILL.md`; open-gsd/gsd-core `commands/gsd/spec-phase.md`.

Papers (arXiv ids): 2607.10526, 2609.23939, 2608.25869, 2610.18159, 2603.26233, 2610.18090, 2607.21217, 2502.13069, 2605.17324. Client plan-mode docs (Gemini CLI, Copilot, Cursor, Kiro, Codex, OpenCode), Anthropic prompt-engineering pages (Fable 5.2, Sonnet 5.5), the MADR template and NASA requirements appendix C.
