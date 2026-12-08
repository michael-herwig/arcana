# hex-activity

A badge that shows an agent and its current tool, patched from live events and never announced.

- **Attributes:** `data-s` (`active`, `idle`, `failed`; glyph and colour from the shared state map) and `data-agent` (the `agent_id` it follows). Children `[data-field="agent"]` and `[data-field="tool"]` hold the text.
- **Receives:** `agent` (`started` sets `data-s="active"`; `stopped` sets `idle` and the tool text `idle`; `agent_type` becomes the agent text) and `activity` (`started` sets `active` and the tool text to `summary`, else `tool_name`; `failed` sets `failed` with the same text; `finished` sets `idle` and the tool text `idle`; an event with neither `summary` nor `tool_name` blanks the tool text). Events for another `agent_id`, or malformed ones, are ignored.
- **Announcing:** never. It has no `role` or `aria-live` and never writes to `hex-status`; the tool text changes in place.
- **Sends:** nothing.
- **Look:** glyph plus word, so colour is never the only cue; the glyph blinks only without reduced motion and stops after three cycles (under 5 s); forced colours use `CanvasText`.
