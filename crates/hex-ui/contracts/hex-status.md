# hex-status

The single polite live region of the page, with its visible toasts.

## Region

`hex-status` carries `role="status"`, `aria-live="polite"` and `aria-atomic="true"`. It is present and empty in the initial HTML and sits outside every `data-block`.

`announce(message)` waits 500 ms and writes the latest message as the region's text, so a burst is heard once. Only text is written into the region.

## Toasts

Toasts live in `[data-toasts]`, a plain container beside the region. It is not a live region, so a toast is never announced twice; `showToast(message, tone)` also calls `announce`. A toast shows a glyph with a word (Done, Needs you, Live, Failed) and the message, plus a Dismiss button.

- Tones: `ok`, `ask`, `live`, `fail`.
- At most 4 toasts show; a new one removes the oldest.
- A toast stays at least 5 s. While it is hovered or holds focus it stays; it is checked again every second and removed once released.

## Failed actions

`reportFailure(control, message)` puts a visible note after the control, marks the control `data-failed`, points its `aria-describedby` at the note and raises a fail toast. A failure is never only in a toast. `clearFailure(control)` removes the note and the marks; the next action on the control calls it.

## Actions

`toast.dismiss` removes its toast. When the toast holds focus, focus moves first to the next toast's Dismiss button (else the previous one's, else `main`).
