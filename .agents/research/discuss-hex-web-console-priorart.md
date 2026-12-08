# Research: Prior art for a locally served browser companion to a coding-agent harness (live activity, plan DAG, interactive plan pages, feedback to agent)

## Metadata

- Date: 2026-12-05
- Domain: web / observability
- Triggered by: `hex-web-console` design discussion; decides which existing approaches and formats to build on or deliberately differ from
- Expires: 2027-06-05 (this field moves monthly; star counts and version numbers decay fastest)
- Sources: see Sources section. Method: web search plus page fetches on 2026-12-05. Many facts come from search-engine summaries of vendor and community pages, not primary specs; those are marked (secondary). No recommendation is made.

## Research: hex-web-console prior art

### Direct answer

Evidence only, no pick.

1. Live dashboards: the dominant pattern is harness hooks -> HTTP POST -> local server -> SQLite -> WebSocket -> browser (disler, agents-observe). Transcript parsing is a secondary or fallback source. OpenTelemetry is the vendor-supported alternative but is beta and focused on metrics/log events. No project found renders a plan DAG as its primary view; agent/subagent trees and kanban boards are common.
2. Plan review: Plannotator (16.5k stars) is the clear incumbent. It uses a `PermissionRequest` hook on `ExitPlanMode`; deny carries structured feedback, approve proceeds. Newer path: the agent ends its turn and the human decision arrives later as a message (Claude Code 2.1.287+). Anchoring is under-documented in every tool found; Hypothesis's multi-selector scheme is the best-documented prior art.
3. Page formats: MCP Apps (`ui://`, stable spec 2026-01-26) is the converged standard for chat-client-hosted UI, but it assumes an MCP host that renders sandboxed iframes. A2UI, AG-UI, json-render are alternatives with different layers (payload vs. transport vs. catalog). Markdoc (no arbitrary code) and MDX (arbitrary JS) are the document-oriented options. None of the agent-UI formats is designed around "a local process serves its own page".
4. Layout: dagre is small/fast without edge routing; ELK handles ports, nesting, routing at ~300 KB wasm and async; d3-dag is a dagre-like API with more algorithms; server-side layout removes client weight at the cost of a layout service.

### Trends (trending / established / emerging / declining)

- Trending: hook-driven local observability dashboards (many small repos: disler 1.6k stars, agents-observe 742, Claude-Code-Agent-Monitor 1.2k); Plannotator (16.5k, multi-agent support); MCP Apps (first official MCP extension, supported by Claude, ChatGPT, VS Code Copilot, Goose, Postman per secondary sources); json-render (20.0k stars) and AG-UI (22.6k) and A2UI (19.4k) as GitHub-popular generative-UI projects.
- Established: Claude Code hooks as the event and decision API (command/http/mcp_tool/prompt/agent handlers); W3C TextQuoteSelector as the interoperable anchor; dagre and ELK for DAG layout; MDX; Markdoc (Stripe).
- Emerging: Claude Code channels (MCP server pushes events into a running session, research preview since 2026-03-20); A2UI v0.9 (2026-04-17) with a v1.0 spec link; AG-UI 1.0 with 31 event types including subagent events; json-render `@json-render/mcp`.
- Declining: Vibe Kanban (cloud sunset 2026-04-10, last public commit reported 2026-04-24; secondary); Crystal (reported deprecated Feb 2026, secondary); session-manager category giving way to orchestration/"factory" platforms (secondary, single Russian-language source); Claude Code Ultraplan (official docs say the research preview was removed); standalone MCP-UI (merged into MCP Apps; its packages now claim MCP Apps compliance); OpenAI Apps SDK as a separate standard (ChatGPT claims MCP Apps compatibility since 2026-02-22, secondary).

### Key findings (each with a link)

#### Axis 1: companion dashboards and multi-agent UIs

