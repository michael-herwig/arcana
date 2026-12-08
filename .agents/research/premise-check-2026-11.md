# Research: Sceptic pass over 37 premises of the overhaul

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** plan_arcana_overhaul (Phase 0 package 0.2; Phase 1 hook placement and effort routing; Phase 4 nox pin and launcher work), adr_0016, adr_0017, adr_0020
**Method:** 37 sceptic agents, one per premise (claim ids c01 to c37). Each re-read the primary source (vendor docs, changelogs, upstream repositories, local tool help output, repository files) and returned a verdict with evidence. A lead then condensed the verdicts, and three critics later corrected some locations. Verified on 2026-11-27. Many documentation pages were read through a fetch summariser, and the GitHub API was rate-limited for most agents, so several changelog checks were skipped. Each finding says which.

## Scope

The overhaul plan rests on 37 factual premises about Claude Code, model pricing and prompting, the Agent Skills ecosystem, grim, the nox harness adapters, and this repository's own text. Each was challenged before any phase builds on it. This file records what held, what held in part, and what was wrong.

Local tool versions at check time: Claude Code 2.1.332, grim 0.16.1 (docs checkout at tag v0.17.0, 2026-11-24), codex-cli 0.172.0, opencode 2.3.2.

## Direct answer

- 22 of 37 premises were confirmed as stated, 14 were partly right, and 1 was wrong (c30, stale repository text).
- The wrong one: `hex/hex-core/references/models.md:52` and `hex/hex-init/SKILL.md` (about 352 to 353) say the Agent tool has no per-spawn effort. That has been false since Claude Code 2.1.292.
- Guard hooks must ship at settings, managed-policy, plugin or agent-frontmatter level. Skill-frontmatter hooks are not documented to fire for sub-agent tool calls (c07).
- The `/ship` and `/steward` merge block is not absolute (c10). The headless 10-minute idle cap and Manual-mode default affect any `claude -p` loop (c21). Sub-agent tool removals: c04.
- Smaller corrections: Haiku 5.5 is tiered, prompting guidance is split per model, nox does not neutralise `.gemini`.
- c32 (nox tests leaking stub rows into the real call log) is half-confirmed: the stub rows exist, but the named test is probably not the source.

## Findings

Verdict key: confirmed, partly, refuted. "Sceptic-confirmed" means an independent agent re-read the source.

### Claude Code harness

