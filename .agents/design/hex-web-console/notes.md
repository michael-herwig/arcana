# hex console design system notes

The prototype is `index.html`: one self-contained page with five hash routes (nine with sets II to IV)
(`#record`, `#inbox`, `#sessions`, `#gallery`, `#icons`, then `#records`, `#adr`, `#review`, `#adr-long`), both themes, a
three-state theme toggle (auto, light, dark; auto follows
`prefers-color-scheme`), a command palette and a keyboard map. It makes no
external request, uses system font stacks only, and weighs about 779 KB (212 KB gzip) with sets II to IV, comment mode and seven embedded Mermaid drawings. The
three marks are also in `icons/` as standalone SVG files.

Component set II (2026-12-05) adds two routes, `#records` (key `g o`, the
records overview) and `#adr` (key `g a`, one complete ADR as the console shows
it), plus 19 components for decision previews, code, ADR parts and records.
The spec is `.agents/research/hex-console-components-ii-2026-12.md`. Set II adds about 5.4 KB gzip of JS and 4.3 KB of CSS, so the shipped estimate is about 25 KB JS and 13.8 KB CSS against 35 and 20. In the prototype a script stands in for the Rust
server: a small tokenizer for syntax colours, a line diff for `compare`, and
fixtures for the records. The shipped console renders every one of these parts
in Rust and reads without script. Links in the records overview open the one
specimen page of their kind (plan, ADR, decision inbox), because the prototype
has one of each.

Component set III (2026-12-05) adds the review view: one route, `#review` (key
`g v`), five components (interface change, example, evidence, not-verified and
the derived confidence grid) and two new sections, "What this changes for a
user" on the ADR page and "Interfaces this plan changes" on the plan. A merge
request is now a fifth record kind in the records overview. The spec is
`.agents/research/hex-console-review-view-2026-12.md`. The route is a review
brief of the worked example (`POST /pair`, head `981bc91`, base `0641ad8`,
`plan_hex_web_console_t7_gate`, `adr_0033` C-3314). It uses set II builders
only (code, compare, diff, choice, header, groups) and no new colour token.
The console never runs an example: pseudo is a statement of intent, executed is
a transcript with its commit, exit status and evidence link.

ADR view II (2026-12-05) rebuilds the `#adr` route and adds `#adr-long`. The
spec is `.agents/research/hex-console-adr-view-ii-2026-12.md`; where it and
set II disagree, it wins. What it replaces:

