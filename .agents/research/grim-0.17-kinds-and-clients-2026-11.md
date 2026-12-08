# Research: grim 0.17.0 artifact kinds, the client matrix, and carrying a code-backed suite

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `rule-artifacts-grim.md` (hook half only: its hook findings, its recommendation and the 0.12.1 CLI note; the rule half still holds)
**Feeds:** plan_arcana_overhaul Phase 4 (hex-guard, hex-permissions settings package, workflow carrier), Phase 5 (always-on rule, agent files), Phase 7 (`grim.requires`, bundles, publish); the re-ruling of "enforcement need not be Claude-only"; the "Upstream asks for grimoire" list
**Method:** Two tracks. GR1 (kinds, client matrix): 11 research workers, 1 synthesiser, 8 sceptics. GR5 (carrying a code-backed suite): 12 workers, 1 synthesiser, 8 sceptics. Sources: a local checkout of grimoire at tag v0.17.0 (docs, source, CHANGELOG.md), Claude Code docs fetched 2026-11-27, the lead's condensed ledger with its premise check (37 sceptics) and critic pass. Nothing was run on 0.17.0; the local CLI is 0.16.1. Verification is by reading source and docs.

## Scope

What grim 0.17.0 (released 2026-11-24) can carry for arcana: the eight kinds, which of the 19 client targets honour each, and how each carrier fits a stdlib Python CLI, guard hooks, permission rules, agent definitions, workflow scripts and an always-on rule. Field-level contracts (GR2) and packaging drift (GR3, GR4) are out of scope.

## Direct answer

- grim has eight kinds: skill, rule, agent, mcp, bundle (stable track), and hook (0.15.0), settings (0.16.0), mod (0.17.0), all three experimental ("may change in any minor release").
- Hooks are not portable. They arm on Claude Code at project and global scope, and on Codex, Copilot and Qoder at global scope only. The other 15 targets decline.
- Hooks fail open. `hooks.md:15-18`: "Hooks are workflow automation, not a policy control... For enforcement, use your client's managed settings." A deterministic guard needs a fail-closed second layer.
- No hook can inject context at SessionStart. The always-on rule stays the carrier for hex state.
- Exec bits are lost on registry installs, so the CLI is called as `python3 <path>`. No variable names a sibling skill or the workspace root, so the path is found at run time.
- Workflow scripts have no carrier, by policy. A mod cannot place files in `.claude/workflows/`.
- `requires` (0.16.0) is the sanctioned composition route: one skill ships the CLI; hooks, agents and rules depend on it.
- The agent kind reaches 12 targets but needs literal model names and per-vendor keys. That conflicts with the capability-class rule in `hex/DESIGN.md` unless a build step renders them.
- Upgrade the local CLI to 0.17.0 before testing.

## Findings

Labels: first-hand (a worker read source or doc), sceptic-confirmed (a second agent re-read it), single source, unverified. Version is v0.17.0 unless stated.

### Releases and kinds

1. Hook 0.15.0 (2026-10-23), native `grim-hook` launcher 0.15.1 (2026-10-28), settings and `requires` 0.16.0 (2026-11-17), 0.16.1 (2026-11-19), mod 0.17.0 (2026-11-24) (CHANGELOG.md:8-310). First-hand. The 0.11 baseline had ten clients and five kinds.
2. The matrix has 19 rows: 18 clients plus the vendor-neutral `agents` pool (clients.md:53-71; upgrading.md:335-347). First-hand.
3. `grim build` infers the kind in this order: SKILL.md, hook.toml, mod.toml, `*.toml` (bundle), `*.md` (rule). Agent, mcp and settings are never inferred and need `--kind` (build.rs:159-194). A hook directory that also holds a SKILL.md builds as a skill. Exit 65 bad artifact, 64 reserved tag, 78 bad config or bundle TOML. First-hand.
4. Limits: skill name `[a-z0-9]+([.-][a-z0-9]+)*` at most 64 characters, description at most 1024; skill pack 512 MiB, 10,000 files, 50,000 nodes, depth 64; mod 16 MiB, 2,000 files, depth 16, JS and TS only (mod_manifest.rs:32-55); settings 64 KiB; bundle 512 members. First-hand. No generated hook schema file exists; the hosted URL was not fetched.
5. A skill whose root holds a `.claude-plugin` entry is refused (exit 65, `skill-plugin-manifest`, BREAKING in 0.17.0; CHANGELOG.md:31-32). Cure: list it in `.grimignore`. Sceptic-confirmed.