- **c01 confirmed.** The Agent tool takes a per-invocation `effort` parameter since 2.1.292 (changelog: "Added an `effort` parameter to the Agent tool"). The parameter takes a model alias, not a full model ID or `inherit`. It applies to non-fork sub-agents. Release year of 2.1.292 not stated in the page (release page shows "06 Oct"). Sceptic-confirmed.
- **c02 confirmed.** Since 2.1.323 (published 2026-11-12) the sandbox on macOS and Linux makes `git worktree add`, `move` and `remove` fail read-only. Commits in a worktree the session was not started in or given fail too, even inside the project. Source: changelog line 1622. Sceptic-confirmed. Not Windows.
- **c03 confirmed.** Workflows save to `.claude/workflows/` or `~/.claude/workflows/`, or to a plugin's `workflows/` directory. `CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS` takes 1 to 256 (2.1.269+). The default of 16 is an upper bound and drops on fewer CPUs, including CPU-limited containers. Out-of-range values keep the default. Changelog unread.
- **c04 partly.** `Workflow` and `ScheduleWakeup` are removed from every sub-agent. Cron tools (`CronCreate`, `CronList`, `CronDelete`) are not on that list. Background sub-agents, the default, lose them because the background keep-list omits them. Agent-team teammates keep them. Forks "skip both filters" and receive the parent's exact tool pool. The cron part is inferred from the keep-list, not stated. Sceptic-confirmed.
- **c05 confirmed.** Concurrent sub-agent cap is 20 by default (2.1.217, `CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS`). Nesting reaches depth 3 by default (2.1.219, was 1; `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`). Sessions with ultracode active are exempt from the cap, in docs only, not in the changelog. Docs fetch was summarised.
- **c06 confirmed.** `/goal` wraps a session-scoped prompt-based Stop hook. The condition is at most 4,000 characters, one goal per session. The evaluator "doesn't run commands or read files independently", so it judges the transcript only. Changelog unchecked.
- **c07 partly.** A SKILL.md can declare `hooks`. They register when the skill is invoked, persist until session end, `/clear` or `/resume`, and a PreToolUse hook can deny (`permissionDecision` "deny" or exit 2). The docs state only that "Hooks from settings files, managed policy settings, and plugins also run inside subagents". No source says skill-frontmatter hooks fire for sub-agent tool calls. Treat as not guaranteed. Sceptic-confirmed.
- **c08 confirmed.** Worktrees default to `.claude/worktrees/<name>/`. `worktree.baseRef` is "fresh" (default, remote default branch) or "head". Sub-agent worktrees use the same base. A sub-agent worktree with changes is kept; otherwise Claude Code "can remove" it. A WorktreeCreate hook can relocate. With no remote, "fresh" falls back to local HEAD.
- **c09 confirmed.** Auto mode blocks "Force push" and "Merging a pull request no human has approved". It allows "Pushing to any branch of the repository you're working in, including the default branch." Deploy-target branches are judged separately; `permissions.deny` and branch protection still apply. Page was read through a summariser and the last ~22k characters were not read.
- **c10 partly.** `/ship` (commit, push, open PR, review, then watch) and `/steward` (watch only, no review) are bundled skills, not built-in commands, from 2.1.330. They watch CI, merge conflicts and review comments for up to seven days. Claude is told never to merge, and Claude Code blocks `gh` and `git` merge commands only when Claude acts unprompted. The docs warn a watch "could merge" (auto-merge, or a user message in auto mode). The changelog has no entry for either. Sceptic-confirmed.
- **c12 confirmed.** Telemetry events carry `agent_id` and `parent_agent_id` (2.1.310+) and `workflow.run_id` (prefixed `wf_`) for Workflow-run agents. SDK result `total_cost_usd` and `modelUsage` include sub-agent requests; `usage` excludes them. Monitoring page read to character 100,000 of 183,752. Changelog unchecked.
- **c14 confirmed.** After compaction Claude Code re-attaches the most recent invocation of each skill, "keeping the first 5,000 tokens of each", with a combined budget of 25,000 tokens, most recent first. Skills page: first 100k of 121k characters read.
- **c15 confirmed.** `${CLAUDE_SKILL_DIR}` is substituted in skill markdown and in Bash rules of `allowed-tools`. For plugin skills it is the skill's own subdirectory, not the plugin root. Introducing version not checked.
- **c16 confirmed.** The sub-agent frontmatter table lists `skills` (full content injected), `memory` (user, project, local), `isolation` (`worktree`), `maxTurns`, `effort` (low to max) and `omitClaudeMd` (2.1.271+). Fetch summarised; last ~15k characters unread.
- **c17 confirmed.** Skill frontmatter has `when_to_use`, `paths`, `effort`, `model`, `context` (`fork`), `agent` and `disable-model-invocation`. "combined `description` and `when_to_use` text is truncated at 1,536 characters in the skill listing".
- **c19 partly.** Non-fork sub-agents start with the CLAUDE.md hierarchy: user, project and project rules, local, managed policy, AGENTS.md. Explore, Plan and web-fetch built-ins skip it, as do custom agents with `omitClaudeMd: true` (2.1.271+). Subdirectory CLAUDE.md and matching path-scoped rules still load on file access. The docs say "project rules", never "unscoped rules"; that reading is inferred.
- **c20 confirmed.** `claude plugin eval` needs 2.1.269+, runs each case three times by default, has six grader types (regex, tool_used, tool_order, file_exists, llm, baseline), a no-plugin baseline arm, `--threshold`, `--max-cost-usd`, `max_turns` up to 200 (default 10) and `timeout_seconds` up to 3600 (default 300). Local 2.1.332 help matches. Changelog entry for 2.1.269 not checked.
- **c21 partly.** In headless `claude -p`, background sub-agents, workflows and Monitor watches stop after 10 minutes of continuous idle waiting and "drop" the partial result. `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS` changes the cap; 0 waits without one. A background command started by the main conversation is exempt. From 2.1.302 `-p` "start[s] in Manual mode when nothing sets a permission mode", so calls needing approval are denied unless an allow rule, hook or permission-prompt tool approves. The 2.1.302 changelog entry is narrower (third-party providers, telemetry off, or fresh install), so the docs and changelog disagree on scope. Sceptic-confirmed.
- **c37 confirmed.** Hook events include SubagentStart and SubagentStop. Hook locations: settings, managed policy, plugin `hooks/hooks.json`, skill frontmatter, sub-agent frontmatter. Stop hooks have an eight-consecutive-continuation cap, raisable via `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`. Read through a summariser.

