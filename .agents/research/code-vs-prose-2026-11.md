# Research: code versus prose as the carrier of orchestration mechanisms

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `retro-technology.md` (hook field names, `duration_ms`, grim hook status), `openspec-framework-analysis.md` (v1.6.0 facts, `/opsx:*` commands, line numbers), each in part
**Feeds:** adr_0022 (runtime stance), adr_0025 (spine), plan_arcana_overhaul Phases 0, 3 and 4
**Method:** 12 research workers (vendor docs, Anthropic and community plugin repos, agent suites, spec toolkits, hooks, permissions, cross-client, cross-platform), 1 synthesis, 8 sceptic checks of the load-bearing claims, then a lead premise check and a critic pass. Sources are live pages and repository files read on 2026-11-27. Most vendor pages carry no date, so "undated" means the fetch date applies. Web search was exhausted early, so there is almost no third-party commentary.

## Scope

Which mechanisms of the hex orchestration (state transitions, gates, routing, fan-out tallies, guards) should live in code (scripts, hooks, CLIs, workflow scripts) and which in prose (SKILL.md, rules). Covers the cost of code carriers (permissions, portability, attack surface) and the delivery paths (hooks, grim `hook` kind, plugin). Does not cover which Claude Code primitives exist in general, model routing, or the nox adapters.

## Direct answer

1. Anthropic's docs now sort instructions in two kinds. Prose in skills and CLAUDE.md is "non-deterministic", with "no guarantee" of compliance. A rule that must hold every time belongs in a hook, deny rule, test or CI.
2. The same docs keep prose for judgement: "Most of the time, you want Claude to decide." Scripts go on fragile, sequence-critical steps.
3. Field suites converge on one split: prose for judgement, small scripts for deterministic invariants, each printing one JSON object or one verdict line. Anthropic's own newest multi-agent plugins compute tallies and loop verdicts in code.
4. No study isolates the same rule in a hook versus prose. The case rests on vendor guidance and field reports.
5. Code carriers cost real things: permission rules for unattended runs, silent hook failure (fail open by default, silent on Windows), wrong script copy in linked worktrees, attack surface, and cross-client reach.
6. Prose gates can vanish after compaction. A loop cap past the re-attach cut turned a limit of 5 into 18 fix rounds. Halts and caps belong early in a file or in code.
7. Hex has about 13 mechanisms that are pure computation (inventory below). They are the candidates. Judgement steps stay prose.
8. This undermines `hex/DESIGN.md:344-346` (no workflow engine or hook stack) and round 23 "the client is the runtime" (`:2463`). Round 24 (`:2499-2504`, one script) is confirmed and now has precedent.

## Findings

Verification labels: **sceptic-confirmed** (an independent check re-read the source), **worker-read** (one worker read the primary source), **single source**, **unverified**.

### A. Vendor guidance

- **Must-hold rules go to hooks.** best-practices: "If something has to happen every time, make it a hook, a deny rule, or a managed setting." skills page: "Claude skipped a rule that must hold every time: move the rule into a hook." plugins/components: add it "as a hook rather than a skill". The best-practices page also says prompt and agent hooks "aren't deterministic". Undated; Claude Code at or above 2.1.332 (2026-11-25). Sceptic-confirmed. Nuance: deny rules and managed settings are named only on best-practices.
- **Skill authoring guide supports scripts for fragile steps.** "Prefer scripts for deterministic operations"; scripts are "more reliable than generated code", save tokens and time, "ensure consistency". Low freedom ("run exactly this script") for steps where "a specific sequence must be followed". Scripts run through bash and only their output enters context. Undated; worker-read.
- **Harness assumptions go stale.** "Every component in a harness encodes an assumption about what the model can't do on its own" (2026-03-24); a context-reset scaffold "had become dead weight" on a later model (2026-04-08). Quotes are as reported by a summariser. Structure still pays off when a task exceeds what the model does alone. Worker-read, pre-window.
- **Measured vendor numbers are modest and old.** Programmatic tool calling: tokens 43,588 to 27,297 (-37%), accuracy +2.9 and +4.7 points on two benchmarks (2025-11-24, internal). Code execution over MCP: 150,000 to 2,000 tokens in one example (2025-11-04, one illustration). A 16-agent compiler build succeeded through an external near-perfect verifier and CI, not prose (2026-02-05, one project). All worker-read.
- **Indirect reliability evidence, all pre-window, abstracts only.** IFScale (2025-07-15): 68% at 500 simple keyword instructions, not procedure prose. pass^k (2026-01-09): 75% per trial over three trials is about 42%. StateFlow (2024-09-14): +13% and +28% success on older models.

