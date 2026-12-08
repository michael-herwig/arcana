# Research: grim 0.17.0 hooks, settings and mods in depth

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `rule-artifacts-grim.md` (hook claims only; 2026-08-28), `retro-technology.md` (grim-hook section only; 2026-09-23)
**Feeds:** adr_0022 (runtime and guards), adr_0008 C-730 revisit, adr_0013 floor; plan_arcana_overhaul Phase 4 (guards, settings) and Phase 0 (fact fixes)
**Method:** Track GR2. 19 agents: 10 research briefs, 1 synthesis, 8 sceptics. Sources: the grimoire checkout at tag v0.17.0 (docs, code, CHANGELOG, ADRs, tests) and Claude Code, Codex, Copilot CLI and OpenCode docs fetched 2026-11-27. Web pages carry no dates and some arrived through summarising fetchers. Nothing was executed: only grim 0.16.1 was installed, so every 0.17.0 behaviour is read, not run.

## Scope

What grim 0.17.0 does with the `hook`, `settings` and `mod` kinds, and what that means for hex guards: reach per client, gates, failure behaviour, events, sub-agents, tamper limits, and the settings and mod surfaces. Out of scope: other artifact kinds, packaging and dogfood (GR3, GR4), the client matrix beyond hooks (GR1, GR5).

## Direct answer

- Released: hooks 0.15.0 (2026-10-23), native launcher 0.15.1, settings 0.16.0 (2026-11-17), mods 0.17.0 (2026-11-24). All three kinds are experimental and "may change in any minor release". No date for leaving experimental.
- One `hook.toml` reaches 4 of 19 clients: Claude Code (project and global scope), Codex, Copilot CLI and Qoder (global scope only). On Windows only Claude arms.
- Hooks fail open on Claude and Codex. Grim's docs: "Hooks are workflow automation, not a policy control." Use them as a ceiling above a portable floor.
- Only four events dispatch: PreToolUse, PostToolUse, SessionStart, Stop. Context injection at SessionStart, re-injection after compaction and native-only events (UserPromptSubmit, PreCompact, SubagentStop) are unreachable through grim.
- Four of five guard shapes fit: deny `git commit`, deny edits outside allowed directories, deny merge and default-branch push (PreToolUse), and a Stop gate on Claude and Codex. The fifth, state injection (at session start or after compaction), stays in rule or skill text. Bash-matched guards miss `git -C`, aliases and wrappers, and edit guards miss Bash redirects.
- An agent can disarm a guard without any grim command. Only Claude managed settings are a hard layer, and grim cannot write them.
- The settings kind delivers Claude permission and sandbox lists as literal values. It is "delivered, not enforced". It cannot write `hooks` or `env`.
- Mods can do what hooks cannot (compaction veto, sub-agent gating) on Claude and OpenCode, but are unsandboxed, fail open by default, and grim cannot tell whether one runs.

## Findings

Labels: **read** (a worker read the code or docs), **sceptic** (a second agent confirmed), **single** (one source), **unverified**.

### Reach and gates

1. **Coverage is 4 of 19 clients.** Claude project and global; Codex, Copilot CLI, Qoder global only. The other 15 decline. `HOOKS_WINDOWS_VERIFIED = [Claude]` (`hook_registrar.rs:487-492`); `SCOPE_GAPS` (`vendor.rs:1772-1782`); `hooks.md:43-52`, `:349-362`; `clients.md:51-71`, `:234`. v0.17.0. Read, sceptic-confirmed. Qoder has never been seen firing (`clients.md:269-278`). Global-only because a tracked project hook file would be a clone-to-RCE path.
2. **Three gates arm a hook.** Flag `[options.experimental] hooks = true` (config only, no env override); workspace consent; client capability. A held hook exits 0 with a `cause` token. (`hooks.md:30-36`, `trust.rs:278-298`).
3. **Consent.** Record at `$GRIM_HOME/consent/<workspace-key>.json`, key = SHA-256 of the workspace path string; 0.17.0 moved it from `$GRIM_HOME/hooks/consent/` (CHANGELOG.md:12-13, BREAKING, asked once more). Global scope is always consented. A version bump needs no new consent. For hooks consent is all-or-none: one uncovered hook gates every hook (`policy.rs:341-346`). Each linked worktree is its own workspace and consents and installs on its own (`hooks.md:82-84`, `mods.md:229-231`). High confidence.
4. **No terminal, nothing arms.** Without a TTY `install` and `update` arm nothing, write no record and exit 0. CI passes `--trust-workspace`. `grim add` consents only to the hooks it brings. `revoke`, `remove` and flag-off disarm only at the next `grim install`. (`trust.rs:278-298`, `test_hook_arming.py:241-272`).
5. **Registry sources only.** A path-sourced hook never arms (`agent-hooks.md:215`, critic pass). Read.
6. **Worktree edge case.** If a worktree has no `grimoire.toml`, grim's walk-up resolves the main checkout's workspace and consent (single source, low confidence). Claude's docs say the local settings file is read from the main checkout root since v2.1.211, so hooks there are inferred to fire in a linked worktree. No probe.

