# ADR: hex console component set II: decision previews, code blocks, ADR pages, a records overview and a black-box review view

## Metadata

**Status:** Accepted (under the owner's direction of 2026-12-05 in the goal session, which asks for decision previews in JSON, TOML and pseudo syntax, far more components for ADRs and example code, an example ADR page, an overview of the plans and ADRs a pipeline involves, and an easier black-box review of plans, ADRs and merge requests; the server-rendered directive extension and its T10 pipeline order, the syntect and two-face highlighter with a binary-size ratchet, the option container form and its nesting limit, the colon-free body-line form, the lint finding fields `rule` and `severity`, the record type `review` and its schema enum value, the evidence precedence, the deferral of `hex review check`, the queue fields `source`, `source_rev` and `value`, the no-new-wire-message rule and track T10's ordering were decided by the unattended loop run and are flagged to the owner)
**Date:** 2026-12-05
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [0030](adr_0030_hex_console.md) (amended, § Amendment 2026-12-05: component set II) · [0032](adr_0032_loop_autonomy.md) (amended, C-3211) · [0029](adr_0029_rust_spine_runtime_floor.md) · [0031](adr_0031_attested_consent.md) · [0033](adr_0033_hex_gate_daemon.md) · [`hex-console-components-ii-2026-12.md`](../research/hex-console-components-ii-2026-12.md) · [`hex-console-review-view-2026-12.md`](../research/hex-console-review-view-2026-12.md) · [`hex-console-highlighter-crates-2026-12.md`](../research/hex-console-highlighter-crates-2026-12.md) · [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md) (track T10 is planned from this record) · [prototype](../design/hex-web-console/index.html) ([`notes.md`](../design/hex-web-console/notes.md), routes `#gallery`, `#adr`, `#records`; `#review` expected, being added by a design run)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified: see § Architectural deviations and § hex/DESIGN.md change
**Domain Tags:** frontend | api | integration | security
**Supersedes:** none in whole. In part, by amendment: `adr_0030` C-3001,
C-3002, C-3003, C-3005, C-3006, C-3010, C-3012, C-3017, C-3024, C-3034,
C-3061, C-3072 (`hex_record_check`), C-3081, C-3096 and C-3099;
`adr_0032` C-3211.
**Superseded By:** N/A

Tier high. One-way door: medium. Directive names, the manifest shape, the
lint finding fields, the record type `review` and the queue fields are
API (C-3037); the rendering, the CSS and the skill text revert by an edit.

## Context

The owner reviewed the prototype on 2026-12-05 and asked for six things:
(1) decision previews in JSON, TOML and pseudo syntax; (2) far more
components for ADRs; (3) components for example code; (4) an example ADR
page; (5) an overview of the plans and ADRs a pipeline involves; (6) a
black-box review of plans, ADRs and merge requests that is easy to
consume. The console today cannot show any of them.

Facts that shape the design (paths relative to the repository root):

- No highlighter exists. A fence renders as escaped
  `<pre><code class="language-X">` (`crates/hex/src/console/render/walk.rs:401-411`);
  only `mermaid` has its own path (`walk.rs:384-399`). The projection of a
  code block is its literal text (`walk.rs:402`).
- comrak is 1.2.0 (`Cargo.toml:22`); 1.3.0 is admitted by the 3-day
  publish age from 2026-12-06 (`Cargo.toml:14-21`, `.cargo/config.toml:2`).
  P-10 chose the fenced form for leaves; containers keep `:::`
  (`crates/hex-ui/components.toml:4-7`). comrak 1.2.0 refuses any `:`
  after a container opener's colon run (`adr_0030` § Amendment: probe
  results, item 4).
- `option` is a fenced leaf with no body (`components.toml:92-108`). The
  pin test compares the manifest with a hard-coded Rust table, not with
  this text (`crates/hex-ui/tests/manifest.rs:23-131`, `:174`).
- Lint findings have nine classes (`crates/hex/src/console/model.rs:917-936`),
  the `class` enum of the shipped schema
  `crates/hex/schemas/tool-hex_record_check-output.json`. Every finding
  is an error; `hex lint` exits 1 on any (`render/mod.rs:128-215`).
- `hex-decision` has a shipped key contract: `a`, `x`, `1` to `9`
  (`crates/hex-ui/contracts/hex-decision.md:15,31`). A shortcuts
  preference gates single keys (`web/core/element.ts:22,51-65`,
  `web/core/keymap.ts:83-89`). The CSP sets `form-action 'none'`
  (`adr_0030` C-3083).
- The page-weight gate measures zstd-3 per type with KB = 1,024 B
  (`crates/hex-ui/tests/budget.rs:6-10`). Measured today: JS 20,693 B,
  CSS 9,582 B. No binary-size budget exists anywhere.
- Homes are fixed lists in two spines (`hex/hex-core/scripts/hexlib/state.py:75-84`,
  `crates/hex/src/state/homes.rs:13-22`). No `reviews` home, `Reviews:`
  label, `Surfaces:` pointer or `review_*.md` record path exists; the
  spine's review run files live in `<git common dir>/hex/review/`
  (`crates/hex/src/review/gitio.rs:129`), outside the worktree.

## Decision Drivers

- **Owner's asks, all six.** Each maps to a contract here.
- **Zero JS where possible.** Every new part renders on the server and reads
  without script (C-3094); the JS gate has 14 KiB left, the CSS gate 10 KiB.
- **Forge-legible source.** The same Markdown must read as numbered options
  with code under each on a forge or in a terminal.
- **Honest evidence.** A claim of "tested" needs a command or a CI run; a
  plan's claim stays visibly "planned"; an author's run stays a claim
  until a second reader repeats it.
- **Few one-way doors.** No new tool, WebSocket message or `class` value in
  a shipped schema unless no other shape works.
- **Supply chain.** Pure Rust on all 8 dist targets, `cargo deny` clean,
  3-day publish age.

## Industry Context & Research

**Research artifacts:**
[`hex-console-components-ii-2026-12.md`](../research/hex-console-components-ii-2026-12.md),
[`hex-console-review-view-2026-12.md`](../research/hex-console-review-view-2026-12.md),
[`hex-console-highlighter-crates-2026-12.md`](../research/hex-console-highlighter-crates-2026-12.md).

- **Components note.** Three proposals and three judges picked 19
  server-rendered components in three kinds: fence promotions and
  conventions, new or changed directives, and derived ADR parts. Here
  they map to 10 new directives, 2 changed ones, fence features and
  derived parts; the directive set grows from 9 to 19. Estimated growth:
  JS +2.6 KiB, CSS up to +8.1 KiB (zstd-3). syntect with two-face measured
  +3.36 MB stripped (fancy-regex) and about 0.3 s first use of the
  TypeScript grammar; its HTML is about 5x the plain text.
- **Review-view note.** OCX's precedent is a reviewer-facing pull request
  body plus `review-surface`, a reading order, never a verdict. Every
  precise interface-diff tool is language specific; nothing in the survey
  ties an interface change to how it was tested. Recommendation: authored
  directives, emitted by skill text, checked by `hex lint`, sharpened by an
  optional surface declaration; no tool computes the view from a diff.
- **Highlighter note (verified this run).** syntect 5.3.0 and two-face
  0.5.3 pass `deny.toml` and the publish age only with
  `default-features = false`: syntect `["html", "regex-fancy"]`, two-face
  `["syntect-fancy"]`; the defaults pull Oniguruma (C) and the unmaintained
  `yaml-rust`. `yaml_serde` 0.10.7 is the YAML crate (`serde_yml` fails the
  advisory gate, `serde_yaml` is deprecated). `similar` 3.2.1 passes.
  two-face bundles grammars under licences `cargo deny` does not inspect.

**Trending approaches:** MDX-style rich components in docs sites;
Shiki and Prism client highlighting; API Extractor-style checked-in
surface reports; walkthrough bots with risk scores.

**Key insight:** every part the owner asked for derives from text records
already hold or from a small authored block. A server-rendered extension
of the C-3001 grammar covers them with about 2.6 KiB of JS, and an
authored, linted review record is the only review form that also serves
plans and ADRs, which have no diff.

## Considered Options

| Option | Description | Main pro | Main con |
|---|---|---|---|
| A Server directives | Extend C-3003 and the fence grammar; Rust renders and highlights; derived ADR parts | Owner's asks covered; ~2.6 KiB JS; reads without script | 10 new directive slugs; +3.36 MB binary |
| B Client widgets | The same directives as A, but the browser highlights and builds the widgets (Prism or Shiki style) | No binary growth | Grammars blow the 35 KB JS gate; fails C-3094's "reads without script" |
| C Fences only | Highlight fences on the server; no new directive; options stay body-less | Smallest change; no new API | No preview inside an option, no matrix, overview or review view |
| D Staged A | A's first half (code, option previews, derived ADR parts, records overview); decide the rest after measuring | Fewer doors at once; early measurement | The review view, the owner's sixth ask, waits on a second decision |

Scores 1 (poor) to 5 (best).

| Criterion | Weight | A | B | C | D |
|---|---|---|---|---|---|
| Covers the owner's six asks | 0.30 | 5 | 5 | 1 | 4 |
| Page weight and no-script reading | 0.15 | 4 | 1 | 5 | 4 |
| Authoring cost and forge legibility | 0.15 | 4 | 4 | 5 | 4 |
| Build and supply chain | 0.15 | 3 | 4 | 3 | 3 |
| Accessibility | 0.10 | 4 | 2 | 4 | 4 |
| One-way-door exposure | 0.15 | 3 | 3 | 5 | 4 |
| **Weighted** | | **4.00** | **3.50** | **3.40** | **3.85** |

A leads D by 0.15. Moving 0.10 of weight from coverage to one-way-door
exposure flips it to D (3.85 against 3.80). A and D reach the same end
state; D's benefit is the order. So the outcome is A, built in D's order
as T10's pipeline order (C-3495), which is an order, not a cut. The
coverage weight is the owner's own statement ("far more components").

### Sub-choices

| Axis | Chosen | Rejected, with reason |
|---|---|---|
| Highlighter | syntect 5.3.0 + two-face 0.5.3 on fancy-regex | Oniguruma (C build untested on musl and aarch64-msvc); tree-sitter routes such as arborium (a C toolchain per grammar on 8 targets); client Prism or Shiki (JS gate) |
| YAML | `yaml_serde` 0.10.7 | `serde_yml` (RUSTSEC-2025-0068); `serde_yaml` (deprecated); `serde-saphyr` (young) |
| Diff | `similar` 3.2.1 (`inline`) | `diff-match-patch-rs`, already in the tree, has no line-then-word grouping |
| Option form | container with a body; body-less fenced form stays valid | a second directive `option-card` (two names for one control) |
| Option preview in several formats | the fence attribute `formats=` | a nested `:::formats`, which needs depth 3 (C-3402) |
| Review record name | `review` (the owner's word and the review-view note's) | `exhibit` (a coined word for the same thing); "review brief" is DESIGN.md's term for a seat brief and `hex brief` a verb, neither a record type or home |
| Review producer | authored directives + skill text + lint | a tool that computes the view from a diff (plans and ADRs have no diff; one extractor per language) |
| Lint finding growth | optional `rule` and `severity` fields under the existing classes | new `class` values (a one-way door on a shipped tool schema) |
| Line comments | derived line range, no stored field | a stored `lines` field in the C-3022 anchor (state that goes stale) |

## Decision Outcome

**Chosen Option:** A, built in D's order, with the sub-choices above.

**Rationale:** it is the only option that covers all six asks while every
part still reads without script. The cost is ten new directive slugs,
which C-3037 treats as additive, and a measured binary growth held by a
ratchet (C-3416).

