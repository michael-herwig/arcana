# Research: what the diagram frame costs, by diagram size, display path and embedding

## Metadata

**Date:** 2026-12-06
**Domain:** web | performance | security
**Triggered by:** `adr_0035` second amendment run ("what the diagram frame costs, after the probes of the diagram track"); `hex-console-diagram-frame-probes-2026-12.md` P-3 and P-5
**Expires:** 2027-03-06, or when the pinned Mermaid version, the Playwright image or a browser engine major version changes
**Status:** current
**Supersedes:** none (extends `hex-console-diagram-frame-probes-2026-12.md`, which measured at the caps only)
**Feeds:** `adr_0035` § Amendment 2026-12-06 (2), the T11 plan amendment that follows it

## Direct Answer

1. **Layout, not loading, is the stall.** A frame that loads the 3 MB
   script and initialises Mermaid blocks the page for 41 to 69 ms in
   Chromium and Firefox and 142 to 150 ms in WebKit on a cold cache (33 to
   56 ms warm); the compile runs off the page's thread. The layout of the
   diagram is one task on the page's thread, and it grows with size: a
   20-node flowchart 114 to 123 ms, a 40-node one 218 to 226 ms, an
   80-node one 523 to 585 ms, at the caps 1.4 to 1.5 s (maxima over three
   engines and three repeats, loads 1.1 to 4.6). Class diagrams cost most
   per node (10 classes with 3 members each: 222 to 283 ms).