### Contract and handler

7. **hook.toml fields** (`src/oci/hook.rs:329-386`, `manifest.rs:20-43`; read). Top level: `schema` = 1, `name`, `description`, `[[hooks]]`, optional `requires`. Per entry: `id` (unique, 1-128 bytes); `event` (four values); `tier`; `matcher` (1-256 bytes, charset `A-Za-z0-9_*?./-|`); exactly one of `argv` or `command`; `timeout` 1-3600 s, default 30; `payload` `stdin` (default) or `file`; `<client>.<field>` override tables. Violations exit 65 at `grim build`.
8. **Tiers.** Observer anywhere; gatekeeper only where some client has a verdict field (PreToolUse, PostToolUse, Stop; SessionStart refused at build); mutator only PreToolUse. A mutator whose matcher could select a shell tool is declined on every client. Qoder declines mutators and gatekeepers at Stop. (`event.rs:104-116`, `projection.rs`).
9. **Matchers.** Docs say exact name, `A|B` or glob (`hooks.md:169-170`). At registration only none, whole-string `*`, exact names and `A|B` translate. Any other glob builds clean and never arms (`vendor.rs:394-447`, MatcherNotLossless). On Claude and Codex an exact name matches as a prefix, so `Bash` also selects `BashOutput`. Copilot rejects `*` and matches case-insensitively. SessionStart cannot be narrowed by source. Read, high confidence.
10. **Handler mechanics.** `argv` runs exec with no shell and grim expands `${GRIM_HOOK_DIR}`. `command` runs `/bin/sh -c` on Unix and `cmd /C` on Windows. Payload files arrive mode 0644, so `argv[0]` must be the interpreter (`["python3", "${GRIM_HOOK_DIR}/guard.py"]`); a payload-file first token is refused at build. Grim checks no interpreter. Payloads live under `$GRIM_HOME/hooks/`, never in the repo, and that directory is the handler's cwd (`hooks.md:176`). The handler must use the envelope `cwd`, and Claude's `cwd` follows `cd`. Stderr is discarded; stdout is capped at 64 KiB. No variable names the workspace root or a sibling skill. (`pipeline.rs:895,1061-1092`).
11. **Envelope.** Stdin carries `event`, `client`, `scope`, `cwd`, `session_id`, `tool{name,input}` and `raw` (the client payload verbatim). Answer: `decision` allow, deny, ask or none, plus `reason`, `context`, `updated_input`. 
12. **Ordering and budget.** Mutators, then gatekeepers, then observers, all serial. The strictest verdict wins (none < allow < ask < deny); a deny discards any rewrite. All hooks on one call share one budget, minus 0.5 s (`hooks.md:257-260`, `:275-290`; `pipeline.rs:348-382`).
13. **Codex ignores `ask`.** `projection.rs:197-216`; Codex docs: "parsed but not supported yet". `ask` works on Claude and Copilot. (critic pass).
14. **Launcher.** The client runs `$GRIM_HOME/hooks/grim-hook <client> <event> <root>`. It reads `dispatch.json` (cap 1 MiB) beside itself and needs neither the grim binary nor the config. Consent is compiled in at install; nothing is hashed at fire time. Exit codes 0, 1, 64, 65, 74, 79; never 2 (`exit.rs`, `hooks.md:291-309`). Overhead about 0.6 to 2 ms when nothing matches (one WSL2 run, grim 0.15.0; single source); Python start-up unmeasured.
15. **Export.** `grim export plugin` and `export marketplace` omit every hook with a warning; a hooks-only plugin exits 65 (`hooks.md:390-401`). Hex installed as a Claude plugin gets no guards.