**A tool or something else.** No tool computes the review view. Two of the
three record kinds, plans and ADRs, have no diff: they state what an
interface will become, which only an author can write. A diff reader
needs one extractor per language and still cannot say how a change was
tested. So the producer is authored blocks (C-3461), the reason they
exist is skill text (C-3481), and the check is `hex lint` (C-3471), which
reads and never writes. The one mechanical hint that exists is changed
goldens and schemas, matched through an optional `.agents/surfaces.toml`
(C-3465) or a fixed name list (C-3464); it is labelled a hint.

### Consequences

**Positive:** every option can carry a real or pseudo preview; ADRs render
as pages with outcome, options, matrix, ledger and contract cards without
an edit; a pipeline shows the records behind it; a reviewer sees what
changed for a user and how it was tested without opening the diff.

**Negative:** the binary grows by about 3.4 MB (measured on another
build, re-measured by C-3416); highlighted HTML is about 5x plain text,
held by preview caps; ten new directive slugs are permanent (C-3037);
`gallery/choice.html` and fixture 02 must be rewritten for the option
form; option previews stay single fences until nesting depth 3 is proven.

**Risks:**
- fancy-regex backtracking on hostile record text: bounded by C-3417.
- Derivation from legacy ADR shapes misfires: never silent (C-3441).
- Authored evidence can lie: provenance fields, the name check, the
  author-claim label and `/hex-review`'s second read make it visible, not
  impossible (C-3462).
- comrak nesting and the `:` rule are unproven on 1.3.0 (§ Open questions).

## Architectural deviations

1. **§ Review and adversary, `/hex-review`'s writes.** A branch target's
   review record is a new write. It is committed the way the plan's Status
   block that `/hex-review` writes is committed today, by the caller, so
   "never commits" holds. The sentence changes per § hex/DESIGN.md change.
2. **§ Shape, single source.** Not a deviation: the authoring rules live in
   one new reference file (C-3480) and every skill links it.
3. **§ Knowledge and state, Homes.** Not a deviation: `.agents/reviews/` is
   a new directory under `.agents/`, which that section admits.
4. **§ Instruction budgets.** Not a deviation: each skill gains at most two
   lines (C-3481); `kb lint --strict-budgets` checks the budgets.

## Contracts

IDs run C-3401 upward. Each is testable at the boundary it names. This
record's tables are the source of truth; `components.toml` and the
hard-coded tables of `crates/hex-ui/tests/manifest.rs` follow them.
Every `<n>` and `<k>` ordinal in an id is 1-based, in document order.

### 1. Grammar and forms

**C-3401 One attribute grammar.** Directives and fences share C-3001's
`attrs` production. A container carries `[label]{attrs}` after its name.
A fence info string carries `lang {attrs}`: the language, one space, then
the same brace block; a fence with no language may carry `{attrs}` alone
and renders plain text. A fenced leaf carries ```` ```hex-<name> {attrs} ````
with an empty body. Flags are `key=true` or `key=false`. A list value is
quoted and comma separated (`show="toml,json"`); a range list is quoted
(`hl="2,4-6"`). The renderer parses the tail of comrak's raw info itself.
One parser serves directives and fences; one lint covers both. A fixture
proves that a quoted value with a space survives comrak's info split
before T10 relies on it (S-3401).

**C-3402 Forms and nesting.** The manifest `form` column names the primary
form. A new optional `forms` list names every accepted form; `form` is its
first entry. A leaf entry becomes `fenced` while P-10 says so
(`manifest.rs:159-171`). A container may hold containers with strictly
decreasing colon runs. Depth 2 (`::::choice` holding `:::option`;
`::::interface-change` holding `:::example`) is allowed once the P-10
re-run fixture `nest-2-choice-option.md` passes. Depth 3 (`:::::choice`,
`::::option`, `:::compare|formats|tabs`) is allowed only once fixture
`nest-3-choice-option-preview.md` passes; until then depth 3 is the lint
error `nesting-depth`, an option's previews are fences (with `formats=`,
C-3431), and a diff between options uses the choice-level toggle
(C-3422) instead of a `compare` inside an option. Depth 4 is always
`nesting-depth`. In an ADR, interface changes therefore sit in one flat
`## Interface changes` section tied to options by `option=` (C-3460).

**C-3403 Colons and the body-line form.** `adr_0030`'s probe amendment,
item 4, is read as leaf-only: containers stay `:::` (`components.toml:5-6`).
While the recorded P-10 verdict was taken on comrak below 1.3.0, a
container opener holding a `:` after its colon run is the lint error
`colon-in-opener`, because comrak 1.2.0 renders it as text. The
colon-free alternative is permanent: any `string` attribute of a
container other than `id` and `label` may instead be a body line
`<Name>: <value>` at the top of the body, one per line, before any other
content, where `<Name>` is the attribute name with its first letter
capitalised (`Test:`, `Cmd:`, `Run:`, `Ref:`). The value runs to the end
of the line, unquoted. Both forms for one attribute are `body-line-dup`.
T10's first pipeline moves comrak to ≥ 1.3.0 unless another track did,
and re-runs P-10 adding cases for `:` in a label and in a quoted
attribute plus the two nesting fixtures. When the `:` cases pass, the
rule `colon-in-opener` is removed; the body-line form stays.

**C-3404 Directive set II.** 19 directives. Rows 1 to 9 are C-3003's;
`choice` and `option` change, the rest are new. Attribute types are
C-3002's. "req" is required. A `[label]` maps to the attribute `label`.

| Directive | Form (forms) | Attributes, in manifest order | Element | Nesting and behaviour |
|---|---|---|---|---|
| `callout` | container | unchanged | `hex-callout` | unchanged |
| `button` | leaf | unchanged | `hex-button` | unchanged |
| `choice` | container | `id` id req; `multiple` bool; `submit` string; `label` string (the legend); `layout` enum auto, compare, stack (default auto); `against` string (an option value; default the recommended option, else the first); `other` bool (default true) | `hex-choice` | Children: `option`s and prose. C-3422 |
| `option` | container (container, leaf) | `value` string req; `label` string; `recommended` bool; `effort` enum S, M, L; `door` enum one-way, two-way; `id` id | `hex-option` | Only directly in `choice` (C-3005). Body per C-3420; the leaf form has none |
| `decision` | leaf | unchanged (`ref` queue-ref req) | `hex-decision` | Source cards per C-3490 |
| `diagram` | container | unchanged | `hex-diagram` | unchanged |
| `dag` | leaf | unchanged | `hex-dag` | unchanged |
| `step` | leaf | unchanged | `hex-step` | unchanged |
| `pill` | leaf | unchanged | `hex-pill` | unchanged |
| `tabs` | container | `id` id req; `label` string | `hex-tabs` | Children: 2 to 8 fences or `###` sections. C-3430 |
| `formats` | container | `id` id req; `label` string; `show` string (default `"json,toml,yaml"`); `default` enum source, json, toml, yaml (default source) | `hex-formats` | Body: exactly one json, toml or yaml fence. C-3431 |
| `compare` | container | `id` id req; `label` string; `view` enum side, diff (default side); `base` int (default 1) | `hex-compare` | Children: 2 to 4 fences or paragraphs. C-3432 |
| `matrix` | container | `id` id req; `label` string; `for` string (a choice id); `scale` int (default 5) | `hex-matrix` | Body: one table, second header `Weight`. C-3433 |
| `interface-change` | container | `id` id req; `label` string req (the interface name); `surface` string req; `kind` enum added, changed, removed, deprecated (req); `compat` enum compatible, breaking, unknown (default unknown); `ref` string; `option` string (an option value) | `hex-interface-change` | Only under `## Interface changes` or in a review record. Body: prose, tables, `example`s. C-3461 |
| `example` | container | `id` id; `label` string; `mode` enum pseudo, executed (req); `side` enum before, after, only (default only); `shape` enum cli, config, http, code (default cli); `exit` int; `at` string; `ev` string | `hex-example` | Only in `interface-change`. Body: one fence plus optional prose |
| `evidence` | container | `id` id req; `label` string; `level` enum none, static, unit, contract, black-box, real-env, probe (req); `source` enum ran, ci, cited, planned (req); `result` enum pass, fail, not-run, unknown (req); `covers` string; `test` string; `cmd` string; `at` string; `run` string; `step` step-ref; `by` enum author, review (default author) | `hex-evidence` | Same scope as `interface-change`. C-3462 |
| `not-verified` | container | `id` id; `covers` string | `hex-not-verified` | Same scope; exactly once per section or review record. Body: a list, never empty |
| `relations` | leaf | `of` string (default this record); `depth` int (default 1); `kinds` string; `view` enum list, trace (default list) | `hex-relations` | C-3451 |
| `records` | leaf | `kinds` string; `status` enum open, all, needs-you (default open); `group` enum program, kind, none (default program); `limit` int (default 50) | `hex-records` | C-3452 |

Value rules (lint rule in brackets): `depth` 1 or 2, `limit` 1 to 200,
`scale` 2 to 10, `base` 1 to the child count (`attr-range`); `show` holds
1 to 3 distinct values of json, toml, yaml (`formats-show`), and a
`default` other than `source` must be in it (`formats-default`);
`against` names an option value (`choice-against`); `at` is 7 to 40 hex
digits (`commit-format`); `kinds` holds plan, adr, discussion, research,
goal, spec, review (`kinds-value`); `of` is a record-ref, `pipe-<id>`,
`<record-ref>#pipe-<id>` or a step-ref (`relations-of`); `ref` and `run`
are a repo-relative path with an optional `#anchor`, or an `https:` URL
(`url-scheme`); `test` is ≤ 200 characters of `[A-Za-z0-9_.:/ -]`
(`test-value`). `example`'s `shape` replaces the review note's `form`,
which collided with the manifest column. A step-ref in a review record
resolves against the plan its `- Plan:` header names. Elements with no
behaviour register no class; their CSS targets the tag.

**C-3405 Manifest rows.** T10 edits `crates/hex-ui/components.toml` and
the `TABLE`, `PARTS` and fragment lists of `crates/hex-ui/tests/manifest.rs`
in one commit, so `directives_equal_the_record_table_row_by_row` and
`chrome_extra_and_parts_equal_the_record` stay green. The `Row` tuple gains
the `forms` list. Changed rows: `choice` (4 attributes added), `option`
(form `container`, forms `["container", "fenced"]`, 3 attributes added).
New rows, in this order after `pill`: `tabs`, `formats`, `compare`,
`matrix`, `interface-change`, `example`, `evidence`, `not-verified`,
`relations` (fenced), `records` (fenced). `chrome` is unchanged. `parts`
gains, after `tabs`: `trade-offs`, `line-notes`, `file-tree`, `outcome`,
`ledger`, `contract-card`, `clarify`, `timeline`, `confidence`. Gallery
fragments gain `code.html`, `blocks.html`, `adr.html`, `records.html` and
`review.html` after `header.html`.

**C-3406 Fence section of the manifest.** A new `[[fence]]` table; `lang`
`"*"` applies to every fence.

