# Runtime

The shared runtime that every element uses: action delegation, the key dispatcher, announcements, the socket bus and the connection.

## Connection

- The page opens the socket named by `hex-shell[data-ws]` with the subprotocol `hex.console.v1`. With no `data-ws` there is no socket. A `data-ws` that names another host than the page is refused: no socket opens.
- The client sends nothing until the server's `welcome`. It then sends `hello` at once, always within 5 s: one subscription per `[data-topic]` element (`topic`, `key`, `rev`) and `pending_actions`, the ids of actions sent earlier and not yet acknowledged. The last `rev` the page saw for a topic replaces the one in the HTML.
- Actions are written only after `hello`. Before that, or while the socket is down, an action is acknowledged at once as `not_applied` with the error class `offline`.
- Nothing is resent. The server answers `hello` with one `ack` per pending id (`applied`, `not_applied` or `unknown`); the control that sent the action shows that outcome, and `not_applied` is the control's cue to offer a resend.
- Events carry a `seq` that starts at 1 per connection. A repeated or older `seq` is ignored. A gap closes the socket and reconnects.
- A `snapshot` names a `seq_head`; later events for the same topic and key with `seq` at or below it are dropped, because the snapshot already holds them. A dropped event does not change the `rev` the next `hello` carries.
- Unknown fields and unknown event types are ignored.
- A socket that has not sent `welcome` 10 s after opening is closed and retried.

## Reconnect

Retries wait a random time between 0 and `min(10 s, 250 ms * 2^n)`, where `n` counts the failures since a welcomed link last stayed open for 10 s. A server that welcomes and then drops the socket is therefore retried with a growing wait, not at the base rate. Close codes 4001, 4009 and 4010 are terminal: the page announces why, never reconnects, and acknowledges later actions as `not_applied`. Every other close, 4002 and 4008 included, retries.

| Event | `hex-status` says |
|---|---|
| First loss | Connection lost. Reconnecting. |
| Back after a loss | Reconnected. |
| 4001 | Console access was revoked. Open the console again from your terminal. |
| 4009 | This page does not match the console version. Reload the page. |
| 4010 | Console stopped. |

`hex-shell` carries `data-conn` with the state: `connecting`, `open`, `reconnecting` or `stopped`. A terminal close also sets `data-conn-reason` to the cause and the next step (removed on any other state); the status bar shows it.

## Record changes

The server marks a record with `data-topic="record"`, `data-key` (its path) and `data-rev`, and each block with `data-block="<key>"`. `record.changed` carries `path`, `rev`, `order` (every block key) and `blocks` (only the changed ones, each `{key, html}`). The `html` is the block's whole outer element, whose `data-block` equals `key`.

- Changed blocks are swapped by key; a key not on the page is inserted; keys missing from `order` are removed; the rest are reordered to `order`. Unchanged blocks stay the same nodes.
- A block is held when it contains the focus, a non-collapsed selection or a dirty control (`value` differs from `defaultValue`, or `checked` from `defaultChecked`). A held block keeps its old content and shows a `chip` marked `data-proj="skip"` that reads "updated". The change applies when the focus has left the block, the selection has collapsed and no control is dirty.
- A block held by a selection is not moved either. Any other block may be moved; the element that had the focus gets it back by its nearest `data-key`, with its caret.
- A held block that left `order` stays until release, then goes, and the focus moves to the nearest surviving block (the one before it, else the one after) when it had been lost with the block.
- `data-rev` on the record changes once nothing is held. It stays when a changed block's HTML does not hold an element with the block's `data-block`; that block keeps its old content. A `chip` on a block that is no longer waiting for a swap or a removal goes away.
- Two blocks with the same `data-block` in one record are a server fault: the page warns in the console and keeps only the last in sync.
- `record.removed` adds a note "This record is gone." at the top of the record and announces it. A later `record.changed` removes the note.

## Listeners

Elements register handlers with `registerAction`; the delegated listeners in `core/actions.ts` are the only ones they need for `click`, `submit`, `input` and `keydown`. An element or module adds a listener of its own only for an event that cannot be delegated by `data-act`:

- `selectionchange` and `scroll` (the latter does not bubble, so it is captured on the window), and `mousedown`, which the composer cancels so a press does not collapse the selection.
- `hashchange`, which fires on the window.
- `mouseover` and `focusin` for the thread's highlight, which follow the pointer and focus across the whole page.
- `tab-select`, the tab strip's own event, read by the inbox.
- `close` on a dialog, which does not bubble.
- The diagram's window listeners (`scroll`, `wheel`, `keydown`, `pointerdown`, `pointermove`, `message`), its `IntersectionObserver`s and `MutationObserver`s, its media-query `change` listeners and its element-created `onclick` handlers: `hex-diagram.md` lists them.
- `focusin`, `focusout`, `selectionchange`, `input`, `change` and `reset` on the document, which release a record block that was held by focus, a selection or a dirty control.

A new listener outside this list belongs in `core/actions.ts`.

## Link anchors

On load and on `hashchange`, `core/anchor.ts` focuses the element the fragment names (it gets `tabindex="-1"` when it is not focusable). A fragment with no element on the page adds a `role="status"` paragraph at the top of `main` reading "This item changed since the link was made." and focuses the heading whose id shares the most leading dash-separated words with the fragment, else the page's `h1`. The fragment `top` and an empty one change nothing.

## Trusted Types

The page CSP allows one Trusted Types policy, `hex-morph`, created in `web/core/trusted.ts`. Server HTML is parsed there into an inert template and reaches the document only as nodes. No other file may use `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `setHTMLUnsafe`, `createContextualFragment`, `DOMParser.parseFromString`, `document.write` or `srcdoc`; eslint rejects them. A browser without Trusted Types gets the same inert template, without the policy.
