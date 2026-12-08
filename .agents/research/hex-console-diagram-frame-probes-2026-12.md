# Research: diagram frame probes, Mermaid 12.4.1 `tiny` boot and parse behaviour

## Metadata

**Date:** 2026-12-06
**Domain:** web | security
**Triggered by:** `.agents/plans/plan_hex_web_console_t11_diagrams.md` § Probes (rows P-1 to P-5), contract C-001; `adr_0035` C-3585 (boot settings), C-3583 (frame document)
**Expires:** 2027-03-06, or when the pinned Mermaid version, the Playwright image or a browser engine major version changes
**Status:** current
**Supersedes:** none (extends `hex-console-diagram-frame-spike-2026-12.md`, which measured corpus rendering and the frame CSP; this note measures what the boot configures and what `mermaid.parse` reports)
**Feeds:** the T11 re-plan (T11R12 boot test, S-3559, C-3594 directive item, the per-family `frame` flags of C-3593, the T11R13 embed gate, T11R17), records catch-up requests for `adr_0035` (C-3416, C-3582, C-3583, C-3585, C-3587, C-3593)

## Direct Answer

P-1 fails under the C-3585 boot. With the locked `secure` list, `mermaid.parse`
returns an empty `config` for a directive on line 1, a directive mid-line, a
directive inside a node label and front matter on line 1, in node and in
Chromium, Firefox and WebKit alike. The plan's pass rule forbids that success.
The fall-back applies: the frame refuses on its own scan before `parse`.
Under a plain boot (Mermaid's default `secure`), all five cases pass.

P-2 overall: FAIL on the cap row (`maxTextSize: 16384` does not refuse, so the
boot checks the source length itself; fall-back taken), PASS on the
locked-key row. On that row 0 of the 48 measured keys change after a
directive that tries to change them, in all three engines. A control without
the lock changes 40 of 48. The probe does not exercise the lock of
`dompurifyConfig` (it stays `undefined` after a directive even without the
lock). Nine more top-level keys can still be changed by a directive and were
added to the list (57 in all); the nine were added, not swept, and T11R12's
boot test sweeps all 57. `maxEdges: 200` refuses 201 edges.
`suppressErrorRendering` leaves no error SVG outside the
container. `mermaid.detectType` exists and works after `initialize`. The five
C-3502 headers yield `flowchart-v2`, `sequence`, `stateDiagram`,
`classDiagram` and `er`. A side finding: `integrity` on the frame scripts
blocks both under the C-3583 headers.

P-3 passes for `sequence` (267 / 300 / 380 ms in Chromium / Firefox / WebKit)
and fails for `flowchart`, `state`, `class` and `er` in all three engines
(1.6 to 3.1 s at their caps, at load 2.0 to 7.9): their `frame` flag in
`TABLE` goes false (option E). Memory fails at live cap 6 in every engine
(ratios 1.35, 1.85, 2.51). At cap 3 Chromium passes (1.01) and Firefox and
WebKit fail (1.89 to 3.55): the live cap is 3, and Firefox 159 and WebKit 27.2
keep the memory of removed frames. The 32-block ceilings are 590 MB
(Chromium), 2,449 MB (Firefox) and 2,155 MB (WebKit); the Firefox and WebKit
ceilings lie above their all-32-live figures, so the 32-block test cannot
catch an all-live regression there. P-4 says drop: the frame
on the other loopback name still blocks the page for 1.7 to 2.6 s. P-5 fails:
the embed grows the binary by 1,034,192 B and needs an allowance of
1,137,612 B against 1,048,576 B.

## Method

- **Host:** 12 cores (`nproc` 12), Linux 6.8.0-149-generic x86_64, load average
  5 to 25 during the P-1 and P-2 runs and 1.7 to 48 during P-3 and P-4 (shared host; other containers ran on the same
  Docker daemon and were not touched). Node v26.13.1 on the host, used for the
  node leg of P-1 only.
- **Browsers:** Playwright 1.65.2 in the pinned image
  `mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5`:
  Chromium 159.0.8154.6, Firefox 159.0, WebKit 27.2, headless, one container
  at a time. The `playwright` module came from the repository's
  `crates/hex-ui/node_modules`, mounted read-only at `/pwmods`.
- **Packages** (untrusted data, installed with scripts disabled):
  `mermaid@12.4.1`, `@mermaid-js/tiny@12.4.1`, `jsdom@31.0.1`, the newest
  versions published on or before 2026-12-03.
- **`mermaid.tiny.js`:** SHA-256
  `b600fd4cc8927eb4f8f0b2883bfcd864d3575a983d07a44e243c949bdd3ea27f`,
  3,067,636 B.
- **Harness:** a node HTTP server in the same container as the browser, on
  `127.0.0.1:18080`; the parent page is also loaded from `localhost:18080`.
  - The parent page `/` is served with the CSP `default-src 'none';
    script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src
    'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';
    frame-src` naming the two frame URLs.
  - `/d/frame.html` is served with the exact C-3583 CSP including `sandbox
    allow-scripts`, `X-DNS-Prefetch-Control: off`, and loads `/d/mermaid.js`
    (the tiny file) and `/d/boot.js` (a scratch boot) with
    `Cross-Origin-Resource-Policy: cross-origin`. Any `/d/` request with a
    query string answers 404.
  - The iframe is created with `sandbox="allow-scripts"` and
    `referrerpolicy="no-referrer"` set before `src` and before insertion.
  - The frame accepts a message only when `event.source === window.parent` and
    `event.origin` equals its own origin; the page accepts one only when
    `event.source` is the frame window and `event.origin === "null"`.
  - A scratch `probe` message runs the measurement operations inside the
    frame. The C-3586 `render` path (parse, `config` refusal, render, `size`)
    was exercised once per engine as a sanity check.
- **Harness checks, all three engines:** the frame reached `ready` with
  Mermaid present on both `127.0.0.1` and `localhost` as the parent origin;
  0 `securitypolicyviolation` events in the frame during load and the probe
  runs; 0 requests outside `/d/` and the parent page; the page rejected no
  message and no foreign message arrived. The P-1 results from `localhost`
  equal those from `127.0.0.1` in all three engines.
- **Load ruling (P-3 and P-4):** the load is `/proc/loadavg` field 1, read
  before and after each cell and after each run; the tables show the highest
  reading as `[load]`. The ruling of this run's meta-orchestrator, which
  replaced the plan's wait of up to 6 hours for a load below 4: a stall figure
  counts for pass or fail when it was taken at a 1-minute load below 8. At 8
  or more it is marked `(loaded)`. A pass under load counts. A fail under load
  is inconclusive. The same ruling counts memory figures regardless of load.
  The wait for a window below 8 used a 15-minute budget; the host stayed at 10
  to 23 for the first 45 minutes and then at 1.7 to 7, and later batches ran
  as they came, so the three repeats of a cell sit at loads between 2 and 48.
  Each stall verdict names the load beside its figures. A reading of 7.99
  shows as 8.0 and is treated as loaded (Firefox `er` repeat 1).
- **P-3 and P-4 harness:** the P-1 and P-2 harness, with the 48-entry locked
  list booted, and the probe frame loading `mermaid.js` and `boot.js` without
  `integrity` (with it both scripts are blocked, see the side findings). One
  container and one browser at a time; a fresh browser launch per engine and
  repeat, and a fresh context and page per measurement cell. Fixtures are the
  five at-cap files of T11R2 (`crates/hex/tests/fixtures/t11/at-cap/`),
  mounted read-only.
- **Durability:** the harness scripts (`run.cjs`, `run34.cjs`, `parent34.js`,
  `gen34.cjs`, `drive34.sh`, `drive34c.sh`, `node-p1.cjs`) lived in the
  session scratch directory and are not durable, as with the frame spike
  note. The durable re-run is the specs of T11R16 and T11R17 (T11R17 re-measures
  the stall flags on an idle CI runner). The commands below show what was run.
- **Commands** (`<p12>` is the scratch root; nothing in the repository was
  edited by the measurement):

```
npm --prefix <p12>/pkg install --ignore-scripts --save-exact --no-audit --no-fund --before=2026-12-03T00:00:00Z mermaid@12.4.1 @mermaid-js/tiny@12.4.1 jsdom@31.0.1
sha256sum <p12>/pkg/node_modules/@mermaid-js/tiny/dist/mermaid.tiny.js
NODE_PATH=<p12>/pkg/node_modules node <p12>/scripts/node-p1.cjs <p12>
docker run --rm --init --ipc=host --user "$(id -u):$(id -g)" -e HOME=/tmp -e NODE_PATH=/pwmods -v <p12>:<p12> -v /home/mherwig/dev/michael-herwig/arcana/crates/hex-ui/node_modules:/pwmods:ro -w <p12>/scripts mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5 node run.cjs <p12> chromium,firefox,webkit
```

## P-1: parse verdict on configuration

### Sources and expected outcome

The six sources were written, with the expected outcome per case, before the
first run. Each is `mermaid.parse(src)` after `mermaid.initialize`. Escapes
are JavaScript string escapes (`\n` is a line feed).

| case | source | expected |
|---|---|---|
| a | `%%{init: {"theme":"dark"}}%%\nflowchart TD\n  A-->B\n` | success with `config` `{theme:"dark"}` (the directive regex finds it on line 1) |
| b | `flowchart TD\n  A-->B %%{init: {"theme":"dark"}}%%\n  B-->C\n` | success with `config` `{theme:"dark"}` (the regex is not anchored to a line start) |
| c | `flowchart TD\n  A["x %%{init: {'theme':'dark'}}%% y"]\n  A-->B\n` | success with `config` `{theme:"dark"}` (the directive is stripped before the grammar sees the label) |
| d | `\n\n---\nconfig:\n  theme: dark\n---\nflowchart TD\n  A-->B\n` | throws (the front matter regex is anchored to the string start, so `---` then fails type detection) |
| e | `---\nconfig:\n  theme: dark\n---\nflowchart TD\n  A-->B\n` | success with `config` `{theme:"dark"}` (the front matter `config` key is merged) |
| f | `flowchart TD\n  A-->B\n` | success with `config` `{}` (control) |

Two extra sources use a key outside the locked list, to show what `config`
reports when the key is not stripped: `xa` is case (a) with
`{"darkMode":true}`, `xe` is case (e) with `darkMode: true`.

Pass rule (plan, row P-1): each of (a) to (e) either returns a non-empty
`config` or throws, in node and in all three engines; (f) returns an empty
`config`; never a success with an empty `config` for (a) to (e).

### Runs

Two boots, in node (full `mermaid` 12.4.1 on jsdom 31.0.1, DOMPurify bound to
the jsdom window) and in the sandboxed frame (tiny build) of each engine:

- **Final boot:** the C-3585 settings and the locked `secure` list (`theme` is
  in it).
- **Plain boot:** `{startOnLoad: false}` only, Mermaid's default `secure`.

### Results, final boot (C-3585 settings, locked `secure` list)

Node, Chromium, Firefox and WebKit gave the same cell in every row.

| case | result in node, chromium, firefox and webkit |
|---|---|
| a | success, `config` `{}` |
| b | success, `config` `{}` |
| c | success, `config` `{}` |
| d | throws `Parse error on line 1: / ---config:  theme: / ^ / Expecting 'NEWLINE', 'SPACE', 'GRAPH', got 'LINK'` |
| e | success, `config` `{}` |
| f | success, `config` `{}` |
| xa | success, `config` `{"darkMode":true}` |
| xe | success, `config` `{"darkMode":true}` |

### Results, plain boot (Mermaid's default `secure`)

Again identical in node and all three engines.

| case | result in node, chromium, firefox and webkit |
|---|---|
| a | success, `config` `{"theme":"dark"}` |
| b | success, `config` `{"theme":"dark"}` |
| c | success, `config` `{"theme":"dark"}` |
| d | throws, the same message as above |
| e | success, `config` `{"theme":"dark"}` |
| f | success, `config` `{}` |
| xa | success, `config` `{"darkMode":true}` |
| xe | success, `config` `{"darkMode":true}` |

### Verdict

| boot | runner | cases (a) to (e) that succeed with an empty `config` | (f) empty `config` | verdict |
|---|---|---|---|---|
| final | node | a, b, c, e | yes | FAIL |
| final | chromium | a, b, c, e | yes | FAIL |
| final | firefox | a, b, c, e | yes | FAIL |
| final | webkit | a, b, c, e | yes | FAIL |
| plain | node | none | yes | PASS |
| plain | chromium | none | yes | PASS |
| plain | firefox | none | yes | PASS |
| plain | webkit | none | yes | PASS |

Cause: `theme` is in `secure`, so Mermaid strips it from the `config` it
reports. Four cases are "success with empty config", which the pass rule
forbids. Rendering also ignores the directive (the P-2 sweep shows that no
locked key moves), so the result is inert, but the `config` refusal of
C-3585 never fires for a locked key. A directive or front matter on a key
outside the list does come back non-empty (`xa`, `xe`), so the `config`
check still catches those. Case (d) throws in every runner, and the control
(f) returns `config` `{}` everywhere.

The predictions written before the first run were all for a non-empty
`config`. They held for the plain boot and for (d) and (f), and were wrong for
(a), (b), (c) and (e) under the final boot. No engine deviates from node or
from another engine in any case.

### Fall-back that applies

The frame refuses on its own scan before `parse`: `error` kind `refused` when
the source holds `%%{` anywhere or its first non-blank line is `---`. The
`config` check stays for every case where `parse` does report it (keys
outside the list). S-3559 and the C-3594 directive item assert the scan, not
"`parse` returns `config`".

This is a records catch-up request: the text of `adr_0035` says the `config`
refusal catches a directive that slipped past preflight, and with the locked
list it does not for locked keys.

## P-2: boot settings and the locked list

### Method

- **Sweep:** for each of the 57 keys (the 19 top-level scalars of 12.4.1's
  config, the 35 object-valued blocks, the boot keys, and `dompurifyConfig`,
  `htmlLabels`, `fontFamily`, `look`, `layout`), in a fresh frame:
  1. `mermaid.initialize` with the final settings;
  2. snapshot `mermaid.mermaidAPI.getConfig()` and `getSiteConfig()`;
  3. `mermaid.render` of `%%{init: {<key>: <changed value>}}%%\nflowchart TD\n  A-->B`;
  4. snapshot again; `initialize` again; `mermaid.parse` of the same source;
     snapshot again;
  5. deep compare of every top-level key.
- **Changed values:** a boolean negated, a number plus 7, a string with `X`
  appended, an array extended, an object flipped per property, with
  overrides for `theme: dark`, `securityLevel: loose`, `startOnLoad: true`,
  `maxTextSize: 99999999`, `maxEdges: 99999`, `suppressErrorRendering: false`,
  `layout: dagre` (Mermaid's default is `elk`; a first run with `elk` tested
  nothing and was discarded), `look: handDrawn`,
  `dompurifyConfig: {ADD_TAGS: [script]}`, `secure: [x]`, `themeVariables`,
  and `railroad: {probe: 1}`.
- **Sensitivity control:** the same sweep with `secure` set to Mermaid's
  defaults only, to show that the directives do change keys when the lock is
  absent.
- **Directive path:** the sweep sent the directive straight to Mermaid,
  through a boot without the `config` refusal.
- **API shape:** `mermaid.getConfig` does not exist in 12.4.1 (`typeof` is
  `undefined`); the reads use `mermaid.mermaidAPI.getConfig()` and
  `getSiteConfig()`. The `mermaid` object keys are `contentLoaded, detectType,
  getRegisteredDiagramsMetadata, init, initialize, mermaidAPI, parse,
  parseError, registerExternalDiagrams, registerIconPacks,
  registerLayoutLoaders, render, run, setParseErrorHandler, startOnLoad`.
  The `mermaidAPI` keys are `defaultConfig, getConfig, getDiagramFromText,
  getSiteConfig, globalReset, initialize, parse, render, reset, setConfig,
  updateSiteConfig`.

### Final settings object (C-3585, as booted)

`secure` is computed in the frame; its value is the list below.

```json
{
 "startOnLoad": false,
 "securityLevel": "strict",
 "theme": "base",
 "themeVariables": {
  "fontFamily": "ui-monospace, \"SF Mono\", \"Cascadia Mono\", \"JetBrains Mono\", Menlo, Consolas, \"Liberation Mono\", monospace",
  "fontSize": "13px"
 },
 "themeCSS": ".node rect,.node polygon{stroke-width:1px}.edgeLabel{background:transparent}",
 "maxTextSize": 16384,
 "maxEdges": 200,
 "suppressErrorRendering": true,
 "secure": [ ...the locked list below... ]
}
```

`themeCSS` here is a scratch sample, not the value of C-3591.

### Locked list, verbatim

The sweep measured the first 48 entries. The orchestrator then added the last
9 (marked **added**) as defence in depth, so the final list has 57 entries and
the T11R12 boot test asserts all 57.

- Mermaid 12.4.1 defaults (6): `secure`, `securityLevel`, `startOnLoad`,
  `maxTextSize`, `suppressErrorRendering`, `maxEdges`.
- Keys the boot sets, beyond those (3): `theme`, `themeVariables`, `themeCSS`.
- Named extras (5): `dompurifyConfig`, `htmlLabels`, `fontFamily`, `look`,
  `layout`.
- Per-family blocks (34), enumerated from the object-valued keys of
  `mermaidAPI.getConfig()` before `initialize`, minus `themeVariables`, which
  is already listed: `flowchart`, `swimlane`, `agentflow`, `sequence`,
  `gantt`, `journey`, `class`, `state`, `er`, `pie`, `quadrantChart`,
  `xyChart`, `requirement`, `mindmap`, `ishikawa`, `kanban`, `timeline`,
  `gitGraph`, `c4`, `sankey`, `block`, `packet`, `treeView`, `architecture`,
  `eventmodeling`, `radar`, `usecase`, `venn`, `cynefin`, `grid`, `elk`,
  `layered`, `railroad`, `treemap`.
- **Added** top-level scalars that a directive can change (9): `arrowMarkerAbsolute`,
  `darkMode`, `deterministicIds`, `fontSize`, `forceLegacyMathML`,
  `handDrawnSeed`, `legacyMathML`, `logLevel`, `markdownAutoWrap`.

As the array the boot passes (the first 48 entries as measured, then the 9
added keys after `treemap`):

```json
["secure","securityLevel","startOnLoad","maxTextSize","suppressErrorRendering","maxEdges","theme","themeVariables","themeCSS","dompurifyConfig","htmlLabels","fontFamily","look","layout","flowchart","swimlane","agentflow","sequence","gantt","journey","class","state","er","pie","quadrantChart","xyChart","requirement","mindmap","ishikawa","kanban","timeline","gitGraph","c4","sankey","block","packet","treeView","architecture","eventmodeling","radar","usecase","venn","cynefin","grid","elk","layered","railroad","treemap","arrowMarkerAbsolute","darkMode","deterministicIds","fontSize","forceLegacyMathML","handDrawnSeed","legacyMathML","logLevel","markdownAutoWrap"]
```

The block names are 12.4.1's. A version bump must re-enumerate them; the boot
may compute the list from `getConfig()` at start, as the scratch boot does.

The 19 top-level scalars of 12.4.1's config are `theme, look, handDrawnSeed,
layout, maxTextSize, maxEdges, darkMode, fontFamily, logLevel, securityLevel,
startOnLoad, arrowMarkerAbsolute, secure, legacyMathML, forceLegacyMathML,
deterministicIds, fontSize, markdownAutoWrap, suppressErrorRendering`. The 48
measured entries leave nine of them unlocked, which are the nine added keys.

### Result per key

Identical in Chromium, Firefox and WebKit. Pass rule: every listed key is
unchanged after its directive in all three engines.

- **P-2 overall: FAIL on the cap row (`maxTextSize` does not refuse, see
  Caps; fall-back taken), PASS on the locked-key row.**
- **Locked-key row: PASS for the 48 listed keys**, except that the lock of
  `dompurifyConfig` is not exercised by this probe. No listed key changed in
  `getConfig()` or `getSiteConfig()` after a render of a source carrying its
  directive, nor after a parse of it. No listed-key directive moved any other
  key. The baseline render with no directive changes nothing. Every directive
  render completed (57 of 57 in each engine).
- **Sensitivity control:** with Mermaid's default `secure` only, the same
  directives change 40 of the 48 keys: `theme`, `themeVariables`, `themeCSS`,
  `look`, `layout`, `htmlLabels`, `fontFamily`, and 33 of the 34 blocks (all
  but `railroad`). The 8 insensitive keys are the six keys Mermaid locks by
  default, `dompurifyConfig` and `railroad`. `railroad` is an empty block, so
  a directive adds nothing even unlocked. `dompurifyConfig` stays `undefined`
  after a directive even without the lock, so this probe does not exercise
  its lock.
- **Keys outside the 48 that a directive can change** under the final list,
  in all three engines: `arrowMarkerAbsolute`, `darkMode`,
  `deterministicIds`, `fontSize`, `forceLegacyMathML`, `handDrawnSeed`,
  `legacyMathML`, `logLevel`, `markdownAutoWrap`. They sit outside the plan's
  pass rule, and preflight and the frame scan refuse directives before they
  reach Mermaid. The orchestrator added them to `secure` as the 9 added keys
  above. They were added, not swept: they were not re-swept after the
  addition, and T11R12's boot test sweeps all 57.

| key group | in the 48 | directive moves it (final list) | directive moves it (default `secure`) |
|---|---|---|---|
| 6 Mermaid defaults | yes | no | no |
| `theme`, `themeVariables`, `themeCSS` | yes | no | yes |
| `dompurifyConfig` | yes | no | no |
| `htmlLabels`, `fontFamily`, `look`, `layout` | yes | no | yes |
| 33 of the 34 blocks | yes | no | yes |
| `railroad` | yes | no | no |
| 9 added scalars | no (added) | yes | no |

Fall-back for a key the list fails to lock: none needed, 0 of 48 failed. The
plan's fall-back (call `mermaid.initialize` with the final settings before
each render and compare the locked keys of `getConfig()` after it, a
difference being `error` kind `render`) stays unused.

### Caps

Boot values `maxTextSize: 16384` and `maxEdges: 200`, final boot, the same
result in all three engines.

| case | chars / bytes | result |
|---|---|---|
| `comment16384` | 16384 / 16384 | parse ok; render ok |
| `comment16385` | 16385 / 16385 | parse ok; render ok |
| `comment20000` | 20000 / 20000 | parse ok; render ok |
| `label16384` | 16384 / 16384 | parse ok; render ok |
| `label16385` | 16385 / 16385 | parse ok; render ok, **substituted** size-exceeded diagram |
| `label20000` | 20000 / 20000 | parse ok; render ok, **substituted** size-exceeded diagram |
| `multibyte10000chars` | 10017 / 20017 | parse ok; render ok |
| `edges200` | 1213 / 1213 | parse ok; render ok |
| `edges201` | 1219 / 1219 | parse throws `Edge limit exceeded. 200 edges found, but the limit is 200.`; render throws the same |

- **`maxEdges: 200` refuses.** 200 edges parse and render; 201 edges throw
  from both `parse` and `render`. The check lives in the flowchart and
  agent-flow databases only, so sequence, state, class and ER have no edge
  cap.
- **`maxTextSize: 16384` does not refuse.** Mermaid counts UTF-16 units after
  it strips comment lines. On overflow `render` resolves successfully with a
  substituted diagram that reads "Maximum text size in diagram exceeded", and
  `parse` accepts the original source. A 16,385-character source of `%%`
  comment padding renders normally, a 16,385-character node label renders the
  substitute, and a 10,017-character, 20,017-byte source passes: characters
  are counted, not bytes.

### Error SVG

`suppressErrorRendering: true`: after failed renders (flowchart syntax error,
no diagram type, sequence syntax error; with and without a container
argument), 0 elements remain in the document outside the target container
and no "Syntax error" text appears, in all three engines. The control with
`suppressErrorRendering: false` leaves 15 to 16 elements (`div#derr<N>`,
`svg#err<N>` and others) in `body` when no container is given, and puts the
error SVG into the container when one is given. Error SVG drawn despite the
setting: no.