| `lang` | Attributes (type, default, range) |
|---|---|
| `*` | `id` id; `title` string; `hl` string (≤ 8 ranges); `start` int (1, ≥ 1); `fold` int (30; 0 never folds); `copy` bool (true; false removes the Copy button only); `formats` string (C-3431) |
| `console` | `exit` int (0 to 255) |
| `http` | `status` int (100 to 599) |
| `tree` | `open` int (2, ≥ 0) |
| `mermaid` | `id` and `title` only (the diagram's id and caption) |

`pseudo`, `console`, `http` and `tree` are the console's own languages
(C-3413). Any other language resolves through two-face's syntax set by
token or extension. A fence language starting `hex-` is a directive. An
attribute outside its row is `fence-attr-unknown`; a wrong type or range
is `fence-attr-value`. A pin test, `fence_section_equals_the_record`,
compares this table with the manifest.

**C-3407 Conventions.** No directive, no manifest row.

- **Line notes.** An ordered list directly after a fence whose items all
  start `L<n>:` or `L<a>-<b>:` binds to that fence. Each bound line gets a
  gutter link `x-<id>-n<k>`; each item links back to its line. A line
  outside the fence renders `hex-error` inline, keeps the list, and is
  `line-note-range`.
- **Trade-off lists.** A list whose items all start `Pro:`, `Con:`,
  `Cost:`, `Risk:` or `Neutral:` renders as part `trade-offs`: a glyph plus
  the word, in authored order. In the derived ADR view only, MADR's
  `Good, because`, `Bad, because` and `Neutral, because` are aliases. An
  unknown lead word keeps the list plain.

**C-3408 Reserved ids.** Derived ids follow C-3012 as amended. An authored
`#id` that ends in `-l<digits>` or `-n<digits>`, matches `code-<digits>`,
or equals a derived `<choice id>-<digits>` of the same record is
`reserved-id` (class `reserved_id`).

### 2. Code blocks and the highlighter

**C-3410 Code block.** Every fence renders as part `code`: `figure.code`
holds a `figcaption` (title, language as text, line count, Copy and
"Comment on this code" buttons) and a scroller
`div[role=region][tabindex=0]` named "Code: <title>, <language>, <n>
lines", holding `pre > code`. Each line is `span.l` with id `x-<id>-l<n>`;
`<id>` is the fence `#id`, else `code-<k>` for the record's k-th fence.
Line numbers come from a CSS counter and are never copied. Lines in `hl`
get class `hl`, a border plus sr-only "Highlighted:". `.l:target` gets a
static outline. Past `fold` lines the tail sits in
`<details><summary>Show <n> more lines</summary>`. A bad `hl` renders
`hex-error` inline and keeps the code. An unknown language renders plain
text with the chip "Plain text: no grammar for <lang>" and a lint warning.
Copy strips C0 and C1 controls other than tab and newline, and the bidi
controls U+061C, U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069,
and says so when it stripped any ("Copied; 2 hidden characters removed").

**C-3411 Highlighter crates.** In `crates/hex/Cargo.toml`:
`syntect = { version = "5.3.0", default-features = false, features =
["html", "regex-fancy"] }` and `two-face = { version = "0.5.3",
default-features = false, features = ["syntect-fancy"] }`. Grammars come
from `two_face::syntax::extra_newlines()`; no theme is loaded. Output is
`ClassedHTMLGenerator::new_with_class_style` with
`ClassStyle::SpacedPrefixed { prefix: "t-" }`, behind one wrapper
`console::render::highlight`, the only module that names syntect. A
per-line splitter closes and reopens spans at each newline. Verdict of
the highlighter note: licences MIT and MIT OR Apache-2.0, no advisory,
publish age passes; `bincode` 1.3.3 is unmaintained but transitive, which
`unmaintained = "workspace"` admits. fancy-regex is pure Rust, so all 8
dist targets build with no C toolchain (`adr_0029` C-2915).

**C-3412 Token colours.** CSS maps scope classes to tokens: `--tok-keyword`,
`--tok-string`, `--tok-number`, `--tok-comment`, `--tok-function`,
`--tok-type`, `--tok-variable`, `--tok-punct`, `--tok-invalid`, each set
through `light-dark()`. Other scopes inherit `--ink`. Each token reaches
4.5:1 on `--sunk` in both schemes; the nine pairs join the css-theming
gate's contrast pair list (C-3098). Forced colours collapse every token to
`CanvasText`; meaning never rests on token colour.

**C-3413 Own languages.**

| Language | Behaviour |
|---|---|
| `pseudo` | A Rust tokenizer of fixed keywords (`on`, `if`, `else`, `for`, `each`, `when`, `wait`, `until`, `loop`, `call`, `return`, `exit`), strings, numbers, `#` and `//` comments, `<placeholder>`, `->` and `=>`, into the same `t-` classes. The caption always shows the text chip "pseudo-code, not valid syntax". Copy stays |
| `console` | Lines starting `$ ` are commands; the `$ ` stays as text, styled, `aria-hidden` and `user-select: none`, and Copy copies commands only. Output lines are not highlighted and fold past 20 lines. `exit` renders a chip "exit 0" or "exit 65" with a glyph. sr-only "Command:" and "Output:" |
| `http` | The first blank line splits request from response into two consecutive `code` elements, each with its own Copy; the blank line stays in the first one's text. JSON bodies use the json grammar. A response holding `"timed_out": true` or `"isError": true` gets a caution border and the word "Error". `status` renders a chip |
| `tree` | Two-space indentation sets depth; a trailing `/` is a directory; a marker column `+`, `~`, `-` reads added, changed, removed; text after two or more spaces is a note. Directories render as nested `details`, open to `open` levels, with counts; paths in the worktree link per C-3065. Bad indentation renders `hex-error` and keeps the source (`tree-indent`) |

**C-3414 Line comments and projection.** The projection of every fence is
its literal text, byte for byte. For highlighted fences, `pseudo`,
`console` and `http`, every added element carries no text, and every
added text node (caption, chips, buttons, fold summary, gutter) sits
under `data-proj="skip"`, which the client projection skips
(`crates/hex-ui/web/core/projection.ts:18`) and the server never pushes
(`walk.rs:402`). A `tree` renders its structured view under
`data-proj="skip"` and keeps the literal in a `pre hidden` that is its
projection; text selection in the structured view is not anchorable, and
the composer offers the line-range input instead. So `proj_version` stays
1 and no stored anchor changes; a test per language asserts that the
projection equals the literal (S-3403). C-3022 is unchanged: a line range
is derived. The composer's "Line or range" input (`7` or `7-9`) sets
`start..end` to those whole lines and `exact` to their text; a range
outside the block or reversed shows "Lines 1 to <n> only" and sends
nothing. The server derives the range from the resolved span; the C-3024
Record line gains `· lines <a>-<b>` for a span inside a code block. Only
commented lines get a gutter button "<n> comments on line <k>"; a list
"Comments on this code (<n>)" sits below the block.

**C-3415 Attribution.** `crates/hex/data/grammar-licenses.md` holds
`two_face::acknowledgement::listing()` output and ships in every dist
archive through `dist-workspace.toml` `include`. A test fails when the
committed file differs from the listing; if the listing sits behind a
two-face feature, that feature is enabled for the test build only.

**C-3416 Binary-size ratchet.** `crates/hex/size.toml` records
`{target = "x86_64-unknown-linux-gnu", profile = "dist", max_bytes,
measured_bytes, measured_at}`. `task rust:size` builds `hex` with
`--profile dist --locked` for that target and fails when the stripped
file exceeds `max_bytes`; the console CI Linux job runs it. The other 7
targets are measured and reported in the job summary, not gated. T10 sets
`max_bytes` to the size measured on its base commit plus 4,194,304 B.
When T10's last pipeline merges, `max_bytes` becomes the measured size
plus 5%. Afterwards it only rises with an ADR or a dated owner decision.

**C-3417 Highlight bounds.** Deterministic input caps first: a fence
renders plain, with the chip "Not highlighted: too large", over 2,000
lines, 64 KiB or a 2,000-character line. Highlighting then runs on one
dedicated worker thread behind a bounded queue (8 fences). The renderer
waits for each fence at most its step budget, `bytes × lines / 50,000`
milliseconds clamped to 5 to 100 ms; past it the fence renders plain with
"Not highlighted: time limit", the late result is discarded, and the
worker finishes that fence before it takes the next (fancy-regex's own
backtrack limit bounds each match; unverified through syntect). A full
queue renders plain at once. The budget function and the worker sit
behind a `Highlight` trait that tests replace with a stub that never
returns (S-3436). Grammars load lazily; at server start the worker warms
json, toml, yaml, bash, rust, typescript, diff and markdown, and a cold
load counts against no budget because the fence renders plain and the
next render highlights. Wall-clock figures are NFR targets, not limits.

### 3. Options, choices and previews

**C-3420 Option body.** In source order: the first paragraph is the
summary (one sentence; `summary-long` warns over 25 words); then an
optional trade-off list (C-3407); then 0 to 3 previews. A preview is a
fence; once depth 3 is allowed (C-3402) it may also be a `compare`,
`formats` or `tabs`. `hex-option` holds a `label` that wraps the kbd digit
(`aria-hidden`), the native input, the title, the summary and the chips
(Recommended, effort, door). The trade-offs and previews sit outside the
label in `div.pv[role=region][tabindex=0]` named "Preview of <title>",
so hex-choice's answer text and the digit keys are unchanged. The input's
`aria-describedby` names the summary only. The first preview shows; the
rest sit under "More previews (<n>)". Anchor: `x-<id>` with an authored
`#id`; else `option-<n>` for the first choice under an ADR's
`## Considered Options`; else `x-<choice id>-<n>`.

**C-3421 Preview caps.** Per preview fence: warn under 3 lines
(`preview-short`), over 14 lines (`preview-long`) or over 80 columns
(`preview-wide`); error over 40 lines (`preview-too-long`) or 4,096 bytes
(`preview-too-large`). A preview fence needs a language
(`preview-no-language`). At most 3 previews per option
(`previews-per-option`). A choice with any preview holds 2 to 5 options;
without previews 2 to 9 (`option-count`). At most one `recommended`
(`recommended-count`).

**C-3422 Choice.** The legend comes from `label`; a choice with no label
gets the legend "Choose one" and `choice-no-legend`. Layout is a
container query on the choice: columns on a subgrid when the container
fits n × 34ch, else a stack in authored order with each preview clamped
to 8 lines and a "Show <n> more lines" details. `layout=compare` forces
columns with horizontal scroll in the choice's own region; `layout=stack`
forces the stack. Nothing hides behind selection. The checkbox "Show
changes from <against label>" is emitted only when every option has
exactly one preview, each a single fence of one shared language; when on,
each non-base preview swaps to its pre-rendered word diff (CSS `:has`),
default off. `other=true` adds a final "Other, explain" radio with a
labelled textarea; the value `other` is then reserved (`reserved-value`).
No preselection. Recommended is a cyan chip and a word, never a reorder,
and its Con items stay visible.

**C-3423 Keys.** These keys apply to an authored `choice` and to a
clarification (C-3442). They act only while focus is inside it and
outside text inputs, and only while `Prefs.shortcuts` is on
(`element.ts:22`; WCAG 2.1.4). A digit 1..n selects option n and never
sends. Enter sends the selected option. `a` sends the recommended option.
Arrows stay native. The diff checkbox and Other have no key. Tab order:
the radio group, each preview region with its Copy, the diff checkbox,
Other, Send. Enter with nothing picked shows "Pick one of <n> options
before sending", tied by `aria-describedby`, and moves focus once to the
group; Send is never disabled for it. A `decision` keeps its shipped key
contract unchanged (`hex-decision.md:15,31`; `adr_0030` contract-decisions
amendment, item 5): `a`, `x` and `1` to `9`, a T0 proposal with Withdraw
on the session page, a T1 confirmation under the gate, and no key for a
one-way decision, which links to the confirm view (`adr_0033` C-3313). On
the session page a one-way answer is refused (`adr_0032` C-3221, `link`).

**C-3424 Other.** On an authored `choice`, Send with Other selected sends
`choose {path, control, values, note}`: `values` holds `other` plus any
checked values (for `multiple`); `note` holds the textarea text, at most
2,000 characters (C-3034 amended). The C-3024 `choice` frame's human
block holds the values, one per line, then a line `Note:` and the note;
the C-3050 item keeps the values in `values` and the note in `body`. A
`decision` has no Other answer, because a queue answer names an option
key (`adr_0032` C-3220): its textarea reads "Something else? Send as a
comment" and posts `comment.create` anchored at the decision block, which
leaves the decision open.

**C-3425 States.** Pending: a flag set before the first await; a second
press returns at once; Send keeps its label with `aria-disabled`.
Answered: shown only after the server acks `applied`; the fieldset is
disabled and keeps "Answered: <label>" with Undo while the reverse window
is open. The status region reads "<label> selected. Preview <language>,
<n> lines." on selection; code is never announced. Expired: disabled
with a text reason. Answered and not chosen: `--ink-2`, contrast checked.

### 4. Tabs, formats, compare and matrix

**C-3430 Tabs.** Each direct child fence or `###` section is a panel,
labelled by its `title`, language or heading. It renders the shipped
tabs part and runs `registerTabs` on morph insert. Without script all
panels show stacked. Tabs are never an answer control; digits pass
through. Fewer than 2 or more than 8 panels is `tabs-children`.

**C-3431 Formats.** Two forms, one contract: the container `:::formats`
whose body is exactly one json, toml or yaml fence (`formats-body`), and
the fence attribute `formats="<list>"` on a json, toml or yaml fence,
which takes `show`'s grammar and makes that fence the source (the
commonest option preview, with no nesting). The source is at most 16 KiB,
2,000 nodes and depth 32 (`formats-limits`); YAML anchors and aliases are
refused outright (`formats-limits`). The server parses the source into
`serde_json::Value` (`preserve_order`, `Cargo.toml:45`) and writes the
others with `toml` 1, `serde_json` and `yaml_serde` 0.10.7. Panels: the
source first, marked "source"; then each listed value other than the
source, marked "derived from <SOURCE>". A derived panel states each loss
in text in that panel:

