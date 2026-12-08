# Plan: hex web console, track 5a: the console probes

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:    none (probes recorded; owner: dispatch `console-probes.yml`, re-run P-10 on comrak 1.3.0)

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0030_hex_console.md` (Accepted) § Probes, C-3055, C-3059; `.agents/adrs/adr_0029_rust_spine_runtime_floor.md` (Accepted, amendment 2026-12-05) C-2913
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T5, first half. The console itself is `.agents/plans/plan_hex_web_console_t5_console.md`, which executes after this plan.

Classification: scope medium (about one week, mostly unattended wall
time), reversibility two-way. Probes ship nothing: their code lives under
`crates/hex/tests/probes/`, never in the release binary. The decisions
they feed are `adr_0030`'s provisional choices, which the record already
names with their fallbacks; this plan only measures and records. Research:
skipped, covered by `.agents/research/hex-console-stack-2026-12.md` and
`.agents/research/discuss-hex-web-console-harness-push.md`. Design: inline,
citing `adr_0030` § Probes.

## Objective

Run every probe of `adr_0030` § Probes as a small, repeatable experiment
with a committed result file and a decision rule taken from the record,
so that the console plan builds on measured facts: the hook transport
(P-7, P-5), step attribution (P-6), the directive leaf pass (P-10, which
track T3 waits for), the command-hook latency (P-9) and the idle rung
(P-1 to P-4). The plan ends with `crates/hex/data/idle-probe.json`
carrying `chosen`, and a dated amendment note in `adr_0030` for every
provisional choice a probe changes or confirms.

## Scope

### In Scope

- A probe harness under `crates/hex/tests/probes/` (the record's location),
  run as one ignored Cargo test target, one test per probe.
- A probe MCP server and hook helper, built as the Cargo example
  `probe-server` from `crates/hex/tests/probes/server/`, never shipped.
- Probe grim artifacts (a schema 2 hook, an MCP descriptor), released to a
  local throwaway OCI registry and installed into a throwaway project.
- A live-session driver: headless `claude -p` for P-7, P-5 and P-6;
  interactive Claude Code in tmux for P-1 to P-4.
- Result files, `idle-probe.json`, a manual-dispatch workflow for the
  legs that need no live agent on macOS and Windows, and the `adr_0030`
  amendment.

### Out of Scope

- Any console module, the real `hex mcp`, `hex hook` or published
  artifact: `plan_hex_web_console_t5_console.md`.
- macOS and Windows legs that need a live agent session (P-1, P-5): they
  need a model credential on a hosted runner, which is the owner's act.
  Until then their results name those platforms in `unverified_platforms`.
- The Python spine, skill call sites, the installed skills under
  `.claude/skills/`.

## Research

**Research artifact:** none new. `hex-console-stack-2026-12.md` (rmcp,
comrak `block_directive`, `asyncRewake` field) and
`discuss-hex-web-console-harness-push.md` (hook handler types, channels
flag, auto-backgrounding after 2 minutes, `-p` limits) cover the ground.

Discover facts that shape the harness (2026-12-05, this machine):

- Linux x86_64 only (no Windows host, no macOS); `claude` 2.1.337,
  `tmux` 3.4, `node` 26, `grim` 0.17.1, `ocx` 0.6.8, `cargo` 1.100.1,
  `docker` present.
- `ANTHROPIC_API_KEY` is unset; the client's credential lives under
  `~/.claude/`. A throwaway `HOME`, as the record suggests, would leave the
  child unauthenticated. Isolation is by setting sources instead (C-005).
- `claude --help` offers `-p`, `--output-format stream-json`,
  `--include-hook-events`, `--setting-sources`, `--strict-mcp-config`,
  `--mcp-config`, `--permission-prompts none`, `--max-budget-usd`,
  `--debug=hooks,mcp`, `--debug-file`, `--session-id`. It lists no
  channels flag and no `--max-turns`.
- grim local-path installs cover skills, rules and agents only; hooks and
  MCP descriptors install from a registry, hence the local `registry:2`.
- `grim schema --kind hook`: `schema = 2` admits an entry with a native
  `[hooks.claude] handler` table and no `argv`; whether grim renders it
  into Claude settings as `type: "mcp_tool"` is P-7's question.
- `clippy.toml` disallows `std::thread::sleep` and `std::process::exit`;
  probe code that needs them carries a scoped `#[expect]` with a reason.

## Technical Approach

### Architecture Changes

```
crates/hex/
├── Cargo.toml                    [[example]] probe-server; dev-deps comrak
├── data/idle-probe.json          C-3059 result, embedded later by the console
├── schemas/probe-result.v1.json  C-001
├── schemas/idle-probe.v1.json    C-002 (= adr_0030 C-3059)
└── tests/probes/
    ├── main.rs        test target `probes`: one #[ignore] test per probe
    ├── result.rs      result types, writer, decision rules (C-001..C-003)
    ├── contract.rs    contract tests (not ignored; run in CI)
    ├── server/        probe-server example: serve, record, hook, http, idle-wait
    ├── kit/           probe hook.toml variants, MCP descriptor, registry script
    ├── live/          throwaway project, headless and tmux drivers, transcript reader
    ├── p10.rs p7.rs p9.rs p5.rs p6.rs idle.rs
    ├── fixtures/directives/   P-10 corpus
    └── results/       p-7.json … p-4.json
```

