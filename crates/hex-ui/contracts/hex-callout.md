# hex-callout

A boxed note in one of five kinds: note, tip, important, warning or caution.

- **Attributes:** `kind` (default note); `title` (optional).
- **Tones:** note is the neutral tone, tip is ok, important is ask (brass), warning is risk, caution is fail. Each kind has its own glyph, so colour is never the only cue.
- **Upgrade:** adds an inline SVG icon (`aria-hidden="true"`) as the first child and, when `title` is set, a `strong.hex-callout-title` after it. The server's content follows unchanged.
- **ARIA:** no role and no `aria-live`; a callout is static content, not a live region.
- **Forced colours:** real border; the icon uses `CanvasText`.
- **Sends and receives:** nothing.