### Detector

`mermaid.detectType(text)` exists (typed in the `Mermaid` interface). Before
the first `mermaid.initialize` it throws `No diagram type detected matching
given configuration for text: ...` even for a valid flowchart, because the
detector registry fills on `initialize`. After `initialize` it returns the
same key as the `diagramType` of `mermaid.parse` for every probed header, in
all three engines. The boot therefore calls it after `initialize`.

With the tiny build, `flowchart-elk TD` also detects as `flowchart-v2` (no
elk in tiny), so the header check (`flowchart`, `graph`) stays the server
preflight's job, not the detector's.

### Type set of the five C-3502 keys

Identical across the detector, `parse` and the three engines.

| header | `diagramType` |
|---|---|
| `flowchart` or `graph`, each with `TD`, `TB`, `BT`, `LR`, `RL` | `flowchart-v2` |
| `sequenceDiagram` | `sequence` |
| `stateDiagram-v2` and `stateDiagram` | `stateDiagram` |
| `classDiagram` | `classDiagram` |
| `erDiagram` | `er` |

The type set is `{flowchart-v2, sequence, stateDiagram, classDiagram, er}`.
Other families in the tiny build return their own keys (`gantt`, `pie`,
`journey`, `gitGraph`, `timeline`, `c4`, `block`, `requirement`,
`quadrantChart`, `xychart`, `sankey`, `kanban`, `packet`); `mindmap` and
`architecture-beta` throw in the tiny build. A header after a leading comment
or an `accTitle` line detects as its family. The five-key header set is the
C-3502 table (lines 362 to 370 of `adr_0035`).

