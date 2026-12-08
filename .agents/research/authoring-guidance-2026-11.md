# Research: current guidance for authoring skills, rules and agent definitions

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `rule-context-budgets.md`, `discuss-anthropic.md`, `discuss-openai.md`, `swarm-customization-and-config.md` (in part; see Scope for what stays valid)
**Feeds:** adr_0014 (instruction diet, reconfirmed with two qualifications), adr_0001 and `hex-core/references/models.md` (effort premise), adr_0008 (skill-scoped hooks), plan_arcana_overhaul Phase 0 (fact fixes), Phase 5 (rewrite and diet; budgets in the "Instruction budgets" paragraph)
**Method:** Track E1. 10 read-only research workers fetched vendor docs, arXiv abstracts, release notes and client source code on 2026-11-27. The lead merged their findings into a ranked report. A later premise check (37 sceptics across all 26 tracks: 22 confirmed, 14 partly, 1 stale-repo-text) and three critics corrected some lines; corrections are listed below and win over the findings. Worker transcripts were not available; only the lead's report and the sceptic and critic digests were. Findings the sceptics did not touch are marked "lead-read". The Claude Code CHANGELOG was not read (fetch refused), so features are dated by cited version numbers only.

## Scope

How Claude Code and other clients load, budget and run skills, rules and agent definitions as of Claude Code v2.1.332 (local CLI) and the Claude 5.x model family. Covers vendor prompting guidance, load mechanics, frontmatter and agent fields, cross-client support, measured failure modes, and eval tooling.

What stays valid in the superseded files: in `rule-context-budgets.md` the two cited arXiv papers still exist. In `swarm-customization-and-config.md` only the Claude Code section is replaced; competitor figures were not re-checked. `discuss-grill-mechanics.md` and the practitioner notes are untouched.

No Claude Code docs page carries a date. Pages are dated by the newest version they cite (up to v2.1.317).

## Direct answer

1. Anthropic's per-model prompting pages for Claude 5.x say instructions written for older models are too prescriptive and can lower quality. Remove carried-over verification and delegation lines. Give every "never" a scope and a reason.
2. After compaction Claude Code re-attaches only the first 5,000 tokens of each invoked skill, within 25,000 tokens shared by all skills. Seven hex SKILL.md files are over 20 KB. Put caps and halts early.
3. Path-scoped rules and nested CLAUDE.md are lost at compaction. Unscoped rules, root CLAUDE.md and the skill listing are re-injected.
4. The Agent tool has a per-spawn `effort` parameter since v2.1.292. The repo text at HEAD that said it has none was stale; the working tree already fixes it.
5. Skill-scoped `hooks` exist, but they are not documented to fire for sub-agent tool calls. Guards belong in settings or agent frontmatter.
6. There is no cross-skill dependency mechanism. The field moved to self-contained skills. hex's 501 `../hex-*` links work only under a grim sibling install.
7. Measured evidence (abstract-level, medium confidence) says routing and pass rate fall as skill libraries grow, and that excess procedure is a leading failure class.
8. Claude Code now ships eval and lint tools (`claude plugin eval`, `claude plugin validate --strict`, `/skill-doctor`, `/doctor prompt-audit`). hex has no evals, so diet changes lack behavioural evidence.
9. Other vendors agree: smallest prompt that keeps the contract; absolutes only for true invariants.

## Findings

Verification labels: read first-hand (primary page or code read by a worker), sceptic-confirmed, single source, unverified, lead-read (merged by the lead, not separately sceptic-checked).

### A. What the models want

**A1. Remove scaffolding, scope every absolute.** Primary pages at platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-{fable-5,fable-5-2,opus-5,opus-5-5,sonnet-5-5}. The Fable 5.2 page is dated 2026-11-09; the others date from the model releases (2026-06 to 2026-09). Read in full; the sceptics confirmed the split across per-model pages.
- Fable 5: "Skills developed for prior models are often too prescriptive… can degrade output quality."
- Fable 5.2: "The model treats an instruction that contains 'never' as absolute"; "delete cautions whose reason no longer holds, and rewrite absolute rules with their scope and reason." It also warns that a hard limit such as "20 words or fewer" makes prose choppy.
- Opus 5: verification instructions "cause over-verification… removing them reduces wasted tokens with no loss in quality."
- Counts in hex (lead-read, 2026-11-27): 825 never/Never in about 99k words, 2.2k bold spans, 280 "verif…" mentions. Highest per SKILL.md: hex-discuss 52, hex-init 34, hex-review 33, hex-loop 33. The plan counts 874 "never" with a different method; use neither as exact until a script fixes the definition.

