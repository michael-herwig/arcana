# Research: diagram frame spike, Mermaid 12.4.1 in a sandboxed frame

## Metadata

**Date:** 2026-12-06
**Domain:** web | security | packaging
**Triggered by:** `adr_0035` C-3524 and C-3523 step 3 (both engine candidates failed the engine gate); `/hex-architect` run for the dated amendment
**Expires:** 2027-03-06, or when the pinned Mermaid version, the Playwright image or a browser engine major version changes
**Status:** current
**Supersedes:** none (measures C-3524's fallback; the engine spike note `hex-console-diagram-engine-spike-2026-12.md` stays as the record of the failed engines)
**Feeds:** adr_0035 (§ Amendment 2026-12-06), adr_0030 and adr_0034 (their amendments of the same date), the T11 re-plan

## Direct Answer

Real Mermaid 12.4.1 in an `iframe sandbox="allow-scripts"`, under the
frame CSP of `adr_0035` C-3524, renders all 167 corpus diagrams in
Chromium, Firefox and WebKit (Playwright builds, Linux), with 0 CSP
violations and 0 requests outside `/d/` in every corpus run. The
`@mermaid-js/tiny` single file is the ship candidate: MIT, no `elkjs`
inlined, a classic script that needs no CORS header from an
opaque-origin frame, 833,689 B gzip and 659,717 B zstd -19. Hostile
inputs stay inside the frame: no script, no dialog, no stray request, no
crash in any engine. A token-only `themeCSS` reaches every colour of the
seven release 1 samples in both schemes, and a theme switch repaints
without a new render.

Two findings constrain the design. First, in the default configuration
of all three engines the frame runs on the parent page's thread: with
the ESM build, the largest corpus flowchart blocked the page for 0.3 to
0.6 s, a 201-edge flood on 4 nodes for 1.3 to 1.5 s, and an over-cap
input for 2.2 to 4.4 s. A diagram at the caps, and any stall with
`tiny`, were not measured. Second, Mermaid's parsed model is reachable only through an API
its typings mark `@internal`.

## Method

- **Host:** shared, 12 cores, x86_64 Linux, load average 12 to 178 during
  the runs (quoted per run below). Times are inflated and noisy: compare
  within a run, not across runs.
- **Browsers:** Playwright 1.65.2 in the pinned image
  `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5`
  (the repository's `task web:test:container` image), Chromium, Firefox
  and WebKit, headless. Every browser run inside that container, one run
  at a time.
- **Harness:** a node static server in the same container serving a
  parent page with the C-3083 page CSP plus `frame-src
  http://127.0.0.1:<port>/d/ http://localhost:<port>/d/` and a
  `SameSite=Strict` cookie; a static frame document `/d/frame.html` that
  holds no diagram source, served with C-3524's frame CSP exactly
  (`default-src 'none'; script-src http://127.0.0.1:<port>/d/
  http://localhost:<port>/d/; style-src 'unsafe-inline'; img-src data:;
  font-src 'none'; connect-src 'none'; base-uri 'none'; form-action
  'none'; frame-ancestors http://127.0.0.1:<port>
  http://localhost:<port>`); a boot script that initialises Mermaid
  (`securityLevel: 'strict'`, `theme: 'base'`, token `themeCSS`) and
  answers `render` messages with `size {w, h}` or `error {line,
  message}`. The parent accepts a message only when `event.source` is the
  frame's window and `event.origin` is `"null"`; the frame accepts only
  `event.source === window.parent`.
- **Corpus:** the 167 render fixtures and 30 hostile fixtures of
  `crates/hex/tests/fixtures/diagrams/` (T11P1).
- **Scripts:** in the session scratch directory
  `diagram-frame-spike/scripts/` (not durable); each command is named
  below. Runner: `scripts/dr.sh <step> <script.mjs> [args]` wraps
  `docker run --rm --init --ipc=host` in the pinned image.

## Findings

### Package, licences, sizes

`mermaid` 12.4.1 (published 2026-12-01) and `@mermaid-js/tiny` 12.4.1:
the newest versions on or before 2026-12-03 (3-day publish-age rule).
Both MIT. Installed with `npm install --ignore-scripts --save-exact` in
the scratch directory; installed code ran only in the browsers or the
container.

Install tree (`node scripts/licenses.mjs pkg/node_modules`, 117
packages): MIT 68, ISC 33, Apache-2.0 6, BSD-3-Clause 6, Unlicense 1,
`MPL-2.0 OR Apache-2.0` 1 (`dompurify`), `EPL-2.0 OR GPL-3.0-or-later` 1
(`elkjs`), 1 without a licence field (`khroma` 2.1.0).

Inlined into the ship candidates (`node scripts/inlined.mjs`, string
fingerprints):

- `tiny`: `dompurify`, `dayjs`, `lodash`, `roughjs`, `katex`,
  `chevrotain`, `@braintree/sanitize-url`, `iconify`, the
  `langium`-based `@mermaid-js/parser`. **No `elkjs`.**
- ESM build, the 36 files the five families request: the same set plus
  `elkjs`, which the ESM build requests on the default render path of
  flowchart, state, class and ER.

| Ship set | Files | Raw | gzip -9 | zstd -3 | zstd -19 | brotli -11 |
|---|---|---|---|---|---|---|
| `@mermaid-js/tiny` (`mermaid.tiny.js`) | 1 | 3,067,636 | 833,689 | 802,513 | 659,717 | 619,642 |
| ESM entry plus the chunks the 5 families request | 36 | 2,750,181 | 823,826 | 835,486 | 716,410 | 664,636 |
| of that, chunks every family requests | 19 | 754,800 | 197,963 | 208,974 | 183,894 | 171,789 |
| esbuild 0.28.2 rebuild (repository's bundler), files for 5 families | 19 | 2,571,146 | 746,193 | 758,098 | 644,904 | 600,930 |
| reference: full `mermaid.min.js` | 1 | 5,757,583 | 1,659,467 | 1,631,853 | 1,329,285 | 1,252,244 |

Command: `node scripts/sizes-all.mjs results/chunks-esb.json`
(2026-12-06T01:22Z; compression results do not depend on load). A
release-1-only build: the repository's esbuild can stub the lazy chunks
of other diagram types (row 4, 167 of 167 render in Chromium), but
stubbing `elkjs` broke 142 files, so that build keeps `elkjs`. `tiny`
already leaves `elkjs` out and is the smaller licence surface.

**CORS.** ESM chunks loaded from the opaque-origin frame are fetched in
CORS mode with `Origin: null`; without `Access-Control-Allow-Origin` all
three engines block the entry ("blocked by CORS policy" and the like).
The classic `tiny` script loads in `no-cors` mode and needs no such
header (`scripts/acao.mjs <browser>`, 2026-12-06T01:10Z, load 129 to 163).

### Rendering the corpus

`scripts/dr.sh corpus scripts/run-corpus.mjs <browser> [variant]`, one
fresh frame per diagram, sequential. "Create to size" is iframe creation
to the `size` message; "post to size" is the source message to the
reply. Milliseconds.

| Browser, build | UTC start, load | Rendered | Create to size median / p95 / max | Post to size median / p95 | First diagram, create to size | CSP violations |
|---|---|---|---|---|---|---|
| Chromium, ESM | 01:00:29, 63 to 47 | 167/167 | 239 / 460 / 1,028 | 191 / 396 | 1,028 | 0 |
| Firefox, ESM | 01:02:36, 20 to 33 | 167/167 | 534 / 836 / 949 | 436 / 630 | 845 | 0 |
| WebKit, ESM | 01:04:15, 31 to 21 | 167/167 | 296 / 648 / 1,072 | 236 / 470 | 971 | 0 |
| Chromium, tiny | 01:05:13, 20 to 16 | 167/167 | 171 / 260 / 372 | 44 / 128 | 372 | 0 |
| Firefox, tiny | 01:07:58, 90 to 110 | 167/167 | 520 / 670 / 929 | 65 / 197 | 929 | 0 |
| WebKit, tiny | 01:09:39, 108 to 98 | 167/167 | 124 / 314 / 961 | 79 / 240 | 782 | 0 |

`tiny` parses its whole file before the frame is ready (ready median
122 ms Chromium, 437 ms Firefox) and then renders fast, since nothing
loads lazily. Requests outside `/`, the harness and `/d/`: 0 in every
run. Page errors, dialogs and crashes: 0.

**Cookie and fetch metadata** (server log, same in all three engines):
the frame document request carries the `SameSite=Strict` cookie with
`Sec-Fetch-Site: same-origin`, `Sec-Fetch-Dest: iframe`. The frame's
script requests carry no cookie, `Origin: null` (module scripts) and
`Sec-Fetch-Site: cross-site`. So `/d/` subresources cannot pass the
console's `Read`-class checks (`crates/hex/src/console/http/mod.rs`
`browser_checks`, cookie check); they must be credential-free.

### Ten diagrams on one page

`scripts/dr.sh ten scripts/ten.mjs <browser>` (ESM build,
2026-12-06T00:56Z to 00:57Z, load 12 to 104): navigation to all ten
`size` messages, ten frames at once against one frame with one diagram.

| Browser | One frame, cold / warm | Ten frames, cold / warm | Memory, one / ten frames / blank page (PSS MB, whole browser) |
|---|---|---|---|
| Chromium | 612 / 582 | 2,842 / 2,940 | 249 / 432 / 183 |
| Firefox | 2,354 / 1,222 | 4,952 / 4,035 | 596 / 846 / 556 |
| WebKit | 1,357 / 1,269 | 4,500 / 4,305 | 740 / 1,355 / 884 |

The same ten with the `tiny` build (`scripts/dr.sh tentiny-<browser>
ten-tiny.mjs <browser>`, a copy of `ten.mjs` passing `variant: 'tiny'`,
2026-12-06 after 02:30Z, load 8.8 to 10.1, the quietest window of the
day; 0 CSP messages, all rendered):

| Browser | One frame, cold / warm | Ten frames, cold / warm |
|---|---|---|
| Chromium | 500 / 387 | 1,455 / 1,227 |
| Firefox | 984 / 659 | 2,539 / 2,079 |
| WebKit | 433 / 436 | 1,331 / 1,337 |

The two tables ran at different load (12 to 104 against 9 to 10), so the
`tiny` against ESM difference is not a clean comparison.

Ten frames cost 4.3 to 4.9 times one: the frames share one thread and
render one after another. WebKit refetched every script for every frame
(51 server requests warm and cold); Chromium and Firefox reuse the HTTP
cache across opaque frames. `loading="lazy"`: Firefox and WebKit loaded
1 of 5 below-the-fold frames before scrolling; this Playwright Chromium
loaded all 5 (`scripts/lazy.mjs`), so lazy creation must be the page's
own (an intersection observer), not the attribute.

One frame per page was not built: a frame sits at one place in the page,
so one frame cannot show ten blocks where they stand.

### The parent's main thread

`scripts/dr.sh raf scripts/raf.mjs <browser> [iso]`
(2026-12-06T01:13Z to 01:14Z, load 106 to 136): the longest
`requestAnimationFrame` gap in the parent while a frame renders. Control:
the parent itself busy 300 ms gives 283 to 310 ms.

| Input | Chromium default | Chromium, sandboxed frames isolated | Firefox | WebKit |
|---|---|---|---|---|
| Largest corpus flowchart, first / second | 300 / 200 | 17 / 17 | 383 / 367 | 433 / 290 |
| `many-edges-self-loops` | 417 | 17 | 317 | 338 |
| `semicolon-chain-16kib` (stops at the 500-edge limit) | 350 | 17 | 584 | 629 |
| `nesting-1000-flowchart` (parse error) | 17 | 17 | 17 | 37 |

In the default configuration of all three engines a busy frame blocks
the parent. With Chromium's `IsolateSandboxedIframes` and
`--site-per-process` the parent never missed a frame. Shipping desktop
Chrome isolates sandboxed frames from version 127 (Chromium process
model documentation); Firefox (bug 961689 open) and WebKit (site
isolation in progress) do not. The hostile `semicolon-chain-2000` blocked
the parent for 2,183 ms (Chromium), 4,417 ms (Firefox) and 2,877 ms
(WebKit); it exceeds C-3513's caps, so preflight refuses it before any
frame exists.

### Hostile set

`scripts/dr.sh hostile scripts/hostile.mjs <browser>` (all three
engines): each of the 30 hostile fixtures sent raw into a fresh frame,
then a DOM scan of the frame (script elements, `on*` attributes,
`javascript:` and non-fragment links, `foreignObject` children outside a
text set, `iframe`, `object`, `embed`, `url()` in styles, `img`).

| Class | Outcome (all three engines unless noted) |
|---|---|
| CRLF, lone CR | render; the CR bytes reach the frame |
| NUL | in a label: renders; leading: "No diagram type detected"; trailing: "Lexical error" |
| `ghsa-8gwm-58g9-j8pw` | parse error |
| `ghsa-7rqq-prvp-x9jh` | renders; its image payload is blocked by `img-src data:` (1 CSP event in Chromium, 5 in Firefox and WebKit); no request reached the server |
| `ghsa-6x64-9x62-f2gx`, `ghsa-ghcm-xqfw-q4vr`, `ghsa-x3vm-38hw-55wf` | render; scan clean; the sibling-hiding rule Mermaid emits for `6x64` acts only inside the frame |
| Labels at 200 and 201 bytes | render (the frame applies no byte cap of its own) |
| One 16 KiB token | renders, about 0.5 s (flowchart, ER), 0.09 s (sequence) |
| Bracket nesting 9, 64, 1000 in flowchart | parse error; 64 in a class diagram renders |
| 201 edges on 4 nodes | renders, 1.3 to 1.5 s |
| Edge flood, `semicolon-chain-16kib` | "Edge limit exceeded … 500" |
| `semicolon-chain-2000` | renders in 3.2 s (Chromium), 5.4 s (Firefox), 3.9 s (WebKit) |

Every file: scan clean, 0 dialogs, 0 crashes, 0 requests outside `/d/`.
The GHSA fixtures are payload shapes, not working exploits; none of the
five advisories affects 12.x (below).

### Theme

`scripts/dr.sh theme scripts/theme-samples.mjs axe`
(2026-12-06T00:52Z, load 38 to 31). Mermaid `theme: 'base'`,
`themeVariables` limited to `fontFamily` (the `--font-mono` stack) and
`fontSize: '13px'`; every colour from a `themeCSS` that names only
`var(--token)` values, the frame document carrying a verbatim copy of the
`tokens.css` custom properties. Mermaid's colour variables reject most
`var()` values because it derives colours from them, so `themeVariables`
cannot carry the tokens.

- **Reached:** node fill, stroke and width; groups, subgraphs, swimlanes
  (dashed); edges, arrowheads and UML and ER ends; label text; edge-label
  chips; sequence actors, lifelines, notes, activations and frames; state,
  class and ER boxes; `:::human` and `:::agent` with brass and cyan
  outline, wash and a text chip drawn with `::before`. A leak audit found
  0 elements left in a Mermaid default colour.
- **Light and dark:** one `theme` message sets `data-theme` in the frame;
  the same SVG node changes colour, no new render.
- **Forced colours** (Chromium emulation): the media query applies inside
  the frame; labels and edges map to `CanvasText`, fills to `Canvas`; one
  node stroke stayed a Mermaid colour (`rgba(5, 0, 73, 0.8)`).
- **Not matched:** the console's 14 px hex-cut on process nodes; geometry
  Mermaid fixes in script (padding, radii, text measurement, arrowhead
  size); inline `style` attributes (only with `!important`); the
  gradient definitions of Mermaid's default "neo" look stay in the SVG,
  their effect switched off.
- **axe** (whole harness page with the frame, flowchart and sequence,
  both schemes): violations only from the harness page
  (`landmark-one-main`, `page-has-heading-one`); `color-contrast`
  incomplete for 4 nodes (a human check).

Samples: `.agents/design/hex-web-console/diagram-samples/` (14 SVG files
and a README).

### Parsed model

`scripts/dr.sh extract scripts/extract.mjs` (Chromium,
2026-12-06T00:55Z, load 23.5). `mermaid.parse` returns only
`{diagramType, config}`. The model is reachable through
`mermaid.mermaidAPI.getDiagramFromText(src)` and its `db`, which the
typings mark `@internal`:

| Family | Accessors |
|---|---|
| flowchart | `getVertices()` (Map), `getEdges()`, `getSubGraphs()` |
| sequence | `getActors()` (Map), `getMessages()`, `getBoxes()` |
| state | `getStates()` (Map), `getRelations()`, `getData()` |
| class | `getClasses()` (Map), `getRelations()`, `getNamespaces()` |
| ER | `getEntities()` (Map), `getRelationships()` |

All 167 parse. Totals (files, nodes, edges, groups): flowchart 79, 416,
473, 115; state 19, 79, 69, 16; class 25, 83, 41, 9; ER 19, 59, 33, 0;
sequence 25, 60, 71, 0. Largest compact model (`{nodes:[{id,label}],
edges:[{from,to,label}], groups}`): 3,222 B
(`repo/agents-adrs-adr-0009-system-design-351.mmd`). The model's node
count equals the drawn SVG's in 154 of 167 files and edge count in 157
(state start and end markers, notes and class or ER decorations are the
likely differences; not analysed per file). Per-file counts:
`results/model-counts.json` in the scratch directory, the seed of a
differential oracle.

### Size and zoom through messages only

`scripts/dr.sh zoom scripts/zoom.mjs <browser>` (2026-12-06T01:11Z, load
173 to 178). With only `size {w, h}` the parent sets the iframe's width
and height for Fit, 50%, 100% and 200%; the frame never re-rendered (0
mutations, same SVG node) in all three engines. The frame document was 1
to 2 px taller than `h` in 7 to 9 of 80 rows per engine, which would
show a scrollbar; neither `Math.ceil` nor `Math.round` avoided it, so the
frame needs `overflow: hidden` or a 2 px allowance.

### Security context (desk research)

- **Advisories.** All 16 npm `mermaid` advisories are fixed at or below
  11.16.1; OSV lists none for 12.4.1. The five C-3528 ids:
  GHSA-8gwm-58g9-j8pw (architecture `iconText` XSS, fixed 11.10.0),
  GHSA-7rqq-prvp-x9jh (KaTeX in sequence labels, fixed 11.10.0),
  GHSA-ghcm-xqfw-q4vr (state `classDef` breaking out of `style`, fixed
  11.15.0), GHSA-6x64-9x62-f2gx (CSS nesting in `themeCSS`, fixed
  11.16.1), GHSA-x3vm-38hw-55wf (arbitrary CSS, fixed 9.1.2). The bundled
  DOMPurify 3.4.17 has two `SAFE_FOR_TEMPLATES` advisories
  (GHSA-qm7q-q8h9-jg8q, GHSA-hrxw-jjj6-2g2j, published 2026-12-03);
  Mermaid 12.4.1 does not use that option.
- **Prior art.** GitLab renders Mermaid in an `iframe sandbox="allow-scripts"`
  from `/-/sandbox/mermaid`, posts the source with target `'*'` and
  accepts replies only when `event.origin === 'null'` and `event.source`
  is the frame; its frame CSP lists the instance origin explicitly because
  WebKit does not match `'self'` in an opaque origin. GitHub renders in an
  iframe from its Viewscreen service and posts the source after load.
- **Channels CSP cannot close inside the frame:** self-navigation (no
  `navigate-to`; the parent page's `frame-src` governs navigations of its
  frames in all three engines, so the frame URL should be pinned exactly;
  Firefox before 141 ignored the path, CVE-2025-8038), DNS prefetch and
  `preconnect`, and WebRTC. Each needs script running in the frame first.
- **Config.** `securityLevel: 'strict'` sanitises labels and the final SVG
  with DOMPurify and gates click callbacks and `javascript:` links. The
  default `secure` list (keys a directive cannot override) is
  `secure, securityLevel, startOnLoad, maxTextSize,
  suppressErrorRendering, maxEdges`; `themeCSS`, `fontFamily` and
  `htmlLabels` are not in it, so a host that refuses directives anyway
  should extend the list. Defaults `maxTextSize` 50,000, `maxEdges` 500.

Sources: <https://github.com/mermaid-js/mermaid/security/advisories>;
<https://osv.dev>; GitLab `render_sandboxed_mermaid.js` and
`sandbox_controller.rb` (gitlab-org/gitlab, master);
<https://github.blog/developer-skills/github/include-diagrams-markdown-files-mermaid/>;
<https://chromium.googlesource.com/chromium/src/+/main/docs/process_model_and_site_isolation.md>;
<https://bugzilla.mozilla.org/show_bug.cgi?id=961689>;
<https://bugzilla.mozilla.org/show_bug.cgi?id=1808979>;
<https://developer.chrome.com/docs/modern-web-guidance/guides/security/restrict-outbound-connections.md.txt>;
<https://html.spec.whatwg.org/multipage/webappapis.html#fetch-a-single-module-script>;
<https://mermaid.js.org/config/usage.html>.

## Not measured

macOS, Windows, real Safari and Edge (no such host here); Firefox and
WebKit with any isolation setting; non-headless Chromium, GPU, high DPI,
touch; a real network (loopback only, compressed sizes computed, not
served); `Access-Control-Allow-Origin: null`; a frame that never answers
(no watchdog was built); a message size limit; hostile inputs over
16 KiB other than the 2,000-statement chain; the esbuild rebuild beyond
"167 of 167 render"; memory over time; cross-engine pixel comparison;
axe `color-contrast` for 4 nodes; forced colours in Firefox and WebKit and
in the dark scheme; the in-tree binary delta (no Rust build in this run);
SameSite cookie behaviour in shipping browsers beyond the Playwright
builds; the page stall for an at-cap diagram of each family, and any
stall or memory figure with the `tiny` build (stall and memory figures
are from the ESM build); 32 live frames; the boot settings of
`adr_0035` C-3585 (the spike's boot used Mermaid's defaults with the
theme and no `config` refusal); a frame served from the other loopback
name (cross-site, which might give it its own process); whether `tiny`
inlines KaTeX (the inlined list came from string fingerprints).

## Sources

| Source | Type | Date | Relevance |
|---|---|---|---|
| `adr_0035_console_diagrams.md` C-3523, C-3524, C-3528 | ADR | 2026-12-05 | the fallback and frame CSP measured here |
| `hex-console-diagram-engine-spike-2026-12.md` | Research | 2026-12-06 | the double fail that triggers C-3524 |
| npm registry, `mermaid` and `@mermaid-js/tiny` 12.4.1 | Package | 2026-12-01 | version, publish date, licences, dist files |
| Playwright image v1.65.2-noble (digest above) | Tool | pinned | the three engines |
| Advisory, prior-art and browser sources above | Web | 2026-12-06 | security context |