### Failure behaviour

16. **Gatekeepers fail open; no switch exists.** A crash, timeout, non-JSON output or failed spawn is "withheld": launcher exit 1, client policy decides. Claude shows a non-blocking error and proceeds; Codex marks failed and proceeds; Copilot denies `preToolUse` only. `hook.toml` has no `fail` key; the ADR says "the manifest gains no field" (`adr_hook_native_dispatcher.md:721`). Sceptic-confirmed, with corrections below.
17. **Partial mitigation.** A JSON deny on stdout counts at any exit status (`hooks.md:264-265`, test `pipeline.rs:2145`). A handler that catches every exception and prints a deny closes all failures except a kill at timeout, a missing interpreter and launcher faults (65, 74, 79). 
18. **Claude's `onFailure: "block"`** (v2.1.295+) is not written by grim; the ADR records "considered and not adopted" (`:366`, `:710`). Sceptic-confirmed; see corrections.

### Events and clients

19. **Four events only.** A `<vendor>.event` override builds clean but the registrar skips it at debug level: "not dispatchable in v1" (`hook_registrar.rs:2441-2451`; `hook.rs:795-800`). Read. The skip is silent. 100 issues and 100 PRs scanned on 2026-11-26 show none adding events or project-scope clients.
20. **SessionStart cannot inject context.** Only observers are valid there and observer output is dropped (`event.rs is_valid_at`, `pipeline.rs:772-802`, `test_hooks_copilot.py:99-123`). Workers disagreed; resolved from code. High confidence. Claude re-attaches invoked skills after compaction (5,000 tokens each, 25,000 total; code.claude.com skills page).
21. **Stop gate.** Claude and Codex: a gatekeeper deny becomes `decision: "block"` plus reason (`projection.rs:174-203,258-271`); Codex requires a reason. Live-confirmed on Claude 2.1.283 (one probe); Codex from source only. Qoder has no Stop verdict and declines. Copilot: code has a Stop row (`projection.rs:340-352`), `clients.md:249` says three events only; untested. The handler must read `raw.stop_hook_active`; Claude and Copilot cap a block loop at 8. Stop means end of turn, not session. Medium confidence.

| Row | Claude project | Claude global | Codex | Copilot CLI | Qoder |
|---|---|---|---|---|---|
| Scope | yes | yes | global | global | global |
| Windows | yes | yes | no | no | no |
| Crash or timeout | open | open | open | closed (preToolUse) | unverified |
| Stop gate | yes | yes | yes, reason required | code yes, docs no | none |
| `ask` | yes | yes | ignored | yes | unverified |
| Sub-agents | yes (docs) | yes (docs) | unknown | yes, not `general-purpose` | unknown |
| Human step | consent | flag | `/hooks` approval | flag | flag |

Source: synthesis table. Sub-agent cells are doc-derived, not tested by grim.

### Sub-agents and workflows

22. **Claude fires settings hooks inside sub-agents** with `agent_id` and `agent_type` in the input (Claude hooks and sub-agents pages, 2026-11-27); sceptic-confirmed; `agent_id` needs 2.1.310+. Grim's envelope does not lift it: read `raw.agent_id` (`envelope.rs:366-392`). The launcher picks rows by root token, not cwd, so worktree-isolated agents still dispatch.
23. **Saved-workflow agents** are sub-agents with "the same permission checks" (workflows page). Inferred, no probe. Codex sub-agent hooks use the parent session id; whether Claude's does is unverified.
24. **Skill-frontmatter hooks** are not documented to cover sub-agent tool calls (premise check). Guards belong at settings level (grim `hook` kind or hex-init) or in agent frontmatter.

### Tamper