### B. Code as the carrier in Anthropic and field suites

- **claude-security** (plugin 0.13.1, 2026-11-24): `workflows/scan.js` has 3,412 lines, phases Inventory, Research, Sweep, Panel, plus about 100 Python helpers. `jobs/scan-codebase.md:9`: "Never stand in for the workflow by dispatching researchers and verifiers yourself ... the workflow's code computes the verification tally". Sceptic-confirmed.
- **math-proof/siege** (2026-09-30): `scripts/ledger.py`, 662 lines, standard library only, makes "the four mechanical decisions of the round loop ... that should not depend on a model's judgment" and prints one verdict line. The orchestrator acts on its first word (WAVE, CONCLUDE, RETRY, TAIL). Frontmatter allow-lists only `Bash(python3 ${CLAUDE_SKILL_DIR}/scripts/ledger.py *)`. Sceptic-confirmed.
- **Scale of code in official plugins.** About 15 of 43 plugins in `claude-plugins-official` ship code. `anthropics/skills`: 11 of 19 skills ship code (73 `.py` files). The Office skills treat script output as the gate ("errors_found exits 0, so never treat a clean exit as a clean workbook"), and code there grew in November 2026. The `office/` tree is copied three times with identical blob hashes, so a fix needs three edits. Worker-read, file-extension tallies.
- **GSD Core** (v1.23.0, 2026-11-23): about 29 hook files, a `gsd-tools` CLI. ADR-3473 (2026-08-25) "Enforcement by Construction" and ADR-3180 "Prose is not a lifecycle signal". Counter-signal: ADR-0174 (2026-05-23) retired a second runtime that cost about 120 files of scaffolding. Worker-read.
- **compound-engineering** (v3.38.3, 2026-11-23): 38 prose skills, no hooks, about 50 bundled scripts (finding dedup and gates, worktree workspace, cross-model peer runner). Its rule: a bundled script is right "when the glue is deterministic and annoying"; "if a capable model with live --help still ships the wrong command, the skill must give the command"; "Do not reduce visible line count by creating a hidden cross-skill state machine". PR #1611 deleted a heuristic detector in favour of a stated goal. Worker-read.
- **Superpowers** (7.0.2): one hook, seven small bash helpers. It removed a Codex SessionStart hook in 6.1.0 ("Codex reliably triggers skills on its own"). Spec Kit now ships every script in three twins (bash, PowerShell, Python) and a YAML workflow engine, yet its mandatory extension hooks are still run by the model reading YAML. OpenSpec 2.2.0 keeps a large deterministic core (validator, merge, archive) but its archive skill now has the agent merge inline. BMAD v7 preview uses PEP 723 scripts run with `uv run`. Worker-read.
- **Pattern.** Scripts print one JSON object or one verdict line and own state or invariants. Heuristics are removed or left to the model. Medium confidence (synthesis of the above).

### C. Compaction and size

