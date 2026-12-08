# Program plan: hex web console, a Rust MCP app for live harness interaction

> Program plan, written by `/hex-plan` on 2026-12-05 from
> `.agents/discussions/hex-web-console.md` (`handed-off → loop`). The loop's
> meta-orchestrator runs it track by track. It is not a `/hex-execute`
> target and carries no Status block. Each track becomes one executable plan,
> written by its own `/hex-plan` run from the inputs named below. Track 1 is
> written: `.agents/plans/plan_hex_web_console_m1_skeleton.md`.

## Shape chosen

One plan cannot hold this work. The source is five products in one effort:
a Rust port of an 11,168-line Python spine, a session console (MCP server
plus web server), a component library and design system, a daemon with
attested consent, and an autonomy rework of the skills. Most of it consumes
interface contracts that five decision records, commissioned in parallel,
have not fixed yet. A plan whose contracts are unknown cannot be cut along
contracts, so this file is a program of nine tracks. Track 1 consumes no
record and is planned in full now; every other track is planned when the
records it consumes are accepted.

## Decision records consumed

Reserved numbers, written by parallel `/hex-architect` runs. This program
does not write them; it names the interface each track needs from them.

| Record | Decides | Interface a track consumes |
|---|---|---|
| `adr_0029` | Runtime floor: compiled Rust spine through ocx, MCP server, opt-in hooks; amends `hex/DESIGN.md:72-82` | How skills call `hex` (the call form replacing `python3 <path>/hex.py`), how the binary finds installed skill directories, the hook `argv`, the ocx push repository for `hex/core` |
| `adr_0030` | Console architecture: declaration language, comment anchoring, live transport, push ladder, security floor, MCP tool surface | Directive grammar and its one-to-one component map, the WebSocket event schema, MCP tool list, hook payloads, page-weight budget, the accessibility check, the idle-wake rung |
| `adr_0031` | Attested-browser consent | The consent envelope an answer or consent record carries, its receipt and verification, the turn witness, guard rule I |
| `adr_0032` | Decision queue, proceed policy, orchestration depth | Queue and ledger record schemas and location, the one-way-door class list, depth and width budget |
| `adr_0033` | `hex-gate` daemon | The daemon API (versioned seam for a future server), session registration, the signing key's home, the pairing flow, cookie and host name |
| `adr_0034` | Console component set II | The directive table and manifest rows, the fence attribute grammar, the highlighter and its size ratchet, the lint finding fields, the `review` record type, the queue `source` fields, the asset budget |

## Tracks

