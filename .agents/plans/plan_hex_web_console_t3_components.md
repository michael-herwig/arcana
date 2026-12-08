# Plan: hex web console, tracks T3 and T4: the hex-ui component library and the bundle marks

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:     none
- Reviewed: 57cadade5002bd46d2a85d6a8307b6e0d44873c5

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0030_hex_console.md` (Accepted), § 11 Component library (C-3094 to C-3099), with C-3001 to C-3006, C-3016, C-3022, C-3030 to C-3035 and C-3083 as the seams this library implements on the client side
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, tracks T3 and T4 (T4 is one pipeline here, per the goal's decision log of 2026-12-05)
**Design input:** `.agents/design/hex-web-console/` (`index.html`, `notes.md`, `icons/`), another run's directory, read only

Classification: scope medium (1–2 weeks); reversibility two-way. Every
one-way door this work touches (directive grammar, element names, the
WebSocket schema, the security headers, the budget) is fixed by
`adr_0030`, which this plan consumes and does not re-decide. Nothing is
published and nothing a user runs changes: `crates/hex-ui` is a library
that track T5 embeds. Research: skipped, covered by `adr_0030` and
`.agents/research/hex-console-stack-2026-12.md`.

## Objective

Port the approved design prototype into `crates/hex-ui`: a well-tested
library of light-DOM custom elements over server-rendered HTML, one
stylesheet in `@layer hex` whose tokens live in one file, a WebSocket
client and DOM morph for track T5, and a gallery page that shows every
component in every state and is itself tested. Replace the three bundle
logos with the new marks. Bar, from the source: "a well-tested library of
components", "high quality and good looking: a lean website that serves
power users", keyboard first.

## Scope

### In Scope

- Crate `crates/hex-ui` (`publish = false`, `dist = false`): the manifest
  `components.toml`, rust-embed structs over the built assets and the
  gallery fragments, `gallery_html`, a std-only gallery server example,
  the `CONTRACTS.md` generator, Rust tests for manifest, fixtures and
  budget.
- The front-end package inside the crate: TypeScript sources, CSS
  partials, gallery fragments, Playwright and axe tests, snapshot
  baselines, the three `css-theming` gate scripts.
- `taskfiles/web.taskfile.yml`, its include in `Taskfile.yml`,
  `.github/workflows/web-ci.yml`, one Verification line in `CLAUDE.md`.
- Track T4: the bundle logos and every reference to them.

### Out of Scope

- `crates/hex` (T2 is editing it): embedding `hex_ui::Assets` into `hex
  mcp`, the `/gallery` route of the real server, typed-view rendering,
  the directive parser and `hex lint` are T5's.
- Probe P-10 and every other `adr_0030` probe
  (`plan_hex_web_console_t5_probes.md`).
- The decision queue record (0032), undo and the reverse window (T6),
  the sessions page and session cards (0033, T7).
- Any change to the Python spine, any skill call site, any resync of
  `.claude/skills/`, any file under `.agents/design/`.
- Publishing, tagging, pushing, dispatching a workflow.

## Research

No new research. Inputs: `adr_0030` § 11 and § 4; the stack research
(rust-embed 8.14 with zstd and deterministic timestamps, Playwright
1.65 and `@axe-core/playwright` 4.14.1, a gallery page instead of
Playwright's removed component testing, light and dark as projects,
baselines from one pinned environment); the prototype's `notes.md`
(29 colour tokens as `light-dark()` pairs, 29 theme-independent
properties, the `data-s` state vocabulary, contrast already computed,
component inventory, keyboard map). Discover found: no Node tooling in
the repository; node 26.13.1 and npm 11.20.0 on this machine, no
Playwright browsers; Docker 29.10.0 present; `Cargo.toml` globs
`crates/*`; the `css-theming` gate scripts exist only as code blocks in
`css-theming-reference/gate.md`; `typescript-quality` loads on `.ts`
files only.

## Technical Approach

### Architecture Changes

```
crates/hex-ui/
├── Cargo.toml, src/lib.rs        manifest(), Assets, Gallery, gallery_html()
├── components.toml               directive → element map (C-3002), chrome list
├── examples/gallery.rs           std-only server, C-3083 headers, C-3092 line
├── examples/contracts.rs         CONTRACTS.md from components.toml + contracts/*.md
├── tests/{manifest,gallery_fixtures,budget}.rs
├── package.json, package-lock.json, tsconfig.json, eslint.config.js, playwright.config.ts
├── web/index.ts                  entry: defines every element
├── web/core/                     element base, actions, announce, keymap, socket, connection, morph, trusted, ulid, projection
├── web/elements/hex-*.ts         one module per element
├── web/parts/                    behaviour for typed-view parts (copy, tabs)
├── css/index.css                 imports, in layer order
├── css/{tokens,state,base,parts}.css, css/hex-*.css
├── gallery/shell.html, gallery/*.html   one fragment per family
├── e2e/fixtures.ts, e2e/*.spec.ts, e2e/__snapshots__/, e2e/fixtures/projection.json
├── scripts/{outside-layers,literal-colours,dark-parity}.mjs
└── assets/hex.js, assets/hex.css (built, committed), assets/glyphs.svg (source)
```

### Key Decisions

| Decision | Rationale |
|---|---|
| **Toolchain:** TypeScript sources type-checked by `tsc --noEmit` (strict), bundled by esbuild into one ES module `assets/hex.js` and one stylesheet `assets/hex.css`; npm with one `package-lock.json`. | C-3099 allows ≤ 8 requests; about 25 element and core modules served unbundled, or one CSS file per component, break it. esbuild is one native dev dependency with no plugin or config file; its CSS bundler inlines `@import`s into one file. `.ts` sources bring the `typescript-quality` rule, which never loads on `.js`. C-3094 says no bundler is *required*; a build step that leaves plain JavaScript on the page keeps its intent (no framework runtime). Rejected: plain modules checked with `checkJs` (request count, no rule coverage); Vite or Rollup (more dependencies, nothing gained). |
| **Rust build needs no Node:** the built `assets/hex.js` and `assets/hex.css` are committed; rust-embed reads `assets/`. `task web:verify` (integration and CI) rebuilds and fails on any diff; `task web:check` does not. Pipelines build locally but never commit `assets/hex.*` or `CONTRACTS.md`; the contract wave and the integration gate write them. | `cargo build` in `rust-ci` and the release has no Node. Ten pipelines writing one generated file would conflict at every merge. |
| **Gallery server before T5:** `cargo run -p hex-ui --example gallery` (std `TcpListener`, no new dependency) serves `/gallery` (and `/gallery?ws=1`, whose shell carries `data-ws` so a spec can mock the socket with `page.routeWebSocket`) and `/assets/<hash>/<file>` with the C-3083 headers, the Trusted Types CSP included, and prints `hex console: listening on http://127.0.0.1:<port>/` on stderr. T5 mounts `hex_ui::gallery_html` at `/gallery` in `hex mcp` and changes only the `webServer.command` line. | C-3098 tests run against the real binary, which T5 builds; this plan cannot edit `crates/hex` while T2 does. The stand-in enforces the same CSP, so a stray `innerHTML` fails now, not in T5. |
| **Gallery fragments are the server-HTML contract.** Each fragment is the exact markup the T5 renderer must emit for that element and state; `tests/gallery_fixtures.rs` checks every `hex-*` element and attribute in the fragments against `components.toml`. Live updates never template new structure on the client: events patch attributes and `textContent`, `record.changed` swaps server HTML blocks, and a new inbox row is cloned from a server-emitted `<template>`. | The elements upgrade server HTML (C-3094); without a fixed HTML shape the T5 renderer and this library drift. |
| **Tokens:** the prototype's names stay (`--bg`, `--ink`, `--brass`, …) in `css/tokens.css`, the only file with token values. Component hooks are `--hex-<component>-<prop>` with a `var()` fallback to a token. `data-theme` on the root forces a theme; otherwise `color-scheme: light dark` and `light-dark()` follow the system. | The owner's design keeps its names; a palette change is one edit of one file (S-106). |
| **Port, not copy:** the prototype's six `!important`, 42 inline `style=` and client-side DAG edge drawing are not ported. | C-3095, CSS-CAS-03, CSS-CAS-04; C-3016 forbids a client layout engine; CSP `style-src 'self'` blocks style attributes. |
| **DAG layout:** the server emits nodes as links in an ordered list with integer `data-col` and `data-row`, and an SVG edge layer in the same grid units; `hex-dag` maps the integers to grid placement through the CSSOM (CSP-safe). Without script, the list reads in topological order. | C-3016 (server layout, nodes are links, deterministic); the SVG allowlist of C-3084 forbids `href`, so node links cannot live inside the SVG. |
| **Snapshot runner:** the gallery server runs on the host (it needs Rust) and the pinned Playwright image reaches it with `docker run --network host`, with `HEX_UI_BASE_URL` replacing `webServer`. Native runs set `ignoreSnapshots`; CI's `browser` job runs on an Ubuntu runner, builds the server, then runs the image the same way. | The Playwright image has no Rust toolchain; building inside it would add a second pinned image. |
| **Shared looks first:** the prototype's pill, button, chip and `kbd` CSS is ported whole into `css/base.css` and `css/state.css` by the contract wave; element pipelines add behaviour and element-only rules. All baselines are regenerated once more at integration. | Ten pipelines use those looks; baselines taken against stubs would capture unstyled primitives. |
| **Unit tests stay pure:** `node --test` covers DOM-free logic only (ULIDs, key matching, backoff and sequence bookkeeping); everything touching the DOM is a Playwright test. | Node has no DOM, and a DOM shim (happy-dom, jsdom) cannot assert layers or focus faithfully (`css-theming` gate notes). |
| **Wave-1 independence:** the contract wave implements in full the small shared runtime every element calls: action delegation, `announce`, the key dispatcher, ULIDs, the in-page socket bus (`send`, `onEvent`, ack routing) and a minimal connection (open, send, receive). P1 then adds the protocol's hard parts (hello and subscriptions, sequence gaps, reconnect, close codes) and the morph. | Without it, P4–P8 cannot test `press`, `choose`, keys or acks until P1 and P2 merge. |
| **Keyboard:** C-3096 binds; the prototype's keys are added where they do not collide: `/` opens the palette, `t` cycles the theme, and in the inbox `j` `k` arrows, `1`–`9`, `a`, `x`, `f`, `Enter`. Not ported: `[` `]` (C-3096 gives `j` `k` on the DAG), `u` undo (T6), `g s`, `g c`, `g m` (sessions page is 0033's; gallery routes are not production views). Global keys are a table in `web/core/keymap.ts`; scoped keys are registered by their owning element through `bindKeys`. | Owner decision 1 (`a` accepts and confirms, `c` comments) is consistent with C-3096 and adopted; a later change is one table edit. |
| **Elapsed timers are static** (owner decision 6 pending). | WCAG 2.2.2; reversible in `hex-step` and `hex-record-header` alone. |
| **Snapshots:** baselines only from the pinned image `mcr.microsoft.com/playwright:v1.65.<patch>-noble` by digest, through `task web:snapshots`; CI compares in the same image. Behaviour and axe tests also run natively (`task web:test`). | C-3098; font rasterisation differs by platform. |
| **Browsers:** Chromium projects `light`, `dark`, `forced-colors`, `reduced-motion`. Firefox and WebKit are not in the matrix. | C-3098 names the projects; the console is a local tool on one machine. Named as a limit under Risks. |
| **Projection rules are this plan's.** `contracts/projection.md` states them and `e2e/fixtures/projection.json` holds input HTML with its expected projection text and offsets; T5's Rust projection must pass the same corpus. | C-3022 names the projection but not its text rules; the browser builds it first, so its rules are written where it is built. |
| **Dependencies, declared once by the contract wave.** Rust: `rust-embed` 8.14 (`compression`, `deterministic-timestamps`; `debug-embed` in tests), `serde`, `toml`; dev `zstd`. Node (dev only): `typescript`, `esbuild`, `eslint`, `typescript-eslint`, `@playwright/test` 1.65.x, `@axe-core/playwright` 4.14.1, `@types/node`. | `Cargo.lock` and `package-lock.json` are each written once; T2 also edits `Cargo.lock` (Risks). |

### Reconciliation of the prototype with the record

Every component of `notes.md` § Components is a directive's element, a
typed-view part (styled semantic HTML, no custom element), or chrome
(C-3006).

| Prototype component | Becomes | Note |
|---|---|---|
| Status pill | `::pill` → `hex-pill` | inline `:state[…]` is not in v1 (C-3001); the `data-s` map gains `done` and `info` (C-107) |
| Callout | `:::callout` → `hex-callout` | record kinds win: note→note, tip→ok, important→ask, warning→risk, caution→fail tone; `live` is not an authored kind |
| Choice group | `:::choice` + `::option` → `hex-choice`, `hex-option`; the open, proceeded, answered and expired states → `hex-decision` | |
| Approval gate | `::decision` → `hex-decision` | a gate is a decision record: awaiting → open, approved and rejected → answered; no `gate` directive |
| DAG node, edge, legend | `::dag` → `hex-dag` | `:::pipeline` becomes the `dag` leaf |
| Checklist (steps), inspector card | `::step` → `hex-step` | |
| Button | `::button` → `hex-button` (tones neutral, primary, danger); agent, ghost and icon-only are chrome variants | |
| (none) | `::diagram` → `hex-diagram`, and `hex-error` | prototype gap: styled from the DAG and caution-callout looks |
| Readouts, breadcrumb | parts of `hex-record-header` | `:::readouts` is derived, not authored; the breadcrumb is only here |
| Status bar, keyboard sheet, theme toggle, skip link | `hex-shell` | |
| Toast | `hex-status` (visible toast plus polite announcement); undo deferred to T6 | |
| Command palette | `hex-palette` | |
| Inbox row and tabs | `hex-inbox` (tabs are a part it uses) | |
| Comment anchor, thread, reply box, selection comment button | `hex-thread`, `hex-composer` | |
| Chips and badges, table, code block, checklist, deep-link anchor, keyboard hint, empty, loading, tabs | typed-view parts (`css/parts.css`, `web/parts/`) | inline `:step[…]`, `:branch[…]` stay out of v1 |
| Session card | not ported | the sessions page is the 0033 daemon's |

The record needs no new directive. It should add three lines to C-3006 at
its next amendment (reported, not written by this plan): the typed-view
parts list above, the toast as part of `hex-status`, and the mapping from
the `pill` enum to the wider `data-s` vocabulary.

### Probe P-10

P-10 (the leaf-directive pass) runs before this plan's contract wave as
pipeline Q1 of the probe plan `plan_hex_web_console_t5_probes.md`
(wave 1 there), which records its verdict in
`crates/hex/tests/probes/results/p-10.json`. This plan consumes the
verdict in one place, the `form` column of `components.toml`: `leaf` if P-10 passes, the fenced ` ```hex-<name> `
form if it fails. Only CW.5 (the Rust crate step) waits for it; no
element, stylesheet, fragment or browser test reads `form`, because
elements upgrade server HTML and never see Markdown, so a failed probe
changes one column and wastes nothing here.

## Constitution Deviations

Gate: `hex/DESIGN.md`. No new deviation. This plan ships nothing: the
crate is a library with `publish = false`, embedded by T5, whose binary
deviation the program plan records (`hex/DESIGN.md:80-82`, amended by
`adr_0029`). The Node toolchain is development-only and absent from every
published bundle.

## Component Contracts

IDs C-101 upward (T1 used C-001 to C-010). "Gallery" means the page
`/gallery` served by the gallery server; "both schemes" means the `light`
and `dark` projects. Global attributes, allowed on every element without a
manifest row: `id`, `class`, `role`, `hidden`, `tabindex="-1"`, `data-*`,
`aria-*`.

- **C-101 Manifest.** `crates/hex-ui/components.toml` holds `[[directive]]`
  entries for exactly the nine directives of C-3003, each with `name`,
  `form`, `element`, and `[[directive.attr]]` (`name`, `type` one of
  `string`, `enum`, `bool`, `int`, `id`, `step-ref`, `record-ref`,
  `queue-ref`, `values` for enums, `required`, `default`); `content_extra
  = ["hex-error"]`; `chrome` = the eight chrome elements of C-3006;
  `parts` = the part names of C-118; `[gallery] fragments` = the fragment
  file names in display order. `hex_ui::manifest() -> Result<&'static
  Manifest, ManifestError>`. Tests: names, elements and attributes equal
  the C-3003 table row by row (`form` is compared with the P-10 verdict,
  not hard-coded); an unknown `type` or a duplicate element fails with
  the entry name.
- **C-102 Embedded assets.** `hex_ui::Assets` embeds `assets/`
  (`hex.js`, `hex.css`, `glyphs.svg`), `hex_ui::Gallery` embeds
  `gallery/`. `hex_ui::asset_url(file) -> Option<String>` returns
  `/assets/<hash>/<file>`, hash = first 16 hex of rust-embed's SHA-256.
  `hex_ui::gallery_html(ws: bool) -> Result<String, GalleryError>`
  returns `shell.html` with the fragments inserted in `[gallery]` order,
  a section index built from their `g-` sections, asset links from
  `asset_url`, and `data-ws="/ws/v1"` on `hex-shell` only when `ws`. Every
  manifest element, chrome element and part needs a section
  `id="g-<name>"` in some fragment, else `GalleryError::Missing(<name>)`.
  Same input, same bytes. T5 mounts the same function.
- **C-103 Gallery server.** `cargo run -p hex-ui --example gallery` binds
  `127.0.0.1:0`, prints exactly `hex console: listening on
  http://127.0.0.1:<port>/` on stderr, serves `GET /gallery`, `GET
  /gallery?ws=1` and `GET /assets/<hash>/<file>`, 404 for anything else
  (the socket included), and sets the C-3083 headers on every response,
  the HTML CSP with `require-trusted-types-for 'script'; trusted-types
  hex-morph` included.
- **C-104 Build and checks.** `npm ci && npm run build` writes
  `assets/hex.js` (one ES2022 module, minified) and `assets/hex.css` (one
  file; every rule inside `@layer hex`); two builds are byte-identical.
  `task web:check` runs `tsc --noEmit`, `eslint --max-warnings 0`, `node
  --test` over `web/**/*.test.ts` and the three `css-theming` gate
  scripts on the built CSS. `task web:verify` adds the build-drift check
  (`git diff --exit-code` on `assets/hex.*` and `CONTRACTS.md` after
  rebuilding) and every Playwright project. `cargo build -p hex-ui
  --locked` succeeds with no `node` on `PATH`.
- **C-105 Element base and page context.** `HexElement extends
  HTMLElement`: `connectedCallback` runs `upgrade()` once per instance,
  so a second connect (a morph move) adds nothing; elements attach no
  listeners of their own. `registerAction(name, handler)` registers a
  handler that the single delegated `click`, `submit`, `keydown` and
  `input` listeners installed by `installDelegation(document)` call for
  `data-act="<name>"`. Page context: `hex-shell` carries `data-ws` (socket
  URL; absent means no socket) and `data-prefs` (the embedded C-3093
  preferences as JSON); the nearest ancestor `[data-path]` gives an
  action's `path`; `[data-topic][data-key][data-rev]` elements declare
  subscriptions. `send(type, data)` (C-108) marks the control
  `aria-busy` until its ack. Un-upgraded elements keep their layout
  (`:not(:defined)`); with JavaScript disabled every gallery section
  reads and every link works.
- **C-106 Tokens and theme.** `css/tokens.css` is the only file with
  colour literals (enforced by `literal-colours.mjs`); space, radius,
  font and duration values are tokens there too (checked by review).
  Every colour token is a `light-dark()` pair; `:root[data-theme=light|dark]`
  forces a scheme; a `forced-colors` block, a `prefers-contrast: more`
  block and a `prefers-reduced-motion` block exist. `literal-colours.mjs`,
  `dark-parity.mjs` and `outside-layers.mjs` pass on `assets/hex.css`, and
  each has been watched failing on a planted defect once.
- **C-107 State map and shared looks.** `css/state.css` maps every
  `data-s` value of `notes.md` § State vocabulary, plus `done` (as
  `merged`) and `info` (`--ink-2`, info glyph), to `--c` and a glyph.
  Every stateful element shows a glyph and a word; with no label the word
  is the state name. `css/base.css` holds the prototype's pill, button,
  chip and `kbd` looks in full.
- **C-108 Socket.** In-page bus (`web/core/socket.ts`):
  `send(type, data) -> id` (a ULID), `onEvent(type, fn)`, `onAck(id, fn)`
  with outcome `applied`, `not_applied` or `unknown` and an optional
  `error {class, retryable, message}`; every frame is parsed as `unknown`
  and narrowed; unknown fields and event types are ignored. Connection
  (`web/core/connection.ts`), C-3030 to C-3035 on the client: subprotocol
  `hex.console.v1`; after `welcome`, `hello` within 5 s with one
  subscription per `[data-rev]` and the ids of unacknowledged actions;
  events with `seq ≤ seq_head` dropped; a `seq` gap closes and reconnects
  with the last `rev` per topic; backoff with full jitter, base 250 ms,
  cap 10 s; close codes 4001, 4009 and 4010 do not reconnect and
  `announce` says why. Nothing is resent automatically: an unacknowledged
  action's control shows the outcome `hello` returns, and `not_applied`
  offers a resend.
- **C-109 Morph.** On `record.changed`, blocks are replaced by
  `data-block` key and reordered per `order`; on `record.removed` the page
  says the record is gone. A block holding focus, a non-collapsed
  selection or a dirty control (`value` differs from `defaultValue`, or
  `checked` from `defaultChecked`) is skipped and marked with an
  "updated" chip; the change applies on release (focus leaves the block
  and the selection collapses). Focus is restored by `data-key`. Server
  HTML reaches the DOM only through the `hex-morph` Trusted Types policy
  in `web/core/trusted.ts`; eslint forbids `innerHTML`, `outerHTML` and
  `insertAdjacentHTML` elsewhere.
- **C-110 Keyboard.** Global table in `web/core/keymap.ts`: Ctrl+K and
  Cmd+K palette, `/` palette, `?` key sheet, `g i` inbox, `g h` home, `n`
  next pending item (focus the next `[data-s=open]` or `[data-s=pending]`
  element after the focused one, wrapping), `t` theme, `Esc` close the
  topmost layer. CW.3 implements matching and dispatch; `hex-shell` (P2)
  registers the handlers `nav.inbox`, `nav.home`, `next.pending`,
  `theme.cycle`, `keys.show` and `layer.close`; the palette (P3) its own.
  `bindKeys(scope, entries)` registers scoped keys with a label: `j` `k`
  `Enter` on the DAG (P7), `c` on a selection (P8), the inbox keys (P9).
  Single keys, `/` included, act only outside text inputs; `g` sequences
  time out after 1 s; the `shortcuts` preference off disables every
  single-key and sequence binding but not Ctrl+K or `Esc` (WCAG 2.1.4).
  The `?` sheet, a native `<dialog>`, lists global and registered keys.
- **C-111 `hex-shell`.** Skip link as the first focusable element; top
  bar with `aria-current` on the active view; theme toggle cycling auto,
  light, dark (sets `data-theme`, sends `prefs.set` when a socket is
  open); status bar with connection state, counts and a needs-you link,
  updated from `session` events; `notice` events go to `announce`.
- **C-112 `hex-status`.** `aria-live="polite"`, `aria-atomic="true"`,
  empty in the initial HTML, outside every `data-block`.
  `announce(message)` (`web/core/announce.ts`) debounces 500 ms and
  writes its text. Visible toasts in tones ok, ask, live, fail stay at
  least 5 s and pause on hover or focus. A failed action is also shown on
  its control, never only in a toast.
- **C-113 `hex-palette`.** Ctrl+K, Cmd+K and `/` open a native `<dialog>`
  holding an APG combobox (`role="combobox"`, `aria-expanded`,
  `aria-controls`, `aria-activedescendant` over a `listbox`). Entries:
  the page's headings, pipelines, steps and decisions (`[id]` elements
  with a label), and the commands go to inbox, go home, cycle theme, show
  keys, toggle shortcuts. Filter: case-insensitive substring over label
  and id; prefix matches first, then document order; at most 50 shown.
  Arrows move, Enter follows, Esc closes and returns focus to the opener;
  no match shows the no-match state.
- **C-114 `hex-pill`.** Attribute `state` from the record's enum, label
  text; glyph and word from C-107; a pill with `data-step` updates its
  `data-s` from `plan.state`.
- **C-115 `hex-callout`.** `kind` note, tip, important, warning, caution
  (default note) in the tones of the reconciliation table; optional
  title; the icon is `aria-hidden`; not a live region.
- **C-116 `hex-error`.** No authored attributes; `data-line` holds the
  line number. Shows the source line, its number and one sentence;
  static, not `role="alert"`.
- **C-117 `hex-button`.** A native `<button>`; tones neutral, primary,
  danger, plus chrome variants agent, ghost and icon-only (which needs an
  accessible name); states pressed (`aria-pressed`), disabled, busy
  (`aria-busy`, spinner still under reduced motion), and the ack outcome.
  A press sends `press {path, control}`. Hit area at least 24 by 24 CSS
  px (`--hit` is 32, 44 on coarse pointers).
- **C-118 Typed-view parts.** `css/parts.css` styles prose, tables
  (right-aligned numbers, a `state` column of pills), code blocks (path
  caption, copy button, line gutter, diff rows marked `+` and `-` as well
  as by colour), GFM task lists (read-only), chips and badges (plain,
  linked, needs-you, count), the heading `#` copy-link shown on hover or
  focus, `kbd`, empty (with the next step) and loading (`role="status"`,
  naming what it reads), tabs. `web/parts/copy.ts` and `web/parts/tabs.ts`
  (APG tabs, arrow keys, Home, End) register their actions.
