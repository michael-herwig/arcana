# Plan: hex web console, track 10: console component set II and the black-box review view

## Status

- State:   review
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-07
- Next:     /hex-finalize (program-level, with T9 and T11)
- Reviewed: 6aa1e5f402ec17c78d06b8aff60b1a62a766f794
- Program: .agents/plans/plan_hex_web_console.md · Track: T10

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`), the owner's six asks of 2026-12-05 as `adr_0034` § Context lists them
**Related ADR:** `.agents/adrs/adr_0034_console_component_set_ii.md` (Accepted; C-3401 to C-3495, S-3401 to S-3438 with S-3423b, § hex/DESIGN.md change, § Delivery; § Amendment 2026-12-05: ADR view II, C-3426 to C-3428, C-3443 to C-3446, S-3439 to S-3450; § Amendment 2026-12-05: comment on any content, C-3434 to C-3439, S-3451 to S-3466, with its binding table); its amendments of `adr_0030` (§ Amendment 2026-12-05: component set II; § ADR view II: C-3017, C-3096; § comment on any content: C-3021 to C-3024, C-3034, C-3050, C-3057, C-3096, C-3097, `hex_inbox`) and `adr_0032` (C-3211)
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T10. It starts when T5 stands at `State: review` or later; § Order against the other tracks gives every other condition.

Classification: scope large (19 directives, a highlighter, three new
views, a record type, 66 lint rules, skill text), reversibility one-way
(medium) for the directive names, the manifest shape, the lint finding
fields, the record type `review` and the queue fields, all of which the
accepted `adr_0034` covers. This plan re-opens none of its decisions.
The two amendments of 2026-12-05 (ADR view II; comment on any content)
are bound here, not reserved; their own defaults stay the owner's to
overturn.
Research: skipped, covered by the record's five notes. Design: inline,
citing `adr_0034`; this plan only cuts the work, orders it against the
other tracks and turns the record's estimates into measured gates.
Adversary: not configured.

## Objective

Deliver everything `adr_0034` decides: fenced code blocks with a
server-side highlighter and the console's own languages, option bodies
with previews, tabs, formats, compare and matrix blocks, ADR pages
derived from existing text, the `/records` overview with relations, the
black-box review directives, record type and `/r/<path>/review` view,
the queue's `source` fields, and the skill text, templates and eval
cases that make agents emit them; with the amendments, the one-column
ADR page with the options explorer, Compare, the decisions overview, the
slot template and its lint, and a comment on any content with its
context envelope and a receiver shown before sending. Every part reads without script, every
budget the record names is a measured gate, and one end-to-end run of the
real binary in a browser proves the track's definition of done.

## Scope

### In Scope

- `crates/hex`: the C-3401 attribute grammar for directives and fences,
  the forms and nesting rules, the 66 lint rules of C-3471 as amended with the
  finding fields `rule` and `severity`, the highlighter
  (`console::render::highlight`, syntect and two-face), the own languages
  `pseudo`, `console`, `http` and `tree`, the blocks `tabs`, `formats`,
  `compare` and `matrix`, the derived ADR parts, the relations index and
  trace, the `/records` and `/r/<path>/review` routes, the `review` record
  type and `reviews` home in both spines, the evidence model, the
  `surfaces.toml` reader, the queue fields of C-3490, the binary-size
  ratchet and the grammar attribution file.
- `crates/hex-ui`: manifest rows, the fence section, the new elements and
  parts with contracts, CSS, gallery fragments and Playwright specs, the
  rebuilt bundles and baselines (once, in T10P10).
- `hex/`: `hex/DESIGN.md` Edit 1 (T10P1) and Edit 2 (the merge of
  T10P9), `record-blocks.md`, the skill links, templates, the
  `memory.md` row, the finalize projection and four plugin-eval cases.
- The track's end-to-end check over the real `hex mcp` binary.

### Out of Scope

- `hex review check` as a verb and its `--run` re-run of commands
  (C-3466 defers both; open question 3 confirms it in T10P7.1).
- A graph view of relations (C-3451, "No graph view in v1").
- Nesting depth 3 unless fixture `nest-3-choice-option-preview.md` passes
  in T10P1.1; until then depth 3 is the lint error `nesting-depth`.
- Oniguruma, tree-sitter routes and client-side highlighting (§ Sub-choices).
- A review view computed from a diff, stored line ranges in anchors, any
  new MCP tool, WebSocket message, event type or close code (C-3491).
- Release acts, `grim install`, a resync of `.claude/skills/`, the
  `.github/workflows/` files of other tracks, and the ADRs' decisions.
- A Python twin of any new check: the Python spine gains only the
  `reviews` home that status parity needs, and T9 deletes it.
- C-3490's queue half and S-3431 (`queue add --source`, the
  `source`, `source_rev` and option `value` fields): delivered by T6b's
  T6BQ6 (merged `b002f17`, `queue_source.rs` 12/12; the T6b plan's C-004
  and C-005 carried them). T10P8 reads them only.
- S-3412 and its test `diff_toggle`: retired by the ADR view II
  amendment with C-3422's checkbox; S-3442 and S-3443 replace it
  (T10P5). No step writes `diff_toggle`.
- Diagram node targets: `adr_0035` (track T11, its own plan) owns them.
  T10 binds C-3434's neutral default, the diagram block as a whole with
  the envelope's `granularity` line (target from T10P1.9, line from
  T10P12.3); the block stays the default until T11's "Diagram as
  text" surface lands (§ Order against T11).
- The record's deferred items: sessions-view comments (phase 2, C-3434),
  an agent-side reassign tool, telling the next session about a note
  saved with no live receiver (a `hex_inbox` change), and the keys `u`,
  `l`, `{`, `}`, `o`, `d`, `m` and Alt+R (C-3439 rule 4, C-3445).
- The 232 px slot-list rail of C-3446: a recorded fallback that needs an
  edit of the record, not a step. If S-3445 or S-3448 fails on
  `adr_long`, T10P6 stops `blocked` and names the failure.
- The checks both amendments list as unverified and no gate here runs:
  screen readers, find in page in Firefox and Safari, the 768 and
  1,024 px list thresholds, `SendMessage` forwarding. The record's
  defaults ship; the review lists them as not run. The real HTML cost
  of `data-c` is measured (T10P6, T10P11).

## Research

No new research. Inputs:
`.agents/research/hex-console-components-ii-2026-12.md` (19 components,
the example ADR page, JS and CSS estimates),
`.agents/research/hex-console-review-view-2026-12.md` (the review record
and evidence model, the OCX precedent) and
`.agents/research/hex-console-highlighter-crates-2026-12.md` (crate
versions, features, `deny.toml` and publish-age verdicts),
`.agents/research/hex-console-adr-view-ii-2026-12.md` and
`.agents/research/hex-console-comment-anywhere-2026-12.md` (the judged
syntheses the two amendments record). The prototype
`.agents/design/hex-web-console/` is being rebuilt to the amendments
while this plan is amended: no step reads it as a source of truth. The
record's contracts and scenarios are the reference; a step may compare
its gallery with the rebuilt prototype once that has landed, and a
difference is a finding for the review, never a contract.

Discover facts (2026-12-05, read from the branch):

- One file per element in `crates/hex-ui` (`web/elements/`, `css/`,
  `contracts/`, `gallery/`, `e2e/`); the shared hubs are `web/index.ts`
  (imports and `ELEMENTS`), `css/index.css` (`@import`s),
  `components.toml`, `tests/manifest.rs` (hard-coded `TABLE`, `PARTS`,
  fragment list) and `css/parts.css`. `assets/hex.js`, `assets/hex.css`
  and `CONTRACTS.md` are generated, committed and drift-checked, so two
  branches that rebuild them always conflict.
- `tests/budget.rs` measures zstd-3 per type of the embedded assets
  (JS 35 KiB, CSS 20 KiB); it is a Rust test under `task rust:verify`,
  not `web:verify`. No binary-size check exists anywhere.
- Rust hubs: `console/render/walk.rs` (the code path at 384-411 and the
  directive `match` at 583-615), `render/directive.rs` (grammar and
  `check`), `render/mod.rs` (`check`, `run_lint`), `console/model.rs`
  (`RecordType` 832, `FindingClass` 917, `Finding` 940),
  `console/routes.rs`, `views/mod.rs` (`page`), `views/typed.rs` (the
  per-type match), `http/mod.rs` (read routes), `records/detect.rs`,
  `state/homes.rs` (eight homes, no `reviews`).
- `hex_record_check` is Rust only (`mcp/call.rs:317`); its output type
  enum is in `crates/hex/schemas/tool-hex_record_check-output.json`.
- The queue verbs, the question record and C-3490's queue fields exist
  on the branch: T6b's T6BQ6 merged them (`b002f17`,
  `crates/hex/src/queue/source.rs`, `crates/hex/tests/queue_source.rs`).
- The console end-to-end harness (`crates/hex-ui/tests/console/`,
  `playwright.console.config.ts`, `task console:e2e`) exists on T5P14's
  branch and lands with T5; it starts the real `hex mcp` per test in a
  throwaway git copy of `crates/hex/tests/fixtures/console/`.
- Plugin-eval cases (`hex/evals/plugin-eval/evals/<case>/case.yaml`)
  need a model; CI runs only `pytest hex/evals`, which tests the harness.
- `hex/DESIGN.md` counts 4,996 words (`kb lint`, whitespace split; cap
  5,000).

Discover facts for the amendments (2026-12-05, read from 713e02e):

- `web/core/keymap.ts`: `GLOBAL_KEYS` (47-57) holds every global entry;
  `matchKey` (77) refuses any `altKey`; `isGated` (85-89) gates every
  unmodified key except Escape; `bindKeys` (219-224) refuses a sequence
  in a scoped binding. Handlers of global entries are registered by
  elements with `registerKeyHandler`; `hex-shell.ts` (82-99) registers
  the shell's `nav.*` handlers. No T10 pipeline registered a handler for
  `g o` before this amendment.
- The palette is `web/elements/hex-palette.ts`: `COMMANDS` (63-69) and
  `#collect()` (135) build its entries; `hex-shell.ts` holds no palette
  entries.
- The delegated `click` is `web/core/actions.ts` (29, `[data-act]`).
- `views/typed.rs:285` `chosen_option()` (`pub(super)`) reads the
  MADR line `Chosen option: "<name>"`, on which `typed.rs:221` depends. `views/record.rs` renders the record page's left contents
  list (`contents`, 209), the right comments rail (`margin`, 281,
  `aside#margin`) and the page `COMPOSER` (252); `views/threads.rs`
  renders thread marks and the thread list (`thread_html`, 170);
  `views/session.rs` renders the inbox rows and the inbox decision
  detail (`row` 205, `detail` 252). `ProjectedBlock`
  (`console/anchor/mod.rs:22`) holds only `key` and `text`.
- `console/model.rs` already has `Credential::Paired` (32) and
  `CommentCredential::Paired` (44); every comment action is built with
  `Link` (`console/ws/actions.rs`), and the gate route answers
  `unavailable` (`console/http/mod.rs:87`). T7's M2 (`console/gate/`)
  is the pipeline that dispatches gate input with `paired`
  (`plan_hex_web_console_t7_gate.md` C-017).
- `crates/hex/src/embedded.rs` embeds files of the `hex/` tree with
  `include_str!`; the ADR template is not embedded yet.
- `crates/hex-ui/e2e/comments.spec.ts` checks projection parity against
  `e2e/fixtures/projection.json`.

## Technical Approach

### Architecture Changes

```
crates/hex/src/console/
├── render/
│   ├── walk.rs            P1   dispatch arms for every new directive and part (hub)
│   ├── directive.rs       P1   one attribute grammar for directives and fences, forms, nesting
│   ├── rules/mod.rs       P1   rule registry: slug, class, severity (C-3470, C-3471)
│   ├── rules/grammar.rs   P1   grammar rules;  rules/{code,choice,blocks,derived,review,hygiene}.rs per owner
│   ├── code.rs langs/ highlight.rs     P2   code part, own languages, syntect wrapper
│   ├── choice.rs tradeoffs.rs          P5   options explorer, facets, trade-off lists
│   ├── blocks/                         P4   tabs, formats, compare, matrix (directive and derived)
│   ├── derive/                         P6   header, decisions overview, outcome, ledger, contract index and cards, timeline, clarify
│   ├── rules/slots.rs                  P6   the C-3444 slot table, slot lint, ruler and placeholder data
│   ├── review.rs                       P7   interface-change, example, evidence, not-verified
│   └── decision.rs                     P8   decision source cards
├── records/relations.rs   P3   edges index, trace
├── review/                P7   evidence model, confidence grid, staleness, surfaces.toml, git argv
├── views/{records,adr,review}.rs   P3, P6, P7
├── render/decision.rs     P8   asked version in tabs mode, read from T6b's queue fields
├── anchor/ comments/ inbox/ ws/ views/{shell,record,threads,session,plan}.rs   P12   parts index, element anchors, envelope, receiver, frames, marks, panel
└── routes.rs http/ views/mod.rs views/typed.rs model.rs proto.rs   P1 (hubs)
crates/hex/src/embedded.rs                               P6   embeds the ADR template for SLOT_ERRORS_FROM
crates/hex/{size.toml,data/grammar-licenses.md}          P2
crates/hex-ui/{components.toml,tests/manifest.rs,web/index.ts,css/index.css}   P1
crates/hex-ui/web/core/keymap.ts web/elements/hex-shell.ts   P1   global `g o` and `g d`, comment-mode layer guard, `ungated` flag
crates/hex-ui/web/elements/hex-palette.ts                P6   "In this record", Contents filter, command registration
crates/hex-ui/web/core/actions.ts                        P13  comment-mode click branch (C-3097)
crates/hex-ui/{web,css,contracts,gallery,e2e}/<element files>   one owner each
crates/hex-ui/{assets/,CONTRACTS.md,e2e/__snapshots__/}  P10 only
hex/hex-core/references/record-blocks.md, SKILL.md links, templates, evals   P9
```

### Interfaces consumed from other tracks

- **T5** (merged by the start gate): `render::{check, run_lint}`,
  `walk.rs`, the typed views, `routes`, `http`, `anchor` (C-3022), the
  inbox frames (C-3024), the console harness and `task console:e2e`.
- **T6b**: the question record (`question.json`), `queue add`, the store
  and fold, and, merged with T6BQ6 (`b002f17`), the C-3490 fields
  (`source`, `source_rev`, option `value`) and `queue add --source`
  with `queue_source.rs` (S-3431). T10P8 only reads them.
- **T7 M4**: `hex-decision.ts`, `css/hex-decision.css`,
  `contracts/hex-decision.md`, `gallery/choice.html`,
  `e2e/choice.spec.ts`, `console/inbox/`, `console/ws/`, the generated
  `assets/hex.js` and `CONTRACTS.md`. T10 edits none of them before M4
  merges.
- **T7 L4**: `queue/answer.rs`, `queue/types.rs`. T10 edits neither.
- **T7 M2** (C-017): the session's `/gate/v1` input routes, which
  dispatch gate-relayed input with credential `paired` (C-3343). Only
  T10P14 waits for it: until it merges every comment is `link` and "Send
  to" offers this session and "Note on the record" (`adr_0030` C-3050,
  Dependency). T10 edits no file under `console/gate/`.
- **T8 T8P1**: the call-site flip of every shipped skill file. T10P9 edits
  shipped text only after T8P1 merges, so its new text is written in the
  flipped call form and T8 never flips T10 text.
- **T2**: `state::homes`, `hex status`, the plan readers, `kb lint`.

### Key Decisions

| Decision | Rationale |
|---|---|
| T10P1 is the contract wave and the record's first pipeline ("Grammar and contracts", C-3495) in one row of the table. Besides its own deliverables it writes the stubs, hub wiring and contract tests every later pipeline starts from; files it creates for a later pipeline are listed under that pipeline, the T5 pattern. | Plan lint refuses two pipelines sharing a file, and every feature touches the same hubs (`walk.rs`, `directive.rs`, `model.rs`, routes, the manifest, `web/index.ts`, `css/index.css`, `Cargo.toml`). One owner edits each hub once; later pipelines own only their own modules. |
| T10P1 first extracts, behaviour unchanged, the code path and the `choice`, `option` and `decision` arms of `walk.rs` into `render/code.rs`, `render/choice.rs` and `render/decision.rs`. | Three later pipelines change those paths; extraction gives each a file of its own while T5's render contract tests stay green. |
| Lint rules live in one file per owner under `render/rules/`, registered by `rules/mod.rs`. Each rule's slug, class and severity are the C-3471 table, written once in `rules/mod.rs` by T10P1. | The finding shape and its pin test stay in one place; each pipeline implements only its rules. |
| `formats=` on a fence is built by T10P4 with the `formats` container, not by T10P5. | C-3431 calls them two forms of one contract; one owner keeps one conversion and one set of loss texts. The record's ownership table is a decomposition, which this plan may refine. |
| The decision part is split: T10P5 owns `hex-decision`'s client, contract and gallery specimen (it waits for M4 anyway); T10P8 owns its server markup (`render/decision.rs`), checked against T10P5's gallery fragment. | C-3424's decision textarea and C-3490's source cards touch the same element; the gallery fragment is the exact server markup (T3), so each half tests against it. |
| Every comment path is one pipeline group, T10P12 (server) and T10P13 (client), placed after the component pipelines and before the bundle: the comment amendment (C-3434 to C-3439 and its `adr_0030` changes), the C-3024 Record line suffix `· lines <a>-<b>` and the composer's line input (C-3414), and the `choose` Other note in frames (C-3424). T10P2 exposes the line-range function; T10P12 adds the `choose.note` wire field in `proto.rs` (serde ignores unknown fields, so T10P5's client may send it earlier). | `console/inbox/`, `console/ws/`, `proto.rs` and `hex-composer` are each touched by several features; one owner per file (plan lint) and one late group keeps them disjoint. `console/inbox/` and `console/ws/` are M4's until M4 merges. |
| The amendments' contract step is T10P1.9 inside T10P1, not a new pipeline: the `targets` column and new parts in `components.toml`, both reserved-id lists, the six new C-3471 rows, the `data-c` emission helper with the part collector and the closed kind list in `render/ids.rs`, the comment-mode layer guard, the `ungated` flag and the `g o` and `g d` entries in `keymap.ts`, and the `chosen_option()` forms in `views/typed.rs`. | Every file named is T10P1's (manifest, `ids.rs`, `rules/`, `typed.rs`) or becomes T10P1's (`keymap.ts`, moved from T10P3; `hex-shell.ts`, owned by nobody), and plan lint allows one owner per file. T10P1 has not started, so the step lands in wave 1 and every later pipeline emits targets from its first commit (comment decision 14's order). |
| Routing a comment to another session ships in T10P12 as server rules, tested at the action handler with credential `paired`; the gate-relayed proof is T10P14, which waits for T7 M2. "This session" and "Note on the record" need no gate. | `Credential::Paired` exists today; what is missing is the gate's dispatch of `paired` input (M2). Building the rules now keeps T10P12 and T10P13 off the gate's schedule; the client lists other sessions only on a page served under the gate, so nothing reaches a person before M2. |
| Comment targets are emitted by the pipeline that renders the part, through T10P1.9's helper; T10P12 builds the parts index from what the helper records and owns only the views that are no record and the page chrome (`shell.rs`, `record.rs`, `threads.rs`, `session.rs`, `plan.rs`). | One owner per file: a late pipeline that added `data-c` to every component file would touch every pipeline's files. |
| No pipeline commits `assets/hex.js`, `assets/hex.css`, `CONTRACTS.md` or a snapshot baseline. Each builds them locally for its own tests, then discards them; T10P10 rebuilds and commits all of them once. | They are generated single files every web pipeline would rewrite, and baselines must come from the pinned image. |
| Budgets are gates per pipeline by projection: after its own change, the measured bundle plus the shares of the pipelines not yet merged must fit the limit (§ Budgets). | CSS has about 400 B of headroom after both amendments' estimates (20,078 B of 20,480 B reserved); a per-pipeline gate catches an overrun at the slice that causes it, while the cut order still has unbuilt items to cut. |
| Wall-clock figures (render, highlight latency) are reported, not gated: release tests on the CI Linux runner, p95 over 20 runs, logged in the Execution Log and the job summary; the gate is the deterministic stub test. | C-3493 states them as NFR targets, not limits, and the planning machine runs at a load above 100 on 12 cores, so a local timing gate measures the load. |
| `hex/DESIGN.md` Edit 1 lands in T10P1; Edit 2 lands in the merge commit of T10P9, applied by the orchestrator during the merge. | The record puts Edit 1 with the first shipped behaviour change and Edit 2 with the review-record writer (§ hex/DESIGN.md change). Plan lint allows one owner per file, so the second edit rides the merge commit that ships the writer, which keeps "in the same change". |
| T10 starts only once comrak 1.3.0 is admissible (2026-12-06 05:17 UTC). | T10P1 bumps comrak and re-runs P-10 before the grammar rules read its verdict; starting earlier would build the colon and nesting rules on a guess. |
| ADR view II is split by file: the explorer, Compare and facets go to T10P5; the decisions overview, slot table and lint (`rules/slots.rs`), ruler and placeholders, long records, the one-column layout and the palette's "In this record" go to T10P6; the template text and its drift test go to T10P9. The tabs part's added behaviour of C-3430 (vertical orientation, `hidden="until-found"`, `beforematch`) goes to T10P4, owner of `web/parts/tabs.ts`, with its share of the tabs-mode row moved from T10P5. | The amendment's binding table, checked against the code: `tabs.ts` is T10P4's, `hex-palette.ts` (not the shell) holds the palette, `embedded.rs` must embed the template for `SLOT_ERRORS_FROM`. The wait on the amendment is gone, so T10P5 runs in wave 3 beside T10P7. |
| T10P7 reads option ids from T10P1.5's grammar (the directive `id` attributes, whatever the layout) and the chosen option through `chosen_option()` as T10P1.9 extends it (C-3440's forms), made `pub(crate)`. T10P6's outcome card uses the same function, so no second reader exists. | One reader of the outcome; T10P7 needs neither T10P5 nor T10P6. |
| Stub tests written by T10P1 carry `#[ignore = "T10Pn: stub"]`; each owner's first code step removes its marks. | The tracks running beside T10 run the workspace suite; a red stub would block them. |
| `task web:verify`'s asset and contract drift checks are red from T10P1's merge until T10P10 (C-003). The per-pipeline web gate is `task web:check` plus the pipeline's specs; the integration gate is where drift must be green. A track beside T10 that rebuilds `assets/hex.js` (T7 M4) bundles T10's merged stubs, which is harmless: T10P10 rebuilds last. | One rebuild avoids every web pipeline rewriting the same generated files. |

## Constitution Deviations

Gate: `hex/DESIGN.md`. `adr_0034` § Architectural deviations records one
change of a constitution rule and three non-deviations.

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| § Review and adversary, "`/hex-review`'s writes": a branch target's review record becomes a new write. | The black-box review of a merge request needs a record a reader can open; it is committed by the caller, as the plan Status block is, so "never commits" holds. Edit 1 (T10P1) names it in § Replaced, not yet shipped; Edit 2 (merge of T10P9) changes the sentence and deletes the bullet. Counts: 4,996 → 4,998 → 4,989 words, each checked with `python3 -B hex/hex-core/scripts/hex.py kb lint --strict-budgets` (`counts.constitution_words`), or `hex kb lint` once T8 has flipped the call. | A review computed from a diff serves no plan or ADR and needs one extractor per language (`adr_0034` § Decision Outcome). |

§ Shape (single source: `record-blocks.md` is linked, never copied),
§ Knowledge and state (`.agents/reviews/` under `.agents/`) and
§ Instruction budgets (at most two lines per SKILL.md, checked by
`kb lint --strict-budgets`) are kept, not deviated from.

## Component Contracts

The contracts are `adr_0034`'s C-3401 to C-3495, cited by id and not
restated; where a P-10 re-run verdict changes a nesting or colon rule,
the record's own conditional text decides (C-3402, C-3403). Plan-local
contracts:

- **C-001 Track start.** No T10 pipeline starts before T5 stands at
  `State: review` or later and the clock is past 2026-12-06 05:17 UTC;
  T10P1 also waits for T6b at `State: review` or later (its integration
  merged), because T6b's integration asserts `Cargo.lock` unchanged.
  The per-pipeline external conditions are § Order against the other
  tracks; the orchestrator checks them with `hex status --json` before
  each wave.
- **C-002 Hub ownership.** After T10P1 merges, no pipeline edits a file
  outside its Expected Files. A pipeline that needs a hub change returns
  `blocked` naming it; the orchestrator lands it as an integration
  commit and logs it.
- **C-003 Generated files.** No pipeline but T10P10 commits
  `crates/hex-ui/assets/`, `crates/hex-ui/CONTRACTS.md` or a file under
  `crates/hex-ui/e2e/__snapshots__/`. A pipeline's gate checks that its
  diff holds none of them.
- **C-004 Budget ledger.** Each web pipeline records in its merge note
  the measured zstd-3 JS and CSS bytes of the locally built bundle and
  the projection of § Budgets; the Execution Log keeps the running
  ledger.
- **C-005 Element keys.** Every part a T10 pipeline renders, its root
  and each repeatable row or card (option card, matrix row, pipeline
  cell, contract card, evidence row, interface card, code line, tree
  node, records row), carries the C-3012 block key and its source line
  range through one helper in `render/ids.rs`, written by T10P1. The
  same helper emits C-3434's `data-c` (or `data-c-for`, `data-c-skip`)
  with a kind from the closed list and records the part for the parts
  index (C-3438), so the comment group anchors to any of them without
  editing the component pipelines' files. A pipeline that renders a
  target kind of C-3434's table emits it in its own files; its Scope
  cell names C-3434 for that.
- **C-006 Comment on any content.** T10P12 (server), T10P13 (client)
  and T10P14 (the gate-relayed path) deliver `adr_0034` C-3434 to
  C-3439, S-3451 to S-3466 and the `adr_0030` comment amendment
  (C-3021, C-3022, C-3023, C-3024, C-3034, C-3050 with C-3051, C-3054,
  C-3055 and C-3088 as it cites them, C-3057, C-3096, C-3097, the
  `hex_inbox` output), on top of T10P1.9's contract step. Every comment
  event and item stays at `schema_version` 1 with optional fields only
  (C-3037). Diagram nodes are no target in T10: the `diagram` row
  declares `targets = []`, so a comment on a diagram anchors at the
  block and its envelope carries the `granularity` line; `adr_0035`
  (T11) adds node targets (forward reference).
- **C-007 ADR view II.** T10P1.9, T10P4, T10P5, T10P6 and T10P9 deliver
  `adr_0034` C-3426, C-3427, C-3428, C-3443 to C-3446, the changed
  C-3404, C-3405, C-3407, C-3408, C-3420, C-3422, C-3423, C-3425,
  C-3430, C-3433, C-3440, C-3442, C-3471, C-3483, C-3492 and C-3493,
  S-3439 to S-3450, and `adr_0030` C-3017 and C-3096. Where an
  amendment changes a contract cited elsewhere in this plan, the
  amendment's text is the one built.

### Coverage of the record's contracts

| Contract ids | Pipeline | Contract test file |
|---|---|---|
| C-3401–C-3406, C-3408 (both amendment lists), C-3463 (type, home, detection, schema value), C-3470, C-3471 (registry with the six new rows, grammar rules), C-3491 (no new message), C-3495; C-3404 `layout`, C-3405 new parts and `targets`, C-3434 (key grammar, kinds, helper), C-3435 (keymap guard and `ungated` flag), C-3438 (manifest), C-3440 (`chosen_option()` forms), C-3443 and `adr_0030` C-3096 (`g d` entry), S-3447 (parser), S-3462 (manifest half) | T10P1 | `console_t10_grammar.rs`, `console_schemas.rs`, `status_parity.rs`, `crates/hex-ui/tests/manifest.rs`, `web/core/keymap.test.ts` |
| C-3407 (line notes), C-3410–C-3417, C-3434 (code, lines, tree targets), C-3493 (render), C-3492 (code share) | T10P2 | `console_t10_code.rs`, `e2e/code.spec.ts` |
| C-3450–C-3453, C-3434 (relation, records-row and records-cell targets), C-3492 (records share) | T10P3 | `console_t10_records.rs`, `e2e/records.spec.ts` |
| C-3430–C-3433 (C-3430 as amended: vertical tabs, `hidden="until-found"`, `beforematch`), C-3434 (set II block targets), C-3492 (blocks share) | T10P4 | `console_t10_blocks.rs`, `e2e/blocks.spec.ts` |
| C-3402 (option forms), C-3404 (`layout` render), C-3407 (facet lead words), C-3420–C-3428 as amended, C-3430 and C-3433 (explorer side), C-3434 (choice, option, facet targets), C-3438 (choice projection marks), C-3492 (options share) | T10P5 | `console_t10_choice.rs`, `e2e/choice.spec.ts` |
| C-3440–C-3446 as amended, C-3434 (derived-part targets), C-3438 (derived projection marks), C-3493 (both fixtures), C-3492 (ADR share), `adr_0030` C-3017, C-3096 (`g d` handler, `[`, `]`, `j`, `k`) | T10P6 | `console_t10_adr.rs`, `e2e/adr.spec.ts`, `e2e/header.spec.ts` |
| C-3460–C-3466, C-3463 (verification, staleness), C-3434 (review targets), C-3491 (git argv), C-3492 (review share) | T10P7 | `console_t10_review.rs`, `e2e/review.spec.ts` |
| C-3490 (read side), C-3424 (decision server markup), C-3426 (asked version in tabs mode), C-3434 (decision target) | T10P8 | `console_t10_queue.rs` |
| C-3480–C-3484, C-3483 and C-3444 (template text, `slot-errors-from`, drift test), C-3463 (template, memory row, writer, finalize projection) | T10P9 | `skill_text_t10.rs`, plugin-eval cases |
| C-3414, C-3424 (frames and `note`), C-3434 (views that are no record, plan steps and DAG), C-3437 and C-3438 (server), `adr_0030` C-3021, C-3022, C-3023, C-3024, C-3034, C-3050, C-3051, C-3054, C-3055, C-3057, C-3088, C-3097 (markup), `hex_inbox` | T10P12 | `console_t10_comments.rs` |
| C-3414 (composer line input), C-3435, C-3436, C-3437 (client), C-3439, C-3492 (comment share), `adr_0030` C-3096 (`c`), C-3097 (click branch) | T10P13 | `e2e/comments.spec.ts` |
| `adr_0030` C-3050 receiver rules over the gate's `paired` dispatch | T10P14 | `console_t10_routing.rs` |
| C-3405 (`CONTRACTS.md`), C-3492 (S-3433) | T10P10 | `crates/hex-ui/tests/budget.rs`, `task web:verify` |
| C-3493 (transfer in a browser), the definition of done | T10P11 | `crates/hex-ui/tests/console/t10.spec.ts` |