### `render` path sanity

A `render` message through the scratch C-3586 path (parse, `config` refusal,
render, `size`) answers `size {w:168,h:153}` for the control (f) and also for
case (a), the directive on line 1. The `config` refusal did not fire for (a),
for the same reason as in P-1.

### Fall-backs that apply

| Probe row | Applies | Fall-back |
|---|---|---|
| P-1: empty `config` for (a), (b), (c), (e) under the final boot | yes | frame scan before `parse`: `error` kind `refused` when the source holds `%%{` anywhere or the first non-blank line is `---`; keep the `config` refusal for keys outside the list |
| P-2: a key the list fails to lock | no (0 of 48) | none |
| P-2: `maxTextSize` does not refuse | yes | the boot checks the source length itself (at most 16,384 bytes, by `TextEncoder`) and posts `error` kind `render`; the scratch measurement counts characters, so the byte check is the stricter one |
| P-2: `maxEdges` does not refuse | no, it refuses | optional second check from the model accessors (at most 200) |
| P-2: error SVG despite `suppressErrorRendering` | no | none |
| P-2: no type detector | no, `mermaid.detectType` exists | call it after `initialize` |

## P-3: stall and memory at the caps

### Method

- **Stall:** a `requestAnimationFrame` loop on the parent page runs from frame
  creation to the frame's `size` or `error` post plus 200 ms. The figure is the
  largest gap between two callbacks. Five runs per cell, each with a fresh
  frame in the same page. The frame is created in the same renderer as the
  page in all three engines (process lists in P-4). The first run of a cell
  is usually the largest: the 3 MB script comes from the browser's memory
  cache after it. The render-only gap (from the `render` post) equals the
  whole-window figure in every cell, because the longest gap is the render
  itself. The idle control (no frame, 1 s) is 17 ms in Chromium and Firefox and
  17 to 93 ms in WebKit.