- **C-119 `hex-choice`, `hex-option`.** A `fieldset` with `legend`; radio
  inputs, checkboxes when `multiple`; the recommended option carries the
  word "recommended" as well as the brass mark; `1`–`n` pick while focus
  is inside; submit sends `choose {path, control, values}`; `applied`
  disables the group as answered, `not_applied` offers a resend, an
  `error` ack shows its message on the group.
- **C-120 `hex-decision`.** Upgrades server HTML for a decision record
  (stub until 0032; the gallery fixture uses the fields `id`, `state`,
  `question`, `options [{value, label, recommended}]`, `answer?`) in
  states open, proceeded (`a` confirms, `x` reverses), answered, expired
  (disabled); the prototype's approval gate maps awaiting → open,
  approved and rejected → answered. Sends `decision.answer {decision,
  option, note?}`. A `decision` event with its id patches `data-s` and
  the answer text, nothing else. An ack with class `policy` shows
  "ratify through hex-gate" and leaves the decision open. No undo.
- **C-121 `hex-dag`.** Upgrades the server shape of Key Decisions: nodes
  in states pending, active, merged, failed, parked (hatched), selected;
  edges done, feed, wait, block told apart by dash pattern; inline
  legend; the critical path marked by stroke and a text label; `j` `k`
  move through nodes in topological order and `Enter` opens one; a
  `plan.state` event patches node and edge `data-s`; the live node's glow
  and edge flow stop after 4 s and never run under reduced motion; under
  forced colours, nodes get real borders.