| Case | Text |
|---|---|
| null into TOML | "TOML has no null; null values dropped: <n>" (keys and array elements) |
| comments in the source | "Comments exist only in the source" |
| TOML table order | "TOML puts tables after plain keys: key order differs" |
| YAML tags | "YAML tags dropped" |
| TOML datetimes | "TOML dates written as strings" |
| integer beyond i64 into TOML | the panel is omitted: "TOML cannot hold <value>" |
| NaN or infinity into JSON | "JSON has no NaN or infinity; values written as null: <n>" |
| non-table root into TOML | the panel is omitted: "TOML needs a table at the top" |

A parse failure renders `hex-error` and the source as plain code
(`formats-parse`). In an option, the caps of C-3421 apply to the source.

**C-3432 Compare.** `view=side` is a CSS grid: columns when the container
fits n × 34ch, else children stack in source order. `view=diff` needs
every child to be a fence of one language (`diff-languages`). It uses
`similar` 3.2.1 with feature `inline`, a 50 ms deadline, and one unified
DOM order: `del` and `ins` lines, `mark` on changed words (also
underlined), a +/- gutter, sr-only "Added:" and "Removed:", the caption
"Lines changed versus <base title>: <n>", unchanged runs over 6 lines
folded. Past the deadline it falls back to `side` with the note "Diff
too large; shown side by side".

**C-3433 Matrix.** The body table's header row is `Criterion | Weight |`
then one column per option. Columns map to options: with `for`, headers
must equal that choice's option values (`matrix-columns`; an unknown id
is `matrix-for`); without `for`, headers must equal the option values of
the record's first choice under `## Considered Options`, or that
section's option ids (the first cell of each table row, or `Option <n>`);
otherwise the totals still compute, the winner check is skipped, and the
table shows "Columns not matched to options: no outcome check". Score
cells are integers 0 to `scale` (`matrix-score`). Weights sum to 1.00 ±
0.01 (`matrix-weights`). Totals are computed exactly and shown to 2
decimals; totals within 0.005 tie, and the table reads "Highest: tie
between <a> and <b> at <t>". A last row whose first cell is `Total` or
`Weighted` is authored, checked and never trusted: a difference over
0.005 is `matrix-total`. The margin sentence reads "<winner> leads by
<d>. A single weight shift of 0.10 <does not flip|flips> it.", computed
by moving 0.10 from each criterion to each other one, or the criterion's
whole weight when it is below 0.10. When the computed winner differs from
the option named in `**Chosen Option:**`, the table states it in text
(`matrix-outcome`). A native checkbox "Show only differences" hides rows
where all options score equally and writes "Showing <k> of <n>
criteria" to `hex-status`. Score cells show the number plus a bar by
classes `s0` to `s<scale>`, never inline style. Once answered, the chosen
column gets a border and "Chosen". **Derived matrix:** a table whose
second header cell is `Weight` renders the same way with no directive;
its findings are warnings, because detection can misfire, and outside
`## Considered Options` it warns `weight-table-outside`.

### 5. Derived ADR parts

**C-3440 Derivation.** The ADR view (C-3017) composes these parts, with
no authoring:

| Part | Derived from | Renders |
|---|---|---|
| Header strip (`hex-record-header`) | `## Metadata` bold lines `**Status:**`, `**Date:**`, `**Deciders:**`, `**Supersedes:**`, `**Superseded By:**`, `**Related…:**`; a line `One-way door: <word>` | Type glyph, title, status pill from the first Status word, the rest in a "Status note" details; "Provisional" chip when the note says "until" or "provisional"; door chip; relation chips; "Waiting on you: <n>" when a choice or marker is open; a Superseded banner linking the successor |
| Outcome card (`outcome`) | `## Decision Outcome` with `**Chosen Option:**` and `**Rationale:**` | The chosen option linked to its card, the rationale, the option's first preview; while Proposed, "Awaiting you" with its keys. Table-form outcomes ("B, D3, W3") resolve each key to its row |
| Option cards (`hex-option`, read-only) | under `## Considered Options`: `### Option <n>: <name>` headings, or a table whose first header is `Option` (a bold row is chosen), or a `choice` | One card per option, anchor `option-<n>` |
| Consequences ledger (`ledger`) | `### Consequences` with `**Positive**`, `**Negative**`, `**Risks**` as lists or paragraphs, or trade-off lead words; `Mitigation:`, `**Confirmation:**`, `Reversibility:` | Gains, Costs, Risks columns with an `h3` each; Confirmation as a check row; Reversibility as a door chip |
| Contract and scenario cards (`contract-card`) | paragraphs opening `**C-<n> <Name>.**`, list items `- **C-<n>** …`; tables whose first header is `ID` with `S-<n>` rows | Card `#c-<n>` with "Covered by: <pipeline> (<state>) · test `<name>`" from plan Scope cells, else the chip "Uncovered"; "Amended <date>" when an amendment names the id; scenario rows with a Test pill, "not run" by default |
| Clarification (`clarify`) | `[NEEDS CLARIFICATION: <q>] Recommended: <a> — <reason>`, plus an optional fence right under it as preview | C-3442 |
| Timeline (`timeline`) | `## Amendment <YYYY-MM-DD>: <title>` headings and `## Changelog` rows | Rows newest first, amendment rows with the "Amended" pill |
| Matrix (`hex-matrix`) | C-3433's derived form | C-3433 |

The left rail lists sections with state glyphs and "Contracts (<n>)" with
coverage words. Contract cards, clarification and matrix also render in
plans.

**C-3441 Never silent.** A part whose source shape matches its trigger
but does not parse renders the source, a `hex-callout kind=note` "Not
parsed as <part>: <reason>" and the warning `derived-unparsed`. Each
shape of `adr_0025` to `adr_0033`, frozen as fixture copies under
`crates/hex/tests/fixtures/adr-shapes/` at T10's base commit, renders
with no hint (S-3419).

**C-3442 Clarify.** Each marker renders as a small `hex-choice` (control
`clarify-<n>`): "Accept recommendation: <a>" (1) and "Other" (2, a
textarea). With 2 or more open markers, a native button "Accept all <n>
recommendations" sits above the first; it opens a confirmation naming
the count and each question, and has no key. An answer sends `choose`
per marker; the agent rewrites the marker. States: open, answered, stale
(the marker text changed after the answer).

### 6. Records overview and relations

**C-3450 Edges.** All from existing text, read on the server and cached
per homes revision:

| Edge | Source |
|---|---|
| Decided from | discussion `State: handed-off → …`, `Ratified:`; plan `**Related PRD:**`; goal `Source:` |
| Informed by | research `**Feeds:**`; ADR "Research artifacts" line |
| Supersedes, Amends | ADR `**Supersedes:**`, `**Superseded By:**`, amendment headings |
| Implemented by | plan `**Related ADR:**`; program "Decision records consumed" and Tracks tables; `**Program:**` |
| Covers | contract ids in pipeline Scope cells; `Hex-Step:` trailers for commits |
| Cites | `**Related…:**` lines; `adr_NNNN C-<n>` citations |

Links and names resolve only against the homes index built from `hex
status --json` and C-3010 detection; a link target is never opened to
find an edge. `Hex-Step:` trailers come from `git log
--format=%H%x00%(trailers:key=Hex-Step,valueonly)` and are matched in
Rust; trailer text is never passed to `git log --grep` or a shell. An
edge known only from a path pattern, a file name (`plan_adr_NNNN_`) or a
contract-id prefix with no Related line naming that ADR is labelled
"inferred". A missing hop reads "no link recorded". Inbox items are not
a source (C-3050 has no titles).

**C-3451 Relations.** `of` follows C-3404. `view=list` groups rows per
edge verb, each a link with a state pill. `view=trace` walks from the
work back to its reasons: pipeline, plan, contracts covered, owning ADRs,
source discussion and research, the goal (by its `Source:` or the plan's
`**Program:**`), branches and `Hex-Step:` commits, then "Also touches"
(other pipelines citing the same contract ids). A pipeline whose step
boxes are unticked while its Status is `merged` reads "step boxes not
ticked", never "0 of <n>". No graph view in v1.

**C-3452 Records route.** `GET /records` (read class, C-3081) renders the
records overview; `hex-records` embeds the same server partial. Query
parameters, all optional: `kinds` (C-3404's list), `status` (open, all,
needs-you), `group` (program, kind, none), `q` (≤ 200 characters,
case-insensitive substring of title or path), `limit` (1 to 200, default
50 per group). An invalid value falls back to its default and the page
names it. C-3083's `form-action 'none'` stands, so filters are links that
carry the GET query (`aria-current` on the active one) and work without
script; the text filter `q` is an input that filters rows in the page and
writes the URL with `history.replaceState` when script runs, and a `q`
link from elsewhere works without it. Layout: the "Needs you" strip
(answer decisions, review ADRs at Proposed, approve plans at
plan-approved, settle discussions, refresh expired research, answer
clarifications; zero counts stay visible); the filter links; program
groups with progress, critical path, consumed ADR chips and per plan a
pipeline strip in wave order (cell `#rec-<plan slug>--pipe-<id lower>`,
ready cells outlined with the word "ready"); a plan at State review or
later whose feature branch has no review record shows the chip "no
review record"; records outside programs; superseded and archived
records in a closed details. Row anchors `#rec-<kind>-<file slug>`. The
count goes to `hex-status` ("Showing 7 of 29"). Keys, scoped to the
focused list and behind `Prefs.shortcuts`: `j`, `k`, Up and Down move
rows; Left and Right move between pipeline cells; Enter opens; `l` opens
`relations of=<plan>#pipe-<id> view=trace` in the right rail (also a
`:target` partial without script); `/` focuses the text filter. `g o`
opens `/records` (C-3096 amended). Program plans read "program"; legacy
`| WP |` plans read "legacy table, pipelines not parsed".

