# Research: Technology and tooling stack for the hex web console

## Metadata

**Date:** 2026-12-05
**Domain:** web
**Triggered by:** hex-web-console architecture run: `crates/hex` is a stdio MCP server that also serves a per-session loopback web console (Markdown records with directives, live WebSocket per page, Claude Code HTTP hooks). Eight technology questions need a pick before the ADR.
**Expires:** 2027-03-05 (rmcp, comrak, notify and Playwright all shipped majors or minors in the last 30 days; Claude Code docs fetched 2026-12-05)
**Status:** current
**Supersedes:** none
**Feeds:** adr_0030

Scope: this file covers only the eight technology axes below. Hook, channel, cross-session socket and MCP timeout findings stay in `discuss-hex-web-console-harness-push.md`; MCP Apps, Markdoc, remark-directive and DAG layout stay in `discuss-hex-web-console-priorart.md`. Version and download numbers were read from the crates.io and npm registry APIs on 2026-12-05. Source code claims were read from the downloaded crate tarballs at the stated versions.

## Direct Answer

| # | Question | Pick | One-line why |
|---|----------|------|--------------|
| 1 | HTTP + WebSocket | axum 0.8.9 with the `ws` feature | Same tokio runtime as rmcp, already in the sibling's tree, 28k stars, no origin check built in so write one |
| 2 | MCP SDK | rmcp 3.12.1, `server` + `macros` + `schemars` + `transport-io`; override `supported_protocol_versions` to cap at 2025-11-25 | Pinning to the older handshake is a documented one-method override |
| 3 | Markdown | comrak 1.3.0 with `extension.block_directive`; leaf and inline directives parsed by us from source slices; raw HTML off, render from the AST, no ammonia | Only maintained Rust parser with any directive node, line:col on every node, safe by default |
| 4 | Assets | rust-embed 8.14 with `compression = "zstd"` on the derive and the 32-byte file hash as ETag | Debug builds read from disk with no build step; release embeds |
| 5 | File watching | notify 9.0.0 + notify-debouncer-full 0.8.0, watch parent directories, hash-compare on event | Handles rename chains from atomic saves; poll fallback for `/mnt/c` |
| 6 | Front-end tests | One dev dependency pair: `@playwright/test` 1.65 + `@axe-core/playwright` 4.14, run by a task, driving the real `hex` binary on fixture records | No component harness needed; Playwright dropped its experimental component packages |
| 7 | Comment anchors | W3C-style anchor `{block, quote{exact,prefix,suffix}, pos{start,end}, rev}` over a plain-text projection of the record; resolve exact-then-bitap with `diff-match-patch-rs` 0.5.1 | Hypothesis's order of strategies, minus the DOM selectors we do not need |
| 8 | Hooks tail | See the verbatim table in finding 8 | Three gaps stay UNCONFIRMED (see the list at the end) |

### 1. HTTP and WebSocket server

**Pick: axum 0.8.9** (crates.io: 648M total, 191M in the last 90 days, released 2026-04-14; GitHub tokio-rs/axum 28.2k stars, pushed 2026-12-03). MSRV 1.80. The `ws` feature pulls `tokio-tungstenite` 0.29 (verified in the axum 0.8.9 `Cargo.toml`), so there is no separate WebSocket decision.

Alternatives checked:
- actix-web 4.21.0 (94M total, 25k stars, pushed 2026-12-04). Healthy, but WebSockets need the separate `actix-ws` crate and its actor-flavoured runtime; it adds a second server idiom next to rmcp's tokio stack for no gain.
- warp 0.4.4 (54M, 10.4k stars). Alive but filter-based and the mindshare has moved to axum. Avoid for new work.
- hyper + fastwebsockets 0.10.0 (7.4M total, 1.1k stars, last release 2026-01-01). Lowest level; you hand-write the upgrade, routing and extractors. Only worth it for a size or latency problem this console does not have.

Binding and port: `tokio::net::TcpListener::bind("127.0.0.1:0")`, then `listener.local_addr()?.port()`, then `axum::serve(listener, app)`. The rust-embed axum example binds a `SocketAddr::from(([127, 0, 0, 1], 3000))` listener and calls `axum::serve` the same way.

Origin and Host: axum's `extract/ws.rs` contains no `Origin` handling (grep of 0.8.9 source), and browsers do not apply the same-origin policy to WebSocket handshakes. A cross-site page can therefore open `ws://127.0.0.1:<port>/...` from the user's browser unless the server rejects it. Write one `axum::middleware::from_fn` layer on every route: accept only a `Host` of `127.0.0.1:<port>` or `localhost:<port>`, and when `Origin` is present require it to equal `http://<same host>`; otherwise answer 403. The MCP specification asks the same of Streamable HTTP servers: "Servers MUST validate the `Origin` header on all incoming connections to prevent DNS rebinding attacks" and "If the `Origin` header is present and invalid, servers MUST respond with HTTP 403 Forbidden". Add a random per-session token (query on the page URL, then an `HttpOnly` `SameSite=Strict` cookie) for the WebSocket and any state-changing POST, because a loopback bind alone does not stop another local user or process.

Same runtime as rmcp: spawn the axum task with `tokio::spawn`, then `service.serve(rmcp::transport::stdio()).await?.waiting().await`. Stdout belongs to the protocol (MCP stdio: "The server MUST NOT write anything to its `stdout` that is not a valid MCP message"), so all logging goes to stderr and the "console is at http://127.0.0.1:PORT" line goes to stderr or into a tool result, never `println!`.

### 2. MCP SDK

