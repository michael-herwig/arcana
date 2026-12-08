# Research: hex console ADR view II, decisions on top, one wide column and an options explorer

## Metadata

**Date:** 2026-12-05
**Domain:** web | ux
**Triggered by:** the owner's review of the prototype `#adr` route (`.agents/design/hex-web-console/index.html`, key `g a`) on 2026-12-05: the ADR view is "too clumsy", the considered options lack room "especially with the right hand side", the page should be "more guided" with "decisions on the top" and "links to jump", options should be a click-through "tab design", with "a compare button"
**Expires:** 2027-03-05, or when the `adr_0034` amendment "ADR view II" lands, or when T10P5, T10P6 or T10P9 measures a budget or a width that contradicts this note
**Status:** current
**Supersedes:** in part `hex-console-components-ii-2026-12.md`: § 8 (choice layouts `auto` and `compare`, the diff checkbox), § Decision view: interaction model, and § Example ADR page (three columns, rails). The rest of that note stands.
**Feeds:** adr_0034 (amendment "ADR view II", future), plan_hex_web_console_t10_component_set_ii (C-007: T10P5, T10P6, T10P9), the prototype design run that follows

This note is the synthesis of a design workflow: four research lanes (the current view measured, prior art, the guided template, layout widths), three proposals (decision-desk, option-tabs, guided-slots) and three judges (owner, author, accessibility). All three judges picked decision-desk. This note takes it as the base, adds the grafts the judges named, and fixes or answers every defect they listed. Nothing here is built or rendered. Every pixel and byte figure is arithmetic, not a measurement. No screen-reader pass has run.

## 1. The decision

The owner's words: "For the ADR view, it's too clumsy. For example the considered options in the middle: it's not enough space, especially with the right hand side. I'd rather expect more content and more guided. With guided I mean the AI should be guided to some kind of template it can fulfil, but rather on the top, like decisions, and then with links to jump. And then for the considered options, I think I like the way you can click through or see the different effects. But if it's too much to really view, maybe rather have some kind of tab design or something: you can click multiple options, but then the content changes based on which option you click. And then maybe have a compare button where it's just compared. Not sure."

The decision in five lines:

1. **One wide column.** Both rails go. The record gets 1,229 to 1,403 px instead of 657 to 831 px. Prose keeps a 74ch measure; previews, tables and comparisons take the full width.
2. **Decisions first.** A derived "Decisions in this record" overview opens the page: every decision, its state, its answer and a jump link. A slot ruler under it shows which template slots are filled.
3. **A guided template.** Every ADR has the same `##` slots in the same order. Lint names an unfilled slot. The page shows it as "Not filled", never as silent absence.
4. **Options explorer.** Each choice is a list of options beside one panel. Picking an option shows its effects, preview, trade-offs and consequences. Nothing is sent until Enter or Send.
5. **Compare on demand.** A Compare button (key `v`) shows a facet table of where the options differ, then a diff of the shown option's preview against the recommended one.

The owner was unsure about the form ("tab design or something … Not sure"). This note decides: a radio list with one detail panel while the decision is open, and vertical tabs once it is answered. Section 4 says why.

## 2. Page skeleton

### Wireframe at 1440 px

Content column 1,382 px. Explorer list 240 px, gap 12 px, panel 1,130 px (1,100 px inside).

```text
┌ app header (sticky, existing, --hh) ─────────────── [Search  Ctrl K] [?] ┐
├──────────────────────────────────────────────────────────────────────────┤
│ ADR-0035  Wake loop for idle sessions                                    │
│ [Proposed] 2026-12-05 · M. Herwig · tier high · door: two-way            │
│ ⇢ 0030  ⇠ 0029 · Needs you: 3 · 3 comments · [Contents]                  │
├ Decisions in this record ────────────────────────────────────────────────┤
│ Question                          State          Answer          Go      │
│ How does an idle session wake?    ◆ Needs you    rec. I2 Push    →       │
│ Fallback when the hook is absent? ◆ Needs you    rec. Poll 30 s  →       │
│ Clarify: one socket per session?  ◆ Needs you    rec. yes        →       │
│ ▸ Decided here: 6 (agent defaults: 5)                                    │
│ 2 open threads · [Accept all 1 recommendation]                           │
│ Slots: Context ✓ Drivers ✓ Options ✓ Outcome ✓ … Validation ○ not filled │
├ Context ─────────────────────────────┐ (74ch, about 610 px)              │
├ Decision drivers ────────────────────┘                                   │
├ Considered options ──────────────────────────────────────────────────────┤
│ How does an idle session wake?                                           │
│ ┌ list 240 ────────────┐ ┌ panel, 1,100 px inside ─────────────────────┐ │
│ │ 1  I1 Poll           │ │ I2 Push over the socket   Recommended       │ │
│ │ 2  I2 Push    rec. ◆ │ │ Showing the recommended option. Not picked. │ │
│ │ 3  I3 Stop hook      │ │ Summary (74ch)                              │ │
│ │ ──────────────────── │ │ What changes for you                        │ │
│ │ Your pick: none      │ │ Preview: hex.md › console (about 133 cols)  │ │
│ │ [Send]               │ │ Gains · Costs · Risks                       │ │
│ │ [Accept I2  a]       │ │ If chosen · Touches C-3020, C-3491          │ │
│ │ [Compare  v]         │ │                                             │ │
│ └──────────────────────┘ └─────────────────────────────────────────────┘ │
├ Matrix (in place, after the explorer) ───────────────────────────────────┤
├ Decision outcome · Consequences · Sub-choices · NFR ─────────────────────┤
├ Contracts (52): index table, then groups ─────────────────────────────────┤
├ Scenarios · Validation · Open questions · Links · Changelog (timeline) ──┤
```

### Wireframe at 360 px

Content column 328 px. The list stacks above the panel. The panel is 298 px inside: 30 preview columns, or 38 with the line-number gutter hidden below 480 px.

