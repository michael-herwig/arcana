# Diagram samples: Mermaid in the console's look

Fourteen SVG files: the seven release 1 diagram types of `adr_0035`
C-3502 (flowchart, activity pattern, C4-style flowchart, sequence, state,
class, ER), each in the light and the dark scheme. Mermaid 12.4.1 drew
them inside a sandboxed frame during the diagram frame spike of
2026-12-06 (`.agents/research/hex-console-diagram-frame-spike-2026-12.md`).
The sources are the `note` fixtures in
`crates/hex/tests/fixtures/diagrams/note/`.

Each file is self-contained so it opens alone in a browser: it carries a
copy of the console token block of `crates/hex-ui/css/tokens.css` with
`color-scheme` fixed to its scheme. The console itself never copies token
values by hand: the frame document is generated from the token source.

## How the look is made

Mermaid is initialised with:

| Setting | Value |
|---|---|
| `theme` | `base` |
| `securityLevel` | `strict` |
| `themeVariables.fontFamily` | the console's `--font-mono` stack |
| `themeVariables.fontSize` | `13px` (`--fs-1`) |
| `themeCSS` | rules that name only `var(--token)` values, no colour literal |

Mermaid's own colour variables (`primaryColor`, `lineColor` and the rest)
are not used: most of them reject `var()` because Mermaid derives other
colours from them. Colour comes from `themeCSS` alone. Mermaid's own default
rules and paint attributes stay in the SVG, and `themeCSS` overrides every
painted value the supported types use, except the class-diagram note, which
Mermaid paints with inline `!important` styles.

Tokens the theme uses: `--panel` (node fill, edge-label chip), `--edge`
(node and edge strokes, arrowheads, lifelines), `--ink` (labels),
`--ink-2` (edge labels, group titles, thick edges, frame labels),
`--ink-3` (class and ER key text), `--sunk` and `--line-2` (groups,
subgraphs, swimlanes, sequence frames, dashed), `--panel-2`
(activations), `--brass` and `--brass-wash` (`:::human`, with the text
chip "human"), `--cyan` and `--cyan-wash` (`:::agent`, chip "agent").

Light and dark switch by one `theme` message that sets `data-theme` on
the frame document; Mermaid does not draw again.

## What the theme cannot match

- The console's hex-cut 14 px chamfer on process nodes: Mermaid draws its
  own shapes and corner radii.
- Geometry Mermaid fixes in script: node padding, text measurement,
  arrowhead size, some stroke widths set as inline styles.
- Mermaid's default "neo" look keeps its gradient definitions in the SVG;
  the theme only switches their effect off.
- Under forced colours one node stroke stayed a Mermaid colour.
- Font fallback differs between browsers, so the files are not
  pixel-identical across engines.