**Pick: rmcp 3.12.1** (published 2026-12-02; 59.6M total, 35M in 90 days; modelcontextprotocol/rust-sdk 4.2k stars, pushed 2026-12-03; MSRV 1.88). The sibling uses 3.11.0; 3.12.x is a patch-level move. Required features: `server` and `macros` (both default), `schemars`, `transport-io`.

Findings from the 3.12.1 source:
- **stdio**: `rmcp::transport::stdio()` in `transport/io.rs`, plus a `stdio_pipes` variant for when both streams are pipes.
- **`#[tool]` and structured output**: the macro accepts `output_schema = <expr>` and, when absent, generates the schema from the return type; `rmcp::handler::server::wrapper::Json<T>` returns `structured_content` and derives the schema from `T: JsonSchema`. `CallToolResult` carries `structured_content: Option<Value>`. Tool definitions carry `output_schema: Option<Arc<JsonObject>>`.
- **Annotations**: `#[tool(annotations(title = "...", read_only_hint = true))]` is exercised in `tests/test_tool_macro_annotations.rs`. `ToolAnnotations` has `read_only_hint`, `destructive_hint`, `idempotent_hint`, `open_world_hint`.
- **Protocol revisions**: `ProtocolVersion::KNOWN_VERSIONS` = 2024-11-05, 2025-03-26, 2025-06-18, 2025-11-25, 2026-07-28. `LATEST` is 2026-07-28, which has no `initialize` handshake (SEP-2567). `LATEST_WITH_INITIALIZE` is 2025-11-25. `ServerHandler::supported_protocol_versions()` defaults to all known versions; the doc comment on `ProtocolVersion::known_up_to` shows the pin:
  ```rust
  fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
      Cow::Borrowed(ProtocolVersion::known_up_to(&ProtocolVersion::V_2025_11_25))
  }
  ```
  With that override, a client that asks for 2026-07-28 before `initialize` gets an `unsupported_protocol_version` error naming the supported list (server.rs, "sending unsupported inline version response"), and an `initialize` request is answered with the newest handshake version in the list. Claude Code's docs say how the client reacts: "A channel server that doesn't support that revision connects on the earlier handshake and registers as before" (mcp.md). The client-side opt-out `MCP_PROTOCOL_NEGOTIATION=legacy` therefore becomes unnecessary for users. Residual risk: the exact client fallback after the version error was not tested here (see UNCONFIRMED 1).
- **`notifications/tools/list_changed`**: `ServerCapabilities::builder().enable_tools().enable_tool_list_changed()` and `peer.notify_tool_list_changed()`. Claude Code refetches on it: "In an interactive terminal session, Claude Code fetches the updated list from that server" (mcp.md).
- **Experimental capability for `claude/channel`**: `ExperimentalCapabilities = BTreeMap<String, JsonObject>`; the builder macro generates `enable_experimental_with(map)` (capabilities.rs line 354 macro). Insert `"claude/channel" => {}`. Push with `peer.send_notification(ServerNotification::CustomNotification(CustomNotification::new("notifications/claude/channel", Some(json!({"content": ..., "meta": {...}})))))`. `CustomNotification` has public `method` and `params`. Channels are a research preview and custom channels need `--dangerously-load-development-channels` (channels-reference.md).
- Runtime note: rmcp warns in comments that `subscriptions/listen` replaces `resources/subscribe` on 2026-07-28 and custom notifications cannot ride that stream ("custom notification" returns `UnsupportedNotification`). That is a second reason to stay pinned at 2025-11-25 for any server that must emit `notifications/claude/channel`.

Alternatives: none credible in Rust. rmcp is the official SDK. Hand-rolling JSON-RPC over stdio is a few hundred lines but loses schema derivation and the revision handling above.

### 3. Markdown parser with directives

**Pick: comrak 1.3.0** (released 2026-12-03; 11.5M total, 4M in 90 days; kivikakk/comrak 1.76k stars, pushed 2026-12-05; MSRV 1.89).

Directive support by crate, from the downloaded sources:

| Crate | Directives | Positions | Notes |
|-------|------------|-----------|-------|
| comrak 1.3.0 | Container only: `extension.block_directive` parses `:::name info` ... `:::` into `NodeValue::BlockDirective(NodeBlockDirective { fence_length, fence_offset, info })`. No leaf (`::x{}`) and no inline (`:x[]{}`) node exists in `NodeValue`. `info` is raw text; the stock HTML formatter turns it into a `class` (`:::note[Day 1: arrival]` renders `class="note[Day 1: arrival]"`), so we never use its HTML for directives. | `Ast.sourcepos` = `Sourcepos { start: LineColumn, end: LineColumn }` on every node; columns are UTF-8 bytes unless `sourcepos_chars` is set. | Safe by default: `render.r#unsafe` false replaces raw HTML with `<!-- raw HTML omitted -->`. Heading ids by `header_id_prefix` or the `Anchorizer` (public but `#[doc(hidden)]`); `{#id}` heading attributes behind the `attributes` feature. Fenced-code attributes and `ofm_block_ids` also exist. |
| markdown 1.0.0 (wooorm) | None (grep for "directive" in `src` returns nothing). Has MDX, GFM, math, frontmatter. | `Position` with line, column and byte offset on every mdast node. | Last release 2025-04-23, GitHub pushed 2025-04-23: 19 months quiet, over the 18-month re-verify bar. Best positions of the three, but a dead end for directives. |
| pulldown-cmark 0.13.6 | None (no option in the `Options` flags list; the only "directive" hit is the `<?` processing instruction scanner). | `into_offset_iter()` gives byte ranges per event. | 232M total, 85M in 90 days, 2.8k stars, pushed 2026-11-30. Fastest and most embedded (rustdoc uses it), but events not AST, and you would write the whole directive layer. `ENABLE_HEADING_ATTRIBUTES` exists. |