2. **Real diagrams are small.** Of the 47 agent-written diagrams (the
   seven release 1 examples, the 37 repository fixtures and 3 newer record
   fences), the largest is a flowchart of 29 nodes and 41 edges; the
   median flowchart has 7 nodes. Every one of the 170 diagrams of the five
   families (47 agent-written, 123 from Mermaid's documentation) draws with
   a page stall of at most 211 ms in all three engines; 46 of 47 and 169
   of 170 at most 200 ms; 35 of 47 at most 100 ms.
3. **A per-family weight budget separates them.** With weight = nodes +
   edges + member rows (class members and methods, ER attributes, from the
   counts the reader shares with Mermaid) and budgets flowchart 80,
   state 40, class 30, ER 64, and none for sequence (209 to 229 ms at
   its caps), every one of the 170 corpus
   diagrams is within budget, and the synthetic ladder at each budget stays
   near 200 ms in all three engines.
4. **One engine per page and an image per diagram cost far less memory.**
   A page of ten typical diagrams costs 92, 107 and 161 MB over the idle
   page (Chromium, Firefox, WebKit) with one hidden engine frame and an
   image per diagram, against 234, 187 and 247 MB with a frame per
   diagram; 32 diagrams 162, 267 and 356 MB against 385, 496 and 596 MB.
   Releasing Mermaid inside a frame (dropping its globals, replacing its
   document, or navigating it to a static document) frees nothing
   measurable in any engine (§ 5).
5. **An SVG image shows Mermaid's drawing as drawn.** All 170 corpus
   diagrams, serialised by the engine frame and shown as `<img
   src="data:image/svg+xml,…">` under the console's own page policy
   (`img-src 'self' data:`, unchanged), decoded in all three engines with
   0 failures, 0 CSP violations and a decode stall of at most 17 ms
   (Chromium), 46 ms (Firefox), 94 ms (WebKit); `foreignObject` labels
   render; side-by-side screenshots of the seven release 1 examples match
   the frame's drawing up to a sub-pixel offset. Inside an image
   `prefers-color-scheme` follows the OS in Chromium and Firefox and not in
   WebKit, so the theme cannot ride on a media query: two variants per
   diagram.
6. **Embedding the zstd -19 bytes fits the existing allowance.**
   `mermaid.js` is 659,720 B at zstd -19 (833,694 B gzip -9, 800,244 B
   zopfli). The stripped `dist` binary grows by 668,464 B with the three
   frame files embedded as zstd -19 bytes (`include_bytes!`), against
   1,034,192 B with `rust-embed`'s compression (P-5); ⌈668,464 × 1.1⌉ =
   735,311 B, inside C-3416's 1,048,576 B.

## Method

- **Host:** 12 cores, Linux 6.8.0-149-generic x86_64, shared. 1-minute load
  read before and after every cell and beside every row; every stall figure
  below was taken at a load between 1.1 and 4.6 (no figure was taken at 8 or
  more). Memory cells ran beside the binary build and other work on the host,
  at loads 2.2 to 66.9 (memory does not depend on load; § 5).
- **Browsers:** the pinned Playwright image
  `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5`
  (Chromium 159.0.8154.6, Firefox 159.0, WebKit 27.2, headless), one
  container at a time, a fresh browser per engine and repeat, a fresh
  context per cell; three repeats.
- **Mermaid:** the vendored `crates/hex-ui/frame/dist/mermaid.js`
  (`@mermaid-js/tiny` 12.4.1, SHA-256 `b600fd4c…3ea27f`, 3,067,636 B), the
  C-3585 boot settings and the 57-key `secure` list of the probe note.
- **Server and policies:** a node server in the container on
  `127.0.0.1:18081`. The page carries C-3083's policy as served today
  (`default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'
  data:; font-src 'self'; …; require-trusted-types-for 'script';
  trusted-types hex-morph`) plus `frame-src` for `/d/frame.html` (and
  `/d/show.html` for the display-frame variants); the frame documents carry
  the C-3583 frame policy with `sandbox allow-scripts`; scripts without
  `integrity` (it blocks them, probe note).
- **Stall:** a `requestAnimationFrame` loop on the page; the figure is the
  longest interval between two callbacks that overlaps the phase measured
  (frame creation to `ready`; `render` post to the engine's answer; image
  `decode()`), the loop's start counting as a callback. The idle control
  is 17 to 19 ms in Chromium and Firefox, 65 to 76 ms in WebKit. Every row
  of the ladder is the maximum of three renders per repeat over three
  repeats; every corpus figure the maximum over three repeats.
- **Engine frame:** one `iframe sandbox="allow-scripts"` per page, either
  visible or off-screen (`position: fixed; left: -20000px`, 1600 × 1200;
  the two gave the same figures within 30 ms), initialised once; each
  diagram is a `render` message; `mermaid.render`, then the counts from
  `mermaidAPI.getDiagramFromText` (the C-3588 accessors, plus member and
  attribute rows); for the image path the engine inserts the SVG into its
  own document, sets `width` and `height` from the `viewBox`, serialises it
  with `XMLSerializer`, clears its container and posts the string.
- **Fixtures:** a synthetic ladder per family at 5, 10, 20, 40 and 80
  nodes with 1.4 edges per node, every third edge labelled, classes and
  entities with three rows each, sequence diagrams with nodes ÷ 4
  participants (2 to 20) and 1.4 × nodes messages; the five at-cap fixtures
  of `crates/hex/tests/fixtures/t11/at-cap/`; the corpus = every file of
  `crates/hex/tests/fixtures/diagrams/{note,repo,docs}/` plus every
  ` ```mermaid ` fence of a tracked `*.md` outside `.claude/` not already in
  it (173 sources, 170 of the five families; "agent-written" = `note`,
  `repo` and the record fences, 47).
- **Memory:** proportional set size summed over every browser process of
  the container (`/proc/<pid>/smaps_rollup`), median of three samples 1 s
  apart, taken 2.5 s after the last drawing and again 7.5 s after
  ("late"), a fresh context per cell, the idle browser included. The page
  of ten typical diagrams is the seven release 1 examples plus the three
  agent-written flowcharts of median size; the page of 32 repeats them.
- **Binary:** `cargo build --profile dist --locked -p hex -j 4` in a
  throwaway worktree at `82143c4`, twice: the base, then the base with
  `main.rs` holding `include_bytes!` of the three frame files compressed
  with zstd -19 and decoding them behind an environment variable (it
  prints 3,074,721 B, so the embed is real). Worktree removed.
- **Durability:** the harness (`run35.cjs`, `parent35.js`, `boot35.js`,
  `gen.cjs`, `analyze.py`, `memsum.py`) lived in the session scratch
  directory and is not durable; the plan's benchmark row is the durable
  re-run. The commands are at the end.

## 1. Frame boot

A fresh frame per run, a two-node flowchart, five runs per repeat. "Cold"
is the first frame of a fresh context; "warm" the next four (script from
the memory cache). Gap = the longest page stall from frame creation to
the drawing's answer; ready = creation to `ready`.

| engine | cold gap (ms) | warm gap, max (ms) | ready, cold (ms) | ready, warm (ms) | load |
|---|---|---|---|---|---|
| chromium | 48 to 51 | 41 to 47 | 137 to 159 | 126 to 135 | 1.2 to 3.3 |
| firefox | 47 to 53 | 55 to 69 | 282 to 302 | 305 to 325 | 1.1 to 2.4 |
| webkit | 142 to 150 | 33 to 56 | 143 to 152 | 22 to 23 | 1.3 to 4.6 |

The script's compile does not block the page in any engine; WebKit's cold
gap is its first evaluation. A design that creates a frame per diagram pays
the ready time and this gap per diagram; one engine per page pays them
once.

## 2. Layout cost against size

Warm engine, page stall during `render`, ms, maximum of 9 renders per cell
(three per repeat, three repeats). Weight = nodes + edges + member rows.

| family | nodes | edges | rows | weight | chromium | firefox | webkit |
|---|---|---|---|---|---|---|---|
| flowchart | 5 | 7 | 0 | 12 | 86 | 80 | 56 |
| flowchart | 10 | 14 | 0 | 24 | 85 | 70 | 70 |
| flowchart | 20 | 28 | 0 | 48 | 116 | 114 | 123 |
| flowchart | 40 | 56 | 0 | 96 | 218 | 226 | 219 |
| flowchart | 80 | 112 | 0 | 192 | 582 | 585 | 523 |
| flowchart | 100 | 200 | 0 | 300 (cap) | 1,443 | 1,489 | 1,460 |
| sequence | 2 | 7 | 0 | 9 | 56 | 73 | 22 |
| sequence | 5 | 28 | 0 | 33 | 56 | 50 | 50 |
| sequence | 10 | 56 | 0 | 66 | 88 | 86 | 107 |
| sequence | 20 | 112 | 0 | 132 | 165 | 175 | 166 |
| sequence | 20 | 150 | 0 | 170 (cap) | 209 | 213 | 229 |
| state | 6 | 7 | 0 | 13 | 99 | 101 | 64 |
| state | 11 | 14 | 0 | 25 | 132 | 134 | 95 |
| state | 21 | 28 | 0 | 49 | 213 | 196 | 180 |
| state | 41 | 56 | 0 | 97 | 395 | 376 | 350 |
| state | 81 | 112 | 0 | 193 | 902 | 807 | 769 |
| state | 100 | 200 | 0 | 300 (cap) | 1,999 | 1,838 | 1,836 |
| class | 5 | 7 | 15 | 27 | 162 | 148 | 196 |
| class | 10 | 14 | 30 | 54 | 283 | 271 | 222 |
| class | 20 | 28 | 60 | 108 | 512 | 450 | 428 |
| class | 40 | 56 | 120 | 216 | 1,032 | 1,010 | 859 |
| class | 80 | 112 | 240 | 432 | 2,263 | 1,874 | 1,881 |
| class | 100 | 200 | at cap | (cap) | 2,775 | 2,614 | 2,366 |
| er | 5 | 7 | 15 | 27 | 70 | 164 | 76 |
| er | 10 | 14 | 30 | 54 | 108 | 154 | 144 |
| er | 20 | 28 | 60 | 108 | 198 | 293 | 281 |
| er | 40 | 56 | 120 | 216 | 443 | 585 | 540 |
| er | 80 | 112 | 240 | 432 | 905 | 1,500 | 1,205 |
| er | 100 | 200 | at cap | (cap) | 1,811 | 1,543 | 1,684 |

The at-cap figures agree with P-3 (1.6 to 3.1 s there includes the frame's
first, colder run). The three engines are within 25% of each other in most
rows; Firefox is slowest on ER.

**Fresh frame per diagram** (the record's present design), one run of
three frames per cell at loads 2.4 to 3.5: the page stall is the render of
the first frame's realm, 0 to 40% above the warm engine (Chromium
flowchart, 40 nodes: 252 to 293 ms against 218; class, 40 nodes: 1,045 to
1,089 against 1,032; Firefox ER, 40 nodes: 599 to 780 against 585).

## 3. Real diagrams

Maximum page stall over three engines and three repeats, warm engine.

| set | count | at most 100 ms | at most 200 ms | at most 211 ms | largest |
|---|---|---|---|---|---|
| agent-written | 47 (41 flowchart, 2 sequence, 2 state, 1 class, 1 ER) | 35 | 46 | 47 | flowchart 29 nodes, 41 edges: 211 ms |
| Mermaid documentation | 123 | 120 | 123 | 123 | class 16 nodes, 8 edges: 130 ms |
| all | 170 | 155 | 169 | 170 | |

Agent-written sizes: flowchart median 7 nodes and 7 edges, largest 29 nodes (41
edges), most edges 46 (21 nodes); state median 11.5 nodes, largest 17; sequence 2 to 3 participants;
class and ER 3 boxes. Their stall: flowchart median 62 ms, state 133 ms,
sequence 48 ms, class 110 ms, ER 82 ms. The five agent-written diagrams
over 150 ms are all flowcharts of 21 to 29 nodes or the 17-state diagram.

Weight budgets (flowchart 80, state 40, class 30, ER 64, sequence
unbounded within its caps; row counts for class and ER counted from the
source) put 170 of 170 within
budget, 47 of 47 agent-written; the one diagram within budget above 200 ms
is the 29-node flowchart (weight 70, 211 ms). Budgets read off § 2: the
weight at which the slowest engine reaches about 200 ms (flowchart 48 →
123 ms and 96 → 226 ms; sequence 132 → 175 and 170 → 229; state 25 → 134
and 49 → 213; class 27 → 196; ER 54 → 154 and 108 → 293).

Corpus weight against the budget, per family (all 170; rows counted from
the source):

| family | diagrams | median weight | largest weight (fixture) | largest agent-written | budget |
|---|---|---|---|---|---|
| flowchart | 81 | 7 | 70 (`repo/agents-adrs-adr-0009-system-design-351`) | 70 | 80 |
| sequence | 26 | 6 | 15 (`docs/sequence-18`) | 11 | none within the caps (170) |
| state | 19 | 5 | 35 (`repo/agents-adrs-adr-0013-system-design-793`) | 35 | 40 |
| class | 25 | 5 | 24 (`docs/class-10`) | 12 | 30 |
| er | 19 | 11 | 18 (`docs/er-10`) | 12 | 64 |

Diagrams per record: of the 39 tracked Markdown files outside `.claude/`
holding a ` ```mermaid ` fence, 36 hold one, 2 hold two and 1 holds 11.

## 4. The image path

- **Coverage:** 170 of 170 corpus diagrams (and every ladder row) render,
  serialise and decode as a `data:` SVG image in all three engines;
  0 decode failures, 0 CSP violations on the page or in the frame, 0
  messages dropped.
- **Large images:** every ladder row decoded as an image in all three
  engines, the largest SVG 1,487,219 B (ER, 80 entities) and every at-cap
  fixture included; the URL length after `encodeURIComponent` was not
  recorded.
- **Decode stall** (`img.decode()` of a fresh image, page stall): corpus
  median 13, 16 and 15 ms, maximum 17, 46 and 94 ms (Chromium, Firefox,
  WebKit); ladder up to 85, 144 and 124 ms for the 80-entity ER diagram.
- **SVG size** (the string the engine posts): corpus median 19,738 B,
  maximum 107,786 B; ladder maximum 1,487,219 B (ER, 80 entities); at
  the caps 103,073 B (sequence) to 1,120,121 B (class).
- **Fidelity:** the seven release 1 examples and one documentation class
  diagram, drawn in a visible frame and as an image of the same SVG,
  screenshot side by side in each engine: the same drawing, labels from
  `foreignObject` included; the pixel differences (0 to 135% of the inked
  pixels by a naive per-pixel count) are a sub-pixel shift of the image,
  whose width is rounded up from the `viewBox`, checked by eye on four
  pairs.
- **Media inside the image** (a test SVG under emulated preferences):
  `prefers-color-scheme: dark` matched inside the image in Chromium and
  Firefox, not in WebKit; `forced-colors: active` matched inside the image
  in Chromium (Playwright emulates forced colours in Chromium only).
  Whether the page's `color-scheme` on the `img` element reaches the
  image was not measured.
- **What the image cannot do** (specification, not measured here): an SVG
  image runs no script, fetches nothing and follows no link (SVG 2 "secure
  animated mode"); `HTMLImageElement.src` is not a Trusted Types sink.

## 5. Memory

Container PSS in MB, median of three repeats (range in brackets), taken
2.5 s after the last drawing. "Over idle" subtracts the same engine's
`none` median. Ten diagrams = the seven release 1 examples plus three
median agent-written flowcharts; 32 repeats them.

| scenario | what the page holds | chromium | firefox | webkit |
|---|---|---|---|---|
| none | the page, no diagram | 170.7 [168.9 to 173.3] | 424.7 [321.3 to 434.1] | 291.8 [283.9 to 292.1] |
| keep | ten frames, one per diagram, all live (the record's present design) | 405.1 [403.2 to 412.0] | 611.6 [520.7 to 612.3] | 539.0 [536.7 to 548.7] |
| drop | as keep, each frame then deletes `mermaid` and its scripts | 410.2 [406.1 to 410.2] | 627.9 [623.8 to 666.4] | 569.1 [543.2 to 581.4] |
| dropdoc | as drop, and replaces its document element | 407.8 [405.3 to 408.4] | 617.3 [609.6 to 624.8] | 544.3 [539.9 to 593.9] |
| nav | as keep, each frame then navigates to a static document that shows the SVG it was sent | 419.4 [413.6 to 423.9] | 598.1 [589.1 to 600.9] | 574.7 [555.5 to 645.3] |
| engimg | one hidden engine frame; each drawing shown as an `<img>` of a `data:` SVG | 262.7 [258.7 to 263.5] | 531.6 [470.6 to 551.2] | 453.0 [444.3 to 454.3] |
| engimggone | as engimg, the engine frame removed after the last drawing | 262.6 [259.6 to 262.8] | 519.6 [438.9 to 522.8] | 573.2 [461.7 to 596.7] |
| engshow | one engine frame; each drawing shown in its own script-free display frame | 273.7 [273.1 to 276.6] | 550.6 [433.2 to 554.6] | 444.8 [368.6 to 447.7] |
| churn9 | nine frames created in turn, at most three live | 390.0 [389.5 to 391.4] | 635.5 [572.7 to 663.8] | 536.2 [534.0 to 555.6] |
| churn30 | thirty frames created in turn, at most three live | 505.7 [504.0 to 517.5] | 995.8 [888.8 to 1,016.9] | 855.8 [840.3 to 865.8] |
| engchurn10 | one engine frame, ten drawings, nothing shown | 246.1 [238.2 to 247.3] | 538.9 [537.2 to 542.6] | 375.6 [366.0 to 384.4] |
| engchurn30 | one engine frame, thirty drawings, nothing shown | 287.1 [283.5 to 289.9] | 514.8 [409.7 to 518.6] | 411.3 [406.4 to 416.6] |
| keep:32 | 32 frames, all live | 555.5 [553.9 to 561.3] | 920.5 [806.8 to 946.9] | 888.0 [886.7 to 907.8] |
| engimg:32 | one engine frame, 32 images | 333.0 [332.6 to 334.6] | 691.7 [560.1 to 696.5] | 647.8 [559.6 to 706.9] |

Over idle (MB):

| page | chromium | firefox | webkit |
|---|---|---|---|
| ten diagrams, a frame each (keep) | +234 | +187 | +247 |
| ten diagrams, one engine and images (engimg) | +92 | +107 | +161 |
| ten diagrams, one engine and display frames (engshow) | +103 | +126 | +153 |
| 32 diagrams, a frame each | +385 | +496 | +596 |
| 32 diagrams, one engine and images | +162 | +267 | +356 |
| 30 frames created in turn, three live | +335 | +571 | +564 |
| one engine, 30 drawings | +116 | +90 | +120 |

Readings:

- **Releasing the engine inside a frame frees nothing measurable.**
  `drop`, `dropdoc` and `nav` are none more than 2% below `keep` and
  none more than 7% above it, in every engine (the `nav` late sample in
  Firefox falls to 475, `keep`'s to 590).
- **Removing a frame frees little.** `engimggone` equals `engimg` in
  Chromium and Firefox and is higher in WebKit; over idle, `churn30` holds 1.5,
  2.7 and 2.3 times `churn9` (raw 1.3 to 1.6 times), confirming the probe's finding that Firefox and
  WebKit keep removed frames' memory.
- **One engine grows slowly with drawings**: 10 to 30 drawings add 41 MB
  (Chromium), -24 MB (Firefox, a collection ran) and 36 MB (WebKit).
- **Images cost little beyond the engine**: `engimg` against
  `engchurn10` is +17, -7 and +77 MB for ten images.
- **An absolute ceiling does not separate the designs; growth over the
  same run's idle page does.** 1.25 times the largest `engimg:32` repeat
  (418, 871, 884 MB) lies below the smallest `keep:32` repeat in Chromium
  (554) and WebKit (887, by 3 MB) but above it in Firefox (807), because
  Firefox's idle page varies from 321 to 434 MB. Per repeat, growth over
  that repeat's own `none` is 159 to 166, 239 to 272 and 268 to 415 MB
  for `engimg:32` and 383 to 388, 373 to 599 and 595 to 624 MB for
  `keep:32`; 1.25 times the largest `engimg:32` growth (208, 340, 519 MB)
  lies below every `keep:32` growth in every engine. A count of `iframe`
  elements separates them too.
- **Two theme variants were not measured**: every image cell held one
  serialisation per diagram.

Loads during the memory cells: 2.2 to 66.9 (other work on the shared
host; proportional set size does not depend on load, but collection
timing does, which shows as the wider Firefox ranges).

## 6. Binary

| form | `mermaid.js` bytes |
|---|---|
| plain | 3,067,636 |
| `rust-embed` with the workspace's `compression` feature (P-5, in binary) | about 1,009,600 |
| gzip -9 | 833,694 |
| zopfli (`pigz -11`) | 800,244 |
| zstd -19 | 659,720 |
| zstd --ultra -22 | 659,616 |

| build | size (B) |
|---|---|
| base, `82143c4`, stripped `dist` | 17,798,208 |
| base plus the three frame files as zstd -19 bytes (`mermaid.js` 659,720, `boot.js` 1,673, `frame.html` 1,114) | 18,466,672 |
| delta | 668,464 |
| ⌈delta × 1.1⌉ | 735,311 |
| C-3416 allowance | 1,048,576 |

Builds at loads 2.0 to 6.8 (a size does not depend on load). The boot and
frame placeholders are smaller than the built files will be; a 20 KB
`boot.js` adds about 6 KB at zstd -19. The console already links `zstd`
(0.14.5) and `flate2`, and already negotiates `zstd` then `gzip` per
request (`console/http/reply.rs`).

Encodings the engines ask for, logged by the harness server on the frame's
request for `mermaid.js` at `http://127.0.0.1:18081`: Chromium and Firefox
send `Accept-Encoding: gzip, deflate, br, zstd`; WebKit sends `gzip,
deflate`. Transcoding on this host (1-minute load 5.6, three runs each):
`zstd -d` of the 659,720 B file under 10 ms; `gzip -6` of the 3,067,636 B
result 80 ms, giving 836,641 B; `gzip -d` of the gzip -9 file 10 ms.

## 7. Class-note paint

`docs/class-24.mmd` (a general note and a note for a class), boot as in
Method, in three engines (loads 34 to 52; a functional probe, no timing):

- Mermaid writes each class note's path with an inline
  `style="fill:#fff5ad !important;stroke:hsl(52.68…, 60%, 73.92…%) !important"`,
  four such paths for two notes, and `text-align:left !important;
  white-space:nowrap !important` on the note label. The colours come from
  `themeVariables.noteBkgColor` (default `#fff5ad`) and
  `noteBorderColor`, derived from it when unset. `themeCSS` cannot
  override an inline `!important` declaration.
- With `themeVariables` adding `noteBkgColor: "var(--note-bg)"`,
  `noteBorderColor: "var(--note-line)"` and `noteTextColor:
  "var(--note-ink)"` (and the frame defining those properties), Mermaid
  writes `fill:var(--note-bg) !important;stroke:var(--note-line)
  !important` verbatim, renders without error, and the note takes the
  property's colour (Chromium and Firefox; screenshot checked). With
  `noteBorderColor` set, no colour arithmetic runs on `noteBkgColor`.
- No post-draw rewrite is needed for the note. Other families were not
  scanned for inline colour literals in this run.

## 8. Inlined-package list

`crates/hex-ui/frame/vendor/VENDOR.toml` lists 116 candidates (the
resolved production tree of `mermaid`), 50 marked inlined. Two candidates
carry a licence `deny.toml` does not admit, both marked not inlined:
`elkjs` (EPL-2.0 OR GPL-3.0-or-later) and `robust-predicates` (Unlicense).
`scripts/frame-vendor.mjs` applies the licence check to inlined
candidates only. A search of the bundle for constants that survive
minification found none of `robust-predicates` (`134217729`,
`11102230246251565`, `33306690738754`) or of `delaunator`
(`halfedges`, `hull`), so both verdicts hold today; the script's
fingerprints alone would not have shown it. For `elkjs`, the string
`org.eclipse.elk` occurs 0 times in the bundle; that `elkjs` itself holds
it was not checked.

## 9. Top-level configuration keys

`Object.keys(mermaid.mermaidAPI.getConfig())` before `initialize`, in
Chromium in the pinned image, loading the vendored file into a blank page:
56 keys. Against the probe's 57-key `secure` list: one key of the
configuration is not in the list, `deterministicIDSeed`; two keys of the
list are not top-level configuration keys, `dompurifyConfig` and
`htmlLabels` (they are read by Mermaid when present). The union is 58.
A `secure` list computed as "every top-level key plus the boot's keys
plus `secure`" therefore holds 58 keys at 12.4.1, if the boot sets
`dompurifyConfig` and `htmlLabels` or names them; a directive setting
`deterministicIDSeed` is today caught only by the `config` refusal and
the frame's scan, not by the lock.

## 10. Token contrast

Computed from `crates/hex-ui/css/tokens.css` (WCAG relative luminance)
against `--bg`, `--panel`, `--panel-2` and `--sunk` in both schemes:
`--line-2` 2.39 (dark, on `--panel-2`) to 2.87 (dark, on `--sunk`), below
3:1 everywhere; `--edge` 3.20 (light, on `--sunk`) to 4.72 (dark, on
`--sunk`), at least 3:1 everywhere.

## Not measured

- Headed browsers, macOS, Windows, Safari proper, Edge; forced colours in
  Firefox (Playwright cannot emulate it there).
- Memory over a long session (only 2.5 s and 7.5 s after the last drawing),
  with a forced garbage collection, or after a context close.
- Input latency during a draw (only `requestAnimationFrame` gaps); scroll
  smoothness while an image decodes.
- The image path's look with the real `diagram-frame.css` (the harness
  used the boot's sample `themeCSS`), and the cost of serialising a
  second theme variant (the image rows include one serialisation).
- Whether `color-scheme` on the `img` element reaches the image; forced
  colours inside an image in Firefox and WebKit.
- WebKit logged three `style-src` console errors on the harness page in
  the class-note probe whose source was not traced; the image and the
  frame drawing were both styled.
- Inline colour literals in families other than class.

## Commands

```
S=<scratch>/adr35c
node $S/h/gen.cjs <repo> $S/fx
docker run --rm --init --ipc=host --user "$(id -u):$(id -g)" -e HOME=/tmp -e NODE_PATH=/pwmods -v $S:$S -v <repo>/crates/hex-ui/node_modules:/pwmods:ro -v <repo>:/repo:ro -w $S/h mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5 node run35.cjs $S/fx $S/data/<set> <engine> <repeat> <cells>
python3 $S/h/analyze.py $S/data/main
python3 $S/h/memsum.py $S/data/mem
node $S/h/keys.cjs   # in the same container, for § 9
bash $S/h/drivenote.sh   # § 6 encodings and § 7, run35c.cjs with the cell note (NOTEVAR=1 for the var() variant)
nice -n 10 cargo build --manifest-path <wt>/Cargo.toml --profile dist --locked -p hex -j 4 --target-dir <wt>/target
```

Cells: `boot,ladder,corpus,freshladder,pair,media` (repeat 1),
`boot,ladder,corpus` (repeats 2 and 3), and the memory cells
`mem:none,mem:keep,mem:drop,mem:dropdoc,mem:nav,mem:engimg,mem:engimggone,mem:engshow,mem:churn9,mem:churn30,mem:engchurn10,mem:engchurn30,mem:keep:32,mem:engimg:32`.