- **Memory:** proportional set size (PSS), summed from
  `/proc/<pid>/smaps_rollup` of every process in the container except pid 1,
  the node runner and the node Playwright driver (Chromium 6 processes,
  Firefox 7, WebKit 4). The figure is the median of 3 samples 1 s apart, taken
  2.5 s after the last frame posted its size (scroll tests: after the last
  scroll step), in a fresh browser context per phase. It includes the idle
  browser baseline.
- **Memory mix:** block i of 32 uses `flowchart`, `sequence`, `state`, `class`,
  `er` in turn (i mod 5). "1 live" is block 0 (a flowchart), "6 live" is blocks
  0 to 5, "32 live" is all 32.
- **Scroll test:** 32 stages of 500 px, viewport 1280 x 720, scroll step 500
  px, down to the end and back. A stage gets a frame when it is within one
  viewport height of the visible area and loses it beyond two. At most N frames
  are live (N = 6, then 3): when the set is full and a nearer stage wants a
  frame, the farthest live frame is removed first. None was removed while
  within one viewport. The next frame is created only after the previous one
  posted `size` or `error`. "Fresh same set" builds, in a new context, the
  frames that were live after the scroll back. Per repeat: no frame, 1, 6 (and
  3), 32 live, scroll test with cap 6, scroll test with cap 3.
- **Pass rules (plan, § Probes):** stall of at most 1,000 ms per family at its
  cap; PSS after scroll end and back at most 1.25 times the six-live figure
  (the three-live figure for the cap 3 re-measure); live frame count never
  above the cap.
- **Repeats:** three, each a fresh browser launch.

### Stall per family

Longest parent rAF gap in ms, the maximum of 5 cold runs per cell. The braces
hold the five per-run values and the brackets the highest load reading over
the batch. The last column takes the maximum over the repeats taken below
load 8 only (Firefox `er` repeat 1 read 7.99, shown as 8.0, and is treated as
loaded). Every cell ended with outcome `size`.

| family | engine | repeat 1 | repeat 2 | repeat 3 | max of repeats (ms) |
|---|---|---|---|---|---|
| flowchart | chromium | **1550** [2.0] {1550, 1450, 1433, 1467, 1417} | **2233** [7.9] {2233, 1900, 1850, 1617, 1633} | **1667** [10.7] (loaded) {1667, 1517, 1517, 1500, 1467} | 2233 (2 unloaded) |
| flowchart | firefox | **1733** [10.6] (loaded) {1733, 1483, 1434, 1401, 1367} | **1766** [11.5] (loaded) {1716, 1583, 1666, 1534, 1766} | **1600** [2.5] {1600, 1417, 1500, 1500, 1516} | 1600 (1 unloaded) |
| flowchart | webkit | **1765** [7.9] {1612, 23, 1495, 1626, 1765} | **1564** [5.0] {1564, 23, 1564, 1521, 1550} | **2748** [48.3] (loaded) {2714, 40, 2623, 2669, 2748} | 1765 (2 unloaded) |
| sequence | chromium | **267** [2.0] {267, 250, 233, 233, 217} | **267** [7.9] {267, 250, 250, 250, 250} | **250** [9.7] (loaded) {250, 250, 233, 233, 250} | 267 (2 unloaded) |
| sequence | firefox | **284** [9.5] (loaded) {284, 234, 233, 233, 233} | **301** [10.1] (loaded) {301, 250, 233, 233, 249} | **300** [2.8] {300, 267, 284, 250, 250} | 300 (1 unloaded) |
| sequence | webkit | **380** [6.8] {380, 275, 283, 276, 317} | **353** [4.8] {353, 283, 285, 261, 249} | **506** [46.1] (loaded) {506, 382, 379, 380, 382} | 380 (2 unloaded) |
| state | chromium | **2167** [2.0] {2167, 2083, 2083, 2067, 2083} | **2283** [7.7] {2283, 2150, 2167, 2167, 2183} | **2350** [9.3] (loaded) {2350, 2200, 2233, 2183, 2233} | 2283 (2 unloaded) |
| state | firefox | **2217** [8.9] (loaded) {1900, 1950, 2150, 2217, 2083} | **1983** [9.7] (loaded) {1983, 1934, 1883, 1900, 1833} | **2034** [2.8] {1917, 1883, 2034, 1967, 1967} | 2034 (1 unloaded) |
| state | webkit | **2362** [7.6] {2362, 20, 2137, 2251, 2317} | **2054** [4.6] {2054, 20, 1902, 1861, 1871} | **3210** [46.8] (loaded) {3138, 25, 3191, 3210, 3136} | 2362 (2 unloaded) |
| class | chromium | **2800** [2.0] {2800, 2667, 2667, 2633, 2650} | **2950** [7.8] {2950, 2850, 2750, 2733, 2783} | **3050** [8.9] (loaded) {2950, 2867, 2800, 2817, 3050} | 2950 (2 unloaded) |
| class | firefox | **2783** [8.6] (loaded) {2783, 2517, 2717, 2600, 2433} | **2501** [8.2] (loaded) {2450, 2316, 2333, 2416, 2501} | **2667** [3.9] {2650, 2616, 2667, 2501, 2634} | 2667 (1 unloaded) |
| class | webkit | **3130** [7.6] {3018, 2965, 2830, 3130, 2951} | **2777** [5.6] {2664, 2572, 2560, 2574, 2777} | **4656** [46.2] (loaded) {4561, 4390, 4656, 4412, 4434} | 3130 (2 unloaded) |
| er | chromium | **1667** [3.3] {1667, 1583, 1567, 1567, 1567} | **1717** [7.7] {1717, 1617, 1617, 1583, 1567} | **1950** [7.3] {1933, 1733, 1950, 1750, 1800} | 1950 (3 unloaded) |
| er | firefox | **1783** [8.0] (loaded) {1783, 1700, 1718, 1667, 1617} | **1734** [7.3] {1734, 1550, 1634, 1616, 1633} | **1733** [3.9] {1733, 1600, 1700, 1599, 1567} | 1734 (2 unloaded) |
| er | webkit | **2694** [8.0] (loaded) {2192, 18, 2315, 2694, 2173} | **1835** [5.7] {1835, 1763, 1695, 1713, 1582} | **2809** [43.4] (loaded) {2793, 2753, 2140, 2381, 2809} | 1835 (1 unloaded) |

Notes on the table:

- **WebKit run 2:** in the WebKit cells of `flowchart` and `state` (all three
  repeats) and of `er` (repeat 1), the second run shows 18 to 40 ms (the render
  finished without a visible stall, rAF count normal) while the other four
  runs show 1.5 to 4.6 s. Unexplained. The cell maximum is unaffected. WebKit ticks rAF only 2 to 14 times per run, because
  it is blocked for most of the window.
- **Above 1,000 ms at every load, including 2.0.** The four failing families
  exceed 1,000 ms in every cell, at every load reading from 2.0 to 48.3
  (Chromium `flowchart` 1550 ms, `state` 2167 ms and `class` 2800 ms at load
  2.0). Load moves a figure by a few hundred ms at most in the cells compared:
  Chromium `flowchart` is 1550 ms at load 2.0 and 1667 ms at load 10.7.
- **Highest value at any load** for `sequence`: 506 ms (WebKit, load 46.1).

### Stall verdict per family

The four failing families failed at loads 2.0 to 7.9: Chromium repeat 1 at
2.0, Firefox repeat 3 at 2.5 to 3.9, WebKit repeat 2 at 4.6 to 5.7. Their gap
is above 1,000 ms at every load, including 2.0, so each is FAIL, not
inconclusive. The figures in the table are the maxima over the repeats taken
below load 8. The pass rule is at most 1,000 ms.

| family | chromium | firefox | webkit | verdict | `frame` flag |
|---|---|---|---|---|---|
| `sequence` | 267 | 300 | 380 | PASS | true |
| `flowchart` | 2233 | 1600 | 1765 | FAIL | false |
| `state` | 2283 | 2034 | 2362 | FAIL | false |
| `class` | 2950 | 2667 | 3130 | FAIL | false |
| `er` | 1950 | 1734 | 1835 | FAIL | false |

Every one of the five runs of every repeat is above 1,000 ms for the four
failing families, except the WebKit second runs of the note above.
All figures in ms.

Fall-back that applies to `flowchart`, `state`, `class` and `er`: their `frame`
flag in `TABLE` is false (option E, C-3593), applied by a C-009 integration
commit once T11R4 has merged and before T11R12. T11R17 re-measures on an idle
CI runner, and the flag flips back when the re-measure passes. Lowering their
caps instead is a records request. `sequence` keeps `frame` true.

