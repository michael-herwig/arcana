# Research: Delivering web-page events into a running Claude Code session, and observing it

## Metadata

**Date:** 2026-12-05
**Domain:** cli
**Triggered by:** hex-web-console discussion: can a human's comment or button press in a web page reach a running interactive Claude Code session with no model polling, and what are the fallbacks
**Expires:** 2027-03-05 (channels are a research preview; the flag syntax and protocol may change; Claude Code 2.1.337 was current on 2026-12-04)
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/discussions/hex-web-console.md` (push ladder, observation sources, mods); no ADR yet

## Research: Harness push and observation paths for a running Claude Code session

Versions: local `claude --version` = 2.1.337; docs fetched 2026-12-05 from code.claude.com. Claims below are from the official docs unless marked UNCONFIRMED.

### Direct answer

Yes, delivery without model polling exists today through three mechanisms. None needs the model to call a tool to receive the event.

1. Channels: an MCP server declaring `claude/channel` pushes `<channel>` events into the live session. It is a research preview and needs the `--dangerously-load-development-channels server:<name>` flag for a custom server. It works for a bare project `.mcp.json` server and wakes an idle session. Account and org policy can block it.
2. Cross-session messaging inbox socket: each session binds a Unix socket. A hook or Bash child of that session can post a line to it. The message is delivered between tool calls mid-turn, or starts a new turn when idle. No flag is needed. The inbound policy (`crossSessionInbound`) can hold or drop messages.
3. Mod API `$.prompt.submit` (https://code.claude.com/docs/en/plugins/mods/api.md): a mod (plugin) runs in-process and can submit a prompt when the session is idle. It is plugin code, with the mod trust model.

Observation without polling exists through hook events (command and HTTP hooks with session, agent and tool-use ids), OpenTelemetry export, and the transcript JSONL files (no stability guarantee found). Fallbacks: the Monitor tool or a background Bash command re-invoke the session on each output line or exit (the model starts the watch; it does not poll), a long-blocking MCP tool (auto-backgrounded after 2 minutes, result wakes an idle session), and the `Stop` hook with `decision: block`.

### Key findings (each with a link)

**1. Channels**
- Status: research preview; requires claude.ai login or Console API key; unavailable on Bedrock, Google Cloud Agent Platform and Foundry. [channels](https://code.claude.com/docs/en/channels.md)
- Server contract: stdio MCP server, `capabilities.experimental['claude/channel'] = {}`, emits `notifications/claude/channel` with `content` (string) and `meta` (record; keys letters/digits/underscore only, others silently dropped). Model sees `<channel source="<server name>" key="val">content</channel>`; an `instructions` string is delivered as context on connect. [channels-reference](https://code.claude.com/docs/en/channels-reference.md)
- Enable: server must be named in `--channels` (plugin entries `plugin:<name>@<marketplace>`) or, for non-allowlisted ones, `--dangerously-load-development-channels plugin:<n>@<m>` or `server:<name>`. "Being in `.mcp.json` isn't enough." Neither flag appears in `claude --help` (confirmed locally on 2.1.337). [channels](https://code.claude.com/docs/en/channels.md)
- Bare project `.mcp.json` server: supported via `server:<name>` with the development flag; first run shows folder trust, project server consent and a development-channels warning dialog. Interactive only: the flag is ignored with `-p` or the Agent SDK. [channels-reference](https://code.claude.com/docs/en/channels-reference.md)
- Allowlist: default = plugins in `claude-plugins-official`; the community marketplace is not on it; an own marketplace still needs the dev flag. Team/Enterprise admins can set `allowedChannelPlugins` (replaces the default list). The dev flag bypasses the allowlist per entry, not `channelsEnabled`. [channels](https://code.claude.com/docs/en/channels.md)
- Org gating: `channelsEnabled` managed setting; blocked by default on claude.ai Team/Enterprise until an Owner enables it; allowed by default on Console API-key auth unless managed settings are deployed; Pro/Max/Ultra without an org skip the checks. If blocked, the server connects and its tools work, but events are dropped silently. [channels](https://code.claude.com/docs/en/channels.md)
- Timing: events queue in order; "if several notifications arrive while Claude is busy, they're delivered together on the next turn". Delivery to an idle session starts a turn (the doc's examples show Claude responding at once). Events only arrive while the session is open. No acknowledgement: `await mcp.notification()` resolves on transport write. [channels-reference](https://code.claude.com/docs/en/channels-reference.md), [channels](https://code.claude.com/docs/en/channels.md)
- Permission relay: opt-in capability `experimental['claude/channel/permission']`; Claude Code sends `notifications/claude/channel/permission_request` (`request_id`, `tool_name`, `description`, `input_preview`); server replies `notifications/claude/channel/permission` (`request_id`, `behavior` allow|deny). Terminal dialog stays live; first answer wins. Needs v2.1.234+ for the registered-channel gate; covers tool-use approvals only (not trust or MCP consent dialogs). [channels-reference](https://code.claude.com/docs/en/channels-reference.md)
- Plugin packaging: manifest `channels: [{server, userConfig}]` binds a channel to an `mcpServers` entry. [components](https://code.claude.com/docs/en/plugins/components.md)
- Protocol-revision limit: a channel server that negotiates MCP revision 2026-07-28 is not registered as a channel on Claude Code's v2 runtime; `MCP_PROTOCOL_NEGOTIATION=legacy` keeps stdio servers on the earlier handshake. [mcp](https://code.claude.com/docs/en/mcp.md), [MCP changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog)
- Reference implementation: fakechat (localhost web UI, reply tool). [fakechat source](https://github.com/anthropics/claude-plugins-official/tree/main/external_plugins/fakechat)

**2. Standard MCP server-to-client features in Claude Code**
- `list_changed`: interactive sessions refetch the list; `-p` refreshes tools only. Changes tool lists, adds no conversation message. [mcp](https://code.claude.com/docs/en/mcp.md)
- Elicitation: `elicitation/create` reaches a person in interactive sessions as a dialog (form and URL modes declared); `Elicitation` and `ElicitationResult` hooks can auto-answer. It blocks the in-flight tool call and is a request to the human, not model context. [mcp](https://code.claude.com/docs/en/mcp.md), [hooks](https://code.claude.com/docs/en/hooks.md)
- Progress: shown in `/tasks`; resets only the idle timer, not the wall-clock limit; not model context. [mcp](https://code.claude.com/docs/en/mcp.md)
- Sampling, logging (`notifications/message`), resource subscriptions (`notifications/resources/updated`): not mentioned on the fetched MCP page. UNCONFIRMED support. Third-party issue-tracker mirrors report sampling unsupported (issue 1785 open as of a March 2026 snapshot) and `resources/updated` silently dropped (issue 47823, closed, resolution unknown). [claudeissues.com 47823](https://claudeissues.com/issue/47823-mcp-notifications-resources-updated-not-handled-per-spec), [claudeissues.com 31893](https://claudeissues.com/issue/31893-claude-code-mcp-spec-compliance-list-changed-progress-sampling-messages-and-asyn)
- Spec direction (2026-07-28): sampling, roots and logging deprecated; `resources/subscribe` replaced by `subscriptions/listen`; server-initiated requests replaced by multi-round-trip `input_required` results. [MCP changelog](https://modelcontextprotocol.io/specification/2026-07-28/changelog)
- Only channel notifications (and MCP task results, below) add model-visible context without a tool call among the MCP paths. The docs list no other server-push path to the model.
- WebSocket MCP servers: "suit remote MCP servers that push events to Claude unprompted" (transport only; the model-visible effect still needs `claude/channel`). [mcp](https://code.claude.com/docs/en/mcp.md)

**3. Long-blocking MCP tool calls**
- Per-server `timeout` (ms, in the `.mcp.json` entry; values under 1000 ignored) is a hard wall-clock limit that progress does not extend; env `MCP_TOOL_TIMEOUT` default about 28 hours; idle timeout 5 min (HTTP/SSE/WS) or 30 min (stdio), env `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT` (0 disables); HTTP first-byte timer is max(60 s, tool timeout, `MCP_TIMEOUT`). [mcp](https://code.claude.com/docs/en/mcp.md)
- Auto-backgrounding: a main-conversation call running over 2 minutes moves to a background task; Claude gets a task ID, keeps working, and the result arrives as a task notification; "If Claude is idle when the result arrives, Claude starts on it unprompted". Threshold `CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS` (0 = off); `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1` disables. The task does not survive session exit. A call waiting on an open elicitation dialog is not backgrounded. [mcp](https://code.claude.com/docs/en/mcp.md)
- MCP tasks extension (server-run long jobs): needs v2.1.304+. [mcp](https://code.claude.com/docs/en/mcp.md)
- A foreground blocked call blocks that turn only until the 2-minute move; the user can still queue messages. [interactive-mode](https://code.claude.com/docs/en/interactive-mode.md)

**4. Hooks**
- 34 events (docs list): SessionStart, Setup, UserPromptSubmit, UserPromptExpansion, PreSkillShellCommand, PreToolUse, PermissionRequest, PermissionDenied, PostToolUse, PostToolUseFailure, PostToolBatch, Notification, MessageDisplay, SubagentStart, SubagentStop, TaskCreated, TaskCompleted, Stop, StopFailure, TeammateIdle, InstructionsLoaded, ConfigChange, CwdChanged, DirectoryAdded, FileChanged, WorktreeCreate, WorktreeRemove, PreCompact, PostCompact, PreModelSwitch, PostModelSwitch, Elicitation, ElicitationResult, SessionEnd. [hooks](https://code.claude.com/docs/en/hooks.md)
- Handler types: `command`, `http`, `mcp_tool`, `prompt`, `agent` (experimental). Command hooks add `async` and `asyncRewake`. [hooks](https://code.claude.com/docs/en/hooks.md)
- Context injection via `hookSpecificOutput.additionalContext` (10,000-char cap): SessionStart, SubagentStart, UserPromptSubmit, UserPromptExpansion, PreToolUse, PostToolUse, PostToolUseFailure, PostToolBatch, Stop, SubagentStop, PostModelSwitch. [hooks](https://code.claude.com/docs/en/hooks.md)
- Continue a stop: `Stop` and `SubagentStop` with top-level `decision: "block"` plus `reason` (or exit 2) keep the conversation going; `continue: false` stops. [hooks](https://code.claude.com/docs/en/hooks.md)
- Rewake: `asyncRewake: true` runs in the background and wakes Claude on exit code 2, delivering stderr (else stdout) as a system reminder. Whether the wake works while idle or only mid-turn is not stated (UNCONFIRMED). `async: true` has no enforced timeout. [hooks](https://code.claude.com/docs/en/hooks.md)
- Common payload: `session_id`, `prompt_id` (matches OTel `prompt.id`), `transcript_path` (may lag memory), `cwd`, `scratchpad_dir` (v2.1.257+), `permission_mode`, `effort`, `hook_event_name`; `agent_id` and `agent_type` for subagent or teammate context; tool events add `tool_name`, `tool_input`, `tool_use_id`. SubagentStop adds `last_assistant_message`. SubagentStart matcher is the agent type. [hooks](https://code.claude.com/docs/en/hooks.md)
- Workflow or background-task activity: no dedicated hook events in the list beyond SubagentStart/Stop, TaskCreated/Completed (task-list tasks), PostToolBatch, and Notification matchers `agent_completed` and `agent_needs_input`. Whether workflow subagents fire SubagentStart/Stop is UNCONFIRMED. Monitor: PreToolUse and PermissionRequest with `Bash` matcher also run for Monitor commands (v2.1.314+); PostToolUse does not. [hooks](https://code.claude.com/docs/en/hooks.md)
- The first 100,000 characters of the hooks page were read; the remaining part was not (decision tables, PermissionRequest detail).

**5. Background commands and monitors**
- Bash `run_in_background: true` starts a background task; foreground commands move to the background at timeout. Time limit: none in a local interactive session; 30 min default, 2 h max in unattended runs (`-p`, SDK, CI, cloud). [tools-reference](https://code.claude.com/docs/en/tools-reference.md)
- Monitor tool: runs a command in the background and "feeds each output line back to Claude"; each line is an event. Deadline 5 min default, 30 min max (10 min for `-p`); a WebSocket source turns each text message into an event (binary frames are placeholders; a message over 1 MiB ends the watch; private, link-local and metadata addresses are denied, so a `ws://localhost` URL is likely denied: UNCONFIRMED whether loopback counts). Permissions follow Bash rules. [tools-reference](https://code.claude.com/docs/en/tools-reference.md)
- Plugin monitors (`monitors/monitors.json`): start with the session, output arrives as notifications; not in `-p`; no `${user_config.*}`. [components](https://code.claude.com/docs/en/plugins/components.md)
- Wake behaviour: the docs say a monitor "reacts when it changes, without pausing the conversation"; the explicit "re-invokes an idle session" wording is not on the fetched pages (the changelog 2.1.336 notes fixes for subagents "not waking" when a watch ended). Mid-turn vs idle delivery for monitor lines is UNCONFIRMED from a primary page. Events a mod's monitor raises after a user interrupt are dropped until next user input. [changelog](https://code.claude.com/docs/en/changelog.md), [api (mods)](https://code.claude.com/docs/en/plugins/mods/api.md)

**6. Other inbound paths**
- Cross-session messaging (v2.1.224+ Linux/macOS/WSL2, v2.1.234+ native Windows; on by default): same-machine messages travel over a per-session Unix socket (named pipe on Windows), not Anthropic servers. "The receiving Claude reads the message between tool calls during an active turn. When the receiving session is idle, Claude Code starts a new turn with the message." Plain text only; about 1 million characters max; at most 50 queued; rate limits and duplicate drops. [cross-session-messaging](https://code.claude.com/docs/en/cross-session-messaging.md)
- Socket access for scripts: Claude Code exports `CLAUDE_CODE_MESSAGING_SOCKET` and `CLAUDE_CODE_MESSAGING_TOKEN` to hooks and Bash commands; "a script or hook" can post into a session; optional `{"type":"auth","token":...}` first line (required on native Windows). A message verified as from the session's own child process is delivered when no `crossSessionInbound` value applies; a non-child sender is subject to the permission-mode default (a bypass-mode receiver holds it for approval). `/status` shows `Peer address`. Setting `crossSessionInbound` to `accept`/`hold`/`refuse` overrides. Message wire format beyond the auth line is not documented on the page (UNCONFIRMED). Sandboxed Bash needs the Unix-socket allowance. [cross-session-messaging](https://code.claude.com/docs/en/cross-session-messaging.md)
- Idle notice: `SendMessage` `notify_when_idle` (v2.1.236+) subscribes one session to another's next idle or exit. [cross-session-messaging](https://code.claude.com/docs/en/cross-session-messaging.md)
- Remote Control: claude.ai/code or the mobile app drive a local session; Pro/Max/Ultra/Team/Enterprise, no API keys, no custom `ANTHROPIC_BASE_URL`; outbound connection to Anthropic. It is a human UI path, not a documented API for local third-party processes. [remote-control](https://code.claude.com/docs/en/remote-control.md)
- Agent SDK / `-p --input-format stream-json`: streaming input feeds a session the SDK host started; "a message you send during tool calls reaches Claude after those tool calls finish"; `interrupt()` supported; `priority` field on user messages (TypeScript). It cannot attach to an already-running interactive TUI session. [streaming-vs-single-mode](https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode.md)
- Mod `$.prompt.submit({text})`: waits until idle, then starts a turn; `$.session.send({to})` sends to another session or subagent. Refused after a user interrupt until next user input. [mods api](https://code.claude.com/docs/en/plugins/mods/api.md)
- Queued user input: messages typed during a turn pass to Claude when the current tool calls finish. [interactive-mode](https://code.claude.com/docs/en/interactive-mode.md)

**7. Observation**
- Hooks (item 4): command or HTTP hooks fire per tool call and subagent start and stop, with `session_id`, `agent_id`, `tool_use_id`. SubagentStart, SubagentStop and PostToolUse allow a local HTTP endpoint to follow activity live. [hooks](https://code.claude.com/docs/en/hooks.md)
- Transcript JSONL: `~/.claude/projects/<project>/<session>.jsonl`; subagents under `<session>/subagents/`; large outputs under `<session>/tool-results/`; deleted after `cleanupPeriodDays` (default 30). The docs describe the contents but state no schema or stability guarantee for the format; the hook doc says `transcript_path` "may lag the in-memory conversation". The SDK `SessionStore` treats entries as opaque JSON and mirrors them via `append`, which gives a supported tap for SDK-hosted runs only. [claude-directory](https://code.claude.com/docs/en/claude-directory.md), [session-storage](https://code.claude.com/docs/en/agent-sdk/session-storage.md)
- OpenTelemetry: enable with `CLAUDE_CODE_ENABLE_TELEMETRY=1` plus exporters (OTLP, console, prometheus for metrics). Metrics (session count, tokens, cost, active time, code edits); events/logs (`user_prompt`, `assistant_response`, `tool_result`, `tool_decision`, `api_request`, `subagent_completed`, `mcp_server_connection` and more); traces are beta (`CLAUDE_CODE_ENHANCED_TELEMETRY_BETA=1`) with spans `claude_code.interaction`, `llm_request`, `tool`, `tool.execution`, subagent spans. Correlation: `session.id`, `prompt.id`, `tool_use_id` (matches hooks), `agent_id` and `parent_agent_id` (v2.1.310+). Content redacted unless `OTEL_LOG_USER_PROMPTS`, `OTEL_LOG_TOOL_DETAILS`, `OTEL_LOG_TOOL_CONTENT`, `OTEL_LOG_ASSISTANT_RESPONSES` are set. Intervals: logs 5 s, traces 5 s, metrics 60 s. Repo `.claude/settings.json` cannot enable telemetry or pick the destination. Only the first 100,000 characters of the page were read. [monitoring-usage](https://code.claude.com/docs/en/monitoring-usage.md)
- Status line: command on stdin JSON, updates debounced 300 ms, optional `refreshInterval` (min 1 s); OSC 8 clickable links in supporting terminals. [statusline](https://code.claude.com/docs/en/statusline.md)
- Mod events: `tool.call` (includes subagent and MCP calls), `turn.start/step/complete` (with `agentId`), `agent.spawn`, `session.receive/send`. [mods events](https://code.claude.com/docs/en/plugins/mods/events.md), [mods reference](https://code.claude.com/docs/en/plugins/mods/reference.md)
- `--include-hook-events` CLI flag exists locally (2.1.337, `claude --help`; context: output stream with `-p`; scope UNCONFIRMED).

**8. Client-side extension surfaces**
- Mods (plugins with JS hook modules; on by default from v2.1.287 terminal, Desktop from v2.1.286): Pane beside the transcript (dock) or above the prompt, `AbovePrompt` band, `BesidePrompt`, `Underlay`, status line via `$.ui.status`, toasts, commands, tools. Works in CLI, Desktop Code tab, VS Code (extension 2.1.299+); `claude -p` runs hooks but draws nothing. Distribution: as plugins through marketplaces (`/plugin install name@marketplace`, `--plugin-dir`); sample mods in `anthropics/claude-code-playground`. Mods run with the user's permissions, unsandboxed; admins can restrict (`allowManagedModsOnly`). [mods overview](https://code.claude.com/docs/en/plugins/mods/overview.md), [mods reference](https://code.claude.com/docs/en/plugins/mods/reference.md)
- Embedding a web page: no webview, iframe or browser element in the documented element set (Box, Text, Button, Link, Code, Markdown, Input, Select, Svg, Shader, Client, Raster, Image). `Link` with `href` is the link surface: in Desktop and VS Code it draws as a link only for `https:` or `http://localhost` URLs. `Client` is a region drawn by a second file of the mod (animation and pointer input), not a web page. [mods interface](https://code.claude.com/docs/en/plugins/mods/interface.md)
- A mod can run a local process, fetch (`$.http.fetch`, 4 MiB, 30 s), watch timers, call MCP tools, and submit prompts, so a mod can be both a bridge to a local web server and a pane. [mods api](https://code.claude.com/docs/en/plugins/mods/api.md)
- Status line can emit OSC 8 links (terminal-dependent; Terminal.app unsupported). [statusline](https://code.claude.com/docs/en/statusline.md)
- Settings `footerLinksRegexes` adds clickable footer badges for IDs found in the conversation (no script). [statusline](https://code.claude.com/docs/en/statusline.md)

**9. Other harnesses (brief, search-level, not deep-verified)**
- Codex CLI: hooks in `hooks.json` or `config.toml` (user and repo), plus a `notify` command key (older notify payload had agent-turn-complete and approval-requested); no documented push of external events into a running session found. [Codex hooks](https://developers.openai.com/codex/hooks)
- opencode: plugin events include `session.idle`, `tui.prompt.append`; HTTP server has `POST /tui/append-prompt` and `session.prompt` with `noReply` (via secondary sources); official `prompt_async` not found. Treat as leads. [opencode plugins](https://opencode.ai/docs/plugins/), [opencode-sdk-rs tui](https://docs.rs/crate/opencode-sdk-rs/0.2.0/source/src/resources/tui.rs)
- GitHub Copilot CLI: hooks (`preToolUse`, `postToolUse`, `postToolUseFailure`, `sessionStart`; camelCase or PascalCase) in `.github/hooks/*.json` or `~/.copilot/hooks/*.json`; no inbound push found. [Copilot CLI hooks reference](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-hooks-reference)

### Sources (URL — what it covers)

- https://code.claude.com/docs/llms.txt — docs index used to locate pages (2026-12-05)
- https://code.claude.com/docs/en/channels.md — channels status, flags, org controls, allowlist
- https://code.claude.com/docs/en/channels-reference.md — channel contract, notification format, permission relay, dev flag
- https://code.claude.com/docs/en/mcp.md — timeouts, auto-backgrounding, elicitation, list_changed, v2 runtime and channels
- https://code.claude.com/docs/en/hooks.md — events, types, payload, additionalContext, asyncRewake (first 100k chars)
- https://code.claude.com/docs/en/tools-reference.md — Bash background, Monitor tool, WebSocket source
- https://code.claude.com/docs/en/interactive-mode.md — queued messages, backgrounding
- https://code.claude.com/docs/en/cross-session-messaging.md — inbox socket, delivery timing, inbound controls
- https://code.claude.com/docs/en/remote-control.md — requirements
- https://code.claude.com/docs/en/agent-sdk/streaming-vs-single-mode.md — streaming input
- https://code.claude.com/docs/en/agent-sdk/session-storage.md — transcript mirror, SessionStore
- https://code.claude.com/docs/en/claude-directory.md — transcript paths and retention
- https://code.claude.com/docs/en/monitoring-usage.md — OpenTelemetry (first 100k chars)
- https://code.claude.com/docs/en/statusline.md — status line behaviour
- https://code.claude.com/docs/en/plugins/components.md — channels manifest, monitors, hooks in plugins
- https://code.claude.com/docs/en/plugins/mods/overview.md — mods, where they run, trust
- https://code.claude.com/docs/en/plugins/mods/api.md — prompt.submit, session.send, http, process
- https://code.claude.com/docs/en/plugins/mods/events.md — mod events
- https://code.claude.com/docs/en/plugins/mods/interface.md — elements, Link rules, Client
- https://code.claude.com/docs/en/plugins/mods/reference.md — render sites, limits
- https://code.claude.com/docs/en/workflows.md — workflow runtime (background; progress via /workflows; no hook list)
- https://code.claude.com/docs/en/changelog.md — latest 2.1.337 (2026-12-04); first 100k chars only
- https://modelcontextprotocol.io/specification/2026-07-28/changelog — spec revision 2026-07-28 changes, deprecations
- https://claudeissues.com/issue/47823-mcp-notifications-resources-updated-not-handled-per-spec — third-party mirror, resource update gap
- https://claudeissues.com/issue/31893-claude-code-mcp-spec-compliance-list-changed-progress-sampling-messages-and-asyn — third-party mirror, compliance gaps
- https://developers.openai.com/codex/hooks — Codex hooks (search result only)
- https://opencode.ai/docs/plugins/ — opencode plugin events (search result only)
- https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-hooks-reference — Copilot CLI hooks (search result only)
- Local: `claude --version` = 2.1.337; `claude --help` lists `--include-hook-events`, `--remote-control`, `--plugin-dir`, no channel flags

negative:
- Channels are not GA: research preview, flag syntax and protocol "may change"; custom servers always need the development flag plus an interactive confirmation; flag ignored under `-p` and the SDK; no flag listing in `--help`.
- A channel server in `.mcp.json` alone delivers nothing; without `--channels` or the dev flag, and with `channelsEnabled` off on Team/Enterprise, events are silently dropped with no error to the server.
- A channel server that negotiates MCP revision 2026-07-28 is not registered as a channel (v2 runtime); stdio servers need `MCP_PROTOCOL_NEGOTIATION=legacy` to stay on the old handshake.
- Elicitation, progress, list_changed are not conversation messages. Sampling, logging, and resource-update notifications are undocumented in the Claude Code MCP docs; third-party mirrors report gaps. The MCP spec deprecates sampling, logging and `resources/subscribe`.
- Remote Control is not a local-process API and excludes API-key auth and custom base URLs.
- SDK streaming input cannot attach to an interactive session someone already started.
- No webview, iframe or browser-pane element exists in the documented mod elements; panes draw terminal or Desktop elements only. Links open the page in the user's browser.
- Cross-session socket: a non-child local sender is held or refused depending on permission modes and `crossSessionInbound`; only own-child senders are auto-delivered when no setting applies. Wire format beyond the auth line is not documented.
- Transcript JSONL has no documented schema or stability guarantee and may lag; entries are deleted after `cleanupPeriodDays`.
- Beta OTel traces and the `claude_code.hook` span are explicitly "not part of the stable span schema".
- Delivery mid-turn: channels queue to the next turn when busy (not injected mid-tool-call); cross-session messages are read between tool calls; no mechanism interrupts a running tool call.
- Plugin monitors do not run under `-p`; Monitor and hooks can be disabled (`CLAUDE_CODE_DISABLE_BACKGROUND_TASKS`, `disableAllHooks`, `allowManagedHooksOnly`).

leads:
- Inbox socket wire format: read the Claude Code debug log or SDK source for the message framing a hook-spawned script must send; the doc gives only the auth line.
- Monitor wake semantics: test whether a Monitor line re-invokes an idle session, and whether `ws://127.0.0.1` is allowed; primary docs are ambiguous on both.
- Workflow and background-agent hook coverage: run a workflow with a SubagentStart/SubagentStop logging hook; the docs do not say whether workflow agents fire them.
- Hooks page tail and OTel page tail: re-read characters 100,000 onward for `Stop` input fields (`stop_hook_active`), `asyncRewake` idle behaviour, and the full event attribute list.
- Channel dev-flag UX under tmux or a wrapper: confirm the dialogs can be scripted or accepted once per project, since the flag needs a confirmation each launch.
- `--include-hook-events` and `stream-json` output: check whether a supervising process can read hook events from a headless run in real time.
- Changelog history before 2.1.334: find the version that introduced channels and any planned GA note (only the newest 100k characters of a 1.5M-character page were read).
- Codex and opencode deep dive: verify Codex app-server or exec streaming inputs and the opencode server API against current source.