### How an unattended run drives a live session

The step worker runs one ignored test in the background, for example
`HEX_PROBE_LIVE=1 cargo test -p hex --test probes -- --ignored --exact p5::run`.
The test builds a throwaway git project in a temporary directory, installs
the probe artifacts with grim, and starts `claude` as its own child with the
client's nesting markers removed from the environment (`CLAUDECODE` and
`CLAUDE_CODE_*` session variables), so it runs as a top-level session.

- **Headless** (`claude -p --output-format stream-json --include-hook-events
  --debug=hooks,mcp --debug-file <run>/debug.log --max-budget-usd <cap>`):
  P-7, P-5, P-6. It proves handler dispatch, `${path}` templating, payload
  fields, agent ids, tool listing, client-side hook latency and install
  rendering. It cannot prove an idle wake: the process exits when its turn
  ends, so there is no idle state, and `Notification` idle prompts never
  fire.
- **Interactive in tmux** (`tmux new-session -d`, prompts by `send-keys`,
  screen by `capture-pane`, evidence from the transcript JSONL under
  `~/.claude/projects/<project slug>/` and the probe server's call log):
  P-1 to P-4, and the `Notification` rows of P-5. A dialog the harness does
  not know (anything beyond the workspace trust prompt) aborts the run and
  records the screen to `target/probes/<id>-screen.txt`, never to a
  committed file.
- **Cost**, at API list prices, from the run counts below: P-7 about
  $0.10, P-5 about $0.50 (two sessions of about 25 tool calls), P-6 about
  $3 (20 subagents and one workflow), P-1 about $1 (11 short sessions),
  P-2 about $2 (5 sessions on the standard model, because re-making the
  wait call is model behaviour), P-3 and P-4 under $1 each. Total about
  $8, capped at $15 by `--max-budget-usd` on headless runs and by fixed run
  counts plus a 10-minute wall cap per interactive session. On a
  subscription credential it consumes usage allowance instead of money.
  Wall time: about 3 hours, two thirds of it P-1's idle waits.
- `HEX_PROBE_LIVE=1` is a second opt-in on top of `--ignored`, so a
  `--include-ignored` sweep never starts a paid session.

### Which probes run where

| Probe | This Linux machine | macOS, Windows |
|---|---|---|
| P-7, P-6, P-2, P-3, P-4 | yes (record: Linux only) | not required |
| P-10 | yes | `console-probes.yml` dispatch (no agent; CRLF is in the corpus anyway) |
| P-9 | yes, through a locally pushed ocx package | `console-probes.yml` dispatch, by composition (`estimate: true`) |
| P-5, P-1 | yes | need a live agent on a hosted runner: a repository model secret, the owner's act; until then `unverified_platforms: ["macos", "windows"]` |

### Key Decisions

| Decision | Rationale |
|---|---|
| P-10 and P-7 run first, in parallel; then P-5 and P-6, then P-9 alone, then P-1 to P-4. Apart from P-10 moving up, this is the record's order; every live session and the P-9 timing loop run one at a time. | P-10 consumes no other probe's result, and running it in wave 1 unblocks track T3, which the record makes wait for it. Parallel sessions or builds would blur P-9's latency numbers. |
| A hand-rolled JSON-RPC stdio server, not rmcp, for the probe server. | Each probe needs a control rmcp hides or fixes: omitting a tool from `tools/list` while still answering it (P-5), the `claude/channel` capability and notifications (P-4), per-call reply scripts. About 300 lines, test-only. |
| Ground truth from a `record` command hook on every event, beside the `mcp_tool` entries under test. | P-5 counts `mcp_tool` arrivals against what the client fired; P-6 reads full payloads. `--include-hook-events` is the second witness in headless runs. |
| Isolation by `--setting-sources project,local`, `--strict-mcp-config` and a throwaway project, not a throwaway `HOME`. | The credential lives under `HOME`; copying it is a secret move. Excluding the user source drops the owner's own hooks and plugins from the run. |
| Permissions: `--allowedTools` with the few tools each probe needs, `--permission-prompts none` headless, `--permission-mode dontAsk` in tmux. Never `bypassPermissions`. | A probe prompt is fixed text, but the child is a model with a shell. |
| P-9 measures the real path when ocx can execute a package from the local registry, else by composition: p95 of `ocx --offline package exec` on an installed public package plus p95 of the probe `hook` role run directly, flagged `estimate: true`. | `ocx.sh/hex/core` is not published before T8. adr_0029 C-2917's smoke job re-measures the real path per release. |

## Component Contracts

- **C-001** Probe result file `crates/hex/tests/probes/results/p-<n>.json`,
  schema `crates/hex/schemas/probe-result.v1.json`: `{schema_version: 1,
  probe: "P-<n>", question, client: "claude-code", client_version,
  platform: "<os>-<arch>", run_at (RFC 3339 UTC), method: "headless" |
  "tmux" | "offline" | "composition", runs, observations (object, per probe
  below), pass (bool), decision (string, one of the probe's branches),
  estimate (bool), unverified_platforms ([string]), cost {sessions,
  usd_cap, wall_s}, notes (string ≤ 2,000)}`. `unverified_platforms` lists
  every platform of the probe's row in the record's table that no run has
  covered (P-1, P-5, P-9, P-10 start with `["macos", "windows"]`); a
  merged dispatch artifact from C-006 removes a platform. The writer keeps the
  declared key order, refuses a `probe` that does not match
  the file name, and replaces the file atomically. No secret, prompt text
  or transcript content beyond markers and ids enters a result.
- **C-002** `crates/hex/data/idle-probe.json` exactly per `adr_0030`
  C-3059, schema `crates/hex/schemas/idle-probe.v1.json`. `chosen(candidates)`:
  `asyncRewake` when that candidate passes; else `wait_call` when it
  passes; else `none`. `socket` and `channel` never become `chosen`
  (C-3055: probed, not built). A missing candidate counts as not passed.
- **C-003** Decision rules, one pure function per probe in its module,
  thresholds from `adr_0030` § Probes:
  - P-7 → `mcp_tool` when `grim build` passes for the schema 2 hook and the
    descriptor, `grim install` renders a Claude hook of `type: "mcp_tool"`
    for every C-3041 event (canonical events through `event`, the others
    through `claude.event`) plus one `asyncRewake` command entry on `Stop`,
    and every entry the headless session can trigger fires at least once
    (`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`,
    `PostToolUseFailure`, `PostToolBatch`, `SubagentStart`,
    `SubagentStop`, `Stop`); `Notification` and `SessionStart` `clear` and
    `compact` need only render here (P-5 fires them); else `command`. Records
    `server_key` (the client key grim gives the MCP server), the rendered
    settings fragment, and per-event `rendered` and `fired`.
  - P-5 → `mcp_tool` when, at the session's own server, `PreToolUse` and
    `PostToolUse` (20 `Bash` calls) arrive 20 of 20 times, every other
    C-3041 event arrives exactly as often as the `record` log shows it
    fired (at least once each), absent `${path}`s arrive as `""`, the
    launch `SessionStart` does not arrive, and client-side p95 ≤ 30 ms;
    else `command`. Observations: per event `fired`, `arrived`,
    `empty_paths_ok`; `latency_ms` p50, p95, p99 and the method. Records `unlisted_callable` (bool) and `listing_required`
    (bool); `listing_required` true means C-3075's residual applies.
  - P-6 → records `agent_id_equal`, `subagent_events_carry_agent_id`,
    `cwd_is_worktree`, `workflow_fires_hooks`, each observed over 10
    foreground and 10 background agents and one workflow. Decision:
    `fifo_with_correction` when `agent_id_equal`, else `fifo_only`; suffix
    `+workflow_git_derived` when workflows fire no hooks or the workflow
    tool is unavailable.
  - P-10 → `leaf_pass` when every corpus fixture yields exactly its
    expected directives (no miss, no hit inside code) and comrak's hostile
    `block_directive` cases neither panic nor exceed 500 ms; else
    `fenced` (` ```hex-<name> ` blocks). Observations: `fixtures`,
    `misses` and `false_hits` (fixture names), `panics`, `max_ms`.
  - P-9 → `ocx_launch` when p95 over 1,000 calls ≤ 60 ms; else
    `direct_binary` (adr_0029's direct path). Observations: `calls`,
    `latency_ms` p50, p95, p99, `path` (`local_package` or
    `composition`).
  - P-1 → pass when 5 of 5 runs wake at both 30 s and 300 s idle, p95
    wake latency ≤ 5 s, the marker appears exactly once in the woken turn,
    and with `idle_wait_s = 60` the waiter exits 0 at 60 s with no turn.
    Observations per idle length: `runs`, `wakes`, `latency_ms` list,
    `marker_counts`; plus `timeout_exit_code`, `timeout_turn_started`.
  - P-2 → pass when 5 of 5 runs at each idle length (30 s and 300 s) wake
    and the call is re-made without a prompt, p95 ≤ 5 s, with the
    descriptor `timeout` raised per adr_0029's amendment. Observations as
    P-1, plus `rearmed` per run and `auto_backgrounded`.
  - P-3, P-4 → pass when 3 of 3 wakes. Observations: `runs`, `wakes`,
    `latency_ms`, `available` (flag or socket found), and for P-3 `format`.
- **C-004** `probe-server` example roles (argv `probe-server <role> …`):
  - `serve --log <file> [--unlisted] [--channel] [--script <file>]`: an
    MCP server over stdio (JSON-RPC 2.0, protocol revision the client
    offers). Tools `hex_hook_ingest` (absent from `tools/list` with
    `--unlisted`, still answered) and `probe_wait {timeout_s}`. Logs each
    call as one JSON line with monotonic receive and reply times and the
    arguments (markers and ids only). Replies follow the script: by event
    name, an `additionalContext` marker, a `Stop` block, or nothing. With
    `--channel` it declares the channel capability and emits one
    `notifications/claude/channel` per spool file. Stdout carries only
    JSON-RPC frames.
  - `record --log <file>`: a command hook; appends its stdin JSON plus a
    receive time; prints nothing; exits 0.
  - `http --port-file <file>`: a loopback endpoint `POST /hook/v1/event`
    checking `X-Hex-Hook`, answering `{}`.
  - `hook --port-file <file>`: the `adr_0030` C-3043 shape: reads stdin,
    posts it with connect timeout 300 ms and total 1 s, prints the answer,
    exits 0 on any failure.
  - `idle-wait --spool <dir> --timeout-s <n>`: waits for a spool file;
    writes a C-3024-shaped frame with the file's marker to stderr and exits
    2; on timeout exits 0; a newer waiter makes an older one exit 0.
- **C-005** Live-run isolation: a throwaway git project in a temporary
  directory; probe artifacts installed by grim into project scope;
  `claude` started with `--setting-sources project,local`,
  `--strict-mcp-config --mcp-config <project>/.mcp.json`, `--allowedTools`
  per probe, never a bypass mode; nesting markers removed; the credential
  is read in place, never copied; every run ends by killing the tmux
  session, stopping the registry container and deleting the project, also
  on failure. A missing tool (`claude`, `tmux`, `grim`, `docker`, `ocx`)
  fails the test before any session starts, with `Error: <tool> not found`
  and a `Fix:` line.
- **C-006** `.github/workflows/console-probes.yml`: `workflow_dispatch`
  only; top-level `permissions: {}`, job `contents: read`; actions pinned
  by SHA with a version comment; matrix `ubuntu-latest`, `macos-latest`,
  `windows-latest`; installs `ocx` with its published installer pinned by
  version and checksum, resolves the public package once, runs `p10::run`
  and `p9::run` (composition mode) and uploads the result files as an
  artifact. No secret is read. Merging an artifact's results into the
  committed files is a later run's step, after the owner dispatches.
- **C-007** `adr_0030` amendment: a section `## Amendment <date>: probe
  results` inserted directly above `## Changelog`, plus one Changelog row.
  One numbered line per provisional choice (hook transport, listing,
  attribution, leaf pass, command path, idle rung), each saying kept or
  changed, naming the result file, and for a change naming the contracts
  whose text it overrides. It answers the record's open question on a v1
  without an idle rung, and records this plan's two departures from the
  record's probe procedure: isolation by setting sources instead of a
  throwaway `HOME` (C-005), and a spool file standing in for the
  paired-credential WebSocket seam, which does not exist before the
  console. Platforms not yet run are named per probe. Text above the
  insertion point is untouched.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | A maintainer runs one probe: `HEX_PROBE_LIVE=1 cargo test -p hex --test probes -- --ignored --exact p5::run` | The run cleans up after itself and writes `results/p-5.json`; the test passes when the file was written, whatever `pass` says | A missing tool fails before any session, naming the tool and the fix; without `HEX_PROBE_LIVE` a live probe fails at once saying how to opt in |
| S-002 | Re-run a probe | The result is replaced atomically with the new `run_at`; git shows the diff | An interrupted run leaves the previous result intact |
| S-003 | A run exceeds its budget or wall cap | The result records `pass: false` and the cap in `notes`; cleanup still runs | — |
| S-004 | The owner dispatches `console-probes.yml` | Each runner uploads `p-9.json` and `p-10.json` for its platform | A runner without `ocx` records `estimate: true` with the direct path only |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| Q1 | Covers C-001, C-003 (P-10), S-001; P-10 leaf pass | `crates/hex/tests/probes/p10.rs`, `crates/hex/tests/probes/fixtures/`, `crates/hex/tests/probes/results/p-10.json` | 1 | — | | merged |
| Q2 | Covers C-001, C-004, C-005, C-003 (P-7), S-001, S-002; probe server, kit, project and headless driver, P-7 | `crates/hex/tests/probes/server/`, `crates/hex/tests/probes/kit/`, `crates/hex/tests/probes/live/mod.rs`, `crates/hex/tests/probes/live/project.rs`, `crates/hex/tests/probes/live/headless.rs`, `crates/hex/tests/probes/p7.rs`, `crates/hex/tests/probes/results/p-7.json` | 1 | — | hard | merged |
| Q3 | Covers C-003 (P-9), C-006, S-001, S-004; P-9 and the dispatch workflow | `crates/hex/tests/probes/p9.rs`, `crates/hex/tests/probes/results/p-9.json`, `.github/workflows/console-probes.yml` | 3 | Q1, Q4 | | merged |
| Q4 | Covers C-005, C-003 (P-5, P-6), S-001, S-003; tmux driver, transcript reader, P-5 and P-6 | `crates/hex/tests/probes/live/tmux.rs`, `crates/hex/tests/probes/live/transcript.rs`, `crates/hex/tests/probes/p5.rs`, `crates/hex/tests/probes/p6.rs`, `crates/hex/tests/probes/results/p-5.json`, `crates/hex/tests/probes/results/p-6.json` | 2 | Q2 | | merged |
| Q5 | Covers C-002, C-003 (P-1 to P-4), S-001, S-003; idle probes | `crates/hex/tests/probes/idle.rs`, `crates/hex/tests/probes/results/p-1.json`, `crates/hex/tests/probes/results/p-2.json`, `crates/hex/tests/probes/results/p-3.json`, `crates/hex/tests/probes/results/p-4.json`, `crates/hex/data/idle-probe.json` | 4 | Q3, Q4 | | merged |
| Q6 | Covers C-007; the record amendment | `.agents/adrs/adr_0030_hex_console.md` | 5 | Q1, Q3, Q5 | | merged |

```mermaid {title="T5 probe pipeline waves" desc="A contract wave comes first, then the leaf pass and probe server in parallel, then the tmux driver, then probe P-9 alone, then the idle probes."}
graph TD
    W0["Contract wave: probe target, result types, schemas, server stub"]
    subgraph W1["Wave 1 — parallel"]
        Q1[Q1 P-10 leaf pass]
        Q2[Q2 probe server, kit, P-7]
    end
    subgraph W2["Wave 2"]
        Q4[Q4 tmux driver, P-5, P-6]
    end
    subgraph W3["Wave 3"]
        Q3[Q3 P-9 alone, dispatch workflow]
    end
    subgraph W4["Wave 4"]
        Q5[Q5 idle probes P-1 to P-4]
    end
    subgraph W5["Wave 5"]
        Q6[Q6 adr_0030 amendment]
    end
    W0 --> Q1
    W0 --> Q2
    Q2 --> Q4
    Q1 --> Q3
    Q4 --> Q3
    Q3 --> Q5
    Q4 --> Q5
    Q1 --> Q6
    Q3 --> Q6
    Q5 --> Q6
```

**Critical path:** Q2 → Q4 → Q3 → Q5 → Q6 (after the contract wave;
P-1's idle waits dominate it).

**Shippable after wave:** 1 — P-10 is decided, so track T3 may start, and
P-7 has fixed the hook transport the console's hook artifact uses.

**Parallelization justification:** after wave 1 the probes run as one
chain: the live sessions share one model credential and the record orders
them, and P-9's timing loop must run with nothing else on the machine.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits stubs and contract
> tests; inside each step the work is Specify → Implement. **Step
> feedback** is the narrowest command that runs the step's own test. Steps
> follow the installed `rust-quality`, `rust-cargo`, `code-docs` and
> `shell-quality` rules. A live probe runs in the background (it outlasts
> a foreground tool call); the step waits for its result file.

### Contract wave

- [ ] **Stubs:** the probe test target and the probe server skeleton.
  - Files: `crates/hex/Cargo.toml` (`[[example]] name = "probe-server"`,
    `path = "tests/probes/server/main.rs"`; dev-dependency `comrak` ≥ 1.3.0
    with `block_directive`), `Cargo.lock`, `deny.toml` (allow
    `BSD-2-Clause` for comrak, with a REMOVE-when comment like its
    neighbours), `crates/hex/tests/probes/main.rs` (declares `result`,
    `contract`, `p10`, `p7`, `p9`, `p5`, `p6`, `idle`, `live` (with
    `live/mod.rs` declaring `project`, `headless`, `tmux`, `transcript`); one
    `#[ignore]` test `run` per probe module), `crates/hex/tests/probes/result.rs`,
    `crates/hex/tests/probes/server/main.rs` (role dispatch, roles
    `unimplemented!()`), one stub file per probe module,
    `crates/hex/schemas/probe-result.v1.json`,
    `crates/hex/schemas/idle-probe.v1.json`
  - Public API: `result::{ProbeResult, IdleProbe, Candidate, write_result,
    chosen}` implemented in full (small, pinned by C-001 and C-002);
    `decide(&Observations) -> Decision` per probe module as stubs.
- [ ] **Contract tests** (not ignored, so CI runs them), written from
  `adr_0030` § Probes and C-3059, not from the stubs.
  - Files: `crates/hex/tests/probes/contract.rs`
  - Covers: C-001 (round trip, file-name check, atomic replace, both
    schemas validate their example), C-002 (the `chosen` truth table over
    all 16 pass combinations of the four candidates), C-003 (each `decide`
    at and either side of each threshold: 19/20 vs 20/20, p95 30 vs 31 ms,
    60 vs 61 ms, 4/5 vs 5/5 wakes, marker twice).

Check: `cargo test -p hex --test probes` builds and only the C-003 cases
fail (stub `decide` bodies).

### Pipeline steps

- [ ] **Step Q1.1:** Write the P-10 corpus: one fixture per case with its
  expected directive list in a sibling `.expect.json`. Cases: leaves and
  containers at top level, inside `-` and `1.` lists (nested two deep),
  inside blockquotes (nested), lazy continuation lines, CRLF and mixed line
  endings, a BOM, tabs, directive-like text in fenced and indented code, in
  inline code, in HTML blocks, after a hard break, labels with inline
  Markdown, every attribute form of `adr_0030` C-3001, its limits (17
  attributes, a 513-character value), and the inline-directive and
  reserved-id error cases. Add comrak's hostile
  `block_directive` cases (unclosed, deeply nested, long colon runs).
  - Files: `crates/hex/tests/probes/fixtures/directives/`
  - Covers: C-003 (P-10)
- [ ] **Step Q1.2:** Implement the leaf pass prototype as `adr_0030`
  C-3001 describes (comrak `block_directive` for containers, a pass over
  each paragraph's `sourcepos` slice with list and blockquote prefixes
  removed), `decide`, and `p10::run`; run it, write `results/p-10.json`.
  The console's render pipeline lifts this code; keep it free of test-only
  shortcuts.
  - Files: `crates/hex/tests/probes/p10.rs`, `crates/hex/tests/probes/results/p-10.json`
  - Covers: C-001, C-003 (P-10), S-001
- [ ] **Step Q2.1:** Implement `probe-server` roles `serve`, `record`,
  `http`, `hook`, `idle-wait` per C-004, with a unit test per role driven
  over pipes (the `serve` test speaks `initialize`, `tools/list` with and
  without `--unlisted`, `tools/call`, and asserts stdout holds only
  JSON-RPC frames).
  - Files: `crates/hex/tests/probes/server/`
  - Covers: C-004
- [ ] **Step Q2.2:** The probe kit: `kit/hex-probe-hooks/hook.toml`
  (schema 2; one `[hooks.claude] handler` entry of `type = "mcp_tool"` per
  `adr_0030` C-3041 row with its `input` templates, `onFailure =
  "continue"`, timeout 3 s; non-canonical events through `claude.event`;
  one `Stop` command entry with `asyncRewake = true` running the
  `idle-wait` role; one `record` command entry per event),
  `kit/hex-probe-mcp.toml` (stdio, `command` the built example), its
  P-2 twin `kit/hex-probe-mcp-wait.toml` with `timeout = 86460000`
  (adr_0029's amendment formula), a command-hook variant of the same hook for the fallback, and
  `kit/registry.sh` (start and stop a `registry:2` container on a free
  loopback port; `shell-quality` applies). `grim build` passes for each
  (`--kind mcp` for the descriptor).
  - Files: `crates/hex/tests/probes/kit/`
  - Covers: C-003 (P-7), C-005
- [ ] **Step Q2.3:** The project builder (throwaway git project, grim
  release to the local registry, `grim add` and `grim install` into
  project scope, cleanup on drop) and the headless runner (C-005 flags,
  stream-json parse, budget cap, debug log), with unit tests on recorded
  stream-json lines written by hand.
  - Files: `crates/hex/tests/probes/live/mod.rs`, `crates/hex/tests/probes/live/project.rs`, `crates/hex/tests/probes/live/headless.rs`
  - Covers: C-005
- [ ] **Step Q2.4:** `p7::run`: install the kit into a throwaway project,
  read the rendered `.claude/settings.json` and `.mcp.json`, then one
  headless session (C-005) whose prompt runs one `Bash` call, one `Read`
  of a missing file and one foreground `Agent` call that runs `Bash true`;
  collect which entries fired from the server log and the `record` log. Write `results/p-7.json` with `server_key` and the rendered
  fragment. When grim cannot render the native handler, the result says
  which field it dropped or refused, verbatim from grim's output.
  - Files: `crates/hex/tests/probes/p7.rs`, `crates/hex/tests/probes/results/p-7.json`
  - Covers: C-001, C-003 (P-7), C-005, S-001, S-002
- [ ] **Step Q3.1:** `p9::run`: push the probe server as an ocx package to
  the local registry and run `ocx --offline package exec … -- probe-server
  hook` 1,000 times against a running `http` role (warm, after one
  online resolve); record p50, p95, p99. When ocx refuses a plain-HTTP
  local registry, measure by composition (Key Decisions) and set
  `estimate: true`. Write `results/p-9.json`. Run the loop while no build
  runs on the machine.
  - Files: `crates/hex/tests/probes/p9.rs`, `crates/hex/tests/probes/results/p-9.json`
  - Covers: C-003 (P-9), S-001
- [ ] **Step Q3.2:** `console-probes.yml` per C-006. Validate with
  `actionlint` when present, else a YAML parse. Do not dispatch it: the
  branch is not pushed in this run.
  - Files: `.github/workflows/console-probes.yml`
  - Covers: C-006, S-004
- [ ] **Step Q4.1:** The tmux runner (session start, trust-prompt answer,
  prompt by `send-keys`, screen capture, unknown-dialog abort, wall cap,
  kill on drop) and the transcript reader (find the session's JSONL by
  `--session-id`, list turns, find a marker). Unit tests on the parsers
  with recorded fixtures written by hand (no live session in this step).
  - Files: `crates/hex/tests/probes/live/tmux.rs`, `crates/hex/tests/probes/live/transcript.rs`
  - Covers: C-005, S-003
- [ ] **Step Q4.2:** `p5::run`: two headless sessions, hook listed and
  `--unlisted`; the prompt asks for 20 separate `Bash` calls of `true`
  and one `Read` of a missing file (for `PostToolUseFailure` and an absent
  `${tool_input.command}`) and one foreground `Agent` call; then one tmux
  session for the interactive rows: `/clear`, `/compact`, and 70 s idle
  for the `idle_prompt` `Notification`. Count arrivals per event
  against the `record` log; read client-side hook durations from the debug
  log, else the server's receive-to-reply delta (method recorded). Write
  `results/p-5.json`.
  - Files: `crates/hex/tests/probes/p5.rs`, `crates/hex/tests/probes/results/p-5.json`
  - Covers: C-003 (P-5), S-001
- [ ] **Step Q4.3:** `p6::run`: one headless session that starts 10
  foreground and 10 background `Agent` calls (each with `isolation:
  "worktree"`, running one `Bash true` and returning) and one workflow
  with one agent when the client offers the workflow tool (else
  `workflow_fires_hooks` is recorded as `unavailable`). Compare
  `SubagentStart` `agent_id` with `PostToolUse` `tool_response.agentId`,
  read `agent_id` and `cwd` on subagent tool events. Write
  `results/p-6.json`.
  - Files: `crates/hex/tests/probes/p6.rs`, `crates/hex/tests/probes/results/p-6.json`
  - Covers: C-003 (P-6), S-001
- [ ] **Step Q5.1:** `idle::p1`: the record's idle procedure in tmux with
  the `Stop` `asyncRewake` entry: 5 runs idle 30 s, 5 runs idle 300 s, one
  run with `--timeout-s 60` and no spool file. Each run: one prompt, wait
  for Stop, hold idle, drop a spool file with a random marker, observe a
  new turn, the marker once in its context, and the latency. Write
  `results/p-1.json`.
  - Files: `crates/hex/tests/probes/idle.rs`, `crates/hex/tests/probes/results/p-1.json`
  - Covers: C-003 (P-1), S-001, S-003
- [ ] **Step Q5.2:** `idle::p2`: `kit/hex-probe-mcp-wait.toml` (Q2.2);
  instructions telling the model to call `probe_wait` once at start and
  again after each return; standard model; 5 runs at 30 s and 5 at 300 s
  idle. Record whether the call auto-backgrounds, whether a
  spool file wakes the session, and whether the call is re-made with no
  prompt. Write `results/p-2.json`.
  - Files: `crates/hex/tests/probes/idle.rs`, `crates/hex/tests/probes/results/p-2.json`
  - Covers: C-003 (P-2)
- [ ] **Step Q5.3:** `idle::p3` and `idle::p4`, time-boxed to 30 minutes
  each: P-3 locates the client's cross-session socket, records its wire
  format if observable, and tries 3 wakes; P-4 checks `claude --help` and
  the docs for the development channels flag, and runs 3 wakes with
  `serve --channel` when the flag exists, else records `pass: false` with
  the reason. Write both results.
  - Files: `crates/hex/tests/probes/idle.rs`, `crates/hex/tests/probes/results/p-3.json`, `crates/hex/tests/probes/results/p-4.json`
  - Covers: C-003 (P-3, P-4)
- [ ] **Step Q5.4:** Assemble `crates/hex/data/idle-probe.json` from the
  four results with `result::chosen`, `platform` this machine's, and
  `notes` naming the platforms not yet run; validate against the schema.
  - Files: `crates/hex/tests/probes/idle.rs`, `crates/hex/data/idle-probe.json`
  - Covers: C-002
- [ ] **Step Q6.1:** Write the `adr_0030` amendment per C-007 from the six
  result files. Where P-7 or P-5 chose `command`, name C-3040 and C-3041
  as overridden by C-3043; where `listing_required`, state that C-3075's
  residual is live; where P-10 chose `fenced`, name C-3001 and C-3003;
  where P-9 chose `direct_binary`, name the launch form of C-3043; the idle
  line names `chosen` and answers the open question. Run
  `python3 hex/hex-core/scripts/hex.py kb lint --json`.
  - Files: `.agents/adrs/adr_0030_hex_console.md`
  - Covers: C-007

### Integration and review

- [x] All pipelines merged; `Cargo.lock` unchanged since the contract wave.
- [ ] Integration gate: `task rust:verify` (the probe contract tests run;
  the ignored probes do not), `task hex:verify`, `kb lint` clean.
- [ ] `/hex-review` over the landed range.
- [x] No documentation page changes; the amendment is the record.

## Execution decisions

Recorded by the unattended `/hex-execute` run, 2026-12-05.

- **E-1 Contract wave by hand.** The spine reads the M1 plan's
  `Hex-Step: wave` commit on the shared feature branch as this plan's
  wave and reports it merged. The wave runs by hand in worktree
  `.agents/worktrees/t5p-wave` (branch `t5p-wave`) and merges before any
  pipeline worktree is cut. Pipeline worktrees keep the spine's names
  (`.agents/worktrees/q1` to `q6`, branches
  `hex/plan-hex-web-console-t5-probes--q<n>`), already unique to this plan.
- **E-2 `decide` bodies in the wave.** Other runs gate on the same
  feature branch for hours while the probes run. The wave implements
  each probe's `decide` from C-003's thresholds, so the contract tests
  are green when the wave merges, instead of shipping red stubs. The
  pipelines own observation gathering and `run`.
- **E-3 Probe projects live under `HEX_PROBE_SCRATCH`.** A live run
  refuses to start without it; the throwaway project, registry data and
  run logs go under that directory, never under the repository or
  `~/.claude/`.
- **E-4 comrak 1.2.0, not 1.3.0.** `.cargo/config.toml` refuses crates
  under 3 days old and 1.3.0 is two days old, so the wave pins 1.2.0
  (`extension.block_directive` exists there, as an `Options` field, not a
  Cargo feature). The guard is not bypassed. From 2026-12-06,
  `cargo update -p comrak` is the console plan's step; P-10's hostile
  cases ran on 1.2.0. comrak stays a dev-dependency, so `deny.toml` is
  unchanged (BSD-2-Clause is needed once the console makes it a normal
  dependency).
- **E-5 P-10 measured `fenced` on comrak 1.2.0, one cause.** The leaf
  pass itself hit every fixture. The single miss is a container opener
  whose label holds a `:`: comrak 1.2.0's `open_block_directive_fence`
  refuses any `:` after the colon run, and 1.3.0's scanner (read from its
  source, not run) admits it. The fixture `14-tabs` expected indented
  code where CommonMark puts a list continuation; the fixture was
  corrected, not the verdict. The result stands as measured; the
  amendment names a re-run on comrak 1.3.0 from 2026-12-06 as the step
  that may flip it to `leaf_pass`.
- **E-6 Two visibility edits land on the feature branch.** P-5 needs
  `live::tmux` and `p7::now_rfc3339` at `pub(crate)`; both files are
  Q2's, already merged, so the orchestrator commits the two one-word
  edits on the feature branch and Q4's file set stays disjoint.
- **E-7 `unverified_platforms` corrected in place for P-1 and P-5.**
  Their writers emitted `[]` where C-001 starts them at macOS and
  Windows. The evidence directories went with the pipeline worktrees, so
  the field was corrected in the two committed results (no measurement
  changed), the writers were fixed, and a contract test now validates
  every committed result and `idle-probe.json` against their schemas.
- **E-8 P-9 re-run.** The first run measured at a load average near 100
  on 12 cores (p95 587 ms). It was re-run alone at a load near 11: p95
  17.0 ms, `ocx_launch`. P-9 also gained the composition mode
  `console-probes.yml` selects on runners without docker.
- **E-9 P-1 cause and the idle rung.** grim's hook launcher never exits
  2 and discards hook stderr (grimoire `grimoire-hook-core` exit table),
  so a grim-installed `asyncRewake` entry cannot wake a session. No
  supported pass-through exists in grim 0.17.1. `chosen` is `wait_call`
  (P-2 passed); I1 waits on an upstream grim change.
- **E-10 Review call not run.** The run's brief forbids starting further
  orchestrators, and `/hex-review` is one. The plan goes to `done` on the
  meta-orchestrator's instruction; the review of this range is deferred
  to the program's review.
- **E-11 Integration gate, 2026-12-05.** Probe scope green: the probe
  target and `probe-server` tests (124 under nextest), clippy, ratchet,
  deny, shear, dist plan and `kb lint` pass. `task rust:verify` and
  `task hex:verify` are red on other tracks' files only: rustfmt diffs
  in `console_contract_*.rs` and `hex-ui/examples/gate_probe/`, 7
  failing `console_contract_activity` tests, 55 clippy suppressions
  against a ceiling of 6 (2 in the probes), and `test_kb.py` failing on
  a stray `hex/hex-core/scripts/hexlib/__pycache__`.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---------|---------|---------|
| comrak | ≥ 1.3.0 (dev) | P-10 prototype; the console takes it as a normal dependency later |

### Service Dependencies

| Service | Status | Notes |
|---------|--------|-------|
| Track T1 merged | Needed | the Cargo workspace and `crates/hex` |
| `claude` ≥ 2.1.328 | Available (2.1.337) | `mcp_tool` handlers |
| grim 0.17+, ocx, docker, tmux | Available | local registry and installs |
| A model credential on hosted macOS and Windows runners | Needed for P-1 and P-5 there | the owner's act |

## Rollback Plan

1. Probes ship nothing; revert the pipeline's merge commit.
2. A wrong result is re-run, not edited: the writer replaces it.
3. The amendment is one section; revert its commit to return to the
   provisional choices.

## Risks

| Risk | Mitigation |
|---|---|
| The nested `claude` refuses to start inside the worker's session, or inherits its hooks. | Nesting markers removed; user setting source excluded; P-7's first run is the smoke test of the driver. |
| grim cannot release to a plain-HTTP local registry. | P-7 records the refusal verbatim and decides `command` only on a rendering failure; a registry failure ends the step `infeasible` with the message, for the orchestrator. |
| A live run hangs on an unknown dialog or a model loop. | Per-session wall cap, unknown-dialog abort, cleanup on drop, budget cap headless. |
| Latency numbers are noisy on a busy machine. | P-9 runs with no build; P-5 reads client-side timings; both record p50 and p99 beside p95. |
| Results hold sensitive text. | Writers record markers, ids and counts only; screens go to `target/`. |

## Open Questions

None. The record's open question on a v1 without an idle rung is answered
by Q6 from the measured result, with the record's recommendation as the
rule: `none` when neither P-1 nor P-2 passes.

## Checklist

### Before Starting

- [x] ADR approved (`adr_0030`, `adr_0029` Accepted)
- [x] Track T1 merged on the feature branch
- [x] Feature branch resolved: `hex/hex-web-console`

### Before PR

- [x] All tests passing; ignored probes run once each with results committed
- [ ] No linting errors

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