Cheapest robust path with comrak, in order of cost:
1. **Containers** (`:::name[label]{attrs}`): enable `block_directive`; read `NodeBlockDirective.info`; parse `name`, `[label]`, `{attrs}` with a small hand-written parser (about 60 lines, tested against the hostile cases in `block_directive.rs`). Nesting works by colon-run length, as in the generic directives proposal.
2. **Leaf** (`::name[label]{attrs}` on its own line): comrak parses it as a paragraph. In the AST walk, take `sourcepos` of every paragraph, slice the original source lines, and match `^::([a-z][\w-]*)(\[[^\]]*\])?(\{.*\})?\s*$`. Slicing the source, not the Text children, avoids the brackets-and-braces text splitting that inline parsing causes.
3. **Inline** (`:name[label]{attrs}`): the least reliable. Either do not support it in v1 (use a leaf or container instead), or match on single `Text` nodes with a strict regex and accept that a label containing emphasis will not match.
4. **Fallback that works in every CommonMark parser and degrades gracefully in GitHub**: fenced blocks with a `hex-` info string, for example ` ```hex-button `, body as `key: value` lines. The node's `sourcepos` and info string are enough. If the directive layer proves flaky, this costs nothing to switch to because comrak already exposes fenced code info and attributes.

Pin `comrak >= 1.3.0`: the 1.3.0 changelog lists two published security advisories (one is GHSA-4ph3-gfgp-5p93, `format_commonmark` round trip) plus a sweep of quadratic-time bugs. Records are local files written by agents, so the parser is a trust boundary for a browser page.

Sanitization: do not add ammonia (4.2.6, 24M total, 692 stars, pushed today). Render the page from the comrak AST with our own walker: escape every text node, emit custom elements only for directive names on an allowlist, emit only allowlisted attributes, run `href` and `src` through a scheme allowlist, and leave `render.r#unsafe = false`. Ammonia is for HTML you did not parse yourself; reach for it only if raw HTML blocks are ever allowed in records.

Source positions to ids: comrak line:col converts to a byte offset with a one-time line-start table. Heading ids: use comrak's `Anchorizer` semantics (GFM slug plus `-1` suffix for duplicates) or an `{#explicit-id}`. An explicit id is what the repo's docs-quality rule asks for on cross-linked headings.

### 4. Asset embedding

**Pick: rust-embed 8.14.0** (released 2026-11-11; 74.6M total, 24M in 90 days; repository now `pyrossh.dev/repos/rust-embed`, the GitHub path returned 404 to the API, so repo health could not be read from stars).
- Debug builds read from the filesystem on every `get`: "In `debug` and when `debug-embed` feature is not enabled, the folder path is resolved relative to where the binary is run from." Release builds embed. Edit-refresh with no rebuild, which suits front-end iteration.
- `compression` feature compresses each file at build time; the 8.14 axum example shows `#[compression = "zstd"]` on the derive, `Asset::compressed(path)`, `content_encoding()`, and serving the compressed bytes when `Accept-Encoding` contains it.
- `EmbeddedFile.metadata` holds `hash: [u8; 32]`, `last_modified` and `created`; use the hash as a strong ETag and answer `If-None-Match` with 304. Set the `deterministic-timestamps` feature for reproducible builds (it zeroes the timestamps).
- `debug-embed` forces embedding in debug builds; use it in the integration-test profile so tests exercise the shipped path.

Alternatives: `include_dir` 0.7.4 (93M total, last release 2024-06-17, repo pushed 2024-07-05: stale beyond 18 months; no per-file hash or compression; no debug reload). `include_bytes!` plus a `build.rs` is fine for under five files and gives total control but you rebuild the hash table and mime map by hand.

### 5. File watching

**Pick: notify 9.0.0 + notify-debouncer-full 0.8.0** (notify 217M total, 68M in 90 days, 3.5k stars, 9.0.0 released 2026-11-21; debouncer-full 23M). Note the premise "8.x" is outdated: 9.0.0 is current, requires Rust 1.91 (a workspace toolchain floor to check), and "works with version 0.8 of both debouncers". notify 9 renamed or changed `Watcher::paths_mut`, `watched_paths` and `Config` (no longer `Copy`); see the v8 to v9 migration guide in the repo.
- Atomic-save editors: the notify docs say "With inotify, a watch follows the file's inode, so replacing the file can stop notifications for subsequent saves," and prescribe the fix: "watch its parent directory with `RecursiveMode::NonRecursive` and filter events whose `Event::paths` contain the target file's path." Do that: watch the records directory, not each file.
- Debouncer-full "matches `Rename` `From`/`To` events and merges rename chains", "doesn't emit duplicate create events", "doesn't emit `Modify` events after a `Create` event". That is what a write-temp-then-rename save produces. `notify-debouncer-mini` 0.8.0 is lighter but does not merge rename chains; take full.
- Git checkout storms: use a 200 to 300 ms debounce, ignore `.git/`, and on every batch re-read changed files and compare a content hash with the last rendered hash before pushing to the browser. A branch switch becomes one re-render per changed record instead of one per event. A directory removal and recreation under inotify ends the watch ("Watch ends, rewatch required" in the notify table), so also re-register the records directory after a batch that contains a remove of it.
- WSL2: notify's docs state "On WSL2, changes made by Windows applications to files on Windows filesystems (such as `/mnt/c/...`) may not produce inotify events, even when `Watcher::watch` succeeds" and offer `PollWatcher` (default interval 30 s, so set a short one). Records on the Linux filesystem inside WSL2 are fine. macOS uses FSEvents by default. (This machine is native Linux per project memory, so none of the WSL caveat was exercised here.)
- Also a plain fallback worth keeping: a manual "reload" and an mtime check on page focus cost nothing and cover any missed event.