1. disler/claude-code-hooks-multi-agent-observability: hooks -> HTTP POST -> Bun server -> SQLite -> WebSocket -> Vue 3 client; 12 hook events listed (PreToolUse, PostToolUse, PostToolUseFailure, PermissionRequest, Notification, Stop, SubagentStart, SubagentStop, PreCompact, UserPromptSubmit, SessionStart, SessionEnd); 1.6k stars, 384 forks. https://github.com/disler/claude-code-hooks-multi-agent-observability
2. simple10/agents-observe: hooks are primary, transcript file is a secondary read (slug, project); SQLite + WebSocket + React; merges Pre/PostToolUse into one row; subagent parent/child hierarchy; MIT; 742 stars; roadmap item for Codex unchecked. https://github.com/simple10/agents-observe
3. hoangsonww/Claude-Code-Agent-Monitor: "native hooks with provider-aware transcript discovery"; kanban, parent-child agent trees, "tool-flow graphs"; MIT; 1.2k stars, 1,407 commits. Page does not mention a plan DAG. https://github.com/hoangsonww/Claude-Code-Agent-Monitor
4. Hook surface now includes `SubagentStart/Stop`, `TaskCreated/TaskCompleted`, `PostToolBatch`, `PermissionRequest`, `FileChanged`, `WorktreeCreate/Remove`; `http` handler POSTs the same JSON; non-2xx is non-blocking unless `onFailure: "block"`; `async: true` hooks cannot block. Implication: task lifecycle events exist natively, so a plan-progress view can be hook-sourced. https://code.claude.com/docs/en/hooks
5. OpenTelemetry route: Claude Code emits metrics, `claude_code.*` log events (e.g. `claude_code.tool_decision`, `user_prompt`) and beta traces with spans per model request and tool execution; docs say OTel support is beta and details may change; exporter env vars in repo-level `.claude/settings*.json` are ignored (only managed/user scope). https://code.claude.com/docs/en/monitoring-usage and https://code.claude.com/docs/en/agent-sdk/observability
6. Session managers: Claude Squad ~5.9k stars, AGPL-3.0, tmux-based (secondary); CCManager ~810 stars, MIT; Vibe Kanban ~27.5k stars but sunsetting; Conductor macOS-only (secondary). These manage worktrees/sessions rather than display plan graphs. https://nimbalyst.com/blog/best-agent-management-tools-2026/ and https://www.codeagentswarm.com/en/guides/vibe-kanban-vs-codeagentswarm
7. Channels (research preview): an MCP server declaring `claude/channel` pushes `notifications/claude/channel` into a running session, rendered as a `<channel>` tag; needs `--channels`, claude.ai login, org opt-in on Team/Enterprise; custom channels not on the allowlist during preview. https://code.claude.com/docs/en/channels-reference

#### Axis 2: human review and annotation of plans

1. Plannotator: `PermissionRequest` hook on `ExitPlanMode`; deny sends structured feedback, approve proceeds; select-text annotations, deletions, comments; on Claude Code 2.1.287+ the agent ends its turn and the decision arrives later as a message (`PLANNOTATOR_CLAUDE_MOD=0` restores blocking); "Inbox" delivers replies as next turn via plugins (Claude Code, Pi, OpenCode) or `plannotator inbox mcp` for others; Apache-2.0 or MIT; 16.5k stars; team sharing moved to a hosted product. A mirror repo claims BSL 1.1 (conflicting; verify). https://github.com/backnotprop/plannotator
2. IPE: smaller tool using the same `ExitPlanMode` interception with a GitHub-review-style UI. https://dev.to/eduardmaghakyan/building-a-local-pr-review-interface-for-claude-code-plans-57o2
3. Ultraplan (cloud) offered highlight-and-comment, emoji reactions, outline sidebar, "Revise"; reviewers noted freeform comments with no tracked resolution workflow; the English docs now say the preview was removed. https://code.claude.com/docs/en/ultraplan and https://betterstack.com/community/guides/ai/claude-code-ultraplan/
4. Feedback-return channels available in Claude Code: hook exit code 2 (stderr to Claude), JSON `decision`/`permissionDecision` with reason, `additionalContext` (system-reminder, 10,000 char cap), async hook with `asyncRewake`, channel notifications, MCP tool result. https://code.claude.com/docs/en/hooks
5. Anchoring, Hypothesis scheme: stores RangeSelector (XPath), TextPositionSelector (offsets) and TextQuoteSelector (exact + 32-char prefix/suffix); reattach order range -> position -> context-first fuzzy (prefix near start, suffix near end) -> quote-only fuzzy; uses diff-match-patch/Bitap. Strict strategies fail on any text change; fuzzy depends on surviving context and an edit-distance threshold. Post is from 2013, re-verify against current client. https://web.hypothes.is/blog/fuzzy-anchoring/
6. W3C model defines TextQuoteSelector fields (exact, prefix, suffix) but leaves fuzzy re-anchoring and ambiguous-match handling to implementers; Apache Annotator provides `describeTextQuote` and an async-generator matcher; 2014 W3C slides propose orphan / half-orphan / anchored states. https://www.w3.org/2014/04/annotation/slides/RobustAnchoring.pdf and https://annotator.incubator.apache.org/docs/api/modules/dom.html (slides older than 18 months).
7. Anchoring trade-offs derived from the above: quote selectors are portable and human-readable but fail on repeated phrases and heavy rewrites; offsets are cheap but break on any upstream edit; DOM paths break on re-render; a block-ID or heading-slug anchor is not in these sources and would be a design choice outside this prior art (no source found that evaluates it).

