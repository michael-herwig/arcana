# hex-inbox

The list of items that need the owner, with filter tabs and a detail pane. The server emits the rows, the tabs, one detail pane per row and a row `<template>`; the element only patches them.

## Markup

- Rows are `li[data-key]` in a `ul` inside a `[role=tabpanel]`. Each row holds one `<a href data-act="inbox.select">` with a `.glyph` carrying the state word, and `[data-field]` elements named after the inbox item fields: `kind`, `record`, `anchor_id`, `control` or `decision`, `created`. The state is the `.glyph`; there is no `title` field.
- `data-s` on the row is `open`, `proceeded`, `answered` or `expired`. `aria-current="true"` on the row link marks the selected row (shown as a bar and a background).
- Each `[role=tabpanel]` lists the states it holds in `data-states` and carries a `[data-empty]` paragraph that names the next step; it is shown only while the panel has no rows.
- Each tab's `.badge` shows the row count of its panel.
- A detail pane is `[data-detail=<row key>]` with `tabindex="-1"`. Only the selected row's pane is visible. It composes a `hex-decision` and the withdraw and reassign buttons (`data-act="inbox.withdraw"` and `inbox.reassign`, `data-key`).
- A `<template>` holds the row to clone for a new item.

## Events

- Sent: `inbox.withdraw` and `inbox.reassign` with `{ id }`. An applied withdraw removes the row and its pane; a failed ack shows its message on the control through the failure note, and an `unknown` outcome says the action may have arrived and to check the inbox before repeating. When the removed pane held focus, focus moves to the new current row link (or the selected tab when no row is left).
- Received: `inbox.item` with `{ id, state, ... }`. The row with that `id` is patched; a new `id` clones the template and is filled by `textContent` from the data keys that match a `data-field`. State words `pending`, `handed_off`, `acknowledged` and `expired` map to open, proceeded, answered and expired; `withdrawn` removes the row. The row moves to the panel whose `data-states` lists its state; counts and empty states follow.

## Keys

Scoped to the inbox, single keys, off in text fields and when shortcuts are off.

- `j`, `k`, `ArrowDown`, `ArrowUp`: move to the next or previous row of the visible filter. Inside a detail pane they are left alone.
- `f`: next filter tab; focus moves to it.
- `1` to `9`, `a`, `x`: replayed on the selected row's `hex-decision` (pick, accept or confirm, reverse). Inside the decision itself the decision's own keys act.
- `Enter` on a row link selects the row and focuses its detail; `Enter` on an option button sends it.

The keys are bound while the element is connected: a morph move releases and re-binds them.

## ARIA

The tabs follow the tabs part (APG tabs). Rows are links in lists, selection is `aria-current` on the row link, state is a visible word as well as a glyph.