- **C-122 `hex-step`.** Step card: id, title, state pill, agent, tool on
  its own wrapping line, static elapsed time, `Covers` links, its
  checklist. `plan.state` patches its state and agent; `activity` events
  naming its step patch the tool line.
- **C-123 `hex-diagram`.** A `figure` with `figcaption` around the server
  SVG (`role="img"`, `aria-labelledby` the caption) and a `details`
  "diagram as text" listing the edges; node and edge looks shared with
  `hex-dag`.
- **C-124 `hex-thread`.** Anchor marks in states open, focused, resolved,
  and anchor states anchored, fuzzy (marked as approximate), orphaned
  (listed under its block or the record top); a margin thread in states
  open, your turn, agent reading, draft, resolved; resolve and reopen
  send `thread.resolve` and `thread.reopen`; `comment` and `thread.state`
  events append a message or patch the state, cloning server
  `<template>`s.
- **C-125 `hex-composer`.** A non-empty selection inside a `data-block`
  shows a floating "Comment" button; it or `c` opens the composer
  quoting the selection; the textarea is labelled; Ctrl+Enter sends
  `comment.create {path, rev, proj_version: 1, block, exact, prefix,
  suffix, start, end, body}` (prefix and suffix ≤ 32 UTF-16 code units,
  offsets per C-134), or `comment.reply {thread, body}` in a thread; a
  `conflict` ack keeps the draft and says the text changed.
- **C-126 `hex-inbox`.** Rows in states open, proceeded, answered,
  expired, selected; filter tabs with counts and `f` to cycle; `j` `k`
  and arrows move; in the detail, `1`–`9` pick, `a` accepts (confirms a
  proceeded one), `x` reverses, `Enter` sends; an empty state names the
  next step; withdraw and reassign send `inbox.withdraw` and
  `inbox.reassign`. An `inbox.item` event patches the row with its id or
  clones the server's row `<template>` and fills it by `textContent`.
- **C-127 `hex-record-header`.** Title, type pill, status pill, `Updated`
  or `Date`, breadcrumb, readouts (merged, active, failed, needs-you as a
  link to the inbox, elapsed) patched from `plan.state`.
- **C-128 `hex-activity`.** Agent and current-tool badge whose `data-s`
  and text update from `agent` and `activity` events by attribute patch;
  never announced through `hex-status`.
- **C-129 Gallery.** Every manifest element, chrome element and part has
  a section `id="g-<name>"` with one labelled, `id`-ed example per state
  of its contract. In both schemes: axe with tags `wcag2a, wcag2aa,
  wcag21a, wcag21aa, wcag22aa` reports empty `violations` and
  `incomplete`; a Tab walk reaches every control with a visible focus
  ring; no console error and no CSP violation; at most 8 requests, none
  off-origin.