### Client matrix

6. Hook reach: vendor.rs:868-890; hooks.md:349-376; vendor_codex.rs:691 (`ConfigScope::Project => None`); hook_registrar.rs:490 (`HOOKS_WINDOWS_VERIFIED = [Claude]`). Sceptic-confirmed. Qoder has never been seen firing. Codex skips a hook silently until a human approves it in `/hooks` (`client-trust-pending`, json-interface.md:825); grim cannot observe the approval.
7. Rule reach: native on Claude, Cursor (`alwaysApply`), Copilot (`applyTo`), Kiro (`inclusion`), Antigravity, Qoder; degraded on OpenCode and Junie (Junie project scope only); declined on 11 (Codex, Gemini, Zed, Amp, Cline, Droid, Goose, Warp, OpenClaw, Kilo, agents). Declines log at debug level only (installer.rs:1160-1170). Sceptic-confirmed.
8. Agent reach: 12 targets render agents (Claude, OpenCode, Copilot, Codex as TOML, Cursor, Junie, Gemini, Antigravity, Droid, Goose with name, description and model only, Kilo, Qoder); 7 decline (Kiro, Zed, Amp, Cline, Warp, OpenClaw, agents). First-hand.
9. Settings: project scope on Claude only; 12 other hosts global only (settings.md:415). Mod: Claude and OpenCode only. MCP: plain stdio reaches about 15 clients; a `${VAR}` makes Zed, Junie, Antigravity, Warp and Qoder skip the server (mcp-servers.md:212-233, documented only). Hook, settings and mod each need an `[options.experimental]` flag (config only, default off) and, at project scope, workspace consent; every mod needs workspace consent, at both scopes (mods.md; stability.md:530, 585, 610).

### Hooks

10. Three gates arm a hook: `[options.experimental] hooks = true`; for project scope a consent record at `$GRIM_HOME/consent/<workspace-key>.json` (keyed by path, so each worktree consents separately; global scope is always consented); client capability. With no terminal nothing arms and the exit code is 0. `--trust-workspace` arms for that run only. A path-sourced hook never arms (policy.rs:46-52, 411). Sceptic-confirmed.
11. Contract: the client runs `grim-hook <client> <event> <root>`. Canonical events: PreToolUse, PostToolUse, SessionStart, Stop (event.rs:20-30). Stdin envelope carries `event`, `client`, `scope`, `cwd`, `session_id`, `tool{name,input}`, `raw`. Answer: `decision` (allow, deny, ask, none), `reason`, `context`, `updated_input`. Tiers: mutator, gatekeeper, observer. Matcher is an exact name or `A|B` (other globs build and never arm; `Bash` also selects `BashOutput`). Timeout 1-3600 s, default 30. No mutator on a Bash-selecting matcher. First-hand.
12. Payload files arrive mode 0644. A handler uses `argv = ["python3", "${GRIM_HOOK_DIR}/x.py"]`; `grim build` refuses a first argv token that is a payload file (exit 65, `HookError::PayloadNotExecutable`; hook.rs:771-775, 1118-1122; manifest.rs:124-129). Handler cwd is its payload directory (`hooks.md:176`), so it must use the envelope `cwd`, which follows Claude's `cd`. The env allowlist has 9 entries, none the workspace root (envelope.rs:84-105). Sceptic-confirmed.
13. Fail-open: a gatekeeper that crashes, times out, prints non-JSON or cannot be spawned is withheld; the launcher exits 1, never 2 (hooks.md:268-270, 300, 311-317). Claude proceeds with a non-blocking error (a PowerShell hook on Windows blocks); Codex proceeds; Copilot denies. A JSON deny on stdout counts at any exit status (`hooks.md:264-265`), so a handler that catches every error and prints a deny closes all but timeout, a missing interpreter and launcher faults. grim does not write Claude's `onFailure: "block"` (2.1.295+). Tamper: an agent can edit `.claude/settings.local.json`, set `disableAllHooks` or delete `$GRIM_HOME/hooks/dispatch.json`; all fail open ("tamper-evidence, not tamper-resistance"). Sceptic-confirmed from docs; not code-verified.
14. SessionStart: gatekeeper and mutator tiers are invalid there (build exit 65), and observer output including `context` is dropped (pipeline.rs:~769-802; event.rs:93-130). Upstream `adr_hooks_support.md:1311`: "No v1 hook can reach it today". Sceptic-confirmed; nothing run.
15. Stop: a gatekeeper deny projects to `decision: "block"` on Claude (live-confirmed on 2.1.283, upstream ADR) and Codex (source only). For Copilot code and docs disagree; Qoder has none (projection.rs:156-217, 398-406). The handler must read `raw.stop_hook_active`; the client caps a block loop at 8. Whether `raw` carries that field is unverified.
16. Codex ignores a hook's `ask` (projection.rs:197-216; Codex docs "parsed but not supported yet"); `ask` works on Claude and Copilot. Critic pass, source read.
17. Sub-agents: Claude fires settings-level hooks inside sub-agents (`agent_id` only in `raw`, 2.1.310+); skill-frontmatter hooks are not documented to cover sub-agent calls; workflow agents are inferred, not read; Codex sub-agent hooks carry the parent session id, Claude's is unverified. Whether a linked worktree reads the main checkout's `settings.local.json` hooks is unverified.
18. Native-only events (`<vendor>.event`) are skipped as "not dispatchable in v1" (hook_registrar.rs:2442): no UserPromptSubmit, PreCompact or SubagentStop through grim.
19. Hooks are never exported: `grim export plugin` and `export marketplace` omit hooks, settings and rules and carry at most one mod (commands.md:3419-3439; family.rs:162-189). No overlay for hand-written `hooks/hooks.json`, `bin/` or `workflows/`. Sceptic-confirmed.