### Live count

PASS. The live count never exceeded the cap in any run (6 with cap 6, 3 with
cap 3). It was asserted from page state and from the DOM `iframe` count after
every creation: 0 violations in 9 scroll runs with cap 6 and 9 with cap 3.

### Memory, cap 6

PSS in MB, `[load max]` beside each figure, `(loaded)` at 8 or more. The load
beside a static phase is the highest reading over that phase. Beside "scroll
at end" it is the highest reading over the whole scroll cell. Beside "scroll
back" it is the highest of the two readings taken after the back scroll and
after its sample (two decimals). Beside "fresh same set" it is the highest
reading over the control cell. The two right columns are the pass ratio (rule:
at most 1.25 against the six-live figure) and the ratio against a fresh page
holding the same frames.

| engine | repeat | no frame | 1 live | 6 live | 32 live | scroll at end | scroll back (live n) | fresh same set | back / 6-live | back / fresh |
|---|---|---|---|---|---|---|---|---|---|---|
| chromium | 1 | 169.2 [2.2] | 362.4 [2.0] | 455.7 [2.4] | 918.4 [7.3] | 491 [10.6] (loaded) | 517.6 [10.56] (loaded) (5) | 454.6 [12.3] (loaded) | 1.14 | 1.14 |
| chromium | 2 | 171.5 [6.0] | 362.1 [5.5] | 453.7 [5.2] | 925.3 [4.4] | 498.9 [10.4] (loaded) | 611.7 [10.40] (loaded) (5) | 450.6 [9.8] (loaded) | 1.35 | 1.36 |
| chromium | 3 | 172.9 [4.4] | 361.9 [4.0] | 454 [3.7] | 925.9 [3.2] | 508.3 [3.7] | 464 [2.20] (5) | 391.3 [2.2] | 1.02 | 1.19 |
| firefox | 1 | 426.6 [5.2] | 574.6 [5.2] | 760.7 [6.1] | 1442.7 [6.1] | 1103.6 [7.9] | 1310.9 [7.93] (5) | 751.3 [7.9] | 1.72 | 1.74 |
| firefox | 2 | 424.9 [4.8] | 613.4 [4.8] | 734 [6.0] | 1398.7 [9.1] (loaded) | 1115.8 [9.1] (loaded) | 1356 [4.35] (5) | 750.2 [5.4] | 1.85 | 1.81 |
| firefox | 3 | 409.9 [10.3] (loaded) | 603.4 [12.9] (loaded) | 936.4 [17.1] (loaded) | 1584 [18.8] (loaded) | 1024.2 [53.6] (loaded) | 875.4 [53.57] (loaded) (5) | 664.3 [51.8] (loaded) | 0.93 | 1.32 |
| webkit | 1 | 269.9 [10.1] (loaded) | 534.6 [10.3] (loaded) | 691.3 [10.2] (loaded) | 1480.3 [8.9] (loaded) | 1421.3 [6.3] | 1635.3 [3.62] (5) | 660.3 [6.9] | 2.37 | 2.48 |
| webkit | 2 | 266.5 [5.6] | 539 [5.6] | 703.3 [5.2] | 1490.9 [4.8] | 1547.4 [8.5] (loaded) | 1665.9 [8.54] (loaded) (5) | 652.8 [8.5] (loaded) | 2.37 | 2.55 |
| webkit | 3 | 270.5 [12.8] (loaded) | 543 [11.5] (loaded) | 698.7 [10.6] (loaded) | 1426.4 [9.2] (loaded) | 1253.9 [11.8] (loaded) | 1755.5 [10.91] (loaded) (5) | 645 [10.5] (loaded) | 2.51 | 2.72 |

Scroll test counters, cap 6. The same in all nine runs: max live 6, max DOM
iframes 6, times over 6: 0, created 59, removed 54, evicted while within one
viewport 0, outcomes `{"size":59}`, no errors.

Verdict, cap 6: FAIL in every engine. The figure after scroll end and back is
above 1.25 times the six-live figure in at least one repeat per engine. The
maximum ratios are 1.35 (Chromium), 1.85 (Firefox) and 2.51 (WebKit).
Chromium passes in two of three repeats (1.14, 1.35, 1.02), so cap 6 is not
reliable even there. The run's ruling counts memory figures regardless of
load. The loaded marks matter here, so for the record: Firefox six-live read
936.4 MB at load 17.1 (repeat 3) against 734.0 and 760.7 MB at loads 6.0 and
6.1 (repeats 2 and 1), which is why the repeat 3 ratio is 0.93. The Firefox
FAIL stands on repeat 1 alone, where every figure was taken below load 8
(ratio 1.72). The Chromium FAIL rests on repeat 2, whose scroll-back figure was
read at load 10.40. The WebKit ratios (2.37, 2.37, 2.51) are far above 1.25 at
loads from 3.6 to 10.9. The fall-back applies: live cap 3, re-measured.

### Memory, cap 3 re-measure

PSS in MB with 3 live frames (static), after scroll end, after scroll back
(live n), the fresh same set, and the pass ratio back / 3-live (rule: at most
1.25). The loads are read as in the cap 6 table: beside "scroll back" the
highest of two readings after the back scroll (two decimals), beside "fresh
same set" the highest reading over the control cell.

| engine | repeat | 3 live | scroll at end | scroll back (live n) | fresh same set | back / 3-live | back / fresh | max live | max DOM iframes | over 3 | created | removed | outcomes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| chromium | 1 | 441.4 [6.4] | 466.4 [10.0] (loaded) | 446.4 [10.03] (loaded) (3) | 444.8 [9.87] (loaded) | 1.01 | 1.00 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| chromium | 2 | 444.9 [11.3] (loaded) | 455.3 [10.8] (loaded) | 448.5 [9.12] (loaded) (3) | 447.4 [8.39] (loaded) | 1.01 | 1.00 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| chromium | 3 | 444.4 [10.4] (loaded) | 471.8 [10.0] (loaded) | 449.6 [6.65] (3) | 446.2 [6.59] | 1.01 | 1.01 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| firefox | 1 | 552.2 [11.0] (loaded) | 1283.9 [13.3] (loaded) | 1958.9 [10.13] (loaded) (3) | 567.4 [10.20] (loaded) | 3.55 | 3.45 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| firefox | 2 | 582 [8.6] (loaded) | 1081.3 [8.1] (loaded) | 1097.6 [8.02] (loaded) (3) | 566.7 [8.35] (loaded) | 1.89 | 1.94 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| firefox | 3 | 567.1 [8.0] (loaded) | 1190.5 [8.9] (loaded) | 1122.1 [8.73] (loaded) (3) | 585.8 [8.03] (loaded) | 1.98 | 1.92 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| webkit | 1 | 562.2 [14.0] (loaded) | 1391.9 [14.0] (loaded) | 1656.7 [13.25] (loaded) (3) | 536.8 [13.15] (loaded) | 2.95 | 3.09 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| webkit | 2 | 563.9 [9.9] (loaded) | 1406.2 [11.1] (loaded) | 1723.5 [11.05] (loaded) (3) | 544.1 [10.94] (loaded) | 3.06 | 3.17 | 3 | 3 | 0 | 61 | 58 | {"size":61} |
| webkit | 3 | 562.7 [6.9] | 1597.2 [6.4] | 1572.2 [3.64] (3) | 547.7 [3.22] | 2.79 | 2.87 | 3 | 3 | 0 | 61 | 58 | {"size":61} |

Verdict, cap 3: Chromium PASS (ratio 1.01 in all three repeats, equal to a
fresh page with the same frames). Firefox FAIL (1.89 to 3.55). WebKit FAIL
(2.79 to 3.06). The verdict holds with or without the loaded repeats: the
Firefox and WebKit ratios are far above 1.25 at every load, including the
unloaded WebKit repeat 3 (2.79 at loads 3.6 to 6.9). Live cap 3 stands,
because C-3587 says "at most 6" and permits it, and a leak is named below.

### Live cap

3. The live count never exceeded 3 (61 frames created, 58 removed, 0 times
over 3, 0 evicted within one viewport).

### Leak

In Firefox and WebKit, removing a frame does not return its memory. PSS after
scroll end and back is 1.1 to 2.0 GB with 3 live frames, against 0.55 GB for
the same 3 frames created fresh. This is consistent with PSS tracking the
number of frames created (59 per scroll test with cap 6, 61 with cap 3) and
not the live count. The runs cannot separate the two, because 59 against 61
frames created is too small a spread; a test that varies the frames created
at a fixed live count would. Chromium returns it: 446 to 450 MB after the
scroll with 3 live frames, against 444 to 447 MB fresh.

Not tested: whether a longer idle time, a forced GC or a context close frees
the memory (the sample is taken 2.5 s after the last scroll step). The cause,
a deferred collection of the removed frame's realm against retained process
memory, is open.

Records request wording: "Firefox 159 and WebKit 27.2 (Playwright headless)
keep the memory of removed Mermaid frames; the frame count cap bounds live
frames, not process memory".