- **C-130 Budget.** `tests/budget.rs` sums zstd-compressed embedded
  sizes: JavaScript ≤ 35 KB, CSS ≤ 20 KB, icons ≤ 8 KB, static total ≤
  100 KB; fonts are system stacks (0 bytes). The transferred-bytes and
  largest-plan HTML checks of C-3099 need the real server and belong to
  T5.
- **C-131 Test harness.** `playwright.config.ts` has projects `light`,
  `dark`, `forced-colors`, `reduced-motion`; `webServer` runs the gallery
  server and waits for the C-103 line, unless `HEX_UI_BASE_URL` is set;
  `ignoreSnapshots` is on unless `HEX_UI_CONTAINER=1`. `e2e/fixtures.ts`
  exports `expectAxeClean(page, scope)` with exactly the five tags,
  asserting `violations` and `incomplete` empty, `expectThemes(locator,
  name)`, which asserts a snapshot per scheme, and `mockSocket(page)`
  over `page.routeWebSocket`, which records client actions and sends
  server events. Snapshot paths are
  `e2e/__snapshots__/<spec file>/<name>-<project>.png`.
- **C-132 Contracts file.** `cargo run -p hex-ui --example contracts`
  writes `CONTRACTS.md`: one section per manifest element (its manifest
  rows as a table) and per chrome element, part family and the runtime
  (no table), each followed by its `contracts/<name>.md` prose
  (attributes, events, states, keys, ARIA); `--check` exits 1 on drift
  and 0 otherwise.
- **C-133 Bundle marks.** `hex/assets/hex.svg`, `nox/assets/nox.svg` and
  `assets/arcana.svg` hold the three new marks (paths unchanged, so
  `hex/publish.toml:19` and `nox/publish.toml:20` need no edit).
  `README.md:2` keeps its path and gets alt text describing the new mark.
  `hex/assets/hex.png` is re-rendered at 512 px from the new `hex.svg`,
  and `release-ocx.yml` passes it as `--logo` (the ocx package is titled
  "hex"). The flame renders that nothing references after that
  (`assets/arcana-{16,32,64,128,192,512}.png`, `assets/favicon.ico`,
  `nox/assets/nox.png`) are deleted; published artifacts hold copies of
  logo bytes, not paths, so no published artifact points at them.
  `README.md:83` is updated. The marks keep fixed fills: they are images
  on registry pages with no theme. The console's own copies, in
  `currentColor`, are symbols in `assets/glyphs.svg` (C-3095).
- **C-134 Projection.** `web/core/projection.ts` builds a block's
  projection: text nodes in document order under the `[data-block]`
  element, skipping subtrees marked `data-proj="skip"` (copy buttons,
  heading copy-links, chips the server adds, the "updated" chip); `br`
  yields `\n`; text is taken as in the DOM, with no whitespace collapsing;
  a record's projection joins blocks with `\n\n`; offsets are UTF-16 code
  units. `contracts/projection.md` states these rules and
  `e2e/fixtures/projection.json` lists cases (input HTML, expected text,
  a selection and its expected `start`, `end`, `prefix`, `suffix`),
  astral characters and nested lists included; T5's Rust projection
  must pass the same file.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-101 | A developer runs `task web:test`. | The gallery server starts, every behaviour and axe test passes in both schemes, the task exits 0. | A missing fragment fails `gallery_html` with the element name; an axe finding fails with rule id and target. |
| S-102 | A keyboard-only user walks the gallery. | Skip link first; Tab reaches every control with a visible ring; Ctrl+K opens the palette, `?` the key sheet, Esc closes either and focus returns to the opener. | With shortcuts off, single keys do nothing and Tab still reaches every control. |
| S-103 | The server pushes `record.changed` while the user types in a composer. | The composer's block is not replaced; it shows "updated"; the change applies on blur; focus lands on the same `data-key`. | A block that vanished from `order` is removed after release; focus moves to the nearest surviving block. |
| S-104 | The socket drops, then the server shuts down. | `hex-status` announces reconnecting; retries back off with jitter up to 10 s; close 4010 announces "console stopped" and no retry follows. | A `seq` gap reconnects with the last `rev` and gets `unchanged` snapshots. |
| S-105 | The user answers a choice. | `choose` is sent, the group is busy, the `applied` ack shows it answered. | `not_applied` offers a resend; a `policy` ack on a decision shows "ratify through hex-gate" and leaves it open. |
| S-106 | A maintainer changes one colour token in `css/tokens.css` and rebuilds. | Both schemes change; no other source file changes; the gate scripts pass; only snapshots showing that colour differ. | A literal colour added outside `tokens.css` fails `literal-colours.mjs`. |
| S-107 | A maintainer runs `task hex:verify` and `task publish -- --dry-run` after T4. | Both pass with the new marks; the README shows the new arcana mark. | A dangling logo path fails the dry run with the manifest path. |
| S-108 | A user with forced colours views the record and the DAG. | Nodes have real borders; pills, badges and icons use `CanvasText`; states keep their glyph and word. | |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| P1 | Covers C-108, C-109, S-103, S-104 (connection protocol, morph, Trusted Types policy) | `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/web/core/trusted.ts`, `crates/hex-ui/gallery/runtime.html`, `crates/hex-ui/e2e/runtime.spec.ts`, `crates/hex-ui/e2e/__snapshots__/runtime.spec.ts/`, `crates/hex-ui/contracts/runtime.md` | 1 | — | hard, review | merged |
| P2 | Covers C-110, C-111, C-112, S-102 (shell, global key handlers, status and toasts, key sheet) | `crates/hex-ui/web/core/announce.ts` and `crates/hex-ui/gallery/shell.html` (added in run 1: toasts and the live region share `hex-status`; the gallery page chrome is the shell's), `crates/hex-ui/web/elements/hex-shell.ts`, `crates/hex-ui/web/elements/hex-status.ts`, `crates/hex-ui/css/hex-shell.css`, `crates/hex-ui/css/hex-status.css`, `crates/hex-ui/gallery/hex-shell.html`, `crates/hex-ui/e2e/hex-shell.spec.ts`, `crates/hex-ui/e2e/hex-status.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-shell.spec.ts/`, `crates/hex-ui/e2e/__snapshots__/hex-status.spec.ts/`, `crates/hex-ui/contracts/hex-shell.md`, `crates/hex-ui/contracts/hex-status.md` | 1 | — |  | merged |
| P3 | Covers C-113, S-102 (palette) | `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/css/hex-palette.css`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/e2e/hex-palette.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-palette.spec.ts/`, `crates/hex-ui/contracts/hex-palette.md` | 2 | P2 |  | merged |
| P4 | Covers C-114, C-115, C-116, S-108 (pill, callout, error) | `crates/hex-ui/web/elements/hex-pill.ts`, `crates/hex-ui/web/elements/hex-callout.ts`, `crates/hex-ui/web/elements/hex-error.ts`, `crates/hex-ui/css/hex-pill.css`, `crates/hex-ui/css/hex-callout.css`, `crates/hex-ui/css/hex-error.css`, `crates/hex-ui/gallery/basics.html`, `crates/hex-ui/e2e/basics.spec.ts`, `crates/hex-ui/e2e/__snapshots__/basics.spec.ts/`, `crates/hex-ui/contracts/hex-pill.md`, `crates/hex-ui/contracts/hex-callout.md`, `crates/hex-ui/contracts/hex-error.md` | 1 | — |  | merged |
| P5 | Covers C-117, C-118 (button, typed-view parts) | `crates/hex-ui/web/elements/hex-button.ts`, `crates/hex-ui/web/parts/copy.ts`, `crates/hex-ui/web/parts/tabs.ts`, `crates/hex-ui/css/hex-button.css`, `crates/hex-ui/css/parts.css`, `crates/hex-ui/gallery/hex-button.html`, `crates/hex-ui/gallery/parts.html`, `crates/hex-ui/e2e/hex-button.spec.ts`, `crates/hex-ui/e2e/parts.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-button.spec.ts/`, `crates/hex-ui/e2e/__snapshots__/parts.spec.ts/`, `crates/hex-ui/contracts/hex-button.md`, `crates/hex-ui/contracts/parts.md` | 1 | — |  | merged |
| P6 | Covers C-119, C-120, S-105 (choice, option, decision) | `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/web/elements/hex-option.ts`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-choice.css`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/e2e/__snapshots__/choice.spec.ts/`, `crates/hex-ui/contracts/hex-choice.md`, `crates/hex-ui/contracts/hex-option.md`, `crates/hex-ui/contracts/hex-decision.md` | 1 | — |  | merged |
| P7 | Covers C-121, C-122, C-123, S-108 (DAG, step, diagram) | `crates/hex-ui/web/elements/hex-dag.ts`, `crates/hex-ui/web/elements/hex-step.ts`, `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/css/hex-dag.css`, `crates/hex-ui/css/hex-step.css`, `crates/hex-ui/css/hex-diagram.css`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`, `crates/hex-ui/e2e/__snapshots__/graph.spec.ts/`, `crates/hex-ui/contracts/hex-dag.md`, `crates/hex-ui/contracts/hex-step.md`, `crates/hex-ui/contracts/hex-diagram.md` | 1 | — |  | merged |
| P8 | Covers C-124, C-125, C-134 (threads, composer, projection) | `crates/hex-ui/web/core/projection.ts`, `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/css/hex-thread.css`, `crates/hex-ui/css/hex-composer.css`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`, `crates/hex-ui/e2e/fixtures/projection.json`, `crates/hex-ui/e2e/__snapshots__/comments.spec.ts/`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/contracts/hex-composer.md`, `crates/hex-ui/contracts/projection.md` | 1 | — | review | merged |
| P9 | Covers C-126 (inbox) | `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/css/hex-inbox.css`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/e2e/hex-inbox.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-inbox.spec.ts/`, `crates/hex-ui/contracts/hex-inbox.md` | 2 | P2, P4, P5, P6 |  | merged |
| P10 | Covers C-127, C-128 (record header, activity badge) | `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-activity.ts`, `crates/hex-ui/css/hex-record-header.css`, `crates/hex-ui/css/hex-activity.css`, `crates/hex-ui/gallery/header.html`, `crates/hex-ui/e2e/header.spec.ts`, `crates/hex-ui/e2e/__snapshots__/header.spec.ts/`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/contracts/hex-activity.md` | 2 | P4 |  | merged |
| P11 | Covers C-133, S-107 (track T4: bundle marks) | `hex/assets/hex.svg`, `hex/assets/hex.png`, `nox/assets/nox.svg`, `nox/assets/nox.png`, `assets/arcana.svg`, `assets/arcana-16.png`, `assets/arcana-32.png`, `assets/arcana-64.png`, `assets/arcana-128.png`, `assets/arcana-192.png`, `assets/arcana-512.png`, `assets/favicon.ico`, `README.md`, `.github/workflows/release-ocx.yml` | 1 | — | | merged |

```mermaid {title="T3 pipeline waves" desc="A contract wave comes first, then eight component pipelines run in parallel in wave 1 (socket, shell, pill, button, choice, DAG, threads, marks), with the palette and later pipelines after."}
graph TD
    W0["Contract wave: crate, manifest, toolchain, tokens, base element, stubs, harness"]
    subgraph W1["Wave 1 — 8 in parallel"]
        P1[P1 socket and morph]
        P2[P2 shell, status, keys]
        P4[P4 pill, callout, error]
        P5[P5 button and parts]
        P6[P6 choice and decision]
        P7[P7 DAG, step, diagram]
        P8[P8 threads and composer]
        P11[P11 bundle marks]
    end
    subgraph W2["Wave 2"]
        P3[P3 palette]
        P9[P9 inbox]
        P10[P10 record header, activity]
    end
    INT["Integration: build, budget, gallery, gates, ux-review"]
    W0 --> P1 & P2 & P4 & P5 & P6 & P7 & P8 & P11
    P2 --> P3
    P2 --> P9
    P5 --> P9
    P6 --> P9
    P4 --> P10
    P1 & P3 & P7 & P8 & P9 & P10 & P11 --> INT
```

**Critical path:** P2 → P9 (after the contract wave; P1 is the longest
wave-1 chain and runs beside it)

**Shippable after wave:** 2 — with the integration gate, `crates/hex-ui`
holds every element of C-3006 in a tested gallery, inside the budget, and
T5 can embed `hex_ui::Assets` and mount `gallery_html`; the bundles carry
the new marks from wave 1.

**Parallelization justification:** eleven pipelines on disjoint files;
wave 1 is capped at the run's width of 8. P3, P9 and P10 are the ones
that consume another pipeline's behaviour (the key dispatcher, tabs and
decision looks, pills), so they wait.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits the shared runtime,
> stubs, the harness and skeleton specs; inside each step the work is
> Specify → Implement. Tests are written from this plan's contracts
> before implementation. **Step feedback** is the only inner check: a
> step runs the tests it wrote or touched once, with the narrowest
> command. Steps follow the installed `typescript-quality`,
> `typescript-packaging`, `css-theming`, `ux-quality`, `rust-quality`,
> `rust-cargo` and `code-docs` rules. Every pipeline builds `assets/hex.*`
> and `CONTRACTS.md` locally and never commits them. Every component
> pipeline ends with a close step: its unit tests, its axe run in both
> schemes and its snapshots in both schemes, with baselines only from
> `task web:snapshots` (host server, pinned image).

