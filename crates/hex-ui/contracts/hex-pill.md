# hex-pill

A status pill that shows a state as a glyph and a word.

- **Attributes:** `state` (pending, active, done, failed, blocked, parked, info) from the record. The server also writes `data-s` with the same value; a pill without `data-s` takes it from `state`. `data-step` (optional) binds the pill to a pipeline or step id.
- **Content:** the label text. With no label the word is the state name, drawn from `data-s`.
- **Look:** glyph and word from the shared state map; colour is never the only cue. Under forced colours the glyph, border and word use `CanvasText`.
- **Receives:** `plan.state`. A pill with `data-step` looks the id up in `pipelines`, then in `steps[id].state`, and sets `state` and `data-s`; its label is cleared so the word follows the new state. `merged` is shown as `done`. Events for another plan path (the pill's nearest `[data-path]` ancestor, when it has one), other ids, malformed payloads and pills without `data-step` are left alone.
- **Sends:** nothing. Not interactive, not a live region.