```text
┌ app header ────────────────┐
│ ADR-0035 Wake loop          │
│ [Proposed] door: two-way    │
│ Needs you: 3 · [Contents]   │
├ Decisions in this record ──┤
│ How does an idle session    │
│ wake?                       │
│ ◆ Needs you · rec. I2  →    │
│ Fallback when the hook is   │
│ absent?                     │
│ ◆ Needs you · rec. Poll  →  │
│ ▸ Decided here: 6           │
│ Slots: 11 ✓ · 1 ○           │
├ Considered options ────────┤
│ How does an idle session    │
│ wake?                       │
│ ( ) 1 I1 Poll               │
│ ( ) 2 I2 Push  rec.         │
│ ( ) 3 I3 Stop hook          │
│ Your pick: none             │
│ [Send] [Accept I2 a]        │
│ [Compare v]                 │
├ I2 Push over the socket ───┤
│ Showing the recommended     │
│ option. Not picked.         │
│ summary, what changes       │
│ preview (scrolls in pre)    │
│ gains, costs, if chosen     │
└────────────────────────────┘
```

### Widths

Content = `main` inner width (P:107: `max-width:1480px`, padding `max(16px,2vw)`). Panel inner = content − 240 list − 12 gap − 30 padding and border. Columns = (inner − 60) / 7.8 for 13 px mono with the 58 px gutter. Estimates, ±1 column, scrollbar ignored.

| Viewport | Content | Panel inner | Preview columns | Compare side by side, each | Today's centre (P:220) |
|---|---|---|---|---|---|
| 360 | 328 | 298 (stacked) | 30 (38 without gutter) | stacked | 328 |
| 1024 | 983 | 701 | 82 | 37 | 983 (single column today) |
| 1280 | 1,229 | 947 | 113 | 52 | 657 |
| 1440 | 1,382 | 1,100 | 133 | 62 | 810 |
| 1920 | 1,403 | 1,121 | 136 | 63 | 831 |

- **The list sits beside the panel** when the explorer's container is 900 px or wider. Below, it stacks. At 768 px the panel is 706 px inside (82 columns) instead of 454 px beside a list.
- **The cliff at 1,241 px disappears.** Every width now uses the layout that 1,240 px and below already use (P:725).
- **Text beside a preview never happens** inside a panel. That needs 610 + 12 + 682 = 1,304 px inside, more than the widest panel (1,121 px). Text sits above the preview at every width, so no extra container query is needed.

### Measure rule

- Prose blocks (paragraphs, list text, the summary, rationale) keep `max-width:74ch` (P:708), left-aligned. The space to their right stays empty.
- Previews, code, tables, the facet table, diffs, the matrix and the contract index are direct children of their section or panel and take the full width (P:757).
- Nothing is centred. The left edge of prose and of previews is the same line.

### Where the right rail's content goes

| Rail card (today, P:2249) | Goes to |
|---|---|
| Weighted-matrix summary | The matrix renders in place under the explorer. Its total per option shows as a chip in the list row and as a row of Compare's facet table. |
| Decision card (read-only copy of q-031 with previews) | Removed. The overview row and the explorer replace it. |
| Relations | The header strip's relation chips only (C-3440). |
| Timeline (compact) | The Changelog slot renders as the timeline. The newest entry shows in the header strip ("Amended 2026-12-05"). |
| Comments | The header count links to the existing threads panel. The overview footer shows "n open threads". Anchored threads stay inline. |

The left rail goes too. Its section list becomes the slot ruler and the palette's "In this record" group. Its "Contracts" index becomes the Contracts slot's index table. Its needs-you markers become overview rows. The nested scroller (P:724) goes with the rails.

### Persistent navigation without a rail

- **No new sticky layer.** The only sticky element stays the app header, so `scroll-padding-top: var(--hh)` (P:78) keeps every focus target clear (SC 2.4.11).
- **The header strip** (in flow, not sticky) carries "Needs you: n", which jumps to the overview, and a **Contents** button.
- **Contents** opens the existing palette with only the "In this record" group: the overview, each slot, each decision, each contract id and title. It works from any scroll position through the sticky header's existing Search button, `/` and `Ctrl K`. On a record route the palette lists "In this record" first even when opened from the header.
- **Fallback.** If the navigation check in § 9 fails on the 52-contract fixture, restore a 232 px left rail with the slot list only (content 1,138 px at 1440, previews about 102 columns).

## 3. Decisions overview

### What it is

A derived part `decisions`, placed after the header strip and before the first slot. The agent never writes it. It is a `section` named by its `h2` "Decisions in this record". It holds a `table` with `th scope=row` on each question, then a footer, then the slot ruler.

### Rows, in this order

| # | Source in the Markdown | Question cell | State | Answer cell | Jump target |
|---|---|---|---|---|---|
| 1 | The `choice` under `## Considered Options`, else the H1 and `## Decision Outcome` | the choice label, else the H1 title | the choice state, else from the Status word | Chosen, else Recommended, else the matrix winner ("matrix leads") | `#x-<choice id>` (the explorer), else `#decision-outcome` |
| 2 | Every other authored `choice`, in source order | its label | open, picked, pending, answered, expired | as row 1 | `#x-<choice id>` |
| 3 | Every `decision` directive | its question | the folded queue state | the answer, else the recommended key | `#x-<id>` |
| 4 | Every `[NEEDS CLARIFICATION: q] Recommended: a` marker | "Clarify: q" | open, answered, stale (C-3442) | "rec. a", or the answer | `#clarify-<n>` |
| 5 | Each row of the `## Sub-choices` table (also a legacy `### Sub-choices`) | the Axis cell | agent default | the Chosen cell | `#sub-<axis slug>` |
| 6 | Each item of a legacy `## Decisions for the owner` list | the text before the item's first colon | agent default | the text after it, else "see text" | `#owner-<n>` |

The server adds the anchors `sub-<slug>` and `owner-<n>` to the table row or list item, so the jump lands on the source line.

### States, each a word plus a glyph

| State | Word on the page | Mark |
|---|---|---|
| Waiting for the owner | Needs you | brass ◆ |
| Picked, not sent | Picked, not sent | brass ◇ |
| Sent, waiting for the ack | Sending | brass, `aria-busy` |
| Answered by the owner | Answered | brass ✓ |
| Decided by the agent, open to a comment | Agent default | cyan ○ |
| Record accepted, no open item | Decided | plain ✓ |
| Marker changed after its answer | Stale | dashed border |
| Past its deadline | Expired | grey, with the reason |

Brass marks the human, cyan the agent. Colour is never the only cue: every state is a word.

### Folding