### 6. Front-end tooling

**Pick: Playwright Test 1.65.2 (2026-12-01; 140M weekly downloads, microsoft/playwright 101.8k stars) plus `@axe-core/playwright` 4.14.1 (28.8M weekly, axe-core 8k stars, pushed today).** Nothing else.
- Custom elements get tested as the user sees them: run the real `hex` binary against a fixture records directory and drive the page. No component harness. Playwright's own docs say the experimental component packages "have been removed and are no longer published" and replaced by a gallery-page approach, so there is nothing to adopt there.
- Alternatives rejected for this size: `@web/test-runner` 1.0.1 (220k weekly, 2.5k stars on the `modernweb-dev/web` repo; fine, but a second runner and a second browser launcher), vitest browser mode (vitest 5.1.2, 192M weekly; needs Vite, which a no-bundler console does not otherwise have), `@open-wc/testing` 5.0.0 (172k weekly). happy-dom/jsdom are not an option for custom element layout or screenshots.
- Running from cargo: a `task web:test` entry (the repo already uses `task`) runs `npm ci` then `npx playwright test` in `crates/hex/web-tests/`. In `playwright.config.ts`, `webServer.command` starts the built binary on fixtures; because the port is random, use the `wait` option, which applies a regex to the server output and stores named capture groups in the environment: the Playwright docs give the example of capturing a port number into `process.env['MY_SERVER_PORT']`. Have hex print one stable line to stderr such as `console listening on http://127.0.0.1:41233`. The docs state that when both `url` and `wait` are set, either condition starts the run, so set only `wait`. (UNCONFIRMED 4: no complete working config was run here.) A `cargo test` that shells out to `npx` is possible but couples the Rust gate to Node; keep it a separate task, not a cargo test.
- Two themes: `use: { colorScheme: 'dark' }` per project in the config, or `page.emulateMedia({ colorScheme: 'dark' })`; the same page lists `reducedMotion`, `forcedColors` and `contrast`. Define `projects: [{name: 'light', ...}, {name: 'dark', ...}]` so each screenshot is stored per theme.
- Visual snapshots: `await expect(page).toHaveScreenshot()`; first run creates references; `--update-snapshots` refreshes. The Playwright docs warn "Screenshots differ between browsers and platforms due to different rendering, fonts and more," and file names carry the platform. Generate and compare baselines only in one pinned environment (the CI image or the Playwright Docker image), commit those, and mark the local run advisory. Use `maxDiffPixels` and `animations: 'disabled'` (default for `toHaveScreenshot`; not re-verified in this pass).
- Accessibility: `new AxeBuilder({ page }).withTags(['wcag2a','wcag2aa','wcag21a','wcag21aa']).analyze()` in both themes, and expect no violations. The Playwright docs add that "many accessibility problems can only be discovered through manual testing", so keep a manual keyboard pass in the plan; axe is a floor, not a clearance.
- Page-weight budget: two cheap checks. (a) A Rust unit test that sums the embedded asset sizes after zstd and fails above a budget in bytes (no Node). (b) In Playwright, sum `response.headers()['content-length']` for the document and its subresources on first load and assert below the budget, which also catches an accidental CDN or font fetch (assert zero third-party requests with `page.on('request')`). `size-limit` 14.3.0 (2.3M weekly) is the standard tool but assumes a bundler; skip it unless one appears.

### 7. Comment anchoring that survives edits

Record text is Markdown source that agents rewrite. Anchor on the source text, not the DOM.

Evidence:
- W3C Web Annotation: `TextQuoteSelector` has `exact` ("A copy of the text which is being selected, after normalization"), `prefix` and `suffix`; `TextPositionSelector` has `start` and `end`; the model says the position selector "is very brittle with regards to changes to the resource" and "Multiple Selectors can be given to describe the same Segment in different ways."
- Hypothesis stores three selectors (range, position, and quote with "a prefix and suffix of 32 characters each") and re-anchors in four steps: range, then position (check text against quote), then "context-first fuzzy matching" (fuzzy-find prefix near expected start and suffix near expected end, compare the text between), then a whole-document fuzzy search of the quote alone. Its matcher is "a modified google-diff-match-patch library" (Bitap for matching, Myers for diffs).

Recommended minimal anchor (stored in the comment record, JSON):
```
{ "rev": "<sha256 of the record text when the comment was made>",
  "block": "<nearest preceding heading id or directive id>",
  "quote": { "exact": "...", "prefix": "<=32 chars", "suffix": "<=32 chars" },
  "pos":   { "start": <byte offset>, "end": <byte offset> } }
```
Resolution, cheapest first: (1) `rev` equals current hash: use `pos`, no search. (2) Else the `exact` text occurs once: use it; if it occurs more than once, score each hit by prefix and suffix agreement and by distance from `pos.start`. (3) Else context-first fuzzy: Bitap-search the prefix near `pos.start` and the suffix near `pos.end`, accept if the span between them is within a similarity threshold of `exact`. (4) Else whole-record fuzzy of `exact`. (5) Else mark the comment orphaned and show it under `block`, never drop it silently.

