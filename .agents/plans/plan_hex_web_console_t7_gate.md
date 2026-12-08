# Plan: hex web console, track 7b: the hex-gate daemon and attested consent

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-06
- Next:     none
- Reviewed: 3789b4c0b24ef0304a4ae5375d6e7787be2c5061
- Program: .agents/plans/plan_hex_web_console.md · Track: T7 (second half)

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0033_hex_gate_daemon.md` (Accepted; C-3301 to C-3346, S-3301 to S-3325) and `.agents/adrs/adr_0031_attested_consent.md` (Accepted; C-3101 to C-3122), each with its amendment of 2026-12-05 and the probe amendment `plan_hex_web_console_t7_probes.md` writes; `adr_0029` (crate boundaries C-2914, exit and JSON contract C-2906, release C-2916, C-2917), `adr_0030` (route classes C-3081, C-3087, `/healthz` C-3093, hook ingest C-3041) and `adr_0032` (queue record C-3210, C-3211, answers C-3220 to C-3223) as amended. The witness route amendments of 2026-12-05 (`adr_0030` § Amendment: witness route, items 1 to 7; `adr_0031` § Amendment: witness route, items 1 to 5) bind S1, L4 and G1; § Witness route amendment below lists what this plan takes from them.
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T7, second half. The first half is `.agents/plans/plan_hex_web_console_t7_probes.md` (probes P-G1, P-G2).

Classification: scope large (a new crate, a daemon, two browser origins, a
signed consent path through three processes), reversibility one-way (high):
the envelope, the trust pin, the audit chain, the origin and port and the
`/gate/v1` and `/control/v1` seams are interfaces a later fleet server and
every stored consent record depend on. `adr_0033` and `adr_0031` decide
every one of them; this plan cuts the work and adds no decision of their
kind. Research: skipped for the records' decisions; the facts the records
leave to T7 (crate versions and advisories, port 7741, browser-automation
tool names) are in `.agents/research/hex-gate-t7-checks-2026-12.md`.
Nothing ships to a user: the daemon starts only from a `hex mcp` the skills
do not call before T8, and the release itself is T8's.

## Objective

Build `crates/hex-gate` (lifecycle, registration, paired origin, pairing,
key and signed envelope, relay, audit log, command surface) and the consent
flow in the `hex` library and the session server (verify, consent records,
turn witness, guard rule I, the doctor row), so that a human who answers a
queued one-way decision from the paired browser produces a `signed` answer
the spine verifies in process, and every forged, replayed, stale,
mis-bound or unlogged answer is refused. Prove the owner's condition that
attested-browser consent is acceptable "if and only if it is at most a one
time setup on machine or happens automatically - it should not impact ux"
by one named end-to-end test (C-027). Package the binary as
`ocx.sh/hex/gate` through the release path `ocx.sh/hex/core` uses, short
of the release itself.

## Scope

### In Scope

- `crates/hex-gate`: binary `hex-gate` and library `hex_gate` (for
  in-process router tests), modules `daemon`, `control`, `origin`, `relay`,
  `pair`, `sign`, `audit`, `consent`, `overview`, `cli`; JSON schemas.
- `hex` library: `paths`, `gate::{proto, invocation, envelope, trust,
  verify, audit}`, `consent` verbs, the signed path of `queue::answer`, the
  `consent` record kind, guard rule I, the doctor row.
- Session server (`hex mcp`): `console::gate` (registration, `/gate/v1`
  routes, input and consent receipt, audit heads, trust latch, `/healthz`
  `gate`), the turn witness writer, the `signed` credential and frame, the
  `decision.answer` action wired to `queue::answer`.
- `crates/hex-ui`: gate pages (overview, pairing, lost key, confirm view)
  and their scripts as separate bundles; the one-way `hex-decision` link to
  the gate and its fallback lines; a Playwright config for the gate in
  Chromium, Firefox and WebKit.
- Test kit: gate fixtures (temporary user directories, a test-only signer
  that forges envelopes, a fake session server, a fake daemon).
- Packaging: `packaging/hex-gate/metadata.json`, the `{hex/gate, hex-gate,
  hex-gate}` row of `.github/workflows/release-ocx.yml`, cargo-dist
  metadata, `.github/workflows/gate-ci.yml` for the browser suite.
- Deleting the probe skeleton and probe specs of the first half.

### Out of Scope

- The release, the `hex/gate` index claim (C-2923, C-2924), smoke on macOS
  and Windows runners, the Playwright release gate and the manual Safari
  checklist: track T8 (program plan row T8, adjusted by this run).
- The two console-hook command entries (`hex hook UserPromptSubmit`,
  `hex hook PostToolUse` for `AskUserQuestion`): T8P1.8. The owner's
  probes P-11 and P-12b (§ Witness route amendment).
- `hook.toml` matchers (`Read|Grep|Glob`, `WebFetch`, the armed
  browser-automation tool names): the hook runs `guard.py` until T8 flips
  its argv, so rule I's matchers go live with that flip, as rule H's do
  (`plan_hex_web_console_t6b_queue_verbs.md` § Risks).
- The `goal-prompt.md` run-rule sentence (`adr_0031` C-3115) and the
  `hex/DESIGN.md` § Replaced-to-§ Safety swap: shipped text, T8.
- Deleting the Python spine, flipping a call site from `hex.py` to the
  binary, or resyncing `.claude/skills/`: tracks T8 and T9.
- The records' reserved items: `uv` presence (refused, C-3120), user
  service, signed checkpoints, remote link, dual-signed rotation (C-3338).

## Research

Skipped for decisions: `adr_0033` and `adr_0031` (Accepted) settle them,
backed by `.agents/research/hex-gate-lifecycle-2026-12.md`,
`hex-gate-pairing-2026-12.md`, `hex-gate-signing-2026-12.md` and
`attested-consent-2026-12.md`. The checks the records assign to T7 are in
`.agents/research/hex-gate-t7-checks-2026-12.md`; the browser and bind
facts come from the first half's result files and its `adr_0033`
amendment, which this plan's contract wave reads first.

Discover facts (2026-12-05, branch `hex/hex-web-console` at `057bdfb`):

- Workspace members are `crates/*` (so `crates/hex-gate` joins by glob),
  edition 2024, Rust 1.100.1 pinned, `unsafe_code = forbid`, clippy
  pedantic with `unwrap_used`, `expect_used`, `indexing_slicing` and
  `string_slice`; `clippy.toml` bans `thread::sleep`, `process::exit` and
  `env::set_var`. `deny.toml` allows Apache-2.0, MIT, Unicode-3.0, Zlib.
- `crates/hex` has one clap `cli.rs`; T2's contract wave adds
  `invocation.rs` (C-2904, `HEX_INVOCATION` in debug builds), `fsutil`,
  `proc`; T6b adds `rundir.rs`, `ulid.rs`, `queue/`, guard rule H in
  `guard/queue.rs`; T5 adds `console/{proto, model, routes, runfiles,
  paths, hub, server}.rs` and the module directories `render`, `layout`,
  `records`, `anchor`, `comments`, `inbox`, `activity`, `http`, `views`,
  `ws`, plus `mcp/`, `hook/`, a `test-seams` feature and `ulid`,
  `getrandom`, tokio, hyper, `reqwest` and `tokio-tungstenite` (tests).
- T6b's `queue::answer` already takes `signed` in process, fails it closed
  while the pin or trust file is absent or the envelope does not verify,
  and stores `signature {payload_type, kid, record_id, envelope_sha256}`
  after the envelope is on disk; it names no verifier, no `origin` object
  and no `consent` kind (`adr_0031` C-3104).
- T5 leaves `/gate/v1/*` answering 503 (P7), `decision.answer` acking
  `policy` (P10), `paired` input behind `test-seams`, and the turn
  witness's `prompt` and `answer` fields in the hook ingest (P6.1) with no
  file named; it names no `gate` object in `/healthz`, no `console.gate`
  preference and no `signed` credential. Corrected 2026-12-05 (witness
  route amendment): the code has the witness writer
  `console/activity/witness.rs` (one `<ulid>.json` per turn, `{schema_version,
  session_id, kind, id, at, text}`, `create_new`, 0600, 7-day prune, no
  `O_NOFOLLOW`), fed only from `POST /hook/v1/ingest` with the hook secret
  (the `hex hook <event>` command, `hook/post.rs`); `hex_hook_ingest`
  accepts `prompt` and `answer` and discards them (`mcp/call.rs`,
  `ingest_through_the_tool_writes_no_witness_file`). The console track is
  adding the activity dedupe per `event` and `tool_use_id`, typed
  `tool_response.answers` values only (`hook/payload.rs`), and the
  write-time machine-turn filter (`witness.rs` `MACHINE_TURN_TAGS`,
  `is_machine_turn`); the queue track is making `queue/answer.rs::witness`
  fail closed.
- `crates/hex-ui` (T3 contract wave, merged `20c697d`): rust-embed
  `Assets` with hashed URLs, built `assets/hex.js` and `assets/hex.css`
  committed, Playwright 1.65.2 with Chromium-only projects under
  `e2e/**/*.spec.ts`, the pinned image in `taskfiles/web.taskfile.yml:13`,
  `scripts/container-test.sh` (host server, `--network host`).
- Release (T1): `dist-workspace.toml` builds eight targets for every
  dist-enabled crate; `packaging/hex/metadata.json`;
  `.github/workflows/release-ocx.yml` hard-codes `PACKAGE: hex/core`, the
  binary name `hex`, the archive prefix and one metadata file, smokes
  linux/amd64 only, signs, verifies six platforms, announces to
  `ocx-sh/index`. `rust-ci.yml` runs `task rust:*` on Ubuntu, macOS and
  Windows with `crates/**` in its path filter.

## Technical Approach

### Architecture Changes

```
crates/hex-gate/                  NEW crate; bin `hex-gate`, lib `hex_gate`; dist = true
├── Cargo.toml
├── schemas/                      C-3334 result schemas (D6)
├── src/
│   ├── main.rs  lib.rs           contract wave
│   ├── state.rs                  contract wave: GateState, handles, config
│   ├── router.rs                 contract wave: host dispatch to module routers
│   ├── daemon/                   D1: lock, start, detach, serve, gate.json, skew, drain, idle, signals, log
│   ├── control/                  D2: control listener, routes, registry, identity challenge, summaries
│   ├── origin/                   D3: bind, self-probe, hosts, checks, headers, limits
│   ├── sign/  audit/             D4: key, trust, pin writes, signing; log appends, head, rewind check
│   ├── pair/                     T7P1: auto and manual pairing, cookie, device proof, repair, renew, unpair
│   ├── relay/                    R1: HTTP and socket relay, input envelopes
│   ├── overview/                 O1: overview, open, sessions, enter tickets, overview stream
│   ├── consent/                  C1: display nonce, consent click, delivery
│   └── cli/                      D6: commands, JSON, exit codes
└── tests/                        per pipeline; threat_*.rs (X1); fixtures/webcrypto-p256-vectors.json
crates/hex/src/
├── paths.rs                      contract wave: user directories and their checks
├── gate/{mod, proto, invocation}.rs   contract wave: shared wire types, C-3346
├── gate/{envelope, trust, verify, audit}.rs   L1
├── consent/                      L3: `hex consent verify|log`
├── queue/{answer, types}.rs      L4: signed path, consent kind, origin
├── queue/answer.rs::witness      L4.2: no-follow reader, machine-turn check
├── guard/gate.rs  doctor/gate.rs G1 (G1.3: rule I clause 7)
├── console/gate/mod.rs           contract wave: seams and stubs
├── console/gate/{register, health}.rs        M1
├── console/gate/{routes, input}.rs           M2
├── console/gate/{consent, heads, latch}.rs   M3
├── console/activity/witness.rs   S1 (exists, T5): dedupe, no-follow writer, shared wrapper list
└── console/{inbox, ws}/          M4 (frames, decision.answer)
crates/hex-ui/
├── src/gate/{mod}.rs  web/gate/  contract wave: page builders and entries
├── src/gate/pair.rs  web/gate/pair.ts  assets/gate-pair.js            T7P1
├── src/gate/overview.rs  web/gate/overview.ts  assets/gate-overview.js O1
├── src/gate/confirm.rs  web/gate/confirm.ts  assets/gate-confirm.js    C1
├── web/elements/hex-decision.ts (+ css, contract, gallery, spec, assets/hex.js)  M4
└── e2e/gate/                     contract wave config; T7P1, O1, C1, X1 specs (*.gate.ts)
crates/hex-gate/examples/pages.rs contract wave: debug page server over GateState fakes
crates/hex-testkit/src/gate/      contract wave: GateEnv, forger, fake session, fake daemon, GateState fakes
packaging/hex-gate/metadata.json  K1
.github/workflows/release-ocx.yml, gate-ci.yml   K1, X1
```

### What T7 needs from the tracks before it

| Track | What T7 uses | Pipeline that provides it | T7 pipelines that need it |
|---|---|---|---|
| T1 | workspace, test kit, release configuration | merged | all |
| T7a (`plan_hex_web_console_t7_probes.md`) | result files, WebCrypto vectors, `adr_0033` probe amendment | G2, G3, G4 | contract wave (reads the amendment, copies the vectors), T7P1, D3, X1 |
| T2 | `invocation.rs`, `fsutil`, `proc`, clap `cli.rs`; `doctor/`; `guard/` at parity | contract wave, T2P7, T2P15 | contract wave (`cli.rs`, `lib.rs`), G1 |
| T3 | `hex_ui::Assets`, `asset_url`, the build script, Playwright harness and image; `hex-decision` | contract wave (merged); P6 (`hex-decision`), P9 (`hex-inbox`) | contract wave, T7P1, O1, C1, M4 |
| T5 | `ConsoleState`, `model`/`proto` credential types, `routes::classify`, `runfiles`, `paths`, `console::ingest`, `SessionInfo` | T5 contract wave | contract wave |
| T5 | inbox frames and the proposal item | P5 | M4, M3 |
| T5 | witness text only from `POST /hook/v1/ingest` with the hook secret (`hex hook <event>`), `hex_hook_ingest` discarding `prompt` and `answer`, the writer `console/activity/witness.rs`, the activity dedupe, typed `answers` values only, the write-time machine-turn filter (`adr_0030` witness route amendment, items 1, 2, 4, 5, 7) | P6, P12 and the console track's witness fixes | S1, L4 |
| T6b | `queue/answer.rs::witness` failing closed (`adr_0031` witness route amendment, item 3) | the queue track's witness fix | S1 (verifies), L4 |
| T5 | `http::router`, `/gate/v1` 503 class, `/healthz` | P7 | contract wave (mount points), M1, M2 |
| T5 | relayed read targets (views, socket) | P9, P10 | M2, R1 |
| T5 | socket input dispatch, acks, action-id store | P10 | M4, M2 |
| T5 | `server::run`, `mcp`, preferences file | P11 | contract wave (start hook), M1 |
| T5 | console rows in `doctor/` and `guard/` | P13 | G1 |
| T5 | console e2e harness, `console-ci.yml` | P14 | X1 |
| T6b | record types, `question.json` immutability, fold, states | contract wave, Q1 | L4, M3, C1 |
| T6b | `queue::answer` with credentials, witness reader, signature slot | Q3 | L4, M3, M4 |
| T6b | `guard/queue.rs` (rule H) and the guard decision paths it extends | Q12 | G1 |
| T6b | `queue add` (to raise a one-way record in tests) | Q6 | X1 |

**Start gate.** The contract wave starts when T7a is `done` and both T5 and
T6b have committed their integration step (`State: review` or later).
Functionally the daemon pipelines (D1 to D4, T7P1) need only T1 and T7a, and
the session pipelines need only the T5 and T6b pipelines listed above. The
wave still waits for both integrations, because it edits the files their
contract waves and integrations edit: the root `Cargo.toml`, `Cargo.lock`,
`deny.toml`, `crates/hex/Cargo.toml`, `crates/hex/src/lib.rs`,
`crates/hex/src/cli.rs`, T5's router, `/healthz` and `server.rs`, and
T6b asserts `Cargo.lock` unchanged since T2. Every T7 pipeline then starts
by wave as the Parallelization table says.

### Key Decisions

| Decision | Rationale |
|---|---|
| Two plans: the probe plan first, this plan after its amendment lands. | `adr_0033` was never run in a browser. A failed probe changes the record by a dated amendment, and this plan's contract wave reads the amended record, so no pipeline builds on a refuted fact. The probe needs only T1 and runs now; this plan waits for T5 and T6b. |
| Shared wire types (`gate::proto`: control bodies, `hello`, registration, `/gate/v1` bodies, `gate.json`, the `status` object, audit entries, input and consent bodies) live in the `hex` library, complete in the contract wave with `deny_unknown_fields`. | `hex-gate` depends on `hex`, never the reverse (C-2914). Both sides of every seam then compile against one type, and each pipeline tests its half alone. |
| Signing code exists only in `hex-gate` (C-4 of `adr_0033` § Component); the test kit carries a test-only signer, a dev-dependency, to forge envelopes. | Forgery tests need valid signatures from wrong keys, for wrong scopes, after expiry. The release `hex` binary never links a signer; a test asserts `cargo tree -p hex -e normal` has no `ed25519-dalek` `signing` path beyond verify. |
| `hex-gate` is a library plus a binary. Module routers are tested in process (tower `oneshot`); lifecycle, signals, locks and the CLI through `CARGO_BIN_EXE_hex-gate`. Session tests start the real daemon through `HEX_GATE_INVOCATION` (debug builds, C-3346). | The pattern T5 uses for `hex mcp`; an in-process router test is fast and file-disjoint per pipeline. |
| The contract wave edits each T5 file T7 touches once: it mounts `console::gate::router` in place of the `/gate/v1` 503, adds the `gate` field to `/healthz` from a stub, adds the registration task hook to `server::run`, and adds `signed` to the credential enum. Pipelines own only `console/gate/*`, `console/witness.rs`, `console/inbox/` and `console/ws/`. | Four session pipelines would otherwise edit `http/`, `server.rs` and `model.rs` together. |
| T7 wires the console's `decision.answer` action to `queue::answer` (M4): `link` from the session port becomes a proposal, `paired` from a verified relay envelope answers `two_way` and is refused on `one_way`. | T5 acks `policy` until `adr_0032` gives the class; T6b ships verbs only. Without the wiring no paired two-way answer exists, which `adr_0031` C-3103 requires. |
| T7 adds the `consent` record kind (`adr_0031` C-3104) and the answer's `origin {surface, server_id, epoch}` (C-3108) to `queue/types.rs` and `queue/answer.rs` (L4). If T6b's execution already added either, L4's tests prove it and change nothing. | `plan_hex_web_console_t6b_queue_verbs.md` C-004 and C-007 name neither, and the consent receipt passes both. |
| Gate page scripts are one bundle per page (`assets/gate-pair.js`, `gate-overview.js`, `gate-confirm.js`), each owned by one pipeline; the contract wave adds the entries to the build script. | A single generated bundle would be rewritten by three parallel pipelines. Per-page scripts also keep the device-key and arming code off every other page. |
| Gate pages render from `crates/hex-ui/src/gate/` (Rust builders over T3's components and assets); the daemon serves `hex_ui::Assets` itself on its gate origin. | `adr_0033` § C4 Component puts gate pages in `hex-ui`; the daemon must not depend on a session server for its own pages. |
| Firefox and WebKit run only in T7's own Playwright config (`e2e/gate/`, `*.gate.ts`), in the pinned image; T3's Chromium config and baselines stay untouched. | The record requires three engines for S-3301, S-3304, S-3315, S-3320, S-3325; T3's snapshot baselines are per project and Chromium-only by design. |
| Guard rule I is a new file `guard/gate.rs` called from the decision paths rule H uses; doctor's row is `doctor/gate.rs`, shown only when the console bundle is installed or `<S>` exists. | T2's guard and doctor are at parity with Python; a row or rule that appears only in a gate context keeps every T2 parity scenario byte-identical. |
| Packaging lands here as source and a dry run (K1); the index claim, the first real release, the macOS and Windows smoke and the release gate stay with T8. | The brief asks T7 to plan packaging; `adr_0033` § Migration puts release acts in T8. Source-level packaging lets `dist plan` and the workflow lint prove the matrix before T8 releases. |
| The first half's skeleton, probe specs and scripts are deleted in this plan's integration step; their `results/` directory stays (the `adr_0033` amendment cites it) and the WebCrypto vectors are copied to `crates/hex-gate/tests/fixtures/`. | They are throwaway by the brief; the e2e suite of X1 covers every browser case with the real daemon. |
| The turn witness is T5's `console/activity/witness.rs`, called from the ingest's `keep_witness`; S1 owns that file from here on and changes it in place (corrected 2026-12-05: the plan first named a new `console/witness.rs` and a `witness::record` seam, which the code made unnecessary). | The witness needs the ingest's `prompt` and `tool_response`; a separate ingest path would parse hook payloads twice. |
| Witness tests post through `POST /hook/v1/ingest` with the hook secret, or run `hex hook <event>` with the payload on stdin, never `hex_hook_ingest`. Only the reader's edge fixtures that no route can produce (a symlink, a FIFO, a directory, an unparseable file or `created`) are written as raw files, in L4.2. | `hex_hook_ingest` discards witness text (`adr_0030` witness route amendment, item 1); a test through it would prove nothing about the route that writes. |
| The list of client wrapper elements has one owner: `MACHINE_TURN_TAGS` and `is_machine_turn` in `crates/hex/src/console/activity/witness.rs` (the console track's write-time filter). S1 makes the `witness` module (declared in `console/activity/mod.rs`) and `is_machine_turn` `pub(crate)`; L4.2's check imports it and keeps no copy. | Two lists drift; the writer's module already holds it, and S1 owns that file in wave 1, before L4. |
| A pipeline small enough for one session has one step titled "tests and implementation" that still writes its failing tests first; larger pipelines split tests and implementation into separate steps. | Splitting a 200-line pipeline into two steps adds a handoff without adding a check. |
| `hex/DESIGN.md` is not edited. | `adr_0031` swaps its § Replaced row for the § Safety bullet "when it ships"; shipping is T8's release. |

## Constitution Deviations

Gate: `hex/DESIGN.md`. Each row is a deviation the records already justify
and `hex/DESIGN.md` § Replaced, not yet shipped, already names.

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| § Runtime: "No shipped file requires … a background process, a daemon". | `hex-gate` is a per-user daemon (`adr_0033` § Architectural deviations 1); it starts only from the opt-in console with `console.gate` on. | No daemon (O3): pairing per session port fails the owner's one-time bar (`adr_0033` § Considered Options). |
| § Knowledge and state, "Git as state": consent envelopes, audit heads and the turn witness are run files under the git common dir; daemon state is under the user state dir. | `adr_0031` C-3108, C-3110, C-3122; `adr_0033` C-3308. | Tracked files would put consent records and human prompt text on every branch. |

## Component Contracts

The records' contracts are normative and cited by id; this plan restates
only what a tester needs to find them. Where the probe amendment overrides
an `adr_0033` contract, the amendment wins. Every `hex-gate` command
follows C-3332 to C-3334; every `hex` verb follows `adr_0029` C-2906.

- **C-001** Crate and dependencies (contract wave). `crates/hex-gate` with
  `[[bin]] hex-gate`, `[lib] hex_gate`, `[package.metadata.dist] dist =
  true`, workspace lints; dependencies resolved to the versions in
  `hex-gate-t7-checks-2026-12.md`, added to `[workspace.dependencies]`,
  `deny.toml` licences named per crate. `cargo metadata` proves no crate
  depends on `hex-gate` (C-2914) and the `hex` crate's normal dependencies
  carry verification only. The lock holds `curve25519-dalek >= 5.1.0`
  (RUSTSEC-2026-0620), `crypto-bigint >= 0.7.9` (RUSTSEC-2026-0387),
  `tokio >= 1.54.1` (RUSTSEC-2026-0384) and `webbrowser >= 1.2.2`
  (RUSTSEC-2026-0257) with its `hardened` feature off in the resolved
  feature set (it would refuse the `file://` pairing page); no profile or
  config sets `target-cpu=native`. A contract test reads `cargo metadata`
  and `cargo tree -e features -i webbrowser` to prove each.
- **C-002** Paths (`paths.rs`, contract wave, full): C-3307 resolution
  once per process; C-3341 component checks (no symlink, owner euid, not
  group- or world-writable, `O_NOFOLLOW`, refusal of a base inside a git
  work tree, Windows symlink check only); C-3308 writes (final mode,
  `create_new` temp, fsync, rename, mode verified; a mode-ignoring
  filesystem is `state_unusable`); errors carry the C-3333 class and the
  path.
- **C-003** Shared types (`gate/proto.rs`, contract wave, complete): every
  body of C-3304 (`gate.json`), C-3309, C-3310, C-3311, C-3326, C-3329,
  C-3330, C-3332 (`status`), `adr_0031` C-3105 and C-3109, with
  `schema_version`, unknown fields refused, a reader that refuses
  duplicate JSON keys, round-trip tests.
- **C-004** Gate invocation (`gate/invocation.rs`, contract wave, full):
  C-3346's constant, the debug-only `HEX_GATE_INVOCATION`, and the test
  that no tracked file under `hex/` contains `ocx.sh/hex/gate:`.
- **C-005** Test kit (`hex-testkit/src/gate/`, contract wave): `GateEnv`
  (temporary `XDG_STATE_HOME`, `XDG_CONFIG_HOME`, `XDG_RUNTIME_DIR`, 0700,
  passed to children by `Command::env`, never `set_var`); `Forger`
  (Ed25519 keys, trust and pin files, envelopes of any type, scope, `iat`,
  `exp` and body, chained audit lines and rewrites of them); `FakeSession`
  (identity responder with a chosen secret, recorder of `/gate/v1` calls,
  scripted answers); `FakeDaemon` (signed `hello`, registration recorder);
  the probe's WebCrypto vectors as `crates/hex-gate/tests/fixtures/webcrypto-p256-vectors.json`.
- **C-006** Verify (L1): C-3322 `kid` recomputed from `pub`, C-3323 trust
  load (weak keys refused, exactly one `active`, `seq` contiguous), C-3342
  pin rules (all four cases), C-3325 wire, C-3326 input body, C-3327
  `gate::verify` steps 1 to 6 and its slugs, `adr_0031` C-3106 consent
  envelope checks, `stored` versus `live`,
  `Verified` holding the verified bytes; C-3324's watcher (re-read on size
  or mtime change at most once per second, latch on `kid` or `seq` change).
  One fixture per slug, including a swapped `pub` under the pinned `kid`.
- **C-007** Audit reader (L1): C-3329 line format and `prev` chain,
  `audit::read(dir, from, to)` across rotated files, `audit::check_links`,
  `audit.head` comparison.
- **C-008** Daemon lifecycle (D1): C-3301 (`start` spawns `serve
  --detached`, `setsid` on Unix, the Windows creation flags with the
  `ERROR_ACCESS_DENIED` retry), C-3303 lock and 60 s identity tick, C-3304
  start order and `gate.json`, C-3305 skew table, C-3306 drain, idle at
  15 minutes, signals re-raised, crash recovery, log rotation with no
  secret logged.
- **C-009** Control and registry (D2): C-3310 listener (`127.0.0.1` only,
  bearer token compared in constant time, `Origin` refused, exact `Host`),
  its routes, C-3309's registry rules (first `server_id` wins, port range,
  150 s expiry, `unbound`), C-3311's identity challenge before any secret
  is sent, summaries polled for the overview and the pairing trigger.
- **C-010** Origin (D3): C-3312 hosts and port, C-3313 route shell with
  host dispatch, C-3314 checks and headers (duplicate-cookie rule, strict
  `Origin` and `Sec-Fetch-Site`, the `POST /pair` exception: `Origin: null` only with `cross-site` or `none` and `Sec-Fetch-Mode: navigate`, per `adr_0033` § Amendment 2026-12-05: `POST /pair` fetch mode), C-3339
  session hosts, C-3344 dual-stack bind and self-probe, C-3345 limits.
- **C-011** Key, trust, signing and log writer (D4): C-3322 key
  generation and `key: missing`, C-3323 genesis and reset records, C-3342
  pin writes (genesis, `key_reset`, `human`), C-3325 signing of the four
  types only, C-3329 appends (O_APPEND, fsync per line, rotation at 64 MiB,
  head at drain, `audit_rewind` at start), C-3330 `append` and
  `sign_and_append` under one lock.
- **C-012** Pairing (T7P1): C-3317 triggers, platform rule, file page, opener
  through `webbrowser` with `HEX_GATE_OPENER` in debug builds, `/pair` (its null-origin exception is C-010's, `navigate` only),
  `/pair/finish`, stall report, rate limits, sweep; C-3318 cookie; C-3319
  manual pairing; C-3320 pairings file, cap, expiry, unpair; C-3321 device
  proof (verified against the probe vectors), challenges, repair, renew.
  The JWK's `x` and `y` are turned into SEC1 `0x04‖x‖y` by hand (`p256`
  0.14 has no `jwk` feature), an extra JWK `alg` (Firefox) is ignored, and
  a high-S signature is accepted, because WebCrypto may emit one.
  `navigator.storage.persist()` is best effort: called in Chromium only,
  never awaited, its result never gates pairing, and a `false` or a promise that never settles is not an error (it was `false` headless
  in the T7 checks); the repair flow is the guarantee.
- **C-013** Relay (R1): C-3315 path, header and content-type filters and
  failures; C-3316 socket relay and close codes; the daemon half of
  C-3343 (one input envelope per input action, a `relay` entry with
  `outcome: signed` before the POST, `delivered` after).
- **C-014** Overview and entry (O1): C-3313 gate routes `/`, `/open/<sid>`,
  `/api/v1/sessions`, `/ws/v1`; C-3340 tickets and `hex_gs`; agent text
  boxed (C-3313, `adr_0031` C-3117's rule).
- **C-015** Consent click and confirm view (C1): C-3328 checks in order
  and the signed delivery; `adr_0031` C-3112 re-fetch, C-3117 rendering
  and refusals, C-3118 controls and arming, C-3119 headers, display nonce
  and device proof.
- **C-016** Session registration and health (M1): C-3302 start, deadline,
  heartbeat and backoff; C-3309 client (verify `hello` before anything
  else, register, heartbeat, unregister on clean exit); `console.gate`
  read from `hex.md` › Preferences (`on` by default with the console
  bundle); C-3335's `gate` object in `/healthz`.
- **C-017** Session `/gate/v1` routes and input (M2): C-3311 routes and
  credentials, the `--read-only` `policy` answer (C-3056), C-3343 receipt
  (`live` verify, field bindings, 65 s nonce store surviving reconnects,
  idempotent `action.id`, dispatch with credential `paired`, `policy` with
  the slug on any failure, never relabelled `link`); `adr_0031` C-3101,
  C-3102.
- **C-018** Consent receipt (M3): `adr_0031` C-3107 bindings, C-3108 order (verify `live`,
  binding, nonce, note hash, subject hash, record open, audit check;
  envelope stored before `queue::answer`; receipts per record serialised;
  a crashed receipt's envelope replaced), C-3110 heads in
  `gate-head.json` (`audit_fork`, `not_logged`), C-3111 single use, C-3112
  staleness at receipt, C-3324 latch.
- **C-019** Turn witness (S1): `adr_0031` C-3122's file, file shape, 4,000
  character cap, 7-day sweep, 0600, written from the ingest's `prompt` and
  question-tool `tool_response`, in exactly the format T6b's reader parses.
  As amended 2026-12-05 (`adr_0031` witness route amendment, items 1 to 3):
  the code's per-turn file `{schema_version: 1, session_id, kind, id, at,
  text}` stands; one file per `session_id`, `kind` and non-empty `id`,
  created exclusively, so a repeat writes nothing and keeps the first `at`
  (an empty `id` is never deduplicated); writer and reader follow no
  symlink and take regular files only; text arrives only on `POST
  /hook/v1/ingest` with the hook secret, never through `hex_hook_ingest`;
  the check in `queue/answer.rs::witness` fails closed (no witness
  directory, no file of the goal session, no `session_id` or an
  unparseable `created` refuses `not_witnessed`) and skips a turn that
  holds a client wrapper element (C-022).
- **C-020** Console decisions (M4): `adr_0031` C-3103 per act and
  credential, C-3113 frame with `credential=signed`, C-3116 fallback card
  lines; `decision.answer` wired to `queue::answer`; a one-way
  `hex-decision` links to the gate's `/confirm/<sid>/<id>` and never
  offers a session-port approve.
- **C-021** Consent verbs (L3): `adr_0031` C-3114 `hex consent verify` and
  `hex consent log` with every exit-1 `reason` and `fix`, the slug mapping,
  dwell under 3 s flagged; C-3120 `uv` refused.
- **C-022** Queue signed answers (L4): `adr_0032` C-3223 through
  `gate::verify` in `stored` mode against the pin, C-3220's `signature`
  and `origin`, C-3221 credential table; `adr_0031` C-3104 `consent` kind
  (artifact, options exactly `a` and `b`, class `one_way`). Added
  2026-12-05 (L4.2): the C-3122 check's reader opens witness files with
  no-follow and takes regular files only, refuses an unparseable
  `created`, and refuses a quote whose only witnessed occurrence lies in a
  turn holding a client wrapper element (`<task-notification>`,
  `<system-reminder>`, `<local-command-caveat>`, `<command-name>`, a
  cross-session message wrapper, a line starting `[SYSTEM NOTIFICATION`;
  the list is `console/activity/witness.rs`'s, Key Decisions).
- **C-023** Guard rule I (G1): `adr_0031` C-3121 clauses 1 to 6 with
  C-3337's paths, verbs, loopback forms and armed tool names (from
  `hex-gate-t7-checks-2026-12.md` § 3). The rule matches the listed exact
  names and, inside the rule, the server prefixes `mcp__claude-in-chrome__`,
  `mcp__playwright__browser_` and `mcp__chrome-devtools__`, because the
  Claude in Chrome set drifts; for script-evaluating tools
  (`javascript_tool`, `browser_evaluate`, `browser_run_code_unsafe`,
  `evaluate_script`) it denies any argument text naming the gate host, its
  port or its `control_port`, not only URL arguments. The documented
  misses are passing tests that assert the miss. Clause 7 (`adr_0031`
  witness route amendment, item 5; G1.3): Bash, deny a segment that runs
  `hex hook` in any launch form: `hex`, a path ending in `/hex`, the
  `adr_0029` launch form, `ocx … ocx.sh/hex/core… -- hex hook`, behind the
  prefixes the guard's `strip()` removes (`VAR=`, `env`, `command`,
  `sudo`, `rtk`), and inside `-c` text of the shells rule H inspects
  (`queue.rs` `SHELLS`). What it cannot stop is § Witness route
  amendment's residual.
- **C-024** Doctor row (G1): C-3335 (gate state, origin, paired, `kid`,
  pin) and `adr_0031` § Non-Functional (trust file, pairing, last head,
  the warning when a Chromium-family profile has the Claude browser
  extension's native-messaging host).
- **C-025** Command surface (D6): C-3332 commands and tiers, `status` with
  and without a reachable daemon, C-3331 `audit verify` with `--repo` and `--witness`, C-3333 exit codes, C-3334 JSON and
  schemas under the schema-diff test, every hint in C-3346's full form.
- **C-026** Packaging (K1): C-3336 metadata, the release matrix row with
  per-package metadata path, binary, archive prefix and SBOM manifest,
  refusal of an existing `<V>`, linux/amd64 smoke `version --json` then
  `start`, `status`, `stop`; `dist plan` lists `hex-gate` for all eight
  targets.
- **C-027** End-to-end and threat suite (X1): every S-3301 to S-3325 at its
  boundary; the named security tests of § Security tests; the owner's
  condition test `first-use.gate.ts` › "first use needs at most one setup
  action, a restart needs none".

### Security tests

Named tests the threat models call for (`adr_0033` § Threat model,
`adr_0031` § Threat model). Each pipeline writes the ones in its scope; X1
writes the cross-process ones and proves the full list runs.

| Threat | Test | Pipeline |
|---|---|---|
| Forged answer from a web page | `origin::cross_site_state_change_refused` (foreign, absent or `null` `Origin`, `Sec-Fetch-Site` absent, `same-site` or `cross-site` on every state-changing route and upgrade, S-3305b); `origin::pair_null_origin_without_navigate_refused`; `origin::session_origin_no_cors_pair_refused`; `origin::sibling_session_upgrade_refused`; `origin::dns_rebinding_host_refused`; `hostile-page.gate.ts` › "a page on another origin cannot pair, enter or consent" | D3, X1 |
| Forged answer from another OS user | `paths::foreign_owner_symlink_or_repo_base_refused` (S-3323); `control::fake_registrant_refused` and `control::fake_responder_gets_no_secret` (S-3317); `threat_other_user::squatter_cannot_bind_while_running` (container uid 65534, ignored without docker); `threat_other_user::caught_cookie_cannot_enter_or_consent` (S-3313) | contract wave, D2, X1 |
| Forged answer from prompt-injected console content | `hostile-content.gate.ts` › S-3320; `confirm-view.gate.ts` › bidi and over-bound refusal, Deny first, nothing focused, scripted `click()`, no post-arm movement, injected node, bfcache restore (C-3117, C-3118); `threat_injection::authored_approve_button_yields_nothing` (C-3103); `threat_injection::no_route_signs_supplied_bytes`; `guard_gate::rule_i_clause_<n>` per clause | C1, M4, G1, X1 |
| Replay | `relay::input_envelope_resent_applies_once` (S-3322); `consent_receipt::second_envelope_refused_replay` (C-3111); `input::nonce_within_125s_refused`; `pairing::code_challenge_single_use`; `overview::ticket_single_use`; `consent_click::display_nonce_single_use` | R1, M3, M2, T7P1, O1, C1 |
| Staleness | `consent_receipt::changed_question_bytes_refused_stale`; `consent_receipt::terminal_record_refused_not_open`; `verify::expired_live_refused`; `consent_click::click_before_arm_refused` | M3, L1, C1 |
| Scope binding | `verify::binding_mismatch_per_field` (server, epoch, session, decision); `verify::relay_type_on_consent_route_refused`; `verify::swapped_pub_under_pinned_kid_refused`; `consent_receipt::binding_mismatch_per_field` (on the consent route); `consent_verbs::uv_presence_refused` | L1, M3, L3 |
| Rewound or forked audit log | `consent_receipt::edited_line_below_head_refused_audit_fork` (S-3312); `sign_audit::truncated_log_exits_audit_rewind`; `consent_receipt::envelope_without_entry_refused_not_logged`; `cli::audit_verify_exits_1_on_fork` | M3, D4, D6 |
| Forged typed consent (witness route, `adr_0031` witness route amendment) | T5's `mcp::call::tests::ingest_through_the_tool_writes_no_witness_file` (stays T5's; no T7 test calls `hex_hook_ingest`); `console_witness::repeat_of_a_turn_writes_nothing`; `console_witness::symlinked_witness_dir_refused`; `console_witness::without_a_witness_a_one_way_answer_is_refused`; `queue_answer_witness::symlinked_or_non_regular_witness_file_skipped`; `queue_answer_witness::unparseable_created_refused`; `queue_answer_witness::quote_only_in_a_machine_turn_refused`; `guard_gate::rule_i_clause_7` | S1, L4, G1 |
| Missing pin fails closed | `verify::pin_missing_trust_present_refused_trust_missing` (S-3324); `verify::both_missing_fails_closed`; `sign_audit::pin_without_trust_never_adopts_genesis`; `latch::key_reset_latches_old_and_new` (S-3311); `queue_answer_signed::no_pin_refused`; `console_decisions::fallback_card_lines` (C-3116, S-3314) | L1, D4, M3, L4, M4 |

## Witness route amendment (2026-12-05)

Bound into this plan in place by an unattended plan run after
`adr_0030` and `adr_0031` gained their witness route amendments (merge
`a0dc48e`). The plan stays `plan-approved`; no step id changed meaning;
new work is S1.2, S1.3, L4.2 and G1.3.

**S1, instruction of the amendment run (verbatim):** "Keep the code's
witness format (0031 C-3122 as amended; C-019 reads 'file shape'). Add one
file per `session_id`, `kind` and non-empty `id`, created exclusively.
Read and write with no-follow, regular files only. Make
`queue/answer.rs::witness` fail closed: no file, no `session_id` or an
unparseable `created` refuses `not_witnessed`. Invert
`without_a_witness_file_for_the_goal_session_the_check_is_skipped`. Write
every witness test through `POST /hook/v1/ingest` with the hook secret, or
`hex hook <event>` on stdin, never `hex_hook_ingest`."

**Correction to it.** The fail-closed check and the inverted test are the
queue track's, landing now (working tree at this run: the test is renamed
`without_a_witness_file_for_the_goal_session_a_one_way_answer_is_refused`,
beside `without_a_witness_directory_a_one_way_answer_is_refused` and
`a_goal_session_without_a_session_id_refuses_a_one_way_answer` in
`crates/hex/tests/queue_answer.rs`). S1.2 verifies they are in and names
them; what is missing goes to L4.2, because `queue/answer.rs` is L4's file
in this plan. The reader half of "no-follow, regular files only" is
`queue/answer.rs::witness`, so it is L4.2's too; the writer half is S1.1's.

**Where each item lands.**

| Amendment item | This plan |
|---|---|
| 0030 items 1 to 3 (C-3041, C-3072, C-3043 erratum): text only on the hook route | T5's code; S1's tests use that route only; the two `hook.toml` command entries are T8P1.8 |
| 0030 item 4 (one activity event per `event` and `tool_use_id`) | activity half: console track; witness half (one file per triple): S1.1 |
| 0030 item 5 (typed `answers` values only, A-W1, P-11) | `hook/payload.rs`: console track; P-11: owner, below |
| 0030 item 6, 0031 item 5 (guard rule I clause 7) | G1.3 |
| 0030 item 7 (A-W2, P-12) | P-12a: S1.3; P-12b: owner, below; machine-turn rule: write time console track, check time L4.2 |
| 0031 item 2 (file per triple, no-follow, regular files) | writer S1.1, reader L4.2 |
| 0031 item 3 (fail closed) | queue track; verified by S1.2; gaps L4.2 |
| 0031 item 4 (residual) | stated below and in T8's consent paragraph (T8P1.9) |

**Guard rule I clause 7: what it cannot stop.** The guard is a pattern
match over the Bash command text. An agent with a shell gets past it by
any form the matcher does not parse: a script file that runs `hex hook`,
an interpreter that spawns it (`python3 -c` with `subprocess`), `eval`
over built text, a variable or alias holding the binary name, a copy or
symlink of the binary under another name, or a raw `curl` to the ingest
route with a secret read through one of C-3121's documented misses. A
client without the `hex-guard` hook, and any tool the guard's matchers do
not see, are not covered either. The rule goes live only when T8P1.2
flips the guard's argv; the `Bash` matcher already exists in
`hex/hex-guard/hook.toml`, so clause 7 needs no new matcher line. This is
`adr_0031` witness route amendment item 4's residual (W-7): `signed`
stays the boundary for one-way answers.

**Probes.** P-11 needs a human to answer a question; a headless run cannot
do it. P-12 splits: the task-notification case runs headless under T5's
live-session rule (`HEX_PROBE_LIVE=1`, the probe driver of
`crates/hex/tests/probes/live/`, C-009 of the T5 plan) as step S1.3
(P-12a); the scheduled wake-up and `/loop` re-entry need an interactive
client (P-12b). Partial evidence, not yet recorded in a file: the loop that
ran this amendment reported in its brief that `UserPromptSubmit` fires on
background-task notification turns whose body holds agent-written text
(this run's own notification turns carried `<task-notification>` and a
`[SYSTEM NOTIFICATION` line). A-W2 stays unverified until S1.3 and P-12b
record it. That report is why the check-time machine-turn rule exists
(L4.2).

**Owner item P-11 (not runnable unattended).** In a scratch git
repository outside this checkout:

1. Write `.claude/settings.local.json` with one command hook on
   `PostToolUse`, matcher `AskUserQuestion`, command
   `cat >> "$HOME/p11-capture.jsonl"; echo >> "$HOME/p11-capture.jsonl"`.
2. Start an interactive `claude` there and prompt: "Call AskUserQuestion
   once with two questions: Q1 'Colour?' with options Red and Blue, Q2
   'Word?' with options Yes and No."
3. Answer Q1 by selecting Blue; answer Q2 by choosing the free-text option
   and typing `typed-p11-check`.
4. Exit, open `p11-capture.jsonl` and record: the JSON path that holds
   `Blue`, the path that holds `typed-p11-check`, every other path
   under `tool_response` that holds question or option text, and where
   `tool_input` lists the offered option labels (the exclusion of a
   selected label needs them).

Pass: `tool_response.answers` maps each question to the selected label or
the typed text (A-W1), and `typed-p11-check` appears nowhere else the
witness reads. Fail: an architect run rewrites `adr_0030` witness route
amendment item 5 before question-tool text counts, and T8 ships the
`post-tool-use-question` entry as `mcp_tool` (T8 § Owner acts, item 6).
Record the payload, with any personal text removed, in a dated research
file under `.agents/research/`.

**Owner item P-12b (not runnable unattended).** Same scratch repository,
a command hook on `UserPromptSubmit` capturing stdin to
`$HOME/p12-capture.jsonl` the same way:

1. Type one prompt yourself (the control).
2. Ask the model to schedule a wake-up prompt one minute out, and wait
   for it to fire.
3. Run `/loop 1m say the time` for one iteration, then stop it.
4. Ask the model to run `sleep 5` in the background and wait for its
   notification.

Record, per case, whether the hook fired and which payload field or text
marks it as not typed by you. Pass: every non-human case either does not
fire or is marked (a field, or a wrapper element in `MACHINE_TURN_TAGS`).
Fail: an unmarked case stays an open forgery route (`adr_0031` witness
route amendment, item 4) until the client marks it; it does not block
the release, and the result goes into the same research file.

**Decisions this run took** (question, evidence, decision):

- Who owns the wrapper list? Evidence: the console track's working tree
  has `MACHINE_TURN_TAGS` and `is_machine_turn` in
  `console/activity/witness.rs`, `pub(super)`, in a private module;
  `queue/answer.rs` already reads that module's `Turn`. Decision: that
  module owns it; S1.2 makes the module and the function `pub(crate)`;
  L4.2 imports it.
- Is there a check-time machine-turn rule at all? Evidence: neither
  amendment states one (`adr_0030` item 7 drops marked prompts at write
  time only); the amendment run's brief asked for it, because a witness
  file written before the write-time filter, or by another writer, would
  still count. Decision: L4.2 adds it. Owner: confirm, or drop L4.2's
  machine-turn half; an architect run records it in `adr_0031` C-3122
  either way.
- Raw witness files in tests? Evidence: the verbatim instruction routes
  every witness test through the hook route, which cannot produce a
  symlink, a FIFO or an unparseable file. Decision: only L4.2's reader
  edge fixtures are raw files; every test of witness text uses the hook
  route.
- Does clause 7 inspect `-c` text, which C-3121's other clauses and
  `adr_0031` witness route amendment item 5 leave as a documented miss?
  Evidence: rule H already denies `queue answer` inside the `-c` text of
  `sh`, `bash`, `zsh`, `dash`, `ksh` and `eval` (`guard/queue.rs`), so the
  matcher reaches that far, and the amendment brief asked for "a shell
  wrapper as far as the guard's matcher reaches". Decision: yes, as rule
  H does; scripts and the forms above stay the residual. This is
  stricter than item 5's text; owner: confirm (W-9), or G1.3 turns the
  `-c` cases into asserted misses.
- Where does P-12's notification case run? Evidence: T5's C-009 already
  runs a headless client under `HEX_PROBE_LIVE=1`, and a background task
  needs no human. Decision: S1.3, an ignored test that records and does
  not gate; a case the headless client cannot produce is recorded
  `untested` and left to P-12b, never counted as a pass.

## User-Experience Scenarios

The records' scenarios are this plan's acceptance rows, by id: `adr_0033`
S-3301 to S-3325 (browser rows in Chromium, Firefox and WebKit as the
record lists), and the `adr_0031` Validation rows. Plus:

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | First use on a clean machine: a session starts, a one-way decision waits, the human answers it in the browser | Pairing happens with no setup action (at most one: the file page's button when its script cannot run); the answer takes the select and Approve clicks only; a restarted daemon and session need no setup action | A private window shows "Private windows cannot pair"; a sandboxed browser leads to `pairing_stalled` and the `pair --manual` hint |
| S-002 | A maintainer runs `bash crates/hex-ui/scripts/gate-e2e.sh` | Builds `hex` and `hex-gate`, runs the gate suite in three engines in the pinned image, stops every process | Port 7741 taken: exit 1 naming the holder |
| S-003 | `hex doctor` on a machine with a paired daemon | One gate row: state, origin, paired, `kid`, pin match, last head; the extension warning when it applies | No console bundle: no row, output unchanged |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| L1 | Covers C-006, C-007, S-3306, S-3324 (verify, trust, pin, audit reader) | `crates/hex/src/gate/envelope.rs`, `crates/hex/src/gate/trust.rs`, `crates/hex/src/gate/verify.rs`, `crates/hex/src/gate/audit.rs`, `crates/hex/tests/gate_verify.rs`, `crates/hex/tests/gate_audit.rs` | 1 | — | review | merged |
| D2 | Covers C-009, S-3317 (control, registry, session client) | `crates/hex-gate/src/control/`, `crates/hex-gate/tests/control.rs` | 1 | — | review | merged |
| D3 | Covers C-010, S-3305b, S-3307 (origin) | `crates/hex-gate/src/origin/`, `crates/hex-gate/tests/origin.rs` | 1 | — | review | merged |
| D4 | Covers C-011 (key, trust, signing, log writer) | `crates/hex-gate/src/sign/`, `crates/hex-gate/src/audit/`, `crates/hex-gate/tests/sign_audit.rs` | 1 | — | hard, review | merged |
| T7P1 | Covers C-012, S-3301, S-3313, S-3315, S-3325 (pairing) | `crates/hex-gate/src/pair/`, `crates/hex-ui/src/gate/pair.rs`, `crates/hex-ui/web/gate/pair.ts`, `crates/hex-ui/assets/gate-pair.js`, `crates/hex-ui/e2e/gate/pairing.gate.ts`, `crates/hex-gate/tests/pairing.rs` | 1 | — | review | merged |
| S1 | Covers C-019 (turn witness; writer dedupe and no-follow, shared wrapper list, fail-closed check verified, P-12a) | `crates/hex/src/console/activity/`, `crates/hex/tests/console_witness.rs`, `crates/hex/tests/witness_live.rs` | 1 | — | | merged |
| M4 | Covers C-020, S-3314 (console decisions, frames, `hex-decision`) | `crates/hex/src/console/inbox/`, `crates/hex/src/console/ws/`, `crates/hex/src/console/http/`, `crates/hex/src/console/views/shell.rs`, `crates/hex/tests/console_relayed.rs`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/assets/hex.js`, `crates/hex-ui/CONTRACTS.md`, `crates/hex/tests/console_decisions.rs` | 1 | — | review | merged |
| D1 | Covers C-008, S-3308, S-3309, S-3316, S-3323 (lifecycle; wiring of the module routers) | `crates/hex-gate/src/daemon/`, `crates/hex-gate/tests/lifecycle.rs`, `crates/hex-gate/src/router.rs`, `crates/hex-gate/src/state.rs`, `crates/hex-gate/tests/wiring.rs` | 2 | D2, D3, D4 | | merged |
| R1 | Covers C-013, S-3310a, S-3310b, S-3318, S-3321, S-3322 (relay) | `crates/hex-gate/src/relay/`, `crates/hex-gate/tests/relay.rs` | 2 | D2, D3, D4, T7P1 | hard, review | merged |
| O1 | Covers C-014, S-3303 (overview, entry) | `crates/hex-gate/src/overview/`, `crates/hex-ui/src/gate/overview.rs`, `crates/hex-ui/web/gate/overview.ts`, `crates/hex-ui/assets/gate-overview.js`, `crates/hex-ui/e2e/gate/overview.gate.ts`, `crates/hex-gate/tests/overview.rs` | 2 | D2, D3, T7P1 | | merged |
| C1 | Covers C-015, S-3304, S-3305a, S-3305c (consent click, confirm view) | `crates/hex-gate/src/consent/`, `crates/hex-ui/src/gate/confirm.rs`, `crates/hex-ui/web/gate/confirm.ts`, `crates/hex-ui/assets/gate-confirm.js`, `crates/hex-ui/e2e/gate/confirm-view.gate.ts`, `crates/hex-gate/tests/consent_click.rs` | 2 | D2, D3, D4, T7P1 | hard, review | merged |
| M2 | Covers C-017, S-3318, S-3322 (session routes, input receipt) | `crates/hex/src/console/gate/routes.rs`, `crates/hex/src/console/gate/input.rs`, `crates/hex/tests/console_gate_input.rs` | 2 | L1, M4 | review | merged |
| L4 | Covers C-022 (queue signed answers, consent kind; witness reader no-follow and machine-turn check; answers re-checked where they release a record) | `crates/hex/src/queue/`, `crates/hex/tests/queue_answer_signed.rs`, `crates/hex/tests/queue_answer_witness.rs`, `crates/hex/tests/queue_answer_trust.rs`, `.agents/adrs/adr_0031_attested_consent.md` | 2 | L1, S1 | review | merged |
| G1 | Covers C-023, C-024, S-003 (guard rule I clauses 1 to 7, doctor row; rule H globs, shells and read cost; whole-decision deadline) | `crates/hex/src/guard/gate.rs`, `crates/hex/src/guard/segments.rs`, `crates/hex/src/guard/mod.rs`, `crates/hex/src/guard/queue.rs`, `crates/hex/src/doctor/gate.rs`, `crates/hex/src/doctor/mod.rs`, `crates/hex/tests/guard_gate.rs`, `crates/hex/tests/doctor_gate.rs`, `crates/hex/tests/guard_rule_h.rs`, `crates/hex/src/guard/bounded.rs`, `crates/hex/tests/guard_deadline.rs`, `.config/nextest.toml` | 2 | L1 | review | merged |
| G2 | Covers C-023 (T5 finding caa8d670: console deny rules by path, not literal text) | `crates/hex/src/guard/console.rs`, `crates/hex/tests/guard_console_paths.rs` | 3 | G1 | review | merged |
| M1 | Covers C-016, S-3302 (registration, `/healthz`) | `crates/hex/src/console/gate/register.rs`, `crates/hex/src/console/gate/health.rs`, `crates/hex/src/console/server.rs`, `crates/hex/tests/console_gate_register.rs` | 3 | L1, D1 | | merged |
| D6 | Covers C-025, S-3319, S-3324 (command surface, `audit verify`) | `crates/hex-gate/src/cli/`, `crates/hex-gate/schemas/`, `crates/hex-gate/tests/cli.rs` | 3 | L1, D1, T7P1 | | merged |
| M3 | Covers C-018, S-3306, S-3311, S-3312 (consent receipt, heads, latch) | `crates/hex/src/console/gate/consent.rs`, `crates/hex/src/console/gate/heads.rs`, `crates/hex/src/console/gate/latch.rs`, `crates/hex/tests/console_gate_consent.rs` | 3 | L1, L4, M2 | hard, review | merged |
| L3 | Covers C-021 (consent verbs) | `crates/hex/src/consent/`, `crates/hex/tests/consent_verbs.rs` | 3 | L1, L4 | | merged |
| X1 | Covers C-027, S-001, S-002 and the cross-process halves of S-3301, S-3302, S-3303, S-3304, S-3309, S-3310a, S-3310b, S-3311, S-3314, S-3315, S-3316, S-3320 (e2e and threat suite) | `crates/hex-ui/e2e/gate/first-use.gate.ts`, `crates/hex-ui/e2e/gate/hostile-page.gate.ts`, `crates/hex-ui/e2e/gate/hostile-content.gate.ts`, `crates/hex-ui/e2e/gate/manual-pairing.gate.ts`, `crates/hex-ui/scripts/gate-e2e.sh`, `crates/hex-gate/tests/threat_other_user.rs`, `crates/hex-gate/tests/threat_injection.rs`, `crates/hex-gate/tests/e2e_sessions.rs`, `.github/workflows/gate-ci.yml` | 4 | R1, O1, C1, M1, M3, S1, L3, G1, D6 | hard, review | merged |
| K1 | Covers C-026 (packaging) | `packaging/hex-gate/metadata.json`, `.github/workflows/release-ocx.yml`, `crates/hex-gate/tests/packaging.rs` | 4 | D6 | | merged |

The contract wave covers C-001 to C-005 and every seam the pipelines
consume; it is the only place that edits a file another track owns.
Each `adr_0033` scenario has one owning pipeline at its boundary (the
Scope cells); X1 repeats the ones that cross processes or need a real
browser against the real daemon.

`adr_0031` Validation rows, by owner: C-3101 and C-3102 → M2 (session
port never `paired`, relay refusals, one effect per `action_id`); C-3103
and C-3104 → M4 and L4 (credential per act, authored "Approve" yields
nothing, `consent` offers `a` and `b`); C-3105 and C-3106 → L1 (unknown
field, wrong type, `kid` mismatch, missing trust) and M3 (relay envelope
on the consent route); C-3107, C-3108, C-3111, C-3112 → M3 (byte flip,
`replay`, `not_open`, hand-written envelope); C-3109 and C-3110 → D4 and
M3 (one entry per act in order, `audit_fork`, `not_logged`, head across a
restart); C-3114 → L3; C-3113 and C-3115 → M4 (frame) with the eval case
deferred to T8, which owns C-3115's text; C-3116 → M4; C-3117 and C-3118 →
C1 (`confirm-view.gate.ts`); C-3119 → C1 (`consent_click.rs`); C-3120 →
L3; C-3121 → G1 (clause 7: G1.3); C-3122 → S1, L4.2 and T6b's reader
(fail closed); the discussion consent
row ("a paired request is accepted and logged; without the cookie, or
with a foreign `Origin`, it is refused") → C1's
`consent_click::paired_request_accepted_and_logged` with S-3305a and
S-3305b.

```mermaid {title="T7 gate pipeline waves" desc="A contract wave comes first, then seven pipelines run in parallel in wave 1 (verify, control, origin, signing, pairing, turn witness, console decisions), with later waves after."}
graph TD
    W0["Contract wave: crate and deps, paths, gate::proto, invocation, test kit, console seams, hex-ui gate scaffolding, page server"]
    subgraph W1["Wave 1 — parallel (7)"]
        L1[L1 verify, trust, pin, audit reader]
        D2[D2 control, registry, session client]
        D3[D3 origin]
        D4[D4 key, signing, log writer]
        T7P1[T7P1 pairing]
        S1[S1 turn witness]
        M4[M4 console decisions]
    end
    subgraph W2["Wave 2 — parallel (7)"]
        D1[D1 lifecycle]
        R1[R1 relay]
        O1[O1 overview, entry]
        C1[C1 consent click, confirm view]
        M2[M2 session routes, input]
        L4[L4 queue signed answers]
        G1[G1 guard rule I, doctor]
    end
    subgraph W3["Wave 3 — parallel (4)"]
        M1[M1 registration, healthz]
        D6[D6 command surface]
        M3[M3 consent receipt, heads, latch]
        L3[L3 consent verbs]
    end
    subgraph W4["Wave 4 — parallel"]
        X1[X1 e2e and threat suite]
        K1[K1 packaging]
    end
    W0 --> L1 & D2 & D3 & D4 & T7P1 & S1 & M4
    D2 --> D1
    D3 --> D1
    D4 --> D1
    D2 --> R1
    D3 --> R1
    D4 --> R1
    T7P1 --> R1
    D2 --> O1
    D3 --> O1
    T7P1 --> O1
    D2 --> C1
    D3 --> C1
    D4 --> C1
    T7P1 --> C1
    L1 --> M2
    M4 --> M2
    L1 --> L4
    S1 --> L4
    L1 --> G1
    L1 --> M1
    D1 --> M1
    L1 --> D6
    D1 --> D6
    T7P1 --> D6
    L1 --> M3
    L4 --> M3
    M2 --> M3
    L1 --> L3
    L4 --> L3
    R1 --> X1
    O1 --> X1
    C1 --> X1
    M1 --> X1
    M3 --> X1
    S1 --> X1
    L3 --> X1
    G1 --> X1
    D6 --> X1
    D6 --> K1
```

**Critical path:** D4 → D1 → D6 → X1, as long as L1 → L4 → M3 → X1 and
L1 → M2 → M3 → X1 (after the contract wave).

**Shippable after wave:** 4 — source builds of `hex-gate` and the consent
flow pass the full scenario and threat suite on Linux and the lifecycle
tests on the three CI platforms, while no skill starts `hex mcp`, so
nothing a user runs has changed; T8 releases it.

**Parallelization justification:** waves 1 and 2 run seven pipelines each.
The lifecycle (D1) moved to wave 2 because its start order binds the
origin, opens the control listener and loads the key, so it needs D2, D3
and D4; registration against a real daemon (M1) and the command surface
(D6) follow it in wave 3, beside the consent receipt and verbs that need
L4's `answer.json` fields. Wave 4's suite needs everything.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits the crate, the shared
> types in full, the stubs and the test kit. Inside each pipeline the first
> step writes its tests from the contracts and the record's scenario rows
> (Specify), later steps implement; a step titled "tests and
> implementation" is small enough for one session and still writes its
> failing tests first. **Step feedback:** `cargo nextest run -p <crate>
> --test <the step's test file> --locked`; a step that touches
> `crates/hex-ui` also runs `npm run check` there and the step's
> `*.spec.ts` or `*.gate.ts`; a step that edits a T2 family runs `task
> rust:parity:verb VERB=<verb>`. Browser tests run debug builds only,
> because `HEX_GATE_OPENER`, `HEX_GATE_INVOCATION`, shortened timers and
> the version override exist only under `debug_assertions`. Steps follow
> the installed `rust-quality`, `rust-cargo`, `code-docs`,
> `typescript-quality`, `css-theming`, `ux-quality`, `shell-quality` rules
> and the `ux-cli` and `ux-agent-interfaces` skills, with the exceptions
> `adr_0033` § Architectural deviations records. Comments cite no plan or
> step ids.

### Contract wave

The first item records, in the Execution Log, T7a's result decisions, T5's
and T6b's integration commits, and any `adr_0033` amendment that changes a
contract below.

- [x] **CW.1 Crate and dependencies:** `crates/hex-gate/Cargo.toml` per
  C-001; `main.rs` calling `hex_gate::cli::run`; `cli/mod.rs` as a stub
  that parses `serve [--detached]`, `start` and `stop` and calls
  `daemon::serve`, `daemon::start`, `daemon::stop` (D6 replaces the stub
  with the full surface); `lib.rs` declaring every module; `state.rs`
  (`GateState` with handles to registry, pairings, signer, audit, config,
  hosts, each behind a trait the kit can fake) and `router.rs` (host
  dispatch: gate host, session hosts, `localhost` and `allowed_host`, each
  module contributing a `Router` from a stub that answers 501); one stub
  `mod.rs` per module directory declaring the `pub(crate)` signatures the
  pipelines fill, `control::SessionClient` among them (the daemon's one
  HTTP client to `/gate/v1`, used by O1, C1, R1). Root
  `[workspace.dependencies]`, `deny.toml`, `Cargo.lock`.
  - Files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex-gate/Cargo.toml`, `crates/hex-gate/src/main.rs`, `crates/hex-gate/src/lib.rs`, `crates/hex-gate/src/state.rs`, `crates/hex-gate/src/router.rs`, `crates/hex-gate/src/daemon/mod.rs`, `crates/hex-gate/src/control/mod.rs`, `crates/hex-gate/src/origin/mod.rs`, `crates/hex-gate/src/relay/mod.rs`, `crates/hex-gate/src/pair/mod.rs`, `crates/hex-gate/src/sign/mod.rs`, `crates/hex-gate/src/audit/mod.rs`, `crates/hex-gate/src/consent/mod.rs`, `crates/hex-gate/src/overview/mod.rs`, `crates/hex-gate/src/cli/mod.rs`
  - Covers: C-001
- [x] **CW.2a Paths:** `paths.rs` in full (C-002) with unit tests,
  `paths::foreign_owner_symlink_or_repo_base_refused` among them (S-3323's
  library half), reusing T6b's `rundir` and T5's `runfiles` where their
  contract matches (the step names which); `lib.rs` and
  `crates/hex/Cargo.toml`.
  - Files: `crates/hex/Cargo.toml`, `crates/hex/src/lib.rs`, `crates/hex/src/paths.rs`
  - Covers: C-002, S-3323
- [x] **CW.2b Shared types:** `gate/mod.rs` and `gate/proto.rs` complete
  (C-003) with the duplicate-key-refusing reader and round-trip unit tests.
  - Files: `crates/hex/src/gate/mod.rs`, `crates/hex/src/gate/proto.rs`
  - Covers: C-003
- [x] **CW.2c Invocation and stubs:** `gate/invocation.rs` complete
  (C-004); `gate/envelope.rs`, `trust.rs`, `verify.rs`, `audit.rs`
  declaring the signatures L1 fills, each returning the not-implemented
  error; `consent/mod.rs` with `verify` and `log` registered in `cli.rs`
  returning `Error: hex consent is not implemented yet` (exit 2).
  - Files: `crates/hex/src/cli.rs`, `crates/hex/src/gate/invocation.rs`, `crates/hex/src/gate/envelope.rs`, `crates/hex/src/gate/trust.rs`, `crates/hex/src/gate/verify.rs`, `crates/hex/src/gate/audit.rs`, `crates/hex/src/consent/mod.rs`
  - Covers: C-004
- [x] **CW.3 Console seams:** `console/gate/mod.rs` with `router(Arc<ConsoleState>)`
  (stub routes answering 503 as T5 did), `health::snapshot()` (stub
  `gate.state: disabled`), `register::spawn(&ConsoleState)` (no-op stub),
  and stub `routes.rs`, `input.rs`, `consent.rs`, `heads.rs`, `latch.rs`,
  `register.rs`, `health.rs`; no witness stub (corrected 2026-12-05: the
  writer exists in T5's `console/activity/witness.rs`, which S1 owns); T5's router
  mounts `console::gate::router` for `/gate/v1/*`; T5's `/healthz` embeds
  `gate`; `server::run` calls `register::spawn` after `initialize`; the
  credential enum gains `signed` (frames and schemas follow; `adr_0030`
  amendment rows). T5's console tests stay green. Added 2026-12-06 (T5
  review finding db7b0c4f): `server.rs` `write_plain` creates the
  registration, which holds the hook secret, with mode 0600 on Unix where
  the filesystem keeps no modes, test first.
  - Files: `crates/hex/src/console/gate/mod.rs`, `crates/hex/src/console/gate/routes.rs`, `crates/hex/src/console/gate/input.rs`, `crates/hex/src/console/gate/consent.rs`, `crates/hex/src/console/gate/heads.rs`, `crates/hex/src/console/gate/latch.rs`, `crates/hex/src/console/gate/register.rs`, `crates/hex/src/console/gate/health.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/src/console/model.rs`, `crates/hex/src/console/proto.rs`, `crates/hex/src/console/http/`, `crates/hex/src/console/server.rs`, `crates/hex/schemas/`
  - Covers: C-003, C-016, C-017
- [x] **CW.4a Forger and environment:** `crates/hex-testkit/src/gate/`
  `GateEnv` and `Forger` per C-005 with unit tests; the probe vectors
  copied to `crates/hex-gate/tests/fixtures/webcrypto-p256-vectors.json`;
  `crates/hex-gate/tests/deps.rs` proving C-001 from `cargo metadata` and
  `cargo tree`: no crate depends on `hex-gate`, the four advisory pins,
  `webbrowser` without `hardened`, no signing path in `hex`'s normal
  dependency tree, no `target-cpu=native` in any profile or
  `.cargo/config.toml`.
  - Files: `crates/hex-testkit/Cargo.toml`, `crates/hex-testkit/src/lib.rs`, `crates/hex-testkit/src/gate/mod.rs`, `crates/hex-testkit/src/gate/env.rs`, `crates/hex-testkit/src/gate/forger.rs`, `crates/hex-gate/tests/fixtures/webcrypto-p256-vectors.json`, `crates/hex-gate/tests/deps.rs`
  - Covers: C-001, C-005
- [x] **CW.4b Fakes and contract tests:** `FakeSession`, `FakeDaemon` and
  in-memory `GateState` fakes (registry with scripted summaries, pairing
  store, socket set that records close codes) in the kit;
  `crates/hex-gate/tests/contract.rs` (every module router answers 501 on
  its routes, host dispatch, `serve` and `start` reach the daemon stubs)
  and `crates/hex/tests/gate_contract.rs` (proto round trips, duplicate-key
  refusal, the invocation literal scan, `consent` verbs registered).
  - Files: `crates/hex-testkit/src/gate/fakes.rs`, `crates/hex-gate/tests/contract.rs`, `crates/hex/tests/gate_contract.rs`
  - Covers: C-005
- [x] **CW.5 hex-ui gate scaffolding and page server:** `src/gate/mod.rs`
  declaring `pair`, `overview` and `confirm` and re-exporting their page
  builders, with `src/gate/pair.rs`, `overview.rs`, `confirm.rs` as stubs
  (`pair_file_page`, `pair_page`, `lost_key_page`, `unauthorised_page`,
  `overview_page`, `confirm_page`); `web/gate/pair.ts`, `overview.ts`,
  `confirm.ts` as empty entries; the build script bundles each
  `web/gate/*.ts` to `assets/gate-<name>.js`; `crates/hex-gate/examples/pages.rs`,
  a debug-only server of `router::build` over the kit's `GateState` fakes
  on a given port, both loopback families, so each page pipeline's browser
  spec runs before the daemon lifecycle exists;
  `e2e/gate/playwright.config.ts` (projects `chromium`, `firefox`,
  `webkit`; `testMatch: "*.gate.ts"`; `workers: 1`; base URL
  `http://hex-gate.localhost:7741`) and `e2e/gate/fixtures.ts`: start the
  page server or the debug-built `hex-gate` and `hex mcp` with a temporary
  environment; an opener stub handing the pairing file to the page; an
  input ledger that records every Playwright input method (`click`,
  `dblclick`, `tap`, `press`, `type`, `fill`, `check`, `uncheck`,
  `selectOption`, `setInputFiles`, `dispatchEvent`, `keyboard.*`,
  `mouse.*`) and every process the fixture spawns.
  - Files: `crates/hex-ui/src/lib.rs`, `crates/hex-ui/src/gate/mod.rs`, `crates/hex-ui/src/gate/pair.rs`, `crates/hex-ui/src/gate/overview.rs`, `crates/hex-ui/src/gate/confirm.rs`, `crates/hex-ui/web/gate/pair.ts`, `crates/hex-ui/web/gate/overview.ts`, `crates/hex-ui/web/gate/confirm.ts`, `crates/hex-ui/package.json`, `crates/hex-gate/examples/pages.rs`, `crates/hex-ui/e2e/gate/playwright.config.ts`, `crates/hex-ui/e2e/gate/fixtures.ts`
  - Covers: C-027

Check: `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`task rust:shear`, `task rust:suppressions`, `task rust:deny`, the
contract and dependency tests, T5's console tests, `task rust:parity`,
`npm run check` in `crates/hex-ui`.

### Pipeline steps

- [ ] **Step L1.1:** tests `gate_verify.rs` and `gate_audit.rs` from C-006,
  C-007 and the Security tests rows of L1: one forged fixture per slug,
  `verify::binding_mismatch_per_field`, `verify::expired_live_refused`,
  `verify::relay_type_on_consent_route_refused`,
  `verify::swapped_pub_under_pinned_kid_refused`,
  `verify::pin_missing_trust_present_refused_trust_missing`,
  `verify::both_missing_fails_closed`, the other pin cases, `live` against
  `stored`, duplicate keys in wrapper and body, a revoked key, an unknown
  `payloadType`, the latch on `kid` and on `seq`, chain walks across a
  rotation, a rewritten line, a truncated tail.
  - Files: `crates/hex/tests/gate_verify.rs`, `crates/hex/tests/gate_audit.rs`
  - Covers: C-006, C-007
- [ ] **Step L1.2:** implement `envelope.rs`, `trust.rs`, `verify.rs`,
  `audit.rs` until the tests pass; release-build timing of `verify` p95
  recorded in the Execution Log (target well under `adr_0031`'s 50 ms
  `consent verify`).
  - Files: `crates/hex/src/gate/envelope.rs`, `crates/hex/src/gate/trust.rs`, `crates/hex/src/gate/verify.rs`, `crates/hex/src/gate/audit.rs`
  - Covers: C-006, C-007, S-3306, S-3324
- [ ] **Step D2.1:** tests `control.rs` per C-009: `hello` signed through
  the kit's signer, token compared in constant time, `Origin` and `Host`
  refusals, register rules (first wins, 409 and `refused`, port range,
  150 s expiry with a debug-shortened clock, `unbound` 409), the identity
  challenge before any secret, `control::fake_registrant_refused`,
  `control::fake_responder_gets_no_secret` (S-3317), summary polling,
  `SessionClient` bearer and port binding against a `FakeSession`.
  - Files: `crates/hex-gate/tests/control.rs`
  - Covers: C-009
- [ ] **Step D2.2:** implement `control/` until the tests pass.
  - Files: `crates/hex-gate/src/control/`
  - Covers: C-009, S-3317
- [ ] **Step D3.1:** tests `origin.rs` per C-010 and its Security rows:
  exact `Host` per host form, `origin::dns_rebinding_host_refused`,
  `origin::cross_site_state_change_refused`, the `POST /pair` exception (admitted only with `Origin: null`, `cross-site` or `none`, and `navigate`; `origin::pair_null_origin_without_navigate_refused` for a missing or other `Sec-Fetch-Mode`; `origin::session_origin_no_cors_pair_refused` for a session host's `no-cors` row in each engine's header form, Chromium's session `Origin` and `same-site`, Firefox's and WebKit's `null`, and WebKit's `cross-site` on the Safari `localhost` branch), `origin::sibling_session_upgrade_refused` (a WebSocket upgrade from a sibling session host, with `Sec-Fetch-Site` `same-site` and absent),
  the duplicate-cookie rule, every response header and the CSP per host,
  bind outcomes (`port_in_use` by either family, each family squatted
  alone; the IPv4-only fallback in a container with IPv6 off, as the
  probe ran it, skipped with a note when docker is absent, S-3307), the
  self-probe draining on a foreign answer, the C-3345 limits.
  - Files: `crates/hex-gate/tests/origin.rs`
  - Covers: C-010
- [ ] **Step D3.2:** implement `origin/` until the tests pass.
  - Files: `crates/hex-gate/src/origin/`
  - Covers: C-010, S-3305b, S-3307
- [ ] **Step D3.3:** the gate host serves `hex_ui::Assets` on
  `/assets/{*path}` with the C-3314 headers (added 2026-12-06: the route
  is still the wave's 501, so no gate page loads its script outside a
  test patch). Tests first in `origin.rs`: a hashed asset URL answers
  200 with its content type, `nosniff` and the immutable cache header;
  an unknown path 404; a session host never serves it.
  - Files: `crates/hex-gate/src/origin/`, `crates/hex-gate/tests/origin.rs`
  - Covers: C-010
- [ ] **Step D4.1:** tests `sign_audit.rs` per C-011 with the kit's
  verifier: genesis writes key, trust and pin; `kid` derivation; `key:
  missing`; `sign_audit::pin_without_trust_never_adopts_genesis`; reset
  record and old seed deleted; only the four types signable; append
  order, fsync per line (by a debug hook counting syncs), rotation at a
  debug-shortened size, head at drain,
  `sign_audit::truncated_log_exits_audit_rewind`. The round trip through
  L1's real `gate::verify` and `audit::check_links` is D6.1's.
  - Files: `crates/hex-gate/tests/sign_audit.rs`
  - Covers: C-011
- [ ] **Step D4.2:** implement `sign/` and `audit/` until the tests pass;
  p95 of sign plus append recorded (target ≤ 20 ms on Linux).
  - Files: `crates/hex-gate/src/sign/`, `crates/hex-gate/src/audit/`
  - Covers: C-011
- [ ] **Step T7P1.1:** tests `pairing.rs` per C-012 against the kit's
  `GateState` fakes: the trigger from a scripted open `one_way` summary
  and the 24-hour offer rule, the platform rule (display, WSL,
  `SSH_CONNECTION`), the file page's mode and content (the
  `HEX_GATE_OPENER` stub receives a path only), single-use code, finish
  token, cookie attributes, rate limit and lockout, stall report, manual
  pairing with a pseudo-terminal answering `y` and `N` (S-3315), the 33rd
  pairing refused, expiry, unpair closing the fake socket set with 4103,
  device proof verified against every probe vector and refused on a
  flipped byte, `pairing::code_challenge_single_use`, repair at most once
  per 5 minutes, renew with a proof.
  - Files: `crates/hex-gate/tests/pairing.rs`
  - Covers: C-012
- [ ] **Step T7P1.2:** implement `pair/` (routes, stores, device proof,
  manual terminal, unpair) until the tests pass.
  - Files: `crates/hex-gate/src/pair/`
  - Covers: C-012, S-3313, S-3315
- [ ] **Step T7P1.3:** the pairing pages and `web/gate/pair.ts` (key
  creation, IndexedDB, best-effort `persist()`, the private-window
  message, the lost-key state), `assets/gate-pair.js`, and
  `pairing.gate.ts` against the page server in three engines: automatic
  pairing from the file page, the cookie, the lost-key repair with one
  click (S-3325), a private context refused with its message, and pairing that completes with `persist()` stubbed to resolve `false` and to never settle (C-3317 step 4).
  - Files: `crates/hex-ui/src/gate/pair.rs`, `crates/hex-ui/web/gate/pair.ts`, `crates/hex-ui/assets/gate-pair.js`, `crates/hex-ui/e2e/gate/pairing.gate.ts`
  - Covers: C-012, S-3301, S-3325
- [ ] **Step T7P1.4:** pairing hardening (added 2026-12-06, security fix round 1, finding nox A4, nox B4, reviewer F5, F13).
  Tests first, each seen failing: an unpair whose `pairings.json` write
  fails reports the failure and the pairing stays live in memory and on
  disk (write first, swap after); a failed `/pair/finish` leaves an
  already-paired browser's IndexedDB device key and cookie working (the
  new key is stored only after finish accepts it); 31 bad auto-form
  POSTs, then a valid auto pairing still succeeds (look the code up
  first; only the manual code's failures count toward the lock); the
  terminal prompt strips bidi, zero-width and the C-0 and C-1 controls
  from the user agent.
  - Files: `crates/hex-gate/src/pair/`, `crates/hex-gate/tests/pairing.rs`, `crates/hex-ui/web/gate/pair.ts`, `crates/hex-ui/assets/gate-pair.js`, `crates/hex-ui/e2e/gate/pairing.gate.ts`
  - Covers: C-012
- [ ] **Step S1.1:** tests and implementation of the witness writer per
  C-019 (as amended), in T5's `console/activity/witness.rs`, fed by the
  ingest's `keep_witness`. Tests first, in `console_witness.rs`, every
  one posting `UserPromptSubmit` and question-tool `PostToolUse`
  payloads to `POST /hook/v1/ingest` with the hook secret in
  `X-Hex-Hook`, or running `hex hook <event>` with the payload on stdin;
  none calls `hex_hook_ingest`: file shape, cap, 0600, the 7-day sweep
  with an injected clock; `console_witness::repeat_of_a_turn_writes_nothing`
  (same `session_id`, `kind`, `id` twice in either arrival order: one
  file, the first `at`), an empty `id` written each time;
  `console_witness::symlinked_witness_dir_refused` (`console/witness/` a
  symlink: nothing written through it) and a symlink or directory at the
  target name never followed; round trips through T6b's reader (a
  witnessed quote accepted; an absent quote refused `not_witnessed`; a
  quote witnessed before the record's creation refused). Then the
  writer: one file per triple created exclusively (for example a name
  derived from the triple; `AlreadyExists` writes nothing), the
  directory checked with `symlink_metadata` and the file opened no-follow
  in `witness.rs` itself (T5's `runfiles` helpers follow symlinks and are
  not S1's files).
  - Files: `crates/hex/src/console/activity/`, `crates/hex/tests/console_witness.rs`
  - Covers: C-019
- [ ] **Step S1.2:** verify the queue track's fail-closed check and expose
  the wrapper list. Read `queue/answer.rs::witness` and
  `crates/hex/tests/queue_answer.rs`; name in the step's commit body the
  tests that prove it (expected:
  `without_a_witness_file_for_the_goal_session_a_one_way_answer_is_refused`,
  `without_a_witness_directory_a_one_way_answer_is_refused`,
  `a_goal_session_without_a_session_id_refuses_a_one_way_answer`), and
  confirm `without_a_witness_file_for_the_goal_session_the_check_is_skipped`
  no longer exists. Test first:
  `console_witness::without_a_witness_a_one_way_answer_is_refused` (a
  running console, no hook post, `hex queue answer --typed` on a
  `one_way` record exits 1 `not_witnessed`). Any part of the
  amendment's fail-closed list the check misses (no file, no
  `session_id`, unparseable `created`) is listed for L4.2, never edited
  here. Then make `is_machine_turn` in `console/activity/witness.rs`
  `pub(crate)`, and the `witness` module in `console/activity/mod.rs`
  `pub(crate)`, with a one-line doc that it is the single wrapper list
  for writer and checker.
  - Files: `crates/hex/src/console/activity/mod.rs`, `crates/hex/src/console/activity/witness.rs`, `crates/hex/tests/console_witness.rs`
  - Covers: C-019
- [ ] **Step S1.3:** probe P-12a, an ignored test
  `witness_live::notification_turn_payload_recorded` run once with
  `HEX_PROBE_LIVE=1` (T5's live-session rule and driver, included by
  `#[path]` from `crates/hex/tests/probes/live/`). A throwaway project
  carries a capture command hook on `UserPromptSubmit`; a headless
  stream-json session gets turn 1 "run `sleep 3` in the background and
  end your turn", waits for the notification turn, then a typed turn 2
  as the control. The test records, per turn, whether the hook fired,
  its payload keys, whether its `prompt` holds a wrapper element, and
  whether a console of the session wrote a witness file for it (the
  observable result; `is_machine_turn` is crate-private); it asserts only
  that the control fired. The result goes to the Execution Log and feeds
  the owner's P-12b; a notification turn that fired and got a witness
  file is a finding for the console track's list, and a case the
  headless client cannot produce is `untested`. The driver under
  `crates/hex/tests/probes/live/` is included read-only; T10P1 may edit
  that directory, so S1.3 rebases onto it if it merged first.
  - Files: `crates/hex/tests/witness_live.rs`
  - Covers: C-019
- [ ] **Step M4.1:** tests `console_decisions.rs` per C-020: each C-3103
  row (comment, authored button labelled "Approve", two-way and one-way
  answers by `link` and `paired`), `threat_injection` precursor
  `authored_approve_button_yields_nothing`, the C-3113 frame bytes from a
  hand-built inbox item whose `answer.json` carries `credential: signed`,
  `signature {payload_type, kid, record_id, envelope_sha256}` and `origin
  {surface: gate, server_id, epoch}` (no verifier needed for the frame),
  `console_decisions::fallback_card_lines` for each C-3116 cause; then
  wire `decision.answer` to `queue::answer` in `console/ws/` (T6b's
  `answer` already refuses `paired` on `one_way` and turns `link` into a
  proposal; M4 passes the credential through) and the frame in
  `console/inbox/`.
  - Files: `crates/hex/tests/console_decisions.rs`, `crates/hex/src/console/inbox/`, `crates/hex/src/console/ws/`
  - Covers: C-020, S-3314
- [ ] **Step M4.2:** `hex-decision`: a `one_way` decision renders the gate
  link `/confirm/<sid>/<id>` (on a `data-hex-gate` page, the same path on
  the gate host) and never an approve control; the three fallback lines;
  contract, gallery state, spec and rebuilt `assets/hex.js`,
  `CONTRACTS.md` regenerated.
  - Files: `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/assets/hex.js`, `crates/hex-ui/CONTRACTS.md`
  - Covers: C-020
- [ ] **Step D1.1:** tests `lifecycle.rs` through the binary: start order
  and `gate.json`, a second `serve` exits 1 `conflict`, a state directory
  that is a symlink, another uid's or inside a repository exits 3
  `state_unusable` naming the path (S-3323), the skew table with two
  builds faked by a debug-only version override (S-3308), SIGKILL then
  respawn by `start` (S-3309's daemon half), idle drain at a
  debug-shortened timer (S-3316), SIGTERM drains and re-raises, the
  lock-identity tick, log rotation with a secret-pattern scan; Windows and
  macOS legs compile and run in `rust-ci.yml`'s matrix (`cfg`-gated where
  the platform differs).
  - Files: `crates/hex-gate/tests/lifecycle.rs`
  - Covers: C-008
- [ ] **Step D1.2:** implement `daemon/` until the tests pass on Linux and
  the CI matrix.
  - Files: `crates/hex-gate/src/daemon/`
  - Covers: C-008, S-3308, S-3309, S-3316, S-3323
- [ ] **Step D1.3:** wire the daemon (added 2026-12-06: D1 and T7P1
  left the module routers unmounted on the real `GateState`). After R1,
  O1 and C1 merge: one `GateState` whose `pairings` is the same `Arc` the
  mounted `Pairing::router()` uses; every gate-host and session-host
  router wrapped in `origin::checked`; the pairing offer at start (C-3304
  step 9) and the `Pairing::on_summaries`, `maintain`, `stalled`,
  `stall_hint` and manual-offer loops on the daemon's tick; the 60 s
  self-probe loop on `origin::PROBE_INTERVAL`; the `status` route filled
  from pairings, trust and audit. Tests first in `wiring.rs` through the
  binary: a started daemon serves `/pair` behind the origin checks, a
  scripted open `one_way` summary from a registered fake session offers
  pairing once, `status` names the pairing count and `kid`. `daemon::start`
  and `daemon::stop` return their outcome instead of printing it (D6.3
  prints it).
  - Files: `crates/hex-gate/src/daemon/`, `crates/hex-gate/src/router.rs`, `crates/hex-gate/src/state.rs`, `crates/hex-gate/tests/wiring.rs`
  - Covers: C-008, C-012
- [ ] **Step D1.4:** `gate.json` `paired` follows the pairings (added
  2026-12-06, from D1.3: it is written once at start, so a console's
  `/healthz` reports `not_paired` after the first pairing until the daemon
  restarts; adr_0033 says `paired` is true when a live pairing exists).
  Test first in `wiring.rs`, seen failing: after a pairing completes,
  `gate.json` says `paired: true` within one upkeep pass; after `unpair
  --all`, `false`. Then rewrite `gate.json` durably when the pairing set
  changes.
  - Files: `crates/hex-gate/src/daemon/`, `crates/hex-gate/tests/wiring.rs`
  - Covers: C-008, C-012
- [ ] **Step D1.5:** after `key reset`, `gate.json` names the new `kid`
  (added 2026-12-06, X1 bug 2: it keeps the pre-reset kid, so a session
  started afterwards refuses the daemon's `hello` and cannot register).
  Test first in `wiring.rs`, seen failing: after a reset, `gate.json`'s
  `kid` equals the served `hello`'s kid. Then rewrite `gate.json` through
  the durable writer in the reset path.
  - Files: `crates/hex-gate/src/daemon/`, `crates/hex-gate/tests/wiring.rs`
  - Covers: C-008, C-011
- [ ] **Step D2.3:** the session client's seams for the relay (added
  2026-12-06, from R1.1). Tests first in `control.rs` against a
  `FakeSession`: `epoch()` and `server_id()` read back the registration;
  a raw GET with chosen headers and a deadline returns status, headers
  and body, runs the identity challenge first, and times out at its
  deadline; a socket open on `/gate/v1/c/ws/v1` runs the challenge, then
  sends Host and Origin `127.0.0.1:<port>`, the bearer and subprotocol
  `hex.console.v1`; the table answers `session_id(server_id)` and
  `Incompatible` for a registered `api.gate` other than 1.
  - Files: `crates/hex-gate/src/control/`, `crates/hex-gate/tests/control.rs`
  - Covers: C-009
- [ ] **Step D2.4:** the control routes the command line drives (added
  2026-12-06, from D6.2: `/control/v1/pair`, `pair/confirm`, `unpair` and
  `key/reset` answer 501 or are absent, and `status` leaves `trust_seq`,
  `pin_kid`, `audit` and `pairings` empty). Tests first in `control.rs`:
  `pair` with `mode: auto` answers `{opened, code, urls}` and with `mode:
  manual` the code and URLs only; `GET /control/v1/pair/pending?code=`
  holds up to 25 s and answers the browser's submission (user agent cut
  to 60 characters, origin) or 204; `pair/confirm {code, accept}`
  completes or refuses it; `unpair` answers `{removed}`; `key/reset
  {confirm: <old kid>}` refuses a wrong kid; `status` fills all four
  from the state. Each route takes the control token like the existing
  ones. The `pending` route is not in the record's control table: an
  amendment request for the owner.
  - Files: `crates/hex-gate/src/control/`, `crates/hex-gate/tests/control.rs`
  - Covers: C-009, C-012, C-025
- [ ] **Step D2.5:** session client and registration identity (added 2026-12-06, security fix round 1, finding nox A3, reviewer F7, F10).
  Tests first, seen failing: the identity challenge and the bearer
  request travel on one connection (a stand-in that answers the
  challenge on one connection and records a second connection sees no
  bearer); registration refuses a `server_id` outside the DNS-label
  charset and one that equals a registered id when both are upper-cased,
  so two ids differing in case cannot both register.
  - Files: `crates/hex-gate/src/control/`, `crates/hex-gate/tests/control.rs`
  - Covers: C-009
- [ ] **Step R1.1:** tests `relay.rs` per C-013 against a `FakeSession`:
  every C-3089 path case and allowlist miss (S-3321), request and response
  header filters, `Location` rewriting and 502, content types, each
  failure class, socket frames verbatim, input frames becoming signed
  POSTs with a `relay` entry before and `delivered` after,
  `relay::input_envelope_resent_applies_once` (S-3322), close codes 4101
  to 4104 (4103 on a real unpair through T7P1), read-only `policy`
  (S-3318), clean exit and kill of the session (S-3310a, S-3310b).
  - Files: `crates/hex-gate/tests/relay.rs`
  - Covers: C-013
- [ ] **Step R1.2:** implement `relay/` until the tests pass; relay p95
  overhead recorded (target ≤ 5 ms).
  - Files: `crates/hex-gate/src/relay/`
  - Covers: C-013, S-3310a, S-3310b, S-3318, S-3321, S-3322
- [ ] **Step R1.3:** the relay finds a session whatever the case of its
  host label (added 2026-12-06, X1 bug 1: a browser sends the host
  lower-cased, the table is keyed by the upper-case ULID `server_id`, so
  no relayed request reaches a real session). Test first in `relay.rs`,
  seen failing: a request on `s-<lower-case id>` reaches the session
  registered as the upper-case id, and a label that is not a ULID is 404.
  Then normalise the label to the canonical upper-case id at the relay's
  lookup.
  - Files: `crates/hex-gate/src/relay/`, `crates/hex-gate/tests/relay.rs`
  - Covers: C-013
- [ ] **Step R1.4:** relayed input is rate limited (added 2026-12-06, security fix round 1, finding reviewer F6).
  Test first, seen failing: 1,000 input frames in one second on one
  socket close it with a policy code and write at most the bucket's
  audit lines; a frame within the bucket still signs. A per-grant token
  bucket, 10 frames a second, burst 20.
  - Files: `crates/hex-gate/src/relay/`, `crates/hex-gate/tests/relay.rs`
  - Covers: C-013
- [ ] **Step O1.1:** tests `overview.rs` per C-014: two registered
  `FakeSession`s with one open decision each listed with titles boxed as
  agent text (S-3303), `/open` running the `enter` proof,
  `overview::ticket_single_use` and its 30 s expiry, `hex_gs` attributes
  and its death on unpair, the overview stream, the `localhost` host
  linking to 0030's session URLs.
  - Files: `crates/hex-gate/tests/overview.rs`
  - Covers: C-014
- [ ] **Step O1.2:** implement `overview/`, its page and
  `web/gate/overview.ts`, `assets/gate-overview.js`, and
  `overview.gate.ts` against the page server in three engines.
  - Files: `crates/hex-gate/src/overview/`, `crates/hex-ui/src/gate/overview.rs`, `crates/hex-ui/web/gate/overview.ts`, `crates/hex-ui/assets/gate-overview.js`, `crates/hex-ui/e2e/gate/overview.gate.ts`
  - Covers: C-014, S-3303
- [ ] **Step C1.1:** tests `consent_click.rs` per C-015: the four checks in
  order, each refusal with its `refused` entry (S-3305a, S-3305c),
  `consent_click::paired_request_accepted_and_logged` (the `adr_0031`
  discussion row), `consent_click::display_nonce_single_use`,
  `consent_click::click_before_arm_refused`, an option not in the record,
  a `consent` record offering only `a` and `b`, a changed subject `stale`,
  a terminal record `not_open`, delivery `applied`, `refused`,
  `unavailable` each logged `delivered`, the body built only from bytes
  fetched through `SessionClient`.
  - Files: `crates/hex-gate/tests/consent_click.rs`
  - Covers: C-015
- [ ] **Step C1.2:** `confirm-view.gate.ts` in three engines against the
  page server, written before the page: refusal of over-bound and bidi
  text, spine facts first, the agent-text box, Deny first and nothing
  focused, arming and its restarts, a scripted `click()`, a click without
  post-arm movement, an injected DOM node and a bfcache restore not
  counting, single activation.
  - Files: `crates/hex-ui/e2e/gate/confirm-view.gate.ts`
  - Covers: C-015
- [ ] **Step C1.3:** implement `consent/`, the confirm page,
  `web/gate/confirm.ts` and `assets/gate-confirm.js` until C1.1 and C1.2
  pass; Approve to `applied` p95 recorded (target ≤ 300 ms after the
  arm).
  - Files: `crates/hex-gate/src/consent/`, `crates/hex-ui/src/gate/confirm.rs`, `crates/hex-ui/web/gate/confirm.ts`, `crates/hex-ui/assets/gate-confirm.js`
  - Covers: C-015, S-3304, S-3305a, S-3305c
- [ ] **Step C1.4:** the confirm text refuses invisible characters (added 2026-12-06, security fix round 1, finding reviewer F8).
  Test first, seen failing: Tag characters U+E0000 to U+E007F, variation
  selectors, U+2028, U+2029 and the fillers U+115F, U+3164, U+FFA0 in a
  subject are refused `unshowable` like bidi controls.
  - Files: `crates/hex-gate/src/consent/`, `crates/hex-gate/tests/consent_click.rs`
  - Covers: C-015
- [ ] **Step M4.3:** a relayed console surface for the session routes
  (added 2026-12-06, from M2.2: T5's view, file and socket handlers are
  private to `console/http` and `console/ws`, so `c/<path>` and `c/ws/v1`
  cannot reach them). `http::relayed(state) -> Router` (crate-visible)
  serves the same views, files and assets as the loopback router with no
  cookie and no link check (the caller checked the bearer), the shell
  rendered with `data-hex-gate="1"` and `data-hex-credential="paired"`,
  and `ws/v1` upgraded in a relayed mode where every input frame is acked
  `policy` and reads pass. Tests first in `console_relayed.rs`: a view
  through `relayed` carries both attributes and sets no cookie; the
  loopback router's shell is unchanged (`link`); a file and an image
  resolve with the same traversal refusals; an input frame on a relayed
  socket is acked `policy` and a read is answered; the loopback socket's
  input is unchanged.
  - Files: `crates/hex/src/console/http/`, `crates/hex/src/console/views/shell.rs`, `crates/hex/src/console/ws/`, `crates/hex/tests/console_relayed.rs`
  - Covers: C-017, C-020
- [ ] **Step M2.1:** tests `console_gate_input.rs` per C-017: identity
  proof bytes and port binding, bearer per session, summary bound and
  truncation, subject bytes exact, `c/<path>` and `c/ws/v1` delegating to
  T5's handlers with input acked `policy`, `--read-only` `policy`, input
  receipt order with every refusal slug, `input::nonce_within_125s_refused`
  across a reconnect, idempotent `action.id`, dispatch with credential
  `paired`, never `link`.
  - Files: `crates/hex/tests/console_gate_input.rs`
  - Covers: C-017
- [ ] **Step M2.2:** implement `routes.rs` and `input.rs` until the tests
  pass.
  - Files: `crates/hex/src/console/gate/routes.rs`, `crates/hex/src/console/gate/input.rs`
  - Covers: C-017, S-3318, S-3322
- [ ] **Step M2.3:** after M4.3 merges: `c/<path>` and `c/ws/v1` nest
  `http::relayed` behind the bearer check (an axum `from_fn` layer, no
  new dependency); the 3 delegation tests of `console_gate_input.rs`
  pass; the bad-id list of
  `subject::an_absent_record_is_404_and_a_bad_id_is_400` drops `..`,
  which the HTTP client normalises away before it is sent, so the test
  never sent it.
  - Files: `crates/hex/src/console/gate/routes.rs`, `crates/hex/tests/console_gate_input.rs`
  - Covers: C-017
- [ ] **Step M2.4:** the input nonce window covers the acceptance window (added 2026-12-06, security fix round 1, finding reviewer F9).
  Test first, seen failing: a replay 70 s after first use of an envelope
  whose `iat` is 55 s ahead is refused `replay`. The window becomes the
  verifier's skew plus validity plus a margin, at least 125 s.
  - Files: `crates/hex/src/console/gate/input.rs`, `crates/hex/tests/console_gate_input.rs`
  - Covers: C-017
- [ ] **Step L4.1:** tests and implementation per C-022:
  `queue_answer_signed::no_pin_refused`, a forged envelope refused, a
  valid stored envelope applied with `signature` and `origin`, the
  `consent` kind's validation and its `a` and `b` options; the
  credential table is T6b's (`paired` on `one_way` refused, `link` a
  proposal) and is re-asserted only for `signed`. T6b's `queue_answer.rs`
  stays green.
  - Files: `crates/hex/src/queue/answer.rs`, `crates/hex/src/queue/types.rs`, `crates/hex/tests/queue_answer_signed.rs`
  - Covers: C-022
- [ ] **Step L4.2:** the C-3122 check's reader and the check-time
  machine-turn rule (C-022 as amended), tests first in
  `queue_answer_witness.rs`, witness files written through the hook route
  or by the test as raw files in the code's shape:
  `queue_answer_witness::symlinked_or_non_regular_witness_file_skipped`
  (a symlink to a matching file, a FIFO, a directory: no match),
  `queue_answer_witness::unparseable_created_refused`,
  `queue_answer_witness::quote_only_in_a_machine_turn_refused` (one
  matching turn per wrapper of the shared list, each refused; the same
  quote also in a plain turn accepted), and every gap S1.2 listed. Then
  `queue/answer.rs::witness`: open each entry no-follow in `answer.rs`
  itself (not through T5's `runfiles::read_versioned`, which follows
  symlinks) and keep regular files only, skip a turn whose `text` is a machine turn by
  `console::activity::witness::is_machine_turn` (no local copy of the
  list). T6b's `queue_answer.rs` stays green.
  - Files: `crates/hex/src/queue/answer.rs`, `crates/hex/tests/queue_answer_witness.rs`, `.agents/adrs/adr_0031_attested_consent.md`
  - Covers: C-019, C-022
- [ ] **Step L4.3:** answers are re-checked where they release a record
  (added 2026-12-06, T6b deferred finding d9b69d48: the `witnessed` flag
  in `answer.json` is self-asserted, and `fold.rs` also rejects every
  `signed` answer by a shortcut). Tests first in `queue_answer_trust.rs`:
  a hand-written `answer.json` with `witnessed: true` and no witness file
  does not release a `one_way` record (`queue apply` refuses it, `queue
  check --range` stays blocked), the same answer written by `queue answer`
  after a witnessed turn does; a hand-written `signed` answer with a forged
  or missing envelope releases nothing, a stored envelope that verifies
  does. Then the code: every path that acts on a `one_way` answer re-runs
  `adr_0031` C-3122's witness check (`typed`) or `gate::verify` in `stored`
  mode (`signed`, `adr_0032` C-3223) at that time, and never reads the flag
  as proof; the flag stays an output field or goes. T6b's queue tests stay
  green.
  - Files: `crates/hex/src/queue/`, `crates/hex/tests/queue_answer_trust.rs`
  - Covers: C-022
- [ ] **Step L4.4:** the queue refuses a consent envelope whose
  `presence` is `uv` (added 2026-12-06, from L3: `verify_consent` in
  `queue/answer.rs` accepts it, while the session receipt and `hex consent
  verify` refuse it `unsupported_version` per adr_0031 C-3120). Test first
  in `queue_answer_signed.rs`, seen accepting on the old code: a stored
  `uv` envelope answered through the queue is refused
  `unsupported_version` and writes no answer.
  - Files: `crates/hex/src/queue/`, `crates/hex/tests/queue_answer_signed.rs`
  - Covers: C-022
- [ ] **Step L4.5:** signed answers keep their session binding and a
  reopened decision takes a fresh answer (added 2026-12-06, security fix round 1, finding nox B1, nox B2).
  Tests first, seen failing: the queue's recheck of a signed answer
  passes the goal session id to the verifier, so an envelope bound to
  another session no longer releases the record; a one-way decision
  folded back to `parked` (witness gone or key revoked) accepts a fresh,
  different answer through the terminal path instead of a no-op or a
  refusal.
  - Files: `crates/hex/src/queue/`, `crates/hex/tests/queue_answer_signed.rs`, `crates/hex/tests/queue_answer_trust.rs`
  - Covers: C-022
- [ ] **Step G1.1:** tests `guard_gate.rs` per C-023: `guard_gate::rule_i_clause_<n>`
  for each of the six clauses (an edit under `P_run` and `P_gate`, a
  `Read`, `Grep` or `Glob` under `P_gate`, a Bash word or redirection with
  `~` and `$HOME` expanded, `hex-gate pair` denied and `hex-gate status`
  allowed, `curl` to `127.1:7741`, `0x7f000001`, `[::1]` and
  `s-x.hex-gate.localhost`, a WebFetch of the gate URL, an armed
  browser-automation tool with a gate URL, a prefix-matched tool, a
  script-evaluating tool naming the port), the documented misses
  (`sh -c`, a script file) asserted as allowed; then `guard/gate.rs` and
  its call in the decision paths. T2's and T6b's guard tests stay green.
  - Files: `crates/hex/tests/guard_gate.rs`, `crates/hex/src/guard/gate.rs`, `crates/hex/src/guard/mod.rs`
  - Covers: C-023
- [ ] **Step G1.2:** tests `doctor_gate.rs` and `doctor/gate.rs` per C-024
  (S-003): the row's fields with a running paired fake state, the pin
  mismatch, the extension warning with a fixture profile holding the
  native-messaging manifest, no row without the console bundle or `<S>`;
  `task rust:parity:verb VERB=doctor` green.
  - Files: `crates/hex/tests/doctor_gate.rs`, `crates/hex/src/doctor/gate.rs`, `crates/hex/src/doctor/mod.rs`
  - Covers: C-024, S-003
- [ ] **Step G1.3:** guard rule I clause 7 (`adr_0031` witness route
  amendment, item 5), tests first: `guard_gate::rule_i_clause_7` denies
  `hex hook UserPromptSubmit` and `hex hook PostToolUse` as `hex …`,
  `/usr/local/bin/hex …`, `./target/debug/hex …`,
  `ocx --offline package exec ocx.sh/hex/core:0.7.0 -- hex hook …`,
  `ocx package exec ocx.sh/hex/core:0.7.0 -- hex hook …`, behind `VAR=1`,
  `env`, `command`, `sudo`, `rtk`, after `|`, `;`, `&&`, with the payload
  piped in, and inside `sh -c`, `bash -c` and `eval` text; it allows
  `hex status`, `grep "hex hook" notes.md`, `echo hex hook`. The
  residual forms (a script file, `python3 -c` with `subprocess`, a
  variable holding `hex`, a renamed copy) are passing tests that assert
  the miss. Then the clause in `guard/gate.rs`: per segment after
  `segments::strip`, deny when a word naming `hex` (bare or a path ending
  `/hex`) is followed by `hook`, or when an `ocx` launch's words after its
  first `--` are such a pair; for the shells, look into the `-c` text
  through the same `SHELLS` list as rule H, made `pub(super)` in
  `guard/queue.rs` (no copy). T2's, T5's and T6b's guard tests stay
  green. No `hook.toml` change: the `Bash` matcher exists,
  and T8P1.2's argv flip makes the clause live.
  - Files: `crates/hex/tests/guard_gate.rs`, `crates/hex/src/guard/gate.rs`, `crates/hex/src/guard/queue.rs`
  - Covers: C-023
- [ ] **Step G1.4:** rule H's deferred findings from T6b (added
  2026-12-06): 064218e4 (a glob such as `cat .git/hex/q*/d1/question.json`
  reaches queue files by Bash) and the `sh -c` forms of the same, and
  aa1b35fd (the guard reads every terminal record on each edit). Tests
  first in `guard_rule_h.rs`: a Bash word whose glob can match the queue
  directory is treated as naming it (denied where the literal is), inside
  `-c` text too; a variable or computed path stays an asserted miss. Then
  measure the guard's per-edit cost with 0, 1,000 and 5,000 terminal
  records (release build, best of five, in the Execution Log); bound it in
  `guard/queue.rs` when 1,000 records cost more than 50 ms, else record
  the bound measured.
  - Files: `crates/hex/tests/guard_rule_h.rs`, `crates/hex/src/guard/queue.rs`
  - Covers: C-023
- [ ] **Step G1.5:** a whole-decision deadline for `PreToolUse` (added
  2026-12-06, meta-orchestrator, from the spine port's closing gate:
  `guard/bounded.rs`'s 5 s budget bounds only git calls, so a guard that
  outlives the hook's `timeout = 10` of `hex/hex-guard/hook.toml` is cut
  off by the client, whose timeout handling, for a hook with no decision,
  lets the tool call go ahead). Tests first in `guard_deadline.rs`: a
  test-only seam (compiled only under `cfg(test)` or the `test-seams`
  feature, never an environment switch an agent could set) injects a
  slow pure-computation step; the guard prints the `deny` decision naming
  the timeout before the hook timeout; a normal call's added cost is
  measured; `Stop` keeps its recorded behaviour; a test reads the hook
  file's `timeout` and asserts the deadline sits below it with a margin,
  so the two cannot drift. The timing test joins the `console-timing`
  nextest group. Then the code: a watchdog thread (it must fire while the
  main thread is busy computing) that writes the deny and exits. What the
  client does on a hook timeout for the probed client versions: from the
  probe notes under `.agents/research/`, else recorded unmeasured. A
  change to `hook.toml` is T8P1's: a request in the log, not an edit.
  - Files: `crates/hex/tests/guard_deadline.rs`, `crates/hex/src/guard/mod.rs`, `crates/hex/src/guard/bounded.rs`, `.config/nextest.toml`
  - Covers: C-023
- [ ] **Step G1.6:** clause 7 sees through launchers (added 2026-12-06, security fix round 1, finding reviewer F3).
  Tests first in `guard_gate.rs`, seen allowing: `exec`, `nohup`,
  `timeout N`, `nice`, `ionice`, `time`, `xargs`, `/usr/bin/env`, a brace
  group and `cargo run -- hook` before `hex hook` are denied.
  - Files: `crates/hex/src/guard/gate.rs`, `crates/hex/src/guard/segments.rs`, `crates/hex/tests/guard_gate.rs`
  - Covers: C-023
- [ ] **Step G2.1:** the console deny rules match the path a Bash word
  reaches, not the literal `hex/console` text (added 2026-12-06, T5 finding
  caa8d670, judged at G1). Tests first in `guard_console_paths.rs`, each
  seen passing the guard on the old code: `cd .git/hex && cat
  console/servers/*.json`, `cat .git/hex/cons*/servers/*.json`, `cat
  .git/./hex//console/servers/x.json` and `sh -c 'cat
  .git/hex/console/servers/x.json'` are denied; `cat
  docs/hex-console.md` and `cat src/console/mod.rs` still pass. Then the
  code: per word, G1's `reaches(components(word), ["hex", "console"])`
  with `placed()` supplying a preceding `cd` directory, and G1's
  `shell_texts` for `-c` text. Host and port forms stay with rule I
  clause 4, which already denies `curl 127.1:PORT/`.
  - Files: `crates/hex/src/guard/console.rs`, `crates/hex/tests/guard_console_paths.rs`
  - Covers: C-023
- [ ] **Step G2.2:** console secrets are not read through an ancestor (added 2026-12-06, security fix round 1, finding reviewer F4).
  Tests first in `guard_console_paths.rs`, seen allowing: recursive
  `grep`, `rg`, `git grep`, `cp -r`, `tar` and `find -exec` on `.git` or
  `.git/hex`, and the Grep and Glob tools rooted there, are denied; a
  recursive search of the work tree that excludes `.git` still passes.
  - Files: `crates/hex/src/guard/console.rs`, `crates/hex/tests/guard_console_paths.rs`
  - Covers: C-023
- [ ] **Step M1.1:** tests `console_gate_register.rs` per C-016 against a
  `FakeDaemon` and then the real daemon by `HEX_GATE_INVOCATION`: start
  after `initialize` only, 30 s deadline, unsigned or foreign-key `hello`
  refused before any secret is sent, heartbeat and the backoff sequence,
  unregister on clean exit, `console.gate: off`, every `/healthz`
  `gate.reason`; a session start with a running paired daemon opens no
  page (S-3302's session half).
  - Files: `crates/hex/tests/console_gate_register.rs`
  - Covers: C-016
- [ ] **Step M1.2:** implement `register.rs` and `health.rs` until the
  tests pass.
  - Files: `crates/hex/src/console/gate/register.rs`, `crates/hex/src/console/gate/health.rs`
  - Covers: C-016, S-3302
- [ ] **Step M1.3:** the unregister on clean exit is awaited. A test
  in `console_gate_register.rs` runs the console against a stub
  control server that delays reading the unregister POST by about
  300 ms; it fails while `register::spawn` drops the task's handle and
  `server::run` returns first. Then `register::spawn` returns the
  handle and `server::run` joins it within the existing `SHUTDOWN`
  bound.
  - Files: `crates/hex/src/console/gate/register.rs`, `crates/hex/src/console/server.rs`, `crates/hex/tests/console_gate_register.rs`
  - Covers: C-016
- [ ] **Step D6.1:** tests `cli.rs` per C-025 and the `ux-cli` matrix
  (`--usage-code 2`), `json_output_check.py` over every command, bare
  `hex-gate` usage exit 2, `--bogus --json` one object exit 2 (S-3319),
  `stop` when stopped, `status` unreachable exit 3 with `error.partial`,
  `trust accept` without `--force` exit 1 with `Try:` and `Override:`,
  `trust accept` restoring a deleted pin so the next verify passes
  (S-3324), `key reset --dry-run`, `cli::audit_verify_exits_1_on_fork`,
  `audit verify --repo` with a mismatched and a missing envelope, `audit
  verify --witness <seq>:<head>` (C-3331),
  `cli::signed_output_verifies_with_gate_verify` (D4's envelopes and
  log through L1's real verifier and link check), every hint in the C-3346
  form.
  - Files: `crates/hex-gate/tests/cli.rs`
  - Covers: C-025
- [ ] **Step D6.2:** implement `cli/` and the schemas under the
  schema-diff test until the tests pass.
  - Files: `crates/hex-gate/src/cli/`, `crates/hex-gate/schemas/`
  - Covers: C-025, S-3319, S-3324
- [ ] **Step M3.1:** tests `console_gate_consent.rs` per C-018 and its
  Security rows: the receipt order,
  `consent_receipt::binding_mismatch_per_field` (wrong `server_id`,
  `epoch`, `session_id`, `decision_id` on `POST /gate/v1/consent`),
  `consent_receipt::second_envelope_refused_replay`,
  `consent_receipt::changed_question_bytes_refused_stale`,
  `consent_receipt::terminal_record_refused_not_open`,
  `consent_receipt::edited_line_below_head_refused_audit_fork` (S-3312),
  `consent_receipt::envelope_without_entry_refused_not_logged`, a relay
  envelope on the consent route refused, a crashed receipt replaced, two
  receipts for one record serialised,
  `latch::key_reset_latches_old_and_new` (S-3311), an envelope signed by
  an unpinned key (S-3306), the head surviving a restart.
  - Files: `crates/hex/tests/console_gate_consent.rs`
  - Covers: C-018
- [ ] **Step M3.2:** implement `consent.rs`, `heads.rs`, `latch.rs` until
  the tests pass; the receipt creates its inbox item through T5's
  `Inbox::create` with credential `signed`, which M4's frame renders.
  - Files: `crates/hex/src/console/gate/consent.rs`, `crates/hex/src/console/gate/heads.rs`, `crates/hex/src/console/gate/latch.rs`
  - Covers: C-018, S-3306, S-3311, S-3312
- [ ] **Step M3.3:** the consent receipt answers a reopened decision (added 2026-12-06, security fix round 1, finding nox B1).
  Test first, seen failing: a decision whose retained answer was folded
  back to `parked` accepts a fresh signed consent instead of `replay`.
  - Files: `crates/hex/src/console/gate/consent.rs`, `crates/hex/tests/console_gate_consent.rs`
  - Covers: C-018
- [ ] **Step M3.4:** an armed honest click on a real session is applied
  again (added 2026-12-06, integration check). Test first, seen
  failing: a hex-level test where a valid signed consent for an open
  `one_way` decision gets `answer_refused` from `answer_in`; the three
  real-daemon tests in `e2e_sessions.rs` and `threat_injection.rs` are
  the end-to-end guard. Files widen to the root cause's module, logged.
  - Files: `crates/hex/src/console/gate/consent.rs`, `crates/hex/tests/console_gate_consent.rs`
  - Covers: C-018
- [ ] **Step X1.5:** the three real-daemon signed-answer tests start a
  goal session whose `session_id` matches the session (added
  2026-12-06, M3.4 diagnosis); the sweep sends to `/records`.
  - Files: `crates/hex-gate/tests/e2e_sessions.rs`, `crates/hex-gate/tests/threat_injection.rs`
  - Covers: C-018
- [ ] **Step X1.6:** Firefox applies the first-use one-click decision
  (added 2026-12-06); cause found with a trace, fixed at the cause,
  the assertion unchanged.
  - Files: `crates/hex-ui/e2e/gate/first-use.gate.ts`, `crates/hex-ui/e2e/gate/pairing-page.ts`, the confirm page's code if the cause is there (logged)
  - Covers: C-018
- [ ] **Step C1.5:** the debug page server serves the confirm-view
  subjects contract (`HEX_GATE_PAGES_SUBJECTS`) that
  `confirm-view.gate.ts` documents, ported from the C1.2 scratch patch
  to the current APIs; the 27 confirm-view tests pass in three engines
  in `gate-e2e.sh` (added 2026-12-06).
  - Files: `crates/hex-gate/examples/pages.rs`
  - Covers: C-015
- [x] **Step RV1.1:** review fixes, daemon: delete the stub-phase CLI
  unit test; serve the control drain (C-3310 body); remove stale
  `gate.json` and `control.token` after the lock; idle watch reads the
  session table; audit appends off the async workers (added 2026-12-06,
  `/hex-review` call 1).
  - Files: `crates/hex-gate/src/cli/`, `crates/hex-gate/src/daemon/`, `crates/hex-gate/src/control/`, `crates/hex-gate/tests/lifecycle.rs`, `crates/hex-gate/tests/control.rs`, `crates/hex-gate/tests/cli.rs`, `crates/hex-gate/tests/wiring.rs`
  - Covers: C-3305, C-3306, C-3310
- [x] **Step RV1.2:** review fixes, pairing and web: overview HTML
  re-issues `hex_gate` (C-3318); the relay forwards only known read
  frames; a refused consent click logs `refused` (S-3305b); the page
  runtime ends on 4101, 4103, 4104; assets rebuilt.
  - Files: `crates/hex-gate/src/overview/`, `crates/hex-gate/src/relay/`, `crates/hex-gate/src/origin/`, `crates/hex-gate/src/pair/`, `crates/hex-gate/tests/overview.rs`, `crates/hex-gate/tests/relay.rs`, `crates/hex-gate/tests/consent_click.rs`, `crates/hex-gate/tests/origin.rs`, `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/assets/`
  - Covers: C-3316, C-3318, S-3305b
- [x] **Step RV1.3:** review fixes, guard and CI: `--root` prefixes in
  clause 7; path-qualified `sudo`, `command`, `rtk`; the Grep glob;
  no Tree for a plain `git` segment; the deadline seam tests in
  `rust:verify`; gate-ci filters, timeout, dispatch and the
  `threat_other_user` step; the release smoke always stops;
  confirm-view teardown awaits the server.
  - Files: `crates/hex/src/guard/`, `crates/hex/tests/guard_gate.rs`, `crates/hex/tests/guard_console_paths.rs`, `crates/hex/tests/guard_deadline.rs`, `taskfiles/rust.taskfile.yml`, `.github/workflows/gate-ci.yml`, `.github/workflows/release-ocx.yml`, `crates/hex-gate/tests/packaging.rs`, `crates/hex-ui/e2e/gate/confirm-view.gate.ts`
  - Covers: C-023, C-026, S-3307, S-3313
- [x] **Step RV1.4:** review fixes, session side: the `console.gate: off`
  parser; `hex consent verify` without a goal session id; an answered
  decision whose inbox write fails is still `applied`; input and
  consent body caps above the frame cap; more invisible characters
  refused; click-time refusal tests.
  - Files: `crates/hex/src/console/gate/`, `crates/hex/src/consent/`, `crates/hex/tests/console_gate_register.rs`, `crates/hex/tests/console_gate_consent.rs`, `crates/hex/tests/console_gate_input.rs`, `crates/hex/tests/consent_verbs.rs`, `crates/hex-gate/src/consent/`, `crates/hex-gate/src/pair/terminal.rs`, `crates/hex-gate/src/pair/mod.rs`, `crates/hex-gate/tests/consent_click.rs`
  - Covers: C-016, C-018, C-021, C-3117
- [x] **Step RV2.1:** review fix round 2: bound the cross-origin
  consent `refused` entries per window; run `rust:test:seams` in
  rust-ci; log why a refused entry was not written; the gate-ci filter
  covers `crates/hex/**`; the strip doc comment; pin the malformed
  preference block (added 2026-12-06, `/hex-review` call 1 round 2).
  - Files: `crates/hex-gate/src/origin/shell.rs`, `crates/hex-gate/tests/consent_click.rs`, `crates/hex-gate/tests/origin.rs`, `crates/hex-gate/tests/threat_other_user.rs`, `.github/workflows/rust-ci.yml`, `.github/workflows/gate-ci.yml`, `crates/hex/src/guard/segments.rs`, `crates/hex/src/console/gate/register.rs`
  - Covers: S-3305b, C-023
- [x] **Step RV3.1:** review call 2 fix: a unit test of the refusal
  window's rollover and its one warning per window (added 2026-12-06,
  `/hex-review` call 1 round 3).
  - Files: `crates/hex-gate/src/origin/shell.rs`
  - Covers: S-3305b
- [ ] **Step L3.1:** tests and implementation of `hex consent verify|log`
  per C-021: one test per exit-1 reason with its `fix`, one per
  verify-slug mapping (`kid_mismatch`, `wrong_*`), `consent_verbs::uv_presence_refused`,
  the read-only guarantee (no write, no socket), dwell under 3 s flagged,
  refusals listed, `origin` read from L4's `answer.json`.
  - Files: `crates/hex/src/consent/`, `crates/hex/tests/consent_verbs.rs`
  - Covers: C-021
- [ ] **Step X1.1:** the cross-process Rust suites: `e2e_sessions.rs` (two
  real `hex mcp` sessions and the real daemon by `HEX_GATE_INVOCATION`,
  S-3302, S-3303, S-3309, S-3310a, S-3310b, S-3311, S-3314, S-3316, a
  signed answer from click to `hex consent verify` exit 0);
  `threat_injection.rs` (`threat_injection::no_route_signs_supplied_bytes`
  over every route of both servers, `threat_injection::authored_approve_button_yields_nothing`
  end to end); `threat_other_user.rs` (`squatter_cannot_bind_while_running`,
  `caught_cookie_cannot_enter_or_consent`, ignored without docker, run by
  the integration step).
  - Files: `crates/hex-gate/tests/e2e_sessions.rs`, `crates/hex-gate/tests/threat_injection.rs`, `crates/hex-gate/tests/threat_other_user.rs`
  - Covers: C-027, S-3302, S-3303, S-3309, S-3310a, S-3310b, S-3311, S-3314, S-3316
- [ ] **Step X1.2:** `gate-e2e.sh` (debug builds of `hex` and `hex-gate`
  on the host, the pinned image with `--network host`, every process
  stopped on every exit path) and `first-use.gate.ts` › "first use needs
  at most one setup action, a restart needs none" (S-001, S-3301, S-3302,
  S-3304): clean user directories, a clean persistent profile, one
  session, one `one_way` record raised by `hex queue add`. Assertions:
  the input ledger holds at most 1 input from start to the paired gate
  page; the spawned-process ledger holds only `hex mcp`, `hex queue add`
  and `hex consent verify`, with zero `hex-gate` command-line calls; the
  answer takes exactly the select and the Approve inputs and `hex consent
  verify` exits 0; after a restart of daemon, session and browser
  profile, a second record is answered with 0 setup inputs. A negative
  control in the same file, with pairing forced to the manual path, must
  fail the at-most-one assertion.
  - Files: `crates/hex-ui/scripts/gate-e2e.sh`, `crates/hex-ui/e2e/gate/first-use.gate.ts`
  - Covers: C-027, S-001, S-002, S-3301, S-3302, S-3304
- [ ] **Step X1.3:** `hostile-page.gate.ts` (a page on another origin and
  on a sibling session host cannot pair, enter or consent, a session page's `no-cors` `POST /pair` included; the request
  reaches the daemon and is refused), `hostile-content.gate.ts` (S-3320:
  no script runs, gate cookie and IndexedDB unreachable, sibling POST and
  WebSocket 403), `manual-pairing.gate.ts` (S-3315's browser half: code
  entry, the terminal's `[y/N]`).
  - Files: `crates/hex-ui/e2e/gate/hostile-page.gate.ts`, `crates/hex-ui/e2e/gate/hostile-content.gate.ts`, `crates/hex-ui/e2e/gate/manual-pairing.gate.ts`
  - Covers: C-027, S-3315, S-3320
- [ ] **Step X1.4:** `gate-ci.yml`: the suite on `ubuntu-latest` in the
  pinned image, `permissions: {}` at the top, job `contents: read`,
  actions pinned by SHA, path filters on `crates/hex-gate/**`,
  `crates/hex/src/gate/**`, `crates/hex/src/console/**`,
  `crates/hex-ui/**`; actionlint and `zizmor` clean.
  - Files: `.github/workflows/gate-ci.yml`
  - Covers: C-027
- [ ] **Step D6.3:** after D1.3 and D2.4 merge: `start --json` and
  `stop --json` call the daemon's returned outcome instead of re-running
  the binary as a child (D1.3 makes `daemon::start` and `daemon::stop`
  return it instead of printing); `pair --manual` keeps running, long-polls
  `pair/pending`, asks `[y/N]` on the terminal and posts `pair/confirm`
  (C-3319); `pair`, `unpair` and `key reset` pass against a running
  daemon in `cli.rs`.
  - Files: `crates/hex-gate/src/cli/`, `crates/hex-gate/tests/cli.rs`
  - Covers: C-025
- [ ] **Step K1.1:** packaging per C-026: `packaging/hex-gate/metadata.json`
  in the shape of `packaging/hex/metadata.json`; `release-ocx.yml` turned
  into a two-row matrix `{hex/core, hex-cli, hex}` and `{hex/gate,
  hex-gate, hex-gate}` with per-row metadata, binary, archive prefix, SBOM
  manifest and smoke (`version --json`; `start`, `status`, `stop` for
  `hex-gate`), the same identity and environment, refusal of an existing
  `<V>` per package; `packaging.rs` asserts the metadata shape and that
  `dist plan --output-format=json` lists `hex-gate` archives for the eight
  targets; actionlint and `zizmor` clean on the changed workflow.
  - Files: `packaging/hex-gate/metadata.json`, `.github/workflows/release-ocx.yml`, `crates/hex-gate/tests/packaging.rs`
  - Covers: C-026

- [ ] **Step K1.2:** the gate row's SBOM and the archives' provenance (added 2026-12-06, security fix round 1, finding reviewer F1, F2).
  Tests first in `packaging.rs`, seen failing: every `--sbom` argument is
  built from the row's crate and binary; a `gh attestation verify` step
  over every downloaded archive, signer workflow `release.yml`, runs
  before `ocx package create`.
  - Files: `.github/workflows/release-ocx.yml`, `crates/hex-gate/tests/packaging.rs`
  - Covers: C-026

- [ ] **Step T7P1.5:** the unpaired page's "Pair this browser" button
  (`POST /pair/request`) and the 401 page's silent `POST /pair/renew`
  with a device proof, per C-3317 and C-3318; an e2e spec of the expired
  cookie path (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `crates/hex-ui/src/gate/pair.rs`, `crates/hex-ui/web/gate/pair.ts`, `crates/hex-gate/src/pair/`, `crates/hex-ui/e2e/gate/pairing.gate.ts`, `crates/hex-gate/tests/pairing.rs`
  - Covers: C-3317, C-3318
- [ ] **Step D1.6:** a first start that creates the key appends
  `rotate {kind: genesis, kid, trust_seq}` before `start`, per C-3330;
  a test that the first audit lines are `rotate` then `start` (added
  2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `crates/hex-gate/src/daemon/run.rs`, `crates/hex-gate/tests/lifecycle.rs`
  - Covers: C-3330

### Integration and review

- [ ] All pipelines merged; `grep -rn "not implemented yet\|not built" crates/hex-gate/src crates/hex/src/gate crates/hex/src/console/gate crates/hex/src/consent`
  finds nothing; the first half's `crates/hex-ui/examples/gate_probe/`,
  its probe files under `crates/hex-ui/e2e/gate-probe/` other than
  `results/` (which the `adr_0033` amendment cites and which stay), and
  `scripts/gate-probe.sh` and `scripts/gate-probe-bind.sh` deleted.
- [ ] Integration gate: `task rust:verify` (the three-platform matrix in
  `rust-ci.yml` after push is the meta-orchestrator's), `task web:verify`,
  `bash crates/hex-ui/scripts/gate-e2e.sh`, the ignored
  `threat_other_user` tests with docker, `task hex:verify`, `kb lint`
  clean. Record every NFR measurement of `adr_0033` and `adr_0031` (relay
  p95, sign plus append p95, warm `start`, Approve to `applied`, idle
  resident memory) in the Execution Log against its target.
- [ ] Security review, a separate step: a `reviewer` with focus `security`
  over the landed range, briefed with both threat models and the
  § Security tests table and asked for any threat-model row without a
  failing-then-passing test; the cross-model adversary (`nox-review`,
  `hex.md` › Preferences) on the same range; every Block finding fixed
  and re-validated before `/hex-review` closes.
- [ ] `/hex-review` over the landed range, with the `review` marks' areas
  first: L1, D2, D3, D4, T7P1, R1, C1, M2, M3, L4, G1, M4, X1.
- [ ] Documentation: none shipped in this track; T8 writes the shipped
  text and the release notes.

## Dependencies

### Code Dependencies

New, resolved by CW.1 to the versions and advisories in
`.agents/research/hex-gate-t7-checks-2026-12.md`: `ed25519-dalek` 3.0
(verify in `hex`; sign, with `rand_core`, in `hex-gate` and the test kit),
`p256` 0.14 with `ecdsa` 0.17 (device proof), `sha2` 0.11 and `hmac` 0.13,
`base64` 0.23, `subtle` 2.6, `directories` 6, `webbrowser` 1.2 (≥ 1.2.2,
no `hardened`), `rustix` 1.1 features `process` and `fs` (`setsid`,
`O_NOFOLLOW`). From T5:
tokio, hyper, hyper-util, `tokio-tungstenite`, `ulid`, `getrandom`,
`reqwest` (tests). Std: `File::try_lock`.

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| docker and the pinned Playwright image | Available | browser suite, other-user squatter |
| python3 and pytest | Available | T2's parity oracle |
| GitHub-hosted macOS and Windows runners | Via `rust-ci.yml` after a push | the meta-orchestrator dispatches |

## Rollback Plan

1. Each pipeline is one merge; reverting it returns its routes to the
   stub (501 in `hex-gate`, 503 on `/gate/v1`) or its verb to the
   not-implemented refusal.
2. The whole track reverts to "Before T7" of `adr_0033` § Migration:
   `/gate/v1/*` 503, one-way answers typed only; no user is affected,
   because no skill starts `hex mcp` before T8.
3. Verify: `task rust:verify` and `task web:verify` green.

## Risks

| Risk | Mitigation |
|---|---|
| A probe fact fails and changes a contract after this plan was written. | The contract wave reads the amendment first and records the affected pipelines; a changed contract re-scopes only the pipelines the amendment names. |
| Windows detach, exclusive bind and DACLs cannot be run here. | `rust-ci.yml`'s Windows leg runs the lifecycle tests; what it cannot show (exclusive bind against another account) stays listed as unverified in the amendment; T8's smoke runs on Windows. |
| Playwright's WebKit on Linux is not Safari. | Safari stays a manual checklist owned by T8; the `localhost` fallback is still tested by host override. |
| Four session pipelines extend T5 modules that T5's own fixes may still touch. | The contract wave waits for T5's integration; seams are edited once there. |
| The guard rule is not enforced until T8's argv flip. | No skill starts `hex mcp` or the daemon before T8 either, so rule I and the daemon go live together. Clause 7 and the console hook command entries (T8P1.8) go live in the same release, so no shipped bundle writes witness text while an agent may still run `hex hook` past the guard. |
| A witness test sends text through `hex_hook_ingest` and passes while proving nothing. | Key Decisions: every witness test uses the hook route or `hex hook <event>`; the review checks S1's and L4's test files for the tool name. |
| A test-only signer leaks into a release build. | It lives only in `hex-testkit` (a dev-dependency); CW.4a asserts the release dependency tree of `hex` and `hex-gate`. |

## Open Questions

None. The records' own open questions (user service, `uv`, an external
anchor) are answered "not in v1" by their recommendations, which this plan
follows.

## Checklist

### Before Starting

- [x] `adr_0033` and `adr_0031` Accepted
- [ ] `plan_hex_web_console_t7_probes.md` at `State: done`, its amendment committed
- [ ] T5 (`plan_hex_web_console_t5_console.md`) and T6b (`plan_hex_web_console_t6b_queue_verbs.md`) at `State: review` or later, their witness fixes merged (activity dedupe, typed `answers` only, write-time machine-turn filter; fail-closed `queue/answer.rs::witness`)
- [ ] Feature branch resolved (`hex/hex-web-console`)

### Before PR

- [ ] All tests passing, the browser suite in three engines included
- [ ] No linting errors
- [ ] The security review step closed with no open Block finding

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] No merge conflicts

## Notes

**Done criteria this track contributes to** (quoted from the program
plan's T7 inputs): "Daemon tests: two sessions listed with their open
decisions, a second start needs no pairing action." Proven by
`overview.gate.ts` with `e2e_sessions.rs` (S-3303) and by
`first-use.gate.ts` (S-3302, the restart half of S-001).

- Amended in place 2026-12-05 by an unattended plan run, still
  `plan-approved`: § Witness route amendment; C-019, C-022 and C-023
  extended; S1.1 rewritten to the code's witness file and the hook route;
  new steps S1.2, S1.3, L4.2, G1.3; L4 depends on S1; CW.3 writes no
  witness stub. No existing step id changed meaning.
- Amended 2026-12-06 by the executing run (handed-over findings): CW.3
  takes db7b0c4f; new steps L4.3 (d9b69d48, signed answers in the fold)
  and G1.4 (064218e4, aa1b35fd); L4's row widens to `crates/hex/src/queue/`
  and the one-sentence `adr_0031` edit of L4.2; G1's row adds
  `guard_rule_h.rs`.

## Schedule log

## Execution Log

- 2026-12-06 — Run 1 (unattended `/hex-execute`, sub-orchestrator of the
  goal loop; the loop brief is the approval for every gate). Degraded
  runtime (no current `hex-drive`). Preconditions: T7a done (`Reviewed:
  18808e3`, amendments "probe results P-G1 and P-G2" and "`POST /pair`
  fetch mode", already bound into C-010, C-012, D3, T7P1, X1); T5 done
  (`Reviewed: 6721d18`); T6b done (`Reviewed: 1eadcc4`); witness fixes
  present (`MACHINE_TURN_TAGS`, `is_machine_turn` in
  `console/activity/witness.rs`; the three fail-closed tests in
  `queue_answer.rs`). No `adr_0033` amendment changes a contract beyond
  what the plan already carries.
- 2026-12-06 — The spine does not list the contract wave (`CW.*` is not a
  step id it reads), as for T6b. The wave runs by hand on branch `t7wave`
  in `.agents/worktrees/t7wave`, workers in order: A (CW.1, CW.2a, CW.2c),
  then B (CW.2b) and C (CW.3) in their own worktrees, then D (CW.4a,
  CW.4b), then E (CW.5). Decision (question: may S1 start before the wave
  merges? evidence: S1's files `console/activity/` and its tests are
  disjoint from every wave file, and it consumes no wave type): S1 starts
  now, beside worker A. Machine rule of the brief: at most two heavy
  commands at once, so at most two or three workers run together.
- 2026-12-06 — Handed-over items placed. T6b d9b69d48 (self-asserted
  `witnessed`) and fold's `signed` shortcut: new L4.3. T6b 064218e4
  (rule H globs, `sh -c`) and aa1b35fd (guard read cost): new G1.4. T5
  db7b0c4f (registration mode): CW.3. T5 caa8d670 (console deny rules
  match literal text): judged at G1. Ruling on L4.2's check-time
  machine-turn rule: one sentence in `adr_0031` § Amendment: witness
  route, in L4.2's pipeline.
- 2026-12-06 — Pipeline `P1` renamed `T7P1` everywhere (steps `T7P1.1` to
  `T7P1.3`): the spine read T1's `Hex-Step: P1.n` commits on the shared
  branch as this pipeline's and reported it complete and merged. No other
  id of this plan has a `Hex-Step` trailer on any branch.
- 2026-12-06 — S1 done in `.agents/worktrees/s1`: S1.1 `06d06d7` (one
  file per triple named by the SHA-256 of `session_id`, `kind`, `id`,
  `create_new`, directory refused when a symlink, sweep `prune_at` with an
  injected clock; 13 hook-route tests, 4 seen failing on the old code),
  S1.2 `252e476` (the fail-closed check is in: `queue_answer.rs`
  `without_a_witness_file_for_the_goal_session_a_one_way_answer_is_refused`,
  `without_a_witness_directory_a_one_way_answer_is_refused`,
  `a_goal_session_without_a_session_id_refuses_a_one_way_answer`; the
  unparseable-`created` case is the unit test in `queue/answer.rs`; the
  `_check_is_skipped` test is gone. New test
  `console_witness::without_a_witness_a_one_way_answer_is_refused` passed
  on first run, since the check already failed closed. Gaps for L4.2: the
  reader skips no machine turn, follows symlinks and takes non-regular
  files), S1.3 `2637479` (P-12a, below).
- 2026-12-06 — P-12a result (`witness_live::notification_turn_payload_recorded`,
  one live run, haiku, 0.005 USD): turn 1 typed, hook fired, no wrapper,
  witness written; turn 2 the background-task notification, hook FIRED,
  `prompt` opens with `<task-notification>`, no witness written (the
  write-time filter); turn 3 the control, fired, witness written. Payload
  keys on all three: `cwd`, `hook_event_name`, `permission_mode`,
  `prompt`, `prompt_id`, `session_id`, `transcript_path` (no field marks
  the machine turn; only the wrapper text does). A-W2 holds for this case;
  wake-up and `/loop` stay P-12b. The probe test carries its own copy of
  the wrapper list, because the crate's list is `pub(crate)` and an
  integration test cannot import it; it reads, it does not decide.
  Live spend so far: 0.005 USD.
- 2026-12-06 — Meta-orchestrator item (guard whole-decision deadline,
  from the spine port's closing gate) placed as new step G1.5 in G1, the
  pipeline that owns `crates/hex/src/guard/`.
- 2026-12-06 — Wave A `f827751`, fix `b793cc8`: crate `hex-gate`
  (lib, bin, stubs answering 501, `GateState` traits), `paths.rs`
  (standalone; `rundir.rs` and `runfiles.rs` do not match C-3308: an
  `openat` walker under the git common dir, and a temp file whose mode is
  set after creation), invocation, L1 stubs, `hex consent` stubs.
  **Decision** (question: `directories` 6 pulls `option-ext`, MPL-2.0,
  which `deny.toml` refuses, and this run may not change the licence
  policy; evidence: T5's `console::paths::user_state_dir_from` already
  resolves the state base from the environment per platform): C-3307's
  bases are resolved without `directories`, reusing that resolver; the
  record's "from the `directories` crate" is a record amendment for the
  owner. Windows uses `%LOCALAPPDATA%` and `%APPDATA%` from the
  environment, not the known-folder API. Declared but not yet used
  dependencies sit in `[package.metadata.cargo-shear] ignored`, so no
  pipeline edits a manifest. Risk logged: `/tmp/.git` exists on this
  machine, so the work-tree refusal fires for any base under `/tmp`
  (tests inject the check).
- 2026-12-06 — Wave B `bb19f6d` (merged `t7wave`): `gate::proto` with
  the duplicate-key-refusing reader `proto::from_slice`, every C-003
  body, plus `TrustFile` and `PinFile` (C-3323, C-3342). Record gaps for
  an amendment: C-3330's `rotate` entry field `prev?` collides with the
  chain's `prev`, written `prev_kid`; C-3105 says `schema_version` but its
  table has `v`, `v` kept (C-3327 step 5 reads `v`); timestamps the
  records leave open are RFC 3339 strings, audit `ts` u64 milliseconds,
  `iat`, `exp`, `shown_at` u64 seconds. `serde_json` gains `raw_value`
  (`7a91ef8`), so envelope bytes stay exact.
- 2026-12-06 — Wave C `bdc2bca` (console seams; `signed` was already in
  the credential enum and schemas; `/gate/v1/{*rest}` mounts
  `console::gate::router`; db7b0c4f fixed, `write_plain` 0600 on Unix,
  test seen failing `0644 != 0600`) and D `4f62aaa` (kit: the fakes are
  trait-free, because `deps.rs` forbids any dependent of `hex-gate`;
  adapters live in `hex-gate`'s tests) merged into `t7wave`. Wave part 1
  merged onto the feature branch ahead of CW.5, so the pipelines that do
  not need the gate pages (L1, D2, D3, D4, M4, T7P1.1 and .2) start now;
  T7P1 waits for CW.5. Decision (question: one worker per step, or per
  chain? evidence: each chain here is tests then implementation of one
  file set): one worker runs a chain's steps in order, each step through
  its own brief and commit, stopping at the first that is not done.
- 2026-12-06 — Wave E `36be363` (gate page stubs over T3's frame,
  per-page bundles from `web/gate/*.ts` built by `package.json`'s esbuild
  glob, committed empty until the pages land; `examples/pages.rs` binds
  both loopback families; the gate Playwright config and fixtures with
  the input ledger, type-checked, not yet run in a browser) and `c879d3b`
  (gate bundles in the eslint ignores and in `drift:assets`; rustfmt of
  the seams). Wave merged `341c58c`. Wave Check: clippy `--workspace
  --all-targets -D warnings` clean, `rust:shear` and `rust:deny` green,
  `rust:suppressions` 4 of 6, contract, dependency and kit tests 48/48,
  T5's console tests 446/446 (wave C's filter), `npm run check` green.
  Not run for the wave: `task rust:parity` (no T2 family changed beyond
  `cli.rs` registering `consent`; the integration gate runs it).
  Decision (question: the brief allows two heavy commands at once; with
  seven ready pipelines that serialises the track; evidence: load 5 to
  12 since the wave started, and a step spends most of its time reading
  and writing, not building): up to three pipeline workers at once while
  the 1-minute load stays under 30, two above it.
- 2026-12-06 — Wrapped `Files:` lines unwrapped (49 continuation lines;
  the spine reads only a step's first `Files:` line, which cut L1.2's
  list to two files; as T2 and T6b found).
- 2026-12-06 — D4 merged (D4.1 `90278de`, D4.2 `61031cb`, clippy fix
  `4f0fd4f`): `sign::Keyring` (genesis, `key: missing`, a pin without
  trust never adopts a genesis, reset, accept; only the four types sign,
  16 KiB cap), `audit::Log` (rewind check at open, rotation, torn last
  line refused, `sign_and_append` under one lock; test seams
  `rotate_bytes`, `sync_counter`). 32 tests. NFR sign plus append p95,
  release, 300 appends, best of five: 12.5 ms (target 20 ms; one run of
  five 213.7 ms on a slow fsync under load). Notes: `Keyring::open` tests
  the pin's existence with `symlink_metadata`, so any entry under the pin
  name blocks a genesis (stricter); `sign_and_append` is inherent on
  `audit::Log`, not on the `AuditLog` trait; the DSSE PAE is private in
  `sign` (the verifier has its own in `gate::envelope`).
- 2026-12-06 — L1 merged (L1.1 `309ab58`, L1.2 `4496011`): 73 tests in
  `gate_verify.rs` and `gate_audit.rs`, all seen failing on the stubs.
  NFR `gate::verify` p95, release, 2,000 calls, best of five: 74.7 µs
  (target well under 50 ms). Decisions: `Watch::start(trust, pin, now)`
  with `check(now)`, an injected clock; `Expect` carries no
  `decision_id` (the record's field set), so the decision binding is
  M3's from the consent body; unreadable or wrong-version trust and pin
  files are `trust_missing`; trust records are checked for `seq`
  contiguity, not for signatures (review item: C-3323 reset records);
  `audit::read` requires every `seq` in range and sorts by `seq`.
- 2026-12-06 — `crates/hex-gate/tests/contract.rs` asserts each module
  router's 501, so every pipeline that fills a stub breaks it (D2 did).
  Decision (question: add the file to eight rows? evidence: `plan lint`
  refuses overlapping rows): the file is the wave's scaffold test; at
  each hex-gate pipeline's merge the orchestrator drops that module's 501
  claim in one follow-up commit on the feature branch, and the module's
  own test file is its contract from then on.
- 2026-12-06 — D2 merged (D2.1 `4e90fb5`, `511900b`; D2.2 `ff601df`;
  contract follow-up `2441db0`): `control/{mod,client,table,routes}.rs`,
  30 tests plus 8 unit. Decisions where the record is silent: a failed
  identity challenge on register answers 403 `identity`, an unreachable
  session 502 `unavailable`, a refused duplicate writes a `refused` audit
  entry; `hello` without a key answers 503 `unavailable`; the client
  re-runs the identity challenge per connection. `SessionClient::connect`
  takes `(port, server_id, epoch, gate_secret)`; later pipelines use
  `SessionTable::client(id)` and `SessionTable::poll()`. The `status`
  route fills only what D2 knows; D1 and T7P1 extend it.
- 2026-12-06 — M4 merged (M4.1 `ccf11f7`, M4.2 `e2234dd`, rebuilt
  `hex.css` `234b4ec`, a generated bundle outside the row, committed by
  the orchestrator): 13 console decision tests, `decision.answer` wired
  through `ws::run_as(state, id, action, credential)` (M2's entry point),
  the C-3113 frame, fallback card lines, `hex-decision` gate link;
  Playwright in the pinned image 825 passed. Open for a later pipeline or
  the review: nothing emits `data-fallback` on a session page yet (the
  views are not M4's files; the server sets it from
  `card::fallback_line`). The session-page and fallback states are cloned
  at test time instead of gallery panels, because a new panel shifts other
  specs' baselines. T10's wait on M4 is released.
- 2026-12-06 — L4 committed (L4.1 `bb7f72a`, L4.2 `b62d81f`, L4.3
  `468ca47`, clippy fixes `6450f7a`, `f8a40cb`); the one `adr_0031`
  sentence is in L4.2. L4.3 broke four T6b and T2 tests that hand-write
  `witnessed: true` answers (`queue_ledger.rs`, `loop_worktree.rs`): their
  fixtures encoded the self-asserted flag; the L4 worker makes them write
  a witness turn, before the merge.
- 2026-12-06 — L4 merged (fixture follow-up `f02b5fb`: the four tests
  write an honest answer through `tests/common/witnessed.rs`; queue and
  loop binaries 328/328). Handed-over item d9b69d48 closed in L4.3:
  `store::read_queue` re-proves every unreleased `one_way` answer on each
  read (`typed`: the C-3122 witness check; `signed`: stored envelope
  through `gate::verify` and the consent bindings) and overwrites
  `witnessed` with the result, so apply, `check --range`, list, show,
  the guard and the ledger never trust the stored flag (tests
  `queue_answer_trust.rs`, 10). Consequence, accepted: a witness swept
  after 7 days or a removed pin parks an unreleased answer again;
  re-typing restores it; an applied record is terminal and not
  re-checked. Signed answers verify in process with `subject_sha256`,
  option, note hash, `server_id` and epoch bound (`queue_answer_signed.rs`,
  19). The witness reader opens entries no-follow and non-blocking,
  regular files only, 256 KiB cap, refuses a symlinked directory and
  skips machine turns (`queue_answer_witness.rs`, 8, 5 seen failing; the
  unparseable-`created` case stays the unit test, since a record with a
  bad `created` fails to decode before the check). The `adr_0031`
  sentence landed in L4.2. G1.4 measures the guard's read cost with this
  re-proof in place.
- 2026-12-06 — D3 merged (D3.1 `639f387`, D3.2 `ad45894`, contract
  follow-up next commit): `origin/{shell,bind,probe,serve,limits}.rs`, 34
  tests (29 seen failing on a stub; the docker IPv4-only bind case ran in
  the pinned image with IPv6 off). Modules wrap their routers with
  `origin::checked(router, &state, credentials)`; the listener serves
  `origin::app`. Decisions: gate GETs without `Sec-Fetch-Site` admitted,
  cross-site GETs refused; refusals are C-3073 JSON; 64 connections
  across both families; the self-probe answer is SHA-256 over a
  per-process secret and the nonce, and only a wrong reply drains
  (`port_squatted`). T7P1's pairing store implements
  `origin::Credentials::is_live` for the duplicate-cookie rule. Left for
  D1, R1, O1: the 60 s probe loop, the tested 5 s drain abort of upgraded
  sockets, WebSocket message limits.
- 2026-12-06 — `cargo fmt --check` was red on S1.1's two files (reported
  by the meta-orchestrator from the diagram track); formatted in
  `b7c7897`. Every pipeline worker now runs `cargo fmt --check` before
  its commits, and the orchestrator before each merge.
- 2026-12-06 — D1 merged (D1.1 `4a111e5`, D1.2 `cc9cd71`, orchestrator
  commit `726a130`: `nix` for `sigwait` and re-raise, since `unsafe` is
  forbidden, and the CLI stub maps daemon errors to their exit codes)
  and T7P1 merged (T7P1.1 `7ecdcc1`, `75d2b52`; T7P1.2 `5c7c366`,
  `96ddb18`; T7P1.3 `42b129a`); follow-up `159c6bb` drops the filled
  claims from `contract.rs` and `router.rs` and puts five lifecycle timer
  tests in `console-timing`. hex-gate 186/186. Pairing: 44 tests; the
  pairing spec passed 18/18 in Chromium, Firefox and WebKit in the pinned
  image, but only with a scratch asset route (the gate host still answers
  501 on `/assets/`) and without D3's origin layer; manual pairing tested
  through injected stdin (no pty crate). **Machine fact:** `/tmp/.git`
  exists here, so `paths::prepare` refuses any base under `/tmp` as
  inside a work tree; tests that start the daemon run with
  `TMPDIR=/dev/shm/t7tmp` on this machine (CI runners are unaffected).
  New steps for the wiring T7P1 and D1 left open: D3.3 (assets on the
  gate host) and D1.3 (one `GateState`, module routers mounted behind
  `origin::checked`, the pairing offer and loops, the probe loop,
  `status`), D1.3 after R1, O1 and C1; D1's row gains `router.rs`,
  `state.rs`, `wiring.rs`. Not wired yet in the browser: the 401 page's
  "Pair this browser" script (the hex-ui test forbids a script on that
  page; X1's first-use spec decides), and WebKit's `file://` to a COOP
  response crashes Playwright's WebKit driver (probe amendment item 2),
  which X1 meets once the origin headers apply.
- 2026-12-06 — G1 merged (G1.1 `a875a95`, G1.2 `7d25578`, G1.3
  `df1c9ed`, G1.4 `534dac5`, G1.5 `0f6edae`; merge `2bdfa79`,
  `nextest.toml` conflict kept both sides). Guard and doctor parity
  1692 passed, 6 skipped; hex lib and guard binaries 1005 passed after
  the merge. **G1.3 clause 7** reads `sh -c`, `bash -c`, `zsh -c`,
  `dash -c`, `ksh -c` and `eval` text to depth 3. It cannot stop a hook
  call built at run time: a variable or `$(...)` expansion, `{a,b}`
  brace forms, a script file the agent writes first and then runs, an
  interpreter other than a shell (`python3 -c`, `node -e`), or a
  `PATH`-shadowed binary; those stay asserted misses in
  `guard_rule_h.rs` and are the residual. **G1.4** measured the guard
  read cost per edit (release, best of five): 0 records 6.0 ms, 1,000
  88.5 ms, 5,000 405.7 ms, 5,000 plus 300 witness files 422 ms, about
  85 µs a record. Decision: bound it at `MAX_ENTRIES = 1024`
  directories in `hex/queue/`, past which an edit in a running queue
  loop is denied with a message that says to move settled directories
  out; no `queue prune` verb exists (would-be request). **G1.5**: a
  watchdog thread ends the process at `DEADLINE` = 8 s with one `deny`
  line on `PreToolUse`, nothing on `Stop`; a unit test asserts
  DEADLINE plus 1 s is at or below every `hook.toml` timeout (10 s
  today), so no `hook.toml` request to T8P1 is needed; lowering a
  timeout below 9 s needs DEADLINE lowered first. The seam is an
  environment variable that exists only under the `test-seams` feature
  (the `HEX_TEST_TOKEN_TTL_MS` precedent); shipped builds hold no code
  that reads it, and a test asserts it is ignored. Client behaviour on a
  hook timeout, from the research notes, not measured: Claude Code and
  Codex let the call go ahead, Copilot denies. Residual: a process
  start-up slower than the hook timeout. G1.4 also edited
  `guard/gate.rs` (G1's own file) to share `shell_texts`. **T5
  caa8d670** judged: a real bypass (`cd .git/hex && cat
  console/servers/*.json` reads the registration file); the loopback
  half is already denied by rule I clause 4. Decision: fix it in a new
  pipeline G2 (`guard/console.rs`), step G2.1. Open: the doctor's
  extension-manifest match (`com.anthropic.claude` prefix) is not
  checked against a real install.
- 2026-12-06 — R1.1 committed (`c9d447c`, 31 tests; 30 fail on the 501
  stub, the 31st checks only the 10 s default). R1.2 needs seams in D2's
  merged `control/`: the session client's raw call with headers and a
  deadline, the challenge-first socket open, `epoch()` and `server_id()`,
  and the table's `session_id` and stored `api.gate` with `Incompatible`
  state. Decision: a new step D2.3 in D2's pipeline adds them (lint
  refuses R1 listing D2's files), run before R1.2 and merged first. The
  relay's surface for wiring: `Relay::new(state, table, grants,
  settings)`, `Relay::router`, `drain`, `impl pair::Revoke`, trait
  `Grants` (O1's `hex_gs` store implements it); D1.3 builds one `Relay`
  and hands the same `Arc` to `Pairing` as its revoke. Assumed of M2: a
  successful input answers 200 with an ack body, a refusal an HTTP error
  object (policy 403), which the relay turns into an ack frame with
  `ok: false`, `outcome: not_applied`.


- 2026-12-06 — M2.1 (`f3533ea`, 37 tests) and M2.2 (`a3eae18`) committed,
  33 of 37 passing. Blocked on 3 delegation tests: T5's view, file and
  socket handlers are private to `console/http` and `console/ws`.
  Decision: a new step M4.3 in M4's pipeline (it owns `ws/`; the row
  gains `console/http/`, `views/shell.rs` and `console_relayed.rs`, which
  no other row lists) exposes `http::relayed`, and a new M2.3 nests it
  behind the bearer check. The 4th failure is a test defect: the bad id
  `..` never reaches the server, so M2.3 drops it. M2's input answer
  shape, which the relay now follows instead of the earlier assumption:
  200 with `{schema_version, type: "ack", re, ok: true, outcome:
  "applied"}`; a refusal is the same ack with `ok: false`, `outcome:
  "not_applied"` and `error: {class, retryable, message, hint?}` under
  the class's HTTP status (policy 403, unbound 409); an over-16 KiB body
  413 with the bare error object. Refusal slugs: the verify slugs plus
  `replay`, `not_input`, `malformed`. Open for M1: registration calls
  `input::arm(state, Link::new(secret, watch, client))`. Open for M3:
  `consent::receive` is still the stub (POST consent 503, 403 read-only).
  `gate/mod.rs`'s fallback calls `routes::unavailable`, now the
  dispatcher: renamed at M2's merge by the orchestrator.
- 2026-12-06 — D6 merged (D6.1 `b8f9404`, 35 tests, 32 seen failing on
  the stub; D6.2 `7eec9a2`; merge `12acb27`); hex-gate 229/229 after the
  merge. Gaps outside D6's files, each given a step: the control routes
  `pair`, `pair/confirm`, `unpair`, `key/reset` and a filled `status`
  (new D2.4); `daemon::start` and `daemon::stop` print their own result,
  so `start --json` and `stop --json` re-run the binary as a child for now
  (D1.3 returns the outcome, new D6.3 drops the child); `pair --manual`
  returns after printing the code (D6.3 adds the C-3319 `[y/N]` loop over
  a `pair/pending` long-poll that the record's control table lacks:
  amendment request). Error classes beyond the record's list:
  `invalid_input`, `policy`, `audit_fork` (also for an unparseable line
  or a gap), `audit_rewind`, `envelope_mismatch`, `envelope_missing`.
  `json_output_check.py` reads an error's class from `code` or `kind`,
  the record says `class`; its bare-invocation check expects exit 0, the
  record says 2: the test filters both (skill-side defects, would-be
  retro entries). The version command's protocol and `api_gate` ranges
  copy the daemon's private constants. D2.3 (in R1's hands) needs
  `futures-util` for the socket's `Stream` and `Sink`: added to the
  workspace (`4f75a19` on the d2 branch; MIT or Apache-2.0, already in
  the lock through tokio-tungstenite). Origin on the session socket is
  ADR 0033's `http://127.0.0.1:<port>`, not the plan's bare host form.
- 2026-12-06 — M4.3 merged (`c6f0bcc`, merge `ef9fc66`): `pub fn
  http::relayed(Arc<ConsoleState>) -> Router` (crate-public because the
  test crate calls it) serves the views, `/f/`, `/assets/` and `/ws/v1`
  with no cookie, Host or Origin check; the shell's body marker is
  swapped to `data-hex-gate="1" data-hex-credential="paired"`, a page
  without the marker is refused `internal`; relayed socket input is
  acked `policy`, `not_applied`. Loopback unchanged (console contract
  http, ws, views 114/114; lib `console::` 283/283). The shell's
  root-relative links stay right because the relay maps the session
  host's `/` to `/gate/v1/c/`; R1.2 tests it. D2.3 merged (`3dc1a3f`,
  `4f75a19`, `a469fc8`; merge `80ffe1a`): `get_raw`, `open_socket`
  (challenge first, Origin `http://127.0.0.1:<port>`), `session_id`,
  `Incompatible` for `api.gate` other than 1, which `Registry::session`
  still returns, so the relay checks `state_of`. hex-gate 236/236;
  `cargo shear` exit 0 with 21 redundant-ignore warnings (trimmed at
  integration).
- 2026-12-06 — M2 merged (M2.1 `f3533ea`, M2.2 `a3eae18`, M2.3
  `0bb61a5`; merge `6d361be`; orchestrator rename `9fe6644`:
  `routes::unavailable`, now the dispatcher, is `serve`).
  console_gate_input 37/37, console_relayed 7/7, console contract
  http and ws green after the merge. `c/<path>` and `c/ws/v1` call
  `http::relayed` through `Handler::call(any_service(..))` after an
  inline bearer check, the `/gate/v1/c` prefix stripped, Origin checked
  on `c/ws/v1` first. The identity proof is a hand-rolled HMAC-SHA256
  with RFC 4231 unit tests (`hmac` and `subtle` are not hex dependencies;
  decision: keep it, the vectors pin it; integration may swap in the
  crates). The traversal assertion now accepts 400 as well as 403 and
  404, because the console's file handler answers `invalid_input` for
  `/c/f/..%2f..`. Unnamed keys: subject answer `{schema_version, id,
  state, question}` (`question` base64url of the exact `question.json`
  bytes).
- 2026-12-06 — R1 merged (R1.1 `c9d447c`, R1.2 `8ff2283`; merge
  `5787b57`); hex-gate 271/271 after the merge. Relay p95 overhead
  0.13 ms over a direct `get_raw` (in-process, 300 requests against a
  `FakeSession`, p95 0.71 ms against 0.63 ms; target 5 ms), measured in
  a throwaway test, not a recorded gate: X1 re-measures through the
  daemon. Check order: draining 503, path 404, non-read 405, `hex_gs`
  401 (an HTML page back to the overview for `Accept: text/html`),
  unknown session 404, `Incompatible` 409. The relay forwards M2's ack
  under any status as a rebuilt ack frame with `re` set to the signed
  action id; a bare error object becomes `ok: false`, `not_applied`; any
  other answer an `unavailable` ack, outcome `unknown`. The `delivered`
  entry's reason is the session's error message cut to 120 characters,
  so session refusal messages must carry no agent text (would-be review
  check). Client frames that do not parse or carry an unknown type pass
  to the session as they are; the relayed socket acks them `policy`, so
  nothing unsigned applies. Frames over 16 KiB from the client or
  256 KiB from the session end the socket; session close codes outside
  1000, 1001 and 4000 to 4099 become 4101. `relay::router(state)` stays
  the 501 stub until D1.3 mounts `Relay::router`, which then drops
  contract.rs's relay claims and router.rs's
  `a_session_host_reaches_the_relay_not_the_gate_routes`.
- 2026-12-06 — O1 merged (O1.1 `2f1e7d9`, 24 tests; O1.2 `dbe036c`;
  orchestrator seam in the o1 branch: `SessionTable::rows` made public
  for the listing; merge `34dbe3f`; follow-up `ea9432e`). Decision:
  one `Grants`/`Grant`, the relay's; the overview re-exports it instead
  of defining its own. The dispatch tests in contract.rs and router.rs
  now expect the overview's 401 on `/`, `/ws/v1` and `/_gate/enter`
  instead of 501. hex-gate and hex-ui 321/321, `task web:check` green.
  Playwright did not run for the overview: the worker ran no browser
  engine (the pinned image was not used); the spec covers only the
  unwired page server's refusals, and the paired list, stream and
  `enter` flow wait for D1.3 and X1. Open for D1.3: `Pairing::authenticate`
  and `impl overview::Browsers for Pairing`; one `Arc<Overview>` mounting
  `router()` and `enter_router()`; `overview.changed()` after each
  `SessionTable::poll`; a composite `Revoke` (overview and relay) for
  `Pairing`; the `hex_gs` duplicate-cookie rule of `origin::Credentials`
  is not implemented by the overview. Open for integration: the
  overview's `allowed_next` copies the relay's path allowlist (one copy
  should be exported); `tests/overview.rs:926` holds a bare `/// S-3303.`
  comment the code-docs rule bans. Unnamed keys: `GET /api/v1/sessions`
  `{schema_version, sessions: [{server_id, session_id, worktree, state,
  total, decisions: [{id, class, title, created}]}]}`; stream frame
  `{schema_version, type: "sessions", sessions}`, closed 4103 on
  unpair; `POST /api/v1/enter` `{server_id, path?, nonce, signature}`
  answering `{url}` with `t` and `next`; `localhost` and
  `allowed_host` answer 409 on `/open` and `enter`; metas `hex-mode`,
  `hex-server`, `hex-path`. A ticket is spent by any redeem attempt.
- 2026-12-06 — C1.1 committed (`13f18fa`, `consent_click.rs`, 31 tests,
  all failing on the stub). C1.2 waits on D2.4's merge: the spine refuses
  a brief whose branch lacks D2's commits. Its seam requests are decided
  without widening `state.rs`: C1.3 takes concrete handles the way the
  relay and the overview do, `Arc<dyn overview::Browsers>` (now
  implemented by `Pairing`, orchestrator seam commit on the feature
  branch), `Arc<SessionTable>` for `client(server_id)`, `Arc<audit::Log>`
  for `sign_and_append` (signing and the chain position under one lock
  already exist there), and `control::Clock` for the 1,000 ms arm and
  the 10-minute nonce expiry. The wire contract C1.1's tests fix and no
  record spells out: meta `hex-display-nonce`; click body
  `{display_nonce, option, note?, device: {nonce, sig}}`, proof purpose
  `consent` over the display nonce, option and the note's SHA-256;
  refusal `{outcome: refused, reason}` with reasons `device_proof`,
  `display_nonce`, `too_early` (403), `stale`, `not_open` (409),
  `unknown_option` (400), each logged `refused`; unavailable 502. Open
  for integration: the origin layer logs no `refused` entry for a
  foreign Origin, which S-3305b asks for (C1.1 asserts the 403 only).
- 2026-12-06 — D2.4 merged (`846ce39`, `4ff0594`; merge `ac878c2`);
  hex-gate 320/320. Also added, by orchestrator decision: `POST
  /control/v1/drain` (it answered 501, and `start` replacing an older
  daemon uses it). Routes `pair`, `pair/pending` (25 s hold, `{ua,
  origin}` or 204), `pair/confirm`, `unpair`, `key/reset` (409 slug
  `confirm` on a wrong kid), `drain`, and a filled `status`. Unwired
  handles answer 503. D1.3 wires `Control::with_pairing(Arc<Pairing>)`,
  `with_keys(Arc<dyn KeyAdmin>)` (a daemon-side implementation that calls
  `sign::reset`, swaps the served signer, appends the key-reset entry
  and reads the trust, pin and audit head; `audit::Log` has no public
  head accessor yet) and `with_drain(DrainHook)` (it must return at
  once). `unpair` lists and then removes without one lock, so a pairing
  made between the two is ended but not reported (residual, low).
  Unnamed keys: `pair/pending`'s answer, `pair/confirm`'s
  `{schema_version}`, slugs `not_pending` and `confirm`, key reset's
  `{old_kid, kid, trust_seq}`.
- 2026-12-06 — G2 merged (G2.1 `0c181a2`, merge `cbe341f`); T5
  caa8d670 fixed. The commit also widens four of G1's `queue.rs` helpers
  (`command_texts`, `placed`, `reaches`, `pattern_in`) to `pub(super)`
  with no logic change; justified out-of-set (lint refuses G2 listing
  G1's file). Denied now: every word, `--opt=value` included, of the
  command and of nested `-c` text (depth 3), placed by a preceding `cd`,
  with `.`, `..`, `//` and case folded; a glob-free word reaching
  `hex/console`, or a glob that can match a run-file entry under it
  (`servers`, `sessions`, `inbox`, `witness`, `comments`,
  `gate-head.json`; the list mirrors `console/paths.rs`). Two of the
  step's four examples were already denied by the literal rule; the
  other two passed the guard on the old code. Residual, decided: a glob
  ending at the console directory itself (`ls .git/hex/cons*`, `rm -rf
  .git/hex/c*`) and a pattern led by `**` are not denied, because rule
  H's tests fix `cat .git/hex/c*/x` and `**/*.rs` as passing; the first
  lists names or destroys state, it reads no token. Variables, `$(...)`
  and braces stay misses, as in rule H. Guard binaries and lib 998
  passed; guard parity 1692 passed, 6 skipped.
- 2026-12-06 — C1 merged (C1.1 `13f18fa`, rewritten to the decided
  handles in `9f6e47c`; C1.2 `17d4383`; C1.3 `ab7270c`; merge `6d5d205`).
  consent_click 33/33, contract and lib green; `confirm-view.gate.ts` 27
  tests passed in Chromium, Firefox and WebKit in the pinned image with
  a temporary page-server and asset-route patch, reverted (saved under
  `.git/hex/scratch/`; D3.3 and D1.3 make it unnecessary). Approve to
  applied p95 116 ms (p50 72 ms), 40 clicks in process, debug build,
  browser time excluded; target 300 ms. Decisions in the page: Enter or
  Space after arming approves; a DOM change the page script did not make
  disarms for good; Deny sends nothing. Open: the signed `repo_id` comes
  from the record's worktree `.git` on disk, because the session table
  keeps no `common_dir` (shortcut comment in `click.rs`; D1.3 or
  integration adds `SessionTable::common_dir`). Unnamed: slug
  `unshowable` (422); a session error class becomes the `delivered`
  reason, cut to `[a-z0-9_]{1,32}`; DOM ids.
- 2026-12-06 — M1 merged (M1.1 `42984fe`, M1.2 `50419e3`, `24dadf2`;
  merge `363425f`); console_gate_register 26/26. The 13-value `/healthz`
  reason enum matches the record. Reason mapping the record leaves open:
  an unreachable start or bad JSON is `ocx_failed`, draining or an
  unreadable `gate.json` `not_running`, a protocol or `api_gate` range
  without 1 `incompatible`. The real-daemon test needs a fresh
  `hex-gate` binary: it failed on a stale one and passed after `cargo
  build -p hex-gate`; the integration gate builds it first. Checked with
  a logging fake `ocx` first on `PATH`: the whole hex suite (2245 tests)
  ran the production start command once, so a run on a machine with
  `ocx` makes one real `ocx package exec` call (would-be fix: the test
  sets `HEX_GATE_INVOCATION`). Open for integration: `hello` is verified
  in `register.rs` because `gate::verify` has no `hello` mode;
  `console.gate` is read by scanning Preferences (no config vocabulary
  key); registration polls the registration file for `initialize` every
  100 ms.
- 2026-12-06 — M3.1 committed (`4a798a8`, 32 tests). M3.2's seams by
  orchestrator commit `e30d626`: `consent::receive` takes the session
  link and returns the verdict; the route answers the record's
  `{outcome, reason}` with 200 for both outcomes instead of a 403
  `policy` body (record wins, adr_0031 C-3108, adr_0033 C-3311);
  `Link::with_watch`, clock and nonce store lent to the receipt;
  `Watch::paths`. Decided: the consent envelope file and
  `signature.record_id` use the decision id as L4's code does; adr_0031
  C-3108 says `<record id>` (wording mismatch for the owner).
  `gate-head.json` `{schema_version, seq, head}`, 0600, under
  `<common>/hex/console/` (unnamed key `schema_version`).
- 2026-12-06 — L3 merged (L3.1 `a727820`, merge `41cc993`;
  orchestrator `861a395` drops `gate_contract.rs`'s filled stub claim and
  keeps its help check). consent_verbs 45/45. The worker wrote the code
  before running the tests; the 45 tests were not seen failing one by one
  (the stub answered exit 2 to every call, so all would have failed;
  recorded, not re-run). Decisions: `<record id>` is the queue record id
  (L4 requires `signature.record_id` to equal the decision id); verify
  reads the audit log from line 1, not from `gate-head.json` (shortcut
  comment); a `gate::verify` `binding_mismatch` with nothing bound maps
  to `kid_mismatch`. Unnamed keys: `error` on exit 1, reason
  `log_unreadable`; log `entries`, `since`, `short_dwell`, per-entry
  `flags`. **Finding (security, medium):** L4's `verify_consent` accepts
  a `presence: uv` envelope; new step L4.4.
- 2026-12-06 — M3 merged (M3.1 `4a798a8`, M3.2 `b2281aa`; merge
  `93b7a45`); console gate consent and input, queue answers and
  consent verbs 170/170. Receipt order: live verify and the trust watch;
  `uv` `unsupported_version`; the decision exists (`binding_mismatch`);
  nonce (`replay`); note hash (`note_mismatch`); subject hash (`stale`);
  answer present (`replay`); state (`not_open`); audit check and head
  (`audit_fork`, `not_logged`); inbox room; envelope stored;
  `queue::answer_in` (`answer_refused`); inbox item with credential
  `signed`. A refusal answers 200 `{outcome: refused, reason}`; only an
  unbound session, an unreadable log or a corrupt `gate-head.json`
  answers 503. Decided: one process-wide lock serialises every receipt
  (simpler than per record; receipts are human-paced); a refused receipt
  spends its nonce; the audit dir is the trust file's directory; the
  head never moves back. Coined slugs: `answer_refused`, `malformed`.
  Review point: an option the record does not list is refused by
  `queue::answer_in` after the envelope file is stored, so a refused
  envelope stays on disk.
- 2026-12-06 — K1 merged (K1.1 `c8c8b09`, merge `ccf91ac`); packaging
  8/8, actionlint and zizmor (offline) clean. `release-ocx.yml` runs a
  two-row matrix (`hex/core`, `hex/gate`, `fail-fast: false`) with the
  same signing identity, registry, platforms and announce flow; a new
  step refuses a version already on GHCR (HEAD on the manifest: 200
  fails, 404 continues, anything else fails closed) for both rows, so
  the existing hex package can no longer be re-pushed over a published
  version (the step asked for it; noted for the owner). The smoke runs
  `<binary> version --json`, and for hex-gate `start`, `status`, `stop`.
  Not verified: the refusal step against a live registry (nothing was
  run or dispatched). Owner action before the first gate release: the
  `hex/gate` index claim with `publishers` in `ocx-sh/index`.
  Re-dispatching for an old tag fails the gate row only.
- 2026-12-06 — L4.4 merged (`a12d647`, merge `4fd723c`): the queue
  refuses a consent body whose `presence` is not `click`,
  `unsupported_version`, no answer written; the test forged a signed
  `uv` envelope and saw it accepted on the old code. Queue answer tests
  65/65. D3.3 merged (`8f4e750`, merge `976a28d`): the gate host serves
  only the current hashed `hex_ui` asset URL (200, content type,
  `immutable`, `nosniff`); stale, missing or bare paths 404; the
  session-host test passed on the old code too (asserts nothing served).
  Integration trim `2328bc6`: hex-gate drops `tokio-util` and `ulid`
  (unused; it calls `hex::ulid`) and its whole cargo-shear ignore list
  (20 entries redundant); hex drops `base64` from its list; contract.rs
  drops the asset-route stub claim. `cargo shear` clean, `cargo deny
  check` ok, workspace clippy clean, hex-gate 366/366.
- 2026-12-06 — D1.3 merged (`58250ba` tests, seen 6 of 7 failing on the
  old code; `574b601`; merge `c8249f5`); hex-gate 377/377, shear and
  workspace clippy clean. One `SessionTable`, `Pairing`, `Overview`,
  `Relay` and `Consent`; `GateState.pairings` is the mounted `Pairing`;
  a late-bound composite `Revoke` (overview and relay); `router::mount`
  puts every real router behind `origin::checked` once, around the whole
  host dispatch, while `build()` keeps the stubs (so contract.rs is
  unchanged); a `Credentials` adapter gives `origin` the `hex_gate` and
  `hex_gs` duplicate-cookie rule. Control gets `with_pairing`,
  `with_keys` (`DaemonKeys`: `sign::reset`, swap of a now swappable
  signer, a `rotate` entry `{kind: reset, kid, prev_kid, trust_seq}`)
  and `with_drain`. The upkeep task (knob `HEX_GATE_POLL_MS`, debug
  builds, default 5 s) polls the session table, refreshes the overview
  and runs `on_summaries`, `maintain`, `stalled`; its first pass is the
  start-up pairing offer. `start_outcome` and `stop_outcome` return the
  outcome; the printing `start` and `stop` stay for the CLI until D6.3.
  Findings: (1) `gate.json` `paired` is written once at start, so
  `/healthz` says `not_paired` after a pairing: new step D1.4. (2) The
  daemon's own `/control/v1/drain` answers before Control's, so
  `with_drain` is wired but unreached; the relay drains in the daemon's
  `drain()` (no behaviour gap; review point). (3) `audit::Log` has no
  public head accessor; `DaemonKeys` reads the last complete line of the
  newest audit file. (4) Session-host GETs carrying `Sec-Fetch-Site:
  cross-site` pass the shell; the relay still needs `hex_gs`, a
  `SameSite=Strict` cookie a cross-site request does not carry (review
  point). Spine friction: `worktree reap` deleted the d1 worktree and its
  branch twice while the worker ran, because a branch with no commits
  yet looks landed; the worker committed the tests first to keep it.
- 2026-12-06 — D1.4 merged (`9ee1ee9` test, timed out on the old code;
  `f9870f3`; merge `2043a81`): the upkeep pass rewrites `gate.json` through
  the durable writer when `Pairing::paired()` changes, and the drain
  marks it with the live value; wiring 8/8. D6.3 merged (`69440f4`,
  merge `0b9cca7`; orchestrator `refactor` drops the daemon's printing
  `start` and `stop`): the CLI prints `start_outcome` and `stop_outcome`
  itself, the child re-run is gone; `pair --manual` long-polls
  `pair/pending` (13 polls, about 5 minutes), asks `[y/N]`, posts
  `pair/confirm`; no terminal exits 2, a refusal 1 (`policy`), an
  expired code 3 (`timeout`); the offer text goes to stderr under
  `--json`. hex-gate 385/385. The `pair --manual` client loop is tested
  with injected stdin and the daemon routes separately, not through the
  binary end to end (X1.3's manual-pairing spec covers it). D6.3's
  start and stop test passes on the old code too (behaviour kept, only
  the mechanism changed).
- 2026-12-06 — X1.1 and X1.2 merged (`8f557f1`, `7013d62`, `dc2750e`;
  merge `f7e3e34`), X1.3 and X1.4 to follow. e2e_sessions 8 passed,
  threat_injection 3, threat_other_user 2 with docker; first-use spec 2
  passed in Chromium in the pinned image, the manual-pairing negative
  control skipped until D6.3 reached its branch. **Product bugs the
  suite found:** (1) the relay looks a session up by the lower-cased
  host label while the table is keyed by the upper-case ULID, so no
  relayed request reaches a real session; the in-process relay tests
  used upper-case hosts and missed it. New step R1.3. (2) `gate.json`
  keeps the pre-reset `kid` after `key reset`, so a later session cannot
  register. New step D1.5. Four e2e tests and one threat test are
  ignored with those reasons until the fixes merge. Other findings: no
  overview link leads to `/confirm/<sid>/<decision>` and the confirm view
  has no select control, so the spec's "select and Approve" is one
  Approve click (UX gap for review); the session page never emits
  `data-fallback` (known gap); the gate config dir is
  `<XDG_CONFIG_HOME>/hex`; two daemons from X1.1 runs were left holding
  7741 and were killed by pid (a test leaks a daemon; fixed in X1.3).
- 2026-12-06 — Security review, call 1 (range `78fd5c3..HEAD` at
  `91fb41e`, T7b paths). Reviewer seat (focus security): needs work,
  0 Block, 1 High, 7 Warn, 5 Suggest; it planted no edits, so its
  threat-row mapping is by name. Cross-model adversary (`nox-review`,
  codex 0.172.0): the full range exceeded codex's 1,048,576-character
  input (7.8 M), so it ran on two path slices (hex-gate sources plus the
  release workflow, 508 k; session side, queue, guard and gate pages,
  303 k): needs attention. Its two Block findings (a missing manifest,
  unwired modules) are artifacts of the slices; its `prev` clash in the
  reset entry is false (`RotateEntry` writes `prev_kid`). Kept, as fix
  round 1, each a step with a test first: T7P1.4 (nox A4 unpair save
  error ignored, nox B4 failed pairing overwrites the device key,
  reviewer F5 limiter burnable by the auto form, F13 prompt controls);
  D2.5 (nox A3 and F10 challenge and bearer on separate connections, F7
  server id case at registration); R1.4 (F6 relayed input flood); C1.4
  (F8 invisible characters); M2.4 (F9 nonce window 65 s under a 120 s
  acceptance window); L4.5 (nox B2 queue recheck drops the session
  binding, nox B1 reopened decision cannot take a fresh answer); M3.3
  (nox B1 receipt side); G1.6 (F3 launchers around `hex hook`); G2.2 (F4
  recursive search or copy from an ancestor); K1.2 (F1 High: the gate
  row pushes with hex's SBOM path; F2 provenance check). nox A2 (stale
  kid rewritten by upkeep) went into D1.5. Recorded, not fixed: nox A5
  (`audit verify --repo` expects every repository's receipts; Warn,
  would-be issue), F11 (CLI control calls skip `hello`; same-user,
  token file 0600), F12 (`audit.head` refreshed at drain only, as the
  ADR specifies).
- 2026-12-06 — R1.3 merged (`a8dbfed`, merge `c7a94a6`): the relay upper-cases
  a ULID label before its grant, state and client lookups; the mixed-case
  test failed on the old code. Decided: a label that is not a ULID passes
  unchanged (it cannot match a real session, which registers a ULID; a
  strict 404 would move about 98 relay tests off ids like `srv-a`); D2.5
  instead refuses a case-folded duplicate and non-label characters at
  registration (step text amended). The overview's `/open` and `enter`
  and the consent view's `<sid>` compare ids case-sensitively; their ids
  come from upper-case links, so only a hand-typed lower-case id misses
  (Suggest, recorded). D1.5 merged (`35da84f`, merge `8260c1c`): reset
  rewrites `gate.json` with the new kid at once, and upkeep and drain
  take the kid from the served signer (nox A2); the test fails on the old
  code and again with the upkeep change reverted. Residual: reset reads
  and rewrites `gate.json`, so a pairing change in that instant can be
  overwritten until the next upkeep pass. hex-gate 400 passed, 7 skipped
  (docker and browser tests). The previously ignored e2e tests now pass
  with `--run-ignored all` except two that X1 re-decides: a clean session
  exit closes the browser socket 4010 (the session's own code, sent
  before it unregisters) where the test expects 4101; and the
  authored-approve threat test sees the relayed socket answer `ok: true`
  to a press, because relayed input is now delivered with credential
  `paired`; the test must assert that the press cannot release a
  `one_way` decision (adr_0031: `paired` on `one_way` is refused), not
  that every input fails.
- 2026-12-06 — Fix round 1, session side, merged: L4.5 (`82a1397` tests,
  7 failing on the old code; `086fd5e`; merge `96ed125`), M3.3 (`dcde80f`,
  failing with `replay`; `718e39e`; merge `d46933c`), M2.4 (`b9d1100`, both
  tests failing; `65ddae5`; merge `96ead12`). Whole hex suite 2338 passed,
  16 skipped. Decisions: the queue's recheck of a signed answer binds the
  goal session; an unreadable session file or a missing id fails closed
  (`no_session`, the reader parks the answer), stricter than `hex consent
  verify`, which skips the session check when the session is unreadable
  (Warn, recorded for review). A reopened decision (a standing answer the
  fold ignores, state not terminal) takes a fresh answer; the old one is
  kept as `answer.superseded-<ulid>.json` (append-only kept) and
  `answer.json` is replaced through `RunDir::replace`; a counted answer
  still refuses `replay`. The receipt reads the folded view; a retained
  answer on a withdrawn, applied or superseded record is now `not_open`
  instead of `replay`. The input nonce window is 125 s (skew 60, life 60,
  margin 5), a literal mirrored from `gate::verify`'s private constants
  and tied by a test; `nonce_within_65s_refused` became
  `nonce_within_125s_refused` (contract change, not a weakened test).
  Record amendments for the owner: C-3343 and C-017's 65 s; adr_0032
  C-3220's "first answer stands" gains the superseded one-way answer.
- 2026-12-06 — X1 progress merged (`42280e0` leak fix, `a570c7d`,
  `c95dbf4`; merge `8dac49e`). The leaked daemons: a session restarts
  a killed daemon at its next heartbeat, and `threat_injection` dropped
  its rig before its session; fixed by dropping the session first. The
  authored-approve threat test now asserts that a relayed press is acked
  but a `one_way` answer is refused `policy`, nothing is stored, signed
  or verifiable (adr_0031 refuses `paired` on `one_way`). Decided: the
  clean-exit close code follows adr_0033 C-3316 (session codes 4000 to
  4099 pass through; 4010 is the session's terminal shutdown code),
  against S-3310a's 4101; the test accepts either terminal code, then a
  404 (record conflict for the owner). first-use spec in the pinned
  image: Chromium 3/3; Firefox fails the main flow (the Approve click is
  not counted with a persistent profile), WebKit fails the main flow and
  the manual control (cause not found); left red, bounded retry in X1.
  `pair --manual` refuses a non-terminal stdin, so the specs drive it
  through `script -qefc` (a pty). New intermittent failure, about 1 run
  in 3 after the daemon merges: `a_session_that_exits_cleanly_unregisters_and_leaves_the_overview`
  (the row never leaves the overview within 30 s); sent to a separate
  diagnosis. The spine refused X1.3's brief because C1.4 sits in an
  unmerged branch; decided: X1.3 and X1.4 run without the brief, with
  `Hex-Step` trailers.


- 2026-12-06, disk: the coordinator cleared the main checkout's dev
  build cache (free space had fallen to 51 GB) and asked to remove
  merged worktrees. Question: which T7b worktrees can go now? Evidence:
  every one (c1, d2, g1, g2, k1, r1, t7p1, x1) belongs to a running
  fix or X1 worker; `df -h /` shows 140 GB free. Decided: none is
  removed now; each goes, branch and all, at its merge. From now on no
  cargo command runs in the main checkout. Workers build and test only
  in their own worktree and delete its `target/` when done. Merge
  verification and the integration gate run in a dedicated worktree
  `.agents/worktrees/integ` at the feature head. All four running
  workers were told.

- 2026-12-06, the unregister flake: question: why does
  `a_session_that_exits_cleanly_unregisters_and_leaves_the_overview`
  fail about one run in three? Evidence (diagnosis worker, trace
  probes, 8 of 20 failures under CPU load): `register::spawn` drops
  the registration task's handle, `server::run` returns about 0.3 ms
  after the cancel, and process exit kills the unregister POST before
  it is written, so the row stays until the 150 s TTL. The daemon side
  is clean. Decided: a product bug in the session half. New step M1.3
  (M1 row widened by `server.rs`) awaits the task inside the existing
  1.5 s `SHUTDOWN` bound, with a stub-server test that fails without
  load on the old code.

- 2026-12-06, daemon-side fix round 1 returned: K1.2 32d3b17, C1.4
  40181be, D2.5 977671a, R1.4 85dcf36, T7P1.4 095692b. Three
  decisions. (a) T7P1.4 makes `Pairing::unpair` return `Result`, which
  needs `control/routes.rs` and the overview and relay tests, outside
  the step's files. Decided: the orchestrator commits them on the t7p1
  branch (4ca6139, `Hex-Step: T7P1.4`), since the owning pipelines are
  merged and the change is the caller half of the same fix. (b) D2.5
  landed only the DNS-label `server_id` charset and the
  case-insensitive duplicate refusal. F10 (challenge and bearer on one
  connection) needs the session server to keep a connection alive,
  and it closes after one request (`console/http/conn.rs`); the
  rewrite broke six real-session tests. Decided: F10 stays a recorded
  Suggest residual for a later track. The client patch is kept under
  `.git/hex/scratch/plan-hex-web-console-t7-gate/`. (c) The worker saw
  two hex-gate tests red on its old base
  (`a_signed_answer_goes_from_the_click_to_hex_consent_verify_exit_0`,
  `no_route_signs_supplied_bytes`). Decided: the merged result is
  judged in the integration worktree, not on the worker's base. Merge
  verification runs in `.agents/worktrees/integ` on branch
  `hex/t7-integ`; the feature branch fast-forwards to it when green.

- 2026-12-06, integration check of fix round 1 (integ 3d699b1..e20095f,
  then G1.6 and G2.2 at 1345183): hex-gate 414 run, 410 passed, 4
  failed, clippy and fmt clean. The same four fail on the pre-merge
  head 641dde9, so fix round 1 did not cause them. (a)
  `the_sweep_lists_every_route_the_sources_register`: the console now
  serves `/records` (T10P1 merge 490c189), which the threat sweep does
  not send to. Decided: add `/records` to the sweep once X1 is merged.
  (b) `a_signed_answer_goes_from_the_click_to_hex_consent_verify_exit_0`,
  `a_session_started_after_a_key_reset_takes_the_new_key` and
  `no_route_signs_supplied_bytes`: an armed honest click gets
  `{"outcome":"refused","reason":"answer_refused"}` from the session's
  `answer_in` (console/gate/consent.rs). This is a product regression
  from a session-side merge after the last green real-daemon run; the
  session-side fixes were gated on the hex suite alone. Decided: new
  step M3.4 diagnoses and fixes it in worktree m3b from `hex/t7-integ`,
  test first. G2.2's parity failure (the oracle pins `grep -r 'git
  push' .` as allowed) is settled by d8a11aa: both catalogues now use
  `--exclude-dir=.git`. The Rust guard is now stricter than the Python
  oracle for a plain recursive grep of the work tree; that gap is a
  would-be issue for the spine.

- 2026-12-06, M3.4 diagnosis: question: is the `answer_refused` on an
  honest click a product regression? Evidence: the refusal is
  `no_session` from `verify_consent` (queue/answer.rs), added by L4.5
  (086fd5e), which binds a signed answer to the goal session's
  `session_id` and fails closed without one; the three real-daemon
  tests write no `goal-session.json`, and production cannot raise a
  decision outside a goal session (`queue/check.rs`: "no goal session
  is running, so no decision can be raised"). A probe adding a goal
  session to the first test turned it green. Decided: the refusal is
  right and the fixtures are stale; M3.4 closes with no code change,
  and new step X1.5 (X1's files) fixes the fixtures and adds `/records`
  to the sweep. A distinct refusal slug for a missing or foreign goal
  session (today only `answer_refused`) is recorded as a Suggest
  residual, not built.

- 2026-12-06, merged fix round 1 and M1.3 via the integration worktree
  (86fb6b2). Gates in `.agents/worktrees/integ` at 7039c4a: fmt
  clean; clippy -D warnings clean (hex, hex-gate, hex-testkit); hex
  2396 passed, 49 skipped; hex-gate (before G1.6, G2.2, M1.3) 414 run,
  410 passed, the 4 known reds X1.5 fixes; guard parity: parity_guard
  2 of 2, pytest 1692 passed, 1 failed, 6 skipped (persistent venv).
  The one pytest red, `test_vendored_state_is_byte_identical`, is
  foreign: 1de281d (another track, via the T10P1 merge 490c189)
  changed `hexlib/state.py` without recopying `hex/hex-guard/hexstate.py`.
  Decided: not fixed here (hex/ spine text is not this track's); it
  goes in the report.

- 2026-12-06, X1 returned and merged into the integration worktree
  (6197310): X1.3 3cfa222 (manual pairing, hostile page, hostile
  content; 18 of 18 in three engines), X1.4 39f239c (`gate-ci.yml`:
  SHA pins, `permissions: {}`, actionlint and offline zizmor clean;
  never dispatched), X1.5 1d6212d plus a084250 (goal-session
  fixtures; the sweep sends to `/records`). The probe skeleton and
  specs are deleted (6c36b87); `results/` stays. Three findings. (a)
  The pinned WebKit aborts the browser when the file pairing page
  posts its form to the gate, whose answer carries
  `Cross-Origin-Opener-Policy: same-origin`; without the header, or
  posted from `about:blank`, it pairs. Decided: the WebKit pairing step
  posts from `about:blank` (ba65877) so the suite runs; the crash is a
  would-be issue, real Safari unchecked. (b) Firefox fails the
  first-use one-click test (8 of 9 first-use runs); a bounded retry
  did not fix it. Decided: step X1.6 diagnoses it with a trace; no
  skip, no loosened assertion. (c) Under `Cross-Origin-Resource-Policy:
  same-origin` a cross-origin read is unobservable in Chromium and
  WebKit, so the hostile-page spec asserts 403 on real cross-site form
  posts and navigations; a read from a sibling session host gets 401.

- 2026-12-06, merged X1.3, X1.4, X1.5 and the probe deletion via the
  integration worktree (e719b63). Gates at a084250: fmt clean;
  workspace clippy -D warnings clean; hex-gate 415 run, 415 passed, 2
  skipped (the four earlier reds are gone). `task rust:verify` runs
  next in the integration worktree.

- 2026-12-06, X1.6 (3768c3a, merged into the integration worktree at
  19f6d07): Firefox's first-use failure is a harness artifact. The
  persistent profile's own window gets a real `focus` event on the
  first press, and the confirm page's intended disarm-on-focus drops
  the click; first-use now opens a new page, and the assertion is
  unchanged. First-use passes in three engines. The full gate e2e run
  showed a second gap: `confirm-view.gate.ts` fails all 27 tests in
  every engine (57 passed, 81 failed), because `examples/pages.rs`
  never got the `HEX_GATE_PAGES_SUBJECTS` contract. The C1 entry
  expected D3.3 and D1.3 to make C1's reverted page-server patch
  unnecessary; that was wrong for the subjects half. Decided: step C1.5
  ports the pages half of the patch; the asset half is obsolete.

- 2026-12-06, integration gate (part) in `.agents/worktrees/integ`:
  `task rust:verify` at 022be15: fmt, clippy, ratchet, workspace
  nextest 3016 passed and 44 skipped, deny ok (advisories, bans,
  licenses, sources), shear with only T10P1's empty and unlinked file
  warnings, suppressions 6 of ceiling 6, then parity red on the foreign
  vendored-state drift. Two decisions. (a) The suppression ratchet read
  7 over a ceiling of 6; the pairing router's `needless_pass_by_value`
  suppression went by making it borrow the state (022be15); the
  ceiling was not raised. (b) The vendored-state drift (1de281d, another
  track) blocked both `rust:verify` parity and `hex:verify`. Decided:
  recopy `hexlib/state.py` to `hex/hex-guard/hexstate.py` (c621967),
  the exact copy the test demands; vendored code, not skill text. After
  it, at c621967: parity 34 passed plus pytest 1693 passed, 6 skipped;
  `dist plan` ok; `task hex:verify` green (spine pytest 1699 passed,
  retro 225 passed, selftest ok, kb lint 0/0, lychee 0 errors; persistent
  venv under the session scratch, as recorded before). Merged as
  the integration head above.

- 2026-12-06, disk (coordinator, free space 77 GB): the integration
  worktree held 61 GB of `target/`. Done: its `target/debug/incremental`
  and `target/debug/build` removed (now 2.5 GB, 161 GB free). Decided:
  one build tree per gate (`rust:verify` and `hex:verify` share the
  integration worktree); the integration worktree and its branch go
  right after their last merge, once no worker uses them (the
  transcript and the security re-validation use it now). Every worker
  was told again to wait for background commands only through their
  completion notice, never with `pgrep -f`; the worker rules carry it.

- 2026-12-06, C1.5 merged (4aa5134, merge ca47fc7; only
  `examples/pages.rs`, the real `Consent` module behind `router::mount`,
  no `mem::forget`, no new suppression). `gate-e2e.sh`, whole suite in
  the pinned image: 46 tests per engine; first run Chromium 46/46,
  WebKit 46/46, Firefox 43/46; the three Firefox failures (a 30 s
  `page.goto` on a cold start, an opener stub timeout, a page setup
  timeout) came at load 60 to 75 and pass when rerun alone at load
  11, so 138 of 138. Confirm-view 27 of 27 in three engines. Decided:
  the Firefox timeouts are load flakes, not defects; recorded, not
  retried further.

- 2026-12-06, security review call 2 (re-validation at 4900e49, read
  only): every Block and High finding is fixed or not a defect (the two
  nox Blocks and the release-metadata High are slice artifacts); F2 to
  F9 and F13 fixed, F3 and F4 partially by design (launcher allowlist;
  glob operands a pinned miss); no new Block or High. F10 / nox-a
  "identity on a different connection": deferral confirmed, rated
  Suggest (same-user swap is adr_0033 residual; a cross-user rebind of
  the session's loopback port gains only a dead session's bearer).
  Recorded residuals, not fixed in this track: a failed audit append
  after a key swap leaves no rotate entry (Warn); `release-ocx.yml`
  attestation check names the workflow but no ref (`--source-ref`
  later; needs repo write); launchers outside the allowlist (`setsid`,
  `stdbuf`, `flock`, `taskset`, `chrt`); U+206A to U+206F, U+2800 and
  U+FFF9 to U+FFFB pass the confirm and terminal sanitisers (cosmetic:
  the human signs a hash of the exact bytes); the pairing expiry path
  ignores a save error (no security effect); no route-level test pins
  the unpair 503; an ambiguous pairing finish needs a re-pair. Process
  gap: the daemon-side fix round (K1.2, C1.4, D2.5, R1.4, T7P1.4, G1.6,
  G2.2) landed test and fix in one commit each; its worker reported
  seen-failing runs for R1.4 (flood test, 22 s), T7P1.4 (failed-finish
  spec in three engines), G1.6 (`rule_i_clause_7_launchers`) and G2.2
  (two deny tests), and none for K1.2, C1.4 and D2.5. Decided: accepted;
  by reading, those tests cannot pass on the old code (the reviewer's
  verdict), and re-running old code costs a rebuild per step.

- 2026-12-06, NFRs and the worked transcript (release build of the
  feature head at 4900e49, throwaway repo under `/dev/shm`, no live
  session, nothing committed). Warm `hex-gate start`: 29, 30, 29, 29,
  30 ms, median 29 ms (target 1 s). Idle resident memory after 10 s:
  8.4 to 8.6 MB with no session, 8.5 MB with one session and one
  pairing (target 30 MB). With the earlier figures (sign plus append
  p95 12.5 ms of 20; relay p95 overhead 0.13 ms of 5; Approve to
  applied p95 116 ms of 300), every adr_0033 and adr_0031 NFR is met
  on Linux. The transcript ran start, manual pairing (an HTTP client
  with a P-256 device key standing in for the browser), a `one_way`
  decision refused `not_witnessed` for a typed answer and accepted
  after a `UserPromptSubmit` witness, a signed click `applied` with
  `hex consent verify` exit 0, rule I clause 7 denying a forged `hex
  hook` call (plain and `nohup sh -c`), and stop. Stand-ins: the goal
  session file written by hand; an `ocx` shim, since a release `hex mcp`
  starts the daemon through `ocx package exec`. One Suggest residual:
  a config-side `gate-pin.json` that outlives the state directory
  brings the daemon up with `key: missing`, and nothing names the stale
  pin as the cause.

- 2026-12-06, `/hex-review` call 1, round 1 (tier high, panel; ledger
  `t7b-gate`; range 78fd5c3..8a4be55, T7b paths only, the rest is
  other tracks'). Seats: daemon, pairing, consent, guard-e2e, seams
  (convergence: 8 gaps, every other contract and Security-table id maps
  to a non-ignored test). 10 gate findings (test-weakened) are false
  positives: iterator `.skip(1)` read as a skip marker (retro entry
  captured), other tracks' specs, and the intended live probe. 54 seat
  findings: 11 high, 29 warn, 14 suggest. Adversary: not run in this
  call; the security step's cross-model pass (nox, two path slices of
  the same range) ran, and call 2 re-validated it. Decided: fix 25
  (steps RV1.1 to RV1.4), defer 14 with reasons, report suggests.
  Deferred: the 401 page's renew button and renew-by-proof script
  (C-3317; server side exists, the overview now re-issues the cookie
  daily; a T8 or follow-up item); relay delivery blocking a revoke up
  to 10 s; a revoke racing a ticket or grant mint; a reopened answer
  written by two writers at once (last wins); `gate-head.json` advanced
  by two sessions without a file lock; `repo_id` from the record's
  worktree (the logged shortcut); idle drain with a pending pairing
  (a manual code lives 5 min, under the 15 min idle); the 6 s drain
  versus C-3306's 5 s; a torn audit tail has no repair (owner policy);
  `already_running` versus C-3305's `already`; C-3345's queue bounds
  versus the send deadline (amendment); no behavioural test of the
  drain abort; no genesis `rotate` entry (C-3330); offline key reset
  without the lock or a `rotate` entry. The Security tests table's
  nonce test id renamed to `nonce_within_125s_refused` (line-neutral).

- 2026-12-06, RV1.1 and RV1.2 merged (3dbffee, 8b06687). RV1.1: the
  stub-phase CLI test deleted (it bound the real port when XDG dirs
  resolve); the daemon serves the control drain (200 with the C-3310
  body; `drain_route` and `Shared::refusal` removed); stale `gate.json`
  and `control.token` removed after the lock; the idle watch counts the
  session table; `refuse_conflict` appends off the async workers.
  Seen failing: the drain body (202 against 200) and the dead daemon's
  `gate.json`. hex-gate 415 of 415. RV1.2: the overview index and
  `/open` re-issue `hex_gate`; a client frame that is neither read nor
  input closes 1008 and reaches nothing; a cross-origin consent click
  logs `refused {route, reason: cross_origin}`; the page runtime stops
  on 4101, 4103 and 4104 (4104 shows a message rather than
  redirecting); assets rebuilt, which also refreshes another track's
  stale `hex.css` and `hex.js`. Each fix had a test seen failing first.
  hex-gate 417 of 417, `web:check` and `web:drift:assets` green.
  Decided: the reason slug `cross_origin` and the three close-code
  wordings (unnamed in the records; listed for the owner).

- 2026-12-06, machine protection (coordinator, binding until lifted):
  the owner's SSH login failed under I/O stall (io PSI avg10 near 97).
  From now on, one cargo command of this track runs at a time, and I
  hand out the build slot. Before each cargo command, the io PSI
  `avg10` must be at most 50; otherwise wait, at most 10 minutes. New
  worktrees build with `CARGO_PROFILE_DEV_DEBUG=0`. A merged worktree
  is removed at once. No browser container runs during cargo. Passed to
  RV1.3 and RV1.4 in one line each, and added to the worker rules. The
  slot went to RV1.4. RV1.3 stopped its confirm-view e2e run and
  queues for the slot. The integ worktree and `hex/t7-integ` were
  removed; nothing was unmerged.

- 2026-12-06, docker incident rule (coordinator, binding): another
  track's worker stopped every container on the host and locked the
  owner out. From now on, no docker command selects containers beyond
  our own names or ids, and no prune runs. Every container gets `--rm`
  and a `t7-` prefix. The owner's proxy, cache and monitoring
  containers and networks stay untouched, and nothing binds port 80 or
  443. Passed to RV1.3 and RV1.4, and added to the worker rules. I
  audited this track's code: there is no broad selection and no prune.
  `gate-e2e.sh` runs `--rm --name hex-gate-e2e-$$` and removes only
  that name. The `origin.rs` and `threat_other_user.rs` containers run
  with `--rm` and are unnamed. Question: do the committed names need
  the `t7-` prefix? Decided no. The prefix rule covers containers
  started by hand. These names are unique, owned and stopped by exact
  name, so no code change.

- 2026-12-06, RV1.4 merged (e958fe6; fxs worktree and branch removed).
  The `console.gate: off` preference is parsed as YAML: block, flow
  and bool forms, and a blank line or comment no longer hides it.
  `hex consent verify` refuses a goal session with no id as
  `wrong_session`, and its fix text names `hex/goal-session.json`. A
  failed announcement still applies the answered decision, with a
  warning logged. The session body cap for input and consent is now
  24 KiB, which leaves room for the envelope. The hex-gate subject
  check and the prompt now share one invisible-character list, with
  the missing ranges added. 2f746d2648308634 needed tests only, and
  both pass on the old code. Each other fix had a test seen failing
  first. One existing test changed: `the_body_is_bounded_and_strict`
  now pads to 24 KiB plus one byte. Outside the listed files:
  `consent/reason.rs` (covered by `consent/`) and `pair/mod.rs`
  (`terminal` now `pub(crate)`); I widened the step's Files row.
  Gates in the worktree: hex-gate 420 passed; hex 2512 of 2513;
  `consent_click` 37 of 37; clippy and fmt clean; suppressions at the
  ceiling of 6. The one failure, `grammar_licenses_match`, is another
  track's issue that the feature branch already fixes in 1de40df. The
  worktree did not have that commit. That test reruns on the
  integrated tree. Question: the 24 KiB cap contradicts adr_0033,
  whose consent row (line 405) and limits (line 539) say request
  bodies on gate APIs are at most 16 KiB. Evidence: the browser frame
  cap is 16 KiB, and the session wraps the frame in a signed envelope,
  so a full frame cannot pass a 16 KiB session cap. Decided: keep the
  24 KiB fix and leave the ADR unchanged. The ADR change goes to the
  owner as a records request.

- 2026-12-06, RV1.3 merged (328c6ff; fxg worktree and branch removed).
  Clause 7 now treats any `--root` prefix longer than `--` as
  value-taking, with `--ro`, `--r`, `--roo` and `--ro=.` covered. The
  `strip()` function now looks through path-qualified `sudo`,
  `command` and `rtk`. No parity scenario pinned the old answer, and
  verb parity passes 1693. The Grep `glob` field is rooted at the
  search base and checked like a Glob pattern. A new `may_search`
  check means a `git` segment opens the Tree only for `grep`, and
  `find` only with an exec action. The new task `test:seams` runs
  `guard_deadline` with `test-seams`, 4 of 4, and `rust:verify` calls
  it. `gate-ci.yml` gains path filters, `workflow_dispatch`,
  `timeout-minutes: 45` and the `threat_other_user` step. The release
  smoke arms its stop trap before `start`, and `packaging` pins that.
  The confirm-view teardown awaits the page server's exit, and the e2e
  run passed 81 of 81 in 3 engines. Tests seen red first: 7991c6b.
  Gates in the worktree: 1118 of 1118 guard tests; `packaging` 11 of
  11; clippy and fmt clean; `actionlint` clean. `zizmor` is not
  installed, so it was not run. Question: is the 45-minute timeout
  right? Evidence: only the confirm-view subset was timed. Decided:
  keep 45, the value `console-probes.yml` uses.

- 2026-12-06, `/hex-review` call 1, fix round 2 (re-check of the fix
  delta 8a4be55..995b61b). Three read-only seats each covered one slice:
  daemon-web (RV1.1, RV1.2), consent (RV1.4) and guard-ci (RV1.3).
  Results:
  - 24 of the 25 actionable round-1 findings are fixed.
  - `a2bec4b776f0177d` is not fixed. The `test:seams` task runs only
    in the local `rust:verify`, and no rust-ci step runs it. The
    ledger marks it persistent, so I deferred it; the new high
    `f8e0ae3f04dc6361` (rust-ci.yml) tracks it.
  - New warn `5b2077758b0e2acc`: the RV1.2 cross-origin `refused`
    entry is unauthenticated and unbounded, so any page can force an
    fsync'd audit line per POST. This is a security finding and stays
    out of issue texts.
  - New suggests: `refused()` drops the error; a Cf-category refusal;
    the malformed-YAML case; the gate-ci `crates/hex/**` filter; the
    strip doc wording.
  - Gates over the call range: two new skip-marker hits, both in other
    tracks' tests (T10 `console_t10_review.rs`, T11
    `diagram-frame-fidelity.spec.ts`). I deferred them as foreign.
  Decided: fix `5b2077758b0e2acc` with a window bound of 16 entries
  per 60 s. That keeps S-3305b's one entry per refused click in normal
  use and bounds the attack. Also fix `f8e0ae3f04dc6361`, plus the
  four cheap suggests, as step RV2.1, worktree `fxr`. The Cf-category
  refusal is deferred, because it needs a new dependency.
  The round-2 verdict waits for the integration gate (`rust:verify` on
  328c6ff in `t7-gate2`).

- 2026-12-06, integration gate on 328c6ff (RV1.1 to RV1.4 merged),
  worktree `t7-gate2`, built with `CARGO_PROFILE_DEV_DEBUG=0`:
  `rust:verify` green. Workspace nextest passed 3170 of 3170, with 39
  skipped. That count includes `grammar_licenses_match`, so the
  RV1.4 worktree failure was the missing 1de40df. `test:seams` passed
  4 of 4. Suppressions are at the ceiling of 6. Status parity passed
  34, verb parity 1693, and `dist plan` is ok. The round 2 verdict is
  Needs Work: 1 high (`f8e0ae3f04dc6361`) and 1 warn
  (`5b2077758b0e2acc`), both in RV2.1. There are 5 suggests and 27
  deferred. Adversary skipped, for the same reason as round 1. The
  round 2 verdict was recorded without `--plan`. The plan Status
  takes the round 3 verdict.

- 2026-12-06, RV2.1 merged (6ce146d; fxr worktree and branch removed).
  The cross-origin consent `refused` entries are capped at 16 per
  60 s window, held per module router; the consent route sits in one
  router. Past the cap, the 403 stands and no entry is written, with
  one warning per window. The test
  `a_burst_of_forged_clicks_is_403_each_and_logs_at_most_sixteen` was
  seen failing on the old code ("40 refused entries for 40
  forgeries"), and the six-variant S-3305b test is unchanged.
  `task rust:test:seams` is now a rust-ci step. `refused()` logs each
  error. The gate-ci filter is `crates/hex/**`. The strip doc
  comment is reworded. `a_malformed_preferences_block_leaves_the_gate_on`
  is added. At the coordinator's request, the two tests that start
  containers now name them `hex-gate-origin-<pid>` and
  `hex-gate-other-user-<pid>-<n>`, and a failed run removes exactly
  that name. Worktree gates: `consent_click` and `origin` passed 75,
  docker test included; guard 93 and preference 4 passed; clippy and
  fmt clean.

- 2026-12-06, `/hex-review` call 1, round 3: the integration gate on
  6ce146d is green. `rust:verify` passed 3172 of 3172, with 39
  skipped, plus seams 4 of 4, suppressions 6 of 6, parity 34 and 1693,
  and `dist plan`. `hex:verify` ran on 328c6ff: spine 1699, retro 225,
  selftest ok, `kb lint` 0, lychee 0 errors. One re-check seat found 6
  of the 7 round-2 findings fixed; the Cf suggest is deferred because
  it needs a new dependency. It raised one new warn: nothing tests the
  refusal window's rollover. Verdict: Needs Work, and the 2 fix rounds
  of call 1 are used up.
  Question: escalate, or fix it in a new call? Decided: fix it as step
  RV3.1 and review it in call 2. The brief stands in for the owner,
  and call 2 is the second of the three allowed calls.
- RV3.1 (3c96f68, merged b34a7e7): the unit test
  `the_refusal_window_drops_past_its_bound_and_reopens_after_a_minute`.
  With the window reset disabled it failed at `shell.rs:387`; with the
  reset in place it passes. hex-gate 425 passed, 2 skipped; clippy and
  fmt clean. The gate e2e on b34a7e7 passed 137 of 138. The one failure
  was `first-use.gate.ts:345` on Chromium ("the opener stub received no
  path within 15000 ms"), and a rerun of that spec passed 9 of 9 in 3
  engines, so I logged it as a load flake. I did not run the console
  container suite: `container-test.sh` starts an unnamed container,
  which the coordinator's docker rule forbids. No round touched console
  web code after RV1.2, whose `web:check` was green.
- `/hex-review` call 2, round 1 (tier low, inline, range
  6ce146d..b34a7e7): no seat finding. One gate hit, a `.skip(1)` in
  T10's `console_t10_choice.rs`, is deferred as foreign. Convergence:
  unconverged. Verdict: Needs Work. `Reviewed:` is b34a7e7.
  - Two contract gaps stay open: C-3317 and C-3318 (the client renew
    and the request button; deferred finding `0d8a1374efe87d9a`), and
    C-3330 (the genesis `rotate` entry; deferred finding
    `d9de6c95a9cf5ad0`). I deferred both in round 1, which was wrong:
    the convergence contract counts an uncovered id as a gap, deferred
    or not.
  - They are appended as steps T7P1.5 and D1.6, and their pipelines
    are reopened. I did not add new rows, because `plan lint` refuses a
    new row whose files overlap a merged pipeline.
  - The other deferred contract mismatches are recorded deviations for
    the owner's records: `already_running` against C-3305's `already`;
    the 6 s drain against C-3306's 5 s; the relay's 10 s send deadline
    against C-3345's queue; and the 24 KiB session body cap against
    16 KiB.
  - Next: `/hex-execute` for T7P1.5 and D1.6. The worktrees `t7-gate2`,
    `fxg`, `fxs`, `fxr` and `integ` are removed.

- 2026-12-06, gap run (`/hex-execute`, resumed). The meta rule on
  repeated verification binds from mid-run: each step runs its own
  target, and each pipeline runs fmt, clippy, the full nextest of the
  crates it touched and its browser specs once, at its end, on the
  rebased branch.
  - `container-test.sh` names its container `hex-web-test-$$` and stops
    only that name on a failed exit (12a4e59, merged b410962). A stub
    `docker` showed the failure path: status 3 kept, one `docker stop`
    of that name. The success path issues no stop.
  - D1.6 (b7fb553, follow-ups 01f6e15 and f145f9e, merged 9b0083b). A
    first start that creates the key appends `rotate {kind: genesis,
    kid, trust_seq}` before `start`. The test
    `a_first_start_audits_the_genesis_before_start_and_a_second_adds_start_only`
    failed on the old code with events `[start]`. Two lifecycle tests
    and the wiring key-reset test now expect the genesis line first.
    f145f9e is out of set (X1's `threat_injection.rs`). The sweep
    failed on the integrated tree, because another track's console
    route `/d` was not in its list. Now the list sends to
    `/d/<hash>/boot.js`. hex-gate: 426 of 426 passed.
  - T7P1.5 (015e545 and 4692f7f, merged ac84d6b). The 401 page links
    `gate-pair.js`. Its "Pair this browser" button posts
    `/pair/request` once. Its script renews the cookie silently: it
    reads the kept key and the pairing id from IndexedDB, signs the
    daemon's nonce and reloads. A 15 s guard stops a reload loop.
    Pairing now stores the pairing id beside the key.
  - T7P1.5 also commits `src/gate/mod.rs`, out of set: the page test
    there had asserted that the 401 page carries no script. That test
    and the new page test failed with the script removed. Before this
    change the 401 page carried no script and no button, so the three
    new browser specs could not pass on it. The step did not run them
    against the old page.
  - The expired-cookie spec uses `/pair/lost` rather than `/`, because
    the example harness wires no pairing into the overview router. The
    real daemon's `/` is covered by the gate e2e of the integration
    gate. The gate scripts measure 6,544 B of 8,192 B at zstd-3.
    `pairing.gate.ts` passed 39 of 39 in 3 engines. hex-ui and hex-gate
    nextest passed 451 of 452; the one failure was the sweep that
    f145f9e fixes.
  - The three record mismatches were decided by evidence (merged
    2b02e82).
  - C-3305: the code now follows the record. `start` reports
    `already` (a2d0c39). The cli test failed first on
    `already_running`. The schema and the session-side fixture follow.
    No other consumer exists.
  - C-3306: the code now follows the record. The 1 s grace is gone,
    and 5 s bounds the whole drain (6c82004). The control listener has
    no abort of its own, so a stalled control connection held the
    drain 6 s. `a_drain_with_a_stalled_connection_ends_within_5_seconds`
    failed at 6.01 s and now passes at 5.14 s, against a bound of
    5.5 s. It runs in `console-timing`.
  - C-3345: the memory bound holds and the code stays without a queue.
    A browser that never reads stalled the session after 30 of 400
    frames of 256 KiB. The relay holds one frame per direction; the
    rest sits in kernel buffers. The time bound did not hold: the
    relay let go after 20 s, because the closing frame waited a second
    10 s send deadline. Now the closing frame gets 2 s (800202f), and
    the relay lets go at about 12 s.
    `a_browser_that_never_reads_stalls_the_session_and_is_dropped_at_the_send_deadline`
    failed at 20.01 s and passes at 12.07 s; it runs in
    `console-timing`. A stalled browser sees no close code, because
    its pipe is full; only a reader that drains within 2 s sees 4008.
    Records request: C-3345 should say one frame in flight, a 10 s
    send deadline, 2 s for the closing frame, and 4008 when it can be
    delivered. `Limits::ws_queue_frames` and `ws_queue_bytes` are
    defined but enforced by nothing.
  - Environment: a stray `/tmp/.git` on this host makes the daemon
    refuse every test state directory under `/tmp`. Every hex-gate run
    used `TMPDIR=/dev/shm`. A retro entry is captured.
- 2026-12-06 — Review call 3 (ledger `t7b-gate`, tier medium, one
  `spec` seat per round, gates clean, adversary `nox-review` skipped: not
  installed). Round 1 on `76fd910` found 6 open (2 warn, 4 suggest) and
  deferred 3. Two coordinator items joined it as findings.
  - Fixes, merged `7a6afa9` (t7-fx3): the genesis is appended when a key
    exists and the audit log is empty, not only at a first start
    (`e82fa27`); the test deleting the log after a first start failed
    with `["start"]` first. The drain test got a 4.5 s lower bound
    (`20c4798`), seen failing on a planted early drain. A 4008 test
    covers a browser that drains inside the closing deadline (`6ffa951`,
    coverage only, passed on the code). `noteFreshCookie` no longer
    throws into a finished pairing (`5d5cd70`); its spec timed out in
    Chromium first. The three timing tests sit in `console-timing` and
    run alone (`f49de09`).
  - Coordinator items, merged `a5adc7e` (t7-tmpguard, `214c8ae`):
    `GateEnv` refuses a temp root inside a git work tree at once, with
    an error that names `TMPDIR`. Under `TMPDIR=/tmp` the register
    tests now fail in 0.13 s with that text instead of a 30 s timeout;
    its doc comment carries the test note.
  - Round 2 (fix delta `6f4ad07..a5adc7e` plus the lint merge
    `bc1a126`) graded all 6 fixed and found one warn: the swallowed
    write let a renewal reload without end when the store is full.
    Fixed in `3789b4c` (t7-fx4): the renew path reloads only when the
    note was stored, else asks for a reload. The new spec failed in
    Chromium first (empty status, the page reloaded).
  - Round 3 graded it fixed and found one suggest, deferred: the
    `renew()` doc comment does not yet name the ask-for-reload branch.
    Reason: both refinement rounds of the call are used, and it is one
    doc clause with no behaviour.
  - Deferred, with reasons: the C-3345 wording (records request); the
    origin abort and the drain timeout fire at the same instant (settle
    runs after the join, so at most a spurious warning); no reload-guard
    spec for a renewed cookie the page still refuses (the harness cannot
    reject a cookie after a renew; the guard is correct by reading).
  - Pipeline ends: fx3 hex-gate and hex-ui nextest 457 passed, 2
    skipped; `pairing.gate.ts` 33 of 33 in 3 engines. tmpguard
    hex-testkit 176 of 176. fx4 hex-ui 27 of 27, `npm run check` 0,
    `pairing.gate.ts` 36 of 36 in 3 engines. Gate scripts 6,597 B of
    8,192 B at zstd-3 (sum per file). These runs built into the shared
    `_target-t7` while other T7 worktrees were alive, so they are not
    proof: cargo can reuse another worktree's crate artifacts there. The
    red-then-green pairs stand for their own tests only.
  - Integration gate, clean, worktree `t7-integ2`, its own fresh target
    `.agents/worktrees/_target-t7/t7-integ2`. On `3789b4c`: rust:verify
    green (nextest 3319 of 3319, 30 skipped; parity 34 of 34); hex-gate
    430 of 430, 2 skipped; `web:check` green; gate e2e 150 of 153: the
    overview spec still asserted that the unpaired page carries no
    script, in all 3 engines (stale since the pairing button). Fixed in
    `767c3a3` (t7-fx5, spec only): the page carries one script, the
    pairing script, and the button. Console container suite 1461
    passed, 21 failed, 46 skipped; every failure is in a T10 component
    spec (hex-status, hex-shell, hex-inbox, graph, comments, choice) or
    a baseline, none in the gate.
  - Re-run on `3383bb7` (the trunk tip with t7-fx5, same target): gate
    e2e 153 of 153 in 3 engines; hex-gate 430 of 430; `web:check`
    green; rust:verify fmt, clippy, ratchet, seams, deny, advisories,
    shear, suppressions, parity and dist plan green, nextest 3327 of 3328
    (`--no-fail-fast`). The one failure is T11's
    `console_t11_security::fuzz_corpus_replay`: the corpus file
    `e321b8ca…` is not named by its hash, because `.gitattributes`
    (`text: auto`, `eol: lf`) normalised its bytes at commit `675cc69`.
    No T7 file is involved; the verdict records the gate green for T7's
    range on that ground, and the defect goes to the coordinator. The
    trunk moved again before the merge (T10 console parts); no T7 file
    changed.
  - Environment: `gate-e2e.sh` mounts only the repo root, so a shared
    `CARGO_TARGET_DIR` outside it needs a script copy with the target
    mounted; the gate e2e here ran through such a copy. `--workers=4`
    breaks the gate suite (one port, 7741, and `workers: 1` in its
    config), so it ran with its own single worker. Retro entries
    captured.