### Contract wave

- [x] **CW.1 Toolchain and harness:** the Node package, configs, tasks and CI.
  - Files: `crates/hex-ui/package.json`, `crates/hex-ui/package-lock.json`, `crates/hex-ui/tsconfig.json`, `crates/hex-ui/eslint.config.js`, `crates/hex-ui/playwright.config.ts`, `crates/hex-ui/.gitignore`, `crates/hex-ui/e2e/fixtures.ts`, `crates/hex-ui/scripts/outside-layers.mjs`, `crates/hex-ui/scripts/literal-colours.mjs`, `crates/hex-ui/scripts/dark-parity.mjs`, `taskfiles/web.taskfile.yml`, `Taskfile.yml`, `.github/workflows/web-ci.yml`, `CLAUDE.md`
  - `package.json`: `private`, `"type": "module"`, `engines` and
    `devEngines` naming Node ≥ 24 (TS-PKG-10), scripts `build` (two
    esbuild CLI calls), `check`, `test:unit`, `test:e2e`, each resolving
    to a config that exists (TS-PKG-14). `tsconfig.json`: the bundled-app
    row of `typescript-packaging` (`moduleResolution` `bundler`,
    `noEmit`, `strict`, `noUncheckedIndexedAccess`,
    `erasableSyntaxOnly` so `node --test` strips types, `lib` DOM).
    eslint: `typescript-eslint` `strictTypeChecked` with
    `projectService`, `no-floating-promises`, and
    `no-restricted-properties` on the three HTML sinks outside
    `web/core/trusted.ts`; prove each fires once on a planted line
    (TS-GATE-01). Extract the three gate scripts verbatim from
    `.claude/skills/css-theming-reference/gate.md`. `playwright.config.ts`
    and `e2e/fixtures.ts` per C-131. Tasks: `web:install` (`npm ci`,
    `npx playwright install chromium`), `web:build`, `web:check`,
    `web:test` (native, snapshots ignored), `web:snapshots` and
    `web:test:container` (start the gallery server on the host, then
    `docker run --network host` on the digest-pinned image with
    `HEX_UI_CONTAINER=1` and `HEX_UI_BASE_URL`), `web:verify` (check,
    drift, container run). `web-ci.yml`: path filter `crates/hex-ui/**`,
    `taskfiles/web.taskfile.yml` and itself; jobs `check` (Node pinned to
    a literal version) and `browser` (Rust toolchain, then
    `task web:test:container`); top-level `permissions: {}`, every
    `uses:` pinned to a full SHA, as `rust-ci.yml` does. `CLAUDE.md`
    Verification gets `task web:verify`.
  - Covers: C-104, C-131, S-101
- [x] **CW.2 Tokens, state map, shared looks, glyphs.**
  - Files: `crates/hex-ui/css/index.css`, `crates/hex-ui/css/tokens.css`, `crates/hex-ui/css/state.css`, `crates/hex-ui/css/base.css`, `crates/hex-ui/assets/glyphs.svg`
  - Port every token of `notes.md` § Tokens with its exact value into
    `tokens.css`; `state.css` per C-107; `base.css` holds the reset,
    typography, panel primitives, focus ring, `.sr-only`,
    `:not(:defined)` rules, the pill, button, chip and `kbd` looks, and
    the forced-colors, contrast and motion blocks. Every partial wraps
    its rules in `@layer hex`. `index.css` imports, in this order:
    `tokens`, `state`, `base`, `parts`, `hex-shell`, `hex-status`,
    `hex-palette`, `hex-pill`, `hex-callout`, `hex-error`, `hex-button`,
    `hex-choice`, `hex-decision`, `hex-dag`, `hex-step`, `hex-diagram`,
    `hex-thread`, `hex-composer`, `hex-inbox`, `hex-record-header`,
    `hex-activity`. `glyphs.svg` is the prototype's symbol sprite plus
    the three marks, all in `currentColor`, each with an `id`. Watch each
    gate script fail once on a planted defect (CSS-GATE-02), and change
    one colour token to see both schemes follow (S-106); both checks run
    once CW.3 has created the stub partials `index.css` imports.
  - Covers: C-106, C-107, S-106