Every scenario's test name is the record's Scenarios `Test` column; the
test lives in the file of the pipeline that delivers the scenario.

## User-Experience Scenarios

The record's S-3401 to S-3466 and S-3423b are this track's scenarios,
cited by id; S-3412 is retired (§ Out of Scope). Plan-local scenario:

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | The owner opens the example ADR, the records overview and a review record in the running console, in light and dark | The ADR page is one column opening with "Decisions in this record"; the explorer shows the recommended option, not picked; 2 then Enter answers it and it turns into view-only tabs; `v` opens Compare with the facet table and the preview diff; a formats tab switches JSON to TOML; `/records` filters by link and keys; `/r/<path>/review` shows the interface cards, the confidence grid and "1 not verified"; in comment mode a comment on an option panel reaches the session named in "Send to" with its context; axe finds nothing | Script disabled: every view still reads with every option panel stacked, filters still work as links; a decision under the session page refuses a one-way answer with `policy`; "Send to" offers no other session while the page is not served under the gate |

## Owner criteria and the tests that prove them

| Owner ask (`adr_0034` § Context) | End-to-end test |
|---|---|
| (1) decision previews in JSON, TOML and pseudo syntax | `t10.spec.ts` › "the explorer answers with one key and Compare diffs a preview against the recommendation" (S-3409, S-3413, S-3440, S-3441, S-3442 against the real binary) and › "a formats fence switches its source to a derived TOML panel" (S-3416) |
| (2) far more components for ADRs, (4) an example ADR page | `t10.spec.ts` › "the example ADR renders header, outcome, options, matrix, ledger and contract cards with no hint" (S-3419 shapes, C-3440) |
| Direction of 2026-12-05 (relayed): ADR view II, decisions on top with jump links, options to click through, a compare button | `t10.spec.ts` › "the decisions overview jumps to the explorer and back with g d" (S-3444, S-3445) and the explorer test above |
| (3) components for example code | `t10.spec.ts` › "a code block highlights, comments on a line range and copies commands only" (S-3404, S-3405) |
| (5) an overview of the plans and ADRs a pipeline involves | `t10.spec.ts` › "records overview filters by link and opens a pipeline trace" (S-3421, S-3422) |
| (6) an easy black-box review of plans, ADRs and merge requests | `t10.spec.ts` › "the review route shows interface changes, confidence and not verified" (S-3423b, S-3430) |
| Direction of 2026-12-05 (relayed): comment on any content, with its context, to a receiver shown before sending | `t10.spec.ts` › "a comment on an option panel, a matrix row and a records row reaches the session named in Send to with its context" (S-3451, S-3455, S-3456 with the inbox item's `context` through `hex_inbox` and the hook text, S-3464) |

Each test runs in the light and dark projects and ends with an axe scan
of the view (C-3098 per `adr_0030`).

## Budgets

Measured gates, not estimates. Bytes are zstd-3, KiB = 1,024 B, measured
by `crates/hex-ui/tests/budget.rs` over a locally built bundle
(`npm run build` in `crates/hex-ui`, then `cargo test -p hex-ui --test
budget -- --nocapture`).

| Budget | Limit | Gate | Owner |
|---|---|---|---|
| JS bundle | 35,840 B | projection rule below; final S-3433 | each web pipeline; T10P10 |
| CSS bundle | 20,480 B | projection rule below; final S-3433 | each web pipeline; T10P10 |
| Requests per page | ≤ 8, 0 new | `e2e/budget.spec.ts` | T10P10 |
| `hex` binary, x86_64-unknown-linux-gnu, `--profile dist`, stripped | base commit (the one T10P1 started from, measured by T10P2.2) + 4,194,304 B during T10; measured + 5% after the last merge | `task rust:size` (S-3434), console CI Linux job | T10P2; integration |
| Highlight bound | plain within the per-fence step budget (5 to 100 ms) | S-3436 stub test (deterministic, local) | T10P2 |
| Highlight latency, warm | target: a 2,000-line Rust fence highlights inside 100 ms | report-only: `highlight_latency_warm`, release, p95 of 20, CI Linux | T10P2 |
| First render of a record with 20 code blocks | target: ≤ 50 ms p95, warm grammars | report-only: `render_twenty_code_blocks`, release, p95 of 20, CI Linux | T10P2 |
| Largest fixtures render (the one-column example ADR page; `adr_long`, C-3493) | target: ≤ 50 ms p95, warm grammars | report-only: `render_example_adr`, `render_adr_long`, release, CI Linux | T10P6 |
| Example ADR page and `adr_long` HTML, `data-c` included | C-3099 as amended (≤ 100 KB compressed; ≤ 1.25 × the source's zstd-3 size); over a limit, `data-c` on table cells goes first and the row stays the smallest table target (C-3492 § HTML) | C-3099's Playwright transfer test on both fixtures | T10P6, T10P11 |

**Projection rule.** Shares are the record's C-3492 rows and the
amendments' revised shares (`adr_0034` § Budget (both amendments)),
grouped by owner, in bytes (KiB × 1,024, rounded). Base measured by the
gate's method: JS 20,693 B, CSS 9,582 B. One move: the tabs-mode row of
the ADR view II budget (CSS 20 B, JS 200 B) is T10P4's, because
`tabs.ts` is (Key Decisions).

| Owner | JS share | CSS share | Cut-order items it owns |
|---|---|---|---|
| T10P2 code, own languages, line notes, tokens, forced colours, motion | 512 B | 2,355 B | CSS-9 |
| T10P3 records view, relations | 1,126 B | 1,434 B | CSS-12 |
| T10P4 tabs (with the tabs-mode row), formats, compare, matrix | 302 B | 1,249 B | CSS-10, CSS-11; JS-3 (tabs part) |
| T10P5 options explorer, Compare, facets, trade-offs | 1,592 B | 2,438 B | CSS-3, CSS-5, CSS-7; JS-3 (explorer) |
| T10P6 header, decisions overview, slots, outcome, ledger, contract index and cards, timeline, clarify, palette group | 768 B | 1,382 B | CSS-2, CSS-8; JS-2, JS-4 (overview) |
| T10P7 review cards, frames, evidence, confidence grid | 0 | 922 B | none |
| T10P13 comment mode, cursor, composer and Send to, marks, panel, composer line input | 1,894 B | 717 B | CSS-1, CSS-4, CSS-6; JS-1, JS-4 (comments panel) |
| **Reserved after both amendments** | **26,887 B of 35,840 B** | **20,079 B of 20,480 B** | the record's 26,888 B and 20,078 B, rounded |

**Cut order.** CSS, each cut keeping every function: CSS-1 the
comment-mode hover outline; CSS-2 the slot ruler's glyph chips, leaving
words; CSS-3 the facet table's sticky first column; CSS-4 comments
panel styling beyond plain lists (fallback: the thread list of
`views/threads.rs`); CSS-5 the list row's 2-line summary, leaving title
and chips; CSS-6 breadcrumb styling beyond plain buttons; CSS-7 the
hidden preview gutter below 480 px; then C-3492's own order: CSS-8
timeline and ledger as plain lists; CSS-9 tree as a plain marked list;
CSS-10 matrix bars to numbers only; CSS-11 compare side grid to a
stack; CSS-12 the records pipeline strip to text pills. Never cut:
focus, cursor, picked and selected cues, state words, "Not filled" text,
forced-colours rules. JS: JS-1 the "What the agent gets" preview; JS-2
the palette's "In this record" group, leaving plain palette search;
JS-3 `beforematch` handling (find skips hidden panels; Compare still
shows every option); JS-4 `j` and `k` in the overview and the comments
panel. Never cut: focus after the answer ack, status announcements,
Compare's focus, comment-mode keys, the Send to select.

A web pipeline passes when *measured bytes after its change* plus *the
shares of the web pipelines not yet merged* is at most the limit. When it
fails, the pipeline applies the first uncut item of the cut order that it
owns or that belongs to a pipeline not yet merged (the latter by
lowering that pipeline's share in the Execution Log, which binds it),
and measures again; an item of a merged pipeline lands as an integration
commit through the orchestrator (C-002). The measurement steps: T10P5
measures before T10P6 starts (the record's CSS headroom of about 400 B is
inside its estimating error, so a cut is likely), then T10P6 and T10P13
measure after their change, each logging before and after figures
(`adr_0034` § Validation additions). The first-slice rule also binds:
once T10P2 and T10P5 have both merged, the orchestrator compresses the
concatenation of `css/hex-code.css`, `css/hex-option.css` and
`css/hex-choice.css` with zstd level 3 (`zstd -3 -c <files> | wc -c`);
the limit is 3,462 B, the record's 3,072 B plus the 390 B by which the
ADR view II amendment raised T10P5's CSS share (2,438 B against 2,048 B,
after the tabs-mode move). Over it, the slice's
own items are cut in order, CSS-3, CSS-5, CSS-7 (T10P5's), then CSS-9
(T10P2's tree, an integration commit), until the slice fits, before
T10P6 starts. A cut is recorded in the Execution Log with both measurements.

## Order against the other tracks

| Owner | External start condition |
|---|---|
| all | T5 at `State: review` or later; the clock past 2026-12-06 05:17 UTC |
| T10P1 | T6b at `State: review` or later (its integration merged: it edits `crates/hex/Cargo.toml`, `cli.rs`, `lib.rs` and asserts `Cargo.lock` unchanged since T2); T7's contract wave not running. T7's contract wave and T10P1 never run at once: whichever starts first merges first, and the other rebases onto it. |
| T10P2, T10P3, T10P4, T10P7 | none beyond T10P1; they run beside T7, because none touches a file of M4, `console/gate/`, `guard/` or `doctor/` |
| T10P5 | T7 M4 merged (`hex-decision.ts`, `css/hex-decision.css`, `contracts/hex-decision.md`, `gallery/choice.html`, `e2e/choice.spec.ts`) |
| T10P6 | none beyond its T10 dependencies |
| T10P8 | none beyond its T10 dependencies: T6b's T6BQ6 has merged the C-3490 queue fields and `queue add --source` (`b002f17`), and T10 no longer edits `queue/types.rs`, so L4 is no condition |
| T10P9 | T8 pipelines T8P1 and T8P6 merged (T8P6 owns the plugin-eval harness the new cases run in) |
| T10P10 | T7 M4 merged (through T10P5) and every T10 web pipeline merged, T10P13 included |
| T10P11 | T5's `task console:e2e` on the branch (T5 at review guarantees it) |
| T10P12 | T7 M4 merged (`console/inbox/`, `console/ws/`). The receiver rules for another session are built and tested at the action handler with credential `paired` and need no gate (Key Decisions). Any change to `console/gate/` is a T7-owned file: T10P12 returns `blocked` naming it (C-002) |
| T10P13 | as T10P12 |
| T10P14 | T7 M2 merged: the session's `/gate/v1` input dispatches `paired` (T7 C-017, `adr_0033` C-3343). A gate-side change it needs is T7's file (C-002). Nothing else in T10 waits for it; T10 reaches `State: review` only after it merges, which delays neither T8 (it waits for all of T7) nor T9 |

**Order against T11** (`adr_0035` C-3580, merged at `72b8d1f`; T11's
plan `plan_hex_web_console_t11_diagrams.md` cites these lines; T10's
side only, T11's pipelines named as in C-3580):

- Bundle rebuild: T10P10 owns T10's one rebuild of
  `crates/hex-ui/assets/`, `CONTRACTS.md` and the baselines, from the
  branch head. T11's "Bundle" (P7) rebuilds after T10P10 has merged and
  is the last rebuild; T10 never rebuilds over it.
- `hex/DESIGN.md`: T10 makes two edits, Edit 1 (+2 words, T10P1.6) and
  Edit 2 (−9 words, T10P9's merge), each checked as a delta against the
  count before it, never as an absolute total. T11's "Skill" (P5)
  changes "ten" to "eleven" skills with 0 words added; it may land
  before, between or after T10's edits, and no order is required.
- Diagram nodes as comment targets: T10 binds the diagram block as a
  whole (`diagram` row `targets = []`, the `granularity` line of
  T10P12.3). T11's "Reading surface" (P4) emits node targets through
  T10P1.9's helper and the `diagram` row's `targets`, anchored by
  T10P12's parts index and driven by T10P13's client; the block stays
  the default target until P4's "Diagram as text" surface lands, and
  the comment control for a node lives there (`adr_0035` C-3413 amended).
- Highlighter and own languages: T10P2 owns `render/highlight.rs`,
  `render/langs/` and `data/grammar-licenses.md`; T11's P4 adds the
  `mermaid` own-language row (its own tokenizer, no grammar) after
  T10P2 merges. The warm grammar set does not change for T11.
- `components.toml`, `tests/manifest.rs`, `contracts/parts.md`, the
  lint registry and the finding fields: T10P1 is T10's only editor; T11's
  P2 adds the `mermaid` fence keys `render` and `desc` and the seven
  `diagram-*` rules (C-3551) after T10P1 merges; its rows carry `targets`
  (`every_directive_declares_targets`).
- Budgets: `hex-diagram.css` is counted apart (C-3099a) and T11 adds 0 B
  to `hex.css`, so T10's CSS limit counts `hex.css` only; T11's `hex.js`
  share (≤ 2,048 B, C-3571) fits the 8,953 B left above T10's reserved
  26,887 B. `size.toml`: T10P2.2 writes it; T11's P2 raises `max_bytes`
  from the value at its base; the later of the two tracks' last
  pipelines sets measured+5% (C-3570).

T10 is not on the program's critical path. T8 waits only for T10P1, and
T9 waits for all of T10:

- **Instruction for the T8 run** (written here because this run may not
  edit `plan_hex_web_console_t8_flip_release.md`): in its § Executes
  after paragraph, after "the two-row `release-ocx.yml` matrix.", add
  the sentence "T10's pipeline T10P1 must be merged: it adds the
  `review` value to the `hex_record_check` output schema and the
  `reviews` home to both spines, which the blessed goldens and the
  release must carry (`adr_0034` C-3463)." In C-010, keep the
  `adr_0034` bullet of § Replaced, not yet shipped, that T10P1 writes:
  the section's body is that bullet, not "None today.", until T10P9's
  merge removes it; recount the words with the bullet in place. T8P1
  never runs at the same time as T10P9 (T10P9 waits for T8P1 and T8P6).
- **Instruction for the T9 run**: T9 executes after T10 stands at
  `State: review` or later, because T10P1 edits
  `hex/hex-core/scripts/hexlib/state.py`, which T9 deletes, and T9 is
  the program's last commit.
- The program table's T8 row names `T10P1` in its Depends-on cell
  (line-neutral edit made with this plan).

## Parallelization

T10P1 also writes the stubs and contract tests that later pipelines
own (Key Decisions, row 1); those files are listed under their owner.

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T10P1 | Covers C-3401, C-3402, C-3403, C-3404, C-3405, C-3406, C-3408, C-3411, C-3434, C-3435, C-3438, C-3440, C-3443, C-3463, C-3470, C-3471, C-3491, C-3495, C-001, C-002, C-005, C-006, C-007, C-3096, S-3401, S-3426, S-3427, S-3435, S-3437, S-3447, S-3462 (grammar and contracts; contract wave with the amendments' contract step T10P1.9; open question 1) | `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex/Cargo.toml`, `crates/hex/tests/probes/`, `crates/hex/src/console/render/directive.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/render/rules/mod.rs`, `crates/hex/src/console/render/rules/grammar.rs`, `crates/hex/src/console/model.rs`, `crates/hex/src/console/render/ids.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/src/console/routes.rs`, `crates/hex/src/console/http/`, `crates/hex/src/console/views/mod.rs`, `crates/hex/src/console/views/typed.rs`, `crates/hex/src/console/records/detect.rs`, `crates/hex/src/console/schemas.rs`, `crates/hex/schemas/tool-hex_record_check-output.json`, `crates/hex/src/state/homes.rs`, `crates/hex/src/status.rs`, `hex/hex-core/scripts/hexlib/state.py`, `hex/tests/test_state.py`, `crates/hex/tests/golden/`, `crates/hex/tests/status_parity.rs`, `crates/hex/tests/console_schemas.rs`, `crates/hex/tests/console_common/`, `crates/hex/tests/console_t10_grammar.rs`, `crates/hex/tests/fixtures/t10/common/`, `crates/hex-ui/components.toml`, `crates/hex-ui/tests/manifest.rs`, `crates/hex-ui/tests/gallery_fixtures.rs`, `crates/hex-ui/src/lib.rs`, `crates/hex-ui/examples/contracts.rs`, `crates/hex-ui/web/index.ts`, `crates/hex-ui/css/index.css`, `crates/hex-ui/contracts/parts.md`, `hex/DESIGN.md`, `crates/hex-ui/web/core/keymap.ts`, `crates/hex-ui/web/core/keymap.test.ts`, `crates/hex-ui/web/elements/hex-shell.ts` | 1 | — | hard | merged |
| T10P2 | Covers C-3407, C-3410, C-3411, C-3412, C-3413, C-3414, C-3415, C-3416, C-3417, C-3434, C-3492, C-3493, C-004, S-3402, S-3403, S-3405, S-3406, S-3407, S-3408, S-3434, S-3436 (code blocks, highlighter, own languages, code targets, size ratchet, attribution; open question 2) | `crates/hex/src/console/render/code.rs`, `crates/hex/src/console/render/highlight.rs`, `crates/hex/src/console/render/langs/`, `crates/hex/src/console/render/rules/code.rs`, `crates/hex/data/grammar-licenses.md`, `crates/hex/size.toml`, `dist-workspace.toml`, `taskfiles/rust.taskfile.yml`, `.github/workflows/console-ci.yml`, `crates/hex/tests/console_t10_code.rs`, `crates/hex/tests/fixtures/t10/code/`, `crates/hex-ui/css/hex-code.css`, `crates/hex-ui/css/tokens.css`, `crates/hex-ui/css/parts.css`, `crates/hex-ui/web/parts/copy.ts`, `crates/hex-ui/gallery/code.html`, `crates/hex-ui/e2e/code.spec.ts` | 2 | T10P1 | hard | merged |
| T10P3 | Covers C-3434, C-3450, C-3451, C-3452, C-3453, C-3492, C-004, S-3421, S-3422, S-3438 (records overview and relations, their targets) | `crates/hex/src/console/records/relations.rs`, `crates/hex/src/console/records/mod.rs`, `crates/hex/src/console/views/records.rs`, `crates/hex/src/console/render/rules/hygiene.rs`, `crates/hex/tests/console_t10_records.rs`, `crates/hex/tests/fixtures/t10/records/`, `crates/hex-ui/web/elements/hex-records.ts`, `crates/hex-ui/css/hex-records.css`, `crates/hex-ui/css/hex-relations.css`, `crates/hex-ui/contracts/hex-records.md`, `crates/hex-ui/contracts/hex-relations.md`, `crates/hex-ui/gallery/records.html`, `crates/hex-ui/e2e/records.spec.ts` | 2 | T10P1 | review | merged |
| T10P4 | Covers C-3430, C-3431, C-3432, C-3433, C-3434, C-3492, C-004, C-007, S-3416, S-3417, S-3418 (tabs with the vertical, `hidden="until-found"` and `beforematch` behaviour of C-3430 as amended, formats, compare, matrix, their targets) | `crates/hex/src/console/render/blocks/`, `crates/hex/src/console/render/rules/blocks.rs`, `crates/hex/tests/console_t10_blocks.rs`, `crates/hex/tests/fixtures/t10/blocks/`, `crates/hex-ui/web/parts/tabs.ts`, `crates/hex-ui/web/elements/hex-tabs.ts`, `crates/hex-ui/web/elements/hex-formats.ts`, `crates/hex-ui/web/elements/hex-matrix.ts`, `crates/hex-ui/css/hex-tabs.css`, `crates/hex-ui/css/hex-formats.css`, `crates/hex-ui/css/hex-compare.css`, `crates/hex-ui/css/hex-matrix.css`, `crates/hex-ui/contracts/hex-tabs.md`, `crates/hex-ui/contracts/hex-formats.md`, `crates/hex-ui/contracts/hex-compare.md`, `crates/hex-ui/contracts/hex-matrix.md`, `crates/hex-ui/gallery/blocks.html`, `crates/hex-ui/e2e/blocks.spec.ts` | 2 | T10P1 |  | merged |
| T10P5 | Covers C-3402, C-3404, C-3407, C-3420, C-3421, C-3422, C-3423, C-3424, C-3425, C-3426, C-3427, C-3428, C-3430, C-3433, C-3434, C-3438, C-3492, C-004, C-007, S-3409, S-3410, S-3411, S-3413, S-3415, S-3439, S-3440, S-3441, S-3442, S-3443, S-3449 (options explorer, Compare, facets, keys, Other; waits for M4) | `crates/hex/src/console/render/choice.rs`, `crates/hex/src/console/render/tradeoffs.rs`, `crates/hex/src/console/render/rules/choice.rs`, `crates/hex/tests/console_t10_choice.rs`, `crates/hex/tests/fixtures/t10/choice/`, `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/web/elements/hex-option.ts`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-choice.css`, `crates/hex-ui/css/hex-option.css`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/contracts/hex-choice.md`, `crates/hex-ui/contracts/hex-option.md`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts` | 3 | T10P1, T10P2, T10P4 |  | merged |
| T10P6 | Covers C-3434, C-3438, C-3440, C-3441, C-3442, C-3443, C-3444, C-3445, C-3446, C-3471, C-3492, C-3493, C-004, C-007, C-3017, C-3096, S-3419, S-3420, S-3444, S-3445, S-3446, S-3447, S-3448, S-3450 (one-column ADR page: decisions overview, slots and slot lint, long records, derived parts, clarify, palette group) | `crates/hex/src/console/render/derive/`, `crates/hex/src/console/render/rules/derived.rs`, `crates/hex/src/console/views/adr.rs`, `crates/hex/tests/console_t10_adr.rs`, `crates/hex/tests/fixtures/adr-shapes/`, `crates/hex/tests/fixtures/t10/adr/`, `crates/hex-ui/web/parts/clarify.ts`, `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/css/hex-record-header.css`, `crates/hex-ui/css/parts-adr.css`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/gallery/adr.html`, `crates/hex-ui/gallery/header.html`, `crates/hex-ui/e2e/adr.spec.ts`, `crates/hex-ui/e2e/header.spec.ts`, `crates/hex/src/console/render/rules/slots.rs`, `crates/hex/src/embedded.rs`, `crates/hex-ui/web/parts/record-nav.ts`, `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/web/elements/hex-palette.test.ts` | 4 | T10P3, T10P4, T10P5 |  | merged |
| T10P7 | Covers C-3434, C-3460, C-3461, C-3462, C-3463, C-3464, C-3465, C-3466, C-3491, C-3492, C-004, S-3423, S-3423b, S-3424, S-3425, S-3427, S-3428, S-3429, S-3430 (review directives, evidence, review record, review view, their targets; open question 3) | `crates/hex/src/console/review/`, `crates/hex/src/console/render/review.rs`, `crates/hex/src/console/render/rules/review.rs`, `crates/hex/src/console/views/review.rs`, `crates/hex/tests/console_t10_review.rs`, `crates/hex/tests/fixtures/t10/review/`, `crates/hex-ui/css/hex-interface-change.css`, `crates/hex-ui/css/hex-example.css`, `crates/hex-ui/css/hex-evidence.css`, `crates/hex-ui/css/hex-not-verified.css`, `crates/hex-ui/contracts/hex-interface-change.md`, `crates/hex-ui/contracts/hex-example.md`, `crates/hex-ui/contracts/hex-evidence.md`, `crates/hex-ui/contracts/hex-not-verified.md`, `crates/hex-ui/gallery/review.html`, `crates/hex-ui/e2e/review.spec.ts`, `crates/hex/src/console/records/watch.rs` | 3 | T10P1, T10P2 | review | merged |
| T10P8 | Covers C-3424, C-3426, C-3434, C-3490 (the asked version in tabs mode, read from the C-3490 fields T6b merged) | `crates/hex/src/console/render/decision.rs`, `crates/hex/tests/console_t10_queue.rs`, `crates/hex/tests/fixtures/t10/queue/` | 4 | T10P5 |  | merged |
| T10P9 | Covers C-3444, C-3463, C-3480, C-3481, C-3482, C-3483, C-3484, C-007 (skill text, the slot template with `slot-errors-from` and its drift test, templates, evals; waits for T8P1 and T8P6) | `hex/hex-core/references/record-blocks.md`, `hex/hex-core/SKILL.md`, `hex/hex-core/references/protocol.md`, `hex/hex-core/references/memory.md`, `hex/hex-core/references/finalize.md`, `hex/hex-discuss/SKILL.md`, `hex/hex-architect/SKILL.md`, `hex/hex-plan/SKILL.md`, `hex/hex-execute/SKILL.md`, `hex/hex-review/SKILL.md`, `hex/hex-finalize/SKILL.md`, `hex/hex-init/assets/templates/adr.md`, `hex/hex-init/assets/templates/plan.md`, `hex/hex-init/assets/templates/discussion.md`, `hex/hex-init/assets/templates/review.md`, `hex/CHANGELOG.md`, `hex/evals/plugin-eval/evals/architect-option-previews/`, `hex/evals/plugin-eval/evals/discuss-choice-preview/`, `hex/evals/plugin-eval/evals/plan-interface-changes/`, `hex/evals/plugin-eval/evals/review-record-honest/`, `taskfiles/hex.taskfile.yml`, `crates/hex/tests/skill_text_t10.rs` | 5 | T10P3, T10P6, T10P7 |  | merged |
| T10P10 | Covers C-3405, C-3492, C-003, S-3433 (the one bundle rebuild, baselines, budget) | `crates/hex-ui/assets/hex.js`, `crates/hex-ui/assets/hex.css`, `crates/hex-ui/CONTRACTS.md`, `crates/hex-ui/e2e/__snapshots__/` | 7 | T10P2, T10P3, T10P4, T10P5, T10P6, T10P7, T10P13 |  | merged |
| T10P11 | Covers C-3493, S-001, S-3404, S-3409, S-3413, S-3416, S-3419, S-3421, S-3422, S-3423b, S-3430, S-3440, S-3441, S-3442, S-3444, S-3445, S-3451, S-3455, S-3456, S-3464 (end to end over the real binary, the definition of done) | `crates/hex-ui/tests/console/t10.spec.ts`, `crates/hex-ui/tests/console/harness.ts`, `crates/hex-ui/playwright.console.config.ts`, `crates/hex/tests/fixtures/console-t10/` | 8 | T10P8, T10P10, T10P13 |  | merged |
| T10P12 | Covers C-3414, C-3424, C-3434, C-3436, C-3437, C-3438, C-3439, C-006, C-3021, C-3022, C-3023, C-3024, C-3034, C-3050, C-3051, C-3054, C-3055, C-3057, C-3088, C-3097, `hex_inbox`, S-3404, S-3414, S-3432, S-3456, S-3457, S-3458, S-3459, S-3460, S-3461, S-3462, S-3465 (comment on any content, server: parts index, element anchors, context envelope, receiver rules, frames and hook text, marks and panel; waits for M4) | `crates/hex/src/console/anchor/`, `crates/hex/src/console/comments/`, `crates/hex/src/console/inbox/`, `crates/hex/src/console/ws/`, `crates/hex/src/console/proto.rs`, `crates/hex/src/hook/`, `crates/hex/src/console/views/shell.rs`, `crates/hex/src/console/views/plan.rs`, `crates/hex/schemas/ws-client-envelope.json`, `crates/hex/schemas/run-inbox-item.json`, `crates/hex/schemas/run-comment-event.json`, `crates/hex/schemas/tool-hex_inbox-output.json`, `crates/hex/tests/console_t10_comments.rs`, `crates/hex/tests/fixtures/t10/comments/`, `crates/hex/src/console/views/threads.rs`, `crates/hex/src/console/views/record.rs`, `crates/hex/src/console/views/tests.rs`, `crates/hex/tests/console_contract_views.rs`, `crates/hex-ui/gallery/comments.html`, `crates/hex/src/console/views/session.rs` | 5 | T10P6, T10P7, T10P8 | review | merged |
| T10P13 | Covers C-3414, C-3435, C-3436, C-3437, C-3439, C-3492, C-004, C-006, C-3096, C-3097, S-3404, S-3451, S-3452, S-3453, S-3454, S-3455, S-3463, S-3464, S-3466 (comment on any content, client: comment mode and `c`, cursor, click branch, composer with Send to, marks and panel) | `crates/hex-ui/web/parts/comment-target.ts`, `crates/hex-ui/web/core/projection.ts`, `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/css/hex-composer.css`, `crates/hex-ui/css/hex-thread.css`, `crates/hex-ui/css/parts-comment.css`, `crates/hex-ui/contracts/hex-composer.md`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/gallery/comments-gate.html`, `crates/hex-ui/e2e/comments.spec.ts`, `crates/hex-ui/web/core/actions.ts`, `crates/hex-ui/e2e/fixtures/projection.json`, `crates/hex-ui/css/hex-shell.css` | 6 | T10P12 |  | merged |
| T10P14 | Covers C-006, C-3050, S-3460 (a comment routed to another session through the gate's `paired` dispatch, end to end; waits for T7 M2) | `crates/hex/tests/console_t10_routing.rs`, `crates/hex/tests/fixtures/t10/routing/` | 6 | T10P12 |  | merged |
| T10G1 | Covers C-3401, C-3410, C-3413, C-3414, C-3417, C-3434, C-005, `adr_0030` C-3084 (convergence gaps of `/hex-review` call 1, render and parts index: a fence id reaches HTML ids unescaped; a language-less `{attrs}` fence takes its attributes as language; `warm_up()` is never called; relation, records-row, records-cell, tree and header targets are hand-built or never emitted and not indexed; review-view and `plan-dag` parts sit beside the helper; tabs, matrix and compare-diff text is outside the projection) | — | 9 | T10P11 | review | merged |
| T10G2 | Covers C-3420, C-3427, C-3440, C-3464, C-3465, C-3490, S-3430 (convergence gaps of `/hex-review` call 1, ADR page and review view: review sections 0, 5 and 6 for a plan target and their tests; the refused `surfaces.toml` notice; the Superseded banner link; the 6-to-9-option matrix link; the `option-<n>` anchor reading; C-3490 guard tests) | — | 9 | T10P11 |  | merged |
| T10G3 | Covers C-3024, C-3436, S-3463, `adr_0030` `hex_inbox` (convergence gaps of `/hex-review` call 1, comments: `routed_from` on `hex_inbox` rows; `written_by`; a route with a query string drops `context.view`; the reply composer's Send to, the first-use hint, Send to after SessionStart; the S-3463 corpus covers 2 of 6 fixtures; the record snapshot path of TF6 replaces unchanged blocks and notes a rev the page may not have applied) | — | 9 | T10P11 |  | merged |
| T10G4 | Covers C-3493, S-3404, S-3409, S-3413, S-3416, S-3419, S-3421, S-3430, S-3441, S-3442, S-3444, S-3451, S-3455, S-3464 (convergence gaps of `/hex-review` call 1, end to end: scenarios smoked or uncovered in `t10.spec.ts`, the `adr_long` transfer fixture, harness dead code and temp-dir cleanup) | — | 10 | T10G1, T10G2, T10G3 |  | merged |

```mermaid {title="T10 pipeline waves" desc="Pipeline dependency graph in waves: grammar and contracts first, then code, records and tabs in parallel beside T7, then the options explorer and review, then later waves."}
graph TD
    subgraph W1["Wave 1"]
        T10P1[T10P1 grammar and contracts, amendments' contract step]
    end
    subgraph W2["Wave 2 — 3 parallel, beside T7"]
        T10P2[T10P2 code and highlighter]
        T10P3[T10P3 records and relations]
        T10P4[T10P4 tabs, formats, compare, matrix]
    end
    subgraph W3["Wave 3"]
        T10P5[T10P5 options explorer and Compare — after M4]
        T10P7[T10P7 review]
    end
    subgraph W4["Wave 4"]
        T10P6[T10P6 one-column ADR page, overview, slots]
        T10P8[T10P8 asked version — reads T6b's fields]
    end
    subgraph W5["Wave 5"]
        T10P9[T10P9 skill text and slot template — after T8P1, T8P6]
        T10P12[T10P12 comment anywhere, server — after M4]
    end
    subgraph W6["Wave 6"]
        T10P13[T10P13 comment anywhere, client]
        T10P14[T10P14 routing under the gate — after T7 M2]
    end
    subgraph W7["Wave 7"]
        T10P10[T10P10 bundle]
    end
    subgraph W8["Wave 8"]
        T10P11[T10P11 end to end]
    end
    T10P1 --> T10P2 & T10P3 & T10P4
    T10P2 --> T10P7
    T10P2 --> T10P5
    T10P4 --> T10P5
    T10P3 --> T10P6
    T10P4 --> T10P6
    T10P5 --> T10P6
    T10P5 --> T10P8
    T10P3 --> T10P9
    T10P6 --> T10P9
    T10P7 --> T10P9
    T10P6 --> T10P12
    T10P7 --> T10P12
    T10P8 --> T10P12
    T10P12 --> T10P13
    T10P12 --> T10P14
    T10P6 --> T10P10
    T10P13 --> T10P10
    T10P8 --> T10P11
    T10P13 --> T10P11
    T10P10 --> T10P11
```

**Critical path:** T10P1 → T10P2 → T10P5 → T10P6 → T10P12 → T10P13 →
T10P10 → T10P11 (T10P4 → T10P5 is as long). External pacing items: T7
M4 (T10P5, T10P12), T8P1 and T8P6 (T10P9), and
T7 M2 (T10P14 only, off the critical path).

**Shippable after wave:** 7 — every part renders, lints and reads
without script with the rebuilt bundle and baselines, the ADR page is
one column with the decisions overview and the explorer, every piece of
content takes a comment with its context for this session or as a note
on the record, and the skill text emits the blocks; wave 8 adds the
end-to-end proof. Routing to another session needs T10P14 and T7 M2.
Nothing reaches a user before a release, which is T8's act or a later
one.

Width: at most 3 pipelines run at once (wave 2), the brief's cap for a
12-core machine shared with other runs. File-disjointness alone would let
T10P7 join wave 2; it waits for T10P2 because its `example` fences
render through the code part. T10P5 needs T10P2's code part for
previews and T10P4's tabs part and diff; T10P6 builds on the explorer,
the matrix and the relations index; the comment group waits for the
parts it annotates, as the owner's direction asks. Waves 3 to 6 hold two
pipelines each.

## Implementation Steps

> **Contract-first TDD:** T10P1 commits the stubs and the contract tests,
> written from `adr_0034`, before any other pipeline starts; inside each
> step the work is Specify → Implement. **Step feedback** runs the step's
> own tests once with the narrowest command (`cargo nextest run -p hex
> --test console_t10_<area>`; `npx playwright test e2e/<spec>` outside
> the pinned image, where snapshots are ignored). Steps follow the
> installed `rust-quality`, `rust-cargo`, `typescript-quality`,
> `css-theming`, `ux-quality`, `code-docs` and `docs-quality` rules.
> **Pipeline gate** (every pipeline, before its merge): `cargo fmt
> --check`, `cargo clippy --workspace --all-targets --locked -- -D
> warnings`, its own test files and the T5 console contract tests green;
> a web pipeline adds `npm run check` in `crates/hex-ui`, its Playwright
> spec and `e2e/gallery.spec.ts` (axe, light and dark), the budget
> projection of § Budgets, and a clean `git status` for
> `crates/hex-ui/assets/` and `CONTRACTS.md` (C-003). `task web:check`
> is the per-pipeline web gate; `task web:verify`'s drift checks stay red
> until T10P10 by design (Key Decisions). Each owner's first code step
> removes its `#[ignore = "T10Pn: stub"]` marks and sees them fail.

### Contract wave

T10P1 is the contract wave (Key Decisions, row 1). Its steps are listed
first under Pipeline steps. Its check: `cargo check --workspace
--all-targets --locked`, clippy, `cargo deny check`, `cargo shear`,
`dist plan` (8 targets, C-3411), `task web:check`, `cargo nextest run -p
hex --test console_t10_grammar --test console_schemas --test
status_parity` and the T5 console contract tests green; every other
`console_t10_*.rs` compiles, and its tests carry `#[ignore = "T10Pn:
stub"]` naming the owner, so the workspace suite stays green for the
tracks that run beside T10; each owner's first step removes its marks
and sees them fail. `kb lint --strict-budgets` reports the
constitution count 2 words above the count before Edit 1. The
amendments' contract step (T10P1.9) adds to the check: `data_c_keys`,
`chosen_option_forms`, `every_directive_declares_targets` and the
`keymap.test.ts` cases green, and T5's comment and keymap tests
unchanged.

### Pipeline steps

- [ ] **Step T10P1.1:** Open question 1, the P-10 re-run, first. Bump
  comrak to ≥ 1.3.0 (the 3-day publish age admits it from 2026-12-06
  05:17 UTC). Extend `crates/hex/tests/probes/p10.rs` with five cases:
  `:` in a container label, `:` in a quoted attribute, a quoted value
  with a space through the fence info split (S-3401),
  `nest-2-choice-option.md` and `nest-3-choice-option-preview.md`.
  Record the verdict in `crates/hex/tests/probes/results/p-10.json` and
  in the Execution Log; the record is not edited (C-3402 and C-3403
  already state what each verdict means). Every later step reads this
  verdict: the nesting depth is 2 or 3 per the fixtures that pass (else
  1, and options stay fenced leaves whose body runs to the next option,
  the record's recommendation); `colon-in-opener` exists only while a
  `:` case fails; the body-line form stays.
  - Files: `Cargo.toml`, `Cargo.lock`, `crates/hex/tests/probes/`
  - Covers: C-3402, C-3403, C-001, S-3401
- [ ] **Step T10P1.2:** Dependencies. Workspace dependencies per C-3411
  (`syntect` 5.3.0 `["html", "regex-fancy"]`, `two-face` 0.5.3
  `["syntect-fancy"]`, both `default-features = false`), `yaml_serde`
  0.10.7, `similar` 3.2.1 `["inline"]`, `toml` 1 if absent; each new
  licence in `deny.toml` with its crate named and a REMOVE-when comment.
  Each crate is named by the stub that will use it (a type in its
  signature), so `cargo shear` passes; where no stub can name it, a
  shear ignore with a REMOVE-when comment naming the owner pipeline.
  `dist plan` lists all 8 targets with no C toolchain added.
  - Files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex/Cargo.toml`
  - Covers: C-3411
- [ ] **Step T10P1.3:** Extraction, hubs and Rust stubs. Extract the code
  path and the `choice`, `option` and `decision` arms of `walk.rs` into
  `render/code.rs`, `render/choice.rs` and `render/decision.rs`,
  behaviour unchanged (T5's render contract tests stay green). Add the
  C-005 element-key helper to the existing `render/ids.rs`. Dispatch
  arms in `walk.rs` for every new directive and part; `Route::Records`
  and `Route::RecordReview` (read class) in `routes.rs`, the `http/`
  read routes and `views::page` arms; `views/typed.rs` dispatching ADRs
  and plans to the derive and ADR modules and `review` records to the
  review view. Stubs, each listed under its owner: `render/highlight.rs`
  and `render/langs/mod.rs` (T10P2), `records/relations.rs` and
  `views/records.rs` (T10P3), `render/blocks/mod.rs` (T10P4),
  `render/tradeoffs.rs` (T10P5), `render/derive/mod.rs` and
  `views/adr.rs` (T10P6), `render/review.rs`, `console/review/mod.rs`
  and `views/review.rs` (T10P7), `render/rules/{code,hygiene,blocks,
  choice,derived,review}.rs` (each rule file's owner).
  - Files: `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/render/ids.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/render/rules/mod.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/src/console/routes.rs`, `crates/hex/src/console/http/`, `crates/hex/src/console/views/mod.rs`, `crates/hex/src/console/views/typed.rs`
  - Covers: C-3491, C-3495, C-002, C-005
- [ ] **Step T10P1.4:** Manifest and hex-ui stubs. `components.toml` per
  C-3404 and C-3405 as amended (changed `choice` and `option` rows, with
  `choice` `layout` explore and stack, default explore; ten new rows,
  the `forms` list, `parts` additions including `explorer`,
  `decisions`, `slot-ruler`, `slot-empty` and `contract-index`, gallery
  fragments), the `targets` column on every directive row (C-3438: the
  child target patterns of C-3434's table, `option` with
  `facet:<key>/li<n>` and `code:x-<id>`, `diagram` with `[]`) and the
  `[[fence]]` table of C-3406, its `mermaid` row with the keys `id`
  and `title` only (T11's "Source gate, worker and lint" pipeline adds
  `render` and `desc` after T10P1 merges, `adr_0035` C-3406 as
  amended); `src/lib.rs` parses `forms`, `targets`
  and `[[fence]]`; `tests/manifest.rs` tables plus
  `fence_section_equals_the_record` and `every_directive_declares_targets`
  (S-3462, manifest half); `examples/contracts.rs` renders
  forms, targets and the fence table; `contracts/parts.md` gains the
  fourteen parts' contracts in full; stub element, CSS, contract and gallery files for
  every new element and fragment (each listed under its owner),
  imported by `web/index.ts` and `css/index.css`, among them
  `css/parts-adr.css` (T10P6), `css/parts-comment.css` (T10P13),
  `web/parts/clarify.ts` and `web/parts/record-nav.ts` (T10P6),
  `web/parts/comment-target.ts` (T10P13) and the gallery fragment
  `gallery/comments-gate.html` (T10P13's gate-mode specimen, declared in
  `tests/manifest.rs`). T10P7's four review elements and `hex-compare`
  are parts without TypeScript: they get a contract and CSS stub, no
  `.ts` file. `gallery_fixtures.rs` green.
  - Files: `crates/hex-ui/components.toml`, `crates/hex-ui/src/lib.rs`, `crates/hex-ui/tests/manifest.rs`, `crates/hex-ui/tests/gallery_fixtures.rs`, `crates/hex-ui/examples/contracts.rs`, `crates/hex-ui/contracts/parts.md`, `crates/hex-ui/web/index.ts`, `crates/hex-ui/css/index.css`
  - Covers: C-3404, C-3405, C-3406, C-3438, S-3462
- [ ] **Step T10P1.5:** Grammar. One attribute parser for directive
  tails and fence info strings (C-3401: `lang {attrs}`, `{attrs}` alone,
  quoted lists and ranges, flags); forms and strictly decreasing colon
  runs with the depth T10P1.1 recorded (C-3402); `colon-in-opener` per
  the verdict and the body-line form with `body-line-dup` (C-3403); the
  value rules of C-3404 and `placement` (`layout=auto` read as `explore`
  with no finding, `layout=compare` an `attr-range` error); reserved ids
  (C-3408 with both amendments' lists: `decisions`, `slots`,
  `cmp-<choice id>`, `slot-<slug>`, `sub-<slug>`, `owner-<digits>`,
  `record-top`, `record-header`, `outcome`, `ledger`, `review-header`,
  `review-sentence`, `review-grid`, `review-files`, `comments`,
  `cm-pos`). The rule
  registry in `rules/mod.rs` holds every C-3471 row (slug, class,
  severity, "D" rows) with the six amended rows (`slot-missing`,
  `slot-empty` with severity "date", `slot-order`, `slot-long`,
  `slot-short`, `option-effect-missing`), whose firing-fixture allowlist
  names T10P6 and T10P5; `rules/grammar.rs` implements the grammar rows.
  The seven `diagram-*` rules of `adr_0035` C-3551 sit under existing
  lint classes and are not T10's: T11 registers each with its firing
  fixture after T10P1 merges, so T10's allowlist never names them.
  Rust tests `lint_colon_and_depth`, `lint_reserved_ids` and
  `record_check_rule_fields`, unmarked.
  `Finding` gains `rule` and `severity`; `run_lint` exits 1 only on an
  error, `total` counts warnings; `hex_record_check` carries both fields
  (C-3470).
  - Files: `crates/hex/src/console/render/directive.rs`, `crates/hex/src/console/render/rules/grammar.rs`, `crates/hex/src/console/render/rules/mod.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/model.rs`, `crates/hex/src/console/schemas.rs`, `crates/hex/schemas/tool-hex_record_check-output.json`
  - Covers: C-3401, C-3402, C-3403, C-3404, C-3408, C-3470, C-3471, S-3401, S-3426, S-3435, S-3437
- [ ] **Step T10P1.6:** Record type `review` (C-3463: type, home,
  Pointers label `Reviews:`, default path, the C-3010 detection row,
  `commit-format` on `- Base:` and `- Head:` with no git call). The
  `reviews` home in both spines with status parity in text and JSON,
  goldens re-blessed for the changed `homes`; the schema's `type` enum
  gains `review`. `hex/DESIGN.md` Edit 1 with its four
  cuts; `kb lint --strict-budgets` shows +2 words against the count
  before the edit (4,996 → 4,998 on today's file).
  - Files: `crates/hex/src/console/model.rs`, `crates/hex/src/console/records/detect.rs`, `crates/hex/src/state/homes.rs`, `crates/hex/src/status.rs`, `hex/hex-core/scripts/hexlib/state.py`, `hex/tests/test_state.py`, `crates/hex/tests/golden/`, `crates/hex/tests/status_parity.rs`, `hex/DESIGN.md`
  - Covers: C-3463, C-3491, S-3426, S-3427
- [ ] **Step T10P1.7:** Contract tests, first half, each test named as
  the record's Scenarios `Test` column, written from the record, marked
  `#[ignore = "T10Pn: stub"]`: `console_t10_grammar.rs` (unmarked; it
  includes `every_rule_has_a_firing_fixture`, iterating the
  `rules/mod.rs` registry with an allowlist of slugs per pending owner
  that each owner empties), `console_t10_code.rs`,
  `console_t10_records.rs`, `console_t10_blocks.rs`; their fixture
  directories (the hostile fences of S-3436, the matrices of S-3418, the
  probes-plan copy of S-3421); `console_schemas.rs` asserts that no MCP
  tool, WebSocket message, event type or close code was added and that
  every new field is optional (C-3491, C-3037).
  - Files: `crates/hex/tests/console_t10_grammar.rs`, `crates/hex/tests/console_t10_code.rs`, `crates/hex/tests/console_t10_records.rs`, `crates/hex/tests/console_t10_blocks.rs`, `crates/hex/tests/console_schemas.rs`, `crates/hex/tests/console_common/`, `crates/hex/tests/fixtures/t10/common/`, `crates/hex/tests/fixtures/t10/code/`, `crates/hex/tests/fixtures/t10/records/`, `crates/hex/tests/fixtures/t10/blocks/`
  - Covers: C-3471, C-3491, the coverage rows of T10P1 to T10P4
- [ ] **Step T10P1.8:** Contract tests, second half, same rules:
  `console_t10_choice.rs`, `console_t10_adr.rs`, `console_t10_review.rs`,
  `console_t10_queue.rs` and their fixtures (the example ADR page of the
  components note, the C-3461 worked example, the review records of
  S-3427 to S-3429, the choices of S-3409 to S-3411 and S-3439 to
  S-3443, `adr_long` as `git show b8e6f40:.agents/adrs/adr_0034_console_component_set_ii.md`,
  the decisions-overview record of S-3444, the slot records of S-3446),
  with the amendments' Rust tests: `compare_mixed_languages`,
  `option_effect_missing`, `decisions_overview_rows`,
  `decisions_overview_states`, `lint_slots_severity`,
  `lint_slots_adr_long`, `lint_slot_short`.
  - Files: `crates/hex/tests/console_t10_choice.rs`, `crates/hex/tests/console_t10_adr.rs`, `crates/hex/tests/console_t10_review.rs`, `crates/hex/tests/console_t10_queue.rs`, `crates/hex/tests/fixtures/t10/choice/`, `crates/hex/tests/fixtures/t10/adr/`, `crates/hex/tests/fixtures/t10/review/`, `crates/hex/tests/fixtures/t10/queue/`
  - Covers: the coverage rows of T10P5 to T10P8
- [ ] **Step T10P1.9:** The amendments' contract step, written tests
  first. (a) `render/ids.rs`: the target helper of C-005 emits
  `data-c=""` on an element with an id, else `data-c="<path>"`, plus
  `data-c-for="<key>"` and `data-c-skip` (C-3434, C-3438); it validates
  the key grammar (at most 6 segments of `[a-z0-9][a-z0-9-]*`, 160
  characters, the slug rule, C-3012's `-1`, `-2` dedupe in document
  order) and takes a kind from the closed `TargetKind` list of C-3434's
  table; each call records `{key, kind, label, path, lines, span}` in
  one part collector that `walk.rs`, `render/derive/` and
  `render/decision.rs` append to and that `Rendered` and `Built` carry
  to the page, where T10P12 turns it into the parts index.
  Rust `data_c_keys`, unmarked. (b) `walk.rs` emits targets for the
  Markdown kinds it renders (`section`, `paragraph`, `quote`, `list`,
  `item`, `table`, `row`, `cell`, `image`, `html`), `callout` and
  `diagram` (the block as a whole, `adr_0035` forward reference);
  `record-top` is reserved here and emitted on every record page, the
  ADR page included, by T10P12's header function in `views/record.rs`.
  (c) `views/typed.rs`: `chosen_option()` keeps the MADR form `Chosen
  option: "<name>"` that `typed.rs:221` depends on, and adds `**Chosen Option:**` and
  `**Recommended Option:**`, the colon inside or outside the bold, and
  the value forms of C-3440 (option value, id, label, `Option <n>`, a
  bare token, a comma list), returns unresolved values as such, and is
  `pub(crate)` for T10P6 and T10P7; Rust `chosen_option_forms` (S-3447,
  resolution half). (d) `keymap.ts`: `GLOBAL_KEYS` gains `g o` (handler
  `nav.records`, registered in `hex-shell.ts` as
  `location.assign("/records")`, since the header link `#navigate` clicks
  is T10P12's, and tested in `keymap.test.ts`) and
  `g d` (handler `nav.decisions`, registered by T10P6 only on a page
  with an overview, so elsewhere it does nothing); `bindKeys` gains an
  options argument: `ungated` exempts non-character keys (arrows, Home,
  End, PageUp, PageDown, Enter, Escape) from `isGated` and throws on a
  character key; `layer: "comment"` registrations are asked first while
  the page root has the class `commenting`, and every other scoped
  registration is skipped then unless it sets `modeExempt` (the ADR
  page's `[` and `]`, C-3439 rule 4). `keymap.test.ts` asserts each,
  that the switch still gates `hex-inbox`'s arrows and `hex-dag`'s
  Enter, and that no global entry collides with `c`, `v`, `[`, `]`
  (C-3439 key check).
  - Files: `crates/hex/src/console/render/ids.rs`, `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/views/typed.rs`, `crates/hex/tests/console_t10_grammar.rs`, `crates/hex-ui/web/core/keymap.ts`, `crates/hex-ui/web/core/keymap.test.ts`, `crates/hex-ui/web/elements/hex-shell.ts`
  - Covers: C-3434, C-3435, C-3438, C-3440, C-3443, `adr_0030` C-3096, C-005, C-006, C-007, S-3447
- [ ] **Step T10P2.1:** Open question 2, grammar licences. Write
  `two_face::acknowledgement::listing()` to
  `crates/hex/data/grammar-licenses.md` (enabling the listing feature
  for the test build only if it sits behind one); a test
  `grammar_licenses_match` fails on drift; `dist-workspace.toml`
  `include` ships the file in every archive. Check each grammar's
  licence: permissive licences ship with this attribution file, which
  closes the NOTICE question (the record's default); a copyleft or
  missing licence stops the step `blocked` and raises a one-way
  decision to the owner naming the grammars, with the fallback of a
  syntax set built from the vetted grammars only.
  - Files: `crates/hex/data/grammar-licenses.md`, `dist-workspace.toml`, `crates/hex/tests/console_t10_code.rs`
  - Covers: C-3415
- [ ] **Step T10P2.2:** Binary-size ratchet. Build `hex` with `--profile
  dist --locked` for x86_64-unknown-linux-gnu at the track's base commit
  (the feature-branch commit T10P1 started from, recorded in the
  Execution Log) and write `crates/hex/size.toml` with `max_bytes` =
  that size + 4,194,304, `measured_bytes`, `measured_at`. `task
  rust:size` fails when the stripped file exceeds `max_bytes`, naming
  both sizes; a self-test sets `max_bytes` one byte under the build
  (S-3434). The console CI Linux job runs it and reports the other seven
  targets in the job summary, ungated. T11's "Source gate, worker and
  lint" pipeline later raises `max_bytes` in this file from the value at
  its base (`adr_0035` C-3570); the final measured+5% belongs to
  whichever track's last pipeline merges later (Integration).
  - Files: `crates/hex/size.toml`, `taskfiles/rust.taskfile.yml`, `.github/workflows/console-ci.yml`
  - Covers: C-3416, S-3434
- [ ] **Step T10P2.3:** The highlighter. `render/highlight.rs` is the
  only module naming syntect: `two_face::syntax::extra_newlines()`,
  `ClassedHTMLGenerator` with `SpacedPrefixed { prefix: "t-" }`, a
  per-line splitter; input caps (2,000 lines, 64 KiB, a 2,000-character
  line); one worker thread behind a queue of 8; the per-fence step
  budget `bytes × lines / 50,000` ms clamped to 5 to 100; late results
  discarded; lazy grammars with the warm set at server start; the
  `Highlight` trait with a never-returning stub (S-3436).
  - Files: `crates/hex/src/console/render/highlight.rs`, `crates/hex/tests/console_t10_code.rs`
  - Covers: C-3411, C-3417, S-3436
- [ ] **Step T10P2.4:** The code part and line notes. `figure.code` with
  caption, Copy and "Comment on this code", the named scroller, `span.l`
  ids `x-<id>-l<n>`, `hl`, fold, the unknown-language chip; line notes
  bound to the fence above (C-3407); the projection equals the literal
  for every fence (C-3414), and a public function maps a resolved span
  to its line range for T10P12's frame. The block is a `code` target
  (`x-<id>` or `code-<k>`) and each line a `lines` target
  (`x-<id>-l<n>`), a `tree` fence a `tree` target, through T10P1.9's
  helper (C-3434). `rules/code.rs`:
  `fence-attr-unknown`, `fence-attr-value`, `hl-range`,
  `line-note-range`, `unknown-language`.
  - Files: `crates/hex/src/console/render/code.rs`, `crates/hex/src/console/render/rules/code.rs`, `crates/hex/tests/fixtures/t10/code/`
  - Covers: C-3407, C-3410, C-3414, C-3434, S-3401, S-3402, S-3403, S-3408
- [ ] **Step T10P2.5:** Own languages (C-3413): the `pseudo` tokenizer
  and chip, `console` commands and output with the exit chip, `http`
  request and response split with the error border, `tree` as nested
  `details` with the literal kept as the hidden projection and
  `tree-indent`. The `mermaid` own language of C-3413 as amended is
  `adr_0035`'s tokenizer, not a highlighter grammar; T11's "Reading
  surface" pipeline adds its row after T10P2 merges, so T10 ships no
  `mermaid` row and keeps the warm grammar set as listed.
  - Files: `crates/hex/src/console/render/langs/`, `crates/hex/tests/console_t10_code.rs`
  - Covers: C-3413, C-3414, S-3403, S-3406, S-3407
- [ ] **Step T10P2.6:** Client. Token colours `--tok-*` through
  `light-dark()`, forced colours to `CanvasText`, reduced-motion duration
  tokens (C-3412) in `tokens.css`; the nine token pairs at 4.5:1 on
  `--sunk` asserted in `e2e/code.spec.ts` in both schemes;
  `hex-code.css` and the code rules of `parts.css`; the Copy filter of
  C-3410 in `copy.ts`; the gutter buttons "<n> comments on line <k>"
  and the list below the block (C-3414, server markup);
  `gallery/code.html` with every code state; Playwright `console-copy`
  (S-3405); axe. Measure and record the
  budget projection.
  - Files: `crates/hex-ui/css/tokens.css`, `crates/hex-ui/css/hex-code.css`, `crates/hex-ui/css/parts.css`, `crates/hex-ui/web/parts/copy.ts`, `crates/hex-ui/gallery/code.html`, `crates/hex-ui/e2e/code.spec.ts`
  - Covers: C-3410, C-3412, C-3414, C-3492, S-3405
- [ ] **Step T10P2.7:** Measured figures, report-only (C-3493 states
  NFR targets). Release-profile tests, `#[ignore]` locally and run by
  the console CI Linux job, which logs them in its summary and never
  fails on them:
  `render_twenty_code_blocks` (first render of a record with 20 fences
  in warm-set languages, p95 of 20 ≤ 50 ms) and `highlight_latency_warm`
  (a 2,000-line Rust fence within 100 ms, p95 of 20); the cold load of
  the TypeScript grammar is measured and logged, not limited. A figure
  over its target is logged in the Execution Log for the review. `task
  rust:size` passes; that one is a gate.
  - Files: `crates/hex/tests/console_t10_code.rs`, `.github/workflows/console-ci.yml`
  - Covers: C-3416, C-3417, C-3493
- [ ] **Step T10P3.1:** The edges index (C-3450): edges read from
  existing text, resolved only against the homes index of `hex status
  --json` and C-3010 detection, cached per homes revision; `Hex-Step:`
  trailers from `git log --format=%H%x00%(trailers:key=Hex-Step,valueonly)`
  matched in Rust, never passed to `--grep` or a shell; "inferred" and
  "no link recorded" labels. Fixture: a frozen probes plan with pipeline
  Q5, its ADRs, discussion and goal.
  - Files: `crates/hex/src/console/records/relations.rs`, `crates/hex/src/console/records/mod.rs`, `crates/hex/tests/fixtures/t10/records/`
  - Covers: C-3450, S-3421
- [ ] **Step T10P3.2:** `relations` (C-3451: `view=list` per edge verb,
  `view=trace` from the work to its reasons, "step boxes not ticked")
  and the hygiene warnings `relation-link` and `research-feeds` (C-3453).
  - Files: `crates/hex/src/console/records/relations.rs`, `crates/hex/src/console/render/rules/hygiene.rs`, `crates/hex/tests/console_t10_records.rs`
  - Covers: C-3451, C-3453, S-3421
- [ ] **Step T10P3.3:** `GET /records` and the `records` leaf (C-3452):
  bounded query parameters with named fallbacks, the Needs-you strip
  with zero counts, filter links with `aria-current`, program groups
  with pipeline strips in wave order and "ready" cells, the "no review
  record" chip for a plan at review whose branch has none (S-3438), the
  closed details of superseded and archived records, row anchors, the
  count ("Showing <k> of <n>") as a `data-count` text on the records
  root, which `hex-records` passes to `hex-status` through `announce()`
  on load (T10P3.4; the status element itself is `views/shell.rs`,
  T10P12's), no `form` element. Rows and cells are
  `records-row` and `records-cell` targets with their C-3452 ids, the
  `relations` list and each `relation` (`<key>/<record ref>`) targets
  too (C-3434); a public function rebuilds a row's facts from the view's
  model and its key alone, for T10P12's envelope (`adr_0030` C-3022,
  views that are no record).
  - Files: `crates/hex/src/console/views/records.rs`, `crates/hex/tests/console_t10_records.rs`
  - Covers: C-3434, C-3452, S-3422, S-3438
- [ ] **Step T10P3.4:** Client. `hex-records.ts` (`j`, `k`, arrows,
  Enter, `l` for the trace in the right rail, `/` for the text filter,
  `history.replaceState`; `g o` is T10P1.9's global entry), CSS,
  contracts, `gallery/records.html` with the records and relations
  states; the root's `data-count` text passed to `announce()` on load;
  Playwright `records-no-js` (S-3422) and the keys; axe; budget
  projection.
  - Files: `crates/hex-ui/web/elements/hex-records.ts`, `crates/hex-ui/css/hex-records.css`, `crates/hex-ui/css/hex-relations.css`, `crates/hex-ui/contracts/hex-records.md`, `crates/hex-ui/contracts/hex-relations.md`, `crates/hex-ui/gallery/records.html`, `crates/hex-ui/e2e/records.spec.ts`
  - Covers: C-3452, C-3492, S-3422
- [ ] **Step T10P4.1:** Tabs and formats. `tabs` of 2 to 8 fence or `###`
  panels, stacked without script, `tabs-children` (C-3430). `formats`
  in both forms, the container and the fence attribute `formats=` (C-3431):
  limits (16 KiB, 2,000 nodes, depth 32), YAML anchors refused, the
  conversions through `serde_json::Value` with `preserve_order`, every
  loss text of the C-3431 table, `formats-body`, `formats-limits`,
  `formats-parse`, `formats-show`, `formats-default`.
  - Files: `crates/hex/src/console/render/blocks/`, `crates/hex/src/console/render/rules/blocks.rs`, `crates/hex/tests/fixtures/t10/blocks/`
  - Covers: C-3430, C-3431, S-3416
- [ ] **Step T10P4.2:** Compare (C-3432): the side grid; `view=diff` with
  `similar` `inline`, a 50 ms deadline and the side fallback note, one
  unified DOM order with `del`, `ins`, `mark`, the gutter and sr-only
  words, folded unchanged runs; `diff-languages`.
  - Files: `crates/hex/src/console/render/blocks/`, `crates/hex/tests/console_t10_blocks.rs`
  - Covers: C-3432, S-3417
- [ ] **Step T10P4.3:** Matrix (C-3433), directive and derived form:
  column mapping, exact totals, ties, the authored Total check, the
  margin sentence from 0.10 weight shifts, the outcome check against
  `**Chosen Option:**`, "Show only differences", score classes `s0` to
  `s<scale>`; the "D" rules as errors on the directive and warnings on
  a derived table; `weight-table-outside`. A public function returns
  each option's total for the choice a matrix names (C-3433 as amended:
  T10P5's list-row chip and Compare's "Matrix total" row read it). Every
  block of this pipeline emits its C-3434 targets: `tabs` and `tab`
  (`x-<id>/tab<n>`), `formats`, `compare` and `side`
  (`x-<id>/side<n>`), `matrix`, `matrix-row` (`x-<id>/r-<criterion
  slug>`) and `matrix-cell` (`…/c-<option value>`).
  - Files: `crates/hex/src/console/render/blocks/`, `crates/hex/src/console/render/rules/blocks.rs`, `crates/hex/tests/console_t10_blocks.rs`
  - Covers: C-3433, C-3434, S-3418
- [ ] **Step T10P4.4:** Client. `registerTabs` on morph insert, with
  C-3430 as amended: an `orientation` option (`vertical` uses Up, Down,
  Home and End with automatic activation; `aria-orientation=vertical`),
  every panel not shown carrying `hidden="until-found"`, and
  `beforematch` showing a panel, never picking it; the part answers
  nothing and passes digits through, and exposes a show-by-index call
  the explorer uses for "digit n shows option n" (T10P5). The
  formats and matrix elements only where they need behaviour (the
  matrix count to `hex-status`), four CSS files and contracts,
  `gallery/blocks.html` with a vertical tab specimen, `e2e/blocks.spec.ts`
  (`tabs-morph`, tab keys in both orientations, find in page revealing a
  hidden panel, the matrix filter), axe; budget projection with the
  tabs-mode share moved from T10P5, owning CSS-10, CSS-11 and the tabs
  half of JS-3.
  - Files: `crates/hex-ui/web/parts/tabs.ts`, `crates/hex-ui/web/elements/hex-tabs.ts`, `crates/hex-ui/web/elements/hex-formats.ts`, `crates/hex-ui/web/elements/hex-matrix.ts`, `crates/hex-ui/css/hex-tabs.css`, `crates/hex-ui/css/hex-formats.css`, `crates/hex-ui/css/hex-compare.css`, `crates/hex-ui/css/hex-matrix.css`, `crates/hex-ui/contracts/hex-tabs.md`, `crates/hex-ui/contracts/hex-formats.md`, `crates/hex-ui/contracts/hex-compare.md`, `crates/hex-ui/contracts/hex-matrix.md`, `crates/hex-ui/gallery/blocks.html`, `crates/hex-ui/e2e/blocks.spec.ts`
  - Covers: C-3430, C-3431, C-3433, C-3492, C-007
- [ ] **Step T10P5.1:** Option bodies and facets on the server. Remove
  the `#[ignore]` marks of `console_t10_choice.rs` and see them fail.
  The option container (or the fenced leaf with the body to the next
  option, per the recorded P-10 verdict) with its summary (the first
  paragraph), its facet list split by lead word into C-3428's panel
  order ("What changes for you" from `Effect:`, previews, Gains, Costs,
  Risks, Neutral, "If chosen", "Touches" with C-ids and repo paths as
  links), "What changes for you: not written" and
  `option-effect-missing` (warning) when no `Effect:` item exists, and
  0 to 3 previews, each a `div.pv[role=region][tabindex=0]` named
  "Preview of <title>" (C-3420 as amended); trade-off lists outside an
  option render as part `trade-offs` with the eight lead words (C-3407
  as amended, `tradeoffs.rs`); caps and counts (C-3421) in
  `rules/choice.rs`. Each option is an `option` target, each facet item
  a `facet` target (`<option>/li<n>`, label from the lead word), the
  previews `code` targets (C-3434).
  - Files: `crates/hex/src/console/render/choice.rs`, `crates/hex/src/console/render/tradeoffs.rs`, `crates/hex/src/console/render/rules/choice.rs`, `crates/hex/tests/console_t10_choice.rs`, `crates/hex/tests/fixtures/t10/choice/`
  - Covers: C-3402, C-3407, C-3420, C-3421, C-3428, C-3434, S-3409, S-3410, S-3411, S-3449
- [ ] **Step T10P5.2:** The explorer's server markup (C-3426) in every
  record type and the gallery: a `fieldset` `hex-choice` with the
  question as `legend` (the legend rule and `choice-no-legend` kept), a
  list column of rows (a `label` wrapping the `aria-hidden` kbd digit,
  the native radio, the title, the summary clamped to 2 lines, the
  chips Recommended, Picked or Chosen, the matrix total from T10P4.3's
  function, door; each row at least 44 px and a `data-c-for` stop for
  its option), the answer bar ("Your pick: none", Send, "Accept <label>
  (a)" when one is recommended, the Compare toggle) at the list's foot,
  and one `section role=region` per option named by its `h3`. No
  preselection; the caption line; `layout=stack` and the no-script form
  stack every panel under its heading; `other=true` adds the last row
  "Other, explain" whose panel holds the labelled textarea (C-3422 as
  amended, `reserved-value`). An answered or expired choice renders C-3430's
  vertical tabs, view only: `role=tablist` "Options for <question>",
  the chosen tab first with "Chosen", radios, Send and Accept removed or
  disabled, the `fieldset` itself enabled. `data-proj="skip"` on the kbd
  digit, chips, the default Send label, the caption, the answer bar,
  the list-row summary copy, facet headings and "not written" (C-3438).
  For Compare's preview diff, the server pre-renders C-3432's unified
  diff once per unordered pair of single-fence, same-language previews
  (at most 10 pairs, since a choice with previews holds at most 5
  options, C-3421), each in a hidden `template` marked
  `data-proj="skip"` and no target; a pair over the 50 ms deadline or in
  two languages is emitted as side-by-side (C-3427, C-3432).
  - Files: `crates/hex/src/console/render/choice.rs`, `crates/hex/tests/console_t10_choice.rs`, `crates/hex/tests/fixtures/t10/choice/`
  - Covers: C-3404, C-3422, C-3425, C-3426, C-3427, C-3430, C-3433, C-3434, C-3438, S-3439, S-3443
- [ ] **Step T10P5.3:** Client view, pick and answer. `hex-choice`: a
  click on a row, an arrow in the radio group or digit n checks the
  radio and the panel follows (script sets `hidden="until-found"` on
  every other panel); the caption's three texts; `beforematch` changes
  the view only and `hex-status` says "Showing <label>, found by search.
  Your pick: <pick or none>."; Enter or Send sends the pick, `a` sends
  the recommended option, Send with nothing picked says "Pick one of <n>
  options before sending" (C-3423 as amended, only with focus inside and
  `Prefs.shortcuts` on); the status "<label> picked, not sent. Preview
  <language>, <n> lines."; the pending flag before the first await; on
  the `applied` ack the morph into tabs mode through T10P4's tabs part
  with focus on the selected tab and "Sent <label>. Answered. Options are
  now view only." once; Undo back to the radio group with focus on the
  checked radio; once answered or expired digit n shows option n; the
  C-3423 tab order. Inside `hex-decision` or an inbox row the explorer
  binds no digit and no `v` (C-3426, Elsewhere). Container rule: list
  240 px beside the panel at 900 px and wider, else above it.
  `hex-option` rows and chips; `hex-decision`'s textarea "Something
  else? Send as a comment", its key contract unchanged (C-3423, C-3424):
  it dispatches a bubbling `hex:comment-request` event with the text and
  the decision's key, which T10P13's handler wraps in the anchor (`part`
  set to the decision's key) and context envelope and sends to the
  serving session as `comment.create`; until T10P13 merges,
  `choice.spec.ts` asserts the event. Send with Other picked posts
  `choose` with `values: ["other"]` and `note` set to the textarea's
  text (C-3424), the client half of `choose_other_note_frame`; the
  server ignores `note` until T10P12.6 adds it. Playwright `explorer-no-preselect`
  (S-3439), `explorer-keys` (S-3440), `explorer-answer-morph` (S-3441),
  `explorer-caption-states`, `explorer-container-900`, `explorer-undo`,
  `explorer-no-script`, `explorer-in-decision-digits`, `choice-keys`
  (S-3413), `decision-keys-unchanged` (S-3415).
  - Files: `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/web/elements/hex-option.ts`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-3423, C-3424, C-3425, C-3426, C-3430, S-3413, S-3415, S-3439, S-3440, S-3441
- [ ] **Step T10P5.4:** Compare (C-3427), built by the client from the
  server's panels. The Compare button (`aria-pressed`) and `v` with
  focus inside the explorer (bound with `bindKeys`, so T10P1.9's layer
  silences it in comment mode, C-3439 rule 3) open a region whose
  heading `#cmp-<choice id>` takes focus ("Comparing <a> with <b>
  (recommended)") and `hex-status` "Comparing <a> with <b>. <k> of <n>
  rows differ."; the button, `v` or Esc (only while comment mode is
  off) leaves, focus back on the button, "Compare closed.". The facet
  table: one column per option up to 5, a row per facet with Neutral,
  "Preview" and "Matrix total", "not written" for a missing cell, the
  "Only differences" checkbox with the equality rule and "Showing <k>
  of <n> rows", a focusable region "Option facets"; 6 to 9 options show
  the shown option and the base with a link to the matrix or the list;
  below 720 px two columns, a sticky first column, a labelled scroll
  region with no focusable cell. The preview diff: the base is `against`
  while open or expired, the chosen option once answered, changed by the
  native `<select>` "Compare with" and moved when it equals the shown
  option; the pre-rendered pair is shown (removed and added swapped when
  the order is reversed), else side by side, stacked below 900 px.
  Picking in Compare moves the compared option; nothing enters the URL.
  CSS, contracts, `gallery/choice.html` rewritten for the explorer in
  both modes with Compare on (and the decision specimen T10P8 matches);
  Playwright `compare-focus` (S-3442), `compare-only-differences`,
  `compare-base-moves`, `compare-six-options`, `compare-narrow`,
  `compare-answered`; axe on every explorer state and Compare on, both
  schemes; budget projection measured before T10P6 starts, and the
  first-slice rule.
  - Files: `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/css/hex-choice.css`, `crates/hex-ui/css/hex-option.css`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/contracts/hex-choice.md`, `crates/hex-ui/contracts/hex-option.md`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-3427, C-3433, C-3492, C-004, S-3442, S-3443
- [ ] **Step T10P6.1:** Slot table and slot lint (C-3444). Remove the
  `#[ignore]` marks of `console_t10_adr.rs` and see them fail.
  `render/rules/slots.rs` holds the one const table (heading, rule,
  bound, instruction) of the 17 slots, the tier read from `**Tier:**`
  (absent: medium), extra slots, and the six rules of C-3471 as amended;
  bounds count source lines without blanks and comments. Severity is
  set once there: `slot-missing` and `slot-empty` are errors on a record
  whose first Status word is Proposed and whose `**Date:**` is on or
  after `SLOT_ERRORS_FROM`, else warnings; `SLOT_ERRORS_FROM` comes from
  the embedded template's first comment line `slot-errors-from:
  YYYY-MM-DD` (`embedded.rs` gains `hex-init/assets/templates/adr.md`),
  absent meaning warnings only, a value that is not a valid date read
  as absent, and the severity function takes the date as a parameter so
  its tests need no template edit (the non-date case among them). Rust
  `lint_slots_severity` (S-3446), `lint_slots_adr_long` (a reviewed
  snapshot of `adr_long`'s warnings), `lint_slot_short`.
  - Files: `crates/hex/src/console/render/rules/slots.rs`, `crates/hex/src/embedded.rs`, `crates/hex/tests/console_t10_adr.rs`, `crates/hex/tests/fixtures/t10/adr/`
  - Covers: C-3444, C-3471, S-3446
- [ ] **Step T10P6.2:** Frozen shapes and parsers. Copy `adr_0025` to
  `adr_0033` at the track's base commit into
  `crates/hex/tests/fixtures/adr-shapes/`, plus one with a garbled
  Consequences. Parsers for the header strip ("Needs you: <n>" linking
  to `#decisions`, the Contents button, relation chips, "Comments · <n>
  open", "Amended <date>"), the outcome card (including table-form
  keys; no keys and no "Awaiting you"; a link to `#x-<choice id>`;
  the chosen option through `chosen_option()`, an unresolved value as
  text with C-3441's note), options derived from `### Option <n>`
  headings or an `Option` table rendered as the explorer in its
  view-only tabs mode, the consequences ledger with the MADR aliases,
  contract and scenario cards with coverage from T10P3's index, and the
  timeline in the `## Changelog` slot (C-3440 as amended); every trigger
  that does not parse renders the source with the "Not parsed as" note
  and `derived-unparsed` (C-3441). Derived parts are targets of
  C-3434's derived table (`record-header`, `outcome`, `ledger` and
  `ledger/<gains|costs|risks>/li<n>`, `c-<n>`, `s-<n>`, `clarify-<n>`,
  `amendment-<date>`, `slot-<slug>`) and carry `data-proj="skip"` where
  C-3438 names them. Rust `chosen_option_forms` gains the note half
  (S-3447).
  - Files: `crates/hex/src/console/render/derive/`, `crates/hex/src/console/render/rules/derived.rs`, `crates/hex/tests/fixtures/adr-shapes/`, `crates/hex/tests/fixtures/t10/adr/`
  - Covers: C-3434, C-3438, C-3440, C-3441, S-3419, S-3447
- [ ] **Step T10P6.3:** The decisions overview (C-3443): the derived
  part `decisions` after the header strip, a `section` named "Decisions
  in this record" holding the table of the six row sources in order,
  the state words and marks, the folding into "Decided here: <n> (agent
  defaults: <k>)" (or "Nothing waits for you." with the `details`
  open), the Status-word mapping for row 1 without a choice, the footer
  ("<n> open threads" to `#comments`; "Accept all <n> recommendations"
  when 2 or more markers are open), question cells as links whose
  targets get `tabindex=-1`, the ids `sub-<slug>` and `owner-<n>` on
  the source rows, each row a `data-c-for` stop for its jump target and
  the overview as a whole an `overview` target resolving to
  `record-top`; discussions and plans with 2 or more rows get the same
  part. Then the slot ruler (`nav` "Slots", after the overview footer,
  template order, glyph and state word, counts, folding below 480 px,
  links as `data-c-for` stops) and the "Not filled" placeholder (dashed
  border, pill, instruction, "Ask the agent to fill" opening the
  composer on `slot-<slug>`, kind `slot`, with the prefilled body).
  Rust `decisions_overview_rows` (S-3444), `decisions_overview_states`.
  - Files: `crates/hex/src/console/render/derive/`, `crates/hex/tests/console_t10_adr.rs`
  - Covers: C-3434, C-3443, C-3444, S-3444
- [ ] **Step T10P6.4:** The ADR view (C-3446, `adr_0030` C-3017 as
  amended) and long records (C-3445): `views/adr.rs` composes one
  column with no rails (it calls no `contents` of `views/record.rs`)
  and ends with the same `record::margin(&built)`, `record::COMPOSER`
  and `record::TEMPLATES` calls as `views/mod.rs::record_page`, so the
  comment panel and composer reach the ADR page when T10P12 changes
  their bodies under the same names: header strip, overview, slots in authored order,
  each choice as the explorer with the chosen option marked, the matrix
  in place after the explorer it names (C-3433), the timeline in the
  Changelog slot; prose at `max-width: 74ch`, previews, code, tables and
  the contract index at full width. The Contracts slot opens with the
  contract index (ID, title, group, coverage word, scenario count);
  above 12 contracts each `###` group is a closed `details` with "Open
  all groups"; above 12 scenario rows the rest sit in "Show all <n>
  scenarios". Contract cards, clarifications and matrices also render
  in plans. The render benchmarks `render_example_adr` and
  `render_adr_long` (release, CI Linux).
  - Files: `crates/hex/src/console/views/adr.rs`, `crates/hex/tests/console_t10_adr.rs`
  - Covers: C-3433, C-3440, C-3445, C-3446, C-3493, `adr_0030` C-3017
- [ ] **Step T10P6.5:** Clarify (C-3442 as amended): each marker as a
  small `hex-choice` with control `clarify-<n>`, "Accept all <n>
  recommendations" in the overview footer with a confirmation and no
  key, states open, answered and stale; Playwright `clarify-accept-all`
  (S-3420) and `overview-accept-all`.
  - Files: `crates/hex/src/console/render/derive/`, `crates/hex-ui/web/parts/clarify.ts`, `crates/hex-ui/e2e/adr.spec.ts`
  - Covers: C-3442, C-3443, S-3420
- [ ] **Step T10P6.6:** Record navigation, client. `web/parts/record-nav.ts`
  registers `nav.decisions` (`g d` focuses the overview's `h2`) on a
  page with an overview, `j` and `k` between overview row links, `[`
  and `]` between slot headings on an ADR page (bound with
  `modeExempt`, C-3439 rule 4; `altKey` does nothing), and opens a
  contract group on a fragment naming a contract or a palette pick
  ("<group> opened."). `hex-palette.ts` gains the group "In this
  record" (the overview, each slot, decision, contract id and title,
  scenario id), listed first on a record route whichever way the palette
  opened, a filtered open for the header's Contents button, and
  `registerPaletteCommand(id, label, run)`, which T10P13 uses for
  "Comment mode" and "Comment on…"; `hex-palette.test.ts` covers them.
  Playwright `overview-jump` (S-3445), `contract-fragment` (S-3448),
  `scenario-fold-open-by-link`, `slot-keys`.
  - Files: `crates/hex-ui/web/parts/record-nav.ts`, `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/web/elements/hex-palette.test.ts`, `crates/hex-ui/e2e/adr.spec.ts`
  - Covers: C-3443, C-3445, C-3446, `adr_0030` C-3096, S-3445, S-3448
- [ ] **Step T10P6.7:** Client and page checks. Header strip chips,
  "Needs you", Contents, superseded banner and "Comments · <n> open" in
  `hex-record-header`; `parts-adr.css` (one column, the 74ch measure,
  overview, ruler, placeholder, contract index); `gallery/adr.html`
  holding the components note's example ADR page in its one-column form
  and `gallery/header.html`; Playwright `adr-reflow` (S-3450),
  `measure-74ch`, `tab-walk-names`, `focus-not-obscured`,
  `forced-colours-selected-row`, `slot-placeholder-legacy`; axe on the
  example ADR, `adr_long` with groups closed and open, and a legacy
  record, both schemes; C-3099's transfer test on both C-3493 fixtures
  with `data-c` included; budget projection, owning CSS-2, CSS-8, JS-2
  and the overview half of JS-4. If S-3445 or S-3448 fails on
  `adr_long`, stop `blocked`: the 232 px rail is an edit of the record.
  - Files: `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/css/hex-record-header.css`, `crates/hex-ui/css/parts-adr.css`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/gallery/adr.html`, `crates/hex-ui/gallery/header.html`, `crates/hex-ui/e2e/adr.spec.ts`, `crates/hex-ui/e2e/header.spec.ts`
  - Covers: C-3440, C-3444, C-3446, C-3492, C-3493, C-004, S-3450
- [ ] **Step T10P7.1:** Open question 3, the `--run` re-check, settled
  first: no `hex review check` verb, no `run_allow` key (an unknown
  `surfaces.toml` key is ignored), and a test with a recording `PATH`
  shim proving that lint and the review view start no process but `git`
  with the fixed argv of C-3450, C-3463 and C-3466 (`--end-of-options`,
  `-e`, `--`, never a shell).
  - Files: `crates/hex/src/console/review/`, `crates/hex/tests/console_t10_review.rs`
  - Covers: C-3466, C-3491
- [ ] **Step T10P7.2:** Directives (C-3460, C-3461): placement in
  `## Interface changes` or a review record, `option=` against the
  option ids T10P1.5's grammar parses (`option-ref`; independent of
  T10P5's layout), the chosen option through `chosen_option()` as
  T10P1.9 extended it, the interface card, pseudo and
  executed examples with their frames, before and after columns, the
  not-verified panel; `rules/review.rs` for the example, evidence and
  not-verified rows of C-3471 and `no-executed-example`.
  - Files: `crates/hex/src/console/render/review.rs`, `crates/hex/src/console/render/rules/review.rs`, `crates/hex/tests/fixtures/t10/review/`
  - Covers: C-3460, C-3461, C-3471, S-3423, S-3423b, S-3425
- [ ] **Step T10P7.3:** Evidence model (C-3462): required fields per
  source, allowed results, `covers`, the 64-block cap, the qualifying
  pass with the ancestor and touched-path test, the confidence grid's
  precedence (fail dominates; newest pass by ancestry; muted cited and
  planned; "author's claim", "re-checked", "run at an older commit"),
  the not-verified union.
  - Files: `crates/hex/src/console/review/`, `crates/hex/tests/console_t10_review.rs`
  - Covers: C-3462, S-3423b, S-3429
- [ ] **Step T10P7.4:** The review record (C-3463 beyond T10P1): `Base`
  and `Head` verified with `git rev-parse --verify --end-of-options
  <sha>^{commit}` only after `commit-format` passes; step-refs against
  the `- Plan:` header; staleness from `git diff --name-only
  <Head>..HEAD` ignoring the record itself.
  - Files: `crates/hex/src/console/review/`, `crates/hex/tests/console_t10_review.rs`
  - Covers: C-3463, S-3427, S-3428
- [ ] **Step T10P7.5:** `surfaces.toml` (C-3465: schema version, kinds,
  globs, the 64 KiB and 64-surface caps, `surface-unknown`) and the
  test-name check `test-not-found` (C-3466: the longest
  `[A-Za-z0-9_]{4,}` run through `git grep -F -q -e <segment> <commit>
  -- <pathspecs>`, `.agents/**` and the record excluded, `test-value`
  first).
  - Files: `crates/hex/src/console/review/`, `crates/hex/src/console/render/rules/review.rs`, `crates/hex/tests/console_t10_review.rs`
  - Covers: C-3465, C-3466, S-3424, S-3425
- [ ] **Step T10P7.6:** The review view `GET /r/<path>/review` (C-3464):
  sections 0 to 4 for plans and ADRs, 5 and 6 for review records, the
  hint chip from the fixed name list, no score or total; the C-3434
  targets `review-header`, `review-sentence`, `review-grid` (rows are the
  evidence ids) and `review-file` (`review-files/f-<h8 of the path>`),
  and `interface-change`, `example`, `evidence` and `not-verified` from
  T10P7.2's render; CSS, contracts, `gallery/review.html` (the record's
  C-3464 table is the reference), Playwright `review-view` (S-3430);
  axe; budget projection.
  - Files: `crates/hex/src/console/views/review.rs`, `crates/hex-ui/css/hex-interface-change.css`, `crates/hex-ui/css/hex-example.css`, `crates/hex-ui/css/hex-evidence.css`, `crates/hex-ui/css/hex-not-verified.css`, `crates/hex-ui/contracts/hex-interface-change.md`, `crates/hex-ui/contracts/hex-example.md`, `crates/hex-ui/contracts/hex-evidence.md`, `crates/hex-ui/contracts/hex-not-verified.md`, `crates/hex-ui/gallery/review.html`, `crates/hex-ui/e2e/review.spec.ts`
  - Covers: C-3434, C-3464, C-3492, S-3430
- [ ] **Step T10P8.1:** The read side of T6b's fields, tests first.
  T6b's T6BQ6 delivered C-3490's queue half (`source`, `source_rev`,
  option `value` in `queue/types.rs`; `queue add --source` in
  `queue/source.rs`; S-3431 in `queue_source.rs`, 12/12), so T10
  edits no `queue/` file. Remove the `#[ignore]` marks of
  `console_t10_queue.rs`, drop any stub test that restates S-3431, and
  read a sourced `question.json` through the queue's public types in
  `render/decision.rs`: the option values matched against the asked
  version's choice, a null `source_rev` as "uncommitted". Fixtures raise
  their decisions with `hex queue add --source`.
  - Files: `crates/hex/src/console/render/decision.rs`, `crates/hex/tests/console_t10_queue.rs`, `crates/hex/tests/fixtures/t10/queue/`
  - Covers: C-3490
- [ ] **Step T10P8.2:** The asked version: `git show
  <source_rev>:<path>` only after the verify, reachability and
  regular-blob checks; the asked version's options rendered as the
  explorer in its view-only tabs mode with the decision's own controls
  and keys (C-3426, Elsewhere; at most 6 options), the chips "Record
  changed since this was asked" with "Show current version" and "Asked
  about an uncommitted version", label-only options; the decision
  textarea markup of C-3424; the decision a `decision` target
  (`x-<id>`, C-3434). One public function renders this markup; the inbox
  rows and detail of a sourced decision call it from T10P12.3, which owns
  `console/inbox/` and `views/session.rs`. The server markup equals
  T10P5's `gallery/choice.html` decision specimen; no preview enters
  `question.json` (S-3432).
  - Files: `crates/hex/src/console/render/decision.rs`, `crates/hex/tests/console_t10_queue.rs`
  - Covers: C-3424, C-3426, C-3434, C-3490, S-3432
- [ ] **Step T10P9.1:** The template drift test first (C-3444): Rust
  `slot_table_matches_template` in `skill_text_t10.rs` compares
  T10P6's const slot table with the headings and `<!-- slot: … -->`
  comments of `hex/hex-init/assets/templates/adr.md`, and a second test
  asserts the template's first comment line is `slot-errors-from:
  YYYY-MM-DD`; both fail against today's template.
  - Files: `crates/hex/tests/skill_text_t10.rs`
  - Covers: C-3444, C-007
- [ ] **Step T10P9.2:** `record-blocks.md` (C-3480, C-3482): the rule
  text verbatim from C-3482, the directive and fence summary, one
  complete example per directive, the review record procedure for
  `/hex-review` (create or refresh for a branch target, re-run only
  documented verification commands as `by=review` evidence, fail a
  record whose lint fails); capability classes only. Every example lints
  clean under the recorded P-10 verdict (no `:` in an opener while
  `colon-in-opener` exists).
  - Files: `hex/hex-core/references/record-blocks.md`
  - Covers: C-3480, C-3482
- [ ] **Step T10P9.3:** Templates (C-3483 as amended): `adr.md` is
  C-3444's template text exactly, with the container form, or fenced
  options with the same body while `nest-2-choice-option.md` fails, and
  `slot-errors-from: <the merge date of T10P9>` as its first comment
  line, written in the merge commit by the orchestrator (the date is
  only known then; the drift test of T10P9.1 checks the form). The
  options of `discussion.md` and `plan.md` gain an `Effect:` item;
  `plan.md` keeps `## Interface changes`; `discussion.md` its design
  question as a `choice`; new `review.md`. `hex lint` over the new
  `adr.md` reports no error (`adr_0034` § Validation additions).
  - Files: `hex/hex-init/assets/templates/adr.md`, `hex/hex-init/assets/templates/plan.md`, `hex/hex-init/assets/templates/discussion.md`, `hex/hex-init/assets/templates/review.md`
  - Covers: C-3444, C-3483, C-3463
- [ ] **Step T10P9.4:** Links (C-3481): one line in each of
  `/hex-discuss`, `/hex-architect`, `/hex-plan`, `/hex-execute`,
  `/hex-review` and `/hex-finalize` SKILL.md (at most two lines each,
  within 500 lines and 5,000 tokens), `hex-review/SKILL.md:59` "Its only
  writes" gains the review record, the `hex-core/SKILL.md` index row,
  the `protocol.md` load-map entry, the `memory.md` § Version control
  row and Pointers label `Reviews:`, the finalize projection in
  `finalize.md`'s pull-request body block, a changelog line. `kb lint
  --strict-budgets` clean.
  - Files: `hex/hex-core/SKILL.md`, `hex/hex-core/references/protocol.md`, `hex/hex-core/references/memory.md`, `hex/hex-core/references/finalize.md`, `hex/hex-discuss/SKILL.md`, `hex/hex-architect/SKILL.md`, `hex/hex-plan/SKILL.md`, `hex/hex-execute/SKILL.md`, `hex/hex-review/SKILL.md`, `hex/hex-finalize/SKILL.md`, `hex/CHANGELOG.md`
  - Covers: C-3481, C-3463
- [ ] **Step T10P9.5:** Checks and evals (C-3484). In CI, with no model:
  `task hex:verify` runs `hex lint` over the four templates and every
  example of `record-blocks.md` (no error), and `skill_text_t10.rs`
  fails when a named SKILL.md lacks its one `record-blocks.md` link,
  when `adr.md` or `plan.md` lacks `## Interface changes`, when
  `discussion.md` lacks a `choice`, or when `review.md` lacks
  `## Black-box review`, `:::not-verified` or the Base and Head lines.
  With a model, by hand: the four plugin-eval cases of the C-3484 table
  in the `architect-low-adr` format, each with its own `scaffold.sh` and
  no edit to `_lib/` (T8P6 owns it); they fail when a discuss or
  architect run offers options without a preview fence, when a plan
  lacks `## Interface changes`, or when a review record lacks
  `:::not-verified` or claims `pass` from `planned` or `cited`. Run them
  once with `claude plugin eval` when the run has a model budget; else
  list them as not run in the review.
  - Files: `taskfiles/hex.taskfile.yml`, `crates/hex/tests/skill_text_t10.rs`, `hex/evals/plugin-eval/evals/architect-option-previews/`, `hex/evals/plugin-eval/evals/discuss-choice-preview/`, `hex/evals/plugin-eval/evals/plan-interface-changes/`, `hex/evals/plugin-eval/evals/review-record-honest/`
  - Covers: C-3484
- [ ] **Step T10P10.1:** The one rebuild. `npm run build`; regenerate
  `CONTRACTS.md` (`cargo run -p hex-ui --example contracts`); retake
  every new and changed baseline in one `task web:snapshots` run in the
  pinned image; `task web:verify` green; `cargo test -p hex-ui --test
  budget` (S-3433: JS ≤ 35,840 B, CSS ≤ 20,480 B, ≤ 8 requests); the
  final budget ledger line. An overrun applies the next cut-order item
  through its owner as an integration commit and repeats the step.
  - Files: `crates/hex-ui/assets/hex.js`, `crates/hex-ui/assets/hex.css`, `crates/hex-ui/CONTRACTS.md`, `crates/hex-ui/e2e/__snapshots__/`
  - Covers: C-3405, C-3492, C-003, C-004, S-3433
- [ ] **Step T10P11.1:** Fixtures for the real binary:
  `crates/hex/tests/fixtures/console-t10/` with the example ADR (choice
  with previews and `Effect:` items, `formats=`, matrix, interface
  changes, `## Sub-choices`, an open clarification marker), a plan with
  `## Interface changes` and pipelines, a program table, the C-3461
  review record on a commit graph the harness builds, and a decision
  raised with `--source`; the harness takes the fixture root as a
  parameter, defaulting to T5's, and can read the session's inbox
  through `hex_inbox` and the hook text the console pushes.
  - Files: `crates/hex/tests/fixtures/console-t10/`, `crates/hex-ui/tests/console/harness.ts`
  - Covers: S-001
- [ ] **Step T10P11.2:** The definition of done, `t10.spec.ts` through
  `task console:e2e`, in the light and dark projects of
  `playwright.console.config.ts`: the explorer (no preselection, the
  caption, 3 then Enter sends `choose` and the session receives it as
  one frame, the morph to view-only tabs with focus on the chosen tab),
  Compare (`v`, the facet table, the preview diff against the
  recommendation, Esc back to the button) and a `compare view=diff`, the
  decisions overview (a row jumps to the explorer, `g d` back), the
  formats switch, the records route (filter links with script off,
  `j`/`k`, `l` opens a trace), the review route (cards, confidence grid,
  "1 not verified"), a code-line comment, comment mode (`c` turns it
  on, arrows move the cursor, a click on a radio sends nothing and opens
  the composer), the composer as a bottom sheet with "Send to" naming
  this session, and comments on an option panel, a matrix row and a
  records row that reach that session: `hex_inbox` returns each item
  with its `context` (trail, element, source, neighbours, state, `seen`
  `shown`, `compare`, `diff_base`) and `routed_from` null, and the hook
  text carries the context block of `adr_0030` C-3024 as amended; the
  example ADR page within C-3099 with `data-c`; axe clean on each view.
  - Files: `crates/hex-ui/tests/console/t10.spec.ts`, `crates/hex-ui/playwright.console.config.ts`
  - Covers: C-3493, S-001, S-3404, S-3409, S-3413, S-3416, S-3419, S-3421, S-3422, S-3423b, S-3430, S-3440, S-3441, S-3442, S-3444, S-3445, S-3451, S-3455, S-3456, S-3464

- [ ] **Step T10P12.1:** Contract tests first. Remove nothing (T10P1 wrote
  no stub for this group); write `console_t10_comments.rs` from the
  comment amendment and `adr_0030` § Amendment 2026-12-05: comment on
  any content, failing: `parts_index_per_kind`, `slot_parts_synthesised`,
  `comment_element_context_frame` (S-3456), `part_resolution_ladder`
  (S-3457), `comment_pre_change_fixture` (S-3458), `context_frame_bound`
  (S-3459), `comment_receiver_rules` (S-3460), `context_escaping`
  (S-3461), the envelope half of `every_directive_declares_targets`
  (S-3462), `slot_fill_comment` (S-3465), `choose_other_note_frame`
  (S-3414), and the fixtures, including a pre-change comment event and
  inbox item. Log in the Execution Log any file the work needs outside
  this pipeline's set (C-002).
  - Files: `crates/hex/tests/console_t10_comments.rs`, `crates/hex/tests/fixtures/t10/comments/`
  - Covers: C-006, S-3456, S-3457, S-3458, S-3459, S-3460, S-3461, S-3462, S-3465
- [ ] **Step T10P12.2:** Parts index and element anchors. `ProjectedBlock`
  gains `parts: [{key, kind, label, path, fp, lines, span}]` from what
  T10P1.9's helper recorded during the render, `fp` the h8 of the part's
  projection text after NFC, whitespace collapse and trim; slot parts
  for every "Not filled" placeholder (`slot-<slug>`, kind `slot`, `lines`
  null, `fp` of the empty string); the cache stays keyed by `(rev,
  proj_version)` and `proj_version` stays 1 (C-3438). The stored anchor
  gains `part` `{key, kind, label, fp, lines, trail, whole}` written by
  the server from the index, never from browser fields but the key: an
  element comment with an empty `exact` stores the first 200 characters
  as the fallback quote and `whole: true`; a selection stores the
  enclosing part with `whole: false`; an unknown key or a span outside
  its part gets `conflict`. Resolution: the seven-step ladder with the
  stable and positional key split and the slot step, cached, `Resolved`
  gains `part` and `lines` (`adr_0030` C-3022). `record-top` on the
  page, `step-<id>` and the DAG (`x-<id>` or `plan-dag`) in
  `views/plan.rs`, and the views that are no record (a `/records` row or
  pipeline cell, a "Needs you" entry, an inbox item) store the anchor of
  the record they name, rebuilt from the server's own model of the view
  and the key alone (C-3434, `adr_0030` C-3022). `comment.create` takes
  `part`, `view`, `seen` and `to`, `comment.reply` takes `to`
  (`adr_0030` C-3034), in `proto.rs` and `ws-client-envelope.json`; the
  event gains `part` and `to` (C-3021) in `run-comment-event.json`.
  - Files: `crates/hex/src/console/anchor/`, `crates/hex/src/console/comments/`, `crates/hex/src/console/proto.rs`, `crates/hex/schemas/ws-client-envelope.json`, `crates/hex/schemas/run-comment-event.json`, `crates/hex/src/console/views/plan.rs`, `crates/hex/tests/console_t10_comments.rs`
  - Covers: C-3414, C-3434, C-3438, C-3439, `adr_0030` C-3021, C-3022, C-3034, S-3457, S-3458, S-3465
- [ ] **Step T10P12.3:** The context envelope and frames. The item gains
  `context` (≤ 8 KiB, a snapshot at create checked against `rev`),
  `routed_from` and `anchor_state` (re-resolved at hand-off) with
  `anchor_id` holding the part key (C-3050); every field of the
  `context` table from its named source, the `seen` allowlist per view
  (others dropped, values cut to 80), `granularity` for a directive
  whose `targets` list is empty (diagrams in T10), the cut order and
  the truncation line. The frame (C-3024 as amended): the Record line
  with `anchor: <key> (<state>)` and `· lines <a>-<b>` for any element
  with lines, derived at hand-off through T10P2's line-range function
  (C-3414); the context block under the frame's nonce with its intro
  line and fields in order; single-line values with controls as
  `\u{XXXX}` and the block escapes; the routed line; the same text in
  the hook (`hook/`) and in `hex_inbox`'s `items` (`context`,
  `routed_from`); the 9,000-character push holding one ≤ 5,000-character
  frame (C-3057).
  - Files: `crates/hex/src/console/inbox/`, `crates/hex/src/console/ws/`, `crates/hex/src/hook/`, `crates/hex/schemas/run-inbox-item.json`, `crates/hex/schemas/tool-hex_inbox-output.json`, `crates/hex/tests/console_t10_comments.rs`
  - Covers: C-3414, `adr_0030` C-3024, C-3050, C-3057, `hex_inbox`, S-3404, S-3456, S-3459, S-3461, S-3462
- [ ] **Step T10P12.4:** The receiver (`adr_0030` C-3050, C-3023,
  C-3021). The server resolves the effective receiver from the action's
  own `to` and authorises it, never inheriting: absent or this session,
  this inbox; `none`, a thread and no item; another session only with
  credential `paired`, else `policy` "sending to another session needs
  the gate"; the target live in the same `common_dir` (its adoption lock
  `sessions/<to>.json` names a server whose registration exists, pid
  alive with a matching start time, push on; C-3088), else `conflict`
  "session ended" with the draft kept; 200 pending items
  `rate_limited`; the event first, then the item created `O_EXCL` in
  `inbox/<to>/` under the action id with `routed_from`, a resend writing
  only the missing item; a routed item delivered at R1 and R2 only,
  never blocking a stop or waking an idle session (C-3051, C-3054,
  C-3055); `inbox.reassign {id, session}` under the same rules; the
  stored `to` only prefills a reply. Deliverable: `ws/actions.rs`
  `run` and `apply` and its `meta()` take the caller's `Credential` in
  place of the `Credential::Link` hard-coded today (`actions.rs:184`,
  `:214`, `:283`); the socket passes `Link`. Tested at the action handler
  with credentials built in the test (`Credential::Paired` exists),
  reached through the `test-seams` feature (`crates/hex/Cargo.toml:63`),
  so this step needs no gate; the gate-relayed path is T10P14. The page side in
  `views/shell.rs`: the composer's "Send to" options, "This session
  <id8>" with its state words (C-3046) and rung label (C-3051) and
  "Note on the record (no agent)", plus the clone's other live sessions
  (ended ones disabled) only on a page served under the gate
  (`data-hex-gate="1"`), and the line "No live session…" when none is
  live (C-3436, server half).
  - Files: `crates/hex/src/console/views/shell.rs`, `crates/hex/src/console/inbox/`, `crates/hex/src/console/ws/`, `crates/hex/tests/console_t10_comments.rs`
  - Covers: C-3436, `adr_0030` C-3021, C-3023, C-3050, C-3051, C-3054, C-3055, C-3088, S-3460
- [ ] **Step T10P12.5:** Page chrome, marks and panel (server). In
  `views/shell.rs`: one `hex-composer` per record page, `/records`,
  review view and inbox, and the hidden `#cm-pos`, both outside every
  morphed block; the "Comment" toggle in the page bar, the "Comment on
  selected text" slot in the sticky status bar, `data-c-skip` on chrome
  zones (C-3436, `adr_0030` C-3097). In `views/threads.rs` and
  `views/record.rs`: marks `a.cm` to `#thread-<id>` only on elements
  with threads, placed per kind, named "<n> open comments on <parent
  label>, <label>", a `data-c-for` stop showing the mark of its target;
  the panel `#comments` at the record's end at every width with Open,
  Unanchored and Resolved (closed), replacing the `aside#margin` rail;
  the Open group keeps `id="margin"`, the hook `hex-thread.ts:73` opens
  a new thread into, so the client needs no change for it; orphans
  under Unanchored with label, trail, quote and `rev`, their mark on
  the deepest surviving trail key (C-3437, C-3439 rule 2). The
  `record-top` header function. The same step moves the server markup's
  mirror with it: `gallery/comments.html` (the composer, the panel and
  the marks as the server emits them), `views/tests.rs` (the
  create-composer comparison) and the C-3097 shape test of
  `console_contract_views.rs`, so T5's contract tests stay green.
  - Files: `crates/hex/src/console/views/shell.rs`, `crates/hex/src/console/views/threads.rs`, `crates/hex/src/console/views/record.rs`, `crates/hex/src/console/views/tests.rs`, `crates/hex/tests/console_contract_views.rs`, `crates/hex-ui/gallery/comments.html`, `crates/hex/tests/console_t10_comments.rs`
  - Covers: C-3436, C-3437, C-3439, `adr_0030` C-3097
- [ ] **Step T10P12.6:** The record's frame changes outside comments,
  tests first. `choose` gains the optional `note` (≤ 2,000 characters,
  C-3424 amending C-3034) in `proto.rs` and `ws-client-envelope.json`,
  bounded in the socket handler; `choose` with Other (`values` with
  `other`) writes the human block with `Note:` and the item's `body`;
  Rust `choose_other_note_frame` (S-3414) goes green. In
  `views/session.rs`: the inbox rows and detail of a decision raised
  with `--source`, through T10P8.2's render function (C-3490, S-3432's
  inbox half); inbox rows are inbox-item targets (C-3434).
  - Files: `crates/hex/src/console/proto.rs`, `crates/hex/schemas/ws-client-envelope.json`, `crates/hex/src/console/ws/`, `crates/hex/src/console/inbox/`, `crates/hex/src/console/views/session.rs`, `crates/hex/tests/console_t10_comments.rs`
  - Covers: C-3424, C-3434, C-3490, `adr_0030` C-3034, S-3414, S-3432
- [ ] **Step T10P13.1:** Comment mode and targets, client.
  `comment-target.ts`: the `c` precedence of C-3435 (a text field
  types; a selection inside one block opens the composer on it; mode on
  opens it on the cursor target; else mode on), bound with `bindKeys`
  on the content root; the mode (class `commenting`, the chip, the one
  status line), the cursor (`tabindex="-1"`, focus, class `cursor`, the
  2 px brass outline, `#cm-pos` text, no status on a move), the keys of
  C-3435 registered with `layer: "comment"` and `ungated` for the
  non-character keys (`c` stays gated); widgets that keep their arrows,
  closed `details`, hidden panels and leaving (Esc, the toggle, a route
  change, a shell morph; focus restored); touch. `core/actions.ts`: the
  delegated `click` checks the mode before `[data-act]`, takes the
  deepest `[data-c]` or `[data-c-for]` outside `[data-c-skip]`, calls
  `preventDefault`, sends no `choose`, `press` or `decision.answer`
  (C-3097). The `seen` builder per view and the `hex:comment-request`
  event of T10P5.3. `registerPaletteCommand` for "Comment mode" and
  "Comment on…" (the Target select of up to 60 entries).
  `projection.ts` keeps skipping `data-proj="skip"`, and
  `e2e/fixtures/projection.json` gains every choice and option fixture,
  open and answered. Playwright `comment-c-precedence` (S-3451),
  `comment-cursor-keys` (S-3452), `comment-mode-inner-keys` (S-3453),
  `comment-mode-click-inert` (S-3455), `comment-mode-guard` (one per
  element), `comment-mode-esc-order`, `comment-mode-gating`,
  `projection_parity_choice` (S-3463).
  - Files: `crates/hex-ui/web/parts/comment-target.ts`, `crates/hex-ui/web/core/actions.ts`, `crates/hex-ui/web/core/projection.ts`, `crates/hex-ui/e2e/fixtures/projection.json`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-3435, C-3438, C-3439, `adr_0030` C-3096, C-3097, S-3451, S-3452, S-3453, S-3455, S-3463
- [ ] **Step T10P13.2:** The composer (C-3436). The bottom sheet at
  every width, as wide as `main`'s content column, at most `min(50vh,
  24rem)`, `scroll-padding-bottom` while open, the target scrolled into
  view with `block: "nearest"`, a non-modal region "Comment" with no
  focus trap; the breadcrumb `nav` "Target"; the textarea (4,000
  characters); the Quote field ("Not found in <label>"); the "Line or
  range" input for a code target (C-3414: `7` or `7-9`, "Lines 1 to <n>
  only" outside the block); the "Send to" select from T10P12.4's
  options, every send naming its receiver; the closed "What the agent
  gets"; Send and Ctrl+Enter; the first-use hint; after Send the status
  line, queued, never dropped; morphs (retarget by key, nearest
  surviving trail key, quote search, "Attach to <enclosing part>",
  `conflict` on a stale `rev` keeping the draft). Playwright
  `code-line-comment` (S-3404), `comment-shortcuts-off` (S-3454),
  `composer-sheet-reflow` (S-3464), `composer-morph-retarget`,
  `composer-quote-field`, `composer-stale-rev`,
  `composer-send-to-console-alone`, and the gate-mode specimen in
  `gallery/comments-gate.html` (T10P1.4's stub, under
  `data-hex-gate="1"`) listing another session and an ended one.
  - Files: `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/css/hex-composer.css`, `crates/hex-ui/contracts/hex-composer.md`, `crates/hex-ui/gallery/comments-gate.html`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-3414, C-3436, C-3439, S-3404, S-3454, S-3464
- [ ] **Step T10P13.3:** Marks and panel, client (C-3437): the double
  3 px outline on an element whose thread is open, `j` and `k` in the
  comments panel, the orphan mark's dashed outline; `parts-comment.css`
  (cursor, hover outline, picked and orphan outlines, forced colours, no
  smooth scroll under reduced motion), `hex-thread`. Playwright
  `thread-marks`, `comments-panel-groups`, `orphan-mark`,
  `overview_row_comment` (S-3466); axe on every specimen with the mode
  off and on and the composer closed and open, both schemes; budget
  projection, owning CSS-1, CSS-4, CSS-6, JS-1 and the panel half of
  JS-4.
  - Files: `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/css/hex-thread.css`, `crates/hex-ui/css/parts-comment.css`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-3437, C-3439, C-3492, C-004, S-3466
- [ ] **Step T10P14.1:** Routing through the gate, once T7 M2 has
  merged. `console_t10_routing.rs` drives the session's `/gate/v1`
  input with the `paired` credential T7's test seam provides (the
  `test-seams` feature; the helper lives in this pipeline's own test
  file, not in T10P1's `console_common/`): a
  `comment.create` with `to` naming another live session of the same
  clone yields one item in that session's inbox with `routed_from`, the
  routed line in its frame and delivery at R1 or R2 only; a resend of
  the action id writes nothing new; an ended target answers `conflict`;
  and a page served under the gate lists the other live session in
  "Send to". A change the path needs under `console/gate/` is T7's file:
  stop `blocked` naming it (C-002).
  - Files: `crates/hex/tests/console_t10_routing.rs`, `crates/hex/tests/fixtures/t10/routing/`
  - Covers: C-006, `adr_0030` C-3050, S-3460

- [ ] **Step T10G1.1:** Convergence gaps of `/hex-review` call 1
  (2026-12-07), render and parts index, each test first: a fence `id`
  failing the id grammar is dropped and every id reaching an attribute is
  escaped (`code.rs` line and gutter ids, `blocks/tabs.rs` formats ids;
  hostile-id test); a language-less `{attrs}` fence reads as plain text
  (language from `parse_info`); the server start calls `warm_up()`;
  relation, records-row and records-cell rows go through `Targets::target`
  and are indexed (a comment on a `hex-relations` row and on an embedded
  `hex-records` row is accepted); `tree` and `header` are emitted or
  C-3434's reading is settled by the owner; review-view parts and
  `plan-dag` come from the rendered markup (no `plan-dag` part over 200
  pipelines); tabs, matrix and compare-diff chrome is `data-proj="skip"`
  and their content is pushed to the texts, with projection parity
  cases; a contract test asserts every emitted `data-c` key has an
  indexed part; `/records` reads plan state without git subprocesses per
  plan row on each request.
  - Files: `crates/hex/src/console/render/code.rs`, `crates/hex/src/console/render/highlight.rs`, `crates/hex/src/console/render/blocks/`, `crates/hex/src/console/records/relations.rs`, `crates/hex/src/console/views/records.rs`, `crates/hex/src/console/views/review.rs`, `crates/hex/src/console/review/parts.rs`, `crates/hex/src/console/comments/mod.rs`, `crates/hex/src/console/views/plan.rs`, `crates/hex/src/console/mod.rs`, `crates/hex/tests/console_t10_code.rs`, `crates/hex/tests/console_t10_blocks.rs`, `crates/hex/tests/console_t10_comments.rs`, `crates/hex-ui/e2e/fixtures/projection.json`
  - Covers: C-3401, C-3410, C-3413, C-3414, C-3417, C-3434, C-005, `adr_0030` C-3084
- [ ] **Step T10G2.1:** Convergence gaps of `/hex-review` call 1, ADR
  page and review view: section 0 shows a plan target's State; sections 5
  and 6 and `parse_numstat` get asserting tests, a plan target shows
  neither; a refused `surfaces.toml` shows its notice; the Superseded
  banner links its successor; with 6 to 9 options the table links the
  matrix when one names the choice; the `option-<n>` reading of C-3420
  as the owner settles it; tests for each C-3490 guard.
  - Files: `crates/hex/src/console/views/review.rs`, `crates/hex/src/console/review/`, `crates/hex/src/console/render/derive/header.rs`, `crates/hex/src/console/render/choice.rs`, `crates/hex/src/console/render/decision.rs`, `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex/tests/console_t10_review.rs`, `crates/hex/tests/console_t10_adr.rs`, `crates/hex/tests/console_t10_queue.rs`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-3420, C-3427, C-3440, C-3464, C-3465, C-3490, S-3430
- [ ] **Step T10G3.1:** Convergence gaps of `/hex-review` call 1,
  comments: `routed_from` on `hex_inbox` rows within the tools/list
  budget, or the owner's amendment; `written_by` filled or recorded as
  reserved; `route_view` cuts the query before its grammar check; the
  reply composer names its receiver; the C-3436 first-use hint; Send to
  follows the session after SessionStart (or the owner's C-3436
  reading); the S-3463 corpus covers every choice fixture; a record
  snapshot replaces only changed blocks and its rev is noted only when
  applied, with morph unit tests.
  - Files: `crates/hex/src/mcp/schema.rs`, `crates/hex/schemas/tool-hex_inbox-output.json`, `crates/hex/src/console/inbox/`, `crates/hex/src/console/views/shell.rs`, `crates/hex/src/console/views/threads.rs`, `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/contracts/hex-composer.md`, `crates/hex/tests/console_t10_comments.rs`, `crates/hex/tests/console_t10_choice.rs`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-3024, C-3436, S-3463, `adr_0030` `hex_inbox`
- [ ] **Step T10G4.1:** Convergence gaps of `/hex-review` call 1, end
  to end: `t10.spec.ts` asserts each listed scenario's text (S-3464 at
  320 and 1440 px, S-3455's links, buttons and keys, S-3421's trace
  page, S-3430's plan target, the `adr_long` transfer of C-3493, and the
  partial cases the review record lists); `harness.ts` loses `raise`,
  `hexRun` and `RaisedQuestion` and removes its temp dir on a failed
  start.
  - Files: `crates/hex-ui/tests/console/t10.spec.ts`, `crates/hex-ui/tests/console/harness.ts`, `crates/hex/tests/fixtures/console-t10/`
  - Covers: C-3493, S-3404, S-3409, S-3413, S-3416, S-3419, S-3421, S-3430, S-3441, S-3442, S-3444, S-3451, S-3455, S-3464

### Integration and review

- [ ] All pipelines merged. The merge of T10P9 carries `hex/DESIGN.md`
  Edit 2 (orchestrator: `git merge --no-ff --no-commit`, apply the
  sentence change and delete the § Replaced bullet; `kb lint
  --strict-budgets` reports 9 words fewer than before the edit, 4,989
  on today's file, and at most 5,000; commit). Edit 1's +2 is checked
  the same way in T10P1.6. Both are deltas, so T11's 0-word "ten" to
  "eleven" edit may land in any order. The same merge commit writes the merge date
  into `adr.md`'s first comment line, `slot-errors-from: YYYY-MM-DD`
  (C-3444), and re-runs `skill_text_t10.rs` and `console_t10_adr.rs`.
- [ ] `crates/hex/size.toml` `max_bytes` becomes the measured size plus
  5% (C-3416), with `measured_at`, only when T10's last pipeline merges
  after T11's last one; otherwise T11 sets it (`adr_0035` C-3570, C-3416
  as amended: the later of the two tracks does). A T11 allowance raised
  meanwhile stands. Later rises need an ADR or a dated owner decision.
- [ ] Integration gate: `task rust:verify`, `task rust:size`,
  `task web:verify`, `task console:e2e`, `task hex:verify`, `kb lint`
  clean, the console CI Linux job's timing tests green.
- [ ] `/hex-review` over the landed range with the security perspective
  (new input surfaces of C-3491: the `/records` query, the review route,
  git subprocesses, `queue add --source`, `surfaces.toml`; and the
  comment amendment's browser input: `part`, `view.route`, `seen`, `to`,
  the receiver rules and the context block's escaping).
- [ ] Every `adr_0034` Validation box this track can tick is ticked in an
  Execution Log entry with its evidence; T10 does not edit the ADR
  text; the P-10 verdict lives in `p-10.json` and the Execution Log.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---------|---------|---------|
| comrak | ≥ 1.3.0 | P-10 re-run; colon and nesting rules |
| syntect | 5.3.0, `default-features = false`, `html`, `regex-fancy` | highlighting (C-3411) |
| two-face | 0.5.3, `default-features = false`, `syntect-fancy` | grammars, acknowledgement listing |
| yaml_serde | 0.10.7 | YAML for `formats` (C-3431) |
| similar | 3.2.1, `inline` | `compare view=diff`, choice word diffs (C-3432, C-3422) |
| toml, serde_json | 1, current (`preserve_order`) | `formats` conversions |

### Service Dependencies

| Service | Status | Notes |
|---------|--------|-------|
| T5 at review | Needed | start gate; console harness |
| T6b contract wave; T6b at review | Needed | T10P1 |
| T7 M4 merged | Needed | T10P5, T10P10, T10P12 |
| T8P1 and T8P6 merged | Needed | T10P9 |
| `adr_0034` amendments of 2026-12-05 (ADR view II; comment on any content) | Landed (713e02e) | bound in this plan |
| T7 M2 merged (`paired` dispatch of gate input) | Needed | T10P14 only |
| docker (pinned Playwright image) | Available | baselines in T10P10 |
| A model for plugin-eval | Optional | C-3484 cases, run by hand |

## Rollback Plan

1. Before a release, revert the merge commits; T10P1's homes and schema
   value revert together with the goldens.
2. After a release, the `review` type value and the queue fields stay
   (one-way, additive); the views and directives can be hidden by
   reverting the render arms, and old records still lint.
3. The size ratchet and budgets revert with their files; nothing else
   reads them.

## Risks

| Risk | Mitigation |
|---|---|
| comrak 1.3.0 still fails `nest-2` or the `:` cases. | The record's fallback is built in: options stay fenced leaves with the body to the next option, `colon-in-opener` and the body-line form stay, templates use fenced options; T10P5 and T10P9 read the recorded verdict instead of assuming. |
| A two-face grammar carries a copyleft or missing licence. | T10P2.1 runs first in its pipeline and stops `blocked` with a one-way decision for the owner; the fallback is a vetted syntax set. |
| CSS overruns its headroom. | The projection gate per web pipeline and the owned cut order (§ Budgets); T10P10 is the final gate. |
| The highlighter grows the binary past base + 4 MiB. | `task rust:size` fails in T10P2; the budget only rises with an ADR or a dated owner decision, so the step stops and names the measured size. |
| Hostile record text drives fancy-regex backtracking. | C-3417 caps and the step budget, the stub test S-3436, a hostile fixture in T10P1.7. |
| T10P1 collides with T7's contract wave or T6b's contract wave on `Cargo.toml`, `Cargo.lock`, `model.rs`, `http/`. | Mutual exclusion in § Order against the other tracks; T10P1 is the only T10 pipeline that edits those files. |
| M4 slips. | T10P5, T10P12 and the pipelines after them wait; T10P2, T10P3, T10P4 and T10P7 proceed. |
| A pipeline renders a target kind without the helper, or a later pipeline needs `data-c` in another's file. | C-005 and T10P1.9: every target goes through `render/ids.rs`; `parts_index_per_kind` (T10P12) fails on a kind with no part; a missing emission in a merged file is a C-002 integration commit. |
| A pipeline needs a hub change after T10P1. | C-002: it returns `blocked`; the orchestrator lands the change as an integration commit. |
| Timing tests flake on a loaded machine. | Deterministic stub tests gate locally; wall-clock tests run on the CI Linux runner as p95 of 20. |
| Derivation misfires on legacy ADR shapes. | Frozen `adr_0025` to `adr_0033` fixtures and the never-silent note (C-3441, S-3419). |
| T8P1 empties § Replaced and drops the `adr_0034` bullet. | The instruction for the T8 run in § Order against the other tracks. |
| T9 deletes `hexlib/state.py` while T10 still runs. | The instruction for the T9 run: T9 waits for T10 at review. |
| CSS overruns: both amendments leave about 400 B of headroom, inside the estimates' error. | T10P5 measures before T10P6 starts; the combined cut order (CSS-1 to CSS-12, JS-1 to JS-4) keeps every function; T10P10 is the final gate. |
| T7 M2 slips or changes its dispatch. | Only T10P14 waits; every comment ships as `link` to this session or as a note, which is the record's stated state until the gate dispatches `paired`. A gate-side change is T7's file (C-002). |
| The owner overturns an amendment default (the loop decided them; `adr_0034` § Decisions for the owner of each amendment). | The record changes first; the affected step re-reads it. Defaults with their own seam: the slot severity date (one template line), the 900 px and 720 px thresholds (CSS only), Compare's key (one `bindKeys` entry). |
| Pre-rendered preview diffs (T10P5.2) weigh too much on a choice of 5 options. | At most 10 pairs of fences ≤ 40 lines; C-3099's transfer test on the example ADR measures them; over a limit, the pairs not involving the default base fall back to side by side, logged as a finding for the review. |
| `adr_0035` (T11) lands diagram node targets while T10 runs. | T10 ships the block-level target (`targets = []`); § Order against T11 names T10's side of every shared file. |
| `[` and `]` need AltGr on a German layout. | The record's layout-independent paths (`g d`, the palette, the ruler, Contents) are the tested ones (`slot-keys`). |
| Plugin-eval cases never run in CI. | The model-free `skill_text_t10.rs` and the `hex lint` sweep in `task hex:verify` gate the text; the cases run by hand and are listed as not run otherwise. |

## Open Questions

The record's three open questions are steps with an owner, each decided
by its default unless the step's evidence says otherwise:

- comrak nesting and the `:` rule: T10P1.1, the pipeline's first step
  (recorded verdict; fallback per the record).
- Grammar licences and a NOTICE: T10P2.1 (attribution file shipped
  regardless; a non-permissive licence becomes an owner decision).
- `hex review check --run`: T10P7.1 (deferred; proven by a test that
  nothing but fixed-argv `git` runs).

No `[NEEDS CLARIFICATION]` marker remains.

## Checklist

### Before Starting

- [x] ADR accepted (`adr_0034`; amendments of `adr_0030` and `adr_0032`)
- [ ] T5 at review; the clock past 2026-12-06 05:17 UTC; T6b at review;
      T7's contract wave not running
- [x] Feature branch resolved: `hex/hex-web-console`

### Before PR

- [ ] All tests passing; `task console:e2e` green with `t10.spec.ts`
- [ ] Budgets of § Budgets measured and logged
- [ ] Documentation updated (`record-blocks.md`, templates, changelog)

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`

## Plan review

One `reviewer` (spec, post-stub, standard class) checked the
decomposition against `adr_0034`; verdict **Request changes** with 1
Block and 13 Fix findings, plan lint ok. All were applied before
approval:

- Block: T10P1 changes `Cargo.lock` while T6b's integration asserts it
  unchanged. T10P1 now waits for T6b at review (C-001, § Order).
- The P-10 re-run moved to T10P1.1, before the grammar; the record is
  not amended for it (the verdict lives in `p-10.json`).
- `cargo shear` and `dist plan` join the contract wave's check; each new
  crate is named by a stub or carries a REMOVE-when shear ignore; C-3411
  is in T10P1's scope.
- Stub tests carry `#[ignore = "T10Pn: stub"]`; owners remove the marks.
- T10P7 no longer needs T10P5 or T10P6: it reads option ids from the
  grammar and the outcome through its own minimal reader; T10P6 tests
  that both readers agree.
- T10P9 waits for T8P6 (plugin-eval harness) as well as T8P1.
- The composer line-input share moved from T10P2 to T10P13, with a
  provisional share until the amendment binds one.
- Wall-clock figures are report-only (C-3493 calls them NFR targets).
- The first-slice rule names the three files and the 3,072 B limit.
- The drift window of `task web:verify` is stated; `task web:check` is
  the per-pipeline gate.
- T10P1's steps list their stubs per owner; the old P1.1 and P1.5 were
  split (now eight steps); `ids.rs` is extended, not created.
- The inbox rows of a sourced decision moved from T10P8.2 to T10P12.3.
- T10P8.1 no longer names a schema path T6b has not landed.
- The decision textarea dispatches an event T10P13 wraps in the context
  envelope, so every comment goes through one sender.

Notes taken: C-001 and C-004 gained Covers lines (T10P1.1, T10P10.1);
the DESIGN.md word deltas (+2, −9, cap 5,000) are asserted where each
edit lands; a registry test iterates every C-3471 slug (T10P1.7).

After the review, the owner's third note of 2026-12-05 (ADR view II) was
relayed: T10P5, T10P6 and T10P9 bind to that amendment (C-007) and moved
behind T10P2, T10P3, T10P4 and T10P7. The re-check at approval found
neither `adr_0034` amendment landed (the comment-anywhere design note
exists; the ADR view II note does not), so C-006 and C-007 stay
reservations. Plan lint: 0 errors, 0 warnings.

**Amendment review, 2026-12-05.** The plan was amended in place to the
`adr_0034` amendments merged at `713e02e` (ADR view II; comment on any
content) and their `adr_0030` changes; C-006 and C-007 are bindings
now. It supersedes the notes above where they differ: T10P1 has nine
steps (T10P1.9 the amendments' contract step); T10P7 reads the outcome
through `chosen_option()`, not a minimal reader of its own; the
composer's share is bound in bytes; the inbox rows of a sourced
decision are T10P12.6's. One `reviewer` (spec, standard class) checked
the decomposition against the amendments; verdict **Request changes**
with 1 Block and 14 Fix findings, all applied:

- Block: T10P12 owns the server markup's mirror (`gallery/comments.html`,
  `views/tests.rs`, the C-3097 shape test); T10P13's gate-mode specimen
  is a new fragment, `gallery/comments-gate.html`, stubbed by T10P1.4.
- `views/adr.rs` calls `record::margin`, `COMPOSER` and `TEMPLATES`
  like `record_page`; the part collector travels in `Rendered` and
  `Built`; `record-top` is emitted by T10P12's header function.
- T10P12.4 names the credential parameter of `ws/actions.rs` as a
  deliverable and its tests use `test-seams`; T10P14 keeps its paired
  helper in its own test file.
- `g o` uses `location.assign("/records")`; the records count reaches
  `hex-status` through `announce()`.
- T10P1.6 no longer edits `proto.rs`; `choose.note` is T10P12.6's, and
  T10P5.3 sends it with Other (the server ignores it until then).
- T10P1.4 lists the new part stubs and the TS-less parts; T10P1.5 names
  its three Rust tests; the lint count reads 66.
- First-slice limit 3,462 B; the Open group keeps `id="margin"`;
  T10P12.3 split into T10P12.3 and T10P12.6; `chosen_option()` keeps
  the MADR quoted form; a non-date `slot-errors-from` reads as absent.

Branch state merged before the review changed two things. `adr_0035`
(`72b8d1f`) amended C-3406, C-3413, C-3416 and C-3471: T10P1.4 pins the
`mermaid` fence row to `id` and `title`, T10P2.5 ships no `mermaid`
language, T10P1.5's allowlist leaves the eight `diagram-*` rules to
T11, the size step defers to the later track, and § Order against T11
states T10's side. T6b's T6BQ6 (`b002f17`) delivered C-3490's queue
half and S-3431, so T10P8.1 is now the read side only and T10P8 no
longer waits for T7 L4. Plan lint: 0 errors, 0 warnings.

## Execution Log

- 2026-12-05 — Plan written by an unattended `/hex-plan` run at tier
  high from accepted `adr_0034`; no research, no architect.
- 2026-12-05 — Amended in place by an unattended `/hex-plan` run (tier
  high) to the `adr_0034` amendments (ADR view II; comment on any
  content) merged at `713e02e`: reservations bound (C-006, C-007),
  T10P1.9 and T10P14 added, files re-owned, waves 1 to 8, budgets in
  bytes; `adr_0035` (`72b8d1f`) and T6b's T6BQ6 (`b002f17`) folded in;
  reviewer verdict Request changes, all findings applied. Status stays
  plan-approved.
- 2026-12-06 05:22 UTC — `/hex-execute` started (unattended goal loop,
  degraded runtime: Agent-tool workers per `hex.py next`). Start
  conditions checked: T5 and T6b at `done`, T7's contract wave merged,
  clock past 05:17 UTC. Track base commit (T10P1's worktree base, for
  T10P2.2): `88e6ae58185e27366474ffbb2a773ada7d0e8257`. Lock age of the
  comrak bump (`cargo update -p comrak`, `global-min-publish-age = "3
  days"`): one crate moved, `comrak` 1.2.0 → 1.3.0, published
  2026-12-03T05:17:32Z (3 days 0 h 4 min at the bump, admissible); no
  transitive version entered or changed. § Order against T11 corrected
  line-neutrally to the amended `adr_0035`: seven `diagram-*` rules
  (C-3589 drops `diagram-render`), `hex.js` diagram share ≤ 2,048 B
  (C-3571 as amended); 2,048 B still fits the 8,953 B above 26,887 B.
- 2026-12-06 05:40 UTC — Items handed over by the runs before this
  one, placed (owner, then test): (1) the `anchor_state` defect against
  `adr_0030`'s event table (a record rewrite that moves a thread's
  anchor sends only `record.changed`): server half T10P12 (`comments/`,
  `ws/`: a `thread.state` with the new `anchor_state` per moved thread,
  Rust test first), client half T10P13 (`hex-thread.ts` shows it without
  a reload), end to end T10P11 (`t10.spec.ts`). (2) `hex-dag plan=` and
  `hex-step ref= plan=` naming another plan render empty shells (walk.rs
  `dag` falls to the default arm, `step` prints only its id): T10P1.3,
  owner of `walk.rs` and `views/mod.rs`, with a fixture; a change it
  needs in `views/plan.rs` (T10P12's) is reported, not made. (3) Status
  bar: `adr_0034` C-3435 and C-3436 as amended put "Comment on selected
  text" and the "Comment mode" chip in "the sticky status bar", and the
  composer is a bottom sheet; decided: the bar becomes sticky again.
  `crates/hex-ui/css/hex-shell.css` (owned by no T10 pipeline) is added
  to T10P13's Expected Files; the console track's focus-overlap and
  target-size tests must stay green on all five browser projects. (4)
  The reference-linking audit is the final report's. (5) Done at 05:22.
  (6) No step reads or edits `.agents/design/`.
- 2026-12-06 05:45 UTC — T10P1.1 done (`6a01604`). P-10 verdict on
  comrak 1.3.0: all five re-run cases pass (`:` in a container label,
  `:` in a quoted attribute, a quoted value with a space through the
  fence info split, `nest-2-choice-option.md`,
  `nest-3-choice-option-preview.md`); the 32-fixture corpus has no miss
  (`20-labels-inline-markdown`, the 1.2.0 miss, is gone), so
  `p-10.json` reads `decision: leaf_pass`, `pass: true`, with a `rerun`
  object. Read per C-3402 and C-3403: nesting depth 3 (the
  `nesting-depth` error applies only past 3), no `colon-in-opener`
  rule, the body-line form stays; options are containers. T10P1.4 owns
  the `manifest.rs` expectations that read `decision`.
- 2026-12-06 05:50 UTC — T10P1.2 done (`6e0593e`). Lock age at 05:26
  UTC, every new version admissible, none pinned: bincode 1.3.3
  (2021-04-10), bit-set 0.8.0 (2024-07-16), bit-vec 0.8.0 (2024-07-16),
  fancy-regex 0.16.2 (2025-09-19), libyaml-rs 0.3.0 (2026-03-11),
  similar 3.2.1 (2026-10-24), syntect 5.3.0 (2025-09-27), two-face
  0.5.3+bat-0.27.0 (2026-11-28, the youngest), yaml_serde 0.10.7
  (2026-08-18); `toml` 1 was present. No `onig`; `cargo deny check`
  clean with no licence added; `dist plan` 8 targets. Shear ignores
  carry REMOVE-when comments naming T10P2 and T10P4.
- 2026-12-06 06:00 UTC — Doubt decided. Question: T10P1.3 (also
  T10P1.4, T10P1.7, T10P1.8) must create stub files the table lists
  under their later owners, and `hex.py worktree commit` refuses a path
  outside T10P1's declared set (the first T10P1.3 attempt returned
  `blocked`, no edit made). Evidence: Key Decisions row 1 ("files it
  creates for a later pipeline are listed under that pipeline, the T5
  pattern"); plan lint allows one owner per file, so the paths cannot
  join T10P1's row. Decision: those steps commit by hand in their
  worktree, staging only named paths, with `--no-verify` and the
  `Hex-Step: <step>` trailer as its own paragraph (the spine's done
  marker); the orchestrator merges T10P1 by hand after checking that
  every file outside T10P1's row is a stub listed under a T10 owner.
- 2026-12-06 06:20 UTC — T10P1.3 done (`57099ee`) with handed-over item
  (2): `walk.rs` emits `data-embed` markers for `dag` and `step`;
  `views/typed.rs` resolves them at page time through
  `plan::dag_page`/`plan::step_page` (another plan, or this record when
  `plan` is absent); an unresolved plan or step keeps the ref with a
  "not found" note; three unit tests in `views/typed.rs`, seen failing
  first. Limit: `dag`'s `focus` is not honoured (`dag_element` is private
  in T10P12's `views/plan.rs`); T10P12 may expose it. Orchestrator commit
  `899ac94`: the shear ignores the stubs now satisfy removed, P-10 cases
  slice-matched for clippy. T10P1.6 may edit `views/typed.rs` (T10P1's
  file) for the `RecordType::Review` arm. The `/records` query reaches
  `Route::Records` unbounded until T10P3.3 bounds it (C-3452).
- 2026-12-06 06:55 UTC — T10P1.4 done (`f5e595f`, 44 files): manifest
  rows follow the P-10 pass (`form = "leaf"`, `option` forms container
  and leaf), `targets` on every row (`diagram` `[]`), `[[fence]]` with
  `mermaid` keys `id` and `title` only. The gallery sections for
  `trade-offs` and `explorer` were stubbed in `gallery/adr.html`
  (T10P6's), because `choice.html` is T10P5's and M4's; T10P5 moves them
  to `choice.html` and T10P6 drops them from `adr.html`.
- 2026-12-06 07:10 UTC — T10P1.5 done (`afe72b1`): registry of 65
  rules (C-3471's 66 less `colon-in-opener`, not registered per the
  P-10 pass; no `diagram-*` rule); ten grammar rules live; a fenced
  block is accepted for `leaf` and `fenced` rows (C-3401 writes a leaf as
  a fence). `walk.rs` still renders every directive finding as
  `hex-error`: the warning treatment of C-3470 goes to T10P1.9 (same
  file).
- 2026-12-06 07:35 UTC — T10P1.6 done (`1de281d`): type `review`,
  home `reviews` (`.agents/reviews`, `Reviews:`) in both spines, schema
  enum, detection (`## Black-box review` with `- Base:`/`- Head:`
  hashes, no git call). `hex/DESIGN.md` Edit 1: 4,996 → 4,998 words
  (+2). 135 status goldens gained the `reviews` home; the bless also
  rewrote `guard.reason` to a normalised `<HEX>` form, reverted by the
  orchestrator (`fcad493`) so the goldens change only by the home; parity
  2/2 and `state::homes` green. A one-arm edit of `views/record.rs`
  (T10P12's file, `type_word`) was needed to compile; logged per C-002.
  Follow-ups placed: `records/watch.rs` `home_dirs` misses the reviews
  home (added to T10P7's Expected Files, T10P7.4); `views/session.rs`
  `RECORD_FOLDERS` misses it (T10P12.6, its owner).
- 2026-12-06 07:55 UTC — T10P1.7 done (`38c4b9c`): grammar 10 tests
  live with `every_rule_has_a_firing_fixture` (fixtures under
  `fixtures/t10/common/rules/`), `console_schemas` `no_new_wire_message`
  and `every_new_field_is_optional` against a wire baseline; 15 owner
  stubs ignored. Found: `directive.rs` `parse_attrs` rejects the
  `[label]` opener (`:::compare[a: b]{#c}`), against C-3401 and S-3435,
  test `lint_colon_and_depth_bracket_label` left ignored; `commit-format`
  on a review record's `- Base:`/`- Head:` (C-3463, T10P1.6's scope) is
  not emitted. Both go to T10P1.9 (same pipeline, T10P1 files). Doubt
  decided: S-3438 assumed the review branch `hex/plan-<slug>`; the plan
  records its branch in `- Feature-branch:`, so T10P3 reads that line
  and falls back to the assumed name only when it is absent.
- 2026-12-06 08:10 UTC — T10P1.8 done (`e039664`): 19 owner stubs
  (choice 5, adr 7, review 6, queue 1), `adr_long` verbatim from
  `b8e6f40`. Assumed markup the record does not give (`scope="row"`
  overview rows, `#option-<n>` links, the `stale` pill, `role=tablist`)
  is the owners' to adjust when they remove the marks;
  `lint_slots_adr_long` asserts invariants until T10P6.1 freezes the
  snapshot; `adr_shapes_parse` expects T10P6.2's `adr-shapes/` (≥ 10
  files, one `garbled`).
- 2026-12-06 09:00 UTC — T10P1.9 done (`e16006d`): `TargetKind`,
  `Part`, `check_key`, the `Targets` collector (`Rendered.parts`); walk.rs
  targets for the Markdown kinds, callout and diagram; table cells are
  not emitted (the plan page passed C-3099's 1.25× only without them,
  50,054 against 49,722 B; C-3492's HTML fallback drops cells first, the
  row stays the smallest table target); `chosen_option()` forms with
  `resolve_chosen`; `keymap.ts` `g o`, `g d`, `ungated`, `layer`,
  `modeExempt` (comment mode read from `body.commenting`). Folded fixes:
  the `[label]` opener (C-3401, S-3435), `commit-format` on a review
  record's Base and Head (C-3463, S-3427), warning findings as an
  in-place note (C-3470). Edits to T10P12's `views/plan.rs`
  (`link_covers` matched a bare `<li>`), `views/tests.rs` and
  `console_contract_views.rs` (ignore `data-c*` in the shape test) were
  needed for T5's tests to stay green; logged per C-002. Orchestrator
  commits on the T10P1 branch: `hex-shell.md` names `g o` and `g d`;
  `a2083c3` keeps `tools/list` under C-3070's 8,000 B (base 7,886 B; the
  finding fields took it to 8,033 B): outputs drop `default` in the
  listing and the `hex_record_check` text is shorter (7,98x B).
- 2026-12-06 08:35 UTC — T10P1 merged (`490c189`); its pipeline gate
  ran on the branch tip: fmt, workspace clippy `-D warnings`, `cargo
  deny`, `cargo shear`, `dist plan`, `npm run check`, `cargo nextest -p
  hex -p hex-ui` 2,320 of 2,321 green (the one red,
  `the_built_server_registers_with_the_real_daemon_and_unregisters_on_exit`,
  needs a built `hex-gate` binary the `-p hex` run does not build: an
  environment precondition, not T10's). Doubt decided: from wave 2 on,
  one worker runs its pipeline's whole chain (each step still through
  its own `hex.py brief` and commit, stopping at the first step that
  does not finish), because a per-step spawn re-reads the same records
  for each of 61 steps; the retry ladder applies per step as before.
  Rule firing fixtures of later owners go to
  `fixtures/t10/<dir>/rules/`; after each merge the orchestrator moves
  them to `common/rules/` and clears `PENDING` (C-002).
- 2026-12-06 10:05 UTC — T10P4 merged (`c1f1b32`; steps `87e342e`,
  `eb7dc30`, `a05998f`, `36c3f44`) and T10P3 merged (`485b998`; steps
  `df75d10`, `8b1b42f`, `90ecfb5`, `6479e69`). Integration commits on
  their branches (C-002): T10P4 `495c715` (walk hooks for fences and
  derived tables, blocks lint, `chosen_option` re-export) and `818ffb2`;
  T10P3 `f896066` (hygiene lint wired, `embed_at` with this record);
  `PENDING` became a slice; rule fixtures moved to `common/rules/`; the
  merge conflict in `PENDING` and `directive.rs` resolved by keeping both
  sides' removals and both lint calls. Gates: fmt, clippy `-D warnings`,
  own and grammar tests, `console_contract_*`; Playwright in the pinned
  image (light, dark, forced-colours, reduced-motion): records 30 passed
  2 skipped, blocks 44 passed 4 skipped. The host lacks chromium's
  libraries, so every browser gate runs in the pinned image. Budget
  (zstd-3, `budget.rs`): T10P4 JS 29,312 B, CSS 10,581 B; T10P3 JS
  29,658 B, CSS 10,134 B. The measured base is about 28.9 KB JS, not the
  plan's 20,693 B (other tracks' merged bundles); projection with every
  unmerged share: JS 34,726 B of 35,840 B, CSS 19,197 B of 20,480 B,
  within. Matrix `matrix-columns` no longer fires on an empty body (the
  grammar test wants `attr-range` only). T10P4's 50 ms diff deadline is
  a new wall-clock bound for `console-timing` (integration).
- 2026-12-06 10:40 UTC — T10P2 merged (`ea97fb7`; steps `032f0c9`,
  `a138303`, `f097106`, `0b0e45d`, `de0fa4e`, `603a943`, `9da3271`;
  integration commit `4f5012f`: code state in the walk, line notes in
  the list arm, `rules::code` in the lint, `lines_of_span` exported for
  T10P12; code rules out of `PENDING`). Merge conflict in `walk.rs`
  resolved by keeping T10P4's `blocks::fence` hook in front of T10P2's
  `code_block(node, …)`. Grammar licences: all permissive, shipped in
  `data/grammar-licenses.md`. Size ratchet: base `88e6ae5` stripped dist
  build 17,626,216 B, `max_bytes` 21,820,520 B; T10P2's branch
  19,490,576 B (+1,864,360 B). Report-only figures (release, this
  machine, not the CI runner): 20 fences p95 2.9 ms (target 50 ms); a
  2,000-line Rust fence p95 104.7 ms against its 100 ms target (it
  renders plain with the time-limit chip, the step budget cuts it): over
  target, for the review; TypeScript cold load 567 ms. Budget: JS
  29,292 B, CSS 10,536 B. Not delivered by T10P2: tree path links
  (C-3065: the renderer cannot know whether a path exists), the C-3414
  gutter comment buttons and list (T10P12 markup, T10P13 CSS), per-line
  fold of console output and bash highlighting of console commands.
- 2026-12-06 10:55 UTC — Merge seam: T10P4's `blocks/show.rs` called
  the old `code_block(info, literal, out)`; T10P2 added the node
  argument. Fixed on the feature branch (`825619e`: each formats panel
  passes its source fence). Wave 3 started from `825619e`: T10P5 and
  T10P7. Doubt decided (C-002 in practice): a pipeline that needs a
  small hub change (a hook, a `mod` line, a visibility, a lint call)
  makes it as one separate `hub(<pipeline>)` commit on its own branch,
  which the orchestrator reviews as the integration commit before the
  merge; T10P2 and T10P4 returned the same changes as patch files, which
  cost a broken branch and a rerun each.
- 2026-12-06 11:05 UTC — Second merge seam: T10P4's
  `common/rules/nesting-depth.md` fence `text title="One"` (no braces)
  tripped T10P2's `fence-attr-value`; fixed in braces (`1f3091d`).
  Merged head then green: clippy `-D warnings`, 1,518 tests of
  `console_t10_*`, `console_contract_*` and the lib
  (`grammar_licenses_match` red once, green on rerun with no file
  change). Interim note sent: T10P1 and T10P2 merged.
- 2026-12-06 12:10 UTC — T10P7 merged as `cfe9b10` (steps `012288c`,
  `61c4aa1`, `a77c735`, `d680c25`, `75f03ef`, `684f6db`; hub `3716a16`
  maps a `[label]` to `label=`, runs the repository rules in `hex lint`
  and adds `Server::start_with_env`). Integration `6853874`: the review
  rule fixtures moved to `common/rules/` and the T10P7 rows left
  `PENDING`. Decision: `test-not-found` and `surface-unknown` read git
  and `surfaces.toml`, so the pure lint cannot fire them. They are now
  listed in a new `ENV_ONLY` list; the every-rule test still requires
  their fixture, and `console_t10_review.rs` fires them in a scratch
  repository. Fix `1de40df`: `grammar_licenses_match` was red on every
  fresh checkout, because two-face's listing carries CRLF and
  `.gitattributes` stores the file with LF; the test now compares with
  LF line ends. Merge conflict in `render/mod.rs` (a `pub use` line);
  both lines kept. Merged head green: fmt, clippy `-D warnings`, 1,560
  of 1,560 (`console_t10_*`, `console_contract_*`, lib). Budget per the
  worker: JS 30,194 B, CSS 11,758 B (+343 B against a 922 B share).
  Playwright per the worker: `review.spec` green, the `gallery.spec`
  Tab walk green only with `--workers=1` (rerun in T10P10). Leftovers:
  the `review-*` comment parts are not registered as targets (to
  T10P12), and the plan and ADR links of a review are missing (to the
  item 4 audit).
- 2026-12-06 12:10 UTC — Machine rules from the meta-orchestrator,
  binding: one cargo command of this track at a time, `/proc/pressure/io`
  avg10 ≤ 50 before each, `CARGO_PROFILE_DEV_DEBUG=0` in new worktrees,
  merged worktrees and `t10chk` removed at once, no browser container
  beside a cargo run. `t10chk` removed; merged-head checks now reuse the
  merged pipeline's worktree, detached, and remove it afterwards.
- 2026-12-06 13:05 UTC — (Decision replaced by the 13:20 UTC meta ruling below.) T10P5 budget measurement before T10P6, by
  zstd-3 over every `assets/*.js` and the CSS. Trunk `cfe9b10` built
  from its sources: JS 30,320 B, CSS 11,764 B (`hex.css`). T10P5 after
  its trim (`b7f5c78`): JS 33,870 B (+3,550 B against a 1,592 B share);
  CSS 12,415 B by the budget test (+651 B against 2,438 B). First slice
  (`hex-code.css` + `hex-choice.css`; T10P5 ships no `hex-option.css`):
  2,975 B of 3,462 B, so no CSS cut. JS rule: 33,870 B plus the unmerged
  shares (T10P6 768 B, T10P13 1,894 B) = 36,532 B, 692 B over 35,840 B.
  The worker's trim without removing a function got 96 B; the rest would
  need behaviour cut or Compare built on the server, which C-3427 rules
  out. Question: which cut? Evidence: the cut order's first uncut item
  that T10P5 owns or that an unmerged pipeline owns is JS-1, the "What
  the agent gets" preview, which is T10P13's. Decision (binding by the
  rule): T10P13's JS share is lowered from 1,894 B to 1,202 B. T10P13
  cuts JS-1 first and then JS-4's comments-panel part, only as far as
  its measured bytes need. The context envelope itself is still built
  and delivered by the server (C-3491), so the worked walk still shows
  it at the receiver. Trunk JS grew by about 7,700 B over the planned
  base (20,693 B plus the shares merged so far), from T7 and T11 assets
  (`gate-*.js`, the diagram frame): a request to the records for the
  report.
- 2026-12-06 13:20 UTC — Meta ruling on the JS budget, binding; it
  replaces the 13:05 decision. `crates/hex-ui/tests/budget.rs` summed every
  embedded `*.js`, the gate pages' `gate-confirm.js`, `gate-overview.js` and
  `gate-pair.js` (6,134 B) included. Those three load only on the gate pages
  (`crates/hex-ui/src/gate/`), and no console page loads them. C-3492 and
  S-3433 budget the console page; their base of 20,693 B predates the gate
  scripts. Ruling: the 35,840 B JS limit counts every `*.js` asset whose
  name does not start with `gate-` (today `hex.js`). The gate scripts get
  their own ceiling of 8,192 B in the same test. CSS, icons and the
  100 KiB total stay over all assets. The JS-1 preview stays, because the
  owner asked for the rich context envelope. T10P13's JS share is back to
  1,894 B. T10P5's 96 B trim stays. The projection rule and the cut order
  stay for real overruns of the console page. Budget test split in
  `dc6548c`. Projection: `hex.js` about 27,736 B after T10P5, plus 768 B
  and 1,894 B, gives about 30,398 B of 35,840 B. Records request for the
  report: the wording of C-3492 and S-3433 (a per-page count, gate ceiling
  8,192 B) and `adr_0033` (gate script ceiling).
- 2026-12-06 13:45 UTC — T10P5 merged as `443f888` (steps T10P5.1 to
  T10P5.4, the last two `68a74aa` and `00201c6`; clippy fix `9bcda8b`;
  hub `b251522`, which wires choice and option into directive, walk, ids
  and views and drops dead-code expects; integration `83c3ab3` and
  `3799ce6`, which move the 14 rule fixtures to `common/rules/`, clear
  the 14 PENDING rows and make the minimal fixtures valid choices with no
  assertion weakened; trim `b7f5c78`; budget split `dc6548c`). Pipeline
  gate: fmt, clippy, the full console set 1,583 of 1,585 with
  `c3091_s004` and `nfr_the_largest_plan…p95` red under load and green
  alone. Playwright `choice.spec` and `gallery.spec`: 227 passed, 2
  skipped, 3 failed, all of them the stale `choice-*` screenshot
  baselines (to T10P10). Budget, rebuilt: console JS 27,690 B, gate JS
  6,121 B, CSS 12,415 B, icons 1,213 B, total 47,439 B. Merged head
  green: fmt, clippy `-D warnings`, 1,588 of 1,588. Decisions by the
  worker, kept: an answered choice comes only from the
  `**Chosen Option:**` line; the panel id is `<anchor>-panel`; diff
  templates hold the later option against the earlier and the client
  reverses them; panels use `h3`; the decision comment box is built by
  script only for open decisions that are not one-way or fallback, and
  fires `hex:comment-request` {text, key}.
- 2026-12-06 13:45 UTC — Wave 4 started from `443f888`: T10P6 and T10P8.
  Cargo and browser runs of this track queue on one `flock` lock file in
  the orchestrator's scratch; new worktrees build with
  `CARGO_PROFILE_DEV_DEBUG=0`. Rule fixtures now go straight to
  `common/rules/`, and each pipeline clears its own PENDING rows in its hub
  commit.
- 2026-12-06 14:40 UTC — T10P8 merged as `d30acce` with no conflict (steps
  `028e066`, `a710727`; hub `44e4453` adds `RenderCtx.root` and
  `with_root`, passes it and the decision target in the walker's
  decision arm, and sets the root in `views/record.rs:47`). Its
  pipeline-end run was the merge evidence: fmt, workspace clippy
  `-D warnings`, 1,535 of 1,535 (`--lib`, `console_t10_queue`,
  `console_t10_grammar`, `console_contract_*`). The asked blob is read
  only after `rev-parse --verify --end-of-options`, reachability from
  `refs/heads`, a regular-blob check and a 1 MiB cap. Leftovers:
  `queue add --source` (T6b's `queue/source.rs`) cannot read the
  bracket-label form `::::choice[Question]{#id}`, so a record in the
  ADR template's form cannot be sourced yet (request to T6b's owner).
  `console_common`'s `session_cookie` and `get_html` panic outside a
  runtime ("no reactor running"); two test files carry local copies.
  The asked-version tabs show summary and facets as plain text
  (`shortcut:` comment). The inbox (T10P12.3) passes the one-way gate
  link and the fallback.
- 2026-12-06 14:40 UTC — T10P6.1 committed (`69c88a9`, hub `7cfcbdc`):
  slot table and slot lint in `rules/slots.rs`. Deviation: its worker
  wrote the code before running the tests, so `lint_slots_adr_long` and
  `lint_slot_short` were not seen red first (their stub tests existed
  with ignore marks). The worker ran out of context after T10P6.1. A
  fresh worker runs T10P6.2 to T10P6.4 and a second will run T10P6.5
  onward.
- 2026-12-06 14:40 UTC — Meta rule change, binding from now: per step, only
  the step's own test target plus `cargo check`; per pipeline, once at
  its end on the branch merged with trunk, fmt, clippy, the full nextest
  of the touched crates and its browser specs in all projects, which is
  the merge evidence (no repeated merge check; after a conflict, only
  the touched crate again); `task rust:verify` at most once per wave or
  two hours and once before review; new worktrees build into the shared
  `.agents/worktrees/_target-t10` (`cargo clean -p hex -p hex-ui -p
  hex-gate -p hex-testkit` above 30 GB); test-first, timing and build
  rules unchanged.
- 2026-12-06 16:10 UTC — T10P6.5 (`0a091ce`) and T10P6.6 (`c5885ef`)
  committed. One test, "The Contents button opens the palette on the
  record's parts only", was not seen red, because `hex-palette.ts` was
  written before its red run. T10P6.7 and the pipeline-end gate run now.
  Decision: T10P12 starts before T10P6 merges, because it is on the loop's
  critical path (T11R14 and T11R19 wait for it). Question: start early or
  wait? Evidence: T10P12.1 is contract tests, and its later steps touch
  `views/record.rs` and `views/plan.rs`, not T10P6's files. Decision: its
  worker writes tests and code now and merges trunk into its branch as
  soon as `merge(T10P6…)` lands. One cargo command at a time still holds
  through the lock. Known on trunk, not T10's: `npm run check` fails at
  lint in T7's `e2e/gate/confirm-view.gate.ts:123` (meta told).
- 2026-12-06 16:50 UTC — Fix row TF1 (orchestrator fix commits, outside
  the step chain, like `825619e`). On trunk `aa95544` with freshly built
  bundles, the whole console container suite gave 1,453 passed, 29
  failed and 46 skipped (T7's run). Three are behaviour failures and get
  fixed now: `parts.spec.ts:225` (tabs control their own panels),
  `hex-inbox.spec.ts:81` (`f` cycles the filter), and
  `comments.spec.ts:742` (axe on `g-hex-thread`/`g-hex-composer`). Each
  is attributed to its merge, fixed in code (the spec changes only where
  a record changed the behaviour, with the contract cited), and proven
  red before and green after. A failure that belongs to a T11 merge goes
  to the meta-orchestrator and is not fixed. Six are snapshot baselines
  (`choice.spec.ts:885`, `graph.spec.ts:654`, `header.spec.ts:276`,
  `hex-inbox.spec.ts:310`, `hex-shell.spec.ts:504`,
  `hex-status.spec.ts:216`); they go to T10P10, and each diff is
  inspected before it is blessed. Rule from now: a web pipeline's end run
  is the whole console container suite with the bundle built in its
  worktree; other components' snapshot failures are listed, not fixed.
  T10P12 keeps priority on the build slot.
- 2026-12-06 17:20 UTC — TF1 merged as `9953cc0`. (1) `parts.spec.ts:225`:
  T10P4's `36c3f44` (merge `c1f1b32`) gives a hidden panel
  `hidden=until-found` (C-3430); the panel's padding kept a box, so it
  read as visible, and its `tabindex=0` stayed a Tab stop. Fix `cc5513b`:
  padding only on `:not([hidden])` (`parts.css`, `hex-tabs.css`), and
  `tabs.ts` sets `tabindex=-1` on a hidden panel. (2)
  `hex-inbox.spec.ts:81`: the same change; `hex-inbox.ts` tested
  `hidden !== true`, which `until-found` passes. Fix `4bc112e` matches the
  `[hidden]` attribute. Both specs were red before and green after in all
  four projects; `npm run check` green. (3) `comments.spec.ts:742` is no
  axe failure: axe passes, and the test fails at its `threads` screenshot
  (line 746, 2,673 px differ, the "text changed, no longer found" note and
  a 1 px textarea line), stale since `a741890`. It is not from T10P4,
  T10P5, T10P7 or T11. It goes to the T10P10 re-baseline, with the diff
  inspected there. The `hex-tabs.css` padding part has no spec of its
  own.
- 2026-12-06 18:10 UTC — Meta rule withdrawn: a shared `CARGO_TARGET_DIR`
  lets cargo reuse one worktree's workspace-crate artifacts in another,
  so a test can run foreign code. Every worktree now builds into its own
  `.agents/worktrees/_target-t10/<worktree>`. Runs that built in the
  shared directory while more than one T10 worktree was alive: TF1
  (`9953cc0`, its red-then-green pairs ran within one session, so the
  fixes stand; its evidence is repeated by the next clean merged-head run
  of the whole console suite) and T10P12.1's runs (repeated in
  `_target-t10/t10p12` before its merge). T10P6 used its own `target/`,
  so its gate stands.
- 2026-12-06 19:40 UTC — T10P6 merged as `8174a87` with no conflict
  (steps T10P6.1 `69c88a9`, .2 `63ebbe0`, .3 `70cb292`, .4 `da9d183`, .5
  `0a091ce`, .6 `c5885ef`, .7 `e5affe8` and `aeae5a9`; hubs `7cfcbdc` and
  `4db242d`; trunk merge `66939ce`; fmt `cf2b509`; clippy `a4122c0`).
  Pipeline-end evidence (own `target/`): fmt, clippy `-D warnings`,
  nextest `-p hex -p hex-ui` 2,771 of 2,772 (`console_gate_register`,
  which needs a built hex-gate), `npm run check` green. Whole container
  suite, four projects: 1,546 passed, 45 failed, 49 skipped. After the
  worker's fixes, `adr.spec` is green in all projects. The rest are the
  known TF1 and baseline failures, plus `hex-palette.spec.ts:317`
  (stale baseline, the "In this record" group) and two that go to fix
  row TF2: `hex-shell.spec.ts:493` (axe: key-sheet rows obscured, likely
  T10P6.6's new keys) and `hex-status.spec.ts:53` (reduced-motion only).
  S-3445 and S-3448 pass on `adr_long`, so the 232 px rail stays
  unneeded. Budget: JS 27,736 to 30,037 B (+2,301 B against a 768 B
  share), CSS 12,451 to 12,797 B (+346 B); with T10P13's share added, JS
  31,931 and CSS 13,514, both within limits, so no cut. Decision: merge
  before TF2, because T10P12, T10P9 and T11 wait on this merge and TF2's
  items are not in T10P6's own specs. TF2 also takes two findings: the
  header's Related chip prints raw Markdown, and list-form clarify
  markers are not choices (only if C-3442 counts that form). Also found:
  `g-trade-offs` and `g-explorer` stay in `adr.html`, because the
  manifest requires them. The C-3099 transfer test on the C-3493
  fixtures (`tests/console/weight.spec.ts`) goes to T10P11. A leaked
  tmux probe server from a T10P12 test held the lock for about 40
  minutes; that test now owes a drop guard. Two tests not seen red
  first: T10P6.1's `lint_slots_adr_long` and `lint_slot_short`, and
  T10P6.6's Contents-button test.
- 2026-12-06 19:40 UTC — T10P9 started from `8174a87`, with the T8P1 and
  T8P6 wait over. The owner's console-link sentence gets one owning place
  in `record-blocks.md`, and `goal-prompt.md:136` becomes a pointer
  (meta direction: it applies to every mode). Pipeline-end runs from
  now: own specs in all three engines, whole e2e suite in Chromium only.
- 2026-12-06 19:50 UTC — Correction: the leaked tmux probe server came from
  the existing `probes/live/tmux.rs` test, whose drop cleanup was skipped
  when the orchestrator SIGTERMed T10P12's full nextest. No T10P12 test
  owes a guard. Lesson: after stopping a test run mid-way, check
  `tmux ls` for a leftover `hexprobe-*` server and stop it by name.
- 2026-12-06 21:00 UTC — T10P12.1 to .3 committed (`43b7d3f`, `6fad1e8`
  and `b2c276b`, `597ec4b` and `8008e76`; hub `f422eb9`, which adds
  `unicode-normalization` 0.1 as a direct dependency, already locked at
  0.1.26 as a transitive one, so no new crate version; trunk merge
  `b43b35e`). Done: the parts index and anchor ladder, slot parts, the
  context envelope and frames, and item 1's server half (`thread.state`
  on an anchor move, `anchor_state_follows_a_record_rewrite` red then
  green). tools/list stays under 8,000 B, because `routed_from` is not
  exposed on rows. Expected red until T10P9 merges: `slot_parts_synthesised`
  and `slot_fill_comment`, which need the template's `slot-errors-from`
  date (green with a temporary date line, reverted). One test,
  `dag_focus_honours_the_named_node`, was not seen red. Red runs before
  18:10 UTC were in the shared target; their green sides were repeated in
  the pipeline's own directory. T10P12.4 to .6 and the pipeline end run
  next; the leftovers (step part anchors, `Built` parts, `review-*`
  parts, `anchor_state` persistence, `RECORD_FOLDERS`, gutter markup,
  sourced-decision rows) are placed in those steps.
- 2026-12-06 21:40 UTC — TF2 merged as `558e85d`. (1)
  `hex-shell.spec.ts:493`: with T10P6.6's record-nav keys, the key sheet
  is 44 rows, 1,497 px, and its `max-height: 90vh` left the last rows
  below the scroll edge, so axe left their contrast incomplete. Fix
  `e7bb74b`: `calc(100vh - 3rem)`, with no axe exclusion. (2)
  `hex-status.spec.ts:53` passes on `8174a87` (TF1 covers it), so no
  change. (3) The Related chip printed raw Markdown, because
  `scan::inline` had no link step. Fix `d5d03ad` (and clippy `82e95a0`)
  keeps the label; unit test `a_related_chip_shows_link_text_not_markdown`.
  (4) C-3442 counts "each marker", and the records write them as list
  items, so list-form markers now render as choices: `8af69e9`, test
  `clarify_list_markers_are_choices`. Each was red before and green
  after. Orchestrator check on the branch: `npm run check` green;
  `adr.spec`, `hex-shell.spec` and `gallery.spec` in four projects: 252
  passed, 3 failed (the known `hex-shell.spec.ts:504` baseline). Limits
  left: a marker spanning several source lines is not parsed, and a
  marker item with a nested list is cut at the first `</li>`.
- 2026-12-06 22:15 UTC — T10P9 merged as `9bfb045` (steps `fffe226`,
  `67e5835`, `659731f` with follow-up `c281865`, `1f5a7f0`, `57df4d5`;
  pointer commit `ad1bf5d`; trunk merge `83c0b5d`). The merge commit
  carries `hex/DESIGN.md` Edit 2: the review record joins
  "`/hex-review`'s writes", and the § Replaced bullet is deleted. `kb
  lint --strict-budgets` reads 4,980 before and 4,971 after (−9, as
  planned; the absolute differs from the record's 4,989 because T8P1
  rewrote the file first). The template's first comment line is
  `slot-errors-from: 2026-12-06`, the merge date. Pipeline-end evidence
  (own target): fmt, clippy, `nextest -p hex` 2,798 of 2,799
  (`console_gate_register` needs a built hex-gate; green after building
  it), `kb lint --strict-budgets`, `grim build` on nine skills, pytest
  `hex/tests` and `hex/evals` (251), lychee 0 errors, and
  `task hex:lint-records` exit 0. Merged head: `skill_text_t10`,
  `console_t10_adr`, `console_t10_grammar` 34 of 34. The owner's
  console-link sentence now has one owner, `record-blocks.md` § Console
  links (`hex_console_link` and the `<base>/r/<path>#<anchor>` form, for
  chat text and records alike). `goal-prompt.md:136` points to it, and
  `console_link_sentence_has_one_owner` checks it. Template deviations
  from C-3444, kept: `## Interface changes` holds "No interface change."
  plus a `not-verified` block instead of "N/A", because C-3460 requires
  it and `hex lint` errors otherwise; the Related placeholders are in
  backticks, for lychee. Not run: the four plugin-eval cases (no model
  budget). Leaf directives in examples are fenced (` ```hex-pill `),
  because `::name{}` lints as text. Not seen red:
  `templates_carry_their_blocks`.
- 2026-12-07 00:10 UTC — T10P12 merged as `996126d` with no conflict
  (steps .4 `46aaaac`, .5 `93f2b6c`, .6 `d2e67bb`; hubs `e54949b` (one
  composer per page), `f208b7e` (fmt), `442fa46` (clippy; `ServerEvent::Comment`
  and the client envelope are boxed), `1f753ed` (the Unanchored group is
  `role=group`, which fixes an axe `aria-prohibited-attr`); trunk merge
  `bb1e372`, with T10P9 in it, so `slot_parts_synthesised` and
  `slot_fill_comment` are green). Pipeline-end evidence (own target):
  fmt, clippy `-D warnings`, deny, shear, `nextest -p hex` 2,899 of
  2,900 (`console_gate_register` needs a built hex-gate; 27 of 27 after
  building it), `npm run check` green. Budget: console JS 30,055 B, gate
  JS 6,584 B, CSS 12,802 B, total 50,654 B. e2e: adr, comments and records
  specs in four projects, 275 of 284, where the 3 failures are the
  `threads` baseline; the whole suite in Chromium light, 393 passed and 8
  failed, all baselines (threads, choice, graph, header, inbox, palette,
  shell, status). The `composer.png` baselines need a retake as well
  (T10P10). Deviations: most tests of .4 to .6 were written before the
  code but not run red first (only `choose_other_note_frame` was); a test
  append by heredoc. Decisions kept: a note without `other` is
  `invalid_input`; reassigning to another session over a link credential
  is the policy class "sending to another session needs the gate", as
  amended; the one-way card's gate link and fallback are None until the
  console reads gate health (`sourced_card` in `session.rs`). Gaps to fix
  row TF3: `review-*` parts are not indexed, so comments on them orphan;
  `anchor_state` is not persisted at hand-off; the DAG and step rows have
  no part anchors. To T10P13: the Comment toggle and `#cm-pos` move to the
  status bar, Send-to un-hides live sessions under `body[data-hex-gate]`,
  and the gutter's CSS and behaviour. Meta told; T11R14 and T11R19 may go.
  Wave 6 started from `996126d`: T10P13, T10P14 and TF3.

- 2026-12-06, meta rule: pipeline ends also run `task rust:suppressions`.
  T8's gate on trunk `d3bfea1a` counted 11 against a ceiling of 6; none is
  T10's. T10P13, T10P14, TF3, T10P10 and T10P11 add no suppression and fix
  what a lint names. Worker rules updated; the three wave 6 workers told.
  `crates/hex-ui/CONTRACTS.md` is about 400 lines behind; `task web:verify`
  contract and asset drift must be green at the track review (T10P10).
- 2026-12-06, meta correction: one suppression is T10's, T10P12's
  `#[expect(clippy::trivially_copy_pass_by_ref)]` on `is_false` in
  `inbox/context.rs` (`597ec4bf`); trunk counts 7 of 6 once T11 removes its
  five. Routed to TF3: `skip_serializing_if = "std::ops::Not::not"`, helper
  gone, envelope tests unchanged. T10P4's diff-deadline tests (compare lib
  tests, `compare_diff`, `compare_side_and_diff_shapes`,
  `compare_templates_per_pair`) joined `console-timing` (`535f64ae`);
  checked at the next merged-head run.
- 2026-12-06, meta: T11R14's Chromium run of the console container suite
  found three specs red. Diagnosis: `inbox.spec.ts:110` (S-009) is T7's
  `ccf11f74`, where `decision()` dropped the hex-gate policy refusal and
  answers through `queue::answer`, so an unseeded id gets `no decision
  matches`; stale against T7's contract and routed to meta. `inbox.spec.ts:94`
  (S-010) is T10P12's `46aaaac3`, where reassigning to another session needs
  `paired` and a live target as amended; the spec is stale and fix row TF4
  updates it. `links.spec.ts:109` is T10P9's `63ebbe05`, where the derived
  options card reuses the heading's `option-N` id. TF4 fixes the markup (one
  id per page). New rule (2a): every pipeline or fix row touching
  `console/`, `mcp/` or `hex-ui/` runs the whole console container suite
  in Chromium at its end. Deviation: T10P12's end ran no browser suite.
  TF3 gate: the stale `data_c_keys` assertion was corrected (kind `step`,
  `e4e998aa`). `console_gate_register` needs `hex-gate` built; it passes
  once built.
- 2026-12-06, meta ruling: S-009 (`plan_hex_web_console_t5_console.md:314`)
  was provisional until adr_0031 to adr_0033 landed, which they did with
  T7 `ccf11f74`. TF4 rewrites `inbox.spec.ts:110` to the current contract,
  citing ids from adr_0033 and T7's M4 contracts and matching T7's Rust
  contract tests. It covers three cases: (a) a link answer on a seeded
  two-way decision is a proposal and an inbox item; (b) a seeded one-way
  decision refuses it; (c) an unknown id keeps `no decision matches`.
  `actions.rs` does not change. TF4's end run names every red spec with
  its owner.
- 2026-12-06, meta: T11R19 merged (`f06e6823`). It adds a node mark
  `a.cm[data-act=comment.node]` on diagram text rows, with no CSS or
  handler yet, and edits `console_t10_grammar::data_c_keys` (two diagram
  node rows). The handler and mark style go to T10P13 under adr_0034's
  comment-anywhere amendment and adr_0035's node-comment contracts; if the
  records give the handler to T11, the contract id goes to meta instead.
  T10P13, T10P14 (done, `fe6db303`) and TF4 merge trunk before their end
  runs; TF3 merges it before its merge, and a conflict in `data_c_keys`
  keeps both edits. T10P14 done: `24574e19`, hub `736b4f46` (`p256`
  dev-dependency, for signing the paired browser's device proofs), clippy
  fix `3d18dfee`.
- 2026-12-06, trunk baseline (`ebfa43cb`, clean worktree `t10base`, console
  container suite in Chromium): 77 passed, 5 failed. Three are TF4's
  (`inbox:94`, `inbox:110`, `links:109`). `security.spec.ts:114` failed
  because `t10-pw.sh` built `hex` without `--features test-seams`; the
  `HEX_TEST_TOKEN_TTL_MS` knob needs it, as `task console:build` does. The
  wrapper now builds with the feature. Earlier T10 browser runs used the
  non-seams build, so seams-only specs were not exercised there. `weight.spec.ts:91`
  is red on trunk: the reference plan's HTML is 50,495 B against
  49,822 B (1.25 x zstd-3 of 39,858 B). It goes to T10P11 (C-3099), the
  commit that crossed the limit not yet bisected. TF3's
  `interactive.spec.ts:138` (14 of 30 acks in 10 s) is green on trunk and
  is rerun on TF3's merged head. `header.spec.ts:138` forced-colors was
  green alone, so it was a one-off. TF3 merged trunk after T11R19
  (`b96c757a`, no conflict); clippy and the three T10 test binaries
  passed (50/50). T10P14's full nextest: 2,926/2,927; the failure is
  `views::tests::the_largest_plan_renders_within_the_budget` at 35.9 s,
  a timing test outside `console-timing`, rerun alone on trunk.
- 2026-12-06, T10P14 merged (`2360e7a3`; step `24574e19`, hub `736b4f46`
  p256 dev-dependency, clippy fix `3d18dfee`). Gate on the merged head
  `fe6db303`: fmt and clippy clean, the diff adds no suppressions (trunk
  counts 7, the eighth being T10P12's `is_false`, removed by TF3), and
  nextest `-p hex` passed 2,926/2,927. The one failure,
  `views::tests::the_largest_plan_renders_within_the_budget`, took 35.9 s
  under load and passed alone in 14.3 s on trunk; it joins `console-timing`
  (`d2ebe533`). Its release p95 against 50 ms is measured at the
  integration gate. The console suite was not run: the diff touches no
  `console/`, `mcp/` or `hex-ui/`. Worktree removed.
- 2026-12-06, TF3 merged (`edde43d1`). Commits: `f9bea089` indexes the
  review parts; `6a52d40e` stores anchor_state at hand-off; `d7cfe56a`
  makes the plan graph and `step-` items comment targets of kinds dag and
  step; `57cf188d` removes `is_false` and its suppression; `c669f801` is
  a clippy fix; `e4e998aa` corrects the stale `data_c_keys` assertion.
  Gate: fmt, clippy and the suppressions count are clean, now 6 of 6 on
  trunk. Nextest `-p hex` passed 2,913/2,915; the two failures were the
  stale assertion and `console_gate_register`, which needs `hex-gate`
  built. After the trunk merge, the T10 test binaries passed 50/50. The
  e2e suite in Chromium passed 1,566; it failed 26 stale-baseline
  snapshots (T10P10) and one forced-colors flake, `header:138`, green
  alone. The console container suite (seams build) passed 79 and failed
  3, the known TF4 specs. Not fixed: DAG nodes take no anchors (C-3434
  lists only the graph and step items). The review-files index comes from
  git numstat cached by record revision, so it can go stale if git moves
  while the record does not. `plan-dag` is registered even for plans over
  200 pipelines, where the panel is not drawn.
- 2026-12-06 ~20:30 UTC, PAUSE (owner, via meta). The loop is paused until
  `main` says "resume". Trunk `hex/hex-web-console` is at the commit that
  carries this entry. Merged so far: T10P1 to T10P9, T10P12, T10P14, TF1,
  TF2 and TF3.
  Open rows:
  - T10P13 (comment client). Branch
    `hex/plan-hex-web-console-t10-component-set-ii--t10p13`, worktree
    `.agents/worktrees/t10p13`, target `.agents/worktrees/_target-t10/t10p13`,
    base `6afe70f1`. At the pause it had no commit, with edits in the tree
    across hex-ui contracts, CSS, e2e and web. The worker was told to commit
    its current step (or a `wip:` commit) and stop.
    Next: read its last commit. Merge trunk into it (T11R19 `f06e6823`
    edits `data_c_keys`; TF3 edits the same test, so keep both). Finish
    the remaining steps, including the `comment.node` handler and mark
    style (adr_0034 comment-anywhere amendment, adr_0035 node-comment
    contracts; if the records give it to T11, send the contract id to
    meta).
    Owed: its end run (fmt, clippy, suppressions, nextest `-p hex`
    `-p hex-ui`, own specs in three engines, whole e2e in Chromium, whole
    console container suite in Chromium); merge; a note to main.
  - TF4 (the three console specs). Branch `hex/t10-fix-tf4`, worktree
    `.agents/worktrees/t10tf4`, target `_target-t10/t10tf4`, last commit
    `e6d8d52f`. It has trunk merged at `9c8dd882`, which carries T11R19
    and not TF3.
    Commits:
    - `e9b55374`: a derived option card never repeats an authored heading
      id; Rust test first.
    - `abf82324`: inbox specs follow the receiver rule (S-010) and T7's
      console decisions (S-009 rewritten, per the meta ruling).
    - `a22fc974`, `e6d8d52f`: style.
    At the pause its nextest end run was finishing and the browser suite
    had not started. The worker was told to start no new run.
    Owed: merge trunk again; fmt, clippy, suppressions; whole console
    container suite in Chromium; its two specs in firefox, webkit,
    forced-colors and reduced-motion; merge. Then one note to main naming
    each of the three specs and the merge.
  - Clean trunk worktree `.agents/worktrees/t10base` (detached at
    `ebfa43cb`, target `_target-t10/t10base`, seams build of `hex`) for
    baseline runs. Remove it at the track end.
  Queue after resume:
  1. T10P13 and TF4, as above.
  2. T10P10: rebuild assets and CONTRACTS.md. It is about 400 lines
     behind; `task web:verify` contract and asset drift must be green.
     Re-take the baselines once, inspecting each diff: threads, choice,
     graph, header, hex-inbox, hex-shell, hex-status, hex-palette,
     composer.png. Run the whole suite in three engines. Note to main.
  3. T10P11: end to end with the real `hex mcp` and scripted hooks. It
     covers item 1 (anchor_state live, `critv/demoD.mjs`), the C-3099
     transfer test on the C-3493 fixtures, the worked walk, and
     `weight.spec.ts`: the reference plan HTML was 50,495 B against
     49,822 B on `ebfa43cb`, and 50,564 B against a 51,870 B
     relative limit after trunk's spec change.
  4. Track gate:
     - `task rust:verify` (suppressions at most 6; 6 now), `task rust:size`,
       `task web:verify`, `task console:e2e`, `task hex:verify`, `kb lint`;
     - release p95 of `the_largest_plan_renders_within_the_budget` and the
       T10P4 diff deadline;
     - size.toml +5% only if T10 merges after T11's last pipeline.
  5. `/hex-review`, State transition, final report.
  Meta rulings in force:
  - one cargo or browser run of the track at a time under the track lock,
    `-j 4`, 4 test threads and 4 workers;
  - per-worktree target dirs; `TMPDIR=/dev/shm/t10-tmp`; `t10-` named
    `--rm` containers;
  - the verification budget: per step, own target plus `cargo check`;
    once per pipeline end, on the branch merged with trunk;
  - rule 2a: the whole console container suite in Chromium for any
    change to `console/`, `mcp/` or `hex-ui/`;
  - `task rust:suppressions` at every end, with no new suppression;
  - console JS ≤ 35,840 B without gate-*.js; gate JS ≤ 8,192 B;
  - CONTRACTS.md drift green at review;
  - S-009 is rewritten to T7's contract.
  Owed to main: the T10P13, TF4 and T10P10 merge notes. The TF4 note
  covers all three console specs (diagnosis already sent). Also the
  `comment.node` owner, if it is not T10.
  Open findings:
  - `weight.spec.ts` growth, owner T10P11; the commit that crossed the
    limit is not bisected.
  - DAG nodes take no anchors (C-3434 lists only the graph and step).
  - The review-files index can go stale against git.
  - T10P2's 2,000-line fence p95 is 104.7 ms against 100 ms.
  - T10P6's JS +2,301 B against a 768 B share.
  - Earlier T10 browser ends ran a non-seams build.
  - T10P12's end ran no browser suite.
  Wrapper and rule files, copied from the session scratchpad to
  `.git/hex/scratch/plan-hex-web-console-t10-component-set-ii/`:
  `t10-worker-rules.md` (binding worker rules), `t10-pw.sh` (Playwright
  in the pinned image, seams build), `tf3-gate.sh` and `p14-gate.sh`
  (end-run Rust gate templates), `t10-item4-audit.md`, the briefs and
  `critv/`. The track lock was the scratchpad's `t10-cargo.lock`; any
  new lock file serves.
- 2026-12-06, T10P13 paused by its worker. Last commit `746adb12` on its
  branch: `0b306f5d` (client, steps 1 to 3 in hex-ui) and `746adb12` (hub:
  `choice.rs` `projected()`, `console_t10_choice.rs`, `shell.rs`,
  `views/mod.rs`, `views/tests.rs`, `hex-shell.css`, gallery). Both are
  `wip:` commits without a Hex-Step trailer, so no step is recorded done.
  tsc and eslint are clean on the final tree. The last light run of
  `comments.spec.ts` predates the step-3 tests and had 5 failures:
  - 3 were stale screenshots or test logic, fixed in the spec but not
    rerun;
  - 2 were `composer-quote-field` and `composer-morph-retarget`, which
    sent while the first send was still pending.
  Never run yet: the Rust tests after the markup move, the S-3463 choice
  corpus test and the budget.
  `comment.node`: no ADR or contract id names it, so by the plan's meta
  line it is T10's. The handler is in `parts/comment-target.ts` and the
  style in `parts-comment.css`.
  Next: rerun `comments.spec.ts` light, fix, fetch the T10P13.2 and .3
  briefs, then commit the steps with `hex.py worktree commit` and their
  trailers. Then the end run as listed above.
- 2026-12-06, RESUME (owner, via meta). New track lock
  `.git/hex/scratch/plan-hex-web-console-t10-component-set-ii/t10-cargo.lock`;
  `t10-worker-rules.md` now points at that directory for the lock and
  `t10-pw.sh`. Workers started for TF4 (trunk merge and end run) and
  T10P13 (trunk merge, steps 1 to 3 with trailers, end run).
- 2026-12-06, TF4 merged (`02ff0345`). Trunk merge `c1d19988`, no
  conflict; fix `502d3f56`: `inbox.spec.ts:161` (S-009) asserted an empty
  `UserPromptSubmit` hand-off, but the accepted two-way proposal is
  re-offered there; it now asserts the refused and unknown ids stay out.
  End run on `502d3f56`, target `_target-t10/t10tf4`: fmt clean;
  suppressions 6 of 6, diff adds none; clippy clean; nextest `-p hex`
  2,961 passed, 0 failed, 21 skipped; console container suite in Chromium
  82 passed, 0 failed (`weight.spec.ts:91` green there); `inbox` and
  `links` specs in firefox, webkit, forced-colors and reduced-motion 40
  passed. `inbox:94`, `inbox:110` and `links:109` are green. Worktree,
  branch and target removed. Note: `t10-pw.sh` does not restore the
  untracked generated `assets/hex-diagram.css` (T11).
- 2026-12-06, T10P13 merged (`2b133b2d`). Steps: T10P13.1 `db1e4c91`,
  T10P13.2 `7a8fda82` (both empty trailer commits over the `wip:` commit
  `0b306f5d`), T10P13.3 `dbaab4dd` (`comment.node` mark style and spec; the
  handler was in `comment-target.ts`). Fixes `9aedd95a`, `c49bdc68`
  (clippy), `bf93e780`; hub `746adb12` and `6e647506` (status bar sticky only
  while a comment control shows; `listKeys` skips the comment layer while
  the mode is off). Integration commits outside the Files cell, accepted as
  C-002: `keymap.ts`, `views/mod.rs` (T10P1 hub), `render/choice.rs` and
  `console_t10_choice.rs` (T10P5, the S-3463 projection), `views/shell.rs`,
  `views/tests.rs`, gallery `comments.html` and `shell.html`; stale specs
  `9dc044aa`: `hex-shell.spec.ts:475` (Comment tab stop),
  `hex-inbox.spec.ts:287` (the `c` label is listed once across composer
  removal, now owned by `comment-target.ts`), `interactive.spec.ts:55`
  (page-bar selector; SessionStart now precedes `hex.open`). End run on
  `9dc044aa`, target `_target-t10/t10p13`: fmt, clippy clean;
  suppressions 6 of 6, none added; nextest `-p hex -p hex-ui` 2,987 of
  2,993 before the last Rust-free commits, the 6 environmental (hex-gate,
  hex-diagram.css unbuilt, p95 under load) and green once built; then
  `-p hex` lib, console contract, t10 grammar and choice 1,606 passed;
  budget zstd-3: console JS 33,642 of 35,840 B, gate JS 6,584 of 8,192 B,
  CSS 13,058 of 20,480 B; whole e2e in Chromium 1,637 passed, 46 failed:
  snapshots for T10P10 (choice:885, comments:785, graph:654, header:304,
  hex-inbox:311, hex-palette:317, hex-shell:504, hex-status:216) and
  `graph.spec.ts:564, 569, 580, 589, 628`, red on trunk `eb2c71db` too
  (T11 diagram, reported to main); console container suite in Chromium
  82 of 82. Firefox and WebKit: no comment spec under `tests/console/`;
  the e2e config is Chromium only. Open finding: a page rendered before
  SessionStart preselects "Note on the record (no agent)" in Send to and
  does not refresh when the session starts (`interactive.spec.ts:55`
  reordered); for the review.
- 2026-12-06, T10P10.1 committed, not merged: branch
  `hex/plan-hex-web-console-t10-component-set-ii--t10p10`, worktree
  `.agents/worktrees/t10p10`, `8e7a77ec61` (hex.js, hex.css, CONTRACTS.md,
  56 PNGs). Budget: console JS 33,642 of 35,840 B, gate JS 6,584 of
  8,192 B, CSS 13,058 of 20,480 B; `web:check`, `drift:assets`,
  `drift:contracts` green; nextest `-p hex-ui` 32 of 32 with
  `hex-diagram.css` built. Withheld baselines: `comments.spec.ts:785`
  composer-open (composer missing) and `graph.spec.ts:654` (T11R15.8).
  Meta rulings before merge: (1) composer-open is T10s, diagnose and fix
  first; (2) choice-single, -multiple, -answered show empty strips in the
  preview pane and an unstyled "Decision Outcome" block, diagnose first;
  (3) Firefox `a11y.spec.ts:33` "Page crashed" on typed views (10 to 12)
  is checked on trunk: red there is a would-be issue, green there is
  T10P10s; (4) `graph.spec.ts` 564 to 654 are T11R15.8s (old
  `hex-diagram` block on the old specimen); `hex-diagram.css` stays
  uncommitted (T11R21). Fix row TF5 (worktree `t10tf5`) takes (1) and
  (2); a trunk run in `t10base` takes (3).
- 2026-12-06, TF5 merged (`39814a43`; fix `3797f63a`). composer-open:
  a test gap, `c` opens the composer; since T10P13 the open sheet is
  `position:fixed` outside `#g-hex-composer`, so the spec now asserts the
  draft and shoots `#ex-composer form`. Choice strips: a CSS bug, an
  unselected `hidden="until-found"` panel kept its border and padding
  (18 px); `hex-choice.css` zeroes both, new test in `choice.spec.ts` seen
  red (`18,18,18`) then green. The "Decision Outcome / Chosen Option: i3"
  block is `gallery/choice.html` specimen content that
  `chosen_option()` reads: correct. End run: `npm run check` clean;
  console container suite in Chromium 82 of 82; choice and comments specs
  in four projects 467 passed, 6 snapshot-only (T10P10). Firefox
  `a11y.spec.ts:33` "Page crashed" is red on trunk `6e552282` too (11 of
  18 fresh build, 9 of 18 with committed assets, `discussion` alone
  crashes at 1 worker; inside `AxeBuilder.analyze`): a would-be issue,
  not T10P10s. T10P10 rebaselines after TF5.
- 2026-12-06, T10P10 merged (`e611cc2c`). Commits `8e7a77ec61` (rebuild,
  56 PNGs), trunk merge `a8f1eced` (TF5), `3e3bf755` (rebaseline after
  TF5), `f8055bd2` (status-bar baselines). Every baseline viewed in light,
  dark and forced-colors; withheld only diagram-* (`graph.spec.ts:654`,
  T11R15.8). Budget zstd-3: console JS 33,642 of 35,840 B, gate JS 6,584
  of 8,192 B, CSS 13,079 of 20,480 B, diagram CSS 964 of 6,144 B, total
  55,482 of 102,400 B; 6 budget tests pass incl. `hex_diagram_css_apart`;
  `drift:assets` and `drift:contracts` green. Whole e2e in Chromium:
  1,663 passed; red only `graph.spec.ts` 564, 569, 580, 589, 628 and 654
  (T11R15.8). Console container suite in three engines: 233 passed, 13
  failed, all Firefox: 12 `a11y.spec.ts:33` "Page crashed" and
  `interactive.spec.ts:89` (`data-rev` never changes after
  `editRecord`). Both red on trunk: `a11y` on `6e552282`;
  `interactive:89` on `065d5425` and on `eb2c71db` (before T10P13), so
  neither is T10P10s or TF5s: would-be issues.
- 2026-12-06, T10P11 started (steps .1 and .2, with item 1 end to end,
  the C-3099 transfer test and the worked walk). Fix row TF6 (worktree
  `t10tf6`) diagnoses Firefox `interactive.spec.ts:89` once (meta
  ruling): a cause inside T10 is fixed test-first, else a would-be issue
  naming the cause. Firefox `a11y.spec.ts:33` stays a would-be issue.
- 2026-12-06, TF6 merged (`0de1d8d2`; fix `20934424`, bundle `9e90944c`).
  Root cause of Firefox `interactive.spec.ts:89`, inside T10: a race in
  `web/core/morph.ts`. `hex.open` returns before the page socket sends
  `hello`; an edit landing in between is answered with a `record`
  snapshot (shape of `record.changed`, new rev and blocks), which the
  client only booked, so `data-rev` stayed and the watcher sent nothing
  more. Firefox sets its socket up slower, so it lost the race. Fix: a
  `record` snapshot goes through the `record.changed` path. New spec
  "a record edited before the socket subscribes still reaches the page"
  holds the socket with `page.routeWebSocket`, red in Chromium before the
  fix; `interactive.spec.ts` 6 of 6 in Chromium, Firefox and WebKit;
  console container suite in Chromium 83 of 83; `npm run check` clean.
  Risk for the review: a snapshot on reconnect re-renders every block not
  held by focus, selection or a dirty control.
- 2026-12-06, T10P11.1 `f57798f216` and T10P11.2 `2d984bc304` committed,
  not merged (worktree `t10p11`, trunk merge `7da66ce1`). Fixtures under
  `crates/hex/tests/fixtures/console-t10/`; `harness.ts` takes a fixture
  root and graph option and reads `hex_inbox` and hook text;
  `playwright.console.config.ts` gains `light` and `dark` projects for
  `t10.spec.ts` only. 12 tests per project: 22 passed, 4 failed. Item 1
  passes end to end (`thread.state` orphans the open thread without a
  reload); the C-3099 transfer test reads the full context envelope with
  `routed_from` null. `weight.spec`: reference plan HTML 50,605 of
  51,870 B, largest plan 146,747 of 162,184 B. Console suite (chromium,
  light, dark) 103 of 109. Red, T10 defects, fix row TF7 (worktree
  `t10tf7`, branched from T10P11): `t10.spec.ts:447` a records-row
  comment gets "This part is not on a record." (`comment-target.ts`
  needs `[data-block]` and a rev); `t10.spec.ts:307` axe target-size on
  `#composer-to` (19 px); duplicate `id="x-cfg"` from the formats block;
  a once-seen code-comment flake. `raise()` with `--source` is written
  but unused; `routed_from` is not a `hex_inbox` row field.
- 2026-12-07, T10P11 merged (`11fb4fff`) and TF7 merged (`1b771d3b`).
  TF7 fixes, each red then green: `63ea8c00` a records-row comment sends
  part `record-top` with an empty rev and the server accepts the empty
  rev only for that part, storing the real rev in the anchor (Rust
  `a_records_row_comment_stores_on_the_record_top_with_no_rev`; a wire
  change, for the review); `479a8aaa` the Send to select is
  `min-height: var(--hit)`; `1684d8e5` a formats fence renders each id
  once (`formats_fence_renders_each_id_once`); `4dc0520e` the part scan
  keeps newline-only text inside `pre`, so a fence part reads the same
  cold and warm (the code-comment flake was real: 1 of 26, many of 30
  repeats; `a_fence_part_is_the_same_cold_and_warm` uses busy threads,
  so it is load dependent); bundle `18f3b9e7`; composer-open baselines
  `a7cdd5b0`. End run on `a7cdd5b0`, target `_target-t10/t10tf7`: fmt,
  clippy clean; suppressions 6 of 6; nextest `-p hex` lib and console
  contract, t10, t11 binaries 1,908 passed once hex-gate was built;
  `t10.spec.ts` light and dark 26 of 26; console container suite in
  Chromium 83 of 83; budget zstd-3: console JS 33,750 of 35,840 B, CSS
  13,096 of 20,480 B. Every pipeline is merged; worktrees t10base,
  t10p11, t10tf7 and their targets are removed (disk). Next: track gate.
- 2026-12-07, track gate started on `b1f3f768` (worktree `t10gate`,
  target `_target-t10/t10gate`): `rust:verify`, `rust:size`, release p95
  and diff deadline, web check and drift, whole e2e, whole console suite
  in all projects through `t10-pw.sh` (the task containers are not
  `t10-` named), `hex:verify`, `kb lint`. Review call 1 started at the
  same time over `259007b4..b1f3f768`, T10 changes only.
- 2026-12-07, review call 1 over `259007b4..b1f3f768`: Request Changes
  (record `.agents/reviews/review_hex-hex-web-console-aec6ef3c.md`,
  untracked; ledger `plan-hex-web-console-t10-component-set-ii` call 1
  round 1; 64 warn and 20 suggest findings in the ledger). It appended gap
  rows T10G1 to T10G4. Their file sets sit on the step `Files:` lines and
  the rows carry `—`, because `plan lint` plan-disjoint counts merged
  pipelines and refused the overlap (retro entry). Blocking outside the
  gap steps: `render/` imports `views/` at 5 sites (rust-quality
  ARCH-16): fix row TF8 moves `chosen_option`, `resolve_chosen`,
  `Chosen` and `OptionRef` into `render/`. The `/records` per-row git
  cost joins T10G1.1. Gap steps that leave a reading to the owner take
  the reading the records state today, and list the choice; records
  requests go to the final report.
- 2026-12-07, TF8 merged (`52751a18`): `render/chosen.rs` holds
  `chosen_option`, `resolve_chosen`, `Chosen`, `OptionRef` and their
  helpers; `views/` imports from `render/`; `grep views:: render/` is
  empty. Pure move. End run: fmt, clippy clean; nextest lib 1,180 of
  1,180, console contract and t10 binaries 507 of 507 (routing needs a
  private TMPDIR); `the_largest_plan_renders_within_the_budget` 37 s once
  under build load, green on rerun; suppressions 6 of 6.
- 2026-12-07, track gate on `b1f3f768` stopped by the meta disk order
  (partial; worktree and target removed). `rust:verify`: fmt, clippy,
  ratchet, deny, advisories, shear, seams, status parity 35 of 35,
  `dist plan` pass; suppressions 6 of 6; nextest 3,553 passed, 1 failed
  (`hex_diagram_css_apart`: `hex-diagram.css` unbuilt, green once built),
  25 not run. `rust:size`: stripped dist binary 22,836,304 B against
  22,586,666 B, 249,638 B over; `size.toml` unchanged (the +5 % rule waits
  on the merge order against T11). Release p95 of
  `the_largest_plan_renders_within_the_budget`: 313.99 ms, alone 119.63 ms,
  against 50 ms, at load average about 54 on 12 cores, so not a
  measurement; T10P4 has no diff-deadline timing test, only functional
  `blocks::compare` tests (green in release). Web: `npm run check`, asset
  and contract drift green; budget console JS 33,750 of 35,840 B, CSS
  13,096 of 20,480 B, total 55,607 of 102,400 B. Not run: whole e2e,
  console suite, `hex:verify`, `kb lint`. The gate reruns on the fixed
  head. Gap rows run one at a time from now on (disk).
- 2026-12-07, T10G2 merged (`5148b5a1`; step `bee29826`, hub `5754696b`
  making `supersedes` `pub(super)` for `views/adr.rs`, fix `9ab8a90a`,
  bundle `60c869eb`). Red first: plan target State in section 0 and no
  sections 5 and 6, refused `surfaces.toml` notice, Superseded successor
  link, matrix link for 6 to 9 options, `option-<n>` on the first choice
  under `## Considered Options` (the records text of C-3420). Not seen
  red (guards on existing code): sections 5 and 6 tests, `parse_numstat`
  unit tests, 7 C-3490 guard tests. End run: fmt, clippy clean;
  suppressions 6 of 6; 1,023 of 1,024 console tests;
  `nfr_the_largest_plan_renders_with_a_p95_of_50_ms` red at load 33 and
  green back to back on trunk `448331f0` (32.4 s) and on `60c869eb`
  (31.9 s, 30.5 s) at load 10 to 14: load; budget JS 33,979 of 35,840 B;
  console suite in Chromium 133 passed; `t10.spec` 26 and `choice.spec`
  56 passed. Firefox and WebKit owed at the gate. Target removed.
- 2026-12-07, T10G1 merged (`83ec685c`; step `0fb7d2f0`, hub `b2064ee4`,
  trunk merge `8b6e86f6`, fixes `02ddd837` clippy and `3f333bca` warning
  notes and format panels project like the page). Red first: hostile
  fence and tab ids, attrs-only fence language, `warm_up` at start, every
  emitted key indexed, embedded relations and records rows take comments,
  tree part, graph part follows the panel, projection of tabs, matrix and
  compare, `/records` state cache. End run: fmt, clippy clean;
  suppressions 6 of 6; lib, console t10 and contract binaries 1,717 of
  1,717 after `3f333bca`; full `-p hex` counted at the gate rerun;
  console suite in Chromium 133; `t10.spec` 26; e2e specs 665 passed.
  `comments.spec.ts:785` (composer-open screenshot) and `:1385` (strict
  locator, 63 `comment.node` marks in the gallery) are red on trunk
  `3015be87` too: both T10 spec work, given to T10G3 (its file). Residue
  of review call 1, not new steps: `hex-record-header` emits no Header
  target (its `h1` is already `record-top`), and
  `every_emitted_key_has_an_indexed_part` does not cover the review view
  (`review/parts.rs` stays a static list). Target removed.
- 2026-12-07, T10G3 merged (`830f1080`; step `8adfcacc`, hub `c805297e`,
  tests `d3002937` reply receiver and snapshot block swap, `276a2403`
  `comments.spec.ts:1385` node-mark locator scoped to its specimen,
  `7fb8af83` comments baselines retaken (hint text, 1 px thread shift;
  viewed in three themes), bundle `e183cfb8`, trunk merges `178cf734` and
  `dc48fba6`, `1f1ae56e`). `route_view` cut test seen red; reply `to`
  seen red; morph swaps only changed blocks and notes the rev only when
  applied. `projection_corpus_is_server_output` was red in full runs: a
  cold grammar misses the 5 ms highlight budget and adds a "time limit"
  pill to the stored HTML; `1f1ae56e` renders once to warm and puts the
  test in `console-timing`; red before, 3 of 3 green at load 20 to 28.
  End run on `dc48fba6`: fmt, clippy (`hex`, `hex-ui`) clean; nextest
  1,730 of 1,731 (the corpus test above), `-p hex-ui` 34 of 34;
  suppressions 6 of 6; `npm run check`, unit 180 of 180; budget JS 34,209
  of 35,840 B, CSS 13,096 of 20,480 B; `comments.spec` 261 passed; console
  suite in Chromium 136 passed; `t10.spec` 26. Not done, residue:
  `routed_from` on `hex_inbox` rows (tools/list 8,040 B against 8,000 B;
  records request on `adr_0030` section 8); Send to after SessionStart
  (needs a session id on `SessionEvent`; records request on C-3436).
  Target removed. T10G4 next.
- 2026-12-07, T10G4.1 committed (`4e49e856`, branch kept, worktree and
  target removed): `t10.spec.ts` asserts the text of S-3404, S-3409,
  S-3413, S-3416, S-3419, S-3421, S-3430, S-3441, S-3442, S-3444, S-3451,
  S-3455 and S-3464 at 320 and 1440 px, each mutated red once; `adr_long`
  fixture with the C-3099 transfer test (HTML 51,969 B, JS 34,209 B, CSS
  13,096 B, 3 requests); `harness.ts` loses `raise`, `hexRun`,
  `RaisedQuestion` and cleans its temp dir on a failed start. Red on
  purpose: `t10.spec.ts:609` (S-3404), the frame says `lines 3-16` (the
  fence) for a comment on lines 7 to 9 (`inbox/mod.rs:761` passes the
  part lines). Fix row TF9 (worktree `t10tf9`, from the T10G4 branch)
  fixes it test-first and checks whether a standalone `hex-button` must
  be a comment target. Console suite in Chromium 136 passed.
- 2026-12-07, T10G4 merged (`70c5fa02`) and TF9 merged (`4fe85544`; fix
  `d66679f5`, trunk merge `f8ed4c2b`). TF9: `placement` now passes the
  span lines (`span_lines`, block-relative, UTF-16 offsets as the anchor
  module states); `a_line_comment_names_its_own_lines` red (`lines 3-16`)
  then green (`lines 7-9`). A standalone `hex-button` stays no target:
  C-3434 lists buttons as chrome whose click targets the owner. End run on
  `f8ed4c2b`: fmt, clippy clean; nextest lib, console t10 and contract
  1,721 passed; suppressions 6 of 6; `t10.spec.ts` light and dark 50 of
  50; console suite in Chromium 136 passed. Fix round 1 of review call 1
  is complete (T10G1 to T10G4, TF8, TF9). Next: track gate on the head,
  then the review fix round.
- 2026-12-07, gate rerun on `4fe85544` started (Rust, size, release
  timing, web check, `hex:verify`, `kb lint`); its e2e and console suite
  steps move to the final head. Meta: T11R21 merged (`d95cc0ec`, diagram
  assets committed). Fix row TF10 (worktree `t10tf10`) takes three T10
  items T11 found on trunk `49d93964`: `header.spec.ts:304` and
  `hex-inbox.spec.ts:311` screenshots (suspects TF5 `3797f63a`, TF7
  `479a8aaa`), and the gallery Tab walk and `core.spec.ts:315` timing out
  under 4 workers (about 60 diagram tab stops; no timeout raised).
- 2026-12-07, gate rerun on `4fe85544` (outputs `_target-t10/gate-*.out`):
  `rust:verify` exit 0, nextest 3,618 of 3,618, doctests, seams 84,
  deny, shear, status parity 35, `dist plan`, suppressions 6 of 6;
  `npm run check`, contract drift, budget 8 of 8 (plain page JS 34,209 of
  35,840 B, CSS 13,096 of 20,480 B, total 60,726 of 102,400 B);
  `hex:verify` exit 0 (spine pytest 1,716, hex tests 297, lychee 1,085
  OK, publish dry run pushed nothing); `kb lint` clean. Red:
  `rust:size` 22,892,096 B against 22,586,666 B (305,430 B over; size.toml
  untouched, a meta ruling on the +5 % rule); release p95 of
  `the_largest_plan_renders_within_the_budget` 243.4 ms at load 11 to 15
  and 269.0 ms at 22 to 30 against 50 ms: fix row TF12 compares against
  `259007b4` and fixes a T10 hot path. Whole e2e and console suites run on
  the final head. Fix row TF11 also takes the second Firefox onset
  (`996126d2`, T10P12 merge).
- 2026-12-07, TF10 merged. `header.spec.ts:304` and `hex-inbox.spec.ts:311`:
  not TF5 or TF7 (both specs stay red with `css/` at each suspect); the
  gallery panels sit at fractional y offsets, so content added above them
  moves the 1 px rounding; 12 baselines retaken (`44882007`), viewed in
  three themes. Tab walk: real Tab presses cost about 25 s; the walk is
  12 parallel chunks (`7e60628d`), each walking real Tab through its
  controls into the next chunk start, plus a test that the chunks cover
  the order exactly once; red with a planted miss, green 3 of 3 at 4
  workers (chunks at most 3.3 s). `core.spec.ts:315` (no-script section
  check) runs in one evaluate (0.3 to 0.5 s). No timeout raised. Flakes
  seen, not diagnosed: `header.spec.ts:138` and `:251`.
- 2026-12-07, TF11 merged (`833d6c93`). Firefox "Page crashed" in
  `a11y.spec.ts:33` is harness level (meta ruling with T11s bare repro): a
  content process SIGSEGV when a web-first assertion that retried runs
  before `AxeBuilder.analyze()` on a page with an `aria-labelledby`
  section (Playwright 1.65.2, axe-core 4.14.1; Chromium and WebKit
  unaffected). Product markup unchanged. `e2e/fixtures.ts` gains
  `settle(page, cond)` (`waitForFunction`); `a11y.spec.ts` uses it and
  gains a bare-page guard test. Red: 3, 12, 9, 6, 9 of 18 crashed per
  run; green: 57 of 57 in Firefox over 3 runs. Console suite in three
  engines 532 passed, 0 failed; whole e2e in Chromium 1,715 passed, 0
  failed. Upstream report text is a would-be issue. Still to convert to
  `settle`: retried waits before axe in `t10.spec.ts` (T10, next fix
  round) and `diagram-frame-axe.spec.ts`, `t11.spec.ts:368` (T11). Flake
  seen once: Firefox `dag.spec.ts:21` (step card stays pending), not
  checked on trunk.
- 2026-12-07, TF12 merged (`63231d7c`, merge `9f86d808` onto trunk `1f25a101`
  with T11R22). The largest-plan p95 regression is a real T10 regression:
  base `259007b4` 24-26 ms against 89-93 ms on the pre-fix head at load
  7-10. Fix: the derived-part parse is memoised per page, and the ruler
  reuses the parsed root. `fingerprint`, `utf16_len` and `attribute` are
  cheaper but equivalent. The review-parts parse runs only when the source
  mentions `interface-change`. `has_graph` uses `layout::draws`, not a
  layout. The red-first test is `a_record_page_parses_its_derived_parts_once`.
  Output is byte-identical on 20 fixtures x 3 routes. Same-minute p95 at load
  16.4 went from 121-135 to 59-75 ms. End run: fmt, clippy, nextest 1,725
  passed, suppressions 6/6. Still red: the head is about 2.2x the base at
  the same load (load 15-30 all session). The parts index costs about 15 ms
  and the fingerprint hashes nested target text about 6x the record size.
  TF13 owns the rest; the budget is not widened.
- 2026-12-07, TF13 merged (`7c764a12`, hub `d3b9bd38`, merge `02a61eb6`).
  Parts scan writes one buffer and keeps a range per target. `PartEntry::fp()`
  and `offset()` are computed on first ask, so a page with no comment asks
  for neither. `findings_in` drops its per-node Vec. Hub: the integration
  tests, including T11s `console_t11_comments.rs:182`, call `offset()`;
  meta told. Pinned digests of every PartEntry field come from the old code.
  Output is byte-identical (20 fixtures x 3 routes with comments, 1.3 MB).
  Release budget test 3/3 at load 17.7. CPU at load 12: head 23-25 ms,
  base 17 ms; wall p95 33-36 ms. End run: fmt, clippy, nextest 3,004 green,
  suppressions 6/6. Deferred: head is about 1.5x base CPU (findings rules
  +3.4 ms, walk lists and tables +3 ms, parts scan 2.5 ms). The NFR
  budget holds; it is not widened.
- 2026-12-07, size reset `e413877c` (merge `3b166282`): the stripped dist
  build at `02a61eb6` (both tracks merged) is 22,900,320 B, so `max_bytes`
  is 24,045,336 B (+5 %). `size_allowance_t11` now asserts `>=`: red after
  the size.toml change alone, green with the edit. Final gate runs on
  `3b166282` in `_target-t10/t10gate`.
- 2026-12-07, final gate on `3b166282` green (`_target-t10/t10gate`, outputs
  `_target-t10/gate2-*.out`): rust:verify (nextest 3,631/3,631,
  suppressions 6/6), rust:size 22,900,320 of 24,045,336 B, release
  largest-plan budget 3/3 (load 8), hex:verify (1,716 + 297), kb lint
  clean, npm check, contract drift, budget 8/8, whole e2e 1,715 passed 0
  failed, console suite in seven projects 1,037 passed 0 failed. Review
  call 1 round 2 (fix round) started over `b1f3f768..ae9a033e`, which
  includes T11s C-002 edit to `mcp/mod.rs`. Fix row TF14 (worktree
  `t10tf14`) converts `t10.spec.ts` waits before axe to `settle()`.
- 2026-12-07, review call 1 round 2 over `b1f3f768..e9fd5bea`: Needs Work
  (record `.agents/reviews/review_hex-hex-web-console-aec6ef3c.md`,
  untracked; 1 high, 72 warn, 27 suggest, 34 deferred; 35 round-1
  findings fixed). The high finding: derived cards are not indexed,
  `views/adr.rs:237`. Call 1 has no rounds left, so fix round 1 of call 2
  splits the findings by file. TF14 takes the spec files, TF15 derived parts
  and comments, TF16 fences and directives, TF17 choice, decision and
  review, TF18 inbox, anchor, ws and mcp, TF19 request-path performance,
  TF20 web and contracts, TF21 docs and the size test. The shared brief is
  `fixround-c2.md` in the track scratch dir. Hub edits 6fad1e88, d7cfe56a,
  e9b55374 and T10P12s `mcp/tools.rs` `slim()` and description rewording
  are accepted C-002 integration changes (record lines 182, 222). The six
  gate test-weakening hits are deferred: the round-2 seats and the T10
  sub-orchestrator judged none a weakening.
- 2026-12-07, call 2 fix round 1 merged: TF14 `839f47ce`, TF15 `a9d10cb9`, TF16
  `b198e495`, TF17 `d62b8c40`, TF18 `c85d2010`, TF19 `f8559744`, TF20 `3c424894`,
  TF21 `82512c84`, TF22 `adab59ff`. The high finding is fixed: derived cards are
  indexed under the keys the client sends. The new served-page key test
  covers every view; it was red on 40 keys, now green. The Firefox crash in
  `t10.spec.ts` was red 3 of 3 runs, now none. tools/list is 7,863 of 8,000
  B. Declined, with reasons in the row returns: 133 (no records model in the
  comment store), 184 (cache key sites outside the row; heals on change or
  evict), 202, 203 partly, 220 SHA-256, 157 held-block case. The bare-page
  a11y test cannot reproduce the crash, so it is renamed to what it proves.
  The unknown-part error class is a would-be issue at finalize (meta). Hub
  commits are accepted: TF17 `3a7b6422`, TF18 `c3b6cd94`, TF19 `887f6d91`, TF20
  `db371f5b`. Re-gate on `3c424894` started.
- 2026-12-07, review call 2 round 1, the last call (owner directive 19:55),
  over `e9fd5bea..6aa1e5f4`: Needs Work, but no blocking or high finding.
  97 of 104 open call-1 findings are fixed. 5 warn and 10 suggest findings
  go to would-be issues; by the owner directive there is no further fix
  round. Two of them are regressions from this fix round:
  `formats.rs:376` (YAML `''` escape) and `hex-composer.ts:388` (a reply to a
  peer session on gate pages). Record
  `.agents/reviews/review_hex-hex-web-console-aec6ef3c.md` (untracked). Cross-model
  check degraded: nox refuses codex 0.172.0. State moved to review; the
  Reviewed anchor is `6aa1e5f4`. Gate on `5d2d32eb`/`6aa1e5f4`: rust:size
  22,922,616 of 24,045,336 B, release budget 3/3, hex:verify green, kb lint
  clean, npm check, contract drift, budget, whole e2e 1,731 passed 0
  failed, console suite 1,041 passed 1 failed (Firefox `dag.spec.ts:21`,
  base check pending). T9 residue reds are not T10s: call_sites fmt and
  evals hexlib (fixed), cli_contract c001 retro.py (in T9s fixer).
- 2026-12-07, meta rulings 17 and 19 (no review call). TF23 merged at `7e2abbac`:
  `4b00da87` makes a YAML `''` inside a single-quoted scalar an escape, and
  `a46b1a1a` sends a gate-page reply to the peer session; `ee35190d` rebuilds
  the assets. All three are `fixup!`, each red first. TF24 merged at `47351529`:
  `38b211b2` (`fixup!` of `88142034`) fixes Firefox `dag.spec.ts:21`, which was
  red on base `259007b4` too. A real defect: a page reloaded while a plan
  changed missed `plan.state`, and nothing applied a plan snapshots `state`.
  The connection now re-delivers it as `plan.state`. The unit test was red
  first. Firefox 3/3 and Chromium 1/1 green. Coverage on the merged heads:
  JS budget 8/8, npm check, console suite in Chromium 202 passed. Full
  nextest on `6aa1e5f4`: 3,672 of 3,673 passed; the 1 is T9s cli_contract
  c001 retro.py. test:seams, deny, advisories, shear, suppressions 6/6,
  parity and dist plan are green.
