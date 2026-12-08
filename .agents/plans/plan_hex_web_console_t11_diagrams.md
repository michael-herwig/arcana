# Plan: hex web console, track 11: console diagrams and the diagram skill

## Status

- State:   review
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-07
- Next:     /hex-finalize (program level, after the meta's records-errata catch-up and the CI-only proofs)
- Reviewed: 4130b166c417196e197cbf25eb8b3e12e9316f0d
- Program: .agents/plans/plan_hex_web_console.md · Track: T11

---

## Overview

**Status:** Approved (re-planned 2026-12-06 from `adr_0035` § Amendment 2026-12-06; amended the same day to its § Amendment 2026-12-06 (2))
**Author:** /hex-plan (unattended loop runs; each loop brief is the gate approval)
**Date:** 2026-12-05, re-planned 2026-12-06
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`), the owner's direction of 2026-12-05 as `adr_0035` § Context quotes it
**Related ADR:** `.agents/adrs/adr_0035_console_diagrams.md` (Accepted), as amended by § Amendment 2026-12-06 (from line 1598: C-3581 to C-3599, S-3555 to S-3574, the table "Withdrawn, replaced and kept") and by § Amendment 2026-12-06 (2) (from line 2358: C-3574 to C-3579, C-3506 to C-3509, S-3575 to S-3591, its § Withdrawn and changed and § Plan instruction); its companion amendments `adr_0030` § Amendment 2026-12-06 (C-3004, C-3081, C-3083, C-3084, C-3099b) and `adr_0034` § Amendment 2026-12-06 (C-3416, C-3434, C-3439, C-3471); the 2026-12-05 amendments of both (C-3099a, C-3406, C-3413) where the later ones leave them standing
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T11, wave 5. T11R1, T11R2 and T11R3 start without a T10 condition; every other pipeline waits for the conditions of § Order against the other tracks.

**Re-plan, 2026-12-06.** T11P1, the engine gate, merged and failed
(`.agents/research/hex-console-diagram-engine-spike-2026-12.md`: both
Rust engines). T11P2, the contract wave built on a server engine, stands
`failed` and is never re-run. The record now draws every diagram in the
browser, by real Mermaid 12.4.1 (`@mermaid-js/tiny`) in one
`sandbox="allow-scripts"` frame per diagram, from a static `/d/<h>/`
asset set; the server keeps preflight, the caps, its own source reader
(`console::diagram::reader`, model `Outline`), the text alternative, the
legend, comment keys, links and lint (one frame per diagram is
superseded by amendment (2): one engine frame per page, each diagram an
image). The rows T11P1 and T11P2 and their
steps stay below as history. Every new row has an id of the form
`T11R<n>` ("R" for re-plan); no new row depends on T11P2.

**Amendment (2), 2026-12-06.** `adr_0035` § Amendment 2026-12-06 (2)
(C-3574 to C-3579, C-3506 to C-3509, S-3575 to S-3591) replaces the
frame per diagram by one hidden engine frame per page that serialises
each drawing, which the page shows as a `data:` SVG image in two theme
variants; draws by a per-family weight budget, one at a time after 300
ms without input, "Draw diagram" above the budget; embeds the frame set
as zstd -19 bytes (allowance 735,311 B) without `integrity`; and sets
new gates. Its § Plan instruction changes T11R4, T11R6, T11R10, T11R12
(which takes over four T11R3 files), T11R13, T11R15, T11R16, T11R17 and
T11R18; no row is new or gone, and the wait table against T10 is
unchanged. The probes' fall-backs that stopped the frame slice (P-3's
four families off and live cap 3, P-5's allowance, P-2's SRI finding)
are superseded; the Execution Log entry of this date records each
decision.

Classification: scope large (a vendored script with its supply chain, a
frame route and its CSP, a source reader of five families, seven lint
rules with a backfill, a client frame lifecycle, browser security tests,
a new shipped skill), reversibility one-way (medium) for what `adr_0035`
freezes under C-3037 (fence attributes `render` and `desc`, the
`diagram-*` slugs, the comment keys, the `%% link` form, the skill name,
the `/d/<h>/` route and the message schema, `v: 2` since amendment (2)), all decided by the
accepted, amended record. This plan re-opens none of its decisions.
Research: none new; the inputs are the two spike notes and the samples.
T11R1 writes one dated probe note. Design: inline, citing `adr_0035`;
this plan cuts the work into two slices, orders it against the other
tracks, turns the record's unmeasured items into probes with pass rules
and fall-backs, and settles the doubts the record leaves to the plan
(§ Key Decisions). Adversary: not configured.

## Objective

Deliver what `adr_0035` as amended decides for release 1, in two
slices. **Server slice** (option E of the amendment, useful alone):
preflight with the C-3585 refusals, the lenient source reader and its
differential test against Mermaid's own model, the `mermaid` own
language, seven `diagram-*` lint rules with a line-neutral backfill, the
Rust hostile corpus, oracle and fuzz target, and a diagram block whose
caption, takeaway, legend, highlighted source and text alternative read
without script; the subset renderer deleted. **Frame slice**: the
vendored, pinned Mermaid with its licence record and OSV check, the
frame documents in the console's tokens, the `/d/<h>/` route with its
headers and the page's exact `frame-src`, one engine frame per page that
draws near the viewport one diagram at a time within a per-family
budget, each drawing shown as an image, the message schema, zoom and
theme without re-render, browser security tests in three engines, the
budgets and the time and memory gates. Then node comment targets,
the `hex-diagram` skill as the eleventh `hex` member, the program's last
bundle rebuild and one end-to-end run of the real binary.

## Scope

### In Scope

- Probes first (T11R1): parse verdict on configuration, boot settings
  and the locked-settings list, page stall and memory at the caps with
  `tiny`, frames over time and the six-live rule (superseded by
  amendment (2), which has one frame per page), the frame from the
  other loopback name, binary growth in tree.
- `crates/hex-ui/oracle/`: CI-only npm package (`mermaid`,
  `@mermaid-js/tiny`, `jsdom`, exact pins): parse verdicts, Mermaid's
  model for the differential test, the resolved dependency tree.
- The vendored `mermaid.js` (`crates/hex-ui/frame/dist/mermaid.js`),
  its record `crates/hex-ui/frame/vendor/VENDOR.toml`, its licence
  texts, its pin test, its update script and the OSV workflow.
- `crates/hex`: `console::diagram` (types, `Outline` model, preflight,
  links, reader, checks, block, text alternative, comment targets), the
  seven rules, the fuzz crate, the frame route class, the page
  `frame-src`, the shell's frame hash, the size allowance, the deletion
  of the subset renderer.
- `crates/hex-ui`: frame documents (`frame.html`, `boot.js`,
  `diagram-frame.css`, zstd copies), the embedded frame set, the
  `hex-diagram` element's engine and images, its contract (C-3507), gallery, Playwright
  specs in the pinned image, the separate `hex-diagram.css` and the
  budgets, the final bundle rebuild.
- `hex/`: `hex/hex-diagram/` as C-3560 to C-3569 and C-3596 say, mode
  hooks, index and load-map rows, templates, manifests, `hex/DESIGN.md`
  "eleven", READMEs, the `lint` grader and eight plugin-eval cases.
- The backfill of text alternatives in tracked records (C-3552).
- `.github/workflows/diagram-supply.yml`, `diagram-ci.yml` and
  `diagram-frame-bench.yml`, under the run's grant for
  `.github/workflows/` ("CI changes allowed at .github/workflows/, as
  the human chose.").

### Out of Scope

**What release 1 loses**, by the amended record; no pipeline builds any
of it, and a reviewer treats an attempt as a finding:

| Lost | Contract | Why |
|---|---|---|
| The focus mirror (a focused row highlights its shape) | C-3544 as amended, C-3530 | it needs a node id to cross the frame boundary; a later schema extension (owner decision 5) |
| A pointer click on a drawn label forwarding to its row | C-3527 as amended, C-3544 | same |
| Fork and join bars (they draw as small boxes labelled by their id) | C-3503 as amended, C-3591 | Mermaid's geometry is not ours |
| The 14 px hex-cut corners of process nodes | C-3530, C-3591 | same |
| The console's own spacing, radii and arrowhead sizes, and pixel identity across engines | C-3591 | same |
| Golden SVGs | C-3573 as amended | Mermaid's SVG is not ours to pin |
| `diagram-render` as a lint rule | C-3551 as amended, C-3589 | no lint stage sees a drawing; a failed drawing is a view-time pill |
| A Mermaid syntax verdict inside `hex lint` | C-3589, owner decision 4 | no JavaScript runtime in `hex`; this repository's CI oracle and the view-time pill carry it |
| Any finding sent back from a view to the server | C-3589 | it would need a new wire message |

Withdrawn with their contracts and never built: an engine module, a
worker process and `hex __diagram-worker`, a supervisor, queue,
deadline, negative cache or breaker, an engine input choke point, shadow
labels, `Geometry`, an emitter, a cache, golden SVGs, the subset
flowchart route (C-3510 to C-3512, C-3515 to C-3519, C-3525 as replaced).
No engine dependency enters `crates/hex/Cargo.toml` (C-3595).

Also out of scope:

- Release 2 (gantt, timeline, native C4, C-3504): each needs an
  allowlist entry, theme rules, a reader, a text-alternative derivation
  and a fixture, and its own amendment. Follow-up plan
  `plan_hex_web_console_t11b_release2.md` after that amendment.
- `merman` (option C) and any server engine: the owner's decision
  (§ Owner decisions, item 2 of the amendment); C-3595 is the way back.
- Serving the frame from the other loopback name: measured by probe P-4
  and, at most, raised as a records request (§ Probes).
- PlantUML, D2, DOT, `@{ … }` shapes, `click`, `style`, init directives,
  front matter (refused or code blocks by C-3501, C-3513, C-3585).
- `grim install`, any resync of `.claude/skills/`, release acts, pushes,
  issues, and every other track's files except where § Order names an
  instruction or a request.
- Any change to the ADRs' decisions; the backfill edits ADR fence info
  lines only, line-neutrally (C-3552).
- Anything under `.agents/design/` (the design pass owns it; § Look).

## Research

No new research by this run. Inputs:
`.agents/research/hex-console-diagram-frame-spike-2026-12.md` (the
frame spike: corpus, hostile set, timings, memory, `secure` keys, model
accessors, theme reach), `.agents/research/hex-console-diagram-engine-spike-2026-12.md`
(the double fail, the oracle recipe, the corpus), the design note
`.agents/research/hex-console-diagrams-2026-12.md`, and
`.agents/design/hex-web-console/diagram-samples/README.md`. T11R1 writes
`.agents/research/hex-console-diagram-frame-probes-2026-12.md`, the
durable result of § Probes.

Discover facts (2026-12-06, read from the branch at `bd26fb6`):

- **Diagram path today.** No `console/diagram/` module exists. The
  subset renderer is `console/layout/{parse,drawing}.rs` behind
  `layout::diagram()` (`layout/mod.rs:127`), called from
  `render/walk.rs:386` (the `mermaid` fence arm of `code_block`) and
  `walk.rs:734` (the `diagram` container); markup in `walk.rs:747-792`.
  `layout/{dag,grid,svg}.rs` serve the plan DAG (`views/plan.rs`) and
  stay. `crates/hex/src/lib.rs:8` declares `pub mod console`.
- **Tests on that path:** `console_contract_layout.rs:186-191`,
  `console_contract_render.rs:612-628` (the two `c3004_*` tests), the
  shape checks of `console_contract_views.rs:211-220` and
  `views/tests.rs:994`, which accept any `hex-diagram` element and need
  no edit.
- **Lint today:** `render/mod.rs:135` runs `directive::findings` only;
  no rule registry and no `rule` slug. T10P1 creates
  `render/rules/mod.rs`, `Finding.rule` and `Finding.severity`, the
  `[[fence]]` table, and extracts `render/code.rs` (T10P1.3), which
  T10P2 then owns with `render/highlight.rs` and `render/langs/`.
- **Routes and headers:** `console/routes.rs` (`RouteClass` at line 9,
  `Asset` parsed at 183); `http/handlers.rs:30` maps only `js`, `css`
  and `svg`; `http/reply.rs:222` `seal()` sets `CORP: same-origin` on
  every response (line 237) and the page CSP only when none is set
  (line 242); `reply.rs:210` `csp(port)` has no `frame-src`;
  `http/mod.rs:144` `host_allowed`, `:151` `browser_checks`;
  `--allowed-host` at `mcp/mod.rs:49`, copied to `config.allowed_hosts`.
  Tests: `http/tests.rs`, `console_contract_http.rs` (CORP 412, CSP 455),
  `console_contract_core.rs:305` (route classes).
- **`crates/hex-ui`:** `src/lib.rs:11-16` embeds `assets/*.{js,css,svg}`
  (`rust-embed` with `compression`, `deterministic-timestamps`,
  `include-exclude`); `asset_url` at `lib.rs:322`. `tests/budget.rs`
  panics on any embedded extension other than `js`, `css`, `svg`, so the
  frame set needs its own embed struct. `scripts/literal-colours.mjs`
  scans built `assets/hex.css` only. `web/elements/hex-diagram.ts` is 16
  lines (label percentages), `css/hex-diagram.css` 99 lines inside
  `hex.css`, `contracts/hex-diagram.md` 9 lines, specimen in
  `gallery/graph.html`, Playwright `e2e/graph.spec.ts:535-660` with
  `diagram-{light,dark,forced-colors}.png`. `hex-shell.ts:129-130` sets
  or removes `data-theme` on the root element. `web/core/morph.ts`
  exists. `package.json` `test:unit` runs `node --test "web/**/*.test.ts"`.
- **Browser tests:** `playwright.console.config.ts` (`testDir:
  tests/console`) has five projects: `chromium`, `firefox`, `webkit`,
  `forced-colors`, `reduced-motion`; `task console:e2e`
  (`taskfiles/console.taskfile.yml`) runs it in the pinned image (pin
  at `taskfiles/web.taskfile.yml:11-13`, Playwright 1.65.2)
  against a `--features test-seams` build. `harness.ts` hardcodes
  `FIXTURE_DIR` but its `Console` offers `editRecord(path, text)` and
  `commit(message)`, so a spec can add its own records without a
  harness change (C-012).
- **nextest:** `.config/nextest.toml` defines `[test-groups]
  console-timing = { max-threads = 1 }` and two override blocks keyed by
  the same filter; a new timing test joins both.
- **Fixtures:** `crates/hex/tests/fixtures/diagrams/` holds 197 `.mmd`
  files: `docs/` 123, `repo/` 37, `note/` 7 (167 render fixtures, all
  accepted by Mermaid 12.4.1) and `hostile/` 30 (five GHSA payloads),
  with `MANIFEST.toml`. No oracle package and no spike script is in the
  tree; the spikes ran in scratch directories.
- **CI:** `rust-ci.yml` (with `deny:advisories`), `web-ci.yml`,
  `console-ci.yml` (`console:e2e` in the pinned image), `hex-ci.yml`;
  no OSV step. `deny.toml` admits Apache-2.0, MIT, Unicode-3.0,
  Unicode-DFS-2016, Zlib, BSD-3-Clause, BSD-2-Clause, ISC, CC0-1.0,
  BSL-1.0.
- **Frame spike facts used here:** `tiny` 12.4.1 is 3,067,636 B raw,
  833,689 B gzip -9, 802,513 B zstd -3; `mermaid.parse` returns only
  `{diagramType, config}`; Mermaid's default `secure` keys are `secure,
  securityLevel, startOnLoad, maxTextSize, suppressErrorRendering,
  maxEdges`; the model accessors per family are those of the note's
  lines 272-278 through `mermaid.mermaidAPI.getDiagramFromText` (marked
  `@internal`); `loading="lazy"` is not honoured alike, so lazy creation
  is the page's own observer; the frame needs `overflow: hidden`;
  `khroma` 2.1.0 has no licence field. Not measured: the stall at the
  caps, any `tiny` stall or memory figure, 32 frames, the C-3585 boot
  settings, the other loopback name.
- **`crates/hex/size.toml` and `task rust:size`** do not exist; T10P2
  creates both. `dist-workspace.toml` `include` is the dist attribution
  channel (T10P2.1 ships `grammar-licenses.md` through it).

## Technical Approach

### Architecture Changes

```
crates/hex/src/console/diagram/
├── mod.rs        R4   render_block, lint entry, fuzz_source (test-seams)
├── types.rs      R4   TABLE (C-3502): keys, release 2 pointers, draw budget per family (C-3574)
├── model.rs      R4   Preflighted, Outline (nodes, edges, groups, participants, messages, frames, member rows, unread), Refusal, Block facts with weight
├── preflight.rs  R5   normalise, caps, refusals incl. C-3585, lift, header, file-line map (C-3513, C-3550)
├── link.rs       R5   `%% link` target checks (C-3527)
├── reader/       R6   one module per family, lenient, never lays out (C-3588)
├── check.rs      R6   the C-3589 checks on the Outline: `__` ids, classes, caps, cost estimate, unread cost
├── block.rs      R10  figure, legend, hidden toolbar, stage with `data-draw`, hidden source `pre`, source view, server pills (C-3540, C-3592, C-3505)
├── text.rs       R10  "Diagram as text" from the Outline (C-3543)
├── frame.rs      R13  frame_hash(): SHA-256 over the three plain frame files, 16 hex digits (stub by R4 returns none)
└── comments.rs   R19  node comment targets (C-3545)
crates/hex/src/console/render/rules/diagram.rs     R8   the seven rules (C-3551 as amended)
crates/hex/src/console/render/langs/mermaid.rs     R7   own language (C-3542, C-3413)
crates/hex/src/console/layout/{parse,drawing}.rs   R11  deleted; dag, grid, svg stay
crates/hex/src/console/{routes.rs,http/}           R13  route class `frame`, headers, encodings, page `frame-src`
crates/hex/src/console/views/shell.rs              R14  conditional `hex-diagram.css` link, frame hash `<meta>` when frame_hash() has one
crates/hex-ui/css/{hex-diagram,index,hex-dag,base}.css, package.json  R14  block page CSS, split out of `hex.css`
crates/hex/fuzz/                                   R9   cargo-fuzz crate, own [workspace], target `diagram_source`
crates/hex-ui/oracle/                              R2   CI-only npm package, 0 B shipped
crates/hex-ui/frame/vendor/, frame/dist/mermaid.js R3   vendored Mermaid, its record and licences
crates/hex-ui/{web/frame/, css/diagram-frame.css, frame/}   R12  engine boot, themeCSS, frame document, build script, zstd copies
crates/hex-ui/src/frame.rs                         R13  three `include_bytes!` of `frame/dist/*.zst` (no hashing in hex-ui)
crates/hex-ui/web/elements/hex-diagram.ts          R15  engine, draw queue, images, messages, sizing, theme, pills
crates/hex-ui/{assets/,CONTRACTS.md,e2e/__snapshots__/}   R21 only
hex/hex-diagram/, mode hooks, templates, manifests, evals   R20
```

The frame slice adds one data flow and nothing else (amendment (2)):

```mermaid
sequenceDiagram
    accTitle: How a diagram is drawn
    accDescr: The server writes the block; the page creates one engine frame after first paint, sends each preflighted source in turn, and gets back only two SVG strings, an error or two counts, which it shows as an image and swaps on a theme change.
    participant S as Server
    participant P as Page hex.js
    participant F as Engine frame boot.js
    S->>P: record HTML with block, hidden source, counts, draw budget, frame hash
    P->>F: create one iframe sandbox allow-scripts per page
    F->>P: ready
    P->>F: render with id and source, one at a time
    F->>P: drawn with light and dark SVG, or error
    F->>P: model counts
    P->>P: show the SVG as an image, swap it on a theme change
```

### Interfaces consumed from other tracks

- **T5** (`State: done`): `render::{check, run_lint}`, `walk.rs`, the
  views, `server.rs`, the console harness and `task console:e2e`.
- **T10P1**: the rule registry `render/rules/mod.rs`, `Finding.rule` and
  `Finding.severity` (C-3470), the `[[fence]]` table with the `mermaid`
  row at `id` and `title`, the walker after the `render/code.rs`
  extraction, `render/ids.rs` with the target helper (T10P1.9; the
  `diagram` row's `targets = []`), `console/routes.rs`, `console/http/`,
  `crates/hex-ui/src/lib.rs`, `components.toml`, `tests/manifest.rs`,
  `css/index.css`.
- **T10P2**: `render/code.rs`, `render/highlight.rs`, the own-language
  table `render/langs/mod.rs`, `crates/hex/size.toml`, `task rust:size`,
  `dist-workspace.toml` and its attribution `include`.
- **T10P12, T10P13**: `views/shell.rs`, the parts index in
  `console/anchor/`, the comment client, the `granularity` line.
- **T10P10**: T10's bundle rebuild, which reads `budget.rs` (T11R14
  edits it; T10 lists it in no row). **T10P9**: `record-blocks.md`, the templates and the
  mode `SKILL.md` files in their post-T10 form. **T8P1**: the flipped
  call form, `hex/publish.toml` at the lockstep version, `hex/README.md`,
  `hex/CHANGELOG.md`; **T8P6**: the plugin-eval harness.

### Look

The look is the one of
`.agents/design/hex-web-console/diagram-samples/README.md`: Mermaid
`theme: 'base'`, `themeVariables` holding only `fontFamily` (the
`--font-mono` stack) and `fontSize: '13px'`; every colour from
`diagram-frame.css` through `var(--token)`: node fill `--panel`, strokes,
arrowheads and lifelines `--edge`, labels `--ink`, edge labels, group
titles and frame labels `--ink-2`, class and ER key text `--ink-3`,
groups, subgraphs, swimlanes and sequence frames `--sunk` with a dashed
`--edge` frame (C-3506 item 2; `--line-2` is below 3:1), activations
`--panel-2`, notes through the three note theme variables set to
`var(--token)` strings (C-3506 item 3), `:::human` `--brass` with
`--brass-wash` and a "human" chip, `:::agent` `--cyan` with
`--cyan-wash` and an "agent" chip. The rules travel inside each SVG as
`themeCSS`; light and dark are two serialised variants, swapped by the
image's `src` without a new render (C-3506 item 1, C-3575 item 5); the
SVG keeps its `forced-colors: active` rules, and under forced colours
the page also opens "Diagram as text" (C-3506 item 5). The design
reference for the block around the image (caption, source toggle, text alternative, legend,
"Draw diagram" for a costly diagram, the count-mismatch pill, the error
and no-script states) is the prototype
`.agents/design/hex-web-console/index.html`, which a design pass beside
this re-plan brings to the samples and the amended behaviour. Pipelines
read both; none edits anything under `.agents/design/`. Where the
prototype and a contract differ, the contract wins and the step logs
the difference.

### The vendored script

- **Where.** `crates/hex-ui/frame/dist/mermaid.js` is the unmodified
  `dist/mermaid.tiny.js` of `@mermaid-js/tiny` at the pinned version
  (12.4.1 now), served as `mermaid.js` from its zstd -19 copy
  `mermaid.js.zst` (C-3578, T11R12 writes it, T11R13 embeds it).
  Its record `crates/hex-ui/frame/vendor/VENDOR.toml` holds the package
  and version, its publish date, the npm `integrity`, SHA-256 and
  SHA-384 of the file, and the inlined package list (name, version,
  licence, admissible option for a dual licence). The licence texts of
  Mermaid and of every inlined package sit in
  `crates/hex-ui/frame/vendor/LICENSES.md`, which `dist-workspace.toml`
  `include` ships in every archive (T11R13).
- **How the bytes are pinned.** The SHA-256 in `VENDOR.toml` is checked
  by `frame_asset_pin` (S-3558, `crates/hex/tests/console_t11_pin.rs`)
  in `cargo nextest` on every run; `frame.html` carries no `integrity`
  (C-3578: it blocks the scripts of an opaque-origin frame), so the
  build pins the bytes: the pin test, the `<h>` of the route, which
  hashes the three plain files so a changed byte changes the URL, and
  `immutable` caching keyed by that path. Every hash is computed in
  `crates/hex`, which has `sha2`.
- **Licences.** The inlined list is what the bundle holds, not the
  whole tree: the candidates are the resolved production dependency tree
  of the pinned `mermaid` package in `crates/hex-ui/oracle/` (`npm ls
  --omit=dev --all --json`); a candidate is `inlined` when the bundle
  carries its licence banner or, without one, its distinctive exported
  identifiers recorded per package in `VENDOR.toml`, else `not inlined`
  with that evidence. The frame spike's install tree held one Unlicense
  package; Unlicense is not in `deny.toml`'s list, so that package is the
  expected hit: `not inlined` passes, `inlined` blocks the pin (§ Key
  Decisions, "Dropping a row"). A package without a licence field is
  read from its licence file (`khroma`) or blocks the pin; every
  `inlined` entry must carry a licence from `deny.toml`'s `allow` list
  (the pin test reads that list; `dompurify` counts as Apache-2.0);
  `elkjs` is absent. `deny.toml` is not changed. Amendment (2), C-3509,
  in T11R12: a candidate `deny.toml` does not admit (`elkjs`,
  `robust-predicates`) also needs a reviewed absence needle the bundle
  does not hold; `VENDOR.toml` records Mermaid's top-level
  configuration keys and the update script fails when they change; the
  pin check fails unless `SAFE_FOR_TEMPLATES` occurs only as
  DOMPurify's own read.
- **OSV.** `.github/workflows/diagram-supply.yml` runs
  `crates/hex-ui/scripts/frame-osv.mjs` on every pull request and push
  touching `crates/hex-ui/frame/` or `crates/hex-ui/oracle/`, and weekly
  on a schedule: one OSV `querybatch` over `mermaid`,
  `@mermaid-js/tiny` and every inlined package at its recorded version;
  any advisory not waived fails the job. A waiver needs the advisory
  shown not to reach an option Mermaid uses (C-3594), recorded in
  `VENDOR.toml` under `[[advisory_waiver]]` with its reason. The release
  block works through two checks no release workflow change needs: the
  workflow runs on every push to the feature branch and to `main`, so a
  red run shows on the commit a release would tag; and the T8 run's
  release dry run (§ Order, instruction for the T8 run) requires the
  latest `diagram-supply.yml` run on the release commit to be green.
  Making it a required status check is the owner's act, listed in this
  run's report.
- **Updating** (C-010): bump the exact pins in
  `crates/hex-ui/oracle/package.json`, `npm install` there, run
  `node scripts/frame-vendor.mjs` (refuses a version published less than
  3 days ago, recomputes the list, copies the file, rewrites
  `VENDOR.toml` and `LICENSES.md`), then the pin test, the reader
  differential (S-3567), the corpus and hostile runs of C-3594 in three
  engines (T11R16's specs), the type-set test of C-3585, and a
  re-render of the samples by the design owner. One commit, its message
  naming the old and new version.

### Key Decisions

| Decision | Rationale |
|---|---|
| New rows are `T11R1` to `T11R22`; `T11P1` (merged) and `T11P2` (failed) stay as history, their Expected Files cells reduced to text so they cannot collide with the new rows (the original T11P2 list is in § Execution Log). No new row depends on `T11P2`, so `hex next` strands nothing. The record's pipeline names map as: P2 → T11R4; P3 → T11R5; P4 → T11R6; P5 → T11R7; P6 → T11R8; P7 → T11R10 (block, text alternative, legend), with the `/d/` route moved to T11R13; P8 → T11R15; P9 → T11R18, T11R17, T11R14; P10 → T11R16 (browsers) and T11R9 (the Rust corpus, oracle and fuzz half); P11 → T11R11; P12 → T11R19; P13 → T11R20; P14 → T11R21; P15 → T11R22; new: T11R1 probes, T11R2 oracle package, T11R3 vendored script, T11R12 frame documents. | The brief asks new rows plain to tell from the history. The route belongs to the frame slice: the server slice ships no frame surface, so the owner can stop the frame slice alone (amendment § Options weighed, "Delivery in two slices"). |
| Two slices, two gates. Server slice: T11R4 to T11R11 and T11R14 (the block's stylesheet and shell link); its gate is T11R11's, which depends on T11R14 (§ Integration and review). Frame slice: T11R12, T11R13 and T11R15 to T11R18; T11R12 depended on T11R11 until the meta ruling of 2026-12-06 (§ Execution Log); since then T11R15 depends on T11R11, so no frame client merges before the server slice is complete. T11R19 to T11R22 close the track. Each slice has its own contract step (T11R4 for the server, T11R12 and T11R13 for the frame) instead of one contract wave before every pipeline. The server slice reaches users through a bundle rebuild: T11R21, or after the frame slice stops, T11R21 with the frame rows dropped (§ "Dropping a row"). | The record orders the server slice first and lets the owner stop the second; a single contract wave would put frame stubs into the server slice. Logged as a departure from the skill's one-contract-wave shape. |
| T11R4 (the server contract wave) starts after T10P1 and T10P2 have merged: it needs T10P1's rule registry, `Finding.rule`, the `[[fence]]` table and the walker, and every hub it edits is a T10P1 file; T10P1.3 moves the `mermaid` fence arm (today `walk.rs:386`) into `render/code.rs`, which T10P2 then owns. If at T11R4's base the arm is still in `walk.rs` (`git grep -n '"mermaid"' crates/hex/src/console/render/`), T10P1 alone suffices. T11R4 does not wait for the probes or the bench: it writes the draw budgets of C-3574 item 2, and a bench verdict changes one by a C-009 integration commit (amendment (2); the `frame` flag is withdrawn). | T10's § Order against T11 states the same order for the registry and the manifest; holding the server slice behind a measurement buys nothing the budget cannot carry. |
| Pipelines start now when no file of theirs collides with a T10 pipeline and no T11 dependency is open: T11R2 now, T11R1 and T11R3 after T11R2. T11R4 and T11R7 have no T11 dependency and start once T10P2 (and, for T11R4, T10P1) has merged. Everything else waits on a T11 dependency, and the external waits are only those of § Order: T10P1 and T10P2 (T11R4), T10P2 (T11R7, T11R13), T10P12 (T11R14, T11R19), T10P13 (T11R22), T10P10 (T11R21), T10P9 (T11R20). | The brief: wait for T10 only where a file collides. |
| The at-cap fixtures (`crates/hex/tests/fixtures/t11/at-cap/`) are written by T11R2, which checks each against Mermaid and the C-3513 caps; T11R1 measures on them and T11R6 tests on them. | Both need them; T11R2 is the earliest row and already holds Mermaid. |
| Hashing lives in `crates/hex`, which has `sha2`; `crates/hex-ui` (no `sha2`) only embeds. `frame_hash()` is `crates/hex/src/console/diagram/frame.rs` over the plain bytes decoded from the embedded `.zst` files; the pin and document tests are `crates/hex` integration tests reading the files from disk. | No Cargo edit; the record's hash is SHA-256 over three files, which `rust-embed`'s per-file hash cannot give. |
| The block's page stylesheet becomes its own asset in the server slice, not the frame slice: T11R14 rewrites `css/hex-diagram.css`, drops it from `css/index.css`, emits it apart, and links it from the shell, in one pipeline. `hex.css` therefore never carries the new rules, whether T10P10's rebuild runs before or after it. T11R14 also writes the `<meta name="hex-frame">` line when `diagram::frame::frame_hash()` returns a hash; T11R4's stub returns none, and T11R13 fills it. | T10P10 measures `hex.css` against C-3492 with little headroom; `shell.rs` has one T11 owner. |
| `web/frame/boot.ts` inserts Mermaid's sanitised SVG with `innerHTML` on its own container: the one HTML sink outside `web/core/trusted.ts`. The frame's CSP (C-3583) has no Trusted Types and the frame is the containment. `eslint.config.js` (T11R2) gets a scoped override for that file and ignores `oracle/`, `frame/dist/` and `frame/vendor/`. | `npm run check` runs `eslint --max-warnings 0 .`, which would otherwise lint vendored and generated code and refuse the sink. |
| **Dropping a row without a human.** When a row cannot merge by a cause this plan names (the frame slice stops: T11R3.2's licence block or T11R12.7's absence evidence, T11R13.4 over 735,311 B, every family `Source`; or T11R19 deferred), the orchestrator sets that row and every frame-slice row it strands to `failed`, writes the cause in the Execution Log, and removes the failed ids from the Depends on cells of T11R21 and T11R22. T11R21 then rebuilds the server-slice bundle, and T11R22 runs its no-frame variant. | `failed` is the only non-merged terminal status plan lint accepts; without the Depends edit `hex next` would strand the closing rows. |
| No new row edits the root `Cargo.toml`, `Cargo.lock` or `crates/hex/Cargo.toml`: the frame embed is three `include_bytes!` in `crates/hex-ui`, `zstd` and `flate2` are already dependencies of `crates/hex` (and `zstd` of `crates/hex-ui`), the reader adds no crate, and the fuzz crate has its own `[workspace]` and lockfile outside `members = ["crates/*"]`. A pipeline that finds it needs one of these files returns `blocked`; the change is an integration commit made when T8P1 is not running. T8P1 never runs beside T11P2 (never re-run) nor beside such a commit (C-3580's companion rule). | Keeps the rule the brief binds without serialising T11 against T8. |
| Test boots (`silent`, `twice`, `wrong-counts`, `navigates`, `no-guard` without the scan and the `config` refusal, and since amendment (2) `fails-render`, `bad-image`, `focus-steal`, `hostile-drawn`) are built by T11R12 into `crates/hex-ui/frame/dist/test/<name>/{frame.html,boot.js}`, plain, without `integrity`. Under the existing `test-seams` feature the server serves `frame.html` and `boot.js` from the directory named by `HEX_TEST_FRAME_SET` instead of the embed; `<h>` then hashes the served files. A release build has no such path. | The record's scenarios name "a test `boot.js`"; a query string or a route variant would break C-3583, and an embed of test files would need a Cargo feature. |
| Browser specs live in `crates/hex-ui/tests/console/` and run with `task console:e2e` in the pinned image on all five projects of `playwright.console.config.ts`. Each spec writes its fixture records from `crates/hex/tests/fixtures/t11/…` into the running console through `Console.editRecord` and `Console.commit`; no harness change and no wait for T10P11 (C-012). A pipeline's gate builds the bundle locally (`npm run build` in `crates/hex-ui`), builds the `test-seams` binary over it, runs its specs, then restores `crates/hex-ui/assets/` and `CONTRACTS.md` with `git checkout --` (C-003). | The frame needs the real route, CSP and three engines; the gallery projects run Chromium only. |
| The theme reaches the images without editing `hex-shell.ts`: `hex-diagram` observes the root element's `data-theme` attribute (set or removed by `hex-shell.ts:129-130`) and, without it, `matchMedia('(prefers-color-scheme: dark)')`, and swaps each image's `src` to its other variant (C-3575 item 5); no message goes to the engine. | The attribute is already the shell's output; the `theme` message is withdrawn by amendment (2). |
| Preflight does not rewrite `<br>`: the posted source is the preflighted text as the amendment defines it (line ends normalised, lifted lines blanked), and Mermaid handles `<br>` itself. The reader splits label lines at `(?i)<br\s*/?>` for the text alternative and the label-column checks. | C-3513 step 2's rewrite served the withdrawn engine; C-3586 defines the posted text. |
| The draw budget is a server fact (amendment (2), C-3574): the block carries `data-draw="auto"` or `"click"` from its `weight` against its family's budget, and `data-nodes`, `data-edges` for the agreement check; `hex.js` shows "Draw diagram" on a `click` block and reads nothing else. `data-cost` is not written: its only reader, the withdrawn "over half the cap" rule, is gone. A family whose budget is `Source` gets no stage. | C-3434: the server computes every key and fact; the client only reads them. |
| Wall-clock bounds in Rust tests carry names starting `timing_` and live in `console_t11_*` binaries; T11R4 adds the filter `binary(/^console_t11_/) and test(/^timing_/)` to both `console-timing` override blocks of `.config/nextest.toml` once (C-011). Browser timing bounds (300 ms automatic, 4 s clicked, 1.5 s and 3 s) live in the bench spec only, report load beside each number, and bind in its dispatch workflow (T11R17), run with `--workers=1 --retries=0`: `playwright.console.config.ts` has no timing project and no `retries`, and it is T10P11's file (C-012). Amendment (2) adds no Rust wall-clock bound. | One place, one filter, written before any timing test exists. |
| A scenario whose proof spans pipelines keeps the record's test name in the pipeline that owns its primary code; other halves take `_lint`, `_render` or `_browser` suffixes in their own files. | Every half has a name a gate can run, and each id has one owner in § Coverage. |
| Stub tests written by T11R4 carry `#[ignore = "T11R<n>: stub"]`; each owner's first code step removes its marks and sees them fail (C-005). T11R7 writes its own stub, because `render/langs/` is T10P2's directory until T10P2 merges. | Contract-first without editing another track's open directory. |
| The node comment key follows C-3545 and `adr_0034` C-3434 as amended: `<block key>/n-<real node id>` on the rows of "Diagram as text", issued by the server from the `Outline`; T11R19 extends T10P1.9's key check by the `n-` segment form (C-007). | Unchanged from the first plan; C-3434's amendment confirms the server issues every key. |
| The backfill gate reads the frozen list `crates/hex/tests/fixtures/t11/backfill-files.txt` (C-008), unchanged from the first plan: files another track may still edit are `deferred` to an integration commit. | A whole-tree gate would turn red on every plan another run writes from the installed template. |
| `hex-diagram.css` stays the page stylesheet of the block (caption, legend, toolbar, stage, pills, details; C-3555, C-3556) and becomes its own asset in T11R14; `diagram-frame.css` is the frame's and is never part of `hex.css`. | C-3099a stands beside C-3099b. |
| The program's last bundle rebuild is T11R21; T10P10 stays T10's own rebuild and never runs with T11R21. | Unchanged from T10's § Order against T11. |
| Amendment (2): T11R12's two browser specs (`diagram-frame-boot`, `diagram-frame-fidelity`) serve `frame.html`, `boot.js`, `mermaid.js` and the test boots through Playwright's `page.route` from `frame/dist/` with the C-3583 frame headers, on an origin of their own, in the pinned image's three engine projects. | The record puts S-3586, S-3581 and S-3588 in T11R12, which merges before T11R13's route; a route stub would put frame surface into a row that does not own `routes.rs`. |
| Amendment (2): `VENDOR.toml`, `frame-vendor.mjs`, `frame-vendor.test.mjs` and `console_t11_pin.rs` leave T11R3's Expected Files (merged) for T11R12's, and `frame/vendor/` narrows to `LICENSES.md` there. | The record makes T11R12 edit them; plan lint holds one row per path, merged rows included. |
| Amendment (2): the page styles the amendment adds go into `css/hex-diagram.css` by a C-002 integration commit at T11R15's merge, not through T11R15's Expected Files. | The record gives T11R15 the path after T11R14 merges; T11R14 lists it, and plan lint refuses one path in two rows even when they are ordered. |
| Amendment (2): the `hex.js` diagram share stays gated at 2,048 B (S-3542); above it T11R15 stops `blocked` with the figure, and the records are asked whether the limit holds. | C-3571 as amended calls the 2 KB an estimate that S-3542 measures and lists what adds to it, but sets no new number; raising a budget is not the plan's to decide. |
| Amendment (3), meta ruling 2026-12-06 (records errata owed: adr_0035 C-3571, S-3542): the diagram client is split, not raised. It ships as its own module `assets/hex-diagram.js`, which `hex.js` loads with `import()` only when the page holds a `<hex-diagram>` block, once, including when a morph brings the first block (S-3543's shape), the same way as `hex-diagram.css` under C-3556. The shell names the module in `template#hex-diagram-js` beside `template#hex-diagram-css`. Shared core state (the key registry behind the `?` sheet, preferences, `announce`) stays in `hex.js` and reaches the module through what the loader hands it, so the module does not bundle a second registry. Gates, zstd-3: (1) the diagram loader's share of `hex.js` (with minus without) ≤ 2,048 B; (2) the loader share plus `hex-diagram.js` ≤ 6,144 B (meta ruling 2026-12-06, envelope: replaces the first ruling's `hex-diagram.js` ≤ 4,096 B, an estimate the split exceeded by moving bytes from the loader into the module; `HexElement` reaches the module through the loader, not bundled twice); (3) the non-`gate-*` scripts a diagram page loads ≤ 35,840 B together; (4) a plain page requests neither `hex-diagram.css` nor `hex-diagram.js`; (5) a diagram page makes ≤ 8 requests outside the frame set, the module counted. The module joins the embedded asset set, `CONTRACTS.md` and the CSP and Trusted Types path as `hex.js` does; no CSP source is widened (`script-src 'self'` already covers it). Steps T11R15.4 to T11R15.6 report the element's size and are not gated on 2,048 B; T11R15.7 makes the split and the gate applies from there. The out-of-row paths the split needs (`crates/hex-ui/package.json`, `crates/hex-ui/tests/budget.rs`, `crates/hex/src/console/views/shell.rs`, `crates/hex/tests/console_t11_page.rs`, all T11R14's; `crates/hex-ui/web/index.ts`; `taskfiles/web.taskfile.yml` if its drift list names bundles) are committed by the orchestrator as out-of-set commits on T11R15's branch and justified in the Execution Log at the merge. | After T11R15.3 the share was 2,043 B with four code steps left (about 1 KB more); the meta chose the split so that a page without a diagram pays only the loader. Supersedes the row above from T11R15.4 on. |
| Amendment (4), meta ruling 2026-12-06 (records errata owed: adr_0035 C-3590): the page's parse pill reads "diagram error, diagram line <k>: <message>"; the source view's block-relative line anchors resolve <k>. The block carries no file line: C-3521 (an unchanged diagram yields byte-identical block HTML, so `record.changed` omits it), S-3520 and C-3575 item 10 stand as written. File-line reporting stays where the server already does it (lint and diagnostics, `lint_at`). | A file line in the block would change its bytes on every edit above it, so the block would be re-sent and redrawn; a stable block beats a file line in the pill. |
| Amendment (5), meta ruling 2026-12-06 (records errata owed: C-3099 page JS budget per page, C-3571): a page's JS budget counts only the scripts that page loads, `gate-*` excluded. A plain page loads `hex.js`, ≤ 35,840 B; a diagram page loads `hex.js` and `hex-diagram.js`, ≤ 41,984 B (35,840 + the envelope's 6,144). The envelope is unchanged (loader share ≤ 2,048 B, loader share plus module ≤ 6,144 B). `budget.rs` › `compressed_assets_fit_the_page_weight_budget`, gate 3 of amendment (3) (`diagram_module_and_scripts_fit`) and `weight.spec.ts` sum per page so; the first and last are T10's tests, changed by T11R15 out of set. | After the trunk merge of T10P10, T10P13 and TF6, `hex.js` was 33,946 B and a diagram page loaded 38,121 B; T10's growth (about 3.4 KB) left no room for the module. The same logic as C-3099c: a diagram page pays a fixed diagram cost on top of the page budget. |
| Amendment (2): the `/d/` route honours `*` in `Accept-Encoding` (C-3578 item 2) through an option on `reply.rs`'s `accepts()`; the `/assets/` negotiation, where `*` does not count, is unchanged, and the `/d/` replies bypass `encode()`. | Reuses the negotiation the console has; the record changes the frame route only. |
| Amendment (2): the 32-block memory test launches its own browser per engine with `browserType.launchServer()` and sums proportional set size over that process tree only. | C-3579 item 5 asks for one worker; a test cannot set the worker count of a suite whose config is not T11's, and its own process tree is unaffected by other workers. |
| Amendment (2): a headed forced-colours pass in an engine (C-3579 item 8) is logged and raised as a records request; the page keeps opening "Diagram as text" under forced colours in every engine. | C-3506 item 5 forbids sniffing the engine; dropping the auto-open for one engine would need it. |

## Constitution Deviations

Gate: `hex/DESIGN.md`. `adr_0035` § Architectural deviations records one
deviation and three non-deviations; the amendment adds none, and this
plan adds none.

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| § Shape, single source: diagram authoring rules live in `hex/hex-diagram/`, not in `hex-core/references/`. | A reference file cannot trigger on "draw a sequence diagram", and diagrams also serve records read on a forge (`adr_0035` § Architectural deviations, item 1). One definition site remains: `hex-core/SKILL.md` indexes it, `record-blocks.md` links it in one line, each mode file adds at most two lines. | A `hex-core` reference family never triggers on its own; the `hex-console` bundle would hide the skill from forge-only users. |

§ Shape, members: "ships ten" becomes "ships eleven" in T11R20 with the
first shipped `hex-diagram` file (0 words; § Amendment rule).
§ Runtime ("No compiled binary ships") and § Instruction budgets hold:
the skill is Markdown, `SKILL.md` targets about 150 lines, each mode file
gains at most 2 lines, checked by `kb lint --strict-budgets`. The
vendored script ships inside the `hex` binary, which C-3593's allowance
bounds; it is no new binary.

## Component Contracts

The contracts are `adr_0035`'s as amended, and the amended `adr_0030`
and `adr_0034` ids, cited by id and not restated. Plan-local contracts:

- **C-001 Probe verdicts.** T11R1's note ends in a verdict table: the
  refusal path for configuration (parse verdict or the boot's own scan),
  the final boot settings and the locked-settings list, the type
  detector and the type set, per family the stall and its `frame` flag
  and the live-frame cap (both superseded by `adr_0035` amendment (2):
  the stall now sets a draw budget by C-009, and no live cap exists),
  the memory ceiling, the other-name verdict, the
  binary delta and the allowance, and the SHA-256 of the `tiny` file
  measured. That table is the only carrier: a later pipeline that finds
  a value missing returns `blocked`.
- **C-002 Hub ownership.** After T11R4 merges, no pipeline edits a file
  outside its Expected Files. A pipeline that needs a hub change returns
  `blocked` naming it; the orchestrator lands it as an integration
  commit and logs it.
- **C-003 Generated files.** No pipeline but T11R21 commits
  `crates/hex-ui/assets/`, `crates/hex-ui/CONTRACTS.md` or a file under
  `crates/hex-ui/e2e/__snapshots__/`. `crates/hex-ui/frame/dist/frame.html`,
  `boot.js` and `test/` are T11R12's build output, committed by it and
  checked for drift by `task web:drift:frame`.
- **C-004 Budget ledger.** Each web pipeline records in its merge note
  the measured zstd-3 bytes of `hex-diagram.css`, of the diagram share
  of `hex.js` and of the frame set; the Execution Log keeps the ledger.
- **C-005 Stub marks.** Stub tests carry `#[ignore = "T11R<n>: stub"]`;
  each owner's first code step removes its marks and sees them fail.
- **C-006 Cross-track files.** A T11 pipeline starts only when no running
  pipeline of T7, T8, T9 or T10 lists one of its Expected Files, and no
  other track's integration commit on one of them is in flight. The
  orchestrator checks the other plans' tables with `hex status --json`
  and their Status cells before each wave and logs the check.
- **C-007 Node comment key.** C-3545's key form, the C-3434 check
  extended by one segment form (`n-` plus the node id, any characters but
  `/`, whitespace and control characters) in T11R19.
- **C-008 Backfill scope.** The fences of C-3552 in the `done` rows of
  `backfill-files.txt` (frozen at T11R8's base), minus `render=false`
  fences; line counts unchanged per file; fixture copies of real records
  re-copied from their backfilled originals; `deferred` rows flipped by
  integration commits.
- **C-009 Slice order.** No frame-slice pipeline merges before T11R11
  has merged; T11R11's gate is the server-slice gate. ~~A probe or bench
  fall-back that sends a family to option E changes only that family's
  `frame` flag in `TABLE` (an integration commit after T11R4), never the
  server slice.~~ (Withdrawn by `adr_0035` amendment (2), with the live
  cap.) A bench verdict of C-3579 items 1 and 2 changes only that
  family's draw budget in `TABLE` (`Auto(<weight>)`, `Click` or
  `Source`; an integration commit after T11R4), never the rest of the
  server slice.
- **C-010 Vendored-script update.** § The vendored script, "Updating":
  one commit, the pin, the differential, the three-engine corpus and
  hostile runs and the type-set test green before it merges.
- **C-011 Timing tests.** Every wall-clock bound in a Rust test is a
  `timing_*` test in a `console_t11_*` binary, inside the
  `console-timing` nextest group through T11R4's filter.
- **C-012 Browser fixtures.** T11 browser specs add their records
  through `Console.editRecord` and `Console.commit`; no T11 pipeline
  edits `harness.ts` or `playwright.console.config.ts` (T10P11's files).

### Coverage of the record's contracts

One owning step per id: the step that holds its primary test. Other
steps may name an id in their Covers line for a half (`_lint`,
`_render`, `_browser`). Withdrawn ids (C-3510, C-3511, C-3512, C-3515
to C-3519; S-3507 to S-3513, S-3515, S-3517, S-3518, S-3522 to S-3524,
S-3550 to S-3552) are not in the table. A replaced id is owned by the
step that delivers its replacement. Amendment (2) withdraws no id, only
clauses (C-3583's `integrity` sentence, C-3587's live cap, C-009's
`frame` flag clause); its new ids are added below and its replaced ids
(C-3586, C-3587, C-3599, C-3597's text, S-3563) stay with the step that
delivers the replacement.

| Ids | Owner | Contract test file |
|---|---|---|
| C-3501, C-3502, C-3504, C-3595, C-3406, C-002, C-005, C-006, C-011, S-3539 | T11R4.1 to T11R4.3 | `console_t11_contracts.rs`, `crates/hex-ui/tests/manifest.rs` |
| C-3503, C-3513, C-3527, C-3550, S-3505 | T11R5.1 to T11R5.4 | `console_t11_preflight.rs` |
| C-3514 (replaced), C-3588, C-3589, S-3567, S-3568 | T11R6.1 to T11R6.6 | `console_t11_reader.rs` |
| C-3413 | T11R7.1 | `console_t11_tokenizer.rs` |
| C-3471, C-3551, C-3552, C-008, S-3514, S-3540, S-3541, S-3553 | T11R8.1 to T11R8.5 | `console_t11_lint.rs`, `console_t11_backfill.rs` |
| C-3526, C-3528, S-3526, S-3527, S-3528 | T11R9.1 to T11R9.4 | `console_t11_security.rs`, `crates/hex/fuzz/` |
| C-3004, C-3505, C-3508, C-3520 (replaced by C-3587, now C-3574 and C-3575; its cap of 32 kept), C-3521, C-3532, C-3540, C-3542, C-3543, C-3553 (replaced), C-3592, C-3597 (text superseded by C-3508), S-3501, S-3502, S-3503, S-3504, S-3506, S-3519, S-3520, S-3521, S-3529, S-3531, S-3535, S-3536, S-3575 | T11R10.1 to T11R10.5 | `console_t11_render.rs`, `console_contract_render.rs` |
| C-3084, C-3525 (replaced), C-3554 (replaced), C-3581, C-3598, C-009, S-3516, S-3525, S-3574 | T11R11.1, T11R11.2 | `console_t11_slice.rs`, `console_contract_layout.rs` |
| C-3506, C-3509, C-3530, C-3531, C-3577, C-3585, C-3591, S-3557, S-3558, S-3581, S-3586, S-3588 | T11R12.1 to T11R12.7 | `console_t11_documents.rs`, `console_t11_pin.rs`, `web/frame/boot.test.ts`, `scripts/frame-vendor.test.mjs`, `tests/console/diagram-frame-{boot,fidelity}.spec.ts` |
| C-3081, C-3083, C-3416, C-3524, C-3570 (replaced), C-3578, C-3583, C-3584, S-3556, S-3582 | T11R13.1 to T11R13.4 | `console_t11_frame.rs`, `console_contract_http.rs` |
| C-3099a, C-3555, C-3556, C-3571, C-004, S-3542 | T11R14.1, T11R14.2 | `console_t11_page.rs`, `crates/hex-ui/tests/budget.rs` |
| C-3439, C-3507, C-3541, C-3544, C-3546 (replaced), C-3573, C-3574, C-3575, C-3576, C-3586 (replaced by C-3576), C-3587 (replaced by C-3574 and C-3575), C-3590, C-3599 (replaced by C-3507), C-012, S-3530, S-3532, S-3533, S-3534, S-3538, S-3543, S-3555, S-3563 (replaced by S-3575, S-3576, S-3583), S-3564, S-3565, S-3566, S-3569, S-3570, S-3573, S-3576, S-3577, S-3583, S-3584, S-3585, S-3587, S-3589, S-3590 | T11R15.1 to T11R15.9 | `tests/console/diagram-*.spec.ts`, `web/elements/hex-diagram.test.ts` |
| C-3594, S-3559, S-3560, S-3561, S-3562, S-3578, S-3580, S-3591 | T11R16.1 to T11R16.6 | `tests/console/diagram-frame-{refusals,messages,navigation,hostile,corpus,memory}.spec.ts` |
| C-3572 (replaced), C-3579, C-3593, S-3572, S-3579 | T11R17.1 to T11R17.3 | `tests/console/diagram-frame-bench.spec.ts` |
| C-3099b, S-3571 | T11R18.1 | `tests/console/diagram-budget.spec.ts`, `console_t11_budget.rs`, `crates/hex-ui/tests/budget.rs` › `frame_set_fits_c3099b` |
| C-3434, C-3545, C-007, S-3537 | T11R19.1 | `console_t11_comments.rs` |
| C-3560 to C-3569, C-3596, S-3544, S-3545, S-3546, S-3547, S-3548, S-3549 | T11R20.1 to T11R20.9 | `skill_text_t11.rs`, `hex/evals/tests/test_case_run.py` |
| C-3582, C-3522 (replaced), C-010 | T11R3.1 to T11R3.3 (merged; S-3558 as amended moved to T11R12.7) | `crates/hex/tests/console_t11_pin.rs` |
| C-003 | T11R21.1 | `task web:verify` |
| C-001 | T11R1.6 | the probe note |
| C-3523 (closed: FAIL; its rows are C-3595's exit gate) | T11P1 (merged, history) | the engine spike note |
| C-3580 (re-planned), S-3554 | this plan | § Plan review |

**Coverage count** (after amendment (2)). Record contracts: 77 of
`adr_0035` (48 original ids not withdrawn, of which 9 are replaced and 1
closed; the 19 of the first amendment, C-3581 to C-3599, of which
C-3586, C-3587 and C-3599 are replaced and C-3597's text superseded;
the 10 of the second, C-3574 to C-3579 and C-3506 to C-3509), 12
amended ids of `adr_0030` and `adr_0034` (C-3004, C-3081, C-3083,
C-3084, C-3099a, C-3099b, C-3406, C-3413, C-3416, C-3434, C-3439,
C-3471) and 12 plan-local (C-001 to C-012; C-009's `frame` flag clause
struck): 101 contract ids, each with one owner. Scenarios: 75 (38
original not withdrawn, 20 of the first amendment, S-3555 to S-3574, of
which S-3563 is replaced, and 17 of the second, S-3575 to S-3591), each
with one owner, plus the plan-local S-001 (T11R22). Withdrawn: 8
contracts and 16 scenarios, out of the table; amendment (2) withdraws
clauses only.

Every scenario's test name is the record's Scenarios `Test` column
where the record gives one; the test lives in the file of the owning
step.

## User-Experience Scenarios

The record's scenarios as amended are this track's, cited by id.
Plan-local scenario:

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | The owner opens a fixture record holding one diagram of each release 1 type (flowchart, activity, C4-style, sequence, state, class, ER) in the running console, in light and dark, then turns script off | With script, each block within its family's budget draws, one at a time after input pauses, as an image in the console's tokens, sized to its drawing, with one engine frame on the page; caption, takeaway and legend where due; "Diagram source" shows highlighted Mermaid; "Diagram as text" lists the steps; a node row link opens its anchor; a node comment reaches the inbox; a theme switch swaps the image without a redraw; Full view opens the image in a dialog; axe finds nothing. Without script, no frame and no image exist and caption, takeaway, legend, both `details` and every row read | Unsupported type, refusal, over a cap, a 33rd diagram show the highlighted source and the server pill of C-3505; a frame parse error, a refused configuration, a failed or silent engine, an image that does not decode show the C-3590 pill and open the source view; a diagram over its budget waits for "Draw diagram"; after 4 engine replacements the rest show "Reload to draw more diagrams"; counts that disagree show "Diagram as text may differ from the drawing"; none shows `hex-error` |

## Owner criteria and the tests that prove them

| Owner ask (`adr_0035` § Context, amendment § The owner's words) | End-to-end test |
|---|---|
| Diagrams in the console, Mermaid, in the console's own design | `t11.spec.ts` › "every release 1 type draws as an image in the console's tokens" (S-3555 against the real binary, light and dark, five projects) |
| Rendered within the browser | `t11.spec.ts` › "one engine frame after first paint draws near the viewport, one at a time; the page reads without script" (S-3576, S-3583, S-3570 against the real binary) |
| Highlighted | `t11.spec.ts` › "Diagram source highlights Mermaid and marks the failing line" (S-3535, C-3505, C-3590) |
| A large skill that makes agents encode structure as specific diagrams | `skill_text_t11.rs` (S-3544, S-3545, S-3546) in CI without a model; plugin-eval `diagram-*` and the second fidelity check (S-3547, C-3596) with a model |
| Node links and comments (C-3527, C-3545) | `t11.spec.ts` › `diagram-node-comment` (S-3537, browser half; S-3529's row link against the real binary) and `console_t11_comments.rs` › `node_comment_keys` |

Each browser test runs on the five projects and ends with an axe scan of
the view (0 violations and 0 incomplete with the image present, C-3592
as amended; contrast inside the image is proven by the token pairs of
C-3531).

## Probes (T11R1)

Run first, in T11R1's worktree and in throwaway worktrees (branches
`spike/t11r1-*`, never merged, removed with the pipeline), against the
exact bytes of `@mermaid-js/tiny@12.4.1` installed with `npm install
--ignore-scripts --save-exact` in a scratch directory (its SHA-256
recorded; T11R12's gate checks it equals `VENDOR.toml`'s, else P-2 and
P-3 re-run on the pinned file). Browser probes run in the pinned
Playwright image in Chromium, Firefox and WebKit, from a scratch harness
that serves a page and `/d/` with the record's exact CSPs (the frame
spike's recipe). Builds use `nice -n 10` and `-j 4`. Load (1-minute
average) is recorded beside every time and memory figure; a timing
probe waits up to 6 hours for a window with load below 4 for 2 minutes,
and without one it measures anyway and marks the figures loaded.

| Probe | Step | Measure | Pass rule | Fall-back in this plan |
|---|---|---|---|---|
| P-1 Parse verdict on configuration | T11R1.1 | `mermaid.parse(src)` in node with `jsdom` and inside a frame in the three engines, for: (a) `%%{init: {"theme":"dark"}}%%` on line 1; (b) the same directive mid-line after a statement; (c) the directive inside a node label; (d) front matter after two blank lines; (e) front matter on line 1; (f) a control source with neither | each of (a) to (e) either returns a non-empty `config` or throws, in node and all three engines; (f) returns an empty `config`; never a success with an empty `config` for (a) to (e) | the frame refuses on its own scan before `parse`: kind `refused` when the source holds `%%{` anywhere or its first non-blank line is `---`; the `config` check stays for every case where `parse` does report it; S-3559 and the C-3594 directive item assert the scan instead of "parse returns `config`"; the difference is a records catch-up request |
| P-2 Boot settings and the locked list | T11R1.2 | a scratch boot with C-3585's settings and a `secure` list of Mermaid's defaults plus every key the boot sets plus `dompurifyConfig`, `htmlLabels`, `fontFamily`, `look`, `layout` and every per-family block of 12.4.1; per key, a directive that tries to change it, sent through a boot without the `config` refusal, then `mermaid.getConfig()`; `maxTextSize: 16384` against 16,385 bytes; `maxEdges: 200` against 201 edges; `suppressErrorRendering`; whether 12.4.1 exports a type detector; the `diagramType` values the five C-3502 keys yield | every listed key unchanged after its directive in all three engines; both caps refuse; no error SVG drawn; the type set recorded; the final settings object and the list written into the note verbatim | a key the list fails to lock: the boot calls `mermaid.initialize` with the final settings before each render and compares the locked keys of `getConfig()` after it; a difference is `error` kind `render`. No detector: the type check runs on `parse`'s `diagramType` only (C-3585 allows it, "where the pinned version exports one"). A cap that does not refuse: the boot checks the source length (≤ 16,384) and, after `parse`, the edge count from the model accessors (≤ 200) itself and posts `error` kind `render`; preflight's caps already bound both on the server. An error SVG drawn despite `suppressErrorRendering`: the boot removes every element Mermaid inserted outside its container after a failed render and posts `error` kind `render` |
| P-3 Stall, memory, frames over time | T11R1.3 | the at-cap fixtures of `crates/hex/tests/fixtures/t11/at-cap/`, one per family, written by T11R2.3 (the largest source preflight accepts at the node, edge, participant, message and member caps with nodes × edges at most 20,000; each names the cap that bound it); per family and engine the longest page `requestAnimationFrame` gap while it renders, 5 cold runs; proportional set size of the browser's processes with 1 and 6 live frames, and while scrolling a 32-block record to the end and back under the six-live rule (create within one viewport height, remove beyond two), and with all 32 live for comparison | stall: longest gap ≤ 1,000 ms per family in each engine; memory: after scrolling to the end and back, at most 1.25 × the six-live figure in each engine (removed frames give memory back); the live count never exceeds 6; the measured maximum × 1.25 becomes the ceiling the 32-block test of C-3594 asserts | a family over 1 s: its `frame` flag in `TABLE` is false and it ships as source and text only (option E, C-3593), re-measured by T11R17 on an idle CI runner when the window was loaded, and flipped back to `true` by a C-009 integration commit when that run passes; lowering its caps is a records request. Memory not given back: the live cap becomes 3 (within C-3587's "at most 6"), re-measured; still not given back: cap 3 stands and a records request names the leak |
| P-4 Frame from the other loopback name | T11R1.4 | page on `127.0.0.1`, frame `src` absolute on `localhost` (and the reverse), CSPs with the exact entries; the longest page gap during the largest corpus flowchart and the at-cap flowchart; whether the frame runs in its own renderer process (Chromium and Firefox process lists); 0 CSP violations; messages with origin `"null"` still pass the checks | keep: the at-cap gap falls to ≤ 100 ms in at least 2 of 3 engines with 0 violations; else drop | either verdict: release 1 builds C-3584's same-name frame; "keep" becomes a records catch-up request to adopt it by amendment (C-3584 fixes the frame `src`), "drop" closes the residual-risk item in the note |
| P-5 Binary growth in tree | T11R1.5 | in a throwaway worktree, base against base plus a `Frame` `rust-embed` struct over a scratch `frame/dist/` (the pinned `mermaid.js`, placeholder `frame.html` and `boot.js` of 16 KiB each), referenced from `hex` so the linker keeps it; `cargo build --profile dist --locked -p hex`, x86_64 gnu, stripped | delta × 1.1 ≤ 1,048,576 B; the allowance ⌈delta × 1.1⌉ recorded | over: T11R13.4 does not raise `max_bytes` and T11R13 stops `blocked` before its embed merges; the frame slice ends there, the server slice stands as option E, and a records request asks for a larger allowance (C-3416 as amended); no other fall-back, because C-3593 fixes the embedding |

The note is
`.agents/research/hex-console-diagram-frame-probes-2026-12.md`, from the
shipped research template, with the C-001 verdict table, method, host,
load and the commands to re-run. A probe that fails takes its fall-back
and the run continues; none waits for a person. Amendment (2) supersedes
the fall-backs P-3 and P-5 took (four families off, live cap 3, the
frame slice stopped at T11R13) and P-2's SRI side finding: drawing
follows C-3574's budgets, memory C-3579's growth gate, the allowance is
735,311 B, and `integrity` is dropped. P-1's own scan and P-2's byte
check stand as C-3577 item 2.

## Budgets

Measured gates, not estimates. Bytes are zstd-3, KB = 1,024 B, measured
by `crates/hex-ui/tests/budget.rs` over a locally built bundle (`npm run
build` in `crates/hex-ui`, then `cargo test -p hex-ui --test budget --
--nocapture`) and by `task rust:size`.

| Budget | Limit | Gate | Owner |
|---|---|---|---|
| `hex-diagram.css` | 6,144 B, summed apart from `hex.css` (C-3099a) | S-3542, `budget.rs` | T11R14 (writes, splits, gates), T11R21 (final) |
| Diagram loader share of `hex.js` | 2,048 B: the bundle with the diagram loader minus the bundle built without it (C-3571 as amended; amendment (3)) | S-3542, `budget.rs` | T11R14 (gate), T11R15 (writes the loader, re-measures in its gate), T11R21 (final) |
| `hex-diagram.js` | the loader share plus the module ≤ 6,144 B (2,048 + 4,096), the diagram client module loaded only on a page with a `<hex-diagram>` block (amendment (3); meta ruling 2026-12-06, envelope) | `budget.rs` | T11R15 (writes, gates from T11R15.7), T11R21 (final) |
| Scripts on a page | the non-`gate-*` scripts the page loads: a plain page (`hex.js`) ≤ 35,840 B; a diagram page (`hex.js` and `hex-diagram.js`) ≤ 41,984 B (amendment (5)) | `budget.rs` | T11R15, T11R21 |
| `hex.css` | gains 0 B from T11; loses today's diagram rules when T11R14's split is bundled | `budget.rs` | T11R14, T11R21 |
| Frame set as served | ≤ 900 KB (921,600 B) for `frame.html`, `mermaid.js` and `boot.js` together; loaded only on a page with a rendered diagram and only after first paint; ≤ 3 requests for a page's first frame, counted apart from the 8-request limit (C-3099b) | `console_t11_budget.rs` › `frame_set_served_fits_c3099b` (T11R18), `budget.rs` › `frame_set_fits_c3099b` (written by T11R14, skipped while `frame/dist/frame.html` is absent; T11R18's gate asserts it ran), Playwright `diagram-budget` (S-3571) | T11R18 (both served encodings: zstd -19 stored, gzip -6 transcode; C-3578 item 4) |
| Requests | ≤ 8 on a diagram page outside the frame set, `hex-diagram.js` counted; a plain page requests neither `hex-diagram.css`, `hex-diagram.js` nor any `/d/` file (amendment (3)) | `budget.rs` › `plain_page_has_no_diagram_css` (S-3542), Playwright `diagram-budget` (S-3571) | T11R14, T11R18 |
| `hex` binary, x86_64 gnu, `--profile dist`, stripped | `max_bytes` at T11R13's base plus ⌈delta × 1.1⌉ with the zstd -19 embed: expected delta 668,464 B, allowance at most 735,311 B (C-3578 item 3), inside C-3416's 1,048,576 B; after the later of T10's and T11's last merges, measured plus 5% | `task rust:size` (T10P2), `size_allowance_t11` | T11R13; integration |
| Time, idle reference runner, three engines (C-3579 items 1, 2, 4) | automatic draw at each family's budget weight (nested-group and all-labelled fixtures included; sequence at its caps): page stall ≤ 300 ms; clicked draw at the caps ≤ 4 s; first drawing ≤ 1.5 s from the engine's creation; ten in view ≤ 3 s from first paint, click blocks not counted; a figure at a 1-minute load above 2 re-run once | `diagram-frame-bench.spec.ts` (S-3579, S-3572) in `diagram-frame-bench.yml`, `--workers=1 --retries=0`, load beside each number; not in the merge gate; locally report-only | T11R17; integration |
| Memory, 32 blocks (C-3579 item 5) | growth over the same browser's idle page ≤ 208 MB (Chromium), 340 MB (Firefox), 519 MB (WebKit), re-set by T11R17 with both variants held; at most one `iframe` at every sample | `diagram-frame-memory.spec.ts` (S-3578), merge gate | T11R16; T11R17 (re-set) |
| Engine watchdog | 10 s to `ready` and 10 s per `render` (C-3575 item 3, C-3579 item 3); at most 4 replacements per page life (C-3575 item 2) | S-3564, S-3584 | T11R15 |
| Colours inside a drawn SVG | no colour literal in a `style` attribute; computed paint only tokens, system colours, `none`, `transparent`, `currentColor` (C-3506 item 4) | `frame_svg_no_colour_literal` (S-3581) | T11R12 |
| Locked configuration keys | the computed list holds the probe's 57 and every key Mermaid reports, 58 at 12.4.1; the update script fails when the reported keys differ from `VENDOR.toml`'s record (C-3577 item 1, C-3509 item 3) | `frame_boot_locked_keys` (S-3586), `frame-vendor.test.mjs` | T11R12 |
| Reported, not gated (C-3579 items 6, 7) | ten typical diagrams over the idle page beside +92, +107, +161 MB; growth over 300 redraws of one block; the encoded URL length of the largest image | bench report | T11R17 |

**Manual or unmeasured** (amendment (2) § Residual risks and the cost
note's § Not measured), each with its owner or its deferral:

- Forced colours inside an image in Firefox and WebKit: a headed check
  per engine, listed as a manual item by T11R17 (C-3579 item 8); until
  then T11R15 opens "Diagram as text" under forced colours in every
  engine, and a pass becomes a records request.
- The idle runner: the stall and time gates bind only on
  `diagram-frame-bench.yml`'s GitHub-hosted run (T11R17), dispatched
  after the owner pushes the branch; until then every figure is the
  shared host's, and the budgets stand as the record sets them.
- Memory over a long session: deferred; nothing gates it. T11R17 reports
  growth over 300 redraws of one block, the nearest measured proxy.
- URL length of large images: reported by T11R17 for the largest image
  drawn; an image that fails to decode takes the failure path S-3589
  proves (T11R15).
- Also unmeasured and not gated: input latency during a draw, the cost of
  the second serialisation (T11R17's report shows its effect on memory),
  whether `color-scheme` on the `img` reaches the image.

## Order against the other tracks

| Owner | External start condition |
|---|---|
| T11R1, T11R2 | none: they merge a note, fixtures, a CI-only package and the lint config (`eslint.config.js` is in no T10 row), and their builds run in throwaway worktrees |
| T11R3 | none beyond T11R2 |
| T11R4 | T10P1 merged (with T10P1.9) and T10P2 merged (T10P1.3 moves the `mermaid` arm into `render/code.rs`, a T10P2 file; if the arm is still in `walk.rs` at T11R4's base, T10P1 alone); C-006 |
| T11R5, T11R6, T11R8, T11R9, T11R10, T11R11 | C-006 only (T11R10: `console_contract_render.rs` is T5's, done; T11R8: the named records under C-006, a busy file `deferred`) |
| T11R7 | T10P2 merged (`render/langs/` is its directory) |
| T11R12 | C-006 (`taskfiles/web.taskfile.yml`, `e2e/contrast.ts`) |
| T11R13 | T10P1 merged (`routes.rs`, `http/`, `crates/hex-ui/src/lib.rs`); T10P2 merged (`size.toml`, `dist-workspace.toml`) |
| T11R14 | T10P12 merged (`views/shell.rs`); T10P1 merged (`css/index.css`) |
| T11R15, T11R16, T11R17, T11R18 | C-006 |
| T11R19 | T10P12 merged (`render/ids.rs` after T10P1.9, `console/anchor/`). If T10P12 stands blocked or out of scope when T11R21 is ready, T11R19 is dropped by § Key Decisions, "Dropping a row": its row `failed` with the cause "deferred", diagram blocks stay targets as blocks, and node comments become a follow-up |
| T11R20 | T10P9 merged (so after T8P1 and T8P6, which T10P9 waits for) |
| T11R21 | T10P10 merged (`crates/hex-ui/assets/`, T10's rebuild first) |
| T11R22 | T10P13 merged (the comment client its node-comment case drives; no harness change, C-012). If T10P13 stands blocked or out of scope, T11R22 runs without that case and logs it |

T11 is not on the program's critical path; per C-3580 T8 does not wait
for it:

- **T10.** **Which wait on which T10 pipeline:** T10P1 and T10P2 gate
  T11R4 and through it the server slice; T10P2 gates T11R7 and T11R13;
  T10P12 gates T11R14 and T11R19, and through T11R14 the server-slice
  gate T11R11 and the whole frame slice; T10P10 gates T11R21; T10P13
  gates T11R22; T10P9 gates T11R20. **Start now:** T11R2; then T11R1
  and T11R3 after it. No file of T10P3 to T10P8, T10P11 or T10P14 is
  T11's; `crates/hex-ui/tests/budget.rs` and `eslint.config.js` are in
  no T10 row.
- **T7.** No shared file: T11 never touches `crates/hex-gate`,
  `console/gate/`, `console/inbox/`, `console/ws/`, `queue/` or
  `hex-decision`.
- **T8.** C-3580: T8 does not wait for T11; T8's release carries
  `hex-diagram` only if T11R20 has merged when T8 cuts it, else the
  skill ships next release. T8P1 never runs beside T11P2 (failed, never
  re-run) nor beside a T11 integration commit on the root `Cargo.toml`,
  `Cargo.lock` or `crates/hex/Cargo.toml` (§ Key Decisions; no T11 row
  lists them). T11R20 runs after T8P1 and T8P6 and passes T8P1's gates.
- **T9.** Last, after T11 at `State: review`; T11R20 edits
  `taskfiles/hex.taskfile.yml`, which T9P2 also edits.

**`hex/DESIGN.md`.** Every edit is checked as a delta against the count
before it, as T10's § Order against T11 states: T10P1 Edit 1 (+2),
T8P1's text (recounted ≤ 5,000), T10P9's merge Edit 2 (−9), T11R20
"ten" to "eleven" (0). T11R20 asserts with `kb lint --strict-budgets`
that the count is equal before and after its edit and at most 5,000.

**Agreement with T10's § Order against T11**
(`plan_hex_web_console_t10_component_set_ii.md`): the bundle (T10P10 is
T10's one rebuild, T11R21 the program's last), `hex/DESIGN.md` (deltas,
any order), the highlighter (T11R7 adds the `mermaid` row after T10P2;
T10P2.5 ships no `mermaid` language), the manifest and lint registry
(T11R4 after T10P1, now seven `diagram-*` rows, not eight), the budgets
(`hex-diagram.css` apart, 0 B to `hex.css`, the `hex.js` share now
2,048 B), the binary (T11's allowance now at most 1,048,576 B; the
later track's last merge sets measured plus 5%) and diagram nodes (the
block is the target until "Diagram as text" lands, then nodes through
T10P1.9's helper, T10P12's parts index and T10P13's client; T11R19
extends the helper's key check by the `n-<node id>` segment) all match
this plan. Requests to the T10 run: none; its § Order text names
"eight rules" and a "1,536 B" share, which the amended records change
(listed in this plan's report as a records catch-up, not a T10 task).

**Instruction for the T8 run:** in § Owner acts, item 1 (release dry
run), record whether T11R20 has merged (`hex-diagram` in `hex/hex.toml`
and `hex/publish.toml`, `hex/DESIGN.md` says eleven), and when
`crates/hex-ui/frame/vendor/VENDOR.toml` exists, that the latest
`diagram-supply.yml` run on the release commit is green (an advisory
blocks the release, § The vendored script). The program table's T8 row
names T11P2; read it as above.

**Instruction for the T9 run:** T9 executes after T11 stands at `State:
review` or later. The program row's alternative "or its T11P1 double
fail logged" no longer holds, because T11 continues after the re-plan;
the T11 row of the program table says so, and the T9 row's wording is a
request in this run's report.

## Parallelization

The contract steps write stubs that later pipelines own; those files are
listed under their owner.

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T11P1 | History. Covers C-3523 (engine spike gate, closed FAIL; its rows are C-3595's exit gate) | `.agents/research/hex-console-diagram-engine-spike-2026-12.md`, `crates/hex/tests/fixtures/diagrams/` (and its INDEX.md row, merged at a2a84f5) | 1 | — | review | merged |
| T11P2 | History: the contract wave for a server engine, failed 2026-12-06 with the double fail; never re-run, superseded by T11R4 | none merged, its planned list is in Execution Log 2026-12-06 re-plan | 2 | T11P1 | | failed |
| T11R1 | Covers C-001 (probes P-1 to P-5: parse verdict, boot settings and locked list, stall and memory at the caps, other loopback name, binary growth; the verdict table) | `.agents/research/hex-console-diagram-frame-probes-2026-12.md`, `.agents/research/INDEX.md` | 2 | T11R2 | review | merged |
| T11R2 | Covers C-3528, C-3588 (oracle half), S-3567 (oracle half) (the CI-only Mermaid oracle package: parse verdicts, model export, dependency tree; the at-cap fixtures; the lint config for vendored and generated code) | `crates/hex-ui/oracle/`, `crates/hex/tests/fixtures/t11/at-cap/`, `crates/hex-ui/eslint.config.js` | 1 | — | | merged |
| T11R3 | Covers C-3582, C-3522, C-3594 (advisory rule), C-010, S-3558 (vendored `mermaid.js`, its record, licences, pin test, update script, OSV workflow; by amendment (2) its `VENDOR.toml`, `frame-vendor.mjs`, `frame-vendor.test.mjs` and `console_t11_pin.rs` are T11R12's to edit) | `crates/hex-ui/frame/dist/mermaid.js`, `crates/hex-ui/frame/vendor/LICENSES.md`, `crates/hex-ui/scripts/frame-osv.mjs`, `crates/hex-ui/scripts/frame-osv.test.mjs`, `crates/hex-ui/scripts/fixtures/osv/`, `.github/workflows/diagram-supply.yml` | 2 | T11R2 | review | merged |
| T11R4 | Covers C-3501, C-3502, C-3504, C-3595, C-3574 (budget half), C-3406, C-3471 (registry rows), C-002, C-005, C-006, C-011, S-3539 (server contract wave: `TABLE` with a draw budget per family, `Outline` model, hubs, fence attributes, seven rule rows, timing filter, stubs) | `crates/hex/src/console/mod.rs`, `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/render/code.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/render/rules/mod.rs`, `crates/hex/src/console/render/rules/code.rs`, `crates/hex/src/console/diagram/mod.rs`, `crates/hex/src/console/diagram/types.rs`, `crates/hex/src/console/diagram/model.rs`, `crates/hex-ui/components.toml`, `crates/hex-ui/tests/manifest.rs`, `.config/nextest.toml`, `crates/hex/tests/console_t11_contracts.rs`, `crates/hex/tests/fixtures/t11/common/` | 1 | — | | merged |
| T11R5 | Covers C-3503, C-3513, C-3527, C-3550, C-3585 (server refusals), S-3505, S-3506 (preflight caps half) (preflight, refusals, lift, header, file-line map, link checks) | `crates/hex/src/console/diagram/preflight.rs`, `crates/hex/src/console/diagram/link.rs`, `crates/hex/tests/console_t11_preflight.rs`, `crates/hex/tests/fixtures/t11/preflight/` | 2 | T11R4 | review | merged |
| T11R6 | Covers C-3514, C-3588, C-3589, C-3574 (weight half), S-3506 (`Outline` caps half), S-3567, S-3568 (the source reader of five families, the `Outline` checks, member rows and `weight`, the differential test) | `crates/hex/src/console/diagram/reader/`, `crates/hex/src/console/diagram/check.rs`, `crates/hex/tests/console_t11_reader.rs`, `crates/hex/tests/fixtures/t11/reader/` | 2 | T11R4, T11R2 | hard | merged |
| T11R7 | Covers C-3413, C-3542 (tokenizer half) (the `mermaid` own language) | `crates/hex/src/console/render/langs/mermaid.rs`, `crates/hex/src/console/render/langs/mod.rs`, `crates/hex/tests/console_t11_tokenizer.rs` | 1 | — | | merged |
| T11R8 | Covers C-3471, C-3551, C-3552, C-008, S-3514, S-3540, S-3541, S-3553 (and the `_lint` halves of S-3502, S-3503, S-3505, S-3506, S-3519, S-3529, S-3568) (seven rules; the backfill of the named files) | `crates/hex/src/console/render/rules/diagram.rs`, `crates/hex/tests/console_t11_lint.rs`, `crates/hex/tests/console_t11_backfill.rs`, `crates/hex/tests/fixtures/t11/lint/`, `crates/hex/tests/fixtures/t11/backfill-files.txt`, `.agents/research/hex-console-diagrams-2026-12.md`, `.agents/adrs/adr_0009_system_design.md`, `.agents/adrs/adr_0013_system_design.md`, `.agents/adrs/adr_0029_rust_spine_runtime_floor.md`, `.agents/adrs/adr_0035_console_diagrams.md`, `.agents/plans/plan_adr_0003_config_surface.md`, `.agents/plans/plan_adr_0004_cross_repo_federation.md`, `.agents/plans/plan_adr_0005_archive_fold_back.md`, `.agents/plans/plan_adr_0008_discussion_mode.md`, `.agents/plans/plan_adr_0009_finalize_phase.md`, `.agents/plans/plan_adr_0010_execution_performance.md`, `.agents/plans/plan_adr_0011_nox_adversary.md`, `.agents/plans/plan_adr_0012_per_wp_effective_tier.md`, `.agents/plans/plan_adr_0013_runtime_contracts.md`, `.agents/plans/plan_adr_0014_instruction_diet.md`, `.agents/plans/plan_finding_severity.md`, `.agents/plans/plan_hex_discuss_ux_rework.md`, `.agents/plans/plan_hex_loop.md`, `.agents/plans/plan_hex_web_console_m1_skeleton.md`, `.agents/plans/plan_hex_web_console_t10_component_set_ii.md`, `.agents/plans/plan_hex_web_console_t2_spine_port.md`, `.agents/plans/plan_hex_web_console_t3_components.md`, `.agents/plans/plan_hex_web_console_t5_console.md`, `.agents/plans/plan_hex_web_console_t5_probes.md`, `.agents/plans/plan_hex_web_console_t6a_autonomy_text.md`, `.agents/plans/plan_hex_web_console_t6b_queue_verbs.md`, `.agents/plans/plan_hex_web_console_t7_gate.md`, `.agents/plans/plan_hex_web_console_t7_probes.md`, `.agents/plans/plan_hex_web_console_t8_flip_release.md`, `.agents/plans/plan_hex_web_console_t9_python_deletion.md`, `.agents/plans/plan_retro.md`, `.agents/plans/plan_scheduling_recursion.md`, `.agents/plans/plan_wave0_quick_wins.md`, `hex/evals/fixtures/exec-rust/repo/.agents/plans/plan_eval_feature.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_largest_real.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_pipelines.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_reference_real.md` | 3 | T11R5, T11R6 | | merged |
| T11R9 | Covers C-3526, C-3528, S-3526, S-3527, S-3528 (Rust hostile corpus through preflight and the reader, fuzz target, oracle refusal differential, `diagram-ci.yml`) | `crates/hex/fuzz/`, `crates/hex/tests/console_t11_security.rs`, `crates/hex/tests/fixtures/t11/hostile/`, `.github/workflows/diagram-ci.yml` | 3 | T11R5, T11R6, T11R2 | review | merged |
| T11R10 | Covers C-3004, C-3508, C-3574 (markup half), C-3505, C-3520, C-3521, C-3532, C-3540, C-3542, C-3543, C-3553, C-3592, C-3597, S-3501, S-3502, S-3503, S-3504, S-3506, S-3519, S-3520, S-3521, S-3529, S-3531, S-3535, S-3536, S-3575 (and the `_render` halves of S-3505, S-3526, S-3540, S-3568) (block markup with `data-draw` and the hidden toolbar, server pills, source view, text alternative, legend, no-script reading) | `crates/hex/src/console/diagram/block.rs`, `crates/hex/src/console/diagram/text.rs`, `crates/hex/tests/console_t11_render.rs`, `crates/hex/tests/console_contract_render.rs`, `crates/hex/tests/fixtures/t11/render/` | 3 | T11R5, T11R6, T11R7 | | merged |
| T11R14 | Covers C-3099a, C-3555, C-3556, C-3571, C-004, S-3542 (the block's page stylesheet split out of `hex.css`, the shell's conditional link and frame-hash meta, the page budgets) | `crates/hex-ui/css/hex-diagram.css`, `crates/hex-ui/css/index.css`, `crates/hex-ui/css/hex-dag.css`, `crates/hex-ui/css/base.css`, `crates/hex-ui/package.json`, `crates/hex-ui/tests/budget.rs`, `crates/hex/src/console/views/shell.rs`, `crates/hex/tests/console_t11_page.rs` | 4 | T11R10 | | merged |
| T11R11 | Covers C-3084, C-3525, C-3554, C-3581, C-3598, C-009, S-3516, S-3525, S-3574 (delete the subset renderer; the server-slice gate) | `crates/hex/src/console/layout/mod.rs`, `crates/hex/src/console/layout/parse.rs`, `crates/hex/src/console/layout/drawing.rs`, `crates/hex/tests/console_contract_layout.rs`, `crates/hex/tests/console_t11_slice.rs` | 5 | T11R8, T11R9, T11R10, T11R14 | | merged |
| T11R12 | Covers C-3530, C-3531, C-3585, C-3577, C-3506, C-3509, C-3576 (frame half), C-3589 (frame count half), C-3591, C-3582 (built half), C-3578 (`.zst` half), S-3557, S-3558 (as amended), S-3581, S-3586, S-3588 (frame documents: template, long-lived engine boot, frame theme as `themeCSS`, two serialisations, build script with zstd copies, test boots, drift, colour, locked-key and fidelity gates; the vendor record's key list, absence evidence, sanitiser scan and waiver wording) | `crates/hex-ui/frame/frame.template.html`, `crates/hex-ui/frame/dist/frame.html`, `crates/hex-ui/frame/dist/boot.js`, `crates/hex-ui/frame/dist/frame.html.zst`, `crates/hex-ui/frame/dist/boot.js.zst`, `crates/hex-ui/frame/dist/mermaid.js.zst`, `crates/hex-ui/frame/dist/test/`, `crates/hex-ui/web/frame/`, `crates/hex-ui/css/diagram-frame.css`, `crates/hex-ui/scripts/build-frame.mjs`, `crates/hex-ui/e2e/contrast.ts`, `taskfiles/web.taskfile.yml`, `crates/hex/tests/console_t11_documents.rs`, `crates/hex-ui/tests/console/diagram-frame-boot.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-fidelity.spec.ts`, `crates/hex/tests/fixtures/t11/boot/`, `crates/hex-ui/scripts/frame-vendor.mjs`, `crates/hex-ui/scripts/frame-vendor.test.mjs`, `crates/hex-ui/scripts/fixtures/frame-vendor/`, `crates/hex-ui/frame/vendor/VENDOR.toml`, `crates/hex/tests/console_t11_pin.rs` | 3 | T11R1, T11R3 | | merged |
| T11R13 | Covers C-3081, C-3083, C-3416, C-3524, C-3570, C-3578, C-3583, C-3584, S-3556, S-3582 (zstd embed, frame hash over the plain files, route class `frame`, headers and encodings, page `frame-src`, size allowance within 735,311 B, attribution) | `crates/hex-ui/src/lib.rs`, `crates/hex-ui/src/frame.rs`, `crates/hex/src/console/diagram/frame.rs`, `crates/hex/src/console/routes.rs`, `crates/hex/src/console/http/handlers.rs`, `crates/hex/src/console/http/reply.rs`, `crates/hex/src/console/http/mod.rs`, `crates/hex/src/console/http/tests.rs`, `crates/hex/tests/console_contract_http.rs`, `crates/hex/tests/console_contract_core.rs`, `crates/hex/tests/console_t11_frame.rs`, `crates/hex/size.toml`, `dist-workspace.toml` | 4 | T11R12 | review | merged |
| T11R15 | Covers C-3439, C-3541, C-3544, C-3546, C-3556 (client half), C-3573, C-3574, C-3575, C-3576 (page half), C-3584 (browser half), C-3586, C-3587, C-3590, C-3592 (browser half), C-3506 (page half), C-3507, C-3599, C-012, S-3530, S-3532, S-3533, S-3534, S-3538, S-3543, S-3555, S-3563, S-3564, S-3565, S-3566, S-3569, S-3570, S-3573, S-3575 (browser half), S-3576, S-3577, S-3583, S-3584, S-3585, S-3587, S-3589, S-3590 (client engine, draw queue and idle gate, images and theme variants, messages, pills, sizing, Full view, keys, contract, gallery, browser specs) | `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/web/elements/hex-diagram-load.ts`, `crates/hex-ui/web/elements/hex-diagram.test.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/contracts/hex-diagram.md`, `crates/hex-ui/gallery/diagrams.html`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`, `crates/hex-ui/tests/console/diagram-fixtures.ts`, `crates/hex-ui/tests/console/diagram-frame-render.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-lifecycle.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-idle.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-watchdog.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-agreement.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-theme.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-zoom.spec.ts`, `crates/hex-ui/tests/console/diagram-keyboard.spec.ts`, `crates/hex-ui/tests/console/diagram-css-on-morph.spec.ts`, `crates/hex-ui/tests/console/diagram-no-js.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-axe.spec.ts`, `crates/hex/tests/fixtures/t11/frame/` | 6 | T11R13, T11R11 | hard | merged |
| T11R16 | Covers C-3594, C-3579 (memory gate), S-3559, S-3560, S-3561, S-3562, S-3578, S-3580, S-3591 (browser security corpus: refusals, forged version 2 messages, navigation, hostile and GHSA paths, hostile image strings, corpus, 32-block memory growth and one `iframe`) | `crates/hex-ui/tests/console/diagram-frame-refusals.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-messages.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-navigation.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-hostile.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-corpus.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-memory.spec.ts`, `crates/hex/tests/fixtures/t11/frame-security/` | 7 | T11R15 | review | merged |
| T11R17 | Covers C-3572, C-3579, C-3593, S-3572, S-3579 (render benchmark: automatic draw ≤ 300 ms at the budgets, clicked draw ≤ 4 s at the caps, first and ten-in-view times, memory ceilings re-set, reports, forced-colours manual item, CI workflow) | `crates/hex-ui/tests/console/diagram-frame-bench.spec.ts`, `.github/workflows/diagram-frame-bench.yml`, `crates/hex/tests/fixtures/t11/bench/` | 7 | T11R15, T11R1 | | merged |
| T11R18 | Covers C-3099b, C-3578 (served sizes), S-3571 (frame-set load and request budget in the browser, both served encodings under 900 KB) | `crates/hex-ui/tests/console/diagram-budget.spec.ts`, `crates/hex/tests/console_t11_budget.rs` | 7 | T11R15 | | merged |
| T11R19 | Covers C-3434, C-3545, C-007, S-3537 (node comment targets) | `crates/hex/src/console/diagram/comments.rs`, `crates/hex/src/console/render/ids.rs`, `crates/hex/src/console/anchor/`, `crates/hex/tests/console_t11_comments.rs` | 4 | T11R10 | | merged |
| T11R20 | Covers C-3560, C-3561, C-3562, C-3563, C-3564, C-3565, C-3566, C-3567, C-3568, C-3569, C-3596, S-3544, S-3545, S-3546, S-3547, S-3548, S-3549 (the `hex-diagram` skill, hooks, templates, manifests, DESIGN edit, evals, lint grader, second fidelity check) | `hex/hex-diagram/`, `hex/hex-core/SKILL.md`, `hex/hex-core/references/protocol.md`, `hex/hex-core/references/record-blocks.md`, `hex/hex-discuss/SKILL.md`, `hex/hex-architect/SKILL.md`, `hex/hex-plan/SKILL.md`, `hex/hex-review/SKILL.md`, `hex/hex-execute/SKILL.md`, `hex/hex-init/assets/templates/adr.md`, `hex/hex-init/assets/templates/plan.md`, `hex/hex.toml`, `hex/publish.toml`, `hex/DESIGN.md`, `hex/README.md`, `hex/CHANGELOG.md`, `README.md`, `hex/evals/case_run.py`, `hex/evals/tests/test_case_run.py`, `hex/evals/plugin-eval/evals/diagram-adr-structure/`, `hex/evals/plugin-eval/evals/diagram-plan-sequence/`, `hex/evals/plugin-eval/evals/diagram-discuss-flow/`, `hex/evals/plugin-eval/evals/diagram-review-sequence/`, `hex/evals/plugin-eval/evals/diagram-type-choice/`, `hex/evals/plugin-eval/evals/diagram-none-when-trivial/`, `hex/evals/plugin-eval/evals/diagram-trigger/`, `hex/evals/plugin-eval/evals/diagram-lint-clean/`, `taskfiles/hex.taskfile.yml`, `crates/hex/tests/skill_text_t11.rs` | 4 | T11R8, T11R9 | | merged |
| T11R21 | Covers C-003, C-3571 (final measurement), S-3542 (final measurement) (the program's last bundle rebuild, baselines, budgets) | `crates/hex-ui/assets/hex.js`, `crates/hex-ui/assets/hex-diagram.js`, `crates/hex-ui/assets/hex.css`, `crates/hex-ui/assets/hex-diagram.css`, `crates/hex-ui/CONTRACTS.md`, `crates/hex-ui/e2e/__snapshots__/` | 8 | T11R15, T11R18 | | merged |
| T11R22 | Covers S-001, S-3537 (browser half), S-3520 (browser half) (end to end over the real binary, the definition of done) | `crates/hex-ui/tests/console/t11.spec.ts`, `crates/hex/tests/fixtures/console-t11/` | 9 | T11R16, T11R19, T11R21 | | merged |

```mermaid
graph TD
    accTitle: Pipeline waves of the re-planned track T11
    accDescr: The oracle package starts now, the probes and the vendored script follow it; the server slice runs after T10P1 and T10P2 and ends in the subset deletion; the frame slice follows it; comments, the skill, the bundle and the end-to-end run close the track.
    subgraph W1["Wave 1 - T11R2 now; T11R4 and T11R7 after T10P2"]
        T11R2[T11R2 oracle, at-cap fixtures, lint config]
        T11R4[T11R4 server contract wave]
        T11R7[T11R7 Mermaid tokenizer]
    end
    subgraph W2["Wave 2"]
        T11R1[T11R1 probes]
        T11R3[T11R3 vendored script]
        T11R5[T11R5 preflight]
        T11R6[T11R6 reader]
    end
    subgraph W3["Wave 3"]
        T11R8[T11R8 lint and backfill]
        T11R9[T11R9 Rust security]
        T11R10[T11R10 block and text]
    end
    subgraph W4["Wave 4"]
        T11R14[T11R14 page CSS and shell - after T10P12]
        T11R19[T11R19 node comments - after T10P12]
        T11R20[T11R20 skill - after T10P9]
    end
    subgraph W5["Wave 5 - server slice gate"]
        T11R11[T11R11 subset deletion]
    end
    subgraph W6["Wave 6 to 8 - frame slice"]
        T11R12[T11R12 frame documents]
        T11R13[T11R13 route and embed]
        T11R15[T11R15 client lifecycle]
    end
    subgraph W9["Wave 9"]
        T11R16[T11R16 browser security]
        T11R17[T11R17 bench]
        T11R18[T11R18 frame budget]
    end
    subgraph W10["Wave 10 to 11"]
        T11R21[T11R21 final bundle - after T10P10]
        T11R22[T11R22 end to end - after T10P13]
    end
    T11R2 --> T11R1 & T11R3 & T11R6 & T11R9
    T11R4 --> T11R5 & T11R6
    T11R5 --> T11R8 & T11R9 & T11R10
    T11R6 --> T11R8 & T11R9 & T11R10
    T11R7 --> T11R10
    T11R10 --> T11R14 & T11R19
    T11R8 --> T11R11 & T11R20
    T11R9 --> T11R11 & T11R20
    T11R10 --> T11R11
    T11R14 --> T11R11
    T11R11 --> T11R15
    T11R1 --> T11R12 & T11R17
    T11R3 --> T11R12
    T11R12 --> T11R13
    T11R13 --> T11R15
    T11R15 --> T11R16 & T11R17 & T11R18 & T11R21
    T11R18 --> T11R21
    T11R16 --> T11R22
    T11R19 --> T11R22
    T11R21 --> T11R22
```

**Critical path:** T11R4 → T11R6 → T11R10 → T11R14 → T11R11 → T11R12 →
T11R13 → T11R15 → T11R18 → T11R21 → T11R22. External pacing items:
T10P1 and T10P2 (T11R4), T10P2 (T11R7, T11R13), T10P12 (T11R14,
T11R19), T10P10 (T11R21), T10P13 (T11R22), T10P9 (T11R20). T11R1 joins
the path only if its quiet-window wait outlasts the server slice.

**Shippable after wave:** 5 — the server slice (option E): every
release 1 diagram shows caption, takeaway, legend, highlighted source
and a text alternative read without script, the seven rules lint, the
backfill holds, the block's stylesheet loads apart, and the subset
renderer is gone; it reaches the binary with a bundle rebuild (T11R21,
or T11R21 after the frame rows are dropped). Wave 9 adds drawing in the
frame with its security tests, budgets and bench; wave 11 adds the
rebuilt bundle and the end-to-end proof. The skill ships from wave 4
(T11R20) on its own, in T8's release if merged by its cut. Nothing
reaches a user before a release, which is T8's act or a later one.

Width: at most 3 pipelines run at once (the brief's cap for a 12-core
machine shared with other runs); wave 2 holds four, so one of them
waits. Waves 5 to 8 and 10 to 11 are serial by the record's order (the
server-slice gate, then documents, then the route that embeds them,
then the client) and by the single rebuild.

## Implementation Steps

> **Contract-first TDD:** each slice's contract step commits the stubs
> and contract tests of that slice before the slice's other pipelines
> start (T11R4 for the server slice; T11R12 and T11R13 for the frame
> slice); inside every step the work is Stub → Specify → Implement: the
> step's tests are written first and seen failing (or, for an ignored
> stub, un-ignored and seen failing) before any production line.
> **Step feedback** runs the step's own tests once with the narrowest
> command (`cargo nextest run -p hex --test console_t11_<area>`; `node
> --test web/frame/boot.test.ts`; `task console:e2e -- tests/console/<spec>`).
> Steps follow the installed `rust-quality`, `rust-cargo`,
> `typescript-quality`, `css-theming`, `ux-quality` and `code-docs`
> rules; T11R20 also follows `ai-config-authoring` and `grim-authoring`.
> **Pipeline gate** (every pipeline, before its merge): `cargo fmt
> --check`, `cargo clippy --workspace --all-targets --locked -- -D
> warnings`, the clippy ratchet and the suppressions ceiling, its own
> test files, `console_t11_contracts.rs` and the T5 console contract
> tests green, `kb lint` clean. A web pipeline adds `npm run check` in
> `crates/hex-ui`, `task web:check`, its specs through `task console:e2e`
> in the pinned image on all five projects (bundle built locally, then
> `git checkout -- crates/hex-ui/assets/ crates/hex-ui/CONTRACTS.md`,
> C-003), the budget ledger of C-004 and a clean `git status` for those
> generated paths. `task web:verify`'s asset and contract drift checks
> stay red from T11R10's CSS edit until T11R21 by design. Each owner's
> first code step removes its `#[ignore = "T11R<n>: stub"]` marks and
> sees them fail. Fixtures are reused from
> `crates/hex/tests/fixtures/diagrams/` (197 files, `hostile/`
> included); a step adds a fixture only where none of them fits, under
> its own `crates/hex/tests/fixtures/t11/<area>/`. Worker classes:
> `hard` pipelines run the `deep` class, all others `standard`.
> **External start check.** `hex next` reads only the Depends on
> column, so it offers T11R4 and T11R7 now (and later T11R13, T11R14
> and T11R19 to T11R22) before their T10 condition holds. The orchestrator checks
> § Order against the other tracks before dispatch; and each of those
> pipelines' first step begins by checking its row there against
> `git log --merges --oneline hex/hex-web-console` and the T10 plan's
> Status cells, and returns `blocked` with no edit when it does not
> hold.

### History: T11P1 and T11P2

The two sections below are the first plan's, unchanged; T11P1 merged,
T11P2 failed and is never re-run.

#### T11P1 — engine spike gate (class standard, mark review)

Gate: the note holds a measured value and a verdict for each row of
§ Spike gate, `kb lint` is clean, and the worktree's spike code is not in
the merge (the diff touches only the three Expected Files).

- [ ] **Step T11P1.1:** Corpus. Collect A (`git grep -n -E '^```mermaid'
  -- '*.md' ':!.claude/'`, headers of release 1 only, de-duplicated by
  normalised source), B (the note's § 4 blocks) and C (Mermaid's
  `docs/syntax/{flowchart,sequenceDiagram,stateDiagram,classDiagram,entityRelationshipDiagram}.md`
  at tag `mermaid@12.4.1`, release 1 features only) and D (the C-3528
  engine-hostile set) into `crates/hex/tests/fixtures/diagrams/{repo,note,docs,hostile}/`,
  one `.mmd` file per diagram; `MANIFEST.toml` lists each with its
  origin (path and line, or URL at the tag), family and set. Run R9 in a
  scratch npm directory outside the repository and drop what Mermaid
  rejects, listing it.
  - Files: `crates/hex/tests/fixtures/diagrams/`
  - Covers: C-3523
- [ ] **Step T11P1.2:** Spike build. In the worktree only: the engine as
  `mermaid-rs-renderer = { version = "=0.3.1", default-features = false }`,
  a spike `console::diagram::engine` module with the C-3510 trait, a
  spike `__diagram-worker` that reads one source on stdin and writes the
  geometry JSON, and a spike preflight applying C-3513 step 2. Measure R1
  (base and spike, stripped, `--profile dist --locked`), R2 (eight
  targets per § Key Decisions; `dist plan`), R3 (`cargo deny check
  advisories bans licenses sources`; publish dates from crates.io). Not
  merged.
  - Files: none merged
  - Covers: C-3523
- [ ] **Step T11P1.3:** Behaviour rows. R4, R5 (S-3508's harness under
  `strace`), R6, R7 (with the 20-diagram review of screenshots in the
  pinned Playwright image), R8, R10, R11, R13.
  - Files: none merged
  - Covers: C-3523
- [ ] **Step T11P1.4:** Time row R12: wait up to 6 hours for a quiet
  window (Monitor on `/proc/loadavg`), measure CPU p95 of 20 runs per
  corpus diagram and the synthetic diagrams at the caps; apply the
  flowchart tune once if a flowchart row fails.
  - Files: none merged
  - Covers: C-3523, C-3572
- [ ] **Step T11P1.5:** Ladder. On any row's ladder step 2, repeat
  T11P1.2 to T11P1.4 on `merman`; on a double fail write `FAIL` and stop
  (§ Spike gate, ladder step 3).
  - Files: none merged
  - Covers: C-3523, C-001
- [ ] **Step T11P1.6:** The note
  `.agents/research/hex-console-diagram-engine-spike-2026-12.md` from the
  shipped research template: method, host, load, one row per gate with
  value and verdict, the verdict table C-001 names (engine, version,
  delta, allowance, `PathKind`, arrowhead source, serialisation, flowchart
  route, worker mode, caps), upstream issues to file, and the commands to
  re-run; its row in `.agents/research/INDEX.md`. `kb lint` clean.
  - Files: `.agents/research/hex-console-diagram-engine-spike-2026-12.md`, `.agents/research/INDEX.md`
  - Covers: C-3523, S-3523

#### T11P2 — contract wave (class standard)

Gate: § Contract wave.

- [ ] **Step T11P2.1:** Dependencies and allowance. Workspace
  dependencies per the verdict (`mermaid-rs-renderer = "=0.3.1"`,
  `default-features = false`, or `merman` per the ladder),
  `unicode-width` and `unicode-segmentation`; `crates/hex/Cargo.toml`'s
  `rustix` features gain `process` (the workspace entry already has it);
  the verdict's `[profile.dist.package.<crate>] opt-level = "s"` lines in
  the root `Cargo.toml` when R1's tune was applied; `deny.toml` allows each licence R3 recorded, each with its crate named
  and a REMOVE-when comment; every new crate is named by a stub type so
  `cargo shear` passes. `crates/hex/size.toml`: `max_bytes` rises by
  ⌈delta × 1.1⌉ (≤ 5,242,880 B) from the value at this pipeline's base,
  with fields `t11_delta_bytes` and `t11_allowance_bytes`. The pin test
  `engine_pin` (S-3522) and `size_allowance_t11` (S-3550).
  - Files: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex/Cargo.toml`, `crates/hex/size.toml`, `crates/hex/tests/console_t11_contracts.rs`
  - Covers: C-3522, C-3570, C-3416, S-3522, S-3550
- [ ] **Step T11P2.2:** Table and model. `diagram/types.rs`: `TABLE` with
  the five keys of C-3502, header reading, the C-3504 pointers;
  `diagram/model.rs`: `Preflighted`, `Ir`, `ShadowIr`, `Geometry`,
  `Shape`, `Head`, `Line`, `PathKind`, `EngineError`, the wire-visible
  shapes, all `serde` with `deny_unknown_fields`. Contract tests for the
  table and the enums.
  - Files: `crates/hex/src/console/diagram/types.rs`, `crates/hex/src/console/diagram/model.rs`, `crates/hex/tests/console_t11_contracts.rs`
  - Covers: C-3501, C-3502, C-3504, C-3517
- [ ] **Step T11P2.3:** Hubs and stubs. `console/mod.rs` gains `pub mod
  diagram`; `diagram/mod.rs` holds `render_block`, the lint entry, a
  `fuzz_source(&[u8])` entry under `test-seams` composed of the
  contracted functions, and the service handle (a `RenderCtx` field when
  every construction site uses `Default`, else a process-wide
  `OnceLock`; the choice is logged); `walk.rs` and `code.rs` send every
  `mermaid` fence and `diagram` container to `render_block`, and any
  other language stays a code block (C-3501); today's subset call moves,
  behaviour unchanged, into `diagram/flow.rs`; `cli.rs` adds the hidden
  `__diagram-worker` verb (absent from `--help`) and, under
  `test-seams`, the stub marker; `server.rs` owns the supervisor and
  kills every child on shutdown; `views/topic.rs` takes the injected touch of a finished
  job; `mcp/call.rs` shares the service; `render/mod.rs` and
  `rules/mod.rs` register `rules/diagram.rs` and, if absent, the eight
  rows; `render/mod.rs`'s `Rendered` gains `has_diagram: bool`, which
  `walk.rs` ORs from each `render_block` result (the stub returns
  false; T11P7's block sets it when it emits a stage, T11P9's shell reads
  it); `langs/mod.rs` registers `mermaid`. Stubs, each listed under its
  owner: `preflight.rs`, `ir.rs`, `shadow.rs`, `link.rs` (T11P3);
  `engine/mod.rs`, `engine/input.rs`, `wire.rs`, `worker.rs`,
  `supervise.rs` (T11P4); `langs/mermaid.rs` (T11P5);
  `rules/diagram.rs` (T11P6); `emit.rs`, `cache.rs`, `schedule.rs`,
  `block.rs`, `text.rs` (T11P7, `schedule.rs` keeping today's output);
  `flow.rs` (T11P11); `comments.rs` returning no target (T11P12);
  `gallery/diagrams.html` (T11P8). The grep test `engine_named_once`
  (S-3509).
  - Files: `crates/hex/src/console/mod.rs`, `crates/hex/src/console/diagram/mod.rs`, `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/render/code.rs`, `crates/hex/src/cli.rs`, `crates/hex/src/console/server.rs`, `crates/hex/src/console/views/topic.rs`, `crates/hex/src/mcp/call.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/render/rules/mod.rs`, `crates/hex/src/console/render/langs/mod.rs`, `crates/hex/tests/console_t11_contracts.rs`, `crates/hex/tests/fixtures/t11/common/`
  - Covers: C-3501, C-3510, C-3471, C-001, C-002, C-005, C-006, S-3509
- [ ] **Step T11P2.4:** Fence attributes. `components.toml`'s `mermaid`
  `[[fence]]` row gains `render` (bool) and `desc` (string ≤ 200
  characters) per C-3406 as amended; the `diagram` row's `targets`
  stays `[]` (the block is the target until T11P12, whose merge carries
  the row's node target pattern as a C-002 integration commit on
  `components.toml` and `tests/manifest.rs`, checked by T10's
  `every_directive_declares_targets` in T11P12's gate); the gallery list gains `diagrams.html`; `tests/manifest.rs` and
  `fence_section_equals_the_record` follow; `mermaid_fence_attrs`
  (S-3539).
  - Files: `crates/hex-ui/components.toml`, `crates/hex-ui/tests/manifest.rs`, `crates/hex/tests/console_t11_contracts.rs`
  - Covers: C-3406, C-3550, S-3539

### Pipeline steps

#### T11R1 — probes (class standard, mark review)

Gate: the note holds a measured value, a verdict and, on a fail, the
fall-back taken for each probe of § Probes; the C-001 verdict table is
complete; `kb lint` clean; the diff touches only the two Expected
Files (spike code stays in `spike/t11r1-*` worktrees, removed with the
pipeline). A verdict that sets a family's `frame` flag to false, or the
live cap to 3, is applied by the orchestrator as a C-009 integration
commit on `diagram/types.rs` once T11R4 has merged, and before T11R12.
(Superseded by `adr_0035` amendment (2): no `frame` flag, no live cap.)

- [ ] **Step T11R1.1:** P-1. Scratch npm directory with
  `mermaid@12.4.1`, `@mermaid-js/tiny@12.4.1` and `jsdom` at exact pins
  (`--ignore-scripts`); record the SHA-256 of `mermaid.tiny.js`. Write
  the six P-1 sources first, with the expected outcome per case, then
  run them in node and in a scratch frame in the three engines. Record
  per case and engine: `config` content, thrown message, or success.
  Commit the rows into the note draft.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`
  - Covers: C-001
- [ ] **Step T11R1.2:** P-2. The scratch boot with C-3585's settings;
  one directive per proposed locked key, the two cap checks,
  `suppressErrorRendering`, the detector and the type set of the five
  C-3502 keys. Write the final settings object and the locked list into
  the note verbatim, with the fall-back taken if a key failed.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`
  - Covers: C-001
- [ ] **Step T11R1.3:** P-3. On T11R2's at-cap fixtures, build the
  32-block and 12-block scratch pages; measure stall and memory as
  § Probes says, waiting for a quiet window first. Record per family
  and engine the longest gap and load, the memory figures, the ceiling,
  the live cap and each family's `frame` flag.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`
  - Covers: C-001
- [ ] **Step T11R1.4:** P-4, the other loopback name: both directions,
  the gap on the largest corpus flowchart
  (`crates/hex/tests/fixtures/diagrams/`, by byte size) and the at-cap
  flowchart, process isolation, violations, message checks; the keep or
  drop verdict.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`
  - Covers: C-001
- [ ] **Step T11R1.5:** P-5, binary growth, in the throwaway worktree
  `spike/t11r1-bin`: base and base plus embed, `--profile dist --locked`,
  stripped, x86_64 gnu; the delta, the allowance, the verdict.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`
  - Covers: C-001
- [ ] **Step T11R1.6:** The note from the shipped research template:
  method, host, load, the probe table with value, verdict and fall-back,
  the C-001 verdict table, the records catch-up requests the probes
  raise (P-1 scan path, P-3 caps or leak, P-4 keep, P-5 allowance), the
  commands to re-run; its row in `.agents/research/INDEX.md`. `kb lint`
  clean.
  - Files: `.agents/research/hex-console-diagram-frame-probes-2026-12.md`, `.agents/research/INDEX.md`
  - Covers: C-001

#### T11R2 — the oracle package (class standard)

Gate: pipeline gate; `npm run check` in `crates/hex-ui`; `node --test`
over the package's own tests green; `npm ci` reproduces
`package-lock.json`; nothing under `oracle/` is embedded or bundled
(0 B shipped; `cargo test -p hex-ui --test budget` unchanged).

- [ ] **Step T11R2.1:** `crates/hex-ui/oracle/` as its own npm package:
  `package.json` with `mermaid` 12.4.1, `@mermaid-js/tiny` 12.4.1 and
  `jsdom` at exact pins, `"private": true`, its own lockfile, a
  `.gitignore` for `node_modules/`. Tests first (`oracle.test.mjs`, run
  by `node --test`): `parse.mjs` reads a list of `.mmd` paths and writes
  JSON per source: accepted or the error, `diagramType`, whether the
  result holds `config`, and whether Mermaid's model yields any link,
  `click`, style, `classDef` or class assignment other than `human` and
  `agent`; a negative control of two broken sources is rejected. Each
  child run carries a timeout.
  - Files: `crates/hex-ui/oracle/`
  - Covers: C-3528
- [ ] **Step T11R2.2:** `model.mjs`: per accepted source, through
  `mermaid.mermaidAPI.getDiagramFromText` and the `db` accessors of the
  frame spike note (flowchart vertices and edges, sequence actors and
  messages, state states and relations, class classes and relations,
  ER entities and relationships), the node ids, labels, edge endpoints
  and the two counts, as sorted JSON; `deps.mjs`: the resolved
  production dependency tree of `mermaid` (`npm ls --omit=dev --all
  --json`) with each package's licence field, or `null` where none. Tests
  over three corpus fixtures with known answers, one per kind of
  accessor.
  - Files: `crates/hex-ui/oracle/`
  - Covers: C-3588, S-3567
- [ ] **Step T11R2.3:** At-cap fixtures, one `.mmd` per family in
  `crates/hex/tests/fixtures/t11/at-cap/`: the largest source preflight
  accepts at the node, edge, participant, message and member caps with
  nodes × edges at most 20,000, each with a `%%` line naming the cap
  that bound it. `oracle/at-cap.test.mjs` first: each file is accepted by
  Mermaid through `parse.mjs` and stays within every C-3513 and C-3589
  cap as the record states them (byte, line, token and nesting counts
  in the script; node and edge counts from `model.mjs`).
  - Files: `crates/hex/tests/fixtures/t11/at-cap/`, `crates/hex-ui/oracle/`
  - Covers: C-3588
- [ ] **Step T11R2.4:** `crates/hex-ui/eslint.config.js`: ignore
  `oracle/`, `frame/dist/` and `frame/vendor/`; a scoped override for
  `web/frame/boot.ts` that allows `innerHTML` on that file only, with a
  one-line comment naming why (§ Key Decisions). Check first that `npx
  eslint --max-warnings 0 .` in `crates/hex-ui` reports a planted
  `innerHTML` in a scratch `web/elements/x.ts` and not in a scratch
  `web/frame/boot.ts`, then remove both scratch files; `npm run check`
  green.
  - Files: `crates/hex-ui/eslint.config.js`
  - Covers: C-3585

#### T11R3 — the vendored script (class standard, mark review)

Gate: pipeline gate; `cargo nextest run -p hex --test console_t11_pin`
green; `node --test scripts/frame-vendor.test.mjs
scripts/frame-osv.test.mjs` in `crates/hex-ui` green; `frame-osv.mjs`
run once locally against the live OSV API (result in the merge note;
offline: recorded as CI-only); `actionlint` clean on the new workflow
when installed.

- [ ] **Step T11R3.1:** The pin test first:
  `crates/hex/tests/console_t11_pin.rs` (`sha2` is a `crates/hex`
  dependency). `frame_asset_pin` (S-3558) fails unless the SHA-256 of
  `crates/hex-ui/frame/dist/mermaid.js` equals `VENDOR.toml`'s, the
  version equals the oracle package's pin, every `inlined` entry's
  licence (or its `option`) is in `deny.toml`'s `[licenses] allow` (read
  from the file), no `elkjs` entry is `inlined` and the file holds no
  `elkjs` string. Seen red on the empty tree, then on a scratch copy
  with a planted wrong byte, a removed entry and an MPL-only licence.
  - Files: `crates/hex/tests/console_t11_pin.rs`
  - Covers: C-3582, S-3558
- [ ] **Step T11R3.2:** Licence facts, then the vendor script. Read
  `khroma`'s licence file in the installed package (and its upstream
  repository at the same version) and the Unlicense package of the
  install tree; record name, version and licence of each.
  `scripts/frame-vendor.test.mjs` first, over a small fake package
  directory under `scripts/fixtures/`: refuses a version published less
  than 3 days ago (registry `time` field, injected); marks a candidate
  `inlined` only on bundle evidence (§ The vendored script,
  "Licences"); writes identical output twice (determinism). Then
  `scripts/frame-vendor.mjs`: reads `oracle/node_modules`, takes the
  candidates from `deps.mjs`, copies `dist/mermaid.tiny.js` to
  `crates/hex-ui/frame/dist/mermaid.js`, writes
  `crates/hex-ui/frame/vendor/VENDOR.toml` (package, version, published,
  npm integrity, `sha256`, `sha384`, one `[[package]]` per candidate
  with name, version, licence, `inlined` and its evidence, `option` for
  a dual licence) and `LICENSES.md` (the licence texts of Mermaid and
  every `inlined` package). Fall-back when an `inlined` entry has no
  admissible licence (`khroma` unreadable, or the Unlicense package
  inlined): the pin is blocked, T11R3 merges the script, its tests and
  the record of the block only, and the frame slice is dropped (§ Key
  Decisions, "Dropping a row"; the server slice stands as option E); a
  records request names the package.
  - Files: `crates/hex-ui/scripts/frame-vendor.mjs`, `crates/hex-ui/scripts/frame-vendor.test.mjs`, `crates/hex-ui/scripts/fixtures/`, `crates/hex-ui/frame/dist/mermaid.js`, `crates/hex-ui/frame/vendor/`
  - Covers: C-3582, C-3522, C-010
- [ ] **Step T11R3.3:** `scripts/frame-osv.test.mjs` first, over a
  recorded response in `scripts/fixtures/osv/` (clean, one advisory, one
  waived advisory, a network failure): exit 0, 1, 0, 2. Then
  `scripts/frame-osv.mjs` (one `querybatch` POST with a 30 s deadline
  over `mermaid`, `@mermaid-js/tiny` and every `inlined` entry; any
  vulnerability not listed under `[[advisory_waiver]]` with a reason
  fails with exit 1; network failure exits 2); and
  `.github/workflows/diagram-supply.yml`: on pull requests and pushes
  touching `crates/hex-ui/frame/**` or `crates/hex-ui/oracle/**`, on
  every push to `main` and the feature branch, and on a weekly
  schedule, run the pin test and `frame-osv.mjs`; top-level
  `permissions: {}` and `contents: read` per job, pinned action SHAs,
  `persist-credentials: false`, `--locked` on cargo, no deploy, release
  or tag step.
  - Files: `crates/hex-ui/scripts/frame-osv.mjs`, `crates/hex-ui/scripts/frame-osv.test.mjs`, `crates/hex-ui/scripts/fixtures/osv/`, `.github/workflows/diagram-supply.yml`
  - Covers: C-3594, C-010

#### T11R4 — server contract wave (class standard)

Gate: `cargo check --workspace --all-targets --locked`, clippy, `cargo
shear`, `task web:check`, `cargo nextest run -p hex --test
console_t11_contracts` and the T5 console contract tests green; every
other `console_t11_*.rs` of the server slice compiles with its tests
`#[ignore = "T11R<n>: stub"]`; the record pages render exactly as at
the base (the subset path moved, unchanged); `git diff` touches no root
`Cargo.toml`, `Cargo.lock` or `crates/hex/Cargo.toml`. The C-3551 slugs
freeze when this pipeline merges (C-3471 as amended), logged.
Amendment (2) changed this row: `TABLE` holds a draw budget per family
instead of a `frame` flag, and there is no live-frame cap.

- [ ] **Step T11R4.1:** External start check (T10P1 and T10P2 merged,
  or T10P1 alone when the `mermaid` arm is still in `walk.rs`; C-006;
  else `blocked`), logged. Contract tests first, then
  `diagram/types.rs`: `TABLE` with the five C-3502 keys, header
  reading, the C-3504 pointers, a draw budget per family (C-3574 item 2:
  `enum DrawBudget { Auto(Option<u32>), Click, Source }`, `Auto(None)`
  meaning no limit within the caps) set to flowchart `Auto(80)`,
  sequence `Auto(None)`, state `Auto(40)`, class `Auto(30)`, ER
  `Auto(64)`, no family `Click` or `Source`, and no live-frame cap;
  the caps unchanged (100 nodes, 200 edges, cost 20,000, 50 members,
  150 messages, 20 participants) and 32 rendered blocks per record;
  `diagram/model.rs`: `Preflighted` (normalised text, lifted
  caption, takeaway and links, line map), `Outline` (nodes with real id,
  label lines, kind, accent; edges with from, to, label, line style,
  heads; groups with id, title, members, depth; participants, messages
  and frames; member rows per class and entity; unread statements with
  lines; ordinals in source order), `Refusal`, `BlockFacts` (`nodes`,
  `edges`, `rows`, `cost`, `weight`); contract tests
  `table_keys_and_pointers` (pins the five keys, the pointers and the
  five budgets above), `outline_shapes` (serde round trip,
  `deny_unknown_fields`, sorted output), `no_engine_dependency` (C-3595:
  `crates/hex/Cargo.toml` names neither `mermaid-rs-renderer` nor
  `merman`, and no `console::diagram` file calls a layout).
  - Files: `crates/hex/src/console/diagram/types.rs`, `crates/hex/src/console/diagram/model.rs`, `crates/hex/tests/console_t11_contracts.rs`
  - Covers: C-3501, C-3502, C-3504, C-3595, C-3574 (budget half)
- [ ] **Step T11R4.2:** Hubs and stubs. `console/mod.rs` gains `pub mod
  diagram`; `diagram/mod.rs` holds `render_block`, the lint entry and,
  under `test-seams`, `fuzz_source(&[u8])` composed of the contracted
  functions; the walker (and `render/code.rs` when the arm sits there)
  sends every `mermaid` fence and `diagram` container to `render_block`,
  any other language stays a code block (C-3501); today's subset call
  and `walk.rs:747-792`'s markup move unchanged into the `block.rs`
  stub, so pages render as before until T11R10; `render/mod.rs`'s
  `Rendered` gains `has_diagram: bool`, OR-ed from each block (false in
  the stub); `rules/mod.rs` registers `rules/diagram.rs` with the seven
  rows of C-3551 as amended (`diagram-gate`, `diagram-parse`,
  `diagram-semantic`, `diagram-no-alt`, `diagram-size`, `diagram-link`,
  `diagram-unsupported-type`; class and severity as the record's
  table, `diagram-parse` a warning); `.config/nextest.toml` gains the
  C-011 filter in both `console-timing` blocks. Contract tests first:
  `fence_and_container_route_to_render_block`, `seven_rule_rows`,
  `timing_filter_present` (reads `.config/nextest.toml`).
  - Files: `crates/hex/src/console/mod.rs`, `crates/hex/src/console/diagram/mod.rs`, `crates/hex/src/console/render/walk.rs`, `crates/hex/src/console/render/code.rs`, `crates/hex/src/console/render/mod.rs`, `crates/hex/src/console/render/rules/mod.rs`, `.config/nextest.toml`, `crates/hex/tests/console_t11_contracts.rs`, `crates/hex/tests/fixtures/t11/common/`
  - Stubs (created here so the `mod` lines compile; listed in their owners' rows, whose pipelines take them over on this merge, the T10P1 pattern): `crates/hex/src/console/diagram/preflight.rs`, `crates/hex/src/console/diagram/link.rs` (T11R5); `crates/hex/src/console/diagram/reader/mod.rs`, `crates/hex/src/console/diagram/check.rs` (T11R6); `crates/hex/src/console/render/rules/diagram.rs` (T11R8); `crates/hex/src/console/diagram/block.rs`, `crates/hex/src/console/diagram/text.rs` (T11R10); `crates/hex/src/console/diagram/frame.rs` with `frame_hash()` returning `None` (T11R13); `crates/hex/src/console/diagram/comments.rs` returning no target (T11R19); each owner's test file with its `#[ignore = "T11R<n>: stub"]` tests.
  - Covers: C-3501, C-3471, C-002, C-005, C-006, C-011
- [ ] **Step T11R4.3:** Fence attributes. `components.toml`'s `mermaid`
  `[[fence]]` row gains `render` (bool) and `desc` (string ≤ 200
  characters) per C-3406; the `diagram` row's `targets` stays `[]` (the
  node pattern lands with T11R19 as a C-002 integration commit on
  `components.toml` and `tests/manifest.rs`, checked by T10's
  `every_directive_declares_targets`); the gallery list gains
  `diagrams.html`; `fence_section_equals_the_record` follows;
  `mermaid_fence_attrs` (S-3539) first.
  - Files: `crates/hex-ui/components.toml`, `crates/hex-ui/tests/manifest.rs`, `crates/hex/tests/console_t11_contracts.rs`
  - Stubs: `crates/hex-ui/gallery/diagrams.html` (T11R15)
  - Covers: C-3406, S-3539

#### T11R5 — preflight and links (class standard, mark review)

Gate: pipeline gate; `console_t11_preflight.rs` green.

- [ ] **Step T11R5.1:** Steps 0 and 1 of C-3513: normalisation refusals
  (NUL, a BOM past the start, lone CR, U+2028, U+2029, the bidi
  controls, other C0 and C1 controls but tab and LF, in source and in
  `title`, `desc`, `caption`), CRLF to LF, the caps (16 KiB, 300 lines,
  2,048 bytes per line, 4,096 tokens, nesting 8), each refusal with its
  file line. `preflight_order_and_refusals` (S-3505) over the record's
  sources; the hostile fixtures `crlf-*`, `lone-cr-*`, `nul-*`,
  `nesting-*`, `one-token-16kib` reused from
  `crates/hex/tests/fixtures/diagrams/hostile/`; the preflight caps half
  of S-3506 as `caps_preflight`; `timing_preflight_at_caps` (each cap
  source ≤ 50 ms).
  - Files: `crates/hex/src/console/diagram/preflight.rs`, `crates/hex/tests/console_t11_preflight.rs`, `crates/hex/tests/fixtures/t11/preflight/`
  - Covers: C-3513, S-3505, S-3506
- [ ] **Step T11R5.2:** Step 2 as amended by C-3585: the statement
  refusals of C-3513 on the raw source, `class` as a statement in a
  flowchart or state diagram, any `@{`; `%%{` anywhere in the source;
  front matter as the first non-blank lines, after leading blank lines
  too; `$$`; `javascript:` in any case outside `%% link` lines.
  `<<fork>>`, `<<join>>`, `<<choice>>`, `<<interface>>` stay legal;
  `<br>` is not rewritten (§ Key Decisions). `preflight_c3585_refusals`
  (a directive mid-line, one inside a label, front matter after a blank
  line, `$$`, `JavaScript:` in a label; a `%% link` line holding
  `javascript:` left to T11R5.4), and the `@{` half of S-3502 as
  `shape_refusal_preflight`.
  - Files: `crates/hex/src/console/diagram/preflight.rs`, `crates/hex/tests/console_t11_preflight.rs`
  - Covers: C-3503, C-3513, C-3585
- [ ] **Step T11R5.3:** Steps 3 and 4: lift `accTitle`, `accDescr` (both
  forms) and `%% link` with one empty line per lifted line; the header
  against `TABLE`; the posted text of C-3586 (normalised, lifted lines
  blanked); the file-line map ("line <file line> (diagram line <k>)");
  caption and takeaway precedence (C-3550). `caption_takeaway_precedence`,
  `lifted_lines_keep_numbers`, `header_unknown_stops`.
  - Files: `crates/hex/src/console/diagram/preflight.rs`, `crates/hex/tests/console_t11_preflight.rs`
  - Covers: C-3550, C-3513
- [ ] **Step T11R5.4:** `%% link` target checks (C-3527): the node
  exists (checked later against the `Outline`, through a function this
  step defines and T11R10 calls), `#anchor` in the record, a relative
  path through C-3065 plus no whitespace, no scheme, no leading `//` or
  `\\`, no `..` or `%2e%2e` segment leaving the worktree; unit tests for
  each S-3529 source as `link_checks`.
  - Files: `crates/hex/src/console/diagram/link.rs`, `crates/hex/tests/console_t11_preflight.rs`
  - Covers: C-3527

#### T11R6 — the source reader (class deep, mark hard)

Gate: pipeline gate; `console_t11_reader.rs` green; `reader_differential`
run locally with `node` and the oracle package installed (the step's
log names the command; without `node` it skips with a message, and CI
runs it with `HEX_T11_ORACLE_REQUIRED=1`, where a skip fails).
Amendment (2) changed this row: member rows counted, `BlockFacts.weight`,
and the differential compares rows (C-3574 item 1).

- [ ] **Step T11R6.1:** `reader/mod.rs` and the flowchart reader
  (`graph` and `flowchart`, every direction): node declarations with
  each bracket shape, ids against labels, edge chains (`A --> B --> C`),
  `&`, edge labels in both forms, line styles and heads, `subgraph` with
  title and depth, `:::human` and `:::agent`, label lines split at
  `(?i)<br\s*/?>`; a statement it does not recognise is unread with its
  line, never guessed. May seed from `layout/parse.rs` (copied, not
  called). Tests first over the `flowchart` fixtures of
  `crates/hex/tests/fixtures/diagrams/` with expected outlines,
  including `adr_0009`'s `A -->|yes| B[Re verify] --> C` chain.
  - Files: `crates/hex/src/console/diagram/reader/`, `crates/hex/tests/console_t11_reader.rs`, `crates/hex/tests/fixtures/t11/reader/`
  - Covers: C-3588
- [ ] **Step T11R6.2:** Sequence: `participant` and `actor` with alias,
  implicit participants, messages with each arrow, `alt`, `else`,
  `opt`, `loop`, `par`, `and`, `critical`, `break` frames as nested
  groups, `note` and activation lines read and counted as Mermaid counts
  them. Tests over the sequence fixtures.
  - Files: `crates/hex/src/console/diagram/reader/`, `crates/hex/tests/console_t11_reader.rs`
  - Covers: C-3588
- [ ] **Step T11R6.3:** State (`stateDiagram-v2` and `stateDiagram`):
  states with descriptions, `[*]` as start and end pseudostates by kind,
  composite states as groups, `<<fork>>`, `<<join>>`, `<<choice>>`,
  transitions with labels, `note`. Tests over the state fixtures.
  - Files: `crates/hex/src/console/diagram/reader/`, `crates/hex/tests/console_t11_reader.rs`
  - Covers: C-3588
- [ ] **Step T11R6.4:** Class and ER: classes with members (both forms),
  generics, `<<interface>>`, relations with cardinality and labels;
  entities with attributes and keys, relationships in symbol and word
  cardinality forms. Tests over the class and ER fixtures, including the
  cardinality-word relation the engine spike saw misread.
  - Files: `crates/hex/src/console/diagram/reader/`, `crates/hex/tests/console_t11_reader.rs`
  - Covers: C-3588
- [ ] **Step T11R6.5:** `check.rs`, the C-3589 checks on the `Outline`:
  ids starting `__`, classes other than `human` and `agent`, the node
  (100), edge (200), group (30), depth (3), label (200 bytes per line),
  message (150), participant (20) and member (50 per box) caps, the cost
  estimate nodes × edges ≤ 20,000, each unread statement counted as one
  node and one edge; the count rule per family (`BlockFacts`), which now
  also counts member rows (class members and methods, ER attributes) and
  sets `weight` = nodes + edges + member rows, an unread statement
  counting as it does against the caps (C-3574 item 1).
  `caps_and_ir_check_outline` (the `Outline` half of S-3506),
  `reader_unread_lines` (S-3568, reader half: the line is unread, Mermaid
  still accepts the source), `block_weight_counts_rows` (C-3574 item 1:
  a class of 3 members and 2 methods adds 5, an entity of 4 attributes
  adds 4, an unread line adds 2), `budget_not_below_smallest_fixture`
  (C-3574 item 2: every `Auto(w)` in `TABLE` is at least the smallest
  weight among that family's fixtures in
  `crates/hex/tests/fixtures/diagrams/` outside `hostile/`, else the
  family must be `Click`), `timing_reader_at_caps` (each fixture of
  `fixtures/t11/at-cap/` read and checked ≤ 100 ms).
  - Files: `crates/hex/src/console/diagram/check.rs`, `crates/hex/tests/console_t11_reader.rs`
  - Covers: C-3589, C-3514, C-3574 (weight half), S-3506, S-3568
- [ ] **Step T11R6.6:** `reader_differential` (S-3567): runs
  `oracle/model.mjs` over every accepted corpus fixture (167) and the
  at-cap fixtures, and compares node ids, labels, edge endpoints, both
  counts and the member-row count per class and entity (C-3574 item 1;
  `model.mjs` gains the rows if T11R2 did not export them) with the
  reader's; a mismatch fails unless the fixture is
  listed in `fixtures/t11/reader/known-differences.toml` with its
  reason; each listed difference is re-checked so a fixed one fails
  until removed. Fix the reader until the list holds only differences
  with a stated cause outside the reader.
  - Files: `crates/hex/tests/console_t11_reader.rs`, `crates/hex/tests/fixtures/t11/reader/`
  - Covers: C-3588, S-3567

#### T11R7 — the `mermaid` own language (class standard)

Gate: pipeline gate; `console_t11_tokenizer.rs` green; T10P2's
highlighter tests green.

- [ ] **Step T11R7.1:** Stub and tests first (`mermaid_tokenizer_classes`:
  every C-3542 class: the header keyword and direction and each listed
  per-type keyword as `t-keyword`, each listed arrow and cardinality
  marker as `t-punct`, strings and bracket labels `t-string`, `%%`
  comments `t-comment`, `:::human` and `:::agent` `t-type`, ids
  `t-variable`; the projection equals the literal, C-3414), then a
  tokenizer of about 150 lines registered in T10's own-language table.
  - Files: `crates/hex/src/console/render/langs/mermaid.rs`, `crates/hex/src/console/render/langs/mod.rs`, `crates/hex/tests/console_t11_tokenizer.rs`
  - Covers: C-3413, C-3542

#### T11R8 — lint rules and backfill (class standard)

Gate: pipeline gate; `console_t11_lint.rs` and `console_t11_backfill.rs`
green; every backfilled file's line count unchanged.

- [ ] **Step T11R8.1:** The seven rules in `rules/diagram.rs` under
  C-3470's fields and C-3551's classes and severities as amended, from
  preflight and the `Outline` (C-3589): `diagram-gate` (refusals,
  `Outline` gate checks), `diagram-parse` (warning, one per unread line),
  `diagram-semantic` (empty diagram, `end` as an unquoted id or label,
  a message to an undeclared participant), `diagram-size` (errors over a
  cap, warnings over 20 nodes, 30 edges, 6 participants, 15 messages,
  40 columns per label line, 32 diagrams per record), `diagram-link`,
  `diagram-unsupported-type` (warning, the interim pattern named);
  `render=false` exempt; `hex_record_check` returns the same findings.
  Tests: `lint_rule_class_severity_table`, `lint_diagram_semantic_and_soft`
  (S-3553, every soft limit), the label columns as `diagram_label_columns_lint`
  (S-3514: 41 columns warn), and the `_lint` halves
  `activity_fork_join_and_shape_refusal_lint`, `unsupported_types_pill_lint`,
  `diagram_count_cap_lint`, `diagram_links_lint`,
  `preflight_order_and_refusals_lint` (the finding's `line` is the file
  line), `caps_and_ir_check_lint`, `reader_unread_lines_lint`.
  - Files: `crates/hex/src/console/render/rules/diagram.rs`, `crates/hex/tests/console_t11_lint.rs`, `crates/hex/tests/fixtures/t11/lint/`
  - Covers: C-3551, C-3471, S-3514, S-3553
- [ ] **Step T11R8.2:** `diagram-no-alt` (a rendered block without a
  caption source or without a takeaway source); `lint_diagram_no_alt`
  (S-3540; its render half is T11R10's).
  - Files: `crates/hex/src/console/render/rules/diagram.rs`, `crates/hex/tests/console_t11_lint.rs`
  - Covers: C-3551, S-3540
- [ ] **Step T11R8.3:** Backfill, part 1 (C-3552, C-008). Tests first:
  `backfill_line_neutral` (S-3541, over the `done` rows),
  `fixture_copies_match_originals`, `backfill_whole_tree` (`#[ignore]`,
  run with `--ignored` by this pipeline's gate and at integration; it
  skips `deferred` rows). Freeze `backfill-files.txt` (path, line count,
  `done` or `deferred`, the C-006 check logged); a tracked file holding
  a fence but missing from the Expected Files is listed `deferred`;
  `hex/hex-init/assets/templates/plan.md` is listed `deferred` and
  flipped by T11R20.6, which adds its `acc` lines; this plan is listed
  `done` with no edit when its fences already carry `acc` lines, else
  `deferred` to an integration commit. Then, in the research note, the
  four ADRs and the eval fixture plan, add `title="…"` and `desc="…"` to
  the info line of every fence with a release 1 header, `render` true and
  no caption or takeaway source, adding no line.
  - Files: `crates/hex/tests/console_t11_backfill.rs`, `crates/hex/tests/fixtures/t11/backfill-files.txt`, `.agents/research/hex-console-diagrams-2026-12.md`, `.agents/adrs/adr_0009_system_design.md`, `.agents/adrs/adr_0013_system_design.md`, `.agents/adrs/adr_0029_rust_spine_runtime_floor.md`, `.agents/adrs/adr_0035_console_diagrams.md`, `hex/evals/fixtures/exec-rust/repo/.agents/plans/plan_eval_feature.md`
  - Covers: C-3552, C-008, S-3541
- [ ] **Step T11R8.4:** Backfill, part 2: the same edit in the thirteen
  plans `plan_adr_0003` to `plan_adr_0014`, `plan_finding_severity`,
  `plan_hex_discuss_ux_rework` and `plan_hex_loop` of the T11R8 row.
  - Files: `.agents/plans/plan_adr_0003_config_surface.md`, `.agents/plans/plan_adr_0004_cross_repo_federation.md`, `.agents/plans/plan_adr_0005_archive_fold_back.md`, `.agents/plans/plan_adr_0008_discussion_mode.md`, `.agents/plans/plan_adr_0009_finalize_phase.md`, `.agents/plans/plan_adr_0010_execution_performance.md`, `.agents/plans/plan_adr_0011_nox_adversary.md`, `.agents/plans/plan_adr_0012_per_wp_effective_tier.md`, `.agents/plans/plan_adr_0013_runtime_contracts.md`, `.agents/plans/plan_adr_0014_instruction_diet.md`, `.agents/plans/plan_finding_severity.md`, `.agents/plans/plan_hex_discuss_ux_rework.md`, `.agents/plans/plan_hex_loop.md`
  - Covers: C-3552, S-3541
- [ ] **Step T11R8.5:** Backfill, part 3: the same edit in the
  `plan_hex_web_console_*` plans of the row (C-006 re-checked per file:
  a plan another run is editing turns `deferred`), `plan_retro`,
  `plan_scheduling_recursion` and `plan_wave0_quick_wins`; then re-copy
  the three console fixture plans from their backfilled originals.
  - Files: `.agents/plans/plan_hex_web_console_m1_skeleton.md`, `.agents/plans/plan_hex_web_console_t10_component_set_ii.md`, `.agents/plans/plan_hex_web_console_t2_spine_port.md`, `.agents/plans/plan_hex_web_console_t3_components.md`, `.agents/plans/plan_hex_web_console_t5_console.md`, `.agents/plans/plan_hex_web_console_t5_probes.md`, `.agents/plans/plan_hex_web_console_t6a_autonomy_text.md`, `.agents/plans/plan_hex_web_console_t6b_queue_verbs.md`, `.agents/plans/plan_hex_web_console_t7_gate.md`, `.agents/plans/plan_hex_web_console_t7_probes.md`, `.agents/plans/plan_hex_web_console_t8_flip_release.md`, `.agents/plans/plan_hex_web_console_t9_python_deletion.md`, `.agents/plans/plan_retro.md`, `.agents/plans/plan_scheduling_recursion.md`, `.agents/plans/plan_wave0_quick_wins.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_largest_real.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_pipelines.md`, `crates/hex/tests/fixtures/console/.agents/plans/plan_reference_real.md`
  - Covers: C-3552, C-008, S-3541

#### T11R9 — Rust security corpus, oracle, fuzz (class standard, mark review)

Gate: pipeline gate; `console_t11_security.rs` green; the oracle test
run locally with `node` (skipped without it, required in CI); a local
fuzz run of 600 s when a nightly toolchain is present (else recorded as
CI-only).

- [ ] **Step T11R9.1:** The 30 hostile fixtures of
  `crates/hex/tests/fixtures/diagrams/hostile/` (five GHSA payloads
  among them) through preflight and the reader, against an
  expected-outcome table written first in
  `fixtures/t11/hostile/outcomes.toml` (refusal with its reason, or an
  `Outline` within the caps whose labels keep their text unchanged for
  the block to escape). `ghsa_and_hostile_corpus` (S-3526, preflight and
  reader half; the server-HTML half is T11R10.5's, the browser half
  T11R16's), `timing_hostile_corpus` (each ≤ 100 ms, no panic).
  - Files: `crates/hex/tests/console_t11_security.rs`, `crates/hex/tests/fixtures/t11/hostile/`
  - Covers: C-3526, S-3526
- [ ] **Step T11R9.2:** Fuzz crate `crates/hex/fuzz/` (own `[workspace]`
  and lockfile, outside the root workspace's members), target
  `diagram_source` calling `fuzz_source` (preflight, then the reader and
  checks), with `-timeout` and `-rss_limit_mb`; corpus seeded from the
  pitfall snippets, the repository fences and the 197 fixtures,
  minimised and committed (≤ 2 MB); `fuzz_corpus_replay` (S-3528,
  written first) replays it on stable in the merge gate.
  - Files: `crates/hex/fuzz/`, `crates/hex/tests/console_t11_security.rs`
  - Covers: C-3528, S-3528
- [ ] **Step T11R9.3:** `oracle_differential` (S-3527): runs
  `oracle/parse.mjs` over the hostile corpus, the fuzz corpus of
  T11R9.2 and every accepted fixture; for every source where Mermaid
  yields a link, style, class other than `human` and `agent`, or
  config, the console refuses it (`diagram-gate`); skip without `node`,
  required in CI. The corpus also carries every case of the three T11R6
  gate reviews: round 1 (text after a header, a statement after
  `accDescr`, a mid-line `class`, punctuation in class names, multi-line
  labels, `__` in an unread line), round 2 (the sequence `;` split, `x`,
  `o` or a digit before `__`, `0class`, a mid-line `classDef` or
  `style`) and round 3 (a quoted subgraph id, edge ids, entity-coded
  ids, a state `#` comment), each as a source in `hostile/` with its
  outcome. A difference this differential finds gets a corpus entry and
  its fix in this row.
  - Files: `crates/hex/tests/console_t11_security.rs`
  - Covers: C-3528, S-3527
- [ ] **Step T11R9.4:** `.github/workflows/diagram-ci.yml`: `oracle`
  (pull request and push: `npm ci` in `crates/hex-ui/oracle` and in
  `crates/hex-ui`, then with `HEX_T11_ORACLE_REQUIRED=1` run
  `reader_differential`, `oracle_differential` and `npm run test:unit`
  in `crates/hex-ui`, so every oracle-backed unit test a later pipeline
  adds runs required), `fuzz` (nightly and dispatch, 30 minutes).
  Top-level `permissions: {}`, `contents: read` per job, pinned action
  SHAs, `persist-credentials: false`, `--locked` on cargo, no deploy,
  release or tag step.
  - Files: `.github/workflows/diagram-ci.yml`
  - Covers: C-3528

#### T11R10 — block, text alternative, legend, server pills (class standard)

Gate: pipeline gate; `console_t11_render.rs` green; the two `c3004_*`
tests rewritten to C-3508; the views' shape tests green unchanged.
Design reference: the prototype's diagram block (§ Look); where it
departs from the record's server markup (amendment (2) § Requests to the
prototype), the record wins. Amendment (2) changed this row:
`data-draw` on `div.pic`, the toolbar `hidden`, C-3508.

- [ ] **Step T11R10.1:** Block markup and ids: `render_block` runs
  preflight, the reader and the checks, then writes `hex-diagram >
  figure` in C-3540's order with item 4 as C-3592
  (`div.stage[role=region][tabindex=0]` named "<caption>, diagram,
  scrollable" holding `div.pic[role=img][aria-labelledby][aria-describedby]`
  with `data-nodes`, `data-edges` and `data-draw`), the toolbar
  (Full view, Zoom out, Zoom in, Fit, Copy source) with the `hidden`
  attribute until script connects (C-3507), the hidden `pre` holding the
  posted text (C-3576's `src`), ids through `claim()` (C-3521), the
  `data-c=""` block target through T10P1.9's helper; `data-draw="auto"`
  when the block's `weight` is within its family's `Auto` budget, else
  `data-draw="click"` (C-3574 item 3; the server writes no button); a
  family whose budget is `Source` gets no stage; `Rendered.has_diagram`
  set when a stage is written; byte-identical output for an unchanged
  source. `r1_examples_render` (S-3501, server half),
  `fence_and_container_fail_alike` (S-3504), `diagram_ids_claimed`
  (S-3521), `stage_markup` (C-3592 as amended: the attributes, the
  toolbar `hidden`, no `iframe`, no `svg`, no `img`, no button, the
  no-caption form), `draw_budget_per_family` (S-3575, Rust half: per
  family a fixture at its budget weight renders `data-draw="auto"`, one
  above it `data-draw="click"`, sequence at its caps `auto`; a test-only
  `TABLE` override proves `Source` writes no stage; the fixtures are
  `fixtures/t11/render/budget/<family>-{at,over}.mmd` plus, where the
  syntax allows, `<family>-nested.mmd` (subgraphs or composite states)
  and `<family>-labelled.mmd` (every edge labelled) at the budget
  weight, each weight asserted, which T11R17's bench reuses),
  `diagram_morph_stability` (S-3520, server half: an edit elsewhere
  leaves the block's bytes unchanged).
  - Files: `crates/hex/src/console/diagram/block.rs`, `crates/hex/tests/console_t11_render.rs`, `crates/hex/tests/fixtures/t11/render/`
  - Covers: C-3540, C-3521, C-3592, C-3574 (markup half), S-3501, S-3504, S-3520, S-3521, S-3575
- [ ] **Step T11R10.2:** Server pills and the source view (C-3505's
  server cases, C-3542): unsupported type with its pointer, refusal,
  over a cap, over 32 diagrams; the pill in the caption, the file-line
  form, `span.l.err` with sr-only "Error on this line:"; the source view
  as the nested code block `x-<id>-src` through `claim()`, highlighted
  by the `mermaid` language, line numbers and Copy; `render=false`
  highlighted, no pill. `unsupported_types_pill` (S-3503),
  `activity_fork_join_and_shape_refusal` (S-3502: `fork1x` a normal
  node, `@{` refused), `caps_and_ir_check` (S-3506),
  `diagram_count_cap` (S-3519), `preflight_order_and_refusals_render`,
  `diagram_source_highlight` (S-3535).
  - Files: `crates/hex/src/console/diagram/block.rs`, `crates/hex/tests/console_t11_render.rs`, `crates/hex/tests/fixtures/t11/render/`
  - Covers: C-3505, C-3520, C-3542, S-3502, S-3503, S-3506, S-3519, S-3535
- [ ] **Step T11R10.3:** Text alternative and legend from the
  `Outline` (C-3543, C-3532): the derivation per type in source order,
  rows `li#x-<id>--<node id>[data-n]` with full label (a 90-column label
  complete), link (`%% link` rows, S-3529) and the comment hook of
  `comments.rs`; a block with unread lines adds "The console could not
  read lines <list>; the source shows them."; the legend triggers.
  `text_alternative_per_type` (S-3536), `diagram_legend` (S-3531),
  `diagram_links` (S-3529), `reader_unread_lines_render`,
  `lint_diagram_no_alt_render`, `diagram_label_columns`.
  - Files: `crates/hex/src/console/diagram/text.rs`, `crates/hex/tests/console_t11_render.rs`
  - Covers: C-3543, C-3532, S-3529, S-3531, S-3536
- [ ] **Step T11R10.4:** C-3004's new text (C-3508, which supersedes
  C-3597's quoted text, which replaced C-3553) in
  `console_contract_render.rs`: the two `c3004_*` tests become "every
  release 1 header renders a `hex-diagram` block with a stage carrying
  `data-draw` and a text alternative, and no `iframe`, `svg` or `img` in
  the server HTML; any other type renders the highlighted source with
  its pill; neither renders `hex-error`", for fence and container alike.
  Assertions over the console fixture plans (which T11R8.5 may re-copy
  in the same wave) check structure only; exact markup is asserted only
  over `fixtures/t11/render/`.
  - Files: `crates/hex/tests/console_contract_render.rs`
  - Covers: C-3508, C-3597, C-3553, C-3004
- [ ] **Step T11R10.5:** `ghsa_and_hostile_corpus_render` (S-3526,
  server-HTML half): each of the 30 fixtures of
  `crates/hex/tests/fixtures/diagrams/hostile/` renders either a server
  pill or a block whose server HTML holds no `script`, no `on*`
  attribute, no `iframe`, no `svg` and only escaped label text.
  - Files: `crates/hex/tests/console_t11_render.rs`
  - Covers: C-3526, S-3526

#### T11R11 — subset deletion and the server-slice gate (class standard)

Gate: pipeline gate; DAG tests green; no `layout::diagram`, `Diagram`,
`DiagramEdge`, `DiagramError` or `Label` reference left (`git grep`);
**the server-slice gate**: `cargo nextest run -p hex --test
'console_t11_*'` (contracts, preflight, reader, tokenizer, lint,
backfill with `--ignored`, security, render, slice) green, `hex lint`
over the tracked tree reports 0 `diagram-*` errors outside `deferred`
rows, `task rust:verify` green. Amendment (2) leaves the work as it
is; the C-3581 and C-3598 it covers read as C-3575 changes them (one
engine frame per page, each diagram an image; "only inside the engine
frame and inside image documents").

- [ ] **Step T11R11.1:** Delete `layout/parse.rs`, `layout/drawing.rs`,
  `layout::diagram()` and the subset types; the subset tests leave
  `console_contract_layout.rs` (DAG tests stay). `dag_svg_allowlist`
  (S-3516's DAG half: C-3598's element and attribute lists),
  `plan_template_wave_graph_renders` (S-3525: the template's wave graph
  renders as a block with its text alternative).
  - Files: `crates/hex/src/console/layout/mod.rs`, `crates/hex/src/console/layout/parse.rs`, `crates/hex/src/console/layout/drawing.rs`, `crates/hex/tests/console_contract_layout.rs`, `crates/hex/tests/console_t11_slice.rs`
  - Covers: C-3525, C-3598, C-3084, C-3554, S-3516, S-3525
- [ ] **Step T11R11.2:** `record_html_has_no_diagram_svg` (S-3574:
  every diagram fixture record and a `record.changed` morph carry no
  diagram `svg` and no `iframe`) and `server_slice_reads_without_script`
  (C-3581, C-009: each release 1 fixture's HTML holds caption, takeaway,
  legend where due, both `details` and every row, with no element that
  needs script to show them).
  - Files: `crates/hex/tests/console_t11_slice.rs`
  - Covers: C-3581, C-009, S-3574

#### T11R12 — frame documents: the engine boot (class standard)

Gate: pipeline gate (web); `cargo nextest run -p hex --test
console_t11_documents --test console_t11_pin` green; `node --test
web/frame/boot.test.ts scripts/frame-vendor.test.mjs` green in
`crates/hex-ui`; `task web:drift:frame` clean; `task console:e2e --
tests/console/diagram-frame-boot.spec.ts
tests/console/diagram-frame-fidelity.spec.ts` green in the pinned image
on the `chromium`, `firefox` and `webkit` projects; the `tiny` SHA-256
equals T11R1's measured one. The two specs serve the frame documents
through Playwright's `page.route` from `crates/hex-ui/frame/dist/` with
the C-3583 frame headers, because the `/d/<h>/` route lands in T11R13
(§ Key Decisions). Amendment (2) rewrote this row: the boot is a
long-lived engine (C-3577), the files carry no `integrity` and gain
zstd copies (C-3578), and the row edits the T11R3 files named in its
Expected Files (C-3509).

- [ ] **Step T11R12.1:** Build, template and compressed copies. Tests
  first in `crates/hex/tests/console_t11_documents.rs` (hashing and
  decoding in `crates/hex`, which has `sha2` and `zstd`):
  `frame_tokens_drift` (S-3557: the `:root` and `data-theme` rules in
  `frame/dist/frame.html` equal `css/tokens.css`'s), `frame_html_shape`
  (two `script` elements with `src` under `/d/<h>/`-relative names and
  no `integrity` attribute, C-3578; no inline script; no record text;
  `html, body` with `margin: 0` and `overflow: hidden`),
  `frame_zst_beside_plain` (each of `frame.html`, `boot.js` and
  `mermaid.js` has a `.zst` beside it in `frame/dist/` whose decode
  equals the plain file). Then `frame/frame.template.html` and
  `scripts/build-frame.mjs`: bundles `web/frame/boot.ts` with the pinned
  esbuild, inlines the token block into `frame.html`, embeds the text of
  `css/diagram-frame.css` into `boot.js` as the `themeCSS` string and
  the list of tokens it names (C-3577 item 3), writes no SRI, and writes
  `dist/<file>.zst` at zstd level 19 for the three files with Node's
  `zlib.zstdCompressSync` (Node ≥ 24.23 has it; no new dependency).
  `taskfiles/web.taskfile.yml` gains `web:frame` and `web:drift:frame`
  (rebuilds into a temporary directory and compares the plain files
  byte for byte and each `.zst` by its decoded bytes, because compressed
  bytes may differ between zstd library versions), both in `web:check`.
  - Files: `crates/hex-ui/frame/frame.template.html`, `crates/hex-ui/scripts/build-frame.mjs`, `crates/hex-ui/frame/dist/frame.html`, `crates/hex-ui/frame/dist/boot.js`, `crates/hex-ui/frame/dist/frame.html.zst`, `crates/hex-ui/frame/dist/boot.js.zst`, `crates/hex-ui/frame/dist/mermaid.js.zst`, `taskfiles/web.taskfile.yml`, `crates/hex/tests/console_t11_documents.rs`
  - Covers: C-3582, C-3578, S-3557
- [ ] **Step T11R12.2:** `web/frame/messages.ts` (the `v: 2` schema of
  C-3576 as types and validators, shared with the page) and
  `web/frame/boot.ts`, a long-lived engine. Unit tests first in
  `boot.test.ts` with a fake Mermaid. Stop when `window.parent ===
  window`. Once per frame document (C-3577 item 1): compute the locked
  list as every top-level key `mermaid.mermaidAPI.getConfig()` reports
  before `initialize`, every key the boot sets, the named extras
  `dompurifyConfig`, `htmlLabels`, `fontFamily`, `look` and `layout`,
  and `secure`; call `initialize` with C-3585's settings, that list as
  `secure`, the `themeCSS` string and the three note theme variables
  `noteBkgColor`, `noteBorderColor` and `noteTextColor` as
  `var(--token)` strings (`--panel-2`, `--edge`, `--ink` unless
  `diagram-frame.css` names other note tokens; C-3506 item 3); post
  `ready`. Accept a message only from `window.parent` with origin equal
  to `new URL(location.href).origin`; handle one `render` at a time and
  drop any other. Per `render`, in C-3577 item 2's order: the own scan
  (`%%{` anywhere, or a first non-blank line `---`: `refused`), the
  byte length through `TextEncoder` over 16,384 (`refused`),
  `detectType` outside the type set of T11R1's verdict (`unsupported`),
  `parse`, a non-empty `config` holding a key outside the locked list
  (`refused`), the type again on the parse result, the draw into its own
  container (`innerHTML`, § Key Decisions). Then serialise (C-3577 item
  3): `width` and `height` from the `viewBox`, two `XMLSerializer`
  copies, each starting with a `style` element that sets every token
  `diagram-frame.css` names to its light, or dark, value on the root
  `svg` (resolved through a probe element's computed `color` under each
  scheme); clear the container; post `drawn` (`id`, `w` and `h` clamped
  1 to 20,000, `light`, `dark`), then `model`. A copy over 2,097,152
  UTF-16 code units posts `error` kind `render` instead. Every error
  kind of C-3590 carries `line` and a message cut to 120 characters.
  The unit tests: each refusal and its order (scan before the byte
  check before `detectType` before `parse`), a fake configuration
  gaining a key locks it, the 2 MiB rule, one `render` at a time, the
  `id` echo on `drawn`, `error` and `model`, the top-level stop.
  - Files: `crates/hex-ui/web/frame/`
  - Covers: C-3577, C-3576, C-3585
- [ ] **Step T11R12.3:** Test boots: `web/frame/test-boots/` holds the
  boots of § Key Decisions, each a small variant of `boot.ts`: `silent`
  (never answers), `twice` (posts `ready` twice), `wrong-counts`,
  `navigates`, `no-guard` (without the own scan and the `config`
  refusal), `fails-render` (answers every `render` with `error` kind
  `render`; S-3584), `bad-image` (posts `drawn` strings that pass the
  schema and do not decode as an image; S-3589), `focus-steal` (calls
  `focus()` on its own document element during a render; S-3590) and
  `hostile-drawn` (posts `drawn` strings carrying `<script>`, an
  `onload` attribute, `<image href="http://…">`, `<a href>`,
  `<style>@import` and a `<use>` chain; S-3591). `build-frame.mjs`
  builds each into `frame/dist/test/<name>/{frame.html,boot.js}`, plain
  only; `test_boots_differ_only_as_named` (each boot's source differs
  from `boot.ts` only in its named behaviour, a unit test over the
  sources) and `test_boots_shape` in `console_t11_documents.rs`.
  - Files: `crates/hex-ui/web/frame/`, `crates/hex-ui/frame/dist/test/`, `crates/hex-ui/scripts/build-frame.mjs`, `crates/hex/tests/console_t11_documents.rs`
  - Covers: C-3577, C-3576
- [ ] **Step T11R12.4:** `model` counts through the internal API pinned
  by version (owner decision 9): `web/frame/model-api.test.ts` runs the
  oracle package's `mermaid` under `jsdom` and asserts
  `mermaidAPI.getDiagramFromText` and each family's accessors exist at
  the pinned version and give the counts of three fixtures; it skips
  when `crates/hex-ui/oracle/node_modules` is absent unless
  `HEX_T11_ORACLE_REQUIRED=1` (set by `diagram-ci.yml`'s `oracle` job,
  T11R9.4); when an accessor is missing the boot omits `model` (tested
  with the fake in `boot.test.ts`); `model` carries the `id` of the
  answered `render` (S-3569 as amended).
  - Files: `crates/hex-ui/web/frame/`
  - Covers: C-3576, C-3589
- [ ] **Step T11R12.5:** `css/diagram-frame.css`, the look of § Look as
  C-3506 amends it: only `var(--token)`, system colours under
  `forced-colors: active`, `none`, `transparent`, `currentColor`; group,
  subgraph, swimlane and sequence-frame borders dashed `--edge`, not
  `--line-2` (C-3506 item 2); the note tokens of T11R12.2; the
  `:::human` and `:::agent` chips; the one node stroke forced colours
  missed in the spike mapped. `scripts/literal-colours.mjs` runs over it
  in `web:frame` (a planted `#fff` fails, seen first); the frame's
  stroke and accent pairs join `e2e/contrast.ts` (C-3531: strokes 3:1
  on `--panel`, `--edge` 3:1 on `--bg`, `--panel`, `--panel-2` and
  `--sunk`, brass and cyan 6:1, both schemes). Compared by a reviewer
  against the seven samples of `diagram-samples/` in both schemes;
  differences logged.
  - Files: `crates/hex-ui/css/diagram-frame.css`, `crates/hex-ui/e2e/contrast.ts`, `crates/hex-ui/frame/dist/frame.html`
  - Covers: C-3591, C-3506, C-3530, C-3531
- [ ] **Step T11R12.6:** The boot in three engines, specs first
  (C-3577, C-3506, S-3581, S-3586, S-3588), served through `page.route`
  with the frame's CSP. `diagram-frame-boot.spec.ts`:
  `frame_boot_locked_keys` (S-3586: the computed list holds the probe's
  57 keys, read from `crates/hex/tests/fixtures/t11/boot/probe-keys.txt`,
  and every key `mermaidAPI.getConfig()` reports before `initialize`,
  58 at 12.4.1; per locked key a directive sent raw to the `no-guard`
  boot leaves `getConfig()` unchanged; `getConfig().dompurifyConfig`
  stays undefined after `%%{init:{"dompurifyConfig":{"SAFE_FOR_TEMPLATES":true}}}%%`);
  `frame_svg_no_colour_literal` (S-3581: every corpus fixture of
  `diagrams/{docs,repo,note}/` and the class diagram with notes, both
  variants: no colour literal in any `style` attribute; each variant
  imported into a blank test document, where every element's computed
  `fill`, `stroke` and `color` is a token value of that variant, a
  system colour, `none`, `transparent` or `currentColor`; the notes
  paint `var(--token)`). `diagram-frame-fidelity.spec.ts` (S-3588): the
  seven release 1 examples drawn in a visible engine frame and as the
  image, three engines, both themes; the two screenshots compared in a
  blank test page by a canvas diff the spec carries (no new
  dependency): a pixel differs when a channel differs by more than 64;
  at most 1% of pixels differ under the best of nine alignments within
  ±1 px. A pair over 1% that a reviewer confirms by eye as a sub-pixel
  shift raises that engine's bound to at most 3%, logged.
  - Files: `crates/hex-ui/tests/console/diagram-frame-boot.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-fidelity.spec.ts`, `crates/hex/tests/fixtures/t11/boot/`
  - Covers: C-3577, C-3506, S-3581, S-3586, S-3588
- [ ] **Step T11R12.7:** The vendor record (C-3509), in the T11R3 files.
  Tests first: `frame-vendor.test.mjs` gains the key record (the update
  script writes the top-level configuration keys Mermaid reports and
  the named extras of C-3577 item 1 into `VENDOR.toml` and fails when
  the list differs from the pinned version's until the record is
  regenerated; a fixture under `scripts/fixtures/frame-vendor/` with one
  added key fails), absence evidence (a candidate whose licence
  `deny.toml` does not admit needs a reviewed needle of its own that
  survives minification and that the bundle does not hold; without one
  the candidate blocks the pin) and the `SAFE_FOR_TEMPLATES` scan (fails
  unless the string occurs only as DOMPurify's own read; a fixture
  bundle that passes it in a sanitise call fails), and the waiver
  wording (no `[[advisory_waiver]]` reason contains "pass no options",
  and each names `FORBID_TAGS`). `console_t11_pin.rs` › `frame_asset_pin`
  (S-3558 as amended) also fails when the key record differs from
  `fixtures/t11/boot/probe-keys.txt` plus `deterministicIDSeed` (58
  entries), or when the absence evidence or the scan result differs. Then
  `frame-vendor.mjs` and `VENDOR.toml`: the key record (58 entries at
  12.4.1); absence needles for `robust-predicates` (the constants
  `134217729`, `11102230246251565`, `33306690738754` of the cost note
  § 8) and for `elkjs` (`org.eclipse.elk`, after confirming that the
  `elkjs` package holds it; if it does not, another needle the package
  holds, or the pin blocks and the frame slice stops by § Key Decisions,
  "Dropping a row"); membership as C-3509 item 1 words it; and the two
  `[[advisory_waiver]]` reasons corrected: they say the sanitise calls
  "pass no options", while the bundle's calls pass option sets of
  `FORBID_TAGS`, of `ADD_TAGS`, `ADD_ATTR` and
  `HTML_INTEGRATION_POINTS`, and `dompurifyConfig` when set, never
  `SAFE_FOR_TEMPLATES` (C-3509 item 4).
  - Files: `crates/hex-ui/scripts/frame-vendor.mjs`, `crates/hex-ui/scripts/frame-vendor.test.mjs`, `crates/hex-ui/scripts/fixtures/frame-vendor/`, `crates/hex-ui/frame/vendor/VENDOR.toml`, `crates/hex/tests/console_t11_pin.rs`
  - Covers: C-3509, C-3582, S-3558

#### T11R13 — frame route and embed (class standard, mark review)

Gate: pipeline gate; `console_t11_frame.rs`, `http/tests.rs`,
`console_contract_http.rs`, `console_contract_core.rs` green; `task
rust:size` green with the new allowance; `dist plan` lists the licence
file. Amendment (2) rewrote this row: the files are embedded as zstd -19
bytes, served as zstd, a cached gzip transcode or plain, and carry no
`integrity` (C-3578); the slice no longer stops here at P-5's figure.

- [ ] **Step T11R13.1:** Tests first in `console_t11_frame.rs`: the
  hash is stable, matches `^[0-9a-f]{16}$` and changes with any plain
  file's byte; `frame_zst_round_trip` (each embedded `.zst` decodes to
  the plain file in `frame/dist/`, C-3578 item 1); a page with a diagram
  carries `<meta name="hex-frame">` with it (T11R14's shell line, now
  non-empty); the `HEX_TEST_FRAME_SET` override serves its plain files
  under `test-seams` and does not exist without it. Then
  `crates/hex-ui/src/frame.rs` (re-exported from `lib.rs`): three
  `include_bytes!` constants of `frame/dist/{frame.html,mermaid.js,boot.js}.zst`,
  not a `rust-embed` struct, because the crate's `rust-embed`
  `compression` feature would compress them again (P-5); no hashing;
  `crates/hex/src/console/diagram/frame.rs`: `frame_hash()` decodes the
  three once, hashes the plain bytes in a fixed order (C-3582: the first
  8 bytes of SHA-256, 16 hex digits) and keeps only the hash; the
  override in `http/handlers.rs` under `test-seams` (§ Key Decisions).
  - Files: `crates/hex-ui/src/lib.rs`, `crates/hex-ui/src/frame.rs`, `crates/hex/src/console/diagram/frame.rs`, `crates/hex/src/console/http/handlers.rs`, `crates/hex/tests/console_t11_frame.rs`
  - Covers: C-3524, C-3583, C-3578
- [ ] **Step T11R13.2:** Route class `frame` (C-3081 as amended, C-3583
  without its `integrity` sentence, C-3578 item 2): `/d/<h>/frame.html`,
  `/d/<h>/mermaid.js`, `/d/<h>/boot.js`; no credential, the Host check
  only; any other `/d/` path, another `<h>`, a 64-hex path and any query
  string 404; no `/d/` route redirects; no `/d/` request logged with its
  query; `seal()` keeps a CORP its handler set; `frame.html` with the
  exact C-3583 CSP including `sandbox allow-scripts` and
  `X-DNS-Prefetch-Control: off`; the scripts with CORP `cross-origin`
  and no `Access-Control-Allow-*`; all three `Cache-Control: public,
  max-age=31536000, immutable`; content types for `html` and `js`.
  Encodings: a request that offers `zstd` (listed with q above 0, or
  covered by `*`) gets the stored bytes with `Content-Encoding: zstd`;
  one that offers `gzip` and not `zstd` gets a gzip -6 transcode made
  once per process on the first such request and cached; one that
  offers neither gets the decoded bytes; every reply `Vary:
  Accept-Encoding`. The `/d/` replies set their own headers and bypass
  `reply.rs`'s `encode()`; `accepts()` gains the `*` rule for the `/d/`
  route only, so the `/assets/` negotiation, where `*` does not count,
  is unchanged. `frame_encodings` (S-3582: `zstd`, `gzip, deflate`,
  none, `zstd;q=0, gzip` and `*`; all decode to the same bytes, whose
  SHA-256 for `mermaid.js` is the pin's; `Vary: Accept-Encoding` on
  every `/d/` reply, a 404 included), `frame_route_and_headers`
  (S-3556 as amended), route-class table test in
  `console_contract_core.rs`.
  - Files: `crates/hex/src/console/routes.rs`, `crates/hex/src/console/http/handlers.rs`, `crates/hex/src/console/http/reply.rs`, `crates/hex/src/console/http/tests.rs`, `crates/hex/tests/console_contract_core.rs`, `crates/hex/tests/console_t11_frame.rs`
  - Covers: C-3583, C-3081, C-3578, S-3556, S-3582
- [ ] **Step T11R13.3:** The page policy (C-3083, C-3584): every HTML
  page's CSP gains exactly `frame-src
  http://127.0.0.1:<port>/d/<h>/frame.html
  http://localhost:<port>/d/<h>/frame.html` plus one entry per
  `--allowed-host`, and the frame CSP's `script-src` and
  `frame-ancestors` the same hosts; nothing else changes.
  `page_csp_frame_src_exact` in `console_contract_http.rs` (the policy
  equals C-3083's plus that source, with and without an allowed host).
  - Files: `crates/hex/src/console/http/reply.rs`, `crates/hex/src/console/http/mod.rs`, `crates/hex/tests/console_contract_http.rs`
  - Covers: C-3083, C-3584
- [ ] **Step T11R13.4:** Size and attribution (C-3578 item 3, C-3416
  unchanged): re-measure the in-tree delta of this branch against its
  base (`--profile dist`, stripped, x86_64 gnu); `size_allowance_t11`
  first: `t11_allowance_bytes` = ⌈`t11_delta_bytes` × 1.1⌉ and at most
  735,311 B (the record's expected allowance from a 668,464 B delta;
  C-3416's 1,048,576 B stays the outer bound). `crates/hex/size.toml`
  `max_bytes` rises by the allowance. Above 735,311 B the step reports
  the figure and stops `blocked` before the embed merges; a records
  request asks for the larger figure (a real `boot.js` of about 20 KB
  was expected to add about 6 KB). `dist-workspace.toml` `include`
  ships `crates/hex-ui/frame/vendor/LICENSES.md`;
  `frame_licenses_shipped`.
  - Files: `crates/hex/size.toml`, `dist-workspace.toml`, `crates/hex/tests/console_t11_frame.rs`
  - Covers: C-3416, C-3570, C-3578

#### T11R14 — the block's page stylesheet and the shell (class standard, server slice)

Gate: pipeline gate (web, bundle built locally and restored, C-003);
`console_t11_page.rs` green; T10's views tests green; `cargo test -p
hex-ui --test budget -- --nocapture` green with the figures in the merge
note (C-004). Design reference: the prototype's diagram block (§ Look).
External start check: T10P12 merged (else `blocked`).

- [ ] **Step T11R14.1:** The block's page CSS in `css/hex-diagram.css`
  and the split, in one step so `hex.css` never carries the new rules.
  Tests first in `budget.rs`: `hex_diagram_css_apart` (C-3099a: the
  built `assets/hex-diagram.css` ≤ 6,144 B zstd-3 and summed apart from
  `hex.css`; `hex.css` holds no `hex-diagram` selector),
  `hex_diagram_css_tokens_only` (no colour literal; no `ul.labels` or
  diagram SVG selector). Then the CSS: caption, takeaway, legend,
  toolbar, stage (hidden until script marks the block as drawing, so the
  server slice shows no empty box), pills, both `details`, the
  no-caption form; tokens only, `light-dark()`, forced colours,
  `prefers-contrast: more`; the old label and SVG rules removed. The
  split: `css/index.css` drops its `hex-diagram.css` import; the shared
  `:is(hex-dag, hex-diagram)` rules of `hex-dag.css` and `base.css` keep
  only what the DAG needs and the rest moves into `hex-diagram.css`;
  `package.json`'s `build` emits `assets/hex-diagram.css` apart
  (embedded by the existing `*.css` glob).
  - Files: `crates/hex-ui/css/hex-diagram.css`, `crates/hex-ui/css/index.css`, `crates/hex-ui/css/hex-dag.css`, `crates/hex-ui/css/base.css`, `crates/hex-ui/package.json`, `crates/hex-ui/tests/budget.rs`
  - Covers: C-3099a, C-3555, C-004
- [ ] **Step T11R14.2:** The shell and the remaining budgets. Tests
  first: `shell_links_diagram_css_iff_stage` and
  `shell_frame_meta_absent_without_hash` in `console_t11_page.rs`;
  `plain_page_has_no_diagram_css` (S-3542), `diagram_share_of_hex_js`
  (C-3571: the bundle with `hex-diagram.ts` minus the bundle built
  without it ≤ 2,048 B) and `frame_set_fits_c3099b` (zstd-3 of
  `frame/dist/{frame.html,mermaid.js,boot.js}` ≤ 921,600 B; skipped
  while `frame/dist/frame.html` is absent, so T11R18's gate asserts it
  ran) in `budget.rs`. Then `views/shell.rs`: links `hex-diagram.css` in
  the head when `Rendered.has_diagram` is set and the asset is embedded
  (C-3556, server half); writes the asset's URL as `data-href` on a
  `template#hex-diagram-css` for `hex.js` to append; writes `<meta
  name="hex-frame" content="<h>">` when `diagram::frame::frame_hash()`
  returns a hash (checked against `^[0-9a-f]{16}$` before it is
  written; T11R4's stub returns none, T11R13 fills it).
  - Files: `crates/hex/src/console/views/shell.rs`, `crates/hex/tests/console_t11_page.rs`, `crates/hex-ui/tests/budget.rs`
  - Covers: C-3556, C-3571, S-3542

#### T11R15 — client engine and images (class deep, mark hard)

Gate: pipeline gate (web); its specs green through `task console:e2e`
on all five projects in the pinned image with axe 0 violations and 0
incomplete, the image present (C-3592 as amended); `hex-diagram.test.ts`
green; the diagram loader's share of `hex.js` ≤ 2,048 B and that
share plus `hex-diagram.js` ≤ 6,144 B, with the other gates of amendment (3)
(§ Key Decisions, meta ruling 2026-12-06; above a limit the step stops
`blocked` with the figure and a records request); `hex_diagram_css_apart` green after the
CSS integration commit of T11R15.7. Each step writes its spec (and its
unit tests) first and sees it fail against the stub element. Fixture
records live in `crates/hex/tests/fixtures/t11/frame/` and reach the
console through `tests/console/diagram-fixtures.ts`, a helper over
`Console.editRecord` and `Console.commit` (C-012). Amendment (2)
rewrote this row: one engine frame per page, a draw queue, an image per
diagram (C-3574, C-3575, C-3576).

- [ ] **Step T11R15.1:** The engine and the image (C-3575 items 1 and 4,
  C-3576 page half). `hex-diagram` reads `<h>` from the head meta
  (rejecting anything not 16 hex digits). One engine per page, created
  when the first `auto` draw is due or on the first "Draw diagram"
  click, never on a page without a rendered block: `iframe` with
  `sandbox="allow-scripts"` set before `src` and before insertion,
  `src="/d/<h>/frame.html"`, `referrerpolicy="no-referrer"`,
  `tabindex="-1"`, `aria-hidden="true"`, `inert`, `title="diagram
  engine"`, a child of `body`, placed off-screen with `position: fixed`
  at 1600 by 1200 CSS px through CSSOM properties; never `srcdoc`,
  `data:` or `blob:`; kept for the page's life. `render` only after that
  frame document's `ready`, one outstanding, `id` a new positive
  integer per `render` of a frame document, `src` the hidden `pre`'s
  `textContent`. On `drawn`: check both strings, build
  `"data:image/svg+xml;charset=utf-8," + encodeURIComponent(s)` for the
  current theme only, put one `img alt=""` with it into `div.pic`, keep
  the other string and build its URL on the first swap; the string never
  enters the page's DOM. `diagram-frame-render` (S-3555 as amended: the
  seven examples in three engines, one engine frame, one `img` per
  block after `drawn`, `div.pic svg` matches nothing, 0 CSP violations,
  requests only to `/d/<h>/`).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/web/elements/hex-diagram.test.ts`, `crates/hex-ui/tests/console/diagram-fixtures.ts`, `crates/hex-ui/tests/console/diagram-frame-render.spec.ts`, `crates/hex/tests/fixtures/t11/frame/`
  - Covers: C-3575, C-3576, C-3584, S-3555
- [ ] **Step T11R15.2:** Page-side message rules (C-3576): accept only
  when `event.source` is the engine's window and `event.origin` is
  `"null"`, `v` is 2, and the data is a plain object with exactly the
  listed keys and types; per `id` at most one of `drawn` or `error`,
  only for the outstanding `id`; then at most one `model`, only for the
  `id` answered last and before the answer to the next `render`; any
  other dropped without effect; strings only through `textContent` or
  as an image URL; post with target `"*"`. Unit tests first in
  `hex-diagram.test.ts` (every forged case of S-3580 at unit level; the
  browser run is T11R16's).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/web/elements/hex-diagram.test.ts`
  - Covers: C-3576, C-3586
- [ ] **Step T11R15.3:** Queue, budgets and click (C-3574 items 3 to 5,
  C-3575 items 9 and 10). No draw before first paint; an intersection
  observer queues every `data-draw="auto"` block that comes within one
  viewport height of the visible area, nearest first; one draw at a
  time; a draw starts once 300 ms have passed since the last scroll,
  wheel, key or pointer event on the page, measured by a timer that each
  event restarts; a started draw is not interrupted. A
  `data-draw="click"` block gets a "Draw diagram" button in its stage
  from `hex.js`; a click skips the wait and goes ahead of the queue
  after any draw in flight answers; the button reads "Drawing…", the
  stage carries `aria-busy="true"`, and the page waits one animation
  frame before posting; an automatic draw sets `aria-busy="true"` until
  its answer. `morph.ts` skips the engine; a `record.changed` morph that
  keeps a block byte-identical (same C-3545 key and source) keeps its
  image, a changed source queues a new draw, and the strings of a
  removed or changed block are dropped; when a stage is removed while it
  or a descendant holds focus, focus moves to the "Diagram source"
  summary. The page holds at most one `iframe` at any time.
  `diagram-frame-idle` (S-3583, driven by `page.clock`: no `render`
  before 300 ms of quiet, one within 2 s after input stops),
  `diagram-frame-lifecycle` (S-3575 browser half: a "Draw diagram"
  button on each `click` block, none on `auto`; S-3576: 12 and 32
  diagrams, no `iframe` before first paint, at most one `iframe` at
  every sample, one `img` per drawn block, no diagram `svg`; the queue
  draws the block nearest the visible area first; a `click` block's
  stage is visible, with its button, before any draw; S-3585; S-3563's
  morph cases; S-3590 with the `focus-steal` boot).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/tests/console/diagram-frame-lifecycle.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-idle.spec.ts`, `crates/hex/tests/fixtures/t11/frame/`
  - Covers: C-3574, C-3575, C-3587, C-3439, S-3563, S-3575, S-3576, S-3583, S-3585, S-3590
- [ ] **Step T11R15.4:** Failure states and replacement (C-3575 items 2
  and 3, C-3590). Watchdog: no `ready` within 10 s of creation, or no
  `drawn` or `error` within 10 s of a `render`, removes the engine;
  when it fires the page yields once and ignores the firing if the
  answer arrived in that turn; the block in flight shows "diagram too
  slow to draw", a second `load` or `ready` shows "diagram failed to
  draw", other blocks stay queued. The engine is removed and created
  again for the next due draw after its watchdog fires, after a second
  `load` or `ready`, and after any `error` of kind `refused` or
  `render`; after 4 replacements in one page life automatic draws stop,
  the waiting blocks show "Reload to draw more diagrams", and a click
  still draws with a fresh engine. The image's `error` event or a
  rejected `decode()` shows "diagram failed to draw" and opens the
  source view. Each `error` kind's pill carries the page's fixed prefix
  and the frame's message through `textContent`; the stage is removed,
  the source view opened, the text alternative kept; every pill is
  announced through the core `announce()` into `hex-status`, and no
  figure has a live region of its own. The agreement check (`model`
  against `data-nodes` and `data-edges`: "Diagram as text may differ
  from the drawing", nothing sent to the server). `diagram-frame-watchdog`
  (S-3564 as amended with the `silent` and `twice` boots; S-3584 with a
  refused source, the `fails-render` boot and five failing blocks;
  S-3589 with the `bad-image` boot), `diagram-frame-agreement` (S-3569
  with the `wrong-counts` boot).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/tests/console/diagram-frame-watchdog.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-agreement.spec.ts`
  - Covers: C-3590, C-3575, S-3564, S-3569, S-3584, S-3589
- [ ] **Step T11R15.5:** Theme (C-3575 item 5, C-3506 item 5). The
  console theme is the root's `data-theme` (set or removed by
  `hex-shell.ts:129-130`, read through a mutation observer, no
  `hex-shell.ts` edit); without it (`auto`) the page follows
  `matchMedia('(prefers-color-scheme: dark)')`. A theme change swaps an
  image's `src` to its other variant: no message, no render; images
  within one viewport height swap at once, the rest as each comes
  within it. While `matchMedia('(forced-colors: active)')` matches, the
  page opens "Diagram as text" in every engine and keeps the image; it
  does not sniff the engine. `diagram-frame-theme` (S-3577, S-3565 as
  amended, S-3530: the `src` changes, no message is posted to the
  engine, no new `render`; in the `forced-colors` project "Diagram as
  text" is open).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/tests/console/diagram-frame-theme.spec.ts`
  - Covers: C-3575, C-3506, S-3530, S-3565, S-3577
- [ ] **Step T11R15.6:** Sizing, toolbar, Full view and keys (C-3541 as
  amended, C-3575 items 6 to 8). Script unhides the toolbar. Fit, Zoom
  50% to 200% by 25% from the nearest step, `aria-disabled` at the
  limits; the image's CSS width and height from `drawn`'s `w` and `h`:
  height = width × h ÷ w, rounded up, each clamped to 20,000 px after
  zoom, width × height after zoom at most 16,000,000 CSS px² (a larger
  request clamps the zoom); nothing drawn again. "Full view" opens a
  modal `dialog` through `showModal()`, labelled by the caption, showing
  the same image URL; Escape closes it and focus returns to the button.
  While the stage has focus, `+` and `=` zoom in, `-` zooms out and `0`
  fits, bound through `bindKeys` (`web/core/keymap.ts`), gated by
  `Prefs.shortcuts`, and listed in the `?` sheet through `listKeys()`'s
  page registrations, so no core file changes. Copy source.
  `diagram-frame-zoom` (S-3566 as amended, S-3532 as amended: Full view
  instead of Full width, no scrollbar inside the stage),
  `diagram-keyboard` (S-3587).
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/tests/console/diagram-frame-zoom.spec.ts`, `crates/hex-ui/tests/console/diagram-keyboard.spec.ts`
  - Covers: C-3541, C-3575, S-3532, S-3566, S-3587
- [ ] **Step T11R15.7:** The module split, the loaders and the new page
  styles. Amendment (3): `hex-diagram.ts` builds into its own module
  `assets/hex-diagram.js` (a second `esbuild` entry); `hex.js` keeps
  only the loader (`web/elements/hex-diagram-load.ts`), which reads the
  URL from `template#hex-diagram-js` and runs `import()` once when the
  page holds a `<hex-diagram>` block at start or a morph brings the
  first one; core state the element needs (key registry, preferences,
  `announce`) comes from `hex.js` through the loader. `budget.rs` gates
  the loader share (2,048 B), loader share plus module (6,144 B), the diagram page's
  scripts (35,840 B) and a plain page without either asset;
  `diagram-css-on-morph` also asserts the module request, once.
  `hex.js` appends the `hex-diagram.css` link from
  `template#hex-diagram-css` once when a morph brings the page's first
  stage (C-3556, client half; a `link` `href` is not a Trusted Types
  sink); `diagram-css-on-morph` (S-3543). The page styles the amendment
  adds (the image in `div.pic`, the Full view dialog, the "Draw diagram"
  button, the `aria-busy` state) go into `crates/hex-ui/css/hex-diagram.css`
  as a C-002 integration commit: the pipeline writes the rules into its
  merge note, and the orchestrator commits them on T11R14's path at
  this pipeline's start, after T11R14 has merged and before this
  pipeline's gate runs. The path stays in T11R14's row, because plan
  lint allows one row per path (a departure from the record's "T11R15's
  files gain", logged). Tokens only; the 6,144 B budget re-checked by
  `hex_diagram_css_apart` in this gate and by T11R21.
  - Files: `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/web/elements/hex-diagram-load.ts`, `crates/hex-ui/tests/console/diagram-css-on-morph.spec.ts`
  - Covers: C-3556, C-3571, S-3542, S-3543
- [ ] **Step T11R15.8:** Contract and gallery: `contracts/hex-diagram.md`
  gets C-3507's text (S-3538 as amended, through `task web:check`'s
  contract drift; `CONTRACTS.md` regenerates in T11R21);
  `gallery/diagrams.html` shows the server markup of the seven examples,
  a `click` block, each server pill, each C-3590 pill state and "Reload
  to draw more diagrams" (no engine in the gallery); the old specimen
  leaves `gallery/graph.html` and its describe block leaves
  `e2e/graph.spec.ts` (its baselines leave in T11R21).
  - Files: `crates/hex-ui/contracts/hex-diagram.md`, `crates/hex-ui/gallery/diagrams.html`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`
  - Covers: C-3507, C-3599, C-3546, S-3538
- [ ] **Step T11R15.9:** Reading without script and accessibility:
  `diagram-no-js` (S-3570, S-3533: script disabled, no `iframe`, no
  `img` in a stage, the toolbar hidden, caption, takeaway, legend, both
  `details` and every row usable); `diagram-frame-axe` (S-3573 as
  amended, S-3534: every diagram fixture with its image present, both
  schemes, 360 px, 400% zoom, reduced motion, forced colours, the Full
  view dialog open once; 0 violations and 0 incomplete; focus order of
  C-3544; nothing animates).
  - Files: `crates/hex-ui/tests/console/diagram-no-js.spec.ts`, `crates/hex-ui/tests/console/diagram-frame-axe.spec.ts`
  - Covers: C-3544, C-3573, C-3592, C-012, S-3533, S-3534, S-3570, S-3573

#### T11R16 — browser security corpus (class standard, mark review)

Gate: pipeline gate (web); its specs green through `task console:e2e`
on all five projects; the expected-outcome file reviewed by a
`standard`-class reviewer at its first run. Amendment (2) changed the
message cases (version 2), added hostile `drawn` strings and the page
DOM check, and replaced the memory test (C-3579 item 5).

- [ ] **Step T11R16.1:** `diagram-frame-refusals` (S-3559 as amended):
  a directive mid-line, one inside a label and front matter after a
  blank line, each through the page (a preflight refusal) and raw to
  the real `boot.js` (`refused` by its own scan, before `parse`); a
  16,385-byte source raw (`refused` by the byte check); a `pie` source
  raw (`unsupported`); the matching pills.
  - Files: `crates/hex-ui/tests/console/diagram-frame-refusals.spec.ts`
  - Covers: S-3559, C-3594, C-3577
- [ ] **Step T11R16.2:** `diagram-frame-messages` (S-3560 as amended,
  S-3580): forged messages of version 1, with an extra key, a wrong
  type, a non-finite size, a string over 2 MiB, a string not starting
  `<svg`, a `drawn` for an `id` not outstanding, a second `drawn`, a
  `model` before any answer, from another window, with an origin other
  than `"null"`, and a `render` to the engine from a window other than
  its parent: each dropped or clamped with no effect; inside the frame
  `new URL(location.href).origin` is the console origin,
  `location.origin` is `"null"`, reading `parent.document` throws;
  `frame.html` at top level runs no Mermaid.
  - Files: `crates/hex-ui/tests/console/diagram-frame-messages.spec.ts`
  - Covers: S-3560, S-3580, C-3576, C-3594
- [ ] **Step T11R16.3:** `diagram-frame-navigation` (S-3561): the
  `navigates` test boot sends the engine to `/d/<h>/x`, `/r/…` and
  `http://example.invalid/`; each refused by the page's `frame-src`; no
  request leaves `/d/<h>/frame.html`.
  - Files: `crates/hex-ui/tests/console/diagram-frame-navigation.spec.ts`
  - Covers: S-3561, C-3594
- [ ] **Step T11R16.4:** `diagram-frame-hostile` (S-3562, S-3591): the
  30 hostile fixtures, those under the caps through the page and all
  raw to a bare engine, in three engines: DOM scan of the engine clean
  (no `script`, no `on*`, no `javascript:` or non-fragment link, no
  `iframe`, `object` or `embed`), the page DOM holding no diagram `svg`,
  no dialog, no stray request; over-cap fixtures never get a `render`;
  the five GHSA fixtures and the label fixtures (`<a href>`, `<a
  target=_blank>`, `<form>`, `<svg><use>`, `<style>@import`) on three
  paths (page, raw real boot, raw `no-guard` boot) against
  `fixtures/t11/frame-security/outcomes.toml`, written first; the
  `hostile-drawn` boot's image: nothing runs, no request leaves, no
  navigation happens.
  - Files: `crates/hex-ui/tests/console/diagram-frame-hostile.spec.ts`, `crates/hex/tests/fixtures/t11/frame-security/`
  - Covers: S-3562, S-3591, C-3594, C-3575
- [ ] **Step T11R16.5:** `diagram-frame-corpus`: the 167 corpus
  fixtures each drawn as an image with 0 CSP violations and requests
  only to `/d/<h>/`; `/d/<h>/` serves no record text.
  - Files: `crates/hex-ui/tests/console/diagram-frame-corpus.spec.ts`
  - Covers: C-3594
- [ ] **Step T11R16.6:** `diagram-frame-memory` (S-3578, C-3579 item
  5): the spec launches its own browser per engine with
  `browserType.launchServer()` and sums proportional set size over that
  server's process tree (`/proc/<pid>/smaps_rollup`, median of three
  samples 1 s apart, 2.5 s after the last drawing), so the browsers of
  other workers do not count; it samples an idle console page first,
  in the same browser, then loads the 32-block record of T11R15's
  `crates/hex/tests/fixtures/t11/frame/` (the cost note's family mix:
  the seven release 1 examples plus three median flowcharts, repeated
  to 32 blocks) and draws every block (clicking the `click` ones). Growth over that idle page is at
  most 208 MB (Chromium), 340 MB (Firefox) and 519 MB (WebKit), until
  T11R17's re-set ceilings replace them by a C-002 integration commit;
  the page holds at most one `iframe` at every sample. The run's load
  and figures go into the merge note.
  - Files: `crates/hex-ui/tests/console/diagram-frame-memory.spec.ts`
  - Covers: S-3578, C-3579, C-3594

#### T11R17 — render benchmark and time gates (class standard)

Gate: pipeline gate (web); the bench spec runs locally once with
`HEX_T11_BENCH=1` (figures and load in the merge note, report-only);
`actionlint` clean when installed. Amendment (2) set the gates.

- [ ] **Step T11R17.1:** Fixtures first: `crates/hex/tests/fixtures/t11/bench/`
  holds per family a ladder at the cost note's weights (5, 10, 20, 40
  and 80 nodes; § 2's recipe) for the fall-back below; the budget
  fixtures (at the budget weight, with nested groups, with every edge
  labelled) and the at-cap fixtures are read from T11R10's
  `fixtures/t11/render/` and T11R2's `fixtures/t11/at-cap/`. Then
  `diagram-frame-bench.spec.ts`, its describe block named
  `diagram_frame_bench` as the record's scenario tables name it (S-3579; skipped unless
  `HEX_T11_BENCH=1`; run only in the `chromium`, `firefox` and `webkit`
  projects, with `--workers=1 --retries=0`, because
  `playwright.console.config.ts` has no timing project and is not a T11
  file, C-012). Gates (C-3579 items 1, 2, 4): the longest page stall of
  an automatic draw at each budget fixture at most 300 ms per engine
  (sequence: at its caps); a clicked draw at the caps at most 4 s; the
  first drawing within 1.5 s of the engine's creation and ten in view
  within 3 s of first paint, a block waiting for a click not counted.
  The 1-minute load beside each figure; a figure taken at a load above
  2 is re-run once before it counts. Each gate is first seen failing
  against a planted 400 ms busy loop in a test boot.
  - Files: `crates/hex-ui/tests/console/diagram-frame-bench.spec.ts`, `crates/hex/tests/fixtures/t11/bench/`
  - Covers: C-3579, C-3593, S-3579
- [ ] **Step T11R17.2:** Reports and the ceiling re-set, in the same
  spec, written after T11R17.1's gates pass. Reports, not gates: the page of
  ten typical diagrams over the idle page beside +92, +107, +161 MB;
  growth over 300 redraws of one block; the 32-block growth with both
  variants held, from which the ceilings are re-set by C-3579 item 5's
  rule (1.25 times the largest growth) for T11R16's spec; the encoded
  URL length of the largest image drawn. A JSON report as an artifact;
  a unit test over the report writer checks the 1.25 rule on a fixed
  set of figures.
  - Files: `crates/hex-ui/tests/console/diagram-frame-bench.spec.ts`
  - Covers: C-3579, C-3572, S-3572
- [ ] **Step T11R17.3:** Workflow, fall-backs and the manual item.
  `.github/workflows/diagram-frame-bench.yml` (dispatch only; builds the
  `test-seams` binary, runs the spec in the pinned image with
  `HEX_T11_BENCH=1` on a GitHub-hosted runner, the idle runner; the
  figures in the job summary; top-level `permissions: {}`, `contents:
  read` per job, pinned action SHAs, `persist-credentials: false`,
  `--locked` on cargo, no deploy, release or tag step). Fall-backs, each
  a C-009 integration commit on `TABLE` with the figure logged: a
  family over 300 ms gets as its budget the largest ladder weight that
  meets it, or `Click` when that falls below its smallest corpus
  fixture; a family over 4 s at the caps becomes `Source` until a later
  amendment lowers its caps. The job summary and the spec's header list
  the manual item: a headed check per engine that the SVG's
  forced-colours rules apply inside an image (C-3579 item 8); a pass is
  logged as a records request, and the page keeps opening "Diagram as
  text" under forced colours (C-3506 item 5). The owner runs the headed
  check at the first dispatch of the workflow.
  - Files: `.github/workflows/diagram-frame-bench.yml`, `crates/hex-ui/tests/console/diagram-frame-bench.spec.ts`
  - Covers: C-3579, C-3593

#### T11R18 — frame-set budget in the browser (class standard)

Gate: pipeline gate (web); `cargo test -p hex-ui --test budget --
--nocapture` shows `frame_set_fits_c3099b` ran (not skipped) and
passed; `cargo nextest run -p hex --test console_t11_budget` green; the
spec green on all five projects. Amendment (2) added the served
encodings.

- [ ] **Step T11R18.1:** `console_t11_budget.rs` ›
  `frame_set_served_fits_c3099b` first (C-3578 item 4): the three
  `/d/<h>/` files fetched from an in-process console with
  `Accept-Encoding: zstd` and with `gzip, deflate` each sum to at most
  921,600 B as served. Then `diagram-budget.spec.ts` (S-3571 as
  amended, S-3542's browser half): a plain page loads no `/d/` file and
  no `hex-diagram.css`; a diagram page loads the frame set only after
  first paint, at most 3 frame requests counted apart, at most 8 other
  requests; the transferred frame-set bytes at most 921,600 B in each
  engine (Chromium and Firefox receive zstd, WebKit gzip); the
  10-diagram fixture plan within C-3099's HTML clause.
  - Files: `crates/hex-ui/tests/console/diagram-budget.spec.ts`, `crates/hex/tests/console_t11_budget.rs`
  - Covers: C-3099b, C-3578, S-3571

#### T11R19 — node comment targets (class standard)

Gate: pipeline gate; `console_t11_comments.rs` green; T10's key and
anchor tests green. External start check: T10P12 merged (else
`blocked`); when T10P12 stands blocked or out of scope at T11R21's
turn, the row is dropped (§ Key Decisions, "Dropping a row").

- [ ] **Step T11R19.1:** Tests first: `node_comment_keys` (S-3537, Rust
  half: keys `x-pair/n-G`, a state id, a class name, an entity name, a
  participant id; `[*]` has no button; the button name),
  `node_targets_exclude_pseudostates`. Then `comments.rs` returns, per
  `Outline` node row, `data-c="n-<node id>"` and the `a.cm` mark (≥ 24 ×
  24 CSS px, named `Comment on node "<label>" in diagram "<caption>"`);
  pseudostates and synthetic nodes (by kind) get none; the C-3434 key
  check in `render/ids.rs` accepts the `n-` segment of C-007;
  `console/anchor/` resolves a node key to its row, an orphaned node
  follows T10's resolution ladder; nothing inside the frame is a target
  (C-3434 as amended). The merge carries the `diagram` row's `targets`
  integration commit on `components.toml` and `tests/manifest.rs`
  (C-002); T10's `every_directive_declares_targets` runs in this gate.
  - Files: `crates/hex/src/console/diagram/comments.rs`, `crates/hex/src/console/render/ids.rs`, `crates/hex/src/console/anchor/`, `crates/hex/tests/console_t11_comments.rs`
  - Covers: C-3545, C-3434, C-007, S-3537

#### T11R20 — the `hex-diagram` skill (class standard)

Gate: pipeline gate; `grim build` exit 0 for `hex/hex-diagram`,
`hex/hex-core`, `hex/hex-discuss`, `hex/hex-architect`, `hex/hex-plan`,
`hex/hex-review`, `hex/hex-execute` and `hex/hex-init`; `task hex:verify`
green; `skill_text_t11.rs` green; T8P1's gates `cargo nextest run -p hex
--test call_sites --test pin_sites --test text_mode_calls` green over
the new files; the second fidelity check passes. External start check:
T10P9 merged (else `blocked`).

- [ ] **Step T11R20.1:** The skill's entry file. Tests first in
  `skill_text_t11.rs`: `diagram_types_equal_the_skill_table` (S-3545),
  `skill_files_and_description`, `type_table_rows_and_pointers`,
  `skill_states_limits_and_type_rules`, `skill_lint_loop_and_fallback_text`,
  `skill_examples_lint_and_oracle` (S-3546, over every example in the
  skill's files; the oracle half runs through T11R2's package, skipped
  without `node`, required in `diagram-ci.yml`),
  `pitfalls_complete_and_confirmed` (no "broken in the engine"
  sentence). Then `hex/hex-diagram/SKILL.md` (about 150 lines, ≤ 500
  lines and ≤ 5,000 tokens; the C-3561 description; the C-3562 type
  table; C-3563 limits; the C-3565 lint loop as C-3596 changes it: `hex
  lint` or `hex_record_check`, the oracle where present, else the
  statement that no Mermaid parser checked the diagram and the console
  shows a parse error when viewed; mode hooks; links; capability
  classes only). The reference tests stay red until T11R20.4.
  - Files: `hex/hex-diagram/`, `crates/hex/tests/skill_text_t11.rs`
  - Covers: C-3560, C-3561, C-3562, C-3563, C-3565, C-3569, C-3596, S-3545, S-3546
- [ ] **Step T11R20.2:** References, part 1: the first three of the nine
  `references/*.md` C-3561 lists, in its order (40 to 80 lines each,
  every example lint-clean with `accTitle` and `accDescr`).
  - Files: `hex/hex-diagram/`
  - Covers: C-3561, C-3564
- [ ] **Step T11R20.3:** References, part 2: the next three.
  - Files: `hex/hex-diagram/`
  - Covers: C-3561, C-3564
- [ ] **Step T11R20.4:** References, part 3: the last three, including
  C-3564's pitfalls without the sentence C-3596 drops; every
  `skill_text_t11.rs` test of T11R20.1 green.
  - Files: `hex/hex-diagram/`
  - Covers: C-3561, C-3564, C-3596
- [ ] **Step T11R20.5:** Hooks and index: at most 2 lines in each of
  the five mode `SKILL.md` files per C-3566; `hex-core/SKILL.md` indexes
  the skill; the `protocol.md` load map gains one row;
  `record-blocks.md` gains one link line. `hex_diagram_indexed_linked_no_model`,
  `mode_hooks_text` first.
  - Files: `hex/hex-discuss/SKILL.md`, `hex/hex-architect/SKILL.md`, `hex/hex-plan/SKILL.md`, `hex/hex-review/SKILL.md`, `hex/hex-execute/SKILL.md`, `hex/hex-core/SKILL.md`, `hex/hex-core/references/protocol.md`, `hex/hex-core/references/record-blocks.md`, `crates/hex/tests/skill_text_t11.rs`
  - Covers: C-3560, C-3566
- [ ] **Step T11R20.6:** Templates (C-3567): `templates_diagram_slots`
  first; `adr.md`'s placeholder becomes the C4-style `flowchart TB` fence
  with `acc` lines; `plan.md`'s wave graph gains `accTitle` and
  `accDescr` (its `backfill-files.txt` row flips to `done` through a
  C-002 integration commit at this merge); `discussion.md` unchanged;
  `taskfiles/hex.taskfile.yml` runs `hex lint` over the templates
  (S-3549).
  - Files: `hex/hex-init/assets/templates/adr.md`, `hex/hex-init/assets/templates/plan.md`, `taskfiles/hex.taskfile.yml`, `crates/hex/tests/skill_text_t11.rs`
  - Covers: C-3567, S-3549
- [ ] **Step T11R20.7:** Membership and text: a membership test first
  (`hex_diagram_member`: both manifests list it, `hex/DESIGN.md` says
  eleven, its word count unchanged and ≤ 5,000); `hex/hex.toml`
  `[skills]` gains `"hex-diagram" = "./hex-diagram:latest"`;
  `hex/publish.toml` gains `[skills."hex-diagram"]` at the lockstep
  version; `hex/DESIGN.md` "ships ten" becomes "ships eleven";
  `hex/README.md` and `README.md` say eleven; `hex/CHANGELOG.md` entry.
  S-3544.
  - Files: `hex/hex.toml`, `hex/publish.toml`, `hex/DESIGN.md`, `hex/README.md`, `README.md`, `hex/CHANGELOG.md`, `crates/hex/tests/skill_text_t11.rs`
  - Covers: C-3560, S-3544
- [ ] **Step T11R20.8:** Evals (C-3568 as C-3596 changes it): the self-
  test `lint_grader` (S-3548) first, over the ok path, zero matched
  files, a warning-only file, the `rule_prefix` filter, the
  changed-during-run filter and both missing tools; then the `lint`
  grader in `case_run.py`, registered in `GRADERS`, running `hex lint
  --json` and the oracle over the matched files and failing with "hex
  binary or Mermaid oracle missing: grader would be vacuous" when either
  is absent; the eight case directories, checked by
  `eval_cases_match_record`.
  - Files: `hex/evals/case_run.py`, `hex/evals/tests/test_case_run.py`, `hex/evals/plugin-eval/evals/diagram-adr-structure/`, `hex/evals/plugin-eval/evals/diagram-plan-sequence/`, `hex/evals/plugin-eval/evals/diagram-discuss-flow/`, `hex/evals/plugin-eval/evals/diagram-review-sequence/`, `hex/evals/plugin-eval/evals/diagram-type-choice/`, `hex/evals/plugin-eval/evals/diagram-none-when-trivial/`, `hex/evals/plugin-eval/evals/diagram-trigger/`, `hex/evals/plugin-eval/evals/diagram-lint-clean/`
  - Covers: C-3568, C-3596, S-3548
- [ ] **Step T11R20.9:** Second fidelity check (C-3596) and S-3547: run
  the eight cases through plugin-eval when the host has it and a model,
  else spawn `standard`-class workers that load the skill and answer the
  eight prompts seven times each; at least 50 agent-written diagrams;
  pass when the oracle accepts each and the reader's counts equal
  Mermaid's on each, and ≥ 95% lint with no `diagram-*` error. On a
  miss, fix the skill text once and re-run. Results in the Execution
  Log; nothing committed.
  - Files: none
  - Covers: C-3596, S-3547

#### T11R21 — the final bundle rebuild (class standard)

Gate: `task web:verify` green (drift included); the budgets of
§ Budgets green on the committed bundle. External start check: T10P10
merged (else `blocked`). After the frame rows are dropped (§ Key
Decisions, "Dropping a row"), the same step rebuilds the server-slice
bundle and the frame-set budget stays skipped.

- [ ] **Step T11R21.1:** `npm run build`; regenerate `CONTRACTS.md`;
  retake every baseline in one pinned-image run (the old
  `graph.spec.ts/diagram-*.png` removed); `cargo test -p hex-ui --test
  budget` (amendment (3): the loader share, `hex-diagram.js`, the
  diagram page's scripts); commit only the generated files. With the
  first commit of `assets/hex-diagram.js`, `drift:assets` in
  `taskfiles/web.taskfile.yml` names it (an out-of-set line, held back
  from T11R15.7 so that T10P10's drift gate does not fail on an asset
  not yet committed), and `gallery/shell.html` links
  `{{asset:hex-diagram.css}}` after `hex.css` (held back from T11R15.8:
  `gallery_html` refuses a page whose asset is not embedded, so the
  line waits for the committed asset; without it the new
  `g-hex-diagram` section fails axe `target-size`). The unreferenced
  `graph.spec.ts/diagram-*.png` baselines leave, and `dag-*.png` is
  retaken (stale since T11R14's `hex-dag.css` edit).
  - Files: `crates/hex-ui/assets/hex.js`, `crates/hex-ui/assets/hex-diagram.js`, `crates/hex-ui/assets/hex.css`, `crates/hex-ui/assets/hex-diagram.css`, `crates/hex-ui/CONTRACTS.md`, `crates/hex-ui/e2e/__snapshots__/`
  - Covers: C-003, C-3571, S-3542

#### T11R22 — end to end over the real binary (class standard)

Gate: `task console:e2e` green with `t11.spec.ts` on all five projects,
on the committed bundle (no local rebuild). External start check:
T10P13 merged; when it stands blocked or out of scope, the node-comment
case is skipped with that reason and logged. **No-frame variant** (after
the frame rows are dropped): the same spec with the frame cases skipped
by a `TABLE`-driven flag, asserting instead that no `iframe` exists and
that every block reads as the server slice delivers it.

- [ ] **Step T11R22.1:** Fixture `crates/hex/tests/fixtures/console-t11/`:
  a plan with one diagram of each release 1 type, `%% link` rows, a
  costly diagram, and one block per failure case (unsupported type,
  refusal, over a cap, a 33rd diagram, a source Mermaid rejects).
  `t11.spec.ts` adds it through `Console.editRecord` and runs the owner
  criteria of § Owner criteria; source toggle and "Diagram as text"; a
  node link; `diagram-node-comment` (S-3537: a node comment reaching the
  inbox, the block as target when T11R19 was deferred, `a.cm` at least
  24 × 24 CSS px); `diagram-morph-focus` (S-3520: focus on a row
  survives an edit elsewhere); each pill; light and dark; script off;
  axe clean outside the frames.
  - Files: `crates/hex/tests/fixtures/console-t11/`, `crates/hex-ui/tests/console/t11.spec.ts`
  - Covers: S-001, S-3537, S-3520

### Integration and review

- [ ] **Server-slice gate** at T11R11's merge (its pipeline gate), logged
  with the commit; the frame slice starts only after it (C-009).
- [ ] All pipelines merged, or dropped with their cause logged (§ Key
  Decisions, "Dropping a row").
- [ ] Every `deferred` row of `backfill-files.txt` backfilled by an
  integration commit once its track is at `State: review` or later and
  flipped to `done`; `backfill_whole_tree` runs with `--ignored` after
  those commits.
- [ ] `crates/hex/size.toml` `max_bytes` becomes the measured size plus
  5% when the later of T10's and T11's last pipelines merges, with
  `measured_at`; later rises need an ADR or a dated owner decision.
- [ ] Integration gate: `task rust:verify`, `task rust:size`, `task
  web:verify`, `task console:e2e`, `task hex:verify`, `kb lint` clean.
- [ ] CI-only proofs, once the branch is pushed (the owner's act; then
  dispatching is the meta-orchestrator's): `diagram-ci.yml` (`oracle`,
  `fuzz`), `diagram-supply.yml` (pin and OSV), `diagram-frame-bench.yml`
  (the C-3579 gates with load: 300 ms automatic, 4 s clicked, 1.5 s and
  3 s; a family over a gate takes T11R17.3's budget fall-back),
  `console-ci.yml` (all specs in three engines).
- [ ] `/hex-review` over the landed range with the security perspective
  (new surfaces: diagram source, the vendored script and its supply
  chain, the `/d/` route and its headers, the page `frame-src`, the
  message schema, the test-seams frame override, `%% link` targets, the
  oracle package, the fuzz crate).
- [ ] Every `adr_0035` Validation box this track can tick is ticked in an
  Execution Log entry with its evidence; T11 does not edit the ADR text
  beyond the backfill's fence info lines.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---------|---------|---------|
| `@mermaid-js/tiny` (vendored file, not a Cargo or runtime npm dependency) | 12.4.1, exact, ≥ 3 days published | the frame's renderer (C-3582) |
| mermaid, @mermaid-js/tiny, jsdom (npm, `crates/hex-ui/oracle/` only) | 12.4.1, 12.4.1, exact pin | oracle, model export, dependency tree (C-3528, C-3588), 0 B shipped |
| zstd, flate2 | workspace versions (zstd 0.14.5), already in `crates/hex` (zstd also in `crates/hex-ui`) | decoding the embedded `.zst` files and the gzip -6 transcode (C-3578); the embed itself is `include_bytes!` |
| cargo-fuzz, libfuzzer-sys (fuzz crate only) | nightly toolchain, CI | `diagram_source` (C-3528) |

No new Cargo dependency; no engine dependency (C-3595).

### Service Dependencies

| Service | Status | Notes |
|---------|--------|-------|
| T10P1 merged (with T10P1.9) | Needed | T11R4 and the server slice; T11R13, T11R14 |
| T10P2 merged | Needed | T11R4 (the arm in `code.rs`), T11R7, T11R13 |
| T10P12 merged | Needed | T11R14 (and through it the server-slice gate and the frame slice), T11R19 (else dropped) |
| T10P13 merged | Needed | T11R22's node-comment case (else skipped and logged) |
| T10P10 merged | Needed | T11R21 |
| T10P9 (after T8P1, T8P6) merged | Needed | T11R20 |
| docker (pinned Playwright image) | Available | probes, web pipelines, T11R21, T11R22 |
| npm registry, OSV API | Needed | T11R1, T11R2, T11R3, `diagram-supply.yml` |
| A pushed branch | Owner's act | CI-only proofs at integration |
| A model for plugin-eval | Optional | T11R20.9 falls back to worker-written diagrams |

## Rollback Plan

1. Before a release, revert the merge commits; the size allowance, the
   rule rows and the fence attributes revert with their pipelines.
2. The frame slice alone: revert T11R12, T11R13 and T11R15 to T11R18
   (T11R14 is server slice and stays); the server slice
   stands as option E (the stage stays hidden without a frame, the text
   alternative and source carry every diagram), which is the record's
   stated fall-back (C-3590).
3. After a release, the frozen surface (fence attributes, slugs, comment
   keys, `%% link`, the skill name, `/d/<h>/` and the `v: 2` schema)
   stays; drawing can be switched off per family by setting its draw
   budget in `TABLE` to `Source` (or `Click`), and lint keeps working on
   preflight and the reader.
4. The backfill is fence attributes only; reverting it changes no line
   count.

## Risks

| Risk | Mitigation |
|---|---|
| A Mermaid sanitiser bypass runs script inside the engine frame, which now sees every diagram of the page and can return a false image for another block (amendment (2) § Residual risks, accepted). | The frame is the containment (C-3583, C-3584, opaque origin, `frame-src` exact, no cookie, `connect-src 'none'`); the image runs nothing and fetches nothing (S-3591); T11R16's corpus; the OSV workflow and C-3594's advisory rule bound the window. |
| `mermaid.parse` does not report configuration in its result. | P-1 decides; the boot's own scan is the planned fall-back, and preflight already refuses every form on the server. |
| A family's automatic draw stalls the page over 300 ms, or a clicked draw at the caps over 4 s, on the idle runner. | T11R17's fall-back: a lower budget, `Click`, or `Source` for that family, by a C-009 integration commit; a started draw cannot be stopped (amendment (2) § Residual risks). |
| Memory grows with replaced engines or long sessions (Firefox and WebKit keep removed frames). | One engine per page, at most 4 replacements (C-3575 item 2); T11R16's growth gate; long sessions reported only (§ Budgets, manual or unmeasured). |
| The real `boot.js` pushes the binary delta over 735,311 B. | T11R13.4 measures first; above it the row stops before its embed merges and the records are asked; the server slice stands. |
| The `hex.js` diagram share outgrows 2,048 B with the queue, idle gate, dialog, keys and variant swap. | T11R15's gate measures it; above it the row stops and the records are asked (§ Key Decisions). |
| Two serialisations per diagram cost more memory than the ceilings measured with one. | T11R17 re-sets the ceilings with both variants held, by C-3579 item 5's rule. |
| An inlined package has no admissible licence (`khroma`, or the install tree's Unlicense package if the bundle inlines it). | T11R3.2 reads the licence facts first and decides membership from the bundle; a block drops the frame slice and keeps the server slice (§ Key Decisions, "Dropping a row"). |
| T10P12 slips, holding the server-slice gate and the frame slice. | Accepted: `shell.rs` and the head link are T10P12's to land first. T11R5 to T11R10 run meanwhile; T11R11 waits. |
| The reader and Mermaid disagree on a fixture. | `reader_differential` fails until fixed or recorded with a reason; at view time the count pill tells the reader. |
| T10P1 or T10P2 slips, holding the whole server slice. | T11R1 to T11R3 need neither; the plan says so and nothing else can start earlier without a hub collision. |
| The amended T10 plan moves a file T11 uses (`code.rs`, `ids.rs`, `anchor/`, `shell.rs`). | C-006 and C-002: the orchestrator re-reads the T10 table before each wave; a moved hub becomes an integration commit. |
| The backfill collides with another run's plan edits. | Named files under C-006; a busy file is `deferred` to an integration commit; one info line per fence, line-neutral. |
| T8 releases before T11R20. | Accepted by C-3580: the skill ships in the next release. |
| A Mermaid update breaks the internal model API. | `model-api.test.ts` fails at the update; the boot omits `model` and the count check is silent (owner decision 9). |

## Open Questions

None. Every doubt the amended record leaves to the plan is decided in
§ Key Decisions or turned into a probe with a pass rule and a fall-back
(§ Probes). No `[NEEDS CLARIFICATION]` marker remains.

## Checklist

### Before Starting

- [x] ADR accepted and amended (`adr_0035` § Amendment 2026-12-06 and § Amendment 2026-12-06 (2); `adr_0030` and `adr_0034` amendments of the same date)
- [x] Feature branch resolved: `hex/hex-web-console`
- [ ] T10P1 and T10P2 merged before T11R4 and T11R7; T10P12 before T11R14

### Before PR

- [ ] All tests passing; `task console:e2e` green with every `diagram-*` spec and `t11.spec.ts`
- [ ] Budgets of § Budgets measured and logged
- [ ] Documentation updated (skill, templates, READMEs, changelog, `VENDOR.toml`)

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`

## Plan review

### Amendment (2) review, 2026-12-06

One `reviewer` (focus spec, class standard) checked the amendment (2)
rewrite. Verdict: **Request changes** (0 Block, 6 Fix, 7 Note); every
Fix and six Notes are applied, and the verdict after fixes is Approve.
Checked clean: Depends on, Wave, Marks and Status cells and the Order
table unchanged; unchanged rows untouched; every new id covered, with
101 contract ids and 75 record scenarios plus S-001; every gate of
`adr_0035` C-3579 present with its number; each manual item has an
owner or a deferral; the code facts of the rewritten steps; the
program plan's T11 row edit line-neutral.

| Finding | Change |
|---|---|
| Fix: C-001 still asked for a `frame` flag and a live cap | C-001 and T11R1's gate note mark both clauses superseded by amendment (2) |
| Fix: T11R15.7 did not say who writes the CSS rules on T11R14's path, or when | The pipeline writes the rules in its merge note; the orchestrator commits them at the pipeline's start, before its gate; logged as a departure from the record |
| Fix: T11R17.1 too large for one sitting | Split into T11R17.1 (fixtures, spec, gates), T11R17.2 (reports, ceiling re-set) and T11R17.3 (workflow, fall-backs, manual item) |
| Fix: T11R12.7 did not test the waiver correction, and `frame_asset_pin`'s comparison was unnamed | Assertions: no reason says "pass no options", each names `FORBID_TAGS`; the pin compares the key record with `probe-keys.txt` plus `deterministicIDSeed` |
| Fix: T11R16.6's 32-block record was unnamed | The record of T11R15's `fixtures/t11/frame/`, with the cost note's family mix |
| Fix: Covers cells missed C-3586, C-3587, S-3563 and C-3554 | Added to T11R15.2, T11R15.3 and T11R11.1 |
| Notes: queue order; `click` stage visible before any draw; `Vary` on every `/d/` reply, the 404 included; re-plan paragraph and six-live bullet marked superseded; owner of the headed forced-colours check; `diagram_frame_bench` named | Applied |
| Note: split T11R12.2 and T11R12.6 | Declined: renumbering would move step ids the coverage table and S-3558's owner cite; both steps stay one sitting each |

### Re-plan review, 2026-12-06

One `reviewer` (focus spec, phase post-stub, class standard) checked the
re-planned decomposition. Verdict: **Request changes** (3 Block, 12 Fix,
8 Note); every Block, Fix and Note is applied, and the verdict after
fixes is Approve. Checked clean: the coverage
count (67 + 12 + 12 = 91 contracts, 58 scenarios), withdrawn ids absent,
waves, Depends on cells, the critical path, the hard marks, the § Out of
Scope contract numbers, the C-011 filter, § Look, no edit under
`.agents/design/`, OSV only under `.github/workflows/`, `deny.toml`
unchanged, and twelve spot-checked code facts.

| Finding | Change |
|---|---|
| Block: T11R10 rewrote `hex-diagram.css` inside `hex.css` while the split waited in T11R18 behind T10P10, whose rebuild would measure the new rules against C-3492 | The CSS rewrite, the split and the shell link move into one server-slice row, T11R14 (after T10P12), so `hex.css` never carries the new rules; T11R11 depends on it; T11R18 keeps only the browser budget spec |
| Block: every frame-slice fall-back stranded T11R21 and T11R22, with no way out but a person | § Key Decisions, "Dropping a row": the stopped rows go `failed` with the cause, their ids leave T11R21's and T11R22's Depends on cells, T11R21 rebuilds the server-slice bundle, T11R22 has a no-frame variant |
| Block: `crates/hex-ui` has no `sha2`, yet the pin, SRI and frame-hash steps hashed there, which needs a Cargo edit no row lists | All hashing moves to `crates/hex` (has `sha2`): `diagram/frame.rs` (stub by T11R4, owned by T11R13), `console_t11_pin.rs`, `console_t11_documents.rs` |
| Fix: inlined licences taken from the whole tree would trip on the tree's Unlicense package | Membership from bundle evidence; Unlicense named as the expected hit with its fall-back (§ The vendored script, T11R3.2) |
| Fix: `npm run check` would lint vendored and generated code and refuse the boot's SVG sink | `eslint.config.js` in T11R2: ignores, plus a scoped override for `web/frame/boot.ts` (`innerHTML`, § Key Decisions) |
| Fix: T11R4 waited on the probes, which may wait 6 hours | T11R4 depends on nothing internal; `frame` flags start `true` and a verdict flips one by a C-009 integration commit; the at-cap fixtures move to T11R2.3 |
| Fix: C-3553 and C-3554 (replaced) missing from § Coverage; T11R4's owner cell named the wrong steps | Added to T11R10 and T11R11 and their steps; owner cell "T11R4.1 to T11R4.3" |
| Fix: T11R9.1 asserted block HTML that lands in T11R10, a parallel row | The HTML half is T11R10.5 `ghsa_and_hostile_corpus_render`; T11R9.1 keeps preflight and reader |
| Fix: T11R3 ran the script before its tests; the scripts had no tests | Pin test first (T11R3.1); `frame-vendor.test.mjs`, `frame-osv.test.mjs` and fixtures added |
| Fix: "an advisory blocks the release" had no mechanism | Runs on every push to the branch and `main`; the T8 run's release dry run checks the latest run is green; a required status check is an owner act in the report |
| Fix: P-2's pass rule had cases without a fall-back | The boot's own length and edge checks, and removal of any error SVG |
| Fix: `model_api_present` would run in `web:check` without the oracle installed | Skips without `oracle/node_modules` unless `HEX_T11_ORACLE_REQUIRED=1`, which `diagram-ci.yml` sets while running `npm run test:unit` |
| Fix: stub files missing from T11R4's steps | A "Stubs" line in T11R4.2 and T11R4.3 names each, listed under its owner's row (the T10P1 pattern) |
| Fix: T11R19 waited on T10P13 and T11R18 on T10P10 without a file collision | T11R19 waits on T10P12 only; T10P13 gates T11R22's node-comment case; T11R18 has no T10 wait |
| Fix: T11R13.1 omitted the file holding the test override | `http/handlers.rs` added |
| Fix: five steps too large for one sitting | T11R12 split (build, test boots), T11R15.5 into theme, zoom, loader, T11R16.4 into hostile, corpus, memory, T11R20.1 into the entry file and three reference groups, T11R8.3 into three file groups |
| Notes: T11R4 waits for T10P2 by default; the template and this plan's backfill rows; structure-only assertions over console fixtures; fuzz before the oracle differential; `caps_and_ir_check_outline`; row Covers aligned; the bench on the three engine projects with a re-enable rule; deferral as `failed`, not `merged`; the `console:e2e` task file | Applied |

### First plan review, 2026-12-05 (history)

One `reviewer` (focus spec, phase post-stub, class standard) checked the
decomposition on 2026-12-05. Verdict: **Request changes** (1 Block, 19
Fix, 11 Note); every Block and Fix is applied, and the verdict after
fixes is Approve. Checked clean: every C-35nn, S-35nn and amended id in
a Scope cell and a Covers line (115 of 117; C-3580 and S-3554 are this
review), Expected Files disjoint, waves at most 3, the critical path,
and the spot-checked code paths.

| Finding | Change |
|---|---|
| Block: T11P6 owned `.agents/plans/` and `.agents/adrs/` as directories, which other tracks edit and C-006 cannot check | 37 named files; a file another track may edit is `deferred` to an integration commit (§ Key Decisions, C-008, integration checklist) |
| S-3505, S-3506, S-3514 lacked lint and render halves; S-3540's names broke the split rule | The split rule restated (primary owner keeps the record's name); `_lint` tests in T11P6.1, `_render` tests in T11P7.5, `lint_diagram_no_alt_render` in T11P7.4 |
| C-3505's ten pills had no test | `failure_pills_per_case` in T11P7.5 (S-3510, S-3511 block half) |
| S-3537 had no named test | `node_comment_keys` (T11P12.1) and `diagram-node-comment` (T11P15.2) |
| T11P9.2 omitted C-3099a; T11P2.3 omitted its contract file | Added |
| T11P6 re-copies console fixtures while T11P7 rewrites the tests that read them | T11P7.6's rewritten assertions check structure only; exact markup only over `fixtures/t11/render/` |
| No owner for the shell's "page has a diagram" signal | `Rendered.has_diagram` added by T11P2.3, set by T11P7.4, read by T11P9.1 |
| T11P2.4 hedged on the `diagram` row's `targets` | The row change is a certain integration commit at T11P12's merge, checked by T10's `every_directive_declares_targets` |
| T11P13 missed T8P1's gates and lockstep | `call_sites`, `pin_sites`, `text_mode_calls` in T11P13's gate; the flipped call form; the lockstep version |
| T8's dry run waited on T11P13, against C-3580 | T8 does not wait; the T8 run records whether T11P13 merged (§ Order, program table) |
| R2 let a target be "CI-only" without a rule | CI-only only for an Apple or Windows target whose base build fails the same way |
| R13 measured wall clock under load | Inside R12's quiet window, else the child's CPU time |
| The R1 tune was not carried | In C-001's verdict table and T11P2.1 |
| Label fit covered the gallery only, with no failure action | Over the whole corpus (`target/t11/corpus.html`); mapping re-measure, then 36 columns, then `blocked` |
| `corpus_fidelity` and the visual review had no miss action | Emitter fix, at most two rounds; an engine cause reopens the ladder at step 2 |
| T11P11.1, T11P7.3, T11P7.1 and T11P4.1 too large for one agent | T11P11 split into engine route and option E with their own gates; T11P7 into nine steps; T11P4 into four |
| Notes taken: R7 reviewer checklist, R6 evidence, the assets restore in the web gate, the fence count (50 in 39 files), `rustix` only in `crates/hex/Cargo.toml`, the T9 overlap (taskfile only), T10 instruction 1 (now a guard) | Applied |
| Note left: T11P13.6 is not reproducible as a gate | Already optional with its fallback; unchanged |

## Execution Log

- 2026-12-05 — Plan written by an unattended `/hex-plan` run at tier
  high from accepted `adr_0035`; no research, no architect.
- 2026-12-05 — Plan review: Request changes, all Block and Fix findings
  applied (§ Plan review). Differences from `adr_0035` recorded here:
  S-3541 runs over the frozen `done` rows of `backfill-files.txt`, not
  every tracked `.md` (C-008); S-3550's test is `size_allowance_t11`
  beside `task rust:size`; node keys extend C-3434's check (C-007).
- 2026-12-05 — `/hex-execute` plan check (unattended, wave 1 only).
  Question: do the named tests fail when `adr_0035` C-3531 to C-3568 is
  broken? Evidence: one `standard` read-only pass over the record and
  this plan; 25 ids defined (C-3533 to C-3539, C-3547 to C-3549, C-3557
  to C-3559 do not exist): 4 yes, 19 partly, 2 no (C-3564, C-3565).
  Decision: every partly and no gets a named test in its owning step, no
  new pipeline, no contract narrowed: C-3532, C-3540, C-3542, C-3543
  (T11P7.4, .5, .7), C-3541 (T11P8.1), C-3544 (T11P8.3), C-3545
  (T11P12.1, T11P15.2), C-3550 (T11P3.1), C-3542 tokenizer (T11P5.1),
  C-3551 (T11P6.1), C-3552 (T11P6.3 `backfill_whole_tree` and
  `fixture_copies_match_originals`, integration re-run), C-3555, C-3556
  (T11P9.2, .1), C-3560 to C-3568 (T11P13.1, .2, .3, .5;
  `skill_text_t11.rs` added to the Files of T11P13.2 and .3, already in
  the pipeline's Expected Files).
- 2026-12-06 — T11P1 bookkeeping. Question: steps T11P1.2 to .5 list
  "Files: none merged", which the spine's commit refuses, and a spike in
  the pipeline worktree would be lost or merged. Decision: spike code
  lives in throwaway worktrees (`t11p1-spike`, `t11p1-merman`, base
  builds in `t11p1-base`, branches `spike/*`, never merged, removed with
  the pipeline); each step commits its rows into the note draft, the one
  merged file it may touch. R2's cross builds and R7's screenshot
  package run as side workers beside the steps, results folded into the
  note. Quiet window (R12, R13): load 22 to 83 all run; the 6-hour watch
  runs in the background, decisions use CPU time as planned.
- 2026-12-06 — T11P1 ladder step 2 entered at R7. Evidence: the
  20-diagram review found 2 mismatches, both parser drops in
  `mermaid-rs-renderer` 0.3.1: `A -->|yes| B[Re verify] --> C` parses
  to a node `B[Re` and loses the chained edge (repository fence
  `adr_0009` line 351, reproduced on a 2-line source), and an ER
  relation in cardinality words becomes a junk entity. Mermaid 12.4.1
  accepts both, so neither is a backfill item (R8). R1 (delta 3,414,936
  B) and R3 (0 errors) passed. Decision: the plan's R7 fail action,
  ladder step 2, `merman` 0.11.0 (0.12.0 is under the 3-day floor); the
  first engine's cross builds were stopped; upstream issues for both
  parser gaps are listed in the note.
- 2026-12-06 — T11P1 double fail, ladder step 3. Evidence
  (`.agents/research/hex-console-diagram-engine-spike-2026-12.md`):
  `merman` 0.11.0 with `default-features = false` and only the five
  release 1 diagram features plus `svg` (layout exists only in the
  non-optional `merman-render`) gives a delta of 15,867,912 B; after the
  one `opt-level = "s"` tune 12,797,688 B, limit 4,766,254 B (R1 FAIL);
  `cargo deny` licences fail on MPL-2.0 `cssparser`, `cssparser-macros`
  and `dtoa-short`, outside R3's permissive list and a non-optional
  dependency of `merman-core` and `merman-render` (R3 FAIL). Its parse is
  correct where the first engine's is not (162 of 167, 5 explicit
  `unsupported`). Rows not reached on `merman` are recorded as not
  measured. First engine besides R7: flowchart CPU p95 596.3 ms, cap
  synthetics 2.5 to 4.6 s (route E, not a ladder trigger); R13 child CPU
  p95 3.58 ms. Not measured anywhere: R2 cross builds (all 8 targets),
  R4 musl, macOS and Windows anything. Decision, as § Spike gate
  prescribes: note verdict `FAIL`; T11P2 to T11P15 blocked. The table
  grammar has no `blocked` Status (plan lint accepts pending, active,
  merged, failed), so T11P2's cell reads `failed` and `hex next` strands
  T11P3 to T11P15 (state `stranded`, nothing ready); a re-plan resets the
  table. The
  goal loop runs `/hex-architect` for the dated `adr_0035` amendment that
  C-3524 requires, and T11 is re-planned from it; `hex-diagram` ships in
  the release after T8's. T11P1 merged at `a2a84f5` (note, `INDEX.md`
  row, 197 corpus fixtures; no code, no `Cargo.lock` change); its review:
  Request changes (1 Block: R9 reported unmeasured though step 1 ran
  it; 6 Fix), all applied in one pass (`c9c8413`), `kb lint` clean.
  Spike worktrees and branches removed.
- 2026-12-06 — Re-plan by an unattended `/hex-plan` run at tier high
  from `adr_0035` § Amendment 2026-12-06 (and the same-dated amendments
  of `adr_0030` and `adr_0034`); no research, no architect. The rows
  T11P3 to T11P15 and their step sections are removed (their text is in
  git history at `bd26fb6`); T11P1 (merged) and T11P2 (failed, never
  re-run) stay as history rows; the new rows are T11R1 to T11R22.
  T11P2's planned Expected Files, moved here so they cannot collide with
  the new rows: `Cargo.toml`, `Cargo.lock`, `deny.toml`,
  `crates/hex/Cargo.toml`, `crates/hex/size.toml`,
  `crates/hex/src/cli.rs`, `crates/hex/src/mcp/call.rs`,
  `crates/hex/src/console/mod.rs`, `crates/hex/src/console/server.rs`,
  `crates/hex/src/console/views/topic.rs`,
  `crates/hex/src/console/render/mod.rs`,
  `crates/hex/src/console/render/walk.rs`,
  `crates/hex/src/console/render/code.rs`,
  `crates/hex/src/console/render/rules/mod.rs`,
  `crates/hex/src/console/render/langs/mod.rs`,
  `crates/hex/src/console/diagram/{mod,types,model}.rs`,
  `crates/hex-ui/components.toml`, `crates/hex-ui/tests/manifest.rs`,
  `crates/hex/tests/console_t11_contracts.rs`,
  `crates/hex/tests/fixtures/t11/common/`. Nothing of it merged.
  Decisions the brief left to this run, each with question, evidence
  and decision:
  - Which pipelines can start before T10? Evidence: T10's table
    (`plan_hex_web_console_t10_component_set_ii.md`, all rows pending)
    owns `render/{walk,mod}.rs`, `rules/mod.rs`, `console/mod.rs`,
    `components.toml` and `tests/manifest.rs` in T10P1 and
    `render/{code,highlight}.rs`, `render/langs/` and `size.toml` in
    T10P2, and its § Order against T11 puts the registry and manifest
    rows after T10P1. Decision: T11R1 and T11R2 now, T11R3 after T11R2,
    T11R7 after T10P2; the server slice from T11R4 after T10P1.
  - Does any T11 row need the root `Cargo.toml`, `Cargo.lock` or
    `crates/hex/Cargo.toml`? Evidence: `rust-embed` with compression is
    already a `crates/hex-ui` dependency; the reader needs no crate; the
    root workspace is `members = ["crates/*"]`, so `crates/hex/fuzz`
    with its own `[workspace]` stays outside. Decision: no; the T8P1
    rule is restated for integration commits on those files.
  - Where does the `/d/<h>/` route go? Evidence: the amendment's
    pipeline P7 holds the block and the route; its § Options weighed
    lets the owner stop after the server slice. Decision: the route is
    T11R13, in the frame slice, so the server slice serves no frame
    surface.
  - How do browser specs get their records without the T10P11 harness
    change? Evidence: `harness.ts` hardcodes its fixture directory but
    exposes `editRecord` and `commit`. Decision: C-012.
  - How do the record's "test `boot.js`" scenarios run against a real
    route without breaking C-3583's exact paths? Decision: test boots
    built by T11R12, served under `test-seams` from
    `HEX_TEST_FRAME_SET` (§ Key Decisions).
  - Does preflight still rewrite `<br>`? Evidence: C-3586 defines the
    posted text as normalised with lifted lines blanked; the rewrite
    served the withdrawn engine. Decision: no; the reader splits labels.
  - How does the theme reach frames without a `hex-shell.ts` edit (a
    T10P1 file)? Evidence: `hex-shell.ts:129-130` sets `data-theme` on
    the root. Decision: `hex-diagram` observes that attribute.
  - Is the `khroma` licence admissible? Evidence: its package has no
    licence field (frame spike note). Decision: T11R3.2 reads its
    licence file first; a block stops the frame slice only (C-009).
  - Where does the server slice's page stylesheet split live, given
    that `shell.rs` is T10P12's and T10P10 measures `hex.css`? Evidence:
    the review's first Block; C-3556 requires the link in the head.
    Decision: T11R14 in the server slice, after T10P12; the server-slice
    gate waits for it.
  - How does the track close when the frame slice stops? Evidence: plan
    lint accepts only pending, active, merged and failed. Decision:
    § Key Decisions, "Dropping a row".
- 2026-12-06 — Re-plan review: Request changes (3 Block, 12 Fix, 8
  Note), all applied (§ Plan review); `plan lint` 0 errors and 0
  warnings; `hex next` offers T11R2.1, T11R4.1 and T11R7.1, of which
  only T11R2 may start now (the other two hold the external start check
  of § Implementation Steps). State stays `executing`; the next step is
  `/hex-execute`.
- 2026-12-06 — `/hex-execute` run 1 of the re-plan (unattended; scope
  T11R2, then T11R1 and T11R3). Bookkeeping first: the program table's
  T8 row names T11R4 and T11R20 where it named T11P2 and T11P13, the T9
  row drops "or its T11P1 double fail logged" (`ab76fd0`, line-neutral);
  the `hex.md` T11 pointer follows the re-plan (`49c2a84`). C-006 check
  before each wave: running pipelines were T7 `d4`, `l1`, `m4` (files in
  `crates/hex-gate/`, `crates/hex/src/gate/`, `crates/hex/tests/gate_*`);
  no T11R1, T11R2 or T11R3 file is in a running row; T10 all pending.
  Decisions, each with question, evidence and decision:
  - Which versions are fetched? Evidence: registry publish times
    `mermaid` 12.4.1 2026-12-01T15:51Z, `@mermaid-js/tiny` 12.4.1
    2026-12-01T15:45Z, `jsdom` 31.0.1 2026-11-13 (`jsdom` is not named
    by the record). Decision: those three exact pins; every transitive
    version bounded by `npm install --before=2026-12-03T00:00:00Z
    --ignore-scripts --no-audit --no-fund`, so no fetched package is
    younger than 3 days; `npm ci` reproduces the lockfile.
  - Which load rule binds the timing probes, the plan's (load below 4
    for 2 minutes, 5 cold runs) or the run brief's (below 8, three
    repeats)? Decision: the brief's, as the later instruction: a figure
    counts for pass or fail only at a 1-minute load below 8, each
    measurement is three repeats of 5 cold runs, the load is reported
    beside each figure, and a figure above 8 is marked loaded.
  - P-5 ran before T11R2 merged (it needs only the `tiny` file), in the
    throwaway worktree `spike/t11r1-bin` (removed). Result: base
    16,910,976 B, with the `Frame` embed 17,945,168 B, delta 1,034,192 B,
    ⌈delta × 1.1⌉ = 1,137,612 B > 1,048,576 B: **FAIL**. The embed is
    real (`Frame` sums 3,100,404 B at run time). The 16 KiB placeholders
    were random base64 (pessimistic, about 24.6 KB compressed together);
    without them the delta is still about 1,009,600 B, × 1.1 about
    1,110,560 B, so the verdict does not depend on them. `rust-embed`'s
    compression stores `mermaid.js` in about 1.0 MB where zlib -9 gives
    834,060 B. Fall-back, as § Probes P-5 says: T11R13.4 does not raise
    `max_bytes`, T11R13 stops `blocked` before its embed merges, the
    frame slice ends there and the server slice stands as option E; a
    records request asks for a larger allowance (C-3416 as amended).
    Rows are not marked `failed` now: the plan places the stop at
    T11R13, and the owner may answer the records request first.
  - P-1 and P-2 (pinned image, Chromium 159, Firefox 159, WebKit 27.2,
    and node with `jsdom`; `tiny` SHA-256 `b600fd4c…bd3ea27f`). P-1
    **FAIL**: under the C-3585 boot, cases (a), (b), (c) and (e) parse
    with an empty `config`, because `theme` is in `secure`; (d) throws;
    (f) is empty; under a plain boot all pass. Fall-back applied: the
    frame refuses on its own scan before `parse` (kind `refused` for
    `%%{` anywhere or a first non-blank line `---`), the `config` check
    stays; S-3559 and C-3594's directive item assert the scan; records
    catch-up request. P-2 **PASS** for the list: 0 of 48 listed keys
    move in any engine (a no-lock control moves 40 of 48;
    a directive leaves `dompurifyConfig` unset). Nine keys outside the list move by
    directive (`arrowMarkerAbsolute`, `darkMode`, `deterministicIds`,
    `fontSize`, `forceLegacyMathML`, `handDrawnSeed`, `legacyMathML`,
    `logLevel`, `markdownAutoWrap`); directives never reach Mermaid
    (preflight and the boot scan refuse them). Decision: the boot's
    `secure` list adds those nine as defence in depth, and T11R12's boot
    test asserts all 57. `maxEdges: 200` refuses 201 edges; `maxTextSize`
    does **not** refuse (Mermaid draws a substitute "Maximum text size"
    diagram, counts characters not bytes, ignores comments): fall-back
    applied, the boot checks the posted source is at most 16,384 bytes
    and posts `error` kind `render`. `suppressErrorRendering` leaves 0
    elements outside the container (control: 15 to 16). Type detector:
    `mermaid.detectType` exists (throws before `initialize`, so the boot
    calls it after). Type set of the five C-3502 keys: `flowchart-v2`,
    `sequence`, `stateDiagram`, `classDiagram`, `er`. `mermaid.getConfig`
    does not exist at 12.4.1; the boot reads
    `mermaid.mermaidAPI.getConfig()`.
  - Side finding of P-2 (a records request, no fall-back in this plan):
    C-3583's `integrity` on the two `script` elements of `frame.html`
    blocks both scripts in all three engines, because the opaque-origin
    frame fetches them in `no-cors` mode and SRI needs a CORS response;
    C-3583 also forbids `Access-Control-Allow-*`. The record must choose
    `crossorigin` plus `Access-Control-Allow-Origin: *` on the two
    assets (not measured) or drop `integrity` (`<h>` and the narrowed
    `script-src` still pin the bytes). T11R12's `frame_documents_sri`
    and T11R13 wait for that answer.
  - T11R2 merged at `449c7b9` (gate: 17 of 17 oracle tests, `npm ci`
    reproduces the lockfile, `npm run check` green, `budget.rs`
    unchanged and green, `kb lint` clean). At-cap fixtures: flowchart,
    state, class, ER at 100 nodes × 200 edges (class and ER also at 50
    members), sequence at 20 participants × 150 messages.
  - T11R3, licences. Evidence: the production tree of `mermaid` has 116
    packages; `khroma` 2.1.0 has no licence field and its installed
    licence file is MIT; `robust-predicates` 3.0.3 (Unlicense) has none
    of its 8 exports, its declared names or strings in the bundle, nor
    has `delaunator` or `d3-delaunay`; no `elkjs` string. Decision, the
    plan's ruling: `robust-predicates` is `not inlined`, the pin
    passes, `deny.toml` unchanged. Inlined: 50 of 116 (MIT 21, ISC 19,
    BSD-3-Clause 5, Apache-2.0 4, `dompurify` under its Apache-2.0
    option).
  - T11R3, the bundle's DOMPurify is not the tree's. Evidence: the
    bundle's banner names DOMPurify 3.4.17, the resolved tree 3.5.1; OSV
    has GHSA-hrxw-jjj6-2g2j and GHSA-qm7q-q8h9-jg8q for 3.4.17, both
    `SAFE_FOR_TEMPLATES` bypasses that need that option and a template
    engine compiling the sanitised DOM. Mermaid 12.4.1 never sets the
    option (its sanitize calls pass none, `ADD_TAGS`/`ADD_ATTR`, or
    `config.dompurifyConfig`), the boot sets no `dompurifyConfig` and P-2
    shows a directive leaves it unset, directives are refused, and the frame runs no
    template engine. Decision (security finding, triaged here): the
    record carries `bundled_version = "3.4.17"`, OSV queries both
    versions, and both advisories are waived in `VENDOR.toml` with that
    reason (waivers match id and package). Re-check at the next Mermaid
    update (C-010).
  - T11R3 pipeline review (mark review): Request changes, 1 Block, 5
    Fix, 6 Note. Block: the inlined detection missed `d3-color`,
    `d3-ease`, `d3-path`; fixed by declared-name evidence (flipped
    `d3-color`, `d3-ease`, `d3-zoom`) and a kept `[[manual_evidence]]`
    table (needle checked against the bundle) for `d3-path` 3.1.1, whose
    method names are ambiguous with the canvas API. Fixes: the pin test
    now compares the record with the production tree computed from
    `oracle/package-lock.json` (incl. optional dependencies), requires a
    `mermaid` entry, a `LICENSES.md` section per inlined entry, and an
    `option` that is a side of `licence`; the workflow's pull-request
    paths cover the scripts, fixtures, pin test, `deny.toml` and itself.
    Two fix rounds. Open note: `adr_0035` C-3582 says the list never
    comes "from string fingerprints in the bundle", while this plan
    decides membership by bundle evidence over the tree's candidates;
    a records catch-up request. `VENDOR.toml`'s top-level key is `name`
    (TOML cannot hold a scalar `package` beside `[[package]]`).
    Merged at `1e1ff99`; live `frame-osv.mjs`: exit 0, 52 queries, 0
    unwaived, 2 waived; `actionlint` clean; pin test 14 of 14.
    `cargo fmt --check -p hex` fails at the base on
    `console/activity/witness.rs` and `tests/console_witness.rs`, files
    of another run, not T11's.
- 2026-12-06 — Same run, P-3, P-4, T11R1 and the stop. Load ruling of
  the meta-orchestrator, replacing the brief's "below 8" wait: wait at
  most 15 minutes for a 1-minute load below 8, then measure at the
  lowest load seen (at most 20), three repeats, load beside each number;
  a pass under load counts, a fail under load is inconclusive, memory
  counts as measured. Results
  (`.agents/research/hex-console-diagram-frame-probes-2026-12.md`):
  - P-3 stall: `sequence` PASS (267, 300, 380 ms in Chromium, Firefox,
    WebKit). `flowchart`, `state`, `class`, `er` **FAIL** in all three
    engines with figures taken at loads 2.0 to 7.9 (above 1,000 ms at
    every load, e.g. Chromium flowchart 1,550 ms at load 2.0), so the
    failure is not a load artefact. Decision: the plan's fall-back,
    `frame = false` for those four families in `TABLE`, applied by a
    C-009 integration commit once T11R4 has merged and before T11R12;
    T11R17 re-measures on an idle CI runner and a C-009 commit flips a
    family back when it passes; lowering their caps is a records
    request.
  - P-3 memory: cap 6 FAIL in every engine (scroll-back ratio up to
    1.35, 1.85, 2.51); cap 3 PASS in Chromium (1.01), FAIL in Firefox
    (1.89 to 3.55) and WebKit (2.79 to 3.06). Decision: live cap 3
    stands (within C-3587's "at most 6"), applied with the C-009 commit
    above; the Firefox 159 and WebKit 27.2 retention of removed frames'
    memory is named as a records request. Ceilings (max × 1.25, cap 3):
    Chromium 590 MB, Firefox 2,449 MB, WebKit 2,155 MB; the Firefox and
    WebKit ceilings lie above their all-32-live figures, so T11R16's
    live-count assertion, not the ceiling, catches an all-live
    regression there (records request on the ceiling rule).
  - P-4: **DROP** (cross-name at-cap gap 1.7 to 2.6 s, no process
    isolation in any headless engine, 0 CSP violations, `"null"` origin
    messages pass); the residual-risk item is closed. Release 1 keeps
    C-3584's same-name frame.
  - Frame slice standing after this run: P-5 stops it at T11R13 unless
    the allowance is raised; C-3583's SRI cannot load as written; only
    `sequence` would draw. No row is marked `failed` now: the stop
    points are T11R13 (P-5) and T11R12 (SRI) as the plan places them,
    and the owner's answers to the records requests may change them.
  - T11R1 pipeline review (mark review): Request changes, 10 Fix and 6
    Note (loads missing beside scroll-back figures, an overstated
    load-independence and leak inference, no P-2 overall verdict, the
    nine added `secure` keys unswept, ceilings that do not discriminate,
    a non-reproducible method line); all applied in one round
    (`e61a12f`). P-2 overall: FAIL on the cap row (`maxTextSize`),
    fall-back taken; PASS on the locked-key row. The plan log's claim
    that P-2 showed `dompurifyConfig` locked was wrong (a directive
    leaves it unset even without the lock); corrected here and in the
    `VENDOR.toml` waiver reasons (`4cd95cc`).
  - Merged: T11R2 `449c7b9`, T11R3 `1e1ff99`, T11R1 `d855134`; `kb
    lint` clean. The run stops here as its brief says: T11R4 waits for
    T10P1 and T10P2, T11R7 and T11R13 for T10P2, T11R14 and T11R19 for
    T10P12, T11R20 for T10P9, T11R21 for T10P10, T11R22 for T10P13.
- 2026-12-06 — Plan amended by an unattended `/hex-plan` run at tier
  medium to `adr_0035` § Amendment 2026-12-06 (2) (C-3574 to C-3579,
  C-3506 to C-3509, S-3575 to S-3591), from its § Plan instruction, the
  cost note `.agents/research/hex-console-diagram-frame-cost-2026-12.md`
  and the probe note; no research, no architect. State stays
  `executing`. Rows rewritten: T11R4 (draw budgets in `TABLE`, no
  `frame` flag, no live cap), T11R6 (member rows, `weight`, rows in the
  differential), T11R10 (`data-draw`, toolbar `hidden`, C-3508), T11R12
  (long-lived engine boot, computed locked list, note variables,
  `themeCSS`, two serialisations, colour and fidelity tests, `.zst`
  copies, the vendor record's key list, absence evidence, sanitiser scan
  and waiver wording), T11R13 (zstd embed, encodings, no `integrity`,
  allowance within 735,311 B), T11R15 (one engine, queue and idle gate,
  images, theme by `src`, Full view, keys, pills through `hex-status`,
  replacements), T11R16 (version 2 forgeries, hostile image strings,
  growth gate), T11R17 (300 ms, 4 s, re-set ceilings, reports, manual
  forced-colours item), T11R18 (both served encodings); T11R11's text
  notes the changed C-3581 and C-3598. No row is new or gone, no
  Depends on cell and no T10 wait changed; the server slice keeps its
  order, and of it only T11R4, T11R6 and T11R10 change. The P-3 and P-5
  fall-backs logged above (four families off, live cap 3, the stop at
  T11R13) and P-2's SRI finding are superseded and never applied; no
  C-009 commit is owed. Coverage: 101 contract ids and 75 record
  scenarios, each with one owner (§ Coverage). Decisions the record does
  not state, each with question, evidence and decision:
  - Where do S-3586, S-3581 and S-3588 run, given T11R12 merges before
    T11R13's route? Evidence: they need three engines and the frame's
    CSP; the route is T11R13's. Decision: two specs in T11R12 serve the
    documents through Playwright's `page.route` with the frame headers
    (§ Key Decisions).
  - How does T11R12 edit T11R3's files when plan lint refuses one path
    in two rows, merged ones included? Decision: the four paths move to
    T11R12's Expected Files; T11R3's cell narrows `frame/vendor/` to
    `LICENSES.md` and says so; S-3558 as amended is owned by T11R12.7.
  - How does T11R15 gain `css/hex-diagram.css` (T11R14's)? Same lint
    rule. Decision: a C-002 integration commit at T11R15's merge, its
    budget re-checked in T11R15's gate and by T11R21.
  - How are the `.zst` files built and checked? Evidence: Node ≥ 24.23
    has `zlib.zstdCompressSync`; compressed bytes may differ between
    zstd versions. Decision: `build-frame.mjs` at level 19; drift and
    Rust tests compare decoded bytes.
  - How are they embedded without `rust-embed`'s compression, which is
    on crate-wide? Decision: three `include_bytes!` in
    `crates/hex-ui/src/frame.rs`; `frame_hash()` decodes once and hashes
    the plain bytes (C-3582).
  - `reply.rs`'s `accepts()` ignores `*`, C-3578 counts it. Decision:
    the `*` rule for the `/d/` route only; `/d/` replies bypass
    `encode()` and set `Vary` themselves.
  - Is `data-cost` still written? Evidence: C-3592 lists `data-nodes`
    and `data-edges`; its only reader was the withdrawn "over half the
    cap" rule. Decision: no.
  - Who writes the budget fixtures the Rust test and the bench share?
    Decision: T11R10 (`fixtures/t11/render/budget/`); T11R17 adds a
    ladder for its fall-back in `fixtures/t11/bench/`.
  - How does the memory test get "one worker" without editing
    `playwright.console.config.ts` (C-012)? Decision: its own browser
    through `launchServer()`, proportional set size over that process
    tree only.
  - How do the wall-clock gates run without retries? Evidence: the
    console config has no timing project and no `retries`. Decision:
    the bench spec runs only under `HEX_T11_BENCH=1` with `--workers=1
    --retries=0` in its dispatch workflow; no new Rust wall-clock bound.
  - The `hex.js` diagram share: C-3571 as amended calls 2 KB an estimate
    and lists additions, with no new number. Decision: the 2,048 B gate
    stays; above it T11R15 stops `blocked` and the records are asked.
  - A headed forced-colours pass (C-3579 item 8) "may drop the
    auto-open" for one engine, while C-3506 item 5 forbids sniffing the
    engine. Decision: a pass is logged as a records request; the
    auto-open stays everywhere.
  - Fidelity tolerance (S-3588 leaves it to the test). Decision: a
    channel difference over 64 counts a pixel, at most 1% after the best
    ±1 px alignment; a reviewer-confirmed sub-pixel pair may raise one
    engine to 3%, logged.
  - `elkjs`'s absence needle: C-3509 asks T11R12 to confirm the package
    holds `org.eclipse.elk`. Decision: if it does not, another needle
    the package holds, else the pin blocks and the frame slice stops by
    "Dropping a row".
  - The stale citation `crates/hex/tests/fixtures/diagrams/MANIFEST.toml:198`
    names this plan's line 511, which no longer holds the fence; it is a
    fixture's provenance, not this run's file, and is left as it is.
- 2026-12-06 — Meta ruling of 2026-12-06 (the meta-orchestrator of the
  unattended goal loop), applied by `/hex-execute` run 2 of the
  amendment. Question: may T11R12 start before T11R11? Ruling: yes; its
  Depends on cell drops T11R11 and reads T11R1, T11R3. Reasons: (1) the
  dependency kept the frame slice behind a checkpoint at which the owner
  could stop it, and an unattended run has no such checkpoint between
  T11R11 and T11R12, so the order protected nothing and cost the
  critical path several hours; (2) the probes are done and amendment (2)
  fixed the frame's design; (3) T11R12 touches frame files, scripts and
  tests only, no server file, and its specs run through `page.route`;
  (4) the server slice stays a complete fall-back with frame files in
  the tree, because nothing serves them before T11R13. Kept: T11R13
  needs T10P2 and T11R12; T11R4 and T11R7 wait for T10P2. So that
  T11R15 keeps the server markup it needs, which it had through T11R12,
  its Depends on cell gains T11R11 and the graph edge moves from T11R12
  to T11R15; the Key Decisions row on the two slices says so; the Wave
  cells of T11R12 to T11R22 take the waves plan lint computes. C-006
  check at T11R12's start: no file of T10P2, T10P3 or T10P4 (branch
  diffs and worktrees) is `taskfiles/web.taskfile.yml` or
  `e2e/contrast.ts`, so T11R12 edits both in its pipeline.
- 2026-12-06 — T11R4 merge check (`/hex-execute` run 2). Question:
  T11R4.3 could not test S-3539's 201-character `desc` case, because
  `value_fault` in `render/rules/code.rs` (T10P2's file, merged; no
  running T10 pipeline owns it) checked no length on a `string`
  attribute. Decision: a C-002 fix inside T11R4, test first
  (`mermaid_fence_attrs` red at 201 characters, then green): a `string`
  attribute's `max` bounds its character count (`hl` keeps its range
  count, checked before), and `components.toml`'s header says so;
  `render/rules/code.rs` joins T11R4's Expected Files. The stubs that
  T11R4.2 creates for T11R5, T11R6, T11R8, T11R10, T11R13, T11R15 and
  T11R19 sit outside T11R4's file set by design (the T10P1 pattern) and
  merge with it; `merge-order` lists them as out of set, which this
  entry justifies. T11R4.2's stub files were committed by the
  orchestrator because the spine's `worktree commit` refuses them.
- 2026-12-06 — T11R12 merge check (`/hex-execute` run 2). Review:
  Request changes in round 1 (the confirm scan split only on LF;
  defence in depth, because the locked key list and the config refusal
  still catch a CR-split directive), fixed with its test first;
  Approve after round 1, on the condition that the theme deviation is
  logged here. Records requests (the records are not edited by this
  run): (1) the boot sets five theme variables, `actorBorder` and
  `textColor` beside the three C-3577 item 1 and C-3506 item 3 name,
  because Mermaid paints sequence actor borders and state text from
  them and the colour test reads every element; (2) C-3509 item 2
  names three robust-predicates constants, and the absence check holds
  two needles (`134217729`, `1102230246251565`), because a needle
  must occur in an ESM file of the package, and the ESM source writes
  the third as `3.3306690738754716e-16`, which splits its digits at
  the point. S-3586 and
  S-3588: T11R12 holds the `page.route` half; T11R13 holds the half
  against the real `/d/` route, and T11R16 if T11R13 cannot. Fidelity:
  the bound is 2% per engine, after an independent review judged the
  six pairs over 1% (flowchart-01 on all three engines, class-01 on
  webkit, 1.005% to 1.393%) to be sub-pixel text and stroke offsets;
  the forced-colours project skips fidelity, because its image is not
  the forced-colours view. Notes left open: the test-boot variants
  share one shape and an empty themeCSS; the "cleared first" test
  counts only; the planted-`#fff` check is not committed; the key
  record is read from the full oracle build. Follow-up: the no-ESM
  fallback of the absence check scans every file of the package; it
  should scan the `main` entry and the files it loads.
- 2026-12-06 — T11R5 merge check (`/hex-execute` run 2). Review:
  Request changes in round 1, Approve after it. Fixed, each test first
  unless it pinned existing behaviour: a leading `accTitle` or
  `accDescr` line hid a flowchart's header from the `class` refusal
  (the check now reads the header as the lift leaves it); a
  root-relative link target such as `/f/../x` passed although a browser
  resolves it elsewhere (any `.` or `..` segment in a rooted target is
  now refused); `%2f`, `%5c` and `%25` in a target are refused;
  `accTitle` and `accDescr` lift in any case, as Mermaid's lexers read
  them; record IDs left the source comments. Rulings on the review's
  open questions: bracket depth counts across lines (the conservative
  reading; a source that only nests across lines falls back to text),
  pinned by `nesting_counts_across_lines`. `link.rs` keeps its own
  path resolution, because `render::links::classify` is private to
  T10P2's module; the diagram checks are stricter than it on every
  input the review named. Follow-up: one shared resolution once
  `classify` is exposed. `crates/hex/tests/fixtures/t11/preflight/`
  was not needed (the hostile and at-cap corpus fixtures serve) and
  does not exist. `check_attribute` is wired by T11R10. Build rule
  from 2026-12-06 (meta-orchestrator, machine protection): one cargo
  command of this track at a time, the IO-pressure wait, and
  `CARGO_PROFILE_DEV_DEBUG=0` for worktrees created after it.
- 2026-12-06 — T11R13.4 blocked (`/hex-execute` run 2). The stripped
  `--profile dist` x86_64-gnu `hex` is 20,501,000 B at the base
  `781e7cd` and 21,197,496 B at T11R13's head `7002e34`: delta
  696,496 B, allowance ⌈delta × 1.1⌉ = 766,146 B, 30,835 B above the
  735,311 B the record allows (C-3578 item 3; C-3416's 1,048,576 B
  still holds). The embedded zstd files are 665,299 B (`mermaid.js`
  659,547, `boot.js` 4,347, `frame.html` 1,405); the code adds about
  31 KB. Per the step, `max_bytes` is not raised and the embed does not
  merge; a records request for the larger figure went to the
  meta-orchestrator. The licence `include` and the two new tests stay
  uncommitted in the T11R13 worktree until the ruling. S-3586 and
  S-3588's real-route half moves to T11R16, because T11R13 has no
  browser step. The page policy change edited
  `crates/hex-ui/tests/console/security.spec.ts`, `http/tests.rs` and
  `handlers.rs` (C-002; 45 of 45 browser tests pass).
- 2026-12-06 — Meta ruling on the T11R13.4 stop (binding): proceed;
  `size.toml`'s allowance is 766,146 B, set from the measurement by
  C-3416's own rule (the measured in-tree delta on x86_64 gnu plus 10%,
  at most 1,048,576 B); 735,311 B was the figure expected from the
  spike, and "above it, report and stop" was done. Measured: base
  `781e7cd` 20,501,000 B, head `7002e34` 21,197,496 B, delta 696,496 B;
  the embedded files are 665,299 B, under the expected 668,464 B; the
  spike measured the three files only, so the about 31 KB of serving
  code (the `/d/` route, the decode, the gzip transcode cache, the hash,
  the CSP) was never in the estimate. No code cut: dropping the gzip
  transcode would break C-3578 item 2 and S-3582 (WebKit). T11R13's
  gate reads "binary delta at most 766,146 B"; later growth past it
  stops and reports again. Records request: C-3578 item 3 and the
  Measurements row take the measured delta 696,496 B and allowance
  766,146 B, noting that the spike figure excluded serving code.
- 2026-12-06 — T11R13 merge check (`/hex-execute` run 2). Review:
  Request changes in round 1, Approve after it. Fixed, test first where
  behaviour changed: a page shipped with no CSP when an `--allowed-host`
  value was not a valid header value (now a 500, and a host outside the
  host[:port] charset is refused in both policies); the first
  `frame_hash()` decoded about 2.9 MB on an async worker (now warmed at
  router build on a blocking thread); every gzip or plain `/d/` reply
  decoded all three files (now only the requested one, and a gzip cache
  hit decodes nothing); a route-level test of the `test-seams`
  override (an ignored child test that the outer test re-runs with
  `HEX_TEST_FRAME_SET`, because the harness passes no environment); the
  `/d/` 404 table gained case, length, encoded and dot-segment paths.
  Out of set and justified (C-002): `crates/hex-ui/tests/console/security.spec.ts`
  asserts the exact page policy, which now carries `frame-src`; it also
  fetches `/d/<h>/frame.html` so the hash is the served one (161 of 161
  browser tests pass). Deferred: the `<meta name="hex-frame">` page test
  goes to T11R14.2, which writes the meta; diagrams do not render over
  the relay, whose page policy names the loopback hosts (a later row or
  a would-be issue); a startup error for an `--allowed-host` outside the
  CSP host grammar (today every HTML reply is an empty 500, with no log)
  lives in `mcp/mod.rs`, outside T11R13, and is a would-be issue.
- 2026-12-06 — Meta rule change (binding from the next step on): cut
  repeated verification; the record's gates (300 ms, 4 s, one iframe,
  memory, 766,146 B) and the end-of-row and end-of-track bar stay. Per
  step: only the step's own test target plus `cargo check` (no full
  suite, no clippy, browser specs in Chromium only). Per row, once at
  its end on the branch rebased onto the trunk: `cargo fmt --check`,
  clippy `-D warnings`, the full nextest of the crates it touched and
  its browser specs in all three engines; that run is the merge
  evidence (after a conflict, re-run only the touched crate). `task
  rust:verify` on the integrated tree at most once per wave or two
  hours, and once before the track review. New worktrees build into
  the shared `CARGO_TARGET_DIR=.agents/worktrees/_target-t11` (clean
  workspace packages past 30 GB, never the whole directory); size
  measurements keep their own clean directories; running worktrees keep
  their `target/` until merge. Unchanged: tests seen failing first,
  timing tests alone with no retries, per-row review, the build budget
  and the container rules.
- 2026-12-06 — Meta ruling on the T11R6 gate reviews (binding): the
  `__` gate is a check on the source bytes, entity forms included; the
  state comment rule is fixed; the round-2 unread-line rule stays;
  round 3 is the last fix round, followed by a check that the fixes do
  what the ruling says, with no fourth review. T11R9.3 carries every
  case of the three reviews, and a difference its differential finds
  gets a corpus entry and a fix in T11R9. Follow-up for the row that
  owns the diagram skill text (T11R4's): one sentence on `__`; not
  edited here.
- 2026-12-06 — T11R6 merge check (`/hex-execute` run 2). Review: three
  rounds of gate bypasses (six, five, four), all fixed test first; the
  ruling above closed the loop. Round 3's fix refuses a source holding
  `__` after decoding `#95;` (leading zeros), `#lowbar;`, `#UnderBar;`,
  `#x5f;` and their `&` forms; the per-id `__` check stays, because the
  state reader builds `__start` for a composite named `_`. The ruling
  check (oracle only) found the fix matches the ruling and that no test
  reached the state reader's entity guard; `state_entity_code_starts_no_comment`
  now does, seen red with the guard off. No corpus fixture outside
  `hostile/` is refused. Differential: 172 fixtures, known differences
  only class-13 and class-14 (lollipop interface ids). Out of set and
  justified: `diagram/model.rs` (the `Critical`, `Option` and `Break`
  frame kinds the sequence reader needs), `crates/hex-ui/oracle/model.mjs`
  (named by the step), `diagram/preflight.rs` (the ruling's source
  gate, T11R5's file). Row-end run on the branch with the feature head
  `aa95544` merged: fmt and clippy `-D warnings` clean; nextest `-p hex
  -p hex-ui`, 2716 run, 2715 pass; the one failure,
  `the_built_server_registers_with_the_real_daemon_and_unregisters_on_exit`
  ("timed out waiting for the session in the daemon's status"), fails
  the same way on `aa95544` alone, outside this row's diagram-only diff
  (a would-be issue for the gate track); oracle node tests 17 of 17.
  Timing: `timing_preflight_at_caps` (67 ms against 50 ms) and
  `reader_differential` (node over 60 s) failed at load about 208 and
  are logged as load failures; alone at load about 55 both pass (47 ms,
  10.2 s); no bound widened. Records request: C-3514 and C-3589 move
  from "ids starting `__`" to "a source containing `__`, also in entity
  form". Residual risk: the reader approximates Mermaid; harm is bounded
  by C-3513's caps (16 KiB, 300 lines), the sandboxed frame and the
  image output.
- 2026-12-06 — Meta ruling on T11R8.3 to T11R8.5 (binding;
  `/hex-execute` run 3). Question: the run brief withholds ADRs, other
  records and other tracks' plans, while T11R8.3 to T11R8.5 backfill
  them. Ruling: the approved step wins. In the research note, the four
  ADRs and the plans the steps name, T11R8 edits only the info line of
  each `mermaid` fence, adding `title=` and `desc=`, line-neutral; all
  other record text stays a records request. Order: tests and
  `backfill-files.txt` first; the `.agents/` edits last in the row, one
  commit per file, on the branch freshly merged with the trunk, and the
  row merged soon after; on a plan-file conflict the trunk's side wins
  and the one-line edits are re-applied. After the edits `kb lint` and
  `plan lint` on every touched plan print 0 errors, and `git diff
  --stat` shows equal insertions and deletions per record file. `title`
  and `desc` say in plain words what the diagram shows; one that cannot
  be described from its context gets a short honest title and is listed
  for the reviewer. Also moved: mapping `Refusal.line` through
  `file_line` in `diagram/mod.rs::lint` is T11R8's (T11R8.1 needs the
  file line), not T11R10's; one owner of `diagram/mod.rs`.
- 2026-12-06 — Build rule change (`/hex-execute` run 3, approved by
  the meta-orchestrator for every track). Finding: one
  `CARGO_TARGET_DIR` shared by several worktrees of this workspace
  returns another worktree's stale artifacts, because cargo hashes
  workspace members without their path. T11R9's row-end nextest ran
  T11R8's `diagram-no-alt` code: 5 false failures
  (`diagram_labels_are_html_beside_text_free_svg`,
  `c3003_every_directive_maps_to_its_element`,
  `fence_and_container_route_to_render_block`, `mermaid_fence_attrs`,
  `data_c_keys`) and a sixth from a stale reader build; T11R8.3 saw
  its new lint inert until a rebuild. Change: each worktree builds into
  its own `_target-t11/<worktree>`, removed with the worktree at its
  merge; the build slot, `CARGO_PROFILE_DEV_DEBUG=0` and the private
  `TMPDIR=/dev/shm/t11-tmp` stay. Row-end evidence from the shared
  directory is discarded and re-run.
- 2026-12-06 — T11R9 merge check (`/hex-execute` run 3). Review:
  Request changes in round 1, Approve in round 2. Fixed, red first
  where behaviour changed: `oracle_differential` could pass with every
  oracle child failed (now: no `timeout` or `child failed` row, at
  least 270 sources and 250 accepted); `fuzz_corpus_replay` was behind
  `test-seams`, which the workspace gate omits (now on the public
  `diagram::lint`, as `fuzz_source` is); it joined the timing group
  (bound 100 ms unchanged); the fuzz job checks its lockfile with
  `--locked` first; a refused outcome row needs a reason; the oracle
  child runs in its own process group (`taskkill /T` off unix).
  Decided by the record (ADR 0035, C-3514 "3 subgraph levels"):
  `rect` and `box` are no nesting level; a frame inside them counted
  them before (`reader/sequence.rs`, red first); 98 nested `rect`s
  draw, 99 refuse by the node cap. The state reader's second entity
  guard now has a test seen red with that guard off. The 69 cases of
  the three T11R6 reviews are sources in
  `fixtures/diagrams/hostile/` (99 hostile files in all); the
  differential found no difference. Out of set and justified here
  (the row cell cannot hold them: they overlap T11P1 and T11R4):
  `fixtures/diagrams/hostile/`, `reader/sequence.rs`,
  `.config/nextest.toml`. Not run here: the 600 s local fuzz run and
  `cargo fuzz cmin` (no nightly toolchain or cargo-fuzz on this host;
  CI-only). New lock entries `arbitrary` 1.5.0 (2026-10-06) and
  `libfuzzer-sys` 0.4.13 (2026-06-04), own lockfile; it follows the
  workspace version, so a version bump needs `cargo metadata` on the
  fuzz manifest (a would-be issue). Row-end run on the branch with the
  trunk merged (`fd7d062`): fmt and clippy `-D warnings` clean; nextest
  `-p hex` 2725 run, 2724 pass; the one failure,
  `the_built_server_registers_with_the_real_daemon_and_unregisters_on_exit`,
  needs `hex-gate` built in the new per-worktree target dir, and passed
  after `cargo build -p hex-gate`; with `HEX_T11_ORACLE_REQUIRED=1`
  `console_t11_security` and `console_t11_reader` 68 of 68; fuzz crate
  `check --locked` and actionlint clean. Timing: every `timing_*`
  under 0.1 s. Deferred: the fuzz lockfile is outside `cargo deny`
  and the OSV scan (nightly-only, never shipped).
- 2026-12-06 — T11R8 merge check (`/hex-execute` run 3). Review:
  Request changes in round 1, Approve in round 2. Fixed, red first:
  a `diagram-*` error turned a `diagram` container into `hex-error`
  (C-3551: diagram findings are pills); lint and render now judge
  `%% link` against the same record path (`run_lint` normalises the
  path against the root; `hex_record_check` passes its checked path);
  a malformed info string kept its fence out of every rule; a
  participant declared later, by `create` or after `;` was a false
  `diagram-semantic`; `end` checks skip comments and quoted labels; a
  lineless refusal names no line; no soft-limit warning beside a hard
  `Size`; `diagram-parse` once per line; a `done` backfill row must
  hold a fence. Backfill: 5 fences in the four ADRs and the eval
  fixture plan (the research note and ADR 0035 already carried
  `accTitle`/`accDescr`), one fence in each of 28 plans, the three
  console fixture plans re-copied; every record file 1+/1−, `kb lint`
  and `plan lint` on the 28 plans 0 errors. Plans whose State is not
  `done` (T7, T8, T9, T10, T11) carry `live` in `backfill-files.txt`:
  their line count is not frozen, their fences are still checked; the
  T10 frozen ADR shape `fixtures/adr-shapes/adr_0029…` is `deferred`.
  Found at the row end and fixed here (T11R9's): the root
  `* text=auto eol=lf` normalised the two CRLF corpus inputs, so their
  hash names failed on a fresh checkout; `crates/hex/fuzz/corpus/`
  now has `* -text`. Out of set and justified: `render/walk.rs`,
  `render/directive.rs`, `render/mod.rs`, `render/rules/mod.rs`,
  `mcp/call.rs`, `diagram/mod.rs` (`lint_at`, the file-line mapping
  moved here from T11R10), `console_contract_render.rs`,
  `console_t11_contracts.rs`, the corpus files. Open until T11R10
  merges: a container takes its takeaway from `accDescr` (C-3550), which
  the old subset drawing refuses, so `c3003_every_directive_maps_to_its_element`
  ignores `diagram-no-alt` and `lint_diagram_no_alt`'s container case
  uses `desc`; T11R10 moves both to `accDescr`. Deferred: live-row
  fence-line freezing (the merge check verified 1+/1− instead); the
  wide-glyph column table misses some emoji (a warning at the margin);
  `holds_fence` ignores indented fences (none exist); the block render
  and lint run preflight and the reader twice (within the render
  budget). Row-end run, trunk merged (`5a7e84a`): fmt and clippy
  `-D warnings` clean; nextest `-p hex` 2792 run, 2791 pass, the one
  failure the corpus hash above, green after the fix with the backfill
  tests (`--run-ignored all`, 6 of 6).
- 2026-12-06 — Meta ruling on the C-3099 contradiction (T11R10,
  binding; an owner decision for the DONE block). Found at T11R10's row
  end: `plan_reference_real.md` serves 49,874 B against the 1.25 ×
  limit of 49,822 B (Markdown zstd-3 39,858 B). Its one diagram block
  costs 1,437 B at zstd-3: source view 523 B (C-3542 with C-3414 line
  anchors), text alternative 252 B (C-3543), hidden `pre` 161 B
  (C-3576), stage 94 B (C-3592), toolbar 90 B (C-3507), caption and
  takeaway 80 B (C-3540). Only 28 B (`data-dg`, unread) was
  unrecorded, and C-3571's 10-diagram fixture cannot meet 1.25 × with
  that markup either. Ruling, verbatim: "C-3099c Diagram blocks. On a
  page that serves N diagram blocks (`adr_0035` C-3540), the relative
  HTML limit of C-3099 reads: HTML ≤ 1.25 × the zstd level 3 size of
  its Markdown source + N × 2,048 B. The absolute limit (HTML ≤ 100 KB
  on a real plan of at most 120 KB of Markdown source) is unchanged.
  The budget test counts N from the served page. C-3571's 10-diagram
  fixture meets C-3099's HTML clause in this form." Reasons: the
  1.25 × clause fails on markup bloat, and a diagram block is a decided
  fixed cost; the record to amend is the page-weight clause, as C-3099a
  and C-3099b did. Rejected: dropping the source view's line anchors
  (commenting on everything is the owner's direction, and it would not
  fix the 10-diagram case). T11R10 changes the relative assertion in
  `console_contract_views.rs` to the formula with N counted from the
  served page, and adds one assertion that the reference block costs
  ≤ 2,048 B at zstd-3. It also removes `data-dg`, which has no reader.
  T11R14's 10-diagram fixture (S-3542) uses the same formula. A
  release 1 type over 2,048 B per block there is reported to the meta,
  and the figure is never raised. Records request: write C-3099c above
  into `adr_0030` beside C-3099a and C-3099b, with a pointer from
  C-3099; `adr_0035` C-3571's last sentence gains "in the form of
  C-3099c".
- 2026-12-06 — T11R10 merge check (`/hex-execute` run 3). Review:
  Request changes in round 1 (8 findings), Approve in round 2 (2
  should, 4 nits, all fixed). Fixed, red first except where noted: the
  escaping fixtures for all five families (S-3526); the toolbar
  `hidden` and `pre.src` assertions scoped to their own tags; a
  `Source` budget keeps the source view and the text alternative (red
  not seen); the second walk runs only for a missed anchor in the final
  heading set (red only compile-red); "; the source shows them." for
  unread lines; text alternative coverage, which found that sequence
  frames are placed by line, not message ordinal, and that ER keys were
  printed twice; the ER brace skip spares only a relation's marker
  braces, aliases included; the fence `#id`, `title` and `desc` reach
  the markup (C-3550); a fence `#id` goes through `claim()`; an id-less
  fence takes C-3410's `x-code-<k>` (ADR lines 277 and 936), replacing
  `x-diagram`; a container takes its takeaway from `accDescr` only
  (C-3550), so `lint_diagram_no_alt`'s container case and
  `c3003_every_directive_maps_to_its_element` now use `accDescr`, and
  the narrowed `diagram-no-alt` filter is gone; the second walk falls
  back to the first when it passes the deadline (no test: timing);
  `data-dg` removed (no reader). The page weight follows C-3099c
  (meta ruling above): the reference plan serves 49,846 B against the
  new 51,870 B, and its block costs 1,404 B at zstd-3. Out of set and
  justified: `render/{walk,code,ids,mod}.rs`, `rules/diagram.rs`,
  `diagram/{mod,model,preflight}.rs`, `diagram/reader/*.rs` (the
  text alternative's model fields, the ER brace shape),
  `console_contract_{layout,views}.rs`, `console_t11_{contracts,lint,preflight}.rs`.
  Deferred, with a records request: C-3505's size pill reads "more than
  <m> <unit>", because the reader stops at the cap and does not know the
  true count; C-3543's fork sentence has no release 1 source, because
  state output never uses `<<fork>>`. Row-end run, trunk merged
  (`0be7940`): fmt and clippy `-D warnings` clean, `hex-gate` built,
  nextest `-p hex` 2839 run, 2839 pass; after the trunk moved again,
  the touched targets re-run on the merged head.
- 2026-12-06 — T11R20 merge check (`/hex-execute` run 3). Started
  after T10P9's merge (`9bfb045`). Steps 1 to 8 were done test first,
  each seen red, except the T11R20.8 grader assertions: their fixture
  setup failed first. Review: Request changes in round 1 (2 blocking:
  a bare "never" and `hex-review/SKILL.md` over 5,000 tokens under
  `kb lint --strict-budgets`; 5 should; 4 nits) and in round 2 (fork
  rule against C-3563's decision rule, a test named after a process
  step, wrong block openers in the `record-blocks.md` pointer, lock
  drift, a CI comment, a brittle assertion). All fixed; round 2 was the
  last. T11R20.9, the second fidelity check: no plugin-eval on this
  host, so 8 standard-class writers loaded only the skill and answered
  the 8 case prompts once each (64 records, 88 fences). Results: the
  oracle accepts 88 of 88 (55 flowchart, 25 sequence, 8 state); the
  reader's counts equal Mermaid's on 88 of 88 (365 nodes, 429 edges,
  through a scratch copy of the reader differential's count formula,
  since the differential has no input path); 64 of 64 files have no
  `diagram-*` error (2 `diagram-size` warnings). Per case against its
  graders: 7 cases 8 of 8, `diagram-discuss-flow` 5 of 8 (no `fork1`
  id, which C-3568's grader names). The one text fix that followed:
  options that differ in structure get one flowchart each, even when
  the change touches one file (5 writers drew them, 3 did not); the
  skill says block syntax lives in `record-blocks.md`; the `fork1` and
  `join1` ids are named. Out of set and justified:
  `.github/workflows/diagram-ci.yml` (the oracle half of
  `skill_text_t11` runs with the oracle required) and `rust-ci.yml`
  (path filters for `hex/hex-diagram/**` and the templates), the root
  `grimoire.toml` (lists `hex-diagram`, so the new links resolve in a
  dev install) and `grimoire.lock`, and
  `crates/hex/tests/fixtures/t11/backfill-files.txt`. The lock was
  regenerated after the trunk merge (`207cb33`). It also fixes hash
  drift in `hex-finalize`, `hex-retro` and `hex-state` that predates
  this row. Accepted by the meta: nothing under `.claude/` changes, and
  no gate reads the lock yet. A later row that changes `hex/` sources
  leaves the lock stale again; the owner's resync regenerates it.
  Fixed on the trunk through this row: since T10P9 (`9bfb045`), the
  ignored `backfill_whole_tree` failed, because
  `hex/hex-core/references/record-blocks.md` holds a `mermaid` fence
  not in `backfill-files.txt`. That fence gained `accTitle` and
  `accDescr`. The file, the ten `hex-diagram` files and the `adr.md`
  and `plan.md` templates are listed `live done`. Deviations from the
  record, each with a records request: C-3564's `participant end` and
  `A --> oB` claims are wrong when measured against Mermaid 12.4.1, and
  `pitfalls.md` uses the measured forms; C-3567's citations
  (`adr.md:135`, `plan.md:160-171` and the placeholder text) are stale
  after T10P9, so the C4-style fence went into the template's Context
  section; C-3563's "A one-file change gets no diagram" now reads, in
  the skill, "unless its options differ in structure". Deferred: the
  `schedule.md` gantt example is marked syntax only and is not run
  through the oracle (release 2 type). Row-end run: on `207cb33`,
  nextest `-p hex` 2863 of 2863 passed and `hex-gate` built; fmt and
  clippy `-D warnings` failed on `skill_text_t11.rs` and were fixed in
  `b8ee6d4` (fmt 0, clippy 0, `skill_text_t11` 12 of 12 with the oracle
  required). `task hex:verify`: build, publish dry run and the selftests
  green; `hex:spine` failed once on `test_cli_json_is_one_object`,
  because an earlier `hex.py` call without `-B` had left a stale
  `hexlib/__pycache__` in the worktree. After that was removed,
  1703 of 1703 passed. `lint-records`, `evals` (284 passed) and
  `links` exit 0. After the T10P12 trunk merge, the touched targets
  passed 34 of 34, and the merge changed nothing under `hex/` or the
  lock.
- 2026-12-06 — Meta rulings and machine rules of `/hex-execute` run 3,
  for the record (each binding from its date on).
  - TMPDIR: every cargo, nextest and Playwright run of T11 sets
    `TMPDIR=/dev/shm/t11-tmp`. The stray empty `/tmp/.git` put temp
    dirs inside a work tree, so a daemon test timed out. Empty it with
    `rm -rf /dev/shm/t11-tmp/*` after a row-end run, and only when no
    T11 run is active. Run 3 broke this once: it emptied the directory
    while the T11R20 worker ran; no failure followed.
  - Own target directory per worktree: the finding logged above is now
    the rule for every track. Each worktree builds into
    `_target-t11/<worktree>`, and that directory is removed in the same
    step as the worktree, so the root stays under 30 GB.
  - Browser runs at a row end: a row with web changes runs its own
    specs in all three engines, and the whole console container suite
    in Chromium only (all its scheme projects). The whole suite in all
    three engines runs once before the track review. The record's
    diagram gates (300 ms, 4 s, one iframe, memory) keep the engines
    their rows name. A row without web changes needs no browser run.
    Run 3 had no web row.
  - The backfill ruling, the C-3099c ruling and the `Refusal.line`
    move to T11R8 are logged above.
- 2026-12-06 — State at the end of run 3 (hand-over). Merged in run 3:
  T11R9 (`c45f0ae`), T11R8 (`86cc13b`), T11R10 (`cf38ff15`, with its
  step record `63251de`) and T11R20 (`17a329a`). Waiting, and why:
  - T11R14 and T11R19 depended on T10P12, now merged (`996126d`), so
    both can start now. T10 reports three gaps for a T10 fix row, and
    T11R14, T11R19 and T11R22 build on them:
    - the `review-*` comment parts are missing from the parts index,
      so comments on them are orphaned;
    - `anchor_state` is not persisted at hand-off;
    - the DAG and step-view rows have no part anchors.
  - T11R11 needs T11R14; T11R8, T11R9 and T11R10 are merged.
  - T11R15 needs T11R11; T11R16 to T11R18 follow T11R15.
  - T11R21 needs T10P10; T11R22 needs T10P13 and the closing rows.
  T11R14 notes for its brief:
  - the bundle is built locally and restored; it is not committed
    before T11R21;
  - the `<meta name="hex-frame">` page test, deferred from T11R13,
    goes to T11R14.2;
  - the 35,840 B JS budget counts only scripts a page loads;
  - the diagram share of `hex.js` is ≤ 2,048 B;
  - `.dg-off` and the block markup T11R10 added (the `dg-src` and
    `dg-text` details, the legend) need CSS in `hex-diagram.css`;
  - the 10-diagram fixture's budget test uses C-3099c. A release 1
    type over 2,048 B per block there goes to the meta, and the figure
    is never raised.
- 2026-12-06 — `/hex-execute` run 4 started beside run 3's T11R20
  close; T11R14 and T11R19 began in their worktrees from the trunk
  head, and their step commits waited on their row branches until
  run 3 handed over.
  - Fix row `t11fx-suppr`, a meta finding from T8's gate on
    `d3bfea1`: `task rust:verify` failed its suppressions step with
    11 suppressions against a ceiling of 6. Five came with T11R10, as
    `#[expect(clippy::expect_used)]` on test helpers in
    `console_t11_render.rs`. The helpers now panic through
    `unwrap_or_else` (six call sites), with no new suppression and no
    ceiling change. Check: clippy `-D warnings` on the target is clean,
    nextest `console_t11_render` passed 37 of 37, rustfmt is clean.
    Merged as `a4fe70c`. The trunk count is now 7; the seventh is
    T10P12's, at `console/inbox/context.rs:162` (`442fa46`), and is
    routed to T10's fix row.
  - Rule from now on: every T11 row end also runs the suppressions
    count of `task rust:suppressions`.
  - T11R14.1 done (`090ba18`). `hex-diagram.css` is 963 B at zstd-3,
    against a limit of 6,144 B. `hex.css`, rebuilt, went from 12,838 B
    to 12,570 B (the committed file is 11,440 B and lags). `budget`
    passed 3 of 3 against the bundle built in the worktree. Listed
    under the lag ruling: `hex_diagram_css_apart` fails on the
    committed assets until T10P10 or T11R21 rebuilds them, because the
    committed `hex.css` still holds the diagram rules and
    `assets/hex-diagram.css` is not committed before T11R21. The stage
    stays hidden until the block carries `data-drawing`; T11R15's
    script sets it.
  - T11R14.2 and T11R19.1 are running.
- 2026-12-06 — T11R19 merge check (`/hex-execute` run 4). Step
  T11R19.1 was done test first; five contract tests were red first.
  Commits: `ab386b4` is the step. `556104e` holds the out-of-set
  files: `diagram/text.rs` (`open_row` ends the row with the mark),
  `diagram/block.rs` (passes the caption) and `render/mod.rs:35`
  (re-exports `valid_key`). `0a76c07` is the C-002 commit: the
  `diagram` row of `components.toml` declares
  `diagram:x-<id>/n-<node id>`, and `tests/manifest.rs` follows.
  The review (one call) approved with 3 should and 3 nits. Fixed in
  `7ba340f`:
  - the node key is checked whole, block key included (red first);
  - a hostile label, caption and id escaping test (green on its first
    run, because the escaping was already right);
  - count-based tests: node rows, marks and index parts agree, and no
    `data-c` sits in the SVG, labels or toolbar;
  - a duplicate-key guard;
  - the node part's label is the node label (`data-label`).
  Deferred nit: the `n-` last-segment form is accepted for every key,
  not only under a diagram; only the diagram emitter writes it. The
  first row-end run failed fmt, clippy (string indexing in the test)
  and 4 tests:
  - two `console_t11_render` link tests saw the `a.cm` mark, and now
    ignore that mark only;
  - T10's `console_t10_grammar::data_c_keys` pins the `data-c` output,
    and now expects the two node rows (C-002 integration on a T10
    test);
  - `console_gate_register` needed `hex-gate` built in that target
    directory.
  Row end on `469079b`: fmt 0, clippy `-D warnings` 0, nextest
  `-p hex -p hex-ui` 2,916 of 2,916 passed (21 skipped), suppressions
  7 (T10's seventh). No web change, so no browser run. Merged as
  `f06e682`. For T10P13 and T11R22:
  - no CSS for the `a.cm` node mark (24 × 24 px) and no client handler
    for `data-act="comment.node"` yet;
  - the mark has no `#thread-` href, unlike C-3437's thread marks;
  - a client that selects `a.cm` generically must tell the two apart.
- 2026-12-06 — T11R14 merge check (`/hex-execute` run 4).
  T11R14.1 is `090ba18` and T11R14.2 is `bdce296`. Each was done test
  first, except three budget gates in `budget.rs`, which measure
  existing assets and passed on their first run:
  `plain_page_has_no_diagram_css`, `diagram_share_of_hex_js` and
  `frame_set_fits_c3099b`. Figures at zstd-3:
  - `hex-diagram.css`: 969 B of 6,144 B.
  - The diagram share of `hex.js`: 151 B of 2,048 B (30,055 B with it,
    29,904 B without).
  - Console page JS: 24,140 B of 35,840 B. All static: 44,315 B of
    102,400 B.
  - The frame set: 806,651 B of 921,600 B.
  - The ten-diagram page: 6,707 B served against 21,657 B
    (1.25 × 941 + 10 × 2,048), and under the 100 KB absolute limit.
  - Per block: flowchart 335 B, sequence 661 B, state 586 B,
    class 634 B, ER 727 B. Every release 1 type is under 2,048 B.
  Review: Request changes, with 1 blocking and 4 should. Fixed in
  `e7947fd`:
  - blocking: `diagram_share_of_hex_js` now skips without esbuild,
    because the Rust CI job has no node;
  - a page that holds only a refusal (`figure.dg-off`) now links the
    stylesheet (red first);
  - the exact C-3099c integer form;
  - the contrast borders.
  `b46b932` adds `console_t11_page` to `test:seams`, which holds its
  frame-meta absence test.
  Ruling taken in the row: the shell links `hex-diagram.css` on any
  `<hex-diagram>` block or `dg-off` figure, not only on a block with a
  stage. Source-budget blocks have no stage, but their caption and
  `details` need the styles. C-3556 says "stage": that is a records
  request, and T11R15's loader appends on any block too.
  First row-end run, with the bundle built in the worktree:
  - fmt and clippy failed;
  - nextest had 2 failures: T10's `inbox_rows…` assertion met the
    template that every page now carries, and a p95 test failed under
    load;
  - the Chromium console suite: 220 passed, 12 failed, 14 skipped.
  The 12 failures are 4 specs in the three Chromium projects. One is
  T11's: `weight.spec.ts` on the reference plan, 50,308 B against
  49,822.5 B with N = 1. Fixed in `49fe1bd`: the spec uses C-3099c
  with N counted from the page. In all five projects it passed 20 of
  20; the reference plan measured 50,308 B (WebKit 50,590 B) against
  51,870.5 B. The same commit fixes fmt and clippy, and narrows T10's
  test to `#inbox-row-template` (C-002 integration).
  Three failures are T10's and were routed to T10 by the meta:
  - `inbox.spec.ts:94`: the move answered
    `ok:false, outcome:"not_applied"`;
  - `inbox.spec.ts:110`: the refusal reads
    `no decision matches "d-two-way"`;
  - `links.spec.ts:109`: `[id="option-2"]` matches two elements.
  Final row end on `36d1a90` (trunk with T11R19), with the bundle built
  and restored:
  - fmt 0, clippy `-D warnings` 0, `test:seams` 83 of 83 (1 skipped);
  - nextest `-p hex -p hex-ui`: 2,926 run, 2,925 passed, 21 skipped;
  - the one failure, `nfr_the_largest_plan_renders_with_a_p95_of_50_ms`,
    hit p95 2.70 s at load average 28 to 36; run alone once, it
    passed.
  Listed under the lag ruling: `hex_diagram_css_apart` and the shell
  link test's embedded arm pass only with the bundle built in the
  worktree, because `assets/hex-diagram.css` is not committed before
  T11R21. T11R21's gate must assert that both ran with the asset
  present, and that `diagram_share_of_hex_js` ran with esbuild. For
  T11R15:
  - the stage shows on `data-drawing`;
  - `gallery/graph.html` and `e2e/graph.spec.ts` still use the old
    block markup.
  Deferred nit: `frame_hash()` stays synchronous in `document()`;
  the router warms it at start. Merged as `533bb4b`.
- 2026-12-06 — Pause state of `/hex-execute` run 4 (the owner paused
  the loop). Merged in run 4:
  - fix row `t11fx-suppr` as `a4fe70c`;
  - fix row `t11fx-seams` as `ae85d95`: `test:seams` runs
    `console_t11_frame` and `console_contract_http`, 77 of 77 passed;
  - T11R19 as `f06e682`;
  - T11R14 as `533bb4b`.
  T10's TF3 (`edde43d`) removed T10's suppression; the trunk count is 6
  of 6 again.
  - **Open row T11R11** (subset deletion and the server-slice gate).
    Branch `hex/plan-hex-web-console-t11-diagrams--t11r11`, worktree
    `.agents/worktrees/t11r11`, target directory
    `.agents/worktrees/_target-t11/t11r11`, last commit `ca57f2d`.
    Logs sit untracked in `.agents/worktrees/t11r11/.scratch-out/`.
    Done:
    - T11R11.1 (`8c1bfe7`): `parse.rs` and `drawing.rs` deleted,
      `layout/mod.rs` holds the DAG only, and the subset tests are gone.
      `36c5750` is out of set: in `console_t11_contracts.rs` the walker
      check now forbids any `layout::` use, and the subset exemption is
      dropped.
    - T11R11.2 (`fec00d3`): `record_html_has_no_diagram_svg` and
      `server_slice_reads_without_script`. Both passed on their first
      run, because they gate behaviour that already holds.
    - The review approved with 3 should. All are fixed in `ca57f2d`,
      together with 5 clippy lints:
      - every one of the 266 `.mmd` fixtures is rendered;
      - `hidden` is asserted before the toolbar and `pre.src` are cut;
      - S-3525's two groups (Wave 1, Wave 2) and rows P1 to P3 are
        checked.
    Checks run: gate run 1 on `fb10217`, before `ca57f2d`.
    - fmt 0, `test:seams` 83 of 83, deny 0, `deny:advisories` 0,
      shear 0, parity 0 (pytest 1,703 passed), `dist:plan` 0.
    - Slice `binary(/^console_t11_/)`: 221 of 221 passed.
    - Backfill with `--ignored`: 1 of 1 passed.
    - `hex lint` over the tracked Markdown: 0 `diagram-*` errors outside
      deferred rows. The two it reports are the installed copy
      `.claude/skills/hex-init/assets/templates/plan.md:160` (outside
      the backfill set; the owner's resync fixes it) and the deferred
      fixture `adr-shapes/adr_0029…:617`.
    - Red: clippy and the ratchet, on the 5 lints now fixed;
      suppressions at 7, T10's, since removed on the trunk; `rust:test`
      stopped fail-fast at 1,636 of 3,543 on the p95 NFR test under
      load.
    - After the fix: `console_t11_slice` 5 of 5, and clippy on that
      target is clean.
    Owed, the exact next action:
    1. merge the trunk into `t11r11`;
    2. run `fmt:check`, `clippy`, `clippy:ratchet`, `suppressions` and
       `test` through `t11-task.sh t11r11` (`test` with
       `--no-fail-fast`, or nextest directly through the wrapper), the
       slice selection again, and the p95 NFR test alone once if it
       fails under load;
    3. if all are green, merge, reap, log, and tell `main`.
  - **Remaining queue, in order:**
    - T11R15 (after T11R11). Brief notes: the stage shows on
      `data-drawing`; the loader appends `hex-diagram.css` on any
      block; `gallery/graph.html` and `e2e/graph.spec.ts` still use
      the old block markup.
    - T11R16, T11R17 and T11R18 (after T11R15).
    - T11R21, after T10P10. Its gate asserts that the following ran
      with the asset present and esbuild installed:
      `hex_diagram_css_apart`, the embedded arm of the shell link test
      and `diagram_share_of_hex_js`.
    - T11R22, after T10P13, which takes the `comment.node` handler and
      the `a.cm` CSS.
    - Then the integration gate: the whole console suite in three
      engines, and the diagram gates.
    - Then `/hex-review` and the hand-off.
  - **Open findings and owners:**
    - T10: TF4 owns `inbox.spec.ts:94`, `inbox.spec.ts:110` and
      `links.spec.ts:109`.
    - The p95 NFR tests fail under a load average near 30 and pass
      alone (`nfr_the_largest_plan_renders_with_a_p95_of_50_ms`,
      `the_largest_plan_renders_within_the_budget`).
    - Records request: C-3556 says "stage", but the shell links on any
      `<hex-diagram>` block or `dg-off` figure.
    - Deferred nits: logged with T11R14 and T11R19.
  - **Meta rulings in force:** those of the run brief (verification
    budget, C-3099c, the JS budget, the reader gate, the lag ruling,
    containers and the build budget). New in run 4: every row end
    runs the suppressions count.
  - **Owed to `main`:** a message when T11R11 merges.
  - **Copied out of the session scratchpad** to
    `.git/hex/scratch/plan-hex-web-console-t11-diagrams/run4/`:
    - `t11-cargo.sh`, the cargo wrapper;
    - `t11-task.sh`, which runs `task -d <worktree> rust:<x>` under the
      build slot with the wrapper's environment;
    - `r4-track-rules.md`, the worker rules. Its wrapper path points at
      the old scratchpad: use the new path;
    - `r4-log.md`, the run notes;
    - the step briefs `brief-r4-*.md`.
    Fresh briefs come from `hex.py brief`.
- 2026-12-06 — T11R11 merge check (`/hex-execute` run 5, after the
  owner resumed the loop). The trunk was merged into `t11r11`
  (`416e0ef`). Row end on that head, through the run 4 wrappers:
  fmt 0, clippy `-D warnings` 0, `clippy:ratchet` 0, suppressions 6
  of 6, `test:seams` 83 of 83 (1 skipped), doc tests 0. Nextest
  `--workspace --no-fail-fast`: 3,574 run, 3,572 passed, 23 skipped,
  2 failed:
  - `hex-ui::budget hex_diagram_css_apart`, listed under the lag
    ruling (the committed bundle; T11R21 rebuilds it);
  - `console_t10_routing::the_same_comment_without_the_gate_is_policy`
    (new on the trunk with T10), "timed out waiting for the daemon":
    `hex-gate` was not built in the new target directory; after
    `cargo build -p hex-gate` the target passed 3 of 3.
  The p95 NFR tests passed in the full run; the `console_t11_*`
  slice ran inside it. Out of set and justified (the path is T11R4's
  row): `crates/hex/tests/console_t11_contracts.rs` (`36c5750`), the
  walker check that forbids any `layout::` use. Merged as `1acb9bc`;
  worktree, branch and target directory removed. Next: T11R15.
- 2026-12-06 — Meta ruling on the `hex.js` diagram share (T11R15,
  `/hex-execute` run 5; records errata owed: adr_0035 C-3571, S-3542).
  After T11R15.3 (`83ad187`) the share was 2,043 B of 2,048 B at zstd-3
  (`hex.js` 32,083 B with the element, 30,040 B without; step 1
  1,412 B, step 2 1,501 B), with four code steps left. The row stopped
  as § Key Decisions said and asked the meta. Ruling: split, not raise;
  the diagram client becomes the module `hex-diagram.js`, loaded with
  `import()` only on a page with a `<hex-diagram>` block, and five gates
  replace S-3542's 2,048 B row. Written into § Key Decisions as
  amendment (3), into § Budgets, the T11R15 gate, T11R15.7, and
  T11R21. T11R15 to T11R18 go on under it; steps 4 to 6 report the
  element's size, ungated, and T11R15.7 makes the split. Also on the
  row branch: `c94bcf9`, the render spec scrolls each block into view
  (T11R15.3's queue draws only blocks near the visible area; the spec
  predates it), and the trunk with T10's TF4 (`02ff034`).
- 2026-12-06 — Meta ruling 2026-12-06, envelope (T11R15.7,
  `/hex-execute` run 5; records errata owed with amendment (3)).
  T11R15.7 stopped `blocked`: `hex-diagram.js` 4,250 B at zstd-3
  against the first ruling's 4,096 B, with the loader share of
  `hex.js` 241 B (30,239 B with the loader, 29,998 B without) and
  `hex.js` plus the module 34,489 B of 35,840 B. Ruling: the 4,096 B was
  an estimate, and the split moved bytes from the loader into the
  module, so the gate is the envelope: loader share plus module
  ≤ 6,144 B; the loader share alone ≤ 2,048 B; page scripts
  ≤ 35,840 B; a plain page requests neither asset. `HexElement` passes
  through `define()`, so the module does not bundle it. § Key
  Decisions amendment (3), § Budgets and the T11R15 rows follow.
- 2026-12-06 — Meta ruling on the parse pill (T11R15, `/hex-execute`
  run 5; records errata owed: adr_0035 C-3590). The fix pass
  (`644e815`) met C-3590's "line <file line>" with `data-line` on
  `.pic` and weakened `diagram_morph_stability` to strip it; that
  broke C-3521's byte-identical block, S-3520 and C-3575 item 10.
  Ruling: the pill reads "diagram error, diagram line <k>: <message>";
  `data-line` and the weakened assertion are reverted, the rest of
  `644e815` stays. Written as § Key Decisions amendment (4).
- 2026-12-06 — Meta ruling on the page JS budget (T11R15, `/hex-execute`
  run 5; records errata owed: C-3099 page JS budget per page, C-3571).
  Row-end run on the branch with the trunk merged (T10P10 `e611cc2`,
  T10P13, TF6 `0de1d8d`): `hex.js` 33,946 B at zstd-3 (the trunk's
  committed copy 33,670 B; a fresh build before that merge 30,246 B),
  `hex-diagram.js` 4,248 B, a diagram page 38,121 B against 35,840 B, so
  `compressed_assets_fit_the_page_weight_budget`,
  `diagram_module_and_scripts_fit` and `weight.spec.ts` on the reference
  and largest plans failed. Ruling: per-page sums, plain ≤ 35,840 B,
  diagram ≤ 41,984 B; written as § Key Decisions amendment (5) and in
  § Budgets.
- 2026-12-07 — T11R15 merge check (`/hex-execute` run 5). Steps
  T11R15.1 to T11R15.9 were done test first, each spec seen red against
  the element before it (`d8d3f43`, `bf2c42c`, `83ad187`, `c9ca621`,
  `9b3470f`, `227b233`, `b37bc0d` with its out-of-set commit,
  `587597e`, `0443c7f`); T11R15.2's validators existed, so 8 of its 11
  unit tests are regression guards. Fix commits: `c94bcf9` (the render
  spec scrolls each block near, for the draw queue), `644e815` (own
  caption for the pill, forced colours after load, dead `.labels`
  code), `a4322a9` (review round 1), `eb1c58a` (focus the engine took
  is given back, theme spec), `8bcf500` (per-page JS, amendment (5)),
  `dddea5f` (`weight.spec` waits for the module a page with a block
  loads: under load `networkidle` resolved before the import, red 4 of
  4 under a CPU throttle).
  Review: Request changes in round 1 (2 blocking: forced colours opened
  the text alternative before the morph signature was taken, so every
  morph redrew; the strings and observers of a removed block were kept,
  C-3575 item 10; 5 should, 8 nits), Approve in round 2 (3 nits, fixed).
  Deferred: the asset-dependent budget tests skip on a clean checkout
  (T11R21's gate asserts they ran with the assets present:
  `hex_diagram_css_apart`, `diagram_loader_share_of_hex_js`,
  `diagram_module_and_scripts_fit`, `diagram_module_shares_the_core`,
  `shell_names_the_diagram_module`); morph's byte-identical keep has no
  red-first test (the server omits unchanged blocks).
  Rulings in the row: amendments (3) (split, then the envelope), (4)
  (parse pill without a file line), (5) (per-page JS).
  Out of set and justified: `crates/hex-ui/package.json`,
  `crates/hex-ui/web/index.ts`, `crates/hex-ui/eslint.config.js`,
  `crates/hex-ui/tests/budget.rs`, `crates/hex/src/console/views/shell.rs`,
  `crates/hex/tests/console_t11_page.rs` (the module split, amendment
  (3); `budget.rs` and `weight.spec.ts` also amendment (5), T10's
  tests), `crates/hex-ui/css/hex-diagram.css` (the C-002 integration
  commit of T11R15.7's page styles); `block.rs` and
  `console_t11_render.rs` were touched and reverted, net no change.
  Figures at zstd-3: loader share 283 B of 2,048 B; loader plus
  `hex-diagram.js` 4,738 B of 6,144 B (module 4,455 B); a plain page
  33,877 B of 35,840 B; a diagram page 38,332 B of 41,984 B;
  `hex-diagram.css` 1,169 B of 6,144 B; the reference plan's HTML
  50,627 B of 51,870 B, the largest 146,755 B of 162,184 B (N = 1).
  Row-end run on the branch with the trunk merged (T10P10, T10P13,
  TF6), bundle built in the worktree: fmt, clippy `-D warnings`, the
  ratchet 0; suppressions 6 of 6; `test:seams` 84 of 84; doc tests 0;
  nextest 3,579 run, 3,577 passed, the 2 failures the JS budget before
  amendment (5) (8 of 8 `budget` after it); console suite in the three
  Chromium projects 368 passed, 8 failed (6 `weight.spec` JS, fixed by
  amendment (5) and `dddea5f`, 15 of 15 after; reduced-motion
  `interactive.spec.ts:158` and forced-colors `a11y.spec.ts:33` largest,
  each green alone); every `diagram-*` spec in Firefox and WebKit 146 of
  146 after the fixes; WebKit `interactive.spec.ts:32` green alone;
  lifecycle and theme in Chromium 16 of 16; `diagram-css-on-morph`
  12 of 12 in three engines. Records requests: adr_0035 C-3571, S-3542,
  C-3590, C-3099 (per page); C-3556 "stage"; `contracts/runtime.md`
  Listeners (the diagram's window capture listeners and observers, line
  in `contracts/hex-diagram.md`). For T11R21: the `drift:assets` line,
  the gallery `hex-diagram.css` link, `diagram-*.png` removed,
  `dag-*.png` retaken, `CONTRACTS.md` regenerated. Merged as
  `d657f80`; worktree, branch and target directory removed.
- 2026-12-07 — T11R18 merge check (`/hex-execute` run 5). T11R18.1
  (`4522396`): `frame_set_served_fits_c3099b` and
  `diagram-budget.spec.ts`, measurement gates that passed on their
  first run (the spec's two failed runs were its own bugs). Figures:
  the frame set as served 665,299 B zstd and 842,583 B gzip of
  921,600 B; `frame_set_fits_c3099b` ran (not skipped), 806,651 B;
  `budget` 8 of 8 with the bundle built (plain page 33,922 B,
  diagram page 38,377 B of 41,984 B, envelope 4,735 B); the spec 10 of
  10 in the five projects: 3 frame requests and 5 others with
  `hex-diagram.js` (WebKit receives gzip), the frame navigation after
  first contentful paint, the 10-diagram plan's HTML 8,254 B (WebKit
  8,893 B) of 21,960 B, a plain page with no `/d/` file, no
  `hex-diagram.css` and no `hex-diagram.js`. The spec waits for the
  first drawing, not all ten: the draw queue draws only blocks near
  the visible area (C-3574). Row end: fmt, clippy `-D warnings` 0,
  suppressions 6 of 6; test-only row, so no separate row review (the
  track review covers it) and no whole-suite browser run. Merged as
  `b265f3da`.
- 2026-12-07 — T11R17 merge check (`/hex-execute` run 5). T11R17.1
  (`a0ec4ce`): `diagram-frame-bench.spec.ts` and 25 ladder fixtures;
  each gate seen failing against a boot planted at run time
  (`HEX_T11_BENCH=plant:<ms>`; 400 ms failed every automatic draw at
  634 to 801 ms, 1,600 ms the first drawing and ten in view, 4,000 ms
  every clicked draw; the 4 s and 1.5 s gates need the larger plants).
  T11R17.2 (`b4d324a`): the report writer with its 1.25 rule (unit
  test red first) and the memory and image reports. T11R17.3
  (`3c0d8f3`): `.github/workflows/diagram-frame-bench.yml`
  (dispatch only; actionlint 0; zizmor not installed), not dispatched:
  the meta dispatches after the owner's push. Local figures, all at a
  1-minute load of 15 to 76, report-only: automatic draws 296 to
  739 ms (18 of 30 over 300 ms); clicked at the caps class 4.4 to
  5.4 s ("measured 4.4 to 5.4 s at load 19 to 75, decided by the
  idle-runner run"), ER 2.7 to 3.1 s, flowchart 2.4 to 2.7 s, state
  2.8 to 3.8 s, sequence about 0.47 s; first drawing 368 to 581 ms;
  ten in view 0.95 to 1.4 s. No fall-back commit on `TABLE` and no
  gate moved (meta ruling: the idle run decides). Memory, report-only
  and held (meta ruling): growth over the idle page for ten diagrams
  +224 / +228 / +303 MB (Chromium / Firefox / WebKit) against the
  record's +92 / +107 / +161; 32 blocks about +419 / +441 / +606 MB;
  that run drew a larger mix than the record's in a 12,000 px viewport,
  so the ceiling re-set waits for the record's 32-block mix
  (T11R16.6) and, if growth stays above the record, a profile with the
  cheapest reduction measured, before the meta decides. Largest image
  URL (state-40) about 1.32 M characters; all 25 ladder fixtures draw.
  Row end: `npm run check` 0; test-only and CI row, no separate row
  review. Merged as `2cf9e595`.
- 2026-12-07 — Fix row `t11fx-state` (`/hex-execute` run 5): the
  `docs/state-02.mmd` agreement pill came from the reader, not the
  frame. The stage's `data-nodes` and `data-edges` counted a state
  diagram's composite contents (9 / 8), while Mermaid 12.4.1's parsed
  model before drawing holds only the root document (6 / 6), the
  accessors C-3588 names. `BlockFacts` gains `model_nodes` and
  `model_edges` (states outside every composite, relations between
  two of them, plus unread statements); caps, cost and weight keep the
  full outline. Test `state_block_counts_are_mermaids` pins the oracle
  counts of all 19 state fixtures, red first on state-02 (9 against 6;
  6 of 19 disagreed before, 19 of 19 agree now). Limit: a state first
  named inside a composite and also used at the root counts as nested;
  no fixture has one. `console_t11_*` 224 passed, 1 skipped; fmt,
  clippy clean; suppressions 6 of 6. Rust-only row, reviewed by the
  orchestrator. Merged as `1bdbd13d`.
- 2026-12-07 — T11R21 merged (`/hex-execute` run 5). T11R21.1:
  the drift line (`3a8889c`), `assets/hex-diagram.js` and
  `assets/hex-diagram.css` with CONTRACTS, and the three gallery
  `diagram-*.png` removed. The first gallery link in `shell.html` put
  `hex-diagram.css` on every gallery page (16 baselines moved,
  `plain_page_has_no_diagram_css` red). Fix round 1 (`b9ef7bc`,
  `900c2e8`): `<!--hex:diagram-css-->` is filled by `render_gallery`
  only when a fragment holds a block (manifest test red first),
  `figcaption hex-pill` scoped to diagrams, the T10 comments locator
  scoped (later taken from trunk T10G3 as `#dg-row`), and
  `status-bar-forced-colors.png` retaken (the taller diagrams section
  moves it; 5 of 5 stable). The lag ruling closes: the five
  asset-dependent budget tests ran with the assets, budget 8 of 8;
  `hex.js` 33,979, diagram page 38,434 of 41,984, loader 280, module
  4,455, envelope 4,735 of 6,144, `hex-diagram.css` 1,169 to 1,173 of
  6,144, frame set 806,651 of 921,600. The console a11y target-size
  finding on `.dg-src` and `.dg-text` summaries (21 px) seen on trunk
  `49d93964` came from the missing `hex-diagram.css` asset: red with
  the asset emptied, 18 of 18 in Chromium with it; no CSS change.
  Row end on the merged trunk (`498f15d`): web check and drift 0;
  hex-ui 35 of 35; gallery graph and comments specs 385 passed in four
  projects; whole console suite in Chromium 136 passed, 18 skipped, 0
  failed; fmt, clippy 0. Open, not T11R21's: the gallery screenshots
  `header.spec.ts:304` and `hex-inbox.spec.ts:311` are red on trunk
  `49d93964` in three projects; the gallery Tab walk
  (`gallery.spec.ts:41`, 23 to 25 s alone) and `core.spec.ts:315`
  (14 to 20 s alone) pass alone and time out only under four workers
  (logged); the Firefox console a11y "Page crashed" cases are new
  since `6a371574` and under bisect (meta: the causing track fixes
  it). Reviewed by the orchestrator. Merged as `d95cc0ec`.
- 2026-12-07 — T11R16 merged (`/hex-execute` run 5). Six frame specs
  in three engines: refusals (T11R16.1, 90 of 90 in five projects),
  messages (T11R16.2), navigation (T11R16.3), the hostile and GHSA
  corpus with `outcomes.toml` (T11R16.4, 99 hostile fixtures, 12
  label and GHSA cases), the repository corpus (T11R16.5, 167
  sources drawn, 0 CSP) and memory (T11R16.6). Frame fix in
  `web/frame/boot.ts`: the drawing is cleaned before it is shown
  (no `template` or `form`, no `href` or `xlink:href` but a
  `#fragment`, no `src` but `data:`), each case red first; frame hash
  `338c9cb539a55235`, `boot.js.zst` 4,474 B, frame set 806,770 of
  921,600. GHSA-7rqq checked server-side: a `test-seams` request log
  in `console/http/mod.rs` (path only), with positive controls; the
  server never receives `/d/<h>/x` in three engines. Chromium reports
  the CSP-blocked request with errorText `csp`; Firefox and WebKit
  emit no request event. Memory on the record's 32-block mix
  (`fixtures/t11/frame/memory-32.md`; the cost note names no files, so
  three repository flowcharts of the median size stand in): growth
  over the idle page 197.0 of 208 MB (Chromium, load 35), 150.5 of
  340 (Firefox), 370.9 of 519 (WebKit), at most one frame; ceilings
  unchanged (meta), the Chromium margin goes to the idle-runner bench.
  Records requests: S-3559 and C-3594 (front matter after a blank line
  is a parse error in 12.4.1, not configuration); S-3560
  (`location.origin` is the URL origin in every engine, `window.origin`
  is `"null"`); the hostile count is 99, not 30. Three review rounds
  (round 1: 3 major, test blind spots; round 2: 1 major, a one-shot
  frame URL check; round 3 approved). Row end: fmt, clippy, ratchet
  0; suppressions 6 of 6; `npm run check` 0; hex-ui 34 of 34;
  `console_t11_*` 223 passed, 1 skipped; whole console suite in
  Chromium 176 passed, 18 skipped, 0 failed; frame specs in Firefox
  and WebKit 212 passed, 36 skipped. Merged as `31ec2fb6`.
- 2026-12-07 — T11R22 merged (`/hex-execute` run 5). `t11.spec.ts`
  over the real binary on the committed bundle, with the
  `console-t11` fixtures (seven release 1 types, `%% link` rows, a
  costly block, each failure case, a 33rd diagram, a source Mermaid
  rejects, a source rejected with no line). It covers the owner
  criteria, the whole S-3537 row (each target kind, no button on
  `[*]`, the button name, a sequence message comment with its line
  range, a block comment), S-3520 morph focus, the toolbar (zoom
  limits, Fit, Copy source), each pill, light and dark, script off,
  and axe outside the frames. Defects found and fixed, each red first:
  a line comment on a diagram's source was refused, because the
  server projected only the source view while the client counted the
  whole block (`block.rs` marks the chrome `data-proj="skip"`;
  `render/code.rs` `Walk::project_from`); the client-made caption of a
  titleless block was not skipped; Copy source copied the lifted text
  instead of the raw source (S-3532, C-3541), now it presses the
  source view's own Copy. The Firefox "Page crashed" under axe was
  traced to a harness trigger (a web-first assertion that retried,
  then axe, on a page with `aria-labelledby` to a heading; Playwright
  1.65.2, axe-core 4.14.1); T10's TF11 (`e640c47e`) added `settle`,
  and every wait before axe in T11's specs uses it. `settle` gained an
  optional `{ timeout }` (T10's `e2e/fixtures.ts`, meta ruling): the
  parse-pill wait keeps its old bound of 120 s, the same figure the
  replaced `toHaveText` had, so no slowness and no widening; the new
  `drawAll` wait uses 120 s like `drawn()`. Three review rounds plus a
  nit pass. Budgets: plain page JS 34,209 of 35,840; diagram page
  38,708 of 41,984; loader 291 of 2,048; envelope 4,790 of 6,144;
  frame set 806,781 of 921,600. Row end: whole console suite in
  Chromium 201 passed, 18 skipped, 0 failed; `t11.spec.ts`, zoom and
  frame axe specs in five projects 165 passed, 0 failed; the Firefox
  parse-pill axe test 10 of 10 over repeats; hex-ui 35 of 35;
  suppressions 6 of 6. Merged as `37cf94d4`.
- 2026-12-07 — Fix row `t11fx-deny` (`/hex-execute` run 5, owner
  grant via the meta for `deny.toml`). The integration gate's
  `deny:advisories` was red on two new upstream advisories against
  serde_json 1.0.154: RUSTSEC-2026-0649 (a RawValue deserialized from
  a Map skips JSON validation) and RUSTSEC-2026-0650 (parsing a Value
  from untrusted input can overflow the stack; in hex, the console's
  JSON parse). Both are patched in serde_json 1.0.157, published
  2026-12-07T03:08Z and held by the 3-day `global-min-publish-age` in
  `.cargo/config.toml` until 2026-12-10T03:08Z. `deny.toml` gains one
  `[advisories]` ignore entry per id, each with a `REMOVE when`
  comment and the reason; nothing else changes, `.cargo/config.toml`
  and `Cargo.lock` unchanged. `cargo deny --locked check advisories`
  red before (2 errors), ok after; bans, licences and sources ok. Open
  only until the bump: after 2026-12-10T03:08Z a second row runs
  `cargo update -p serde_json --precise 1.0.157`, removes both entries
  and proves deny green (meta decides if finalize comes first). Merged
  as `8a08896f`.
- 2026-12-07 — Integration gate (`/hex-execute` run 5) on trunk
  `8f86c363`, target `_target-t11/t11gate`, with a disk hold between
  its halves. `task rust:verify`: fmt, clippy, ratchet clean; test
  3,624 passed, 23 skipped; test:seams 84 passed; deny bans, licences
  and sources ok; shear ok; suppressions 6 of 6; parity (nextest 35,
  pytest 1,710) ok; `dist plan` ok. `deny:advisories` was red on
  RUSTSEC-2026-0649 and -0650, closed by fix row `t11fx-deny`.
  `rust:size` red: 22,900,592 B against `max_bytes` 22,586,666 B; the
  measured-plus-5% reset is T10's commit (meta ruling), and the gate
  reruns `rust:size` after it: pending, not a T11 red. Diagram gates:
  every `console_t11_*` target with `HEX_T11_ORACLE_REQUIRED=1`, 225
  passed, 1 skipped; budget 8 of 8 (plain page JS 34,209 of 35,840;
  diagram page 38,708 of 41,984; loader 291 of 2,048; envelope 4,790
  of 6,144; diagram CSS 1,169 of 6,144; total 60,770 of 102,400; frame
  set 806,781 of 921,600). Web: `web:check` ok; `web:drift` assets and
  contracts ok; gallery suite 1,712 passed, 49 skipped, 3 reduced-motion
  load flakes passing alone (meta: flakes). Console suite in every
  project (valid second run; the first was void, its target wiped
  under it): 1,031 passed, 108 skipped, 6 failed, all
  `diagram-frame-navigation.spec.ts:34` in forced-colors and
  reduced-motion (the held URL keyed on the project name, not the
  engine; fix row `t11fx-nav`, `6c2c7008`, 15 of 15 in five projects).
  `dag.spec.ts:21` passed in every project. Bench (report-only,
  Chromium, load 5.7 to 7.7): automatic draws over 300 ms twice,
  `class-labelled.mmd` 363 ms and `sequence-at.mmd` 310 ms, the
  other eight under; clicked draws all under 4 s; first drawing and
  ten in view within 1.5 s and 3 s; memory +225.9 / +336.6 / +466.7 MB;
  largest image URL 1,318,480 characters. The CI bench
  (`diagram-frame-bench.yml`, dispatched by the meta at finalize)
  decides the 300 ms gate. `task hex:verify` ok (pytest 1,716, evals
  298, kb lint strict, links 1,085 ok). `kb lint` 0.
- 2026-12-07 — `/hex-review` call 1, round 1 (tier xhigh, panel, ledger
  `t11-diagrams`), range `b2809054..b35da7fd`, T11's own diffs only:
  Needs Work, 0 block, 0 high, 10 warn open, 33 suggest, 20 deferred
  (15 mechanical-gate false positives: iterator `.skip(n)` and scoped
  engine skips; 5 for a human or another track). 13 seats ran; the
  cross-model adversary was skipped (`nox-review` not installed, `nox`
  not on PATH). Convergence: C-3505 partial (a refused block drops "Diagram
  as text"), C-3520 and C-3576 contradicted (lint and render count the
  32-block cap differently; the frame drops a `render` sent between
  `drawn` and `model`). The gap rows cannot be appended to the
  Parallelization table, because `plan-disjoint` refuses a row over
  delivered files (retro entry written), so they run as fix rows:
  `t11fx-rv-server` (C-3505, C-3520, S-3519, a host the CSP cannot carry
  fails at start), `t11fx-rv-frame` (C-3576, the loader's failure path)
  and `t11fx-rv-ci` (the real-oracle eval runs under
  `HEX_T11_ORACLE_REQUIRED`, the changelog). Out-of-set edits not logged
  before: `render/choice.rs` (`projected` made `pub(super)` by the
  T11R22 projection fix, 34dbc3b3) and T10's `views/tests.rs` (T11R14,
  49fe1bd2, C-002). Deferred to the owner: the adr_0035 and adr_0030
  errata (C-3571, C-3590, C-3099; records request), the C-3590
  mismatch row keeping the stage, diagrams over the gate relay (no `/d/`
  route there), the diagram-line-only parse pill; to T10: its size reset
  changes `size_allowance_t11`.
- 2026-12-07 — Routing of review call 1's deferred items (meta ruling):
  the adr_0035 and adr_0030 errata (C-3571, C-3590, C-3099) and the
  C-3590 mismatch row keeping the stage join the meta's records-errata
  catch-up (`/hex-architect` after both tracks' reviews); diagrams over
  the gate relay (no `/d/` route) and the parse pill naming only the
  diagram line become follow-up issues at finalize (neither breaches a
  spec: the pill form is plan amendment (5)); `size_allowance_t11` is
  closed by T10's 3b166282. `rust:size` after that reset: 22,900,320 B
  against 24,045,336 B, green (target `_target-t11/t11size`, trunk
  3b166282). Fix row `t11fx-rv-ci` merged (c813a717).
- 2026-12-07 — Review call 1 fix rows merged: `t11fx-rv-ci` (c813a717),
  `t11fx-budget` (790b23e6, the `hex-review` skill text back under its
  5,000-token budget after the hook reword), `t11fx-rv-frame` (d94777e9:
  the frame answers a `render` sent between `drawn` and `model`, each
  `model` keeps its render id; `diagram-load-failure.spec.ts`; boot.js.zst
  4,479 B) and `t11fx-rv-server` (ae9a033e: lint counts the blocks the
  renderer counts; a block refused after its reader ran keeps "Diagram as
  text"; `hex mcp` refuses at start an `--allowed-host` a CSP host-source
  cannot carry, out-of-set call in T10's `crates/hex/src/mcp/mod.rs`,
  C-002). Re-gate on ae9a033e, target `_target-t11/t11gate2`:
  `rust:verify` green (test 3,634 passed, 23 skipped; seams 84; parity
  35; suppressions 6 of 6; deny advisories ok), `rust:size` 22,901,344 B
  of 24,045,336 B, `web:check` and `web:drift` green, console suite in
  Chromium 202 passed, 18 skipped, `hex:verify` green (pytest 1,716,
  evals 297 passed, 1 skipped: the real-oracle test, required only in
  `diagram-ci`). Round 2 (fix round): Needs Work, 2 warn and 2 suggest
  new, all in the fix delta (comment controls on a refused block's text
  alternative without a block target; the wheel wording; the unstyled
  text alternative in `figure.dg-off`; the failure spec's guard), plus
  two T10-review items (diagram node ids in attributes; an IPv6
  `--allowed-host`): fix row `t11fx-rv2`. The mechanical gate's flag on
  `test_lint_grader_runs_the_real_oracle` is deferred: the skip is now
  conditional and fails under `HEX_T11_ORACLE_REQUIRED=1`.
- 2026-12-07 — `/hex-review` call 1 closed: round 3 Approve (0 block,
  0 high, 0 warn, 1 suggest, 21 deferred), `Reviewed:` 4130b166. Fix row
  `t11fx-rv2` (4130b166): refused blocks keep their block target, the text
  alternative is styled in `figure.dg-off`, node ids are escaped in
  `data-c` (`Targets::target`; the other writers already escaped), an
  `--allowed-host` outside `name[:port]` (IPv6 literal, `_`) is refused at
  start, the wheel wording, the failure spec guards page errors and CSP
  violations. Gate on 4130b166, target `_target-t11/t11gate3`:
  `rust:verify` green (test 3,636 passed, 23 skipped; seams 84; parity
  35; suppressions 6 of 6), `rust:size` 22,902,816 of 24,045,336 B,
  `web:check` and `web:drift` green, console suite in Chromium 202
  passed, 18 skipped (one rerun: the first attempt never started, docker
  failed to extract the pinned image with "lease does not exist"),
  `hex:verify` green. Open suggest (not taken): the widened `summary`
  rule also styles the source view's "Show N more lines" toggle inside
  `figure.dg-off`, as it already did inside `hex-diagram`. The
  cross-model adversary never ran (`nox-review` not installed here).
  Hand-off: State `review` (the spine wrote `done` on Approve; the run
  brief hands the track off at `review`, because finalize, the CI-only
  proofs, the records-errata catch-up and the `backfill-files.txt`
  deferred row stay open).
- 2026-12-07 — adr_0035 Validation, the boxes this track can tick:
  [x] the P1 spike note records the ladder step it took
  (`.agents/research/hex-console-diagram-engine-spike-2026-12.md`:
  "Verdict: FAIL ... ladder step 3 applies"; T11P2 `failed`, re-plan to
  the frame); [x] axe clean on every diagram fixture in both schemes
  (`diagram-frame-axe.spec.ts` and `t11.spec.ts` green in all five
  projects in the integration gate, then in Chromium on ae9a033e and
  4130b166); [x] `hex/DESIGN.md` 4,974 words. Not tickable here: "each
  S-id passes" waits for the CI bench (S-3579's 300 ms automatic draw:
  363 and 310 ms under load 6 to 8 locally) and the CI-only proofs;
  "`cargo deny check` and a build on all 8 targets" waits for CI (`deny`
  green locally with the two RUSTSEC ignores until the serde_json
  1.0.157 bump, eligible 2026-12-10T03:08Z).

Owner override 2026-12-08: the diagram frame bench is removed; this criterion no longer applies (it covers the S-3572 and S-3579 bench rows, the C-3579 and C-3593 gates read through that bench, T11R17, `diagram-frame-bench.yml` and its spec). The record is not otherwise rewritten.