### Models, pricing, prompting

- **c11 partly.** Sonnet 5.5 is $2/$10, Opus 5.5 $4/$20, Fable 5.2 $8/$40 per million tokens (input/output), as claimed. All four have a 1M-token context window. Haiku 5.5 is tiered: $0.10/$0.50 for prompts up to 100,000 tokens, $0.50/$2.50 above. Only Sonnet, Opus and Fable bill the full window at flat prices.
- **c13 partly.** No single family-wide statement exists. Fable 5 page: "Skills developed for prior models are often too prescriptive for Claude Fable 5 and can degrade output quality." Fable 5.2 page: the model "treats an instruction that contains 'never' as absolute", so rewrite absolute rules with scope and reason. Best-practices page: carried-over verification instructions "can cause over-verification... On Claude Opus 5, remove these instructions." Pages undated.

### Skills ecosystem, papers, supply chain

- **c18 partly.** The Agent Skills specification frontmatter lists only name, description, license, compatibility, metadata, allowed-tools. There is no field for one skill to depend on another. The governance document, adopted 2026-11-04, places the project as "Agent Skills a Series of LF Projects, LLC", with a TSC representative under the Agentic AI Foundation Charter. Not verified: whether the move is effective or only a proposed document.
- **c22 confirmed.** The superpowers v7.0.1 release (2026-10-21) added `tests/skill-size/test-skill-size.sh`, which fails when any `SKILL.md` reaches 20,000 bytes (issue #2565). It is a CI test, not runtime enforcement. Its `tests/claude-code/` suite includes `analyze-token-usage.py`, which splits usage by main session and sub-agent.
- **c26 confirmed.** `openai/codex-plugin-cc` newest release was v1.0.6 (2026-07-08). Review and adversarial-review are read-only. The companion script sets `sandbox: request.write ? "workspace-write" : "read-only"`; the rescue agent defaults to `--write`. The README says it works in the "same repository checkout and machine-local environment".
- **c28 partly.** arXiv 2610.01471 (Song, "When Does a Second Model Help?", v1 2026-10-01, v2 2026-10-06): with two review calls, one same-model fresh-session review (CCR) plus one cross-model review matched 56.7% of 150 planted errors, against 42.7% for two CCR reviews (Holm-adjusted p=.006; 64/150 for two CCR). The gain over two cross-model reviews is not significant, so model difference and reviewer capability are confounded. Single run, unaudited keyword matcher. PDF text would not decode; details came from fetch summaries.
- **c36 partly.** `actions/attest` can attach provenance to an OCI image reference with a SHA-256 digest pushed to ghcr.io with `push-to-registry: true`. `attest-build-provenance` v4 is only a wrapper. Verification is `gh attestation verify oci://ghcr.io/...` and needs registry authentication. GitHub documents container images only; non-image OCI artifacts (a grim skill bundle) are undocumented.

### grim, codex, opencode

- **c23 confirmed.** grim 0.15.0 added hooks as an experimental kind, 0.16.0 added harness settings. Hooks need `[options.experimental] hooks = true` plus workspace consent via `grim hook allow`. `agent-hooks.md:215`: "A hook has no local-path source". Settings reach Claude in `.claude/settings.local.json` (`clients.md:283`). Export omits rules, hooks and settings (`commands.md:3395-3440`).
- **c25 partly.** In opencode 2.3.2, help lists no `--pure`, no `run --variant`, no `providers` and no `agent` subcommand. `providers list` and `agent list` print root help and exit 1. `--pure` and any unknown flag (for example `--bogusflag`) are silently ignored, exit 0. The variant moved into `-m provider/model#variant`. Adapter references: `opencode.py` L142, L591-595, L794 (`VERIFIED_AGAINST = 1.18.22`). Not verified: whether `run --variant` is rejected at run time.
- **c27 confirmed.** `codex exec --help` (0.172.0) lists `--ephemeral`, `--json`, `--output-schema <FILE>`, `-s/--sandbox` (read-only, workspace-write, danger-full-access) and `--ignore-user-config` ("auth still uses `CODEX_HOME`"). No model calls made.

### Repository text and nox

- **c24 partly.** A pull request touching only `hex/**` triggers no workflow: `nox-ci.yml` lines 5-21 filter on `nox/**`, `Taskfile.yml`, `taskfiles/**`, and the two workflow files. `publish.yml` triggers on tags `v[0-9]*` and `workflow_dispatch`. Imprecise part: line 33 pins the action `grimoire-rs/setup-grimoire@a1c530c4... # v1.2.0`; line 35 `version: v0.11.1` is the grim CLI version input, not the action version. Re-read first-hand for this file.
- **c29 partly.** `GIT_CONFIG_OVERRIDES` (`config.py:1475-1479`) holds three keys: `core.hooksPath=/dev/null`, `core.fsmonitor=false`, `core.attributesFile=/dev/null`, applied through `GIT_CONFIG_COUNT` (line 1745). `NEUTRALIZE_DIRS` (`workspace.py:69-71`) is `.claude`, `.opencode`, `.codex`, `.cursor`; `.gemini` is absent, while `GEMINI.md` is in `NEUTRALIZE_FILES` (line 99). `GIT_ATTR_NOSYSTEM=1` is set separately in `GIT_PLAIN_ENV`. The docstring says the global and system config are "deliberately not nulled" (critic pass).
- **c31 confirmed.** `hex/hex-finalize/SKILL.md` line 10 is `claude.disable-model-invocation: "false"` while the description says "Explicit invocation only" and `finalize.md` C-805 says "never model-invocable". The flag flipped from "true" to "false" in commit ce5d0cb (2026-09-06; created "true" in 38dec67, 2026-08-30) to let an agent run finalize when a human asks.
- **c33 confirmed.** `release.taskfile.yml:101` only echoes `git add -A && git commit -m 'release: ...'`; it does not run it. `changelog.py:71` strips any `## [Unreleased]` section, hand-written or not, when it inserts a new non-empty section whose version is not already in the file (`insert` returns early otherwise, lines 55-60).
- **c35 confirmed.** At the research-round tree, `codex:rescue` appeared at `config.md:489` and `hex-init/SKILL.md:541` as illustrative example values, and the critic pass also located it at `.agents/memory/hex.md:32`. No file called it a default. `config.md:72` said an unset adversary falls to the contract's per-tier default and named no skill. `nox-review` appeared only in `hex/CHANGELOG.md`, `adversary.md` ("the shipped example") and `DESIGN.md`. The working tree now names `nox-review` at those three places and warns that `codex:rescue` is write-capable and not an adversary.

## Sceptic corrections

Corrections for c04, c07, c10, c11, c13, c18, c19, c21, c24, c25, c28, c29 and c36 are stated under Findings. The rest:

- **c30 (refuted).** `models.md:52` said "the Agent tool has no per-spawn effort"; `hex-init/SKILL.md` (about 352 to 353, the critic pass says 353) said "takes no per-spawn effort". The Agent tool takes `effort` per call since 2.1.292, for non-fork sub-agents. It overrides frontmatter `effort`; `CLAUDE_CODE_EFFORT_LEVEL` beats both. Agent definitions still bind model and effort together. The text holds only for older versions or other harnesses.
- **c32.** Listed first as "confirmed as stated". The critic pass found that `test_log.py:236-245` patches `config._passwd_home` to raise, so it is probably not the leak. The stub rows are real (see Open items).
- **c34.** The two `hex-state.md` copies differ, not the same.

**c34 detail.** Both `hex-state.md` copies (user-level and repository) load in this repository's sessions. The user-level copy lacks the "In a hex project — one where `.agents/memory/hex.md` is found searching upward —" prefix, the line "Outside a hex project this paragraph does not apply: write no entry...", and the "a missing inbox is created with its `.gitignore` reading `*`" sentence in the Inbox line. Verified by a read-only diff of the two files.

**Staleness note.** Line references date from the research round. The working tree has since been edited, so these no longer match: `models.md:52`, `hex-init/SKILL.md` (c30 phrase now corrected), `config.md:72` and `:489`, `hex.md:32`, `hex-init/SKILL.md:541`, `publish.yml` (the grim `version:` input now reads `v0.17.0`; lines moved), `release.taskfile.yml:101`, `changelog.py:71` (the strip is now at line 63) and `opencode.py` lines. Unchanged and re-checked: `config.py:1475-1479` and `:1745`, `workspace.py:69-71` and `:99`, `hex-finalize/SKILL.md:10`, `test_log.py:236-245`, `nox-ci.yml:5-21`. Re-grep before editing.

## Open items

- **c32 source of the stub rows.** The real call log has 6 of 48 lines with model `stub-model-1`, duration 1.25 and cost 0.5 (values match `test_log.py:52-53`), timestamps 2026-11-27 07:57Z to 09:00Z. The only `conftest.py` (`nox/tests/contract/conftest.py`) redirects no state directory. The named test is probably not the writer, so another test or a manual run is. Needs a bisect before a fix is scoped.
- **c07 and the guard design.** Whether a skill-frontmatter hook covers sub-agent calls in practice is unverified. Test it before relying on it; otherwise ship guards in settings (hex-init or the grim `hook` kind) or in agent frontmatter.
- **c18 governance.** Whether the Linux Foundation move is in effect is unverified.
- **c36 and c25.** Nobody verified `gh attestation verify` on a non-image OCI artifact, or whether `opencode run --variant` is rejected at run time (needs a model call).
- **Changelog checks skipped** (GitHub API rate-limited): c03, c06, c12, c15, c20, c26.
- **Unverified by any agent** (critic pass): Copilot edit tool names against `Edit|Write`; whether permission rules match before or after a rewriting hook; hook writes under `.git` with the sandbox on; `grim lock` on a no-op run; whether a skill-readable session id equals the hook envelope's.
- **Summariser risk.** c05, c07, c09, c16, c37 came through a summarised fetch. Re-read the raw page before quoting them in a shipped file.

## Sources

Vendor documentation, fetched 2026-11-27 and mostly undated: code.claude.com/docs/en pages `goal`, `worktrees`, `workflows`, `permission-modes`, `sub-agents`, `skills`, `hooks`, `headless`, `ship-command.md`, `monitoring-usage`, `plugin-evals`; platform.claude.com pages on pricing, models overview, prompt engineering (Fable 5, Fable 5.2, best practices) and agent-sdk cost tracking.

Upstream: anthropics/claude-code `CHANGELOG.md`; agentskills.io/specification and agentskills/agentskills `GOVERNANCE.md`; obra/superpowers `RELEASE-NOTES.md`; github.com/openai/codex-plugin-cc; arxiv.org/abs/2610.01471; github.com/actions/attest and the GitHub attestations how-to.

Local tools: `claude` 2.1.332, `codex exec --help` 0.172.0, `opencode` 2.3.2, grim 0.16.1, grimoire docs at tag v0.17.0.

Repository files: the two workflows under `.github/workflows/`, `taskfiles/release.taskfile.yml` and `changelog.py`, `nox/src/nox/{config,workspace}.py` and `adapters/opencode.py`, `nox/tests/unit/test_log.py`, `nox/tests/contract/conftest.py`, `hex/hex-core/references/{models,config,finalize}.md`, `hex/hex-init/SKILL.md`, `hex/hex-finalize/SKILL.md`, `.agents/memory/hex.md`, `.claude/rules/hex-state.md`, `.agents/plans/plan_arcana_overhaul.md`.
