# ADR: hex console diagrams: Mermaid rendered on the server in the console's own look, and the `hex-diagram` skill

## Metadata

**Status:** Accepted (under the owner's direction of 2026-12-05 in the goal session, which asks for diagrams in the console, Mermaid or PlantUML, in its own design, rendered within the browser and highlighted, and a large skill that makes agents encode structure as specific diagrams such as activity, UML and "DMR"; the 35 choices listed under § Decisions for the owner, among them server layout in a killable worker process, Mermaid only, the T11 binary allowance from the spike's measurement, the possible own flowchart layout, `diagram-no-alt` as an error with a line-neutral backfill, the `diagram-*` lint rules, the `hex-diagram` skill as the eleventh `hex` member and track T11's order, were decided by the unattended loop run and are flagged to the owner) Amended 2026-12-06 (§ Amendment 2026-12-06: diagrams drawn in the browser by Mermaid in a sandboxed frame). Errata 2026-12-07 (records catch-up of the web console program), line-neutral, written in line at each contract it corrects.
**Date:** 2026-12-05
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [0030](adr_0030_hex_console.md) (amended, § Amendment 2026-12-05: console diagrams) · [0034](adr_0034_console_component_set_ii.md) (amended, § Amendment 2026-12-05: console diagrams) · [0029](adr_0029_rust_spine_runtime_floor.md) · [`hex-console-diagrams-2026-12.md`](../research/hex-console-diagrams-2026-12.md) (design note) · [`hex-console-comment-anywhere-2026-12.md`](../research/hex-console-comment-anywhere-2026-12.md) · [`hex-console-highlighter-crates-2026-12.md`](../research/hex-console-highlighter-crates-2026-12.md) · [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md) (track T11 is planned from this record)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified: see § Architectural deviations and § hex/DESIGN.md change
**Domain Tags:** frontend | security | integration | skills
**Supersedes:** none in whole. In part, by amendment: `adr_0030`
C-3004, C-3084 and C-3099 (C-3099a in its amendment section);
`adr_0034` C-3406, C-3413, C-3416 and C-3471 (pointer). For diagram
nodes it overrides `hex-console-comment-anywhere-2026-12.md` line 185,
which is not edited.
**Superseded By:** N/A

Tier high. One-way door: medium. API under C-3037, provisional until
T11's spike pipeline passes (C-3523) and frozen from then: the fence
attributes `render` and `desc`, the `diagram-*` lint rule slugs, the
comment keys `x-<id>` and `<block key>/n-<node id>`, the `%% link` line
form and the skill name `hex-diagram`. The engine, the worker wire, the
emitter, the SVG class enum, the look, the CSS, the toolbar and the skill
text revert by an edit.

## Context

The owner asked on 2026-12-05 for diagrams in the console: Mermaid or
PlantUML, in the console's own design, shown in the browser and
highlighted, plus a large skill that makes agents encode structure as
specific diagrams. The design note
[`hex-console-diagrams-2026-12.md`](../research/hex-console-diagrams-2026-12.md)
is a judged synthesis: three proposals, three judges, all for the
hybrid (engine on the server, own emitter). This record takes the note's
decisions as decided, except where the evidence below contradicts one.

### Engine spike, 2026-12-05

This record is the durable carrier of the spike: its raw logs lived in a
scratch directory and are not kept, and T11's P1 re-measures every
number (C-3523).

| Item | Value |
|---|---|
| Machine | Linux x86_64 (`x86_64-unknown-linux-gnu`), shared host |
| Load average | 52.4 at start, 41.7 at end, 40 to 56 while timing |
| Toolchain and build | 1.100.1; `nice -n 10 cargo build --release -j 2` in a scratch crate outside the repository, with the workspace's `[profile.dist]` copied (lto thin, codegen-units 1, opt-level 3, strip symbols) |
| Dependency | `mermaid-rs-renderer = { version = "=0.3.1", default-features = false }` (drops `clap`, `resvg`, `usvg`); edition 2024 |
| Licences | `cargo deny --config <repo>/deny.toml check licenses bans`: "bans ok, licenses ok"; `advisories` and `sources` not run |
| Publish age | `mermaid-rs-renderer` 0.3.1 of 2026-07-06; youngest in its tree 12 days (anyhow 1.0.105 of 2026-11-23); rule ≥ 3 days |
| Binary, stripped | empty binary 314,832 B; with the engine 4,813,856 B; delta +4,499,024 B |
| Parse alone | 0.02 to 0.1 ms |
| Parse plus layout, median of 20, `fast_text_metrics` true / false | flowchart (8 nodes, 2 subgraphs) 93.6 ms (first call 114 ms) / 84.1 ms; sequence 0.75 / 0.74 ms; state 2.9 / 2.2 ms; class 0.13 / 0.16 ms; ER 6.5 / 5.2 ms |
| Fonts, under `strace` | `fast_text_metrics = true`, ASCII input: 0 font opens; `false`: 15 opens under font paths, 2 font files among them (`fontawesome-webfont.ttf`, `FontAwesome.otf`), probes of `~/.fonts` and `~/.local/share/fonts` |
| Determinism | fast mode with ASCII input: the same md5 on two runs |
| Dependency tree | 33 crates in the spike's tree; 12 of them new against the workspace `Cargo.lock`: anyhow, core_maths, fontconfig-parser, fontdb, json5, libm, memmap2, mermaid-rs-renderer, roxmltree, slotmap, ttf-parser, ucd-trie |

What it confirms:

- **API.** `parse_mermaid(&str) -> anyhow::Result<ParseOutput>` (parse
  alone 0.02 to 0.1 ms) and `compute_layout(&Graph, &Theme,
  &LayoutConfig) -> Layout`. `Layout` holds `nodes` (id, x, y, width,
  height, label lines, shape), `edges` (from, to, points, label anchors,
  arrow kinds, decorations, style), `subgraphs` (label, member ids,
  rectangle) and `diagram: DiagramData`. Geometry came back for all five
  families: flowchart, sequence (`DiagramData::Sequence` with lifelines,
  frames, activations, notes), state (composite states as subgraphs,
  synthetic start and end nodes), class and ER.
- **Licences and bans.** `cargo deny check licenses bans` with this
  repository's `deny.toml`: "bans ok, licenses ok". `advisories` and
  `sources` were not run. The spike's tree holds 33 crates, 12 of them
  new against the workspace lock (table above); the note's list is
  confirmed, plus `tinyvec`, `core_maths`, `libm`, `log`, `zmij`,
  `serde_core`, `syn` 3 and `version_check`.
- **Publish age.** `mermaid-rs-renderer` 0.3.1 is of 2026-07-06; the
  youngest crate in its tree is 12 days old. The 3-day rule passes.
- **Offline determinism, conditionally.** With `fast_text_metrics =
  true` and ASCII text the engine uses a built-in width table: 0 font
  opens under strace, byte-identical output on two runs. With `false` it
  walked `/usr/share/fonts`: 15 opens under font paths, 2 font files among
  them, plus probes of `~/.fonts`. Read in source, not measured (a P1 gate,
  S-3508): non-ASCII text takes the system-font path even with
  `fast_text_metrics = true`, and a found face is cached under
  `$XDG_CACHE_HOME/mmdr/font-cache`. So the note's shadow labels become a
  hard invariant: every string handed to the engine's layout is ASCII,
  built at one choke point, and a non-ASCII string is an engine-module
  error, never a system-font read (C-3515).

What it contradicts:

- **Binary.** The note gated "+3 MB stripped on each of the 8 targets".
  The spike measured +4,499,024 B stripped (314,832 B empty binary,
  4,813,856 B with the engine) on x86_64 gnu. That is an upper bound for
  the in-tree delta: `regex`, `serde`, `serde_json`, `thiserror`, `log`
  and `memchr` are already in the workspace lock and deduplicate. No
  lighter admissible engine is known: `merman` with `default-features =
  false` was not measured (its 25.3 MiB was the full CLI build) and its
  ELK port is EPL-2.0; real Mermaid needs a JavaScript runtime. So the
  T11 allowance is set from the spike pipeline's in-tree measurement
  (C-3570). `fontdb` keeps its default features `fs`, `memmap` and
  `fontconfig`; the renderer exposes no switch for them, so the spike
  pipeline builds all 8 targets.
- **Count.** The note's "36 blocks" is now 48 Mermaid fences in 37
  tracked files: 11 in the note itself, 2 in templates (the source and
  its installed copy under `.claude/skills/`), 3 in fixtures, 4 in ADRs
  and 28 in plans. Tracked files hold 0 `:::diagram` containers
  (`git grep -c -E '^:{3,}diagram' -- '*.md'`, 2026-12-05). Only the note
  carries `accTitle`.
- **The console already renders Mermaid.** `crates/hex/src/console/layout/`
  ships a flowchart subset (`parse.rs`, `drawing.rs`, `grid.rs`; `TD` and
  `LR`, three node forms, three edge forms, 100 nodes, 200 edges,
  straight lines). `parse.rs` rejects `subgraph`, so the plan template's
  wave graph shows "diagram not rendered" today, and the `diagram`
  container renders `hex-error` on any miss (`walk.rs:717-744`). It is
  option C below; its fate is C-3525.

Open spike details that become gates (C-3523):

- Edge `points` may be Bézier controls or waypoints: some runs step
  backwards (y 114.1, then 108.9).
- A flowchart `-->` read `end_arrow=None`; where its arrowhead kind lives
  is not traced.
- Class members and ER attributes exist only as `label.lines`; no
  per-row geometry. The emitter derives rows from node height and row
  count, which suffices because class and ER boxes are HTML tables.
- Flowchart parse plus layout: 93.6 ms median for 8 nodes at load 40
  to 56 (sequence 0.75 ms, state 2.9 ms, class 0.13 ms, ER 6.5 ms). The
  note measured 2.47 s for the largest repository block (21 nodes, 45
  edges) at load 38. The gate is 250 ms p95 on an idle runner.
- The crate runs in-process today; a stack overflow, an abort, an
  out-of-memory or an endless loop inside it would take `hex mcp` down,
  which `catch_unwind` cannot stop. Hence the worker process (C-3511),
  whose spawn cost is not measured.

Other facts (paths relative to the repository root):

- A record render has a 500 ms budget (`render/mod.rs:78-82`,
  5,000 ms in debug); past it the whole record becomes one `hex-error`
  `render-timed-out`. No render cache exists anywhere.
- Lint findings have nine classes (`console/model.rs:917-936`); T10
  adds optional `rule` and `severity` and forbids new class values
  (`adr_0034` C-3470). `Finding.line` is the 1-based line in the file.
- The walker de-duplicates every id it issues through `claim()`
  (`walk.rs:297`).
- After T10 the CSS estimate is 18,798 B of 20,480 B (`adr_0034`
  C-3492), which leaves no room for seven diagram families.
- `hex/DESIGN.md` is at 4,996 words; `adr_0034`'s edits take it to 4,998
  and then 4,989.
- The highlighter note never mentions Mermaid, so two-face is not known
  to ship a Mermaid grammar.
- `unicode-width` and `unicode-segmentation` are not in `Cargo.lock`;
  `sha2` is.

## Decision Drivers

- **The owner's words.** Diagrams in the console, the console's own look,
  shown in the browser, highlighted, and a skill that picks the right
  diagram type.
- **Untrusted source.** An agent or a fetched page writes the source; no
  diagram may run script in the page, fetch anything, or bring down the
  server.
- **The page's floor.** CSP and Trusted Types unchanged; reads without
  script (C-3094); axe 0 violations and 0 incomplete (C-3098); no
  render blocks a page for long.
- **Supply chain.** Pure Rust on all 8 dist targets, `cargo deny` clean,
  3-day publish age, a binary held by the C-3416 ratchet.
- **Forge legibility.** The same source must render on GitHub and GitLab.
  Every option below uses Mermaid source, so this driver is equal across
  them and not scored.
- **Few one-way doors.** No new tool, wire message or lint class.

## Industry Context & Research

**Research artifacts:** the design note (five research lanes, three
proposals, three judges), the comment-anywhere note, the highlighter
note, and the engine spike above.

- **Mermaid** 12.4.1 (2026-12-01, MIT) is the one text diagram language
  GitHub and GitLab render natively; agents already write it (48 fences
  here, no other language).
- **PlantUML** needs a JVM, or about 1.3 MB brotli of in-page engine plus
  `'wasm-unsafe-eval'` (note § 1, measured). It is the only candidate
  with true UML activity, component, deployment, use-case and timing
  diagrams. D2 is MPL-2.0 (not in `deny.toml`); DOT has no UML semantics.
- **Mermaid in the page** threw `requires 'TrustedHTML'` under the
  console CSP and wrote 412 inline styles for one chart (note § 2,
  measured). The five GHSA advisories the note lists are XSS through
  labels, links and directives.
- **Rust engines.** `mermaid-rs-renderer` (MIT, a young 0.3.x crate;
  maintainer count not checked)
  exposes a public `Layout`; `merman` (MIT OR Apache-2.0) has an EPL-2.0
  ELK port.
- **Error rates.** LLM diagram errors are mostly semantic, not syntactic
  (OODEval, arXiv 2601.07602, abstract), so a parser in the lint loop
  matters more than the language.
- **Text alternatives.** NHS Scotland's pattern writes a flowchart as
  numbered steps with "If yes, go to step 4".

**Trending approaches:** client-side Mermaid in documentation sites;
server rendering services such as Kroki; sandboxed iframes for
third-party renderers.

**Key insight:** the console never needs the engine's SVG, only its
geometry. With geometry crossing a process boundary as the console's own
model, the look, the security and the accessibility are ours, and the
engine is contained and replaceable.

## Considered Options

| Option | Description | Main pro | Main con |
|---|---|---|---|
| A Hybrid | `mermaid-rs-renderer` parses and lays out in a worker process; the console's own emitter writes SVG and HTML labels | Own look, no script, five families now | Binary up to +4,499,024 B; flowchart time unproven at idle |
| B Real Mermaid in a frame | Mermaid 12.4.1 in a sandboxed `iframe` per diagram from `/d/<hash>.html` with its own CSP | Exact forge fidelity; every Mermaid type | CSP exception; `postMessage` for theme, focus and comments; look limited to `themeCSS`; SVG `text` fails axe |
| C Own engine | Extend `console/layout/` from the flowchart subset to all five families | No dependency; full control | Estimate per family: flowchart layered layout with subgraphs and edge routing 2,000 to 3,000 lines, state 300 on top of it, sequence 400, class 500, ER 500, parsers about 1,000 (estimates) |
| D `merman` | `merman` in the worker with `default-features = false`, same emitter as A | Closer port of Mermaid's own code | EPL-2.0 ELK port must stay off; layout model unverified per family; size unmeasured |
| E A, with C for flowcharts | A's engine for sequence, state, class and ER; an own layered layout for flowcharts on `layout/grid.rs` | Flowchart time and look under our control | Two layout paths; the engine's flowchart code ships unused |

Scores 1 (poor) to 5 (best).

| Criterion | Weight | A | B | C | D | E |
|---|---|---|---|---|---|---|
| Owner's asks (own look, in the browser, highlighted, breadth) | 0.25 | 5 | 3 | 5 | 5 | 5 |
| Security and the page's CSP | 0.20 | 5 | 3 | 5 | 5 | 5 |
| Fidelity to Mermaid as forges render it | 0.10 | 3 | 5 | 2 | 4 | 3 |
| Build and supply chain (binary, `deny`, 8 targets) | 0.15 | 2 | 4 | 5 | 1 | 2 |
| Delivery effort and risk | 0.15 | 4 | 3 | 1 | 3 | 3 |
| Accessibility and theming | 0.15 | 5 | 2 | 5 | 5 | 5 |
| **Weighted** | | **4.20** | **3.20** | **4.10** | **4.00** | **4.05** |

The outcome is a judgment call: A leads C by 0.10, and moving 0.05 of
weight from delivery to build flips it to C (4.30 against 4.10). What
the binary buys is C's code, written and tested upstream, for five
families at once. C's per-family figures above are this record's
estimates and sum to 4,700 to 5,700 lines; the note's 4,000 to 5,500
(§ 11) is an earlier estimate of the same work, and the two overlap at
4,700 to 5,500. Flowchart routing is the hard part, and the part most
at risk on time.

**Flowchart time, stated now.** Unproven: the only flowchart timings
come from loaded hosts (93.6 ms for 8 nodes at load about 50; 2.47 s for
21 nodes at load 38), and none from an idle runner. If the largest
blocks miss the gate on an idle runner, E is the end state; A is the plan
because the spike pipeline decides it on measurements, and E costs only
the flowchart part of C.

The steelman of each rejected option:

- **C** costs 0 B of binary and no dependency, and the console already
  owns a deterministic flowchart path. It loses on time: the owner called
  diagrams "crucial", and sequence, state, class and ER layouts would be
  written from nothing. Its flowchart part is E's fallback.
- **B** is the only option with exact forge fidelity and every Mermaid
  type at once; its spike rendered 30 nodes in 903 ms with 0 parent CSP
  violations. It loses on the owner's "custom design" and on axe, and it
  opens the page CSP. It stays costed as the contingent fallback (C-3524).
- **D** may track Mermaid's semantics more closely. Its family coverage is
  verified by name only, and keeping the EPL-2.0 part out is a feature
  question not yet answered. It is the second spike candidate.

### Sub-choices

| Axis | Chosen | Rejected, with reason |
|---|---|---|
| Language | Mermaid only | PlantUML (JVM or 1.3 MB in-page engine, CSP); D2 (MPL-2.0); DOT (no UML) |
| Where the engine runs | a killable worker process (C-3511) | in `hex mcp` (a stack overflow, abort or endless loop takes the server down) |
| Engine order | `mermaid-rs-renderer` 0.3.1, then `merman`, then the frame | `merman` first (unverified `Layout` per family, EPL feature question) |
| Binary | the spike's in-tree delta + 10%, at most 5 MiB (C-3570) | holding the note's +3 MB (no admissible lighter engine is known) |
| Strings to the engine | ordinals and ASCII shadow labels, one choke point (C-3515) | real ids and labels with `fast_text_metrics` (non-ASCII reads system fonts) |
| Waiting for a cold diagram | at most 250 ms per page GET, never on a push (C-3520) | a 3 s wait (blocks the page and the push path) |
| Cache | context-free values only (C-3519) | caching block markup with ids (one record's ids leak into another's) |
| Source highlighting | own tokenizer, a C-3413 own language | a Mermaid grammar for syntect (none known in two-face; licence question) |
| The existing subset renderer | stays the flowchart path until the engine passes the time gate (C-3525) | deleting it when the engine path ships (loses the fallback E needs) |
| Diagram CSS | `hex-diagram.css` apart, C-3099a | raising C-3099's CSS limit for every page |
| Block id without `#id` | C-3410's `code-<k>` | a hash of the source (every edit orphans comments and links) |
| Alt text on lines cited elsewhere | fence `title` and `desc`, accepted beside `accTitle` and `accDescr` | adding `acc` lines (moves every later line of a cited record) |
| Skill home | an eleventh `hex` member | a `hex-core` reference family (cannot trigger on "draw a sequence diagram"); the `hex-console` bundle (diagrams help on forges too) |

## Decision Outcome

**Chosen Option:** A, behind a spike gate, falling to E for flowcharts if
the time gate fails, with B costed as a contingent fallback.

**Rationale:** A is the only option that gives the console's own look,
runs no diagram script in the page, keeps the CSP as it is and ships five
families in release 1. Its binary cost is measured and held by a ratchet.
The engine runs in a worker process behind one trait: a swap rewrites the
geometry mapping in one module, and the trait and the process boundary
bound the blast radius of the swap and of any engine failure.

### Consequences

**Positive:** (Superseded with the rest of this section by § Amendment 2026-12-06.) diagrams render in every record with the console's tokens
in both themes, without script; an engine crash or hang costs one
diagram, never the server; agents get one skill that chooses the
diagram type; every diagram gets a derived text alternative and node
comments; the plan template's wave graph renders.

**Negative:** the binary grows by up to 4,499,024 B on x86_64 gnu (upper
bound, re-measured in tree); each cold diagram costs a process spawn; a
second stylesheet request on diagram pages; release 1 has no gantt,
timeline or native C4, and Mermaid has no true UML activity, component,
deployment, use-case or timing diagram; agents must write `accTitle` and
`accDescr`; 36 existing fences need a backfill.

**Risks:**
- Flowchart layout time at idle is unproven; the only timings come from
  loaded hosts; the 250 ms page wait, the pending pill and the worker
  deadline contain it (C-3512, C-3520), the spike gates it (C-3523), E is
  the planned answer if it misses.
- A diagram killed at its deadline on a loaded host stays "too slow to
  lay out" until its source changes or `hex mcp` restarts (C-3512).
- `mermaid-rs-renderer` is a young 0.3.x crate (maintainer count not
  checked): pinned
  exactly; a needed fix goes upstream, and meanwhile into a vendored fork
  through `[patch]`; the trait bounds a swap (C-3510, C-3522).
- Engine semantics drift from Mermaid's: real Mermaid runs as a CI-only
  parse oracle and differential check (C-3523, C-3528).
- Forge and console diverge: backfilled blocks carry their caption and
  takeaway in fence attributes that GitHub and GitLab ignore, so those
  forges show them without accessible names; source the console refuses
  (`click`, `style`, init directives) still renders on a forge.

## Architectural deviations

1. **§ Shape, single source.** That section names `hex-core/references/`
   as the definition site of every contract. The diagram authoring rules
   live in `hex/hex-diagram/`, a separate member, because a reference
   file cannot trigger on "draw a sequence diagram" and diagrams also
   serve records read on a forge. The rule's purpose holds: one
   definition site, every other file links it (`hex-core/SKILL.md`
   indexes it, `record-blocks.md` links it, mode files add one line).
   Justified here; no DESIGN.md text changes for it.
2. **§ Shape, members.** Not a deviation once § hex/DESIGN.md change
   lands with the first shipped `hex-diagram` file.
3. **§ Runtime, "No compiled binary ships".** Not a deviation: the skill
   is Markdown. Its lint loop calls `hex lint` or `hex_record_check` only
   where present, else it runs its own checklist (C-3565).
4. **§ Instruction budgets.** Not a deviation: `SKILL.md` targets about
   150 lines; each mode `SKILL.md` gains at most 2 lines (C-3566).

## Contracts

IDs run C-3501 upward. Each is testable at the boundary it names. This
record's tables are the source of truth for diagram types, lint rules and
the look; the Rust type table, `hex-diagram.css` and the skill follow them.

### 1. Language and types

**C-3501 Language.** Mermaid is the only diagram language. A fence in
`plantuml`, `d2`, `dot` or any other language renders as a C-3410 code
block, never as a diagram. Real Mermaid 12.4.1 is the reference for what
valid source means (the CI oracle of C-3523).

**C-3502 Release 1 types.** (Draw budget per key: C-3574, § Amendment 2026-12-06 (2).) The Rust table
`console::diagram::types::TABLE` holds exactly the keys below; a header
not in it is unsupported (C-3505). Activity and C4-style are patterns of
key `flowchart`, not keys of their own.

| Key | Type | Header (first non-blank, non-`%%`, non-`acc` line) | Features | Not in release 1 |
|---|---|---|---|---|
| `flowchart` | Flowchart | `flowchart` or `graph`, then `TD`, `TB`, `BT`, `LR` or `RL` | node forms `[ ]`, `( )`, `([ ])`, `{ }`, `[( )]`, `(( ))`; edges `-->`, `---`, `-.->`, `==>`, with `\|label\|`; `subgraph … end` to depth 3; `:::human`, `:::agent` | `@{ … }` shapes, `click`, `style`, `classDef`, `linkStyle`, icons |
| `flowchart` | Activity | a flowchart that follows C-3503 | fork and join bars, stadium start and end, one `subgraph` per swimlane | `@{ shape: fork }` |
| `flowchart` | C4-style | a flowchart whose labels read `name [type: technology]` and whose boundaries are `subgraph`s | as flowchart | native `C4Context`, `C4Container` (release 2) |
| `sequence` | Sequence | `sequenceDiagram` | `participant`, `actor`, `as`; `->>`, `-->>`, `->`, `-->`, `-x`, `--x`; `autonumber`; `alt`/`else`, `opt`, `loop`, `par`; `activate`/`deactivate`; `Note` | `box`, `link`, `links`, `rect` colours |
| `state` | State | `stateDiagram-v2` or `stateDiagram` | states, `[*]`, transitions with events, composite states, `<<fork>>`, `<<join>>`, `<<choice>>`, `note` | `classDef`, `class` |
| `class` | Class | `classDiagram` | classes with members, `<<interface>>` and other annotations, the six relation kinds, multiplicity, labels | `click`, `link`, `style`, `cssClass` |
| `er` | ER | `erDiagram` | entities with attributes and `PK`, `FK`, `UK`; the cardinality markers; a verb label per relation | `style`, `classDef` |

Minimal correct examples are the note's checked examples (§ 4, each
parsed by Mermaid 12.4.1 and rendered by `mmdr` 0.3.1 on 2026-12-05); the
gallery fixtures copy them verbatim. The flowchart example:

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

The sequence, state, class, ER, activity and C4-style examples are the
note's § 4 blocks of the same names, unchanged.

**C-3503 Activity pattern.** (Bar not drawn: § Amendment 2026-12-06, C-3591.) Parallel work fans out from one node whose id
matches `^fork[0-9]+$` and fans in to one whose id matches
`^join[0-9]+$`; the emitter draws each as a bar 6 px thick across the
flow direction, and its label is not shown. Start and end are stadiums
(`([ ])`). A statement starting `@{`, or holding `@{` after a node id, is
refused in release 1 (C-3513; the engine misparsed `@{ shape: fork }`
into a stray node `F@`, note § 4, measured).

**C-3504 Release 2 types.** (Cost note: § Amendment 2026-12-06.) Gantt, timeline and native C4 (`C4Context`,
`C4Container`) are release 2, target 2027-01-31. Each enters `TABLE`
only through a dated amendment to this record holding one contract entry
per type: its emitter section, its text-alternative derivation, a
gallery fixture and a cap (gantt: 60 tasks). Until then each is
unsupported with a pointer: gantt and timeline "use the plan `dag`
directive or a table until release 2"; native C4 "use a flowchart with
boundary subgraphs until release 2".

**C-3505 What a diagram that does not render shows.** (View-time rows replaced by C-3590, § Amendment 2026-12-06.) Fence and container
behave the same, and neither renders `hex-error`. Every case shows the
block's caption (if any), the highlighted source (C-3542), the text
alternative when the IR is known (C-3543), and one `hex-pill
state="info"` in the caption naming the reason. A case with a line names
it as "line <file line> (diagram line <k>)" and marks it in the source
view (`span.l.err`, sr-only "Error on this line:"); the file line equals
the finding's `line`.

| Case | Pill text | Lint rule (C-3551) |
|---|---|---|
| Type outside `TABLE` | "diagram not rendered: `<type>` is not supported" plus the C-3504 pointer when one exists | `diagram-unsupported-type` |
| Preflight or IR refusal | "diagram refused, line …: <what> is not allowed" | `diagram-gate` |
| Parse error | "diagram error, line …: <engine message, ≤ 120 characters, escaped>" | `diagram-parse` |
| Over a cap | "diagram too large: more than <m> <unit>" (Erratum 2026-12-07: An over-cap pill reads "diagram too large: more than <m> <unit>", because the reader stops at the cap and does not know the true count. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R10 merge check; `crates/hex/src/console/diagram/check.rs`.].) | `diagram-size` |
| Over 32 diagrams in the record | "diagram not rendered: more than 32 diagrams in this record" | `diagram-size` (warning) |
| Pending past the page wait | "diagram still rendering" | none |
| Killed at the deadline | "diagram too slow to lay out" | `diagram-render` |
| Worker crash, layout error, bad reply | "diagram failed to render" | `diagram-render` |
| Queue full | "diagram queue full" | none |
| Circuit breaker open | "diagrams paused" | none |

A `render=false` block is source only: no pill and no lint rule of any
kind (C-3550).

### 2. Rendering path

**C-3510 One engine module.** (Withdrawn: § Amendment 2026-12-06.) `console::diagram::engine` is the only
module that names an engine crate type, and it runs only inside the
worker process (C-3511). It implements

```rust
pub(crate) trait DiagramEngine: Send + Sync {
    /// Engine name and exact version, part of the cache key.
    fn version(&self) -> &'static str;
    /// Parses preflighted source into the console's own IR.
    fn parse(&self, src: &Preflighted) -> Result<Ir, EngineError>;
    /// Lays out an IR whose ids are ordinals and whose strings are ASCII.
    fn layout(&self, ir: &ShadowIr) -> Result<Geometry, EngineError>;
}
```

`Ir`, `ShadowIr` and `Geometry` are console types in
`console::diagram::model`; no engine type crosses the trait. Tests assert
on `Ir`, `Geometry` and the emitted markup, never on engine SVG; emitter
tests run against a stub engine. Replacing the engine rewrites the
geometry mapping in this module and changes its version string. A lint
test fails when any file outside it names the engine crate.