### Ceiling for the 32-block test

The ceiling is the measured maximum times 1.25, with cap 3, over the three
repeats, taking the larger of scroll end and scroll back. The figure is
container-wide PSS of all browser processes, so it includes the idle browser
baseline (no frame: Chromium 169 to 173 MB, Firefox 410 to 427 MB, WebKit 266
to 270 MB).

| engine | measured max (MB), load | ceiling (MB) | note |
|---|---|---|---|
| chromium | 471.8 [10.0] (loaded) | 590 | scroll end, repeat 3 |
| firefox | 1958.9 [10.13] (loaded) | 2,449 | scroll back, repeat 1 |
| webkit | 1723.5 [11.05] (loaded) | 2,155 | scroll back, repeat 2; 2,154.4 rounded up; the scroll-end maximum 1597.2 [6.4] would give 1,997 |

All three maxima were read at a load above 9.9. The run's ruling counts
memory figures regardless of load.

With cap 6 the maxima were Chromium 611.7, Firefox 1356.0 and WebKit 1755.5
MB (not the ceiling, because cap 6 failed).

The Firefox and WebKit ceilings lie above their all-32-live figures (Firefox
1398.7 to 1584 MB, WebKit 1426.4 to 1490.9 MB at 32 live frames, cap 6 table),
so a 32-block test with a ceiling of 2,449 MB or 2,155 MB cannot catch a
regression that keeps all 32 frames live in those engines. In Chromium the
32-live figure (918.4 to 925.9 MB) is above its ceiling of 590 MB, so the
test would catch it there.

### Fall-backs that apply

| Probe row | Applies | Fall-back |
|---|---|---|
| P-3 stall: `sequence` over 1,000 ms | no (267 / 300 / 380 ms) | none |
| P-3 stall: `flowchart`, `state`, `class`, `er` over 1,000 ms | yes, in all three engines | `frame` flag false in `TABLE` (option E, C-3593), applied by a C-009 integration commit after T11R4 and before T11R12; T11R17 re-measures on an idle CI runner; flipped back when it passes; lowering their caps is a records request |
| P-3 memory: cap 6 | yes, in every engine | live cap 3, re-measured |
| P-3 memory: cap 3 | yes, Firefox and WebKit | cap 3 stands; the leak is a records request |
| P-3 live count above the cap | no | none |

## P-4: the other loopback name

### Method

- **Question:** does a frame served from the other loopback name (`localhost`
  for a page on `127.0.0.1`, and the reverse) unblock the page during a
  render? The plan keeps the cross-name frame only when the gap is near 100
  ms in every engine.
- **Fixtures:** the largest corpus flowchart by byte size, and the at-cap
  flowchart `crates/hex/tests/fixtures/t11/at-cap/flowchart.mmd`. The corpus
  one is
  `crates/hex/tests/fixtures/diagrams/repo/agents-adrs-adr-0009-system-design-351.mmd`
  (1,687 bytes, header `graph TD`), chosen among the files of `repo/`,
  `note/` and `docs/` whose header is `flowchart` or `graph`. The `hostile/`
  set is excluded, as the corpus excludes it from its pass rate.
- **Combinations** (page host - frame host; `127` is `127.0.0.1`, `lh` is
  `localhost`): `127-127` and `lh-lh` (same name), `127-lh` and `lh-127`
  (cross name).
- **Gap:** the P-3 rAF measurement, 5 cold runs per cell, 3 repeats, each
  with a fresh browser launch and a fresh context and page per cell.
- **Process isolation:** the process list of the container (count by kind and
  command) with the page only, with a same-name frame, with an other-name
  frame, and with an other-name frame in a fresh context holding nothing
  else.
- **CSP violations:** `securitypolicyviolation` listeners in the page and in
  the frame. The frame's listener is registered by `boot.js` before the first
  message, so a violation of the frame's own script loads before it ran is not
  covered; the page and the frame loaded and rendered in every run.
- **Messages:** the page accepts a message only when `event.source` is the
  frame window and `event.origin === "null"`.
- **Page CSP:** `frame-src` names both loopback names.

### Gap per combination

Longest parent rAF gap in ms, the maximum of 5 cold runs per cell. Braces hold
the five per-run values and brackets the highest load reading over the batch.
The last column takes the maximum over the repeats taken below load 8.

| fixture | combo | engine | repeat 1 | repeat 2 | repeat 3 | max of unloaded repeats |
|---|---|---|---|---|---|---|
| atcap | 127-127 | chromium | **1600** [3.2] {1600, 1517, 1450, 1483, 1517} | **1600** [6.5] {1600, 1500, 1567, 1517, 1550} | **1817** [7.2] {1817, 1667, 1617, 1583, 1533} | 1817 |
| atcap | 127-127 | firefox | **1533** [6.9] {1483, 1334, 1467, 1401, 1533} | **1567** [6.3] {1499, 1334, 1434, 1350, 1567} | **1500** [5.1] {1500, 1383, 1434, 1366, 1450} | 1567 |
| atcap | 127-127 | webkit | **2317** [7.9] {2317, 1747, 1709, 1654, 1846} | **1905** [6.7] {1905, 1867, 1733, 1777, 1752} | **1721** [35.5] (loaded) {1721, 1634, 1637, 1539, 1526} | 2317 |
| atcap | lh-lh | chromium | **1567** [2.7] {1567, 1467, 1417, 1450, 1500} | **1700** [5.8] {1600, 1517, 1533, 1500, 1700} | **1817** [7.5] {1683, 1817, 1667, 1650, 1500} | 1817 |
| atcap | lh-lh | firefox | **1633** [6.5] {1633, 1484, 1483, 1350, 1450} | **1500** [6.6] {1500, 1350, 1467, 1467, 1450} | **1583** [4.8] {1583, 1367, 1417, 1384, 1451} | 1633 |
| atcap | lh-lh | webkit | **1799** [7.5] {1771, 1799, 1747, 1761, 1753} | **1799** [6.5] {1799, 1761, 1742, 1604, 1537} | **1619** [31.1] (loaded) {1619, 1489, 1530, 1469, 1499} | 1799 |
| atcap | 127-lh | chromium | **1600** [2.3] {1600, 1467, 1433, 1467, 1483} | **1733** [5.8] {1733, 1517, 1467, 1517, 1600} | **1817** [6.9] {1817, 1633, 1750, 1717, 1767} | 1817 |
| atcap | 127-lh | firefox | **1784** [6.7] {1550, 1500, 1751, 1600, 1784} | **1950** [5.6] {1950, 1866, 1616, 1451, 1484} | **1950** [5.6] {1950, 1583, 1650, 1533, 1667} | 1950 |
| atcap | 127-lh | webkit | **1728** [7.5] {1613, 1512, 1546, 1728, 1508} | **1770** [6.2] {1770, 1579, 1611, 1695, 1652} | **1650** [26.6] (loaded) {1650, 1572, 1574, 1650, 1543} | 1770 |
| atcap | lh-127 | chromium | **1617** [2.3] {1617, 1467, 1433, 1450, 1467} | **1700** [5.5] {1617, 1517, 1583, 1700, 1567} | **1617** [6.3] {1617, 1500, 1467, 1517, 1533} | 1700 |
| atcap | lh-127 | firefox | **1500** [6.0] {1500, 1350, 1450, 1366, 1417} | **1501** [5.4] {1501, 1350, 1467, 1317, 1467} | **1749** [7.1] {1749, 1583, 1650, 1500, 1667} | 1749 |
| atcap | lh-127 | webkit | **1720** [7.4] {1615, 1521, 1590, 1700, 1720} | **2571** [5.8] {2571, 1935, 1706, 1649, 1583} | **1580** [21.5] (loaded) {1580, 1526, 1533, 1524, 1500} | 2571 |
| corpus | 127-127 | chromium | **217** [3.2] {217, 167, 200, 200, 183} | **217** [6.9] {217, 183, 183, 183, 183} | **267** [7.0] {267, 183, 200, 217, 200} | 267 |
| corpus | 127-127 | firefox | **283** [7.2] {283, 200, 200, 233, 200} | **266** [6.8] {266, 216, 200, 200, 200} | **283** [4.3] {283, 200, 200, 200, 200} | 283 |
| corpus | 127-127 | webkit | **378** [7.9] {378, 257, 217, 230, 279} | **284** [5.6] {284, 243, 239, 234, 240} | **281** [38.0] (loaded) {281, 224, 205, 217, 186} | 378 |
| corpus | lh-lh | chromium | **233** [3.0] {233, 200, 200, 200, 183} | **250** [5.9] {233, 200, 183, 250, 200} | **233** [7.2] {217, 200, 200, 233, 183} | 250 |
| corpus | lh-lh | firefox | **350** [6.5] {350, 233, 250, 300, 216} | **300** [6.6] {300, 200, 201, 217, 200} | **366** [5.0] {366, 200, 183, 200, 233} | 366 |
| corpus | lh-lh | webkit | **395** [7.4] {395, 221, 215, 233, 200} | **311** [6.7] {311, 245, 202, 220, 216} | **266** [31.1] (loaded) {266, 204, 201, 189, 185} | 395 |
| corpus | 127-lh | chromium | **217** [2.5] {217, 183, 200, 200, 183} | **267** [5.7] {267, 233, 200, 200, 233} | **233** [7.5] {217, 200, 183, 217, 233} | 267 |
| corpus | 127-lh | firefox | **300** [6.7] {300, 233, 216, 217, 217} | **268** [5.6] {267, 200, 217, 233, 268} | **300** [5.2] {300, 283, 267, 234, 233} | 300 |
| corpus | 127-lh | webkit | **286** [7.5] {286, 230, 202, 246, 200} | **268** [6.2] {268, 201, 192, 200, 183} | **263** [28.5] (loaded) {263, 187, 183, 211, 201} | 286 |
| corpus | lh-127 | chromium | **217** [2.3] {217, 167, 183, 183, 183} | **300** [5.5] {300, 200, 233, 200, 200} | **233** [6.8] {233, 183, 200, 217, 183} | 300 |
| corpus | lh-127 | firefox | **266** [6.1] {266, 200, 217, 200, 217} | **300** [5.6] {300, 233, 233, 216, 217} | **383** [7.1] {383, 200, 249, 250, 282} | 383 |
| corpus | lh-127 | webkit | **263** [7.3] {263, 206, 185, 179, 191} | **300** [5.8] {300, 188, 202, 188, 177} | **264** [23.2] (loaded) {264, 193, 189, 198, 188} | 300 |