- After compaction Claude Code re-attaches each invoked skill, keeping its first 5,000 tokens; all re-attached skills share 25,000 tokens, filled from the most recent, so older skills can drop out entirely. Sceptic-confirmed (skills page).
- Superpowers v7.0.1 (2026-10-21): the same cut at 20,000 characters (about the same size) dropped a limit that sat late in a skill; subagent-driven development "ran 18 fix rounds on one task" against a limit of 5 (issue #2481). Fix: move content to `references/` and add a test failing when a `SKILL.md` reaches 20,000 bytes. Worker-read. The release notes do not cite the token figures.

### D. Hook contract (Claude Code up to 2.1.332)

- 34 to 36 events documented. Exit 2 blocks PreToolUse, UserPromptSubmit, Stop, SubagentStop, PreCompact and others. Exit 2 does not block PostToolUse, PermissionRequest, SubagentStart or SessionStart. `additionalContext` works on SessionStart (including the `compact` matcher) and PreToolUse (2.1.9). Sceptic-confirmed.
- **Fail open.** A timed-out or crashed PreToolUse command or HTTP hook does not block. `onFailure: "block"` (2.1.295, 2026-10-08) changes that; `mcp_tool` needs 2.1.328. It has no effect on Stop, SubagentStop, TaskCompleted, TeammateIdle or async hooks. Docs: "don't count on a stalled hook to act as a gate". Sceptic-confirmed.
- **Subagents.** Settings, managed and plugin hooks run inside subagents; tool events carry `agent_id` and `agent_type` (`agent_id` needs 2.1.310 or later). Sceptic-confirmed.
- **Worktrees.** After EnterWorktree, `CLAUDE_PROJECT_DIR` stays the main checkout. A maintainer: "This is currently intended"; use the stdin `cwd` field. Issue anthropics/claude-code#87890 (opened 2026-08-19, open, updated 2026-11-26). Sceptic-confirmed. Caveat: `cwd` also follows a Bash `cd`, so it is not a stable session root.
- **Windows.** Hook commands run through Git Bash; an unparseable command exits 127, treated as non-blocking (#109103, open, 2026-11-25). The reporter later corrected the count: failures appear in the session transcript, so the gap is visibility. `commandWindows` is ignored (#90122, closed by a stale bot). Native Windows has no sandbox. Worker-read.
- **Hook input and decisions.** A JSON deny counts at any exit status (`hooks.md:264-265` as cited in the critic pass); a guard's own cwd is the payload directory, so it must read the envelope `cwd`. Critic pass, read not run.

### E. Permissions decide unattended use

- `allowed-tools` grants only for the invoking turn and clears at the next message. It is ignored for Bash commands containing `git` only when the closest repository looks bare. Sceptic-corrected (see below).
- `-p` (2.1.302 or later) denies unapproved calls. Auto mode drops broad interpreter rules such as `Bash(python3 *)` and keeps narrow ones. Compound commands need every part allowed. Allow rules do not match past a non-safe env assignment. Rules are textual: `git -C . push`, a full path and `sh -c` evade them. Worker-read, permissions and permission-modes docs.
- Since 2.1.325 (2026-11-13), `/loop` and scheduled tasks ask before a skill that declares `allowed-tools` or `hooks`, unless `Skill(name)` is in `permissions.allow`. Sceptic-confirmed.
- `${CLAUDE_SKILL_DIR}` substitutes in skill text and in `allowed-tools` Bash rules. Repo fact: `hex/hex-retro/SKILL.md:41` calls `python3 <skill dir>/scripts/retro.py` with no allow rule.

### F. Delivery paths for always-on gates

- Outside a plugin, a skill ships only skill-frontmatter hooks, active after the skill is invoked and removed on exit, `/clear` or `/resume`. Plugin agent files ignore `hooks`, `mcpServers`, `permissionMode`, `initialPrompt`. Skill-frontmatter hooks are not documented to cover subagent tool calls. Sceptic-corrected and lead premise check.
- **grim hook kind.** Added 0.15.0 (2026-10-23), experimental. Four events: PreToolUse, PostToolUse, SessionStart, Stop. Disarmed behind `[options.experimental] hooks = true` plus per-workspace consent. Claude arms at global and project scope; Codex, Copilot and Qoder at global scope only; other clients decline. Not runtime-tested. Sceptic-corrected.
- Codex ignores a hook's `ask` (`projection.rs:197-216`); `ask` works on Claude and Copilot. An older grim refuses a whole bundle with a hook or settings member (exit 65). Critic pass, source-read.
- Cross-client: no hook standard exists. Agent Plugins 1.0 leaves hooks out of the portable core. Codex, Copilot and Cursor imitate Claude's JSON and exit-2 shape. `scripts/` is recognised by agentskills.io, Codex, Copilot, Cursor, Gemini/Antigravity and OpenCode. Only Copilot enforces `allowed-tools`; no client interprets `compatibility`. Codex docs: "Prefer instructions over scripts unless you need deterministic behavior or external tooling." Medium confidence, mostly undated docs.

### G. Costs of code carriers

- **Security.** arXiv 2610.19264 (2026-10-13): of 6,309 skills, about half can execute shell and 59% of those declaring pre-approved tools understate what their bundle can do. Worker-read, abstract level. Other 2026-10 and 2026-11 supply-chain figures (arXiv 2611.30932, 2610.33489, 2611.30913) are abstract-only and not verified.
- **Windows.** `python3` exists on native Windows only through the Python install manager; the `py` launcher is deprecated since 3.14. uv with PEP 723 solves interpreter and dependency floors, but its `uv run --script` shebang does not work on Windows. Git for Windows is now optional, so the Bash tool may be absent. Worker-read.
- **In-repo.** Retro ledger entries record a lock fd inherited by a build daemon that deadlocked the next run (fixed) and an exit 127 read as failure from E2BIG (deferred): `.agents/retro/ledger/hex-core-flock-fd-inheritance.json`, `hex-core-exit-127-e2big.json`. Two entries, one owner: anecdotal.
- **In-repo test gap.** `hex/hex-retro/scripts/retro.py` is 1,712 lines, standard library, Python 3.11 or later, with an 8-case `selftest` (lines 1636-1658). `.github/workflows/` holds only `nox-ci.yml` and `publish.yml`, so nothing runs it. Worker-read.

### H. Inventory of pure computation in hex (candidates for code)

Worker-read against the repo at `da5ee2c`. Line numbers are as cited by the worker; `finalize.md`, `forge.md`, `config.md`, `memory.md`, `protocol.md`, `adversary.md` and `worktree.md` are under `hex/hex-core/references/`; `hex-state.md` is `hex/hex-state.md`. The ten rows group the 13 mechanisms.

| Mechanism | Where | Code share |
|---|---|---|
| Plan State machine, done-marking (field bug 17, `hex/CHANGELOG.md:22`) | `hex-plan/SKILL.md:241`, `hex-execute/SKILL.md:89,227`, `hex-finalize/SKILL.md:441` | transitions, header write; convergence is judgement |
| Discussion State and edit lock | `hex-discuss/SKILL.md:188-198,302-349`; `hex-state.md:13-15` | find untracked or modified `active` artifacts; park vs hand-off is judgement |
| Backup ref armed or inert | `finalize.md:300-330`; `hex-state.md:17-18` | all |
| Re-entry routing (C-818, "no state file") | `finalize.md:460-505` | all routing over ref, rev-parse, ls-remote, PR, run |
| Six pre-flight halts | `finalize.md:677ff` | halts 1 to 6; target choice is judgement |
| Forge detection and command map | `forge.md:21-42,131ff` | all |
| Config merge and 7 checks; pointer resolution | `config.md:222-,384-`; `memory.md:9-26` | all |
| hex-loop paste-size check and error rows (a) to (u) | `hex-loop/SKILL.md:373-381,441-461` | about 19 of 21 rows; (j) and (d) need judgement |
| Worktree create, merge order, remove; liveness timers | `worktree.md`, `protocol.md:349`, `adversary.md:64-107` | create, order, remove, timers; conflict resolution and stall-vs-slow are judgement |
| Retro capture write | `hex-state.md:20-23` | tmp-then-rename write |

## Sceptic corrections

Corrections on ledger.py (one verdict line), `onFailure`, the 37% figure, the Windows 127 count, the Superpowers token source and grim hook scope are applied in Findings B, A, D, C and F.

- **"bin/ is plugin-only and absent from Bash"** (synthesis claim 7): wrong in part. A plugin's `bin/` directory IS on the Bash tool PATH while the plugin is enabled. `${CLAUDE_PLUGIN_ROOT}` is plugin-only and is not in the Bash-tool environment; it is substituted inline in skill and agent text and exported to hook, stdio MCP and LSP processes.
- **"allowed-tools ignored for any command containing git"**: it applies only when the closest repository at or above the working directory looks bare (HEAD beside refs, or commondir), or the command cannot be parsed.
- **Skill-frontmatter hooks inside subagents**: not documented. Guards ship at settings level (written by hex-init or the grim `hook` kind) or in agent frontmatter. Sub-agents always lose `Workflow` and `ScheduleWakeup`.
- **Earlier research**: `retro-technology.md` claimed no duration field in any event and wrong PostToolUseFailure fields. `duration_ms` has existed since 2.1.119; the fields are `error` and `is_interrupt`; its grim-hook part is obsolete. `openspec-framework-analysis.md` is v1.6.0; OpenSpec is now v2.2.0 and installs skills only. The code-versus-prose split it describes still holds. Stale but not superseded here: `discuss-anthropic.md`, `harness-capability-landscape.md` (no script or hook axes), `nox-tech-tooling.md` (`py` launcher), `semaphore-containment-portability.md` (no Windows, no `CLAUDE_CODE_TOOL_MEMORY_LIMIT`), `rule-artifacts-grim.md` (hook half obsolete), `discuss-skills-field.md` (command names).
- **Decision records**: C-818 "no journal file" (`finalize.md:462`) stays sound; git-as-state is what a CLI would compute over. adr_0019's hook follow-up trigger ("once grim's hook kind ships") has fired.

## Open items

- No A/B measure of hook versus prose compliance. Needs `claude plugin eval` (2.1.269 or later; four deterministic graders, no custom-code graders) or `claude -p` transcript runs.
- grim hook runtime behaviour on 0.17.0, including the consent command, is untested. Check in a scratch project.
- Whether `allowed-tools` applies inside forked or subagent skills is unverified.
- Unverified by anyone: whether a skill-readable session id equals the hook envelope's, whether permission rules match before or after a rewriting hook, hook writes under `.git` with the sandbox on, Copilot's edit tool names against an `Edit|Write` matcher.
- `python3` visibility in Git Bash on Windows is unknown; the local Windows rig can check it.
- A report of push refspecs being mangled has no source in any issue or ledger entry. Treat as unverified.
- Vendor pages are undated and a summariser paraphrased some quotes. Re-read raw pages before citing them in an ADR.

## Sources

- Claude Code docs (undated, fetched 2026-11-27): https://code.claude.com/docs/en/ best-practices, skills, permissions, permission-modes, sandboxing, hooks, plugins/components, plugins-reference, plugin-evals, setup; changelog at https://github.com/anthropics/claude-code (2.1.295, 2.1.325, 2.1.328, 2.1.332); issues 87890, 109103, 90122, 99008.
- Agent Skills: https://platform.claude.com/docs/en/agents-and-tools/agent-skills/ (overview, best-practices); https://agentskills.io/specification.
- Anthropic posts: https://www.anthropic.com/engineering/code-execution-with-mcp, /advanced-tool-use, /research/harness-design-long-running-apps, /research/managed-agents, /research/building-c-compiler, /research/demystifying-evals-for-ai-agents.
- Plugins and suites: https://github.com/anthropics/claude-plugins-official, https://github.com/anthropics/skills, https://github.com/obra/superpowers, https://github.com/open-gsd/gsd-core, https://github.com/EveryInc/compound-engineering-plugin, https://github.com/github/spec-kit, https://github.com/Fission-AI/OpenSpec, https://github.com/bmad-code-org/BMAD-METHOD.
- Cross-client: https://agent-plugins.org; Codex, Copilot, Cursor, Antigravity and OpenCode hook and skill docs; grim: https://grimoire.rs/hooks.html and the v0.15.0 release.
- Papers: arXiv 2507.11538, 2505.16944, 2505.06120, 2403.11322, 2610.19264. Python on Windows and uv: https://docs.python.org/3/using/windows.html, https://docs.astral.sh/uv/guides/scripts/.
- Repository: `hex/DESIGN.md:226-227,344-346,2463,2499-2504`; `hex/hex-retro/SKILL.md:41,60`; `hex/hex-retro/scripts/retro.py`; `hex/hex-core/references/finalize.md`; `.agents/retro/ledger/`; `.github/workflows/`.