### Settings, agents, skills, rules

20. Settings for Claude: `permissions.allow|deny|ask`, `defaultMode`, sandbox lists, model, effortLevel; no `env`, `hooks` or `enabledPlugins` (exit 65; vendor_claude.rs:210-284). Project scope writes `.claude/settings.local.json`, never `settings.json` (settings.md:532), only after consent; without consent it writes nothing and exits 0 (settings.md:69, 76). Strings are literal, sets merge, uninstall removes its own elements. Sceptic-confirmed.
21. `claude -p` starts a workflow only with a `Workflow` or `Workflow(<name>)` allow rule or a mode or hook that approves it; workflow sub-agents use the session's permission rules (code.claude.com/docs/en/workflows). Sceptic-confirmed. `Bash(python3 *scripts/tool.py *)` is inferred and needs a trial. A `*` before the subcommand draws a startup warning and matches any path; a Bash rule misses `git -C . push`, a full path and `sh -c` (critic pass).
22. Agent kind: one `.md` per agent; `model` passes verbatim, no alias translation (agents.md:228); no canonical effort field. The `claude.*` registry lifts and type-checks 14 keys: model, tools, disallowed-tools, permission-mode, max-turns, skills, memory, background, effort, isolation, color, initial-prompt, auto-compact-window, omit-claude-md (vendor_claude.rs:124-205). A bad literal exits 65; a misspelled key warns and drops. Other vendors use their own keys (`codex.reasoning-effort` and similar). Not carried: `mcpServers`, `hooks`. Sceptic-confirmed. `omit-claude-md` needs 2.1.271+; its semantics are unverified.
23. A rule's sibling support directory, and any agent-directory file except README.md, logo.png, logo.svg, fails build with exit 65 since 0.16.0 (CHANGELOG.md:96-97; artifacts.md:396-398, 473-476). Sceptic-confirmed.
24. Skill pack: the whole tree including `scripts/` and dotfiles; symlinks skipped silently (skill_package.rs:808-841); default ignore list of 20 cache entries, not `tests/`; per-artifact `.grimignore` since 0.14.3, shipped and counted toward drift; a CLI write into its own installed skill directory marks the skill modified and `update` then refuses without `--force` (content_hash.rs). Install roots: `.claude/skills/<n>/` for Claude, shared `.agents/skills/<n>/` for most others. First-hand.
25. Exec bit: every pack path writes `0o644` (skill_package.rs:600-605); extraction is `std::fs::write` with no chmod (materializer.rs:94); guides/agent-hooks.md:161 agrees. Sceptic-confirmed. A local path install may keep the bit (client_target.rs:1602) and hide the loss.
26. Any reserved `<client>.*` metadata key makes grim re-serialize SKILL.md for every client. Claude gets keys lifted to native fields; others have all namespaced keys stripped (render.rs:266-316, 582, 620-649; vendor.rs:1182). So `claude.disable-model-invocation` on hex-core and hex-init is lost on Codex, Copilot, Cursor and the rest, and those skills become model-invocable there. Sceptic-confirmed.
27. Rule scopes: no deduplication across scopes (scopes-and-clients.md:12-16). The shadow warning fires only project to global and only for grim-recorded copies (installer.rs:650-697). Claude loads both copies. A rule without `paths:` is always on. Install `hex-state.md` at one scope.