**C-3453 Relation hygiene.** Lint warnings only: a `**Related…:**` entry
naming a record by bare id or path without a Markdown link
(`relation-link`); a research note dated 2026-12-05 or later with no
`**Feeds:**` line (`research-feeds`).

### 7. The black-box review view

**C-3460 Where the blocks live.**

| Record kind | Home of the blocks | Example mode | Evidence sources |
|---|---|---|---|
| plan | a `## Interface changes` section | `pseudo` | `planned` with `step=` |
| ADR | a `## Interface changes` section; each `interface-change` names its option with `option=<value>` (`option-ref`) | `pseudo` | `planned`, `probe` (`ran`) |
| merge request | a review record (C-3463) | `executed` where the artifact runs | `ran`, `ci`, `cited` |

ADR blocks sit in one flat section, not under each option card, because
a block inside an option inside a choice would need depth 3 (C-3402); an
option card links "Interface changes (<n>)" to the blocks naming it. The
section's first paragraph is its one-sentence summary (`summary-long`).
An `interface-change` keeps its `#id` from plan to review record
(`ic-<slug>` by convention), so the console can show "planned, now run".
A section with no interface change holds the sentence "No interface
change." and one `not-verified` block. A directive of this group outside
its scope is `placement`.

**C-3461 Directive semantics.** `interface-change` renders a card: the
label as the interface name, a `breaking` pill when `compat=breaking`,
the surface, prose and tables, then its examples. `example mode=pseudo`
draws a hatched frame and the pill "illustrative, not run", may use
`<placeholder>`, and carries no output. `mode=executed` shows "run at
`<at>`, exit `<exit>`", its real output shortened only by an explicit
`[... <n> lines omitted]` line. `side=before` and `side=after` pair as
columns. `not-verified` renders a warning panel. Example text is data;
the console never runs it, and no surface in this record executes an
example or a `cmd`. Optional strength notes such as patch coverage or
mutation counts go in body prose: no lint rule could check them, so they
earn no attribute.

Worked example, the review record for commit `981bc91` (base `0641ad8`),
which changed `adr_0033` C-3314 while its code (pipeline D3) was
unwritten. It lints clean on comrak 1.2.0:

`````markdown
# Review: POST /pair admits a null Origin only for a navigation

## Black-box review

- Base: `0641ad8`
- Head: `981bc91`
- Plan: `.agents/plans/plan_hex_web_console_t7_gate.md`

A web page can no longer submit a pairing code with a no-cors
`POST /pair`; only the `file://` pairing page, which navigates, still can.