#### Axis 3: declarative and generative UI formats

1. MCP Apps (SEP-1865): `ui://` predeclared resources referenced from tool metadata, sandboxed iframe, MIME `text/html;profile=mcp-app`; SEP status Final, spec 2026-01-26 Stable, a draft spec continues; first official MCP extension. Hosts: Claude, VS Code Copilot, Goose, Postman, ChatGPT (secondary). Fit note: it is defined between an MCP server and a host client that renders the iframe, so a locally served page would reuse the HTML/JS-in-iframe payload but not the host. https://modelcontextprotocol.io/seps/1865-mcp-apps-interactive-user-interfaces-for-mcp and https://blog.modelcontextprotocol.io/posts/2026-01-26-mcp-apps/
2. MCP-UI (idosal): 5.3k stars; `rawHtml`, `externalUrl`, `remoteDom` content types; actions return via `postMessage` and `onUIAction` (tool, prompt, link, notify, intent); now says its `@mcp-ui/*` packages implement MCP Apps (self-reported). https://github.com/idosal/mcp-ui
3. OpenAI Apps SDK: ChatGPT-specific `window.openai` and submission rules; OpenAI docs say ChatGPT implements MCP Apps; migration guide shows differences not yet in the MCP Apps SDK. https://developers.openai.com/apps-sdk/mcp-apps-in-chatgpt and https://apps.extensions.modelcontextprotocol.io/api/documents/migrate-openai-app.html
4. A2UI (Google): declarative JSON, client renders only from an approved component catalog (no arbitrary code); renderers Lit, Angular, React, Flutter; v0.9 on 2026-04-17; repo links a v1.0 spec; 19.4k stars; user-action messages exist, feedback loops "planned"; transport-agnostic (A2A, AG-UI). https://github.com/google/A2UI and https://developers.googleblog.com/en/a2ui-v0-9-generative-ui/
5. AG-UI (CopilotKit): event protocol, 31 event types across 8 families incl. state snapshot/JSON-Patch delta, activity, reasoning, subagent started/finished/error; SSE or HTTP+Protobuf; human-in-the-loop via interrupt outcome then resume run; frameworks list includes Claude Agent SDK; 22.6k stars. Closest prior art for the live-activity stream shape. https://github.com/ag-ui-protocol/ag-ui
6. json-render (Vercel Labs): Apache-2.0, 20.0k stars; `defineCatalog` with Zod props, `defineRegistry` maps to components; 36 shadcn components; many renderers incl. Ink (terminal) and Slack; actions through `emit("press")` and ActionProvider; `@json-render/mcp` package; JS-only (secondary); round trip not documented on the page. https://github.com/vercel-labs/json-render and https://zenn.dev/tsuboi/articles/json-render-mcp-apps-declarative-generative-ui
7. Markdown-with-components: Markdoc (Stripe) parses tags to an AST that can be validated and is "not a full-blown templating language", no arbitrary code; MDX compiles to React with arbitrary JS; remark-directive is only a syntax layer needing a custom plugin per component. https://markdoc.dev/docs/overview and https://mdxjs.com/docs/extending-mdx/ and https://www.npmjs.com/package/remark-directive

#### Axis 4: DAG layout in the browser

1. dagre: fastest, small (~25 KB), synchronous, no edge routing; ELK: ~300 KB wasm, async (Promise, worker), ports/nesting/edge routing; d3-dag: TypeScript, dagre-compatible, more algorithms, self-reported ~5 ms on 184 nodes. https://calm.finos.org/calm-studio/adrs/use-elk-for-auto-layout and https://reactflow.dev/learn/layouting/layouting and https://erikbrinkman.github.io/d3-dag/
2. Mermaid ships dagre (fast) and optional ELK (`@mermaid-js/layout-elk`, not in the tiny build); text-to-diagram, little interactivity per node. https://www.mintlify.com/mermaid-js/mermaid/configuration/layouts
3. Server-side layout: no dedicated source found in this scan; the evidence is only that layout is a pure function of the graph, so it can run in the local process (inference, not cited).

### Sources (URL: what it covers)