| Track | Title | Depends on | Record consumed | Wave | Plan |
|---|---|---|---|---|---|
| T1 | Walking skeleton: Cargo workspace, differential harness, `hex status` parity, release dry-run | — | none | 1 | `plan_hex_web_console_m1_skeleton.md` (written) |
| T2 | Spine port: every remaining verb at parity, then `retro` and `guard` | T1 | none for parity; `adr_0029` for the guard's hook `argv` | 2 | `plan_hex_web_console_t2_spine_port.md` (written) |
| T3 | Component library `crates/hex-ui`: port of the design prototype | T1 | `adr_0030` | 2 | `plan_hex_web_console_t3_components.md` (written) |
| T4 | Icons and theme assets for the bundles | design prototype | none | 1 | folded into T3 (`plan_hex_web_console_t3_components.md`, P11) |
| T5 | Session console `hex mcp`: records, anchors, DAG, live stream, comments, push ladder, console hook | T1, T2, T3 | `adr_0030`, `adr_0029` | 3 | `plan_hex_web_console_t5_probes.md`, `plan_hex_web_console_t5_console.md` (written) |
| T6a | Loop autonomy in the skills' text (`adr_0032` R1): three levels, track reports, wait contract, program plans, every decision one-way; spawn-depth probe | — | `adr_0032` | 1 | `plan_hex_web_console_t6a_autonomy_text.md` (written) |
| T6b | Decision queue, ledger, track and statusline verbs in `crates/hex` (`adr_0032` R2) | T2 (its integration step) | `adr_0032` | 3 | `plan_hex_web_console_t6b_queue_verbs.md` (written) |
| T7 | `hex-gate` daemon and attested consent; T7a pairing probes first (needs T1 only) | T5, T6b (their witness fixes included: `adr_0030`, `adr_0031` witness route amendments; T7b adds S1.2, S1.3, L4.2, G1.3) | `adr_0033`, `adr_0031` | 4 | `plan_hex_web_console_t7_probes.md`, `plan_hex_web_console_t7_gate.md` (written) |
| T8 | Call-site flip, golden recording, `hex/gate` release (index claim, macOS and Windows smoke, Playwright release gate; packaging source lands in T7), release pull request; `adr_0032` R3 text and its eval cases | T2, T4, T5, T6a, T6b, T7 ; T10P1 (`adr_0034` C-3463); not T11 (C-3580: the release carries `hex-diagram` only if T11R20 merged before the cut); not at once with T10P9 or T11R4 (the T11 server contract wave; T11P2 failed, never re-run); console hook command entries pin a published `hex/core` (W-4), owner probes P-11 and P-12 before the release merge | `adr_0029`, `adr_0032` | 5 | `plan_hex_web_console_t8_flip_release.md` (written, plan-approved) |
| T9 | Python deletion, the last commit | T8; T10 and T11 at `State: review` or later | `adr_0029` | 6 | `plan_hex_web_console_t9_python_deletion.md` (done 2026-12-07: review Approve, Reviewed 7268ad6c) |
| T10 | Console component set II: code blocks and highlighter, option previews, tabs, formats, compare, matrix, derived ADR parts, records overview, black-box review view, skill text; ADR view II and comment on any content (`adr_0034` amendments) | T5 (State review or later); T7 M4 merged before the pipelines that touch its files; T7 M2 before T10P14 (comment routing under the gate) | `adr_0034` | 4 | `plan_hex_web_console_t10_component_set_ii.md` (written, plan-approved) |
| T11 | Console diagrams and the diagram skill, in two slices: server slice (preflight, source reader, Mermaid highlighting, seven lint rules and backfill, diagram block with text alternative and no-script reading, subset renderer deleted), then frame slice (vendored Mermaid drawn in one sandboxed engine frame per page, each diagram an image, within per-family draw budgets, `/d/<h>/` route, browser security tests, budgets); node comments, the `hex-diagram` skill | T5 (State review or later); probes, oracle and vendored script now; T10P1 before the server slice; T10P2, T10P12, T10P13, T10P10 and T10P9 before the T11 pipelines that touch their files | `adr_0035` as amended 2026-12-06, twice | 5 | `plan_hex_web_console_t11_diagrams.md` (executing; re-planned 2026-12-06 to T11R1 to T11R22 and amended the same day to `adr_0035` amendment (2); T11P1 merged, T11P2 failed and superseded) |

**Critical path:** T1 → T2 → T5 → T7 → T8 → T9.

**Can start now:** T1 (no record consumed). T4 consumes no record but
waits for the design prototype in `.agents/design/hex-web-console/`, which
does not exist yet; it starts the moment the prototype lands.
T2's parity work consumes no record either and starts the moment T1 merges.
T6a consumes only the accepted `adr_0032` and starts now, beside T2.

**Shippable after wave:** 2 — the `hex` binary answers every spine verb at
parity with the Python spine, tested by the differential suite, while the
skills still call Python; nothing a user runs has changed.

## Track inputs

Each follow-up `/hex-plan` run takes these inputs, plus the source
discussion and its research.

- **T2 spine port.** T1's testkit and its scenarios;
  `.agents/research/hex-spine-port-inventory-2026-12.md` (verb table, port
  order, nondeterministic fields, `hex_run` counts). Port in the order the
  import graph gives: state (done in T1); kb, agents, config without
  `announce`, forge, plan, width; finalize, doctor, worktree, brief
  (`next`); review; `goal` and `handoff` last, as the source asks. `retro` keeps its own
  JSON shape (no envelope). The guard port replaces `hexstate.py`, the byte
  copy of `state.py`, with the binary's `state` and lands before `hexlib/`
  is deleted. Each verb widens `HEX_SPINE_VERBS` so the existing pytest
  suite runs against the binary too. Skill-directory discovery (four modules
  use `__file__`) waits for `adr_0029`; until then the port takes the skill
  root as an explicit argument in tests.