- **Open rows are never folded.** Every row in Needs you, Picked, Sending or Stale shows.
- **Decided rows** (Answered, Agent default, Decided) sit in one native `<details>` "Decided here: n (agent defaults: k)", closed when any row is open, open when none is.
- adr_0034 would show 0 open rows and 37 decided rows (1 + 9 sub-choices + 3 markers + 24 owner items) behind one line.

### Footer

One line: "n open threads" (links to the threads panel), then C-3442's "Accept all n recommendations" button when 2 or more markers are open. That button moves here from above the first marker. It keeps its confirmation and has no key.

### No open decision

The table is replaced by one line: "Nothing waits for you. Accepted 2026-12-05: A, built in D's order." The decided rows stay in the `<details>`, so the page keeps its decision index.

### Jump links and keys

- Each question cell is an `<a href="#…">`. Enter follows it. The target gets `tabindex=-1` and takes focus. For a choice the target is the explorer's `fieldset`, so focus lands inside the choice and its keys act at once.
- `g d` (gated by the single-key switch) moves focus to the overview's `h2` from anywhere on a record page. It extends the existing `g` map (P:1344), where `d` is free.
- `j` and `k` (gated) move between the rows' links while focus is in the table, as in the records list (C-3452).
- "Needs you: n" in the header strip is the pointer path to the overview.

### Answering in place

The overview does not answer. It moves you to the item, and you answer there without leaving the page: digits, Enter and `a` in the explorer, or the clarify controls. This keeps one answer path per decision and one place per state, instead of today's four (header, outcome card, rail card, TOC marker). The only action in the overview is the record-level "Accept all n recommendations", which already exists.

To overturn an agent default (rows 5 and 6), you comment on its row. The comment goes to the agent with the row's context envelope (comment-anywhere note). The agent edits the record.

### Derivation, no duplicate authoring

Every cell comes from text the agent already writes: the choice and option directives, the `**Chosen Option:**` or `**Recommended Option:**` line, the markers, the Sub-choices table and the queue state. Nothing is written twice.

**Parser fix (a precondition).** `chosen_option()` (`crates/hex/src/console/views/typed.rs:285`) matches only `Chosen option: "<name>"`, which no real ADR uses. It must accept `**Chosen Option:**` and `**Recommended Option:**`, with or without the colon inside the bold. The value may be an option value (`i2`), an id, a label, `Option <n>`, a bare token (`O3`, `A`, `(a)`), or a list ("B, D3, W3", C-3440). An unresolved value renders as text with C-3441's "Not parsed as outcome" note. The state comes from the Status word, so nothing is written twice.

### Slot ruler

One line under the footer: a link per slot in template order, each with a glyph and a word: ✓ filled, ○ not filled, "N/A", or "extra" for a heading outside the template. Counts where useful: "Contracts 52", "Open questions 3". It is the in-page contents list for pointer users. At 360 px it folds into a `<details>` "Slots: 11 filled, 1 not filled".

## 4. Options explorer

The `choice` directive renders as an explorer everywhere: ADR, discussion, plan, gallery. A `decision` directive and an inbox item use the same markup in view-only mode with the decision's own controls.

### Structure

- A `fieldset` (`hex-choice`) whose `legend` is the question. It holds the list column and the panels.
- **List column.** One row per option: a `label` wrapping the kbd digit (`aria-hidden`), the native radio, the option title, a one-line summary (clamped to 2 lines visually, full text in the panel), and chips: Recommended (cyan), Picked or Chosen (brass), the matrix total when a matrix names this choice, and the door chip. Rows are at least 44 px tall, so the hit box passes 24 px (SC 2.5.8).
- **Answer bar** at the foot of the list column, never after the panel, so the controls stay near the list whatever the panel's length: "Your pick: none" or "Your pick: I3", the Send button, "Accept I2 (a)" when there is a recommendation, and the Compare toggle.
- **Panels.** One `section` per option, `role=region`, named by its heading. Every panel is in the HTML. Script hides all but the shown one with `hidden="until-found"`.

### View and pick

- **Nothing is preselected.** Before the first pick the panel shows the recommended option, else option 1.
- **A caption above the panel always says what you see and what is picked.** "Showing the recommended option. Not picked." · "Showing I3. Your pick: I3, not sent." · "Showing I1, found by search. Your pick: I3."
- **A pick changes the view.** A click on a row, an arrow key in the radio group, or digit n checks the radio, and the panel follows. Panels are preloaded, so there is no delay.
- **A pick never sends.** Enter or Send sends the pick. `a` sends the recommended option. Both are C-3423's keys, unchanged. The Send button names the pick: "Send I3". With nothing picked it reads "Send" and pressing it says "Pick one of 3 options before sending", tied by `aria-describedby`, as C-3423 already says.
- **Find in page** can reveal a hidden panel (`beforematch`). That changes the view only, never the pick, and the caption says so.

### Why radios, then tabs

