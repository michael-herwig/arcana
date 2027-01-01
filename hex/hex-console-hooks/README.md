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
`compact` as `mcp_tool`, every start as a command hook, which acts on `startup` and `resume` and prints `{}` for the others), `UserPromptSubmit`, `PreToolUse`, `PostToolUse` (including the
question tool), `PostToolUseFailure`, `PostToolBatch`, `Stop`, `SubagentStart`,
`SubagentStop` and `Notification`. Ten are native `mcp_tool` handlers. Three
run `hex hook <event>` from the ocx package `ocx.sh/arcana/hex` as command
hooks: the launch `SessionStart` (it waits up to 2.5 s for the console server and
prints the console link plus the instruction to call `hex_console_wait`),
`UserPromptSubmit` and the `PostToolUse` entry for the question tool.
They reach the console on the command route, which is how the console
witnesses what the human types and picks.

Both `SessionStart` routes show the user one link, `hex console:
http://127.0.0.1:<port>/auth?t=<token>&next=/`, in the terminal message. The
console server mints the token, so a restart never leaves a dead link. The token
is single use and valid for 5 minutes, and it never reaches the model's context.

Every handler continues on failure. The `mcp_tool` handlers time out after 3
seconds and the three command hooks after 10, so a stopped server or a missing
package never blocks a session. The handlers never return a decision. Only the
three command entries run a process, and only `hex hook`.