The gap on the other name equals the gap on the same name. At-cap flowchart,
maximum over the unloaded repeats: same name 1567 to 2317 ms, cross name 1700
to 2571 ms. Corpus flowchart: same name 250 to 395 ms, cross name 267 to 383
ms. No engine comes near 100 ms: the cross-name frame does not unblock the
page.

### Process isolation

No engine puts the other-name frame in its own process. The counts are the
same with no frame, with a same-name frame, with an other-name frame, and with
the other-name frame alone in a fresh context, on both page hosts and in all
three repeats.

| engine | renderer or content processes | processes in total | change with a frame |
|---|---|---|---|
| chromium (headless shell) | 1 `--type=renderer` | 6 | none |
| firefox | 1 `Web Content` | 7 | none |
| webkit (WPE `MiniBrowser`) | 1 `WPEWebProcess` | 4 | none |

Limit: headless Playwright builds. A headed Chromium with site isolation was
not measured.

### Violations and messages

- **CSP violations:** 0 in the page and 0 in the frame, in all 24 cells x 3
  repeats x 5 runs, in all three engines (the frame listener limit is in the
  method).
- **Frame origin:** the frame's `locationOrigin` was the other name in the
  cross-name cells (`localhost` for `127-lh`, `127.0.0.1` for `lh-127`), so the
  frame did load from the other name.
- **Messages:** messages with origin `"null"` were accepted (3 per run: `ready`,
  `size`, probe result) and none was rejected, in all cells.
- **Outcome:** `size` in every cell.

### What a cross-name frame needs

Reasoned from the harness, not measured separately. The frame's origin check
of C-3584 (`event.origin` equals `new URL(location.href).origin`) drops
messages from a page on the other name, so the probe boot accepted both
loopback origins by name. A kept cross-name frame needs that check widened,
which is a second reason against it.

### Verdict

**DROP.** No engine comes near 100 ms with the frame on the other name
(1.7 to 2.6 s on the at-cap flowchart, against 1.6 to 2.3 s on the same name),
no headless engine isolates the frame in its own process, 0 CSP violations,
and `"null"`-origin messages pass. The
residual-risk item of the plan is closed: the frame stays on the same
loopback name as the page.

## P-5: binary growth

Measured in the throwaway worktree `spike/t11r1-bin` (removed). The sizes,
the placeholder description and the fall-back come from the plan's Execution
Log entry "2026-12-06 — `/hex-execute` run 1 of the re-plan"; the loads come
from the P-5 measurement worker's report.

### Method

- **Build:** `--profile dist --locked -p hex`, target `x86_64-unknown-linux-gnu`,
  stripped (`strip = "symbols"`). `rust-embed` 8.14 with the features
  `compression`, `deterministic-timestamps` and `include-exclude`.
- **Two builds:** the base, and the base plus a `Frame` embed. The worktree
  is removed, so this is the shape of the change, not its verbatim text. The
  embed is a struct in the style of `Gallery` in `crates/hex-ui/src/lib.rs`:

  ```rust
  #[derive(RustEmbed)]
  #[folder = "frame/dist/"]
  #[include = "*.js"]
  #[include = "*.html"]
  pub struct Frame;
  ```

  A reference from `hex`'s `main.rs` kept the embed from being optimised away:
  behind an environment variable it summed the sizes of the entries of
  `Frame::iter()` at run time, which gave the 3,100,404 B below.
- **Placeholders:** 16,384 B each, random base64 (`head -c 12288 /dev/urandom |
  base64 -w0`). This is pessimistic, because random text does not compress.
  Together they are about 24.6 KB compressed.
- **Load:** from the P-5 measurement worker's report, the load was 11.82 at
  the base build and 22.94 at the frame build. A binary size does not depend
  on load.
- **Rule (plan, row P-5):** the delta times 1.1, rounded up, must stay within
  the allowance of 1,048,576 B (`max_bytes`, C-3416).

### Result

| build | size (B) |
|---|---|
| base | 16,910,976 |
| base plus `Frame` embed | 17,945,168 |
| delta | 1,034,192 |
| allowance needed, ⌈delta x 1.1⌉ | 1,137,612 |
| allowance in C-3416 | 1,048,576 |

- **The embed is real:** it sums 3,100,404 B at run time, so the delta is not
  an artefact of an empty embed.
- **The embed stores `mermaid.js` in about 1.0 MB:** zlib -9 on the same file
  gives 834,060 B.
- **The placeholders inflate the delta by about 24.6 KB.** Mermaid alone gives
  a delta of about 1,009,600 B, and 1,009,600 x 1.1 is about 1,110,560 B, which
  is still above 1,048,576 B.

### Verdict

FAIL. The allowance needed, 1,137,612 B (about 1,110,560 B without the
placeholders), exceeds 1,048,576 B.

Fall-back that applies: T11R13.4 does not raise `max_bytes`. T11R13 stops
`blocked` before its embed merges, the frame slice ends there, and the server
slice stands as option E. A larger allowance is a records request (C-3416 as
amended).

Command, run twice (base, then base plus embed), `<wt>` the throwaway
worktree:

```
nice -n 10 cargo build --manifest-path <wt>/Cargo.toml --profile dist --locked -p hex -j 4 --target-dir <wt>/target
```

## Side findings

- **`integrity` on the two frame scripts blocks both in all three engines.**
  With `integrity` on the two `script` elements of `frame.html` and no
  `crossorigin`, the frame never reaches `ready`. The opaque-origin frame
  loads the scripts in `no-cors` mode, and `integrity` needs a CORS response.
  The messages: Chromium "requires the request to be CORS enabled to check
  the integrity"; Firefox "is not eligible for integrity checks"; WebKit
  "Failed integrity metadata check". C-3583 says the two `script` elements
  carry `integrity`, and it lists the headers `Cross-Origin-Resource-Policy:
  cross-origin` with no `Access-Control-Allow-*`. That combination cannot
  hold. The record must choose between `crossorigin` plus
  `Access-Control-Allow-Origin: *` on the two assets (the frame then fetches
  them in CORS mode with `Origin: null`; not measured) and dropping
  `integrity`. This is a records request with no fall-back in this plan.
  Measured on the scratch page `/d/frame-sri.html`.
- **Firefox stalls after about 110 frame documents in one page** (no `ready`,
  no error). The sweep recycled the page every 6 keys. Any test that creates
  many frames in one Firefox page must recycle the page.
- **The frame CSP with `sandbox allow-scripts` was clean.** The frame, the
  tiny script and the scratch boot loaded with 0 `securitypolicyviolation`
  events and 0 requests outside `/d/` and the parent page, in all three
  engines.

## C-001 verdict table

The only carrier of these values (plan, C-001). A later pipeline that finds a
value missing returns `blocked`.

