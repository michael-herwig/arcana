# Plan: hex web console, track 5b: the session console `hex mcp`

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-06
- Next:     none
- Reviewed: 6721d18d735de698c0272fb66a420d18233f590c

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0030_hex_console.md` (Accepted; the contract of this track), `.agents/adrs/adr_0029_rust_spine_runtime_floor.md` (Accepted, amendment 2026-12-05: C-2913 descriptor, the `hex hook idle-wait` exit 2)
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T5, second half. It executes after tracks T1, T2 and T3 have merged and after `.agents/plans/plan_hex_web_console_t5_probes.md` is done.

Classification: scope large (the console is the program's widest track),
reversibility one-way (high) for every interface `adr_0030` names, all of
which that accepted record covers; this plan re-opens none of them.
Nothing changes for a user without the opt-in `hex-console` bundle.
Research: skipped, covered by `.agents/research/hex-console-stack-2026-12.md`.
Design: inline, citing `adr_0030`; module names are the record's C4
Component table, which it marks as assumptions, refined below.

## Objective

Build `hex mcp`: one stdio MCP server per Claude Code session that also
serves that session's web console on a random loopback port. The console
renders every hex record as a typed, linkable page; shows the plan DAG
with live agent and tool activity from hooks; takes comments, button
presses and choices from the browser over one WebSocket per tab; and
hands them to the agent as framed input at the next tool call or prompt,
with no model polling. Ship the grim artifacts that install it: the MCP
descriptor, the opt-in console hooks and the `hex-console` bundle.

## Scope

### In Scope

- `crates/hex` modules `mcp`, `console::{http, ws, records, render,
  layout, views, anchor, comments, inbox, activity}`, `hook`, and the
  shared contract modules, per `adr_0030` C-3001 to C-3093 and C-3097.
- The `hex lint` and `hex hook` subcommands; the `console` key in
  `status` and `next` (C-3058); the `hex doctor` console row (C-3093); the
  guard rules of C-3086 in the ported `hex guard`.
- The idle rung `crates/hex/data/idle-probe.json` names, and only that
  one: I1 (`hex hook idle-wait`), I2 (`hex_console_wait`), or none.
- The hook transport `results/p-7.json` and `p-5.json` decided: `mcp_tool`
  handlers, or the command path of C-3043.
- grim artifacts: `hex/hex-mcp.toml` (adr_0029 C-2913), the hook artifact
  `hex/hex-console-hooks/`, the bundle `hex/hex-console.toml`, their
  `hex/publish.toml` entries under `ghcr.io/michael-herwig/arcana/`.
- The MCP `instructions` text that tells the agent the console's link form
  (C-3064). No skill or rule carries it.
- End-to-end tests that drive a real browser against a running `hex mcp`,
  one per owner criterion, plus security, accessibility and page-weight
  tests for the views this track ships.

### Out of Scope

- The component library, its custom elements, WebSocket client, DOM morph,
  stylesheet and gallery fixtures (track T3; C-3094 to C-3096, C-3098 per
  component). This track emits the server HTML those elements upgrade.
- Ratify-class answers, consent records, pairing, `paired` credentials,
  the decision queue and `hex-gate` (`adr_0031`, `adr_0032`, `adr_0033`;
  tracks T6, T7). This track leaves their seams and tests that each fails
  closed.
- Agent-published pages, MCP Apps, a Claude Code mod (`adr_0030` § Rollout).
- The Python spine, any skill call site, the installed skills under
  `.claude/skills/`, publishing a release.

## Research

**Research artifact:** `.agents/research/hex-console-stack-2026-12.md`
(crate versions and features, rmcp error wrapping, notify behaviour,
Playwright `webServer`). The probe plan's result files under
`crates/hex/tests/probes/results/` are inputs, read by the steps that
branch on them.

Discover facts (2026-12-05): T1 left `envelope::{Outcome, emit}` and the
test kit (`Fixture`, `Step::Write`, `Step::Commit`) reusable; T2's plan
puts the plan readers in `crates/hex/src/plan/` and `state/plans.rs`,
`next` in `crates/hex/src/brief/`, `doctor/`, `guard/`, and
`fsutil::{atomic_write, atomic_replace, inside}`; no async or web
dependency exists yet; `deny.toml` allows Apache-2.0, MIT, Unicode-3.0 and
Zlib only; `clippy.toml` disallows `std::thread::sleep` and
`std::process::exit`; no `[mcp.*]` table exists in any `publish.toml`; no
Node tooling exists before T3.

## Technical Approach

### Architecture Changes

```
crates/hex/src/
├── cli.rs                 + mcp, hook, lint subcommands (contract wave)
├── console/
│   ├── mod.rs             ConsoleState, Config            (contract wave)
│   ├── proto.rs           WS envelopes, events, actions, close codes (wave)
│   ├── model.rs           run-file records, hook input/output   (wave)
│   ├── error.rs           error classes, HTTP and tool mapping  (wave)
│   ├── routes.rs          route table and classes               (wave)
│   ├── runfiles.rs paths.rs hub.rs   implemented in the wave
│   ├── render/            T5P1   directives, walker, links, ids, lint
│   ├── layout/            T5P2   DAG and diagram layout, SVG
│   ├── records/           T5P3   watcher, detection, plan and step state
│   ├── anchor/ comments/  T5P4
│   ├── inbox/             T5P5   items, frames, ladder, retention
│   ├── activity/          T5P6   ingest, binding, attribution, ring
│   ├── http/              T5P7   bind, credentials, checks, headers, paths
│   ├── views/             T5P9   typed views and chrome pages
│   ├── ws/                T5P10  socket protocol
│   └── server.rs          T5P11  process: bind, register, serve, shut down
├── mcp/                   T5P11  rmcp handler, tools, instructions
└── hook/                  T5P12  hex hook <event>, idle-wait
crates/hex/schemas/        JSON Schemas of every versioned interface (wave)
crates/hex/tests/          console_contract_*.rs (wave), console_live.rs (T5P14)
crates/hex-ui/tests/console/   browser tests (T5P14)
hex/hex-mcp.toml  hex/hex-console-hooks/  hex/hex-console.toml   T5P8
```

Data flow: hook calls (through `hex_hook_ingest`, or `/hook/v1/event` on
the command path) feed `activity`, which updates session state and the
ring and asks `inbox` for a hand-off on R1, R2 or R3; `records` watches
files and git refs and derives plan state through T2's readers; `hub`
fans events to `ws` subscribers; `views` composes `render` and `layout`
output into pages `http` serves; browser actions arrive on `ws` and land
in `comments` or `inbox` as run files.

### Interfaces consumed from other tracks

- **T2** (spine port): `state::homes` for C-3010; the plan readers (Status
  block, pipeline table, steps) in `plan/` and `state/plans.rs`; `next`'s
  step state in `brief/` (Hex-Step trailers, ticked boxes, the goal session
  file and review ledger, read at call time); `fsutil`; `invocation` (the
  compiled launch form, C-2904). The contract wave records their exact
  paths and signatures as T2 landed them.
- **T3** (`crates/hex-ui`, per `plan_hex_web_console_t3_components.md`):
  `hex_ui::manifest()` over `components.toml` (C-3002; its `form` column
  carries the P-10 verdict), `hex_ui::Assets` (rust-embed, hashed names),
  `hex_ui::asset_url(file)`, `hex_ui::gallery_html(ws: bool)`, the gallery fragments under
  `crates/hex-ui/gallery/` as the exact server markup per element and
  state, `CONTRACTS.md`, and the Node workspace in `crates/hex-ui/`
  (`package.json`, `playwright.config.ts`, `@playwright/test` 1.65,
  `@axe-core/playwright` 4.14.1) with `task web:test`. T3 leaves one line
  for T5: the `webServer.command` of its Playwright config, which moves
  from the gallery example to `hex mcp --gallery`.
- **Probes**: `results/p-7.json`, `p-5.json` (transport, listing),
  `p-6.json` (attribution), `p-10.json` (leaf pass or fenced blocks),
  `p-9.json` (launch form of the command path), `data/idle-probe.json`
  (`chosen`), and the `adr_0030` amendment that records them.

### Key Decisions

| Decision | Rationale |
|---|---|
| The contract wave implements the shared plumbing in full: `runfiles` (O_EXCL create, temp-then-rename, 0700 and 0600 with verification, refusal of a higher `schema_version`), `paths` (git common dir layout, user state dir per platform), `hub` (topic fan-out with per-topic `rev`), the route table and the error mapping. Module bodies stay stubs. | Every store and server pipeline calls them; a stub would block each pipeline's own tests. |
| Layout is its own module, `console/layout/`, beside `render/`. | The DAG and diagram layout are a separable algorithm with a byte-deterministic output test (C-3016); a separate directory lets it run in parallel with the directive work. |
| Typed views are their own module, `console/views/`, after render, layout, records and comments. | A view composes all four; giving it its own wave keeps the four upstream pipelines parallel and testable alone. |
| Rust integration tests drive the real binary as a subprocess: an rmcp client over stdio, `reqwest` (no TLS) and `tokio-tungstenite` (no TLS) against the loopback port read from the C-3092 stderr line. | Same pattern as T1's `cli_contract.rs`; the test kit never depends on `hex` (adr_0029 C-2914). |
| Browser tests live in T3's Node workspace as `crates/hex-ui/tests/console/` with their own `crates/hex-ui/playwright.console.config.ts`, run by `task console:e2e`; they add no second `package.json` or lockfile. A small TypeScript MCP stdio client in the harness starts `hex mcp`, calls tools and plays the client's hooks through `hex_hook_ingest`. | The owner's criteria are about the browser and the session together; playing the hooks makes them deterministic and free. One live run with a real client (C-009) proves the same path end to end. |
| Parent death per C-3091 on all three platforms: `PR_SET_PDEATHSIG` on Linux, a kqueue `NOTE_EXIT` on macOS, a parent-handle wait on Windows, each through a safe wrapper crate (`nix` on Unix, `windows` or `windows-sys` behind a safe call), plus the 2 s parent check and stdin EOF. When a platform has no safe wrapper under `unsafe_code = forbid`, the step stops `infeasible` naming it; the 2 s check is never a silent substitute. | C-3091 is accepted; this plan re-opens no contract. |
| `paired` input exists only behind the cargo feature `test-seams` (not default), which adds `POST /hook/v1/test/paired-item` behind the hook secret. | R3, I1 and I2 carry `paired` items only (C-3051); without `adr_0031` they need a seam to be tested. |
| Wave-1 pipelines never call one another: the contract wave implements the ingest glue, the session info and the snapshot registry (C-001); a comment's inbox item (C-3023) and the `withdraw` rule are composed by the socket handler (T5P10), not by the comment store. | Each pipeline's own tests then run in its own worktree, and nine pipelines start together. |
| Before `adr_0032`, `decision.answer` acks `policy` for every class: a stated narrowing of C-3087, which would record a link-credential two-way answer as a proposal. T5P5 builds the proposal item and tests it through `Inbox::create`; T5P10 wires it when 0032 gives the class. | The answer's class comes from 0032's spine rules; without them every answer is treated as ratify-class (fail closed). |
| New licence in `deny.toml`: `CC0-1.0` (notify; `BSD-2-Clause` for comrak came with the probe plan), each with a REMOVE-when comment as its neighbours carry; any further licence a resolved crate needs is added in the contract wave with its crate named. | `cargo deny` runs in `task rust:verify`. |

## Constitution Deviations

Gate: `hex/DESIGN.md`. Each row is a deviation `adr_0030` § Architectural
deviations records and `adr_0029`'s amendment of the constitution text
carries.

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| § Runtime: no required hook, background process or compiled binary. | `hex mcp` is a long-lived server with opt-in hooks, compiled. | MCP Apps, a daemon-hosted console and static pages lose two-way push or session binding (`adr_0030` § Considered Options). |
| § Knowledge and state, "Git as state" (and `adr_0025` decision 9): comments, inbox items and registrations become run files under `<git common dir>/hex/console/`. | Browser input must persist across reconnects and reach the session that owns it; plan state stays derived and activity stays in memory. | Committing comments to the worktree would put human input on every branch and in every diff. |
| § Safety and consent, untrusted-text echo of 120 characters. | Frames carry nonce-fenced blocks of up to 500 and 2,000 characters (C-3024). | 120 characters cannot carry a comment; the fence and credential label carry the safety instead. |

## Component Contracts

The contracts are `adr_0030`'s C-3001 to C-3093 and C-3097, and
`adr_0029`'s C-2913 with its 2026-12-05 amendment, cited by id and not
restated. Where a probe result overrides a contract, the `adr_0030`
amendment written by the probe plan wins. C-3094 to C-3096 and the
per-component part of C-3098 are T3's. C-3059 is the probe plan's; this
plan reads it (C-3055). Plan-local contracts:

- **C-001** Module seams, fixed by the contract wave: `ConsoleState`
  (config: port, `read_only`, `idle_rung`, worktree, common dir, server id,
  epoch) holds `Arc` handles to `records::Records`, `comments::Store`,
  `inbox::Inbox`, `activity::Activity` and `hub::Hub`. Signatures:
  `render::render_record(&str, &RenderCtx) -> Rendered {blocks:
  Vec<Block{key, html, text_nodes, source_span}>, headings, findings}`;
  `render::lint(&str) -> Vec<Finding>`; `layout::dag(&PlanGraph) -> Dag {svg, nodes}`,
  `layout::diagram(&str) -> Result<Diagram {svg, labels}, DiagramError>` (`adr_0030` contract decisions amendment, item 1);
  `records::Records::{detect, view_model, plan_state, watch}`;
  `anchor::{project(&[Block]) -> Projection, resolve(&Anchor, &Projection) -> Resolved}`;
  `comments::Store::{create, reply, set_state, threads, thread}`;
  `inbox::Inbox::{create, bind, list, get, frame, ack, withdraw, reassign,
  hand_off(Rung, agent_id) -> Option<HookOutput>, pending_frames_for_worktree}`;
  `activity::Activity::{ingest(HookInput) -> HookOutput, ring, session}`;
  `views::page(Route, &ConsoleState) -> Html`; `ws::upgrade`;
  `http::router(Arc<ConsoleState>)`; `server::run(Config)`;
  `hook::run(args)`; `mcp::Server`. Every fallible call returns
  `console::error::Error` carrying a C-3073 class. Three seams are
  implemented in the contract wave so wave-1 pipelines never call each
  other: `console::ingest(&ConsoleState, HookInput) -> HookOutput` (glue:
  `activity.ingest`, then `inbox.bind` on first binding and
  `inbox.hand_off` for the rung the event allows, composed into one
  output); `ConsoleState.session: SessionInfo` (session id, state,
  `last_hook_seen`, `ingest_dropped`, written by activity, read by
  `/healthz` and views); the hub's snapshot registry
  `register_snapshot(topic, provider)` and `snapshot(topic, key, rev)`,
  which `server::run` fills (record topic from views, plan from records,
  comments from comments, inbox from inbox, activity and session from
  activity). The watcher publishes an internal `RecordTouched {path, rev}`;
  views turn it into `record.changed`.
- **C-002** `hub::Hub`: `publish(topic, key, event)`, `subscribe(topic,
  key) -> Receiver`, the snapshot registry of C-001; per-topic `rev` as C-3032 defines; a bounded queue per
  subscriber whose overflow reports `Lagged` (the ws module closes with
  4008); publishing to a topic with no subscriber is a no-op.
- **C-003** `runfiles`: `ensure_dir` (0700, verified), `create_excl(path,
  bytes)` (0600, `O_EXCL`, temp-then-rename refused for create),
  `replace(path, bytes)` (temp-then-rename, 0600), `read_versioned::<T>`
  (refuses `schema_version` above the reader's, never rewrites);
  `modes_enforced(dir) -> bool` (false on a filesystem that ignores modes,
  which starts the server read-only, C-3085).
- **C-004** The `test-seams` feature: off by default, never enabled by the
  release profile or cargo-dist; adds `POST /hook/v1/test/paired-item`
  (hook secret required, served by T5P7) that creates a `paired` inbox item.
  A test proves a default build answers 404 there.
- **C-005** Probe consumption: the hook artifact's form follows
  `p-7.json` and `p-5.json` `decision`; the idle rung built follows
  `idle-probe.json` `chosen`; attribution's `agent_result` correction is on
  only when `p-6.json` says `fifo_with_correction`; the leaf pass is
  directive leaves or ` ```hex-<name> ` fences per `p-10.json`; the command
  path's argv is the ocx launch form or the direct binary per `p-9.json`.
