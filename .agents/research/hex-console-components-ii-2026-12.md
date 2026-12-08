# Research: hex console component set II, decision previews, ADR pages and a records overview

## Metadata

**Date:** 2026-12-05
**Domain:** web | ux
**Triggered by:** the owner's review of the prototype `.agents/design/hex-web-console/index.html` on 2026-12-05: "far more components, especially for showing ADRs, example code", option previews in JSON, TOML and pseudo syntax, an example ADR page, and an overview of the plans and ADRs a pipeline involves
**Expires:** 2027-03-05, or when `adr_0034` is accepted, or when the P-10 re-run on comrak 1.3.0 changes the directive form
**Status:** current
**Supersedes:** none (extends `hex-console-review-view-2026-12.md`, whose `example` and `evidence` directives this note's `console` and `http` fences overlap; `adr_0034` reconciles the two)
**Feeds:** adr_0030, adr_0034 (future), plan_hex_web_console (track T10)

This note is the synthesis of a design workflow: three proposals (primitives, ADR-first, power-user), three judges (owner, build, accessibility) and five research inputs (repo map, tool survey, highlighter measurements, UX patterns, skill and record anatomy). All three judges picked the primitives proposal. This note takes it as the base, adds the grafts the judges named, and drops what they said must not ship. Nothing here is implemented. Every byte figure is an estimate unless it says "measured". No screen-reader pass has run, so every screen-reader statement is a reading of the specs, not a measurement.

## Direct Answer

Ship 19 components in three kinds. All of them render on the server, in Rust, and read without script.

1. **Fence promotions and conventions (no new directive).** A code fence becomes a first-class code block with a title, highlighted lines and line notes. Four fence languages get their own layout: `pseudo`, `console`, `http` and `tree`. A list whose items start with `Pro:`, `Con:`, `Cost:` or `Risk:` renders as a trade-off list.
2. **New or changed directives (need `adr_0034`).** `option` becomes a container with a body that holds a summary, trade-offs and a preview. `choice` gains a compare layout, a diff base and an Other field. New: `tabs`, `formats`, `compare`, `matrix`, `relations`, `records`. `decision` gains a source anchor in its queue item.
3. **Derived ADR parts (zero authoring).** A header strip, an outcome card, a consequences ledger, contract and scenario cards, clarification questions and a timeline. They come from the headings, bold lead-ins and tables the ADR template already requires.

One-key answering stays: a digit selects, Enter sends, `a` sends the recommended option. Client JS grows by about 2.6 KiB and CSS by 5 to 8 KiB (estimates). Both stay inside the 35 KiB and 20 KiB gates, but the CSS margin is thin and must be measured after the first slice.

## One attribute grammar

Every new surface uses the C-3001 attribute grammar, and nothing else.

- A directive carries `[label]{#id key=value}`.
- A fence info string carries the same tail after the language: ```` ```toml {#rung-cfg title="hex.md › console" hl="2-3"} ````.
- A fenced leaf (the P-10 fallback form) carries it after the name: ```` ```hex-records {kinds="plan,adr" status=open} ````, with an empty body. This closes the open fenced-leaf syntax gap.
- A bare value stays inside `[A-Za-z0-9._:/#-]`. Anything else is quoted: `hl="2,4-6"`, never `hl=2,4-6`.
- Flags are `key=true` or `key=false`, never bare words. So `copy=false`, not `nocopy`.
- One parser and one lint rule cover directives and fences alike.

New components read their form (container, leaf or fenced) from the manifest `form` column only. P-10 may flip to `leaf_pass` on comrak 1.3.0, and nothing in this note hard-codes a form.

Unverified: how comrak splits an info string whose quoted value holds a space. The wrapper adapter reads `SyntaxHighlightMeta.meta` and parses the tail itself, so comrak's split matters only if it truncates the string. A test fixture must prove it before `adr_0034` fixes the grammar.

## Component catalogue

Each entry gives the authored source, attributes, behaviour and states, keys, the accessibility pattern, where it renders and a byte estimate (zstd-3, as the budget gate measures). "Server" means Rust renders complete HTML and the component adds no client JS.

### 1. code (first-class code block)

````markdown
```toml {#rung-cfg title="hex.md › console" hl=2 start=1}
[console]
idle_rung = "wait_call"
wait_timeout_ms = 86460000
```
````

- **Attributes (fence tail):** `#id` (anchor `x-<id>`, default `x-code-<n>`); `title` (path or caption); `hl` (quoted line ranges, at most 8); `start` (first line number); `fold` (lines shown before the rest folds, default 30); `copy` (default `true`).
- **Languages:** any syntect grammar with two-face (json, toml, yaml, sh, rust, ts, py, diff, markdown and about 200 more), plus `pseudo`, `console`, `http` and `tree` below. An unknown language renders as plain text with a visible chip "Plain text: no grammar for <lang>" and a lint warning. Content is never dropped.
- **Behaviour:** `figure.code` holds a `figcaption` (title, language chip as text, line count, Copy button, "Comment on this code" button, both `data-proj=skip`) and a scroller `div[role=region][tabindex=0]` holding `pre > code`. Each line is `span.l` with id `x-<id>-l<n>`. Numbers come from a CSS counter and are never copied. Tokens are syntect class spans with prefix `t-`, coloured by `--tok-*` tokens through `light-dark()`. A per-line splitter closes and reopens spans at each newline. Lines in `hl` get class `hl`: a brass left border plus a wash. `.l:target` gets a static outline, never a flash. Past `fold`, the tail sits in `<details><summary>Show 18 more lines</summary>`.
- **States:** default, highlighted line, targeted line, folded, commented line (gutter marker button "2 comments on line 7"), copied (status "Copied hex.md › console, 3 lines"), error (a bad `hl` range renders `hex-error` inline and keeps the code).
- **Line comments:** select text and press `c` (the existing key), or press the block button. The composer gets a "Line or range" input prefilled with `7` or `7-9`. The anchor stores block id, line range and quote, so a repeated quote cannot mis-anchor. Only commented lines get a gutter marker. A list "Comments on this code (3)" below the block links each thread.
- **Keyboard:** Tab reaches the scroller; arrows, PageUp/PageDown and Home/End scroll natively and are never bound. `#x-<id>-l7` deep-links a line.
- **Accessibility:** named region ("Code: hex.md › console, TOML, 3 lines"), as axe `scrollable-region-focusable` requires. Syntax colour is redundant: forced colours collapse it to `CanvasText`, so `hl` carries a border and sr-only "Highlighted:". Every `t-*` token must reach 4.5:1 on `--sunk` in both themes (added to the contrast pair list; unverified today).
- **Rendering and bytes:** server, syntect fancy-regex with two-face behind one wrapper `SyntaxHighlighterAdapter`. Binary +3.36 MB stripped (measured). The line-range input in the composer is about 0.5 KiB JS. CSS about 1.2 KiB. Syntect HTML is about 5x the plain text (measured on one snippet), which is why previews have line caps.

### 2. pseudo (sketch syntax)

````markdown
```pseudo {title="wake loop"}
loop:
  r = call hex_console_wait()      # one waiter per session
  if r.placeholder: continue       # never re-call on a placeholder
  handle(r.items)
```
````

- **Behaviour:** a hand-written tokenizer of about 60 lines of Rust in the wrapper adapter. A fixed keyword list (`on`, `if`, `else`, `for`, `each`, `when`, `wait`, `until`, `loop`, `call`, `return`, `exit`) becomes `t-keyword`. Strings, numbers, `#` and `//` comments, `<placeholder>` (`t-variable`) and arrows (`->`, `=>`) get their classes. The caption always shows the text chip "pseudo-code, not valid syntax". Copy stays, so the owner can paste a line into a comment.
- **Accessibility:** the chip is text, and the language name is in the region name.
- **Rendering and bytes:** server, 0 JS, 0 CSS (reuses `t-*`). No dependency: the sublime-syntax route needs syntect's `yaml-load` feature, which pulls `yaml-rust`.

### 3. line notes (convention)

````markdown
```toml {#rung-cfg title="hex.md › console"}
[console]
idle_rung = "wait_call"
wait_timeout_ms = 86460000
```
1. L2: `wait_call` is rung I2; P-2 woke 10 of 10 runs.
2. L3: 24 h plus 60 s, per adr_0029's amendment to C-2913.
````

- **Behaviour:** an ordered list directly after a fence, whose items start with `L<n>:` or `L<a>-<b>:`, binds to that fence. Each bound line gets a numbered gutter link to the note. The list renders below the code, and each item links back to its line. No popovers. On a forge or in a terminal it reads as a normal list.
- **States:** bound, or error when a line falls outside the fence (`hex-error` inline, list kept).
- **Keyboard and accessibility:** ordinary links. Marker text is "Note 1 on line 2".
- **Rendering and bytes:** server, CSS about 0.2 KiB.

### 4. console and http (CLI and API examples)

````markdown
```console {title="probe P-2" exit=0}
$ jq '.verdict, .wakes, .p95_ms' crates/hex/tests/probes/results/p-2.json
"pass"
"10/10"
84
```

```http {title="hex_console_wait, item arrives" status=200}
POST /mcp tools/call hex_console_wait
{"session_id": "s-7f3a"}

{"items": [{"kind": "comment", "anchor_id": "option-2"}], "timed_out": false}
```
````

- **Attributes:** `title`, `#id`, `exit` (console) or `status` (http), plus the code attributes.
- **Behaviour:** `console` lines starting with `$ ` are commands. The prompt glyph comes from CSS, is `aria-hidden` and never copied. Copy copies commands only. Output lines render in `--ink-2`, not highlighted, and fold past 20 lines. The exit chip reads "exit 0" with an ok glyph, or "exit 65" with a fail glyph. `http`: the first blank line splits request from response; each half has its own Copy; JSON bodies use the json grammar. A response with `"timed_out": true` or `isError` gets a caution border plus the word "Error".
- **Accessibility:** sr-only "Command:" and "Output:" labels. The chips are text.
- **Rendering and bytes:** server, 0 JS (Copy reads a `data-copy` target that holds the commands only). CSS about 0.3 KiB.
- **Not built:** a separate `exchange` directive. `http` covers request and response.

### 5. tree (file tree)

````markdown
```tree {title="Files T10 touches" open=2}
crates/hex-ui/
  components.toml        ~  new rows: tabs, formats, compare, matrix, records, relations
  web/elements/
    hex-choice.ts        ~  Other field, selection status line
  css/
    hex-code.css         +  token colours
crates/hex/src/render/
  highlight.rs           +  wrapper adapter for syntect
```
````

- **Attributes:** `title`, `#id`, `open` (levels expanded at start, default 2).
- **Behaviour:** two-space indentation sets depth; a trailing `/` is a directory; a marker column `+`, `~`, `-` means added, changed, removed; text after two or more spaces is a note. Directories render as nested `details > summary` with counts ("hex-ui/ 1 added, 2 changed"); files are list items. Paths that exist in the repo link through the C-3065 rewrite. Malformed indentation renders `hex-error` and keeps the source.
- **Keyboard and accessibility:** native details, Tab and Enter/Space. Not `role=tree`, which would need roving JS. The state is a glyph plus the word.
- **Rendering and bytes:** server, about 80 lines of Rust, CSS about 0.4 KiB.

### 6. trade-off list (convention)

```markdown
- Pro: P-2 woke 10 of 10 runs, p95 84 ms against 5 s.
- Con: a wait past about 120 s moves to the background with a placeholder.
- Cost: one MCP tool, `hex_console_wait`.
- Risk: a client newer than 2.1.337 may change the 120 s move.
```

- **Lead words:** `Pro:`, `Con:`, `Cost:`, `Risk:`, `Neutral:`. An unknown lead word stays plain text. In the derived ADR view only, MADR's `Good, because` / `Bad, because` / `Neutral, because` are read as aliases so older records parse. Skill text teaches the short words.
- **Behaviour:** the lead word becomes a glyph plus a word chip: Pro (ok, plus), Con (fail, minus), Risk (brass, warning), Cost (`--ink-2`, coin), Neutral (`--mute`). Items keep the authored order.
- **Accessibility:** the word stays in the text, so meaning never rests on colour or glyph.
- **Rendering and bytes:** server, CSS about 0.2 KiB.

### 7. option (container with a body)

````markdown
:::option[I2 wait call]{value=i2 recommended=true effort=S door=two-way}
The model holds one `hex_console_wait` call open; a new inbox item ends it.

- Pro: P-2 woke 10 of 10 runs and re-armed 10 of 10, p95 84 ms.
- Con: a wait past about 120 s moves to the background with a placeholder.

```toml {title="hex.md › console" hl=2}
[console]
idle_rung = "wait_call"
```
:::
````

- **Attributes:** `value` (required); `[label]` (the title); `recommended` (bool, at most one per choice); `effort` (`S`, `M`, `L`); `door` (`one-way`, `two-way`); `#id` (default anchor `x-<choice>-<n>`).
- **Body roles, in source order:** the first paragraph is the summary (one sentence; lint warns over 25 words); a trade-off list; then previews (a fence, `compare`, `formats` or `tabs`). A second preview goes under "More previews (1)".
- **Form:** container. The body-less fenced form stays valid through a manifest `forms` list, so a plain yes/no choice stays short. This is a C-3003 and C-3005 change and waits for `adr_0034`.
- **Behaviour:** `hex-option` holds a `label` that wraps the kbd digit (`aria-hidden`), the native input, the title, the summary, a "Recommended" chip (cyan) and the effort and door chips. The trade-off list and the preview sit outside the label, in `div.pv[role=region][tabindex=0]`. This keeps hex-choice's label-cloning answer text and the digit keys unchanged. The input's `aria-describedby` points at the summary only, never at code.
- **States:** idle; checked (brass border plus the word "Selected"); recommended (cyan chip with the agent's reason in the summary); answered and chosen (brass glyph plus "Chosen"); answered and not chosen (`--ink-2`, still readable, contrast checked); expired (disabled with a text reason); error (`hex-error` in place, content kept).
- **Accessibility:** native radio or checkbox in a fieldset, named by its visible title. No preselection. The recommended card keeps its Con items visible, against anchoring. Forced colours show selection as an outline in `Highlight`, never box-shadow.
- **Rendering and bytes:** server, 0 JS. CSS about 1.0 KiB for the card grid and chips. HTML per option about 1.5 to 3 KB with syntect spans.

### 8. choice (extended: compare layout, diff base, Other)

````markdown
::::choice[Which idle wake rung does the console use in v1?]{#idle-rung layout=auto against=i2 submit="Send rung"}
:::option[I1 Stop hook rewake]{value=i1 effort=M door=two-way}
…
:::
:::option[I2 wait call]{value=i2 recommended=true effort=S door=two-way}
…
:::
::::
````

- **Attributes:** existing `#id`, `multiple`, `submit`. New: the legend comes from the container `[label]` (closes the C-3003 legend gap); `layout` (`auto` default, `compare`, `stack`); `against` (the diff base, default the recommended option); `other` (bool, default `true`: adds "Other, explain" with a labelled textarea).
- **Behaviour:** see § Decision view below. Lint: 2 to 5 options when previews are present (9 otherwise), at most one `recommended`.
- **Keyboard:** 1..n select, Enter sends, `a` sends the recommended option. Everything else is a native control.
- **Rendering and bytes:** server. JS about +0.6 KiB in `hex-choice.ts` (Other field, selection status line, diff status line). CSS about +0.8 KiB (container query, subgrid, diff rows).

### 9. tabs (panel switcher for non-answer content)

````markdown
::::tabs[Hook entry by client]{#hook-entry}
```json {title="Claude Code"}
{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "hex hook stop"}]}]}}
```
```toml {title="Codex"}
[[hooks.stop]]
command = "hex hook stop"
```
::::
````

- **Attributes:** `#id` (required), `[label]` (the tablist name).
- **Behaviour:** each direct child fence, or each `###` section, becomes a panel, labelled by its title or language. It renders the shipped tabs part. Without script all panels show stacked. Tabs are never an answer control. On morph insert, the existing `registerTabs` runs, which fixes the "tablist inserted by morph is unenhanced" gap.
- **Keyboard:** Left/Right wrap, Home/End, automatic activation (existing `tabs.ts`). Digits pass through, so tabs inside an option never take 1 to 9.
- **Accessibility:** APG tabs; each panel has `tabindex=0`.
- **Rendering and bytes:** reuses `tabs.ts`; JS about +0.1 KiB; CSS 0.

### 10. formats (one structure in several formats)

````markdown
:::formats[Console config]{#console-cfg show="toml,json,yaml"}
```toml
[console]
idle_rung = "wait_call"
wait_timeout_ms = 86460000
read_only = false
```
:::
````

- **Attributes:** `#id` (required); `show` (quoted list, order = tab order, at most 4); `default` (first panel, default the source).
- **Behaviour:** the body is exactly one fence in json, toml or yaml. The server parses it into `serde_json::Value` (preserve_order) and serialises the others (`toml`, `serde_json`, `yaml_serde` 0.10). It renders as tabs of code panels. The source panel is first and marked "source"; derived panels carry "derived from TOML". Lossy conversions show a visible note in that panel: "TOML has no null: 1 key dropped", "Comments exist only in the source", "TOML puts tables after scalars". A parse failure renders `hex-error` and shows the source as plain code. Inside an option it is that option's preview.
- **Not built:** a page-wide format sync. It changes previews silently and fights the morph.
- **Accessibility:** as tabs; the lossy note is text in the panel.
- **Rendering and bytes:** server, 0 JS, CSS about 0.1 KiB. Adds `yaml_serde` (serde_json and toml are already in the tree).

### 11. compare (side by side, or diff)

````markdown
:::compare[Stop hook entry of C-3040, before and after the probe amendment]{#stop-hook view=diff}
```json {title="before"}
{"Stop": [{"type": "command", "command": "hex hook stop", "asyncRewake": true}]}
```
```json {title="after"}
{"Stop": [{"type": "command", "command": "hex hook stop"}]}
```
:::
````

- **Attributes:** `#id` (required); `view` (`side` default, or `diff`, which needs every child to be a fence of one language, else lint error); `base` (the child that diffs run against, default 1).
- **Behaviour:** `side` is a CSS grid that shows columns when the container fits n times about 34ch, else children stack in source order. `diff` uses `similar` (feature `inline`): one unified DOM order with `del`/`ins` lines, `mark` on changed words, a +/- gutter, a caption "1 line changed versus before", and unchanged runs over 6 lines folded to "12 unchanged lines". A split diff is layout only.
- **Accessibility:** one reading order; sr-only "Added:" and "Removed:"; a border per changed line that survives forced colours; `mark` also carries an underline.
- **Rendering and bytes:** server, 0 JS, CSS about 0.5 KiB. Adds `similar` (Apache-2.0, deny-clean, measured).

### 12. matrix (weighted decision matrix)

```markdown
:::matrix[Idle rung, weighted]{#idle-matrix for=idle-rung}
| Criterion | Weight | i1 | i2 | i3 |
|---|---|---|---|---|
| Wakes an idle session today (probe) | 0.35 | 1 | 5 | 4 |
| No hidden client flag | 0.25 | 5 | 5 | 1 |
| Wake latency | 0.15 | 5 | 4 | 5 |
| Cross-platform confidence | 0.25 | 4 | 3 | 2 |
:::
```

- **Attributes:** `#id` (required); `for` (a choice id; column headers must equal its option values, else `hex-error`); `scale` (default 5).
- **Derived form:** any table whose second header is `Weight` renders the same way with no directive, which covers adr_0030 and adr_0032 as written. Auto-detection only warns, because it can misfire on an unrelated table.
- **Behaviour:** the server checks that weights sum to 1.00 (±0.01) and computes the Total row (here i2 4.35, i1 3.35, i3 2.90). It marks the winner with the word "Highest" and writes a margin sentence: "I2 leads by 1.00; no single weight shift of 0.10 flips it." An authored Total row is checked, never trusted. Score cells show the number plus a bar drawn by classes `s1` to `s5`, never inline style. Headers link to the option cards. A native checkbox "Show only differences" hides rows where all options score equally (CSS `:has`) and writes "Showing 3 of 4 criteria" to the status region. Once answered, the chosen column gets a brass border plus "Chosen". If the computed winner differs from the Decision Outcome, the table says so in text.
- **Accessibility:** native table with caption, `th scope=col` and `scope=row`, numbers as text, no controls or code in cells. It scrolls in its own focusable region with a sticky first column, so the page reflows at 320 px.
- **Rendering and bytes:** server arithmetic, 0 JS, CSS about 0.6 KiB.

### 13. decision (extended: options sourced from a record choice)

````markdown
```hex-decision {ref=q-031}
```
````

The queue item the agent writes through the MCP tool gains two fields:

```json
{"id": "q-031", "question": "Which idle wake rung?", "source": ".agents/adrs/adr_0030_hex_console.md#x-idle-rung", "source_rev": "5d50e6a", "options": ["i1", "i2", "i3"]}
```

- **Behaviour:** when `source` resolves at `source_rev`, the inbox and the embedded block render that record's option cards (previews, trade-offs, chips) read-only, plus the decision's own answer controls and tier rules. If the record changed since `source_rev`, the cards still show with the chip "Preview changed 14:02. Show new version", never a silent swap. If `source` is missing, label-only options show with "Preview unavailable". Previews are never copied into the queue record.
- **Seam:** two fields in the `adr_0032` queue record. Until they land, inbox decisions stay label-only.
- **Keyboard:** unchanged `decKey()`: 1 to 9, Enter, `a`, `x`.
- **Rendering and bytes:** server composition, 0 JS.

### 14. clarify (derived from NEEDS CLARIFICATION)

````markdown
[NEEDS CLARIFICATION: on a platform with no passing rung run, is `idle_rung` `none` or `wait_call`?] Recommended: `none` — the owner sees why nothing wakes.

```toml {title="hex.md › console"}
[console]
idle_rung = "none"
```
````

- **Behaviour:** each marker renders as a small `hex-choice`: "Accept recommendation: `none`" (1) and "Other" (2, opens a textarea). An optional fence directly under the marker is the preview. When a record has 2 or more open markers, a native button "Accept all 3 recommendations" sits above the first. It opens a confirmation that names the count and lists each question; it has no hotkey. An answer posts `choose` anchored at the marker's source block; the agent rewrites the marker. States: open, answered ("Answered: recommended"), stale (the marker text changed after the answer, so it re-opens with "updated").
- **Keyboard:** as choice, scoped to the marker.
- **Rendering and bytes:** server; reuses hex-choice. JS about +0.3 KiB for the accept-all confirmation.

### 15. ADR header strip and outcome card (derived)

Source: what every ADR already has.

```markdown
## Metadata

**Status:** Accepted (I2 on Linux; other platforms fall back to `none` until a run there confirms it)
**Date:** 2026-12-05
**Deciders:** owner, /hex-architect
**Supersedes:** none

## Decision Outcome

**Chosen Option:** I2 wait call
**Rationale:** the only rung that woke a session on this client without a hidden flag or an upstream change.
```

- **Header strip (`hex-record-header`):** type glyph "ADR", title, status pill from the first word of `**Status:**` (glyph plus word), and the rest of a long Status in a "Status note" details element. A "Provisional" chip when the note says "until" or "provisional". Date, deciders, a door chip from the tier line, relation chips (see 18), and "Waiting on you: 2 decisions, 2 clarifications" (counts of the open choices and markers on the page) when any is open. A Superseded record gets a banner linking its successor.
- **Outcome card:** under the header and at its own section. It shows the chosen option title linked to `#option-<n>`, the rationale and the option's preview. While Proposed it reads "Awaiting you" and links to the choice, with "Enter sends · a accepts I2". Table-form outcomes ("Chosen: B, D3, W3" in adr_0032) resolve each key to its table row.
- **Option cards from tables:** Considered Options written as `### Option N` headings or as a table (row order gives `option-<n>`; the bold row is chosen) both become read-only option cards. ADRs 0025 to 0033 use the table form, so this matters.
- **Never silent:** a part the parser cannot read renders the source plus a visible "not parsed as <part>" hint and a lint warning (C-3005).
- **Accessibility:** a `header` with an `h1` and a `dl`; pills are glyph plus word; the status note is native details.
- **Rendering and bytes:** server, 0 JS, CSS about 0.4 KiB.

### 16. consequences ledger (derived)

- **Source:** `### Consequences` with `**Positive**`, `**Negative**`, `**Risks**` lists, or trade-off lead words. Optional `**Confirmation:**` and `Reversibility:` lines.
- **Behaviour:** three columns (rows when narrow): Gains (ok glyph), Costs (minus glyph), Risks (warning glyph, with a mitigation if written after "Mitigation:"). Confirmation renders as a check row, Reversibility as a door chip. Each item is commentable like prose.
- **Accessibility:** an `h3` per column; tone is glyph plus heading word.
- **Rendering and bytes:** server, 0 JS, CSS about 0.2 KiB (reuses callout styles).

### 17. contract and scenario cards (derived)

- **Source:** paragraphs opening with `**C-NNNN Name.**`, list items `- **C-001** …`, and tables with `ID | Given | When | Then | Test` columns.
- **Behaviour:** each contract becomes an anchored card `#c-<n>` with an id chip, name, body and a footer "Covered by: Q5 (merged) · test `wait_call_rearms`", built from plan Scope cells and Scenario rows. A contract no pipeline covers gets the chip "Uncovered". An amended contract gets "Amended 2026-12-05", linking the amendment. Scenario rows stay a native table with an anchor per row and a Test pill: "not run" by default, never green by absence. A left-rail index "Contracts (14)" lists ids with their coverage word.
- **Accessibility:** card heading with the id first; coverage in words.
- **Rendering and bytes:** server, 0 JS, CSS about 0.3 KiB.

### 18. relations (lineage of a record or a pipeline)

````markdown
```hex-relations {of=pipe-q5 view=trace}
```
````

- **Attributes:** `of` (record-ref, `pipe-<id>` or step-ref; default this record); `depth` (1 or 2, default 1); `kinds` (quoted filter list); `view` (`list` default, or `trace`).
- **Edges (all from existing text):** discussion `State: handed-off → …` and `Ratified:`; goal `Source:`; plan `**Related PRD:**`, `**Related ADR:**`, `**Program:**`; the program's "Decision records consumed" table; research `**Feeds:**` and the ADR "Research artifacts" line; ADR Supersedes, Superseded By and Related; C-id citations (`adr_0030 C-3055`; a four-digit id's prefix names its ADR); worktree branch names; `Hex-Step:` trailers.
- **`list` view:** grouped rows per relation (Decided from, Informed by, Supersedes, Amends, Implemented by, Cites), each a link with a state pill and the edge verb.
- **`trace` view:** an ordered list that walks from the work back to its reasons: pipeline, plan, contracts covered, owning ADRs, source discussion and research, goal. Each hop reads "ADR adr_0030, Accepted, owns C-3055". An "Also touches" row lists other pipelines that cite the same contract ids, which shows collisions.
- **Edge honesty:** an edge found only by a path pattern or a file-name convention is marked with the word "inferred". A missing edge reads "no link recorded". Nothing is guessed.
- **Not built in v1:** a graph view with SVG connectors. The list carries every edge in text.
- **Rendering and bytes:** server, 0 JS, CSS about 0.4 KiB.

### 19. records (index of plans, ADRs, discussions, research, goals, specs)

````markdown
```hex-records {kinds="plan,adr" status=open group=program}
```
````

- **Attributes:** `kinds` (quoted list), `status` (`open`, `all`, `needs-you`), `group` (`program`, `kind`, `none`), `limit` (default 50).
- **Behaviour:** the same server partial as the `/records` view (§ Records overview), filtered. Typical use: a program plan embeds its own overview.
- **Keyboard:** `j`/`k` or arrows move rows, Enter opens, `l` opens the lineage panel, `/` filters. Scoped to the list and behind the shortcuts preference. These reuse the inbox list handler.
- **Accessibility:** a native table with a caption; pipeline cells are links named "Q5, merged"; filters are native controls that also work as a GET query without JS; the count goes to `hex-status`.
- **Rendering and bytes:** server; JS about 1.0 KiB (row keys, lineage focus); CSS about 1.0 KiB. HTML grows with the record count, capped by `limit`.

### Deferred or dropped

| Item | From | Why not now |
|---|---|---|
| `excerpt` (live repo file excerpt) | primitives | A render-time file read is a trust boundary (git-tracked, no `..`, no symlink escape). Defer until path confinement has its own test. |
| `exchange` directive | ADR-first | `http` covers request and response. |
| Records graph view, SVG connectors | ADR-first, power-user | Noise for direction-level oversight. The list holds every edge. Table fallback rule stays for later. |
| `formats sync` | power-user | Silent page-wide change, client state outside the record. |
| Pin and peek, Shift+digit, `v`, `p`, `y`, Shift+A | power-user | Too many keys; Shift+digit is `!` on German layouts; Shift+A is a one-key bulk answer. |
| Stack layout that hides non-selected previews | primitives | Hides facts and anchors the owner on the agent's pick. |
| MADR "Good, because" as the list grammar | ADR-first | Long and ambiguous to parse. Read only as a legacy alias. |

## Decision view: interaction model

The owner compares options at a glance and answers with one key.

**Layout.** Driven by a container query on the choice, never the viewport, because the block renders in the record column, the inbox panel and the right rail.

- When the container fits n columns of about 34ch, cards sit side by side on a subgrid. Title, summary, chips, trade-offs and preview align row by row.
- Otherwise cards stack in authored order. Every preview stays visible, clamped to 8 lines, with a "Show N more lines" details. Nothing is hidden behind selection.
- `layout=compare` forces columns with horizontal scroll inside the choice's own region; `layout=stack` forces the stack.

**Preview caps.** 3 to 14 lines per preview in a decision (lint warns over 14). 40 lines is the hard cap (lint error). 5 options at most when previews are present.

**Keys.** Scoped to the choice, only while focus is inside it and outside text inputs, behind the global shortcuts preference (WCAG 2.1.4):

| Key | Act | Native equivalent |
|---|---|---|
| 1..n | select option n | radio |
| Enter | send the selected option | Send button |
| `a` | send the recommended option (one key) | "Accept I2 (recommended)" button |
| arrows | move within the radio group, or scroll a focused preview | native |

Keys never change meaning with layout. A digit never sends. The cost is two keys for a non-recommended answer; one key for the recommended one.

**Tab order.** Radio group (one stop), then each preview region, its Copy, the diff checkbox, Other, Send.

**Diff from the base.** A native checkbox "Show changes from I2" in the legend row. The server emits it only when every preview is one fence of one language, because JSON against TOML has no meaningful diff. When on, each non-base preview swaps to its pre-rendered word diff (CSS `:has`); the base stays full. The status region reads "Showing changes from I2: 3 lines differ." Default off: the owner asked to see how the config looks, so the full file is the default.

**Status line.** Selecting writes "I2 wait call selected. Preview TOML, 2 lines." Code is never announced.

**Errors.** Send is never disabled for "nothing picked". Enter with no pick shows "Pick one of 3 options before sending" beside the group, tied by `aria-describedby`; focus moves once, to the group.

**Pending and answered.** A pending flag is set before the first await; a second press returns at once; Send keeps its label with `aria-disabled`. "Answered" shows only after the server confirms. The answered fieldset is disabled and keeps "Answered: I2 wait call" with an inline Undo while the reverse window is open. The status line reads "Decision q-031 answered: I2. Undo until 14:58."

**Tier.** On the session page an answer is a T0 proposal with Withdraw. Under the gate a two-way answer needs a T1 confirmation whose button names it ("Send I2 wait call"). A one-way decision takes no key and links to the gate's confirm view.

**Anchoring.** No preselection. Recommended is a word and a cyan chip, never a reorder. The recommended card keeps its Con items visible.

## Example ADR page (prototype route `#adr`, key `g a`)

The page shows a fixture record restating `adr_0030` amendment item 6 (the idle rung) as if it were still Proposed, so the open state can be shown. Its id is the placeholder `adr_XXXX` and its contracts are `C-XX01` and `C-XX02`, so nobody mistakes it for a real record. Probe numbers are the measured ones from `adr_0030` § Amendment 2026-12-05: probe results. Matrix scores are illustrative and the page says so in a caption. A header toggle switches between "Open" and "Answered".

**Layout.** The existing 3-column `.rbody`: left rail 232 px (section outline with state glyphs, then "Contracts (2)" with coverage words); centre the record; right rail 316 px (sticky matrix summary with totals and the margin sentence, the embedded `hex-decision` for q-031, then the relations list and the timeline). Below 1240 px both rails fold into the flow.

Centre, top to bottom:

1. **Header strip (15).** Title "adr_XXXX (fixture): idle wake rung for the console". Pill "Proposed" (brass, open glyph). 2026-12-05. Deciders owner, /hex-architect. Chip "two-way door: config key `console.idle_rung`". Relation chips: Amends adr_0030 C-3055 and C-3059; Cites adr_0029 C-2913; Informed by `hex-nested-wait-2026-12`; Decided from discussion `hex-web-console`. "Waiting on you: 2 decisions, 2 clarifications" (the rung choice q-031 and the fallback choice q-032, plus two clarification markers). Answered state: pill "Accepted", chip "Provisional: Linux only", status note "other platforms fall back to `none` until a run there confirms it".
2. **Outcome card (15).** Open: "Awaiting you. Recommended: I2 wait call. Answer with 1 to 3, or a to accept I2." Answered: "Chosen: I2 wait call" with its TOML preview and Undo while the window is open.
3. **Context.** Two commentable paragraphs: "P-1 failed: no wake in 10 runs. grim's hook launcher never exits 2 and discards stderr, so a grim-installed `asyncRewake` entry cannot wake a session. P-2 passed: 10 of 10 wakes and 10 of 10 re-arms, p95 84 ms against 5 s."
4. **Decision drivers.** A trade-off list: "Pro: wakes an idle session on this client today", "Risk: the client moves a wait past about 120 s to the background", "Cost: no upstream grim change".
5. **Considered options (7, 8).** Choice `#idle-rung` in compare layout, three cards, digits 1 to 3:
   - **I1 Stop hook rewake** (effort M, two-way). Summary: "A Stop hook exits 2 and its stderr wakes the idle session." Con: "P-1 had no wake in 10 runs; blocked on a grim change." Preview: JSON `.claude/settings.json` Stop entry with `hl` on `"asyncRewake": true`.
   - **I2 wait call** (Recommended, effort S, two-way). Summary as in component 7. Pro: "P-2 woke 10 of 10, re-armed 10 of 10, p95 84 ms." Con: "a wait past about 120 s moves to the background." Preview: the TOML `hex.md › console` block with `hl=2` and two line notes (3).
   - **I3 messaging socket** (effort M, two-way). Pro: "P-3 woke 3 of 3." Con: "needs the hidden flag `--messaging-socket-path`." Preview: the `pseudo` block "on owner_answer(item): write <socket> item".
   - Under the cards: a details "Probed, not built (1)": I4 dev channels, "P-4 woke 2 of 3; hidden flag `--dangerously-load-development-channels`".
   - The diff toggle is absent, because the previews differ in language. Under the cards: the Other field.
6. **Weighted matrix (12).** `#idle-matrix for=idle-rung` with the four criteria of component 12. Totals i2 4.35, i1 3.35, i3 2.90; "Highest: I2"; "I2 leads by 1.00; no single weight shift of 0.10 flips it." Caption: "Scores are illustrative; probe figures in Context are measured." "Show only differences" checkbox.
7. **A second, small choice: the fallback (8, 11).** "On a platform with no passing run, what is `idle_rung`?" Two options with same-language TOML previews of 3 lines: A `none` (recommended, "the owner sees why nothing wakes"), B `wait_call` ("try anyway; may hang a turn"). Here the "Show changes from A" checkbox appears and marks only the value. This demonstrates the diff in context.
8. **Clarification (14).** "Does the console show the rung as 'none' or hide the wake row?" Recommended: show "none", with a 1-line `text` preview `Idle wake   none (no passing run on macOS)`. The page has 2 open markers, so "Accept all 2 recommendations" sits above the first.
9. **Change preview (11, 10).** `compare view=diff` of the C-3040 Stop hook entry, before (with `asyncRewake`) and after (without): caption "1 line changed versus before". Then `formats #console-cfg` showing the console block in TOML, JSON and YAML; a second variant authored in YAML with `read_only: null` shows the note "TOML has no null: 1 key dropped".
10. **Wake loop (2).** The `pseudo` block of component 2 with line anchors. The owner can comment on line 3, "never re-call on a placeholder".
11. **Evidence (4).** The `console` block of P-2 (`exit=0`), and two `http` blocks of `hex_console_wait`: one returning an item, one returning `"timed_out": true` after a newer waiter, which gets the "Error" border.
12. **Consequences (16).** Gains: "no client flag, no grim change: v1 ships on Linux now". Costs: "the `Stop` `asyncRewake` entry of C-3040 is not built in v1". Risks: "a client newer than 2.1.337 may change the 120 s move. Mitigation: C-3059 falls back to `none`". Confirmation: "P-2 re-run on each client upgrade."
13. **Contracts (17).** C-XX01 "Rung selection" (amends C-3055), footer "Covered by: Q5 (merged)". C-XX02 "Fallback" (amends C-3059), chip "Uncovered", to show the state.
14. **Files (5).** The tree of component 5.
15. **Timeline (derived).** Three rows, newest first: 2026-12-05 /hex-execute "Amendment: probe results", 2026-12-05 /hex-architect "Amendment: contract decisions", original date. Amendment rows carry the "Amended" pill.

Keys on the page: `[` and `]` step sections and cards; inside a choice 1 to n, Enter, `a`; `c` comments; Tab reaches every native control.

## Records overview (prototype `#records`, key `g o`; shipped route `/records`)

**Data sources, all server-side and cached per rev:**

- `hex status --json`: homes, plans (path, state, tier, next, pipeline_status), discussions (state_word, git), goals (done, open), worktrees and branches. On 2026-12-05 it lists 29 plans, 10 discussions, and the hex-web-console goal at 4 of 14 criteria.
- `hex plan args <plan> --json` per plan: pipelines, waves, `ready`, `critical_path`, step covers.
- `hex kb index` and C-3010/C-3011 header detection: ADR Status, Supersedes, Superseded By; research Date, Expires, Status, Feeds.
- The relations edges of component 18. Inbox items are not a source: C-3050 rows carry no titles.

**Layout, top to bottom:**

1. **Needs you strip.** One row per kind, each a counted link with a verb, ordered by how much it blocks: "Answer 2 decisions" (open queue items, with question and recommended option inline), "Review 1 ADR" (Status Proposed), "Approve 1 plan" (state plan-approved), "Settle 1 discussion" (active or parked, locally modified), "Refresh 2 research notes" (past Expires), "Answer 3 clarifications" (open markers). Zero counts stay visible: "No ADRs waiting".
2. **Filter bar.** Native checkboxes for kind, a status radio (open, all, needs you) and a text filter. It works as a GET query without JS. The count goes to `hex-status`: "Showing 7 of 29".
3. **Program groups** (default grouping, from `**Program:**` lines). The header shows the program plan title, goal progress "4 of 14 criteria", critical path "T1 → T2 → T5 → T7 → T8 → T9", and the ADR chips it consumes (adr_0029 to adr_0033). Under it, one row per track plan: kind chip, title, state pill, Next, Updated, then the pipeline strip. The strip has one hex-cut cell per pipeline in wave order, separated by wave ticks, coloured by the existing `--c` state map, each with a glyph. Ready pipelines get a cyan outline plus the word "ready". Program plans without a Status block read "program"; legacy `| WP |` plans read "legacy table, pipelines not parsed".
4. **Records outside programs.** ADRs, research and discussions with state and the plans that cite them. Superseded and archived records sit in a closed details.

**"Records involved" panel for a pipeline.** Selecting a pipeline cell and pressing `l` (or Enter on the cell) opens `relations of=pipe-<id> view=trace` in the right rail. It is also a `:target` partial at `#pipe-<id>`, so it works without JS. For pipeline Q5 of `plan_hex_web_console_t5_probes` the panel shows, from current records:

1. Pipeline Q5, merged, wave 4 of 5, 4 steps, "idle probes P-1 to P-4". `plan args` reports the 4 step boxes unticked although the pipeline is merged; the panel shows the pipeline status and says "step boxes not ticked", rather than "0 of 4".
2. Plan `plan_hex_web_console_t5_probes`, executing, Next `/hex-execute`.
3. Contracts covered: plan-local C-002, C-003 and S-001, S-003 (from the Scope cell).
4. ADRs: adr_0030 (Accepted), C-3055 and C-3059; adr_0029 (Accepted), C-2913. Source: the plan's Related ADR line. The plan-local ids carry no ADR prefix, so this hop comes from the Related ADR line, not the contract ids.
5. Discussion `hex-web-console`, `handed-off → loop` (from Related PRD).
6. Research `hex-nested-wait-2026-12` feeds adr_0032 only, so it does not appear: "no link recorded" for research on this path.
7. Goal `hex-web-console`, 4 of 14 criteria (from the program line and the goal's Source).
8. Worktree and commits: branches named `hex/plan-hex-web-console-t5-probes--<id>`, and the commits that carry `Hex-Step: Q5.*` trailers.
9. Also touches: Q6 (the amendment) cites the same ADR; open decisions on this path: none.

**Keys.** `j`/`k` or Up/Down move rows; Left/Right move between pipeline cells in a row; Enter opens; `l` opens the panel; `/` filters; global `g` chords. Single keys are scoped to the list.

**Weak edges.** ADR to plan exists only in reverse, from the plan's Related ADR. Discussion to ADR comes only from the ADR's Related line. Older research has no Feeds. A path pattern or `plan_adr_NNNN_` file name yields an "inferred" edge, labelled as such.

## Authoring guidance for skill text

Insertion points (none in `hex/DESIGN.md`, which stands at 4,999 of 5,000 words):

- `hex/hex-discuss/SKILL.md:105-117` (design questions ship as chips), plus the shipped example.
- `hex/hex-architect/SKILL.md:262-273` (trade-off matrix bullet).
- `hex/hex-init/assets/templates/adr.md:58-85` (the option block; `### Option N` stays parseable).
- One mirrored line each in `hex/hex-core/references/phases.md:123-125`, `hex/hex-architect/tier-high.md:96-109`, `hex/hex-core/references/protocol.md:274-280`, `hex/hex-init/assets/templates/plan.md:269-279` and `hex/hex-init/assets/templates/discussion.md:97-103`.

**Proposed rule text:**

> Every design question you put to the owner is a `choice`, and each option is an `option` with a title, one summary sentence and `Pro:`, `Con:` and `Cost:` items in the same order across options.
>
> Attach a preview when options differ in a concrete shape: a config key, a file format, a CLI call, a wire or API message, or a file layout. A preview is one fenced block with a language tag. Use `json`, `toml`, `yaml`, `sh`, `rust` or `ts` when the syntax is real. Use `pseudo` when it is a sketch: plain words, indentation for nesting, `<placeholder>` for a value you have not decided, `#` for a comment. A pseudo block never claims to compile.
>
> Keep a preview to 3 to 14 lines; 40 is the hard limit. Mark the deciding lines with `hl="…"`, and explain one with a line note (`1. L3: why`). Write the same keys in every option, so the console can diff them. A change to an existing file is a `:::compare{view=diff}` with a before and an after fence. One structure that could live in several formats is a `:::formats` block, never three hand copies. Show a command and its output as a `console` fence, and touched files as a `tree` fence.
>
> Mark at most one option `recommended=true` and give the reason in its summary sentence. Use 2 to 5 options; split a larger decision. For 3 or more criteria, add a `:::matrix{for=<choice id>}` with weights summing to 1.00, and never write the Total row. Put a preview under a NEEDS CLARIFICATION marker when the answer changes a shape. Never put code or a link in a label or a summary. In a terminal the same Markdown reads as numbered options with code under each.

**Example 1: a discussion chip question.**

Before (today's chips):

```markdown
Where does the console keep its render cache?
1. Per session, in memory (recommended): nothing to clean up.
2. Shared, on disk: warm renders across restarts.
3. Other (say what).
```

After:

````markdown
::::choice[Where does the console keep its render cache?]{#cache-home}
:::option[Per session, in memory]{value=mem recommended=true effort=S door=two-way}
The cache dies with the session, so nothing needs cleaning up.

- Pro: no files and no locking.
- Con: a cold render after every restart.
- Cost: none.

```toml {title=".agents/memory/hex.md › console" hl=2}
[console]
cache = "memory"
```
:::
:::option[Shared, on disk]{value=disk effort=M door=two-way}
One cache serves all sessions under `.agents/cache`.

- Pro: warm renders across restarts.
- Con: needs a lock and an eviction rule.
- Cost: one directory and a lock file.

```toml {title=".agents/memory/hex.md › console" hl="2-3"}
[console]
cache = "disk"
cache_dir = ".agents/cache/console"
```
:::
::::
````

Both previews are TOML with the same first key, so the console offers "Show changes from Per session, in memory".

**Example 2: ADR considered options.**

Before (the table form of adr_0030 and adr_0032):

```markdown
| Option | Description | Main pro | Main con |
|---|---|---|---|
| I1 | Stop hook exits 2, stderr wakes the session | no open call | grim never exits 2 |
| **I2** | one long `hex_console_wait` call | P-2 10 of 10 | background move at 120 s |
| I3 | messaging socket | P-3 3 of 3 | hidden flag |
```

After: the `::::choice` of the example ADR page (§ 5 above), one `:::option` per row with its preview, followed by a `:::matrix{for=idle-rung}` without a Total row. The old table still renders as read-only option cards, so no existing ADR needs an edit.

**Lint (`hex lint` and `hex_record_check`).** Errors: a preview fence without a language; a preview over 40 lines; more than one `recommended`; fewer than 2 or more than 5 options when previews are present; matrix columns that do not equal the option values; weights that do not sum to 1.00 (±0.01); an authored Total that differs from the computed one; `view=diff` on mixed languages. Warnings: a preview over 14 lines or 80 columns; a summary over 25 words; a `Weight` table auto-detected outside Considered Options; a derived part not parsed. Each violation renders `hex-error` in place and keeps the content.

## Budget

Today, measured by the gate's own method (zstd-3 sum of embedded assets): JS 20,693 B (20.2 KiB), CSS 9,582 B (9.4 KiB). The owner's "19.3 KB" is the gzip-9 figure for JS. All additions below are estimates.

| Addition | JS KiB | CSS KiB |
|---|---|---|
| code: tokens, lines, `hl`, fold, targets; composer line input | 0.5 | 1.2 |
| line notes, pseudo, console and http, tree | 0.1 | 0.9 |
| trade-off list | 0 | 0.2 |
| option cards and chips | 0 | 1.0 |
| choice: Other, status lines, compare and stack layouts, diff rows | 0.6 | 0.8 |
| tabs (morph registration), formats | 0.1 | 0.1 |
| compare | 0 | 0.5 |
| matrix | 0 | 0.6 |
| clarify accept-all confirmation | 0.3 | 0 |
| ADR header, outcome, consequences, contracts, timeline | 0 | 1.1 |
| relations list and trace | 0 | 0.4 |
| records list and view | 1.0 | 1.0 |
| forced-colors mapping and reduced-motion duration tokens | 0 | 0.3 |
| **Sum** | **2.6** | **8.1** |
| **After** | **22.8 of 35.0** | **17.5 of 20.0** |

- The CSS sum is a ceiling: shared rules compress across components, and the proposals' own totals were 4 to 6 KiB. Even the ceiling fits, with 2.5 KiB left.
- Requests: 0 new; everything ships in the existing `hex.js` and `hex.css`. No external request.
- Binary: +3.36 MB stripped for syntect with two-face (measured, fancy-regex); 2.15 MB with Oniguruma.
- HTML: syntect output is about 5x arborium's. The largest fixture must stay at or under 100 KB compressed and render p95 at or under 50 ms; preview caps and fold are the mitigation, unmeasured. A fancy-regex grammar costs about 0.3 s on first use (TypeScript, measured), so pre-warm grammars on a background thread at start.
- Measure the CSS after the first T10 slice (code, option, choice). If it passes 3 KiB for that slice, cut the timeline and consequences styling to plain lists first.

## Decisions for the owner

1. Keys: should a decision take any key beyond digit (select), Enter (send) and `a` (send the recommended option)? Default: no; the diff toggle and Other stay native controls with no hotkey.
2. Single-key scope: should decision and list keys act only while their component has focus, with one global "Single-key shortcuts: off" switch for the rest (WCAG 2.1.4)? Default: yes, both.
3. Answer tier: is a session-page answer a T0 proposal with inline Undo while the reverse window is open? Default: yes; under the gate a two-way answer gets a T1 confirmation naming the option.
4. Highlighter: syntect with two-face (+3.36 MB, pre-warmed), switching to Oniguruma once its Windows and musl cross builds pass? Default: yes, fancy-regex first.
5. Relations convention: must ADR `**Related:**` lines carry record paths as Markdown links, and every new research note a `**Feeds:**` line, so the overview stops inferring edges? Default: yes, enforced as a lint warning.
6. Matrix conflict: when the computed winner differs from the written Decision Outcome, does lint warn or block? Default: warn, and the page states the conflict in text.
7. Decision previews: does the `adr_0032` queue item gain `source` and `source_rev`, so the inbox renders the record's option cards with a stale chip? Default: yes, two fields, no preview copied into the queue.

## Risks and open items

- Everything here waits on `adr_0034`. The test `directives_equal_the_record_table_row_by_row` pins `components.toml` to the C-3003 table, so no manifest edit lands first. `adr_0034` must also fix the fenced-leaf grammar, the `forms` list, the legend source and anchor rules for `x-<id>-l<n>` and `pipe-<id>`.
- The option form change touches C-3001 nesting (a choice holding option containers needs `::::`) and C-3005 ("option outside choice"). Existing fixtures (`gallery/choice.html`, fixture 02) must be rewritten.
- Derivation from legacy ADRs (tables, long Status parentheticals) is heuristic. The "not parsed" hint is the guard against silent loss; it needs a fixture per ADR shape (0025 to 0033).
- Token colours at 4.5:1 on `--sunk`, `:has()`, subgrid and container-query support against the project's browser floor, and every screen-reader statement here are unverified.
- `two-face` bundles third-party grammar licences that cargo deny does not inspect; a NOTICE may be needed.
- `formats` conversion is lossy by nature. The source-first order and the visible note are the mitigation.
- The prototype's blanket `prefers-reduced-motion` rule with `!important`, its `!important` in `[hidden]`, and its box-shadow-only selection must not be lifted into `crates/hex-ui`. The prototype replaces the motion rule with duration tokens in this round.

## Prototype work (next step)

- Add route `#adr` (`g a`) and `#records` (`g o`): `section.view`, the `.views` link, `VIEWS` and `VL` entries, the `g` chord letters, rows in the `#keys` dialog.
- Add `DEC` item q-031 whose `opts` carry `{k, t, n, pre: {lang, title, text, hl}}`, plus `source` and `source_rev`.
- Add gallery entries in `G`: option with preview, choice in compare and stack, diff toggle, tabs, formats, compare, matrix, line notes, pseudo, console and http, tree, clarify, contract cards, relations trace, records.
- Use existing tokens only, no new `!important`, selection as border plus text.
- Update `notes.md`: components table, keyboard map, owner decisions.