**A2. Review prompts are taken literally.** Same pages, read in full. Opus 5: "only report high-severity issues… report less; ask it to report everything and filter in a separate pass." Fable 5: "fresh-context verifier subagents tend to outperform self-critique." Opus 5: "do not use subagents to verify or double-check your own work." A grep found no generation-time severity filter in hex. This supports the panel and severity design (adr_0006, adr_0016). Risk: Sonnet 5.5 and Fable 5.2 at xhigh and max start reviewer subagents unprompted; a Sonnet 5.5 line "don't launch reviewer subagents unless the user asked" cut cost by about a third.

**A3. Delegation lines cost money.** Fable 5.2: "If your system prompt, skills, or agent files tell the model to delegate, review those lines first." A cost-aware tool description roughly halved subagent count. Opus 5.5 is "highly responsive to information about elapsed time". Read in full. Elapsed-time signals in the loop prompt (adr_0018) are a cheap lever. hex-execute, hex-review and hex-loop are delegation-centric by design.

**A4. Other vendors agree.** GPT-5.5 guide: "Start with the smallest prompt that preserves the product contract"; avoid step-by-step process guidance unless the path matters; keep absolutes for true invariants. The primary page is undated. Gemini 3.6: be direct, avoid persuasive language. Fetches were summarised: medium confidence.

### B. Load mechanics and budgets

**B1. Post-compaction re-attach is capped.** code.claude.com/docs/en/skills and /context-window, read first-hand. Claude Code re-attaches the most recent invocation of each skill, first 5,000 tokens only, within 25,000 tokens shared across skills. Older skills can drop out. Path-scoped rules and nested CLAUDE.md are summarised away. Root CLAUDE.md, unscoped rules, the skill listing (v2.1.304+) and auto memory are re-injected from disk. Tier files opened with Read are not re-attached (only the 5 most recent files of up to 5k tokens are re-read; lead-read). superpowers v7.0.1 (2026-10-21) added a 20,000-byte SKILL.md cap after "one session lost a round limit" (release notes, read first-hand).
- hex files over 20 KB at HEAD: hex-loop 32.5 KB, hex-review 31.6, hex-init 30.7, hex-architect 28.1, hex-discuss 26.2, hex-finalize 24.9, hex-retro 23.0 (lead measurement; the uncommitted working tree has hex-init 30.8 and hex-retro 23.7). The plan's "six exceed what survives compaction" is a token measure and differs from this byte list.
- Consequence: SKILL.md size per skill is now a correctness limit. The unscoped `hex-state` rule survives and is the right re-anchor.

**B2. Skill listing budget.** 1% of the context window; `description` plus `when_to_use` capped at 1,536 characters; least-recently-used descriptions drop first. Read first-hand. Codex caps the skill list at 2% of context and AGENTS.md at 32 KiB (source read).

**B3. Always-on instructions.** code.claude.com/docs/en/memory and /best-practices, read first-hand.
- AGENTS.md is read natively from v2.1.277, only when no CLAUDE.md exists.
- Path rules fire on Read, Write and Edit, not on a glob match alone.
- Sub-agents receive the whole CLAUDE.md hierarchy including rules (Explore and Plan skip it). So the always-on hex rule loads into every worker.
- Best-practices test: "Would it actually go and look? If both are yes, leave it out." Repeated emphasis that still fails means "the line belongs in a hook."

### C. Frontmatter and agent fields

**C1. Skill frontmatter on Claude Code.** Read first-hand. Claude-only fields: `when_to_use`, `paths`, `disallowed-tools`, `shell`, `background`, `effort`, `model`, `context: fork` with `agent`, and skill-scoped `hooks` (registered on invocation, kept for the session). claude.ai and the API hard-error on non-spec top-level keys. grim's Claude registry (`src/install/vendor_claude.rs`, 2026-11-24) already carries these keys. `metadata:` namespacing stays the portable carrier.

**C2. Agent definition fields.** code.claude.com/docs/en/sub-agents, read first-hand. `skills` (preloads full bodies, up to 32), `memory` (user, project or local; injects 200 lines or 25 KB), `isolation: worktree`, `maxTurns`, `effort`, `omitClaudeMd`, `autoCompactWindow`, `background`. Nesting depth defaults to 3 (adr text says 5: stale); concurrency defaults to 20; no per-session spawn cap. Model precedence: per-call parameter, frontmatter, `CLAUDE_CODE_SUBAGENT_MODEL`, parent's model; `_FORCE=1` lets the variable win. Teammates in agent teams ignore `skills`.