- **T3 component library.** The prototype in
  `.agents/design/hex-web-console/` (`index.html`, `notes.md` with tokens
  and the component inventory, `icons/`), ported as custom elements with no
  client framework runtime. Settled by the source: a written contract, a
  unit test and a visual snapshot in both themes per component; a gallery
  page with every component and state; directives map one to one onto
  components; keyboard-first, screen-reader access for every control.
  Follows the installed `css-theming`, `ux-quality` and `typescript-quality`
  rules and the `ux-review` skill. The owner's approval of the design is
  asynchronous and is not a step of any plan.
- **T4 icons.** `.agents/design/hex-web-console/icons/`; current assets
  `hex/assets/hex.svg`, `assets/arcana.svg`, `nox/assets/nox.svg`,
  `hex/publish.toml:19` (`logo`). No Riot Games assets, logos or names.
- **T5 session console.** `adr_0030` contracts; T2's `status`, `plan args`
  and `next` verbs (T5 waits for all of T2, so their order inside T2 does
  not matter to it); live step state is
  derived from git and files at call time (`Hex-Step:` trailers, ticked
  checkboxes, the goal session file and review ledger under the git common
  directory); the grim MCP descriptor `hex/hex-mcp.toml` (`stdio`,
  `command = "ocx"`, `grim build --kind mcp`); the console hooks as a new
  hook artifact in an opt-in bundle. The idle-wake probe of the source's
  milestone 2 feeds `adr_0030`, which picks the rung; the probe belongs to
  the `adr_0030` run, not to a track, and T5 implements the rung the
  record names.
- **T6a and T6b decision queue.** `adr_0032` splits T6 by release step.
  T6a (R1) is shipped prose only and waits for nothing; it edits no file
  T2 edits or the spine parses for content, so the two run together. T6b
  (R2) waits for T2's integration step, because it extends eight of T2's
  family directories. T6b adds no Python twin; no loop sets `queue: 1`
  before T8. T8 (R3) then writes the text that calls the verbs, the spend
  cap and pre-authorisation items, the one-way review listing in
  `finalize.md`, the R3 constitution sentence, and the eval cases
  proceed-and-confirm, proceed-and-reverse and park-on-one-way-door in the
  plugin-eval case format of `hex/evals/plugin-eval/evals/`.
- **T7 hex-gate.** `adr_0033` and `adr_0031`; the crate `crates/hex-gate/`;
  the second ocx package `ocx.sh/hex/gate`. Daemon tests: two sessions
  listed with their open decisions, a second start needs no pairing action.
- **T8 flip and release.** Every call site found by
  `grep -rn "hex.py\|retro.py\|guard.py" hex/ .claude/rules/` (222, 28 and 7
  lines today) moves to the call form of `adr_0029` in one change; golden
  JSON is recorded with `HEX_BLESS=1` from the Python oracle on every
  testkit scenario and committed; `hex/DESIGN.md` is amended within its
  5,000-word cap if `adr_0029` has not already done it. Installed copies
  under `.claude/skills/` are never resynced during the loop.
- **T9 Python deletion.** Deletes `hex/hex-core/scripts/hex.py`, `hexlib/`,
  `hex/hex-retro/scripts/retro.py`, `hex/hex-guard/guard.py` and
  `hexstate.py`, and the Python spine tests that only test them; flips the
  testkit default oracle to golden. It is the last commit, after every
  other success criterion passes. `nox/` stays Python.

## Refinements of tentative source items

The source tags these `tentative`; planning refined them.

- **Strangler delegation.** The source has `hex.py` delegate each ported
  verb to the binary. Refined: `hex.py` stays unchanged until T8. A
  delegating `hex.py` would make the Python oracle compare the binary with
  itself, and the installed spine drives this loop. Parity is proven from
  outside instead: the testkit runs both, and `hex/tests/conftest.py` can
  point `hex_run` at the binary for ported verbs.