### Dependencies and carriers

28. `grim.requires.<table>.<name>` in frontmatter metadata (skill, rule, agent); `[requires.<table>]` in hook, mod, mcp and settings documents; `[bundles]` for bundles. A requires tag is a semver range (`:1` is `>=1.0.0 <2.0.0`; `:0` floats across 0.x); a bundle member tag is literal, so `hex.toml`'s `:latest` members float until `grim release --pin`. A consumer below 0.16 writes a lock without dependencies and no warning (observed on 0.15.1 only). The docs put the first dependency-bearing release under a new major. A relative `requires` is refused from a path source, and arcana consumes `./hex/...` path sources (`grimoire.toml:8-21`). Sceptic-confirmed.
29. An older grim refuses a whole bundle with a settings or hook member (exit 65, nothing installed; stability.md, 0.15.1 column) and exits 78 on a lock that declares one. On 0.17 with flags off the members decline at exit 0 and the skills install. Critic pass, source read.
30. Workflows: clients.md:772-775 "Workflows (`workflows/*.js`) ... grim adds no code of its own to a client". A mod renders only under `.claude/mods/<binding>/` (mod_render.rs:72-90). Claude loads saved workflows from `.claude/workflows/` (nested up to the repo root), `~/.claude/workflows/` or `$CLAUDE_CONFIG_DIR/workflows/`, or a plugin's `workflows/`. Sceptic-confirmed. Options: a CLI copy step (outside grim's lock), a hand-built plugin, or launch by path (unverified). Critic pass: `agent()` has no `cwd` option; a workflow script has no shell or file access; a script outside the project needs a `Read` rule.
31. MCP is no better a carrier than shell calls: the descriptor command is copied verbatim, registry-only, not consent-gated (mcp.rs:141-171); grim hooks cannot call MCP tools. Single worker.
32. Path discovery: `${CLAUDE_SKILL_DIR}` is substituted only by Claude, only in SKILL.md and `allowed-tools` (code.claude.com/docs/en/skills). A hook that needs the CLI vendors a copy or probes `$CLAUDE_PROJECT_DIR` (inherited, inferred), envelope `cwd`, `git rev-parse --show-toplevel`, then skill roots.
33. `grim install --locked` checks `declaration_hash` only (commands.md:34-56); `git diff --exit-code` misses untracked files; hooks cannot be path sources (agent-hooks.md:215); `grim lock` keeps pins since 0.16.0. Critic pass.
34. Upstream: no Unreleased section, no graduation date for hook, settings or mod. Open hook issues: #168, #171 (lazy disarm), #173 (serial gatekeepers time out), #174 (double fire), #247 (Windows), #86 (full env inherit); PR #403 (PATH dispatch, `grim-sdk`) unmerged on 2026-11-26. Single worker via `gh`.

## Sceptic corrections

