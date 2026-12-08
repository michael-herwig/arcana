# Discussion: hex web console — a Rust MCP app for live harness interaction

State: handed-off → loop · Updated: 2026-12-05
Ratified: 2026-12-05 → loop
Settled: 54 settled, 13 tentative, 3 open
Confidence: ratified by Michael Herwig in-session (typed yes, 2026-12-05); research vintage 2026-12-05 (recon, priorart, harness-push, vendor, council, archaeology); the tentative items are corrections from a verification pass run after the yes and were not seen by the human

## Intent

A new Rust application named `hex`, built in this repository and published as
the ocx package `hex/core`, with a grimoire MCP artifact that uses ocx to run
the MCP server. The MCP server is also a web server: it is the visual and
interactive surface between the human and the running harness. Outcome shape
asked for: a goal loop (`/hex-loop`). In the same effort, the hex suite's
autonomy and asynchronous processes improve, so loops run with extensive
parallelism from a high-level goal.

Why now: the owner supervises about five sessions at once and decides
direction only. Today every hex gate is answered by typing in one terminal,
and the plan DAG and worker activity are visible only as text.

## Non-goals

- [settled · agent] A generic session or fleet monitor. The console shows
  agents and tool executions only as they attach to plan DAG nodes
  (`.agents/research/supervision-2026-11.md`, Direct answer 1: first-party
  fleet views already cover session overview).
- [settled · human] The remote `hex-gate` server and fleet communication.
  This loop builds the local daemon only and keeps a versioned API seam for
  the server.
- [settled · agent] Channels as a required path, and push integration for
  harnesses other than Claude Code. Other clients get the spine binary and the
  spine-carried inbox only.

## Requirements

- [settled · human] Interactive communication with the harness, similar to
  Claude artifacts: attach comments, press buttons and other controls, sent
  directly to the harness; best case the harness does not poll.
- [settled · human] Visual creation of discussions, ADRs and plans with
  interactive elements and comments on free text.
- [settled · human] A clear interface and a helper library that turns
  declarative descriptions, by default, into polished interactive pages; an
  extensive declaration language and component set.
- [settled · human] The integrated web server may choose random ports. The
  harness is instructed to render every reference as a clickable link. The
  server provides anchors and subpages so a link lands on the right view.
- [settled · human] Show the running agents and tool executions with their
  status, and the surrounding plan status: the DAG with all running nodes and
  the status of the current node.
- [settled · human] A hook may be shipped to support this.
- [settled · human] The design is created in Claude artifacts first. Style
  follows the hextech look from Arcane as a tech/magic visual language, with
  no characters, in a light and a dark mode.
- [settled · human] The bundle's icons may be redesigned; the flame may not
  fit a modern tech-style theme.
- [settled · human] Mods for Claude Code are allowed where beneficial, all
  distributed through grimoire.
- [settled · human] Loops run with extensive parallelism and high autonomy
  from a high-level goal; the suite's autonomy and async processes improve as
  part of this work.
- [settled · human] "make sure a lot is implemented with sub-orchestrators"
  (said 2026-12-05), read as an instruction for how this loop runs.
- [settled · human] The browser and the running app exchange interactive
  data streams: views update live and actions flow back without a reload.
- [settled · human] A well-tested library of components.
- [settled · human] High quality and good looking: a lean website that
  serves power users.