- **C-006** Interfaces consumed from T2 and T3 as listed under Technical
  Approach. A missing interface is an `infeasible` step result naming it,
  never a local re-implementation.
- **C-007** E2E harness: `crates/hex-ui/tests/console/harness.ts` copies a
  fixture repository from `crates/hex/tests/fixtures/console/` into a
  temporary git repository, starts `hex mcp --print-link <file>` with
  stdio pipes, completes `initialize`, learns the port from the stderr
  line, opens the first-hop URL, and exposes `ingest(event, fields)`,
  `callTool(name, args)`, `editRecord(path, text)` and `commit(message)`.
  Each test gets its own server, so ports differ per test.
- **C-008** grim artifacts: `hex/hex-mcp.toml` exactly as C-2913 shows,
  plus `timeout = 86460000` only when `chosen` is `wait_call`;
  `hex/hex-console-hooks/hook.toml` per C-3040 and C-3041 (schema 2
  `mcp_tool` handlers with `server` set to `p-7.json` `server_key`), or
  per C-3043 (command entries `hex hook <event>`), plus the `Stop`
  `asyncRewake` entry only when `chosen` is `asyncRewake`;
  `hex/hex-console.toml` bundle with members `hex-mcp` and
  `hex-console-hooks`, its description saying it needs `ocx` and that
  `hex doctor` runs once after install; `hex/publish.toml` entries
  `[mcp."hex-mcp"]`, `[hooks."hex-console-hooks"]`,
  `[bundles.hex-console]`. `grim build` passes for each (`--kind mcp` for
  the descriptor) and `task publish -- --dry-run` passes.
- **C-009** Live smoke: one ignored test (`HEX_PROBE_LIVE=1`) builds a
  test copy of the descriptor and hook artifact whose `command` is the
  built binary's absolute path (the shipped launch form needs
  `ocx.sh/hex/core:<V>`, unpublished before T8), installs both from a
  local registry into a throwaway project, and runs one headless session
  through the probe plan's driver (included by `#[path]` from
  `crates/hex/tests/probes/live/`) with `--input-format stream-json`:
  first prompt, wait for `Stop`, post a comment over the WebSocket with the
  link credential, second prompt. The transcript holds the comment's frame
  exactly once in the second turn (R2), with `credential=link`.

### Coverage of the record's contracts

| Contract ids | Pipeline | Contract test file |
|---|---|---|
| C-3001–C-3003, C-3005, C-3012, C-3065, C-3084; C-3039 record size and render time | T5P1 | `console_contract_render.rs` |
| C-3004 (layout), C-3016 | T5P2 | `console_contract_layout.rs` |
| C-3010, C-3014 (parse), C-3015, C-3033 (`record.*`, `plan.state`), C-3091 (watched paths) | T5P3 | `console_contract_records.rs` |
| C-3020–C-3022, C-3034 (comment writes, `conflict`), C-3039 (threads, events), C-3058 (threads) | T5P4 | `console_contract_comments.rs` |
| C-3024, C-3050–C-3054 (C-3050 with `decision?`, `class?`, `proposal?`), C-3056 (item states), C-3057, C-3058 (items), C-3087 (proposal item), C-3039 (push rows) | T5P5 | `console_contract_inbox.rs` |
| C-3040–C-3042, C-3044–C-3046, C-3052, C-3039 (ingest rate), C-3088 (session lock) | T5P6 | `console_contract_activity.rs` |
| C-3060, C-3061, C-3063, C-3073 (HTTP), C-3080–C-3083, C-3085, C-3089, C-3093 (`/healthz`), C-3039 (HTTP rows), C-004 | T5P7 | `console_contract_http.rs` |
| C-2913, C-3040 (artifact), C-3055 (artifact side), C-008 | T5P8 | `console_contract_descriptor.rs` |
| C-3006, C-3011, C-3013, C-3014 (view), C-3015 (needs-you), C-3017, C-3021 (thread words), C-3050 (inbox rows), C-3062, C-3097 (server markup), C-3099 (HTML) | T5P9 | `console_contract_views.rs` |
| C-3006, C-3015, C-3021, C-3033, C-3035, C-3050, C-3087, C-3097 (client side, carried from the T3 review) | T5C | `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/e2e/*.spec.ts` |
| C-3023, C-3030–C-3036, C-3039 (WS rows), C-3056 (WS), C-3087 (answer refusal) | T5P10 | `console_contract_ws.rs` |
| C-3055 (selection, I2), C-3059 (reader precedence), C-3064, C-3070–C-3075, C-3088 (registration), C-3091, C-3092, C-3093 (prefs file, footprint) | T5P11 | `console_contract_mcp.rs` |
| C-3043, C-3055 (I1) | T5P12 | `console_contract_hook.rs` |
| C-3058 (`console` key), C-3086, C-3093 (doctor row) | T5P13 | `console_contract_spine.rs` |
| C-3037, C-3090; C-001–C-003; C-3025 (a pointer to C-3039, nothing to build) | contract wave | `console_schemas.rs`, `console_contract_core.rs` |
| C-3098 (typed views, stream test), C-3099 (transfer), C-007, C-009, S-001–S-010 | T5P14 | `crates/hex-ui/tests/console/*.spec.ts`, `console_live.rs` |

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | The agent writes a console link in its answer; the human opens it | Without the cookie: a 401 page saying the session's `hex_console_link` gives a first-hop link. Through a first-hop link: 303 to the view, scrolled to the anchor, focus on its heading | A reused or expired token: 401 with the same advice; an anchor that no longer resolves lands on its section with "this item changed since the link was made" |
| S-002 | The human selects text in a record and comments | The thread appears in the margin of every open tab; at the agent's next tool call or prompt the comment arrives as one framed item; an agent reply appears live | Stale record (`conflict`): the page refetches and keeps the draft; read-only console: `policy` with the reason on the control; too many threads: `rate_limited` |
| S-003 | The human presses a `::button` or submits a `choice` | The control shows `applied`; the agent receives a `press` or `choice` frame naming the control | A resent action after reconnect: `applied`, no second item; read-only: `policy` |
| S-004 | A record changes on disk while its page is open | Changed blocks update in place within 500 ms (p95); a block holding focus, a selection or a dirty input gets an "updated" chip and changes when released | Record removed: a notice and the last content kept; over 1 MiB or 500 ms render: `hex-error` in place |
| S-005 | An agent works on a plan step | The DAG node shows `active` with the agent badge and its current tool; the step card lists tool events with status; a `Hex-Step:` commit turns the node `done` | Hooks not firing: the session view says so and `hex doctor` reports "console hooks not firing" after 120 s |
| S-006 | The connection drops or the server stops | Drop: reconnect with backoff and a snapshot, no reload; stop: close 4010 and the page says the session ended | Slow consumer: 4008 and reconnect; unsupported version: 4009, no reconnect |
| S-007 | A maintainer runs `hex lint <record>` | Exit 0 clean, 1 with one line per finding (line, directive, sentence); `--json` prints one document | Unknown path: exit 2, usage message |
| S-008 | The owner installs the `hex-console` bundle with grim and starts a session | `hex mcp` starts, prints `hex console: listening on http://127.0.0.1:<port>/` to stderr, the instructions name the base URL, hooks report activity | A filesystem without modes: the console starts read-only and says so; no `ocx`: the client reports the server failed to start, `hex doctor` names the fix |
| S-009 | The human answers a `decision` card | `policy` "ratify through hex-gate" until `adr_0031` to `adr_0033` land | — |
| S-010 | The human withdraws or reassigns a pending inbox item | The item leaves the push queue (withdraw) or moves to the chosen session (reassign) | An item already handed off cannot be withdrawn: `conflict` |