**C-3511 Worker process.** (Withdrawn: § Amendment 2026-12-06.) Parse and layout run in `hex` re-executed as
the hidden subcommand `hex __diagram-worker` (absent from `--help`), one
job per process. Request on stdin, one JSON object: `{"wire": 1,
"engine": "<version>", "source": "<preflighted source>"}`. Reply on
stdout, JSON Lines: first `{"wire": 1, "ir": …}` after parse, then
`{"wire": 1, "geometry": …}` after layout, or one `{"wire": 1, "error":
{"kind": "parse"|"layout"|"panic"|"non_ascii", "line": <diagram line or
null>, "message": "…"}}`. `wire` is our own model's version (C-3037),
never the engine's `LayoutDump`. The parent reads at most 4 MiB, rejects
unknown fields, and validates the reply (finite numbers, node and edge
counts equal to the IR's, every id an issued ordinal) before emitting;
any failure is `diagram-render`. The child is started with:

- the environment cleared, then `HOME`, `XDG_CACHE_HOME`,
  `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `FONTCONFIG_PATH`, and on Windows
  `USERPROFILE`, `APPDATA` and `LOCALAPPDATA`, all set to one empty
  private temporary directory (0700) created for the job, and
  `FONTCONFIG_FILE` set to an empty file inside it; the working
  directory is that directory; it is removed after the job;
- the job on a thread with an explicit 8 MiB stack;
- a lowered CPU priority (Unix niceness 10, Windows
  `BELOW_NORMAL_PRIORITY_CLASS`) through safe APIs only, since
  `unsafe_code` is forbidden; where none exists on a target, P2 states
  it;
- an address-space limit of 1 GiB on Linux and macOS through a safe
  wrapper, set by the worker on itself before parsing; on Windows none,
  bounded by the deadline instead.

Inside the worker, `catch_unwind` only turns a panic into an `error`
reply. A stack overflow, abort, out-of-memory or endless loop ends or
stalls the child only; `hex mcp` survives it. Spawn cost is not measured;
the spike pipeline measures it (C-3523), and if its p95 exceeds 20 ms the
plan may keep up to 2 workers alive for up to 64 jobs each.

**C-3512 Worker supervision.** (Withdrawn: § Amendment 2026-12-06; watchdog in C-3587.) In `hex mcp`:

- At most 2 workers run at once. Pending jobs (queued, not counting the
  2 running) wait in a bounded queue of 32; with 2 running and 32
  pending, a further job is refused and its block shows "diagram queue
  full". Waiters on the same cache key share one job.
- Each job has a 2 s wall-clock deadline from spawn (10 s under `hex
  lint`, which is not interactive and must not flap in CI); past it the
  parent kills the child (`Child::kill`).
- A killed or crashed job leaves a negative cache entry for its key
  ("too slow" or "failed"); the key is not retried until the source,
  the engine version or the emitter version changes, or `hex mcp`
  restarts.
- After 3 kills or crashes within 10 minutes a circuit breaker turns
  diagrams off for the session: every diagram shows "diagrams paused",
  one log line names the cause, and a restart of `hex mcp` resets it.
- Jobs are submitted on demand only: for a page GET, or for a push to a
  record that has an open page. The file watcher submits nothing for a
  record no page shows.
- Shutdown kills every child and removes its directory.
- `hex lint` and `hex_record_check` run the same worker path, layout
  included; inside `hex mcp`, `hex_record_check` shares its cache and
  supervisor.

**C-3513 Preflight.** (Amended by C-3585, § Amendment 2026-12-06.) Own code, on the raw block source, in this order:

0. **Normalise.** Refuse NUL, a byte-order mark anywhere but the start
   (one at the start is stripped), a lone CR, U+2028, U+2029, the bidi
   controls U+202A to U+202E and U+2066 to U+2069, and every other C0 or
   C1 control except tab and LF, in the source and in the `title`,
   `desc` and `caption` attributes. CRLF becomes LF.
1. **Caps.** At most 16 KiB, 300 lines, 2,048 bytes per line, 4,096
   tokens (runs split at whitespace and punctuation), and bracket nesting
   depth 8 (`[`, `(`, `{` together).
2. **Refuse statements on the raw source,** before anything is lifted:
   split at newlines and `;`, case-folded, a statement whose first token
   is `%%{`, `click`, `href`, `call`, `callback`, `link`, `links`,
   `style`, `classdef`, `linkstyle` or `cssclass`; `class` as a
   statement in a flowchart or state diagram (in a class diagram it
   declares a class and stays legal); any `@{`; any front matter (a
   leading `---` block) in release 1. `<<fork>>`, `<<join>>`,
   `<<choice>>` and `<<interface>>` stay legal. Exactly `(?i)<br\s*/?>`
   inside a label becomes a line break before the engine sees it; any
   other `<…>` stays text and is escaped on output.
3. **Lift** `accTitle: …`, `accDescr: …`, `accDescr { … }` and
   `%% link <id> <target>` into the block model, replacing each source
   line with one empty line (a braced block leaves one empty line per
   line it spanned), so line numbers stay true.
4. **Read the header** against `TABLE`; an unknown header stops here with
   `diagram-unsupported-type`.

These refusals exist for forge parity: what GitHub or GitLab would make
interactive, styled or configured, the console refuses. Console safety
rests on the emitter's escaping and allowlist (C-3518, C-3526); nothing
may weaken the emitter on the strength of preflight.

Departure from the note's § 5 (research note `:302`): its text refusals
of raw HTML, URL schemes, the `fa:` and other icon prefixes and
`securityLevel` are dropped. Labels are escaped on output, so raw HTML
and schemes in text are inert; `securityLevel` can appear only inside
`%%{` or front matter, both refused in step 2. The IR icon check of
C-3514 stays. Whether `fa:` reaches the IR as an icon or as plain text
is unknown; P1 checks it (C-3523).

**C-3514 Parse and IR check.** (Replaced by C-3588 and C-3589, § Amendment 2026-12-06; Erratum 2026-12-07: A source holding `__` anywhere, also in entity form (`#95;`, `#lowbar;`), is `diagram-gate`; the rule is no longer limited to ids that start `__`. Labels such as `__init__` show as text. [Meta ruling 2026-12-06, 4; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R8 entry.].) The worker parses; the engine module maps
the engine's graph to `Ir`: nodes with real id, kind, label lines and
accent; edges in source order with heads and line style; groups with
depth; sequence parts. Every IR element has an ordinal in source order.
Own code then checks, as defence in depth: any node link or `click`, any
non-default node or edge style, any `classDef`, `style` or `linkStyle`
effect, any icon, any class other than `human` and `agent`, and a source holding
`__` anywhere, entity forms too, are `diagram-gate`. Synthetic nodes (state start and end,
composite anchors) are decided by IR kind, never by name. Caps
(`diagram-size`, error): 100 nodes, 200 edges, 3 subgraph levels, 30
groups, 200 bytes per label line, 150 sequence messages, 20
participants, 50 class members or ER attributes per box, and a cost
estimate `nodes × edges` ≤ 20,000. Checking the IR, not the text, avoids
false hits such as the `class` keyword of a class diagram. The caps run
before layout, so no source starts an unbounded layout; the spike
pipeline lowers the flowchart caps if a diagram at the caps exceeds the
deadline (C-3523).

**C-3515 The engine input choke point.** (Withdrawn: § Amendment 2026-12-06.) One function,
`engine::input::build(&ShadowIr) -> Graph`, builds the engine's input
from scratch from IR fields only, filling every text slot: node labels,
edge labels, start and end labels, subgraph titles, class members, ER
attributes, state notes, sequence notes, participant names and frame
labels. Ids are ordinals (`n0`, `n1`, … for nodes, `g0`, … for groups,
`p0`, … for participants); real ids and texts stay in the block model.
Text slots hold the shadow runs of C-3516, typed as an `Ascii` newtype.
The newtype is the gate: only the shadow and ordinal builder constructs
it, its constructor checks every byte is ASCII and returns a `non_ascii`
error otherwise, and `build` takes no other string type, so layout is
never called with non-ASCII text. One function,
`engine::input::layout_config() -> LayoutConfig`, sets
`fast_text_metrics = true`; a unit test asserts it, and no code path sets
it false. A second line, not the gate: before `compute_layout` the worker
serialises the engine input and checks the result is ASCII. With `{:?}`
this check is partial, because `Debug` escapes non-printable and
grapheme-extend characters as `\u{..}`, which is ASCII; P1 verifies
whether `Graph: Debug` exists and picks the serialisation. Parsing the
real source happens in the worker too, whose environment holds no fonts
(C-3511); that `parse` reads no fonts is read from source, not measured,
and is a P1 gate (S-3508). The spike pipeline greps the engine crate and its dependencies
for `env::`, `fs::`, `Command`, `TcpStream`, `UdpSocket` and `net::`, and
records each hit and why it is unreachable from `parse` and
`compute_layout`.

**C-3516 Shadow labels and label fit.** (Withdrawn: § Amendment 2026-12-06.) A label's shadow run is built per
grapheme cluster (`unicode-segmentation`) with UAX #11 widths
(`unicode-width`; wide, fullwidth and emoji-presentation clusters count
2, zero-width ones 0): each cluster becomes that many `0`, each space
stays a space at the same position, so break opportunities match. The
run is wrapped at 40 columns, at most 2 lines; the real label wraps at the
same points. Mapping: one column is the engine's fast-metrics width of
`0` in layout units, scaled by the emitter so one column equals `1ch` of
the console's 13 px mono font; the spike pipeline measures both numbers.
A label longer than 2 lines of 40 columns is clipped in its box with an
ellipsis (CSS `text-overflow`), and its full text is in its
"Diagram as text" row. Labels carry `dir="auto"`. Limits, one unit
each: 40 columns per label line (soft, `diagram-size` warning) and 200
bytes per label line (hard, `diagram-size` error, C-3514). Both crates
are new to the lockfile (MIT OR Apache-2.0) and pass C-3522's gate in P2.

**C-3517 Geometry model.** (Withdrawn: § Amendment 2026-12-06.) `Geometry` holds, in viewBox units with the
origin top left: `kind`; `width`, `height`; `nodes` (ordinal, x, y, w,
h, `Shape`, accent, row count); `edges` (from and to ordinals,
`PathKind::Polyline` or `PathKind::Cubic`, points, start and end `Head`,
`Line`, label anchor); `groups` (ordinal, depth, rectangle, member
ordinals); for sequence, `lifelines`, `activations` and `frames` (kind,
rectangle, label box, divider ys). The closed enums, in
`console::diagram::model`:

- `Shape`: process, decision, terminal, store, bar, circle,
  double circle, state start, state end, participant box, actor, class
  box, entity, note.
- `Head`: none, arrow, open arrow, cross (`-x`, `--x`), circle,
  hollow triangle, filled diamond, hollow diamond, ER zero-or-one,
  exactly-one, zero-or-more, one-or-more.
- `Line`: solid, dotted, thick.

Edge order equals `Ir` edge order; heads come from the `Ir` edge (the
parsed arrow), not from the layout, because the layout's arrowhead field
read `None` for `-->` (spike). Whether `points` are waypoints or Bézier
controls is settled in the spike by reading how the engine's own
`render_svg` builds its path; `PathKind` records the answer. Class and ER
rows are derived: row height = node height ÷ (row count + rule rows).

**C-3518 Emitter.** (Withdrawn: § Amendment 2026-12-06.) `console::diagram::emit` writes SVG from `Geometry`
only, through the C-3084 allowlist as amended (C-3554): `svg`, `g`,
`rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `path`.
Attribute values are numbers, number lists, emitter-computed path data,
values of the closed enum `emit::Class`, or ids the walker issued; no
value comes from source text. Every coordinate is rounded to 0.1 px and
written with at most one decimal. `emit::Class` is: `n` with one modifier
per `Shape`; `e` with one per `Line`; `h` with one per `Head`; `grp`,
`ll` (lifeline), `act` (activation), `fr` (frame), `human`, `agent`, `hl`
(focus mirror); `hex-diagram.css` styles exactly these, and a drift test
compares the two. Shapes carry `data-n="<ordinal>"`, edges
`data-e="<ordinal>"`. Arrowheads are filled `polygon`s computed from the
last segment's direction; no `marker`, `defs` or `use`. Fork and join
bars, the hex-cut process polygon (14 px chamfer), stadiums, cylinders,
crow's feet and UML relation ends are paths the emitter computes. Labels
are HTML (C-3540): `ul.labels` items carry `data-n`, `data-x` and
`data-y` in viewBox coordinates, which the element turns into
percentages (`data-x` and `data-y` exist today, `walk.rs:763`; `data-n`
is new); class and ER boxes are an HTML table inside their label
item. All label text is escaped.

**C-3519 Cache.** (Withdrawn: § Amendment 2026-12-06.) An in-memory LRU per `hex mcp` process, bounded at 64
entries and 8 MiB. Key: SHA-256 of the raw block source after CRLF
normalisation, `DiagramEngine::version()` and the emitter contract
version (an integer in `emit`, raised on any change to emitted markup).
Value: context-free data only, the `Ir`, the `Geometry` and the id-free
stage markup (the SVG's inner markup and the label items without ids).
Block ids, element ids, caption and takeaway ids, links, the rows of
"Diagram as text" and comment keys are bound per block in the walk, so
one source in two records shares an entry and nothing else. The IR part
is stored as soon as the worker's first reply line arrives. Negative
entries (C-3512) live in the same LRU. One log line per job: key prefix
(8 hex), family, milliseconds, outcome, cache hit or miss. Departure
from the note, which keys on the preflighted source: the raw normalised
source is keyed instead, so a negative entry and a lint result attach to
what the author wrote, and no preflight step runs before the lookup.
The cache lives in one process, so preflight code cannot change under
it.

**C-3520 Scheduling.** (Replaced by C-3587, cap of 32 kept, § Amendment 2026-12-06.) Neither parse nor layout runs in the record walk,
so a diagram never trips the 500 ms `RENDER_BUDGET`
(`render/mod.rs:78-82`). The walk only looks up the cache: on a hit it
binds ids into the cached stage markup and builds the block; on a miss
it emits the pending block (source, pill, and the text alternative when
the IR part is cached) and submits a job (C-3512). A page GET then waits
at most 250 ms in total for its jobs and re-renders only the blocks that
finished, from the cache; the rest stay pending. A `record.changed` push
never waits. When a job finishes, the server pushes the same
`record.changed` event a file edit produces (C-3033), carrying that
block, to the record's open pages; no new message type. Without script,
a pending block shows its source and pill, and a reload shows the
diagram. At most 32 diagrams per record are rendered; the rest follow
C-3505.

**C-3521 Ids and morph stability.** (Amended: § Amendment 2026-12-06.) HTML ids inside a block are `x-<id>`
(block), `x-<id>-cap` (caption), `x-<id>-desc` (takeaway), `x-<id>-src`
(the nested source code block, C-3542) and `x-<id>--<node id>`
(text-alternative rows, with the real node id), each
issued through the walker's `claim()`, so a heading or another block can
never collide with them. The client keys its node lookups with `Map`,
never a plain object. An unchanged diagram yields byte-identical block
HTML, so a `record.changed` omits it. Focus lives on HTML rows, so it
survives a morph.

**C-3522 Engine dependency.** (Replaced by C-3582, § Amendment 2026-12-06.) `crates/hex/Cargo.toml`:
`mermaid-rs-renderer = { version = "=0.3.1", default-features = false }`,
pinned exactly, plus `unicode-width` and `unicode-segmentation`. P2
merges only with `cargo deny check advisories bans licenses sources`
clean, the lockfile committed, and CI building with `--locked`; the
publish age is re-checked on every lockfile bump. A bump of the engine
passes the same checks, the C-3416 ratchet and the C-3523 corpus again,
and raises `DiagramEngine::version()`. If the engine needs a fix
upstream has not released, a vendored fork enters through `[patch]` with
its own pinned commit and the same checks. The dist attribution output
lists every new MIT, Zlib and ISC crate.

**C-3523 Engine spike gate.** (Closed FAIL; exit gate of C-3595, § Amendment 2026-12-06.) T11's first pipeline measures and changes no
production code; every later T11 pipeline waits for its pass. It writes a
dated research note with one value and a verdict per row:

| Gate | Pass |
|---|---|
| Corpus | the tracked repository fences with a release 1 header, de-duplicated (the note's examples counted once); the note's examples; Mermaid's own documentation examples for the release 1 types at a pinned commit; an engine-hostile set (refusals excluded from the pass rate) |
| Fidelity | ≥ 95% of the corpus renders through preflight, worker, IR check, layout and emitter; a 20-diagram visual review finds no wrong node or edge |
| Repository | every tracked fence with a release 1 header renders |
| Oracle | every accepted fixture and skill example parses in Mermaid 12.4.1 (jsdom, CI only, `crates/hex-ui` dev dependency, 0 B shipped) |
| Geometry | per family: node and edge ordinals, edge order equal to `Ir` order, `PathKind` settled, arrowhead source settled, subgraph membership, class and ER rows derivable, sequence lifelines, frames and activations reachable |
| Label fit | in Playwright at 100% zoom, every corpus label's HTML box fits its shape box, with CJK, emoji and RTL fixtures added; the column mapping of C-3516 measured |
| No system fonts | the S-3508 test passes for all 5 families; the C-3515 grep recorded |
| Worker | spawn cost p95 and the reply size of the largest corpus diagram measured |
| Binary | the in-tree delta on x86_64 gnu (shared crates deduplicated); `hex` builds with the engine on all 8 targets of `adr_0029` C-2915, each target's delta recorded; a target more than 25% over the gnu delta is a finding |
| Supply chain | `cargo deny check advisories bans licenses sources` clean; every new crate ≥ 3 days old |
| Determinism | goldens compared across all CI images; drift recorded (C-3573) |
| Time | parse and layout p95 ≤ 250 ms per corpus diagram on an idle reference runner; parse and layout of a synthetic diagram at the caps within the 2 s deadline |

On a fail: (1) tune `FlowchartLayoutConfig` and re-measure; if only
flowchart rows fail, take E: flowcharts use an own layered layout
extending the current subset and `layout/grid.rs`, while the engine
serves the other families. (2) Run the same gate on `merman` 0.11.0 or a
later admissible version, only with `default-features = false` and with
no EPL-2.0 crate in `cargo tree`. (3) If both fail, C-3524 becomes the
path, only by a later dated amendment to this record. The adopting
pipeline files upstream issues (routing time, `@{}` shapes, `acc` lines).
A second fidelity check over at least 50 agent-written diagrams from the
eval runs gates P5 (C-3568).

**C-3524 Contingent fallback, not in force.** (In force as amended by C-3581 to C-3586, § Amendment 2026-12-06.) This contract takes effect
only through a later dated amendment to this record stating that both
candidates failed C-3523. It is not independent of A: it keeps
preflight, the IR from a Rust parser (the engine's `parse`, which reads
no fonts by a reading of its source, not a measurement, and P1 gates it
through S-3508; or `merman`'s), the IR check, lint and the text alternative,
and replaces only layout and emission; its binary cost is that parser
plus 833,705 B gzip of Mermaid. Its policy exception text, for that
amendment to adopt:

> **Diagram frame exception.** A rendered diagram is an `iframe
> sandbox="allow-scripts"` (no other token, so its origin is opaque;
> never `srcdoc`) whose `src` is `/d/<sha256 of the preflighted
> source>.html`. `/d/` is a capability route: it needs no cookie, does
> not depend on `Origin`, and serves only hashes of blocks of records
> rendered in this session, from a store of at most 64; an unknown hash
> is 404. C-3082's `Host` check applies; its `Origin` and
> `Sec-Fetch-Site` checks stay as they are for authenticated routes, and
> no route gains a `null` Origin allowance. The document holds the
> source as escaped text and loads `/d/mermaid.12.4.1.js`
> (`@mermaid-js/tiny`) and `/d/boot.<hash>.js`; only these `/d/`
> subresources carry `Cross-Origin-Resource-Policy: cross-origin`. The
> document's header: `Content-Security-Policy: default-src 'none';
> script-src http://127.0.0.1:<port>/d/ http://localhost:<port>/d/;
> style-src 'unsafe-inline'; img-src data:; font-src 'none'; connect-src
> 'none'; base-uri 'none'; form-action 'none'; frame-ancestors
> http://127.0.0.1:<port> http://localhost:<port>`. Mermaid runs with
> `securityLevel: 'strict'`. The page CSP of C-3083 gains only
> `frame-src http://127.0.0.1:<port>/d/ http://localhost:<port>/d/`;
> its `script-src`, `style-src`, `frame-ancestors` and Trusted Types are
> unchanged. The page accepts a message only when `event.source` is that
> frame's window and `event.origin` is `"null"`, the data matches a
> fixed schema (`{type: "size", w, h}` clamped to the stage's bounds;
> `{type: "focus"|"node", id}` with `id` in the block's own node id
> set), and at most 30 messages per second per frame (extras dropped).
> The frame accepts only `{type: "theme", value: "light"|"dark"}`.
> Preflight, the IR check, the caps, lint, the text alternative and
> comment keys stay as in `adr_0035`. The look is limited to
> `themeCSS`; the frame's SVG is `aria-hidden` behind the text
> alternative.

Until that amendment, `/d/` does not exist and the page CSP has no
`frame-src`.

**C-3525 The console's own subset.** (Replaced: § Amendment 2026-12-06.) `console/layout/parse.rs`,
`layout/drawing.rs` and `layout::diagram()` stay the flowchart path until
the spike pipeline's flowchart time row passes on the engine. If it
passes, the T11 pipeline after that pass deletes them and routes
flowcharts through the engine. If it fails, they are extended into E's
own layered flowchart layout (C-3523, step 1), emitting the same
`Geometry`. `layout/dag.rs`, `grid.rs` and `svg.rs` stay for the plan DAG
(C-3016). Either way, from the pipeline that routes flowcharts through
`Geometry`, `subgraph` is supported and the plan template's wave graph
renders.

### 3. Security

**C-3526 Untrusted source.** (Amended: § Amendment 2026-12-06.) Every diagram source is hostile, whatever
record or fetched page it came from; none gets more trust than another.
Nothing executes: no script reaches the page from a diagram, and no
font, image, icon or URL is fetched. The emitted SVG's attribute values
come only from the kinds C-3518 lists. Labels reach the page only as
escaped HTML text inserted by the walker, and through the `hex-morph`
Trusted Types policy on morph. Worker replies are validated before use
(C-3511).

**C-3527 Links.** (Amended: § Amendment 2026-12-06.) A node link comes only from `%% link <id> <target>`
(Mermaid ignores the comment, so the source stays valid on a forge).
`<id>` names a node of the diagram. `<target>` is either `#<anchor>`,
where the anchor exists in the same record, or a relative record path
that passes the C-3065 rewrite plus these extra checks. C-3065's
`classify` (`crates/hex/src/console/render/links.rs:16-125`) allows
`https:` and `mailto:` and has no `%2e` check, so a diagram link adds:
no whitespace, no scheme at all, no leading `//` or `\\`, and no `..` or
percent-encoded `%2e%2e` segment that leaves the worktree. S-3529 tests
the extra checks. Anything else is `diagram-link` and renders no link.
A linked node's text-alternative row is a link, and its visual label
forwards a pointer click to that row.

**C-3528 Hostile corpus, differential check and fuzzing.** (Retargeted: § Amendment 2026-12-06, C-3594.) Fixtures carry
the payloads of GHSA-8gwm-58g9-j8pw, GHSA-7rqq-prvp-x9jh,
GHSA-ghcm-xqfw-q4vr, GHSA-6x64-9x62-f2gx and GHSA-x3vm-38hw-55wf, and an
engine-hostile set: deep bracket nesting, 16 KiB of one token, long `;`
chains, many edges between few nodes, labels at the byte cap, and NUL,
CR and CRLF variants. Each asserts a refusal, inert escaped text or a
contained `diagram-render`, and an allowlist-clean output. A CI
differential test runs that corpus and the fuzz corpus through Mermaid
12.4.1's parser: when Mermaid yields any link, style, class or config,
the console must refuse the source. A `cargo fuzz` target
`diagram_source` drives preflight, the worker entry (parse, IR check,
layout) and the emitter, with `-timeout` and an RSS limit, seeded with
the pitfall snippets, the repository fences and the fixtures. The merge
gate replays the committed fuzz corpus and the fixtures; the nightly tier
fuzzes for longer.

### 4. The look

**C-3530 Style table ("blueprint instrument").** (Limits: § Amendment 2026-12-06, C-3591.) All colour comes from
`hex-diagram.css` on the class enum; the SVG carries no colour. Tokens are
the prototype's (`.agents/design/hex-web-console/index.html:18-61`;
`--fs-1` at `:56`, `--chamfer-node` at `:61`).

| Element | Rule | Token |
|---|---|---|
| Node stroke, edge stroke | 1.5 px, `vector-effect: non-scaling-stroke` | `--edge` (3.63:1 light, 4.32:1 dark on `--panel`) |
| Node fill | solid | `--panel` |
| Process node | hex-cut polygon, 14 px chamfer | `--chamfer-node` |
| Decision | diamond | as above |
| Start, end, terminal | stadium; state start a filled circle, state end a ring with a dot | `--ink` for filled parts |
| Data store | cylinder | as above |
| Fork, join | bar 6 px thick | `--ink` |
| Group, subgraph, C4 boundary, swimlane | fill, dashed 1 px frame (decorative), title top left | `--sunk`, `--line-2`, title `--ink-2` |
| Node label | HTML, mono 13 px, ≤ 2 lines of 40 columns, ellipsis past that | `--fs-1`, `--ink` |
| Edge label | HTML chip on panel | `--panel`, `--ink-2` |
| Edge, flow | solid | `--edge` |
| Edge, wait or return (`-.->`, `-->>`) | dotted `1.5 4` | `--edge` |
| Edge, emphasis (`==>`) | 2.5 px solid | `--ink-2` |
| Arrowhead | filled polygon | `--edge` |
| Sequence lifeline | 1 px dotted | `--edge` |
| Sequence activation | narrow box | `--panel-2`, stroke `--edge` |
| `alt`, `loop`, `opt`, `par` frame | dashed frame with a tab label | `--line-2`, label `--ink-2` |
| Class box, ER entity | HTML table: name, attribute and method rows, rule lines | `--edge`; `PK`, `FK`, `UK` as text in `--ink-3` |
| UML relation ends | inheritance hollow triangle, composition filled diamond, aggregation hollow diamond, dependency dotted open arrow | fill `--panel` or `--edge` |
| ER cardinality | crow's-foot paths | `--edge` |
| Human (`:::human`) | brass outline, 12% wash, text chip "human" in the label | `--brass`, `color-mix(in oklab, var(--brass) 12%, var(--panel))` |
| Agent (`:::agent`) | cyan outline, 12% wash, text chip "agent" | `--cyan`, same mix |
| Focus mirror (`hl`) | the shape's stroke becomes 3 px in the focus colour, and the label gets an outline | `--focus`; forced colours `Highlight` |
| Scroll region | faint grid | `--grid` |
| Motion | none | — |
| Forced colours | strokes `CanvasText`, fills `Canvas`, focus `Highlight` | system colours |
| `prefers-contrast: more` | dashed frames use `--edge` | existing remap |

Departure from the note: its focus mirror is a 2.5 px outline set by a
`data-hl` attribute. Here it is a 3 px stroke set by the class `hl`,
because every SVG attribute value must come from C-3518's closed kinds
(a class from `emit::Class` passes the C-3084 allowlist with no new
attribute), and 3 px keeps a 1.5 px difference from the emphasis edge.

**C-3531 Themes and accents.** (Amended: § Amendment 2026-12-06.) Every token above is a `light-dark()` pair,
so a theme switch re-renders nothing and sends no request. Node and edge
strokes reach 3:1 on `--panel` in both schemes; brass and cyan reach 6:1
(note § 6, measured); these pairs join the pairs the css-theming
contrast gate checks (C-3098 holds the axe run, not a contrast list). An accent is never only a colour: the chip word stays.

**C-3532 Legend.** A `ul.legend` follows the caption only when the diagram
uses `:::human`, `:::agent`, or both solid and dotted edges. Each item
names the mark in words ("brass outline: human", "cyan outline: agent",
"dotted line: wait or return"). Colour is never the only cue (SC 1.4.1).

### 5. The diagram block

**C-3540 Markup.** (Item 4 replaced by C-3592, § Amendment 2026-12-06.) `hex-diagram > figure` (no role), in this order:

1. `figcaption#x-<id>-cap`: the caption source (C-3550); then
   `p#x-<id>-desc`, the takeaway.
2. `ul.legend` per C-3532, when needed.
3. The toolbar (C-3541).
4. `div.stage[role=region][tabindex=0]` named "<caption>, diagram,
   scrollable": `svg[role=img][aria-labelledby=x-<id>-cap][aria-describedby=x-<id>-desc]`
   and `ul.labels[aria-hidden=true]` with nothing focusable in it. Natural
   size; pan is native scroll.
5. `details` "Diagram source" (C-3542), holding the code block
   `#x-<id>-src`.
6. `details` "Diagram as text" (C-3543), closed by default.

With no caption source (a `diagram-no-alt` error), the figure still
renders: no `figcaption`, the `svg` is `aria-hidden="true"` without
`role`, and the region is named "diagram, scrollable"; the text
alternative carries the content. The block anchor is `x-<id>`: `<id>` is
the fence or container `#id`, else C-3410's `code-<k>` for a fence and
the walker's block key for a container.

**C-3541 Toolbar.** (Amended by C-3575, § Amendment 2026-12-06 (2).) Buttons "Full width", "Zoom out", "Zoom in", "Fit",
"Copy source", rendered `hidden` and shown by `hex.js`. "Full width" is a
toggle (`aria-pressed`): it removes the stage's max-width so the figure
spans the content column. "Fit" scales the diagram to the region's width
(any factor up to 100%, never above). "Zoom out" and "Zoom in" step by
25% between 50% and 200%, from the nearest step after a Fit; a button at
its limit is `aria-disabled`. Scale is set through
`style.setProperty('--zoom', …)` (CSSOM, allowed by the CSP). No
gestures, no wheel handler, no key handler on the region beyond native
scroll, no focus trap. "Copy source" copies the raw source unchanged;
preflight already refused every control character (C-3513).

**C-3542 Source view and the Mermaid tokenizer.** "Diagram source" holds a
C-3410 code block of the source as written (lifted lines included), with
line numbers, Copy and C-3414 line comments; on an error the failing line
carries `span.l.err`. That nested block's id and comment key is
`x-<id>-src`, issued through `claim()` (C-3521), never a `code-<k>` of
its own: so its id cannot collide with the diagram's `x-<id>`, and its
line comments stay attached when the diagram block's id is the
`code-<k>` fallback of C-3540. `mermaid` is a C-3413 own language: a Rust tokenizer
of about 150 lines that emits the existing `t-` classes: the header
keyword and direction (`t-keyword`), per-type keywords (`subgraph`,
`end`, `participant`, `actor`, `alt`, `else`, `opt`, `loop`, `par`,
`state`, `class`, `note`, `autonumber`, `accTitle`, `accDescr`;
`t-keyword`), arrows and cardinality markers (`-->`, `-.->`, `==>`,
`->>`, `-->>`, `||--o{` and the like; `t-punct`), strings and bracket
labels (`t-string`), `%%` comments (`t-comment`), `:::human` and
`:::agent` (`t-type`), ids (`t-variable`). It highlights the source view,
`render=false` fences and Mermaid shown anywhere as code. Its projection
is the literal text (C-3414).

**C-3543 Text alternative.** (Reads the `Outline`: § Amendment 2026-12-06.) Authored: a caption source and a takeaway
source (C-3550). Derived: "Diagram as text" is built from the `Ir`, in
source order (IR ordinals), never written by a model, so it exists as
soon as the parse reply does, pending state included:

| Type | Derivation |
|---|---|
| Flowchart, activity, C4-style | numbered steps in IR order; a decision reads "Step 3, question: Signed?", then one sentence per outgoing edge: a labelled edge "If <label>, go to step <n>" ("return to" when n is earlier); the one unlabelled edge "Otherwise, go to step <n>"; further unlabelled edges "Or go to step <n>"; so a three-way branch lists three sentences. A fork reads "Step 2: in parallel, steps 3 and 4" (no release 1 source, Erratum 2026-12-07: The fork sentence ("Step 2: in parallel, steps 3 and 4") has no release 1 source, because state output never uses `<<fork>>`. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R10 merge check.].); a group is a headed sublist |
| Sequence | numbered messages, "3. Browser to Gate: POST /answer"; `alt`, `opt`, `loop` and `par` branches as headed sublists |
| State | "From pending on claimed to active"; start and end as "Starts at pending", "Ends after done" |
| Class | one row per class with its members, then relations ("Decision implements Block", "Record has many Block") |
| ER | one row per entity with its keys, then "RECORD has zero or more THREAD" |

Each node row is `li#x-<id>--<node id>[data-n=<ordinal>]` and carries the
node's full label, its link (C-3527) and its comment button (C-3545).

**C-3544 Keyboard, script-free reading and reflow.** (Focus mirror and label click withdrawn: § Amendment 2026-12-06.) Focus order: toolbar
buttons, the stage region, the "Diagram source" summary, the "Diagram as
text" summary, then each row's link and comment button. Focus on a row
adds class `hl` to the `[data-n]` shape and label with the same ordinal
(the focus mirror, C-3530). A pointer click on a visual label goes to the
same row action. Without script: labels hidden, toolbar hidden; caption,
takeaway, both `details` and every row usable. At 360 px and at 400% zoom
the stage scrolls and text keeps its size. Nothing animates; the focus
mirror stays visible under forced colours.

**C-3545 Comment targets.** Block key `x-<id>` (C-3540). Node key
`<block key>/n-<node id>` with the real id: flowchart node id, state id,
class name, ER entity name, sequence participant id. Pseudostates `[*]`,
synthetic nodes (by IR kind) and fork or join bars are not targets.
Sequence messages and edges have no stable id; their comments attach to
source lines through C-3414. The node comment button sits at the end of
the node's row in "Diagram as text", a mark `a.cm` of at least 24 × 24
CSS px, named `Comment on node "<label>" in diagram "<caption>"`. This
overrides `hex-console-comment-anywhere-2026-12.md` line 185 ("at the end
of its entry in the node label list"), which stays as written. `data-c`
stays off SVG `g` elements.

**C-3546 Component contract text.** (Replaced by C-3599, § Amendment 2026-12-06.) T11 replaces the body of
`crates/hex-ui/contracts/hex-diagram.md` with:

> # hex-diagram
>
> A figure around a server-made Mermaid diagram, with an authored caption
> and takeaway and a derived text alternative.
>
> **Markup.** `figure` holds, in order: `figcaption` with an id, then the
> takeaway `p` with an id; `ul.legend` when accents or mixed edge styles
> appear; the toolbar (Full width, Zoom out, Zoom in, Fit, Copy source;
> hidden until script runs); `div.stage[role=region][tabindex=0]` holding
> `svg[role=img]`, labelled by the caption and described by the takeaway,
> and `ul.labels[aria-hidden]` whose items carry `data-n`, `data-x` and
> `data-y`; `details` "Diagram source" with the highlighted source;
> `details` "Diagram as text" with one row per node, each with its full
> label, link and comment button.
>
> **Why HTML labels.** axe cannot measure the contrast of SVG `text`; the
> SVG holds shapes and edges only, with no colour of its own.
>
> **Behaviour.** The element turns label coordinates into percentages,
> toggles full width, fits to the region, zooms from 50% to 200% by 25%
> through a CSS property, marks the shape and label with the same
> `data-n` as the focused row, and adds `hex-diagram.css` when a morph
> brings the page's first diagram. No gestures, no wheel handling, no
> focus trap. Nothing is sent or received.
>
> **Looks.** Colour comes from `hex-diagram.css` tokens through
> `light-dark()`; under forced colours shapes, strokes and labels use
> system colours. A diagram that does not render shows its highlighted
> source and a pill naming the reason.

### 6. Authoring surface and contract changes

**C-3550 Forms.**

- Fence: ```` ```mermaid {#pairing title="Pairing flow" desc="…" render=false} ````.
  The C-3406 `mermaid` row becomes `id`; `title` (caption); `desc`
  (string ≤ 200 characters, the takeaway); `render` (bool, default true;
  `false` shows the highlighted source only and is exempt from every
  pill and every lint rule: the escape hatch for forge-only diagrams and
  teaching). Other attributes are `fence-attr-unknown`; a bad value is
  `fence-attr-value`.
- Container: `:::diagram{#pairing caption="Pairing flow"}` with Mermaid
  source as its body; its attributes are unchanged (C-3003). Tracked
  files hold no container today, so none needs a migration.
- Inside the source: `accTitle:`, `accDescr:` or `accDescr { … }`,
  `%% link <id> <target>`, `:::human`, `:::agent`.

New blocks use `accTitle` and `accDescr`, which forges read; the skill
teaches only those. Fence `title` and `desc` (container `caption`) are
accepted equivalents, used by the line-neutral backfill of cited records
(C-3552). Precedence, stated once: caption = `title` or `caption`, else
`accTitle`; takeaway = `desc`, else `accDescr`.

**C-3551 Lint rules.** (Amended by C-3589, § Amendment 2026-12-06.) `hex lint` and `hex_record_check` run preflight
and the worker path, layout included (C-3512), and report these rules
under `adr_0034` C-3470's fields with existing classes only; the `rule`
slug carries the precision no existing `class` can. `directive` holds
`diagram`; `line` is the 1-based line in the file; the message names the
sub-reason. `render=false` blocks get no rule.

Departure from the note's lint list (note `:398-407`): its
`diagram-syntax` (the `@{` shapes) folds into the `diagram-gate`
message, because preflight refuses `@{` (C-3513, step 2), and its
`diagram-label-long` into the `diagram-size` warning. Each is a
sub-reason of an existing rule, and a separate slug would split one fix
across two names. `diagram-render` and `diagram-link` are added: lint
now runs layout (C-3512), so a killed or failed layout needs a rule of
its own, and `%% link` (C-3527) needs one for its target checks.

| Rule | Class | Severity | Contract |
|---|---|---|---|
| `diagram-gate` | forbidden_key | error | C-3513, C-3514 |
| `diagram-parse` | bad_type | error | C-3514 (the engine rejects the source) |
| `diagram-render` | bad_type | error | C-3511, C-3512 (killed at the deadline, worker crash, layout error, invalid reply) |
| `diagram-semantic` | bad_type | error | see below |
| `diagram-no-alt` | missing_attribute | error | C-3543, C-3550 (a rendered block without a caption source or without a takeaway source) |
| `diagram-size` | misplaced | error over a cap; warning over a soft limit (per finding) | C-3513, C-3514 caps; soft: over 20 nodes, 30 edges, 6 participants, 15 messages, 40 columns per label line (C-3516, C-3563), or over 32 diagrams per record (C-3520) |
| `diagram-link` | bad_type | error | C-3527 |
| `diagram-unsupported-type` | bad_type | warning | C-3504, C-3505; the message names the interim pattern |

`diagram-semantic` cases and their detection stage: an empty diagram (IR:
zero nodes and zero messages); `end` as an unquoted node id or label
(preflight text: an edge whose target token is `end`, case-folded, outside
a `subgraph … end` pairing); a message to a participant not declared when
the diagram declares participants explicitly (IR). A rendered block shows
each finding as C-3505's pill, not as a separate `hex-error`. "Valid
Mermaid, not supported by the console yet" is the `diagram-parse` message
when the oracle accepts what the engine rejects (fixtures only). The
slugs freeze under C-3037 when the spike pipeline passes.

**C-3552 Backfill.** In the pipeline that turns `diagram-no-alt` on, every
tracked Markdown fence with a release 1 header and `render` true gets a
caption and a takeaway. Measured 2026-12-05: 48 tracked fences in 37
files, 0 containers. One of them, `.claude/skills/hex-init/assets/templates/plan.md`,
is a git-tracked installed copy, which the gate excludes: `grim install`
refreshes it from `hex/hex-init/`. That leaves 47 fences in 36 files
outside `.claude/`; the design note's 11 already comply (one with `acc`
lines, ten `render=false`), so 36 fences in 35 files change. The backfill
is line-neutral: it adds `title="…"` and `desc="…"` to the fence's info
line and adds no line, because records are cited by line. Fixture copies
of real records are re-copied from their backfilled originals. The
pipeline proves zero `diagram-*` errors over
`git ls-files '*.md' ':!.claude/'` and an unchanged line count per file
before the rule merges.

**C-3553 C-3004, new text.** (Replaced by C-3597, § Amendment 2026-12-06.) `adr_0030` C-3004 reads (see its amendment):

> **C-3004 Diagrams.** A ` ```mermaid ` fence or a `diagram` container
> holds Mermaid source. The console renders the types of `adr_0035`
> C-3502 (release 1: `flowchart` and `graph` in TD, TB, BT, LR and RL
> with `subgraph`, and the activity and C4-style patterns on them;
> `sequenceDiagram`; `stateDiagram-v2` and `stateDiagram`;
> `classDiagram`; `erDiagram`); a fence with `render=false` shows its
> highlighted source only. Preflight runs on the server; parse and
> layout run in a killable worker process behind one engine module,
> never in the record walk, which only reads a cache; a page waits at
> most 250 ms for cold diagrams and a push never waits. The emitter
> writes SVG through C-3084 from the engine's geometry, never from its
> SVG, with node labels as HTML (contract decisions amendment, item 1).
> Caps are those of `adr_0035` C-3513 and C-3514, with at most 32
> rendered diagrams per record. Any other type, a refusal, a parse
> error, a cap, a pending, killed or failed render shows the highlighted
> source with a pill naming the reason and, where one exists, the line;
> fence and container behave the same, and neither renders `hex-error`.
> `hex lint` and `hex_record_check` run the same preflight and worker
> path and report the `diagram-*` rules of `adr_0035` C-3551.

**C-3554 C-3084, new SVG sentence.** (Replaced for diagrams by C-3598, § Amendment 2026-12-06.) In `adr_0030` C-3084, the sentence
from "The SVG emitter for DAG and diagrams" to "`style` or `href`." reads:

> The SVG emitters for the DAG and for diagrams write only `svg`, `g`,
> `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon` and `path`,
> with only `viewBox`, `preserveAspectRatio` (value `none`), `x`, `y`,
> `width`, `height`, `rx`, `ry`, `cx`, `cy`, `r`, `x1`, `y1`, `x2`, `y2`,
> `points`, `d`, `fill` (value `none`), `class`, `role`,
> `aria-labelledby`, `aria-describedby`, `aria-hidden`, `focusable` and
> `data-*`; values are numbers, number lists, emitter-computed path
> data, enum values, ids the walker issued, or, for the DAG's
> `data-from` and `data-to`, a validated pipeline id; never `text`,
> `marker`, `defs`, `use`, `foreignObject`, `script`, `style`, a `style`
> attribute, `href` or an `on*` attribute. Diagram labels are HTML
> (contract decisions amendment, item 1).

**C-3555 C-3099a.** In `adr_0030`'s console diagrams amendment section,
pointed from C-3099:

> **C-3099a Diagram stylesheet.** The CSS limit of C-3099 counts
> `hex.css`. `hex-diagram.css` is counted apart: a page links it only when
> it holds at least one rendered diagram; it is at most 6 KB compressed;
> it counts toward the total static limit and the 8-request limit. The
> Rust budget test sums it on its own. The Playwright budget test runs on
> one page with diagrams and one without.

The reason: after T10, CSS stands near 18,798 B of 20,480 B (`adr_0034`
C-3492), and seven families with UML ends, crow's feet and accents will
not fit in what is left. Pages without a diagram pay 0 B.

**C-3556 Loading the stylesheet.** The server links `hex-diagram.css` in
the head of a page whose first render holds a `hex-diagram` block or a `dg-off` figure (Erratum 2026-12-07: The shell links `hex-diagram.css` on any `<hex-diagram>` block or `dg-off` figure, not only where a stage exists. The stylesheet loads on any block. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 runs 4 and 5; `crates/hex/src/console/views/shell.rs`.].). When a morph inserts the page's first `hex-diagram` block,
`hex.js` appends the same `link rel=stylesheet` once (a `link` `href` is
not a Trusted Types sink). No other page loads it.

### 7. The skill `hex-diagram`

These are contracts for T11's skill pipeline. No skill file is edited by
this record.

**C-3560 Identity.** Name `hex-diagram`, the eleventh skill of the `hex`
bundle: a library skill with no tier, no phases, no gate and no
spawning, like `hex-core`. `hex/hex.toml` `[skills]` gains
`"hex-diagram" = "./hex-diagram:latest"` in the form of its siblings.
`hex-core/SKILL.md` indexes it; the `protocol.md` load map gains one row
(open it in a phase that writes a record holding structure, flow or a
data model); `record-blocks.md` links it in one line and copies nothing.
It names capability classes only, never a model.

**C-3561 Files and trigger.**

| File | Lines (target) | Holds |
|---|---|---|
| `hex/hex-diagram/SKILL.md` | about 150 (≤ 500, ≤ 5,000 tokens) | when to draw and when not, the type table (C-3562), limits, the lint loop, mode hooks, links; as shipped also how to write the fence (info line, `%% link`, a pointer to `record-blocks.md`; Erratum 2026-12-07: The description and the nine reference files match the shipped skill. One difference: `SKILL.md` also holds a "Write it" section (the fence info line, `%% link`, `:::human` and `:::agent`, and a pointer saying block syntax lives in `record-blocks.md`), which C-3561's "Holds" cell does not list. It is 144 lines, not about 150. The `fork1` and `join1` ids are named in its flowchart rule. [`hex/hex-diagram/SKILL.md`; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R20 merge check.].) |
| `references/flow-activity.md` | 40 to 80 | flowchart, the activity pattern, fork and join ids, swimlanes |
| `references/sequence.md` | 40 to 80 | participants, `alt`, `loop`, `autonumber`, replies |
| `references/state.md` | 40 to 80 | states, events, `<<fork>>`, composite states |
| `references/class.md` | 40 to 80 | members, visibility, relations, multiplicity |
| `references/er.md` | 40 to 80 | entities, keys, cardinality words |
| `references/c4.md` | 40 to 80 | C4 vocabulary on a flowchart; native C4 from release 2 |
| `references/schedule.md` | 40 to 80 | gantt and timeline (release 2); the plan `dag` directive meanwhile |
| `references/pitfalls.md` | 40 to 80 | C-3564 |
| `references/text-alternatives.md` | 40 to 80 | writing `accTitle` and a one-sentence `accDescr` |

Each reference opens only when its type is drawn. Every example in them
is a gallery fixture and lints clean. Description (entry triggers only):

> Use when a record, plan, ADR, discussion, review or answer explains
> flow, order, lifecycle, structure, a data model or an architecture in
> prose or ASCII art; when the user asks to draw, sketch or diagram
> something (flowchart, activity, sequence, state, class, UML, ER, data
> model, C4, architecture, gantt, timeline); or when a Mermaid block
> fails `hex lint`.

**C-3562 Type selection.** `SKILL.md` holds this table. Its "Key" column
names a `TABLE` key or "—" for a row that is not an engine type (C-3569).

| The question the reader has | Diagram type | Key | Console renders | Not when |
|---|---|---|---|---|
| What steps, branches or parallel work happen? | flowchart as activity | `flowchart` | release 1 | fewer than 4 steps: a numbered list |
| Who calls whom, in what order? | `sequenceDiagram` | `sequence` | release 1 | one caller, one callee, one call: a sentence |
| What states does one thing pass through, on which events? | `stateDiagram-v2` | `state` | release 1 | the "states" are steps of a process: activity |
| What entities, keys and cardinalities? (data model, "DMR") | `erDiagram` | `er` | release 1 | the question is about code types: class |
| What types, interfaces and relations in code? (UML) | `classDiagram` | `class` | release 1 | the question is about stored data: ER |
| What systems and containers exist, and who uses them? | C4-style flowchart with boundary subgraphs | `flowchart` | release 1 | the change stays inside one container |
| How do options differ structurally? | one small flowchart per option, shared ids for shared parts | `flowchart` | release 1 | options differ only in values: a table |
| What is the schedule? | `gantt` | — | release 2 (meanwhile the plan `dag` directive or a table) | dates are unknown |
| What happened when? | `timeline` | — | release 2 (meanwhile a table) | fewer than 4 events |
| What is the plan's dependency graph? | the plan `dag` directive, or the template's `graph TD` with wave subgraphs | — | yes (directive or flowchart) | |
| Exact values, a comparison, fewer than 4 items | a table or a list, no diagram | — | n/a | |

**C-3563 Limits and per-type rules.** One idea per diagram. Prefer ≤ 12
nodes; over 20 warns (`diagram-size`). ≤ 40 columns per label line. ≤ 6
participants and ≤ 15 messages per sequence. ≤ 10 states, ≤ 8 classes or
≤ 8 entities. ≤ 5 members or attributes shown per box. At most one
subgraph level unless the levels are the point. `accTitle` and
`accDescr` always. Per type: ids short `[A-Za-z][A-Za-z0-9_]*`, never
`end`, never starting `__`, prose in the label; quote every label holding
anything beyond letters, digits and spaces; flowchart decisions are
questions ending in `?` whose edges carry `|yes|` and `|no|` or the
answer values; activity uses `fork<n>` and `join<n>`, no `@{ shape }`;
sequence uses `->>` for calls, `-->>` for replies, `autonumber`, and
`alt` for each error branch that matters; state puts events on
transitions and `[*]` at start and end, never process steps as states;
class shows only the members the decision needs, relations with
multiplicity; ER gives every relation a verb label and marks `PK` and
`FK`; C4-style labels read "name [type: technology]" and every edge says
what flows and how; `:::human` marks a person's action, `:::agent` an
agent's, nothing else. A one-file change gets no diagram, unless its options differ in structure (Erratum 2026-12-07: As shipped, the skill reads "A one-file change gets no diagram, unless its options differ in structure": options that differ in structure get one small flowchart each, even when the change touches one file. [`hex/hex-diagram/SKILL.md`; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R20 merge check.].).

**C-3564 Pitfalls** (Amended by C-3596, § Amendment 2026-12-06.) (measured against `mermaid.parse` 12.4.1 and `mmdr`
0.3.1, note § 9). Rejected by Mermaid: `A[start] --> end`; unquoted
parentheses in a label; `A -> B` in a flowchart; `participant end` once a message names it; an ER
relation without a label. Accepted by Mermaid but wrong: `A---oB` (a
circle edge end; Erratum 2026-12-07: Measured against Mermaid 12.4.1, `participant end` alone parses and fails only once a message names it. `A --> oB` is an ordinary edge to a node `oB`; the circle end is `A---oB`. `hex/hex-diagram/references/pitfalls.md` uses these forms. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R20 merge check.].); a gantt `after` to an unknown id; `<img onerror>` in a
label (the console shows it as text). Accepted by Mermaid, broken in the
engine: `@{ shape: fork }` (a stray node); `accTitle` or `accDescr` in
state and ER diagrams (drawn as nodes; the preflight lifts them, so they
are safe in the console); a `;` inside `accDescr` split a flowchart line
(the preflight lifts it first). Refused by the console, rendered by
forges: `click`, `style`, `classDef`, init directives, front matter.

**C-3565 Lint loop.** (Amended by C-3596, § Amendment 2026-12-06.) After writing a record that holds a diagram, the
agent runs `hex lint <file>` or calls `hex_record_check`, fixes every
`diagram-*` error, and only then reports done. Where neither exists, it
checks each diagram against C-3563 and C-3564 itself and says in its
report that no parser checked the diagram.

**C-3566 Mode hooks.** Each mode's `SKILL.md` gains at most 2 lines that
link `hex-diagram` and state its row (on top of `adr_0034` C-3481's), and
stays within 500 lines and 5,000 tokens. The shipped skill text will ask
for the following; a "must" applies only on its trigger.

| Mode | The skill text will ask for (must, on its trigger) | Should |
|---|---|---|
| `/hex-discuss` | — | an activity or sequence diagram of the current flow when the topic is a process; a state diagram when a lifecycle is argued about |
| `/hex-architect` | a C4-style diagram when the decision spans more than one container or component | one diagram per option's structural difference; an ER diagram for a data decision; a sequence diagram for a protocol decision |
| `/hex-plan` | a sequence diagram when an interface change crosses components; `acc` lines on the template's dependency graph | a state diagram for a changed lifecycle |
| `/hex-review` | — | in a review record, a sequence diagram of each changed interface flow; a state diagram of a changed lifecycle |
| `/hex-execute` | — | update a diagram the code now contradicts |
| `/hex-finalize`, `/hex-loop`, `/hex-retro`, `/hex-init` | — | — |

**C-3567 Templates.** (Citations stale after T10P9, `9bfb045`; Erratum 2026-12-07: After T10P9 (`9bfb045`) the citations `adr.md:135`, `plan.md:160-171` and the placeholder text no longer hold. The C4-style fence went into the Context section of `hex/hex-init/assets/templates/adr.md`; the wave graph of `plan.md` keeps its `accTitle: Pipeline waves` and `accDescr`. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R20 merge check.].) `adr.md:135`'s `[Diagram or description of the
architecture]` becomes a `mermaid` fence holding `flowchart TB`,
`accTitle: [Name]`, `accDescr: [One sentence: what to conclude]` and a
two-node C4-style placeholder. `plan.md:160-171`'s wave graph gains
`accTitle: Pipeline waves` and `accDescr: [Which pipelines run in
parallel and which wait]` after its header. `discussion.md` gains no
diagram slot: `/hex-discuss` places a diagram in the thread it explains
(C-3566), and an empty slot invites a diagram where none is needed.
`hex lint` over the templates reports no error.

**C-3568 Evals.** (Amended by C-3596, § Amendment 2026-12-06.) Plugin-eval cases under `hex/evals/plugin-eval/evals/`,
each a directory with `case.yaml` (`schema_version: "1.1"`) and
`scaffold.sh`, in the `architect-low-adr` format. They run a model, so
their outcome is not deterministic; the `lint` grader is.

| Case | Prompt shape | Graders |
|---|---|---|
| `diagram-adr-structure` | `/hex-architect medium` on integrating two services in a scaffold (spans two containers, so the conditional must applies) | `tool_used` Write `input_match` `\.agents/adrs/` matching `mermaid` and `\[Container`; `lint` |
| `diagram-plan-sequence` | `/hex-plan medium` adding an endpoint called by a second component | a plan Write matching `sequenceDiagram`; `lint` |
| `diagram-discuss-flow` | `/hex-discuss` on a release process | the discussion Write matching `flowchart` with `fork1`; `lint` |
| `diagram-review-sequence` | `/hex-review` of a scaffold branch that changes a call between two modules | a review record Write matching `sequenceDiagram`; `lint` |
| `diagram-type-choice` | "draw the lifecycle of a plan step" | a Write matching `stateDiagram-v2`; none matching `flowchart` |
| `diagram-none-when-trivial` | `/hex-plan low` renaming one function in one file | `tool_used` Write `input_match` ```` ```mermaid ```` with `max: 0` |
| `diagram-trigger` | "draw a sequence diagram of the pairing flow" | `tool_used` Skill `input_match` `hex-diagram`, `min: 1` |
| `diagram-lint-clean` | `/hex-architect medium` on a data-model decision | `lint` over `.agents/**/*.md` |

New grader type `lint` in `hex/evals/case_run.py`, registered in
`GRADERS`: `{type: lint, paths: [<glob>…], rule_prefix: "diagram-"}`.
It runs `hex lint --json` on the workspace files that match `paths` and
changed during the run; ok when at least one file matched and no finding
has `severity` `error` (or no `severity`) and a `rule` starting with
`rule_prefix`. It fails with "hex binary missing: grader would be
vacuous" when `hex` is not on `PATH`, as `remote_unchanged` does for a
missing origin. Lint fixtures also run without a model. P5's second
fidelity check (C-3523) takes the diagrams these runs write.

**C-3569 Pin test.** `diagram_types_equal_the_skill_table` reads the
C-3562 table in `hex/hex-diagram/SKILL.md` and fails unless the set of
"Key" values of rows marked "release 1" equals `TABLE`'s keys, in the
manner of `fence_section_equals_the_record`.

### 8. Budgets and performance gates

**C-3570 Binary allowance** (Replaced by C-3593, § Amendment 2026-12-06.) (`adr_0034` C-3416 amended). Until the spike
pipeline reports, T11 has no allowance. Then T11's pipeline that adds the
engine dependency raises `max_bytes` in `crates/hex/size.toml` by the
spike's measured in-tree delta on x86_64 gnu plus 10%, at most 5,242,880
B, from the value standing at that pipeline's base. When the later of
T10's and T11's last pipelines merges, `max_bytes` becomes the measured
size plus 5%. Gated on x86_64 gnu; the other 7 targets are measured and
reported. Against the pre-T10 base the growth is bounded by T10's
measured +3.36 MB plus T11's bound of 4,499,024 B; the allowances are
4,194,304 B and at most 5,242,880 B.

**C-3571 Page budgets.** (Amended: § Amendment 2026-12-06; rewritten by Erratum 2026-12-07: `hex-diagram.js` is its own module. `hex.js` loads it by `import()` only on a page holding a `<hex-diagram>` block, once, also when a morph brings the first block (S-3543's shape, as `hex-diagram.css` under C-3556). The shell names it in `template#hex-diagram-js`. Shared core state (key registry, preferences, `announce`) stays in `hex.js`; `HexElement` reaches the module through the loader, passed through `define`, and is not bundled twice. Gates at zstd-3: the loader's share of `hex.js` is at most 2,048 B; loader share plus module is at most 6,144 B (replacing the first ruling's module limit of 4,096 B; measured at the ruling: module 4,250 B, loader 241 B); the scripts a page loads, `gate-*` excluded, are at most 35,840 B on a plain page and 41,984 B on a diagram page; a plain page requests neither diagram asset; a diagram page makes at most 8 requests outside the frame set, the module counted. At the integration gate the figures were: plain page 34,209 of 35,840 B, diagram page 38,708 of 41,984 B, loader 291 of 2,048 B, loader plus module 4,790 of 6,144 B (cited as reported in the plan log). The last sentence of C-3571 now reads "in the form of C-3099c" (`adr_0030` C-3099c). [Meta ruling 2026-12-06, 7, 11 (with "Amended same day (envelope)") and 13; plan amendments (3) and (5); `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 integration gate entry.].) The diagram client is its own module, `hex-diagram.js`: `hex.js` loads it by `import()` only on a page holding a `<hex-diagram>` block, once, also when a morph brings the first block; the shell names it in `template#hex-diagram-js`.
Gates at zstd-3: the loader's share of `hex.js` ≤ 2,048 B; loader share plus module ≤ 6,144 B; scripts a page loads, `gate-*` excluded, ≤ 35,840 B on a plain page and ≤ 41,984 B on a diagram page (C-3099 per page).
A plain page requests neither `hex-diagram.css` nor `hex-diagram.js`. `hex.css` gains 0 B; `hex-diagram.css` ≤ 6 KB compressed (C-3099a).
A diagram page makes ≤ 8 requests outside the frame set, the module counted.
A fixture plan holding 10 release 1 diagrams meets C-3099's HTML clause as amended by the page-weight amendment,
in the form of C-3099c (`adr_0030`).

**C-3572 Render time.** (Replaced by C-3593, § Amendment 2026-12-06.) Targets, unmeasured until the spike pipeline: on
an idle reference runner, per type p95 ≤ 250 ms cold (spawn, parse,
layout, emit); a page of 10 diagrams ≤ 1.25 s cold on 2 workers (10 ×
250 ms ÷ 2); ≤ 5 ms per diagram from the cache. A render benchmark
measures them and reports the host's load average beside each number.
The gates that bind are the spike's (C-3523) and the deadline (C-3512).
Departure from the note's 1 s for ten cold diagrams: 1.25 s follows from
the per-type target, the 2-worker limit and the spawn per job; 1 s would
need either a third worker or a 200 ms per-type target, neither of which
the spike numbers support.

**C-3573 Determinism and accessibility.** (Goldens withdrawn: § Amendment 2026-12-06, C-3592.) Each gallery fixture has a
golden SVG, byte-identical on the x86_64 gnu CI image; on the other CI
images the test checks structural equality (ordinals, shapes, classes,
coordinates within 1 px). The spike pipeline records cross-target drift.
Playwright with axe on every diagram fixture: both schemes, 360 px, 400%
zoom, reduced motion, forced colours; 0 `violations` and 0 `incomplete`.

### 9. Delivery

**C-3580 Track T11.** (Re-planned: § Amendment 2026-12-06.) One new track, "Console diagrams and the diagram
skill", wave 5: built after T5 is at `State: review` or later and after
the T10 pipelines it extends. P1 is a gate: no other T11 pipeline starts
before its note records a pass.

| Pipeline | Owns |
|---|---|
| P1 Engine spike (gate) | the C-3523 measurements and their dated research note; corpus fixtures under `crates/hex/tests/fixtures/diagrams/`; no production code |
| P2 Source gate, worker and lint | `Cargo.toml` deps, `size.toml` allowance, `console/diagram/{engine,model,preflight,ir,types,worker,supervise}.rs`, the hidden `__diagram-worker` subcommand, the C-3551 rules, the hostile corpus, the differential test, the fuzz target, the backfill (C-3552) |
| P3 Layout path and emitter | `console/diagram/{emit,cache,schedule}.rs`, block markup, the walk's diagram path, `css/hex-diagram.css`, C-3099a budget tests, goldens; flowcharts stay on the subset unless P1's flowchart time row passed |
| P4 Reading surface | text alternative, toolbar, focus mirror, comment targets, the `mermaid` own language, `web/elements/hex-diagram.ts`, `contracts/hex-diagram.md`, gallery `diagrams.html`, Playwright specs |
| P5 Skill | `hex/hex-diagram/`, mode hooks, templates, evals, the `lint` grader, `hex/hex.toml`, the DESIGN.md edit, `README.md:84` and `hex/README.md:14` ("ten skills" becomes "eleven"), the pin test, the `record-blocks.md` link line; the second fidelity check |
| P6 Flowchart path | either the deletion of `layout/parse.rs` and `layout/drawing.rs` (engine passed) or E's own layered flowchart layout on `Geometry` (engine failed the time row) |
| P7 Bundle | the built `crates/hex-ui/assets/` and `CONTRACTS.md`, regenerated once, then the budget test |
| P8 Release 2 | gantt, timeline, native C4, each by its own amendment (C-3504) |

Beside T10 and T7b, the `crates/hex-gate` daemon part of T7 (goal file
`hex-web-console.md:245`), T11 touches
none of: T10's highlighter module `console/render/highlight.rs` until
T10's "Code and highlighter" pipeline merges (P4 then adds one
own-language row); the manifest fence section and `components.toml`
until T10's "Grammar and contracts" merges (P2 then adds `render` and
`desc`); the finding fields in `console/model.rs` and
`schemas/tool-hex_record_check-output.json`; `record-blocks.md` until
T10's "Skill text" merges; `crates/hex-ui/assets/` and `CONTRACTS.md`
except in P7, after T10's "Bundle"; anything in `crates/hex-gate`. Where
it meets T10: P2 needs C-3470's `rule` and `severity`; P4's tokenizer
plugs into C-3413's own-language table and its line comments into
C-3414; comment targets build on T5's comments. T11 is not on the
critical path: T8 does not wait for it, and if P5 is not at review when
T8 cuts the release, `hex-diagram` ships in the next release.

Program-table row:
`| T11 | Console diagrams and the diagram skill: engine spike gate, Mermaid preflight, worker process and lint, server layout with the console's own SVG emitter, diagram block with text alternative, toolbar and node comments, the `hex-diagram` skill | T5 (State review or later); T10 Grammar and contracts, Code and highlighter, Skill text and Bundle merged before the T11 pipelines that extend them | `adr_0035` | 5 | `plan_hex_web_console_t11_diagrams.md` (to write) |`

## hex/DESIGN.md change

This run edits no DESIGN.md text. The edit lands in T11's skill pipeline,
in the same change as the first shipped `hex-diagram` file (§ Amendment
rule). Current count: 4,996 words; `adr_0034`'s edits take it to 4,998,
then 4,989.

**Edit.** § Shape, Members (`hex/DESIGN.md:32`): "ships ten `hex-*`
skills" becomes "ships eleven `hex-*` skills". 0 words added.

No other sentence needs a change. Read against the file: Orchestrators
names four and stays four (`hex-diagram` orchestrates nothing); the tiered
shape names three and stays three; the gate exemption list names five
skills and leaves out `hex-core`, the other library skill, so a skill
without a gate needs no entry; § Runtime's "markdown plus two stdlib
Python scripts" stays true (the skill is Markdown); § Shape's single-source
sentence is handled in § Architectural deviations, item 1.

## Non-Functional Requirements

| Axis | Impact of this decision |
|---|---|
| Scalability | caps per diagram (C-3513, C-3514); 32 rendered diagrams per record; 2 workers; a queue of 32; an LRU of 64 entries and 8 MiB |
| Availability | an engine crash, abort, stack overflow, out-of-memory or hang ends one worker only (C-3511); a 2 s deadline, negative cache and circuit breaker (C-3512); the page always answers |
| Latency | the walk only reads a cache; a page GET waits ≤ 250 ms; a push never waits; targets p95 ≤ 250 ms per type and ≤ 1.25 s for 10 cold diagrams on 2 workers, unmeasured (C-3572); spawn cost measured in P1 |
| CPU contention | at most 2 workers at lowered priority, beside agent tool calls on the same host; jobs only for open pages (C-3512) |
| Security | (superseded by § Amendment 2026-12-06, C-3594) no script, fetch or source-derived attribute value; preflight refusals for forge parity, IR checks in depth, a validated worker reply; `%% link` through C-3065; hostile corpus, differential oracle test and fuzzing in the merge gate; no CSP change |
| Supply chain | a young 0.3.x crate (maintainer count not checked): pinned exactly, fixes upstream or through a `[patch]` fork, swap bounded by the trait (C-3510, C-3522); 12 crates new to the workspace lock (33 in the spike's tree), plus `unicode-width` and `unicode-segmentation`, lengthen 8-target builds and CI; their MIT, Zlib and ISC notices join the dist attribution output |
| Cost | (superseded by § Amendment 2026-12-06, C-3593) binary bounded by 4,499,024 B on x86_64 gnu, allowance from P1's in-tree measurement (C-3570); one 6 KB stylesheet on diagram pages; no model tokens at render time |
| Operability | `diagram-*` lint rules with file lines over MCP; one log line per job; "diagrams paused" with its log line; the spike note; `task rust:size`; a render benchmark that reports host load |

## Scenarios

Fixtures are frozen copies under `crates/hex/tests/fixtures/`. "Stub
engine" is a `DiagramEngine` test double; "stub worker" a test binary
speaking the worker wire. Rows marked "review check" are checked at plan
review, not by an automated test.

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3501 | The seven release 1 examples of C-3502 as fences | the record renders | each is a `hex-diagram` with an `svg`, labels, caption and takeaway; no pill | C-3501, C-3502, C-3540 | `r1_examples_render` |
| S-3502 | The activity example; a node `fork1x`; a flowchart with `F@{ shape: fork }` | render and lint | `fork1` and `join1` are bars with no label; `fork1x` is a process node; the third shows source, a pill naming the line and `@{`, and `diagram-gate` | C-3503, C-3505, C-3513 | `activity_bars_and_shape_refusal` |
| S-3503 | Fences `gantt`, `pie`, `C4Container`, and a `plantuml` fence | render and `hex lint --json` | the first three show source and pills with the C-3504 pointers where defined, three `diagram-unsupported-type` warnings, exit 0; the `plantuml` fence is a code block, not a diagram | C-3501, C-3504, C-3505, C-3551 | `unsupported_types_pill` |
| S-3504 | The same unparsable source as a fence and as a `:::diagram` container | render | identical pill and marked line in both; no `hex-error` | C-3505, C-3553 | `fence_and_container_fail_alike` |
| S-3505 | Sources with NUL; a lone CR; U+2028; U+202E in a label and in `title`; a BOM mid-source; CRLF; `A-->B; click A x`; `CLICK A x`; `class A foo` in a flowchart; `class Foo` in a class diagram; `<<interface>>`; `<br/>`; `<img onerror=x>` in a label; front matter; `%%{init}%%`, starting on file line 10 | preflight, render and lint | refusals for NUL, CR, U+2028, U+202E (both places), mid BOM, both `click` forms, flowchart `class`, front matter and `%%{`; CRLF, `class Foo`, `<<interface>>` and `<br/>` pass; the `<img>` label renders as escaped text; a refusal on diagram line 3 has finding `line` 12 and pill "line 12 (diagram line 3)" | C-3513, C-3526 | `preflight_order_and_refusals` |
| S-3506 | One source per cap: 16 KiB + 1 B, 301 lines, a 2,049-byte line, 4,097 tokens, nesting 9, 101 nodes, 201 edges, depth 4, 31 groups, a 201-byte label line, 151 messages, 21 participants, 51 members, `nodes × edges` over 20,000; ids `__x` and `A:::human`; a stub parse returning a style effect | preflight and IR check | `diagram-size` error for each cap naming its unit; `diagram-gate` for `__x` and the style effect; `human` accepted | C-3513, C-3514 | `caps_and_ir_check` |
| S-3507 | A flowchart with node id `Größe` and labels "名前", "👍" and "שלום"; a property test putting non-ASCII in every text slot of every family | build the engine input with a recording stub engine | the stub receives ordinals and ASCII only; "名前" shadows to `0000`; the comment key uses `Größe`; the property holds for every slot | C-3514, C-3515, C-3516 | `engine_input_ascii_property` |
| S-3508 | One fixture per family, `FONTCONFIG_FILE` pointing at a directory holding a real TTF, a writable `XDG_CACHE_HOME`, and non-ASCII labels | run the worker on Linux under strace | geometry identical to a run without fonts; no `mmdr/` directory created; zero font file opens | C-3511, C-3515, C-3523 | `worker_reads_no_fonts` |
| S-3509 | `engine::input::layout_config()`; the source tree | unit test; grep test | `fast_text_metrics` is true; the engine crate is named only in `console::diagram::engine` | C-3510, C-3515 | `layout_config_fast_metrics`, `engine_named_once` |
| S-3510 | Stub workers that overflow the stack, abort, allocate past the limit, loop forever, write 5 MiB, or reply with a node count unlike the IR's | render each | each block shows "diagram failed to render" or "diagram too slow to lay out" and `diagram-render`; the loop is killed at 2 s; `hex mcp` still serves the next request; the child's environment holds only the listed variables and its cwd is its temp directory | C-3511, C-3512 | `worker_isolation_failures` |
| S-3511 | A killed job's source; 3 kills within 10 minutes; 35 jobs submitted at once; two pages waiting on one key; a watcher change to a record with no open page; shutdown with a running child | render, wait, edit, stop | the killed key is not retried until its source changes; then "diagrams paused" with one log line; with 2 running and 32 pending, the 35th job shows "diagram queue full"; one job serves both pages; the watcher spawns nothing; shutdown leaves no child and no temp directory | C-3512 | `worker_supervision` |
| S-3512 | A stub worker whose layout exceeds the lint deadline | `hex lint --json`; `hex_record_check` | `diagram-render`, exit 1; the same finding from the tool | C-3511, C-3551 | `lint_runs_layout_through_worker` |
| S-3513 | Three slow stub diagrams in one record | render | at most 2 workers run at once | C-3512 | `diagram_workers_two` |
| S-3514 | CJK, emoji and RTL label fixtures; a 90-column label; a 41-column label | Playwright label-fit and lint | every label box fits its shape; the 90-column label is clipped with an ellipsis and complete in its row; the 41-column label gets a `diagram-size` warning | C-3516 | Playwright `diagram-label-fit`, `shadow_run_width` |
| S-3515 | A stub engine returning geometry for every `Shape`, `Head` and `Line` | emit | output equals the golden; every `emit::Class` value has a CSS rule | C-3517, C-3518 | `emitter_from_geometry_stub`, `class_enum_css_drift` |
| S-3516 | Every emitted fixture SVG and the plan DAG SVG | allowlist scan | only C-3554's elements and attributes; no `text`, `marker`, `defs`, `style`, `href`; each value of an allowed kind; every coordinate has at most one decimal | C-3518, C-3526, C-3554 | `diagram_svg_allowlist` |
| S-3517 | One source in two records with different `#id`s; 65 distinct sources; sources whose markup sums past 8 MiB | render | one job for the shared source, each block with its own ids; no cache value holds an id or link; the 65th and the 8 MiB overflow evict least recently used; one log line per job with key prefix, family, ms, outcome and hit | C-3519, C-3521 | `diagram_cache_context_free` |
| S-3518 | A stub worker whose layout takes 10 s but whose parse reply is immediate | GET the record; then wait | the page answers within the render plus 250 ms with "diagram still rendering" and the text alternative, and no `render-timed-out`; a `record.changed` push sent meanwhile does not wait; when layout returns, `record.changed` carries that block with its SVG | C-3520, C-3543 | `pending_then_pushed` |
| S-3519 | A record of 33 diagrams | render and lint | 32 rendered; the 33rd shows source and its pill; one `diagram-size` warning | C-3520, C-3551 | `diagram_count_cap` |
| S-3520 | A page with a diagram whose second row has focus | an edit elsewhere in the record | `record.changed` omits the diagram block; focus stays on the row | C-3521 | Playwright `diagram-morph-focus` |
| S-3521 | A heading with id `x-a--foo` and a diagram `#a` with node `foo` | render | the row's id differs from the heading's (issued through `claim()`) | C-3521 | `diagram_ids_claimed` |
| S-3522 | `crates/hex/Cargo.toml` and the committed lockfile | `cargo deny check advisories bans licenses sources`; the pin test; CI with `--locked` | clean; the engine is `=0.3.1` with `default-features = false` | C-3522 | `cargo deny check`, `engine_pin` |
| S-3523 | The P1 spike note | plan review | every C-3523 row has a measured value and a verdict; on a fail the note names the ladder step taken; P2 has not started | C-3523 | review check (P1 gate) |
| S-3524 | A console with no fallback amendment | `GET /d/abc.html`; read the page CSP | 404; no `frame-src` in the CSP | C-3524 | `no_diagram_frame_route` |
| S-3525 | A flowchart before P6; the tree after P6; the plan template's wave graph | render; build | before P6 flowcharts use the subset or the engine per P1's verdict; after P6 either `parse.rs` and `drawing.rs` are gone or the own layout emits `Geometry`; DAG tests pass; the wave graph renders with two groups | C-3525 | `flowchart_path_per_gate`, `plan_template_wave_graph_renders` |
| S-3526 | The five GHSA payloads and the engine-hostile set | render and lint | each is refused, inert escaped text or a contained `diagram-render`; the allowlist scan passes | C-3526, C-3528 | `ghsa_and_hostile_corpus` |
| S-3527 | The hostile corpus and fuzz corpus | Mermaid 12.4.1 parse beside the console | every source for which Mermaid yields a link, style, class or config is refused by the console | C-3528 | `oracle_differential` |
| S-3528 | The committed fuzz corpus | replay in the merge gate; `cargo fuzz run diagram_source` nightly | no crash, no timeout, no RSS overrun | C-3528 | `fuzz_corpus_replay`, fuzz target `diagram_source` |
| S-3529 | `%% link Q #release-steps` on labelled node `Q`; `%% link A ../plans/x.md`; `%% link A javascript:x`; `%% link A //evil`; `%% link A ../../../../etc/passwd`; `%% link A %2e%2e/x`; `%% link A #missing`; `%% link Z #a` with no node `Z` | render and lint | a row link and a clickable label; an `/r/` link; six `diagram-link` errors and no link | C-3527 | `diagram_links` |
| S-3530 | A gallery diagram in light | switch to dark | no request; the same SVG node; stroke colours change; contrast pairs pass in both | C-3530, C-3531 | Playwright `diagram-theme` |
| S-3531 | A diagram with `:::human` and dotted edges; one with neither | render | legend "brass outline: human" and "dotted line: wait or return"; the label holds the chip "human"; the second has no legend | C-3531, C-3532 | `diagram_legend` |
| S-3532 | The gallery block | Tab through; Full width; Fit; Zoom in five times; Zoom out to the floor; Copy source; wheel over the stage | order per C-3544; Full width toggles `aria-pressed` and the figure spans the column; Fit scales to the region; zoom stops at 200% and 50% with the button `aria-disabled`; the clipboard holds the raw source; the wheel only scrolls | C-3541, C-3544 | Playwright `diagram-keyboard` |
| S-3533 | Script disabled | load the gallery block | caption, takeaway, both `details` and every row usable; toolbar and labels hidden | C-3540, C-3544 | Playwright `diagram-no-js` |
| S-3534 | Diagram fixtures | 360 px, 400% zoom, reduced motion, forced colours, both schemes; focus a row | the stage scrolls; text keeps its size; the focused shape's stroke changes, visible under forced colours; axe 0 violations and 0 incomplete | C-3530, C-3544, C-3573 | Playwright `diagram-reflow-axe` |
| S-3535 | "Diagram source" of the flowchart example; an error on diagram line 4 | render | `flowchart` and `subgraph` carry `t-keyword`, `-->` `t-punct`, labels `t-string`, `%%` `t-comment`; line 4 has `span.l.err`; the projection equals the literal | C-3542 | `mermaid_tokenizer` |
| S-3536 | Each release 1 example; a decision with edges `yes`, `no`; one with a labelled and an unlabelled edge; one with three unlabelled edges | derive the text alternative | IR order; "If yes, go to step …"; "Otherwise, go to step …"; "Or go to step …"; sequence "3. Browser to Gate: POST /answer"; state "From pending on claimed to active"; class "Decision implements Block"; ER "RECORD has zero or more THREAD" | C-3543 | `text_alternative_per_type` |
| S-3537 | The answer-path diagram `#pair`; the state, class, ER and sequence examples | the row button of each target; a comment on a sequence message | keys `x-pair/n-G`, a state id, a class name, an entity name, a participant id; `[*]` has no button; the button is named `Comment on node "Signed?" in diagram "Answer path"`; the message comment carries a C-3414 line range | C-3545 | Playwright `diagram-node-comment` |
| S-3538 | `crates/hex-ui/contracts/hex-diagram.md` | contract drift check | its body equals C-3546's text | C-3546 | `task web:check` contract drift |
| S-3539 | Fences with `render=false`, `render=maybe`, `desc="One sentence."`, a 201-character `desc`, `size=3` | lint | clean; `fence-attr-value`; clean; `fence-attr-value`; `fence-attr-unknown` | C-3550 | `mermaid_fence_attrs` |
| S-3540 | A rendered fence without any caption source; one without any takeaway source; a `render=false` fence holding `click A x` and no `acc` lines; one with `title` and `desc` only | lint and render | `diagram-no-alt` twice, exit 1; the first renders without `figcaption`, its `svg` `aria-hidden` and the region named "diagram, scrollable"; nothing at all for the `render=false` fence; nothing for the last | C-3540, C-3543, C-3550, C-3551 | `lint_diagram_no_alt` |
| S-3541 | Every tracked `.md` outside `.claude/` after the backfill (36 fences in 35 files changed) | `hex lint` over `git ls-files '*.md' ':!.claude/'`; line count per file against its base | no `diagram-*` error; every file has the same line count as before; no container changed | C-3552 | `backfill_line_neutral` (P2 CI step) |
| S-3542 | A page with diagrams, one without; the 10-diagram fixture plan | Rust and Playwright budget tests | `hex-diagram.css` ≤ 6 KB, summed apart; the plain page requests neither diagram asset; ≤ 8 requests outside the frame set on the diagram page, the module counted; HTML within C-3099 as amended (C-3099c); the loader share of `hex.js` ≤ 2,048 B, loader plus module ≤ 6,144 B, page scripts ≤ 35,840 B plain and ≤ 41,984 B diagram (Erratum 2026-12-07 at C-3571) | C-3555, C-3571 | `compressed_assets_fit_the_page_weight_budget`, Playwright `budget` |
| S-3543 | A page without a diagram | an edit adds one, then another | `hex.js` appends the stylesheet link once | C-3556 | Playwright `diagram-css-on-morph` |
| S-3544 | `hex/hex.toml`, `hex/DESIGN.md`, `hex/hex-diagram/` | `kb lint --strict-budgets`; `grim build hex/hex-diagram` | eleven skills; "ships eleven"; ≤ 5,000 words; `SKILL.md` within budget; build exit 0 | C-3560, C-3561 | `kb lint`, `grim build` |
| S-3545 | The skill's type table and `TABLE` | pin test | the release 1 "Key" set equals `TABLE`'s keys; "—" rows ignored | C-3562, C-3569 | `diagram_types_equal_the_skill_table` |
| S-3546 | Every reference example | `hex lint` and the Mermaid 12.4.1 oracle | no `diagram-*` error; each parses; each within C-3563's limits | C-3563, C-3564 | `skill_examples_lint_and_oracle` |
| S-3547 | The eight eval cases | plugin-eval (model run, not deterministic) | each passes its graders on its recorded runs | C-3565, C-3566, C-3568 | plugin-eval `diagram-*` |
| S-3548 | A `lint` grader with `hex` off `PATH`; with `hex` and a file holding a `diagram-gate` error | grade | "hex binary missing: grader would be vacuous", not ok; not ok naming the rule | C-3568 | `case_run` self-test `lint_grader` |
| S-3549 | `adr.md`, `plan.md` and `discussion.md` templates | `hex lint` in `task hex:verify` | the ADR fence and the wave graph carry `acc` lines; no error; `discussion.md` holds no `mermaid` fence | C-3567 | `hex lint` over templates |
| S-3550 | `size.toml` before P1 reports; at P2's base with a P1 delta of 4,000,000 B; a binary one byte over; the later last pipeline merged | `task rust:size` | no allowance before P1; `max_bytes` rises by 4,400,000 B; exit 1 naming both sizes; then `max_bytes` equals measured + 5% | C-3570 | `task rust:size` self-test |
| S-3551 | Ten release 1 fixtures on an idle reference runner | the render benchmark cold, then warm | the C-3572 numbers with the load average beside each | C-3572 | `diagram_render_bench` |
| S-3552 | Each gallery fixture | render on every CI image | byte-identical to its golden on x86_64 gnu; structurally equal within 1 px elsewhere | C-3573 | `diagram_goldens` |
| S-3553 | An empty flowchart; `A --> end`; a message to an undeclared participant where participants are declared; one where none are declared; 21 nodes | lint | three `diagram-semantic` errors naming their sub-case; nothing for implicit participants; a `diagram-size` warning | C-3551, C-3563 | `lint_diagram_semantic_and_soft` |
| S-3554 | The T11 plan | plan review | wave 5; P1 gates P2 to P8; file sets avoid C-3580's list while T10 and T7b run; P7 after T10's Bundle | C-3580 | review check |

## Validation

- [ ] Each S-id passes.
- [ ] The P1 spike note records a pass on every C-3523 row before P2
      starts, or the ladder step it took.
- [ ] `cargo deny check` and a build of `hex` on all 8 targets with the
      engine (C-3522, C-3523).
- [ ] axe clean on every diagram fixture in both schemes (C-3573).
- [ ] `hex/DESIGN.md` at or under 5,000 words after the edit.

## Open questions

- [NEEDS CLARIFICATION: are the engine's 4-point edge `points` waypoints
  or Bézier controls?] Recommended: emit whatever the engine's own
  `render_svg` emits from them, recorded in `PathKind` by P1 (C-3517).
- [NEEDS CLARIFICATION: does flowchart layout meet 250 ms p95 on an idle
  runner, given 93.6 ms for 8 nodes and 2.47 s for 21 nodes on loaded
  hosts?] Unproven: no idle-runner timing exists. Recommended: P1
  measures on an idle runner; if the largest blocks miss, take E, an own
  layered flowchart layout, and keep the engine for the other four
  families (C-3523, step 1).
- [NEEDS CLARIFICATION: is a process per job fast enough on Windows and
  macOS, where spawning costs more?] Recommended: measure in P1; above
  20 ms p95, keep up to 2 workers alive for up to 64 jobs each (C-3511).

## Links

- Research: [`hex-console-diagrams-2026-12.md`](../research/hex-console-diagrams-2026-12.md),
  [`hex-console-comment-anywhere-2026-12.md`](../research/hex-console-comment-anywhere-2026-12.md),
  [`hex-console-highlighter-crates-2026-12.md`](../research/hex-console-highlighter-crates-2026-12.md)
- Records: [`adr_0030_hex_console.md`](adr_0030_hex_console.md),
  [`adr_0034_console_component_set_ii.md`](adr_0034_console_component_set_ii.md),
  [`adr_0029_rust_spine_runtime_floor.md`](adr_0029_rust_spine_runtime_floor.md)
- Program: [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md)
- Prototype: [`index.html`](../design/hex-web-console/index.html)

## Decisions for the owner

Each was decided by the unattended loop run; the default stands until the
owner overturns it.

**Most consequential.**

1. (Superseded by § Amendment 2026-12-06, § Owner decisions, item 1.) Diagrams are laid out on the server, in a killable worker process, and
   only shown in the browser ("rendered within the browser" read that
   way); real Mermaid in a sandboxed frame is a contingent fallback
   (C-3511, C-3524).
2. Mermaid only, so no true UML activity, component, deployment,
   use-case or timing diagrams; having them means PlantUML, a JVM or
   about 1.3 MB of in-page engine plus a CSP exception.
3. The binary may grow by up to 4,499,024 B (upper bound); T11's
   allowance is the spike's in-tree delta + 10%, at most 5 MiB (C-3570).
4. Flowcharts may end on an own layout (E) if the engine misses the
   250 ms gate. Unproven: the only flowchart timings come from loaded
   hosts (93.6 ms for 8 nodes at load about 50; 2.47 s for 21 nodes at
   load 38) (C-3523, C-3525).
5. `diagram-no-alt` is an error, with a one-time line-neutral backfill
   of 36 fences in 35 files (`.claude/` excluded) through fence `title`
   and `desc`, which
   forges ignore: backfilled blocks lose their accessible names on
   GitHub and GitLab (C-3552).

**Forced by evidence (no choice):** every string handed to the engine's
layout is ASCII (non-ASCII text reads system fonts); `hex-diagram.css` is
a separate stylesheet (no CSS headroom after T10); an allowance is needed
at all (no admissible lighter engine is known); no container needs a
migration (0 in tracked files).

**Other choices.**

6. "DMR" means entity-relationship and data-model diagrams: `erDiagram`
   plus `classDiagram`.
7. `mermaid-rs-renderer` 0.3.1 first (spike: licences and bans ok,
   publish age ok, offline with ASCII input; advisories, sources and
   non-ASCII not run); `merman` second only if the gate fails.
8. The engine is a young 0.3.x crate (maintainer count not checked):
   pinned exactly; fixes go
   upstream, meanwhile into a `[patch]` fork; the trait bounds a swap.
9. Release 1 types: flowchart, activity pattern, sequence, state, class,
   ER, C4-style flowchart.
10. Release 2: gantt, timeline, native C4 by 2027-01-31, each by its own
    amendment.
11. A page waits at most 250 ms for cold diagrams; a push never waits; no
    blocking 3 s wait.
12. Worker limits: 2 at once, a 2 s deadline (10 s under `hex lint`), a
    queue of 32, a negative cache, a breaker after 3 failures in 10
    minutes, jobs only for open pages.
13. `hex lint` runs layout through the worker, so a lint pass means the
    diagram renders.
14. Ids reach the engine as ordinals; non-ASCII node ids are allowed;
    ids starting `__` are refused.
15. The cache holds context-free data only, 64 entries and 8 MiB.
16. The existing flowchart subset stays until the engine passes the time
    gate.
17. At most 32 rendered diagrams per record.
18. Preflight refuses interactive, styling and config tokens for forge
    parity; console safety rests on the emitter, not on preflight.
19. All front matter is refused in release 1.
20. The source highlighter is an own Mermaid tokenizer, not a grammar.
21. Fence attributes `render` and `desc` join the `mermaid` row;
    `render=false` gets no pill and no lint rule.
22. Eight lint rules (C-3551), slugs frozen when the spike passes;
    `diagram-size` carries both severities.
23. A block without `#id` keeps C-3410's `code-<k>`, not a source hash.
24. Node row ids `x-<id>--<node id>` through `claim()`; SVG shapes carry
    ordinals only.
25. The node comment button moves to "Diagram as text"; comment-anywhere
    line 185 is overridden here, not edited.
26. Node links use `%% link`, not Mermaid `click`.
27. Activity fork and join use `fork<n>` and `join<n>` ids; `@{ shape }`
    waits for the engine.
28. Mode hooks: "must" only on a trigger (`/hex-architect` across
    containers, `/hex-plan` across components); otherwise "should"; a
    one-file change gets no diagram.
29. `discussion.md` gets no diagram slot.
30. Without a `hex` binary the skill's lint loop falls back to its
    checklist and says so.
31. `hex-diagram` is the eleventh `hex` member; the DESIGN.md edit adds
    0 words.
32. Real Mermaid joins `crates/hex-ui` dev dependencies as a CI-only
    parse oracle and differential check, 0 B shipped.
33. These decisions live in `adr_0035`, which amends 0030 and 0034; the
    `diagram-*` rules stay in this record's table.
34. T11 runs in wave 5, after T5 at review and the T10 pipelines it
    extends; it is not on T8's critical path.
35. `unicode-width` and `unicode-segmentation` join the workspace for
    shadow-label widths (C-3516), under the same dependency gates as the
    engine (C-3522).

## Amendment 2026-12-06: diagrams drawn in the browser by Mermaid in a sandboxed frame

**In force from 2026-12-06.** C-3524 named its own trigger: "a later
dated amendment to this record stating that both candidates failed
C-3523". Both did: the spike note
[`hex-console-diagram-engine-spike-2026-12.md`](../research/hex-console-diagram-engine-spike-2026-12.md)
records `mermaid-rs-renderer` 0.3.1 failing fidelity (R7: at most 147 of
167 faithful, silent parser drops) and flowchart time (R12: CPU p95
596.3 ms against 250 ms), and `merman` 0.11.0 failing binary size (R1:
+12,797,688 B tuned) and licences (R3: three MPL-2.0 crates). **The
unattended goal loop decided this amendment; nobody could be asked. Every
choice it made is listed under § Owner decisions below, most consequential
first.** Status stays Accepted and ids stay as they are; lines above this
section do not move. Each amended contract carries a pointer to this
section in place.

The new evidence is the frame spike
[`hex-console-diagram-frame-spike-2026-12.md`](../research/hex-console-diagram-frame-spike-2026-12.md)
(2026-12-06): real Mermaid 12.4.1 in an `iframe sandbox="allow-scripts"`
under C-3524's frame CSP renders 167 of 167 corpus diagrams in Chromium,
Firefox and WebKit with 0 CSP violations and 0 requests outside `/d/`;
the 30 hostile fixtures stay inside the frame; a token-only theme reaches
every colour; the seven themed samples are in
[`diagram-samples/`](../design/hex-web-console/diagram-samples/README.md).

### The owner's words, read again

The owner asked for diagrams "with its custom design and rendered within
the browser". The original decision read that as "shown in the browser,
laid out on the server" and flagged the reading (§ Decisions for the
owner, item 1). This amendment takes the words literally: Mermaid draws
in the browser, inside a sandbox, in the console's tokens. The trade
against the server reading is stated in § Owner decisions, item 1.

### Options weighed

Same criteria and weights as § Considered Options, scored 1 to 5 from
the two spike notes. Where an option repeats one of § Considered
Options, its cells start from that row and move only where a spike
measured something new; the original record scored the frame 3.20.

| Option | Description | Owner's asks 0.25 | Security 0.20 | Fidelity 0.10 | Build 0.15 | Delivery 0.15 | Access and theme 0.15 | Weighted |
|---|---|---|---|---|---|---|---|---|
| A Frame | Mermaid 12.4.1 (`@mermaid-js/tiny`) in one sandboxed frame per diagram, plus the console's own source reader on the server for everything that is not a picture | 4 | 4 | 5 | 4 | 4 | 3 | 3.95 |
| B First engine, refusals | `mermaid-rs-renderer` kept, preflight refuses the constructs it gets wrong | 4 | 5 | 1 | 2 | 2 | 5 | 3.45 |
| C `merman` | MPL-2.0 admitted, +12.8 MB taken | 5 | 5 | 4 | 1 | 3 | 5 | 4.00 |
| D Own parser and layout | release 1 families written here | 5 | 5 | 2 | 5 | 1 | 5 | 4.10 |
| E No rendered diagrams | highlighted source, text alternative, lint | 1 | 5 | 1 | 5 | 5 | 4 | 3.45 |

Reasons per cell, original score in brackets where one exists:

- **A** (was 3, 3, 5, 4, 3, 2). Owner's asks 4: in the browser and every
  Mermaid type, but the look reaches colour and type, not geometry
  (C-3591). Security 4: the CSP exception and `postMessage` remain, now
  measured (30 hostile fixtures contained, 0 violations, scripts sent no
  cookie); a script supply chain is added. Fidelity 5: real Mermaid.
  Build 4: 0.83 MB gzip, MIT, no Rust dependency; a vendored file outside
  `cargo deny`. Delivery 4: renders the corpus today; still needs the
  reader, the frame plumbing and browser security tests. Access and theme
  3: the text alternative comes from the server, every colour is a token,
  but no hex-cut, no fork bars, contrast inside the frame not provable by
  axe.
- **B** (the original A, 5, 5, 3, 2, 4, 5). Owner's asks 4: breadth lost
  to refusals. Fidelity 1: silent drops (R7). Build 2: unchanged, up to
  +4,499,024 B. Delivery 2: refusals need a second parser and an own
  flowchart layout (R12). Security and access unchanged.
- **C** (the original D, 5, 5, 4, 1, 3, 5): unchanged, now measured.
  Fidelity 4: 162 of 167 laid out without error. Build 1: +12.8 MB and
  MPL-2.0. Delivery 3: the engine exists; the emitter, the worker and two
  owner decisions remain.
- **D** (the original C): unchanged, no new evidence.
- **E**. Owner's asks 1: no picture. Fidelity 1: nothing drawn. Access 4:
  text alternative and source, no visual.

**The matrix does not choose between A, C and D.** A single cell moved
by one point changes a total by 0.10 to 0.25; the gaps between A
(3.95), C (4.00) and D (4.10) are 0.05 to 0.15. For example A's security
at 3 gives 3.75, D's delivery at 2 gives 4.25, C's build at 2 gives 4.15.
They are a tie, and B and E trail by 0.50 or more.

**Chosen: A**, with a recorded exit back to a server engine (C-3595), on
three facts the weights do not hold:

1. A is measured now: 167 of 167 corpus diagrams render without error in
   three browser engines. D's 4,700 to 5,700 lines are an estimate, and
   four of its five layouts have no reference to check them against.
2. C waits on two decisions only the owner can take (MPL-2.0 and
   +12.8 MB; § Owner decisions, item 2).
3. A keeps D open: C-3595 names it as the exit, and the reader A needs
   (C-3588) is the parser half of D.

If the at-cap stall of C-3593 fails on an idle runner, the fallback is E
for the failing family, not D: E is the server slice A delivers first
(C-3590), so it costs nothing extra.

Why the others lose:

- **B.** Its faults are silent, and silence cannot be refused. A count
  check catches the dropped sequence messages (2 of 2 corpus files), but
  the lost flowchart chain needs a statement tokenizer (the spike's first
  cut gave 3 false positives over the flowchart files), and an ER
  relation in cardinality words becomes a junk entity; an id-charset
  check catches that one case, not the class. Detecting a silent
  misparse at all needs a second parser; preflight can refuse constructs
  known to break, never the next one. Flowchart time fails as well
  (596.3 ms p95; 2.5 to 4.6 s at the caps), so B would also need an own
  flowchart layout (the original option E).
- **C.** Laid out without error where measured (162 of 167, 5 explicit
  `unsupported`), but it needs a licence class this repository does not
  admit and a binary 2.7 times over the allowance. Both are owner
  decisions; this run records C for the owner and does not choose it.
- **D.** Costs no dependency and no CSP source, and is the end state of
  the exit (C-3595) if no Rust engine ever passes. It loses on time and on
  fidelity risk now.
- **E.** The owner called diagrams "crucial". E stays as what every reader
  sees without script or when a frame fails (C-3590), and it ships first.

**Delivery in two slices.** The server slice (preflight, reader, text
alternative, legend, comment keys, lint, highlighted source; option E)
lands first and stands alone. The frame slice (C-3582 to C-3587, C-3591)
lands on top. The owner can stop the second slice without losing the
first.

Cross-model design review skipped: no adversary configured (hex.md
Preferences).

### Contracts

New ids C-3581 to C-3599 and S-3555 to S-3574. C-3504's release 2 rule
stands.

**C-3581 Rendering path.** (Amended by C-3575, § Amendment 2026-12-06 (2).) A rendered diagram is drawn by real Mermaid,
in the browser, inside one sandboxed frame per diagram block. The frame
document is a static asset that holds no record text; the page posts the
block's source into it (C-3586). Mermaid's SVG never enters the page's
own DOM, so C-3084's allowlist and the page's Trusted Types policy are
not crossed. The server keeps preflight (C-3513), the caps and the
source reader (C-3588), the text alternative, the legend, comment
targets, links and lint; it never lays out and never draws a diagram.

**C-3582 The frame asset set.** (Amended by C-3509 and C-3578, § Amendment 2026-12-06 (2).) Three files embedded in the `hex`
binary: `frame.html`, `mermaid.js` and `boot.js`, served at
`/d/<h>/<file>`, where `<h>` is the first 8 bytes of SHA-256 over the
three files, as 16 hex digits (the `/assets/` scheme of
`hex_ui::asset_url`). `mermaid.js` is `@mermaid-js/tiny` at an exact
version, 12.4.1 now: a single classic script that inlines no `elkjs`
(the ESM build requests the EPL-2.0-or-GPL `elkjs` for four of the five
families, and its module chunks need `Access-Control-Allow-Origin` from
an opaque origin). A version enters only when it is at least 3 days
published, every package it inlines carries a licence from the list
`deny.toml` admits (a dual licence counts by its admissible option:
`dompurify` as Apache-2.0), the corpus and hostile runs of C-3594 pass in
all three engines, and the samples are re-rendered. The vendored file,
its version, its SHA-256 and the inlined package list with licences are
recorded beside it, and the dist attribution output lists them. The
inlined list comes from the resolved production dependency tree of the
pinned `mermaid` package, never from string fingerprints in the bundle;
a package with no licence field is read from its licence file or blocks
the pin; the pin test (S-3558) fails when the list or a licence
differs.
`frame.html` and `boot.js` are built from the repository: the token
block in `frame.html` is generated from `crates/hex-ui/css/tokens.css`,
never written by hand (C-3591).

**C-3583 Route class `frame`.** (Amended by C-3578, § Amendment 2026-12-06 (2).) `/d/<h>/frame.html`, `/d/<h>/mermaid.js`
and `/d/<h>/boot.js` form a route class of their own: no credential (no
record data; the frame's script requests arrive with no cookie,
`Sec-Fetch-Site: cross-site` and `Origin: null` or no `Origin` (null
measured for module scripts; `tiny` loads as a classic script in no-cors
mode)), the C-3082 `Host`
check only, any other `/d/` path 404, and any `/d/` request with a query
string 404. No route under `/d/` ever takes a source, a hash of a source
or a record path, and no `/d/` request is logged with its query; the
C-3524 store of source hashes is not built. The response sealing step
keeps a `Cross-Origin-Resource-Policy` its handler set (today it
overwrites it with `same-origin`). Headers on top of C-3083's floor:

- `frame.html`: `Content-Security-Policy: default-src 'none'; script-src
  http://127.0.0.1:<port>/d/<h>/ http://localhost:<port>/d/<h>/;
  style-src 'unsafe-inline'; img-src data:; font-src 'none';
  connect-src 'none'; base-uri 'none'; form-action 'none';
  frame-ancestors http://127.0.0.1:<port> http://localhost:<port>`
  (C-3524's frame CSP with `script-src` narrowed to the asset set). Each
  host C-3082 accepts through `--allowed-host` adds one entry of the same
  form to `script-src` and `frame-ancestors` here, and to `frame-src` in
  C-3584. The policy also carries `sandbox allow-scripts`, so the
  document is opaque-origin even when opened at top level or framed
  without the attribute; and `X-DNS-Prefetch-Control: off`. The two
  `script` elements carry `integrity` with the SHA-384 of their file,
  written at build.
- `mermaid.js` and `boot.js`: `Cross-Origin-Resource-Policy:
  cross-origin` instead of `same-origin`; no `Access-Control-Allow-*`.
- All three: `Cache-Control: public, max-age=31536000, immutable`.

**C-3584 Page side of the frame.** (Amended by C-3575, § Amendment 2026-12-06 (2).) C-3083's page policy gains exactly
`frame-src http://127.0.0.1:<port>/d/<h>/frame.html
http://localhost:<port>/d/<h>/frame.html`: the exact file, so a
navigation of the frame to any other URL is refused by the page's own
policy (the frame cannot navigate itself away to carry data out).
`script-src`, `style-src`, `connect-src`, `frame-ancestors` and Trusted
Types are unchanged. The frame element is exactly `iframe
sandbox="allow-scripts" src="/d/<h>/frame.html" referrerpolicy="no-referrer"
tabindex="-1" aria-hidden="true" title="<caption>, diagram"`, created by
`hex.js` (C-3587), never by the server and never with `srcdoc` or a
second sandbox token. `hex.js` sets `sandbox` before `src` and before
the element enters the document. `<h>` comes from the shell (a constant
the server writes into the page head, checked against `^[0-9a-f]{16}$`),
never from record markup. `boot.js` stops at once when `window.parent`
is `window`.

**C-3585 Boot, and two preflight additions.** (Boot half amended by C-3577, § Amendment 2026-12-06 (2).) C-3513 step 2 gains, on
the server: `%%{` anywhere in the source is refused, not only as a
statement's first token; front matter is refused after leading blank
lines too; `$$` and, outside `%% link` lines (C-3527 checks those),
`javascript:` in any case are refused. C-3513's closing paragraph and
its departure note no longer hold: labels are not escaped by an own
emitter, and raw HTML in a label reaches Mermaid and its DOMPurify. The
frame and its CSP are the containment; preflight is parity and a first
filter.

`boot.js` initialises Mermaid once with
`startOnLoad: false`, `securityLevel: 'strict'`, `theme: 'base'`,
`themeVariables` holding only `fontFamily` (the `--font-mono` stack) and
`fontSize: '13px'`, `themeCSS` from C-3591, `maxTextSize: 16384`,
`maxEdges: 200`, `suppressErrorRendering: true`, and a `secure` list that
holds Mermaid's defaults, every key the boot sets, and `dompurifyConfig`,
`htmlLabels`, `fontFamily`, `look`, `layout` and every per-family block.
For each source it then, in order: checks the type with Mermaid's own
detector where the pinned version exports one, refusing (kind
`unsupported`) a type outside the set the five C-3502 keys yield at the
pinned version (a test fixes that set); calls `mermaid.parse`; refuses
(`error`, kind `refused`) when the result carries a non-empty `config`
object (a directive or front matter that slipped past preflight); checks
the type again on the parse result; renders; inserts the SVG into its own document; posts
`size`, then `model` (C-3586). `html, body` have `margin: 0` and
`overflow: hidden` (the spike saw a 1 to 2 px overflow in 7 to 9 of 80
sizes). The spike ran Mermaid's defaults with the theme, not these caps
and `secure` settings; S-3555 is their first run.

**C-3586 Messages.** (Replaced by C-3576, § Amendment 2026-12-06 (2).) The only channel between page and frame is
`postMessage`; this is the whole schema, version `v: 1`.

| Direction | Message | Rules |
|---|---|---|
| frame to page | `{v, type: "ready"}` | once per frame document |
| page to frame | `{v, type: "render", src, theme}` | once, only after that frame's `ready`; `src` is the text preflight accepted (line ends normalised, lifted lines blanked), which the server writes into the block as a hidden `pre` the page reads through `textContent`, at most 16,384 bytes; `theme` is `"light"`, `"dark"` or `"auto"`; the frame handles one `render` and checks the length and the enum |
| page to frame | `{v, type: "theme", value}` | on every theme change; the frame sets or removes `data-theme`, never renders again |
| frame to page | `{v, type: "size", w, h}` | once, only after `render` was sent; `w`, `h` finite numbers, clamped to 1 to 20,000 |
| frame to page | `{v, type: "error", kind, line, message}` | `kind` one of `parse`, `refused`, `unsupported`, `render`; `line` an integer 1 to 300 or `null`; `message` at most 120 characters |
| frame to page | `{v, type: "model", nodes, edges}` | integers 0 to 10,000; the counts of C-3588's count rule, from Mermaid's parsed model; omitted when that model is not reachable |

The page accepts a message only when `event.source` is that block's
frame window and `event.origin` is `"null"`, the data is a plain object
with exactly the listed keys and types, it fits the order `ready`, then
`size` or `error`, then `model`, and at most 8 messages have come from
that frame; others are dropped without effect. Strings reach the page
only through `textContent`. The frame accepts a message only when
`event.source` is `window.parent` and `event.origin` equals
`new URL(location.href).origin` (`window.origin` is `"null"` in the
sandbox, `location.origin` is not; Erratum 2026-12-07: Inside the frame `location.origin` is the URL origin in every engine, and `window.origin` is `"null"`. C-3586 and C-3594 said the reverse. The frame accepts a message when `event.origin` equals `new URL(location.href).origin`. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 T11R16 entry; `diagram-frame-messages.spec.ts`.].; a test pins the difference). The page posts with target `"*"` (an opaque origin cannot be
named); the exact `frame-src` keeps any other document from being the
recipient. No message carries a node id, a click, a link or HTML.

**C-3587 Frame lifecycle.** (Replaced by C-3574 and C-3575, § Amendment 2026-12-06 (2).) The server never emits an `iframe`. After
the page's first paint, `hex.js` creates the frame of a rendered block
when its stage comes within one viewport height of the visible area (an
intersection observer; the spike saw `loading="lazy"` ignored by
Chromium), one frame at a time: the next is created when the previous
one has posted `size` or `error` or its watchdog fired. At most 32
rendered blocks per record (C-3520's cap, kept) and at most 6 live
frames per page: a frame more than two viewport heights from the visible
area is removed and its stage keeps its last size as a placeholder; it is
created again when the stage comes back near. A block whose cost
estimate (C-3514) is over half the cap gets a "Draw diagram" button in
its stage instead of a frame. `hex-morph` skips the frame element (it is
script-made state, like C-3439's client-built views). Watchdog: no `size` or `error` within
10 s of creation removes the frame and shows "diagram too slow to draw".
A second `load` of a frame, or a second `ready`, removes it and shows
"diagram failed to draw". A `record.changed` morph that keeps a block
byte-identical keeps its frame (C-3521); a changed source replaces it.
The theme switch of `hex-shell` posts `theme` to every live frame. Fit
and zoom (C-3541) set only the frame's CSS width and height from `size`:
height = width × h ÷ w, rounded up, each clamped to 20,000 px after
zoom; the frame never re-renders for them (measured in all three
engines).

**C-3588 The source reader.** (Amended by C-3574, § Amendment 2026-12-06 (2).) `console::diagram::reader`, own Rust code,
reads a preflighted source of each C-3502 key into an `Outline`: nodes
(real id, label lines, kind, accent), edges (from, to, label, line style,
heads), groups (id, title, members, depth), participants and messages
with their frames, in source order with ordinals. It is lenient: a
statement it does not recognise is recorded as unread with its line and
is never guessed at; it never refuses a source Mermaid accepts. It never
lays out. Count rule: per family, `nodes` and `edges` are defined as the
sizes of the Mermaid accessors the spike note lists (flowchart vertices
and edges, sequence actors and messages, state states and relations,
class classes and relations, ER entities and relationships), and the
reader counts the same things. CI differential test: for every accepted
corpus fixture, its node ids, labels and edge endpoints equal those
Mermaid's parsed model gives at the pinned version (the oracle package of
C-3528), and its counts equal Mermaid's; a new mismatch fails the build
until the reader is fixed or the fixture is recorded as a known
difference with its reason. The caps of C-3514 apply to the `Outline`;
each unread statement counts as one node and one edge against them, so
a statement the reader skips cannot carry Mermaid past a cap.

**C-3589 Who uses which model.**

| Consumer | Source of truth | Where it runs |
|---|---|---|
| Refusals, caps on bytes, lines, tokens, nesting (C-3513) | raw source, own tokenizer | server, first, before anything else |
| C-3514 checks: a source holding `__` anywhere, entity forms too (Erratum 2026-12-07 at C-3514), classes other than `human` and `agent`, node, edge and group caps, the cost estimate | `Outline` | server |
| Drawing | Mermaid | frame |
| `diagram-gate` | preflight and `Outline` | server: `hex lint`, `hex_record_check`, render |
| `diagram-parse` | reader-unread lines | `hex lint` and `hex_record_check`, as a warning only. A Mermaid syntax error fails the repository's CI oracle test (S-3567; not a lint finding) and shows as a pill at view time |
| `diagram-semantic`, `diagram-size`, `diagram-link`, `diagram-unsupported-type`, `diagram-no-alt` | raw source and `Outline` | server |
| `diagram-render` | the frame | view time only, as a pill; no lint stage can see a drawing, so it leaves the lint table |
| "Diagram as text" (C-3543) | `Outline`, in source order | server; present without script |
| Legend (C-3532) | `Outline` | server |
| Node comment targets (C-3545), keys `<block key>/n-<id>` | `Outline` real ids | server, on the text-alternative rows (C-3434: the browser never computes a key) |
| Node links (C-3527) | `%% link` lines, ids checked against the `Outline` | server, on the rows |
| Agreement check | `model` message against the block's `data-nodes` and `data-edges` | page: on a mismatch the block shows "Diagram as text may differ from the drawing" (info pill); nothing is sent to the server |

A finding the frame sees at view time is never reported back to the
server: that would need a new wire message, and a view is not a lint
run.

**C-3590 What a reader sees without a drawing.** (Erratum 2026-12-07: The pill reads "diagram error, diagram line <k>: <message>". The source view's block-relative line anchors resolve <k>. The block carries no file line, so C-3521, S-3520 and C-3575 item 10 stand. File-line reporting stays in lint and diagnostics (`lint_at`). `data-line` from `644e8150` is reverted. C-3505's server-side rows keep their file-line form. [Meta ruling 2026-12-06, 12; plan amendment (4).]. Erratum 2026-12-07: On a model mismatch the drawing stays on the stage and the info pill is added; the stage is not removed. The other rows still remove the stage and open the source view. S-3569's test asserts the stage stays (`diagram-frame-agreement.spec.ts`). Checked against `crates/hex-ui/web/elements/hex-diagram.ts`: only `#fail` removes the stage; the mismatch path calls `#say` alone. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 `/hex-review` call 1 round 1 and "Routing of review call 1's deferred items".].) Without script there
is no frame: the block shows its caption, takeaway, legend, "Diagram
source" and "Diagram as text", all readable (C-3094). The server-side
cases of C-3505 (unsupported type, refusal, cap, more than 32 diagrams)
stand and get no frame. The view-time cases replace C-3505's worker rows:

| Case | Pill text |
|---|---|
| frame `error`, kind `parse` | "diagram error, diagram line <k>: <message>" (no file line in the block) |
| kind `refused` | "diagram refused: Mermaid found configuration in the source" |
| kind `unsupported` | "diagram not rendered: this Mermaid type is not supported" |
| kind `render` | "diagram failed to draw" |
| watchdog, second load or `ready` | "diagram too slow to draw" or "diagram failed to draw" |
| `model` counts differ from the `Outline` | "Diagram as text may differ from the drawing" |

On any of these but the last the stage is removed and the source view opens; on a mismatch the drawing stays on the stage and the pill is added; the
text alternative stays. The pill's fixed prefix comes from the page; only
`<message>` comes from the frame.

**C-3591 Look.** (Amended by C-3506, § Amendment 2026-12-06 (2).) The frame document carries a `style` element holding
the `:root` custom properties and the `data-theme` rules of
`crates/hex-ui/css/tokens.css`, generated at build (a drift test compares
them), and the theme rules of `crates/hex-ui/css/diagram-frame.css`,
which name only `var(--token)` values, system colours under
`@media (forced-colors: active)`, `none`, `transparent` and
`currentColor`; the literal-colour gate of `crates/hex-ui` runs over
it. Mermaid's colour `themeVariables` are not used (most reject `var()`).
Reach, measured on the seven samples in both schemes: node fill
`--panel`; node and edge strokes `--edge`; labels `--ink` in mono 13 px;
edge-label chips `--panel` and `--ink-2`; groups, subgraphs, swimlanes and
sequence frames `--sunk` with a dashed `--line-2` frame and an `--ink-2`
title; activations `--panel-2`; class and ER key text `--ink-3`;
`:::human` and `:::agent` with a `--brass` or `--cyan` outline, the
matching wash and a text chip "human" or "agent". Light and dark switch
by the `theme` message only. Under forced colours the media query applies
inside the frame; its one unmapped node stroke is a test item. Not
reachable, and accepted for release 1: the 14 px hex-cut on process
nodes (C-3530), fork and join bars (C-3503: they draw as small boxes
labelled by their id), Mermaid's spacing, radii and arrowhead sizes, and
pixel identity across engines. C-3530's table stays the target where
these limits do not apply.

**C-3592 Stage markup.** (Amended by C-3574 and C-3575, § Amendment 2026-12-06 (2).) C-3540 item 4 reads: `div.stage[role=region][tabindex=0]`
named "<caption>, diagram, scrollable", holding
`div.pic[role=img][aria-labelledby=x-<id>-cap][aria-describedby=x-<id>-desc][data-nodes][data-edges]`,
into which `hex.js` puts the frame. The rest of C-3540 stands; `ul.labels`
is gone. The frame is `aria-hidden` and not focusable; the text
alternative carries the content. axe runs on every diagram fixture with
the frame present (C-3573): 0 violations, and 0 incomplete outside the
frame; inside the frame axe cannot decide `color-contrast` for labels
over shapes (4 nodes incomplete in the spike), so that one rule is
excluded for frame content and contrast is proven by the token pairs of
C-3531's contrast gate instead.

**C-3593 Budgets and time.** (Amended by C-3578 and C-3579, § Amendment 2026-12-06 (2).)

- **Binary.** The frame set is embedded through `rust-embed` with the
  workspace's `compression` feature. C-3416's T11 allowance becomes the
  measured in-tree delta on x86_64 gnu plus 10%, at most 1,048,576 B
  (`mermaid.js` is 833,689 B at gzip -9; no Rust build ran in this
  amendment, so the in-tree number is the plan's first measurement).
- **C-3099b Diagram frame assets** (held in `adr_0030`, its amendment of
  this date): the frame set is not part of C-3099's first-load limits.
  A page loads it only when it holds a rendered diagram, and only after
  its first paint; it is at most 900 KB compressed as served (`mermaid.js`
  measured 802,513 B at zstd -3, 659,717 B at zstd -19); its requests are
  counted apart from the 8-request limit, at most 3 for the first frame
  of a page. Pages without a diagram load none of it.
- **Time**, on an idle reference runner, cold cache, in Chromium,
  Firefox and WebKit: the first diagram drawn within 1.5 s of its frame's
  creation; ten diagrams in view all drawn within 3 s of first paint.
  Measured on the shared host at load 9 to 10 with `tiny`: one diagram 433
  to 984 ms from navigation, ten diagrams 1,331 to 2,539 ms. A render
  benchmark in the pinned image measures these and reports load beside
  each number.
- **Main thread.** In the default configuration of Firefox and WebKit,
  and of the Playwright Chromium, a frame runs on the page's thread. With
  the ESM build, the largest corpus flowchart blocked the page for 0.3 to
  0.6 s, a 201-edge flood on 4 nodes for 1.3 to 1.5 s, and a
  2,000-statement chain (over the caps, refused by C-3513) for 2.2 to
  4.4 s. A diagram at the caps (100 nodes, 200 edges, cost 20,000) was
  not measured, nor any stall with `tiny`. Gate: the render benchmark
  (S-3572) measures the longest page stall for an at-cap fixture of each
  family, at most 1 s on the idle runner; a family over it ships as
  source and text only (option E) until its caps are lowered. Frames are
  created one at a time, and the watchdog bounds a stall.

**C-3594 Security tests.** (Amended by C-3576 and C-3579, § Amendment 2026-12-06 (2); Erratum 2026-12-07: The hostile fixture count is 99, not 30. A drawn SVG that keeps a non-fragment `<a href>` or a `<form action>` breaks C-3594; T11's sanitize step (`cleanDrawing` in `crates/hex-ui/web/frame/boot.ts`) removes them, and the outcomes stay strict. [Meta ruling 2026-12-06, 14; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 T11R16 entry.].) In the merge gate, in the pinned Playwright
image, in Chromium, Firefox and WebKit:

- every corpus fixture renders in the frame; 0 CSP violations; 0 requests
  outside `/d/<h>/`;
- every hostile fixture: no dialog, no request outside `/d/<h>/`, no
  crash, and a DOM scan of the frame finds no `script`, no `on*`
  attribute, no `javascript:` or non-fragment link, no `iframe`, `object`
  or `embed`; fixtures over a cap never get a frame;
- the five GHSA fixtures (GHSA-8gwm-58g9-j8pw, GHSA-7rqq-prvp-x9jh,
  GHSA-ghcm-xqfw-q4vr, GHSA-6x64-9x62-f2gx, GHSA-x3vm-38hw-55wf) and
  fixtures for `<a href>`, `<a target=_blank>`, `<form>`,
  `<svg><use>` and `<style>@import` in labels, on three paths: through
  the page, raw to the real `boot.js`, and raw to a test boot without
  the `config` refusal. The test holds one expected outcome per fixture
  and path, written at its first run and reviewed: through the page,
  preflight refusal or a frame `error`; raw, `refused`, `parse`,
  `unsupported`, or a render whose DOM scan is clean and which makes no
  request. The frame spike, on a boot without the refusal, saw 8gwm as a
  parse error and 7rqq's image blocked by `img-src data:`. None of the
  five affects 12.x; the tests pin the containment, not the fix. A
  directive placed mid-line, inside a label, and front matter after a
  blank line are each refused by preflight, and, sent raw, `refused` by
  the boot; the test first asserts that `mermaid.parse` returns `config`
  for the two directives and throws for the front matter (item 18);
- inside the frame `new URL(location.href).origin` is the console
  origin, `window.origin` is `"null"` (`location.origin` is the URL origin; item 19) and reading `parent.document`
  throws; `frame.html` opened at top level runs no Mermaid;
- 32 diagram blocks in one record: at most 6 live frames, and the
  renderer memory of the page stays within a ceiling the benchmark of
  S-3572 sets;
- forged messages: from another window, with origin other than `"null"`,
  with an extra key, a wrong type, a non-finite size, a 121-character
  message, a ninth message, or a `render` arriving at the frame from a
  window other than its parent: each dropped or clamped, with no effect;
- the frame navigating itself to another `/d/` path, to `/r/…` and off
  the host: refused by the page's `frame-src`;
- `/d/<h>/` serves no record text; `/d/<other>/frame.html` and any path
  holding a source hash are 404; the scripts carry `Cross-Origin-Resource-Policy:
  cross-origin`, `frame.html` carries the exact C-3583 CSP, the page the
  exact C-3584 `frame-src`.

An advisory affecting the pinned version of Mermaid or of any package
on its recorded inlined list (C-3582) blocks the next release until the
pin moves or the advisory is shown not to reach an option Mermaid uses.
The check is an OSV query over that list, run per pull request and on a
schedule; the plan adds it to CI.

**C-3595 Exit back to a server engine.** A later record may move
drawing back to the server, removing the frame route and `frame-src`,
when a Rust engine, measured in tree by C-3523's rows, passes all of: R1
(binary within the allowance of its day), R3 (licences `deny.toml`
admits, unchanged), R7 with the faithful rate measured against Mermaid's
own parsed model (C-3588's differential, not screenshots alone): at
least 99% of the accepted corpus and 0 silent drops in the repository
set, R12 (p95 at most 250 ms per family on an idle runner, all caps
within 2 s), and the hostile and fuzz corpus. Until then no engine
dependency enters `crates/hex/Cargo.toml`. The reader, the text
alternative, the comment keys and the lint rules do not change in such a
move.

**C-3596 Skill and evals.** C-3564's sentence "Accepted by Mermaid,
broken in the engine: …" is dropped; the pitfall list keeps Mermaid's
own. C-3565's lint loop: run `hex lint` (or `hex_record_check`), fix
every `diagram-*` error; where the Mermaid oracle of C-3528 is present
(this repository), run it too; otherwise say in the report that no
Mermaid parser checked the diagram and that the console shows a parse
error when the record is viewed. C-3568's `lint` grader runs `hex lint
--json` and the oracle over the matched files, and fails with "hex
binary or Mermaid oracle missing: grader would be vacuous" when either is
absent; P5's second fidelity check becomes: the oracle accepts at least
50 agent-written diagrams from the eval runs and the reader's counts
equal Mermaid's on each. The skill's type table, limits and mode hooks
are unchanged.

**C-3597 C-3004, new text** (Superseded by C-3508, § Amendment 2026-12-06 (2).) (supersedes C-3553; `adr_0030` amendment of
this date):

> **C-3004 Diagrams.** A ` ```mermaid ` fence or a `diagram` container
> holds Mermaid source. The console renders the types of `adr_0035`
> C-3502 (release 1: `flowchart` and `graph` in TD, TB, BT, LR and RL
> with `subgraph`, and the activity and C4-style patterns on them;
> `sequenceDiagram`; `stateDiagram-v2` and `stateDiagram`;
> `classDiagram`; `erDiagram`); a fence with `render=false` shows its
> highlighted source only. Preflight, the caps and the source reader run
> on the server; the drawing is made in the browser by Mermaid inside one
> `sandbox="allow-scripts"` frame per diagram, created by script after
> first paint, which receives the source by `postMessage` and returns only
> `ready`, then its size, an error or two counts (`adr_0035` C-3581 to C-3587). The
> caption, takeaway, legend, highlighted source and text alternative are
> server HTML and read without script. Caps are those of `adr_0035`
> C-3513 and C-3514, with at most 32 rendered diagrams per record. Any
> other type, a refusal, a cap, a parse error or a failed drawing shows
> the highlighted source with a pill naming the reason and, where one
> exists, the line; fence and container behave the same, and neither
> renders `hex-error`. `hex lint` and `hex_record_check` run preflight and
> the reader and report the `diagram-*` rules of `adr_0035` C-3551 as
> amended (C-3589).

**C-3598 C-3084, the SVG sentence** (Amended by C-3575, § Amendment 2026-12-06 (2).) (supersedes C-3554's text for
diagrams; the DAG part stands): C-3554's quoted sentence "The SVG
emitters for the DAG and for diagrams write only …" applies to the DAG
emitter alone, its lists unchanged. Diagram SVG exists only inside the frame and never passes through
the walker or `hex-morph`.

**C-3599 Component contract text.** (Replaced by C-3507, § Amendment 2026-12-06 (2).) C-3546's text is replaced by:

> # hex-diagram
>
> A figure around a Mermaid diagram drawn in a sandboxed frame, with an
> authored caption and takeaway and a server-made text alternative.
>
> **Markup.** `figure` holds, in order: `figcaption` with an id, then the
> takeaway `p` with an id; `ul.legend` when accents or mixed edge styles
> appear; the toolbar (Full width, Zoom out, Zoom in, Fit, Copy source;
> hidden until script runs); `div.stage[role=region][tabindex=0]`
> holding `div.pic[role=img]`, labelled by the caption and described by
> the takeaway, into which script puts the frame; `details` "Diagram
> source" with the highlighted source; `details` "Diagram as text" with
> one row per node, each with its full label, link and comment button.
>
> **The frame.** `iframe sandbox="allow-scripts"` from `/d/<h>/frame.html`,
> `aria-hidden`, not focusable, created after first paint near the
> viewport, one at a time, at most six live; a costly diagram waits for
> "Draw diagram". The page sends the source and the theme; the
> frame answers with its size, an error, or two counts. Nothing else
> crosses.
>
> **Behaviour.** The element sizes the frame from its reported size,
> toggles full width, fits to the region, zooms from 50% to 200% by 25%,
> forwards theme changes, removes a frame that fails or stays silent for
> 10 s, and shows a pill naming the reason. No gestures, no wheel
> handling, no focus trap.
>
> **Looks.** Inside the frame colour comes from the console tokens through
> `light-dark()`; under forced colours from system colours. Without
> script, or when the frame fails, the source and the text alternative
> carry the diagram.

### Withdrawn, replaced and kept

| Id | Fate |
|---|---|
| C-3501 | kept; Mermaid 12.4.1 is now also the renderer |
| C-3502 | kept; `TABLE` keys drive the reader and the frame's type allowlist |
| C-3503 | kept for the syntax (`fork<n>`, `join<n>`, `@{` refused); the 6 px bar is not drawn (C-3591) |
| C-3504 | kept; release 2 types become nearly free to draw (Mermaid draws gantt, timeline and C4 natively; each needs an allowlist entry, theme rules, a reader, a text-alternative derivation and a fixture) and stay release 2 |
| C-3505 | kept for the server cases; worker rows replaced by C-3590 |
| C-3510 | withdrawn (no engine module) |
| C-3511 | withdrawn (no worker process, no `hex __diagram-worker`) |
| C-3512 | withdrawn (no supervisor, queue, deadline, negative cache or breaker); the watchdog of C-3587 replaces the deadline |
| C-3513 | kept, first; step 2 gains C-3585's refusals; its closing paragraph and departure note are replaced by C-3585's containment sentence |
| C-3514 | replaced by C-3588 and C-3589: the same checks and caps, on the `Outline` |
| C-3515 | withdrawn (no engine input) |
| C-3516 | withdrawn (no shadow labels; Mermaid measures its labels); its 40-column soft limit stays in C-3551 and C-3563 |
| C-3517 | withdrawn (no `Geometry`) |
| C-3518 | withdrawn (no emitter) |
| C-3519 | withdrawn (no cache: the reader is cheap and the frame assets are immutable) |
| C-3520 | replaced by C-3587; its cap of 32 rendered diagrams per record stays |
| C-3521 | kept, except `x-<id>--<node id>` rows link to no SVG shape |
| C-3522 | replaced by C-3582 (the pin moves to the frame asset) |
| C-3523 | closed: FAIL, ladder step 3; its rows are the exit gate of C-3595 |
| C-3524 | in force as amended by C-3581 to C-3586: a static frame document instead of one per source hash, the source posted instead of served, the exact `frame-src`, the message schema extended by `ready`, `render`, `error` and `model` and reduced by `focus` and `node` |
| C-3525 | replaced: `layout::diagram()` and `layout/drawing.rs` are deleted in T11; `layout/parse.rs` may seed the flowchart reader; `dag.rs`, `grid.rs` and `svg.rs` stay for the plan DAG |
| C-3526 | kept in intent; the frame is the containment, and nothing from it reaches the page except C-3586's messages |
| C-3527 | kept, except the clause "its visual label forwards a pointer click to that row" |
| C-3528 | kept, retargeted: the hostile and GHSA corpus run in the browsers (C-3594); the differential test also checks the reader (C-3588); the fuzz target `diagram_source` drives preflight and the reader |
| C-3530 | kept as the target, within C-3591's limits |
| C-3531 | kept; "re-renders nothing and sends no request" holds through the `theme` message |
| C-3532 | kept, from the `Outline` |
| C-3540 | kept except item 4, which C-3592 replaces |
| C-3541 | kept; implemented by sizing the frame (C-3587) |
| C-3542, C-3543 | kept; C-3543 reads the `Outline`, and a block with unread lines adds "The console could not read lines <list>; the source shows them." |
| C-3544 | kept, except the focus mirror and the label click (withdrawn for release 1: both would need a node id to cross the frame boundary) |
| C-3545 | kept, keys from the `Outline` |
| C-3546 | replaced by C-3599 |
| C-3550, C-3552, C-3555, C-3556, C-3560 to C-3563, C-3566, C-3567, C-3569 | kept |
| C-3551 | changed per C-3589: `diagram-render` leaves the lint table; `diagram-parse` is an error from the oracle and a warning for reader-unread lines; the other six as listed; slugs freeze when the re-planned T11's contract-wave pipeline merges |
| C-3553, C-3554 | replaced by C-3597 and C-3598 |
| C-3564, C-3565, C-3568 | changed by C-3596 |
| C-3570 | replaced by C-3593's binary clause |
| C-3571 | kept, except the `hex.js` diagram share, now at most 2 KB compressed (frame lifecycle, schema checks, sizing; an estimate, checked by S-3542; split into a module by Erratum 2026-12-07 at C-3571) |
| C-3572 | replaced by C-3593's time clause |
| C-3573 | golden SVGs withdrawn (Mermaid's SVG is not ours to pin); the accessibility half kept as C-3592 states |
| C-3580 | re-planned from this amendment |

Scenarios S-3507 to S-3513, S-3515, S-3517, S-3518, S-3522 to S-3524
and S-3550 to S-3552 are withdrawn with their contracts; S-3505, S-3506
and S-3526 to S-3528 keep their preflight and corpus halves. These stand
with changes:

| Id | Change |
|---|---|
| S-3502 | `fork1` and `join1` are small boxes labelled by their id (C-3591), not bars; the rest stands |
| S-3514 | the label-fit half leaves it (Mermaid measures labels); the 90-column label complete in its row and the 41-column `diagram-size` warning stand |
| S-3525 | the flowchart half leaves it (C-3525's fate); the plan template wave graph half stands |
| S-3516 | the diagram fixtures leave it; the plan DAG half stands (C-3598) |
| S-3529 | "a row link and a clickable label" reads "a row link" |
| S-3534 | the focus-mirror clause leaves it; axe as C-3592 states (`color-contrast` excluded inside the frame) |
| S-3538 | its body equals C-3599's text |
| S-3542 | (split by Erratum 2026-12-07 at C-3571) the `hex.js` diagram share is at most 2 KB; frame requests count under C-3099b, not the 8-request limit |
| S-3548 | the grader message is C-3596's "hex binary or Mermaid oracle missing: grader would be vacuous" |
| S-3554 | the re-planned T11 follows this amendment: the server slice before the frame slice; no engine pipeline gates the rest |

The rest stand, with "svg" read as "the frame" where they name the
drawing.

### Scenarios

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3555 | The seven release 1 examples | open the record in Chromium, Firefox and WebKit | each block gets one frame that posts `size`; 0 CSP violations; requests only to `/d/<h>/` | C-3581, C-3584, C-3587 | Playwright `diagram-frame-render` |
| S-3556 | `GET /d/<h>/frame.html`, `/d/<h>/mermaid.js`, `/d/<h>/boot.js` without a cookie; `/d/<other>/frame.html`; `/d/<64 hex>.html`; a page | read headers | 200 with C-3583's headers; 404; 404; the page CSP holds C-3584's exact `frame-src` and is otherwise C-3083's | C-3583, C-3584 | Rust `frame_route_and_headers` |
| S-3557 | The built `frame.html` and `tokens.css` | drift test; literal-colour gate over `diagram-frame.css` | token block equal; no colour literal | C-3582, C-3591 | Rust `frame_tokens_drift`, `npm run gates` |
| S-3558 | The vendored `mermaid.js` | pin test | version, SHA-256 and inlined licences equal the record beside it; no `elkjs` | C-3582 | `frame_asset_pin` |
| S-3559 | A source whose `mermaid.parse` yields `config`; a directive mid-line, one inside a label, front matter after a blank line (parse error, not `config`; Erratum 2026-12-07: Front matter after a blank line is a parse error in Mermaid 12.4.1, not configuration. Preflight and the boot's own scan still refuse it; the test asserts `config` for the two directives and a throw for the front matter. [`plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-07 T11R16 entry; `diagram-frame-refusals.spec.ts`.].), each sent through the page and raw; a `pie` source sent raw to a frame | render | through the page a preflight refusal; raw `error` kind `refused`; kind `unsupported`; matching pills | C-3585, C-3590 | Playwright `diagram-frame-refusals` |
| S-3560 | Forged messages per C-3594 | post them to the page and to a frame | each dropped or clamped; no DOM change beyond the clamped size | C-3586 | Playwright `diagram-frame-messages` |
| S-3561 | A frame script that navigates the frame to `/d/<h>/x`, `/r/…` and `http://example.invalid/` | run in a test build of `boot.js` | each navigation refused by the page policy; no request leaves `/d/<h>/frame.html` | C-3584, C-3594 | Playwright `diagram-frame-navigation` |
| S-3562 | The 99 hostile fixtures (Erratum 2026-12-07 at C-3594), those under the caps sent through the page and all sent raw to a bare frame | render in three engines | C-3594's DOM scan clean; no dialog; no stray request; the GHSA outcomes as listed | C-3594 | Playwright `diagram-frame-hostile` |
| S-3563 | A record with 12 diagrams, the last 6 below the fold; a record with 32; a diagram with a cost estimate over half the cap | load; scroll to the end and back | no frame before first paint; frames created one at a time; below-fold frames only after scrolling near them; never more than 6 live frames; far frames removed and re-created; the costly one shows "Draw diagram" | C-3587 | Playwright `diagram-frame-lifecycle` |
| S-3564 | A test `boot.js` that never answers; one that loads twice | load | after 10 s "diagram too slow to draw"; on the second load "diagram failed to draw"; the source view opens; the text alternative stays | C-3587, C-3590 | Playwright `diagram-frame-watchdog` |
| S-3565 | A diagram in light | switch to dark, then forced colours | same SVG node inside the frame, colours change, no new render; forced colours map strokes and fills to system colours | C-3591 | Playwright `diagram-frame-theme` |
| S-3566 | A rendered block | Fit, Zoom in to 200%, Zoom out to 50%, Full width | the frame resizes from `size` only; no frame message besides the first `size`; no scrollbar inside the frame | C-3541, C-3587 | Playwright `diagram-frame-zoom` |
| S-3567 | Every accepted corpus fixture | reader and Mermaid oracle | ids, labels, endpoints and counts equal, except recorded differences | C-3588 | `reader_differential` (oracle package) |
| S-3568 | A source with a statement the reader does not know | lint; render | a `diagram-parse` warning naming the line; the text alternative says which lines it could not read; Mermaid still draws it | C-3588, C-3589 | `reader_unread_lines` |
| S-3569 | A test `boot.js` posting `model` counts unlike the block's | render | "Diagram as text may differ from the drawing"; the stage stays (Erratum 2026-12-07 at C-3590) | C-3589, C-3590 | Playwright `diagram-frame-agreement` |
| S-3570 | Script disabled | load a diagram record | no `iframe`; caption, takeaway, legend, both `details` and every row usable | C-3590, C-3592 | Playwright `diagram-no-js` |
| S-3571 | A page without a diagram; one with diagrams | budget tests | the first loads no `/d/` file; the second loads them only after first paint, within C-3099b; the binary within C-3593's allowance | C-3593 | `compressed_assets_fit_the_page_weight_budget`, Playwright `budget`, `task rust:size` |
| S-3572 | Ten release 1 fixtures, and one at-cap fixture per family, on an idle reference runner | render benchmark, cold and warm, three engines | C-3593's times and page stall, with load beside each | C-3593 | `diagram_frame_bench` |
| S-3573 | `crates/hex-ui/contracts/hex-diagram.md`; every diagram fixture with its frame drawn | contract drift check; axe | the body equals C-3599's text; stage markup as C-3592; 0 violations, 0 incomplete outside the frame | C-3592, C-3599 | `task web:check` contract drift, Playwright `diagram-frame-axe` |
| S-3574 | Every diagram fixture record | GET the record HTML; morph a `record.changed` | no diagram `svg` and no `iframe` in server HTML; the DAG `svg` passes C-3554's lists | C-3581, C-3597, C-3598 | Rust `record_html_has_no_diagram_svg` |

### Owner decisions

Decided by the unattended loop; each stands until the owner overturns
it. Question, evidence and decision, most consequential first.

1. **Where diagrams are drawn.** Question: the owner asked for diagrams
   "rendered within the browser"; the record had read that as server
   layout. Evidence: both Rust engines failed (spike note); Mermaid in a
   sandboxed frame renders 167 of 167 without error in three engines
   (frame note); the matrix ties A, C and D (§ Options weighed). Decision:
   real Mermaid in the browser, in a sandboxed frame. The trade against
   the server reading: the page CSP gains one exact `frame-src` source;
   about 3 MB of vendored JavaScript (0.83 MB gzip) loads on diagram
   pages after first paint; each frame costs memory (ESM build,
   proportional set size, one frame and ten frames: Chromium 249 and
   432 MB, Firefox 596 and 846 MB, WebKit 740 and 1,355 MB); the look
   reaches every colour but not Mermaid's geometry (no hex-cut nodes, no
   fork bars); a heavy diagram stalls the page (0.3 to 1.5 s measured
   with ESM, at the caps not measured; C-3593 gates it). In return the
   binary grows by about 0.83 MB gzip size (the in-tree delta is not
   measured) instead of up to 4.5 MB, and no worker process, supervisor,
   emitter or own layout is built. The server slice ships first; the
   owner can stop the frame slice alone.
2. **`merman` (option C) is left to the owner.** Question: admit MPL-2.0
   (`cssparser`, `cssparser-macros`, `dtoa-short`) and a 12.8 MB binary
   delta for a Rust engine that lays out 162 of 167 without error?
   Evidence: spike note, R1 and R3. Decision: not taken by this run;
   C-3595 is the way back if the owner admits both.
3. **Two other records change.** `adr_0030`: C-3004's text (C-3597), a
   new route class `frame` in C-3081, the page's `frame-src` in C-3083,
   C-3084 for the DAG only, and a new first-load exception C-3099b that
   keeps up to 900 KB of frame assets out of C-3099's limits. `adr_0034`:
   C-3416's T11 allowance (at most 1,048,576 B), C-3434's diagram keys
   from the server reader, C-3439's client-built view, and C-3471's seven
   rules. Each carries a pointer in place; each is this loop's decision.
4. **Mermaid's parse verdict is not in `hex lint`.** Question: where does
   a Mermaid syntax error surface? Evidence: no JavaScript runtime in
   `hex`; a finding sent back from a view needs a new wire message.
   Decision: in this repository's CI through the oracle, and in the
   console as a pill. An agent outside this repository without Node
   learns of a Mermaid syntax error only when the record is viewed. The
   skill tells the agent so and keeps to the forms its examples use
   (C-3596).
5. **Release 1 loses three things.** The focus mirror and the label
   click (C-3544), and fork and join bars (C-3503) are not drawn;
   `diagram-render` leaves the lint table. Restoring the first two needs
   a node id to cross the frame boundary, a schema extension for a later
   amendment.
6. **A vendored JavaScript asset outside `cargo deny`.** Question: how is
   a 3 MB MIT file with inlined packages held to the licence policy?
   Evidence: the frame note's inlined list was found by string
   fingerprints, which can miss a package (`khroma` is not in it).
   Decision: the policy is not changed. C-3582 takes the inlined list
   from the resolved dependency tree of the pinned `mermaid` package, not
   from fingerprints, gates it in a test, applies `deny.toml`'s admitted
   list to every entry, and takes `dompurify` under its Apache-2.0
   option. A package with no licence field (`khroma`) is confirmed from
   its licence file in the plan's first pipeline or blocks the pin.
7. **A second parser stays.** Question: where do the text alternative,
   comment keys, links and semantic lint get their model? Evidence:
   Mermaid's model is internal API and needs script; C-3434 forbids
   browser-computed keys; without script the text alternative must exist.
   Decision: the console's own lenient reader (C-3588), checked against
   Mermaid in CI (ids, labels, endpoints, counts) and by counts at view
   time; about 1,000 lines of Rust (an estimate), less than the worker,
   emitter and layout it replaces. The view-time check compares counts
   only: a wrong endpoint or label with the right counts passes it, and
   only the CI differential on the corpus catches that class.
8. **Contrast inside the frame is proven by token pairs, not axe**
   (C-3592), a departure from C-3573's "0 incomplete" for that one rule.
9. **Mermaid's internal model API is used at view time** for the count
   check, pinned by version and covered by a contract test; when a later
   version drops it, the frame omits `model` and the check is silent.
10. **Release 2 types stay in release 2** although drawing them is now
    nearly free: each still needs a reader and a text-alternative
    derivation (C-3504).
11. **Time targets come from a loaded shared host** (load 9 to 178); the
    targets of C-3593 are set above the measured values and are
    re-measured on an idle runner by the render benchmark. Ten diagrams
    within 3 s is tight: Firefox took 2,539 ms at load 9 to 10.
12. **One frame per diagram.** (Superseded by owner decision 1, § Amendment 2026-12-06 (2).) One frame per page cannot show blocks where
    they stand; ten frames cost 1.3 to 2.5 s with `tiny` (measured), so
    frames are created near the viewport, one at a time.

### Residual risks

- Script running inside a frame (a future Mermaid sanitiser bypass) could
  still send that one diagram's source off the machine through DNS
  prefetch or WebRTC, which CSP does not govern. It cannot read the page,
  its cookie (HttpOnly; never sent on the frame's own requests), other
  diagrams or any record route, and cannot navigate the frame (C-3584).
  C-3594's advisory rule bounds the window.
- A frame that misbehaves within the schema can show up to 120
  characters of its own text in its block's error pill, after a fixed
  prefix.
- Firefox before 141 ignored the path of a `frame-src` source on frame
  navigations (CVE-2025-8038); there a frame could navigate to another
  path of the console origin, where every HTML page refuses framing
  (`frame-ancestors 'none'`).
- Any web page can load `/d/<h>/mermaid.js` (CORP `cross-origin`) and
  so learn that a console of this build listens on a port; `/assets/`
  does not show this. Accepted: the file holds no record data, and the
  `Host` check stops DNS rebinding.
- A stuck render inside the caps freezes the page in browsers that keep
  the frame on the page's thread, and the watchdog on that thread cannot
  stop it. The at-cap gate and "Draw diagram" bound it. Serving the
  frame from the other loopback name would make it cross-site and may
  give it its own process in Chromium and Firefox; not taken, because it
  is unmeasured and doubles the host handling; the plan's frame pipeline
  measures it.
- Not measured: macOS, Windows, Safari proper, Edge, a real network,
  isolation settings in Firefox and WebKit, the page stall at the caps,
  and memory with 32 blocks over time.

## Amendment 2026-12-06 (2): what the diagram frame costs

**In force from 2026-12-06.** Status stays Accepted and ids stay as they
are; lines above this section do not move. Each contract this section
changes carries a pointer to it in place, and § Withdrawn and changed
lists every fate. **The unattended goal loop decided this amendment;
nobody could be asked. Its choices are listed under § Owner decisions of
this section, most consequential first.**

### Context

The first amendment put one sandboxed frame per diagram on the page and
gated the stall at the caps at 1 s. The probe note
[`hex-console-diagram-frame-probes-2026-12.md`](../research/hex-console-diagram-frame-probes-2026-12.md)
(§ C-001 verdict table, § Records catch-up requests 1 to 12) then found:
four families over 1 s at the caps in every engine (P-3), so their
drawing was switched off; removed frames keep their memory in Firefox
and WebKit (P-3); the binary allowance fails with `rust-embed`'s
compression (P-5); `integrity` blocks the frame's scripts; and the boot
wording does not match Mermaid 12.4.1 (P-1, P-2). The cost note
[`hex-console-diagram-frame-cost-2026-12.md`](../research/hex-console-diagram-frame-cost-2026-12.md)
(2026-12-06) measured what the frame costs by size, display path and
embedding. This section answers every catch-up request from it.

### Measurements

Pinned Playwright image (Chromium 159, Firefox 159, WebKit 27.2,
headless), shared host; every stall figure taken at loads 1.1 to 4.6.
Source: the cost note, section named per row.

| What | Chromium, Firefox, WebKit | Cost note |
|---|---|---|
| Frame load and Mermaid init, page stall | 41 to 69 ms in Chromium and Firefox; WebKit 142 to 150 ms cold, 33 to 56 ms warm; the compile does not block | § 1 |
| Layout stall, flowchart 20, 40, 80 nodes | 114 to 123, 218 to 226, 523 to 585 ms | § 2 |
| Layout stall at the caps | flowchart 1,443 to 1,489; sequence 209 to 229; state 1,836 to 1,999; class 2,366 to 2,775; ER 1,543 to 1,811 ms | § 2 |
| Fresh frame per diagram against a warm engine | 0 to 40% more stall | § 2 |
| Real diagrams (170: 47 agent-written, 123 Mermaid documentation) | 170 at most 211 ms, 169 at most 200 ms, 155 at most 100 ms | § 3 |
| Memory over the idle page, ten typical diagrams | a frame each +234, +187, +247 MB; one engine and images +92, +107, +161 MB; one engine and script-free display frames +103, +126, +153 MB | § 5 |
| Memory over the idle page, 32 diagrams | a frame each +385, +496, +596 MB; one engine and images +162, +267, +356 MB | § 5 |
| Engine churn, 10 to 30 drawings in one engine | +41, -24, +36 MB | § 5 |
| Releasing Mermaid inside a frame (`drop`, `dropdoc`, `nav`) | none more than 2% below `keep` and none more than 7% above it, in every engine | § 5 |
| Growth over the same run's idle page, 32 diagrams, per repeat | one engine and images 159 to 166, 239 to 272, 268 to 415 MB; a frame each 383 to 388, 373 to 599, 595 to 624 MB | § 5 |
| Corpus weight, largest per family | flowchart 70, sequence 15, state 35, class 24, ER 18 | § 3 |
| Diagrams per record (39 files with a fence) | 36 hold one, 2 hold two, 1 holds 11 | § 3 |
| Top-level configuration keys before `initialize` | 56; union with the probe's 57-key list is 58 (`deterministicIDSeed` added) | § 9 |
| Border contrast on `--bg`, `--panel`, `--panel-2`, `--sunk` | `--line-2` 2.39 to 2.87; `--edge` 3.20 to 4.72 | § 10 |
| Frames created in turn, three live, after 30 (`churn30`) | +335, +571, +564 MB | § 5 |
| Image path, 170 corpus diagrams | 0 decode failures, 0 CSP violations; decode stall median 13, 16, 15 ms, maximum 17, 46, 94 ms | § 4 |
| Serialised SVG size | corpus median 19,738 B, maximum 107,786 B; ladder maximum 1,487,219 B (ER, 80 entities) | § 4 |
| Media inside an image | `prefers-color-scheme` follows the OS in Chromium and Firefox, not in WebKit; `forced-colors` applies in Chromium; Firefox and WebKit not measured | § 4 |
| `mermaid.js` compressed | gzip -9 833,694 B; zopfli 800,244 B; zstd -19 659,720 B; zstd --ultra -22 659,616 B | § 6 |
| Binary delta, three files as zstd -19 bytes | 668,464 B (base 17,798,208 B, with files 18,466,672 B); `rust-embed` compression gave 1,034,192 B (P-5); as built 696,496 B, Erratum 2026-12-07 at C-3578 | § 6 |
| Accept-Encoding at `http://127.0.0.1` | `gzip, deflate, br, zstd`; `gzip, deflate, br, zstd`; `gzip, deflate` | § 6 |
| Transcode once | `zstd -d` under 10 ms; `gzip -6` 80 ms, giving 836,641 B | § 6 |
| Class-note paint | inline `fill` and `stroke` with `!important` from `noteBkgColor` and `noteBorderColor`; `var(--token)` values are written verbatim and render | § 7 |
| Inlined-package list | 116 candidates, 50 inlined; `elkjs` and `robust-predicates` not admitted and not inlined | § 8 |

### Options weighed

**Item 1, drawing cost.** Layout is one task on the page's thread, so no
scheduling shortens it; only size does.

- (a) A per-family automatic-draw budget in `Outline` weight, "Draw
  diagram" above it, the caps above that. Each budget is the weight at
  which the slowest engine reaches about 200 ms (the INP "good" bound) in
  § 2: flowchart 80, state 40, class 30, ER 64. Sequence needs none: at
  its caps (weight 170) it stalls 229 ms at most, so it has no limit
  within the caps. All 170 real diagrams fall within budget; the one
  above 200 ms is a 29-node flowchart (weight 70, 211 ms). Chosen.
- (b) One drawing at a time in idle periods. A scheduling rule, not a
  bound: it does not shorten the task. A 40-node flowchart is one task
  of 218 to 226 ms whatever the order (§ 2). Chosen as the order of (a).
- (c) Lower caps. A 1 s bound at the caps needs a flowchart of about 90
  nodes (weight about 250) and about 40 classes (§ 2). Rejected: no real
  diagram is above weight 70 (§ 3 table), so lowering the caps buys
  nothing for the corpus. The click tier keeps over-budget diagrams
  reachable at a stated cost: a clicked draw may stall up to 4 s, its
  gate. The caps of C-3513 and C-3514 stand.
- (d) A family that cannot meet any bound: none. Every family meets
  200 ms at its smallest real size, and sequence at its caps.

**Item 2, memory.**

- (a) Release the engine inside each frame. `drop`, `dropdoc` and `nav`
  are none more than 2% below `keep` and none more than 7% above it.
  Rejected: it frees nothing.
- (b) One hidden engine frame per page and a display surface per diagram
  that runs no script. Script-free display frames and images cost the
  same within 19 MB. Chosen with images: an image needs no CSP change and
  no second frame route. Most records hold one diagram (of 39 files with
  a fence, 36 hold one, 2 hold two, 1 holds 11; § 3). At one diagram the
  two designs cost about the same. The engine design wins from about four
  diagrams up (+92 against +234 MB at ten, Chromium) and on churn, where
  removed frames free nothing in Firefox and WebKit.
- (c) The live-frame cap as the only lever. Frames created in turn grow
  to +335, +571, +564 MB after 30 (`churn30`), because Firefox and WebKit
  keep removed frames' memory. Rejected.

**Item 3, embedding and allowance (P-5).**

- (a) `mermaid.js` and the two other files embedded as zstd -19 bytes,
  served as zstd, or as a gzip transcode made once per process for a
  client that offers only gzip. Delta 668,464 B; allowance ⌈668,464 ×
  1.1⌉ = 735,311 B, 313,265 B under C-3416's 1,048,576 B. Chosen.
- (b) gzip -9 (or zopfli) embedded and served to everyone. No
  transcoding, but about 174,000 B (zopfli 140,524 B) more binary;
  allowance about 926,700 B (estimated from the file sizes, not built).
  Rejected for size; it stays the fall-back if zstd decoding in the
  server is ever unwanted.
- (c) A larger allowance with `rust-embed`'s compression. Needs
  1,137,612 B against 1,048,576 B, so C-3416 would change. Rejected.

**Item 4, script integrity under an opaque origin.** `integrity` on the
two frame scripts blocks both in all three engines.

- (a) Keep it with CORS: `crossorigin` on both `script` elements and
  `Access-Control-Allow-Origin: *` on the two assets. It defends against
  a byte change between the server's response and the frame's script
  run that leaves `frame.html` unchanged. Here all three files come from
  one process over loopback, from bytes in one binary. Rejected: not
  measured, and it buys nothing against an attacker who can alter one
  response of the same process, since they can alter the other.
- (b) Drop it. Integrity rests on the build: S-3558's pin test over the
  SHA-256, the `<h>` path from the hash of the three files, and
  `immutable` caching keyed by that path. Chosen.

**Item 5, boot wording after P-1 and P-2.** No options: the probe
measured how Mermaid 12.4.1 behaves, and the record follows (C-3577).

**Item 6, class-note paint.**

- (a) A removal step after drawing that strips the inline paint.
  Rejected: not needed.
- (b) The three note theme variables set to `var(--token)` strings.
  Mermaid writes them verbatim and no colour arithmetic runs. Chosen,
  with a test that fails on any colour literal in a `style` attribute.

**Item 7, prototype departures**
(`.agents/design/hex-web-console/index.html` and `notes.md` at 449cdf6,
decisions 38 to 51).
Principle: where a departure touches the server slice's markup or text,
the record stands and the prototype is asked to change, because no probe
forces a server change there. Where it touches the frame slice, the
better behaviour wins. The outcomes are in C-3575, C-3506, C-3507 and
§ Requests to the prototype.

### Decisions

1. **Draw by budget, one at a time, in idle periods.** Automatic draws
   up to a per-family weight; "Draw diagram" above it; the caps
   unchanged. The four families the probe switched off draw again
   (C-3574).
2. **One engine frame per page; each diagram is an image.** The engine
   serialises the SVG; the page shows it as a `data:` SVG image (C-3575,
   C-3576).
3. **Theme by two serialised variants.** The page swaps the image URL;
   the `theme` message is gone (C-3575, C-3577, C-3506).
4. **zstd -19 bytes embedded, a gzip transcode for WebKit.** Allowance
   766,146 B as measured (Erratum 2026-12-07 at C-3578) under C-3416's unchanged rule (C-3578).
5. **`integrity` dropped** (C-3578).
6. **Boot wording follows the probe:** own scan and byte refusals, call
   order, a computed locked list (C-3577).
7. **Class notes by theme variables, no rewrite step** (C-3577, C-3506).
8. **Licence gate gains absence evidence** for candidates `deny.toml`
   does not admit (C-3509).
9. **Prototype departures:** Full view dialog adopted, stage keys
   through `bindKeys`, group borders `--edge`; server markup and wording
   stand (C-3575, C-3506, C-3507).
10. **New gates** for the automatic draw, the clicked draw and memory,
    set again on the idle runner (C-3579).

### Contracts

New ids C-3574 to C-3579, C-3506 to C-3509 and S-3575 to S-3591.

**C-3574 Draw budget and order.** Replaces C-3587's "Draw diagram" over
half the cost cap and C-3593's main-thread gate.

1. **Weight.** A block's weight is nodes + edges + member rows (class
   members and methods, ER attributes), counted from the `Outline` under
   C-3588's count rule. An unread statement counts as it does against
   the caps. `BlockFacts` gains `weight`; the differential test of
   C-3588 also compares row counts with Mermaid's model.
2. **Budget.** `TABLE` holds a draw budget per key, one of three values:
   `Auto(<weight>)`; `Click`, every diagram of that family waits for
   "Draw diagram"; `Source`, never drawn, source and text alternative
   only (option E). Today: `flowchart` `Auto(80)`, `sequence` `Auto` with
   no limit within the caps, `state` `Auto(40)`, `class` `Auto(30)`, `er`
   `Auto(64)`; no family is `Click` or `Source`. There is no live-frame
   cap. A family whose budget would fall below its smallest corpus
   fixture (the fixtures of `crates/hex/tests/fixtures/diagrams/`
   without `hostile/`) gets `Click`.
3. **Markup.** The server writes `data-draw="auto"` on `div.pic` when
   the weight is within the budget, else `data-draw="click"`. The caps
   of C-3513 and C-3514 still decide whether a block renders at all.
   For a `click` block, `hex.js` puts a "Draw diagram" button into the
   stage; the server writes no button.
4. **Order.** No draw starts before first paint. The queue holds every
   `auto` block that has come within one viewport height of the visible
   area, nearest first. One draw runs at a time (C-3576). A draw starts
   once 300 ms have passed since the last scroll, wheel, key or pointer
   event on the page; each event restarts the timer. The wait is
   measured by a timer. A started draw is not interrupted.
5. **Click.** "Draw diagram" draws at once: it skips the idle wait and
   goes ahead of the queue, after any draw in flight answers. The button
   reads "Drawing…", the stage carries `aria-busy="true"`, and the page
   waits one animation frame before posting so the label paints. An
   automatic draw also sets `aria-busy="true"` on its stage until the
   answer.

**C-3575 One engine frame and the image surface.** Replaces "one frame
per diagram" in C-3581, C-3584's element description where it differs,
C-3587's lifecycle, and C-3592's "into which `hex.js` puts the frame".

1. **The engine.** One frame per page: `iframe sandbox="allow-scripts"
   src="/d/<h>/frame.html" referrerpolicy="no-referrer" tabindex="-1"
   aria-hidden="true" inert title="diagram engine"`, created by `hex.js`
   as a child of `body`, hidden with `position: fixed` off-screen at
   1600 by 1200 CSS px. C-3584's rules on `sandbox` order, `<h>` from the
   shell and the top-level guard stand. `hex.js` creates it when the
   first `auto` draw is due or on the first "Draw diagram" click; a page
   with only `click` blocks has no engine until a click. It is kept for
   the page's life and never created for a page without a rendered
   block. The page holds at most one `iframe` at any time. `hex-morph`
   skips it. Sizes and the off-screen placement are set through CSSOM
   properties, which `style-src 'self'` does not block.
2. **Replacement.** The engine is removed, and created again for the
   next due draw, after its watchdog fires, after a second `load` or
   `ready`, and after any `error` of kind `refused` or `render`. After 4
   replacements in one page life, automatic draws stop and the waiting
   blocks show "Reload to draw more diagrams"; a click still draws, with
   a fresh engine. This rule does not contain a successful sanitiser
   escape: such a draw returns `drawn`, and the engine stays
   (§ Residual risks).
3. **Watchdog.** No `ready` within 10 s of creation, or no `drawn` or
   `error` within 10 s of a `render`, removes the engine. When it fires,
   the page yields once and ignores the firing if the answer arrived in
   that turn. The block in flight shows "diagram too slow to draw"; a
   second `load` or `ready` shows "diagram failed to draw". Other blocks
   stay queued.
4. **The image.** On `drawn`, the page checks both strings (C-3576),
   builds `"data:image/svg+xml;charset=utf-8," +
   encodeURIComponent(s)` for the current theme only, and puts one `img
   alt=""` with that URL into `div.pic`. It keeps the other variant's
   string and builds its URL on the first swap. The string is never
   parsed into the page's DOM. The browser parses it as an SVG image: a
   document of its own, opaque to the page, that runs no script, fetches
   nothing and follows no link. `img.src` is not a Trusted Types sink.
   C-3083's `img-src 'self' data:` admits it; C-3083 and C-3583 do not
   change. No `blob:` URL, and no `srcdoc`, `data:` or `blob:` frame. On
   the image's `error` event or a rejected `decode()`, the block shows
   "diagram failed to draw" and the source view opens.
5. **Theme.** `auto` follows `matchMedia('(prefers-color-scheme:
   dark)')` in the page. A theme change swaps an image's `src` to its
   other variant: no message, no render. Images within one viewport
   height swap at once; the rest swap as each comes within it.
6. **Size.** Fit and zoom (C-3541) set the image's CSS width and height
   from `drawn`'s `w` and `h`: height = width × h ÷ w, rounded up, each
   clamped to 20,000 px after zoom. Width × height after zoom is at most
   16,000,000 CSS px²; a larger request clamps the zoom. Nothing is drawn
   again for them.
7. **Full view.** "Full view" replaces "Full width". It opens a modal
   `dialog` through `showModal()`, labelled by the caption, showing the
   same image URL. Escape closes it and focus returns to the button. The
   native modal makes the page inert; that is not an own focus trap.
8. **Keys.** While the stage has focus, `+` and `=` zoom in, `-` zooms
   out and `0` fits. They are bound through `bindKeys`, gated by the
   `Prefs.shortcuts` switch, and listed in the `?` sheet.
9. **Pills and focus.** A pill of C-3590 is announced through the core
   `announce()` into `hex-status`, the one polite live region; no figure
   has a live region of its own. When a stage is removed while it or a
   descendant holds focus, focus moves to the "Diagram source" summary.
10. **Morph.** A `record.changed` morph that keeps a block byte-identical
    (the same C-3545 block key and the same source) keeps its image; a
    changed source queues a new draw. The strings of a removed or
    changed block are dropped.

**C-3576 Messages, version 2.** Replaces C-3586's table and its order
and count rules. The only channel is `postMessage`; this is the whole
schema, `v: 2`.

| Direction | Message | Rules |
|---|---|---|
| frame to page | `{v, type: "ready"}` | once per frame document |
| page to frame | `{v, type: "render", id, src}` | only after that frame's `ready`; one outstanding at a time: the next only after `drawn` or `error` for the last; `id` a positive integer, new for each `render` of a frame document; `src` as C-3586 (the preflighted text read through `textContent`, at most 16,384 bytes) |
| frame to page | `{v, type: "drawn", id, w, h, light, dark}` | `w`, `h` finite numbers, clamped to 1 to 20,000; `light` and `dark` strings, each at most 2 MiB and starting `<svg`; 2 MiB is 2,097,152 UTF-16 code units (`String.length`), 1.41 times the ladder maximum of 1,487,219 B, which decoded as an image in all three engines (cost note § 4) |
| frame to page | `{v, type: "error", id, kind, line, message}` | `kind`, `line` and `message` as C-3586 |
| frame to page | `{v, type: "model", id, nodes, edges}` | integers 0 to 10,000, as C-3586; omitted when Mermaid's model is not reachable |

The page accepts a message only when `event.source` is the engine's
window and `event.origin` is `"null"`, `v` is 2, and the data is a plain
object with exactly the listed keys and types. Per `id` it accepts at
most one of `drawn` or `error`, and only for the outstanding `id`; then
at most one `model`, only for the `id` answered last and before the
answer to the next `render`. A message for any other `id` is dropped
without effect. Strings reach the page only through `textContent`, or,
for `light` and `dark`, as an image URL (C-3575). The frame-side checks
of C-3586 stand: `event.source` is `window.parent`, `event.origin`
equals `new URL(location.href).origin`; the frame handles one `render`
at a time and drops any other. The page posts with target `"*"`, as
C-3586. No message carries a node id, a click or a link; the only markup
is `drawn`'s two strings, which never enter the page's DOM.

**C-3577 Boot, as amended.** C-3585's server half (preflight additions)
stands. Its boot half reads:

1. **Once per frame document.** `boot.js` computes the locked list,
   then calls `initialize` with C-3585's settings, plus five theme
   variables (C-3506; Erratum 2026-12-07: The boot sets five theme variables, not three: `actorBorder` and `textColor` beside `noteBkgColor`, `noteBorderColor` and `noteTextColor`. Mermaid paints sequence actor borders and state text from them, and the colour test reads every element. [Commit `3af091e`; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R12 merge check.].). `secure` is every top-level key of the
   configuration Mermaid reports before `initialize`
   (`mermaid.mermaidAPI.getConfig()`, 56 at 12.4.1), plus every key the
   boot sets, plus the named extras `dompurifyConfig`, `htmlLabels`,
   `fontFamily`, `look` and `layout`, which the report need not hold
   (`dompurifyConfig` and `htmlLabels` are not top-level keys of it),
   plus `secure`. At 12.4.1 that is 58 keys: the probe's 57 plus
   `deterministicIDSeed`, which the probe's list missed; a directive
   setting it was caught only by the scan and the `config` refusal
   (cost note § 9). A key a new Mermaid version adds is locked by that
   rule without an edit. The boot test fails unless the computed list
   holds the probe's 57 and every reported key. Configuration is
   read through `mermaid.mermaidAPI.getConfig()` and `getSiteConfig()`;
   `mermaid.getConfig` does not exist at 12.4.1. The boot then posts
   `ready`.
2. **Per `render`, in order:** its own scan refuses (`error`, kind
   `refused`) a source holding `%%{` anywhere or whose first non-blank
   line is `---`; it measures the source with `TextEncoder` and refuses
   over 16,384 bytes (kind `refused`), because `maxTextSize` substitutes a
   diagram instead of refusing and counts characters; `detectType`
   refuses a type outside C-3585's set (kind `unsupported`), after
   `initialize`, before which it throws; `parse` runs, and a non-empty
   `config` in its result is refused (kind `refused`) for any key
   outside the locked list; the type is checked again on the parse
   result; the diagram is drawn.
3. **Serialise.** The rules of `diagram-frame.css` are passed to
   Mermaid as `themeCSS`, so Mermaid writes them into the SVG's own
   `style`. The boot inserts the SVG into its own document, sets `width`
   and `height` from the `viewBox`, and serialises it twice with
   `XMLSerializer`. Each copy starts with a `style` element that holds
   only the custom properties: every token `diagram-frame.css` names,
   set to its resolved light, or dark, value on the root `svg`, so
   `var(--token)` resolves inside the image. It clears its container and
   posts `drawn`, then `model`. A copy over 2 MiB (2,097,152 UTF-16 code
   units) is posted as `error` kind `render` instead.

C-3585's `html, body` rule and the rest of its settings stand.

**C-3578 Embedding and serving.** Replaces C-3593's binary clause and
withdraws C-3583's `integrity` sentence (and T11R13's
`frame_documents_sri` test).

1. **Embedding.** `frame.html`, `mermaid.js` and `boot.js` are embedded
   as zstd -19 bytes, not through `rust-embed`'s compression. T11R12's
   build writes `dist/<file>.zst` (zstd -19) beside each plain file; both
   are committed; T11R13 embeds `dist/*.zst`. A Rust test decodes each
   and compares it with the plain file. `<h>` stays the hash of C-3582,
   over the plain files. `zstd` (0.14.5) and `flate2` are already linked
   by the console; nothing enters `Cargo.lock`.
2. **Serving.** "Offers" means listed in `Accept-Encoding` with q
   greater than 0; `*` covers an unlisted coding. A request that offers
   `zstd` gets the stored bytes with `Content-Encoding: zstd`. One that
   offers `gzip` and not `zstd` gets a gzip -6 transcode, made once per
   process on the first such request (about 90 ms: 80 ms gzip -6 plus
   under 10 ms zstd decode, cost note § 6) and cached beside the
   `/assets/` cache. One that offers neither gets the decoded bytes; no
   browser measured does. Every reply carries `Vary: Accept-Encoding`,
   as the `/assets/` negotiation in `console/http/reply.rs` does. No
   `/d/` route redirects. The other headers of C-3583 stand.
3. **Allowance.** C-3416's rule is unchanged: the measured in-tree delta
   on x86_64 gnu plus 10%, at most 1,048,576 B. Spike: 668,464 B
   delta; measured 696,496 B, allowance ⌈696,496 × 1.1⌉ = 766,146 B (Erratum 2026-12-07: Base `781e7cd` is 20,501,000 B; head `7002e34` is 21,197,496 B; the delta is 696,496 B and the allowance ⌈696,496 × 1.1⌉ is 766,146 B. C-3416's 1,048,576 B cap holds. The embedded zstd files are 665,299 B. The spike's 735,311 B measured the three files only and left out about 31 KB of serving code (the `/d/` route, decode, gzip transcode cache, hash, CSP). The 735,311 B and 668,464 B figures stay as the spike's. T11R13's gate reads "delta at most 766,146 B". Later, `size.toml` `max_bytes` was reset to 24,045,336 B, which is 22,900,320 B measured plus 5 % at `3b166282` (T10's reset). Contracts already marked superseded (C-3570, C-3593's binary clause, the Cost row of § Non-Functional Requirements) keep their old figures. [Meta ruling 2026-12-06, 2; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 "Meta ruling on the T11R13.4 stop" and 2026-12-07 "Routing of review call 1's deferred items".].). The spike used
   placeholder `boot.js` (1,673 B as zstd) and `frame.html` (1,114 B); a
   real `boot.js` of about 20 KB adds about 6 KB (cost note § 6).
   T11R13's in-tree measurement sets `size.toml`; above 766,146 B it
   reports and stops.
4. **C-3099b holds.** Served, `mermaid.js` is 659,720 B as zstd and
   836,641 B as gzip, plus `boot.js` and `frame.html`: under 900 KB
   either way. Requests stay at most 3 per page.

**C-3579 Memory and time gates.** Replaces C-3593's main-thread clause,
the at-cap stall of its time clause, and C-3594's 32-block bullet. All
figures are re-set by the render benchmark (S-3572) on the idle runner,
in the pinned image, in Chromium, Firefox and WebKit, with load beside
each figure. The stall gates (items 1, 2 and 4) run in the bench
workflow (T11R17), not in the merge gate; a figure taken at a 1-minute
load above 2 is re-run once before it counts.

1. **Automatic draw.** At each family's budget weight, the page stall is
   at most 300 ms per engine (sequence: at its caps). Measured about
   200 ms on the shared host at loads 1.1 to 4.6. The budget fixtures
   include, per family where the syntax allows, one with nested groups
   (subgraphs, composite states) and one with every edge labelled, at the
   budget weight; the gate applies to them too. A family over it gets
   the largest ladder weight that meets it as its budget, in `TABLE`,
   logged; `Click` when that falls below its smallest corpus fixture.
2. **Clicked draw.** At the caps, the stall is at most 4 s. Measured
   maximum 2,775 ms warm (class, Chromium); the probe's cold at-cap
   figure is 3,130 ms (class, WebKit). A family over it becomes `Source`
   (option E) until a later amendment lowers its caps.
3. **Watchdog.** 10 s, as C-3575.
4. **First drawing and ten in view.** C-3593's 1.5 s and 3 s targets
   stand, from the engine's creation and from first paint; a block
   waiting for a click is not counted.
5. **Memory, 32 blocks.** The test samples the idle page first, in the
   same browser, with one worker. Container proportional set size grows
   over that idle page by at most 1.25 times the largest measured
   `engimg:32` growth: Chromium 208 MB, Firefox 340 MB, WebKit 519 MB.
   Every `keep:32` growth (383 to 388, 373 to 599 and 595 to 624 MB) lies
   above it, so this gate separates the designs in all three engines
   (cost note § 5). An absolute ceiling does not, because Firefox's idle
   page varies from 321 to 434 MB. As a second, deterministic assertion
   the page holds at most one `iframe` at every sample. The ceilings were
   measured with one serialisation per diagram; T11R17 re-sets them with
   both variants held, by the same rule.
6. **Memory, ten diagrams.** The benchmark reports the page of ten
   typical diagrams over the idle page beside the measured +92, +107,
   +161 MB. It is a reported figure, not a gate.
7. **Memory, redraws.** The benchmark reports growth over 300 redraws of
   one block (one engine: 10 to 30 drawings add 41 and 36 MB in Chromium
   and WebKit, cost note § 5). Report only, not a gate.
8. **Forced colours, manual.** T11R17 lists a headed check per engine
   that the SVG's forced-colours rules apply inside an image; a pass is logged as a records request and
   the auto-open of C-3506 item 5 stays in every engine (Erratum 2026-12-07: A headed forced-colours pass in one engine is logged as a records request. The page keeps opening "Diagram as text" under forced colours in every engine; it does not sniff the engine. [Plan decision row "Amendment (2): a headed forced-colours pass in an engine"; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 amendment (2) run.].).

**C-3506 Look in an image.** Amends C-3591.

1. The frame document keeps the token block. The rules of
   `diagram-frame.css` reach Mermaid as `themeCSS` and travel inside the
   SVG's own `style`; they colour the drawing through `var(--token)`.
   Light and dark reach the image as two serialised variants (C-3577),
   not through `data-theme` or a message.
2. Groups, subgraphs, swimlanes and sequence frames keep the `--sunk`
   fill; their dashed border is `--edge` (3.20 to 4.72 contrast), not
   `--line-2` (2.39 to 2.87, below 3:1 for a graphic object), computed
   against `--bg`, `--panel`, `--panel-2` and `--sunk` in both schemes
   (cost note § 10). The rest of C-3591's reach table stands.
3. (Erratum 2026-12-07 at C-3577: five variables, `actorBorder` and `textColor` too.) One exception to "Mermaid's colour `themeVariables` are not used":
   `noteBkgColor`, `noteBorderColor` and `noteTextColor` are set to
   `var(--token)` strings, the tokens `diagram-frame.css` assigns to
   notes (`--panel-2`, `--edge` and `--ink` unless it names others).
   `noteBorderColor` is set, so no colour arithmetic runs. No step
   rewrites Mermaid's output.
4. A boot test renders every corpus fixture in both variants. It fails
   on any colour literal in a `style` attribute of the SVG, and when any
   element's computed `fill`, `stroke` or `color` is not a token value of
   that variant, a system colour, `none`, `transparent` or
   `currentColor`; the second check catches `fill="#333"` attributes and
   markers. A new paint in a later Mermaid version is caught, not
   rewritten.
5. Forced colours: the SVG keeps `@media (forced-colors: active)` rules
   with system colours, measured to apply inside an image in Chromium
   only. While `matchMedia('(forced-colors: active)')` matches, the page
   opens "Diagram as text" in every engine and keeps the image; it does
   not sniff the engine. A later headed check per engine is logged as a records request and drops
   nothing (C-3579 item 8, Erratum 2026-12-07 at C-3579).

**C-3507 Component contract text.** C-3599's text is replaced by:

> # hex-diagram
>
> A figure around a Mermaid diagram, drawn in a sandboxed engine frame
> and shown as an image, with an authored caption and takeaway and a
> server-made text alternative.
>
> **Markup.** `figure` holds, in order: `figcaption` with an id, then the
> takeaway `p` with an id; `ul.legend` when accents or mixed edge styles
> appear; the toolbar (Full view, Zoom out, Zoom in, Fit, Copy source;
> `hidden` until script connects); `div.stage[role=region][tabindex=0]`
> holding `div.pic[role=img][data-draw]`, labelled by the caption and
> described by the takeaway, into which script puts the image;
> `details` "Diagram source" with the highlighted source; `details`
> "Diagram as text" with one row per node, each with its full label,
> link and comment button.
>
> **The engine.** One hidden `iframe sandbox="allow-scripts"` per page
> draws every diagram, one at a time, in idle periods, nearest the
> viewport first. A diagram over its family's budget waits for "Draw
> diagram". The page sends the source; the engine answers with two
> SVG strings, an error, or two counts. Nothing else crosses.
>
> **Behaviour.** The element shows the drawing as an image, swaps it on
> a theme change, opens Full view in a modal dialog, fits to the region,
> zooms from 50% to 200% by 25% (`aria-disabled` at the limits; keys
> `+`, `=`, `-` and `0` through `bindKeys`), marks the stage
> `aria-busy` while drawing, and announces a pill naming the reason
> through `hex-status`. When a removed stage held focus, focus moves to
> "Diagram source". No gestures and no wheel handling.
>
> **Looks.** Inside the image colour comes from the console tokens, one
> variant per theme; under forced colours from system colours. Without
> script, or when drawing fails, the source and the text alternative
> carry the diagram.

**C-3508 C-3004, new text** (supersedes C-3597's quoted text; `adr_0030`
amendment of 2026-12-06 points here):

> **C-3004 Diagrams.** A ` ```mermaid ` fence or a `diagram` container
> holds Mermaid source. The console renders the types of `adr_0035`
> C-3502 (release 1: `flowchart` and `graph` in TD, TB, BT, LR and RL
> with `subgraph`, and the activity and C4-style patterns on them;
> `sequenceDiagram`; `stateDiagram-v2` and `stateDiagram`;
> `classDiagram`; `erDiagram`); a fence with `render=false` shows its
> highlighted source only. Preflight, the caps, the draw budget and the
> source reader run on the server; the drawing is made in the browser by
> Mermaid inside one `sandbox="allow-scripts"` engine frame per page,
> created by script after first paint, which receives each source by
> `postMessage` and returns only `ready`, then two SVG strings, an error
> or two counts; each diagram shows as an image of that SVG (`adr_0035`
> C-3574 to C-3577). The caption, takeaway, legend, highlighted source
> and text alternative are server HTML and read without script. Caps
> are those of `adr_0035` C-3513 and C-3514, with at most 32 rendered
> diagrams per record. Any other type, a refusal, a cap, a parse error
> or a failed drawing shows the highlighted source with a pill naming
> the reason and, where one exists, the line; fence and container behave
> the same, and neither renders `hex-error`. `hex lint` and
> `hex_record_check` run preflight and the reader and report the
> `diagram-*` rules of `adr_0035` C-3551 as amended (C-3589).

**C-3509 Inlined list and locked list on update.** Amends C-3582.

1. **Membership.** The sentence "never from string fingerprints in the
   bundle" is replaced. Candidates are the resolved production
   dependency tree of the pinned `mermaid` package (116 today). A
   candidate counts as inlined when the bundle carries its evidence (a
   licence banner, or identifiers and strings unique to it, as
   `frame-vendor.mjs` scores them), or when a reviewed
   `[[manual_evidence]]` table in `VENDOR.toml` names a needle the
   bundle holds (`d3-path` today). 50 are inlined today. `deny.toml`'s
   licence check applies to every inlined candidate.
2. **Absence evidence.** A candidate whose licence `deny.toml` does not
   admit (today `elkjs` and `robust-predicates`, both not inlined) also
   needs recorded absence evidence: a reviewed needle of its own that
   survives minification and that the bundle does not hold. For
   `robust-predicates`, two constants of cost note § 8 (two needles, Erratum 2026-12-07: The absence check for `robust-predicates` holds two needles, `134217729` and `1102230246251565`. A needle must occur in an ESM file of the package, and the ESM source writes the third constant as `3.3306690738754716e-16`, which splits its digits at the point. [Commit `3af091e`; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 T11R12 merge check.].). For `elkjs`, the
   candidate needle `org.eclipse.elk` is absent from the bundle (§ 8);
   T11R12 confirms that `elkjs` holds it. Without such evidence the
   candidate blocks the pin.
3. **Key record.** The update script records in `VENDOR.toml` the
   top-level configuration keys Mermaid reports and the named extras of
   C-3577 item 1. It fails when the list differs from the pinned
   version's, until the record is regenerated and reviewed. T11R12's
   boot test sweeps every key of the computed list (C-3577).
4. **Sanitiser options.** The pin check scans the bundle and fails
   unless `SAFE_FOR_TEMPLATES` occurs only as DOMPurify's own read. The
   bundle's sanitise calls pass option sets of `FORBID_TAGS`, of
   `ADD_TAGS`, `ADD_ATTR` and `HTML_INTEGRATION_POINTS`, and
   `dompurifyConfig` when set; never `SAFE_FOR_TEMPLATES`. The two
   waiver reasons in `VENDOR.toml` that say the calls "pass no options"
   are corrected by T11R12.

The pin test (S-3558) fails when the list, a licence, the absence
evidence, the key record or the sanitiser scan differs.

### Withdrawn and changed

| Id | Fate |
|---|---|
| C-3502 | kept; `TABLE` gains a draw budget per key (C-3574) |
| C-3531 | kept; "re-renders nothing and sends no request" holds through the `src` swap (C-3575), not the `theme` message |
| C-3541 | changed by C-3575: "Full view" replaces "Full width"; keys `+ = - 0` replace "no key handler on the region"; the rest stands |
| C-3581 | changed by C-3575: one engine frame per page, each diagram an image; Mermaid's SVG enters the page only as an image URL, so C-3084's allowlist and Trusted Types are not crossed |
| C-3582 | changed by C-3509 (membership, absence evidence, key record); the files are embedded as C-3578 states |
| C-3583 | `integrity` sentence withdrawn (C-3578); encodings added; the rest stands |
| C-3584 | element as C-3575 (one per page, `title`, hidden placement); `frame-src` and attribute order stand |
| C-3585 | boot half replaced by C-3577; server half stands |
| C-3586 | replaced by C-3576 (version 2; `theme` and `size` gone, `drawn` added, `id` on every message after `ready`) |
| C-3587 | replaced by C-3574 and C-3575; the cap of 32 rendered blocks per record and the 10 s watchdog stay; the cap of 6 live frames is withdrawn |
| C-3571 | kept (rewritten by Erratum 2026-12-07 at C-3571); the `hex.js` diagram share of 2 KB is an estimate that S-3542 measures; the queue, idle gate, dialog, keys and variant swap add to it |
| C-3588 | count rule gains member rows and `weight` (C-3574) |
| C-3590 | kept; adds the image failure case (C-3575 item 4: "diagram failed to draw", source view opens) and "Reload to draw more diagrams" after 4 replacements (C-3575 item 2); pills announced through `hex-status` (C-3575) |
| C-3591 | changed by C-3506 |
| C-3592 | `div.pic` gains `data-draw`; script puts the image, not the frame, into it; axe runs with the image present, 0 violations and 0 incomplete; contrast inside the image stays proven by C-3531's token pairs |
| C-3593 | binary clause replaced by C-3578; main-thread clause and at-cap stall replaced by C-3579; C-3099b paragraph and the 1.5 s and 3 s targets stand |
| C-3594 | forged-message bullet per C-3576 (S-3580); 32-block bullet replaced by C-3579; the rest stands |
| C-3597 | quoted text superseded by C-3508 |
| C-3598 | changed by C-3575; "only inside the frame" reads "only inside the engine frame and inside image documents" |
| C-3599 | replaced by C-3507 |
| C-3416 (`adr_0034`) | unchanged; its number becomes known (C-3578) |
| C-3083, C-3099b (`adr_0030`) | unchanged |

First amendment's owner decision 12 ("one frame per diagram") is
superseded by owner decision 1 below. Its residual risk on serving the
frame from the other loopback name is closed: P-4 dropped it, so it is
not taken.

Probe catch-up requests (probe note § Records catch-up requests):

| Request | Answered by |
|---|---|
| 1, scan path | C-3577 item 2 |
| 2, `maxTextSize` | C-3577 item 2 (refusal kind `refused`) |
| 3, SRI against `no-cors` | C-3578 (dropped) |
| 4, four families over 1 s | C-3574, C-3575, C-3579 |
| 5, frame memory and live cap 3 | C-3574, C-3575, C-3579 (one engine, no live cap) |
| 6, P-4 drop | closed, not taken (above) |
| 7, P-5 allowance | C-3578 (C-3416 unchanged) |
| 8, C-3582 wording | C-3509 |
| 9, `secure` list of 57 | C-3577 item 1 |
| 10, `mermaid.getConfig` | C-3577 item 1 |
| 11, detector order | C-3577 item 2 |
| 12, ceiling rule | C-3579 item 5 |

Earlier scenarios that change:

| Id | Change |
|---|---|
| S-3532 | "Full width toggles `aria-pressed`" reads "Full view opens a modal dialog with the same image; Escape returns focus to the button"; keys as S-3587 |
| S-3538 | its body equals C-3507's text |
| S-3555 | the page holds one engine frame; each block gets one image after `drawn`; the rest stands |
| S-3556 | no `integrity`; encodings per S-3582 |
| S-3558 | also checks absence evidence and the key record (C-3509) |
| S-3559 | the boot's own scan and byte check refuse with kind `refused` (C-3577) |
| S-3560 | forged messages of version 2, as S-3580 |
| S-3563 | replaced by S-3575, S-3576 and S-3583: no live cap, no far removal |
| S-3564 | the engine is removed and created again for the next block; the block in flight shows the pill |
| S-3565 | as S-3577: the image `src` swaps; forced colours per C-3506 |
| S-3566 | the image resizes from `drawn`'s size; Full view instead of Full width |
| S-3569 | `model` carries the `id` of the answered `render` |
| S-3571 | the binary within C-3578's allowance; both encodings under C-3099b |
| S-3572 | gates as C-3579 (S-3579) |
| S-3573 | body equals C-3507's text; axe with the image present |

### Scenarios

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3575 | Per family a fixture at its budget weight and one above it; a sequence diagram at its caps | render the record | at the budget `data-draw="auto"`; above it `data-draw="click"` and, with script, a "Draw diagram" button; sequence at its caps `auto`; `TABLE` holds the budgets of C-3574 | C-3574 | Rust `draw_budget_per_family`, Playwright `diagram-frame-lifecycle` |
| S-3576 | A record with 12 diagrams, the last 6 below the fold; a record with 32 | load; scroll to the end and back | no `iframe` before first paint; at most one `iframe` at every sample; one `img` per drawn block; no diagram `svg` element in the page DOM (`div.pic svg` matches nothing) | C-3575 | Playwright `diagram-frame-lifecycle` |
| S-3577 | A drawn diagram in light | switch to dark, then `auto` with the OS in dark | the `img` `src` changes to the other variant; no message posted to the engine; no new `render` | C-3575, C-3506 | Playwright `diagram-frame-theme` |
| S-3578 | The 32-block record; the idle page sampled first in the same browser, one worker | load and draw all | growth over the idle page within C-3579's per-engine ceilings; at most one `iframe` at every sample | C-3579 | Playwright `diagram-frame-memory` |
| S-3579 | Per family a fixture at its budget weight, one with nested groups and one with every edge labelled at that weight where the syntax allows, and one at its caps, on the idle runner | render benchmark, three engines | automatic draw at most 300 ms; clicked draw at most 4 s; load beside each figure; memory ceiling re-set by the rule | C-3579 | `diagram_frame_bench` |
| S-3580 | Forged messages: version 1, an extra key, a wrong type, a non-finite size, a string over 2 MiB, a string not starting `<svg`, a `drawn` for an id not outstanding, a second `drawn`, a `model` before any answer, a `render` to the frame from another window | post them | each dropped or clamped, with no effect | C-3576 | Playwright `diagram-frame-messages` |
| S-3581 | Every corpus fixture; the class diagram with notes | boot test, both variants | no colour literal in any `style` attribute; every element's computed `fill`, `stroke` and `color` is a token value of that variant, a system colour, `none`, `transparent` or `currentColor`; the notes paint `var(--token)` | C-3506, C-3577 | `frame_svg_no_colour_literal` |
| S-3582 | `GET /d/<h>/mermaid.js` with `Accept-Encoding` `zstd`, `gzip, deflate`, and none | decode each body | `Content-Encoding` `zstd`, `gzip`, none; all three decode to the same bytes, whose SHA-256 the pin records; `Vary: Accept-Encoding` | C-3578 | Rust `frame_encodings` |
| S-3583 | A record of `auto` blocks; the test drives the clock (`page.clock`) | scroll and type without a 300 ms pause, then stop | no `render` before 300 ms of quiet; one `render` within 2 s after the input stops | C-3574 | Playwright `diagram-frame-idle` |
| S-3584 | A source the boot refuses; a test boot that fails a render (one of T11R12's test boots in `crates/hex-ui/frame/dist/test/`, served only to the test build); a block after each; then five failing blocks | render | after `refused` or `render` the engine is removed; the next block's `render` goes to a new frame document after its `ready`; never two `iframe` elements; after 4 replacements automatic draws stop with "Reload to draw more diagrams", and a click still draws | C-3575 | Playwright `diagram-frame-watchdog` |
| S-3585 | A `click` block focused inside its stage | press "Draw diagram"; then remove the stage by a morph | "Drawing…" and `aria-busy="true"` before the post; the image appears; after removal focus is on the "Diagram source" summary | C-3574, C-3575 | Playwright `diagram-frame-lifecycle` |
| S-3586 | The boot at the pinned version; a raw `%%{init:{"dompurifyConfig":{"SAFE_FOR_TEMPLATES":true}}}%%` sent to a test boot without the scan; a `VENDOR.toml` whose key list differs | boot test; update script | the locked list holds the probe's 57 keys and every key `mermaidAPI.getConfig()` reports before `initialize` (58 at 12.4.1); a directive changes none of them; `getConfig().dompurifyConfig` stays undefined; the script fails on the differing list | C-3577, C-3509 | `frame_boot_locked_keys`, `frame-vendor.test.mjs`, Playwright `diagram-frame-boot` over `page.route` (Erratum 2026-12-07: T11R12's two browser specs, `diagram-frame-boot` and `diagram-frame-fidelity`, serve the frame set through Playwright's `page.route` from `frame/dist/`, with the C-3583 headers, on an origin of their own. The half against the real `/d/` route moved from T11R13 to T11R16, because T11R13 has no browser step. T11R12's Depends on drops T11R11 and reads T11R1, T11R3. Fidelity is bounded at 2 % per engine: an independent review judged the six pairs over 1 % (1.005 % to 1.393 %) to be sub-pixel text and stroke offsets. The forced-colours project skips fidelity, because its image is not the forced-colours view. [Commit `3af091e`; plan decision row "Amendment (2): T11R12's two browser specs"; `plan_hex_web_console_t11_diagrams.md` § Execution Log, 2026-12-06 "Meta ruling ... may T11R12 start before T11R11?", T11R12 merge check and T11R13.4 entries.].) |
| S-3587 | A drawn block | focus the stage; press `+`, `=`, `-`, `0`; Full view; Escape | zoom in twice, out once, fit; `?` sheet lists the keys; with shortcuts off nothing happens; the dialog shows the same image URL; focus returns to "Full view" | C-3575 | Playwright `diagram-keyboard` |
| S-3588 | The seven release 1 examples | draw each in a visible engine frame and as the image, three engines, both themes | the screenshots match within 2% per engine (Erratum 2026-12-07 at S-3588), a sub-pixel shift allowed | C-3506, C-3577 | Playwright `diagram-frame-fidelity` |
| S-3589 | A test boot whose `drawn` strings pass the schema but do not decode as an image | render | the image's `error` event or rejected `decode()` shows "diagram failed to draw"; the source view opens | C-3575, C-3590 | Playwright `diagram-frame-watchdog` |
| S-3590 | A test boot that calls `focus()` on its own document element | render while a page control has focus | the page's `document.activeElement` does not move | C-3575 | Playwright `diagram-frame-lifecycle` |
| S-3591 | A test boot posting `drawn` whose strings carry `<script>`, an `onload` attribute, `<image href="http://…">`, `<a href>`, `<style>@import` and a `<use>` chain | render in three engines | nothing runs, no request leaves, no navigation happens | C-3575, C-3576 | Playwright `diagram-frame-hostile` |

### Plan instruction

Row by row against the pipeline table of
[`plan_hex_web_console_t11_diagrams.md`](../plans/plan_hex_web_console_t11_diagrams.md):

- **T11P1, T11P2, T11R1, T11R2 unchanged** (history or merged). **T11R3
  merged, unchanged as a row**; its files
  `crates/hex-ui/scripts/frame-vendor.mjs`,
  `crates/hex-ui/scripts/frame-vendor.test.mjs`,
  `crates/hex-ui/frame/vendor/VENDOR.toml` and
  `crates/hex/tests/console_t11_pin.rs` are edited by T11R12.
- **T11R4 changed.** `TABLE` holds a draw budget per family instead of
  the `frame` flag, and no live-frame cap; `table_keys_and_pointers`
  pins the budgets. Start with flowchart `Auto(80)`, sequence `Auto`
  with no limit within the caps, state `Auto(40)`, class `Auto(30)`, ER
  `Auto(64)`; no family `Click` or `Source`. Caps unchanged (100 nodes,
  200 edges, cost 20,000, 50 members, 150 messages, 20 participants);
  32 rendered blocks per record. The plan's C-009 clause on the `frame`
  flag and its live cap (3 after the probes) is withdrawn; the plan's
  "frame flag per family" reads "draw budget per family".
- **T11R5 unchanged. T11R6 changed:** member rows counted,
  `BlockFacts.weight`, the differential compares rows. **T11R7, T11R8,
  T11R9 unchanged. T11R10 changed:** `data-draw` on `div.pic`; toolbar
  `hidden`; covers C-3508. **T11R11** unchanged in work; the text of
  C-3581 and C-3598 it covers changes. **T11R14 unchanged** (server
  slice).
- **T11R12 changed.** The boot becomes a long-lived engine (many
  `render` messages, one at a time), with the scan and byte refusals,
  the computed `secure` list, the note theme variables, `themeCSS` from
  `diagram-frame.css`, two serialisations with custom-property blocks,
  the colour test, and `dist/<file>.zst` beside each plain file. It
  edits the T11R3 files above (key record, absence evidence, the
  `SAFE_FOR_TEMPLATES` scan) and corrects the two waiver reasons in
  `VENDOR.toml`. Covers C-3577, C-3506, C-3509, the frame half of
  C-3576, S-3581, S-3586, S-3588 (the `page.route` half; Erratum 2026-12-07 at S-3586).
- **T11R13 changed.** Embed `dist/*.zst`; serve zstd, a cached gzip
  transcode, or plain; no `integrity`, `frame_documents_sri` gone;
  allowance from its measurement (spike 668,464 B delta; measured 696,496 B, within
  766,146 B, Erratum 2026-12-07 at C-3578). Covers C-3578, S-3582.
- **T11R15 changed.** One engine frame per page, the draw queue with the
  idle gate, budgets from `data-draw`, "Draw diagram", images with two
  theme variants, theme by `src` swap, the Full view dialog, keys through
  `bindKeys`, pills through `announce()`, the focus fall-back,
  `aria-busy`, `aria-disabled`, the image failure case, the replacement
  count. The new page styles (the image in `div.pic`, the Full view
  dialog, the draw button) are added to `crates/hex-ui/css/hex-diagram.css`
  as a C-002 integration commit at T11R15's merge; T11R15's files do not gain that
  path (Erratum 2026-12-07: The page styles amendment (2) adds go into `crates/hex-ui/css/hex-diagram.css` by a C-002 integration commit at T11R15's merge. T11R15's files do not gain that path, because plan lint refuses one path in two rows and T11R14 lists it. [Plan decision row "Amendment (2): the page styles the amendment adds go into `css/hex-diagram.css`".].), and its 6,144 B budget is re-checked by T11R15 and T11R21.
  Covers C-3574 (client half), C-3575, C-3576 (page half), C-3507,
  S-3575 to S-3577, S-3583 to S-3585, S-3587, S-3589, S-3590.
- **T11R16 changed.** Forged-message cases for the new schema; hostile
  `drawn` strings; the page DOM holds no diagram `svg` element; the
  32-block memory test samples the idle page first and asserts growth
  within the per-engine ceiling and at most one `iframe`. Covers S-3578,
  S-3580, S-3591.
- **T11R17 changed.** The bench workflow measures the automatic draw at
  each family's budget weight, nested-group and all-labelled fixtures
  included (at most 300 ms), and the clicked draw at the caps (at most
  4 s), with load beside each figure; re-sets the memory ceilings with
  both variants held; reports growth over 300 redraws of one block; and
  lists the headed forced-colours check per engine as a manual item.
  Covers C-3579, S-3579.
- **T11R18 changed.** The budget test checks both served encodings
  (zstd and gzip) under C-3099b's 900 KB.
- **T11R19, T11R20, T11R21, T11R22 unchanged.** No row is new or gone.

### Requests to the prototype

The prototype (`.agents/design/hex-web-console/index.html` and
`notes.md` at 449cdf6, decisions 38 to 51) is not edited by this
amendment. Requests:

1. Bind `+ = - 0` through `bindKeys` and list them in the `?` sheet; no
   raw listener.
2. Render the toolbar `hidden` until script connects.
3. No `role=status` per figure; announce through `hex-status`.
4. Do not read an arrowless edge as directed (C-3543 wording).
5. Group, subgraph, swimlane and sequence-frame borders in `--edge`.
6. Server markup as the record states: id suffix `-desc`, not `-tk`;
   root `hex-diagram > figure`, not `figure.hex-diagram`; rows
   `li#x-<id>--<node id>[data-n=<ordinal>]` (C-3543), not `data-cn`
   with the real id (the real id is already in the row id and the
   C-3545 key); the region named "<caption>, diagram, scrollable",
   without the type.

"(dotted line)" and "replies to" in the text alternative are noted for a
later amendment, not adopted. `--dz` against `--zoom` is implementation
naming, left to T11R15.

### Owner decisions

Decided by the unattended loop; each stands until the owner overturns
it. Question, evidence and decision, most consequential first.

1. **One engine frame per page, an image per diagram.** Question: keep
   a frame per diagram? Evidence: ten typical diagrams cost +234, +187,
   +247 MB with a frame each and +92, +107, +161 MB with one engine and
   images; removed frames keep their memory in Firefox and WebKit. Most
   records hold one diagram (36 of 39 files with a fence), where the two
   designs cost about the same; the engine wins from about four diagrams
   up and on churn. Decision: one engine, images. This supersedes the
   first amendment's owner decision 12. Trade: memory down by about half
   at ten diagrams; the engine sees all of a page's diagrams, not one
   (§ Residual risks).
2. **Automatic-draw budgets, "Draw diagram" above, caps unchanged.**
   Question: lower the caps, or switch off the four families over 1 s?
   Evidence: all 170 real diagrams fall within budget, at most 211 ms.
   Decision: per-family budgets; the four families the probe switched off
   draw again. A clicked draw at the caps stalls up to 2,775 ms warm and
   3,130 ms cold in the probe (4 s gate).
3. **zstd -19 bytes embedded, gzip transcoded once for WebKit.**
   Evidence: delta 668,464 B; WebKit offers no `zstd`. Decision:
   allowance 735,311 B; no change to C-3416 or C-3099b.
4. **`integrity` dropped.** Evidence: it blocks both scripts in all
   three engines; keeping it needs CORS (not measured) and buys nothing
   against an attacker who can alter one response of the same process.
   Decision: drop; integrity rests on the build.
5. **Theme by two serialised variants; the `theme` message is gone.**
   Evidence: inside an image `prefers-color-scheme` follows the OS, not
   the console, and not at all in WebKit. Decision: two variants, `src`
   swap.
6. **Class notes by `var()` theme variables, no rewrite step.**
   Evidence: Mermaid writes them verbatim (§ 7). Decision: the one
   exception to C-3591's rule, guarded by the colour-literal test.
7. **Prototype departures.** Decision: Full view dialog adopted; keys
   adopted through `bindKeys`; group borders `--edge`; `aria-busy` and
   `aria-disabled` adopted; server markup and wording stand
   (§ Requests to the prototype).
8. **Licence gate extended to absence evidence.** Evidence: the
   script's fingerprints alone would not have shown `robust-predicates`
   absent (§ 8). Decision: a non-admitted candidate needs a reviewed
   absence needle or blocks the pin.
9. **Forced colours inside an image unverified in Firefox and WebKit.**
   Evidence: Playwright emulates forced colours in Chromium only.
   Decision: under forced colours the page opens "Diagram as text" in
   every engine and keeps the image; a later headed check per engine may
   drop the auto-open (C-3506 item 5, C-3579 item 8).
10. **`adr_0032`'s four queue keys kept and named.** `one_way_error`
    (C-3232), `stale[].unknown` (C-3235), `decided_unknown` (C-3244) and
    `cap_unparsed` (C-3292) are emitted by the build and belong in the
    schema text; none is removed. The edit is in `adr_0032` itself.

### Residual risks

- **The engine's blast radius widens.** Trust assumption: every block on
  a page comes from one record, written by one author at one trust
  level. A script that escapes Mermaid's sanitiser in one block can read
  the sources of later blocks of that page, and earlier ones still in
  Mermaid's memory. It can leak them through WebRTC, DNS prefetch or
  `preconnect`, which CSP does not govern, and can return a false image
  for another block. The replacement rule of C-3575 does not bound this:
  such a draw returns `drawn`, and the engine stays. Otherwise it
  reaches the page only through `postMessage` (schema-checked; strings
  as `textContent` or an image URL) and the network only through
  `/d/<h>/` files under its CSP; it cannot navigate (the page's exact
  `frame-src`), navigate the top or open popups, and has no storage and
  no cookie (opaque origin). The image runs nothing and fetches nothing;
  the text alternative is server HTML. Embedding and dropping
  `integrity` change nothing in this reach. Accepted.
- The `model` agreement pill is not a security control: a compromised
  engine can post matching counts.
- A user can open the image in a new tab ("Open image in new tab" or a
  drag). In Chromium and WebKit that may load the `data:` SVG as a
  top-level document with no sandbox and no CSP, on an opaque origin.
  C-3082 refuses its requests (`Origin: null`, `Sec-Fetch-Site:
  cross-site`), so it cannot read the console. It needs a compromised
  engine and a user action.
- Render cost of a hostile image: a string within the caps can still
  carry heavy filters, `use` fan-out or endless animation that paints on
  the page's thread. The watchdog cannot remove an image; the area clamp
  of C-3575 bounds the surface only.
- The two DOMPurify waivers of `VENDOR.toml` are confirmed against the
  advisory text (OSV): both need `SAFE_FOR_TEMPLATES: true` and a
  template engine that compiles the sanitised DOM; they are fixed in
  3.5.0 and 3.4.18. The bundle never passes `SAFE_FOR_TEMPLATES`, and
  C-3509 item 4 checks it.
- Forced colours inside an image are unverified in Firefox and WebKit;
  until a headed check, "Diagram as text" opens under forced colours in
  every engine (C-3506 item 5).
- The budgets come from a shared host at loads 1.1 to 4.6; the idle
  runner re-sets them (C-3579).
- The gzip path transcodes once per process: about 90 ms of CPU on the
  first gzip-only request.
- The idle gate cannot stop a draw once started. A draw at the budget
  stalls about 200 ms; a clicked draw at the caps up to 2,775 ms
  measured warm. The watchdog on the page's thread cannot stop either.
- Replacing the engine creates a new frame, and Firefox and WebKit keep
  removed frames' memory (`churn30`, § 5). The bound is C-3575 item 2:
  after 4 replacements in one page life, automatic draws stop.
- A long session with many `record.changed` redraws grows the one
  engine (10 to 30 drawings add 41 and 36 MB in Chromium and WebKit,
  § 5); C-3579 item 7 reports it, nothing gates it.
- Strings held per page: at most 32 blocks × 2 strings × 2 MiB.
- Not measured: memory over a long session (only 2.5 s and 7.5 s after
  the last drawing); input latency during a draw; the cost of the second
  serialisation; whether `color-scheme` on the `img` reaches the image;
  inline colour literals in families other than class (the C-3506 test
  catches them).

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | /hex-architect | Initial draft (Accepted under the owner's direction of 2026-12-05; loop-decided items flagged): Mermaid on the server through `mermaid-rs-renderer` behind one module, own emitter, engine spike gate with the measured binary, determinism and time results, `hex-diagram` skill, track T11 |
| 2026-12-05 | /hex-architect | Revision round 1: engine in a killable worker process with deadline, negative cache, breaker and bounded queue; lint runs layout; 250 ms page wait, no wait on push, walk reads the cache only; context-free cache bounded by bytes; ids as ordinals, non-ASCII ids allowed; specified ASCII choke point and a non-vacuous font test; shadow wrap and label overflow; preflight order, normalisation and forge-parity refusals; hostile corpus, differential oracle and fuzz replay in the merge gate; subset kept until the time gate, option E; allowance from P1's measurement; non-circular corpus; goldens per image; eight lint rules frozen after P1; `render=false` exempt; `desc` beside `acc` lines; IR-order text alternative; conditional mode musts; keyed pin test; NFR additions; fallback security fixes; wave 5 |
| 2026-12-05 | /hex-architect | Revision round 2: verification fixes: spike table with machine, load, profile and commands; font opens and crate counts corrected (33 in tree, 12 new to the lock); maintainer claim dropped; `Ascii` newtype as the real gate; C-3527 extra checks beyond C-3065; backfill excludes `.claude/` (36 fences in 35 files); T7b defined once; README edits in P5; departures from the note named; queue counts defined; token and contrast cites fixed; source-read claims marked as P1 gates; source block id `x-<id>-src`; flowchart time stated as unproven; decision 35 |
| 2026-12-06 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm (C-3524 trigger: both engines failed C-3523): diagrams drawn in the browser by Mermaid 12.4.1 (`@mermaid-js/tiny`) in one `sandbox="allow-scripts"` frame per diagram from a static `/d/<h>/` asset set; own source reader on the server for text alternative, comment keys, links and lint; C-3581 to C-3599, S-3555 to S-3572; worker, engine, emitter, cache and goldens withdrawn; exit back to a server engine (C-3595) |
| 2026-12-06 | /hex-architect | Amendment review round 1 (security, adversary for E or B, spec; cross-model skipped, no adversary configured): options re-scored from the original cells with reasons, A, C and D called a tie and decided on measured state, owner gates and the exit; two delivery slices; at-cap stall stated as unmeasured and gated (1 s, fallback E per family); memory cap of 6 live frames, "Draw diagram" over half the cost cap; `sandbox` in the frame CSP, attribute order, top-level guard, SRI, query 404, CORP kept by the sealing step; directive refusal anywhere, extended `secure` list, type check before parse, message order and one `size`, size clamp after zoom, frame-side origin from `new URL`; preflighted source posted; unread statements count against caps; GHSA outcomes per path; OSV check over the inlined list; licence list from the dependency tree; `--allowed-host` entries; scenario fates corrected, S-3573 and S-3574 added; owner decisions reordered with cross-record edits |
| 2026-12-06 | /hex-architect | Amendment (2), decided by the unattended loop for the owner to confirm, from the cost note and the probe note's catch-up requests 1 to 12: per-family automatic-draw budgets in `Outline` weight with "Draw diagram" above and caps unchanged, one draw at a time after 300 ms without input; one engine frame per page and a `data:` SVG image per diagram (memory about half), theme by two serialised variants, `theme` and `size` messages gone (schema version 2); boot scan and byte refusals, call order, computed locked list, note theme variables, colour-literal test; zstd -19 embedding with a gzip transcode, allowance 735,311 B under C-3416's unchanged rule; `integrity` dropped; absence evidence and key record in `VENDOR.toml`; Full view dialog, keys through `bindKeys`, group borders `--edge`; gates 300 ms automatic, 4 s clicked, one `iframe` and per-engine memory ceilings; C-3574 to C-3579, C-3506 to C-3509, S-3575 to S-3591; prototype requests; `adr_0032`'s four queue keys kept and named (edited in `adr_0032`); revised after review (spec, quality, security): budget values `Auto`, `Click`, `Source`; memory gate as growth over the same run's idle page (208, 340, 519 MB); 58-key locked list with `deterministicIDSeed`; `themeCSS` in the SVG and a computed-colour test; forced colours open the text in every engine; engine on first due draw, `inert`, at most 4 replacements; image failure pill; 2 MiB in code units, area clamp; encoding and `.zst` source details; `SAFE_FOR_TEMPLATES` scan and `elkjs` needle; trust assumption and image risks; plan rows completed; cross-model design review skipped: nox-review not installed |

Owner override 2026-12-08: JS budget raised to 64 KiB per plain page and 72 KiB per diagram page (`crates/hex-ui/tests/budget.rs`); the 35,840 B and 41,984 B ceilings above are superseded. Appended here so cited lines stay stable.

Owner override 2026-12-08: the diagram frame bench is removed; this criterion no longer applies (it covers the S-3572 and S-3579 bench rows, the C-3579 and C-3593 gates read through that bench, T11R17, `diagram-frame-bench.yml` and its spec). The record is not otherwise rewritten.