- [x] **CW.3 Shared runtime and stubs.**
  - Files: `crates/hex-ui/web/index.ts`, `crates/hex-ui/web/core/element.ts`, `crates/hex-ui/web/core/actions.ts`, `crates/hex-ui/web/core/announce.ts`, `crates/hex-ui/web/core/keymap.ts`, `crates/hex-ui/web/core/keymap.test.ts`, `crates/hex-ui/web/core/ulid.ts`, `crates/hex-ui/web/core/ulid.test.ts`, `crates/hex-ui/web/core/socket.ts`, `crates/hex-ui/web/core/socket.test.ts`, `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/web/core/trusted.ts`, `crates/hex-ui/contracts/runtime.md`, `crates/hex-ui/web/elements/hex-shell.ts`, `crates/hex-ui/web/elements/hex-status.ts`, `crates/hex-ui/css/hex-shell.css`, `crates/hex-ui/css/hex-status.css`, `crates/hex-ui/contracts/hex-shell.md`, `crates/hex-ui/contracts/hex-status.md`, `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/css/hex-palette.css`, `crates/hex-ui/contracts/hex-palette.md`, `crates/hex-ui/web/elements/hex-pill.ts`, `crates/hex-ui/web/elements/hex-callout.ts`, `crates/hex-ui/web/elements/hex-error.ts`, `crates/hex-ui/css/hex-pill.css`, `crates/hex-ui/css/hex-callout.css`, `crates/hex-ui/css/hex-error.css`, `crates/hex-ui/contracts/hex-pill.md`, `crates/hex-ui/contracts/hex-callout.md`, `crates/hex-ui/contracts/hex-error.md`, `crates/hex-ui/web/elements/hex-button.ts`, `crates/hex-ui/web/parts/copy.ts`, `crates/hex-ui/web/parts/tabs.ts`, `crates/hex-ui/css/hex-button.css`, `crates/hex-ui/css/parts.css`, `crates/hex-ui/contracts/hex-button.md`, `crates/hex-ui/contracts/parts.md`, `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/web/elements/hex-option.ts`, `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-choice.css`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/contracts/hex-choice.md`, `crates/hex-ui/contracts/hex-option.md`, `crates/hex-ui/contracts/hex-decision.md`, `crates/hex-ui/web/elements/hex-dag.ts`, `crates/hex-ui/web/elements/hex-step.ts`, `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/css/hex-dag.css`, `crates/hex-ui/css/hex-step.css`, `crates/hex-ui/css/hex-diagram.css`, `crates/hex-ui/contracts/hex-dag.md`, `crates/hex-ui/contracts/hex-step.md`, `crates/hex-ui/contracts/hex-diagram.md`, `crates/hex-ui/web/core/projection.ts`, `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/css/hex-thread.css`, `crates/hex-ui/css/hex-composer.css`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/contracts/hex-composer.md`, `crates/hex-ui/contracts/projection.md`, `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/css/hex-inbox.css`, `crates/hex-ui/contracts/hex-inbox.md`, `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-activity.ts`, `crates/hex-ui/css/hex-record-header.css`, `crates/hex-ui/css/hex-activity.css`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/contracts/hex-activity.md`
  - Implemented in full: C-105 (`element.ts`, `actions.ts` with
    `installDelegation`), `announce` of C-112, the global table and
    `bindKeys` of C-110 with a pure key-matching function, ULIDs, the
    bus of C-108 (`send`, `onEvent`, `onAck`, narrowing) over a minimal
    `connection.ts` that opens `data-ws`, sends and receives JSON, with
    no hello, sequence or reconnect logic. `node --test` covers key
    matching, ULID shape and ordering, and the bus's narrowing and ack
    routing on plain objects. `index.ts` defines every element, then
    calls `installDelegation(document)`, `startConnection()` and
    `installMorph()`; until P1 fills them in, the last two do only the
    minimal work (`startConnection` opens the minimal connection when
    `data-ws` is present, `installMorph` is a no-op). Every other module of the Parallelization
    table is a stub exporting its signatures that throws "not
    implemented" when called (`trustedHtml`, `projection`); every element a
    stub class extending `HexElement`, registered by `index.ts`; each
    listed CSS partial and `contracts/<name>.md` exists with a heading.
    The contract wave creates these files; the pipeline that lists them
    owns them.
  - Covers: C-105, C-108, C-110, C-112
- [x] **CW.4 Gallery shell, fragment stubs, skeleton specs, first build.**
  - Files: `crates/hex-ui/gallery/shell.html`, `crates/hex-ui/e2e/core.spec.ts`, `crates/hex-ui/e2e/gallery.spec.ts`, `crates/hex-ui/e2e/budget.spec.ts`, `crates/hex-ui/assets/hex.js`, `crates/hex-ui/assets/hex.css`, `crates/hex-ui/gallery/runtime.html`, `crates/hex-ui/e2e/runtime.spec.ts`, `crates/hex-ui/gallery/hex-shell.html`, `crates/hex-ui/e2e/hex-shell.spec.ts`, `crates/hex-ui/e2e/hex-status.spec.ts`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/e2e/hex-palette.spec.ts`, `crates/hex-ui/gallery/basics.html`, `crates/hex-ui/e2e/basics.spec.ts`, `crates/hex-ui/gallery/hex-button.html`, `crates/hex-ui/gallery/parts.html`, `crates/hex-ui/e2e/hex-button.spec.ts`, `crates/hex-ui/e2e/parts.spec.ts`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`, `crates/hex-ui/e2e/fixtures/projection.json`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/e2e/hex-inbox.spec.ts`, `crates/hex-ui/gallery/header.html`, `crates/hex-ui/e2e/header.spec.ts`
  - `shell.html` is the page frame with the theme toggle and an index
    slot. Each listed fragment holds one `g-<name>` section per element
    or part its pipeline owns (`hex-shell.html` holds `hex-shell` and
    `hex-status`, `choice.html` holds `hex-choice` and `hex-option`,
    `parts.html` one section per part), so `gallery_html` succeeds. Each
    pipeline spec holds one `test.fixme` per behaviour its contract
    names. `shell.html` contains `<hex-shell>` and, outside every
    `data-block`, `<hex-status>`. `core.spec.ts` is written in full and
    marked `test.fixme` until CW.5 provides the gallery server: idempotent upgrade,
    delegation, `send` marking `aria-busy` until a mocked ack,
    `announce`, and every section readable with JavaScript disabled.
    `gallery.spec.ts` (C-129) and `budget.spec.ts` (request count, no
    off-origin) are written in full and marked `test.fixme` until
    integration. Build once and commit `assets/hex.*`.
  - Covers: C-105, C-129
- [x] **CW.5 Rust crate:** manifest, embeds, gallery server, contracts generator. Waits for the P-10 verdict.
  - Files: `crates/hex-ui/e2e/core.spec.ts`, `crates/hex-ui/Cargo.toml`, `Cargo.lock`, `deny.toml`, `crates/hex-ui/src/lib.rs`, `crates/hex-ui/components.toml`, `crates/hex-ui/examples/gallery.rs`, `crates/hex-ui/examples/contracts.rs`, `crates/hex-ui/tests/manifest.rs`, `crates/hex-ui/tests/gallery_fixtures.rs`, `crates/hex-ui/tests/budget.rs`, `crates/hex-ui/CONTRACTS.md`
  - `[lints] workspace = true`, `publish = false`,
    `[package.metadata.dist] dist = false`. `components.toml` complete
    per C-101, `form` from `crates/hex/tests/probes/results/p-10.json`.
    `lib.rs` implements C-101 and C-102 in full (small, pinned by
    contract); the two examples implement C-103 and C-132. Tests: C-101
    table equality; C-102 missing-section error and determinism;
    `gallery_fixtures.rs` checks every `hex-*` tag in `gallery/*.html`
    is known, and every non-global attribute of a directive element
    against the manifest; `budget.rs` implements C-130. Generate and
    commit `CONTRACTS.md`. Remove the `test.fixme` from `core.spec.ts`
    and see it pass. `deny.toml` changes only if a new licence
    needs admitting.
  - Covers: C-101, C-102, C-103, C-130, C-132

Check, once CW.5 is done: `task web:check`, `cargo nextest run -p hex-ui --locked` and
`cargo clippy -p hex-ui --all-targets --locked -- -D warnings` pass;
`task web:test` passes `core.spec.ts` and reports every other spec as
fixme.

### Pipeline steps

- [x] **Step P1.1:** Connection protocol: `connection.test.ts` on a fake
  socket and clock (`hello` within 5 s with subscriptions from
  `[data-rev]` and pending ids, `seq_head` drop, gap reconnect with the
  last `rev`, full-jitter backoff bounds, terminal codes, no automatic
  resend), then implement. Every timer carries a deadline or an abort
  (TS-ASYNC-04).
  - Files: `crates/hex-ui/web/core/connection.ts`, `crates/hex-ui/web/core/connection.test.ts`
  - Covers: C-108, S-104
- [x] **Step P1.2:** Trusted Types policy and morph: `runtime.html` holds
  keyed blocks with a focused input, a selection and a dirty textarea;
  `runtime.spec.ts` drives `record.changed` and `record.removed` through
  `mockSocket` on `/gallery?ws=1` and asserts C-109 and S-103, with zero
  CSP violations; then implement.
  - Files: `crates/hex-ui/web/core/trusted.ts`, `crates/hex-ui/web/core/morph.ts`, `crates/hex-ui/gallery/runtime.html`, `crates/hex-ui/e2e/runtime.spec.ts`
  - Covers: C-109, S-103
- [x] **Step P1.3:** Close: reconnect and terminal-code cases in the
  browser; axe on the runtime section in both schemes; snapshots of the
  "updated" chip and connection states; `contracts/runtime.md`.
  - Files: `crates/hex-ui/e2e/runtime.spec.ts`, `crates/hex-ui/e2e/__snapshots__/runtime.spec.ts/`, `crates/hex-ui/contracts/runtime.md`
  - Covers: C-108, C-109, S-104
- [x] **Step P2.1:** `hex-shell`: skip link, top bar, theme toggle and
  `prefs.set`, status bar from `session` events, `notice` to
  `announce`, the global key handlers of C-110 and the `?` key sheet;
  spec first, then element and CSS.
  - Files: `crates/hex-ui/web/elements/hex-shell.ts`, `crates/hex-ui/css/hex-shell.css`, `crates/hex-ui/gallery/hex-shell.html`, `crates/hex-ui/e2e/hex-shell.spec.ts`
  - Covers: C-110, C-111, S-102
- [x] **Step P2.2:** `hex-status` toasts: spec first (region empty
  initially, tones, ≥ 5 s, hover and focus pause, a failed action also
  marked on its control), then element and CSS.
  - Files: `crates/hex-ui/web/elements/hex-status.ts`, `crates/hex-ui/css/hex-status.css`, `crates/hex-ui/gallery/hex-shell.html`, `crates/hex-ui/e2e/hex-status.spec.ts`
  - Covers: C-112
- [x] **Step P2.3:** Close: axe both schemes, a Tab walk with shortcuts on
  and off, snapshots of shell, key sheet and toasts, contracts prose.
  - Files: `crates/hex-ui/e2e/hex-shell.spec.ts`, `crates/hex-ui/e2e/hex-status.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-shell.spec.ts/`, `crates/hex-ui/e2e/__snapshots__/hex-status.spec.ts/`, `crates/hex-ui/contracts/hex-shell.md`, `crates/hex-ui/contracts/hex-status.md`
  - Covers: C-110, C-111, C-112, S-102
- [x] **Step P3.1:** `hex-palette`: spec first from the APG combobox keys
  and C-113 (entries, commands, filter order, 50 cap, focus return),
  then element, CSS and gallery states (query, results, selected, no
  match).
  - Files: `crates/hex-ui/web/elements/hex-palette.ts`, `crates/hex-ui/css/hex-palette.css`, `crates/hex-ui/gallery/hex-palette.html`, `crates/hex-ui/e2e/hex-palette.spec.ts`
  - Covers: C-113, S-102
- [x] **Step P3.2:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/hex-palette.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-palette.spec.ts/`, `crates/hex-ui/contracts/hex-palette.md`
  - Covers: C-113
- [x] **Step P4.1:** `hex-pill`, `hex-callout`, `hex-error`: specs first
  (every state and kind shows glyph and word, the state-name fallback,
  a `plan.state` patch, the forced-colors project), then elements, CSS
  and gallery states.
  - Files: `crates/hex-ui/web/elements/hex-pill.ts`, `crates/hex-ui/web/elements/hex-callout.ts`, `crates/hex-ui/web/elements/hex-error.ts`, `crates/hex-ui/css/hex-pill.css`, `crates/hex-ui/css/hex-callout.css`, `crates/hex-ui/css/hex-error.css`, `crates/hex-ui/gallery/basics.html`, `crates/hex-ui/e2e/basics.spec.ts`
  - Covers: C-114, C-115, C-116, S-108
- [x] **Step P4.2:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/basics.spec.ts`, `crates/hex-ui/e2e/__snapshots__/basics.spec.ts/`, `crates/hex-ui/contracts/hex-pill.md`, `crates/hex-ui/contracts/hex-callout.md`, `crates/hex-ui/contracts/hex-error.md`
  - Covers: C-114, C-115, C-116