**C3. Per-spawn `effort`.** Observed in this session's Agent tool schema under v2.1.332; its description says to set it only when the user or an instruction such as a skill asks. No docs page was found. The plan's E2 ledger dates it to v2.1.292 and notes several models default to medium effort. Sceptic-confirmed as stale in repo text (see corrections).

**C4. Eval and lint tools.** Local `--help` and code.claude.com/docs/en/plugin-evals, read first-hand.
- `claude plugin eval` (v2.1.269+; manifest key still `experimental.evals`): `case.yaml` or `prompt.md` plus graders (`regex`, `tool_used` where `Skill` measures trigger and `max:0` asserts non-trigger, `file_exists`, `llm` judged by haiku, `baseline`). 3 runs per case, a no-plugin baseline arm (WITH, W/OUT, delta), `--max-cost-usd`, `--threshold`. Skills-dir paths are valid targets.
- `claude plugin validate --strict` fails on unrecognised fields.
- `/skill-doctor` (v2.1.252+): listing cost and never-invoked skills. `/doctor prompt-audit` (v2.1.283+): stale or conflicting instructions.
- 
### D. Cross-client and spec

**D1. No cross-skill dependency.** The Agent Skills spec has no dependency field. RFCs open: #110 dependencies, #485 tool dependencies, #46 versioning; `includes` (#271) closed. Claude Code's only shared route is `${CLAUDE_PLUGIN_ROOT}`, for plugin skills only; plugin component paths containing `..` are rejected, and the docs are silent on body links. addyosmani/agent-skills PR #670 (2026-11-24) generates `references/shared/` copies per skill because partial installs broke `../` links. Read first-hand. The DESIGN rule "link, never copy" holds only under a grim bundle install.

**D2. Governance.** Agent Skills was donated to the LF/AAIF on 2026-11-04. No versioned release; governance wants "a small specification and a high bar for additions". `skills-ref` rejects unknown top-level keys and is "for demonstration purposes only". Read first-hand.

**D3. Client matrix.** High confidence for Codex and Gemini (source code read); medium for the rest (undated docs; repo release dates stand in).
- Copilot reads `.claude/skills`, `.claude/rules/**`, `.claude/agents` and `.claude/settings.json` hooks. Cursor reads `.claude/skills` and `.claude/agents` and imports Claude hooks. OpenCode, Amp and Goose read `.claude/skills`. Kiro reads only `.kiro/skills`.
- Portable fields: `name` and `description` only. `disable-model-invocation` is honoured by Copilot, Cursor, OpenCode and Zed. No client auto-runs scripts; argument substitution is not portable.
- Codex: custom agents are TOML with no tools field; openai/skills is deprecated in favour of openai/plugins (2026-06-22).
- Gemini CLI v0.71.1: `activate_skill` with a user consent prompt; reads only `name` and `description`.

### E. Measured failure modes (abstract-level)

All from arXiv abstracts; full texts not read. Medium confidence.
- Routing accuracy falls logarithmically with library size; general "black-hole" skills capture others (2605.16508, 2026-05).
- A similar co-installed skill replaces the intended one in about 1 in 5 runs, and only 0.9% of those runs disclose it (2610.11647, 2026-10).
- Pass rate drops 0.08, 0.14 and 0.21 at 52, 102 and 202 skills (2605.24050, v2 2026-06).
- A dangling cross-reference anchor cost 64% more tokens (2609.13321, 2026-09).
- 307 skill-induced failures; 67 excessive verification, 30 heavy pipelines (2608.11888, 2026-08).
- Instruction sets grow +4.7 instructions per commit; attaching a rationale to each instruction cut excess growth (2608.11095, v2 2026-11-20).
- Counter-evidence: no effect from file length between 25 and 500 lines, but on one trivial task with Sonnet 4.6 (2605.10039).
- Implication: hex is 10 skills, but users co-install packs; a typical session here lists about 60 skills. hex-review's description (796 characters) and hex-core's compete in one listing. DESIGN.md's append-only rounds keep the reasons, but the shipped text carries rules without them.

## Sceptic corrections

These override the findings above where they differ.

