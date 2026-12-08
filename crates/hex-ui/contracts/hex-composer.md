# hex-composer

The box that writes a comment. One page-level composer (no `data-thread`) creates a comment on selected text; each thread holds one with `data-thread` that replies.

## Create

The form is a bottom sheet: `position: fixed`, as wide as `main`'s column, at most `min(50vh, 24rem)` high, a non-modal region named "Comment" with no focus trap. The page keeps `scroll-padding-bottom` while it is open, and the target scrolls into view with `block: "nearest"`.

A non-empty selection inside one `[data-block]` shows the sticky status bar's `button[data-act="comment.open"]`, "Comment on selected text"; it never floats over the text. That button, `c`, a click on a target in comment mode, `Enter` on the cursor, a code figure's `comment.code` button or a diagram row's `comment.node` mark all reach the composer through the document event `hex:comment-open` (`detail`: `el`, `stop`, `pick`). The palette's "Comment on…" adds a `select` "Comment on" of up to 60 stops. The form shows the breadcrumb of the target in `[data-field="target"]`, quotes a selection in `[data-field="quote"]`, and focuses the labelled textarea. A selection with no projected text, or across two blocks, shows nothing. Close hides the form and keeps the typed text; a new selection replaces the quote only.

On a code figure, the "Line or range" input takes `7` or `7-9`. The send quotes those whole lines as a selection. A range outside the figure or reversed shows "Enter one line (7) or a range (7-9), within 1 to <n>." and sends nothing; a figure with no lines shows "This code has no lines to comment on."

`Ctrl+Enter` (or Cmd) or the submit button sends `comment.create`. A selection sends:

`{path, rev, proj_version: 1, block, exact, prefix, suffix, start, end, body, to}`

An element sends the same fields from `commentData` in the comment-target part (`part`, `view`, `seen`, an empty `exact`) and `to`. `to` is the "Send to" select's value, so every create names its receiver. A part that cannot take a comment shows "This part cannot take a comment. Select text in a record body, or pick another part." and sends nothing. `path` is the `data-path` above the block, `block` its `data-block` key, `rev` the `data-rev` of the page's `data-topic="record"` element with that `data-key`. `exact`, `prefix` (at most 32 code units), `suffix` (at most 32) and the UTF-16 `start` and `end` follow the projection contract. `body` is the trimmed text; an empty body is refused with a notice. "What the agent gets" (closed) names the target, the page and the receiver.

The "Send to" select is rendered by the server with the page, so a page rendered before the session started keeps the list it had. It offers "This session" (selected, when the session is bound), "Note on the record (no agent)" (selected when it is not) and the clone's other sessions. Those carry `data-gate-only` and `hidden`: only a page the gate relays shows them, and an ended session stays disabled.

The form holds a first-use hint, `[data-field="hint"]`: "Select text and press c to comment on it. With nothing selected, c turns on comment mode: arrow keys move, Enter comments, Escape leaves." It shows until the first applied send on the page, create or reply, and goes then; the next page load shows it again.

While the form is open, a record update that replaces the target is followed by key; when the key is gone, the comment attaches to the nearest part of its trail that survives and the notice says so. A quote is searched again in its block; when it is gone the quote field reads "Not found in <label>" and the send attaches to that block.

## Comment mode

The Comment button (`button[data-act="comment.mode"]`, `aria-pressed`), `c` with no selection and the palette's "Comment mode" toggle the mode. While it is on, `body` has the class `commenting`, the chip `[data-chip="comment-mode"]` shows, and the status says "Comment mode on. Arrow keys move, Enter comments, Escape leaves. In browse mode, use Comment on… in the palette." The cursor starts on the target that has focus, else the first one below the header.

The cursor moves over the server's targets (`data-c`, `data-c-for`): Up and Down between siblings, Left to the parent, Right to the first part, Home and End at this level, Page Up and Page Down between headings. Targets inside a hidden panel, a closed `details`, or a `data-c-skip` zone are not stops. The cursor target has a 3 px ring and the status `#cm-pos` names it ("Paragraph, 2 of 5, in section ..."). `Enter`, or a click on a target outside `data-c-skip`, opens the composer on it. `c` with a selection opens the composer on the selection; `c` in the mode opens it on the cursor.

`Escape` closes an open create form first, then leaves the mode and returns focus to where it was. While the mode is on, the page's own keys other than the cursor keys, `c` and `Escape` are silenced; the global keys are not.

## Reply

Inside a thread, `Ctrl+Enter` or the submit button sends `comment.reply {thread, body[, to]}`. A reply goes to the thread's receiver: `to` is the thread's last receiver (`data-to` on the thread's composer, see the thread contract) when the page's "Send to" list shows it enabled (not `hidden`, not `disabled`), else that list's default option; a page with no list sends no `to`, and the server's default, this session, applies. The reply form names the receiver under the field, `[data-field="sends-to"]`: "Sends to: <label>", refreshed when the form takes focus.

## Acks

While a send is pending the form has `aria-busy` and a second send is ignored. On `applied` the textarea is cleared, a create form closes and "Comment sent." is announced. On any other outcome the draft stays and `[data-field="notice"]` (`role="alert"`, next to the field) says why: for a `conflict` error, that the text changed since the selection and the user must select it again; for an `unknown` outcome, that the comment may have arrived and the thread should be checked before sending again; otherwise "Not sent. Your draft is kept." and the server's message and hint, each capitalised and ended with a full stop. If the quoted block was replaced meanwhile, a send gets the conflict notice. The notice has an id; while it shows, the textarea has `aria-invalid="true"` and `aria-describedby` naming it, and typing clears `aria-invalid`.

## ARIA

The textarea has a `label`, `maxlength="4000"` and no placeholder. The status bar's "Comment on selected text" button is in tab order and its hit box is at least 24 by 24 px.