- **Text output is a contract.** `.claude/rules/hex-state.md:10` calls
  `hex.py status` without `--json`, so parity covers stdout in text mode as
  well as the JSON.
- **Milestone order.** Kept, with one change: the component library (T3)
  no longer waits for the spine port. Both need only T1's workspace.
- **Release copy.** grimoire's composite action under `.github/actions/`
  moves inline into `.github/workflows/release-ocx.yml`, because this loop
  may change CI configuration only under `.github/workflows/`.

## Source open questions, resolved

The source's recommendations are taken; none blocks T1.

- Mod distribution: no Claude Code mod ships in this program. The hook
  ladder and console links cover the need; a mod can follow when grim can
  carry one.
- Comments and the decision queue live under the git common directory, as
  run state. `adr_0032` confirms the queue's location.
- First release targets: the eight cargo-dist targets grimoire builds.

## Constitution deviations

Gate: `hex/DESIGN.md` (pointer in `.agents/memory/hex.md` › Pointers). The
program deviates from it in three places; each is justified by a record
commissioned in parallel, which amends the text in the same change.

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| `hex/DESIGN.md:80-82`: "No shipped file requires a hook, a background process, a daemon or a named client primitive … No compiled binary ships." | The spine becomes the compiled `hex` binary installed through ocx, the console is a long-lived MCP and web server, and `hex-gate` is a daemon. Amended by `adr_0029` (binary, MCP server, opt-in hooks) and `adr_0033` (daemon). | Keeping the Python spine and a stdlib web server: the human settled "Rust becomes the spine", and a stdlib server cannot hold one WebSocket per page with typed contracts at the quality the source asks for. |
| `hex/DESIGN.md:72-79`: the bundle ships "markdown plus two stdlib Python scripts, called as `python3 <path>`". | Every skill, rule and hook calls `hex` after T8, and Python is retired in T9. Amended by `adr_0029`. | Shipping both runtimes: two spines double the test surface and the call forms, and the source settles that Python is retired. |
| `hex/DESIGN.md:60-61`: "Two levels: orchestrator and leaf workers, which never spawn." | The loop runs a meta-orchestrator over track orchestrators over leaf workers, as `hex/hex-loop/assets/goal-prompt.md` rule 1 already describes. Reconciled by `adr_0032`. | Running each track in the meta-orchestrator alone: the human asked that "a lot is implemented with sub-orchestrators", and one context cannot hold nine tracks. |

## Acts outside this program's grants

Report to the meta-orchestrator; none is a step of any track.

- A repository secret `OCX_ANNOUNCE_TOKEN` in this repository, before the
  first real ocx release. The dry run needs no secret. It is a standing
  credential, which `rust-cargo` REL-06 discourages; whether the
  announcement can use OIDC instead is a question for the owner.
- Dispatching `release.yml` with tag `dry-run` on the pushed branch, to
  prove every target builds.
- Merging index claims on the grimoire and ocx indexes: not granted in this
  run's paste; reported not met.

## Note 2026-12-08: one CLI supersedes the two-package split

Owner decision, typed 2026-12-08: "One CLI, in this PR". The `hex-gate` binary is the subcommand `hex gate` of the one shipped binary `hex`; one ocx package `ocx.sh/arcana/hex` (physical `ghcr.io/michael-herwig/arcana/hex-cli`) replaces `ocx.sh/hex/core` and `ocx.sh/hex/gate`; `ghcr.io/michael-herwig/arcana/hex-gate` is no longer pushed; `crates/hex-gate` is module `hex::gate_daemon` in `crates/hex`. The daemon still runs as its own process. The record is `adr_0033` and `adr_0029`, each § Amendment 2026-12-08: one CLI.

The child plans' mentions of `hex/core`, `hex/gate`, the `hex-gate` binary and `crates/hex-gate` (t2_spine_port, t3_components, t5_console, t5_probes, t7_gate, t7_probes, t8_flip_release, t9_python_deletion, t10_component_set_ii, t11_diagrams, m1_skeleton) are superseded by this note. Their bodies are not rewritten; they are history.