- [x] **Step P5.1:** `hex-button`: spec first (tones, pressed, disabled,
  busy, ack outcome, accessible name of icon-only, 24 px hit box), then
  element and CSS.
  - Files: `crates/hex-ui/web/elements/hex-button.ts`, `crates/hex-ui/css/hex-button.css`, `crates/hex-ui/gallery/hex-button.html`, `crates/hex-ui/e2e/hex-button.spec.ts`
  - Covers: C-117
- [x] **Step P5.2:** Reading parts: prose, tables, code blocks with the
  copy action, task lists, the heading copy-link; spec first (copy
  action, diff rows marked without colour), then CSS, `copy.ts` and
  gallery sections.
  - Files: `crates/hex-ui/css/parts.css`, `crates/hex-ui/web/parts/copy.ts`, `crates/hex-ui/gallery/parts.html`, `crates/hex-ui/e2e/parts.spec.ts`
  - Covers: C-118
- [x] **Step P5.3:** Control parts: tabs, chips and badges, `kbd`, empty
  and loading; spec first (APG tabs keys, loading region text), then
  CSS, `tabs.ts` and gallery sections.
  - Files: `crates/hex-ui/css/parts.css`, `crates/hex-ui/web/parts/tabs.ts`, `crates/hex-ui/gallery/parts.html`, `crates/hex-ui/e2e/parts.spec.ts`
  - Covers: C-118
- [x] **Step P5.4:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/hex-button.spec.ts`, `crates/hex-ui/e2e/parts.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-button.spec.ts/`, `crates/hex-ui/e2e/__snapshots__/parts.spec.ts/`, `crates/hex-ui/contracts/hex-button.md`, `crates/hex-ui/contracts/parts.md`
  - Covers: C-117, C-118
- [x] **Step P6.1:** `hex-choice` and `hex-option`: spec first (single
  and multiple, recommended word, `1`–`n`, `choose` payload through
  `mockSocket`, each ack outcome), then elements and CSS.
  - Files: `crates/hex-ui/web/elements/hex-choice.ts`, `crates/hex-ui/web/elements/hex-option.ts`, `crates/hex-ui/css/hex-choice.css`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-119, S-105
- [x] **Step P6.2:** `hex-decision` on the stub record: spec first (four
  states, gate mapping, `a`, `x`, `decision.answer`, a `decision` event
  patch, `policy` ack), then element, CSS and gallery states.
  - Files: `crates/hex-ui/web/elements/hex-decision.ts`, `crates/hex-ui/css/hex-decision.css`, `crates/hex-ui/gallery/choice.html`, `crates/hex-ui/e2e/choice.spec.ts`
  - Covers: C-120, S-105
- [x] **Step P6.3:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/choice.spec.ts`, `crates/hex-ui/e2e/__snapshots__/choice.spec.ts/`, `crates/hex-ui/contracts/hex-choice.md`, `crates/hex-ui/contracts/hex-option.md`, `crates/hex-ui/contracts/hex-decision.md`
  - Covers: C-119, C-120
- [x] **Step P7.1:** `hex-dag`: write the gallery DAG in the server shape
  of Key Decisions (about 8 nodes, every node state and edge kind, a
  critical path); spec first (`j` `k` order, Enter, a `plan.state`
  patch, motion stops by 4 s, none under reduced motion, list reading
  without script, forced-colors borders); then element and CSS.
  - Files: `crates/hex-ui/web/elements/hex-dag.ts`, `crates/hex-ui/css/hex-dag.css`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`
  - Covers: C-121, S-108
- [x] **Step P7.2:** `hex-step` and `hex-diagram`: specs first (step
  patches from `plan.state` and `activity`; diagram text alternative),
  then elements, CSS and gallery states.
  - Files: `crates/hex-ui/web/elements/hex-step.ts`, `crates/hex-ui/web/elements/hex-diagram.ts`, `crates/hex-ui/css/hex-step.css`, `crates/hex-ui/css/hex-diagram.css`, `crates/hex-ui/gallery/graph.html`, `crates/hex-ui/e2e/graph.spec.ts`
  - Covers: C-122, C-123
- [x] **Step P7.3:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/graph.spec.ts`, `crates/hex-ui/e2e/__snapshots__/graph.spec.ts/`, `crates/hex-ui/contracts/hex-dag.md`, `crates/hex-ui/contracts/hex-step.md`, `crates/hex-ui/contracts/hex-diagram.md`
  - Covers: C-121, C-122, C-123
- [x] **Step P8.1:** Projection: write `contracts/projection.md` and the
  corpus `projection.json` from C-134; a browser spec runs every case;
  then implement `projection.ts`.
  - Files: `crates/hex-ui/web/core/projection.ts`, `crates/hex-ui/contracts/projection.md`, `crates/hex-ui/e2e/fixtures/projection.json`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-134
- [x] **Step P8.2:** `hex-thread` and `hex-composer`: spec first (anchor
  and anchor-state looks, thread states, the selection button and `c`,
  Ctrl+Enter payloads with `body`, `conflict` keeps the draft, `comment`
  and `thread.state` events), then elements, CSS and gallery states.
  - Files: `crates/hex-ui/web/elements/hex-thread.ts`, `crates/hex-ui/web/elements/hex-composer.ts`, `crates/hex-ui/css/hex-thread.css`, `crates/hex-ui/css/hex-composer.css`, `crates/hex-ui/gallery/comments.html`, `crates/hex-ui/e2e/comments.spec.ts`
  - Covers: C-124, C-125
- [x] **Step P8.3:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/comments.spec.ts`, `crates/hex-ui/e2e/__snapshots__/comments.spec.ts/`, `crates/hex-ui/contracts/hex-thread.md`, `crates/hex-ui/contracts/hex-composer.md`
  - Covers: C-124, C-125, C-134
- [x] **Step P9.1:** `hex-inbox`: spec first (row states, tabs with
  counts, `f`, `j` `k`, `1`–`9`, `a`, `x`, `Enter`, empty state,
  withdraw and reassign payloads, an `inbox.item` patch and a row cloned
  from the `<template>`), then element, CSS and gallery, composing
  `hex-decision` and the tabs part.
  - Files: `crates/hex-ui/web/elements/hex-inbox.ts`, `crates/hex-ui/css/hex-inbox.css`, `crates/hex-ui/gallery/hex-inbox.html`, `crates/hex-ui/e2e/hex-inbox.spec.ts`
  - Covers: C-126
- [x] **Step P9.2:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/hex-inbox.spec.ts`, `crates/hex-ui/e2e/__snapshots__/hex-inbox.spec.ts/`, `crates/hex-ui/contracts/hex-inbox.md`
  - Covers: C-126
- [x] **Step P10.1:** `hex-record-header` and `hex-activity`: specs first
  (readouts and their `plan.state` patch, needs-you link, `agent` and
  `activity` patches with nothing announced), then elements, CSS and
  gallery.
  - Files: `crates/hex-ui/web/elements/hex-record-header.ts`, `crates/hex-ui/web/elements/hex-activity.ts`, `crates/hex-ui/css/hex-record-header.css`, `crates/hex-ui/css/hex-activity.css`, `crates/hex-ui/gallery/header.html`, `crates/hex-ui/e2e/header.spec.ts`
  - Covers: C-127, C-128
- [x] **Step P10.2:** Close: axe both schemes, snapshots, contracts prose.
  - Files: `crates/hex-ui/e2e/header.spec.ts`, `crates/hex-ui/e2e/__snapshots__/header.spec.ts/`, `crates/hex-ui/contracts/hex-record-header.md`, `crates/hex-ui/contracts/hex-activity.md`
  - Covers: C-127, C-128
- [x] **Step P11.1:** Copy the three marks from
  `.agents/design/hex-web-console/icons/` over the bundle SVGs; render
  `hex/assets/hex.png` at 512 by 512 with a transparent background
  through the contract wave's Playwright Chromium from a scratch script
  (not committed; the command goes in the commit body); point
  `release-ocx.yml`'s `--logo` at it; delete the flame renders C-133
  lists; update the alt text at `README.md:2` and the line at
  `README.md:83`. Then `grep -rn` for every deleted path over the tree
  (excluding `.git` and `.agents/worktrees`) and fix any hit. Prove with
  `task hex:verify`, `task publish -- --dry-run` and `actionlint` (or a
  YAML parse) on `release-ocx.yml`.
  - Files: `hex/assets/hex.svg`, `hex/assets/hex.png`, `nox/assets/nox.svg`, `nox/assets/nox.png`, `assets/arcana.svg`, `assets/arcana-16.png`, `assets/arcana-32.png`, `assets/arcana-64.png`, `assets/arcana-128.png`, `assets/arcana-192.png`, `assets/arcana-512.png`, `assets/favicon.ico`, `README.md`, `.github/workflows/release-ocx.yml`
  - Covers: C-133, S-107

### Integration and review

- [ ] All pipelines merged; `Cargo.lock` and `package-lock.json` are
  unchanged since the contract wave.
- [ ] Remove the `test.fixme` marks from `gallery.spec.ts` and
  `budget.spec.ts`; build once and commit `crates/hex-ui/assets/hex.js`,
  `crates/hex-ui/assets/hex.css` and the regenerated `CONTRACTS.md`.
- [ ] Regenerate every baseline with `task web:snapshots` and review the
  image diff once for the whole gallery.
- [ ] Integration gate: `task web:verify` (drift, behaviour, axe,
  snapshots in the pinned image, `gallery.spec.ts`, `budget.spec.ts`),
  `cargo nextest run -p hex-ui --locked` (budget C-130), `task
  rust:verify`, `task hex:verify`, `task publish -- --dry-run`. The
  `ux-quality` rendered check `ui-matrix.mjs` (reflow, zoom, schemes,
  forced colours, reduced motion, Tab walks) runs on `/gallery`, with
  every step listed under `ran:` or `did not run:` (UX-VERIFY-01).
  Covers S-101.