- [settled · human] Agent configuration from the lore registry: the loop
  adds it with `grim config registry add lore --index https://lore.ocx.sh`,
  queries it, and installs the related rules and skills on its own ("ie.
  ucx-review and rust related and so forth"), oriented on how the sibling
  grimoire and ocx projects are set up.

## Decisions

- [settled · human] Declaration language: Markdown plus directives. The
  existing `.agents/` plan, ADR and discussion files are the pages, rendered
  with typed default views, plus opt-in component blocks for buttons, choices
  and diagrams.
- [settled · human] Topology: one web server per session, embedded in that
  session's MCP process.
- [settled · human] Rust becomes the spine. `hex/hex-core/scripts/hex.py`
  and `hexlib/` (11,168 lines) are ported into the `hex` binary, skills call
  `hex …`, Python is retired, and ocx becomes a hard dependency of the hex
  skills.
- [settled · human] `hex-gate`: a separate application, "a dedicated server
  or local daemon — maybe both, a daemon which can also reach a server,
  facilitating local communication as well as communication in fleets". This
  loop builds the local daemon: one inbox and overview for all sessions on the
  machine.
- [settled · human] Consent: an action in the console counts as human
  consent for hex gates only from an attested browser, and "attested browser
  is only okay, if and only if it is at most a one time setup on machine or
  happens automatically — it should not impact ux".
- [settled · human] Names: the ocx package is `ocx.sh/hex/core`; the grim
  MCP artifact is `ghcr.io/michael-herwig/arcana/hex-mcp`. Nothing existing is
  renamed.
- [settled · human] "lift the rule for fable subagents for this ADR
  decisions" (said 2026-12-05): the rule in the owner's global instructions
  against session-model subagents is lifted for the ADR decisions of this
  work. The human repeats it as a grant when running `/hex-loop`.
- [settled · human] Grant, said 2026-12-05: "the loop is explicitly allowed
  to merge index claims on the grimoire official index and the ocx official
  index". The human repeats it when running `/hex-loop`, since a grant renders
  only from the human's own words there.
- [tentative · agent] Push ladder, no model polling, on generally available
  hooks: a `PostToolUse` HTTP hook injects pending human input between tool
  calls, and a `Stop` hook blocks the stop while input is pending. The idle
  wake has four candidates: an `asyncRewake` hook (its idle wake is
  unconfirmed), the cross-session messaging socket (documented to start a turn
  when idle; wire format undocumented), an auto-backgrounded MCP wait call
  that the session arms once (documented; it dies with the session), and
  channels (documented; research preview, flag-gated). Milestone 2 probes
  them and the console ADR picks the idle rung from what the probe confirms.
  The spine binary also carries pending input in its JSON output, as the
  floor for clients without hooks.
- [settled · agent] Attestation through the daemon. `hex-gate` is the one
  browser origin that may ratify. On its first start it opens a one-time
  pairing URL in the local browser itself and sets a long-lived cookie on a
  dedicated loopback host name, so the secret never appears in a link, the
  repo, the environment or the agent's context. A session server accepts a
  ratifying act only when the daemon relays it. Without a local browser the
  console is input-only and gates stay typed. Every ratifying act is logged
  with its origin.
- [settled · human] Autonomy policy: "Proceed except one-way doors". A loop
  that needs a human decision proceeds on its own recommended option for
  everything except merge, publish, public API, schema and dependency
  decisions, and the human reviews afterwards. The council recommended parking
  instead, unanimously; the owner chose throughput.
- [settled · agent] Decision queue: one spine-owned queue file, one record
  per decision with id, question, recommended option, blocked step ids, state
  and answer. Answers are keyed by decision id and applied from the file at
  the next wake. A one-way-door decision parks only the steps that depend on
  it; when only parked work remains the loop pauses and prints the queue.
- [tentative · agent] Guardrails for proceeding: the one-way-door classes are
  a spine-owned list enforced by the guard hook, not a model judgment. The
  class is derived from what a step touches (publish, tag and push commands,
  manifests and lockfiles, schema and public-interface paths the project
  declares), never from a field the agent writes, and an uncertain class
  counts as a one-way door. Every assumed decision gets a ledger row naming
  the commits that rest on it and shows in the inbox as "proceeded, confirm or
  reverse". A late "no" freezes the dependent subtree before anything is
  reverted; a late "no" that would touch pushed or merged work becomes a new
  human decision.
- [tentative · agent] Orchestration depth: three levels counted from the loop
  session and no fourth: the meta-orchestrator, track orchestrators (one hex
  mode run per track) and leaf workers. That is the shape
  `hex/hex-loop/assets/goal-prompt.md` rule 1 already describes;
  `hex/DESIGN.md:60` counts from the mode orchestrator and says two. The depth
  ADR in milestone 1 reconciles the two counts and fixes the shared width
  budget as one integer. Track orchestrators spawn workers in the foreground
  (rule 7) until a probe shows background spawns are safe. Only the
  meta-orchestrator merges, pushes or raises a decision to the human. Track
  reports are files with a fixed header.
- [tentative · agent] Acts that stay with the human: merge, push to the trunk,
  release, publish and tag, apart from the index-claim grant above; grants;
  raising spend, width or depth; edits to CI and gate files. One-way-door
  decisions are not such acts: the loop never answers them, it queues them and
  parks their dependents (see Decision queue).
- [tentative · agent] Spine migration as a strangler: `hex.py` delegates each
  ported verb to the binary, the Python tests act as a differential oracle,
  and call sites flip once at parity. The verbs the console needs (`status`,
  `plan args`, `next`) port first; `goal` and `handoff` port last. The running
  loop drives itself with the installed spine under `.claude/skills/hex-core/`
  and does not resync the installed hex skills from source during the run.
  Before Python is deleted from `hex/`, golden JSON per verb is recorded from
  the Python spine on the fixture repositories and committed. The deletion is
  the last commit, after every other criterion passes.
- [tentative · agent] Python scope: `hex/hex-retro/scripts/retro.py` and
  `hex/hex-guard/guard.py` with `hex/hex-guard/hexstate.py` port into the
  binary as `hex retro` and `hex guard`, so no hex skill, rule or hook needs
  Python. The guard port lands before `hexlib/` is deleted. `nox/` is a
  separate bundle and stays Python.
- [tentative · agent] Milestone order: (1) ADRs and constitution amendment;
  (2) toolchain and walking skeleton: the lore registry and its Rust, docs and
  review artifacts, Cargo workspace, `hex status` at parity, `hex mcp` serving
  one rendered plan, the idle-wake probe, packaging dry-run; (3) in parallel:
  the design in Claude artifacts, the spine port, the console (records, DAG,
  comments, push ladder); (4) decision queue and proceeding in the skills;
  (5) `hex-gate` daemon and attested consent; (6) icons, call-site flip,
  golden recording, release pull request, and Python removal as the last
  commit once every other criterion passes.
- [settled · agent] The Claude-artifact design approval is asynchronous: the
  design track parks while the other tracks continue.
- [settled · agent] Live transport: one WebSocket per page carries server
  events (record changes, step states, agent activity, inbox) and client
  actions (comments, clicks). No view polls.
- [settled · agent] Component library: custom elements with a written
  contract per component, a unit test and a visual snapshot in both themes for
  each, and a gallery page that renders every component and state. The
  Markdown directives map one to one onto these components.
- [settled · agent] Power-user interface: keyboard-first (command palette,
  shortcuts for next decision, approve, comment, jump to node), dense layouts,
  no client framework runtime, a page-weight budget set in the ADR, and
  keyboard and screen-reader access for every control.
- [settled · agent] Packaging copies grimoire's cargo-dist and `release-ocx`
  pipeline. The MCP descriptor is `stdio` with `command = "ocx"`. `hex-gate`
  ships as a second package, `ocx.sh/hex/gate`.
- [tentative · agent] Security floor: bind to loopback. Every route requires a
  credential: read routes accept the per-session link token; input and
  ratifying routes require the pairing cookie, and input that arrives with
  only the link token is delivered framed as unattested. Origin and Host
  checks defend against CSRF and rebinding and are not authentication. The
  spine applies an answer to a one-way-door decision or a consent record only
  when it carries the daemon's signature; the daemon's private key lives in
  its own state directory outside the repo, and the spine holds only the
  public key. The guard hook denies agent tool calls to the ratifying
  endpoints and agent writes to the queue, ledger, consent log and that
  directory. Injected pending input is wrapped in a fixed frame naming its
  source, and record or pull-request text quoted inside it is marked as
  untrusted data, never as an instruction. Queue, ledger and inbox files are
  created with owner-only permissions. Records render sanitized, with no raw
  HTML or script.
- [settled · agent] Layout: a Cargo workspace at the repo root (`Cargo.toml`,
  `crates/hex/` for the spine, MCP server and session console,
  `crates/hex-gate/` for the daemon, `crates/hex-ui/` for the embedded
  components and themes); the MCP descriptor `hex/hex-mcp.toml`; the console
  hooks as a new hook artifact under `hex/` in an opt-in bundle; ADRs from
  `.agents/adrs/adr_0029` upward; `dist-workspace.toml`,
  `packaging/hex/metadata.json` and `.github/workflows/release-ocx.yml` for
  the release. Interfaces: the spine's JSON per verb (unchanged), the MCP
  tools, the WebSocket event schema, the hook payloads, the queue and ledger
  records, and the `hex-gate` API. Each new interface is fixed in its ADR.
- [settled · agent] The ADRs of this loop record what this discussion
  settled. A new one-way-door decision that the ADR work surfaces goes to the
  queue.
- [settled · agent] Loop end state: the branch with a pull request and green
  dry-runs. The loop merges, publishes and releases nothing without a grant in
  the human's own words.

## Assumptions

- [settled · agent] The visual style is inspired by the hextech look and
  uses no Riot Games assets, logos or names in published artifacts.
- [settled · recon] `hex/DESIGN.md:80-82` says no shipped file requires a
  hook, a background process or a daemon, and "No compiled binary ships"
  (`adr_0013` floor, kept by `adr_0022`). The Rust spine amends this by ADR in
  the same change. `hex/DESIGN.md` stands at 4,994 of its 5,000 words, so the
  amendment cuts as much as it adds.
- [tentative · recon] Plan and step state is derived from git and files at
  call time. The only durable run files are the goal session JSON and the
  review ledger, both under the git common directory, and the spine writes no
  event log. A step's live status is a `Hex-Step:` commit trailer or a ticked
  plan checkbox. `hex/hex-core/workflows/drive.js` emits log lines only.
- [settled · recon] `ocx.sh` packages have exactly two segments, so
  `hex/core` and `hex/gate` are valid names there. No grim MCP descriptor
  launches through ocx yet; this would be the first.
- [settled · recon] Claude Code mods have no webview. A mod can show a pane,
  link to `http://localhost`, fetch from a local server and submit a prompt
  when the session is idle. grim has no plugin kind
  (`.claude/skills/grim-authoring/SKILL.md` § The Five Kinds).
- [settled · recon] No surveyed tool has a plan or task DAG tied to agent
  activity, a structured recommended default on a decision, or an approval
  audit trail for local sessions. Plannotator is the incumbent for browser
  plan annotation.
- [settled · recon] Claude Code's agent view exposes what a session waits
  for through `--json` and a `Notification` hook, so the daemon reads session
  state from the first-party source.
- [settled · recon] A third orchestration level shipped in 0.1.0 to 0.5.0
  and `adr_0020` deleted it for gate and wait cost. `hex/DESIGN.md:60` says
  two levels while `hex/hex-loop/assets/goal-prompt.md` rule 1 says
  meta-orchestrator over sub-orchestrators; no sentence reconciles them, so
  the depth ADR must.
- [tentative · recon] `hex/hex-loop/assets/goal-prompt.md:62-63` (rule 7) has
  sub-orchestrators spawn workers in the foreground. The rule follows an
  incident of 2026-09-06 that lost about two hours, recorded in
  `.agents/research/discuss-hex-web-console-archaeology.md`. Whether a waiting
  nested spawner holds a concurrency slot is unprobed.
- [settled · recon] The typed-consent rule has no ADR
  (`.agents/adrs/adr_0008_pre_plan_discussion_mode.md` leaves the number unassigned),
  and no shipped rule names a web page, a hook or a peer message. The
  decision-queue file was proposed in `supervision-2026-11.md` and never
  built. No quota guard exists.
- [settled · recon] The "no compiled binary" rule rested on named facts:
  grim dropped exec bits, and no build, signing or install path existed
  (`.agents/adrs/adr_0025_spine.md`). A cargo-dist plus ocx pipeline now
  exists in grimoire.
- [settled · recon] No grim registry alias is configured in this repo
  (`grim config registry list` is empty, grim 0.17.1). Sibling Rust repos
  install `rust-essentials`, `code-docs-essentials`, `docs-essentials` and
  `shell-essentials` from `ghcr.io/ocx-sh/lore/`; web repos add
  `typescript-essentials` and the `css-theming` rule. No artifact named
  `ucx-review` appears in any sibling `grimoire.toml`, so the loop searches
  the index for the review artifacts.
- [settled · agent] Same-user isolation is not absolute: a process running
  as the owner could read the pairing secret by deliberate effort. Attestation
  raises the bar and the audit log makes forgery visible; it does not make it
  impossible.

## Success criteria

- [tentative · agent] The `hex` binary matches the Python spine's JSON for
  every verb in a differential suite, then against the committed goldens.
  `hex/hex-core/scripts/hex.py`, `hexlib/`, `hex/hex-retro/scripts/retro.py`
  and `hex/hex-guard/guard.py` are deleted from the source tree, and every
  skill, rule and hook calls `hex`.
- [settled · agent] `grim build --kind mcp` passes for the `hex-mcp`
  descriptor. In a Claude Code session with it installed, every plan, ADR and
  discussion under `.agents/` renders, and deep links with anchors resolve.
- [tentative · agent] A comment on selected text and a button press reach the
  running session without the model polling: between tool calls, at a stop,
  and when idle by the rung the probe confirmed. Arming one wait call at
  session start is not a poll. An automated test covers each path.
- [settled · agent] The plan DAG page shows step states live for a running
  `/hex-execute`, with the worker and its current tool on each active node.
- [settled · agent] A loop that meets a human decision records it and
  proceeds on its recommendation, or parks the dependent steps when the
  decision is a one-way door. A late "yes" closes the record; a late "no"
  freezes the dependent subtree. An eval case under `hex/evals/` shows both.
- [settled · agent] With two sessions running, one `hex-gate` page lists
  both and their open decisions. Pairing takes no manual step after the first
  start. A ratifying request without the pairing secret is refused.
- [tentative · agent] Every component has a passing unit test and a visual
  snapshot in both themes, and the gallery page renders all of them. A change
  to a record or a step state appears in an open page without a reload. An
  automated test asserts the page-weight budget the UI ADR fixes, and the
  gallery page passes the accessibility check that ADR names.
- [settled · agent] The human approves the light and dark theme and the new
  icons in a Claude artifact before the UI track merges.
- [settled · agent] `hex/DESIGN.md` is amended within its word cap,
  `task hex:verify` and `task publish -- --dry-run` are green, and the release
  pipeline's dry-run builds every target platform.

## Threads

- closed — push path without polling: answered by the hook ladder.
- closed — consent: attested browser, conditional on zero setup friction.
- closed — names and `hex-gate` scope.
- closed — autonomy policy: proceed except one-way doors (owner's choice
  against the council's parking recommendation).

## Research

- `.agents/research/discuss-hex-web-console-recon.md` — spine state surfaces,
  grim MCP and hook descriptors, ocx packaging, autonomy limits, constitution
  constraints, brand assets.
- `.agents/research/discuss-hex-web-console-priorart.md` — companion
  dashboards, plan annotation, declarative UI formats, DAG layout.
- `.agents/research/discuss-hex-web-console-harness-push.md` — Claude Code
  channels, hooks, MCP timeouts, cross-session messaging, mods, observation.
- `.agents/research/discuss-hex-web-console-vendor.md` — vendor products:
  async decisions, plan progress, inline review, fleet communication.
- `.agents/research/discuss-hex-web-console-council.md` — council on loop
  autonomy and orchestration depth.
- `.agents/research/discuss-hex-web-console-archaeology.md` — the rules in
  the way of each planned change, their origin records and reasons.

## Related

- `hex/DESIGN.md` — constitution for the hex bundle.
- `hex/hex-core/scripts/hex.py` — the Python spine.
- `hex/hex-core/references/protocol.md` — worker coordination, gates.
- `hex/hex-loop/SKILL.md`, `hex/hex-loop/assets/goal-prompt.md` — goal loop.
- `hex/hex-discuss/SKILL.md` § Caps and halts — the typed-consent rule.
- `hex/hex-guard/`, `hex/hex-native.toml` — shipped hook and opt-in bundle.
- `hex/hex.toml`, `hex/publish.toml`, `ocx.toml`, `grimoire.toml` — bundles,
  publishing and toolchain.
- `hex/assets/hex.svg`, `assets/arcana.svg`, `nox/assets/nox.svg` — icons.
- `.agents/research/supervision-2026-11.md`,
  `.agents/research/parallelism-at-scale-2026-11.md`,
  `.agents/research/goal-loops-2026-11.md` — earlier findings.
- `.agents/adrs/adr_0013_runtime_contracts.md`,
  `.agents/adrs/adr_0022_runtime_stance.md`, `.agents/adrs/adr_0025_spine.md`
  — the rules this work amends.
- The sibling repository `grimoire-rs/grimoire` (outside this repo; paths
  relative to its root): `dist-workspace.toml`,
  `.github/workflows/release-ocx.yml`,
  `.github/actions/release-ocx/action.yml`, `packaging/grim/metadata.json` —
  the release pipeline to copy.

## Open questions

- [NEEDS CLARIFICATION: grim has no plugin kind, so how is a Claude Code mod
  distributed "via grimoire"?]
  Recommended: ship no mod in this loop — the hook ladder and console links
  cover the need, and a mod can follow once grim can carry one.
- [NEEDS CLARIFICATION: where do comments and the decision queue live: tracked
  in the repo, or under the git common directory like the goal session file?]
  Recommended: under the git common directory — they are run state, and
  tracked files would dirty every worktree.
- [NEEDS CLARIFICATION: which target platforms does the first release build?]
  Recommended: the eight cargo-dist targets (six ocx platforms) that
  grimoire's pipeline already builds — the pipeline is copied as it stands.

## Verification

- `cargo test` for the workspace. The differential suite runs each spine verb
  in Python and in Rust on fixture repositories and compares the JSON until
  Python is removed, then compares Rust against the committed goldens.
- `grim build <skill-dir>` for every changed skill, `grim build --kind mcp`
  for the MCP descriptor, `task hex:verify`, `task publish -- --dry-run`, and
  the release workflow's dry-run for every target.
- Hook-path tests: a scripted hook client posts each event and asserts the
  injected context, its frame and its source label for pending input between
  tool calls, at a stop and at an idle wake.
- Component tests and visual snapshots in both themes, the page-weight test
  and the accessibility check the UI ADR names on the gallery page, and a
  stream test that asserts a server event reaches an open page and a client
  action reaches the session.
- Console tests: a fixture `/hex-execute` run asserts the DAG page's node
  states and each active worker's current tool; an anchor-resolution test per
  record type.
- Daemon tests: with two sessions, the page lists both and their open
  decisions; a second daemon start needs no pairing action.
- Consent tests: a ratifying request with the pairing cookie is accepted and
  logged; the same request without it, or with a foreign Origin, is refused;
  a hand-written answer or consent record without the daemon's signature is
  not applied; a read or input request without a credential is refused.
- Eval cases under `hex/evals/` for proceed-and-confirm, proceed-and-reverse
  and park-on-one-way-door.
- The record lint (`kb lint`) stays clean, and `hex/DESIGN.md` stays at or
  under 5,000 words.
- The human's approval of the Claude-artifact design, recorded in the queue.