- **Both rails go.** `#adr` is one column: prose at 74ch, previews, tables,
  diffs, the matrix and the contract index at full width. The left rail
  (section list, contract index) becomes the slot ruler, the palette's "In this
  record" group and the Contracts slot's index table. The right rail is gone: the
  matrix summary renders in place under the explorer (its total is a chip in the
  list row and a row of Compare's facet table), the decision card and its
  read-only copy of q-031 are removed, Relations stay as the header strip's chips,
  the compact timeline is the Changelog slot, and the thread panel sits under the
  wake loop it comments on. The Columns/Stack switch and the forced 272 px option
  grid are gone with the rails.
- **A derived "Decisions in this record" overview** opens the page: open rows
  in full (state word plus glyph, answer, jump link), decided rows in one closed
  `<details>`, a footer with "n open threads" and "Accept all n recommendations"
  (moved here from above the first marker), then the slot ruler. It answers
  nothing: it moves you to the item. Keys `g d`, `j` `k`, and `[` `]` over slots.
- **The guided template.** Slots appear in template order, each an `h2`. An
  unfilled required slot on a new Proposed record shows a dashed "Not filled"
  block with its one-line instruction and "Ask the agent to fill" (the comment
  composer, prefilled); on a legacy record only the ruler shows it. A slot whose
  derived part does not parse shows the source and "Not parsed as ...". Any other
  heading is an extra slot ("extra" in the ruler).
- **The options explorer replaces the option cards.** A radio list beside one
  panel while open, vertical view-only tabs once answered or expired. A pick
  never sends; Send names the pick. Compare (`v`) is a facet table, then the
  preview diff; it is view state, not in the URL. It replaces `layout=compare`
  and the "Show changes from" checkbox. The explorer is the one renderer of the
  ADR, the gallery specimens and the inbox detail (view only).
- **`#adr-long`** is a legacy-form record shaped like adr_0034: 40 contracts in 8
  groups (closed `<details>`), a scenarios table that folds after 12 rows, a
  six-option choice without previews, an owner list. Reached from the records
  overview; it is not coupled to q-031.

Diagrams (2026-12-05, step 3; amended 2026-12-06 by `adr_0035` C-3581 to C-3599)
add the diagram block and the seven types, from
`.agents/research/hex-console-diagrams-2026-12.md`. A fence ```` ```mermaid {#id title="..."} ````
becomes one `hex-diagram > figure`: a caption with the type and counts, the
author's `accDescr` as a takeaway line, a legend when a node is accented, a
toolbar, the stage (a named region holding the drawing), and two closed `<details>`,
"Diagram source" (a code figure with Mermaid colours) and "Diagram as text"
(derived from the source, one row per node, never written by a model).
**This prototype cannot run Mermaid.** Each drawing is a static copy of what
Mermaid 12.4.1 drew in the frame spike (`diagram-samples/`), one per type, embedded
once as a `text/plain` script block and instanced with unique ids per figure; in
the product Mermaid draws each diagram, one at a time, in one hidden engine frame
per page, and the page shows the result as an image. The
sample's token block is gone and its rules are bound to the prototype tokens, so
the one drawing serves both themes; it was compared with the standalone `-dark.svg`
sample for every type in a headless browser: the geometry equals the light sample
for all seven types, and the dark pixels differ only in the human and agent chips
(flowchart, C4; decision 49) and in rough-path jitter (activity, class, ER), with
label boxes within 1 px. The drawing is not redone: Mermaid's
shapes (no hex-cut steps, no fork or join bars) and spacing stay as drawn
(C-3591). The text view, legend and counts come from a small model per specimen.
The prototype stands in for the draw queue (C-3574, C-3575; decision 53): a diagram
is drawn one at a time when its stage is within one viewport height, a drawn diagram
stays drawn, and a diagram over its family's automatic budget waits for a "Draw
diagram" button. The console shows each drawing as an `img` made from the SVG of one
hidden engine frame per page; the prototype keeps inline sample SVGs. Gallery group
"Diagrams": an intro card, "Which diagram for which question", the seven types, the
block anatomy, "Drawing" (waiting, loading, the count-mismatch pill, no
`accDescr`, the no-script view, `render=false`) and the failure states (a type the
console does not draw, a refusal for a directive and for a click handler, a cap, more
than 32 diagrams, a Mermaid parse error, a refusal and an unsupported type reported
by the frame, a slow and a failed frame, the lint finding for the size). The seven
types and the block anatomy keep their Markdown source beside them. The "Drawing"
specimens 1 to 5 are states of one fence and show none, and "Diagram states" has one
source box for all its specimens. Placements: a flowchart in the ADR Context
section, the plan's step lifecycle (a state diagram) in the plan view, and the
pairing sequence on the review page ("Interface flow" section). Each of those three
carries the sentence that the drawing is a static copy (`p.dgtruth`, set by the
`cp` option of the builder); the gallery says it once in its intro card.

Pairs in the gallery: the set I Choice group, Code block and Tabs are the degenerate cases (two plain options, no preview, one language); the set II `hex-choice`, first-class code block and tab switcher are the shipped spec. The prototype keeps both so the old pages keep working.

Hosting: the page is meant to be published in a sandboxed frame. Every
`localStorage` access sits in a try and catch, and the theme falls back to a
value held in memory. The page calls no `alert`, `confirm`, `prompt`,
`window.open` or `window.print`. Every hash is a plain name of ASCII letters,
digits and hyphens. Clipboard writes happen only inside a click handler, with
the refusal caught and shown as a toast. A malformed hash such as `#%E0`
falls back to the record view; a well-formed hash that names nothing keeps the
current view and shows a toast, "Target not found".

Base: candidate c "Blueprint instrument", which the panel chose. Its identity
stays the same. Brass marks the human's hand and cyan marks agent energy.
Hex-cut cells make up the plan graph. The page is set on a measured blueprint
grid, and nothing else glows.

## Tokens

Every colour token uses `light-dark()`, so both themes come from one
declaration. A `data-theme` attribute on the root forces one theme. With no
attribute, the page follows the system setting. The gallery's first section
shows each token as resolved in each theme.

Recorded choice: `light-dark()` stays, with no second palette behind a media
query. Every current browser supports it (Chrome 123, Safari 17.5, Firefox 120
and later). A browser older than that drops those declarations and shows no
colours. The cost is accepted for a console that runs on a developer machine;
decision 7 below lets the owner overturn it.

### Colour

| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg` | `#fafaf7` | `#070f19` | Page ground (vellum / night indigo) |
| `--panel` | `#ffffff` | `#0c1723` | Panels, cards, buttons |
| `--panel-2` | `#f1f4f6` | `#122030` | Hover, selected rows, panel heads |
| `--sunk` | `#eef1f4` | `#050b13` | Inputs, logs, code blocks |
| `--line` | `#d3dce3` | `#1f3346` | Hairlines between regions (decorative) |
| `--line-2` | `#8f9eab` | `#3f5d78` | Stronger frames: kbd, table heads, toasts |
| `--edge` | `#6f7e8c` | `#617f9b` | Control boundaries: buttons, inputs, linked chips (at least 3:1 on every surface) |
| `--grid` | `rgb(0 105 140/.07)` | `rgb(85 220 236/.05)` | Blueprint grid, 64 px |
| `--ink` | `#0b1724` | `#dce6f0` | Body text |
| `--ink-2` | `#3e5063` | `#a3b5c8` | Secondary text, labels |
| `--ink-3` | `#506174` | `#8197ac` | Tertiary text, idle state, checkbox frames |
| `--focus` | `#0b1724` | `#ffffff` | 2 px focus outline, offset 2 px |
| `--brass` | `#8a5800` | `#e3b766` | Human signal as text and line: needs you, your comments, recommended |
| `--brass-fill` | `#d39c3c` | `#e3b766` | Primary button and needs-you badge fill |
| `--brass-hover` | `#dcab55` | `#ecc98a` | Primary button hover |
| `--brass-ink` | `#1c1306` | `#1c1306` | Text on brass fill |
| `--brass-wash` | brass 12% | brass 12% | Comment anchor, selected option |
| `--cyan` | `#006a80` | `#55dcec` | Agent signal as text and line: live steps, tools, agent replies |
| `--cyan-fill` | `#007890` | `#55dcec` | Agent-start button and count badge fill |
| `--cyan-hover` | `#00657a` | `#7fe6f2` | Agent-start button hover |
| `--cyan-ink` | `#ffffff` | `#02191e` | Text on cyan fill |
| `--cyan-wash` | cyan 12% | cyan 12% | Live node interior |
| `--ok` | `#1b6e45` | `#72d9a3` | Merged, answered, resolved |
| `--fail` | `#b02a1e` | `#ff8378` | Failed, reverse, reject |
| `--park` | `#5a4f8c` | `#b9acdd` | Parked, note callout |
| `--mute` | = `--ink-3` | = `--ink-3` | Pending, idle, expired |
| `--glow-cyan` | cyan 28% | cyan 50% | Glow on the live node only |
| `--glow-brass` | brass 25% | brass 35% | Glow on a session card that waits on you only |
| `--shadow` | ink 14% | black 55% | Floating layers: palette, toasts, the comment sheet (the floating comment button is gone) |

### Type, space, shape, motion (theme-independent)

| Token | Value | Use |
|---|---|---|
| `--font-sans` | system UI stack | Labels, prose, buttons |
| `--font-display` | Bahnschrift, DIN, then system | Titles |
| `--font-mono` | ui-monospace stack | Ids, times, commands, keys only |
| `--fs-1` to `--fs-6` | 13, 14, 15, 18, 24, 34 px | No text below 13 px |
| `--lh-1` to `--lh-3` | 1.15, 1.5, 1.62 | Dense, UI, prose |
| `--sp-1` to `--sp-8` | 2, 4, 8, 12, 16, 24, 32, 48 px | Spacing scale |
| `--r-0` to `--r-2` | 0, 2, 4 px | Radii |
| `--chamfer`, `--chamfer-node` | 6, 14 px | Hex cut on pills and DAG nodes |
| `--hit` | 32 px, 44 px on coarse pointers | Control height |
| `--bar` | 48 px | Top bar height |
| `--grid-step` | 64 px | Blueprint grid pitch |
| `--dur` | 160 ms | Hover and toast transitions |

### State vocabulary

Every element that has a state carries `data-s`: nodes, pills, inbox rows and
session step segments. One CSS map sets `--c` from it, and components read
`--c`. A live event then changes one attribute and needs no re-render.

| `data-s` | Colour | Glyph |
|---|---|---|
| `pending`, `idle`, `expired` | `--mute` | outline hex, clock |
| `active`, `running`, `executing`, `reviewing` | `--cyan` | filled hex |
| `merged`, `answered`, `resolved` | `--ok` | check |
| `failed` | `--fail` | cross |
| `parked` | `--park` | pause bars, plus a hatch on the node |
| `open`, `proceeded`, `blocked` | `--brass` | diamond, proceed arrow |

Status never relies on colour alone. Every pill has a glyph and a word, edges
differ by dash pattern, and parked and failed segments are hatched.

### Contrast (computed, WCAG 2.x formula)

All text tokens reach 4.5:1 or more on all four surfaces in both themes. This
includes pill text on its 13% wash over `--panel-2`. The lowest pair is 4.51,
`--ink-3` pill text on a hovered dark row. Text on fills: brass 7.5 (light)
and 9.8 (dark), cyan 5.1 and 11.1. Hover fills are higher. `--edge` is
3.2 to 4.7 on every surface. `--focus` is 17 to 19. Three pairs failed in
candidate c and are now fixed:

- Light `--ink-3` went from `#566779` to `#506174`. The pill on a hovered row
  was 4.46.
- Control borders moved from `--line-2` (1.9 light, 2.4 dark) to the new
  `--edge`.
- The focused-anchor superscript was brass on a 26% brass wash (3.8). It now
  uses `--ink`.

`prefers-contrast: more` raises lines and tertiary ink. `forced-colors`
replaces the clip-path node shapes with real borders, and gives pills, badges
and icons `CanvasText`.

## Components

| Component | States shown in the gallery | Markdown directive it maps to |
|---|---|---|
| Button | primary (brass), agent (cyan), default, danger, ghost, pressed, disabled, busy, icon-only | none; rendered by other directives |
| Chip, badge | plain, linked, needs-you (brass), count, brass count, cyan count | inline `:step[P4]`, `:branch[...]` |
| Status pill | every `data-s` value | inline `:state[active]` |
| Choice group | open (one recommended, keys 1 to n), proceeded (pick preset, confirm, or reverse to another pick), answered, expired (disabled); an inline error line under the buttons | `:::choice{id=D-031 rec=A}` with one list item per option |
| Options explorer (set IV) | open (radio list beside one panel; nothing preselected, the panel shows the recommended option; a pick never sends; Send names the pick), picked, other picked, error, answered and expired (vertical view-only tabs in option order, the chosen one selected and marked Chosen), 2, 3 and 6 options (six or more: the list rows keep the name and Recommended, and the summary, matrix, effort and door chips sit in the panel), stacked at 360 px; an open panel is a group, never a landmark; Compare (facet table, then unified or side-by-side or pairwise diff). Also the inbox detail, view only | `::::choice` with `:::option` bodies using `Effect:`, `Pro:`, `Con:`, `Cost:`, `Risk:`, `Consequence:`, `Touches:`; `layout=explore` is the default |
| Decisions overview, slot ruler, slot placeholder (set IV; on #adr and #adr-long, not in the gallery) | open rows, decided fold, no open decision (one line), footer with threads and Accept all; ruler with filled, not filled, not in this record, N/A, extra and not parsed; Not filled block with Ask the agent to fill | derived by the server, never written |
| Approval gate | awaiting, approved, rejected; the toast offers Undo, which restores the buttons | `:::gate{revision=r4}` |
| Callout | ok, risk, ask, live, note | `:::callout{kind=risk title="Blocks P7"}` |
| Comment anchor and thread | anchor open, focused, resolved (a button named "Comment N: quote"); thread open, your turn, agent reading, draft (with Discard), resolved; reply box; a comment button after each paragraph and heading (always visible at low opacity where there is no hover). Now one of several sinks: a selection comment in the record still adds this highlight and rail thread, beside its thread mark and panel row (see the next row) | not authored: sidecar comment store, anchored by text quote |
| Comment on anything (set II, `adr_0034` amendment 2026-12-05) | Targets: every content block of the record, ADR, review, records and inbox views carries a key, a kind and a label (`data-c`, `data-ck`, `data-cl`); chrome never does. Comment mode: the page-bar toggle "Comment" (`aria-pressed`, in the bottom bar at 640 px and below), the bar chip "Comment mode", a solid 2 px cursor, a dashed 1 px pointer hover, a double 3 px outline on the target of an open thread. Composer: a bottom sheet at every width, at most half the viewport, non-modal, with breadcrumb, Quote, "Line or range" (code only), "Send to", the closed "What the agent gets" (the literal hook text) and Send (`Ctrl Enter`). Marks: a link of at least 24 px on an element that has threads, named with count and label; the orphan mark "unanchored · was: …" with a dashed outline on the nearest surviving ancestor. Panel: "Comments · n open", Open, Unanchored and a closed Resolved group, Go to target, Resolve and `j` `k`. Inbox: a "Comments sent to agents" panel with the envelope and the hook text of each. The envelope's "as seen" line carries only the allowlisted keys (`tab`, `format`, `compare`, `diff_base`, `fold`, `mode`, `scroll_section`), read from the target's own view; a choice's state line says what is picked and not sent. A `View:` line follows the `Record:` line only when the route is not the record's own page (so not on the ADR, plan or review pages, yes on `/records`, `/inbox` and the gallery). The element's source is the visible text of the target, a ` | ` between block runs, without key hints, hidden status words or thread marks; a code target carries its lines. After "Simulate a record change" or "Simulate a newer revision" the composer says "The record changed. Check the target, then send again." Gallery section "Comment on anything" shows all of it on a mixed fixture, with three literal envelopes. The button "Comment on selected text" in the status bar replaces the floating button | not authored: `data-c` is server output (`adr_0034` C-3434); the envelope is `adr_0030` C-3050 as amended |
| Readouts, status bar | merged, active, failed, needs you (links to inbox), elapsed; live, host, counts, last event | `:::readouts` (derived from the plan) |
| Table | heads, right-aligned numbers, state cells, step links | GFM table; a `state` column renders pills |
| Code block | caption with path, copy, line gutter, add and delete rows | fenced code; `diff` language gets add and delete rows |
| Tabs | selected, unselected, with count; each tab controls the tab panel it filters | none (view chrome) |
| Toast | ok, ask, live, fail, with undo; hover or focus holds it | none (event feedback) |
| Command palette | query, results, selected, no match; a Reverse command per alternative option | none (view chrome) |
| DAG node, edge, legend | pending, active (worker, tool, elapsed, glow), merged (worker and tool cleared), failed, parked (hatch), selected; edges done, feed, wait, block | `:::pipeline` built from the plan's step table and `needs` |
| Inbox row | open, proceeded, answered, expired, selected; session chip; `blocks N` badge counting the steps held up, downstream included | none (built from decision records) |
| Session card | executing, waiting on you (brass frame), reviewing, scanning (loading); worker rows link to their step | none (built from session state) |
| Breadcrumb, deep-link anchor | path, current, anchor on hover or focus | heading ids; every heading gets `#` copy-link |
| Keyboard hint | single key, chord, sequence | none |
| Empty, loading, error | empty with next step, loading with what it reads, error with Retry | none |
| Focus ring | forced-on specimen for button, link, row and cell | none |
| Checklist (steps) | done, running, todo | GFM task list |
| Code block, first-class (set II; extends Code block) | default, highlighted line (brass border and wash, hidden word "Highlighted:"), targeted line (static outline), folded, commented line (gutter marker), bad `hl` range (error shown, code kept), unknown language (plain-text chip) | fence with an attribute tail: `` ```toml {#rung-cfg title="hex.md › console" hl=2 start=1 fold=30 copy=true} `` |
| Pseudo syntax | default with the chip "pseudo-code, not valid syntax", commented line | fence ```` ```pseudo {title="wake loop"} ```` |
| Line notes | bound to the fence above, error when a line falls outside it | ordered list right after a fence, items `L2:` or `L2-3:`; no directive |
| Console and HTTP | console: exit 0 and exit 65 chips, commands versus output, folded output; http: request and response halves, error response with the word "Error" | fences ```` ```console {exit=0} ```` and ```` ```http {status=200} ```` |
| File tree | directories open or closed with counts, added, changed and removed markers, error keeps the source | fence ```` ```tree {open=2} ```` |
| Trade-off list | Pro, Con, Cost, Risk, Neutral (glyph plus word), unknown lead word stays plain | list items starting `Pro:`, `Con:`, `Cost:`, `Risk:`, `Neutral:`; no directive |
| Option row and panel (the vocabulary of the options explorer; replaces the option cards) | idle, selected, recommended chip, effort and door chips, answered and chosen, answered and not chosen, expired | `:::option[I2 wait call]{value=i2 recommended=true effort=S door=two-way}` with summary, trade-offs and a preview as its body |
| Choice with previews (extends Choice group; now the options explorer, row above) | open, explorer (list beside one panel) or stack layout, Compare on demand with a "Compare with" base and "Only differences", Other field, no pick (error beside the group), answered with Undo, proceeded, expired, one-way door (no key answers it) | `::::choice[Question]{#id layout=explore other=true submit="Send rung"}` holding `:::option` blocks; `layout=stack` is the only other value |
| Tabs, panel switcher | selected, unselected, all panels stacked without script | `::::tabs[Label]{#id}` over fences |
| Formats | source panel, derived panel with its lossy note ("TOML has no null: 1 key dropped") | `:::formats[Label]{#id show="toml,json,yaml"}` over one fence |
| Compare | side by side, unified diff with word marks, folded unchanged run | `:::compare[Label]{#id view=diff base=1}` over fences |
| Weighted matrix | weights sum to 1.00, weights off (error), computed totals, "Highest" and margin sentence, show only differences, chosen column after the answer, conflict with the written outcome | `:::matrix[Label]{#id for=idle-rung}` over a GFM table; any table with a `Weight` column is read the same way |
| Decision with record previews (extends Decision) | preview current, "Preview changed, show new version", "Preview unavailable" | ```` ```hex-decision {ref=q-031} ```` plus `source` and `source_rev` on the queue item |
| Clarification | open, answered, stale (re-opened), accept all with a confirmation | derived from `[NEEDS CLARIFICATION: ...] Recommended: ...`; no directive |
| ADR header strip and outcome card | Proposed ("Not decided yet", pointing to Considered options where the keys are), Accepted (chosen option, rationale, preview, Undo), provisional chip, superseded banner, table-form outcome | derived from `## Metadata` and `## Decision Outcome`; no directive. A part the parser cannot read falls back to its source under the chip "not parsed as <part>" and a lint warning, never silently (shown for Considered options below; the header and outcome fall back the same way, with no specimen) |
| Option table (set II; rendered in the explorer) | the same explorer, view only: a list beside one panel, the bold row is Chosen; a table that cannot be read stays as source under the chip "not parsed as Considered options", never silent | a `Considered options` GFM table in the ADR; no directive |
| Authoring forms (set II), now with specimens | an option with two previews shows the second under "More previews (n)" (gallery: Choice, option extras); `door=one-way` on one option (same); `other=false` (same, and the review decision); a `Criterion / Weight` table with no matrix directive (Weighted matrix, last specimen); the MADR "Good, because", "Bad, because" and "Neutral, because" alias (Trade-off list, last specimen); `copy=false`, and a fold together with a highlighted range `hl="3-5,9"` (Code block, first-class) | read by the same parser as the rows above; the `### Option N` heading form is the one authoring form still without a specimen (see Known gaps) |
| Consequences ledger | gains, costs, risks with mitigation, confirmation, door | derived from `### Consequences` or trade-off lead words |
| Contract and scenario cards | covered (by which pipeline), Uncovered, Amended, scenario "not run" | derived from `**C-NNNN Name.**` paragraphs and `ID / Given / When / Then / Test` tables |
| Timeline | newest first, amendment rows with the Amended pill | derived from the date and Amendment headings |
| Relations | list and trace view, "inferred" edge, "no link recorded" | ```` ```hex-relations {of=pipe-Q5 view=trace depth=1 kinds="plan,adr"} ```` |
| Records index | needs-you strip, filter bar (kind, status, state, text), program groups with a hex-cut cell per pipeline in wave order, ready cell, closed group, records-involved panel | ```` ```hex-records {kinds="plan,adr" status=open group=program limit=50} ```` |
| Records overview (route `#records`) | the records index above, then "What led to what" (discussion or research, ADR, plan, pipelines) and "Contracts and the pipelines that cover them", each entry a link | the shipped `/records` view; no authored directive |
| Records involved (plan DAG step) | per step: plan, ADRs and contract ids, discussion, related plans, open decisions, other steps that cite the same contracts; "inferred" and "no link recorded" | `hex-relations {of=pipe-P4 view=trace}`, shown under the DAG; `#pipe-p4` opens the full trace in the overview |
| ADR page (route `#adr`) | one column, no rails: header strip (Needs you, Contents, comments, Amended), the derived Decisions overview, the slot ruler, then the template slots in order. Open and Answered follow the choices; the overview, the outcome card, the header and the matrix all follow the rung choice, which is the same queue item as inbox q-031, so an answer on either page moves the other, the Records counts and the adr_XXXX row. Comments on any block, selected text and code lines, all through the one composer; the header link reads "Comments · n open" and leads to the panel at the page's end; "Not filled" and "Not parsed" slots | a whole ADR record; its parts are the rows above |
| Interface change (set III) | surface (a declared name or free text; CLI, config, HTTP, MCP tool and public API have their own glyph, any other name gets a note glyph), kind (added, changed, removed, deprecated), compat chip (compatible, breaking, compat unknown; unknown is the default when `compat=` is absent), field table, examples folded or open, evidence beneath, "No evidence in this brief", on a review the neutral chip "no executed example" for a CLI or HTTP change whose examples are all illustrative | `::::interface-change[Name]{#id surface=gate-http kind=changed compat=breaking ref="adr_0033 C-3314"}` over a who-is-affected paragraph, a table and `:::example` blocks |
| Example (set III) | pseudo (dashed, hatched, chip "illustrative, not run", never any output), executed (command, real output, exit status, run commit, evidence link), before and after side by side or as a diff, lint errors for an executed example with no commit, exit or evidence and a pseudo one that carries them | `:::example[Title]{#id mode=pseudo side=after form=http}` over a fence; executed adds `exit= at= ev=` |
| Evidence (set III) | levels none, static, unit, contract, black-box, real-env, probe (kinds, not a ladder); sources ran, ci, cited, planned; results pass, fail, unknown, not-run; cited and planned drawn dashed and muted; "run at an older commit" chip; lint error "claim rejected" for an overstating claim | `:::evidence[Claim]{#id level=black-box source=planned result=not-run covers=ic-id test="..." step=D3}`; ran needs `cmd at`, ci `run at`, cited and planned `test` (planned also `step`) |
| Not verified (set III) | list with the changes it covers, "None found after checking", error for an empty block, error for a missing block | `:::not-verified{#id covers=ic-id}` with a list; required once per brief |
| Confidence grid and counts (set III) | rows are interface changes, columns the seven levels, each cell a glyph and a word (pass, fail, cited, planned, none found, rejected, no entry), row note "no evidence in this brief", a sentence for a screen reader, counts of changes, breaking and not verified from outside, empty brief | derived from the evidence blocks, never authored; no directive |
| Review page (route `#review`) | header (branch into base, state, size, links), what changes for a user, grid, interface changes by surface, breaking changes with migration (empty state), how this was verified, not verified, reading order of the diff by tier (counts, no diff viewer); open, approved, changes requested; full and no-interface-change fixtures | a review record whose body is the directives above; no authored page directive |
| Review decision (set III) | the set II choice with Approve and Request changes, no recommendation (`a` does nothing and says so), answered with Undo; the answer moves the record's merge-request row and the nav badge | `::::choice[Your review of this brief]{#verdict layout=stack other=false}` |
| ADR "What this changes for a user" and plan "Interfaces this plan changes" (set III) | the grid and the cards of the page's own changes, pseudo examples, evidence planned or cited on the ADR, planned or ci on the plan, each change tied to its pipelines | the same directives inside the ADR or plan record |
| Diagram block (step 3) | caption with type chip and counts; takeaway; legend (brass human, cyan agent, solid, dotted); toolbar (Full view, Zoom out, Zoom in, Fit, percent readout, Copy source, `hidden` until script shows it); the toolbar is a group named "Controls for <title>" and its readout is an `aria-hidden` span, a zoom change is spoken through the sr-only status region `#cmst` (decision 54; the Full view readout is the one exception, decision 55); the stage, a `role=region` named "<title>, diagram, scrollable" (a repeated name on one page gets ", number N") that scrolls inside itself; the drawing inside it is one `role=img` named by the caption and described by the takeaway; "Diagram source" and "Diagram as text" closed by default; a node with a thread shows the brass mark on its row in the text view. Waiting: a diagram over its family's budget shows its stage with "Large diagram, draw on click" and a "Draw diagram" button. Loading: a spinner, `aria-busy`, still under reduced motion. Agreement: an info pill "Diagram as text may differ from the drawing" when the engine's counts differ from the outline, announced once, when the pill is made. Draw diagram: the button stays, reads "Drawing…" with `aria-disabled` and keeps focus, the stage is `aria-busy`, and the status region says "Drawing diagram." then "Diagram drawn." (C-3574 item 5; focus moves to the stage only when the drawing replaces the button). In the product hex.js adds the button and the server writes none; the prototype writes it into the markup to show the state. The "Diagram as text" details open once when a node thread appears, so the mark is seen. Markup differs from C-3592 in class names, the caption id on a span and the ", number N" repeat suffix, see decision 45 (departures awaiting a record decision). | fence ```` ```mermaid {#id title="..." render=false} ```` ; `render=false` keeps source only |
| Diagram types (step 3) | the real Mermaid 12.4.1 drawing of each type, as the frame spike drew it: flowchart with subgraphs, activity as a flowchart with `fork1` and `join1` and one lane per actor (the two nodes are small boxes, not bars), sequence, state, class, ER, C4 as a flowchart with `[Container: tech]` labels and boundary subgraphs; the look is colour and type only | `flowchart`, `graph`, `sequenceDiagram`, `stateDiagram-v2`, `classDiagram`, `erDiagram`; accents `:::human` and `:::agent`, for sequence `actor` and `%% accent <id> agent`; links `%% link <id> #anchor` |
| Diagram as text (step 3) | numbered steps for flowcharts, transitions for state, one row per box and its relations for class and ER, numbered messages with alt and else sublists for sequence; a decision reads "question: Signed?" then "If yes, go to step 3." with "Otherwise," and "Or" for unlabelled edges, a fork reads "in parallel, steps 3 and 4" (C-3543), a dotted flow edge adds "(dotted line)" and a sequence reply reads "replies to" (both beyond C-3543, decision 48); each node row has its link and the comment button at the row's end; the legend sits above the text. This is the only way to follow a link or comment on a node: the drawing has no click and no focus mirror | derived, no directive |
| Diagram Full view (step 3) | a modal `<dialog>` holding a second instance of the drawing (its own ids), opened at Fit capped at 150 percent (a departure from C-3541's 100 percent, decision 46), with Zoom out, Zoom in, Fit and Close; Esc closes it and focus returns to the button; the clone is removed on close; at 640 px and below it takes the whole viewport | none (view chrome); adopted, C-3575 item 7, decision 43 |
| Diagram states (step 3) | unsupported type (pill and `diagram-unsupported-type`, warning); refusal by preflight, for a directive and for a click handler, with the line marked (`diagram-gate`, error); over a cap (`diagram-size`, error above 100 nodes); more than 32 diagrams in a record (`diagram-size`, warning); Mermaid rejects the source, with the line marked (a view-time error; no lint finding for Mermaid's own error, and the unread line warns as `diagram-parse`); the frame reports a refusal (configuration in the source) or an unsupported type, is too slow or fails (view-time cases, each announced once through a status line); no `accDescr` (`diagram-no-alt`, error, the diagram still draws); over 20 nodes (`diagram-size`, warning, a lint chip and no pill); without script (C-3590): caption, takeaway, legend, source and text view, no frame | lint findings from `hex_record_check` for the server cases; none for the view-time ones |
| Which diagram for which question (step 3) | the 11 row type table with when not to draw, and the limits under it | none (gallery card, taught by the hex-diagram skill) |

## Keyboard map

| Key | Where | Action |
|---|---|---|
| `Ctrl K`, `/` | anywhere | Command palette: views, steps, decisions, commands |
| `?` | anywhere | Keyboard sheet |
| `g` then `r` `i` `s` `c` `m` | anywhere | Record, inbox, sessions, components, marks |
| `t` | anywhere | Theme: auto, light, dark |
| `[` `]` | record | Previous or next pipeline step; opens it in the inspector |
| `c` | anywhere in a content view | One rule, in this order: in a text field it types (a radio or checkbox is not a text field, so `c` works on them); with a selection inside one block it opens the composer on the selection; with comment mode on it opens the composer on the cursor target; otherwise it turns comment mode on (replaces "Comment on the selected text" for the record) |
| `Up` `Down`, `Left`, `Right`, `Home` `End`, `PgUp` `PgDn`, `Enter`, `Esc` | comment mode, focus on the cursor | Next or previous target at the same depth, then the parent's sibling; widen to the parent; narrow to the first part (opens a closed fold); first or last sibling; previous or next section; open the composer; leave and return focus. Not gated by the single-key switch; a text field, tab or radio keeps its own keys |
| `Esc` | composer open | Close the composer, focus back on the target (a second `Esc` leaves the mode) |
| `Tab`, `Enter` | record | Comment button after each paragraph and heading (shown on hover or focus): opens the composer on that whole block |
| `Enter`, `Space` | record, on an anchor | Open its thread |
| `Ctrl Enter` | comment reply, composer | Send |
| `j` `k` | Comments panel, focus in the list | Next or previous comment (highlights its target) |
| `j` `k`, arrows | inbox | Next or previous decision |
| `1` to `9` | inbox, record | Pick an option (the record's embedded block acts on D-031) |
| `Enter` | inbox, record | Send the picked option (open only; in the record only from the embedded block or an empty focus) |
| `a` | inbox, record | Accept: the recommended option when open; confirm what the agent did when proceeded |
| `x` | inbox, record | Reverse to the option you picked (proceeded only); with no different pick it says so and changes nothing |
| `f` | inbox | Next filter |
| `g` then `a` `o` | anywhere | ADR example, records overview |
| `l` | record | Jump to the records involved in the selected pipeline step |
| `1` to `n`, `Enter`, `a` | components, ADR example, focus inside a choice | Select option n, send it, or send the recommended one. A digit never sends. Not active in a text field. |
| `[` `]` | ADR example | Previous or next slot (decisions overview first). Contract cards are reached with Tab, the index or the palette |
| `g` then `d` | ADR pages | Focus the Decisions overview; on any other page a toast says there is none. A pending `g` always wins: the second key of a chord (`a`, `v`, `c`, `r`) reaches the page handler, never an explorer, comment-mode or component key |
| `j` `k` | Decisions overview, focus in the table | Next or previous row link |
| `v`, `Esc` | focus inside an explorer | Compare on or off; `Esc` leaves Compare |
| `1` to `9`, arrows, `Home`, `End` | explorer, answered | Show option n; Up and Down move between the vertical tabs and show each |
| `c` | components, ADR example | The one `c` rule above; on selected code the composer opens with the "Line or range" field filled from the selection; the button under a block does the same |
| `j` `k`, arrows | records list | Next or previous row; `Enter` opens the record |
| `Left` `Right` | records list, on a pipeline cell | Previous or next pipeline cell in the row |
| `l`, `Enter` | records list, on a row or cell | Records involved for that pipeline; `Esc` closes the panel and returns focus to the cell |
| `f` | records list | Next status filter: all, open, needs you |
| `1` to `5` | records list | Show or hide plans, ADRs, discussions, research, merge requests |
| `/` | records list | Focus the text filter (elsewhere it opens the palette) |
| `Home` `End`, arrows | tabs, formats | First or last tab, previous or next tab; digits pass through |
| `g` then `v` | anywhere | Review brief |
| `[` `]` | review | Previous or next section, interface change or not-verified panel |
| `c` | review | The one `c` rule above; the button after a paragraph does the same |
| `1` `2`, `Enter` | review, focus inside the decision | Pick Approve or Request changes, then send it. A digit never sends. There is no recommendation, so `a` does nothing and says so |
| `Ctrl Enter` | review comment reply, composer | Send |
| `+` `=` `-` `0` | focus in a diagram region or in Full view | Zoom in (both keys, so no Shift is needed), zoom out, fit the width (50 to 200 percent in steps of 25; Fit is any factor up to 100 percent, 150 percent in Full view, so a wide diagram may fit small). Arrow keys scroll the region and Tab leaves it, so there is no trap. Gated by the single-key switch; the toolbar buttons do the same |
| `Esc` | diagram Full view dialog | Close it and return focus to Full view |
| `Tab` | "Diagram as text" open | Link, then comment button, per node row. The drawing is not clickable and does not mirror focus |
| `Right`, `Down` | comment mode, cursor on a diagram | Right opens "Diagram as text" and narrows to its first node row; Down and Up move between rows; Left widens back to the diagram |

Single keys in components and lists act only while focus is inside that
component, and the keyboard sheet carries one switch, "Single-key shortcuts",
that turns them off (WCAG 2.1.4). The switch covers every single-key shortcut,
the original routes' keys included (`g` chords, `/`, `?`, `t`, `j`, `k`,
`f`, digits, `a`, `x`, `[`, `]`, `c`); `Enter`, arrows and `Ctrl K` stay on.
Comment mode's own keys (arrows, `Home`, `End`, `PgUp`, `PgDn`, `Enter`, `Esc`) are not
character keys and stay on; `c` and the panel's `j` `k` are gated. While the mode is on
and focus is on content, the page's own single keys (digits, `a`, `v`, `x`, `f`, `r`, `l`)
are skipped so they cannot act under the cursor.
Every action also has a native control.

Keys act only when the state allows them. `c` now means comment only; in c it
also meant confirm. Confirm moved onto `a`, because a proceeded decision is an
accepted recommendation that waits for your nod.

Focus follows every action. A route change moves focus to the target (the view
heading, the node, the session card, the inbox list), and a re-render puts
focus back on a control that still exists. The first load leaves focus alone,
so the skip link stays the first stop.

## What was grafted, and from where

| Idea | From | Where it landed |
|---|---|---|
| Node card: id and state on the top row, name, then worker and elapsed, tool on its own line that wraps rather than truncates | b | DAG nodes |
| Legend inline in the pipeline header | b | Record; removes c's sparse 3 by 2 legend grid |
| Inspector with live log beside the graph | b (log), c (inspector) | Side by side at 1360 px and wider, below the graph on narrower screens; steps and prose move up |
| Needs-you readout as a link to the inbox | b | Readout strip and status bar |
| `data-s` state attribute with one CSS map, nodes patched in place | b | All stateful elements; palette command "Simulate event" shows a one-node patch |
| Skip link | b | First focusable element |
| Undo after a decision, toast with Undo | a | Inbox, record decision, palette; the first pass also bound a `u` key, dropped because no record gives it |
| Single-key filter cycle `f` | a | Inbox |
| Loading state as `role="status"` | a | Session scanning card |
| Hex-cell twin mark for nox | new (judges asked for a less generic nox) | Marks; replaces c's crescent |

From c's own defect list, these are fixed too. The tick ruler under panel
heads, the minor grid and the registration marks on every panel are gone;
only the two hero panels keep their marks. Mono is limited to ids, times,
commands and keys. Toasts pause on hover or focus. Flowing edges and the live
dot stop after 4 seconds, so no motion runs past 5 seconds. The `co-note`
callout class was undefined and is now defined.

Not grafted: b's honeycomb behind the graph and a's corner brackets and brass
gradients, because judges called both noise. a's ivory paper tone was also
left out, because it would blur c's light theme.

## Decisions for the owner

1. Confirm the key change: `a` both accepts a recommendation and confirms a
   proceeded decision, and `c` now means comment only.
2. Choose the reverse window shown on proceeded decisions. The sample says it
   closes at 14:58, a fixed time so no countdown runs, but the harness has no
   such rule yet.
3. Choose whether decisions are answered only in the inbox, or also inline in
   records. The prototype allows both, and both share one state.
4. Choose the comment storage: a sidecar store anchored by text quote, or
   inline in the Markdown. The prototype assumes a sidecar, so records stay
   clean.
5. Approve the three marks, the nox redesign above all, and approve replacing
   the flame on hex.
6. Choose whether live elapsed timers tick in the browser. The prototype shows
   them static, to keep clear of the WCAG 2.2.2 pause rule.
7. Confirm two recorded choices. Colour tokens stay on `light-dark()` with no
   fallback palette. Reversing a proceeded decision needs an explicit pick of
   the option to roll back to; there is no silent default. The inbox has no
   Snoozed tab, because nothing snoozes a decision yet; add it with the action.

Decisions 8 to 14 come from the component set II spec
(`.agents/research/hex-console-components-ii-2026-12.md`). Each states the
default the prototype already follows.

8. Keys: should a decision take any key beyond a digit (select), `Enter` (send)
   and `a` (send the recommended option)? Default: no, with one change from ADR
   view II (decision 34): `v` toggles Compare while focus is in an explorer. The
   Other field stays a native control with no hotkey.
9. Single-key scope: should decision and list keys act only while their
   component has focus, with one global "Single-key shortcuts: off" switch for
   the rest (WCAG 2.1.4)? Default: yes, both.
10. Answer tier: is a session-page answer a T0 proposal with an inline Undo
    while the reverse window is open? Default: yes. Under the gate, a two-way
    answer gets a T1 confirmation whose button names the option.
11. Highlighter: syntect with two-face (+3.36 MB stripped, pre-warmed on a
    background thread), switching to Oniguruma once its Windows and musl cross
    builds pass? Default: yes, fancy-regex first.
12. Relations convention: must an ADR's `**Related:**` lines carry record paths
    as Markdown links, and every new research note a `**Feeds:**` line, so the
    overview stops inferring edges? Default: yes, enforced as a lint warning.
13. Matrix conflict: when the computed winner differs from the written Decision
    Outcome, does lint warn or block? Default: warn, and the page states the
    conflict in text.
14. Decision previews: does the `adr_0032` queue item gain `source` and
    `source_rev`, so the inbox renders the record's option cards with a stale
    chip? Default: yes, two fields, and no preview is copied into the queue.
15. Review brief source: does the server read the brief from the merge
    request's own description, or from a review record under
    `.agents/reviews/`? Default: a review record, so the brief is committed and
    linked like a plan.
16. Evidence levels: a fixed seven-level list, or a project-extendable one?
    Default: fixed. The grid has one column per level, and a project gets a new
    column only through a console release.
17. Pseudo examples: may a pseudo example name a placeholder that does not
    exist (`<session id>`)? Default: yes, angle brackets mark a placeholder;
    lint rejects only an exit code, a commit or an evidence link on a pseudo one.
18. Review decision: does Approve block while a breaking change has no passing
    black-box or real-env run? Default: no. The grid and the count say so, and
    the reviewer decides.
19. Three places where the prototype departs from the review research
    (`hex-console-review-view-2026-12.md`), each recorded here until the note
    is amended or the prototype changes. (a) The ADR page shows interface
    changes in one section after Evidence, for the chosen option only, not under
    each option card; the research puts them under each option, chosen first.
    (b) The review page orders its sections What changes, Confidence, Interface
    changes, Breaking, How verified, Not verified, Reading order, with a link to
    Your review in the outline; the research puts Interface changes before
    Confidence and Not verified directly after it, and adds an Unaccounted
    section, which the prototype does not draw. The reading order groups by tier
    with or without a surface declaration. (c) The review route is the one
    specimen page of its kind. Default: keep (a) and (b) until the owner asks for
    the research order.
20. Composer docking: a bottom sheet at every width, as the ADR amendment
    says, with no side panel on wide screens. Default: the sheet.
21. The "What the agent gets" disclosure shows the literal hook text, where
    the amendment text has the browser show only the facts it holds. Default:
    literal, so the owner sees exactly what the agent reads; the shipped
    console may show the browser facts only.
22. The old comment sinks stay beside the new ones: the highlight and rail
    thread for a record selection, the list and gutter marker under a code
    block. Default: keep them until the storage choice (item 4) is made; the
    inline ADR and review threads (`.adrpt`) are gone, replaced by marks and
    the panel.
23. `c` with no selection and no mode turns comment mode on, so it no longer
    always opens a composer. Default: yes, as `adr_0034` C-3435 says.
24. A resolved comment loses its mark and sits in the closed Resolved group.
    Default: yes; reopening restores the mark.
25. The panel counts an unanchored comment as open, so "Comments · n open"
    includes it. Default: yes, because nothing has been answered.
26. Sequence accents: Mermaid has no class syntax on participants, so a human is
    `actor` and an agent is the comment line `%% accent <id> agent`. Default: that
    convention, which GitHub ignores and still renders.
27. States are drawn as Mermaid draws them (rounded boxes), not hex cells, so a state
    reads differently from a plan step. Default: as Mermaid draws; hex stays for the
    pipeline cells of the records overview. Superseded for the drawings by C-3591.
28. "Full width" is a modal dialog with a cloned canvas, not a layout change in
    place, so focus is contained while it is open. Default: the dialog; it departs from
    the amended record, see decision 43.
29. A diagram without `accDescr` still draws, with the `diagram-no-alt` error
    banner above it. Default: draw, because a missing sentence should not hide the
    picture; the record check fails until it is added.
30. A Mermaid drawing carries its own inline `style` and paint attributes and one
    scoped `<style>` block, so the drawing is no longer the "no inline style" place of
    the first pass (this replaces the earlier percent-positioned labels). Default:
    keep Mermaid's output as it is and bind its colours to the prototype tokens in
    the page's own CSS, because redrawing is out of scope (C-3591).
31. Node links are `%% link <id> #anchor` comments, and a click handler or `href`
    in the source is refused (`diagram-gate`). Default: comment links only.

Fix pass after the review of steps 1 to 3 (ADR view II, comment anywhere, diagrams):

32. The ADR page has no rails: one column, the slot ruler and the palette replace
    the left rail, the header chips the right one. Default: no rails.
33. The explorer preselects nothing: the panel shows the recommendation, the radio
    stays unset, and a pick never sends. Default: yes.
34. `v` toggles Compare while focus is in an explorer (it replaces the old
    no-hotkey diff toggle of decision 8). Default: yes.
35. The decisions overview never answers: it moves you to the item, and a row says
    Sending, with `aria-busy`, while a send is pending. Default: yes.
36. A pending `g` chord wins over every component or comment key, so `g a`, `g v`
    and `g c` navigate wherever focus is. Default: yes.
37. "As seen" carries only allowlisted keys read from the target's own view,
    never the scheme or the route (a route that is not the record's own page has its own `View:` line). Default: yes.

Amendment 2026-12-06 (diagrams drawn live by Mermaid, `adr_0035` C-3581 to C-3599):

38. Diagrams are drawn in the browser by Mermaid in a sandboxed frame, one engine
    frame per page and each drawn diagram shown as an image (decision 53), and the
    server keeps the caption, takeaway, legend, text view and counts. Default: yes;
    the prototype shows static copies of the frame spike's drawings and says so.
39. Release 1 loses three things the hand-drawn pass had: hex-cut steps, fork and join
    bars, and a click or focus mirror on the picture. Default: lose them; links and
    comment targets go through the rows of "Diagram as text", and a native C4 type
    comes in release 2.
40. A diagram over its family's automatic budget waits for a "Draw diagram" button;
    a drawn diagram stays drawn, with no live-drawing cap and nothing removed when it
    scrolls away. Default: the budgets of `adr_0035` C-3574 (decision 53), one
    viewport height to start a draw.
41. A Mermaid parse error is a view-time message in the diagram block, not a
    `hex lint` finding, because only the browser can run Mermaid. Default: yes; preflight
    refusals (a directive, a click handler, a type outside the table) stay server-side
    findings.
42. The vendored `@mermaid-js/tiny` script (12.4.1, exact) is outside the Rust
    supply-chain check, because `cargo deny` reads crates only. Default: the pin test
    (S-3558) checks its version, SHA-256 and inlined licences against the record
    beside it, and the dist attribution output lists them.

43. "Full width" departs from C-3541 and C-3599, which specify an `aria-pressed`
    toggle that removes the stage's maximum width, with no focus trap. The prototype
    opens a modal dialog (decision 28). Default: keep the dialog, because a toggle
    inside a long page loses the toolbar; the record needs an amendment to C-3541 and
    C-3599, or the dialog is replaced by the toggle.
    *Settled by the record (`adr_0035` Amendment (2), C-3575 item 7): the dialog is
    adopted and the button is named "Full view". The prototype label is now "Full view".*
44. A key handler on the stage region (`+`, `=`, `-`, `0`) departs from C-3541 and
    C-3599, which allow no key handler beyond native scroll. Default: keep it, gated by
    the single-key switch, with `=` bound to zoom in and listed in the map and the
    sheet; the record needs the amendment, or the handler goes.
    *Settled by the record (C-3575 item 8, request 1): the keys stay, bound through the
    shared key table, behind the switch, listed in the `?` sheet. The raw listener on
    the stage is gone; see decision 54.*
45. Prototype markup names differ from C-3592 and the record's Playwright specs
    (C-3573) pin the record's: `div.dgs` is `div.stage`, `div.dgc` and `div.dgfr` are
    `div.pic`, the takeaway is `p#<fig>-tk` where the record says `p#x-<id>-desc`, and a node
    row is `li#<fig>-r-<id>[data-cn]` where the record says `li#x-<id>--<node id>[data-n]`.
    Default: keep the prototype names and let the server follow C-3592 (the takeaway id
    in C-3540 and C-3592 becomes `-tk`); the region name is "<title>, <type> diagram,
    scrollable", and a repeat on the same page reads ", number N" (live pages too).
    *Overruled by the record (request 6): the server markup stands as the record
    states it. The prototype now uses the `-desc` suffix, `hex-diagram > figure`,
    `li#x-<block id>--<node id>[data-n=<ordinal>]` and the region name "<caption>,
    diagram, scrollable"; the repeat rule stays. `div.dgs` and `div.dgc` keep their
    prototype names.* Open departures that the record has not ruled on: the class
    names `div.dgs`, `div.dgc` and `div.dgfr` against `div.stage` and `div.pic`; the
    caption id sits on a `span` inside the `figcaption`, not on the `figcaption`
    (C-3540); the repeat suffix goes before the tail, "<caption>, number 2, diagram,
    scrollable", which the record does not have. Only `--dz` against `--zoom` is waived.
46. Three small departures from C-3541: the toolbar is always rendered and never
    `hidden` (the no-script case omits it), Fit never goes below 75 percent where the
    record allows any factor up to 100 percent (at 360 px the flowchart opens at 75,
    not 50, so labels stay readable), and a percent readout `output.dgz` is added.
    Default: all three, with the readout silent (`aria-live=off`). The dialog readout
    is silent while the dialog opens (the first Fit) and polite for the reader's own
    zoom steps, and the takeaway is copied into the dialog as the drawing's description.
    *Settled in part: the record does not adopt "always rendered and never `hidden`".
    It overrules that part (request 2): the toolbar is in the markup with `hidden` and
    script shows it. `aria-disabled` at the zoom limits is adopted (C-3541).*
    *Check of pass 5 (decision 55): the 75 percent floor contradicts C-3541's Fit rule,
    which stands, so it is removed; Fit is any factor up to 100 percent. The Full view
    cap of 150 percent stays as an open departure that asks for an amendment. The
    toolbar readout is now an `aria-hidden` span, not an `output` (an `output` has an
    implicit `role=status`, against C-3575 item 9).*
47. A view-time failure (kinds parse, refused, unsupported and render, the watchdog,
    a second load) replaces the stage with a pill that has no live region of its
    own, so the page says the pill text once through the figure's status line, and
    moves focus to the "Diagram source" summary when focus was inside the removed
    stage. The gallery specimens carry the status line; the focus move is not built
    because no specimen removes a live stage. Default: both rules; C-3590 needs to
    state them.
    *Settled by the record (C-3575 item 9) with one change (request 3): the pill is
    said once, through the page's one polite status region, and no figure has a
    `role=status` of its own. The focus move to "Diagram source" is adopted. The
    prototype uses its sr-only region `#cmst` for this (the record calls it
    `hex-status`).*
48. The text alternative follows C-3543 for a decision ("question: Signed?",
    "Otherwise, go to step 3", "Or go to step 4") and a fork ("in parallel, steps 3
    and 4"). Three readings go beyond it: a dotted flowchart edge adds "(dotted line)",
    a sequence reply reads "Gate replies to Browser", and an arrowless or
    bidirectional edge is not spoken (the specimens have none). Default: keep the
    additions, which tell what the legend tells; C-3543 needs them added.
    *Settled in part (request 4): an arrowless edge is no longer "not spoken" and is
    never worded as directed. The prototype reads it "A and B are linked" (flowchart
    rows: "Step 2 and step 5 are linked"), because the record gives no wording of its own. "(dotted
    line)" and "replies to" are noted for a later amendment, not adopted; pass 5 removed
    both from the text view, which now reads "Browser to Gate: POST /answer" and "go to
    step n"; the legend says what a dotted line means.*
49. The drawing's look fixes are made in the token binding only, never in the
    geometry: sequence number discs use `--ink-2`, the dashed frames of groups, loops and
    label boxes use `--edge` (C-3591 names `--line-2` and needs the amendment), the
    human and agent chips are 11 px with a text colour mixed toward `--ink`, and rules
    cover the actor head, icon symbols, composite states, lollipop and composition
    markers that Mermaid colours with a literal. Default: yes.
    *Settled by the record (C-3506 item 2): group, subgraph, swimlane and sequence-frame
    borders use `--edge`. The prototype now also uses `--edge`, not `--line-2`, for the
    state-diagram note and composite-state divider rules.*
50. `--edge` is `#6f7e8c` in the page and `#7a8896` in `diagram-samples/` and
    `tokens.css`, so in light the strokes of the embedded drawings are slightly
    darker than the samples (4.17:1 on white against 3.63:1). Default: keep the
    page's value; the pixel comparison above covers the dark samples, and the embedded
    copies are the light renders.
51. A class-diagram `note` cannot be styled in the console theme: Mermaid 12.4.1
    paints its two paths with an inline `!important` fill and stroke (yellow in both
    schemes, 1.1:1 against `--ink` text in dark), and no stylesheet rule outranks an
    inline `!important`. Default: preflight refuses `note` in a class diagram, and the
    class row of the ADR scope table lists it under "Not in release 1" (the record
    does not list it today); a class-note fixture and a sentinel test join `web:verify`.
    *Settled by the record (C-3506 item 3, owner decision 6): `noteBkgColor`,
    `noteBorderColor` and `noteTextColor` are set to `var(--token)` strings and no
    step rewrites Mermaid's output, so a class-diagram note is styled in the console
    theme; the refusal, the scope-table entry and the sentinel test are not needed.*
52. After a reload on a hash that names an element (for example `#q-031`), focus
    lands on that element, so Tab continues after it and the skip link is no longer
    first; a hash on a heading route such as `#record` keeps focus on the body.
    Default: keep, because a deep link should start at its target.

Amendment 2026-12-06 (2), what the diagram frame costs (`adr_0035` Amendment (2),
C-3574 to C-3579, C-3506, C-3507; requests to the prototype 1 to 6). Number 52 was
already taken by the hash-focus decision above, so these are 53 and 54:

53. The presentation model follows the record. The console shows each drawn
    diagram as an `img` whose source is the drawn SVG, made by one hidden engine
    frame per page, one diagram at a time; "one frame per diagram", "at most six
    live drawings" and removal of far drawings are gone, and a drawn diagram stays
    drawn. A diagram over its family's automatic budget shows "Draw diagram" and
    the text "Large diagram, draw on click" instead of drawing by itself: flowchart 80,
    state 40, class 30, ER 64, counted in nodes plus edges plus member rows;
    sequence always draws. The prototype keeps its inline sample SVGs, because it
    cannot run Mermaid or show an image of one, and says so on the Diagrams
    section and on the specimens. The waiting specimen is a small diagram marked
    over budget to show the state. Two owner decisions that change what a reader
    sees: each diagram has two theme variants (one per theme), and the theme switch
    swaps the image source with no message and no new draw (the prototype swaps
    nothing, it has one set of token-bound inline drawings); under forced colours the
    page opens "Diagram as text" in every engine and keeps the image (C-3506 item 5,
    owner decision 9). Not simulated: the 300 ms idle wait before a draw, the
    engine's creation on the first due draw, the four-replacement limit, "Reload to
    draw more diagrams" (C-3575 item 2), the image decode failure pill (C-3575
    item 4), the theme-variant swap and the forced-colours auto-open of "Diagram as
    text". Default: the record's budgets.
54. The prototype follows requests 1 to 6 of the record. (1) The zoom keys are one
    branch of the shared single-key handler of component set II, not a listener on
    the stage; the prototype has no helper named `bindKeys`, and this handler is its
    equivalent. They work in the page and in Full view, behind the switch and a
    pending `g`, and are in the `?` sheet. (2) The toolbar is in the markup with
    `hidden` and `dgInit` shows it; the no-script specimen keeps it hidden. (3) No
    figure has a `role=status`; zoom, "Drawing diagram", "Diagram drawn" and the
    agreement pill go through `caSay` into `#cmst`, the sr-only status region
    (the record calls it `hex-status`; the page also has `#toasts`, a status region
    for toasts). Full view is the exception, decision 55. The static view-time specimens say
    nothing at load. (4) An edge with `nh` (no arrowhead) reads "A and B are linked" in every type, flowchart family
    included ("Step 2 and step 5 are linked", with no "End." on a node whose only edge
    is arrowless); the record gives no wording, so this is the prototype's choice for
    the server to confirm. No specimen has such an edge. (5) The `--edge` token replaces `--line-2` in the drawing's note and
    divider rules. (6) Markup: `hex-diagram > figure`, id suffix `-desc`, rows
    `li#x-<block id>--<node id>[data-n]`, region name "<caption>, diagram,
    scrollable"; the comment key of a node row is read from its id. The button is
    "Full view". Default: all of it, as the record states it.
55. Check of pass 5 against the record, what it found and what changed. Fixed in the
    page: the region name puts the repeat counter before the fixed tail ("<caption>,
    number 2, diagram, scrollable"); the zoom keys also act when focus is on the Full
    view dialog's Close button; row ids and comment keys keep the real node id
    (`--Q`, `n-Q`, C-3521, C-3545); the toolbar readout is an `aria-hidden` span; Fit has
    no 75 percent floor (C-3541); "(dotted line)" and "replies to" are gone from the
    text view; a flowchart row for an arrowless edge reads "Step 2 and step 5 are
    linked" and does not say "End."; the sequence drawing's four fixed ids take the
    `@@` prefix; the failure figures' takeaway has `id=<fig>-desc`; the click draw
    keeps its button ("Drawing…", `aria-disabled`, focus kept); `data-cost` and two
    "frame" hints are gone. Open departures, stated and not settled: the Full view
    Fit cap of 150 percent (C-3541 says 100); the Full view readout stays a polite
    live span because `#cmst` is inert behind a modal dialog, against C-3575 item 9;
    class names, the caption span id and the repeat suffix (decision 45). Not done:
    a specimen with an arrowless edge (new fixture); the forced-colours auto-open and
    theme-variant swap (listed as not simulated, decision 53); the two missing
    failure pills (decision 53).

## Known gaps

What the second design pass leaves, on purpose. None blocks the spec.

- **Two choice implementations.** The set I choice (`decBlock`, its key handler and
  its copy handler) and the set II choice (`xchoice`, `xdo`, `xgo`) both ship in
  the prototype. The set I Choice group, Code block and Tabs specimens are the
  degenerate cases of the set II parts, which are the spec. Merging them is too
  large for this pass; the record's embedded block, the inbox decision controls
  and the gallery Choice group still run on set I. The ADR, the gallery explorer
  specimens and the inbox detail's option preview run on the set IV explorer.
- **The `### Option N` heading form** of an option has no specimen. Only the
  `:::option` form and the Considered Options table are shown.
- **Axe false positives on hex cells.** The gallery's DAG specimen reports
  colour-contrast failures on the hex-cut node text because the cut shape is a
  pseudo-element layered under it. The text sits on the panel fill, and those pairs
  are the ones in the Contrast table.
- **Comment anchor names.** `#thbtn` now reads "auto t, theme", so its name starts with
  its visible text. The record's comment anchors (`mark.anc[role=button]`) still
  fire axe's label-in-name rule, because their name starts with "Comment N", not
  with the quoted text.
- **Line-link mode.** After Enter on a line number the route handler moves focus to
  the line's `span`, where the arrow keys do nothing; Shift+Tab re-enters line mode.
  Enter does not copy the line's link.
- **Dark twin in the gallery is lazy.** A section's dark pane is built when it
  scrolls within about 1400 px, so find-in-page does not match an unbuilt dark specimen
  until then, and the gallery's height grows as twins build. A deep link into a dark id
  builds every twin first, so it resolves. The light pane is always built.
- **Two Tab stops per option.** Each option card keeps its preview region and Copy
  as separate Tab stops; digit keys, `a` and Enter bypass them.
- **No gallery grouping.** The gallery navigation is one flat list; "Component set
  II" is a link, not a heading.
- **Targets are annotated by script.** The server writes `data-c`, `data-ck` and
  `data-cl`; the prototype adds them after render from one rule table. Keys are the
  element id, else an ordinal path (`adr-drivers/item-2`), not the h8 and slug forms of
  C-3434; the document and the record text both use `record-top`. Tab buttons, tab panels,
  matrix rows and cells, contract cards and index rows, timeline rows, consequences
  ledger items, the outcome card, the header strip, relation chips and `data-c-for` stops
  (the option radios) have no target of their own: the nearest section or the whole
  grid takes the comment (diagram nodes are targets, in annotated views only). A click
  on an option row comments on its choice. The "Not filled" placeholder is a `slot`
  target (`slot-<name>`). Inbox and `/records` comments are
  stored by view, not on the record they name.
- **The envelope is built from the page.** Source, neighbours, ordinal and state come from
  the rendered text and fixed strings, and `rev`, ids and the session id are fixtures.
  Only code targets carry source lines. The three gallery envelopes are illustrative,
  with invented line ranges. The anchor ladder (quote search, `pos` hint, `fp`) is only
  simulated: a thread is unanchored when its key is not on the page, and the
  "Simulate a record change" button in the step inspector removes the open target's
  key rather than rewriting text.
- **Send to under the gate** is a static list in the gallery; the live composer shows
  only "This session" and "Note on the record".
- **Marks sit inside headings.** On an option panel or interface change the mark is a
  link in the heading, so the heading's name includes the count; the shipped console
  puts it after the heading as a sibling (C-3437).
- **Old sample threads stay.** The ADR's and review's line comments and the record's
  rail threads are listed in the panel as "an older thread" with a link, with no
  Resolve button.
- **Phone bar.** The toggle moves into the bottom bar at 640 px and below. At 320 px the
  bar wraps to three lines (84 px); the sheet measures it, so nothing is covered.
- **Diagram drawings with constructs the specimens lack.** The rules for the actor
  head, the icon symbols, composite states, the lollipop and composition markers are
  written and an actor head and a symbol injected into the sequence drawing resolve to tokens; no
  specimen draws a composite state or a lollipop, and the sentinel test (override the
  tokens, assert that every painted value is a sentinel) is not in `web:verify`.
  `diagram-samples/README.md` still says the drawings carry "no colour literal", which
  holds for the theme block only: Mermaid's own default rules and paint attributes remain.
- **A class-diagram note in the prototype keeps Mermaid's own yellow in both themes**
  (the static copy comes from the frame spike and is not redrawn). The record
  settles the product: the three note variables are `var(--token)` strings and no step
  rewrites Mermaid's output (C-3506 item 3, decision 51).
- **The prototype cannot run Mermaid.** The seven drawings are static copies from the
  frame spike, so a source edited in the page does not redraw, the failure and
  waiting states are staged by data attributes, and the draw queue, the budgets and the
  agreement pill are simulated by a page script standing in for the engine's messages
  `drawn`, `error` and `model` (C-3576). The Mermaid parse message on the error specimen is
  illustrative. The ADR, plan and review pages reuse the flowchart, state and sequence
  samples, so their drawings match the type samples, not the page's own text. The
  24-node size warning shows no drawing, only the message. The state diagram counts
  the start and end marks as nodes, as Mermaid's accessors do (an assumption the
  server reader must match, C-3588).
- **Edges and sequence messages are not comment targets.** Only nodes, states, classes
  and entities are, through their rows in "Diagram as text"; a sequence has no node rows,
  so only the figure, its caption and its source lines take comments.
- **Gallery diagrams are not live comment targets.** The specimens show a static thread
  on one node; comment mode works on the ADR, plan and review diagrams only.
- **Diagrams not tested with a screen reader.** The text view is the equivalent, and the
  keyboard path is scripted, but no assistive technology was run. The region at 360 px
  scrolls inside itself; its content is not reflowed.
- **`render=false` is a specimen only.** The prototype shows the fence as source; it
  has no rule that reads the flag on a live block.
- **Not run on the new parts:** axe, a screen reader and a keyboard pass on a real touch
  device. The checks done are the route load in both themes, overflow at 360 and 1280
  px (diagrams included), and a scripted pass of mode, cursor keys, click, quote error, send, panel keys and
  the code and selection paths. For the diagrams, in headless Chromium only: the pixel
  comparison with the standalone samples in both themes, forced colours, reduced
  motion, the Draw button, zoom keys and the Full view dialog, and a duplicate-id scan
  (the pass 3 run; pass 5 was checked by an external structure and keyboard run in
  Chromium, Firefox and WebKit). No Windows run.

Left after the fix pass on steps 1 to 3 (each recorded, none blocks the spec):

- **States reachable only in the gallery.** Pending, expired, Other picked, six options,
  find in page and 360 px live in the gallery specimens, not behind the palette's
  "Simulate" commands, which only merge plan steps. The overview row says Sending while a
  send is pending; the Stale and Expired rows have no specimen of their own.
- **ADR fixtures.** `#adr-long` has 40 contracts in 8 groups and 20 scenarios, not the 52,
  11 and 39 of adr_0034; every fold rule is exercised. Its six-option choice is answered
  tabs without previews, and `#record` keeps the set I embedded decision block.
- **Gallery specimens without a Markdown source:** the overview, ruler and "Not filled"
  block (they live on `#adr` and `#adr-long`), the comment hook texts, and the set I
  sections.
- **Built differently from the notes, kept:** each explorer owns one `.xst` status node, not a
  single shared one; the slot ruler stays open at 360 px; the preview is `div.pv
  role=group` with its scroller inside; the line-number gutter hides below 560 px; the
  contract-group fold announces by toast; "Plans that implement this ADR" has no ruler entry;
  the composer is a bottom sheet at every width; thread-mark names omit the parent label and
  marks sit inside headings; the Decision Drivers fixture uses Pro, Risk and Cost lead words; the answered-tab names include
  the key digit, chips and summary, and axe still reports label-content-name-mismatch on a
  few of them (the list rows of six-option choices).
- **Diagram specimens not added:** the `diagram-semantic` and
  `diagram-link` lint classes have no specimen (C-3551 folded label length and syntax
  into `diagram-size` and `diagram-gate`; C-3589 removes `diagram-render` from the lint
  table, and its view-time pills have specimens), and the case where the
  frame sends no `model` message has none. A linked node is underlined in the
  text view only; the link itself is in "Diagram as text", named by the heading it
  points at. The unread-lines sentence of the text view (lines the console could not
  read) shows on the parse-error specimen only.
- **Retired ids.** The old ADR section ids (`adr-sum`, `adr-matrix`, `adr-dec`, `adr-toc`,
  `adr-relations` for the old rail, and about 35 more), the set I specimen ids (`x-fb*`,
  `x-idle*`, `x-src-fchoicediff*`, `gal-fchoicediff`) and `#fab` are gone. An old bookmark
  shows "Target not found" and keeps the current view. `adr-relations` is now the chip list in
  the header strip.
- **Cost.** The file is 781,555 bytes (gzip 213,793), against 470,506 (gzip 150,238)
  at HEAD before the diagram pass (+66 percent, gzip +42 percent; an earlier note gave
  469,052) and 321,357 (gzip 100,091) at the second pass. The Activity drawing is about
  36 percent of the drawings because Mermaid's `neo` look draws its two stadium nodes as
  rough paths; a classic look in the frame would drop most of that, and it was not
  tried here. Each drawing repeats about 12 KB of Mermaid style. The seven embedded drawings and their lifecycle script make the
  difference; the product loads one Mermaid file instead and draws on demand. Every
  view is built at load, so the document has about 54 percent more nodes than at the
  second pass. Building gallery groups lazily on first visit is the fix; it is not
  done in the prototype.
- **Code line anchors are 34 by 24 px**, so they meet the 24 px target size without
  making a code line taller; they stay out of the Tab order (`tabindex="-1"`), the
  keyboard path being the code group itself.
- **Axe label-content-name-mismatch** no longer applies to explorer tabs (they are named by their
  own content); the radios keep `aria-labelledby` inside their label.
- **Inline `style` on the icon sprite** (16 elements, tokens only) predates the diagrams
  and stays (a redesign of the sprite). The Mermaid drawings carry inline `style` and
  paint attributes of their own (decision 30); the page's rules bind their colours
  to tokens, and forced colours were checked on four types. The unmapped strokes C-3591
  names stay a test item: in forced colours the sequence number discs and arrowheads still
  show grey outside the system palette.
- **Lazy gallery build** (about 19,600 nodes at load) is a redesign and stays, as noted
  under Cost.
