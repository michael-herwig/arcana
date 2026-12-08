# hex-record-header

The record's title, type and status pills, date, breadcrumb and readouts.

- **Markup (server-rendered):** a `nav[aria-label="Breadcrumb"]` whose last item carries `aria-current="page"`; a heading with the title; a type chip and a `hex-pill` status; `Updated` or `Date` text; a `dl` of readouts, each `dd` marked `data-readout` with `merged`, `active`, `failed`, `needs-you` or `elapsed`. The `needs-you` readout holds a link to the inbox. The heading level follows the page: the record page renders it as the page's one `h1`; the gallery example uses `h4` so the gallery keeps the shell's `h1`.
- **Header strip (ADR page):** a `div.strip` sibling right after the element, server-rendered and never patched by it: a `Needs you: <n>` chip linking to `#decisions` (only while a decision is open), a Contents button (`data-act="contents.open"`), Provisional and door chips, one chip per relation, a `Comments · <n> open` link to `#comments`, the `Amended <date>` pill, a closed `details.note` for the status note, and a `p.banner[role=note]` "Superseded by <record>" when `**Superseded By:**` names a successor. Chips wrap, every control is at least 24px high, and the banner is told apart by its border and its words, not by colour alone.
- **Attributes:** `data-path` (the record path; `plan.state` events for other paths are ignored).
- **Receives:** `plan.state`. Counts steps (pipelines when the payload has no steps): `merged` and `done` fill merged; `active`, `running`, `executing`, `reviewing` fill active; `failed` fills failed. Only `textContent` is patched; unknown or malformed payloads are ignored.
- **Receives:** `decision` through the shared counter in `core/needs.ts`, the same one the status bar shows: needs-you counts the session's open and proceeded decisions, written into the link as `1 needs you`, `N need you` or `Nothing needs you` at 0. The server renders the first value; a blocked step never counts.
- **Elapsed is static:** the server writes it and it is never ticked, so there is nothing that moves without a pause control.
- **Sends:** nothing. Not a live region: readout changes are never announced.
- **Look:** a two-column grid that stacks under 980px; the link is at least 24px high; forced colours use `CanvasText` borders.