- [ ] `/ux-review` on `/gallery`: findings fixed in the owning pipeline's
  files, or listed as deferred with their evidence class.
- [ ] `/hex-review` over the landed range.
- [ ] Documentation: `CLAUDE.md` Verification (CW.1). No published page
  changes.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---|---|---|
| rust-embed | 8.14 (`compression`, `deterministic-timestamps`; `debug-embed` in tests) | embed assets and gallery |
| serde, toml | current stable | parse `components.toml` |
| zstd (dev) | current stable | budget test |
| typescript | current stable | type check |
| esbuild | current stable, exact pin | bundle JS and CSS |
| eslint, typescript-eslint | current stable | type-aware lint |
| @playwright/test | 1.65.x, exact pin | behaviour and snapshot tests |
| @axe-core/playwright | 4.14.1 | accessibility checks |

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| Playwright Chromium | Needed | `npx playwright install chromium` in CW.1, about 150 MB |
| Playwright Docker image | Needed | pulled by digest for snapshots |
| npm registry | Needed | `npm ci` |
| GitHub Actions | Available | `web-ci.yml` runs on the next push |

## Rollback Plan

1. `crates/hex-ui`, `taskfiles/web.taskfile.yml` and `web-ci.yml` are new:
   revert their merge commits; revert the `Taskfile.yml` include and the
   `CLAUDE.md` line.
2. T4 is one pipeline: reverting P11's merge restores the flame marks and
   renders, for instance if the owner rejects the marks (design decision 5).
3. Verify: `task rust:verify`, `task hex:verify`, `task publish --
   --dry-run` green on the reverted tree.

## Risks

| Risk | Mitigation |
|---|---|
| The owner changes the palette or marks after approval. | Tokens are one file (S-106); marks are one pipeline; snapshots are refreshed with one task. |
| T2 edits `Cargo.lock` at the same time. | CW.5 is the only T3 writer of `Cargo.lock`; a merge conflict there is resolved by regeneration with `cargo update -w`, never by hand. |
| The prototype is still being edited by its fix pass. | The contract wave ports from the committed revision named in its commit body; later design changes arrive as token or fragment edits. |
| Snapshot baselines drift across Playwright versions. | Exact pin of `@playwright/test` and the image digest, moved together. |
| Firefox and WebKit are untested. | Named limit; adding projects is a config line plus baselines. |
| `ux-quality` check scripts pin `playwright-core` 1.63.0, this package 1.65.x. | Run them with this package's Playwright; a failure from the version gap is reported under `did not run:`. |
| `.serena/project.yml` shows as modified and breaks a clean-tree gate. | Leave it alone; gates run from worktrees. |

## Open Questions

None blocking. The owner's six design decisions are asynchronous; the
plan adopts the prototype's answer where one exists (1, 3, 4, 6) and
ports nothing that depends on 2 (reverse window). Decision 5 (marks) is
reversible through P11.

## Checklist

### Before Starting

- [ ] ADR approved (`adr_0030` Accepted)
- [ ] T1 merged on `hex/hex-web-console`; P-10 verdict recorded
- [ ] The prototype committed by its run
- [ ] Feature branch resolved (`hex/hex-web-console`)

### Before PR

- [ ] All tests passing
- [ ] No linting errors
- [ ] Documentation updated
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] No merge conflicts

## Execution Log

- 2026-12-05 — run 1 (unattended, `/hex-execute`). **Decision: hand path,
  not the spine's chain state.** `hex.py next` reported the contract wave
  and P1–P4 as merged before any T3 commit: `Hex-Step:` trailers and
  pipeline ids are not plan-scoped, and the T1 plan's `wave`, `P1.1`…`P4.2`
  commits sit on this branch (retro entry filed). The spine's worktree
  paths (`.agents/worktrees/p<n>`) would also collide with the T2 run.
  So: worktrees `.agents/worktrees/t3-<chain>`, branches `t3-<chain>`,
  commits carry the plan-scoped trailer `Hex-Step: t3/<step>`, and the
  plan's checkboxes plus the table's `Status` column are the record (the
  hand path of `federation.md`). Before each merge, `git diff --name-only`
  must list only the pipeline's declared files.
- CW.5 `form` column: P-10 has not run, so `form` takes the stated
  default of `adr_0030` C-3003 (`leaf` / `container`) and is marked
  provisional in `components.toml`; a failed P-10 is a one-column edit.
- P11 merged as `d9ebcc6` (step commit `2f34d0a`), started before the
  wave finished because it touches no `crates/hex-ui` file; `hex.png`
  rendered with a Chromium 1243 headless shell (command in the commit
  body). `task hex:verify` green; `task publish -- --dry-run` exit 80 on
  ghcr authentication (`hex-architect-worker` existence check), not on
  the marks.
- Toolchain deviation (CW.1): TypeScript 6.0.3, not 7.x, because
  `typescript-eslint` 8.74.0 peers `typescript <6.1.0`.
- Wave fixes (orchestrator): `dark-parity.mjs` skips tokens derived
  through `var()` (the wash tokens are `color-mix()` over `--brass` and
  `--cyan`); the CSS build drops esbuild's syntax minifier, which
  rewrote `#ff0000` to `red`, a name `literal-colours.mjs` cannot see
  (planted defect now fails); the prototype's body grid
  `background-image` is not ported, because axe then reports every text
  node's contrast `incomplete` and C-129 requires `incomplete` empty.
  CW.5 also adds `[workspace.dependencies]` entries to the root
  `Cargo.toml`.
- Contract wave merged as `20c697d` (`Cargo.lock` conflict regenerated
  from the feature side, no upgrade). Wave check: `npm run check` green
  (42 unit tests), `cargo nextest run -p hex-ui` 18/18, clippy and fmt
  clean, `core.spec.ts` 12/12 (light, dark). Budget at the wave (zstd):
  JS 3,385 B, CSS 3,451 B, icons 1,213 B, total 8,049 B. `deny.toml`
  admits BSD-2-Clause and BSD-3-Clause (zstd-sys via rust-embed
  `compression`).
- **Decision: baselines once, at integration.** Pipelines write
  `expectThemes` calls but commit no baseline; every baseline is taken
  in one `task web:snapshots` run on the merged gallery (Key Decisions
  already regenerate them there), so parallel pipelines never run the
  container.
- **Decision: the `adr_0030` amendment of 2026-12-05 (C-3097, additive)**
  postdates this plan: under `<html data-hex-gate="1">` input goes through
  the relayed socket (the server sets `data-ws`; no client change) and a
  one-way `hex-decision` links to the gate's `/confirm/<sid>/<decision
  id>` view. P6 adds that state: the server emits the link, the element
  sends no `decision.answer` for it. The gate pages themselves (0033
  C-3313) are not this plan's.
- Integration (`t3-int`, merged as `64f202d`): all 11 pipelines merged.
  Integration fixes: the key-sheet button gets visible text plus an
  sr-only name (label-in-name); axe tests size the viewport so no text
  sits under the sticky bars or a scroll edge; `expectThemes` makes the
  bars static through the CSSOM, because the gallery CSP blocks injected
  style sheets; the DAG's SVG gets zero height with a 100% floor so edges
  meet node centres; status-bar links get a flex gap; short viewports
  make the bars static and `html` gets a bottom scroll padding (400%
  zoom). 120 baselines taken in the pinned image, 2 palette ones
  refreshed for a forced-colours subpixel diff (`3728b52`). Budget (zstd):
  JS 19,300 B, CSS 9,514 B, icons 1,213 B, total 30,027 B, at most 8
  requests.
- Incident: a `pkill -f target/debug/examples/gallery` during the
  integration gate killed every gallery server on the machine, possibly
  the T7a run's as well. Servers are now stopped by recorded PID only.
- Review call 1 (`/hex-review` xhigh, panel path: 11 pipeline seats with
  spec and quality, seams, user-feedback, security, performance, docs,
  architect, researcher and a ux-review; no finder or adversary
  configured, so the cross-model pass was skipped). Round 1 on `64f202d`:
  Request Changes, 166 findings (1 block, 9 high, 94 warn, 62 suggest).
  The systemic cause was elements that subscribe in `upgrade()` and never
  release (hex-step, hex-dag, and the `bindKeys` disposers of choice,
  decision and inbox). The fix was the `hex-pill` lifecycle in each
  element. A second cluster was ack outcome `unknown` read as "Not sent";
  it now has its own "may have arrived" wording in every control.
- Fix pass 1: six parallel fixers (`t3-fix-*`), merged through `t3-int2`;
  orchestrator follow-ups `76818cc` (terminal close reason in the status
  bar) and `5707cc1` (step cards for every DAG link, nested-timer clock in
  the status tests). Round 2: 11 new findings from the fixes; 13 persistent
  findings auto-deferred. Fix pass 2 (`eeaec10`) and `9545aba` (axe waits
  for the toast fade-in). Round 3 on `57cadad` (merge of `t3-int2`):
  Approve, 0 open, 47 deferred; convergence: converged (contract gaps
  against `adr_0030` are deferred owner questions, not delivery gaps).
- Gates on `57cadad`: `task web:verify` green (1287 passed, 37 project
  skips, pinned image); `cargo test -p hex-ui` green (18 tests); clippy
  clean; `task hex:verify` green; `kb lint` 0/0. Not run: `web-ci.yml`
  (needs a push; pending for finalize); `task publish -- --dry-run` exits
  80 on ghcr authentication (not on this plan's files).
- Deferred to the owner (ledger `plan_hex_web_console_t3_components`):
  diagram HTML labels against `adr_0030` C-3004/C-3084 (amend or revert);
  the needs-you readout source (blocked steps against C-3015); the inbox
  `title` field, absent from C-3050; thread states `your_turn`,
  `agent_reading` and `draft`, absent from `adr_0030`; the consequence
  tier of `decision.answer` keys (UX-ACT); C-111 status-bar counts, which
  the `session` event does not carry; C-113 `pipelines` palette entries;
  the delegated-listener exception list, which needs a C-3094 amendment
  line; the client rev on held or unreadable blocks (`7c0502d3`); and
  `adr_0030` C-3006 drifts (typed-view parts, toast in `hex-status`, pill
  enum to `data-s`).