- **Sub-agent tools.** Sub-agents always lose `Workflow` and `ScheduleWakeup`; cron tools only as background sub-agents. Forks keep the parent's tools.
- **Hooks in sub-agents.** Documented to fire: settings, managed-policy and plugin hooks. Skill-frontmatter hooks register on invocation and are not documented to cover sub-agent tool calls. So finding C1's use for hex-discuss does not extend to workers; guards ship at settings level (hex-init or the grim `hook` kind) or in agent frontmatter. (Lead report finding 11 implied broader reach; the E2 line "scopes include skill and agent frontmatter" is consistent with this only for the main session.)
- **Prompting guidance is split by model.** Fable 5: too prescriptive; Fable 5.2: "never" is absolute, give scope and reason; Opus 5: remove carried-over verification. Do not cite one page for all three.
- **Stale repo text.** At HEAD, `hex-core/references/models.md:52` and `hex-init/SKILL.md:353` said the Agent tool has no per-spawn effort (the lead first wrote 352 for the second). Both were stale since v2.1.292. The uncommitted working tree already rewrites them (now `models.md:52`, `hex-init/SKILL.md:355`).
- **Stale user-level `hex-state` copy.** The lead said it lacks only the "outside a hex project" clause; the sceptics found it lacks three things the repo copy has. Two divergent copies load in this session and contradict each other on retro entries.
- **Cross-model paper.** Single run, unaudited matcher; the gain over two cross-model reviews is not significant (capability and difference are confounded). Do not use it to justify a model choice.
- **Unchanged:** no sceptic or critic contradicted the lead's findings on compaction, spec governance or eval tooling.
- **Not verified by anyone:** the Copilot edit-tool names against `Edit|Write`; whether permission rules match before or after a rewriting hook.

## Open items

1. Claude Code CHANGELOG unread; it would date the features in B and C.
2. The Agent-tool `effort` parameter has no docs page.
3. The four arXiv results are abstract-only. Read the full texts before citing a number in an ADR.
4. Fable 5.1 page and the roughly 70 KB Fable 5.2 migration guide were only partly read.
5. Whether other clients truncate skills like Claude Code does is not established.
6. The `ai-config-authoring` claim "0% skill auto-activation in subagents" was not re-tested; unlisted skills stay reachable through the Skill tool.
7. `ai-config-authoring` baseline is stale on: "Claude Code does not read AGENTS.md natively" (now read since v2.1.277, only without CLAUDE.md); "scoped rules fire on read, not create"; no mention of `plugin eval`, `/skill-doctor`, prompt-audit, new fields or Claude 5 guidance; its "~5k tokens re-attached" note is now verified, plus the 25k shared total. `grim-authoring` is current (registry enforced in code).
8. Shared-library strategy is undecided: keep `../` links, generate per-skill copies, or ship hex as a plugin and use `${CLAUDE_PLUGIN_ROOT}`.
9. Decisions touched (lead-read): adr_0014 holds, but bytes per mode is the wrong unit after compaction and Opus 5's "consistent throughout" 1M window weakens its long-context argument; adr_0001 loses "no per-spawn effort" and its nesting figure of 5; adr_0008's premise ("no native skill to hook channel") is wrong for the main session.
10. Order for the diet work: evals first (Phase 1 plugin-eval spike), then the caution audit, so losing a real invariant shows up as a failing case.

## Sources

Vendor and spec pages (all fetched 2026-11-27 unless dated):
- https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-fable-5 (and `-fable-5-2` dated 2026-11-09, `-opus-5`, `-opus-5-5`, `-sonnet-5-5`)
- https://code.claude.com/docs/en/skills
- https://code.claude.com/docs/en/context-window
- https://code.claude.com/docs/en/memory
- https://code.claude.com/docs/en/best-practices
- https://code.claude.com/docs/en/sub-agents
- https://code.claude.com/docs/en/plugin-evals
- OpenAI GPT-5.5 prompting guide (undated); Gemini 3.6 prompting guidance (summarised fetch)
- promptfoo `skill-used` assertions (2026-11-21); OpenAI eval-skills post (2026-01-22)
- Agent Skills spec and RFCs #110, #485, #46, #271; skills-ref
- superpowers v7.0.1 release notes (2026-10-21); addyosmani/agent-skills PR #670 (2026-11-24), release v0.6.18
- Codex and Gemini CLI v0.71.1 source; openai/skills deprecation notice (2026-06-22)
- promptfoo `skill-used` assertions (2026-11-21); OpenAI eval-skills post (2026-01-22)
- arXiv 2605.16508, 2610.11647, 2605.24050, 2609.13321, 2608.11888, 2608.11095, 2605.10039

Repository files:
- `hex-core/references/models.md:52`, `hex-init/SKILL.md:353`
- `src/install/vendor_claude.rs` in the grim checkout (v0.17.0)
- `.agents/plans/plan_arcana_overhaul.md` (Appendix B manifest row; "Instruction budgets" paragraph)
- `.agents/research/rule-context-budgets.md`, `discuss-anthropic.md`, `discuss-openai.md`, `swarm-customization-and-config.md`
- `.agents/adrs/adr_0014_instruction_diet.md`, `adr_0018_goal_loop_prompt.md`

Session working files (not in the repository): the E1 ledger, premise check, critic pass and source dump.
