<!-- doc_type: readme -->

# hex-console-hooks

A grim `hook` artifact that feeds the hex console. Each Claude Code hook
event calls the `hex_hook_ingest` tool of the `hex-mcp` server in the same
session, so the console sees tool calls, prompts, subagents and idle state.

## What it needs

- The `hex-mcp` server from the same `hex-console` bundle. The handlers name
  that server by its grim key, `hex-mcp`.
- `ocx` on `PATH`, because the server starts through it. Run `hex doctor`
  once after install to confirm.
- `options.experimental.hooks` set, because grim keeps hooks off until then.

## What it does

The artifact declares one entry per event: `SessionStart` (`clear` and
`compact`), `UserPromptSubmit`, `PreToolUse`, `PostToolUse` (including the
question tool), `PostToolUseFailure`, `PostToolBatch`, `Stop`, `SubagentStart`,
`SubagentStop` and `Notification`. Ten are native `mcp_tool` handlers. Two
run `hex hook <event>` from the ocx package `ocx.sh/arcana/hex` as command
hooks: `UserPromptSubmit` and the `PostToolUse` entry for the question tool.
They reach the console on the command route, which is how the console
witnesses typed text.

Every handler continues on failure. The `mcp_tool` handlers time out after 3
seconds and the two command hooks after 10, so a stopped server or a missing
package never blocks a session. The handlers never return a decision. Only the
two command entries run a process, and only `hex hook`.