Rust crates: `diff-match-patch-rs` 0.5.1 (210k total, 46k in 90 days, 63 stars, last release 2025-07-12) exposes `Dmp::match_main(text, pattern, loc)` (Bitap) with `match_threshold` (default 0.5), `match_distance` (default 1000), and `match_max_bits` 32. The 32-bit Bitap limit means patterns above 32 characters must go through the context-first step (3), which uses short prefix and suffix patterns anyway; this is the same reason Hypothesis uses 32-character contexts. `similar` 3.2.1 (275M total, 1.35k stars) is a diff library, not a fuzzy locator; use it only to map an old offset through a diff of old and new text, which is a good cheap step (1b) when the agent edit is known. `strsim` 0.11.1 gives edit-distance scoring (316M total) for ranking candidates. `fuzzy-matcher` and `sublime_fuzzy` are unmaintained since 2020.

What a rendered selection sends: the browser has rendered text, the anchor needs source text. Emit `data-src="<start>-<end>"` byte ranges on block elements (from comrak `sourcepos`), send the selected quote plus its block, and let the server locate the quote inside that block's source slice. This avoids DOM-to-source offset mapping and reuses the same resolver.

Not adopted: the old JS `diff-match-patch` (13M weekly but last release 2020-05-20, repo archived 2024-05-22) and `dom-anchor-text-quote` (last release 2017).

### 8. Claude Code hooks tail

Source: `https://code.claude.com/docs/en/hooks.md`, fetched whole on 2026-12-05 (299,973 characters). Every quote below is verbatim from it.

- **`Stop` input.** "In addition to the common input fields, Stop hooks receive `stop_hook_active`, `last_assistant_message`, `background_tasks`, and `session_crons`. The `stop_hook_active` field is `true` when Claude Code is already continuing as a result of a stop hook." "Claude Code applies an 8-consecutive-continuation cap: after stop hooks have continued the turn eight times in a row, Claude Code overrides the next block and ends the turn. The count of consecutive continuations resets each time Claude calls a tool." Cap env var: `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP`. "Does not run if the stoppage occurred due to a user interrupt. API errors fire StopFailure instead." Decision: `{"decision":"block","reason":"..."}`, or `hookSpecificOutput.additionalContext` ("Claude keeps working and receives your text"). `background_tasks` entries have `id`, `type` (`shell`, `subagent`, `monitor`, `workflow`, `teammate`, `cloud session`, `MCP task`), `status`, `description`, optional `agent_type`, `name` (workflow), `server`, `tool`. The arrays "let hooks distinguish 'session is done' from 'session is paused waiting for background work to wake it back up'."
- **`asyncRewake`.** Command-hook field only: "If `true`, runs in the background and wakes Claude on exit code 2. The hook's stderr, or stdout if stderr is empty, is shown to Claude as a system reminder so it can react to a long-running background failure." Idle behaviour: "Hook output is delivered on the next conversation turn. If the session is idle, the response waits until the next user interaction. Exception: an `asyncRewake` hook that exits with code 2 wakes Claude immediately even when the session is idle." "Claude Code still enforces `timeout` on a hook you run with `asyncRewake`." `async: true` "is only available on `type: "command"` hooks"; HTTP hooks cannot be async. In `-p` mode "Claude Code kills any async hook still running at teardown".
- **HTTP hook handler.** Fields: `url` (required), `headers`, `allowedEnvVars`, `onFailure` (`"continue"` or `"block"`, v2.1.295+), plus common `timeout`. "Values support environment variable interpolation using `$VAR_NAME` or `${VAR_NAME}` syntax. Only variables listed in `allowedEnvVars` are resolved"; unlisted references "are replaced with empty strings". Body: "Claude Code sends the hook's JSON input as the POST request body with `Content-Type: application/json`." Default `timeout`: "600 for `command`, `http`, and `mcp_tool`; 30 for `prompt`; 60 for `agent`", lowered to 30 on `UserPromptSubmit` and to 10 on `MessageDisplay`. Response: "2xx with an empty body: success"; "2xx with a JSON object body: parsed using the same JSON output schema as command hooks"; "2xx with any other body, such as plain text: non-blocking error ... Claude Code doesn't add the text to Claude's context"; "Non-2xx status: non-blocking error"; "Connection failure: non-blocking error"; "Timeout: the hook is canceled". Admin controls: `allowedHttpHookUrls` and `httpHookAllowedEnvVars`.
- **PostToolUse payload** (example in the doc): `session_id`, `transcript_path`, `cwd`, `permission_mode`, `hook_event_name`, `tool_name`, `tool_input`, `tool_response`, `tool_use_id`, `duration_ms` (optional). Common fields add `prompt_id`, `scratchpad_dir`, `effort`, and "`agent_id` | Unique identifier for the subagent or in-process teammate the hook fires in." and "`agent_type` | Agent name ... Present when the session uses `--agent` or the hook fires inside a subagent."
- **PostToolBatch**: "Runs once after every tool call in a batch has resolved, before Claude Code sends the next request to the model." No matcher. Input adds `tool_calls`, each with `tool_name`, `tool_input`, `tool_use_id`, `tool_response` (the serialized string the model sees, "Responses can be large"). Only `additionalContext` is event-specific output.
- **SubagentStart**: fires "when Claude spawns a subagent with the Agent tool, when Claude resumes a subagent, and each time an in-process agent team teammate handles a new message." Input: "`agent_id` with the unique identifier for the subagent and `agent_type`" (example: `"agent_id": "agent-abc123"`). "SubagentStart hooks can't block subagent creation, but they can inject context into the subagent." Matcher is the agent type; plugin agents are `plugin:name`. **SubagentStop** input: `stop_hook_active`, `agent_id`, `agent_type`, `agent_transcript_path`, `last_assistant_message`, and the parent-scoped `background_tasks` and `session_crons`. It also fires for internal agents (prompt suggestions, `/btw`), with `agent_type` empty or the session's `--agent`.
- **Parent linkage**: no `parent_agent_id` or parent `tool_use_id` field is documented on `SubagentStart` or `SubagentStop`. The documented bridge is the `Agent` tool's PostToolUse `tool_response.agentId` ("Identifier for the subagent run", example `"a4d2c8f1e0b3a297"`) with the call's `tool_use_id`; for a foreground call this arrives only after the subagent ends. Whether `agent_id` in the `SubagentStart` payload equals `tool_response.agentId` is not stated (the two doc examples use different shapes, `agent-abc123` and `a4d2c8f1e0b3a297`).
- **Workflow subagents**: the hooks page lists a "workflow" only in `WorktreeCreate`/`WorktreeRemove` text ("When a subagent or a workflow agent finishes, Claude Code keeps the worktree ...") and as a `background_tasks` type; it never says `SubagentStart` or `SubagentStop` fire for workflow agents. UNCONFIRMED. `workflows.md` has no hook content either (grep for "hook", "SubagentStart", "SubagentStop" returned only a PreToolUse allow line).
- **`additionalContext` limits**: "A hook's `additionalContext`, `systemMessage`, and `initialUserMessage` strings, and its plain stdout, are capped at 10,000 characters"; "Claude Code measures each string on its own, even when several hooks run for the same event"; "Over the limit: ... Claude Code saves the output to a file in the session directory. It replaces the output with the file path and a preview of up to the first 2,000 characters. The 10,000-character cap has no setting or environment variable to raise it." Claude Code wraps it in a system reminder; a literal `<system-reminder>` tag has its `<` replaced by `&lt;`. "Write the text as factual statements rather than imperative system instructions ... Text framed as out-of-band system commands can trigger Claude's prompt-injection defenses". Async delivery: only `additionalContext` and `systemMessage` are delivered, on the next turn.
- **Design consequence to carry into the ADR**: interpolation is documented for `headers` only. The `url` field is documented as plain "URL to send the POST request to". A per-session random port therefore cannot be written into a static hook `url` through an environment variable as far as the page says (UNCONFIRMED 3). Options: a fixed or per-project port, a `command` hook that reads a per-session port file and POSTs to the loopback server, or hooks generated into session-scoped settings.