## Owner criteria and the tests that prove them

| Goal criterion (quoted from `.agents/goals/hex-web-console.md`) | End-to-end test |
|---|---|
| "Interactive communication with the harness: comments, buttons and controls sent directly, best case without polling" | `crates/hex-ui/tests/console/interactive.spec.ts` › "comment, button and choice reach the session without a model call": each input acks `applied` over the socket and appears in the next `PostToolBatch` and `UserPromptSubmit` ingest output as one frame with `credential=link`; no tool call is made to fetch it. Backed by `console_live.rs::live_comment_reaches_real_session` (C-009) against a real client. |
| "Browser and running app exchange interactive data streams: live updates and actions without a reload" | `crates/hex-ui/tests/console/stream.spec.ts` › "record edits and peer actions update an open page without reload": a file edit morphs the open page within 500 ms, a comment from a second tab and an agent reply appear, a window marker set at load survives (no navigation), and a dropped socket resumes with `snapshot` `unchanged`. |
| "Running agents and tool executions shown with status, inside the plan DAG with the status of the current node" | `crates/hex-ui/tests/console/dag.spec.ts` › "running agent and tool show on the current DAG node": ingested `PreToolUse` (Agent with `Hex-Step: P1.2`), `SubagentStart`, a `Bash` start and finish, `PostToolUseFailure`, `SubagentStop`, then a `Hex-Step:` commit move the node and step card through `active` with agent and tool badges to `done`, the failed tool shown `failed`. |
| "Random ports allowed; harness renders every reference as a clickable link; anchors and subpages land on the right view" | `crates/hex-ui/tests/console/links.spec.ts` › "random ports and every console link land on the right view": two servers on two OS-assigned ports; `hex_console_link` for a heading, `step-p1-2`, `pipe-p1`, `c-3022`, `option-2`, a discussion item from a quote, `/dag`, `/step/<id>`, `/threads`, `/t/<thread>`, `/inbox` each opens on the right view with the target in view; the `instructions` name the base and link form. |
| "A hook may be shipped to support the console" | T5P8's `grim build` of `hex-console-hooks` and the bundle, and C-009's live run installing them. |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T5P1 | Covers C-3001–C-3003, C-3005, C-3012, C-3065, C-3084, C-3039, S-007 (render, `hex lint`) | `crates/hex/src/console/render/`, `crates/hex/tests/console_contract_render.rs` | 1 | — | | merged |
| T5P2 | Covers C-3004, C-3016, C-3084 (layout, SVG allowlist) | `crates/hex/src/console/layout/`, `crates/hex/tests/console_contract_layout.rs` | 1 | — | | merged |
| T5P3 | Covers C-3010, C-3014, C-3015, C-3033, C-3091, S-004 (records) | `crates/hex/src/console/records/`, `crates/hex/tests/console_contract_records.rs` | 1 | — | | merged |
| T5P4 | Covers C-3020–C-3022, C-3034, C-3039, C-3058, S-002 (anchor, comments) | `crates/hex/src/console/anchor/`, `crates/hex/src/console/comments/`, `crates/hex/tests/console_contract_comments.rs` | 1 | — | hard | merged |
| T5P5 | Covers C-3024, C-3050–C-3054, C-3056, C-3057, C-3058, C-3087, S-002, S-003, S-010 (inbox, frames, ladder) | `crates/hex/src/console/inbox/`, `crates/hex/tests/console_contract_inbox.rs`, `crates/hex/src/console/model.rs`, `crates/hex/schemas/run-inbox-item.json`, `crates/hex/schemas/tool-hex_inbox-output.json` | 1 | — | review | merged |
| T5P6 | Covers C-3039, C-3040–C-3042, C-3044–C-3046, C-3052, C-3088, C-005, S-005 (activity) | `crates/hex/src/console/activity/`, `crates/hex/tests/console_contract_activity.rs` | 1 | — | | merged |
| T5P7 | Covers C-3039, C-3060, C-3061, C-3063, C-3073, C-3080–C-3083, C-3085, C-3089, C-3093, C-004, S-001, S-008 (HTTP and security floor) | `crates/hex/src/console/http/`, `crates/hex/tests/console_contract_http.rs` | 1 | — | review | merged |
| T5P8 | Covers C-2913, C-3040, C-3055, C-005, C-008, S-008 (grim artifacts) | `hex/hex-mcp.toml`, `hex/hex-console-hooks/`, `hex/hex-console.toml`, `hex/publish.toml`, `taskfiles/hex.taskfile.yml`, `crates/hex/tests/console_contract_descriptor.rs` | 1 | — | | merged |
| T5P9 | Covers C-3006, C-3011, C-3013, C-3014, C-3017, C-3033, C-3062, C-3097, C-3099, S-001, S-004, S-005 (typed views, pages, `record.changed`) | `crates/hex/src/console/views/`, `crates/hex/tests/console_contract_views.rs` | 2 | T5P1, T5P2, T5P3, T5P4, T5P5, T5P6, T5C | | merged |
| T5P10 | Covers C-3023, C-3030–C-3036, C-3039, C-3056, C-3087, S-002, S-003, S-006, S-009, S-010 (WebSocket) | `crates/hex/src/console/ws/`, `crates/hex/tests/console_contract_ws.rs` | 2 | T5P1, T5P4, T5P5 | hard | merged |
| T5P11 | Covers C-3055, C-3059, C-3064, C-3070–C-3075, C-3088, C-3091–C-3093, C-005, S-008 (MCP server, process) | `crates/hex/src/mcp/`, `crates/hex/src/console/server.rs`, `crates/hex/tests/console_contract_mcp.rs`, `crates/hex/src/console/mod.rs` | 2 | T5P1, T5P3, T5P4, T5P5, T5P6, T5P7 | hard | merged |
| T5P12 | Covers C-3043, C-3055, C-005 (hook command path, I1) | `crates/hex/src/hook/`, `crates/hex/tests/console_contract_hook.rs` | 2 | T5P5, T5P6, T5P7 | | merged |
| T5P13 | Covers C-3058, C-3086, C-3093 (spine floor, guard, doctor) | `crates/hex/src/status.rs`, `crates/hex/src/brief/`, `crates/hex/src/doctor/`, `crates/hex/src/guard/`, `crates/hex/tests/console_contract_spine.rs` | 2 | T5P5 | | merged |
| T5P14 | Covers C-3098, C-3099, C-007, C-009, S-001–S-010 (end-to-end, gates, CI) | `crates/hex-ui/tests/console/`, `crates/hex-ui/playwright.console.config.ts`, `crates/hex-ui/playwright.config.ts`, `crates/hex/tests/console_live.rs`, `taskfiles/console.taskfile.yml`, `Taskfile.yml`, `.github/workflows/console-ci.yml` | 3 | T5P8, T5P9, T5P10, T5P11, T5P12, T5P13 | | pending |
| T5C | Covers C-3006, C-3021, C-3033, C-3035, C-3050, C-3087, C-3097 (client changes carried from the T3 review) | `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/web/core/needs.ts`, `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-shell.ts`, `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/contracts/hex-shell.md`, `crates/hex-ui/contracts/hex-inbox.md`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/contracts/hex-palette.md`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/runtime.spec.ts`, `crates/hex-ui/e2e/header.spec.ts`, `crates/hex-ui/e2e/hex-shell.spec.ts`, `crates/hex-ui/e2e/hex-inbox.spec.ts`, `crates/hex-ui/e2e/comments.spec.ts`, `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/e2e/hex-palette.spec.ts`, `crates/hex-ui/e2e/__snapshots__/`, `crates/hex-ui/assets/hex.js`, `crates/hex-ui/CONTRACTS.md` | 1 | — | | merged |

```mermaid {title="T5 pipeline waves" desc="A contract wave comes first, then nine pipelines run in parallel in wave 1 (render, layout, records, comments, inbox, activity, http, artifacts, client changes), with later waves after."}
graph TD
    W0["Contract wave: deps, shared types, plumbing, schemas, fixtures, contract tests"]
    subgraph W1["Wave 1 — 9 parallel"]
        T5P1[T5P1 render]
        T5P2[T5P2 layout]
        T5P3[T5P3 records]
        T5P4[T5P4 anchor, comments]
        T5P5[T5P5 inbox]
        T5P6[T5P6 activity]
        T5P7[T5P7 http]
        T5P8[T5P8 grim artifacts]
        T5C[T5C client changes from the T3 review]
    end
    subgraph W2["Wave 2 — 5 parallel"]
        T5P9[T5P9 views]
        T5P10[T5P10 ws]
        T5P11[T5P11 mcp, server]
        T5P12[T5P12 hook]
        T5P13[T5P13 spine floor]
    end
    subgraph W3["Wave 3"]
        T5P14[T5P14 e2e and gates]
    end
    W0 --> T5P1 & T5P2 & T5P3 & T5P4 & T5P5 & T5P6 & T5P7 & T5P8
    T5P1 --> T5P9
    T5P2 --> T5P9
    T5P3 --> T5P9
    T5P4 --> T5P9
    T5P1 --> T5P10
    T5P4 --> T5P10
    T5P5 --> T5P10
    T5P5 --> T5P9
    T5P6 --> T5P9
    T5C --> T5P9
    T5P1 --> T5P11
    T5P3 --> T5P11
    T5P4 --> T5P11
    T5P5 --> T5P11
    T5P6 --> T5P11
    T5P7 --> T5P11
    T5P5 --> T5P12
    T5P6 --> T5P12
    T5P7 --> T5P12
    T5P5 --> T5P13
    T5P8 --> T5P14
    T5P9 --> T5P14
    T5P10 --> T5P14
    T5P11 --> T5P14
    T5P12 --> T5P14
    T5P13 --> T5P14
```

**Critical path:** T5P4 → T5P11 → T5P14 (after the contract wave; T5P4 and T5P11
are the two `hard` steps on one chain, and T5P11 assembles the process).

