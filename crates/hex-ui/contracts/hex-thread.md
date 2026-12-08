# hex-thread

A comment is two things in the served HTML: an anchor mark (`a.anchor`) in a record block and a margin thread (`hex-thread`) beside it. Both carry the thread id in `data-thread`.

## Anchor mark

`<a class="anchor" href="#<thread element id>" data-thread data-s data-anchor>`, holding a `sr-only` "Comment N: " prefix and the `sup` number. Both are marked `data-proj="skip"` so they stay out of the projection.

| `data-s` | Look |
|---|---|
| `open` | brass wash, solid underline |
| `resolved` | no wash, dotted underline |

`data-focus` (a boolean attribute) marks the focused state, set on the anchor and its thread together on hover or focus; it stays until another thread is hovered or focused. Under forced colours a focused anchor has a thicker, offset outline than a lit one. `data-anchor` is `anchored`, `fuzzy` (wavy underline) or `orphaned`. An orphaned thread has no mark in the text; the server lists its thread right after its block, or at the record top.

## Thread

`<hex-thread id role="group" aria-labelledby tabindex="-1" data-thread data-s data-anchor>` with a `.head` (number, `h4`, a `.pill[data-field="state"]`), a `blockquote` of the anchored text, an `ol` of messages, a reply `hex-composer data-thread` (with `data-to`, the receiver of the thread's last message when there is one) and an `.actions` row with a resolve and a reopen button, one of them `hidden`.

`thread.state` `state` is `open` or `resolved`; any other word is ignored. The word of an open thread is derived from the `data-author` of its last message, on every `comment` and `thread.state` event, and the server renders the same word:

| State word | `data-s` | Rule |
|---|---|---|
| open | `open` | open, no message yet |
| your turn | `open` | open, last message by the agent |
| agent reading | `running` | open, last message by a human |
| resolved | `resolved` | `state` is `resolved`; a later comment leaves it |

`data-anchor` `fuzzy` adds the words "approximate match" to the head, `orphaned` adds "text changed, no longer found".

## Sent

`thread.resolve {thread}` and `thread.reopen {thread}` from the buttons `[data-act]`. The button shows `aria-busy` until the ack and ignores a second click meanwhile. A failed ack is shown on the button through the failure note ("Could not resolve the comment. Not sent." plus the server message); an `unknown` outcome says the action may have arrived and to check the thread before repeating. The state changes only when `thread.state` arrives.

## Received

- `comment {id, thread, kind, author, body}` with `kind` `comment` or `reply`: appends a message cloned from the page's `template[data-template="thread-message"]`, filled by `textContent` (`data-field` `author` and `text`), with `data-author` (`human` or `agent`) and `data-id`. An id already shown is ignored. A `comment` for a thread not on the page first opens it at the end of `#margin`, cloned from `template[data-template="thread"]`: numbered after the threads shown, quoting `anchor.quote.exact`, `data-anchor` from `anchor_state` (`anchored` when absent); a `reply` for an unknown thread is ignored.
- `thread.state {thread, state?, anchor_state?}`: sets `data-s` and the state pill (word derived as above), the resolve or reopen button, hides the reply composer when resolved, and sets `data-s` and `data-anchor` on the anchor marks. An `anchor_state` also moves the thread, with no reload, into `#comments-orphans` when it is `orphaned` and into `#margin` otherwise, and rewrites the counts in "Open (n)" and "Unanchored (n)".

## Element mark

An element with open threads carries `a.cm`: a link to `#thread-<id>` of its first open thread, at least 24 by 24 px, its text the open count, named "<n> open comments on <parent label>, <label>". While that thread is hovered or focused, the mark has `data-focus` and its target gets a double brass outline: a 3 px outline plus a 3 px ring, and `3px double Highlight` under forced colours. An orphan's mark `a.cm.cm-orphan` reads "unanchored · was: <trail labels>" with a dashed border. A code figure's gutter holds one `a.cm.cm-line` per commented line, followed by "Comments on this code (n)". Under comment mode the target under the pointer has a dotted outline and the cursor target a 3 px ring; the `[data-chip="comment-mode"]` chip shows while the mode is on.

## Keys and ARIA

Following an anchor link focuses its thread (`tabindex="-1"`). The thread is a `group` named by its heading. State shows as a glyph and a word, and under forced colours as an outline. `j` and `k` (single keys, off with the shortcuts preference) move focus to the next and previous thread of `#comments` while focus is inside the panel, and do nothing elsewhere.