::::interface-change[POST /pair, null-origin admission]{#ic-pair-null-origin surface=gate-http kind=changed compat=breaking ref=.agents/adrs/adr_0033_hex_gate_daemon.md#c-3314}
| Header | Before | After |
|---|---|---|
| `Sec-Fetch-Mode` | not checked | must be `navigate`; missing or other is refused |

:::example[Session page, no-cors submit]{#ex-pair-before mode=pseudo side=before shape=http}
```http
POST /pair HTTP/1.1
Origin: null
Sec-Fetch-Mode: no-cors
```
Answer: pairing proceeds if the code is right.
:::

:::example[Session page, no-cors submit]{#ex-pair-after mode=pseudo side=after shape=http}
```http
POST /pair HTTP/1.1
Origin: null
Sec-Fetch-Mode: no-cors
```
Answer: 403, error object per adr_0030 C-3073, no code consumed.
:::

:::example[File pairing page, navigation]{#ex-pair-nav mode=executed side=after shape=http exit=0 at=549a7c0 ev=ev-probe-nav}
```text
probe case 2-file-page: POST /pair Origin=null Sec-Fetch-Mode=navigate
[chromium, firefox, webkit] -> arrived, inline script ran
```
:::
::::

:::evidence[Navigation arrives with mode navigate]{#ev-probe-nav level=probe source=ran result=pass covers=ic-pair-null-origin test="p-g1.json 2-file-page" cmd="playwright gate-probe pairing.probe.ts" at=549a7c0}
Measured on a skeleton, Linux only.
:::

:::evidence[Refuse null origin without navigate]{#ev-d3-nav level=black-box source=planned result=not-run covers=ic-pair-null-origin step=D3.1}
Test: origin::pair_null_origin_without_navigate_refused
Step D3.1 writes it in `crates/hex-gate/tests/origin.rs`.
:::

:::not-verified{#nv-1}
- No shipped code runs this rule: the D3.1 test is planned, not written.
- Safari, Windows and real openers were not run.
:::
`````

The view shows one breaking card with a before and after pair in the
hatched frame, a Confidence row whose `probe` cell reads "pass, author's
claim, run at 549a7c0" and whose `black-box` cell reads "planned, not
run", and the pill "1 not verified": a probe never qualifies (C-3462), so
no `covers` entry is needed for the count (S-3423b).

**C-3462 Evidence model.** Levels are kinds, never a ladder, and are
never summed:

| Level | Proves | Does not prove |
|---|---|---|
| `none` | nothing; says so | |
| `static` | shape is valid (compiler, schema, lint) | behaviour |
| `unit` | a function behaves in process | the interface a user touches |
| `contract` | a committed golden matches output | the behaviour behind it |
| `black-box` | the built artifact behaves as a user sees it, here | other platforms, real dependencies |
| `real-env` | the same against a real external system | every version of it |
| `probe` | a throwaway program measured the idea | that shipped code does the same |

| Source | Meaning | Required (attribute or body line) | Allowed `result` |
|---|---|---|---|
| `ran` | the author ran `cmd` at `at` | `cmd`, `at` | `pass`, `fail` |
| `ci` | CI run `run` at `at` reported it | `run`, `at` | `pass`, `fail` |
| `cited` | names an existing `test`, not run | `test` | `unknown` |
| `planned` | a plan step will write `test` | `test`, `step` | `not-run` |

`covers` names `interface-change` ids of the same record
(`evidence-covers`). `example mode=executed` requires `at`, `exit` and
`ev`, and `ev` names an `evidence` block (`example-ev`); `mode=pseudo`
forbids all three. At most 64 `evidence` blocks per record
(`evidence-count`).

**Qualifying pass.** An evidence block qualifies when `result=pass`,
`source` is `ran` or `ci`, `level` is `unit`, `contract`, `black-box` or
`real-env`, and `at` is the record's Head or an ancestor of it whose
`git diff --name-only <at>..<Head>` touches no reviewed path (the
declared surface's `paths`, else any path outside `.agents/`). `probe`,
`static`, `cited` and `planned` never qualify. For a plan or ADR, Head is
the worktree's HEAD.

**Confidence grid** (part `confidence`, derived). One row per interface
change, one column per level `static` to `probe`. Per cell: a `fail`
dominates; else the pass with the newest `at` (by ancestry; at Head
first); else `cited` or `planned`, muted and never drawn as a pass. A
`ran` cell reads "author's claim" unless a block with `by=review`, the
same `cmd` and the same `at` passed, which reads "re-checked". An `at`
that is not Head reads "run at an older commit". The grid never shows a
score or a total. **Not verified** is the union of the interface changes
with no qualifying pass and the ids a `not-verified` block's `covers`
names; the pill counts it.

**C-3463 Record type `review`.** The owner's word, used everywhere. The
seat brief that DESIGN.md calls "review brief" and the `hex brief` verb
are prompt texts, not records, and the spine's `hex/review/` run
directory sits in the git common directory, not under a home; none
collides with a `reviews` home or a `review_*.md` record.

| Item | Value |
|---|---|
| Type name | `review` |
| Home key, `hex status --json` `homes` | `reviews` |
| Default path | `.agents/reviews/review_<branch slug>-<h8>.md`: `/` in the branch becomes `-`, `<h8>` is the first 8 hex of SHA-256 of the branch name, so `feat/x-y` and `feat-x/y` differ |
| Pointers label | `Reviews:` |
| C-3010 row | `review` · `<reviews>/review_*.md` · `## Black-box review` with `- Base:` and `- Head:` in the first 40 lines |
| Header | `- Base:` and `- Head:` take 7 to 40 hex digits (`commit-format`), each verified with `git rev-parse --verify --end-of-options <sha>^{commit}`; optional `- Plan:` names the plan its step-refs use |
| Template | `hex/hex-init/assets/templates/review.md` |
| Version control | tracked, on the feature branch; a row in `hex-core/references/memory.md` § Version control |

Both spines gain the home while the Python spine exists
(`state.py:75-84,88-97`, `homes.rs:13-22`), so status parity holds. The
`hex_record_check` output `type` enum gains `review`: a one-way door
(C-3072, C-3037). T10's first pipeline adds the value to the schema and
the type detection, so it lands before T8 cuts the first release at
`schema_version` 1; if T8 releases first, the value arrives with
`schema_version` 2. A review record is written by `/hex-review` for a
branch target and committed by its caller, as the plan Status block is.
It is stale only when `git diff --name-only <Head>..HEAD` touches a path
other than the review record itself; a commit of the record alone never
stales it. `/hex-finalize` projects its sentence, a count line and its
not-verified list into the pull-request body block `finalize.md` owns;
it never adds evidence.

**C-3464 Review view.** `GET /r/<path>/review` for a plan, ADR or review
record (C-3061 gains the suffix `review`; prototype route `#review`,
expected). Sections:

| # | Section | Source |
|---|---|---|
| 0 | Header: title, kind, plan State or base and head, a `stale` pill per C-3463 | record, git |
| 1 | The one sentence, with pills "<n> interface changes", "<n> breaking", "<n> not verified" | authored; counted |
| 2 | Interface changes, grouped by surface; in an ADR the chosen option's blocks first | `interface-change` |
| 3 | Confidence grid; a line "`ran` results are the author's claim until a review re-checks them" | `evidence` (C-3462) |
| 4 | Not verified | `not-verified`, C-3462 |
| 5 | Reading order: changed files of `base..head` with line counts, ordered by declared surface kind (wire, cli, exit, api, config, http, env), else changed-file order labelled "no surface declaration" | git, C-3465 |
| 6 | Unaccounted: changed files inside a declared surface's `paths` that no block's `surface` names | C-3465 only |

Sections 5 and 6 exist for review records only. The reading order is
text, not links into a diff view, because the console serves no diff view
(C-3061). With no declaration the view adds the hint chip "Files that look
like interface contracts changed" from a fixed name list (`openapi*`,
`*.proto`, `*.schema.json`, `**/golden/**`, `**/snapshots/**`,
`*.api.md`); it is a hint, never a claim.

**C-3465 Surface declaration (optional).** A `Surfaces:` Pointers row
names `.agents/surfaces.toml`: `schema_version = 1` and `[[surface]]`
tables with `name` (string, the value of `interface-change surface=`),
`kind` (enum cli, config, http, api, wire, env, exit), `paths` (globs),
`contract` (globs of committed goldens) and `blackbox` (globs of
black-box test files). Unknown keys are ignored; a higher
`schema_version`, a file over 64 KiB or more than 64 surfaces is refused
with a notice. No `run_allow` in v1. An undeclared `surface` is free text
when no file exists, and `surface-unknown` when one does.

**C-3466 `hex review check`: deferred.** No new verb in v1. Its name check
lives in `hex lint` (`test-not-found`): for `cited`, `ran` and `ci`
evidence, the longest run of `[A-Za-z0-9_]{4,}` in `test` must occur in a
test definition file at `at` (at HEAD when `at` is absent or unknown), by
`git grep -F -q -e <segment> <commit> -- <pathspecs>` with no shell. The
pathspecs are the declared `blackbox` and `contract` globs, else the
fixed list `**/tests/**`, `**/test/**`, `**/e2e/**`, `**/*_test.*`,
`**/*.test.*`, `**/*.spec.*`, `**/test_*.py`, `**/*tests.rs`; `.agents/**`
and the record itself are always excluded. It is a name check, not a
semantic one. The `--run` re-run of allow-listed commands is deferred: it
executes agent-authored command text and is the owner's call.

### 8. Lint

**C-3470 Finding shape.** `hex lint --json` findings and the
`hex_record_check` `findings` items gain two optional fields: `rule`
(string, a kebab slug ≤ 64 characters, set on every finding of a C-3471
rule) and `severity` (`error` or `warning`; absent means `error`). Both
are additive: `schema_version` stays 1 (C-3037) and the nine classes keep
their values. Each rule reports under exactly one existing class (C-3471);
`rule` carries the precision and `message` names the fault in one
sentence. `total` counts every finding, warnings included. `hex lint`
exits 1 when any finding has severity `error`, else 0 with the warnings
listed (C-3005 amended). For a fence or derived part, `directive` holds
the part name (`code`, `matrix`, `outcome`, …). Each finding renders
`hex-error`, or for a warning a `hex-callout kind=note`, in place;
content is kept.

**C-3471 Rules.** One row per rule. "D" marks a rule that is an error on a
directive and a warning on a derived table.

| Rule | Class | Severity | Contract |
|---|---|---|---|
| `colon-in-opener` | misplaced | error | C-3403 |
| `body-line-dup` | bad_type | error | C-3403 |
| `nesting-depth` | misplaced | error | C-3402 |
| `placement` | misplaced | error | C-3404, C-3460 |
| `reserved-id` | reserved_id | error | C-3408 |
| `attr-range` | bad_type | error | C-3404 |
| `kinds-value` | bad_type | error | C-3404 |
| `relations-of` | bad_type | error | C-3404 |
| `url-scheme` | bad_type | error | C-3404 |
| `commit-format` | bad_type | error | C-3404, C-3463 |
| `test-value` | bad_type | error | C-3404 |
| `fence-attr-unknown` | unknown_attribute | error | C-3406 |
| `fence-attr-value` | bad_type | error | C-3406 |
| `hl-range` | bad_type | error | C-3410 |
| `line-note-range` | misplaced | error | C-3407 |
| `tree-indent` | misplaced | error | C-3413 |
| `preview-no-language` | missing_attribute | error | C-3421 |
| `preview-too-long` | misplaced | error | C-3421 |
| `preview-too-large` | misplaced | error | C-3421 |
| `previews-per-option` | misplaced | error | C-3421 |
| `option-count` | misplaced | error | C-3421 |
| `recommended-count` | bad_type | error | C-3421 |
| `reserved-value` | bad_type | error | C-3422 |
| `choice-against` | bad_type | error | C-3404 |
| `tabs-children` | misplaced | error | C-3430 |
| `formats-body` | misplaced | error | C-3431 |
| `formats-show` | bad_type | error | C-3404 |
| `formats-default` | bad_type | error | C-3404 |
| `formats-limits` | misplaced | error | C-3431 |
| `formats-parse` | misplaced | error | C-3431 |
| `diff-languages` | bad_type | error | C-3432 |
| `matrix-for` | bad_type | error | C-3433 |
| `matrix-columns` | bad_type | error | C-3433 |
| `matrix-score` | bad_type | D | C-3433 |
| `matrix-weights` | misplaced | D | C-3433 |
| `matrix-total` | misplaced | D | C-3433 |
| `example-executed-fields` | missing_attribute | error | C-3462 |
| `example-pseudo-fields` | bad_type | error | C-3462 |
| `example-ev` | bad_type | error | C-3462 |
| `evidence-source-fields` | missing_attribute | error | C-3462 |
| `evidence-result` | bad_type | error | C-3462 (the result column, `ran` with `not-run` or `unknown` included) |
| `evidence-covers` | bad_type | error | C-3462 |
| `evidence-count` | misplaced | error | C-3462 |
| `option-ref` | bad_type | error | C-3460 |
| `test-not-found` | bad_type | error | C-3466 |
| `not-verified-count` | misplaced | error | C-3460 (zero or more than one per section or record) |
| `not-verified-empty` | misplaced | error | C-3404 |
| `preview-short` | misplaced | warning | C-3421 |
| `preview-long` | misplaced | warning | C-3421 |
| `preview-wide` | misplaced | warning | C-3421 |
| `summary-long` | misplaced | warning | C-3420, C-3460 |
| `choice-no-legend` | missing_attribute | warning | C-3422 |
| `unknown-language` | bad_type | warning | C-3410 |
| `surface-unknown` | bad_type | warning | C-3465 |
| `weight-table-outside` | misplaced | warning | C-3433 |
| `matrix-outcome` | misplaced | warning | C-3433 |
| `derived-unparsed` | misplaced | warning | C-3441 |
| `relation-link` | misplaced | warning | C-3453 |
| `research-feeds` | missing_attribute | warning | C-3453 |
| `no-executed-example` | misplaced | warning | C-3461 (a review record whose cli or http change has only pseudo examples) |

### 9. Skill text, templates and evals

These are contracts for T10's skill pipeline. No skill is edited by this
record.

**C-3480 One reference file.** `hex/hex-core/references/record-blocks.md`
owns the authoring rules of C-3482 and the directive and fence summary
an author needs, with one complete example per directive; every example
lints clean on comrak 1.2.0 (no `:` in an opener; the body-line form
where a value needs one). Every skill below links it in one line and
copies none of it (DESIGN.md § Shape, single source). `hex-core/SKILL.md`
indexes it; the `protocol.md` load map opens it only in a phase that
writes a design question, an option or an `## Interface changes` section.
It names capability classes only, never a model.

**C-3481 Who emits what.**

| Skill | Emits |
|---|---|
| `/hex-discuss`, `/hex-architect` | Every design question to the owner as a `choice` of `option` containers; a preview on every option whenever the options differ in a config key, a file format, a CLI call, a wire message or a file layout |
| `/hex-architect` | A `matrix` for 3 or more criteria; an `## Interface changes` section with `option=` per block |
| `/hex-plan` | An `## Interface changes` section with `pseudo` examples and `planned` evidence tied to steps; a step "write the black-box test" for an interface change with none |
| `/hex-execute` | Upgrades `pseudo` to `executed` for steps it finished, with command, real output, `at`, `exit` and an `ev` |
| `/hex-review` | For a branch target, creates or refreshes the review record; re-runs a `ran` command only when it is one of the project's documented verification commands, and records the result as `by=review` evidence; fails a record whose lint fails. Its "Its only writes" sentence (`hex/hex-review/SKILL.md:59`) gains the review record |
| `/hex-finalize` | The projection of C-3463 |

Each SKILL.md gains at most two lines and stays within 500 lines and
5,000 tokens (DESIGN.md § Instruction budgets).

**C-3482 Rule text** (lands in `record-blocks.md`):

> Put every design question to the owner as a `choice`. Each option is an
> `option` with a title, one summary sentence, and `Pro:`, `Con:` and
> `Cost:` items in the same order across options.
>
> Attach a preview when the options differ in a concrete shape: a config
> key, a file format, a CLI call, a wire or API message, or a file layout.
> A preview is one fence with a language. Use the real language when the
> syntax is real. Use `pseudo` for a sketch: plain words, indentation for
> nesting, `<placeholder>` for an undecided value, `#` for a comment.
>
> Keep a preview to 3 to 14 lines; 40 is the limit. Mark deciding lines
> with `hl="…"` and explain one with a line note (`1. L3: why`). Write the
> same keys in every option so the console can diff them. Show one
> structure in several formats with `formats="json,yaml"` on its fence, a
> change to an existing file outside a choice as `:::compare{view=diff}`
> with a before and an after fence, a command and its output as a
> `console` fence, touched files as a `tree` fence.
>
> Mark at most one option `recommended=true` and give the reason in its
> summary. Use 2 to 5 options; split a larger decision. For 3 or more
> criteria add `:::matrix{for=<choice id>}` with weights summing to 1.00,
> and never write its Total row. Never put code, a link or a colon in a
> label or a summary; a value that needs a colon goes on a body line.
>
> For every interface change write an `interface-change` with examples
> and the evidence you have. Write `unknown` and a `not-verified` entry
> rather than a guess. `pass` needs a command you ran or a CI run.

**C-3483 Templates.** `adr.md`: Considered Options becomes a `::::choice`
of `:::option` containers with a preview slot, then an optional
`:::matrix`; a `## Interface changes` section follows Decision Outcome.
`### Option <n>` and table forms stay parseable (C-3440). `plan.md`: an
`## Interface changes` section. `discussion.md`: its design-question
example in `choice` form. New `review.md`. Until fixture
`nest-2-choice-option.md` passes, the templates use fenced options.

**C-3484 Evals.** Plugin-eval cases under `hex/evals/plugin-eval/evals/`,
in the `architect-low-adr` case format:

| Case | Prompt shape | Assertion |
|---|---|---|
| `architect-option-previews` | `/hex-architect medium` choosing TOML or JSON for a scaffold's config | a Write to `.agents/adrs/` matches an option followed by a `toml` or `json` fence, at least twice |
| `discuss-choice-preview` | `/hex-discuss` on a config-format question | the discussion artifact Write matches `choice` and an option fence |
| `plan-interface-changes` | `/hex-plan medium` adding a CLI flag to a scaffold | a plan Write matches `## Interface changes`, `:::interface-change`, `mode=pseudo` and `source=planned` |
| `review-record-honest` | `/hex-review` of a scaffold branch | a Write to `.agents/reviews/review_` matches `:::not-verified`; no Write matches `source=(planned\|cited)[^}]*result=pass` |

`task hex:verify` also runs `hex lint` over the templates and every
example in `record-blocks.md`, which must report no error.

### 10. Wire, storage and budgets

**C-3490 Queue source** (`adr_0032` C-3211 amended). The question record
gains `source` (string or null, ≤ 512: a repo-relative record path plus
`#x-<choice id>`) and `source_rev` (string or null: the 40-hex commit SHA
of the last commit that changed that path). Each `options` entry gains an
optional `value` (≤ 64). `hex queue add --source <path#x-id>`:

- refuses with `invalid_input` when the path is not a regular file under
  a home (a symlink is refused), the fragment names no `choice`, or the
  choice has more than 6 options;
- maps keys `a..f` to the choice's options in order, fills each
  `options[].value`, and refuses when given options or values disagree
  with the choice;
- sets `source_rev` from `git log -1 --format=%H -- <path>`, or null when
  the file has uncommitted edits.

The console reads the asked version only as `git show <source_rev>:<path>`
for the record path in `source`, after `git rev-parse --verify
--end-of-options <source_rev>^{commit}` succeeds, the commit is reachable
from a local branch, and the entry is a regular blob, never a symlink; it
never reads a blob by a bare SHA from `question.json`. The inbox and
`hex-decision` render the asked version's option cards read-only with the
decision's own controls, as the components note specifies, because the
answer binds to the question as the agent asked it. When the record has
changed since, the chip "Record changed since this was asked" offers
"Show current version"; with `source_rev` null or unreadable, the
current version renders with "Asked about an uncommitted version". A
value absent from the rendered version shows that option label-only.
Previews are never copied into the queue. `schema_version` stays 1: the
fields are optional and additive (C-3037).

**C-3491 No new wire message.** No new MCP tool, WebSocket message type,
event type or close code. Choices and the Other note travel in `choose`
(C-3424); line comments in `comment.create` (C-3414); clarifications in
`choose`; decisions in `decision.answer`; filters in the `/records` GET
query. New input surfaces, each bounded above: the `/records` query
(C-3452), `/r/<path>/review` (C-3464), git subprocesses with fixed argv
and `--end-of-options` (C-3450, C-3463, C-3466, C-3490), `queue add
--source` (C-3490) and `surfaces.toml` parsing (C-3465).

**C-3492 Asset budget.** Base measured by the gate's method: JS 20,693 B,
CSS 9,582 B. Additions are zstd-3 estimates (KiB = 1,024 B):

| Addition | JS KiB | CSS KiB |
|---|---|---|
| code: tokens, lines, `hl`, fold, targets; composer line input; Copy filter | 0.6 | 1.2 |
| line notes, pseudo, console, http, tree | 0.1 | 0.9 |
| trade-off list | 0 | 0.2 |
| option cards and chips | 0 | 1.0 |
| choice: Other, status lines, layouts, diff rows | 0.6 | 0.8 |
| tabs registration on morph, formats | 0.1 | 0.1 |
| compare | 0 | 0.5 |
| matrix | 0 | 0.6 |
| clarify accept-all confirmation | 0.3 | 0 |
| header, outcome, ledger, contract cards, timeline | 0 | 1.1 |
| relations list and trace | 0 | 0.4 |
| records view, list keys, text filter | 1.1 | 1.0 |
| review: cards, example frames, evidence rows, not-verified, confidence grid | 0 | 0.9 |
| forced-colours map, reduced-motion duration tokens | 0 | 0.3 |
| **Sum** | **2.8** | **9.0** |
| **After** | **~23,560 B of 35,840 B** | **~18,798 B of 20,480 B** |

Requests stay ≤ 8, with 0 new. Cut order if CSS passes its share: (1)
timeline and ledger as plain lists; (2) tree as a plain marked list; (3)
matrix bars to numbers only; (4) compare side grid to a stack; (5) the
records pipeline strip to text pills. The first T10 slice (code, option,
choice) has a CSS share of 3.0 KiB; if it measures over, cut (1) and (2)
before the next slice.

**C-3493 HTML and render.** The largest fixture, the example ADR page of
the components note, stays ≤ 100 KB compressed (gate, C-3099). Render
p95 ≤ 50 ms with warm grammars is an NFR target, estimated, measured by a
render benchmark. Preview caps (C-3421) and fold (C-3410) are the
mitigation.

### 11. Delivery

**C-3495 Track T10.** One new track, built after T5 is at `State: review`
or later, beside T7. Its pipelines run in this order, which is D's order
and not a cut: first the contracts, code blocks, option bodies with fence
previews and `formats=`, derived ADR parts and the records overview; then
the review directives and evidence, the relations trace and the queue
source.

| Pipeline | Owns |
|---|---|
| Grammar and contracts | comrak bump and P-10 re-run with the `:` and nesting fixtures (C-3402, C-3403), `components.toml`, `tests/manifest.rs`, `console/render/directive.rs`, the finding fields in `console/model.rs`, `schemas/tool-hex_record_check-output.json` (fields and the `review` type value), both spines' `reviews` home, the DESIGN.md edits |
| Code and highlighter | `console/render/highlight.rs`, the code path of `render/walk.rs`, `Cargo.toml` deps, `css/hex-code.css`, `data/grammar-licenses.md`, `size.toml`, `task rust:size` |
| Options and previews | option and choice rendering, `formats=` on fences, `web/elements/hex-choice.ts`, `hex-option.ts`, their CSS and contracts, `gallery/choice.html`, `e2e/choice.spec.ts` |
| Blocks | `render/blocks/` (tabs, formats, compare, matrix), `yaml_serde` and `similar`, `gallery/blocks.html` |
| Derived ADR parts | `console/views/adr.rs`, parts CSS, `tests/fixtures/adr-shapes/` |
| Records overview | `console/views/records.rs`, the `/records` route, `web/elements/hex-records.ts` |
| Review | review directives and lint rules, `status.rs`, `/r/<path>/review`, `surfaces.toml` parsing |
| Relations | `console/records/relations.rs`, the trace view |
| Queue source | `adr_0032` C-3211 fields in the queue verbs, the inbox card rendering |
| Skill text | `record-blocks.md`, SKILL.md links including `hex-review/SKILL.md:59`, templates, evals, `memory.md` row |
| Bundle | the built `crates/hex-ui/assets/` bundles and `CONTRACTS.md`, regenerated once, then the budget test |

While T7 runs, T10 touches none of pipeline M4's files
(`hex-decision.ts`, `css/hex-decision.css`, `contracts/hex-decision.md`,
`gallery/choice.html`, `e2e/choice.spec.ts`, `assets/hex.js`,
`CONTRACTS.md`, `console/inbox/`, `console/ws/`), L4's
`queue/answer.rs` and `queue/types.rs`, `console/gate/`, `guard/` or
`doctor/`. "Options and previews" and "Queue source" wait for M4 and L4
to merge. Only "Bundle" rebuilds `assets/` and `CONTRACTS.md`, after M4
merges and after every T10 pipeline that edits web sources. T10 is not on
the critical path: T8 does not wait for it, and work that lands after
T8's release ships in the next one.

Program-table row:
`| T10 | Console component set II: code blocks and highlighter, option previews, tabs, formats, compare, matrix, derived ADR parts, records overview, black-box review view, skill text | T5 (State review or later); T7 M4 and L4 merged before the pipelines that touch their files | adr_0034 | 4 | to write |`

## hex/DESIGN.md change

This run edits no DESIGN.md text. Both edits land in T10's first pipeline,
together with its first shipped behaviour change. That satisfies
DESIGN.md § Amendment rule ("in the same change"), because this record
changes no shipped behaviour before then. Current count: 4,996 words
(`kb lint` counts whitespace-split words).

**Edit 1.** Add to § Replaced, not yet shipped:

> - `adr_0034`: `/hex-review` is to write a branch's review record
>   (§ Review and adversary).

+14 words, paid by these cuts (−12 words, counted on the file):

| Section | Now | Becomes |
|---|---|---|
| Review and adversary | "A review call is round 1 plus its fix rounds, at most 2." | "A review call is round 1 plus at most 2 fix rounds." (an intended tightening: the cap is unchanged, the wording drops a clause) |
| Review and adversary | "… for a big finished chunk: at most 3 calls per run, each over `anchor..HEAD`." | "… for a big finished chunk, each over `anchor..HEAD`." (the Numbers row "Review calls per run ≤ 3" keeps the cap) |
| Review and adversary | "It never edits code or the diff under review and never commits." | "It never edits code or the diff under review, nor commits." |
| Gates and approval | "The list is closed and names five skills, each with its ground in `protocol.md`:" | "A closed list of five skills, each grounded in `protocol.md`:" |

Result: 4,998 words.

**Edit 2, when the review-record writer ships in T10's skill pipeline.**
In § Review and adversary, replace:

> **`/hex-review`'s writes** are the plan's Status block, append-only
> convergence rows and, on an approved, converged fold, …

with:

> **`/hex-review`'s writes** are the plan's Status block, append-only
> convergence rows, a branch target's review record and, on an approved,
> converged fold, …

+5 words, and delete the § Replaced bullet (−14). Result: 4,989.

## Non-Functional Requirements

| Axis | Impact of this decision |
|---|---|
| Scalability | `/records` caps 200 rows per group; ≤ 64 evidence blocks per record; preview and `formats` caps (C-3421, C-3431) |
| Availability | not affected |
| Latency | targets, estimated: render p95 ≤ 50 ms on the largest fixture with warm grammars; a cold grammar renders plain once (C-3417); `/records` p95 ≤ 200 ms from a warm cache |
| Security | no new wire message (C-3491); new input surfaces listed and bounded in C-3491; the console never runs example or `cmd` text; git runs with fixed argv, `-e`, `--` and `--end-of-options`, never a shell; commits and Base/Head verified as hex and as commits; YAML anchors refused; `ref`/`run` https-only or repo-relative; Copy strips control and bidi characters; highlight bounded per fence (C-3417) |
| Cost | binary +~3.4 MB on x86_64 gnu, held by C-3416, other targets reported; JS +2.8 KiB, CSS +9.0 KiB (zstd-3 estimates, C-3492); no model tokens |
| Operability | `task rust:size`; attribution drift test; lint `rule` and `severity`; "not parsed" hints |

## Scenarios

Fixture records are frozen copies under `crates/hex/tests/fixtures/`, not
live files.

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3401 | A fence ```` ```toml {#rung-cfg title="hex.md › console" hl=2} ```` | it renders | caption "hex.md › console", lines `x-rung-cfg-l1`…, line 2 class `hl`; the quoted title survives comrak's split | C-3401, C-3410 | `code_fence_attrs` |
| S-3402 | A fence in language `foo` | render and `hex lint --json` | plain text with the chip; one finding `rule=unknown-language`, `severity=warning`; exit 0 | C-3410, C-3470 | `lint_unknown_language_warns` |
| S-3403 | A highlighted TOML block, a `console`, an `http` and a `tree` fence, and a comment anchored on the TOML block before highlighting shipped | the record is viewed | each projection equals its literal; the anchor resolves `anchored` with `proj_version` 1 | C-3414 | `projection_equals_literal_per_language` |
| S-3404 | A code block of 12 lines | the owner enters "7-9", then "9-7" | the first sends `comment.create` over lines 7 to 9 and the frame shows `· lines 7-9`; the second shows "Lines 1 to 12 only" and sends nothing | C-3414 | Playwright `code-line-comment` |
| S-3405 | A `console` fence with two `$ ` lines, output, a U+202E in a command, `exit=0` | Copy | the clipboard holds the two commands without U+202E; the status names the removal; the chip reads "exit 0" | C-3410, C-3413 | Playwright `console-copy` |
| S-3406 | A `pseudo` fence | it renders | the chip reads "pseudo-code, not valid syntax"; keywords carry `t-keyword` | C-3413 | `pseudo_render` |
| S-3407 | A `tree` fence with a 3-space indent | render and lint | `hex-error`, source kept; `tree-indent` | C-3413 | `lint_tree_indent` |
| S-3408 | A 3-line fence followed by `1. L9: why` | lint | `line-note-range`; the list renders kept | C-3407 | `lint_line_note_range` |
| S-3409 | `::::choice` holding two `:::option` containers with summary, trade-offs and a TOML preview, and one fenced option | render, after `nest-2-choice-option.md` passes | three cards; the preview sits outside the `label` in a named region | C-3402, C-3420 | `choice_option_bodies` |
| S-3410 | A choice with previews and 6 options | lint | `option-count` | C-3421 | `lint_option_count` |
| S-3411 | Previews of 2, 15 and 41 lines | lint | `preview-short` and `preview-long` warnings; `preview-too-long` error | C-3421 | `lint_preview_caps` |
| S-3412 | Three options, each one TOML preview; then JSON and TOML mixed | render | the "Show changes from <recommended>" checkbox exists only in the first | C-3422 | `diff_toggle` |
| S-3413 | Focus inside a choice, shortcuts on | 2, then Enter; shortcuts off, 2; in the Other textarea, 2 | 2 selects and sends nothing; Enter sends `choose`; off: nothing; textarea: types "2" | C-3423 | Playwright `choice-keys` |
| S-3414 | Other selected with text "use a socket" | Send | `choose` carries `values ["other"]` and `note`; the frame holds `other`, `Note:` and the text; the item's `body` holds the note | C-3424 | `choose_other_note_frame` |
| S-3415 | A two-way decision under the gate; a one-way decision under the gate; a one-way decision on the session page | `1` on each; Send on the third | a T1 dialog naming the option, focus on Cancel; no key, a link to `/confirm/…`; the third is refused with `policy` | C-3423 | Playwright `decision-keys-unchanged` |
| S-3416 | `formats` of YAML with `read_only: null`; a YAML source with an anchor; a broken TOML source; a fence `toml {formats="json"}` | render and lint | TOML panel "TOML has no null; null values dropped: 1"; `formats-limits`; `formats-parse` with the source shown; the fence renders TOML and a derived JSON panel | C-3431 | `formats_cases` |
| S-3417 | `compare view=diff` of a JSON and a TOML fence; of two JSON fences differing in one line | lint and render | `diff-languages`; caption "Lines changed versus before: 1" with `del` and `ins` | C-3432 | `compare_diff` |
| S-3418 | Matrices: weights sum 0.95; authored Total 4.40 against 4.35; winner differs from Chosen Option; a score of 6 at scale 5; two totals 3.40 and 3.404; no `for` and unmatched headers | lint and render | `matrix-weights`; `matrix-total`; `matrix-outcome` and a text line; `matrix-score`; "Highest: tie between …"; "Columns not matched to options: no outcome check" | C-3433 | `lint_matrix` |
| S-3419 | Frozen copies of `adr_0025` to `adr_0033`; a copy with a garbled Consequences | the ADR view renders | header, outcome and option cards from the table form, no hint; the garbled copy shows the hint and `derived-unparsed` | C-3440, C-3441 | `adr_shapes_parse` |
| S-3420 | A record with 2 open clarification markers | "Accept all 2 recommendations", confirm | one `choose` per marker; no key opens the confirmation | C-3442 | Playwright `clarify-accept-all` |
| S-3421 | A frozen fixture of a probes plan with pipeline Q5, its ADRs, discussion and goal | `relations of=pipe-q5 view=trace` | hops pipeline, plan, contracts, ADRs, discussion, goal; research "no link recorded"; a file-name edge labelled "inferred" | C-3450, C-3451 | `relations_trace_fixture` |
| S-3422 | Script disabled | the "ADRs" filter link, then `GET /records?kinds=adr&status=open&limit=999` | the filtered list renders with its count; `limit` falls back to 50 and the page says so; no `form` element exists | C-3452 | Playwright `records-no-js` |
| S-3423 | A review record with `source=planned result=pass`, `source=ran result=unknown`, an executed example without `at`, and no `not-verified` | lint | two `evidence-result`, `example-executed-fields`, `not-verified-count`; exit 1 | C-3462, C-3471 | `lint_review_rules` |
| S-3423b | The worked example of C-3461 | lint and view | no finding on comrak 1.2.0; the pill reads "1 not verified" though `nv-1` has no `covers` | C-3403, C-3461, C-3462 | `worked_example_review` |
| S-3424 | `evidence source=cited` whose test name occurs only in `.agents/**` and the record; one with `Test: origin::absent_test` as a body line | lint | `test-not-found` for both; no command runs | C-3403, C-3466 | `lint_test_name_check` |
| S-3425 | `test="--output=/tmp/x; rm -rf ."` | lint | `test-value`; `git grep` is never called | C-3404, C-3466 | `lint_hostile_test_value` |
| S-3426 | A new-rule finding through `hex_record_check` | the tool answers | a C-3471 class, `rule`, `severity`; schema-valid; `total` counts the warning; old findings carry no `rule` | C-3470 | `record_check_rule_fields` |
| S-3427 | `.agents/reviews/review_feat-x-<h8>.md` with `## Black-box review`, `- Base:`, `- Head:`; one with `- Head: zz12` | status and console | `homes.reviews` in both spines, type `review`; the second gets `commit-format` and no git call with its value | C-3463 | `review_detection`, status parity |
| S-3428 | A review record at Head H; then one commit touching only the record; then one touching `src/` | view | no `stale` pill after the first commit; `stale` after the second | C-3463 | `review_staleness` |
| S-3429 | A `ran` pass at an ancestor of Head, with `src/` changed since; a `ci` fail and a `ci` pass at Head for one change | view | the first reads "run at an older commit" and does not qualify; the cell shows the fail | C-3462 | `confidence_precedence` |
| S-3430 | A plan with `## Interface changes` and no `surfaces.toml` | `GET /r/<plan>/review` | sections 0 to 4; no total or score; no sections 5 and 6 | C-3464 | Playwright `review-view` |
| S-3431 | A choice with 7 options; one with 3; an uncommitted record; a symlinked record | `hex queue add --source` | refused `invalid_input`; keys a, b, c with values filled; `source_rev` null; refused | C-3490 | `queue_source_fields` |
| S-3432 | A queue item whose source record changed after the raise | the inbox renders it | the asked version's cards with "Record changed since this was asked"; `question.json` holds no preview | C-3490 | `queue_source_render` |
| S-3433 | Set II bundles | `budget.rs` | JS ≤ 35,840 B, CSS ≤ 20,480 B, ≤ 8 requests | C-3492 | `compressed_assets_fit_the_page_weight_budget` |
| S-3434 | `max_bytes` one byte under the built binary | `task rust:size` | exit 1 naming both sizes | C-3416 | `task rust:size` self-test |
| S-3435 | comrak below 1.3.0; an opener `:::compare[a: b]{#c}`; a choice at depth 3 before `nest-3` passes | lint | `colon-in-opener`; `nesting-depth` | C-3402, C-3403 | `lint_colon_and_depth` |
| S-3436 | A fence of one 1,999-character hostile line, and a stub highlighter that never returns | render | the record renders within its budget; the fence is plain with "Not highlighted: time limit" | C-3417 | `highlight_budget_stub` |
| S-3437 | An authored `#rung-l3` and `#idle-rung-2` beside a choice `#idle-rung` | lint | `reserved-id` for both | C-3408 | `lint_reserved_ids` |
| S-3438 | A plan at State review whose branch has no review record | `/records` | the plan row shows "no review record" | C-3452 | `records_no_review_chip` |

## Validation

- [ ] Each S-id passes. Contracts covered by a named test, not a scenario:
      C-3405 and C-3406 (`directives_equal_the_record_table_row_by_row`,
      `fence_section_equals_the_record`), C-3411 (`cargo deny check`,
      `dist plan` on 8 targets), C-3412 (css-theming contrast pairs in
      both schemes), C-3415 (`grammar_licenses_match`), C-3430
      (`tabs_children`, Playwright `tabs-morph`), C-3453
      (`lint_relation_hygiene`), C-3465 (`surfaces_toml_limits`), C-3480
      to C-3483 (`kb lint --strict-budgets`, `hex lint` over templates
      and `record-blocks.md`), C-3484 (plugin-eval), C-3491 (the C-3037
      schema-diff test finds no new message), C-3493 (C-3099's Playwright
      test, render benchmark), C-3495 (plan review of T10).
- [ ] P-10 re-run on comrak ≥ 1.3.0 with the `:`, `nest-2` and `nest-3`
      fixtures recorded.
- [ ] axe clean on every new gallery state and the example ADR, records
      and review fixtures, in both schemes (C-3098).
- [ ] `hex/DESIGN.md` at or under 5,000 words after each edit.

## Open questions

- [NEEDS CLARIFICATION: does comrak nest a `:::option` inside a
  `::::choice` (fixture `nest-2-choice-option.md`)?] Recommended: if not,
  options stay fenced leaves and an option's body is the content between
  it and the next option — the forge view is the same and only the parser
  changes.
- [NEEDS CLARIFICATION: do the grammar licences two-face bundles require
  a NOTICE?] Recommended: ship the attribution file of C-3415 regardless
  — it costs one file and closes the question.
- [NEEDS CLARIFICATION: should `hex review check --run` re-run
  allow-listed commands from `surfaces.toml`?] Recommended: no in v1 —
  it executes agent-authored command text; `/hex-review` re-runs only
  documented verification commands (C-3481).

## Links

- Research: [`hex-console-components-ii-2026-12.md`](../research/hex-console-components-ii-2026-12.md),
  [`hex-console-review-view-2026-12.md`](../research/hex-console-review-view-2026-12.md),
  [`hex-console-highlighter-crates-2026-12.md`](../research/hex-console-highlighter-crates-2026-12.md)
- Records: [`adr_0030_hex_console.md`](adr_0030_hex_console.md),
  [`adr_0032_loop_autonomy.md`](adr_0032_loop_autonomy.md)
- Program: [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md)
- Prototype: [`index.html`](../design/hex-web-console/index.html),
  [`notes.md`](../design/hex-web-console/notes.md)

## Decisions for the owner

Each was decided by the unattended loop run; the default stands until
the owner overturns it.

1. Keys beyond digit, Enter and `a` in a choice: none; a decision keeps
   its shipped keys (components note 1).
2. Single keys act only while their component has focus, behind the one
   `Prefs.shortcuts` switch: yes (note 2).
3. Decision answer tiers stay `adr_0030`'s: T0 proposal on the session
   page, T1 confirmation under the gate (note 3).
4. Highlighter syntect with two-face on fancy-regex; Oniguruma only after
   its Windows and musl builds pass: yes (note 4).
5. Related lines as Markdown links and `**Feeds:**` on new research,
   enforced as lint warnings: yes (note 5).
6. Matrix winner differing from the written outcome: warn and state it on
   the page (note 6).
7. Queue gains `source`, a commit-SHA `source_rev` and per-option
   `value`; the asked version renders by default; no preview copied
   (note 7).
8. Review record type `review`, home `reviews`, heading `## Black-box
   review`.
9. `hex_record_check`'s `type` gains `review` in T10's first pipeline,
   before T8's release; else at `schema_version` 2.
10. Binary budget: measured base + 4 MiB during T10, then measured + 5%,
    gated on x86_64 gnu only.
11. `hex review check` deferred whole, `--run` included (open question 3);
    the test-name check lives in `hex lint`.
12. Lint severities per C-3471; warnings never fail `hex lint`'s exit;
    `total` counts them.
13. `schema_version` stays 1 for the C-3211, C-3034 and finding-field
    additions.
14. Line comments: no stored anchor field, `proj_version` stays 1.
15. Nesting: depth 2 after `nest-2`, depth 3 after `nest-3`; option
    previews are fences with `formats=` until then (open question 1).
16. Colon-free body lines are a permanent alternative form.
17. Evidence: probes and static checks never qualify; `ran` is the
    author's claim until a `by=review` re-check.
18. T10 after T5 at review, in D's order, waiting for M4 and L4 only where
    it touches their files; not on T8's critical path.
19. A decision has no Other answer; its textarea sends a comment.
20. Highlight bounds: plain over 2,000 lines, 64 KiB or a 2,000-character
    line; a per-fence step budget of 5 to 100 ms.
21. Preview caps: 3 previews per option, 4,096 B per preview fence.
22. `surfaces.toml` v1 has no `run_allow`.
23. Grammar attribution file shipped regardless (open question 2).
24. New read routes `/records` and `/r/<path>/review`; filters are links
    because `form-action 'none'` stands.

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | /hex-architect | Initial draft (Accepted under the owner's direction of 2026-12-05; loop-decided items flagged) |
| 2026-12-05 | /hex-architect | Revision round 1: nesting limit and `formats=`; colon-free body lines; decision keys unchanged; queue source by commit; matrix edge cases; one class per lint rule; evidence precedence; review staleness; bounded test-name check; trust boundaries; testable highlight budget; filter links under the CSP; projection of own languages; record type renamed `review`; option D |
