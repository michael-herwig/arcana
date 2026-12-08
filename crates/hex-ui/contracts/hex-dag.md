# hex-dag

A plan graph laid out by the server: grid-placed nodes, an SVG edge layer and a legend.

**Markup.** An ordered list of node links in topological order, each `<a href data-id data-col data-row data-s>` holding the id, the title, a visually hidden comma, an empty `.glyph` carrying the state and a `.tag` ("critical path", `hidden` unless critical). `data-col` and `data-row` are integers; the element places each list item through the CSSOM, so no inline style is needed. A sibling `svg[aria-hidden]` uses the same grid units as its `viewBox`; each edge is a `path[data-from][data-to][data-s]` with `data-s` one of `done`, `feed`, `wait`, `block`, and `data-critical` on the critical path. Last comes a legend list. Without script the list reads in topological order and the edge layer is hidden.

**States.** Nodes: pending, active, merged, failed, parked (hatched border), and selected (`aria-current="true"`, set from `focus` and by following a node link). Each state shows a glyph and its word. Edge kinds differ by dash pattern, not colour: done solid, feed long dashes, wait dots, block dash-dot. The critical path is marked by a thicker stroke and the text label on its nodes.

**Edge rule.** An edge from a failed node is `block`. From a merged node it is `feed` into an active node, `wait` into a pending or parked one, otherwise `done`. Any other source gives `wait`.

**Keys.** With focus inside the graph: `j` and `k` move to the next or previous node in list order, `Enter` follows the focused node's link. Registered with `bindKeys`, so the `?` sheet lists them; they obey the shortcuts preference.

**Events received.** `plan.state` for this plan (`plan` attribute, else the enclosing `data-path`): `pipelines` patches node and glyph `data-s`, `critical_path` patches `data-critical` and the tag, and every edge `data-s` is recomputed from its two ends. `steps` gives each step's agent, and `activity` events (with a `step`) give the tool it runs: a node shows `agent · tool` per step of its pipeline (the step id before its dot), joined by `, `, in its `.agent` badge, hidden when empty; a finished tool clears, a failed one reads "(failed)" until the agent leaves. Nothing is sent.

**Lifecycle.** The `plan.state` subscription, the `hashchange` listener and the key bindings are made when the element connects and released when it disconnects, so a removed graph stops patching and stops being a key target; a morph move re-arms them. `data-ready` is set once the nodes are placed and the element is live; tests wait on it.

**Motion.** `data-live` is set on load and on each patch and cleared after 4 s. The active node's glow and the feed edge's flow run only while it is set and never under `prefers-reduced-motion: reduce`.

**Forced colours.** Nodes have a real border (3px when selected, 2px dashed when parked, so a selected parked node is still told apart) and edge strokes use `CanvasText`. Each node link is at least `--hit` tall.