- **While open, a native radio group.** Picking is the answer, so the APG radio pattern fits: one tab stop, arrows move and check, the legend names the group. C-3430 ("tabs are never an answer control") holds without an exception, because the open explorer has no tabs. This was the unanimous verdict of the three judges.
- **Once answered or expired, APG tabs.** The C-3425 answered state disables the fieldset, and a disabled radio cannot be browsed. View-only is exactly what tabs are for: `role=tablist` with `aria-orientation=vertical`, Up and Down, Home and End, automatic activation (allowed, because the panels are preloaded), and a digit shows option n. The chosen tab carries a brass "Chosen" chip and is selected first.
- **Rejected: tabs while open, with a separate answer key.** It needs a C-3430 amendment, and a tab that stages an answer is a hidden answer control (judges' verdict).
- **Rejected: all options side by side as the default.** It is what fails today: 3 cards of 272 px never fit (current-state lane, § 1).

### The swap from radios to tabs

1. Send sets the pending flag before the first await (C-3425). The button keeps its label with `aria-disabled`.
2. On the server's `applied` ack the record morphs and the explorer re-renders as tabs.
3. If focus was inside the explorer, the client moves it to the selected tab (the chosen option) after the morph.
4. `hex-status` says once: "Sent I2. Answered. Options are now view only. Undo with u."
5. The answer bar reads "Answered: I2 · Undo" while the reverse window is open (C-3425). Undo morphs back to the radio group, and focus returns to the checked radio.

### Panel content, in order

| # | Part | Source in the option body | Width |
|---|---|---|---|
| 1 | `h3` (one level below the enclosing heading) repeating the option title, with its chips | the option label | full |
| 2 | Summary | the first paragraph (C-3420) | 74ch |
| 3 | What changes for you | list items starting `Effect:` | 74ch |
| 4 | Previews | 0 to 3 fences, `formats`, `tabs` or `compare` (C-3420, C-3421) | full |
| 5 | Gains, Costs, Risks | items starting `Pro:`, `Con:`, `Cost:`, `Risk:` (C-3407) | 74ch, two columns from a 720 px panel |
| 6 | If chosen | items starting `Consequence:` | 74ch |
| 7 | Touches | one item `Touches: C-3020, C-3491, crates/hex/src/x.rs`, rendered as links | 74ch |
| 8 | Other | the "Other, explain" option only: its labelled textarea (C-3424) | 74ch |

Effects come before trade-offs because the owner asked to "see the different effects". An option with no `Effect:` item shows the line "What changes for you: not written" and lint warns `option-effect-missing`. An option with no previews shows no preview area and no placeholder: a preview is required only when the options differ in shape (C-3482).

### Previews

- Previews follow C-3420 to C-3421 unchanged: caps, languages, `formats=`, line notes, `hl`.
- The first preview shows. The rest sit under "More previews (n)".
- Each preview is a focusable, labelled scroll region ("Preview of I2, hex.md › console"), so a wide line scrolls inside its own region (SC 1.4.10 code exception).
- Below a 480 px panel the line-number gutter hides (about 30 B CSS), which gains 8 columns.

### Compare

- **Entering.** The Compare button (`aria-pressed`) or `v` (gated) while focus is inside the explorer. The panel area turns into a compare region. Focus moves to its heading (`tabindex=-1`): "Comparing I3 with I2 (recommended)". `hex-status` says "Comparing I3 with I2. 4 of 8 rows differ."
- **Leaving.** The button, `v` or Esc. Focus returns to the Compare button. `hex-status` says "Compare closed."
- **The facet table, first.** One column per option, at most 5. One row per facet: Summary, What changes for you, Gains, Costs, Risks, If chosen, Touches, Preview (language and line count), Matrix total (only when a matrix names this choice). A missing facet cell reads "not written", never a blank. A native checkbox "Only differences" hides rows whose cells are equal across the shown options. Equal means the same text after trimming, collapsing whitespace and stripping emphasis marks, compared case-sensitively. The checkbox writes "Showing k of n rows" to `hex-status`. It is off by default (NN/g: a highlight switch, not a hidden default).
- **The preview diff, second.** The viewed option against the base:
  - Base: the recommended option while open, the chosen one once answered. A native `<select>` "Compare with" changes it. When the viewed option is the base, the base moves to the first other option and the heading says so.
  - One fence each, same language: a unified diff through C-3432's `similar` diff, at full panel width (113 to 136 columns).
  - Several fences: paired by `title`, then by position. An unpaired fence shows on its own.
  - Different languages, or a diff past its 50 ms deadline: side by side (52 to 63 columns each), stacked below a 900 px container.
- **Which options.** All options in the facet table up to 5. With 6 to 9 options (possible only without previews, C-3421), the facet table shows the viewed option and the base, and links to the matrix for the whole set.
- **Narrow screens.** Below a 720 px container the facet table shows two columns only, the viewed option and the base, in a focusable labelled scroll region whose first column is sticky. No cell inside is focusable, so the sticky column covers no focus target.
- **Digits and arrows still work in Compare.** They pick, the compared option follows, and the base stays.
- **Not in the URL.** Compare is a view toggle. Back does not leave it, and the fragment stays free for anchors (this fixes the `#x-q031:cmp` collision with hash routing and anchor jumps). The comment envelope records it in `seen` as `compare` and `diff_base`, which the comment-anywhere allowlist already holds.
- **Replaces** C-3422's "Show changes from <against>" checkbox and the `layout=compare` grid.

### Two options and six options

- **Two:** a two-row list. Compare's facet table has two columns, and the diff is direct.
- **Six (no previews):** a six-row list, about 264 px tall. Compare is pairwise plus the matrix link. The digits 1 to 9 cover up to 9 options. More than 9 options is `option-count` (C-3421, unchanged).
- **The script hides panels, not CSS `:nth-child`.** It sets `hidden` on every panel except the shown one, so any count works with no per-index rule. Without script all panels show stacked with their headings, and nothing sends, which is the shipped no-script contract.

### The same explorer elsewhere

- **Discussion:** every design question is a `choice` (C-3481). It renders as this explorer. Its container decides the layout: list beside panel at 900 px or wider, stacked below.
- **Plan:** an Interface changes `choice` or any authored `choice` renders the same.
- **Inbox and `hex-decision`:** C-3490 renders the asked version's options. They use the view-only (tabs) explorer with the decision's own controls and keys (C-3423, unchanged: `a`, `x`, `1` to `9`, T0 and T1 tiers, no key for a one-way decision).
- **Overview on other records:** a discussion or plan with 2 or more decision rows gets the same overview part. An ADR always gets it.

## 5. Guided template

### Slots

One const table in the lint module drives the lint, the renderer (placeholder text and ruler order) and a test that compares it to the template headings. The instruction text lives once, in that table. The template's `<!-- slot: … -->` comments are generated from it and checked by the same test, so the two cannot drift.

Bounds count source lines, without blank lines and comments.

| # | Slot (heading) | Rule | Bound | One-line instruction |
|---|---|---|---|---|
| 1 | `# ADR: <title>` | required | ≤ 90 characters | Name the decision as a question or a short noun phrase. |
| 2 | `## Metadata` | required | ≤ 15 lines | Status word first; the note goes on `**Status note:**`. |
| — | Decisions | derived | — | Never written. The console builds it. |
| 3 | `## Context` | required | ≤ 30 lines | What forces this decision now, with sources. No option names. |
| 4 | `## Decision Drivers` | required | 3 to 7 bullets, each ≤ 2 lines | What a good answer must do, most important first. |
| 5 | `## Industry Context & Research` | optional | ≤ 20 lines | Link the research note and state the one finding that matters. |
| 6 | `## Considered Options` | required | one `choice`, 2 to 5 options with previews (2 to 9 without), each ≤ 40 lines; optional `matrix` | Each option: summary, `Effect:`, trade-offs, a preview when shapes differ. |
| 7 | `## Decision Outcome` | required | ≤ 15 lines | `**Recommended Option:**` while Proposed, `**Chosen Option:**` once Accepted, then `**Rationale:**`. |
| 7a | `### Consequences` (inside 7) | required | ≤ 25 lines | `**Positive:**`, `**Negative:**`, `**Risks:**`; optional `**Confirmation:**` and `Reversibility:`. |
| 8 | `## Sub-choices` | optional | ≤ 15 rows | Smaller decisions you took; the owner may overturn each by a comment. |
| 9 | `## Architectural deviations` | required when `**Conventions:**` says `deviates` | ≤ 15 lines | Which convention, why, and the simpler alternative you rejected. |
| 10 | `## Interface changes` | required when any option has a preview | C-3461 | One `interface-change` per changed surface. |
| 11 | `## Non-Functional Requirements` | required at tier medium and above | the six-row table | Fill every axis or write "not affected". |
| 12 | `## Contracts` | required at tier high and above | each contract ≤ 12 lines | `**C-<n> <Name>.**` paragraphs, grouped under `###`. |
| 13 | `## Scenarios` | required when Contracts exists | one row per scenario | `ID \| Given \| When \| Then \| Contracts \| Test`. |
| 14 | `## Validation` | required | checklist | Each item names a test, a command or a scenario id. |
| 15 | `## Open questions` | required | ≤ 3 markers | Markers with a recommended answer, or the word "None." |
| 16 | `## Links` | optional | list | Records, research, plans. |
| 17 | `## Changelog` | required | table | `Date \| Author \| Change`; the console shows it as the timeline. |

- Tier comes from a new `**Tier:**` Metadata line. Absent, it counts as medium.
- Any other `##` heading is an **extra** slot: allowed, rendered where it stands, marked "extra" in the ruler, never linted. Old `## Technical Details` and `## Implementation Plan` become extras. The template drops them: link the plan in Links instead.

### Lint

All rules are new kebab slugs under existing C-3470 classes.

| Rule | Class | Fires when |
|---|---|---|
| `slot-missing` | missing_attribute | a required slot heading is absent (conditional slots: when their condition holds) |
| `slot-empty` | missing_attribute | a slot body is blank, holds only template `[placeholders]`, or a required slot says "N/A" |
| `slot-order` | misplaced | slots appear out of template order |
| `slot-long` | misplaced | a slot exceeds its bound |
| `option-effect-missing` | missing_attribute | an option has no `Effect:` item |

**Severity, set in one place (the slot table module).**

- `slot-missing` and `slot-empty` are errors on a record whose Status word is Proposed and whose Date is on or after `SLOT_ERRORS_FROM`, the date T10P9 lands. They are warnings on every other record.
- `slot-order`, `slot-long` and `option-effect-missing` are always warnings.
- No marker in the records and no edit to old ADRs is needed. The three Proposed legacy ADRs (adr_0029 to adr_0031) stay green.

### What the page shows

| Case | Page |
|---|---|
| Required slot missing or empty, error severity (a new Proposed ADR) | The heading renders in template position with a dashed border, a "Not filled" pill (text), the slot's one-line instruction, and a button "Ask the agent to fill". The ruler shows ○. |
| Same, warning severity (legacy record) | No placeholder in the body. The ruler shows ○ "not in this record". This keeps 22 legacy ADRs from filling with pills. |
| Optional slot written "N/A" | The heading and the text "Not applicable". The ruler shows "N/A". |
| Optional slot absent | Nothing. Not in the ruler. |
| Slot present but its derived part does not parse | C-3441: the source, the callout "Not parsed as <part>: <reason>", warning `derived-unparsed`. |
| Slot out of order | Rendered in authored order. The ruler keeps template order. |

**"Ask the agent to fill"** opens the comment composer on the slot. The part key is `slot-<name>` (kind `slot`, label "slot Validation, not filled"). The body is prefilled "Fill the Validation slot: <instruction>". The context envelope and the receiver follow the comment-anywhere note: no new message, no new tool.

### Option body shape

The C-3407 trade-off convention gains three lead words: `Effect:`, `Consequence:` and `Touches:`. The order inside an option: the summary paragraph, then one list (`Effect:` items first, then `Pro:`, `Con:`, `Cost:`, `Risk:`, `Consequence:`, `Touches:`), then 0 to 3 previews. Write the same lead words in every option, so Compare's rows line up.

### Template text (proposal for `hex/hex-init/assets/templates/adr.md`)

This is a proposal; T10P9 writes the file. It uses the container form. Until fixture `nest-2-choice-option.md` passes, C-3483 keeps fenced options, with the same body.

````markdown
# ADR: [The decision, as a question or a short noun phrase]

<!--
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

## 6. Long records

The fixture is adr_0034: 1,398 lines, 16 `##` sections, 52 contracts in 11 groups, 39 scenarios (S-3401 to S-3438 and S-3423b).

- **Contracts slot.** It opens with a derived index table: ID, title, group, coverage word (C-3440), scenario count. It is always open and is a focusable scroll region on narrow screens.
- **Contract groups.** With 12 contracts or fewer, every group is open. Above 12, each `###` group is a `<details>` "1. Grammar and forms (7 contracts)", closed by default. A fragment naming a contract (`#c-3420`) or a palette jump opens its group, and focus lands on the card. An "Open all groups" button sits above the index.
- **Scenarios slot.** One table. Above 12 rows the rest sit in one `<details>` "Show all 39 scenarios". Scenario ids in a contract card link into it, which opens the fold.
- **No prose folding.** A slot over its bound gets `slot-long`, not a fold. Folding prose hides text from find and from review, so the bound pushes the author to shorten instead.
- **The slot ruler** shows "Contracts 52" and "Scenarios 39".
- **Search.**
  - Ctrl+F finds text in closed `<details>` in Chromium, which opens the fold. Firefox and Safari behaviour is unverified (§ 11).
  - The palette's "In this record" group lists every slot, decision, contract id and title, and scenario id, filtered as you type. A pick opens any fold and focuses the target.
- **Keys.**
  - `[` and `]` step through slots only: 17 stops, not 72. Cards are reached by Tab or the palette.
  - `[` and `]` need AltGr on a German layout, and `matchKey` refuses Alt (comment-anywhere note). The layout-independent paths are `g d`, the palette (`/`, `Ctrl K`, never gated), the ruler links and the header's Contents button.
  - No `{`, `}`, `o` or `d` key is added (comment-anywhere decision 2).
- **Estimated page length** for adr_0034: the four options become one explorer (one panel high instead of four cards). The 52 cards fold into 11 lines. About 14,000 px instead of 38,000 px (estimate).

## 7. Changes

### `adr_0034` amendment "ADR view II" (contract by contract)

The new ids below avoid every id in adr_0034. The comment-anywhere amendment also writes C-34nn ids. Whichever amendment lands second renumbers its own on collision.

| Contract | Change |
|---|---|
| C-3404 | `choice` `layout` takes `explore` (default) or `stack`; `compare` is removed (`attr-range`). `against` stays as Compare's default base. |
| C-3407 | Lead words gain `Effect:`, `Consequence:`, `Touches:`; one list per option, lead-word order as § 5. |
| C-3408 | Reserved ids gain `decisions`, `slots`, `slot-<name>`, `sub-<slug>`, `owner-<n>`, `cmp-<choice id>`. |
| C-3420 | An option renders a list row and a panel, not a card. Panel order as § 4. The anchor rule and `aria-describedby` (summary only) are unchanged. |
| C-3421 | Unchanged. |
| C-3422 | Replaced by C-3426: the explorer layout, the 900 px container rule, view and pick, the caption. "Nothing hides behind selection" is overturned by the owner's direction of 2026-12-05. The diff checkbox moves to Compare (C-3427). Other is the last list row; its textarea is its panel. |
| C-3423 | Adds `v` (Compare, gated, inside the explorer). Once answered or expired, a digit shows option n. Tab order: the radio group, Send, Accept, Compare, then the shown panel (Other's textarea, preview regions with Copy). Enter, `a` and the decision keys are unchanged. |
| C-3425 | The selection status reads "<label> picked, not sent. Preview <language>, <n> lines." Answered renders the tabs mode with the focus and announcement of § 4. |
| C-3430 | Adds `aria-orientation=vertical` with Up, Down, Home, End for the answered explorer; non-shown panels use `hidden="until-found"` and `beforematch`. Still never an answer control. |
| C-3432 | Unchanged; Compare's diff calls it. |
| C-3433 | Unchanged in place. Its totals also feed the list-row chip and Compare's "Matrix total" row. |
| C-3440 | Header strip gains "Needs you: n" (link to the overview) and Contents; the outcome card loses its keys and "Awaiting you" (it links to the explorer); option cards become the read-only explorer; the timeline renders in the Changelog slot; the left-rail sentence is deleted; `chosen_option` accepts the forms in § 3; new parts `decisions`, `slots`, the slot placeholder and the contract index. |
| C-3441 | Unchanged; covers the new parts. |
| C-3442 | "Accept all n recommendations" moves to the overview footer. |
| C-3471 | Adds `slot-missing`, `slot-empty`, `slot-order`, `slot-long`, `option-effect-missing`, with C-3444's severity rule. |
| C-3483 | `adr.md` per § 5. `discussion.md` and `plan.md` options gain `Effect:` items. |
| C-3492 | Budget lines revised per § 8. |
| C-3493 | The example-ADR fixture is the one-column page; the 52-contract fixture joins it. |
| adr_0030 C-3017 | The ADR view is one column with no rails (amended through C-3446). |
| **C-3426 (new)** | Options explorer: structure, list row, answer bar, panels, view and pick, caption, container rule, radios while open, tabs once answered, the swap, no-script stack. |
| **C-3427 (new)** | Compare: entry and exit, focus and announcements, facet table and its equality rule, base select, diff and side-by-side rules, option cap, narrow form, not in the URL. |
| **C-3428 (new)** | Option facets: lead-word parse, "not written" cells, `option-effect-missing`. |
| **C-3443 (new)** | Decisions overview: rows, sources, states, folding, footer, no-open line, anchors `sub-` and `owner-`, `g d`, `j` and `k`. |
| **C-3444 (new)** | Slot table: slots, rules, bounds, instructions, severity date, ruler, placeholders, "Ask the agent to fill" envelope. |
| **C-3445 (new)** | Long records: contract index, group folding above 12, scenario fold, fragment opening, slot-only `[` `]`. |
| **C-3446 (new)** | Record page layout: one column, the measure rule, no new sticky layer, Contents in the palette, the 232 px rail as the recorded fallback. |

New scenarios (numbered S-3439 to S-3450, renumbered on collision):

| ID | Given | When | Then | Test |
|---|---|---|---|---|
| S-3439 | An open choice of 3 with I2 recommended | the page loads | no radio checked; the panel shows I2; caption "Showing the recommended option. Not picked." | Playwright `explorer-no-preselect` |
| S-3440 | Same | `3`, then Enter | I3 checked, panel I3, Send reads "Send I3"; Enter sends `choose` with I3 | Playwright `explorer-keys` |
| S-3441 | Same, answered with I2 | the ack arrives | tablist vertical, I2 selected, focus on the I2 tab, status "Sent I2. Answered…" | Playwright `explorer-answer-morph` |
| S-3442 | Same, open | `v`, then Esc | focus on "Comparing … with I2", status names differing rows; Esc returns focus to Compare | Playwright `compare-focus` |
| S-3443 | Options with one JSON and one TOML preview | Compare | side by side, no diff | `compare_mixed_languages` |
| S-3444 | A record with 2 open choices, 1 marker, 9 sub-choices | render | 3 open rows, a closed details "Decided here: 9 (agent defaults: 9)" | `decisions_overview_rows` |
| S-3445 | Same | follow row 1, then `g d` | focus on the explorer fieldset, then on the overview heading | Playwright `overview-jump` |
| S-3446 | A new Proposed ADR without Validation; an Accepted legacy ADR without it | `hex lint` and render | error `slot-missing` and a "Not filled" slot; warning and only ○ in the ruler | `lint_slots_severity` |
| S-3447 | `**Chosen Option:** O3`, `**Recommended Option:** A`, `(a)`, "B, D3, W3" | render | each resolves to its option, else C-3441's note | `chosen_option_forms` |
| S-3448 | The 52-contract fixture | open `#c-3420` | its group opens, focus on the card, below the sticky header | Playwright `contract-fragment` |
| S-3449 | An option without `Effect:` | render and lint | "What changes for you: not written"; `option-effect-missing` warning | `option_effect_missing` |
| S-3450 | Width 320 px and 1920 px | the ADR page | no horizontal page scroll; only `pre` and labelled regions scroll | Playwright `adr-reflow` |

### Prototype build list (for the design run that follows)

Routes and keys:

- `#adr` (`g a`): rebuild as one column. Remove the left rail, the right rail (`.adrr`, `adrSync`, `#adr-dec`), the Columns/Stack switch and the forced 272 px grid.
- `#adr-long`: a 52-contract, 39-scenario fixture shaped like adr_0034, legacy form (warnings, owner list).
- `#gallery` (`g c`): explorer specimens.
- Keys: add `g d`, `v` and the slot-only `[` `]` to `?` and to `notes.md` § Keyboard map.

Specimens on `#adr`:

1. Header strip with "Needs you: 3", relation chips, Contents.
2. Decisions overview: 3 open rows, a decided fold, the footer, the slot ruler with one ○.
3. Explorer q-031 (3 options, TOML previews, one recommended), open.
4. Explorer "Fallback" (2 options).
5. A 6-option choice without previews.
6. Two clarification markers.
7. A "Not filled" Validation slot with "Ask the agent to fill".
8. An extra slot.
9. Contracts index and groups; the Changelog as the timeline.

States, each reachable from the palette's "Simulate" command:

- Explorer: nothing picked, picked, pending, answered with Undo, expired, Other picked.
- Find in page revealing a hidden panel (via a `beforematch` dispatch).
- Compare: same language (diff), mixed languages (side), viewed equals base, 6 options (pairwise), 360 px (two columns).
- Overview: no open decision (one line).
- Legacy ADR: no placeholders, ○ in the ruler.
- Widths: 360, 768, 1280, 1440, 1920.

Elsewhere:

- `#record` (discussion, `g r`): an explorer in the discussion's container.
- `#inbox` (`g i`): a decision rendering the asked version in view-only explorer mode.

## 8. Budget

Estimates, compressed, not measured. The base is C-3492's projection: CSS about 18,798 of 20,480 B (about 1.7 KB left), JS about 23,560 of 35,840 B (about 12 KB left).

| Change | CSS B | JS B |
|---|---|---|
| Remove: rails, 3-column grid and its media query, Columns/Stack switch, forced 272 px compare grid, the diff checkbox styles | −250 | −300 (rail builders, layout switch; prototype only, so 0 against the shipped base) |
| Explorer: list and panel grid, 900 px container rule, stacked form | +120 | |
| List row, two selected cues (left bar and bold), chips reused, caption line | +80 | |
| View and pick, caption text, `hidden` switching, `beforematch` | | +450 |
| Tabs mode: vertical arrows on the shipped tabs part, post-ack focus | +20 | +200 |
| Compare: region swap, facet table (matrix table rules reused), sticky first column, base select, focus, status | +90 | +500 |
| Decisions overview: records-table rules and pills reused, state marks | +60 | |
| `g d`, `j`/`k` in the overview (records-list code reused) | | +150 |
| Slot ruler and "Not filled" slot (dashed border, pill reused) | +70 | |
| Palette "In this record" group, contract group opening on fragment | | +300 |
| Gutter hidden below 480 px; forced-colours outline for the selected row | +60 | |
| **Net** | **about +250 of 1,700** | **about +1,600 of 12,000** |

Rust, outside the asset budgets: the `chosen_option` fix, `decisions()`, the Sub-choices and owner-list readers, the facet extraction, the slot table and five lint rules. About 350 lines (estimate).

**Measure first.** T10P5 and T10P6 measure compressed CSS and JS with the gate's method (`crates/hex-ui/tests/budget.rs`) before and after their slice. Removals land in the same slice as additions.

**Cut order if CSS passes its share:**

1. The slot ruler becomes a plain link list with words, no glyph chips.
2. The facet table drops its sticky first column.
3. The list row drops the 2-line summary (title and chips only).
4. The hidden gutter below 480 px goes.

Never cut: focus and selected cues, "Not filled" text, forced-colours rules.

**Cut order if JS passes its share:**

1. The palette's "In this record" group becomes the plain palette search.
2. `beforematch` handling goes: find skips hidden panels, and Compare still shows all options.
3. `j`/`k` in the overview go; Tab remains.

Never cut: the post-ack focus, the status announcements, Compare's focus handling.

## 9. Accessibility

### Roles and names

| Element | Role and name |
|---|---|
| Overview | `section` named by `h2` "Decisions in this record"; `table` with `caption`, `th scope=row` per question; each state is text |
| Slot ruler | `nav` named "Slots", a list of links; each link name includes its state word |
| Explorer, open | `fieldset` with `legend` = question; native radios named by option title plus "recommended" where it applies |
| Explorer, answered | `role=tablist` `aria-orientation=vertical`, named "Options for <question>"; `button role=tab aria-selected aria-controls`; `role=tabpanel aria-labelledby tabindex=0` |
| Panel, open mode | `section role=region` named by its `h3` |
| Preview | `div.pv[role=region][tabindex=0]` "Preview of <title>" (C-3420) |
| Compare | toggle `button aria-pressed`; region named "Comparing <a> with <b> (recommended)"; facet table in a focusable region named "Option facets" |
| Caption | plain text, part of the panel; changes are announced through `hex-status` |

Heading outline: `h1` title, `h2` per slot, `h3` per option panel (or one level below the enclosing heading), with no skipped levels.

### Focus

- Overview links move focus to their target, which carries `tabindex=-1`: the explorer `fieldset`, a clarify block, a table row, a contract card.
- `scroll-padding-top: var(--hh)` keeps every target below the sticky header. No new sticky layer exists.
- Compare entry focuses the compare heading; exit returns to the toggle. The answer morph focuses the chosen tab (§ 4).
- Undo returns focus to the checked radio.
- A preview never traps focus. Esc in a line cursor returns to the region (P:1705).

### Announcements

All go through the existing `hex-status` (`role=status`, present and empty at load). Each is one short sentence, debounced so arrow runs speak once.

- Pick: "<label> picked, not sent. Preview <language>, <n> lines."
- Find reveals a panel: "Showing <label>, found by search. Your pick: <pick or none>."
- Compare on: "Comparing <a> with <b>. <k> of <n> rows differ." Compare off: "Compare closed."
- "Only differences": "Showing <k> of <n> rows."
- Answer: "Sent <label>. Answered. Options are now view only. Undo with u."
- Contract group opened by a jump: "<group> opened."

### Keys

All single keys are gated by the existing shortcuts switch (SC 2.1.4). Every key has a control: Send, Accept, Compare, the links, Contents and the palette.

| Key | Where | Action |
|---|---|---|
| `1` to `9` | explorer, open | pick option n (never sends) |
| `1` to `9` | explorer, answered | show option n |
| arrows | explorer | native radio (open); Up and Down tabs (answered) |
| Enter, `a` | explorer, open | send the pick; send the recommended option (C-3423) |
| `v` | explorer | Compare on or off |
| Esc | compare | leave Compare |
| `g d` | record page | focus the decisions overview |
| `j` `k` | overview table | next or previous row |
| `[` `]` | record page | previous or next slot |
| `/`, `Ctrl K` | anywhere | palette; "In this record" first on a record page |

Checked against the prototype's key map (P:1339-1361, P:1707-1724, P:2291-2294, `notes.md` § Keyboard map). `v` is free (only `g v` exists). `d` is free in the `g` map. `c` stays comment.

### Other

- **Colour.** Never the only cue. States are words. Selected rows carry a bar and bold text. The pills and the selected bar get `forced-colors` outlines.
- **Reduced motion.** No animation is added. A panel switch is instant.
- **Targets.** List rows are at least 44 px tall. Buttons are at least 24 px.
- **Reflow.** At 320 px one column. Only `pre`, previews and the facet table region scroll sideways, each a labelled focusable region.

### Checks that prove it

Playwright, against a served production build in the pinned image (`task web:verify`):

- S-3439 to S-3450 above.
- A Tab walk of the ADR page asserting every stop has a name and the walk wraps.
- Focus-not-obscured: after each jump, the target's top is at or below `--hh`.
- Forced colours (`forcedColors: 'active'`): the selected row and pills keep a visible boundary.
- Reflow at 320 px and zoom 400%: no page-level horizontal scroll.
- `[` and `]` dispatched with `altKey` (a German AltGr event) do nothing, and the palette path reaches the same slot.

axe (`@axe-core/playwright`, the five pinned tags), asserting violations and `incomplete`, in both schemes and forced colours, on:

- the ADR page with every explorer state;
- Compare on;
- the 52-contract fixture with groups closed and open;
- the legacy record;
- the gallery specimens.

What no automated step decides (manual, listed as not run until done):

- Find-in-page in Firefox and Safari for closed `<details>` and `hidden="until-found"`.
- NVDA, JAWS and VoiceOver reading the fieldset legend on a jump, and the radio-to-tabs swap.
- Whether a screen-reader user in browse mode finds the overview links.

## 10. Decisions for the owner

Each is a default this note takes. It stands until the owner overturns it.

1. Both rails removed; one wide column. Fallback recorded: a 232 px left rail with the slot list.
2. Open choices are radios (view equals pick, nothing sent); answered choices are vertical tabs. C-3430 needs no exception.
3. Nothing preselected; the panel shows the recommended option with a "Not picked" caption.
4. Compare gets the key `v`. This overturns adr_0034 owner decision 1 ("no keys beyond digit, Enter and `a` in a choice").
5. Compare is off by default and is not in the URL; Back does not leave it.
6. The overview navigates and never answers; its only action is "Accept all n recommendations" for markers.
7. Open rows always show; decided rows sit in one closed `<details>`.
8. Legacy "Decisions for the owner" lists become agent-default rows; new ADRs use a `## Sub-choices` table instead.
9. Slot errors only for Proposed records dated on or after T10P9's landing; legacy records show missing slots only in the ruler.
10. Slots render in authored order; `slot-order` warns.
11. No prose folding; contract groups fold above 12 contracts; scenarios fold above 12 rows.
12. The timeline merges into the Changelog slot.
13. `[` and `]` step slots only; no `{`, `}`, `o` or `d` keys; the palette is the layout-independent path.
14. Every option carries at least one `Effect:` item (warning when missing).
15. The outcome card keeps no answer keys and links to the explorer.
16. `layout=compare` is removed from `choice`; `layout=stack` stays.
17. Discussions and plans with 2 or more decision rows get the same overview.
18. The template drops `## Technical Details` and `## Implementation Plan`; old ones render as extras.

## 11. Open questions

Each has a default that applies unless evidence changes it.

1. Does Ctrl+F reveal content in a closed `<details>` and under `hidden="until-found"` in Firefox and Safari? Default: ship; if either fails, contract groups default open and the JS cut item 2 applies.
2. Do NVDA, JAWS and VoiceOver read the legend when focus moves to a `fieldset` with `tabindex=-1`? Default: yes; if not, the jump focuses the checked radio, else the first.
3. Is 240 px enough for the list when option titles are long? Default: titles wrap to 2 lines; `summary-long` already bounds summaries. No new rule.
4. Should `g d` live in the global `g` map, whose other keys switch routes? Default: yes, active on record pages only, and listed under `?`.
5. Is the 900 px container threshold for list-beside-panel right? Default: 900; the prototype run checks 768 and 1024.
6. Do the byte estimates hold? Default: § 8's numbers, with the cut orders, measured in T10P5 and T10P6.
7. The comment-anywhere amendment also mints C-34nn and S-34nn ids. Default: whichever amendment lands second renumbers its own.
8. Should Compare stay available on an answered choice? Default: yes, with the chosen option as the base.
9. Should "Ask the agent to fill" go to this session only? Default: yes, the comment-anywhere receiver rule.
10. Should a `decision` from the queue with more than 6 options (C-3490 refuses those) ever reach the explorer? Default: no; the explorer handles up to 9 for authored choices only.
