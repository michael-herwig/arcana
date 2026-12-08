# hex-button

A native button that sends a press action and shows its pressed, busy and acknowledged states.

## Markup

The server emits `<hex-button id="…" tone="neutral|primary|danger"><button type="button" class="btn [btn-p|btn-d]" data-act="press">Label</button></hex-button>`. The element adds nothing of its own: the delegated `press` action serves it. The chrome variants are plain buttons with the same `data-act="press"`: `btn btn-c` (agent), `btn btn-g` (ghost) and `btn btn-g btn-i` (icon-only).

An icon-only button needs an `aria-label`; its `svg` is `aria-hidden`.

## Attributes

- `tone`: neutral (default), primary or danger. The tone is carried by the `btn` class on the inner button.
- `aria-pressed="true"` marks a pressed button; the server owns the value.
- `disabled` blocks the press. `aria-busy="true"` shows a spinner, which keeps turning under reduced motion, and blocks a second press.

## Events sent

`press {path, control}`: `path` is the nearest ancestor `[data-path]`; `control` is the `hex-button` id (the button's own id for a chrome variant). The bus sets `aria-busy` on the button until the ack.

## Ack outcome

A `span.outcome` follows the button and the button points to it with `aria-describedby`. It shows a glyph and a word, and is announced through `hex-status`.

- `applied`: "Applied".
- `not_applied`: the error message (or "Not applied.") followed by "Press again to resend.", except that a message which already says "again" is shown as it is. The button stays enabled; pressing it sends again.
- anything else (an `applied` outcome with `ok` false, or an `unknown` outcome): the error message, else "Outcome unknown. Check the record before pressing again."

The span's `id` is `<hex-button id>-outcome` (the button's own id for a chrome variant). A press with no `data-path` or no id sends nothing, logs a console warning and announces "This action is not available on this page."

With no socket the press is `not_applied` with "Not connected. Try again."

## Keys and size

Enter and Space press the focused button. The hit box is at least `--hit` (32 px; 44 px on coarse pointers), never below 24 by 24 px.
