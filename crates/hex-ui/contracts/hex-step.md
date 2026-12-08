# hex-step

A step card with its state, agent, current tool and checklist.

**Markup.** `hex-step[ref][plan?][data-s]` holds an `h4` (`.id` plus title), a `hex-pill`, and a `dl` of `div` rows: `data-row="agent"` and `data-row="tool"` (each `hidden` while empty), elapsed time and `Covers` links, then an optional `ul.tasklist` of disabled checkboxes with labels. Rows are present in the server HTML so events only patch text and attributes.

**Layout.** The tool row takes a full line and wraps at any character. The elapsed time is static: it is server text and never ticks.

**Events received.** `plan.state` for this plan: `steps[ref]` patches `data-s` on the card and its pill (and the pill's `state`, where `merged` becomes `done`), and `agent` sets the agent row. `activity` with `step` equal to `ref`: `started` shows the summary (else the tool name) on the tool line; `finished` of that same call hides the line; `failed` of it keeps the text marked "(failed)". Both subscriptions are released when the element disconnects and re-made when it reconnects, so a card removed by a morph stops updating. Nothing is sent.

**ARIA.** The state is a glyph and a word in the pill. Covers links are native links with a `--hit` hit box.