| item | value | source |
|---|---|---|
| Refusal path for configuration | the frame refuses on its own scan before `parse`: `error` kind `refused` when the source holds `%%{` anywhere or its first non-blank line is `---`; the `config` refusal stays for keys outside the locked list; the boot checks the source length itself (at most 16,384 bytes, by `TextEncoder`) and posts `error` kind `render` | P-1, Fall-back that applies; P-2, Caps |
| Final boot settings and the locked list | `startOnLoad: false`, `securityLevel: "strict"`, `theme: "base"`, `themeVariables` (font family and `13px`), `themeCSS`, `maxTextSize: 16384`, `maxEdges: 200`, `suppressErrorRendering: true`, `secure` the 57-entry list `["secure","securityLevel","startOnLoad","maxTextSize","suppressErrorRendering","maxEdges","theme","themeVariables","themeCSS","dompurifyConfig","htmlLabels","fontFamily","look","layout","flowchart","swimlane","agentflow","sequence","gantt","journey","class","state","er","pie","quadrantChart","xyChart","requirement","mindmap","ishikawa","kanban","timeline","gitGraph","c4","sankey","block","packet","treeView","architecture","eventmodeling","radar","usecase","venn","cynefin","grid","elk","layered","railroad","treemap","arrowMarkerAbsolute","darkMode","deterministicIds","fontSize","forceLegacyMathML","handDrawnSeed","legacyMathML","logLevel","markdownAutoWrap"]`. The first 48 were measured (0 of 48 changed by a directive in three engines; the lock of `dompurifyConfig` is not exercised by the probe). The last 9 (`arrowMarkerAbsolute` to `markdownAutoWrap`) were added, not swept; T11R12's boot test sweeps all 57. The boot reads the config through `mermaid.mermaidAPI.getConfig()`, because `mermaid.getConfig` does not exist at 12.4.1 | P-2, Final settings object and Locked list, verbatim |
| Type detector and type set | `mermaid.detectType` exists and runs only after `initialize` (before it throws); type set `{flowchart-v2, sequence, stateDiagram, classDiagram, er}` | P-2, Detector and Type set of the five C-3502 keys |
| Per family the stall and its `frame` flag | `sequence` 267 / 300 / 380 ms (Chromium / Firefox / WebKit), `frame` true; `flowchart` 2233 / 1600 / 1765, `state` 2283 / 2034 / 2362, `class` 2950 / 2667 / 3130, `er` 1950 / 1734 / 1835 ms (maxima over the repeats taken below load 8; every failing figure is above 1,000 ms at every load, including 2.0), `frame` false (option E, C-3593), re-measured by T11R17 on an idle CI runner | P-3, Stall verdict per family |
| Memory ceiling and live cap | live cap 3 (cap 6 fails in every engine, ratios 1.35 / 1.85 / 2.51); ceiling for the 32-block test, cap 3, container PSS including the browser baseline: Chromium 590 MB (471.8 MB at load 10.0, loaded), Firefox 2,449 MB (1958.9 MB at load 10.13, loaded), WebKit 2,155 MB (1723.5 MB at load 11.05, loaded); memory counts regardless of load under this run's ruling. The Firefox and WebKit ceilings lie above their all-32-live figures, so the 32-block test cannot catch an all-live regression there | P-3, Memory, cap 6; Memory, cap 3 re-measure; Ceiling for the 32-block test |
| Other-name verdict | DROP: cross-name gap 1.7 to 2.6 s (at-cap flowchart, the repeats taken at loads 2.3 to 7.5), no process isolation in any headless engine, 0 CSP violations, `"null"`-origin messages pass | P-4, Verdict |
| Binary delta and allowance | delta 1,034,192 B; allowance needed 1,137,612 B against 1,048,576 B: FAIL (builds started at loads 11.82 and 22.94; a binary size does not depend on load) | P-5, Result and Verdict |
| SHA-256 of the `tiny` file measured | `b600fd4cc8927eb4f8f0b2883bfcd864d3575a983d07a44e243c949bdd3ea27f` (`mermaid.tiny.js`, 3,067,636 B, `@mermaid-js/tiny@12.4.1`) | Method |

## Records catch-up requests

Each of these asks the records to change. None is applied by this note.

1. **P-1, scan path (C-3585, C-3594, S-3559).** With the locked `secure` list,
   `mermaid.parse` returns an empty `config` for a directive on line 1, a
   directive mid-line, a directive in a node label and front matter on line 1.
   The `config` refusal does not catch locked keys. Name the frame's own scan
   (`%%{` anywhere, or `---` as the first non-blank line) as the refusal path,
   and keep the `config` check for keys outside the list.
2. **P-2, `maxTextSize` (C-3585).** `maxTextSize: 16384` does not refuse: on
   overflow `render` resolves with a substituted diagram and `parse` accepts
   the source, and Mermaid counts characters, not bytes. Name the boot's own
   byte-length check as the refusal.
3. **SRI against `no-cors` (C-3583).** `integrity` on the two frame scripts
   blocks both in all three engines, because the opaque-origin frame loads
   them in `no-cors` mode. Choose between `crossorigin` plus
   `Access-Control-Allow-Origin: *` on the two assets (not measured) and
   dropping `integrity`.
4. **P-3, four families over 1 s at the caps (C-3587, C-3593).** `flowchart`,
   `state`, `class` and `er` take 1.6 to 3.1 s at their caps in every engine,
   above 1,000 ms at every load, including 2.0. Either lower their caps or accept option E (the
   `frame` flag false), which is the applied fall-back until T11R17.
5. **P-3, frame memory leak and live cap 3 (C-3587).** Firefox 159 and WebKit
   27.2 (Playwright headless) keep the memory of removed Mermaid frames; the
   frame count cap bounds live frames, not process memory. The PSS is
   consistent with tracking the frames created, but the runs cannot separate
   that from the live count. Cap 3 stands, and its re-measure still fails in
   Firefox and WebKit.
6. **P-4, drop (C-3584).** The other-name frame is dropped, which closes the
   residual-risk item. C-3584's own-origin check would also need widening for
   a cross-name frame; this is reasoned from the harness, not measured.
7. **P-5, allowance (C-3416 as amended).** The `Frame` embed needs an
   allowance of 1,137,612 B against 1,048,576 B. Amend C-3416 with a larger
   allowance; until then T11R13.4 does not raise `max_bytes`, and T11R13 stops
   `blocked` before its embed merges.
8. **C-3582, wording.** C-3582 says the type is decided "never from string
   fingerprints", while the plan decides membership from bundle evidence.
   Align the wording of the record with the plan.
9. **`secure` list grows to 57 (C-3585).** The measured list has 48 entries;
   9 top-level scalars that a directive can still change were added
   (`arrowMarkerAbsolute`, `darkMode`, `deterministicIds`, `fontSize`,
   `forceLegacyMathML`, `handDrawnSeed`, `legacyMathML`, `logLevel`,
   `markdownAutoWrap`). They were added, not swept; T11R12's boot test sweeps
   all 57. The probe does not exercise the lock of `dompurifyConfig`.
10. **`mermaid.getConfig` (C-3585).** `mermaid.getConfig` does not exist at
    12.4.1. The boot and its test read `mermaid.mermaidAPI.getConfig()` and
    `getSiteConfig()`.
11. **Detector order (C-3585).** `mermaid.detectType` works only after
    `mermaid.initialize`; before it, it throws for a valid flowchart. Name
    the call order in the record.
12. **Ceiling rule (C-3587, T11R16).** The ceiling rule (measured maximum
    times 1.25, cap 3) puts the Firefox ceiling (2,449 MB) and the WebKit
    ceiling (2,155 MB) above their all-32-live figures (1,584 and 1,490.9 MB
    at most), so the 32-block test cannot catch an all-live regression in
    those engines. The rule needs a per-engine bound such as the cap 3 live
    figure times 1.25, or a separate live-count assertion; T11R16 already
    asserts the live count.

## Commands to re-run

`<p12>` is the scratch root of P-1 and P-2, `R` the scratch root of P-3 and
P-4, `<wt>` the throwaway worktree of P-5. The P-1 and P-2 commands are in
Method.

```
R=<scratch>/t11r1
docker run --rm --init --ipc=host --user "$(id -u):$(id -g)" -e HOME=/tmp -e NODE_PATH=/pwmods [-e CAP=3] -v $R/p12:$R/p12 -v $R/p34:$R/p34 -v /home/mherwig/dev/michael-herwig/arcana/crates/hex-ui/node_modules:/pwmods:ro -v /home/mherwig/dev/michael-herwig/arcana/crates/hex/tests/fixtures:/fx:ro -w $R/p12/scripts mcr.microsoft.com/playwright@sha256:d25b33f3d4d72b7cdc149823ebe8ced8df5d9cd2ceb543cfc92e1bfac071d2e5 node run34.cjs $R/p12 $R/p34/data <engine> <repeat> 'stall:*,p4:*,proc,mem:*'
bash $R/p12/scripts/drive34.sh "firefox:1 webkit:1 chromium:2 firefox:2 webkit:2 chromium:3 firefox:3 webkit:3"
bash $R/p12/scripts/drive34c.sh "chromium:1 firefox:1 webkit:1 chromium:2 firefox:2 webkit:2 chromium:3 firefox:3 webkit:3"
node $R/p12/scripts/gen34.cjs $R/p34/data > $R/p34/tables.md
nice -n 10 cargo build --manifest-path <wt>/Cargo.toml --profile dist --locked -p hex -j 4 --target-dir <wt>/target
```

- The `run34.cjs` command runs with cap 6. The cap 3 run sets `CAP=3` and
  passes `'mem:live3,mem:scroll3'` as the last argument.
- `drive34.sh` runs the batches of the cap 6 run, and `drive34c.sh` those of
  the cap 3 run.
- Chromium repeat 1 was run by hand: first `stall:*,p4:*,proc`, then `mem:*`,
  with the same container command.
- The P-5 build runs twice, once without and once with the `Frame` embed.
- Run the stall figures at a 1-minute load below 8, or mark them `(loaded)`.
