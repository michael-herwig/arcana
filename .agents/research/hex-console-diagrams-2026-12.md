# Research: diagrams in the hex console and the `hex-diagram` skill

## Metadata

**Date:** 2026-12-05
**Domain:** web | ux | security | skills
**Triggered by:** the owner on 2026-12-05: diagrams are "crucial" for the console, Mermaid or PlantUML, "with its custom design and rendered within the browser and also highlighted", plus "a huge skill in our framework" that makes agents encode structure as specific diagrams (activity, UML, "DMR")
**Expires:** 2027-03-05, or when the engine spike (§ 11) reports, or when the diagrams ADR is accepted
**Status:** current
**Supersedes:** none (extends `hex-console-components-ii-2026-12.md` and `hex-console-comment-anywhere-2026-12.md`; replaces the diagram subset of `adr_0030` C-3004 once its ADR lands)
**Feeds:** adr_0030 (amendment: C-3004, C-3084, C-3099), adr_0034 (amendment: C-3406, C-3413), a new diagrams ADR (future), plan_hex_web_console (track T10 or a new track), hex/DESIGN.md (member count)

This note is the synthesis of a design workflow. Five research lanes (current code, languages, renderers, theme and accessibility, skill) fed three proposals (Mermaid in the browser, Mermaid on the server over `merman`, and a hybrid over `mermaid-rs-renderer`). Three judges (owner, build and security, accessibility and authoring) all picked the hybrid. This note takes the hybrid as the base, adds every graft the judges named, and answers every defect they listed. Nothing here is implemented. "Measured" means a run in the scratch harness on 2026-12-05, on a host with a load average of 33 to 150, so absolute times are inflated. Everything else is read or estimated, and says so.

## Direct Answer

1. **Language:** Mermaid, one language. PlantUML is out: it needs Java, or a 1.3 MB brotli in-page engine that breaks the CSP.
2. **Where it renders:** on the server, in Rust, inside `hex mcp`. The output is class-only SVG plus HTML labels. The browser shows it and runs no diagram script.
3. **First types (release 1):** flowchart (also activity and C4-style architecture), sequence, state, class, entity relationship. Release 2: gantt, timeline, native C4.
4. **Look:** "blueprint instrument". Thin `--edge` lines, `--panel` fills, hex-cut process nodes, brass for human, cyan for agent, all colour from `light-dark()` tokens in page CSS. The SVG carries no colour.
5. **Skill:** a new hex bundle member, `hex-diagram`. It holds a type-selection table, limits, per-type rules, pitfalls and a lint loop. Every hex mode links it.
6. **Readings:** "rendered within the browser" was read as "shown in the browser with the console's own look", not "laid out by a script in the page". "DMR" was read as entity-relationship and data-model diagrams. Both are owner decisions (§ 13).

```mermaid {#diagram-path title="Diagram rendering path"}
flowchart LR
  accTitle: Diagram rendering path
  accDescr: Source passes the gate, the engine lays it out, our emitter writes SVG, and the page shows it.
  src["Mermaid source"] --> gate{"Gate passes?"}
  gate -->|no| pill["Source and pill"]
  gate -->|yes| eng["Engine: parse and layout"]
  eng --> ir{"IR within caps?"}
  ir -->|no| pill
  ir -->|yes| emit["Own emitter: SVG and labels"]
  emit --> page["Page shows it"]
```

## 1. Language choice