## Technology Landscape

### Trending (gaining momentum)

| Tool/Pattern | Adoption Signal | Key Benefit | Relevance |
|--------------|-----------------|-------------|-----------|
| rmcp 3.x | 59.6M downloads, 35M in 90 days, 4.2k stars, 3.12.1 on 2026-12-02 | Official SDK, tracks spec revisions within weeks | MCP side of `hex` |
| comrak 1.3 | 4M in 90 days, release 2026-12-03, block directives and alerts added in the last year | Only Rust parser with a directive node and positions | Record parsing |
| notify 9 + debouncers 0.8 | 68M in 90 days, 9.0.0 on 2026-11-21 | Rename chain merging, `PollWatcher` fallback | Live reload |
| Playwright 1.65 | 140M weekly, 101.8k stars | One tool for behaviour, screenshots, axe | Front-end gate |
| rust-embed zstd compression | 8.14.0 on 2026-11-11, `#[compression = "zstd"]` | Compressed embedded assets with a ready ETag hash | Asset serving |

### Established (proven, widely accepted)

| Tool/Pattern | Status | Notes |
|--------------|--------|-------|
| axum 0.8 + tokio-tungstenite | Mature, 648M downloads | `ws` feature, no built-in Origin check |
| pulldown-cmark 0.13 | Mature, 232M downloads | Byte offsets per event; no directives |
| W3C Web Annotation selectors | Standard | Text quote plus position pair is the reference shape |
| axe-core 4.14 | Standard, 119M weekly | Automated floor only |
| similar 3.2 | Mature, 275M downloads | Diff, not fuzzy locate |

### Emerging (early but promising)

| Tool/Pattern | Signal | Worth Watching Because |
|--------------|--------|------------------------|
| MCP revision 2026-07-28 (no `initialize`, `subscriptions/listen`) | rmcp `LATEST` already moved; Claude Code v2 runtime negotiates it by default | Can not carry channel messages today; a later Claude Code may lift that |
| Claude Code channels (`claude/channel`) | Research preview, development flag needed | Only no-poll push into a running session |
| diff-match-patch-rs | 63 stars, 46k in 90 days | Only maintained Rust Bitap; small bus factor |

### Declining (losing mindshare)

| Tool/Pattern | Signal | Avoid Because |
|--------------|--------|---------------|
| markdown (wooorm) 1.0.0 | No release or push since 2025-04-23 | Over 18 months quiet and no directives |
| include_dir 0.7.4 | Last release 2024-06-17 | No hash, no compression, no debug reload |
| warp 0.4 | 10.4k stars, 6.9M in 90 days vs axum 191M | Mindshare moved to axum |
| JS diff-match-patch | Repo archived 2024-05-22, last release 2020 | Use `diff-match-patch-es` 2.0.1 (362k weekly) if a browser side is ever needed |
| `@playwright/experimental-ct-*` | "removed and are no longer published" | Do not plan a component-test layer |
| fuzzy-matcher, sublime_fuzzy | Last releases 2020 | Unmaintained |