- https://github.com/disler/claude-code-hooks-multi-agent-observability : hook-based dashboard, architecture, stars
- https://github.com/simple10/agents-observe : hook plus transcript sourcing, features, stars
- https://github.com/hoangsonww/Claude-Code-Agent-Monitor : hooks plus transcript discovery, kanban, agent tree
- https://code.claude.com/docs/en/hooks : hook events, handler types, decision output, additionalContext
- https://code.claude.com/docs/en/monitoring-usage : OTel metrics/events, beta status
- https://code.claude.com/docs/en/agent-sdk/observability : spans and log events
- https://code.claude.com/docs/en/channels-reference : channel push into running session
- https://code.claude.com/docs/en/ultraplan : Ultraplan removal notice
- https://github.com/backnotprop/plannotator : plan review, feedback return paths
- https://dev.to/eduardmaghakyan/building-a-local-pr-review-interface-for-claude-code-plans-57o2 : IPE
- https://betterstack.com/community/guides/ai/claude-code-ultraplan/ : Ultraplan review UX
- https://nimbalyst.com/blog/best-agent-management-tools-2026/ : session manager landscape (vendor roundup)
- https://www.codeagentswarm.com/en/guides/vibe-kanban-vs-codeagentswarm : Vibe Kanban status (competitor-authored)
- https://web.hypothes.is/blog/fuzzy-anchoring/ : multi-selector anchoring (2013)
- https://www.w3.org/2014/04/annotation/slides/RobustAnchoring.pdf : W3C anchoring states (2014)
- https://annotator.incubator.apache.org/docs/api/modules/dom.html : Apache Annotator
- https://modelcontextprotocol.io/seps/1865-mcp-apps-interactive-user-interfaces-for-mcp : MCP Apps SEP
- https://blog.modelcontextprotocol.io/posts/2026-01-26-mcp-apps/ : MCP Apps announcement
- https://github.com/idosal/mcp-ui : MCP-UI
- https://developers.openai.com/apps-sdk/mcp-apps-in-chatgpt : Apps SDK vs MCP Apps
- https://apps.extensions.modelcontextprotocol.io/api/documents/migrate-openai-app.html : migration gaps
- https://github.com/google/A2UI and https://developers.googleblog.com/en/a2ui-v0-9-generative-ui/ : A2UI
- https://github.com/ag-ui-protocol/ag-ui : AG-UI
- https://github.com/vercel-labs/json-render and https://zenn.dev/tsuboi/articles/json-render-mcp-apps-declarative-generative-ui : json-render
- https://markdoc.dev/docs/overview, https://mdxjs.com/docs/extending-mdx/, https://www.npmjs.com/package/remark-directive : markdown-with-components
- https://calm.finos.org/calm-studio/adrs/use-elk-for-auto-layout, https://reactflow.dev/learn/layouting/layouting, https://erikbrinkman.github.io/d3-dag/, https://www.mintlify.com/mermaid-js/mermaid/configuration/layouts : layout engines

negative:
- No project found whose primary view is a plan/task DAG fed from harness task events; closest are agent trees and kanban (Claude-Code-Agent-Monitor "tool-flow graphs" is unexplained).
- No source documents how Plannotator anchors annotations, nor any comparison of anchoring schemes for agent-edited documents; Hypothesis evidence is from 2013.
- Search summaries said Mermaid 12 defaults to ELK for flowcharts; that conflicts with other results ranking dagre as default. Unverified, do not rely on it.
- Plannotator license conflict (official repo dual Apache/MIT vs a mirror saying BSL 1.1); star counts and release dates were not shown on fetched pages (releases sections empty, no commit dates), so "active" is unverified for disler, agents-observe, CCAM, Plannotator.
- Sunset/decline claims (Vibe Kanban, Crystal) come from competitor-authored roundups.
- MCP Apps host-support lists come from third-party blogs; one open issue reports MCP Apps UI not rendering in Claude Desktop/claude.ai (https://github.com/modelcontextprotocol/ext-apps/issues/671, unread beyond title).
- No head-to-head evidence on A2UI vs json-render vs AG-UI beyond vendor and community posts.

leads:
- Security model for a local web server (localhost binding, CSRF/DNS rebinding, auth token on feedback endpoints): any page that can return button presses to an agent is a prompt-injection path.
- Claude Code channels and `asyncRewake` as the return path: they decide whether the browser can push into a running session without a blocking hook.
- Annotation anchoring in collaborative editors (ProseMirror/CRDT relative positions, block-ID anchors): not covered here and the likely alternative to quote selectors for agent-edited documents.
- Plannotator source read: its feedback payload shape, hook wiring and Inbox protocol are directly reusable or deliberately differing.
- Transcript/JSONL event schema stability across Claude Code versions: matters if hooks alone do not cover plan progress.
- Codex and other harness hook APIs: the Plannotator and agents-observe harness lists suggest multi-harness neutrality is a common expectation.