| Language | Version, licence | Renders where | Fit for agent diagrams | Markdown ecosystem |
|---|---|---|---|---|
| **Mermaid** | `mermaid` 12.4.1, 2026-12-01, MIT ([releases](https://api.github.com/repos/mermaid-js/mermaid/releases/latest)) | JS in browser or Node; Rust ports exist (§ 3) | About 30 types: flowchart, sequence, class, state, ER, C4, gantt, timeline, mindmap and more ([syntax reference](https://mermaid.js.org/intro/syntax-reference.html)). No UML activity type. | GitHub renders it natively ([docs](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/creating-diagrams)). GitLab renders it ([docs](https://docs.gitlab.com/user/markdown/)). |
| **PlantUML** | 1.2026.10, 2026-11-11; GPL default, LGPL/Apache/EPL/MIT builds ([FAQ](https://plantuml.com/faq)); `@plantuml/core` MIT from 1.2026.6 | Java, or TeaVM JS plus Viz.js (Graphviz) in the page | Deepest UML: activity with swimlanes, component, deployment, timing, C4 library | GitLab behind an admin-enabled server; GitHub no |
| **D2** | 0.10.1, 2026-11-30, MPL-2.0 (not in `deny.toml`) | Go; WASM package | General diagrams, not UML | Not native on GitHub or GitLab (unverified) |
| **Graphviz DOT** | EPL-2.0 (Graphviz); `viz-js` MIT | C or WASM | Graph layout only, no UML semantics | Not native on GitHub or GitLab (unverified) |

**Why Mermaid.**

- Agents already write it. The repo holds 36 Mermaid blocks today and no other diagram language (measured, 368 tracked `.md` files).
- GitHub and GitLab render it, so a record stays readable outside the console.
- A Rust parser and layout exist under MIT. Nothing at the user's machine needs Java, Node or a browser engine.
- PlantUML has no runtime-free path. Its server route needs a JVM. Its browser route is 832,733 B brotli for `plantuml.js` plus 481,413 B for `viz-global.js` (measured), about 37 times the page JS budget. Graphviz layouts in it needed `'wasm-unsafe-eval'` (measured).
- The evidence says LLM diagram errors are mostly semantic, not syntactic ([OODEval, arXiv 2601.07602](https://arxiv.org/abs/2601.07602), abstract). A parser in the lint loop matters more than the language. No head-to-head Mermaid versus PlantUML error rate was found.

**What Mermaid costs.** No UML activity type: forks, joins and partitions are flowchart patterns (§ 4). No component, deployment or timing diagrams. Mermaid C4 has no automatic layout ([c4 docs](https://mermaid.js.org/syntax/c4.html)).

## 2. Readings of the owner's words

- **"Rendered within the browser."** Taken as: the diagram appears in the browser page, styled by the console. The layout runs on the server. Reason in one line: Mermaid's own script threw `requires 'TrustedHTML'` under the console CSP and wrote 412 inline-style attributes for one chart (measured), its smallest build is 23 times the JS budget, and it would run agent-written source in the page.
- **The rejected alternative, costed.** Real Mermaid 12.4.1 in a sandboxed `iframe` per diagram, served from `/d/<hash>.html` with its own CSP (`style-src 'unsafe-inline'`, `connect-src 'none'`, null origin). The spike rendered a 30-node chart in 903 ms with 0 parent violations (measured). Costs: `@mermaid-js/tiny` adds 833,705 B gzip to the binary (measured); the page needs `frame-src 'self'`; theme, node focus and comments cross `postMessage`; the look is limited to `themeCSS` over Mermaid's private SVG. It stays documented as the fallback if the owner wants exact GitHub fidelity over the console's own look.
- **"DMR".** Taken as entity-relationship and data-model diagrams. `erDiagram` covers entities, keys, attributes and cardinality. `classDiagram` covers typed models with methods.

## 3. Rendering path

### Pipeline

1. **Preflight (own code).** Source at most 16 KiB and 300 lines. Extract `accTitle`, `accDescr` (single line and braced block) and `%% link <id> <target>` lines into the block model. Replace those lines with blank lines, so line numbers stay true. Reject the line forms in § 5. Allow `<br>` and `<br/>` only, as line breaks.
2. **Parse (engine).** `mermaid_rs_renderer::parse_mermaid` returns the IR (`Graph`, `Node`, `Edge`, `Subgraph`, `NodeLink`, `NodeStyle`).
3. **IR check (own code).** Reject any `NodeLink`, any non-default `NodeStyle`, any icon, any class other than `human` and `agent`. Enforce caps on the IR: 100 nodes, 200 edges, 3 subgraph levels, 200 bytes per label, 150 sequence messages, 60 gantt tasks.
4. **Shadow labels (own code).** Replace every label in the IR by an ASCII run of `0` of the same column count, wrapped at 40 columns. The engine's `fast_text_metrics` path then measures every label with fixed per-character widths and never loads system fonts. The real text stays in our block model, keyed by node id.
5. **Layout (engine).** `compute_layout` with `LayoutConfig { fast_text_metrics: true, .. }` returns `Layout { nodes, edges, subgraphs, diagram: DiagramData }`. `NodeLayout` carries `id`, `x`, `y`, `width`, `height`, `shape`. `EdgeLayout` carries `from`, `to`, `points`, arrow kinds and label anchors (read, `src/layout/types.rs:13-61,467-475`).
6. **Emit (own code).** Our emitter writes SVG from that geometry through the C-3084 allowlist (§ 8). It never forwards the engine's SVG. Labels become HTML, positioned by percent, keyed by node id. Class and ER boxes become HTML tables.
7. **Cache and morph.** An in-memory LRU of 64 entries, keyed by sha256 of the preflighted source, the engine version and the emitter contract version. Identical source gives byte-identical markup, so a morph leaves an unchanged diagram alone. The figure id is the fence `#id`, else `d-` plus 12 hex characters of the hash. Element ids are `<figure id>-<node id>`, so focus survives a morph.
8. **Scheduling.** Renders run on a blocking pool behind a semaphore of 2. The page waits at most 3 s per diagram, then shows the pill "diagram still rendering" with the source. A late render still completes (the IR caps bound it), lands in the cache, and the next morph shows it. The file watcher pre-renders a record's diagrams when it changes. A panic is caught with `catch_unwind` and shows as the pill "diagram failed to render"; the dist profile keeps unwinding (`Cargo.toml:78`, REL-02).

One module owns the engine: `console::diagram::engine`. Tests assert on our own geometry model and emitted SVG, never on engine SVG. Swapping the engine touches that module only.

### Dependencies

| Crate | Version, published | Licence | Role | Status |
|---|---|---|---|---|
| `mermaid-rs-renderer` | 0.3.1, 2026-07-06 | MIT | parse and layout, `default-features = false` (drops `clap`, `resvg`, `usvg`) | primary; passes the 3-day rule |
| its new transitive crates | `fontdb` 0.23.0, `ttf-parser` 0.25.1, `fontconfig-parser` 0.5.8, `memmap2` 0.9.9, `slotmap` 1.1.1, `roxmltree` 0.20.0, `json5` 1.3.1, `ucd-trie` 0.1.7 (read from its `Cargo.lock`) | MIT, MIT OR Apache-2.0, Zlib, ISC (read, not run through `cargo deny`) | text metrics, config parsing | must pass `cargo deny check bans licenses sources` in the spike |
| `merman` | 0.11.0, 2026-11-21 (0.12.0 of 2026-12-04 is admissible from 2026-12-07) | MIT OR Apache-2.0; its ELK port is EPL-2.0 | second spike candidate, `default-features = false` | measured in the same spike |
| real Mermaid (`mermaid` 12.4.1 with jsdom) | 2026-12-01 | MIT | CI-only parse oracle in `crates/hex-ui` dev dependencies | ships 0 B |

**Why `mermaid-rs-renderer` first, `merman` second.** Its public `Layout` exposes node ids, shapes, edge points and subgraph membership (read). It rendered all 36 repo blocks with exit 0 (measured). `merman`'s layout model is verified by name only; whether each family fills it is unknown, and its full build is 25.3 MiB stripped (read). The judges' claim that `mermaid-rs-renderer` alone emits clean SVG was wrong (its C4 output has 7 `style=`), and it is moot, because the SVG is re-emitted. Selection rests on the `Layout` API and the fidelity gate (§ 11), not on SVG cleanliness.

### Bytes

| Where | Added | Measured or estimated |
|---|---|---|
| Binary | +1.5 to +3 MB per target; gate at most +3 MB stripped on each of the 8 targets | estimate; the prebuilt `mmdr` CLI with CLI and PNG features is 9.1 MB (measured), the library alone is not measured |
| Page JS (`hex.js`) | at most 1.5 KB compressed: zoom buttons, focus mirror, label placement already exists | estimate |
| Page CSS | 0 B in `hex.css`; a new `hex-diagram.css` of at most 6 KB compressed, linked only by pages with a rendered diagram | estimate |
| Page HTML | 2 to 6 KB per diagram before compression | estimate from mmdr SVG sizes of 4 to 10 KB that still carry fills and fonts (measured) |
| Requests | +1 on diagram pages only | design |

### Exception to the page budget (exact text)

There is no CSP exception and no Trusted Types change. One budget exception is needed, because CSS headroom is about 1.7 KB and seven diagram families with UML glyphs, crow's feet and accents will not fit in it. Proposed amendment to `adr_0030` C-3099:

> **C-3099a Diagram stylesheet.** The CSS limit of C-3099 counts `hex.css`. `hex-diagram.css` is counted apart: a page links it only when the page holds at least one rendered diagram; it is at most 6 KB compressed; it counts toward the total static limit and the 8-request limit. The Rust budget test sums it on its own. The Playwright budget test runs on one page with diagrams and one without.

Argument: the budget protects first paint and auditable page code. Pages without a diagram pay 0 B. Pages with diagrams pay one same-origin request of at most 6 KB, inside the 100 KB total. The alternative is a +2 KB raise of the CSS limit for every page.

## 4. Supported types

Every example below was checked on 2026-12-05: each parses in real Mermaid 12.4.1 and renders with `mmdr` 0.3.1 with exit 0 (measured, `scratchpad/diagrams/examples/examples.mjs`).

### Release 1 (milestone R1)

**Flowchart.** All four directions, `subgraph`, decisions, `:::human` and `:::agent`.

```mermaid {render=false}
flowchart LR
  accTitle: Answer path
  accDescr: The owner's answer reaches the agent through the gate.
  subgraph console["Console"]
    Q["Decision card"]:::human
  end
  Q -->|answer| G{"Signed?"}
  G -->|yes| A["Agent resumes"]:::agent
  G -.->|no| Q
```

**Activity (flowchart pattern).** Mermaid has no activity type. Parallel work fans out from one node with id `fork<n>` and fans in to one node with id `join<n>`; the emitter draws those as bars. Start and end are stadiums. Mermaid 11's `@{ shape: fork }` form is refused in R1, because `mmdr` 0.3.1 misparses it into a stray node `F@` (measured). Swimlanes are one `subgraph` per actor.

```mermaid {render=false}
flowchart TD
  accTitle: Release activity
  accDescr: Build and test run in parallel; release waits for both.
  S(["Start"]) --> fork1["fork"]
  fork1 --> B["Build"]
  fork1 --> T["Test"]
  B --> join1["join"]
  T --> join1
  join1 --> R{"All green?"}
  R -->|yes| P["Publish"]
  R -->|no| X(["Stop"])
```

**Sequence.**

```mermaid {render=false}
sequenceDiagram
  accTitle: Pairing
  accDescr: The browser pairs once, then every call carries the cookie.
  autonumber
  participant B as Browser
  participant G as Gate
  B->>G: GET /pair?code
  G-->>B: Set-Cookie
  B->>G: POST /answer
  alt signature valid
    G-->>B: 204
  else invalid
    G-->>B: 403
  end
```

**State.** `stateDiagram-v2`; `<<fork>>` and `<<join>>` give real bars (`ForkJoin`, measured).

```mermaid {render=false}
stateDiagram-v2
  accTitle: Plan step lifecycle
  accDescr: A step waits, runs, and ends done or failed; a failed step can retry.
  [*] --> pending
  pending --> active: claimed
  active --> done: tests pass
  active --> failed: tests fail
  failed --> active: retry
  done --> [*]
```

**Class (UML).**

```mermaid {render=false}
classDiagram
  accTitle: Record model
  accDescr: A record holds blocks; a decision is one kind of block.
  class Record {
    +path: String
    +blocks() Vec~Block~
  }
  class Block {
    <<interface>>
    +id() String
  }
  class Decision {
    +options: Vec~Option~
  }
  Record "1" *-- "many" Block
  Block <|.. Decision
```

**Entity relationship and data model ("DMR").**

```mermaid {render=false}
erDiagram
  accTitle: Comment store
  accDescr: A record has many threads; a thread has many comments.
  RECORD ||--o{ THREAD : has
  THREAD ||--|{ COMMENT : holds
  RECORD {
    string path PK
    int proj_version
  }
  THREAD {
    string id PK
    string record_path FK
  }
  COMMENT {
    string id PK
    string thread_id FK
    string body
  }
```

**C4-style architecture (flowchart pattern).** Element type and technology go in square brackets in the label. Boundaries are subgraphs.

```mermaid {render=false}
flowchart TB
  accTitle: Console containers
  accDescr: The agent talks MCP to hex mcp, which serves the page.
  dev["Developer [Person]"]:::human
  agent["Coding agent [Software System]"]:::agent
  subgraph hex["hex (single binary)"]
    mcp["hex mcp [Container: Rust]"]
    web["Console page [Container: HTML, SVG]"]
  end
  agent -->|"MCP over stdio"| mcp
  mcp -->|"HTTP and WebSocket"| web
  dev -->|"reads, answers"| web
```

### Release 2 (milestone R2, starts when R1 lands; target 2027-01-31)

Each type is its own contract entry with its own emitter, text alternative and gallery fixture.

**Gantt.** Until R2, a plan schedule uses the plan `dag` directive or a table.

```mermaid {render=false}
gantt
  accTitle: Track schedule
  accDescr: The spike gates the engine; release one follows it.
  dateFormat YYYY-MM-DD
  section Spike
    Engine spike      :spike, 2026-12-07, 3d
  section Release 1
    Emitter and lint  :r1, after spike, 10d
    Skill and evals   :sk, after spike, 7d
```

**Timeline.**

```mermaid {render=false}
timeline
  accTitle: Console milestones
  accDescr: From the skeleton to diagrams.
  title Console milestones
  2026-11 : M1 skeleton
  2026-12 : Component set II : Diagrams spike
  2027-01 : Diagrams release 1
```

**Native C4** (`C4Context`, `C4Container`). Until R2, use the C4-style flowchart above.

```mermaid {render=false}
C4Container
  title Console containers
  Person(dev, "Developer")
  System_Ext(agent, "Coding agent")
  System_Boundary(hex, "hex") {
    Container(mcp, "hex mcp", "Rust", "MCP server and console")
  }
  Rel(agent, mcp, "MCP", "stdio")
  Rel(dev, mcp, "Answers", "HTTP")
```

**Later, on demand:** mindmap, requirement, block, swimlanes and architecture once Mermaid takes them out of beta.

### What a failed diagram shows

Fence and container behave the same (today the container gives `hex-error`; that changes).

| Case | Page shows | Lint |
|---|---|---|
| Type outside the table | highlighted source, pill "diagram not rendered: `pie` is not supported", plus a pointer when one exists ("use a flowchart with boundary subgraphs for C4 until release 2") | `diagram-unsupported-type` warning |
| Gate refusal | highlighted source, the refused line marked, pill "diagram refused, line 4: `click` is not allowed" | `diagram-gate` error |
| Parse error | highlighted source, the failing line marked, pill "diagram error, line 7: <engine message>" | `diagram-parse` error |
| Over a cap | highlighted source, pill "diagram too large: 140 nodes, limit 100" | `diagram-size` error |
| Still rendering after 3 s | highlighted source, pill "diagram still rendering" | none |
| Panic | highlighted source, pill "diagram failed to render" | `diagram-parse` error |

Every refusal and error is also a finding in `hex_record_check`, so an agent reads it over MCP without a browser.

## 5. Security for untrusted source

Treat every diagram source as hostile: an agent or a fetched page may have written it.

- **Nothing executes.** The engine is pure Rust with `unsafe_code = "forbid"` on our side. No script reaches the page. No font, image, icon or URL is fetched.
- **Preflight refusals (line level, before the parser):** `%%{` init directives; front matter with `config:`; `securityLevel`; `@{` shape or animation syntax; raw HTML (`<` followed by a letter or `/`, except `<br>` and `<br/>`); `javascript:`, `data:` and `vbscript:` anywhere; `fa:` and icon-pack prefixes.
- **IR refusals (after the parser, where the meaning is clear):** any `NodeLink` (Mermaid `click` and `href`); any `NodeStyle`, `classDef`, `style` or `linkStyle` effect; any class other than `human` and `agent`; any icon. Checking the IR avoids false hits such as the `class` keyword in a class diagram.
- **Links** come only from `%% link <id> <target>`. A target is `#anchor` in the same record or a relative record link that passes C-3065. Mermaid ignores the comment, so the source stays valid on GitHub.
- **Output** is built from numbers and a fixed class enum. No attribute value comes from source text. Labels reach the page only as escaped HTML text.
- **Resource bounds:** the caps of § 3, the semaphore of 2, the 3 s page wait. The IR caps run before layout, so a hostile diagram cannot start an unbounded layout.
- **Regression fixtures:** the payloads of GHSA-8gwm-58g9-j8pw, GHSA-7rqq-prvp-x9jh, GHSA-ghcm-xqfw-q4vr, GHSA-6x64-9x62-f2gx and GHSA-x3vm-38hw-55wf, each asserting a refusal or inert escaped text.
- **Fuzzing:** a `cargo fuzz` target over preflight, parse and IR check, seeded with the 60 pitfall snippets, the 36 repo blocks and the fixtures.
- **Supply chain:** the version is pinned exactly; a bump passes `cargo deny`, the 3-day publish-age rule and the binary-size ratchet (`adr_0034` C-3416).

## 6. The look ("blueprint instrument")

All colour comes from page CSS on classes. The SVG holds only geometry, `class` and `data-*`. A theme switch needs no re-render. Tokens are the prototype's (`.agents/design/hex-web-console/index.html:18-50`).

| Element | Rule | Token |
|---|---|---|
| Node stroke, edge stroke | 1.5 px, `vector-effect: non-scaling-stroke` | `--edge` (3.63:1 light, 4.32:1 dark on `--panel`, measured; `--line-2` fails SC 1.4.11 at 2.75:1 and 2.62:1) |
| Node fill | solid | `--panel` |
| Process node | hex-cut polygon, 14 px chamfer | `--chamfer-node` |
| Decision | diamond polygon | as above |
| Start, end, terminal | stadium; state start a filled circle, state end a ring with a dot | `--ink` for the filled parts |
| Data store | cylinder path | as above |
| Fork, join | bar 6 px thick | `--ink` |
| Group, subgraph, C4 boundary, swimlane | fill, dashed 1 px frame (decorative, no 3:1 need); title text top left | `--sunk`, `--line-2`, title `--ink-2` |
| Node label | HTML, mono 13 px, at most 2 lines of 40 columns | `--fs-1`, `--ink` |
| Edge label | HTML chip with panel background | `--panel`, `--ink-2` |
| Edge, flow | solid | `--edge` |
| Edge, wait or return (`-.->`, `-->>`) | dotted `1.5 4` | `--edge` |
| Edge, emphasis (`==>`) | 2.5 px solid | `--ink-2` |
| Arrowhead | filled polygon (no `marker`, no `defs`) | `--edge` |
| Sequence lifeline | 1 px dotted | `--edge` |
| Sequence activation | narrow box | `--panel-2`, stroke `--edge` |
| `alt`, `loop`, `opt` frame | dashed frame with a tab label | `--line-2`, label `--ink-2` |
| Class box, ER entity | HTML table: name row, attribute rows, method rows; rule lines | `--edge`; `PK`/`FK` as text in `--ink-3` |
| UML relation ends | inheritance hollow triangle, composition filled diamond, aggregation hollow diamond, dependency dotted open arrow | fill `--panel` or `--edge` |
| ER cardinality | crow's-foot paths | `--edge` |
| Human actor (`:::human`) | brass outline plus 12% wash plus a text chip "human" in the label | `--brass`, `color-mix(in oklab, var(--brass) 12%, var(--panel))` |
| Agent actor (`:::agent`) | cyan outline plus 12% wash plus a text chip "agent" | `--cyan`, same mix |
| Focus mirror | 2.5 px outline on the node shape and label | `--focus` |
| Scroll region background | faint grid | `--grid` |
| Motion | none in static diagrams; the cyan dash flow stays for live DAG edges only | `--d-flow` |
| Forced colours | strokes `CanvasText`, fills `Canvas`, focus `Highlight` | system colours |
| `prefers-contrast: more` | dashed frames switch to `--edge` | existing remap |

**Light and dark.** Every token above is a `light-dark()` pair. Brass and cyan measure at least 6:1 on `--panel` in both themes (measured by the theme lane).

**Legend rule.** A `ul.legend` follows the caption only when the diagram uses `:::human`, `:::agent`, or both solid and dotted edges. Each item names the mark in words ("brass outline: human", "dotted line: wait or return"). Colour is never the only cue (SC 1.4.1).

## 7. The diagram block

Markup order inside `figure.hex-diagram` (the figure has no role):

1. **Caption.** `figcaption` with an id. Source: the fence `title` or container `caption`, else `accTitle`. A visible takeaway line follows it, from `accDescr`.
2. **Legend** (§ 6), when needed.
3. **Toolbar.** Buttons "Full width", "Zoom out", "Zoom in", "Fit", "Copy source". Zoom steps 50% to 200% by 25%, set through CSSOM (`style.setProperty`), which the CSP allows. No gestures, no wheel hijack (SC 2.5.1).
4. **Scroll region.** `div[role=region][tabindex=0]` named "<caption>, diagram, scrollable". It holds `svg[role=img][aria-labelledby=<caption id>][aria-describedby=<takeaway id>]` and `ul.labels[aria-hidden=true]`. Natural size, never shrunk below 1:1 unless the user presses Fit. Pan is native scroll. At 360 px and at 400% zoom the region scrolls and text keeps its size.
5. **`details` "Diagram source".** An `adr_0034` code figure with the `mermaid` tokenizer, line numbers, Copy, and C-3414 line comments. On error the failing line is marked.
6. **`details` "Diagram as text".** Derived from the IR, never written by a model (below). Each node row carries its link and its comment button.

**Text alternative.**

- Authored: `accTitle` (short name) and `accDescr` (one sentence: what to conclude). `diagram-no-alt` is an error.
- Derived, per type, from the same IR the layout used:
  - flowchart and activity: numbered steps in layout order; a decision reads "Step 3, question: Signed? If yes, go to step 4. If no, return to step 1." ([NHS Scotland pattern](https://www.turasdesignsystem.nhs.scot/accessibility/flowchart-text-alternatives/writing-flowchart-text-alternatives/)); groups as headed sublists;
  - sequence: numbered messages, "3. Browser to Gate: POST /answer", with `alt` branches as sublists;
  - state: "From pending on claimed to active";
  - class: one row per class with members, then relations, "Decision implements Block";
  - ER: one row per entity with keys, then "RECORD has zero or more THREAD";
  - gantt (R2): a table of task, start, end, depends on.
- The source highlighter and the derivation live in one module, so source and text alternative never disagree.

**Keyboard.** Focus order: toolbar buttons, scroll region, "Diagram source" summary, "Diagram as text" summary, then each row's link and comment button. Focus on a row sets `data-hl` on the matching `[data-n]` shape and label (the focus mirror). A pointer click on a visual label goes to the same row action. The visual label list stays `aria-hidden` with nothing focusable in it, which fixes the `aria-hidden-focus` defect in the comment-anywhere design.

**Node links.** `%% link fork1 #release-steps` makes the row a link and the visual label clickable.

**Comments on nodes** (consistent with `hex-console-comment-anywhere-2026-12.md:57`, with one correction):

- Block key `x-<id>` from the fence `#id`, else the block key.
- Node key `<block key>/n-<node id>`: flowchart node id, state id, class name, ER entity name, gantt task id. Pseudostates `[*]` are not targets.
- Sequence messages and edges have no stable id. Their comments attach to source lines through C-3414.
- The node comment button sits at the end of the node's row in "Diagram as text", not in the label list. Its name is "Comment on <label> in <caption>". This amends comment-anywhere line 185.
- `data-c` stays off SVG `g` elements (comment-anywhere open question 4, default kept).

**Without JS.** Labels are hidden, as today. Caption, takeaway, both `details` and every row stay usable.

**Reduced motion and forced colours.** Nothing animates. The focus mirror uses `outline` and works under forced colours.

## 8. Authoring surface and contract changes

**Forms.**

- Fence: ```` ```mermaid {#pairing title="Pairing flow"} ````. Attributes: `#id`, `title`, and new `render` (boolean, default `true`; `render=false` shows highlighted source only, for teaching or for a diagram meant for GitHub only).
- Container: `:::diagram{#pairing caption="Pairing flow"}` with Mermaid source as its body, as today.
- Inside the source: `accTitle:`, `accDescr:` or `accDescr { ... }`, `%% link <id> <target>`, `:::human`, `:::agent`.

**Lint classes** (`hex lint` and `hex_record_check`; same gate and parser as the page):

| Class | Severity | Fires when |
|---|---|---|
| `diagram-gate` | error | a § 5 refusal |
| `diagram-parse` | error | the engine rejects the source, or a panic |
| `diagram-syntax` | error | valid Mermaid the engine renders wrongly (R1: `@{...}` shapes) |
| `diagram-semantic` | error | empty diagram; unquoted `end` as an id or label; unknown gantt `after` id; edge to an undeclared participant |
| `diagram-no-alt` | error | no caption source, or no `accDescr` |
| `diagram-size` | error over a cap; warning above 20 nodes, 30 edges, 6 participants or 15 messages | |
| `diagram-label-long` | warning | a label over 40 characters |
| `diagram-unsupported-type` | warning | a type outside the table; the message names the interim pattern |

**C-3004, proposed replacement text:**

> **C-3004 Diagrams.** A ` ```mermaid ` fence or a `diagram` container holds Mermaid source. The console renders the types in the diagram type table (release 1: `flowchart` and `graph` in TD, TB, BT, LR and RL with `subgraph`; `sequenceDiagram`; `stateDiagram-v2` and `stateDiagram`; `classDiagram`; `erDiagram`). Preflight and the IR check run first; parse and layout run on the server through one engine module; the emitter writes SVG through C-3084 from the engine's geometry, never from its SVG. Caps: 16 KiB, 300 lines, 100 nodes, 200 edges, 3 subgraph levels. Any other type, a refusal, a parse error, a cap or a timeout renders the highlighted source with a pill naming the reason and the line; fence and container behave the same. `hex lint` and `hex_record_check` run the same preflight, parser and IR check.

**C-3084, proposed replacement of its SVG sentence:**

> The SVG emitter for DAG and diagrams writes only `svg`, `g`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon` and `path`, with only `viewBox`, `x`, `y`, `width`, `height`, `rx`, `ry`, `cx`, `cy`, `r`, `x1`, `y1`, `x2`, `y2`, `points`, `d`, `class`, `role`, `aria-labelledby`, `aria-describedby`, `aria-hidden`, `focusable` and `data-*`, every value computed by the emitter; no `text`, `marker`, `defs`, `use`, `foreignObject`, `script`, `style`, `style=`, `href` or `on*`. Diagram labels are HTML (contract decisions amendment, item 1).

**C-3099:** C-3099a above.

**`adr_0034` gains:**

- C-3406, `mermaid` row: `id`, `title`, `render`.
- C-3413, own languages: `mermaid`, a tokenizer of about 150 lines (estimate) emitting the existing `t-` classes: header keyword, per-type keywords (`subgraph`, `participant`, `alt`, `state`, `class`), arrows (`-->`, `->>`, `||--o{`), strings and bracket labels, `%%` comments, ids. It highlights the source view, `render=false` fences, and Mermaid inside any code block. `dot` is already in two-face's set.
- New contracts: the diagram type table and its pin test against the skill; the text-alternative derivation per type; the diagram toolbar and focus mirror; node comment keys; the lint classes above in the lint table.

**Owner of these changes.** A new ADR (default name `adr_0035_console_diagrams`) that amends `adr_0030` and `adr_0034`, following the component-set-II pattern.

## 9. The skill: `hex-diagram`

**Shape.** A new member of the `hex` bundle (the 11th skill), not of `hex-console`, because diagrams help on GitHub too. It is a library skill: no tier, no phases, no gate.

**Files.**

| File | Lines (target) | Holds |
|---|---|---|
| `hex/hex-diagram/SKILL.md` | about 150 | description, when to draw and when not, the type table, limits, the lint loop, mode hooks, links |
| `references/flow-activity.md` | 40 to 80 | flowchart, activity pattern, fork and join ids, swimlanes |
| `references/sequence.md` | 40 to 80 | participants, `alt`, `loop`, `autonumber`, replies |
| `references/state.md` | 40 to 80 | states, events, `<<fork>>`, composite states |
| `references/class.md` | 40 to 80 | members, visibility, relations, multiplicity |
| `references/er.md` | 40 to 80 | entities, keys, cardinality words |
| `references/c4.md` | 40 to 80 | C4 vocabulary on a flowchart; native C4 from R2 |
| `references/schedule.md` | 40 to 80 | gantt, timeline (R2); plan `dag` directive meanwhile |
| `references/pitfalls.md` | 40 to 80 | the measured pitfalls below |
| `references/text-alternatives.md` | 40 to 80 | writing `accTitle` and a one-sentence `accDescr` |

`hex-core/SKILL.md` indexes it. `protocol.md` gets one load-map row. `record-blocks.md` (C-3480) links it and copies nothing.

**Trigger description (draft):** "Use when a record, plan, ADR, discussion, review or answer explains flow, order, lifecycle, structure, data model or architecture in prose or ASCII art; when the user asks to draw, sketch or diagram something (flowchart, activity, sequence, state, class, UML, ER, data model, C4, architecture, gantt, timeline); or when a Mermaid block fails `hex lint`. Picks the diagram type, writes Mermaid the hex console renders, and checks it."

**Type selection.**

| Question the reader has | Diagram | Console renders | Do not use when |
|---|---|---|---|
| What steps, branches or parallel work happen? | flowchart as activity | R1 | fewer than 4 steps: a numbered list |
| Who calls whom, in what order? | `sequenceDiagram` | R1 | one caller and one callee with one call |
| What states does one thing pass through, on which events? | `stateDiagram-v2` | R1 | the "states" are steps of a process: use activity |
| What entities, keys and cardinalities? (data model) | `erDiagram` | R1 | the question is about code types: use class |
| What types, interfaces and relations in code? | `classDiagram` | R1 | the question is about stored data: use ER |
| What systems and containers exist, and who uses them? | C4-style flowchart with boundary subgraphs | R1 | the change stays inside one container |
| How do options differ structurally? | one small flowchart per option, same ids for shared parts | R1 | the options differ only in values: a table |
| What is the schedule? | `gantt` | R2 (meanwhile the plan `dag` directive or a table) | dates are unknown |
| What happened when? | `timeline` | R2 (meanwhile a table) | fewer than 4 events |
| What is the plan's dependency graph? | the plan `dag` directive, or the template's `graph TD` with wave subgraphs | yes | |
| Exact values, a comparison, fewer than 4 items | table or list, no diagram | n/a | |

**Limits.** One idea per diagram. Prefer at most 12 nodes; 20 warns. At most 40 characters per label. At most 6 participants and 15 messages in a sequence. At most 10 states, 8 classes or 8 entities. At most 5 members or attributes shown per box. At most one subgraph level unless the levels are the point. `accTitle` and `accDescr` always.

**Per-type rules (in the references).**

- Ids: short ASCII, `[A-Za-z][A-Za-z0-9_]*`; never `end`; prose goes in the label.
- Quote every label that holds anything beyond letters, digits and spaces: `A["Call foo(x)"]`.
- Flowchart: decisions are questions ending in `?`; edges out of a decision carry `|yes|` and `|no|` or the answer values.
- Activity: `fork<n>` and `join<n>` ids for parallel work; no `@{ shape }` in R1.
- Sequence: `->>` for calls, `-->>` for replies; `autonumber`; `alt` for each error branch that matters.
- State: events on transitions; `[*]` start and end; no process steps as states.
- Class: show only members the decision needs; relations with multiplicity.
- ER: every relation has a verb label; keys marked `PK` and `FK`.
- C4-style: label is "name [type: technology]"; every edge says what flows and how.
- Accents: `:::human` for a person's action, `:::agent` for an agent's; nothing else.

**Pitfalls (measured against `mermaid.parse` 12.4.1 and `mmdr` 0.3.1).** Rejected by Mermaid: `A[start] --> end`, unquoted parentheses in a label, `A -> B` in a flowchart, `participant end`, an ER relation without a label. Accepted by Mermaid but wrong: `A --> oB` (a circle edge end), a gantt `after` to an unknown id, `<img onerror>` in a label. Accepted by Mermaid, broken in `mmdr`: `@{ shape: fork }` (stray node), and `accTitle` or `accDescr` in state and ER diagrams (drawn as nodes or text); the preflight lifts those lines, so they are safe in the console. A `;` inside `accDescr` split a flowchart line in `mmdr`; the preflight fixes that too.

**Lint loop.** After writing a record with a diagram, the agent calls `hex_record_check` (or `hex lint`) and fixes every `diagram-*` error before it reports done.

**How each mode uses it** (each mode's `SKILL.md` gains at most 2 lines, as `adr_0034` C-3481):

| Mode | Must | Should |
|---|---|---|
| `/hex-discuss` | an activity or sequence diagram of the current flow when the topic is a process | a state diagram when a lifecycle is argued about |
| `/hex-architect` | a C4-style context or container diagram; one diagram per option's structural difference | an ER diagram for a data decision; a sequence for a protocol decision |
| `/hex-plan` | the dependency graph (the template already has it, with `accTitle` and `accDescr` added); a sequence diagram for each interface change that crosses components | a state diagram for a changed lifecycle |
| `/hex-review` | in the review record, a sequence of each changed interface flow | a state diagram of a changed lifecycle |
| `/hex-execute` | nothing | update a diagram when the code diverges from it |
| `/hex-finalize`, `/hex-loop`, `/hex-retro` | nothing | nothing |

Template changes: `hex/hex-init/assets/templates/adr.md`'s "[Diagram or description]" placeholder becomes a typed `mermaid` fence with `accTitle` and `accDescr`; `plan.md:160-171` gains the two `acc` lines. Over-diagramming is a failure too: a one-file change gets no diagram.

**Evals** (shape of `hex/evals/plugin-eval/evals/architect-low-adr/case.yaml`):

| Case | Expects |
|---|---|
| `diagram-adr-structure` | an ADR write holds a `mermaid` fence with `flowchart` and C4 vocabulary |
| `diagram-plan-sequence` | a plan with a cross-component interface change holds `sequenceDiagram` |
| `diagram-discuss-flow` | `/hex-discuss` on a process topic writes an activity flowchart |
| `diagram-type-choice` | "the lifecycle of a plan step" yields `stateDiagram-v2`, not a flowchart |
| `diagram-none-when-trivial` | a one-file plan holds no `mermaid` fence (max 0) |
| `diagram-trigger` | "draw a sequence diagram of X" fires the skill |
| `diagram-lint-clean` | every written diagram passes `hex lint` with no `diagram-*` error |

The last case needs a new deterministic `lint` grader in `case_run.py`, which runs `hex lint` on the written file. Lint fixtures also run without a model.

**Size against the constitution.** `SKILL.md` stays under the 500-line, 5,000-token budget (`hex/DESIGN.md` § Numbers, checked by `kb lint`); the target is about 150 lines. Each reference opens only when its type is drawn (§ Shape, "Load only what runs"). `hex/DESIGN.md` is at 4,996 of 5,000 words (measured with `wc -w`), so the member change must be word-neutral: "ten" becomes "eleven", and "`hex-diagram` is a library skill without tier or gate." (9 words) needs 5 or more words cut elsewhere in the same change. `hex/hex.toml` gains the member and its description sentence.

**Pin test.** The skill's "Console renders" column equals the Rust type table, as `fence_section_equals_the_record` does for fences.

## 10. What the prototype must show

Build list for the next design run (`.agents/design/hex-web-console/index.html`, after the run now editing it lands):

1. One specimen per R1 type: flowchart with human and agent accents and a subgraph, activity with fork and join bars, sequence with an `alt` frame, state with start and end, class with three compartments and an inheritance triangle, ER with crow's feet and a key column, C4-style containers. Both themes through the existing toggle, with no re-render.
2. One full block with toolbar, legend, caption and takeaway, both `details` open, the highlighted source with line numbers, and "Diagram as text" with focusable rows mirrored onto nodes.
3. One node comment: the row's comment button, its accessible name, and the thread mark.
4. Error states: an unsupported type with its pointer pill, a gate refusal with the marked line, a parse error with the marked line.
5. A 360 px frame showing the scroll region at natural size, and the Fit result.
6. A Mermaid fence inside a code block, highlighted, with `render=false`.

**How it gets SVG without a build step.** A scratch script runs `mmdr --fastText --dumpLayout` on each specimen (the flag exists, `src/cli.rs:62`), maps the dumped nodes, edges and subgraphs to the class contract of § 6 and § 8, and prints inline SVG plus the label list. The design run pastes that output into the file. Sequence, class and ER specimens may need hand placement where the dump lacks their parts. The file stays one static page with no external request.

## 11. Budget and performance gates

**Engine spike (hard gate before any production code).** Both candidates, same corpus, same day. Pass criteria:

| Gate | Pass | Today |
|---|---|---|
| Fidelity | at least 95% of the corpus renders and a reviewer finds no wrong node or edge in a 20-diagram sample; corpus = 36 repo blocks, the 11 examples here, the 60 pitfall snippets, at least 50 agent-written diagrams from eval runs | `mmdr`: 36 of 36 repo blocks exit 0, 11 of 11 examples exit 0 (measured); not reviewed visually |
| Agreement with real Mermaid | every accepted fixture and skill example also parses in `mermaid` 12.4.1 (CI oracle) | 11 of 11 (measured) |
| Geometry per family | node ids, edge endpoints, subgraph membership, class members, ER attributes, state notes and sequence parts all reachable from `Layout` or `DiagramData` | ids and shapes for flowchart, state, class, C4 flowchart (measured with `--dumpLayout`); class members reach the SVG (measured), their place in `Layout` not traced; sequence and ER structure not traced |
| No system fonts | layout output is identical with an empty font directory | not run |
| Binary delta | at most +3 MB stripped on each of the 8 targets | not measured |
| `cargo deny` and publish age | clean | not run |
| Time per diagram | at most 250 ms p95 on an idle reference runner for every corpus block | largest repo block (21 nodes, 45 edges, 4 subgraphs): layout 2.47 s, of which edge routing 1.17 s and port assignment 1.29 s; whole runs 1.5 to 2.8 s (measured, load 38). Small diagrams 5 to 250 ms |

If the flowchart time gate fails: tune `FlowchartLayoutConfig` (`order_passes`, routing); then file the issue upstream; then lay out flowcharts with our own layered layout (extending `layout/grid.rs`) while the engine serves the other families. Last resort for everything: our own engine, about 4,000 to 5,500 lines (estimate).

**Standing gates.**

| Gate | Limit |
|---|---|
| Page JS | `hex.js` within C-3099 (35 KB); the diagram share at most 1.5 KB |
| Page CSS | `hex.css` within C-3099 (20 KB) with 0 B added; `hex-diagram.css` at most 6 KB (C-3099a) |
| Requests | at most 8, counted on a diagram page |
| HTML | the largest fixture plan with 10 diagrams stays within C-3099's 100 KB |
| Ten diagrams, cold | at most 1 s of server render on the reference runner, 2 workers |
| Ten diagrams, warm | at most 5 ms each from the cache |
| Binary | the C-3416 ratchet, plus the spike's per-target number |
| Accessibility | Playwright with axe on every gallery fixture: both themes, 360 px, 400% zoom, reduced motion, forced colours; 0 `violations` and 0 `incomplete` |
| Determinism | golden SVG per fixture, identical on all CI images |

## 12. What was not verified

- The `mmdr` library API was read, not compiled. No production-like build ran.
- Binary size of the library build, on any target.
- `cargo deny` over the new transitive crates. Licences are read from crate metadata only.
- Whether shadow labels give boxes that fit 13 px mono HTML labels at every zoom. The arithmetic is an inference.
- Where class members, ER attributes and sequence parts live in `Layout`. Only node and edge dumps were inspected.
- The cause of the slow flowchart routing beyond the stage timings. Times came from a host at load 38.
- `merman` behaviour as a library. Only its prebuilt CLI ran (by the renderer lane).
- The rendered look of the 36 repo blocks. Exit code 0 is not correctness.
- Any screen reader. Every screen-reader statement here is a reading of the specs.
- The byte estimates for JS, CSS and HTML.
- Whether `color-scheme` and CSSOM zoom behave the same in all three Playwright engines.
- The OODEval numbers beyond its abstract.
- The licences of Pikchr, Structurizr and the TextMate Mermaid grammar (not needed by this design).

## 13. Decisions for the owner

1. "Rendered within the browser" means shown in the browser, laid out on the server. Default: server; the sandboxed real-Mermaid frame of § 2 is the documented fallback.
2. "DMR" means entity-relationship and data-model diagrams. Default: `erDiagram` plus `classDiagram`.
3. Mermaid only, PlantUML not supported. Default: Mermaid only.
4. The engine is `mermaid-rs-renderer` 0.3.1, with `merman` 0.11.0 as the second spike candidate. Default: whichever passes § 11; `mmdr` on a tie.
5. Release 1 types: flowchart, activity pattern, sequence, state, class, ER, C4-style flowchart. Default: as listed.
6. Release 2 types and date: gantt, timeline, native C4 by 2027-01-31. Default: as listed.
7. `hex-diagram.css` as a separate stylesheet under C-3099a, not a raise of the CSS limit. Default: separate file.
8. `hex-diagram` as an 11th bundle member, not a `hex-core` reference family. Default: new member, word-neutral `DESIGN.md` edit.
9. `diagram-no-alt` is an error. Default: error, with a one-time backfill of `accTitle` and `accDescr` into the 36 existing blocks (0 of 36 have them, measured).
10. The node comment button moves from the label list to "Diagram as text". Default: move it; amend comment-anywhere line 185.
11. Node links use `%% link`, not Mermaid `click`. Default: `%% link`.
12. Activity fork and join use `fork<n>` and `join<n>` ids in R1. Default: id convention; `@{ shape }` support in R2 if the engine gains it.
13. The decisions land in a new ADR that amends 0030 and 0034. Default: `adr_0035_console_diagrams`.
14. Real Mermaid joins `crates/hex-ui` dev dependencies as a CI-only parse oracle. Default: yes, 0 B shipped.

## 14. Open questions

1. Is a 3 s page wait right for a cold render? Default: 3 s, then the "still rendering" pill and a morph when ready.
2. Should edges be comment targets? Default: no in R1; comments on edges attach to source lines.
3. Should "Diagram as text" start open? Default: closed; it opens on the first focus of a row link from the keyboard path.
4. Should the console warn when a diagram renders on GitHub but not in the console? Default: yes, the oracle check in CI covers fixtures; records get `diagram-parse` with the message "valid Mermaid, not supported by the console yet".
5. Should the skill ship examples as gallery fixtures? Default: yes, every reference example is a fixture rendered by Playwright.
6. Does `hex-diagram` belong in the `hex-console` bundle too? Default: no; it lives in `hex`, and `hex-console` users get it from there.
7. Is the 6 KB cap for `hex-diagram.css` enough for R2's gantt and timeline? Default: re-measure at R2; raise C-3099a only on a measured overrun.
8. Should the engine run in `hex lint` outside a console session (CI, pre-commit)? Default: yes, same binary, same code path.
9. Who owns upstream issues against `mermaid-rs-renderer` (routing time, `@{}` shapes, `acc` lines)? Default: the track that adopts it files them during the spike.
10. Should a fetched page's diagrams be refused outright instead of rendered? Default: rendered under the same gate; no source gets more trust than another.