25. An agent can disarm a Claude guard with no grim command: edit `.claude/settings.local.json` (Claude reloads hooks mid-session), set `disableAllHooks`, or delete `$GRIM_HOME/hooks/dispatch.json` or the launcher. All fail open (launcher exits 79, 65, 74 or 1, never 2; a missing launcher gives the shell's 127). `$GRIM_HOME` is not protected; `.claude` prompts only in default and acceptEdits modes. An agent can also run `grim hook revoke` or `grim install` (no TTY or agent check found). Grim's threat model, invariant I5: "tamper-evidence, not tamper-resistance" (grimoire `.claude/rules/arch-threat-model.md:172-176`). Detection is at the next `grim install` or `grim hook list` (launcher state `stale`). Read, sceptic-confirmed.
26. Claude managed settings are the only hard layer: above every other level. Grim only reads them (`vendor_claude.rs:662-709`), never writes them.

### Settings kind (0.16.0)

27. **Surface.** Claude: closed list of 22 pointers (`vendor_claude.rs:211-290`): `permissions.allow|deny|ask`, `defaultMode` (project: default, acceptEdits, plan, dontAsk, manual; not auto or bypassPermissions), sandbox `enabled` and filesystem lists, `model`, `effortLevel`, `theme`, `attribution`, marketplaces. No `env`, no `hooks` (`additionalProperties: false`; ADR denylists hooks, mcpServers). Project scope writes `.claude/settings.local.json`, never the shared file; global writes `~/.claude/settings.json`. Codex: `config.toml` and `rules/grim-<binding>.rules`, global only. Read.
28. **Merge and ownership.** Sets merge per element; grim removes only what it wrote (per-value hash); an identical pre-existing value is adopted and never removed. A value someone else holds needs `--force`; an unparseable file is never overwritten. A version bump asks no new consent and can widen what an agent may do.
29. **Delivered, not enforced** (`settings.md:908-920`): the file can be edited and higher-precedence sources win; "A control that must hold belongs in a harness's managed settings". Read. Grim's tests prove `claude doctor` accepts the file, not that Claude honours a delivered rule (`test_settings_real_harness.py:302-308`).
30. **Literal strings only.** No field interpolates `GRIM_HOME` or an install path, so a settings package cannot allow-list a hook payload path (`settings.md:192`). Skill frontmatter can: `allowed-tools: Bash(${CLAUDE_SKILL_DIR}/scripts/x *)`, valid for that turn only. Medium, not run.
31. **Codex rules.** `decision` allow, prompt or forbidden; `forbidden` beats `allow`; restart needed; global only. Tests pin codex-cli 0.166.0.
32. **Workflow approval.** `claude -p` starts a workflow only with an allow rule `Workflow` or `Workflow(<name>)`; deny, ask and dontAsk still apply (workflows page; sceptic-confirmed, scoped to `-p` and the SDK). That grim accepts it as an allow element is inferred from the schema, not run.

### Mods (0.17.0)

33. **What a mod is.** Publisher code a client loads in its own process: Claude and OpenCode only. Layout `mod.toml` plus one directory per client API line; code files only; caps 16 MiB, 2,000 files. No local-path route (`mods.md:14-15,38-56,192-193`).
34. **Claude capabilities** (Claude mods docs, 2026-11-27): `tool.call` can deny any call, sub-agent and MCP calls included; `agent.spawn` can deny; `session.compact` can return `{skip: reason}`. `session.stop` (2.1.326+) only observes an Esc, so no mod event gates the agent finishing. Fails open unless every hook has a `.catch` that denies. Unsandboxed. Under managed settings many hooks of a user-installed mod never run.
35. **OpenCode V2.** No documented deny on `execute.before`; the documented path is `ctx.permission.hook('evaluate')`. Sub-agent and stop hooks are undocumented. Medium; throw semantics unverified.
36. **Status is not liveness.** `installed` means written and registered; `armed` stays null. Grim "cannot gate what a client loads". A committed mod output runs for every cloner (`mods.md:281-289`).

### Versions and churn

37. Arming changed in 0.15.1 (withheld gatekeeper), 0.16.0 (flag rename; `add` arms nothing without consent) and 0.17.0 (consent record moved, BREAKING). An older grim refuses a whole bundle with a settings or hook member (exit 65; exit 78 on a lock that declares one); on 0.17 with flags off those members decline at exit 0 (`stability.md`, critic pass). CI installs grim v0.11.1 (`publish.yml`).

## Sceptic corrections

- **"Fail-open on Claude and Codex."** Partly wrong. Grim's docs: a hook run through PowerShell on Windows blocks. Claude's docs: without Git Bash on Windows, any exit other than 0 or 2 is a failure. Qoder is unverified. A launcher failure never exits 2.
- **"Claude proceeds on any non-0/2 exit."** Partly wrong. Exceptions: `onFailure: "block"` (2.1.295+); WorktreeCreate and WorktreeRemove fail on any non-zero exit; on Windows without Git Bash any exit other than 0 or 2 is a failure; valid JSON on stdout beats the exit code. A timeout is non-blocking on most events but blocks on PreModelSwitch.
- **`onFailure: "block"` "single partial read".** Now confirmed. It makes a failed or timed-out command hook act like exit 2 on PreToolUse (block) and PermissionRequest (deny). No effect on Stop, SubagentStop, TaskCompleted, TeammateIdle or async hooks. `mcp_tool` hooks need 2.1.328. Grim does not write it, so a fail-closed Claude guard needs a hand-written settings entry or an upstream change.
- **Codex trust.** Codex skips a new or changed non-managed hook until trusted in `/hooks`, keyed to the command hash. A per-invocation `--dangerously-bypass-hook-trust` exists. No config key pre-approves.
- **`allowManagedHooksOnly`.** Blocks user, project, local, frontmatter and other-plugin hooks, so it blocks every grim-delivered hook. Managed hooks, Agent SDK hooks and plugins force-enabled in managed `enabledPlugins` are exempt. `disableAllHooks` in a non-managed file disables user, project, local and plugin hooks but not managed ones.
- **Sub-agent hooks.** Confirmed for settings, managed and plugin hooks; skill-frontmatter hooks are not documented to cover sub-agents. `agent_type` also appears under `--agent`. Both Claude pages were only partly read.
- **Client count.** One worker wrote "4 of 18"; the matrix and ledger say 19 targets. Use 19.
- **Stale older research** (read, high confidence): `rule-artifacts-grim.md` is obsolete on hooks ("unmerged", `trust_hooks` gate, "15 of 17 clients", "add arms nothing"). `retro-technology.md` is obsolete on grim hooks ("no PR", "installed grim 0.14.0"; [PR #176](https://github.com/grimoire-rs/grimoire/pull/176) merged 2026-10-04, shipped 0.15.0). `discuss-mode-mechanics.md` is partly stale ("grim ships no hooks"); another file refreshes it.
- **Decisions touched.** ADR-0008 C-730's revisit trigger fired on 2026-10-23, but its premise ("a `[hooks]` table entry, not a design round") fails: UserPromptSubmit is not dispatchable. ADR-0013's floor (no contract depends on a hook) is confirmed by fail-open and partial coverage.

## Open items

- Does Copilot arm and block on Stop? Does Claude accept a Stop block carrying the `hookEventName` echo grim writes? One live probe each.
- Do Codex PreToolUse hooks fire inside sub-agents? Do Claude workflow agents fire them? A grim-armed deny probe settles both.
- In a linked worktree, does Claude read the main checkout's `settings.local.json` hooks?
- Python gatekeeper latency through the launcher: measure.
- Qoder live firing and exit policies (last probed 2026-08-16).
- Probe the 0.17.0 binary after upgrading from 0.16.1. Does `grim hook list` flag a registration deleted from `settings.local.json`?
- Does a Claude mod's `classic.Stop` return a blocking decision? Does a throw in OpenCode `execute.before` block?
- Not verified by anyone: Copilot's edit tool names against `Edit|Write`; whether permission rules match before or after a rewriting hook; hook writes under `.git` with the sandbox on; whether a skill-readable session id equals the envelope's.
- Upstream asks: fail-closed option per hook (or write `onFailure`), SessionStart context tier, native-event dispatch, workspace-root variable, exec bit.

## Sources

- Grimoire v0.17.0 (https://github.com/grimoire-rs/grimoire): docs `hooks.md`, `hooks-troubleshooting.md`, `settings.md`, `mods.md`, `clients.md`, `stability.md`, `guides/agent-hooks.md`; `CHANGELOG.md`; `src/oci/hook.rs`, `src/install/*.rs`, `crates/grimoire-hook-core/src/*.rs`; `adr_hook_native_dispatcher.md`, `adr_hooks_support.md`; `test/tests/`
- https://code.claude.com/docs/en/ pages `hooks`, `sub-agents`, `workflows`, `skills`, `settings`, `managed-settings`, `plugins/mods/*`
- https://learn.chatgpt.com/docs/hooks
- https://docs.github.com/en/copilot/reference/hooks-configuration
- https://opencode.ai/docs/build/plugins/server and `/build/plugins/migrate-v1`
- This repository: `.agents/research/rule-artifacts-grim.md`, `retro-technology.md`, `discuss-mode-mechanics.md`; `.agents/plans/plan_arcana_overhaul.md`