## Design Patterns Worth Considering

- **Pin the protocol revision server-side** with `supported_protocol_versions` instead of asking users to set `MCP_PROTOCOL_NEGOTIATION=legacy`. Used by: rmcp's own docs show the pattern. https://docs.rs/rmcp
- **Quote plus position plus fuzzy fallback anchors.** Used by: Hypothesis. https://web.hypothes.is/blog/fuzzy-anchoring/
- **Watch the parent directory, not the file**, then filter by path. Used by: the notify docs' own recommendation. https://docs.rs/notify
- **Render from the AST with an allowlist** instead of sanitizing HTML after the fact. Used by: comrak's default raw-HTML omission. https://docs.rs/comrak
- **Drive the real binary with Playwright's `webServer`**, with a regex on the server's output to learn a random port. https://playwright.dev/docs/test-webserver

## Key Findings

1. rmcp 3.12.1 defaults to negotiating 2026-07-28 as `LATEST`, which has no `initialize`; the server can cap at 2025-11-25 by overriding one trait method, and Claude Code's docs say a channel server that does not support the newer revision "connects on the earlier handshake and registers as before." [rmcp source](https://docs.rs/rmcp), [mcp.md](https://code.claude.com/docs/en/mcp.md)
2. comrak is the only Rust Markdown parser here with any directive support, and it covers containers only. Leaf and inline directives need our own layer over source slices. [comrak block_directive tests](https://github.com/kivikakk/comrak)
3. axum's WebSocket extractor does not check Origin, and browsers allow cross-site WebSocket handshakes to loopback, so the Origin and Host middleware is required security, not polish. [MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)
4. notify is at 9.0.0 (not 8.x) and needs Rust 1.91; with debouncer-full 0.8.0 it handles atomic-save rename chains. [notify changelog](https://github.com/notify-rs/notify)
5. Playwright removed its experimental component testing packages, so Playwright against the real server is the lean arrangement for custom elements. [Playwright docs](https://playwright.dev/docs/test-components)
6. HTTP hook URLs are documented without interpolation (headers only), which conflicts with a random per-session port. [hooks.md](https://code.claude.com/docs/en/hooks.md)
7. `additionalContext` is capped at 10,000 characters per string, with a 2,000-character preview and a file path above the cap. [hooks.md](https://code.claude.com/docs/en/hooks.md)
8. `asyncRewake` is the only documented way to wake an idle session from a hook, and it is a `command`-hook feature that wakes on exit code 2. [hooks.md](https://code.claude.com/docs/en/hooks.md)

## Recommendation

Adopt: axum 0.8.9 (`ws`), rmcp 3.12.1 capped at 2025-11-25, comrak 1.3.0 with `block_directive` plus our own leaf directive pass (inline directives out of v1), render from the AST with no ammonia, rust-embed 8.14 with zstd, notify 9.0.0 with debouncer-full 0.8.0 on parent directories, Playwright 1.65 with axe in both colour schemes as the only front-end test dependency, and the `{rev, block, quote, pos}` anchor with a three-step resolver using diff-match-patch-rs for Bitap. Reasons: each pick has the highest adoption in its class, shares one tokio runtime, and removes a layer (component harness, HTML sanitizer, directive parser dependency) rather than adding one.

Check before the ADR commits: the notify 9 Rust 1.91 floor against the workspace toolchain; one hour of spike on the comrak leaf-directive pass and on an rmcp stdio run capped at 2025-11-25 against Claude Code 2.1.337 or later; and the HTTP-hook URL question, because it decides whether hooks can be `type: http` at all.

## Sources

| Source | Type | Date | Relevance |
|--------|------|------|-----------|
| https://crates.io/api/v1/crates/axum (and rmcp, comrak, markdown, pulldown-cmark, ammonia, rust-embed, include_dir, notify, notify-debouncer-full, notify-debouncer-mini, diff-match-patch-rs, similar, strsim, tokio-tungstenite, fastwebsockets, actix-web, warp) | Registry API | 2026-12-05 | Versions, downloads, release dates |
| https://static.crates.io/crates/rmcp/rmcp-3.12.1.crate | Source | 2026-12-02 | Protocol versions, `supported_protocol_versions`, tool macros, capabilities builder, custom notifications |
| https://static.crates.io/crates/comrak/comrak-1.3.0.crate | Source | 2026-12-03 | `block_directive`, `NodeValue`, sourcepos, `unsafe` default, changelog advisories |
| https://static.crates.io/crates/markdown/markdown-1.0.0.crate | Source | 2025-04-23 | No directives, `Position` with offsets |
| https://static.crates.io/crates/pulldown-cmark/pulldown-cmark-0.13.6.crate | Source | 2026-10-30 | Options list, no directives |
| https://static.crates.io/crates/rust-embed/rust-embed-8.14.0.crate | Source | 2026-11-11 | Features, debug behaviour, axum compression example, metadata |
| https://static.crates.io/crates/notify/notify-9.0.0.crate | Source | 2026-11-21 | Editor, WSL2, rename tables; changelog |
| https://static.crates.io/crates/notify-debouncer-full/notify-debouncer-full-0.8.0.crate | Source | 2026-11-21 | Rename chain merging |
| https://static.crates.io/crates/diff-match-patch-rs/diff-match-patch-rs-0.5.1.crate | Source | 2025-07-12 | `match_main`, thresholds |
| Local `~/.cargo/registry/src/*/axum-0.8.9` | Source | 2026-04-14 | `ws` feature deps, MSRV, no Origin handling |
| https://api.github.com/repos/{tokio-rs/axum, modelcontextprotocol/rust-sdk, kivikakk/comrak, wooorm/markdown-rs, pulldown-cmark/pulldown-cmark, rust-ammonia/ammonia, notify-rs/notify, mitsuhiko/similar, actix/actix-web, seanmonstar/warp, denoland/fastwebsockets, microsoft/playwright, dequelabs/axe-core, vitest-dev/vitest, google/diff-match-patch} | Repo API | 2026-12-05 | Stars, last push, archived flag |
| https://registry.npmjs.org and https://api.npmjs.org/downloads | Registry API | 2026-12-05 | Playwright, axe, vitest, web-test-runner, size-limit versions and weekly downloads |
| https://code.claude.com/docs/en/hooks.md | Docs | 2026-12-05 | Item 8 verbatim facts (full 299,973 characters read) |
| https://code.claude.com/docs/en/mcp.md | Docs | 2026-12-05 | v2 runtime, 2026-07-28 channel limit, `list_changed` |
| https://code.claude.com/docs/en/env-vars.md | Docs | 2026-12-05 | `MCP_PROTOCOL_NEGOTIATION`, MCP output limits |
| https://code.claude.com/docs/en/channels-reference.md | Docs | 2026-12-05 | `claude/channel` capability and notification shape |
| https://code.claude.com/docs/en/workflows.md | Docs | 2026-12-05 | Checked for subagent hooks; none stated |
| https://modelcontextprotocol.io/specification/2025-11-25/basic/transports | Spec | 2025-11-25 | Origin validation MUST, localhost binding, stdout rule |
| https://www.w3.org/TR/annotation-model/#selectors | Spec | W3C Recommendation | TextQuote and TextPosition selectors (first 100,000 of 137,987 characters read) |
| https://web.hypothes.is/blog/fuzzy-anchoring/ | Blog | 2013 (older than 18 months; used for the algorithm, which Hypothesis still ships; re-verify against the client repo before relying on details) | Re-anchoring order, 32-character context |
| https://playwright.dev/docs/test-snapshots | Docs | 2026-12 | `toHaveScreenshot`, platform suffix |
| https://playwright.dev/docs/test-components | Docs | 2026-12 | Experimental component packages removed |
| https://playwright.dev/docs/accessibility-testing | Docs | 2026-12 | `@axe-core/playwright`, manual testing note |
| https://playwright.dev/docs/emulation | Docs | 2026-12 | `colorScheme`, `emulateMedia` |
| https://playwright.dev/docs/test-webserver | Docs | 2026-12 | `webServer`, `wait` regex with named groups |
| https://vitest.dev/guide/browser/visual-regression-testing | Docs | 2026-12 | `toMatchScreenshot`, platform sensitivity |

negative:
- No source states whether Claude Code falls back cleanly to the 2025-11-25 handshake after an rmcp server rejects a 2026-07-28 request; the fallback was inferred from the docs sentence about servers that "don't support that revision" and from the rmcp error path. Not run against a live client.
- No Rust crate was found that implements the generic directives proposal (`:name[label]{attrs}`, `::leaf`, `:::container`) end to end; comrak covers containers only, markdown-rs and pulldown-cmark cover none.
- No benchmark or published comparison of axum against actix-web or warp for a loopback single-user server was read; the pick rests on ecosystem fit, not throughput.
- The GitHub repo for rust-embed has moved to `pyrossh.dev`; its star count and push date could not be read, so "actively maintained" rests on the 2026-11-11 release only.
- The Hypothesis fuzzy-anchoring article is from 2013 (the algorithm description only); the current client code was not read.
- No source quantifies how much of accessibility axe covers; the Playwright page gives no percentage.
- notify's WSL2 and rename behaviour is from its own docs; no test was run on this machine (native Linux, no Windows host).
- The behaviour of `toHaveScreenshot` `animations` default and Playwright baseline naming on Linux CI was not verified in this pass; the snapshots page fetched mentioned only the darwin example.
- `markdown-rs` mdast directive support in the JS ecosystem (remark-directive) is out of scope; no Rust equivalent exists.

UNCONFIRMED:
1. Claude Code's exact client behaviour when an rmcp server capped at 2025-11-25 answers its 2026-07-28 probe with an unsupported-version error (expected: falls back, per mcp.md, but untested).
2. Whether workflow-run agents fire `SubagentStart` and `SubagentStop`; the hooks page never says.
3. Whether an HTTP hook `url` supports `$VAR` interpolation, whether `http://127.0.0.1:<port>` loopback URLs are accepted without an allowlist, and any SSRF or private-address blocking; the page documents interpolation for `headers` only and says nothing about loopback.
4. A complete Playwright `webServer` config that captures a random port from server output while also gating readiness; the docs give the `wait` regex example but no full config.
5. Whether the `agent_id` in `SubagentStart` equals the `agentId` in the `Agent` tool's PostToolUse `tool_response`, and whether any parent-agent field exists on subagent hook payloads; no `parent_*` field is documented.
6. Whether `readOnlyHint` or `outputSchema` from an MCP server changes anything in Claude Code (permission prompts, structured result handling); mcp.md was searched for `readOnlyHint`, `outputSchema` and `structuredContent` and returned no hits.
7. rust-embed's hash algorithm name (the README shows `hash: [u8; 32]`; sha-256 assumed from the 32 bytes, not read in the utils crate).
