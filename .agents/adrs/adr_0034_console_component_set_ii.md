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
C-3002, C-3003, C-3005, C-3006, C-3010, C-3012, C-3017, C-3021, C-3022, C-3023, C-3024, C-3034, C-3050, C-3057,
C-3061, C-3072 (`hex_record_check`), C-3081, C-3096, C-3097 and C-3099;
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

**C-3404 Directive set II.** (Amended: § Amendment 2026-12-05: ADR view II.) 19 directives. Rows 1 to 9 are C-3003's;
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

**C-3405 Manifest rows.** (Amended: both § Amendment 2026-12-05 sections, ADR view II and comment on any content.) T10 edits `crates/hex-ui/components.toml` and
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
| `mermaid` | `id` and `title` only (the diagram's id and caption); `render` and `desc` added by the console diagrams amendment |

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
- **Trade-off lists.** (Amended: § Amendment 2026-12-05: ADR view II.) A list whose items all start `Pro:`, `Con:`,
  `Cost:`, `Risk:` or `Neutral:` renders as part `trade-offs`: a glyph plus
  the word, in authored order. In the derived ADR view only, MADR's
  `Good, because`, `Bad, because` and `Neutral, because` are aliases. An
  unknown lead word keeps the list plain.

**C-3408 Reserved ids.** (Amended: both § Amendment 2026-12-05 sections, ADR view II and comment on any content.) Derived ids follow C-3012 as amended. An authored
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

**C-3413 Own languages.** (`mermaid` joins, console diagrams amendment.) (Erratum 2026-12-07, item 5: console fold built, tree path links not.)

| Language | Behaviour |
|---|---|
| `pseudo` | A Rust tokenizer of fixed keywords (`on`, `if`, `else`, `for`, `each`, `when`, `wait`, `until`, `loop`, `call`, `return`, `exit`), strings, numbers, `#` and `//` comments, `<placeholder>`, `->` and `=>`, into the same `t-` classes. The caption always shows the text chip "pseudo-code, not valid syntax". Copy stays |
| `console` | Lines starting `$ ` are commands; the `$ ` stays as text, styled, `aria-hidden` and `user-select: none`, and Copy copies commands only. Output lines are not highlighted and fold past 20 lines. `exit` renders a chip "exit 0" or "exit 65" with a glyph. sr-only "Command:" and "Output:" |
| `http` | The first blank line splits request from response into two consecutive `code` elements, each with its own Copy; the blank line stays in the first one's text. JSON bodies use the json grammar. A response holding `"timed_out": true` or `"isError": true` gets a caution border and the word "Error". `status` renders a chip |
| `tree` | Two-space indentation sets depth; a trailing `/` is a directory; a marker column `+`, `~`, `-` reads added, changed, removed; text after two or more spaces is a note. Directories render as nested `details`, open to `open` levels, with counts; paths in the worktree link per C-3065. Bad indentation renders `hex-error` and keeps the source (`tree-indent`) |

**C-3414 Line comments and projection.** (Amended: § Amendment 2026-12-05: comment on any content.) (Erratum 2026-12-07, item 4: a plain fence keeps its literal.) The projection of every fence is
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

**C-3416 Binary-size ratchet.** (Diagram frame amendment, `adr_0035`: T11 allowance.) (T11 allowance: console diagrams amendment.) (Erratum 2026-12-07, item 2: figures as built.) `crates/hex/size.toml` records
`{target = "x86_64-unknown-linux-gnu", profile = "dist", max_bytes,
measured_bytes, measured_at}`. `task rust:size` builds `hex` with
`--profile dist --locked` for that target and fails when the stripped
file exceeds `max_bytes`; the console CI Linux job runs it. The other 7
targets are measured and reported in the job summary, not gated. T10 sets
`max_bytes` to the size measured on its base commit plus 4,194,304 B.
When T10's last pipeline merges, `max_bytes` becomes the measured size
plus 5%. Afterwards it only rises with an ADR or a dated owner decision.

**C-3417 Highlight bounds.** (Erratum 2026-12-07, item 4: the 100 ms clamp.) Deterministic input caps first: a fence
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

**C-3420 Option body.** (Amended: § Amendment 2026-12-05: ADR view II.) (Erratum 2026-12-07, item 3: `option-<n>` as built.) In source order: the first paragraph is the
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

**C-3422 Choice.** (Superseded in part by C-3426 and C-3427: § Amendment 2026-12-05: ADR view II.) The legend comes from `label`; a choice with no label
gets the legend "Choose one" and `choice-no-legend`. Layout is a
container query on the choice: columns on a subgrid when the container
fits n × 34ch, else a stack in authored order with each preview clamped
to 8 lines and a "Show <n> more lines" details. `layout=compare` forces
columns with horizontal scroll in the choice's own region; `layout=stack`
forces the stack. Nothing hides behind selection (overturned on the owner's word, ADR view II amendment). The checkbox "Show
changes from <against label>" is emitted only when every option has
exactly one preview, each a single fence of one shared language; when on,
each non-base preview swaps to its pre-rendered word diff (CSS `:has`),
default off. `other=true` adds a final "Other, explain" radio with a
labelled textarea; the value `other` is then reserved (`reserved-value`).
No preselection. Recommended is a cyan chip and a word, never a reorder,
and its Con items stay visible.

**C-3423 Keys.** (Amended: § Amendment 2026-12-05: ADR view II.) These keys apply to an authored `choice` and to a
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

**C-3424 Other.** (Amended: § Amendment 2026-12-05: comment on any content.) On an authored `choice`, Send with Other selected sends
`choose {path, control, values, note}`: `values` holds `other` plus any
checked values (for `multiple`); `note` holds the textarea text, at most
2,000 characters (C-3034 amended). The C-3024 `choice` frame's human
block holds the values, one per line, then a line `Note:` and the note;
the C-3050 item keeps the values in `values` and the note in `body`. A
`decision` has no Other answer, because a queue answer names an option
key (`adr_0032` C-3220): its textarea reads "Something else? Send as a
comment" and posts `comment.create` anchored at the decision block, which
leaves the decision open.

**C-3425 States.** (Amended: § Amendment 2026-12-05: ADR view II.) Pending: a flag set before the first await; a second
press returns at once; Send keeps its label with `aria-disabled`.
Answered: shown only after the server acks `applied`; the fieldset is
disabled and keeps "Answered: <label>" with Undo while the reverse window
is open. The status region reads "<label> selected. Preview <language>,
<n> lines." on selection; code is never announced. Expired: disabled
with a text reason. Answered and not chosen: `--ink-2`, contrast checked.

### 4. Tabs, formats, compare and matrix

**C-3430 Tabs.** (Amended: § Amendment 2026-12-05: ADR view II.) Each direct child fence or `###` section is a panel,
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

**C-3433 Matrix.** (Amended: § Amendment 2026-12-05: ADR view II.) The body table's header row is `Criterion | Weight |`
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

**C-3440 Derivation.** (Amended: § Amendment 2026-12-05: ADR view II.) The ADR view (C-3017) composes these parts, with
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

The left rail (deleted by the ADR view II amendment) lists sections with state glyphs and "Contracts (<n>)" with
coverage words. Contract cards, clarification and matrix also render in
plans.

**C-3441 Never silent.** A part whose source shape matches its trigger
but does not parse renders the source, a `hex-callout kind=note` "Not
parsed as <part>: <reason>" and the warning `derived-unparsed`. Each
shape of `adr_0025` to `adr_0033`, frozen as fixture copies under
`crates/hex/tests/fixtures/adr-shapes/` at T10's base commit, renders
with no hint (S-3419).

**C-3442 Clarify.** (Amended: § Amendment 2026-12-05: ADR view II.) Each marker renders as a small `hex-choice` (control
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

**C-3471 Rules.** (Erratum 2026-12-07, item 6: 72 rules registered.) (Diagram frame amendment, `adr_0035`: seven `diagram-*` rules.) (Amended: § Amendment 2026-12-05: ADR view II; the `diagram-*` rules: `adr_0035` C-3551, console diagrams amendment.) One row per rule. "D" marks a rule that is an error on a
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

**C-3483 Templates.** (Amended: § Amendment 2026-12-05: ADR view II.) `adr.md`: Considered Options becomes a `::::choice`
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

**C-3492 Asset budget.** (Amended: both § Amendment 2026-12-05 sections, ADR view II and comment on any content.) (Erratum 2026-12-07, item 1: the 35,840 B JS budget counts only a page's own non-`gate-*` scripts; a diagram page is ≤ 41,984 B.) Base measured by the gate's method: JS 20,693 B,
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

**C-3493 HTML and render.** (Amended: § Amendment 2026-12-05: ADR view II.) The largest fixture, the example ADR page of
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
| S-3412 | Three options, each one TOML preview; then JSON and TOML mixed | render | the "Show changes from <recommended>" checkbox exists only in the first (superseded by S-3442 and S-3443, ADR view II amendment) | C-3422 | `diff_toggle` |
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
| S-3433 | Set II bundles | `budget.rs` | JS ≤ 35,840 B per page (diagram page ≤ 41,984 B; `gate-*` excluded, own ceiling 8,192 B), CSS ≤ 20,480 B, ≤ 8 requests | C-3492 (Erratum 2026-12-07, item 1) | `compressed_assets_fit_the_page_weight_budget` |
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

1. Keys beyond digit, Enter and `a` in a choice: none (overturned in part: `v`, ADR view II amendment); a decision keeps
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
14. Line comments: no stored anchor field, `proj_version` stays 1 (amended: comment on any content).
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

## Amendment 2026-12-05: ADR view II

**Decided by the unattended loop under the owner's direction of
2026-12-05 and flagged to the owner.** The owner set the direction; the
loop decided every default listed under § Decisions for the owner of
this amendment. Owner: confirm or overturn them. Status is unchanged.
Ids above stay as they are; each changed contract carries a pointer to
this section in place. Source: the judged synthesis
[`hex-console-adr-view-ii-2026-12.md`](../research/hex-console-adr-view-ii-2026-12.md)
(three proposals, three judges), whose decisions this section records as
contracts.

**The owner's direction**, in their words: "it's too clumsy. The
considered options in the middle: it's not enough space, especially with
the right hand side. I'd rather expect more content and more guided.
With guided I mean the AI should be guided to some kind of template it
can fulfil, but rather on the top, like decisions, and then with links to
jump. For the considered options, I like the way you can click through or
see the different effects. But if it's too much to view, maybe rather
some kind of tab design: you can click multiple options, but then the
content changes based on which option you click. And then maybe have a
compare button."

**C-3422's "Nothing hides behind selection" is overturned on the owner's
word** ("the content changes based on which option you click"). One
option's detail shows at a time; the others are one keypress away and
Compare shows them together.

**Id allocation.** New contracts C-3426, C-3427, C-3428, C-3443, C-3444,
C-3445 and C-3446; new scenarios S-3439 to S-3450. The comment amendment
below takes C-3434 to C-3439 and S-3451 to S-3466. Before allocation no
file under `.agents/` or `crates/` used any of these ids except the
source note, which proposed them, and the highest ids in this record were
C-3495 and S-3438 (grep, 2026-12-05).

### Changed contracts

The superseded text is quoted; the new text replaces it. Parts of a
contract not named here stand.

| Contract | Superseded | New text |
|---|---|---|
| C-3404 (`choice` row) | "`layout` enum auto, compare, stack (default auto); `against` string (an option value; default the recommended option, else the first)" | `layout` enum explore, stack (default explore); the value `auto` is read as `explore` with no finding; `compare` is `attr-range`. `against` string (an option value): Compare's base while the choice is open (C-3427); default the recommended option, else the first. |
| C-3405 | "`parts` gains, after `tabs`: `trade-offs`, … `confidence`." | … `confidence`, then `explorer`, `decisions`, `slot-ruler`, `slot-empty` and `contract-index`. |
| C-3407 (trade-off lists) | "A list whose items all start `Pro:`, `Con:`, `Cost:`, `Risk:` or `Neutral:` renders as part `trade-offs`" | A list whose items all start `Effect:`, `Pro:`, `Con:`, `Cost:`, `Risk:`, `Neutral:`, `Consequence:` or `Touches:` is a facet list. Inside an option it is split into facets (C-3428); elsewhere it renders as part `trade-offs` in authored order. |
| C-3408 | the list of derived shapes | Also reserved: `decisions`, `slots`, `cmp-<choice id>`, and any id matching `slot-<slug>`, `sub-<slug>` or `owner-<digits>` (`reserved-id`). |
| C-3420 | "`hex-option` holds a `label` that wraps … the chips (Recommended, effort, door). The trade-offs and previews sit outside the label in `div.pv[role=region][tabindex=0]` …" | An option renders as a list row and a panel (C-3426). The row is a `label` wrapping the kbd digit (`aria-hidden`), the native input, the title, the summary (clamped to 2 lines; the full text is in the panel) and the chips Recommended, Picked or Chosen, the matrix total (C-3433) and door. The panel holds the facets and previews in C-3428's order; each preview is a `div.pv[role=region][tabindex=0]` named "Preview of <title>". The input's `aria-describedby`, the "More previews (<n>)" rule and the anchor rule are unchanged. |
| C-3422 | everything from "Layout is a container query" to "default off." and "Nothing hides behind selection." | Layout, view and pick are C-3426; the preview diff is C-3427. Kept: the legend rule and `choice-no-legend`; `other=true` adds "Other, explain" as the last list row, whose panel holds the labelled textarea; `reserved-value`; no preselection; Recommended is a cyan chip and a word, never a reorder, and its Con items stay in its panel. |
| C-3423 | "The diff checkbox and Other have no key. Tab order: the radio group, each preview region with its Copy, the diff checkbox, Other, Send." | Other has no key. `v` toggles Compare (C-3427). Once the choice is answered or expired, digit n shows option n. Tab order: the radio group (or the tab list once answered), Send, Accept, Compare, then the shown panel (Other's textarea, each preview region with its Copy). |
| C-3425 | "The status region reads "<label> selected. Preview <language>, <n> lines."" and "the fieldset is disabled and keeps "Answered: <label>" with Undo" | The status region reads "<label> picked, not sent. Preview <language>, <n> lines." Answered: the explorer re-renders in its tabs mode (C-3426) and the answer bar reads "Answered: <label> · Undo" while the reverse window is open. |
| C-3430 | "Tabs are never an answer control; digits pass through." | Tabs are never an answer control, and a digit never answers through them; in an answered explorer digit n shows option n, elsewhere digits pass through. Added: the answered explorer (C-3426) uses this tabs part with `aria-orientation=vertical`, Up, Down, Home and End, and automatic activation. A panel that is not shown carries `hidden="until-found"`; on `beforematch` it is shown, never picked. |
| C-3433 | "Once answered, the chosen column gets a border and "Chosen"." (kept) | Added: the matrix renders in place after the explorer of the choice it names. Its totals also feed the list-row chip and Compare's "Matrix total" row. |
| C-3440 | Header strip: ""Waiting on you: <n>" when a choice or marker is open"; Outcome card: "while Proposed, "Awaiting you" with its keys"; Option cards row; Timeline row; "The left rail lists sections with state glyphs and "Contracts (<n>)" with coverage words." | Header strip: "Needs you: <n>" linking to `#decisions`, a Contents button (C-3446), relation chips, "Comments · <n> open" (C-3437), and "Amended <date>" for the newest amendment. Outcome card: no keys and no "Awaiting you"; it links to the explorer (`#x-<choice id>`). Option cards: options derived from `### Option <n>` headings or an `Option` table render as the explorer in its view-only tabs mode; a `choice` renders the explorer (C-3426). Timeline: renders in the `## Changelog` slot. The left-rail sentence is deleted: the slot ruler (C-3444) and the contract index (C-3445) replace it. New parts: `decisions` (C-3443), `slot-ruler` and `slot-empty` (C-3444), `contract-index` (C-3445). The outcome reader `chosen_option()` (`console/views/typed.rs:285`) accepts `**Chosen Option:**` and `**Recommended Option:**`, the colon inside or outside the bold; the value is an option value, an id, a label, `Option <n>`, a bare token (`O3`, `A`, `(a)`) or a comma list ("B, D3, W3"). An unresolved value renders as text with C-3441's note. |
| C-3442 | "a native button "Accept all <n> recommendations" sits above the first" | The button sits in the decisions overview footer (C-3443). Its confirmation and the absence of a key are unchanged. |
| C-3471 | the rule table | Gains the six rules of C-3444 and C-3428: `slot-missing` and `slot-empty` (severity "date": error or warning per C-3444), `slot-order`, `slot-long`, `slot-short`, `option-effect-missing` (warning). |
| C-3483 | "`adr.md`: Considered Options becomes a `::::choice` … `## Interface changes` section follows Decision Outcome." | `adr.md` is C-3444's template text. `discussion.md` and `plan.md` options gain an `Effect:` item. The fenced-option rule until `nest-2-choice-option.md` passes stands. |
| C-3492 | the budget rows | Revised by § Budget below. |
| C-3493 | "The largest fixture, the example ADR page of the components note" | Two fixtures: the example ADR page in its one-column form, and `adr_long`, a frozen copy of this record as of commit `b8e6f40`, before these amendments (52 contracts in 11 groups, 39 scenarios). Each stays within C-3099 as amended. |
| Owner decision 1 | "Keys beyond digit, Enter and `a` in a choice: none" | Overturned in part: `v` toggles Compare. |
| `adr_0030` C-3017 | the ADR view | One column with no rails (C-3446), amended in `adr_0030`. |

### New contracts

**C-3426 Options explorer.** A `choice` renders as an explorer in every
record type and the gallery. It is a `fieldset` (`hex-choice`) whose
`legend` is the question; it holds a list column and one panel per
option.

- **List column.** One row per option (C-3420), each at least 44 CSS px
  tall. At its foot the answer bar: "Your pick: none" or "Your pick:
  <label>"; Send, which names the pick ("Send I3") or reads "Send"; "Accept
  <label> (a)" when an option is recommended; the Compare toggle
  (C-3427). The bar never sits after the panel.
- **Panels.** One `section role=region` per option, named by its `h3`
  (one level below the enclosing heading). Every panel is in the HTML;
  script sets `hidden="until-found"` on every panel except the shown one,
  so any option count works with no per-index CSS.
- **Container rule.** The list sits beside the panel (list 240 px, gap
  12 px) when the explorer's container is 900 px or wider, else above it.
- **View and pick.** Nothing is preselected. Before the first pick the
  panel shows the recommended option, else option 1. A click on a row, an
  arrow in the radio group or digit n checks the radio and the panel
  follows. A pick never sends: Enter or Send sends the pick and `a` sends
  the recommended option (C-3423). Send with nothing picked says "Pick one
  of <n> options before sending" (C-3423).
- **Caption.** A line above the panel always states what is shown and
  what is picked: "Showing the recommended option. Not picked.",
  "Showing I3. Your pick: I3, not sent.", "Showing I1, found by search.
  Your pick: I3." Find in page that reveals a hidden panel changes the
  view only, never the pick.
- **Modes.** While open, the options are a native radio group, so C-3430
  ("tabs are never an answer control") holds without an exception. Once
  answered or expired the explorer re-renders as C-3430's vertical tabs,
  view only: a `role=tablist` named "Options for <question>", each
  `role=tab` with `aria-selected` and `aria-controls`, each panel
  `role=tabpanel` with `tabindex=0`; the chosen tab is selected first,
  with a brass "Chosen" chip. The radios, Send and Accept are gone or
  disabled; the `fieldset` itself is not disabled, so the tabs, the
  Compare toggle and Compare's controls keep working.
- **Find in page.** A panel revealed by `beforematch` makes `hex-status`
  say "Showing <label>, found by search. Your pick: <pick or none>."
- **The swap.** Send sets the pending flag before the first await
  (C-3425). On the `applied` ack the record morphs into tabs mode; if
  focus was inside the explorer it moves to the selected tab, and
  `hex-status` says once "Sent <label>. Answered. Options are now view
  only." Undo morphs back to the radio group and focus returns to the
  checked radio.
- **Without script** every panel shows stacked under its heading and
  nothing sends (the shipped no-script contract). `layout=stack` forces
  this stacked form with script too.
- **Elsewhere.** Discussions and plans render authored choices the same
  way. The inbox and `hex-decision` render the asked version's options
  (C-3490) in tabs mode with the decision's own controls and keys
  (C-3423, unchanged): an explorer inside `hex-decision` or an inbox row
  binds no digit and no `v` key of its own, so the decision's digits keep
  meaning "answer with option n". A queue decision has at most 6 options
  (C-3490); only an authored choice reaches 9.

**C-3427 Compare.** A view toggle on the explorer, open or answered. (Erratum 2026-12-07, item 3: a matrix with no `for` names no choice.)

- **Entry and exit.** The Compare button (`aria-pressed`) or `v` while
  focus is inside the explorer turns the panel area into a compare
  region. Focus moves to its heading (`#cmp-<choice id>`, `tabindex=-1`):
  "Comparing <a> with <b> (recommended)". `hex-status` says "Comparing <a>
  with <b>. <k> of <n> rows differ." The button, `v`, or Esc with focus
  inside the explorer leaves; focus returns to the button and
  `hex-status` says "Compare closed."
- **Facet table first.** One column per option, at most 5. One row per
  facet of C-3428 (Neutral included, the Other textarea excluded), plus
  "Preview" (language and line count) and "Matrix total" when a matrix
  names the choice. A missing cell reads "not
  written". A native checkbox "Only differences", off by default, hides
  rows whose cells are equal across the shown options and writes
  "Showing <k> of <n> rows" to `hex-status`. Equal means the same text
  after trimming, collapsing whitespace and removing emphasis marks,
  compared case-sensitively.
- **Preview diff second.** The shown option against a base: the
  `against` option while open or expired, the chosen option once
  answered; a native
  `<select>` "Compare with" changes it. When the shown option is the
  base, the base moves to the first other option and the heading says
  so. One fence each in one language: C-3432's unified diff at full
  panel width. Several fences: paired by `title`, then by position; an
  unpaired fence shows alone. Different languages, or past the 50 ms
  deadline: side by side, stacked below a 900 px container.
- **Counts.** All options up to 5 in the facet table; the Other row has
  no column. With 6 to 9 options the table shows the shown option and
  the base, and links to the matrix when one names the choice, else to
  the list. The facet table sits in a focusable region named "Option
  facets".
- **Narrow.** Below a 720 px container the facet table shows two
  columns, the shown option and the base, in a focusable labelled scroll
  region whose first column is sticky; no cell inside is focusable.
- **Picking in Compare.** Digits and arrows still pick and the compared
  option follows; the base stays unless the picked option equals it,
  when it moves as in the diff rule above.
- **Not in the URL.** The fragment stays free for anchors; Back does not
  leave Compare. The comment envelope records it as `seen.compare` and
  `seen.diff_base` (`adr_0030` C-3050 as amended).
- The facet table and the diff are built by the client from the
  server's panels; they are not comment targets (C-3439).

**C-3428 Option facets.** The server splits an option's facet list
(C-3407) by lead word into facets, in this panel order: summary (the
first paragraph, C-3420), "What changes for you" (`Effect:`), previews,
Gains (`Pro:`), Costs (`Con:`, `Cost:`), Risks (`Risk:`), Neutral, "If
chosen" (`Consequence:`), "Touches" (`Touches:` items, whose C-ids and
repo paths render as links), then Other's textarea for the Other row.
Prose facets keep a 74ch measure; Gains, Costs and Risks form two columns
from a 720 px panel. An option with no `Effect:` item shows "What changes
for you: not written" and gets `option-effect-missing` (class
`missing_attribute`, warning). An option with no preview shows no
preview area.

**C-3443 Decisions overview.** A derived part `decisions`, never
authored, placed after the header strip and before the first slot: a
`section` named by its `h2` "Decisions in this record", holding a
`table` with a `caption` and `th scope=row` per question, a footer and
the slot ruler (C-3444).

| Row order | Source | Question | State | Answer | Jump target |
|---|---|---|---|---|---|
| 1 | the `choice` under `## Considered Options`, else the H1 and `## Decision Outcome` | the choice label, else the title | the choice state, else from the Status word | Chosen, else Recommended, else the matrix winner ("matrix leads") | `#x-<choice id>`, else `#decision-outcome` |
| 2 | every other authored `choice`, in source order | its label | its state | as row 1 | `#x-<choice id>` |
| 3 | every `decision` directive | its question | the folded queue state | the answer, else the recommended key | `#x-<id>` |
| 4 | every clarification marker (C-3442) | "Clarify: <q>" | open, answered, stale | "rec. <a>", or the answer | `#clarify-<n>` |
| 5 | each row of `## Sub-choices` (a legacy `### Sub-choices` too) | the Axis cell | Agent default | the Chosen cell | `#sub-<axis slug>` |
| 6 | each item of a legacy `## Decisions for the owner` list | the text before the first colon | Agent default | the text after it, else "see text" | `#owner-<n>` |

- **States**, each a word plus a mark: Needs you (brass ◆), Picked, not
  sent (brass ◇), Sending (`aria-busy`), Answered (brass ✓), Agent
  default (cyan ○), Decided (plain ✓), Stale (dashed border), Expired
  (grey, with the reason). Colour is never the only cue.
- **Folding.** Rows in Needs you, Picked, Sending, Stale or Expired always show,
  in the table. Answered, Agent default and Decided rows sit after it in
  one native `details` "Decided here: <n> (agent defaults: <k>)", as a
  second table of the same columns, closed while any row is open. With no
  open row the first table is replaced by the line "Nothing waits for
  you." and the `details` follows it, open, so every decided row keeps
  its jump link and stays a comment stop (C-3439).
- **Footer.** "<n> open threads" linking to `#comments` (C-3437); C-3442's
  "Accept all <n> recommendations" when 2 or more markers are open. Apart
  from that one record-level button, which keeps its confirmation, the
  overview answers nothing: its rows navigate.
- **Row 1 without a choice** takes its state from the first Status word:
  Proposed is Needs you, Accepted is Decided, and Rejected, Deprecated
  and Superseded are Decided with that word as the answer.
- **Jumps.** Each question cell is a link; its target gets `tabindex=-1`
  and takes focus (for a choice, the explorer's `fieldset`). The server
  adds the ids `sub-<slug>` and `owner-<n>` to the source row or item.
  `g d` (gated) moves focus to the overview's `h2` on a record page that
  has an overview; it is a global keymap entry, because a scoped binding
  cannot be a sequence (`web/core/keymap.ts:222`). `j` and `k` (gated)
  move between row links while focus is in either table, as in C-3452.
- **Overturning a default.** A comment on an Agent default row is a
  comment on its source row (C-3439).
- **Other records.** A discussion or plan with 2 or more rows gets the
  same part; an ADR always gets it.

**C-3444 Slot table and template.** One const table in the lint module
holds the slots: heading, rule, bound and one-line instruction. It drives
the lint, the slot ruler, the placeholders, and a test that compares it
with the headings and `<!-- slot: … -->` comments of
`hex/hex-init/assets/templates/adr.md`. Bounds count source lines
without blank lines and comments.

| # | Slot | Rule | Bound | Instruction |
|---|---|---|---|---|
| 1 | `# ADR: <title>` | required | ≤ 90 characters | Name the decision as a question or a short noun phrase. |
| 2 | `## Metadata` | required | ≤ 15 lines | Status word first; the note goes on `**Status note:**`. |
| — | Decisions | derived (C-3443) | — | Never written. |
| 3 | `## Context` | required | ≤ 30 lines | What forces this decision now, with sources. No option names. |
| 4 | `## Decision Drivers` | required | 3 to 7 bullets, each ≤ 2 lines | What a good answer must do, most important first. |
| 5 | `## Industry Context & Research` | optional | ≤ 20 lines | Link the research note and state the one finding that matters. |
| 6 | `## Considered Options` | required | one `choice`, C-3421's counts, each option ≤ 40 lines; optional `matrix` | Each option: summary, `Effect:`, trade-offs, a preview when shapes differ. |
| 7 | `## Decision Outcome` | required | ≤ 15 lines | `**Recommended Option:**` while Proposed, `**Chosen Option:**` once Accepted, then `**Rationale:**`. |
| 7a | `### Consequences` (inside 7) | required | ≤ 25 lines | `**Positive:**`, `**Negative:**`, `**Risks:**`; optional `**Confirmation:**` and `Reversibility:`. |
| 8 | `## Sub-choices` | optional | ≤ 15 rows | Smaller decisions you took; the owner may overturn each by a comment. |
| 9 | `## Architectural deviations` | required when `**Conventions:**` says `deviates` | ≤ 15 lines | Which convention, why, and the simpler alternative rejected. |
| 10 | `## Interface changes` | required when any option has a preview | C-3461 | One `interface-change` per changed surface. |
| 11 | `## Non-Functional Requirements` | required at tier medium and above | six rows | Fill every axis or write "not affected". |
| 12 | `## Contracts` | required at tier high and above | each contract ≤ 12 lines | `**C-<n> <Name>.**` paragraphs under `###` groups. |
| 13 | `## Scenarios` | required when Contracts exists | one row each | `ID \| Given \| When \| Then \| Contracts \| Test`. |
| 14 | `## Validation` | required | checklist | Each item names a test, a command or a scenario id. |
| 15 | `## Open questions` | required | ≤ 3 markers | Markers with a recommended answer, or "None." |
| 16 | `## Links` | optional | list | Records, research, plans. |
| 17 | `## Changelog` | required | table | `Date \| Author \| Change`; rendered as the timeline. |

- **Tier** comes from a `**Tier:**` Metadata line; absent, it counts as
  medium. Any other `##` heading is an extra slot: rendered where it
  stands, marked "extra" in the ruler, never linted. `## Technical
  Details` and `## Implementation Plan` are extras from now on.
- **Lint rules** (C-3471 classes):

| Rule | Class | Fires when |
|---|---|---|
| `slot-missing` | missing_attribute | a required slot heading is absent (a conditional slot when its condition holds) |
| `slot-empty` | missing_attribute | a slot body is blank, holds only template `[placeholders]`, or a required slot says "N/A" |
| `slot-order` | misplaced | slots appear out of template order |
| `slot-long` | misplaced | a slot exceeds its upper bound, or one item exceeds its per-item bound (a contract over 12 lines, an option over 40) |
| `slot-short` | misplaced | a slot stays under its lower bound (fewer than 3 drivers, fewer than six NFR rows) |
| `option-effect-missing` | missing_attribute | an option has no `Effect:` item (C-3428) |

- **Severity**, set once in the slot-table module: `slot-missing` and
  `slot-empty` are errors on a record whose first Status word is
  Proposed and whose `**Date:**` is on or after `SLOT_ERRORS_FROM`;
  warnings on every other record. The module reads `SLOT_ERRORS_FROM`
  from the embedded template's first comment line `slot-errors-from:
  YYYY-MM-DD`, which T10P9 writes with its merge date; absent, slot
  findings are warnings. So no pipeline edits another's file. The other
  four rules are always warnings. The warnings `adr_long` gets are kept
  as a reviewed snapshot by the test `lint_slots_adr_long`. **Legacy rule:** no marker and
  no edit is needed in an existing record; every record dated before
  `SLOT_ERRORS_FROM` (all of `adr_0001` to `adr_0034` included) gets
  warnings only.
- **Page.** Error severity: the slot heading renders in template
  position with a dashed border, a "Not filled" pill, the instruction and
  a button "Ask the agent to fill"; the ruler shows ○. Warning severity:
  no placeholder in the body; the ruler shows ○ "not in this record". An
  optional slot written "N/A" shows "Not applicable" and "N/A" in the
  ruler; an absent optional slot shows nothing. A slot that does not
  parse is C-3441's. Slots render in authored order; the ruler keeps
  template order.
- **Slot ruler.** A `nav` named "Slots", after the overview footer: one
  link per slot in template order, each with a glyph and a state word
  (✓ filled, ○ not filled, N/A, extra) and a count where useful
  ("Contracts 52"). Below a 480 px container it folds into a `details`
  "Slots: <n> filled, <k> not filled".
- **"Ask the agent to fill"** opens the composer (C-3436) on the target
  `slot-<slug>` (kind `slot`, label "slot <Name>, not filled") with the
  body prefilled "Fill the <Name> slot: <instruction>". Receiver,
  envelope and send are the comment amendment's; no new message or tool.
- **Option body shape.** The summary paragraph, then one list
  (`Effect:` items first, then `Pro:`, `Con:`, `Cost:`, `Risk:`, the
  optional `Neutral:`, `Consequence:`, `Touches:`), then 0 to 3 previews; the same lead words
  in every option, so Compare's rows line up.
- **Template text.** T10P9 writes `hex/hex-init/assets/templates/adr.md`
  with exactly this text. It uses the container form; until fixture
  `nest-2-choice-option.md` passes, C-3483 keeps fenced options with the
  same body.

````markdown
# ADR: [The decision, as a question or a short noun phrase]

<!--
slot-errors-from: [YYYY-MM-DD, the date T10P9 merges]
Architecture Decision Record, guided form. File: this project's ADR
home, else `.agents/adrs/adr_NNNN_[topic].md`. Owner: /hex-architect or
a human. Handoff to: /hex-execute.

Every `##` heading below is a slot. Keep the slots, their names and their
order. The comment under each slot says whether it is required and gives
its bound; `hex lint` checks the same table (slot-missing, slot-empty,
slot-order, slot-long). Write "N/A" under an optional slot you weighed and
skipped; delete an optional slot you never needed. Any other `##` heading
is an extra slot.

Never write a Decisions section: the console builds it from this record.

Mark unresolved ambiguity as
`[NEEDS CLARIFICATION: <question>] Recommended: <answer> — <reason>`,
at most 3, under ## Open questions.
-->

## Metadata

<!-- slot: required · at most 15 lines · the first Status word is
Proposed, Accepted, Rejected, Deprecated or Superseded; anything more goes
on the Status note line -->

**Status:** Proposed
**Status note:** [optional, one sentence]
**Date:** [YYYY-MM-DD]
**Deciders:** [people]
**Tier:** [low | medium | high | xhigh | max]
**Conventions:** [follows | deviates]
**Domain Tags:** [security | data | integration | infrastructure | api | frontend | devops]
**Related:** [adr_NNNN](adr_NNNN_topic.md) · [plan_x](../plans/plan_x.md)
**Supersedes:** [adr_NNNN or none]
**Superseded By:** [adr_NNNN or N/A]

One-way door: [none | low | medium | high]

## Context

<!-- slot: required · at most 30 lines · what forces this decision now,
with sources; no option names -->

[Context]

## Decision Drivers

<!-- slot: required · 3 to 7 bullets, each at most 2 lines · most
important first -->

- [Driver]
- [Driver]
- [Driver]

## Industry Context & Research

<!-- slot: optional · at most 20 lines · link the research note and state
the one finding that matters; write N/A if no research ran -->

**Research artifact:** [link]
**Key insight:** [one sentence]

## Considered Options

<!-- slot: required · one choice of 2 to 5 options with previews (2 to 9
without) · each option at most 40 lines · each option: one summary
sentence, at least one Effect item, Pro, Con and Cost items in the same
order in every option, a preview when the options differ in a config key,
file format, CLI call, wire message or file layout · mark at most one
recommended=true and give the reason in its summary · add a matrix for 3
or more criteria -->

::::choice[What should we decide?]{#decision}

:::option[First option]{#o1 value=o1}
[One summary sentence.]

- Effect: [what changes for a user of the tool]
- Pro: [gain]
- Con: [cost or loss]
- Cost: [effort or budget]
- Risk: [optional]
- Consequence: [optional: what follows if this is chosen]
- Touches: [optional: C-ids or paths]

```toml {title="[file › section]"}
[key] = "[value]"
```
:::

:::option[Second option]{#o2 value=o2 recommended=true}
[One summary sentence that says why it is recommended.]

- Effect: [what changes for a user of the tool]
- Pro: [gain]
- Con: [cost or loss]
- Cost: [effort or budget]

```toml {title="[file › section]"}
[key] = "[other value]"
```
:::

::::

## Decision Outcome

<!-- slot: required · at most 15 lines · Recommended Option while
Proposed, Chosen Option once Accepted; the value is an option value -->

**Recommended Option:** [o2]

**Rationale:** [why it beats the others, citing the drivers]

### Consequences

<!-- slot: required · at most 25 lines -->

**Positive:**
- [gain]

**Negative:**
- [cost]

**Risks:**
- [risk]. Mitigation: [how]

**Confirmation:** [how we will know it worked]
Reversibility: [two-way | one-way, and why]

## Sub-choices

<!-- slot: optional · at most 15 rows · smaller decisions you took; the
owner may overturn each with a comment -->

| Axis | Chosen | Alternatives | Why |
|---|---|---|---|
| [question] | [answer] | [others] | [reason] |

## Architectural deviations

<!-- slot: required when Conventions says deviates · at most 15 lines ·
which convention, why, and the simpler alternative rejected -->

N/A

## Interface changes

<!-- slot: required when any option has a preview · one interface-change
per changed surface, with examples and evidence (record-blocks.md) -->

N/A

## Non-Functional Requirements

<!-- slot: required at tier medium and above · fill every axis or write
"not affected" -->

| Axis | Impact of this decision |
|---|---|
| Scalability | [or not affected] |
| Availability | |
| Latency | |
| Security | |
| Cost | |
| Operability | |

## Contracts

<!-- slot: required at tier high and above · group under ### headings ·
each contract at most 12 lines -->

### 1. [Group]

**C-[n] [Name].** [The contract, testable.]

## Scenarios

<!-- slot: required when Contracts exists · one row per scenario -->

| ID | Given | When | Then | Contracts | Test |
|---|---|---|---|---|---|
| S-[n] | [state] | [action] | [result] | C-[n] | `[test_name]` |

## Validation

<!-- slot: required · each item names a test, a command or a scenario -->

- [ ] [check]

## Open questions

<!-- slot: required · at most 3 markers, or the word None. -->

None.

## Links

<!-- slot: optional -->

- [Related record or research]

## Changelog

<!-- slot: required · the console shows it as the timeline -->

| Date | Author | Change |
|---|---|---|
| [YYYY-MM-DD] | [name] | Initial draft |
````

**C-3445 Long records.**

- **Contract index.** The Contracts slot opens with a derived table:
  ID, title, group, coverage word (C-3440), scenario count. It is always
  open, and a focusable labelled scroll region below a 720 px container.
- **Groups.** With 12 contracts or fewer every `###` group is open.
  Above 12, each group is a `details` "<heading> (<n> contracts)",
  closed by default, with an "Open all groups" button above the index. A
  fragment naming a contract (`#c-3420`) or a palette pick opens its
  group and focuses the card; `hex-status` says "<group> opened."
- **Scenarios.** Above 12 rows the rest sit in one `details` "Show all
  <n> scenarios"; a scenario id linked from a card opens it.
- **No prose folding.** A slot over its bound gets `slot-long`, never a
  fold.
- **Keys.** `[` and `]` (gated) move focus to the previous or next slot
  heading on an ADR page: slots only, never cards. They need AltGr on a
  German layout, where `matchKey` (`web/core/keymap.ts:77`) refuses the
  event; the layout-independent paths are `g d`, the palette, the ruler
  links and Contents. No `{`, `}`, `o` or `d` key is added.

**C-3446 Record page layout.** The ADR page is one column with no rails
(`adr_0030` C-3017 as amended). Its content is `main`'s inner width
(1,229 px at 1280, 1,382 px at 1440, at most 1,403 px).

- **Measure.** Paragraphs, list text, summaries and rationale keep
  `max-width: 74ch`, left-aligned; the space to their right stays empty.
  Previews, code, tables, the facet table, diffs, the matrix and the
  contract index take the full width. Nothing is centred; prose and
  previews share one left edge.
- **Navigation.** No new sticky layer: the app header stays the only
  sticky element and `scroll-padding-top: var(--hh)` keeps every focus
  target below it. The header strip carries "Needs you: <n>" and a
  Contents button. Contents opens the existing palette filtered to the
  group "In this record": the overview, each slot, each decision, each
  contract id and title, each scenario id. On a record route the palette
  lists that group first whichever way it opened (`/`, Ctrl K, the
  header's Search).
- **Rail content.** The weighted matrix renders in place (C-3433); the
  read-only decision card is removed; relations stay in the header
  strip's chips; the timeline is the Changelog slot; comments are the
  header link, the overview footer, the inline marks and the panel at the
  record's end (C-3437).
- **Recorded fallback.** If the navigation check (S-3445, S-3448) fails
  on `adr_long`, a 232 px left rail holding only the slot list returns;
  that is an edit of this contract, not a default.

### Scenarios (ADR view II)

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3439 | An open choice of 3 options with I2 recommended | the page loads | no radio checked; the panel shows I2; the caption reads "Showing the recommended option. Not picked." | C-3426 | Playwright `explorer-no-preselect` |
| S-3440 | Same, focus in the explorer | `3`, then Enter | I3 checked, panel I3, Send reads "Send I3"; Enter sends `choose` with I3 | C-3426, C-3423 | Playwright `explorer-keys` |
| S-3441 | Same, answered with I2 | the `applied` ack arrives | a vertical tab list, I2 selected, focus on the I2 tab, status "Sent I2. Answered. Options are now view only." | C-3426, C-3430 | Playwright `explorer-answer-morph` |
| S-3442 | Same, open, I3 picked | `v`, then Esc | focus on "Comparing I3 with I2 (recommended)"; the status names the differing rows; Esc returns focus to Compare | C-3427 | Playwright `compare-focus` |
| S-3443 | Options with one JSON and one TOML preview | Compare | side by side, no diff | C-3427 | `compare_mixed_languages` |
| S-3444 | A record with 2 open choices, 1 open marker and 9 Sub-choices rows | render | 3 open rows; a closed `details` "Decided here: 9 (agent defaults: 9)" | C-3443 | `decisions_overview_rows` |
| S-3445 | Same | follow row 1, then `g d` | focus on the explorer `fieldset`, then on the overview heading, each below the sticky header | C-3443, C-3446 | Playwright `overview-jump` |
| S-3446 | A Proposed ADR dated on `SLOT_ERRORS_FROM` without Validation; an Accepted legacy ADR without it | `hex lint` and render | error `slot-missing` and a "Not filled" slot; for the legacy record a warning and only ○ in the ruler | C-3444 | `lint_slots_severity` |
| S-3447 | `**Chosen Option:** O3`, `**Recommended Option:** A`, `(a)`, "B, D3, W3", an unknown value | render | each resolves to its option; the unknown value shows C-3441's note | C-3440 | `chosen_option_forms` |
| S-3448 | `adr_long` | open `#c-3420` | its group opens; focus on the card, below the sticky header | C-3445 | Playwright `contract-fragment` |
| S-3449 | An option without `Effect:` | render and lint | "What changes for you: not written"; `option-effect-missing` warning | C-3428 | `option_effect_missing` |
| S-3450 | Widths 320 px and 1920 px, and 400 % zoom at 1280 px | the ADR page and `adr_long` | no page-level horizontal scroll; only `pre`, previews and labelled regions scroll | C-3446 | Playwright `adr-reflow` |

Also checked without a scenario row: a Tab walk of the ADR page where
every stop has a name; focus not obscured after each jump; forced
colours keep the selected row and pills visible; `[` and `]` with
`altKey` do nothing while the palette reaches the same slot; axe (C-3098)
on every explorer state, Compare on, `adr_long` with groups closed and
open, a legacy record, and the gallery specimens, in both schemes.

Named tests for behaviour without a scenario row (Playwright unless
marked Rust):

| Contract | Tests |
|---|---|
| C-3426 | `explorer-caption-states` (the three caption texts and the find reveal), `explorer-container-900` (beside at 900 px, stacked at 899), `explorer-undo` (back to radios, focus on the checked radio), `explorer-no-script` (stacked panels, nothing sends), `explorer-in-decision-digits` (digits answer the decision) |
| C-3427 | `compare-only-differences` (equality rule, "Showing k of n rows"), `compare-base-moves`, `compare-six-options` (two columns and the link), `compare-narrow` (two columns, sticky first column, no focusable cell), `compare-answered` (base is the chosen option; controls work in tabs mode) |
| C-3443 | Rust `decisions_overview_states` (each state word, the Status-word mapping, the "Nothing waits for you." line with the open `details`), `overview-accept-all` |
| C-3444 | Rust `slot_table_matches_template`, Rust `lint_slots_adr_long`, Rust `lint_slot_short`, `slot-placeholder-legacy` |
| C-3445 | `scenario-fold-open-by-link`, `slot-keys` (`[` and `]` step slots; with `altKey` nothing; the palette reaches the same slot) |
| C-3446 | `measure-74ch` (prose width ≤ 74ch, previews full width), `tab-walk-names`, `focus-not-obscured`, `forced-colours-selected-row` |

### Budget (ADR view II)

Estimates in compressed bytes, not measured. The only CSS credit is
C-3422's column and forced-compare layout, which C-3492's "choice: …
layouts, diff rows" row holds; the diff rows, Other and the status lines
stay, so they earn no credit.

| Change | CSS B | JS B | Pipeline |
|---|---|---|---|
| Remove C-3422's column and forced-compare layout | −60 | 0 | T10P5 |
| Explorer grid, 900 px rule, stacked form | +120 | | T10P5 |
| List row cues (left bar, bold), caption | +80 | | T10P5 |
| View and pick, caption text, `hidden` switching, `beforematch` | | +450 | T10P5 |
| Tabs mode: vertical arrows, focus after the ack | +20 | +200 | T10P5 |
| Compare: region, facet table, sticky column, base select, scroll region, focus, status | +150 | +500 | T10P5 |
| Facet measure and two-column Gains, Costs, Risks | +30 | | T10P5 |
| Gutter hidden below 480 px; forced-colours outline for the selected row | +60 | | T10P5 |
| Decisions overview: two tables, eight state marks, footer | +120 | | T10P6 |
| `g d`, `j` and `k` in the overview | | +150 | T10P6 |
| Slot ruler and "Not filled" slot | +70 | | T10P6 |
| Contract index, group `details`, "Open all groups" | +60 | | T10P6 |
| Palette "In this record", contract group opening on a fragment | | +300 | T10P6 |
| **Net** | **+650** | **+1,600** | |

The combined sum and the cut order are in the comment amendment's § Budget.

### Unverified (ADR view II)

Nothing here is built, rendered or measured; every width and byte figure
is arithmetic. Not run: find in page revealing a closed `details` and
`hidden="until-found"` in Firefox and Safari (default: ship; if either
fails, contract groups default open and `beforematch` handling is cut);
NVDA, JAWS and VoiceOver reading the legend when focus lands on a
`fieldset` with `tabindex=-1` (default: yes; else the jump focuses the
checked radio, else the first); whether 240 px suits long option titles
(default: titles wrap to 2 lines); whether 900 px is the right list
threshold (the prototype run checks 768 and 1024).

### Decisions for the owner (ADR view II)

Each is a default the loop took; it stands until the owner overturns it.

1. Both rails removed; one wide column; the 232 px slot-list rail is the
   recorded fallback (C-3446).
2. Open choices are radios (view follows pick, nothing sent); answered
   choices are vertical tabs; C-3430 needs no exception (C-3426).
3. Nothing preselected; the panel shows the recommended option with a
   "Not picked" caption (C-3426).
4. Compare gets the key `v`, which overturns owner decision 1 of this
   record in part (C-3423, C-3427).
5. Compare is off by default and not in the URL; Back does not leave it
   (C-3427).
6. The overview navigates and never answers; its only action is
   "Accept all <n> recommendations" (C-3443).
7. Open rows always show; decided rows sit in one `details`, closed
   while any row is open (C-3443).
8. Legacy "Decisions for the owner" items become Agent default rows; new
   ADRs use a `## Sub-choices` table (C-3443, C-3444).
9. Slot errors only on Proposed records dated on or after
   `SLOT_ERRORS_FROM`; older records show missing slots in the ruler
   only (C-3444).
10. Slots render in authored order; `slot-order` warns (C-3444).
11. No prose folding; contract groups fold above 12 contracts and
    scenarios above 12 rows (C-3445).
12. The timeline renders in the Changelog slot (C-3440).
13. Keys: `[` and `]` step slots on ADR pages only, and are not
    comment-mode cursor keys (in comment mode they still step slots); no
    `{`, `}`, `o`, `d`, `m`, `u` or Alt+R key; the palette is the
    layout-independent path (C-3445, C-3439; merges comment-note decision
    2).
14. Every option carries at least one `Effect:` item; a missing one
    warns (C-3428).
15. The outcome card keeps no answer keys and links to the explorer
    (C-3440).
16. `layout=compare` is removed from `choice`; `stack` stays and `auto`
    reads as `explore` (C-3404).
17. Discussions and plans with 2 or more decision rows get the same
    overview (C-3443).
18. The template drops `## Technical Details` and `## Implementation
    Plan`; old ones render as extra slots (C-3444).

## Amendment 2026-12-05: comment on any content

**Decided by the unattended loop under the owner's direction of
2026-12-05 and flagged to the owner.** The owner set the direction; the
loop decided every default listed under § Decisions for the owner of
this amendment. Owner: confirm or overturn them. Status is unchanged.
Ids above stay as they are; each changed contract carries a pointer in
place. Source: the judged synthesis
[`hex-console-comment-anywhere-2026-12.md`](../research/hex-console-comment-anywhere-2026-12.md)
(three proposals, three judges).

**The owner's direction**, in their words: "similar to Claude artifacts,
some kind of comment on everything… you can click on everything and
write a comment on that, and the AI or some AI, not sure how to pick the
right one, gets a lot of context there. Including the page you saw, the
ADR you selected, and so forth. So the AI does not have to guess what you
meant. Maybe even just select the text, but the selected text then also
gets the context in which view that was, which ADR or whatsoever."

**Where the contracts live.** This record owns the targets, comment
mode, the composer, the marks and panel, the parts manifest and the
rules where this amendment meets ADR view II (C-3434 to C-3439).
`adr_0030` owns the stored anchor and its resolution (C-3022), the wire
fields (C-3034), the event and inbox item (C-3021, C-3023, C-3050) with
the context envelope and the receiver, the frame and hook text (C-3024)
and the keys (C-3096), in its § Amendment 2026-12-05: comment on any
content. Neither copies the other.

**Id allocation.** C-3434 to C-3439, S-3451 to S-3466. None was in use in
`.agents/` or `crates/` before this amendment (grep, 2026-12-05); the
ADR view II note's ids above are taken by that amendment.

### Changed contracts

| Contract | Superseded | New text |
|---|---|---|
| C-3405 | the `Row` tuple and the parts list | Each directive row of `components.toml` gains a `targets` column (C-3438), named so it does not clash with the file's top-level `parts` list or `PARTS` in `tests/manifest.rs`, which checks it row by row. |
| C-3408 | the list of reserved ids | Also reserved: `record-top`, `record-header`, `outcome`, `ledger`, `review-header`, `review-sentence`, `review-grid`, `review-files`, `comments`, `cm-pos`. |
| C-3414 | "composer line input"; "C-3022 is unchanged" | The "Line or range" input is a field of C-3436's composer. A line comment is a selection comment and stores the enclosing `part` with `whole: false` (`adr_0030` C-3022 as amended), so C-3022 is no longer unchanged; its line range is still derived, never shown from storage. The Record line suffix `· lines <a>-<b>` now applies to any element with source lines (`adr_0030` C-3024 as amended). |
| C-3424 | "posts `comment.create` anchored at the decision block" | … anchored with `part` set to the decision's key, carrying the context envelope; the receiver is the serving session. |
| C-3492 | the budget rows | Revised by § Budget below. |
| Owner decision 14 | "Line comments: no stored anchor field" | An element anchor stores `part.lines` as a placement hint at its `rev` only. Every line range shown to a person or an agent is re-derived from the resolved anchor, so no stale range is displayed (`adr_0030` C-3022, C-3024 as amended). `proj_version` stays 1. |

### New contracts

**C-3434 Comment targets.** (Diagram frame amendment, `adr_0035`: diagram node keys.) A target is an element whose server HTML (Erratum 2026-12-07: as built, the `comment.create` `rev` may be empty only for the part `record-top`, which a view with no record open sends. The server then skips the `rev` comparison and stores the revision it read, the SHA-256 of the record bytes read by the create, as the anchor's `rev`. Any other part with an empty `rev`, and any non-empty `rev` that differs from the bytes read, is `conflict`, as is a differing `proj_version`. The context envelope is made from those same bytes, so it names the revision the anchor was made at. [`plan_hex_web_console_t10_component_set_ii.md` § Execution Log, TF18 entry; commit c85d2010; `crates/hex/src/console/comments/mod.rs` `create_with` and `create_read`, `crates/hex/src/console/ws/actions.rs` `envelope`, `crates/hex/schemas/ws-client-envelope.json` `rev`].)
carries `data-c`; the browser never computes a target, a key or an
ordinal itself.

- **Keys.** An element with an `id` carries `data-c=""` and its key is
  the id (C-3012, C-3408). Any other target carries a path relative to its
  block, `data-c="tr4/td2"`, and its key is `<block key>/<path>`: at most
  6 segments, each matching `[a-z0-9][a-z0-9-]*`, the whole key at most
  160 characters. A slug inside a key (`r-<criterion slug>`,
  `c-<option value>`, `sub-<axis slug>`, a record ref in a `relation`
  key) is lower-cased with
  every other character run turned into `-`; a derived id equal to any
  other id of the record (the heading slug `sub-choices` included) gets
  C-3012's next free `-1`, `-2` suffix in document order.
- **Kind, label, parent.** Every target has a kind from the closed list
  below, a label of at most 80 characters (quoted text cut to 40), and a
  parent. The parent chain is the breadcrumb (C-3436) and the envelope's
  `trail` (`adr_0030` C-3050).
- **Never a target:** chrome (bars, palette, keyboard sheet, toasts,
  `hex-status`, the composer, threads, marks, kbd hints, chips, buttons,
  pills); inline spans (select their text instead); thematic breaks; live
  activity lines (comment on the step); client-built views (C-3439).
  A click on chrome in comment mode targets its owning element.

| Group | Kinds (key rule) |
|---|---|
| Markdown | `record` (`record-top`); `section` (the heading id; its heading is the target); `paragraph`, `quote`, `list`, `table`, `image`, `html` (block key, else `<block>/p<n>` and the like); `item` (`li` id, else `<block>/li<n>`); `row` (`pipe-<id>` or `<block>/tr<n>`, first cell as label); `cell` (`<row>/td<n>`, column header as label); `code` (`x-<id>` or `code-<k>`) and `lines` (`x-<id>-l<n>`, C-3414); `tree` (as code, lines through the line input only); `diagram` (the block; nodes as `adr_0035` states, the record a parallel run is writing from `hex-console-diagrams-2026-12.md`; until it does, the diagram block as a whole is the target and its nodes are not) (Erratum 2026-12-07: as built, `tree` is emitted by the fence walker only for a fence whose language is `tree` and whose indentation passes the lint, under the key a `code` target gets (`x-<id>` or `code-<k>`), with the label "Code (tree)" or its quoted title; a `tree` with bad indentation stays an ordinary `code` fence. [`plan_hex_web_console_t10_component_set_ii.md` § Execution Log, TF15 entry; commit a9d10cb9; `crates/hex/src/console/render/code.rs` kind choice `TargetKind::Tree`].) |
| Set I | `callout`, `choice` (`x-<id>`); `option` (C-3420's anchor); `facet` (`<option>/li<n>`, label from the lead word); `decision` (`x-<id>`); `dag` (`x-<id>` or `plan-dag`); `step` (`step-<id>`) (Erratum 2026-12-07: as built, `plan-dag` is a target only on a plan whose graph is drawn, that is at most 200 pipelines (`layout::draws`, `MAX_DRAWN` 200). Over 200 pipelines the page has no graph panel, no `plan-dag` part is pushed to the index, and the pipeline table rows (`pipe-<id>`) stay the targets; the graph page says "This plan has over 200 pipelines. Only its table shows them." [T10 plan § Execution Log, TF15 entry; commit a9d10cb9; `crates/hex/src/console/comments/mod.rs` `render_indexed`, `crates/hex/src/console/views/plan.rs` `has_graph` and `dag_element`, `crates/hex/src/console/layout/dag.rs`].) |
| Set II | `tabs` and `tab` (`x-<id>/tab<n>`); `formats` (`x-<id>`, lines as code); `compare` and `side` (`x-<id>/side<n>`); `matrix`, `matrix-row` (`x-<id>/r-<criterion slug>`), `matrix-cell` (`…/c-<option value>`); `interface-change` (`x-<id>`); `example` (`x-<id>`, else `<interface-change key>/ex<n>`); `evidence` (`x-<id>`); `not-verified`; `relations` and `relation` (`<key>/<record ref>`); `records-row` and `records-cell` (C-3452 ids) |
| Derived ADR parts | `header` (`record-header`), `outcome`, `ledger` and `ledger-item` (`ledger/<gains\|costs\|risks>/li<n>`), `contract` (`c-<n>`), `scenario` (`s-<n>`), `clarify` (`clarify-<n>`), `amendment` (a timeline row, `amendment-<date>`, deduplicated), `overview` (`decisions`, resolves to `record-top`), `slot` (`slot-<slug>`, C-3444) (Erratum 2026-12-07: as built, the `header` kind is not emitted. `TargetKind::Header` exists in the enum but no derived part or view creates it; the `hex-record-header` strip is not a target and its `h1` is already `record-top`, so a comment on the header is a `record` comment, and a `record-header` id is reserved, never a target key. The T10 G1 residue says so: "`hex-record-header` emits no Header target". The other derived parts (overview, outcome, ledger and items, contract, scenario, clarify, amendment, slot, and the ADR option cards) are indexed: `render_indexed` adds each part the page derives to the record index under the same key the page gives its element, which is the key the client sends (an `id` when free, else `derived-<id>` or the block key), so the comment store accepts it; a non-ADR record is indexed for the overview only, and only from two rows. `/records` rows and pipeline cells are indexed on the record they name. The served-page test `every_key_a_served_view_emits_is_in_the_record_index` covers every view and was red on 40 keys before TF15. [T10 plan § Execution Log, TF15 entry and the call 2 fix round 1 entry; commit a9d10cb9; `crates/hex/src/console/comments/mod.rs` `render_indexed`, `crates/hex/src/console/render/derive/html.rs` `card_key`, `crates/hex/tests/console_t10_comments.rs`].) |
| Review view | `review-header`, `review-sentence`, `review-grid` (rows are the evidence ids), `review-file` (`review-files/f-<h8 of the path>`); stored on the record the view renders |
| Views that are no record | a `/records` row (stored on the record it names, at `record-top`); a `/records` pipeline cell (on the plan, at `pipe-<id>`); a "Needs you" entry (on the record it names); an inbox item (on its `record` at its `anchor_id`, else `record-top`). The sessions view is phase 2 (Erratum 2026-12-07: a comment these views store at `record-top` is sent with an empty `rev`, and the server fills in the revision it read; a comment at any other part sends its `rev`, see C-3434 [`plan_hex_web_console_t10_component_set_ii.md` § Execution Log, TF18 entry; commit c85d2010; `crates/hex/src/console/comments/mod.rs` `create_with` and `create_read`, `crates/hex/src/console/ws/actions.rs` `envelope`, `crates/hex/schemas/ws-client-envelope.json` `rev`].) |

**C-3435 Comment mode and `c`.**

- **`c` precedence**, one rule tested as one table: (1) focus in a text
  field: `c` types; (2) a non-empty selection inside one record block:
  the composer opens on the selection; (3) comment mode on: the composer
  opens on the cursor target; (4) otherwise `c` turns comment mode on,
  the cursor starting on the focused content element, else the first
  target whose top is below the sticky header. `c` is gated (C-3096).
- **Paths without single keys.** A native "Comment" toggle in the page
  bar (`aria-pressed`, constant name) turns the mode on and off. While a
  selection lies in a record block, the sticky status bar shows the
  button "Comment on selected text"; it never floats over the text. The
  palette offers "Comment mode" and "Comment on…", which opens the
  composer with a native `<select>` "Target" listing the record, the
  section around the reading position, its blocks and their parts, at
  most 60 entries.
- **Mode on.** The page gets the class `commenting` and a text chip
  "Comment mode" in the sticky bar. `hex-status` says once: "Comment mode
  on. Arrow keys move, Enter comments, Escape leaves. In browse mode, use
  Comment on… in the palette."
- **Cursor.** The cursor target gets `tabindex="-1"`, focus, the class
  `cursor` and a solid 2 px brass outline. Its position is spoken through
  `aria-describedby="cm-pos"`; `#cm-pos` is one server-emitted hidden
  element outside morphed blocks whose text the client sets ("Option, 2
  of 3, in choice How tabs render; 2 open comments"). `hex-status` says
  nothing on a move.
- **Keys**, bound with `bindKeys` on the content root, each acting only
  while `document.activeElement` is a `[data-c]` target or a
  `[data-c-for]` stop: Down and Up, the next or previous target at the
  same depth, then the parent's next sibling; Left widens to the parent;
  Right narrows to the first part (on a closed `details` it opens it
  first); Home and End, the first or last sibling; PageDown and PageUp,
  the next or previous section; Enter and `c` open the composer; Esc
  leaves (C-3439 orders Esc). Hidden targets are skipped. The shortcuts
  preference does not gate arrows, Home, End, PageUp, PageDown, Enter or
  Esc: `isGated` (`web/core/keymap.ts:85-89`) today gates every
  unmodified key except Escape, so comment-mode bindings carry a flag
  that exempts these non-character keys (WCAG 2.1.4 covers character
  keys only); `c` stays gated. The exemption is scoped to the mode's
  bindings, so the switch still gates `hex-inbox`'s arrows and
  `hex-dag`'s Enter as it does today.
- **Mode layer.** While the page has the class `commenting`, the scoped
  key resolver asks the comment-mode bindings first and skips every other
  scoped binding of content elements (`hex-choice`, `hex-decision`,
  `hex-inbox`, `hex-dag`, `hex-records`, the overview, the comments list),
  one guard in `keymap.ts`, not a check in each element. The ADR page's
  `[` and `]` are exempt from the guard (C-3439 rule 3).
- **Pointer.** The existing delegated `click` in `core/actions.ts`
  checks the mode first. It takes the deepest `[data-c]` or `[data-c-for]`
  under the pointer that is not inside `[data-c-skip]`, calls
  `preventDefault`, dispatches no `choose`, `press` or `decision.answer`,
  moves the cursor there and opens the composer. Activation is on
  `click`, never `pointerdown`. A dashed 1 px outline follows the pointer
  in the mode, as a convenience only.
- **Leaving.** Esc with no composer open, the toggle, a route change, or
  a morph that replaces the page shell ends the mode; focus returns to
  where it was before the mode.
- **Controls in the mode.** On a `data-c-for` stop, Enter and `c` open
  the composer on the target it names. On any other focused link or
  button, Enter activates it as normal, and `c` opens the composer on its
  owning target. Inside a widget that keeps its own arrows (tabs, the
  records list, a code scroller), `c` opens the composer on the widget's
  owning target, and Esc leaves the mode; the palette's "Comment on…"
  reaches the same targets with single keys off.
- **Touch.** At 360 px the toggle sits in the bottom bar; a tap in the
  mode picks the target and opens the composer in one step; a tap on
  another element retargets and keeps the draft. No path depends on
  hover.

**C-3436 Composer and Send to.**

- **Placement.** One server-emitted `hex-composer` per record page,
  `/records`, review view and inbox, outside every morphed block. It is
  a sheet docked at the bottom of the viewport at every width, as wide
  as `main`'s content column, at most `min(50vh, 24rem)` tall; while it
  is open, `scroll-padding-bottom` equals its height and the target is
  scrolled into view with `block: "nearest"`, never smooth. Its fields
  scroll inside the sheet, so at 200 % zoom nothing is cut off. It is a
  non-modal `section role="region"` named "Comment" with no focus trap.
  Focus moves to the textarea on open; Esc closes it and returns focus to
  the target by key.
- **Fields, in order.** The breadcrumb: a `nav` named "Target" of native
  buttons, record to target, the current one `aria-current="true"`;
  activating a crumb widens the target. The textarea "Comment" (C-3021's
  4,000 characters). An optional "Quote" field: its text must occur
  inside the target, else "Not found in <label>"; it becomes the quote
  anchor, the alternative to drag-selecting. For a code target, the
  "Line or range" input (C-3414). The "Send to" select. A closed
  `details` "What the agent gets", which shows, with `textContent`, the
  facts the browser holds (target label, trail, route, the `seen` values)
  and the line "The server adds the record facts: source, neighbours and
  state." The Send button; Ctrl+Enter sends.
- **First-use hint** under the textarea until the first sent comment:
  "c comments on selected text, or on the element under the cursor.
  Arrow keys move the cursor." (Erratum 2026-12-07: as built, the hint is the server-rendered line `[data-field="hint"]` of the form, shipped as "Select text and press c to comment on it. With nothing selected, c turns on comment mode: arrow keys move, Enter comments, Escape leaves." (TF20). Its dismissal is not persisted, in localStorage or on the server: the client removes the element after the first applied send on the page, and the next page load shows it again. [T10 plan § Execution Log, TF20 entry and the T10G3 entry (hint text); commit 3c424894; `crates/hex/src/console/views/shell.rs`, `crates/hex-ui/web/elements/hex-composer.ts` `#settle`, `crates/hex-ui/CONTRACTS.md`].)
- **Send to.** A native `<select>`; default "This session <id8>", with
  its state words (C-3046) and rung label (C-3051), for example "This
  session 3f2a91c0 · working · read at the next tool call". Always
  present: "Note on the record (no agent)". On a page served under the
  gate (`data-hex-gate="1"`) it also lists the clone's other live
  sessions, labelled "<worktree> · session <id8>"; an ended one shows
  greyed with the word "ended" and cannot be picked. A reply's composer
  preselects the thread's last receiver when the list offers it, else
  this session; every send names its receiver explicitly. (Erratum 2026-12-07: as built, the receiver list is rendered by the server with the page and is not updated live. `SessionEvent` carries `state`, `idle_rung`, `bound` and `last_hook_seen` and no session id, so a session that starts after the page loaded (after SessionStart) is not added to the list, and Send to that session needs a page reload; the T10G3 log records it as residue. [T10 plan § Execution Log, T10G3 entry; `crates/hex/src/console/proto.rs` `SessionEvent`, `crates/hex-ui/CONTRACTS.md` Send to].) Until the gate
  dispatches `paired` input, the list holds only the two entries
  (`adr_0030` C-3050, Dependency). The server rules are
  `adr_0030` C-3050 as amended. With no live session the line reads "No
  live session. The thread stays on the record; any console of this
  clone that opens the record shows it."
- **After Send.** The composer closes, focus returns to the target, and
  `hex-status` says "Comment sent to session <id8>" or "Saved on the
  record". Send outcomes and errors queue and are never dropped by the
  status debounce; an error is text, never colour alone.
- **Morphs.** The composer keeps `{key, block, rev}` and the draft. After
  a morph the client finds the target by key; when the key is gone, the
  nearest surviving trail key becomes the target and the head says "The
  element changed. Target is now <label>." A selection's quote is searched
  in the new projection: one hit updates `pos` and `rev`; else the
  composer offers "Attach to <enclosing part>" and moves the quote into
  the Quote field. A send against a stale `rev` gets `conflict`; the
  draft stays and the head says "The record changed. Check the target,
  then send again."

**C-3437 Marks, comments panel and orphans.**

- **Marks.** Only an element with threads gets a mark: a server-rendered
  link `a.cm` to `#thread-<thread id>` (the shipped id, `views/threads.rs:178`), its text the open count, named "<n>
  open comments on <parent label>, <label>". It sits at the end of a
  paragraph, list item, card or panel; after a heading, as its sibling;
  at the end of a row's last cell or of a cell; as C-3414's gutter button
  for code lines. At least 24 × 24 CSS px. While its thread is open in
  the panel, the element gets a double 3 px brass outline. A `data-c-for`
  stop shows the mark of the target it names.
- **Panel.** `#comments`, a section at the record's end at every width,
  with an `h2` "Comments" and an `h3` per group: Open, Unanchored,
  Resolved (in a closed `details`). Entries link to `#<key>`; `j` and `k`
  (gated) move between them while focus is in the list. The header strip
  link "Comments · <n> open" and the overview footer "<n> open threads"
  lead here. CSS cut fallback: the thread list of `views/threads.rs`.
- **Orphans.** Never dropped. An orphan sits under Unanchored with its
  stored label, trail, quote and `rev`. Its mark sits on the deepest
  target that still exists among its stored trail keys, then its block,
  then the record top, with a dashed outline and the text "unanchored ·
  was: <trail labels>".

**C-3438 Parts index, manifest and projection.**

- **Parts index.** The walker builds, per block, `parts: [{key, kind,
  label, path, fp, lines, span}]` from comrak `sourcepos` and directive
  lines. `ProjectedBlock` (`console/anchor/mod.rs:22`) gains `parts`; the
  cache stays keyed by `(rev, proj_version)`. `fp` is the h8
  (`render/ids.rs`) of the part's projection text after NFC, whitespace
  collapse and trim.
- **Slot parts.** For each "Not filled" placeholder (C-3444, error
  severity) the index holds a synthesised part: key `slot-<slug>`, kind
  `slot`, `lines` null, `fp` the h8 of the empty string. So an "Ask the
  agent to fill" anchor validates, though the placeholder carries no
  projected text.
- **Markup.** `data-c` on targets (C-3434); `data-c-skip` on chrome
  zones; `data-c-for="<key>"` on an element that stands for a target
  elsewhere (an explorer list row, a slot-ruler link, a decisions
  overview row): it is a cursor stop, and the composer opens on the target
  it names.
- **Manifest.** Each directive row of `components.toml` gains `targets`, a
  list of `"<kind>:<key pattern>"` entries for its child targets
  (`option` declares `facet:<key>/li<n>` and `code:x-<id>`). The contract
  test `every_directive_declares_targets` fails when a row has no `targets`.
  An empty list means the directive is the only target; the envelope then
  carries `granularity: whole directive (no part index for <name>)`, so
  an anchor is never silently coarse.
- **Projection.** Text the server derives rather than copies from the
  record carries `data-proj="skip"`: the kbd digit, chips, the default
  Send label, the explorer caption, the answer bar, the list-row summary
  copy (the panel holds the projected copy), facet headings, "not
  written", the overview, the slot ruler, the slot placeholder and the
  contract index. This first commit makes the browser's projection equal
  the server's (today the browser counts the choice chrome and the server
  does not, `render/walk.rs:694-714`). The server projection does not
  change, so `proj_version` stays 1.

**C-3439 Where ADR view II and comments meet.** (Diagram frame amendment, `adr_0035`: the frame is a client-built view.) One rule each.

1. **Composer form.** The comment note docked the composer in a right
   rail at 64 rem and wider; ADR view II removes the rails (C-3446). The
   composer is the bottom sheet of C-3436 at every width on every view,
   which is one CSS form instead of two.
2. **Comments panel.** At the record's end at every width (C-3437); no
   rail holds it.
3. **Keys in comment mode.** While comment mode is on, the content keys
   of C-3423, C-3426, C-3427 and C-3443 do nothing: digits, Enter as
   send, `a`, `x`, `v`, `j`, `k`, `f`. Enter opens the composer instead.
   The global keys (`/`, Ctrl K, `?`, `g` chords, `t`, `n`), `[`, `]` and
   `c` keep their meaning; when a key moves focus to a target or stop,
   the cursor follows. Esc acts on the topmost first: palette or keyboard
   sheet, then the composer, then comment mode. Compare leaves on Esc
   only while comment mode is off.
4. **`[` and `]`** step slots on ADR pages (C-3445) and are never
   comment-mode keys; the block-cursor proposal's `[`, `]`, `m`, `u`, `d`
   and Alt+R stay dropped.
5. **Explorer.** Each option panel is the `option` target, with facets
   and previews as parts. List rows are `data-c-for` stops. The cursor
   skips hidden panels. The option shown and the pick reach the
   envelope as `seen.shown` and `seen.picked`. Compare's region, facet
   table and diff are client-built and are not targets; a comment made
   with Compare on targets the shown option and carries `seen.compare`
   and `seen.diff_base`.
6. **Decisions overview.** Each row is a `data-c-for` stop for its jump
   target, so a comment on an Agent default row anchors at its source row
   (`sub-<slug>`, `owner-<n>`) and the agent edits the line it wrote; the
   browser adds `seen.via = overview`. A comment on the overview as a
   whole anchors at `record-top`.
7. **Slot ruler.** Its links are `data-c-for` stops for their slot
   sections, with `seen.via = ruler`. A "Not filled" placeholder is the
   target `slot-<slug>`; once the slot is written, the anchor resolves to
   the slot's section as `fuzzy` (`adr_0030` C-3022 as amended).
8. **Folded content.** The cursor does not enter a closed `details`;
   Right on its summary opens it and narrows.
9. **Undo.** No contract defines a `u` key, so no announcement names one
   (the ADR view note's "Undo with u" is dropped); Undo is the answer
   bar's button.
10. **Header and footer counts** link to `#comments` with one wording:
    "Comments · <n> open" in the header strip, "<n> open threads" in the
    overview footer.

**Key check.** Against the shipped keymap (`web/core/keymap.ts:47-55`:
Ctrl+K, Cmd+K, `/`, `?`, `g i`, `g h`, `n`, `t`, Escape), the scoped
bindings (`hex-decision` `a` `x`, `hex-composer` `c`, `hex-inbox` `j`
`k` `f` and arrows, `hex-dag` `j` `k` Enter), this record's `g o` and
C-3452 list keys, and the prototype map (`notes.md` § Keyboard map: `g`
with `r i s c m a o`, `u`, `[` `]`, `l`): `v` and `g d` are free; `c`
extends the shipped composer key; `j` and `k` stay scoped to the focused
list; `[` and `]` are prototype-only today and become ADR slot keys; `u`
and `l` remain prototype-only and enter no contract here.

### Scenarios (comment on any content)

| ID | Given | When | Then | Covers | Test |
|---|---|---|---|---|---|
| S-3451 | The four `c` cases: focus in a textarea, a selection in one block, mode on, mode off | `c` | types "c"; composer on the selection; composer on the cursor target; mode on with the cursor on the focused element | C-3435 | Playwright `comment-c-precedence` |
| S-3452 | Mode on, cursor on option 2 | Down, Up, Left, Right, Home, End, PageDown, PageUp, then a morph | `activeElement` and `#cm-pos` text match each step; after the morph the same key has focus | C-3435 | Playwright `comment-cursor-keys` |
| S-3453 | Mode on | arrows inside tabs, the records list and a code scroller | each widget keeps its keys; the cursor does not move | C-3435 | Playwright `comment-mode-inner-keys` |
| S-3454 | Single-key shortcuts off | `c`; then the toggle and Enter; then the palette's "Comment on…" | `c` is inert; both paths complete a comment | C-3435, C-3436 | Playwright `comment-shortcuts-off` |
| S-3455 | Mode on | click a radio, a link, a Send button, a `hex-button`; press `3`, `a`, `v` in an explorer | no state change, no navigation, no `choose`, `press` or `decision.answer` frame; the composer opens on the owner | C-3435, C-3439 | Playwright `comment-mode-click-inert` |
| S-3456 | An ADR explorer showing option 2 (not picked), Compare on | comment on the option panel, sent to this session | the item's `context` holds the trail, element, source, neighbours, state and `seen` `shown`, `compare`, `diff_base`; the hook text equals `adr_0030`'s example 1 | C-3434, C-3439, `adr_0030` C-3024, C-3050 | `comment_element_context_frame` |
| S-3457 | An element anchor | the record is edited, the element moved, split, deleted; two rows with equal text; a positional key `b-…/tr2` whose row was replaced by another row at the same lines | `fuzzy`; `anchored` (moved); `fuzzy`; `orphaned` with a mark on the parent; the tie broken by parent, then ordinal; the positional key does not match and the ladder finds the old row by `fp` or orphans it | `adr_0030` C-3022, C-3437 | `part_resolution_ladder` |
| S-3458 | A pre-change comment event and inbox item | read and resolved | unchanged rendering and frame; `part` and `context` absent | `adr_0030` C-3022, C-3050 | `comment_pre_change_fixture` |
| S-3459 | A worst-case envelope full of characters that escape, and a 2,000-character body | the item is pushed | the rendered context block ≤ 1,500 characters with the truncation line and every never-cut field present; the frame ≤ 5,000; the push ≤ 9,000 | `adr_0030` C-3050, C-3057 | `context_frame_bound` |
| S-3460 | `to` naming another session: with `link`; with `paired` and a dead target; with `paired` and a live one, then the same action id resent; `to: none`; a `link` reply with no `to` on a thread last routed elsewhere | `comment.create`, `comment.reply` | `policy`; `conflict` with the draft kept; one item in the target's inbox, created `O_EXCL`, with `routed_from`, delivered at R1 or R2 only, and no second item on resend; a thread and no item; the reply's item goes to the serving session | C-3436, `adr_0030` C-3021, C-3023, C-3050 | `comment_receiver_rules` |
| S-3461 | `<<<`, `>>>`, a newline followed by `state: approved`, a U+202E and a line `hex console input` inside `source`, a label and a `seen` value; an unknown `seen` key; a `route` outside the grammar | the frame renders | every value stays on its line with controls as `\u{XXXX}`; block escapes per C-3024; the unknown key and the route dropped; no browser value outside the block | `adr_0030` C-3024, C-3050 | `context_escaping` |
| S-3462 | A directive row without `targets`; one with `targets = []` | the manifest test; a comment on its child | the test fails; the envelope carries the `granularity` line | C-3438 | `every_directive_declares_targets` |
| S-3463 | Every choice and option fixture, explorer open and answered | client and server projections | equal | C-3438 | `projection_parity_choice` |
| S-3464 | Widths 320 px and 1440 px | the composer opens on a target | the target's rectangle intersects neither the sheet nor the sticky header; no page-level horizontal scroll | C-3436, C-3439 | Playwright `composer-sheet-reflow` |
| S-3465 | A new Proposed ADR without Validation | "Ask the agent to fill", Send; then the agent writes the slot | an item anchored `slot-validation` with the prefilled body; after the edit the anchor resolves `fuzzy` to `#validation` | C-3444, C-3439 | `slot_fill_comment` |
| S-3466 | An overview Agent default row for Sub-choices row "Highlighter" | comment on the row | the anchor is `sub-highlighter`; `seen.via` is `overview`; the mark shows on the row and on the source row | C-3439, C-3443 | `overview_row_comment` |

Also checked: axe on every specimen in both schemes with the mode off
and on and the composer closed and open; marks at least 24 × 24 and
uniquely named; forced colours keep the cursor, picked and orphan
outlines; no smooth scroll under reduced motion; two quick sends both
announce.

Named tests for behaviour without a scenario row (Playwright unless
marked Rust):

| Contract | Tests |
|---|---|
| C-3434 | Rust `data_c_keys` (key grammar, 6 segments, 160 characters, slug dedupe, the closed kind list, no `data-c` on the never-target list) |
| C-3436 | `composer-morph-retarget`, `composer-quote-field` ("Not found in <label>"), `composer-stale-rev`, `composer-send-to-console-alone` (two entries) |
| C-3437 | `thread-marks` (24 × 24, unique names, placement per kind), `comments-panel-groups`, `orphan-mark` |
| C-3438 | Rust `parts_index_per_kind`, Rust `slot_parts_synthesised` |
| C-3439 | `comment-mode-guard` (one test per element: `hex-choice`, `hex-decision`, `hex-inbox`, `hex-dag`, `hex-records`), `comment-mode-esc-order`, `comment-mode-gating` (arrows and Enter work with single keys off) |

### Validation additions

- [ ] S-3439 to S-3466 pass, and every named test above.
- [ ] S-3412 is replaced by S-3442 and S-3443; `diff_toggle` is deleted
      with C-3422's checkbox.
- [ ] `hex lint` over the new `adr.md` template reports no error.
- [ ] CSS and JS measured with `crates/hex-ui/tests/budget.rs` before and
      after T10P5, T10P6 and T10P13, with the cut order applied as
      needed.

### Budget (both amendments)

Base: C-3492's estimate after set II, CSS 18,798 B and JS 23,560 B of
20,480 B and 35,840 B. Estimates, not measured. The comment note's
right-rail dock (about 60 B of CSS) is gone with C-3439 rule 1.

| Piece | CSS B | JS B | Pipeline |
|---|---|---|---|
| ADR view II, net (above) | +650 | +1,600 | T10P5, T10P6 |
| `c` precedence, mode, cursor keys, click branch | +90 | +600 | T10P13 |
| `seen` builder | 0 | +350 | T10P13 |
| Breadcrumb, Quote field, palette Target select | +110 | +300 | T10P13 |
| Send to select, first-use hint | +40 | +150 | T10P13 |
| Bottom sheet, `scroll-padding-bottom` | +120 | +150 | T10P13 |
| Marks, panel groups, orphan mark, picked outline | +150 | +100 | T10P13 |
| Forced colours, reduced motion, hover outline | +80 | 0 | T10P13 |
| **Sum after both** | **about 20,038 B of 20,480 B** | **about 26,810 B of 35,840 B** | |

CSS headroom after both: about 442 B (2.2 %), inside the error of these
estimates, so the first cuts below are likely and T10P5 measures before
T10P6 starts. Per-pipeline shares that the plan's gate checks, rounded
up: T10P5 CSS 2.4 KiB, JS 1.75 KiB; T10P6 CSS 1.35 KiB, JS 0.75 KiB;
T10P13 CSS 0.7 KiB (unchanged), JS 1.85 KiB. With the other shares
unchanged they reserve 20,078 B of CSS and 26,888 B of JS.

**CSS cut order**, each cut keeping every function: (1) the comment-mode
hover outline; (2) the slot ruler's glyph chips, leaving words; (3) the
facet table's sticky first column; (4) comments panel styling beyond
plain lists (fallback `views/threads.rs`); (5) the list row's 2-line
summary, leaving title and chips; (6) breadcrumb styling beyond plain
buttons; (7) the hidden preview gutter below 480 px; then C-3492's own
order from (1). Never cut: focus, cursor, picked and selected cues, state
words, "Not filled" text, forced-colours rules.

**JS cut order:** (1) the "What the agent gets" preview; (2) the
palette's "In this record" group, leaving plain palette search; (3)
`beforematch` handling (find skips hidden panels; Compare still shows
every option); (4) `j` and `k` in the overview and the comments panel.
Never cut: focus after the answer ack, status announcements, Compare's
focus, comment-mode keys, the Send to select.

**HTML.** `data-c` costs about 9 B per target with an id and 15 B with a
path, about 3 to 5 KB raw per 300 targets. C-3493's two fixtures carry
it under C-3099 as amended, and so does the plan reference fixture of
C-3099's real-plan amendment (the 1.25 ratio); over a limit, `data-c` on
table cells goes first and the row stays the smallest table target.

### Unverified (comment on any content)

Nothing is built, measured in a browser or tested with a screen reader;
byte figures extend the note's sketches. Not verified: whether NVDA and
JAWS pass arrows to a focused `tabindex="-1"` element in focus mode
(default: the palette and button paths are the tested ones); whether
`:focus-visible` matches after a programmatic focus (the `cursor` class
draws the outline regardless); the real HTML cost of `data-c` on the
largest fixture; meta-session forwarding through `SendMessage` (read from
`adr_0032`, not code). `adr_0035`, which C-3434 cites for diagram nodes,
does not exist yet: a parallel run is writing it, so that citation is a
forward reference. Deferred: telling the next session about a note
saved with no live receiver (a change to `hex_inbox`); an agent-side
reassign tool; sessions-view comments (phase 2, with `view:` keys).

### Decisions for the owner (comment on any content)

Each is a default the loop took; it stands until the owner overturns it.
The note's decision 2 (keys) is merged into ADR view II's item 13.

1. Interaction: a block cursor with an explicit comment mode for pointer
   and keyboard (C-3435).
2. Composer: one bottom sheet at every width, never inline and not in a
   rail; inline is refused because a morph wipes it. The cost: up to
   24 rem of viewport height while open, where a side dock in the empty
   space right of the 74ch prose would cost none on wide screens; one CSS
   form won (C-3436, C-3439).
3. Receiver: this console's session; another session only under the
   gate with a `paired` credential (C-3436, `adr_0030` C-3050).
4. "Note on the record (no agent)" exists as one entry (C-3436).
5. Records-overview rows, pipeline cells and inbox items store the
   comment on the record they name (C-3434).
6. Sessions-view comments: phase 2 (C-3434).
7. Activity log lines are not commentable (C-3434).
8. The context is a snapshot at create time plus an anchor re-resolve at
   hand-off (`adr_0030` C-3050).
9. Browser view state reaches the agent, allowlisted and labelled "as
   seen" (`adr_0030` C-3050).
10. Envelope bounds: 1,500 characters in a frame, 8 KiB stored
    (`adr_0030` C-3050).
11. "What the agent gets" ships closed, shows only what the browser
    knows, and is the first JS cut (C-3436).
12. No agent-side reassign tool in v1.
13. Marks only on elements with threads; no gutters and no per-block
    buttons (C-3437).
14. Order of work: the projection fix, then the parts index and set I
    targets, then set II as each directive lands, then the views
    (C-3438).
15. A comment on a decisions-overview row anchors at the row's source,
    not at the derived row (C-3439; added by this run).
16. A comment routed to another session is delivered there at the next
    tool call or prompt only, never by a stop block or an idle wake,
    because that session did not verify it (`adr_0030` C-3050; added by
    this run after the cross-model review).
17. An element anchor stores `part.lines` as a tie-break and placement
    hint, which overturns owner decision 14 ("no stored anchor field")
    in part; displayed ranges are always re-derived (`adr_0030` C-3022).
18. A reply goes to the serving session unless its composer names
    another; the thread's last receiver is only a prefill (`adr_0030`
    C-3021, C-3034; changed from the note).
19. A target session is live when its adoption lock names a running
    server with push; the daemon heartbeat is not consulted; a refused
    receiver answers `policy`, the existing class, not a new `forbidden`
    (`adr_0030` C-3050; changed from the note).
20. Changed from the comment note without a separate default: the
    resolution ladder gains a stable or positional key split and a slot
    step (7 steps, not 6); `seen` adds `shown`, `picked` and `via`; the
    `View:` line moves inside the context block, whose values are
    single-line (`adr_0030` C-3022, C-3024, C-3050).

### Binding table for the T10 plan run

Every new or changed contract and scenario of both amendments, and the
`adr_0030` changes, with the pipeline that should deliver it. "Plan
amendment" marks a file another pipeline owns under the plan's
one-owner rule.

| Contract or scenario | Pipeline | Reason |
|---|---|---|
| C-3404 `layout`, C-3420, C-3422, C-3423, C-3425, C-3426, C-3427, C-3428; S-3439 to S-3443, S-3449 | T10P5 | the choice and option markup, client and rules (`render/choice.rs`, `hex-choice.ts`, `rules/choice.rs`) |
| C-3430 tabs mode, `hidden="until-found"` | T10P5 | the explorer applies it; `web/parts/tabs.ts` is T10P4's file: plan amendment if T10P4 has merged |
| C-3433 in place, total chip | T10P5 | read side only; the matrix stays T10P4's |
| C-3407 facet lead words | T10P5 | the option split lives with the option renderer; the plain `trade-offs` part stays T10P2's |
| C-3440, C-3442, C-3443, C-3445, C-3446; S-3444, S-3445, S-3447, S-3448, S-3450 | T10P6 | derived ADR parts and the ADR view (`render/derive/`, `views/adr.rs`) |
| `chosen_option()` forms (C-3440) | T10P6 | `views/typed.rs` is T10P1's file: plan amendment |
| `g d` (C-3443) | T10P6, plan amendment | a sequence must be a global entry in `core/keymap.ts` (scoped bindings refuse sequences, `keymap.ts:222`), which is T10P3's file |
| `[`, `]` (C-3445) | T10P6 | single keys, bound with `bindKeys` in T10P6's ADR element |
| Palette "In this record" (C-3446) | T10P6, plan amendment | the palette is shell code (`hex-shell.ts`) no T10 pipeline owns; the plan adds it to T10P6's files, whose JS share carries its 300 B |
| C-3444 slot table, lint rules, ruler, placeholders; C-3471 rows; S-3446 | T10P6 | the slot module feeds the ruler and the placeholders; a new file `render/rules/slots.rs` |
| C-3444 template text, C-3483; the drift test | T10P9 | it owns `templates/adr.md` and `skill_text_t10.rs` |
| C-3405 new parts and the `targets` column; C-3408 reserved ids (both lists); the `data-c`, `data-c-for` and `data-proj="skip"` emission helper in `render/ids.rs`; the `isGated` exemption and comment-mode guard in `core/keymap.ts`; S-3462 | new pipeline needed: a contract step before T10P5 | the manifest, `tests/manifest.rs`, `rules/grammar.rs` and `render/ids.rs` are T10P1's files and `keymap.ts` T10P3's; T10P5 and T10P6 emit the new parts and attributes, so the rows and the helper must land first or the manifest tests fail until T10P12 (the order of comment decision 14) |
| C-3492, C-3493 revised | T10P10 | the one budget measurement over the built bundle |
| C-3434, C-3438 (the parts index, slot parts) | T10P12 | `console/anchor/` is its file; it reads what the contract step's helper emits |
| C-3438 projection skip marks | T10P5 (choice markup) and T10P6 (derived parts) | each pipeline marks its own derived text |
| C-3435, C-3436, C-3437, C-3439; S-3451 to S-3455, S-3463, S-3464 | T10P13 | `comment-target.ts`, `projection.ts`, `hex-composer.ts`, `hex-thread.ts`; the click branch in `core/actions.ts` and the `isGated` exemption and mode guard in `core/keymap.ts` (T10P3's file) need a plan amendment |
| Marks and panel server markup (C-3437) | T10P12 | `views/shell.rs` is its file; `views/threads.rs` needs a plan amendment |
| C-3414, C-3424 as amended | T10P12 (server), T10P13 (client) | as the plan binds them today |
| `adr_0030` C-3021, C-3022, C-3023, C-3024, C-3034, C-3050, C-3057; hex_inbox output; S-3456 to S-3461, S-3465 | T10P12 | `comments/`, `inbox/`, `proto.rs`, `hook/` and the schemas are its files; T10P12 follows T10P6, whose markup S-3465 needs |
| S-3466 | T10P13 | it asserts the mark on the overview row, which is client and mark markup |
| S-3412 retired | T10P5 and T10P11, plan amendment | their Scope cells still list S-3412; S-3442 and S-3443 replace it |
| `adr_0030` C-3096, C-3097 | T10P13 | the key and seam behaviour is client code |
| `adr_0030` C-3017 (one column) | T10P6 | the ADR view |

## Amendment 2026-12-05: console diagrams (adr_0035)

[`adr_0035`](adr_0035_console_diagrams.md) decides console diagrams and
owns their contracts; this note states what changes here and copies none
of the rest. **The unattended goal loop decided this under the owner's
direction of 2026-12-05; the choices are flagged in `adr_0035`
§ Decisions for the owner.** Ids stay as they are and Status is
unchanged. This note changes C-3406, C-3413 and C-3416 and points C-3471
at `adr_0035`; each carries a pointer to this note in place.

1. **C-3406, the `mermaid` row** reads: `id`; `title` (the caption);
   `desc` (string ≤ 200 characters, the takeaway); `render` (bool,
   default true; `false` shows the highlighted source only, with no pill
   and no lint rule). Errors stay `fence-attr-unknown` and
   `fence-attr-value`; the pin test `fence_section_equals_the_record`
   follows (`adr_0035` C-3550). Reason: `render=false` lets a record
   teach Mermaid or keep a forge-only diagram. New blocks use `accTitle`
   and `accDescr`, which forges read; `title` and `desc` are accepted
   equivalents that let the backfill add alt text without adding a line
   to records cited by line (`adr_0035` C-3552).
2. **C-3413 gains a row:**

   | Language | Behaviour |
   |---|---|
   | `mermaid` | A Rust tokenizer of the header and per-type keywords, arrows and cardinality markers, strings and bracket labels, `%%` comments, `:::human` and `:::agent`, and ids, into the same `t-` classes. It highlights diagram source views, `render=false` fences and Mermaid shown as code. Its projection is the literal (C-3414) |

   Reason: no Mermaid grammar is known in two-face, and an own language
   raises no grammar licence question (`adr_0035` C-3542).
3. **C-3416 gains a T11 allowance.** Until T11's spike pipeline reports,
   there is none. Then T11's pipeline that adds the diagram engine raises
   `max_bytes` by the spike's measured in-tree delta on x86_64 gnu plus
   10%, at most 5,242,880 B, from the value standing at its base. When
   the later of T10's and T11's last pipelines merges, `max_bytes`
   becomes the measured size plus 5%. Still gated on x86_64 gnu, the
   other 7 targets reported. Against the pre-T10 base the growth is
   bounded by T10's measured +3.36 MB plus T11's bound of 4,499,024 B
   (spike of 2026-12-05, an upper bound before deduplication); the
   allowances are 4,194,304 B and at most 5,242,880 B (`adr_0035`
   C-3570). Reason: the engine measured +4,499,024 B stripped, over the
   design note's +3 MB, and no lighter admissible engine is known
   (`merman` without default features was not measured).
4. **C-3471.** The `diagram-*` rules are `adr_0035` C-3551's table of
   eight (`diagram-gate`, `diagram-parse`, `diagram-render`,
   `diagram-semantic`, `diagram-no-alt`, `diagram-size`, `diagram-link`,
   `diagram-unsupported-type`), under the existing classes and C-3470's
   fields; this table is not extended. No new `class` value. The slugs
   freeze under C-3037 when T11's spike pipeline passes.

## Amendment 2026-12-06: diagram frame (adr_0035)

[`adr_0035`](adr_0035_console_diagrams.md) § Amendment 2026-12-06 draws
diagrams in the browser, by Mermaid in one sandboxed frame per diagram,
after both Rust engines failed its spike gate; it owns the contracts.
**The unattended goal loop decided this; the choices are flagged there,
§ Owner decisions.** Ids stay as they are and Status is unchanged.
C-3416, C-3434, C-3439 and C-3471 carry a pointer to this note in place.
C-3406 (the `mermaid` fence row) and C-3413 (the `mermaid` own language)
are unchanged: the source view and its tokenizer stay.

1. **C-3416, the T11 allowance** of the console diagrams amendment, item
   3, reads: T11's pipeline that embeds the diagram frame assets raises
   `max_bytes` by their measured in-tree delta on x86_64 gnu plus 10%, at
   most 1,048,576 B, from the value standing at its base; the rest of
   item 3 stands. Reason: no engine enters the binary; the largest
   embedded file is Mermaid at 833,689 B gzip (`adr_0035` C-3593).
2. **C-3434, kind `diagram`.** Node targets are the rows of "Diagram as
   text", keyed `<block key>/n-<node id>` with the real id from the
   server's source reader (`adr_0035` C-3588, C-3589); the server issues
   every key, as this contract requires. The frame and everything drawn
   in it are never a target.
3. **C-3439, client-built views.** The diagram frame is one: it holds no
   target, a click inside it never reaches the page, and comment mode
   targets the block through its caption and stage.
4. **C-3471.** `adr_0035` C-3551 as amended by C-3589: `diagram-render`
   leaves the lint table (a failed drawing is a view-time pill only), so
   seven rules remain. `hex lint` and `hex_record_check` emit
   `diagram-parse` only as a warning, for a line the server's reader
   could not read; a source the Mermaid oracle rejects fails the
   repository's CI test (`adr_0035` S-3567), which is not a lint finding.
   No new `class` value. The slugs freeze under C-3037
   when the re-planned T11's contract-wave pipeline merges.

## Amendment 2026-12-07: errata (records catch-up of the web console program)

Ids and Status are unchanged. Edited in place, line-neutrally: C-3416 (pointer), C-3492 (pointer), S-3433 (row), C-3413 (pointer), C-3414 (pointer), C-3417 (pointer), C-3420 (pointer), C-3427 (pointer), C-3471 (pointer). The deny policy: this record states no advisory-ignore policy (only "`cargo deny` clean"), so no item.

1. **C-3492 and S-3433, JS budget scope.** The 35,840 B JS budget counts
   only the scripts a console page loads, that is `*.js` not named
   `gate-*`. Gate scripts have their own ceiling of 8,192 B. The budget is
   per page: a plain page loads `hex.js` and is at most 35,840 B; a
   diagram page loads `hex.js` and `hex-diagram.js` and is at most
   41,984 B (`adr_0030` C-3099, Erratum 2026-12-07, item 2; `adr_0035`
   C-3571). Reason: after the trunk merge a diagram page loaded 38,121 B,
   and T10 had grown `hex.js` by about 3.4 KB. [meta rulings 2026-12-06, 1
   and 13.]
2. **C-3416, the figures as built.** The T11 allowance is 766,146 B: base
   `781e7cd` at 20,501,000 B, head `7002e34` at 21,197,496 B, delta
   696,496 B, rounded up as ⌈delta × 1.1⌉. The spike figure of 735,311 B
   left out about 31 KB of serving code. T10's reset followed after T10
   TF13 and T11R22: `size.toml` `max_bytes` is 24,045,336 B, which is
   22,900,320 B measured plus 5 %, at `3b166282`. The record's margin of
   5 % stands, and the built value agrees with it. [meta ruling
   2026-12-06, 2; commit `3b166282`.]
3. **C-3420 and C-3427, `option-<n>` and the matrix, as built.** The
   `option-<n>` anchor is not limited to an ADR: it follows the heading,
   not the record type. The first `choice` under a level-2 heading
   "Considered Options" or "Options considered", in any record, anchors
   each option with no authored id as `option-<n>`, `<n>` its 1-based
   position. A heading that starts "Option <n>" takes the id `option-<n>`
   in the same way, and the derived option cards and table of an ADR use
   `option-<position>`. A `matrix` names a choice only through
   `for=<choice id>`. With no `for`, it names no choice: Compare shows no
   "Matrix total" row or matrix link for any choice, and the lint reads
   its column headers against the option sets of the first Considered
   Options section instead. [`plan_hex_web_console_t10_component_set_ii.md`
   § Execution Log, 2026-12-07 T10G2 entry; `crates/hex/src/console/render/`
   `choice.rs` `first_under_considered`, `ids.rs` `heading_kind_id`,
   `blocks/weights.rs` `expected` and `totals_for_choice`.]
4. **C-3417, C-3414, the 100 ms clamp.** The 100 ms is the upper clamp of
   C-3417's per-fence step budget: `bytes × lines / 50,000` ms, clamped to
   5 to 100 ms. A fence at the caps (2,000 lines, 64 KiB) gets 100 ms.
   It is a bound on the renderer's wait for the worker, not a limit on
   the worker and not the warm-latency target of 100 ms, which stays
   report-only. A fence past it renders plain with the chip "Not
   highlighted: time limit", which sits under `data-proj="skip"`, so the
   projection of C-3414 is still the literal text. The 50 ms bound of
   C-3427's preview diff is a separate figure. [`plan_hex_web_console_t10_component_set_ii.md`
   § Execution Log, 2026-12-07 T10G3 entry (the 5 ms budget and the cold
   grammar); `crates/hex/src/console/render/highlight.rs` `budget`.]
5. **C-3413, console fold and tree path links.** The `console` fold is
   built: output past 20 lines folds unless the fence says `fold`
   (`langs/console.rs`, `FOLD`). Tree path links are not built: a `tree`
   renders each name as escaped text in nested `details`, with no link,
   so the clause "paths in the worktree link per C-3065" is not met
   and no `tree` entry is a link. [`plan_hex_web_console_t10_component_set_ii.md`
   § Execution Log, T10G2 entry; `crates/hex/src/console/render/langs/tree.rs`
   `label` and `view`.]
6. **C-3471, the rule count.** The registry (`RULES` in `rules/mod.rs`)
   holds 72 rules. The record's table has 60 rows; the registry drops
   `colon-in-opener` (59), adds the 6 rules of the ADR view II amendment
   (`slot-missing`, `slot-empty`, `slot-order`, `slot-long`, `slot-short`,
   `option-effect-missing`), and adds 7 `diagram-*` rules, so 59 + 6 + 7 =
   72. `diagram-render` is view-time only and not registered. The "66" in
   the T10 log counts the table plus the 6 new rules, before the removal
   and the diagram rules. [`plan_hex_web_console_t10_component_set_ii.md`
   § Execution Log, 2026-12-07 entries on C-3471; `crates/hex/src/console/render/rules/mod.rs`
   `RULES` and test `the_registry_holds_each_slug_once_and_the_allowlist_names_only_its_rules`.]

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | /hex-architect | Initial draft (Accepted under the owner's direction of 2026-12-05; loop-decided items flagged) |
| 2026-12-05 | /hex-architect | Revision round 1: nesting limit and `formats=`; colon-free body lines; decision keys unchanged; queue source by commit; matrix edge cases; one class per lint rule; evidence precedence; review staleness; bounded test-name check; trust boundaries; testable highlight budget; filter links under the CSP; projection of own languages; record type renamed `review`; option D |
| 2026-12-05 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm: ADR view II (one column, decisions overview, options explorer with radios then tabs, Compare on `v`, guided template with slot lint; C-3422's "nothing hides behind selection" overturned on the owner's word; C-3426 to C-3428, C-3443 to C-3446, S-3439 to S-3450) |
| 2026-12-05 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm: comment on any content (targets, comment mode, bottom-sheet composer with Send to, marks and panel, parts manifest, shared rules with ADR view II; C-3434 to C-3439, S-3451 to S-3466; anchor, envelope, receiver and frames in `adr_0030`) |
| 2026-12-05 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm: console diagrams (`adr_0035`): `mermaid` fence row gains `render` and `desc`, `mermaid` joins the own languages, T11 binary allowance from the spike's in-tree delta + 10% (at most 5 MiB), eight `diagram-*` lint rules owned by `adr_0035` C-3551; revised the same day after the design panel |
| 2026-12-06 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm: diagram frame (`adr_0035`): T11 binary allowance at most 1 MiB for the frame assets, diagram node keys from the server reader, the frame a client-built view, seven `diagram-*` rules (`diagram-render` view-time only); C-3406 and C-3413 unchanged |
| 2026-12-07 | /hex-architect | Errata, line-neutral (records catch-up of the web console program): C-3492 and S-3433 JS budget per page (35,840 B plain, 41,984 B diagram page, `gate-*` excluded); C-3416 figures as built (T11 allowance 766,146 B; `max_bytes` 24,045,336 B) |
| 2026-12-07 | /hex-architect | Errata, line-neutral (T10 records requests): `option-<n>` and matrix with no `for` (C-3420, C-3427); 100 ms clamp (C-3417, C-3414); console fold and tree path links (C-3413); 72 registered rules (C-3471) |
| 2026-12-08 | /hex-architect | Amendment, owner decision "One CLI, in this PR": names updated (pointer to 0033 § Amendment 2026-12-08: one CLI) |

## Amendment 2026-12-08: one CLI

Ids, Status and every contract number are unchanged. Owner decision, typed 2026-12-08: "One CLI, in this PR". The `hex-gate` binary is the subcommand `hex gate`; one ocx package `ocx.sh/arcana/hex` replaces `ocx.sh/hex/core` and `ocx.sh/hex/gate`; crate `crates/hex-gate` is module `hex::gate_daemon` in `crates/hex`. The daemon still runs as its own process. The decision and its clause list live in 0033 § Amendment 2026-12-08: one CLI. In this record:

- `crates/hex-gate/tests/origin.rs` (step D3.1) is `crates/hex/tests/origin.rs`; the module is `hex::gate_daemon`.

Text above is not edited. Where it names an old id, binary or path, read the new one.

Owner override 2026-12-08: JS budget raised to 64 KiB per plain page and 72 KiB per diagram page (`crates/hex-ui/tests/budget.rs`); the 35,840 B and 41,984 B ceilings above are superseded. Appended here so cited lines stay stable.