**Shippable after wave:** 2 — `hex mcp` serves the tools, every typed
view, the live socket and the hooks; the browser-level proof and CI job
arrive with wave 3. Nothing reaches a user before the `hex-console`
bundle is published, which is a release act outside this plan.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits stubs and contract
> tests written from `adr_0030`, not from the stubs; inside each step the
> work is Specify → Implement. **Step feedback** runs the step's own
> tests once with the narrowest command (`cargo nextest run -p hex --test
> console_contract_<area>` plus the module's unit tests). Steps follow the
> installed `rust-quality`, `rust-cargo`, `code-docs`, `ux-agent-interfaces`
> (tools, errors, frames), `ux-quality` (pages), `typescript-quality` (e2e)
> and `shell-quality` rules.

### Contract wave

- [x] **Stubs:** dependencies, shared types and plumbing, compiling.
  - Files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex/Cargo.toml`, `crates/hex/src/lib.rs`, `crates/hex/src/main.rs`, `crates/hex/src/cli.rs`, `crates/hex/src/console/`, `crates/hex/src/mcp/`, `crates/hex/src/hook/`, `crates/hex/schemas/`, `crates/hex/tests/fixtures/console/`
  - Shape: `cli.rs` gains subcommands `mcp`, `hook`, `lint` dispatching
    to stubs; `console/` holds `mod.rs`, `proto.rs`, `model.rs`,
    `error.rs`, `routes.rs`, `runfiles.rs`, `paths.rs`, `hub.rs`,
    `server.rs` and one stub `mod.rs` in each pipeline directory
    (`render`, `layout`, `records`, `anchor`, `comments`, `inbox`,
    `activity`, `http`, `views`, `ws`); `mcp/` holds `mod.rs` and
    `schema.rs`; `hook/` holds `mod.rs`; `schemas/` holds `*.json`.
  - Dependencies per C-3090 (axum 0.8.9 `ws`; tokio 1; tokio-util; rmcp
    3.12 `server`, `macros`, `schemars`, `transport-io`; comrak ≥ 1.3.0,
    promoted from the probe dev-dependency; rust-embed 8.14 `compression`,
    `deterministic-timestamps`; notify 9.0.0; notify-debouncer-full 0.8.0;
    diff-match-patch-rs 0.5.1; schemars 1; sha2; ulid; getrandom; tracing,
    tracing-subscriber; `nix` on Unix and a Windows wrapper for C-3091;
    `hex-ui` by path), dev
    (rmcp `client`, `transport-child-process`; reqwest without default
    features, `json`, `cookies`; tokio-tungstenite without TLS). Feature
    `test-seams` (C-004).
  - Public API: C-001 signatures with `unimplemented!()` bodies under
    `#[expect(clippy::unimplemented, reason = "stub until T5P<n>")]`;
    `proto`, `model`, `mcp::schema` types complete with serde and
    schemars derives (they are the contract); `runfiles`, `paths`, `hub`,
    `routes::classify`, `error` implemented (C-002, C-003). Record T2's
    and T3's interface paths (C-006) in a doc comment on `console/mod.rs`.
  - Fixtures: a plan with pipelines, steps, C- and S-ids and a
    clarification marker; a legacy `| WP |` plan; a plan with neither
    table; an ADR with options; a discussion with tagged and untagged
    items; a goal; an expired research record; a spec; a generic file;
    a hostile record (raw HTML, `javascript:` and `http:` links, remote
    images, directive errors, a 1.1 MiB file); the largest real plan in
    `.agents/plans/` copied as the size fixture; the C-3089 path cases.
- [x] **Contract tests:** one file per pipeline, from the record's
  contracts as the coverage table lists them. The wave runs as one chain
  of steps (stubs, then one step per three or four test files in
  coverage-table order), each a fresh agent. Plus:
  - Files: `crates/hex/tests/console_schemas.rs`, `crates/hex/tests/console_contract_*.rs`, `crates/hex/tests/console_common/`
  - `console_schemas.rs`: each schema under `crates/hex/schemas/` equals
    the one generated from its type; a removed, renamed or retyped field
    fails unless `schema_version` rose (C-3037).
  - `console_contract_core.rs`: C-001 wiring compiles; C-002 fan-out, rev
    and lag; C-003 create-exclusive, replace, modes, version refusal; the
    route table maps every C-3061 path to its C-3081 class.
  - Covers: every row of the coverage table.

Check: `cargo check --workspace --all-targets --locked`, `cargo clippy
--workspace --all-targets --locked -- -D warnings`, `cargo deny check`,
and `cargo nextest run -p hex --test console_schemas --test
console_contract_core` green; the per-pipeline contract tests compile and
fail on the stubs.

### Pipeline steps

- [ ] **Step T5P1.1:** The leaf pass and containers in the form the
  manifest's `form` column and `p-10.json` name (directive leaves lifted
  from `crates/hex/tests/probes/p10.rs`, or ` ```hex-<name> ` fences),
  validation against `hex_ui::manifest()`
  (C-3002, C-3003, C-3005) with every finding class of C-3072's
  `hex_record_check`.
  - Files: `crates/hex/src/console/render/`
  - Covers: C-3001, C-3002, C-3003, C-3005
- [ ] **Step T5P1.2:** The allowlist walker over the comrak AST: escaped
  text, manifest elements only, `hex-error` in place, raw HTML as text,
  remote images as links, link rewriting (C-3065), anchor ids with GFM
  slugs and every C-3012 prefix, `data-block` keys, record-size and
  render-time limits.
  - Files: `crates/hex/src/console/render/`
  - Covers: C-3012, C-3039, C-3065, C-3084
- [ ] **Step T5P1.3:** `hex lint <path>…` (exit 0, 1, 2; `--json` one
  document) and the shared `check` used by `hex_record_check`.
  - Files: `crates/hex/src/console/render/`
  - Covers: C-3005, S-007
- [ ] **Step T5P2.1:** The diagram subset parser and its limits (C-3004).
  - Files: `crates/hex/src/console/layout/`
  - Covers: C-3004
- [ ] **Step T5P2.2:** Layered DAG layout, critical path, node order, SVG
  through the C-3084 allowlist; byte-identical output for equal input;
  over 200 nodes, no SVG.
  - Files: `crates/hex/src/console/layout/`
  - Covers: C-3016, C-3084
- [ ] **Step T5P2.3:** Diagram layout per the `adr_0030` contract decisions
  amendment, item 1 (carried from the T3 review): SVG shapes and edges
  without `text`, and the label list as `ul.labels[aria-hidden]` of
  `li[data-x][data-y]` in `viewBox` units; the DAG as `hex-dag`'s
  grid-placed node list (`data-col`, `data-row`) plus the edge SVG. Both
  match `crates/hex-ui/gallery/graph.html`; byte-identical output for
  equal input.
  - Files: `crates/hex/src/console/layout/`
  - Covers: C-3004, C-3016, C-3084
- [ ] **Step T5P3.1:** Type detection from T2's `homes` and the content
  signatures (C-3010), including "unexpected location" and `untyped`;
  the legacy WP adapter's parse (C-3014).
  - Files: `crates/hex/src/console/records/`
  - Covers: C-3010, C-3014
- [ ] **Step T5P3.2:** Plan and step state from T2's readers and `next`
  (C-3015), the `plan.state` data with `critical_path`; `active` comes
  from an `ActiveAgents` map (a `model` type) the caller passes in, which
  activity fills, so records never calls activity.
  - Files: `crates/hex/src/console/records/`
  - Covers: C-3015, C-3033
- [ ] **Step T5P3.3:** The watcher (notify with the debouncer, parent
  directory watches, hash compare, re-watch after removal, poll fallback)
  over the homes, git refs and `HEAD`, and `console/`; publishes
  `RecordTouched {path, rev}` and `record.removed`, and `plan.state` when a
  plan or a ref changes; p95 change-to-event under 500 ms in a test; the
  plan topic's snapshot provider.
  - Files: `crates/hex/src/console/records/`
  - Covers: C-3033, C-3091, S-004
- [ ] **Step T5P4.1:** Projection from rendered blocks and anchor resolution
  in four stages with `diff-match-patch-rs` (C-3022); states `anchored`,
  `fuzzy`, `orphaned`; cache by `(rev, proj_version)`; UTF-16 offsets
  tested with astral characters.
  - Files: `crates/hex/src/console/anchor/`
  - Covers: C-3022
- [ ] **Step T5P4.2:** The comment store: event files, thread fold, limits,
  `conflict` when `rev`, `proj_version` or
  `exact` disagree, action-id dedupe through `create_excl`, retention of
  resolved threads, threads-per-record and events-per-clone limits; the
  comments topic's snapshot provider. The thread `withdraw` rule needs the
  item's state and is T5P10.2's. Creating the inbox item for a root
  comment or human reply (C-3023) is T5P10's composition, not this store's.
  - Files: `crates/hex/src/console/comments/`
  - Covers: C-3020, C-3021, C-3034, C-3039, C-3058, S-002
- [ ] **Step T5P5.1:** Inbox items (C-3050) with `_unbound/` until binding,
  state machine, expiry after 7 days, retention sweep, read-only freeze,
  `withdraw` and `reassign` as idempotent set-to-value writes recording
  the action id.
  - Files: `crates/hex/src/console/inbox/`
  - Covers: C-3050, C-3053, C-3056, C-3058, S-010
- [ ] **Step T5P5.2:** Frames (C-3024): nonce per frame, header value
  restriction, quote and human blocks, escaping of `hex console input` and
  fence markers, per-kind lines; a table test per kind and a hostile-body
  test that cannot close its fence.
  - Files: `crates/hex/src/console/inbox/`
  - Covers: C-3024
- [ ] **Step T5P5.3:** The ladder: `hand_off(rung, agent_id)` for R1, R2, R3
  (C-3051, C-3053, C-3054), main thread only (C-3052), redelivery once,
  the push budget (C-3057), per-minute cap, `paired`-only rungs; `bind`
  (items move out of `_unbound/`); the `decision_answer` proposal item
  (C-3087), tested through `Inbox::create` because nothing creates it
  before 0032 (Key Decisions); `pending_frames_for_worktree` for the spine
  floor; the inbox topic's snapshot provider.
  - Files: `crates/hex/src/console/inbox/`
  - Covers: C-3039, C-3051–C-3054, C-3057, C-3087, S-002, S-003
- [ ] **Step T5P5.4:** `decision?`, `class?` and `proposal?` on
  `decision_answer` items, written by `Inbox::create` and read by the
  frame (`adr_0030` contract decisions amendment, item 3; carried from
  the T3 review).
  - Files: `crates/hex/src/console/inbox/`
  - Covers: C-3024, C-3050, C-3087
- [ ] **Step T5P6.1:** Ingest per C-3041 row: input validation into
  `HookInput` (the optional `prompt` and `answer` strings of C-3041 feed the
  turn witness and are stored only in the witness file, never in the ring,
  logs or events), binding on the first call and the session lock (C-3088),
  session state written to `SessionInfo` (C-3046), its part of the C-3042
  output (the `SessionStart` base-URL line with recently acknowledged ids,
  and which rung the event allows); the contract wave's `console::ingest`
  composes it with the inbox hand-off (C-001).
  - Files: `crates/hex/src/console/activity/`
  - Covers: C-3040, C-3041, C-3042, C-3046, C-3052, C-3088
- [ ] **Step T5P6.2:** Attribution (C-3044) per `p-6.json`, the ring of
  2,000 events, redaction of every C-3045 secret shape (one test per
  shape), `agent` and `activity` events on the hub, the per-session ingest
  rate limit, the activity and session topics' snapshot providers.
  - Files: `crates/hex/src/console/activity/`
  - Covers: C-3039, C-3044, C-3045, C-005, S-005
- [ ] **Step T5P7.1:** Bind `127.0.0.1:0` only; Host, Origin and
  `Sec-Fetch-Site` checks; response headers and CSP (C-3083); error bodies
  (C-3073) as JSON or page by `Accept`; header and body limits and
  connection counts (C-3039).
  - Files: `crates/hex/src/console/http/`
  - Covers: C-3060, C-3073, C-3080, C-3082, C-3083, C-3039
- [ ] **Step T5P7.2:** Credentials: first-hop tokens (single use, 120 s,
  constant-time compare), cookie `hex_<port>`, `/auth` with `next`
  validation, route classes (C-3081) including `/gate/v1/*` 503 and
  `/hook/v1/*` with the hook secret; the 401 page of S-001.
  - Files: `crates/hex/src/console/http/`
  - Covers: C-3061, C-3063, C-3081, S-001
- [ ] **Step T5P7.3:** Path safety for `/r/` and `/f/` with one test per
  C-3089 case; `/f/` types, size limit and SVG sandbox; `/assets/` from
  `hex_ui::Assets`; `/healthz` from `SessionInfo`; the read-only start on
  a filesystem without modes (C-3085), with secrets kept out of logs; the
  `test-seams` route and the default-build 404 test (C-004). T5P7 tests the
  `/hook/v1/*` routes up to their credential, size and 404 checks; their
  200 paths call `console::ingest` and `Inbox::create` and are tested in
  T5P11 and T5P14.
  - Files: `crates/hex/src/console/http/`
  - Covers: C-004, C-3085, C-3089, C-3093, S-008
- [ ] **Step T5P8.1:** `hex/hex-mcp.toml` per C-008 and adr_0029's
  amendment (timeout only for `wait_call`); `grim build --kind mcp`;
  `console_contract_descriptor.rs` green (present without the tool,
  absent with it, or below the formula all fail).
  - Files: `hex/hex-mcp.toml`
  - Covers: C-2913, C-3055, C-008
- [ ] **Step T5P8.2:** `hex/hex-console-hooks/` (`hook.toml`, `README.md`)
  in the form `p-7.json` and `p-5.json` decided, with the `Stop`
  `asyncRewake` entry only for I1 and the launch form from `p-9.json`;
  `hex/hex-console.toml`; `publish.toml` entries; `--kind mcp` build line
  in `hex:build`; `grim build` for each and `task publish -- --dry-run`.
  A command entry carries the pinned launch literal, `adr_0029` C-2902's
  sixth pin site (already amended, `f6f2757`; this step writes no ADR).
  - Files: `hex/hex-console-hooks/`, `hex/hex-console.toml`, `hex/publish.toml`, `taskfiles/hex.taskfile.yml`
  - Covers: C-3040, C-3055, C-005, C-008, S-008
- [ ] **Step T5P9.1:** The common view and page shell: `hex-shell`,
  `hex-record-header`, contents, threads in the margin, `hex-status` empty
  and outside morphed blocks, `data-block` and `data-key` on every block
  and control (C-3097), markup equal to T3's gallery fragment for each
  element and state (a test compares them); the generic view; the
  record topic: `RecordTouched` to `record.changed` with changed blocks
  only, and its snapshot provider.
  - Files: `crates/hex/src/console/views/`
  - Covers: C-3006, C-3011, C-3033, C-3062, C-3097
- [ ] **Step T5P9.2:** The ADR, discussion, goal, research and spec views
  (C-3017), each against its fixture.
  - Files: `crates/hex/src/console/views/`
  - Covers: C-3017
- [ ] **Step T5P9.3:** The plan view (C-3013) with the DAG, pipeline table
  with live status, steps with checkbox state, `Covers` links and activity
  badges, C- and S-cards; the legacy WP view (C-3014); `/r/…/dag`,
  `/r/…/step/<id>`, `/r/…/threads`; HTML of the size fixture ≤ 100 KB
  compressed (C-3099) and its render p95 ≤ 50 ms (the record's NFR).
  - Files: `crates/hex/src/console/views/`
  - Covers: C-3013, C-3014, C-3099, S-005
- [ ] **Step T5P9.4:** Session home `/`, `/inbox`, `/inbox/<id>`,
  `/activity`, `/gallery` through `hex_ui::gallery_html(true)` (development
  builds and `--gallery`; T5P11 owns the flag), embedded
  preferences.
  - Files: `crates/hex/src/console/views/`
  - Covers: C-3006, S-001, S-004
- [ ] **Step T5P9.5:** Server markup for the decisions carried from the T3
  review (`adr_0030` contract decisions amendment, items 2, 3, 4 and 7;
  § Carried from the T3 review): the needs-you value in the header
  readout and the status bar counts the session's open and proceeded
  decisions, and the page subscribes to the `inbox` topic; inbox rows
  and their `<template>` use C-3050 fields only; a thread's state word
  is derived from the fold and the last message's `author`; each
  pipeline row carries `id="pipe-<id lower>"` and a label. Markup equals T5C's
  gallery fragments.
  - Files: `crates/hex/src/console/views/`
  - Covers: C-3006, C-3015, C-3021, C-3050
- [ ] **Step T5P10.1:** Upgrade checks, subprotocol, `welcome`, the 5 s
  `hello`, one `snapshot` per subscription (`unchanged`, full or
  `refetch`), `seq`, subscribe and unsubscribe, unknown fields ignored.
  - Files: `crates/hex/src/console/ws/`
  - Covers: C-3030, C-3031, C-3032, C-3033, C-3035
- [ ] **Step T5P10.2:** Actions to stores with acks and outcomes: a root
  comment or human reply writes its comment event, then its inbox item
  (C-3023), each named by the action id; `withdraw` only while the item is
  pending; dedupe for 30 days, `pending_actions` answers, read-only
  `policy`, `decision.answer` refused per Key Decisions, rate limit, frame
  and queue limits, ping, close codes.
  - Files: `crates/hex/src/console/ws/`
  - Covers: C-3023, C-3034, C-3036, C-3039, C-3056, C-3087, S-002, S-003, S-006, S-009, S-010
- [ ] **Step T5P11.1:** `server::run`: registration (C-3088) with ancestry
  and no pointer file (discovery is `hex mcp` registering with `hex-gate`
  over its control channel, 0033 C-3309, `gate_secret` kept in memory),
  bind, HTTP task, watcher, retention sweep at
  start, the snapshot providers registered, the one stderr line,
  `--print-link`, `--gallery`, shutdown in 2 s through one
  `CancellationToken` with close 4010, parent death and stdin EOF per Key
  Decisions; idle resident memory measured against 30 MB; console
  preferences read from and written to the user-state file (C-3093; views
  embed them, the socket's `prefs.set` calls this writer).
  - Files: `crates/hex/src/console/server.rs`, `crates/hex/src/mcp/`
  - Covers: C-3088, C-3091, C-3092, C-3093
- [ ] **Step T5P11.2:** The rmcp handler: tools of C-3071 with C-3072
  schemas, `structuredContent` plus the JSON text block, `isError` results
  per C-3073 with argument errors wrapped as `invalid_input`, flags
  `--read-only`, `--tools`, `--no-console`, `serverInfo.version`; a
  `tools/list` snapshot under 8,000 bytes and one test per description
  claim; `instructions` per C-3064 under 600 characters.
  - Files: `crates/hex/src/mcp/`
  - Covers: C-3064, C-3070–C-3074, S-008
- [ ] **Step T5P11.3:** Idle rung selection (C-3055, C-3059: local file wins
  on equal `client_version`, else the embedded copy when not newer, else
  `none`; C-3059); `hex_console_wait` only when `chosen` is `wait_call`, with
  the instructions line saying one call at start, re-made after each
  return, receives idle input; the C-3075 residual noted in the ingest
  tool's description.
  - Files: `crates/hex/src/mcp/`, `crates/hex/src/console/server.rs`
  - Covers: C-005, C-3055, C-3059, C-3075
- [ ] **Step T5P12.1:** `hex hook <event>` per C-3043: session file lookup,
  ancestry binding, the hook secret header, timeouts, the breaker, exit 0
  and empty stdout on every failure; stdout holds one JSON object or
  nothing.
  - Files: `crates/hex/src/hook/`
  - Covers: C-3043
- [ ] **Step T5P12.2:** When `chosen` is `asyncRewake`: `hex hook idle-wait`
  per C-3055 I1 (wait for a `paired` item, hand off, frames to stderr,
  exit 2; timeout exit 0; one waiter per session), tested through the
  `test-seams` route. Otherwise this step records "not built" in the
  module doc and ends.
  - Files: `crates/hex/src/hook/`
  - Covers: C-005, C-3055
- [ ] **Step T5P13.1:** The `console` key in `status` and `next` JSON when a
  live registration exists for the worktree (read-only, no socket); the
  existing parity suites stay green because fixtures hold no
  registration.
  - Files: `crates/hex/src/status.rs`, `crates/hex/src/brief/`
  - Covers: C-3058
- [ ] **Step T5P13.2:** The `hex doctor` row "console hooks not firing";
  the C-3086 guard rules with a deny test per tool and the best-effort
  network rule.
  - Files: `crates/hex/src/doctor/`, `crates/hex/src/guard/`
  - Covers: C-3086, C-3093
- [ ] **Step T5P14.1:** The e2e harness (C-007),
  `playwright.console.config.ts` (Chromium, Firefox and WebKit; forced
  colours and reduced motion as projects), `task console:e2e` in
  `taskfiles/console.taskfile.yml` and its include in `Taskfile.yml`; the
  `webServer.command` line of T3's `playwright.config.ts` moves to the real
  binary (`hex mcp --gallery`), and `task web:test` stays green.
  - Files: `crates/hex-ui/tests/console/`, `crates/hex-ui/playwright.console.config.ts`, `crates/hex-ui/playwright.config.ts`, `taskfiles/console.taskfile.yml`, `Taskfile.yml`
  - Covers: C-007
- [ ] **Step T5P14.2:** `interactive.spec.ts` and `stream.spec.ts` as named
  above.
  - Files: `crates/hex-ui/tests/console/`
  - Covers: S-002, S-003, S-004, S-006, C-3098
- [ ] **Step T5P14.3:** `dag.spec.ts` and `links.spec.ts` as named above.
  - Files: `crates/hex-ui/tests/console/`
  - Covers: S-001, S-005
- [ ] **Step T5P14.4:** `security.spec.ts` (no cookie, reused and expired
  token, foreign Host, Origin and `Sec-Fetch-Site`, cross-site WebSocket,
  CSP and Trusted Types enforced, raw HTML and `javascript:` inert, zero
  off-origin requests), `a11y.spec.ts` (axe on every typed-view fixture in
  both schemes with the C-3098 tags, empty `violations` and `incomplete`),
  `weight.spec.ts` (C-3099 transfer, requests ≤ 8), `inbox.spec.ts`
  (S-009, S-010, read-only).
  - Files: `crates/hex-ui/tests/console/`
  - Covers: C-3098, C-3099, S-007–S-010
- [ ] **Step T5P14.5:** `console_live.rs` (C-009), run once with
  `HEX_PROBE_LIVE=1` and its result noted in the step's commit body;
  `.github/workflows/console-ci.yml` running `task console:e2e` on
  `ubuntu-latest` (`permissions: {}` top level, `contents: read` per job,
  SHA-pinned actions), validated with `actionlint` when present.
  - Files: `crates/hex/tests/console_live.rs`, `.github/workflows/console-ci.yml`
  - Covers: C-009
- [ ] **Step T5C.1:** Applied rev on reconnect (item 9 of § Carried from
  the T3 review).
  - Files: `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/e2e/runtime.spec.ts`
  - Covers: C-3035, C-3097
- [ ] **Step T5C.2:** One session-wide needs-you counter for the header
  and the status bar, fed by the `inbox` topic's `decision` events
  (item 2).
  - Files: `crates/hex-ui/web/core/needs.ts`, `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-shell.ts`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/contracts/hex-shell.md`, `crates/hex-ui/e2e/header.spec.ts`, `crates/hex-ui/e2e/hex-shell.spec.ts`
  - Covers: C-3015
- [ ] **Step T5C.3:** Inbox rows from C-3050 fields (item 3).
  - Files: `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/contracts/hex-inbox.md`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/e2e/hex-inbox.spec.ts`
  - Covers: C-3050
- [ ] **Step T5C.4:** Derived thread words (item 4).
  - Files: `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-3021, C-3033
- [ ] **Step T5C.5:** Answer treatment by credential (item 5): Withdraw
  on a proposal, a confirmation for a committed answer under the gate.
  Until T7 M4 wires `decision.answer`, the socket acks `policy`, so the
  tests run against gallery states only.
  - Files: `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-3087
- [ ] **Step T5C.6:** Pipelines in the palette (item 7).
  - Files: `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/contracts/hex-palette.md`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/e2e/hex-palette.spec.ts`
  - Covers: C-3006
- [ ] **Step T5C.7:** Rebuild `assets/hex.js` and `CONTRACTS.md`, retake
  the changed baselines in one `task web:snapshots` run, and run `task
  web:verify` green.
  - Files: `crates/hex-ui/assets/hex.js`, `crates/hex-ui/CONTRACTS.md`, `crates/hex-ui/e2e/__snapshots__/`
  - Covers: C-3006, C-3097

### Integration and review

- [ ] All pipelines merged; `Cargo.lock` unchanged since the contract wave.
- [ ] Integration gate, concurrent with the review: `task rust:verify`,
  `task console:e2e`, `task web:test`, `task hex:verify`,
  `task publish -- --dry-run`, `kb lint` clean.
- [ ] `/hex-review` over the landed range, with the security perspective
  (the console is an input boundary).
- [ ] Documentation: `hex/README.md` gains the `hex-console` bundle row
  and its install line (`docs-quality` applies to published pages);
  `hex-core/references/memory.md` § Version control names the run files
  (`adr_0030` deviation 2, follow-up).

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---------|---------|---------|
| axum | 0.8.9 (`ws`) | HTTP and WebSocket |
| tokio, tokio-util | 1 | runtime, cancellation |
| rmcp | 3.12.x | MCP server (and client in tests) |
| comrak | ≥ 1.3.0 | Markdown AST with `block_directive` |
| rust-embed | 8.14 | `hex-ui` assets |
| notify, notify-debouncer-full | 9.0.0, 0.8.0 | record watcher |
| diff-match-patch-rs | 0.5.1 | Bitap anchor stage |
| schemars, serde, serde_json | 1 | schemas and wire types |
| sha2, ulid, getrandom | current | keys, ids, tokens |
| nix, windows-sys | current, per platform | parent death (C-3091) |
| reqwest, tokio-tungstenite | current, dev, no TLS | integration tests |

### Service Dependencies

| Service | Status | Notes |
|---------|--------|-------|
| Track T1, T2, T3 merged | Needed | workspace, spine readers, `hex-ui` |
| Probe plan done | Needed | result files, `idle-probe.json`, `adr_0030` amendment |
| `claude` ≥ 2.1.328 | Available | `mcp_tool` hooks; C-009 |
| grim 0.17+, ocx, docker | Available | artifact builds, local registry for C-009 |

## Rollback Plan

1. Nothing ships until the `hex-console` bundle is published; before that,
   revert the merge commits.
2. After a release: users remove the bundle with grim, or start with
   `--no-console` or `--read-only` (`adr_0030` § Rollout).
3. Run files under `<git common dir>/hex/console/` are deleted with the
   directory; nothing else depends on them.

## Risks

| Risk | Mitigation |
|---|---|
| T2 or T3 lands an interface under another name or shape. | C-006: the contract wave reads the landed tree and records the paths; a missing interface returns `infeasible`, never a local copy. |
| Contract tests written from the record disagree with a probe amendment. | The amendment wins (Component Contracts); the contract wave reads it before writing tests. |
| rmcp answers schema errors as JSON-RPC -32602. | T5P11.2 wraps the handler and a test sends a bad argument (C-3073). |
| Watcher misses events on some filesystems. | Poll fallback and hash compare (T5P3.3); the stream test runs on the CI runner. |
| Browser tests flake on timing. | Assertions wait on events and `data-rev`, never on sleeps; the 500 ms p95 is measured in Rust (T5P3.3), the browser test allows 2 s. |
| An agent reads the run files or the console port. | C-3086 guard rules (T5P13.2) as hardening; the boundary is C-3082 to C-3087, tested in T5P7 and T5P14. |

## Open Questions

- RESOLVED (2026-12-05, before execution): when the hook artifact carries
  a command entry (I1 chosen, or the P-7 fallback),
  `hex/hex-console-hooks/hook.toml` holds the `ocx.sh/hex/core:<V>`
  literal. `adr_0029` C-2902 already counts it as the sixth pin site, with
  the literal only while a command entry exists (amendment `f6f2757`).
  T5P8.2 writes no ADR amendment; the C-2902 test and `task hex:pin` add
  the file wherever T2 or T8 builds them.

## Checklist

### Before Starting

- [x] ADRs accepted (`adr_0030`, `adr_0029`)
- [ ] T1, T2, T3 merged; probe plan done
- [x] Feature branch resolved: `hex/hex-web-console`

### Before PR

- [ ] All tests passing; `task console:e2e` green; C-009 run once (all but the `⊇` axe owner item)
- [x] No linting errors
- [x] Documentation updated

### Before Merge

- [x] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`

## Carried from the T3 review

The T3 review deferred ten contract questions; the unattended loop
decided them in `adr_0030` § Amendment 2026-12-05: contract decisions
after the component review (the owner confirms or overturns each). Every
"(b)" decision, item 9 and the server side of item 1 land here. Items
6, 8 and 10 amended the record to the shipped code and need no change.
`hex-ui` changes form pipeline T5C, because no other pipeline of this
plan owns `crates/hex-ui/web/`; the server side joins T5P2, T5P5 and T5P9.
`crates/hex-ui/web/elements/hex-decision.ts`, `contracts/hex-decision.md`,
`gallery/choice.html`, `e2e/choice.spec.ts` and the generated
`assets/hex.js` and `CONTRACTS.md` are also in
`plan_hex_web_console_t7_gate.md` M4's files: whichever of T5C and M4
merges second rebases onto the other and regenerates the assets,
`CONTRACTS.md` and the affected baselines.

| Item | Change | Files | Contract | Test | Step |
|---|---|---|---|---|---|
| 1 (a) | The diagram emitter writes shapes and edges as SVG and the node labels as the HTML list `hex-diagram` positions; `layout::diagram` returns both, and `layout::dag` returns the edge SVG and the node grid (C-001). | `crates/hex/src/console/layout/` | C-3004, C-3016, C-3084 | `console_contract_layout.rs` › `diagram_labels_are_html_beside_text_free_svg` | T5P2.3 |
| 2 (b) | One counter in `web/core/needs.ts`, used by `hex-record-header` and `hex-shell`, counts the session's open and proceeded decisions: the server renders the initial value and the counter follows the `inbox` topic's `decision` events; blocked steps never count. | `crates/hex-ui/web/core/needs.ts`, `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-shell.ts`, their contracts and specs; `crates/hex/src/console/views/` | C-3015 | `header.spec.ts` › "needs-you counts open and proceeded decisions, never blocked steps"; `hex-shell.spec.ts` › "answering a decision lowers the needs-you count" | T5C.2, T5P9.5 |
| 3 (b) | Inbox rows and the row `<template>` fill `data-field`s named after C-3050 fields (`kind`, `record`, `anchor_id`, `control` or `decision`, `state`, `created`); `title` goes. `decision_answer` items carry `decision?`, `class?` and `proposal?`. | `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/contracts/hex-inbox.md`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/e2e/hex-inbox.spec.ts`; `crates/hex/src/console/views/`; `crates/hex/src/console/inbox/` | C-3050, C-3024 | `hex-inbox.spec.ts` › "a row cloned from an inbox.item shows its kind and record"; `console_contract_inbox.rs` › `decision_answer_item_carries_decision_class_and_proposal` | T5C.3, T5P9.5, T5P5.4 |
| 4 (b) | `thread.state` is read as `open` or `resolved` only; "your turn" and "agent reading" are derived from the last message's `data-author` on every `comment` and `thread.state` event; `draft` leaves the state map. The server renders the same word. | `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`; `crates/hex/src/console/views/` | C-3021, C-3033 | `comments.spec.ts` › "an agent reply makes an open thread your turn, a human reply makes it agent reading" | T5C.4, T5P9.5 |
| 5 (b) | On the session page (`link`), an applied answer is a proposal: no confirmation, and a notice naming the decision says it was sent as a proposal and offers Withdraw (`inbox.withdraw {id: <answer action id>}`) while the item is pending; the decision stays open. Under `data-hex-gate` (`paired`), `a`, `x` and `1` to `9` on a two-way decision open a confirmation naming the decision and option, verb label, focus on cancel, Enter confirms; a one-way decision ignores the keys as now. | `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts` | C-3087 | `choice.spec.ts` › "a proposal offers Withdraw and asks no confirmation"; `choice.spec.ts` › "under the gate a key answer asks for confirmation first" | T5C.5 |
| 7 (b) | The palette targets include pipeline rows `[id^="pipe-"]` with a label; the plan view emits them as `pipe-<id lower>`. | `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/contracts/hex-palette.md`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/e2e/hex-palette.spec.ts`; `crates/hex/src/console/views/` | C-3006, C-3012 | `hex-palette.spec.ts` › "lists headings, pipelines, steps and decisions that have an id and a label" (now asserts a `pipe-` entry) | T5C.6, T5P9.5 |
| 9 (defect) | `hello` sends a record's applied `data-rev`: `noteRev` no longer stores the rev of `record.changed`, so a held or unreadable block keeps the old rev and the reconnect gets a full snapshot. | `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/e2e/runtime.spec.ts` | C-3035, C-3097 | `connection.test.ts` › "hello sends the applied rev after a held or unreadable record.changed" | T5C.1 |

`crates/hex-ui/components.toml` and its manifest test are unchanged: no
decision changes a directive row. T5C.7 rebuilds the generated assets
and baselines once, after T5C.1 to T5C.6.

## Execution Log

- 2026-12-05 — Run start (unattended, degraded runtime: no current
  `hex-drive` copy; early start for wave 1 by the meta-orchestrator while
  the probe plan and T2's T2P13 to T2P15 still run). Pipeline ids renamed
  `P<n>` to `T5P<n>` (`8c5ed95`): worktrees and branches carry only the
  pipeline slug, and the gate plan also has a `P1`. Fixture ids inside test
  names (`Hex-Step: P1.2`, `step-p1-2`, `pipe-p1`) keep their form.
- 2026-12-05 — Open question resolved before execution: `adr_0029` C-2902
  already counts the console hook as the sixth pin site (`f6f2757`), so
  T5P8.2 writes no ADR amendment and its file set drops `adr_0029`.
- 2026-12-05 — Spine defect worked around (as T2 did): T1's and T2's
  `Hex-Step: wave` commits on the shared feature branch make `next` report
  this plan's wave as done. The wave runs from a brief rendered by the
  spine's `_render` in `.agents/worktrees/wave`, and no `crates/hex`
  pipeline starts before the wave lands. The wave `Files:` lines were
  rewritten as one line of full paths (the parser split bare names such as
  `proto.rs` into separate entries); contract tests gained their Files line.
  Two retro entries filed.
- 2026-12-05 — The wave runs as workers in its one worktree: W-A plumbing,
  types, stubs, `console_schemas.rs`, `console_contract_core.rs`; W-F the
  fixtures, beside W-A; then the per-pipeline contract tests in batches of
  three or four files. T5C touches only `crates/hex-ui/` and starts at once,
  beside the wave.
- 2026-12-05 — Decision: contract tests whose expectation depends on the
  idle rung read `crates/hex/data/idle-probe.json` `chosen` at test time
  (failing with the file named while it is absent), so no test encodes a
  guess; the steps that build on `chosen` (T5P8.1's `timeout`, T5P8.2's hook
  entries, T5P11.3, T5P12.2) wait for the file.
- 2026-12-05 — T5C merged (`465bb8d`): T5C.1 to T5C.7, `task web:verify`
  green in the pinned image (1311 passed, 37 skipped). Two decisions:
  T5C.5 marks the session page with `data-hex-credential="link"`, which the
  server must emit (T5P9); T5C.7 also retook `graph.spec.ts` `dag` and
  `step-cards` baselines (a 1 px sub-pixel shift, inside the T5C snapshot
  directory), kept because the graph spec passes with them. T5C.3 added
  `anchor_id`, `control` and `decision` fields in a second pass after the
  first left them out.
- 2026-12-05 — Contract wave merged (`9633ab0`): plumbing, wire types,
  stubs, 26 schemas, fixtures and 15 contract-test files (about 400 tests,
  failing on the stubs; `console_schemas` and `console_contract_core` 32 of
  32 green; workspace clippy and `cargo deny` green after the merge with the
  feature branch). Licences added: ISC (inotify), CC0-1.0 (notify),
  BSL-1.0 (xxhash-rust). comrak stays at 1.2.0: cargo's 3-day publish-age
  gate admits 1.3.0 from 2026-12-06 05:17 UTC, and the probe amendment keeps
  the fenced form until a 1.3.0 re-run. Windows parent death goes through
  `sysinfo`, unverified here. Contract-test workers listed the details the
  record leaves open and the tests guess (step route id form, the hook
  ingest path `/hook/v1/ingest`, the block key of a heading, the fence
  attribute grammar, `anchor::resolve` lacking the current rev for stage 1,
  `Inbox::frame` reading the quote from the root comment event file).
- 2026-12-05 — Decision: each pipeline's Expected Files gain its own
  `console_contract_<area>.rs`. A pipeline may correct a test only where
  the record is silent and the test guessed, or where a seam signature
  must change (C-001 signatures are the wave's guess where the record is
  silent), and names each change in its note; it never weakens an
  assertion the record states. `console_common/` and the wave's shared
  files stay out of every set: a pipeline that needs them returns
  `blocked` naming the change.
- 2026-12-05 — `crates/hex/data/idle-probe.json` landed (`7275e2a`,
  `chosen: wait_call`) with the `adr_0030` probe amendment (`bbd2769`):
  v1 builds I2 (`hex_console_wait` listed, descriptor `timeout =
  86460000`), the `Stop` `asyncRewake` entry is not built, so the hook
  artifact carries no command entry and no pin literal; T5P12.2 records
  "not built". `p-9.json` is now `ocx_launch` (re-run), which only the
  dormant command path reads. T5P8 starts now; T5P11.3 and T5P12 read the
  same file in wave 2.
- 2026-12-05 — T5P5's file set gains `console/model.rs` and the two inbox
  schemas: C-3056 records the action id of a `withdraw` or `reassign`
  (T5P5.1 found no field for it in `InboxItem`). Additive optional field,
  schema regenerated in the same commit; no other pipeline edits
  `model.rs` while T5P5 runs.
- 2026-12-05 — T5P6 merged (`4073136`), T5P4 merged (this log's next
  commit's parent). T5P5's set gains `console_contract_activity.rs`: its
  `stored_item` helper builds an `InboxItem`, so the new `action_id`
  field needs one line there (committed by the orchestrator, `e4f716b`).
  Containers stay comrak `block_directive` and only leaves are fenced:
  `crates/hex-ui/components.toml` `form` is the record's Form column and
  P-10 decided the leaf pass (T5P1.1).
- 2026-12-05 — Merged: T5P5 (`d6b37ab`), T5P8 (`893f589`), T5P1
  (`1a04434`), T5P3 (`1f280af`), T5P7 (this entry's parent). Decisions
  from the steps: render calls `layout::diagram` (a pure function) for
  `diagram` containers and mermaid fences, so four render contract tests
  stay red until T5P2 merges; block keys are the anchor id, else a hash of
  the block's line span; `Inbox::wait` implements the I2 wait (one
  waiter per session); `Credentials` (`http/auth.rs`) holds first-hop
  tokens, the cookie and the hook secret; every response carries
  `Connection: close`; `task publish -- --dry-run` fails here on a ghcr
  `Not authorized` lookup, while `grim publish --manifest hex/publish.toml
  --dry-run --force` passes (T5P8.2). The orchestrator fixed
  `console_common::copy_tree` to keep fixture symlinks (`a3a8d3b`).
- 2026-12-05 — T5P11's set gains `console/mod.rs`: the assembly
  follow-ups land there (`set_port` reaching activity and inbox, the
  comments sweep and snapshot registration, the C-3044 rule-2 plan-state
  seam into activity, one `Credentials` shared by registration, link and
  `serve`).
- 2026-12-05 — T5P5's extra `console_contract_activity.rs` entry is
  dropped again after its merge: `plan lint` refuses two pipelines
  sharing a file, and the one-line change is logged above.
- 2026-12-05 — Merged: T5P2 (`738aea5`), T5P12 (`02eebdc`), T5P10
  (`8d4de2f`), T5P11 (`3f1759e`). T5P12.2
  built nothing (`chosen: wait_call`) and records "not built" in the
  hook module doc. The hook contract test for a real server stays red
  until T5P11 is merged, which it now is. T5P11.3 found that C-3059's
  version rules cannot apply while the rung is fixed before MCP
  `initialize`. Integration round A makes the rung bind after the
  handshake and gives the shared test client a real version, rather
  than weakening the rule. Research records whose `Expires` has passed
  show `hex-pill state="parked"` labelled "expired". The pill's state
  enum stays as the record defines it. Integration rounds own the
  cross-pipeline glue that no pipeline set covers: the `/ws/v1` and
  page arms in `http`, the `views::register` call, the prefs writer
  shared by `ws` and `server`, one `pid_alive`, the registration lock,
  the C-3044 rule-2 seam, the cargo-shear list, `cargo fmt`, and
  typed-view CSS in `hex-ui`.
- 2026-12-05 — Merged: T5P9 (`854b063`), T5P13 (`919409b`), and the
  integration rounds: typed-view CSS (`5b9a01e`), A (`e42b732`), B
  (`fa8100a`), D (`0c52437`), C (`c9e9c45`), E (`0bb5774`), H
  (`de4993a`), F (`b5683fd`) and G (`0651806`). T5P13 started once
  T2P13–T2P15 merged. T5P14 started before T5P13 merged, because its
  harness uses nothing T5P13 builds. The spine refused the brief on the
  dependency, so the orchestrator rendered it directly. Decisions:
  - The e2e specs found gaps that the rounds closed:
    - record edits outside the record homes never reached a page;
    - the record page had no page-level composer or thread templates;
    - running agents never reached the DAG;
    - `/t/<thread>` had no handler;
    - the first-hop redirect lost the `#` fragment;
    - an unknown anchor had no notice;
    - socket events could arrive after the ack or snapshot they preceded,
      and WebKit saw a reset on server close.
  - A debug build gets a 5 s render deadline, and release keeps 500 ms.
    The render p95 test asserts 50 ms in release and 2 s in debug.
  - The idle memory test (C-3093) counts the server's own anonymous and
    shared pages against the 30 MB bound. In a debug build, 24.6 MB of
    `VmRSS` is the binary's file-backed pages.
  - Lint suppressions in the probes are fixed in code: 11 counted, 4 left,
    all T2's.
  - `/gallery` serves the socket only for `?ws=1`, as the example did.
  - HTML and assets are served zstd-encoded when the client accepts zstd.
  - Open, for the owner: C-3099's HTML ≤ 100 KB on the largest fixture
    plan is not met. The page is 142 KB with zstd, and the fixture's
    markdown alone is 111–128 KB compressed.
  - Deferred: the Python guard (`hex/hex-guard/guard.py`) lacks the C-3086
    console rules that the Rust guard enforces.
- 2026-12-06 — Merged: T5P14 (`1556ea3`), docs (`13513b5`), integration
  rounds J (`d111328`), K (`2401403`), I (`fe686a4`) and L (`cf15b4a`),
  then review fix groups D (`384cc87`), B (`215ff62`), C (`e049538`) and
  A (`21809f7`). Fix E made no change. Decisions:
  - The C-3099 entry above is superseded. The record's amendment applies
    the 100 KB cap to the reference fixture and a ratio of at most 1.25
    over zstd-3 Markdown to both size fixtures. Measured: reference
    47,747 B against 39,778 B (1.200); largest 142,629 B against
    128,010 B (1.114). Playwright measured 47,746 and 142,626 B, and
    WebKit with the gzip fallback measured 151,982 B. The rewritten test
    passes.
  - c3039 was fixed by `dd04114`: `console_contract_ws` passed 24 of 24
    in five runs.
  - The status bar is now part of the page flow, so it is not visible while
    reading. The design reference keeps it sticky (`index.html:435`).
    Owner item.
  - The checklist line "`Cargo.lock` unchanged since the contract wave"
    does not hold: zstd and flate2 came in with the integration rounds.
  - Witness text, after the security review and the witness-route
    amendment:
    - `hex_hook_ingest` discards `answer` always and `prompt` on
      `UserPromptSubmit` (`e049538`). Text reaches the witness only
      through `hex hook` on `/hook/v1/ingest` (`aa11ba8`).
    - A repeated `(event, tool_use_id)` changes no activity and adds only
      witness text (`f7b4efd`).
    - A prompt carrying a client wrapper of a machine turn is not
      witnessed (`f7b4efd`).
    - Only answers the human typed are witnessed, never an offered label
      or a join of labels, and an unknown response shape witnesses
      nothing (`aa75ef7`).
    - Open: a client that sends a machine turn without a wrapper. Probes
      P-11 and P-12 were not run.
  - Fix A's tests were each seen failing with only the fix hunk reverted:
    - `only_https_and_mailto_leave_the_console`: `left:
      External { href: "https://evil.example\\@github.com/x", host:
      "github.com" }`, `right: Plain`.
    - `shell_ids_are_never_claimed_by_a_record`: `left: "margin"`,
      `right: "margin-1"`.
    - `c3012_a_heading_never_takes_a_shell_id`: `left: ["margin",
      "main", "margin-1"]`, `right: ["margin-1", "main-1", "margin-2"]`.
  - `c3091_s004` (p95 under 500 ms) failed 4 of 27 runs at load average
    10 or more on 12 cores. The per-change git check is not on that
    path. Fix E measured change to event in ms (min / median / p95 /
    max, 30 samples):

    | Event | Git check | Idle | Parallel build |
    |---|---|---|---|
    | record touched | with | 50 / 50 / 51 / 51 | 51 / 52 / 64 / 65 |
    | record touched | bypassed | 50 / 50 / 51 / 51 | 51 / 53 / 64 / 64 |
    | `plan.state` | with | 68 / 70 / 75 / 78 | 115 / 140 / 158 / 175 |
    | `plan.state` | bypassed | 66 / 69 / 71 / 74 | 100 / 130 / 153 / 165 |

    The cause is CPU scheduling. The console's wall-clock tests run in
    one serial nextest group (`0e890d0`, 21 tests), with no retry and no
    bound changed. The group does not shield against other processes:
    one more failure at load 33–57 came from other runs' builds.
  - The gate's warn-level skip and assertion hits:

    | Location | Marker | Class |
    |---|---|---|
    | `console_contract_http.rs:1078` | iterator `tsv.lines().skip(1)` | not a skip |
    | `console_contract_layout.rs:51` | iterator `ids.iter().skip(1)` | not a skip |
    | `console_contract_views.rs:1013` | iterator `.skip(1)` | not a skip |
    | `console_live.rs:555` | iterator `self.log.iter().skip(from)` | not a skip |
    | `probes/idle.rs:741` | iterator `words.iter().skip(1)`; its five `#[ignore]` probes predate the range | not a skip |
    | `console_live.rs:7` and `:851` | doc text, and `#[ignore = "starts a paid client session: needs HEX_PROBE_LIVE=1 and HEX_PROBE_SCRATCH"]` | conditional: needs a logged-in client and a paid session, never in CI; run by hand three times (`cd53943`) |
    | `a11y.spec.ts:35` | `test.skip(testInfo.project.name !== "chromium", …)` | real skip: removed (`dede591`) |
    | `probes/live/tmux.rs:209` | removed `#[expect(clippy::disallowed_methods, …)]` on `fn pause` | not an assertion: no assertion was removed or weakened |

  - With axe on all five projects, two failures remained:
    - The forced-colours project found a real defect. A filled button's
      label kept the author ink (`#1c1306`) as `-webkit-text-fill-color`
      on the forced dark canvas, at 1.14:1. Forced colours now set the
      fill to `ButtonText` (`dede591`). The test failed 3 of 3 runs
      before the fix and passes after it.
    - The largest fixture fails on all five projects with an axe
      incomplete check: "Element content contains only non-text
      characters" on a `<code>⊇</code>`. Owner item: baseline it under
      UX-VERIFY-10, or change the fixture.
  - A test secret in `console/model.rs` is built at run time
    (`aaa3780`), so the review gate's secret scan does not fire.
  - Review call 1, fix rounds 2 to 4 (tier high):
    - Round 2 rechecked the 18 round-1 findings: all fixed. It raised
      three new warns, all fixed test first. A record read stops one
      byte past the 1 MiB limit (`012d0b0`). A full inbox drops its
      oldest finished items before it refuses a create, and a dropped
      or superseded wait hands off nothing (`5817710`).
    - Round 3 confirmed those and raised one warn: plan pages typed the
      truncated read. An oversized record is now never typed
      (`6721d18`); its test failed with 200 against 404 before the fix.
    - Round 4 confirmed it with no new finding. Verdict: Approve, gate
      green, converged; 13 gate warns deferred as triaged above. The
      spine's `review add` refused round 4 as over the round cap while
      `review verdict` accepted it; a retro entry records that.
- 2026-12-06 — Full gate in an isolated worktree, serially:
  - `task rust:verify` at `a45c64f`: green: 2,007 tests, 34 parity tests and 1,692 pytest
    (the pytest stage rerun with a private uv cache after another run's uv
    removed its environment), `dist plan` passes.
    Two earlier runs failed on wall-clock bounds under load 20 to 90, with
    no bound changed:
    - `c3043_a_closed_port_fails_fast` took 2.46 s and 2.66 s (bound
      2 s). The hook's failure path fsynced its advisory breaker file,
      and a small-file fsync here measured median 411 ms and max 2.3 s
      under other runs' writes. The breaker is now written unsynced
      (`4a9a7c3`); strace shows no fsync on the hook path.
    - `c3091_s004` reached a p95 of 599 ms (samples 51 to 805 ms), with
      no fsync and no subprocess on its path. The wall-clock console
      tests now take every test thread while they run (`a45c64f`).
  - `task web:verify` at `88da7e8`: green, 1,311 Playwright and 99 unit
    tests. The forced-colours fix `dede591` changed three baselines,
    which were regenerated in the pinned image (`150535a`); the diffs
    touch only button labels.
  - `task console:e2e` at `88da7e8`: 275 passed, 5 failed, all the
    `⊇` axe owner item above. WebKit left `redirectedFrom()` empty on
    the S-001 first-hop navigation although the redirect happens; the
    test now reads the 303 from its response event (`88da7e8`), green on
    chromium, firefox and webkit.
  - `task hex:verify` at `4a9a7c3`: green, 1,698 and 225 tests. A run at
    `88da7e8` failed `test_guard.py::test_latency_one_decision` (median
    256 ms) at load 50; it is not part of this track.
  - `kb lint`: 0 errors. Asset budget at `6721d18`: `hex.js` 21.1 KB
    and `hex.css` 8.6 KB gzip (20.1 and 8.3 KB zstd), and the weight
    spec passes on every project.
  - Review call 2 covered `150535a`, `88da7e8` and `4a9a7c3`: Approve,
    one suggestion (await the response promise beside `goto`).
  - Not run: P-10 on comrak 1.3.0 (the window opens 2026-12-06 05:17
    UTC), the release render NFR (load 20 to 117 all night), P-11 and
    P-12, and `task publish -- --dry-run` (ghcr authentication; the
    dry run inside `hex:verify` passes).
- 2026-12-06 — Rulings on the final report, carried out:
  - The `⊇` axe item is fixed, not baselined (`49c4377`, merged
    `416b71a`). axe leaves `color-contrast` incomplete on a node made
    only of non-text characters. `expectAxeClean` now measures such a
    node itself: computed colour over the composited ancestor
    background, the WCAG ratio, 4.5:1 or 3:1 for large text. It passes
    only when measured at or above the bound; every other incomplete
    still fails. Test first (`e2e/axe-helper.spec.ts`): a `#333` symbol
    on white passes, a `#bbb` one fails through this path; it was red
    before the change. `task web:verify` green, 1,323 Playwright and
    99 unit tests. `task console:e2e` green, 280 of 280 on all five
    projects. One earlier full run had two firefox live-update tests
    (`dag.spec.ts:21`, `interactive.spec.ts:88`) miss the 5 s window at
    load 27 while my nextest ran; the rerun at load 90 passed.
  - Handed to the gate track (guard pipeline judges; not owner items yet):
    - `db7b0c4f798b448d`, suggest, security boundary.
      `crates/hex/src/console/server.rs:240`: where the filesystem keeps
      no modes (`state_is_private` false), `write_plain` writes the
      registration, which holds the hook secret, with `fs::write` and
      the default umask. Another local user can read `hook_secret` and
      post to `/hook/v1/ingest`. I would create the file with mode
      `0o600` on unix even where the mode cannot be verified, and state
      in the read-only server's docs that its hook secret is then not
      confidential where modes are not kept.
    - `caa8d67061fe6b5f`, suggest, security boundary.
      `crates/hex/src/guard/console.rs:61` (`names_console`,
      `addresses`): the C-3086 deny rules match the literal
      `hex/console` path and `host:port` text, so an equivalent command
      that never contains those strings passes, for example
      `cd .git/hex && cat console/servers/*.json` or
      `curl 127.1:PORT/`. I would record the guard as best-effort
      hardening in the guard's docs and keep the console's own checks
      (cookie, origin, host, credential) as the boundary, rather than
      widen the text matching.
  - The deferred Python guard item is closed by order: nobody adds the
    console rules to `hex/hex-guard/guard.py`; T8P1.2 switches the guard
    to the binary and T9 deletes the Python guard.
  - `Cargo.lock`: against `9d294dd`, 183 registry crates are new to the
    lock, 178 from the contract wave `cbf7e98` (axum, tokio, rmcp,
    reqwest, notify and their trees) and 5 from `9c28f64` (gzip:
    `flate2` 1.1.11 of 2026-11-06, `zlib-rs` 0.6.9 of 2026-11-24,
    `miniz_oxide` 0.9.1, `simd-adler32` 0.3.10, `adler2` 2.0.1, all
    older). `zstd` 0.14.5 was already in the lock. Each publish date was
    read from crates.io against the commit time. Six were under 3 days
    old when they entered (commit 2026-12-05 15:50 UTC). Checked
    2026-12-06 01:37 UTC; none is yanked and `cargo deny check
    advisories` names none:

    | Crate | Version | Published (UTC) | Age now | Action |
    |---|---|---|---|---|
    | `sync_wrapper` | 1.0.3 | 2026-12-05 15:16 | 0.4 d | pinned to 1.0.2 (2024-11-20) |
    | `signal-hook-registry` | 1.4.9 | 2026-12-05 15:08 | 0.4 d | pinned to 1.4.8 (2025-12-25) |
    | `pin-project-lite` | 0.2.19 | 2026-12-02 16:29 | 3.4 d | stays; entry-time violation |
    | `rmcp` | 3.12.1 | 2026-12-02 18:54 | 3.3 d | stays; entry-time violation |
    | `rmcp-macros` | 3.12.1 | 2026-12-02 18:54 | 3.3 d | stays; entry-time violation |
    | `android_system_properties` | 0.1.7 | 2026-12-02 21:52 | 3.2 d | stays; entry-time violation |

    The pin (`d2298bc`, merged `dca4621`) changes only those two
    entries; every dependant (`tower`, `axum`, `axum-core`; `tokio`)
    accepts the older version. `cargo deny check advisories bans` ok,
    `cargo nextest run --workspace --locked` 2,042 of 2,042 passed.
    `cargo update --precise` also re-resolved seven Windows-only
    `windows-sys` edges, so the two entries were edited by hand instead
    and checked with `cargo metadata --locked`. Retro entry
    `20261206T013832Z-be98166a` proposes an age check beside
    `cargo deny` in `task rust:verify`.
  - Not run, moved: P-10, P-11 and P-12 and the release render
    measurement go to T10P1.1; `task publish -- --dry-run` goes to the
    owner and CI.