- "Hooks via grim are portable" (owner premise): false. 4 of 19 targets, project scope on Claude only.
- Hook gates (partly): the flag lives in the scope's own grimoire.toml; global scope needs no consent and writes no record; `grim add` and `grim hook allow` also record consent; the record moved from `$GRIM_HOME/hooks/consent/` in 0.17.0 and is asked again once.
- Four events (partly): `event.rs:10-15` says other vendor moments are reachable through a `<vendor>.event` override, but the registrar skips them (hook_registrar.rs:2442). Treat them as unreachable; practice per vendor is unverified.
- Rule reach (partly): the debug-only decline has one exception, a single warning when no selected client can host the rule (installer.rs:479-485). The clients.md legend says declined cells "warn, skip, and write nothing"; the code logs at debug.
- Agent registry (partly): Qoder installs Claude's format but lifts nothing; `claude.*` keys are dropped there. Other clients get `model` verbatim and effort only through their own keys.
- No workflow carrier (partly): a mod writes `src/**`, `.claude-plugin/plugin.json` and `hooks/hooks.json`, not only `src/`. Still no path to `.claude/workflows/`.
- Codex hook cell: the matrix shows a plain tick; the code is global only.
- Workflow allow rule: not strictly required. A mode, hook allow or host approval also starts a workflow; deny and ask rules and `dontAsk` still apply.
- Counts: GR5's digest said "4 of 18" and "14 decline"; correct is 19 rows, 15 decline. GR5 listed Copilot among Stop blockers; the ledger says code and docs disagree, and the ledger wins. GR1 rated the exec-bit loss medium; GR5's sceptic confirmed it from code.
- Premise check: sub-agents always lose `Workflow` and `ScheduleWakeup`; skill-frontmatter hooks are not documented to cover sub-agents, so guards ship at settings level or in agent frontmatter. at HEAD `publish.yml` installs grim v0.11.1 (the working tree is being edited).

## Open items

- Nothing ran on 0.17.0. Check in a scratch directory: exit 78 for settings without `--kind`, parse failures for unquoted metadata scalars or a list-valued `tools`, exec-bit loss.
- Probe hook against a local `registry:2`: whether `raw` carries `stop_hook_active`; whether a native `claude.event` SessionStart gatekeeper can project context; whether `python3` and `CLAUDE_PROJECT_DIR` reach hook children; whether a skill-readable session id equals the envelope's.
- Whether `Bash(python3 *scripts/tool.py *)` matches both install roots; whether the Workflow tool accepts a script path; whether Claude's sandbox blocks writes to `.claude/workflows` (search snippet only).
- Codex and Copilot live deny and Stop; Copilot edit tool names against `Edit|Write`; permission rules before or after a rewriting hook; hook writes under `.git` with the sandbox on; `grim lock` on a no-op run.
- grimoire#26 (install-time capability templating): no code surface found; the issue was not read. The hook vendor survey expired 2026-11-14. `harness-capability-landscape.md` (grim and #26 sections) is stale and not in the supersession row.
- Decisions touched (ADR bodies read by title only): `hex/DESIGN.md:355` (worker definitions not shipped as agents; premise weakened), `:651` (rule reach "Claude, Cursor, Copilot, Kiro" stale), `:345` (portability vs hook enforcement), adr_0001 (the #26 bake has no landing spot); adr_0008 C-719 and the rule carrier are confirmed.
- Upstream asks, in GR5's order: (1) workspace root and required-artifact directories as `GRIM_HOOK_*` variables; (2) observer context at SessionStart; (3) a per-entry fail-closed option; (4) keep the exec bit when packing; (5) workflows through a mod; (6) an export overlay; (7) `grim status` flags a same-name rule at the other scope; (8) document the pack caps and symlink skip, fix the Codex Hook cell and `settings.md:52`.

## Sources

- grimoire at tag v0.17.0: https://github.com/grimoire-rs/grimoire. Docs under `docs/src/content/docs/`: `hooks.md`, `clients.md`, `settings.md`, `agents.md`, `artifacts.md`, `vendor-metadata.md`, `upgrading.md`, `stability.md`, `commands.md`, `mods.md`, `mcp-servers.md`, `guides/agent-hooks.md`; `CHANGELOG.md`. Source under `src/install/`, `src/skill/skill_package.rs`, `src/oci/hook.rs`, `src/export/family.rs`, `crates/grimoire-hook-core/src/`.
- https://code.claude.com/docs/en/workflows, /skills, /memory, /permissions (fetched 2026-11-27)
- The research round's "GR grim 0.17.0" ledger, "Premise check" and "Critic pass"; manifest row in `.agents/plans/plan_arcana_overhaul.md` Appendix B
- In this repository: `.agents/research/rule-artifacts-grim.md`, `.agents/research/harness-capability-landscape.md`, `hex/DESIGN.md`, `grimoire.toml`
