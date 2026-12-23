# Research: hex Markdown records under Sphinx and myst-parser

## Metadata

**Date:** 2026-12-09
**Expires:** 2027-06-09
**Status:** current
**Supersedes:** none
**Feeds:** .agents/discussions/pluggable-record-formats.md

## Scope

Hands-on check (no recommendation) for the pluggable-record-formats
discussion: can an RST team keep hex's Markdown records inside its Sphinx docs
tree, rendered by `myst-parser`? Sphinx 9.2.0, myst-parser 5.2.0, extensions
`colon_fence`, `deflist`, `fieldlist`, `attrs_block`, `attrs_inline`,
`myst_heading_anchors = 3`. Copied records: the discussion
`.agents/discussions/pluggable-record-formats.md`,
`.agents/adrs/adr_0035_console_diagrams.md`,
`.agents/plans/plan_hex_web_console_t11_diagrams.md`,
`hex/hex-core/references/record-blocks.md`. Not tested:
`sphinxcontrib-mermaid`, fenced `hex-*` leaf directives in isolation,
`hex lint` on translated output.

## Direct Answer

Plain record prose renders well. Record blocks degrade silently.
Headings, `State:` and `Status:` lines, lists, tables, code fences and prose
all render, but as plain text, not structured metadata. `:::choice[..]{#id}`
and `:::option` parse as MyST colon fences and render as nested `<div>`s with
a broken CSS class; label, id and attributes are lost with no warning.
Relative links to records outside the docs tree and Mermaid fences produce
warnings, so `sphinx-build -W` fails.

## Findings

- `-W --keep-going`: 27 warnings, build fails; without `-W` the build
  succeeds with the same 27. Per file: ADR 23, plan 2, record-blocks 2,
  discussion 0.
- Warning kinds: `myst.xref_missing` for every link to a file outside the
  copied set; `Pygments lexer name 'mermaid' is not known
  [misc.highlighting_failure]` (3).
- Header lines become paragraphs, bullets or bold text: readable, not
  metadata.
- Synthetic hex blocks: `::::choice[Which format?]{#fmt}` renders as
  `class="choice[Which docutils"`; label, id and attributes dropped; body
  prose survives; same for `callout` and `compare`.
- Pipe tables render. Mermaid shows as source text.
- Heading anchors are slug-style but not GitHub-identical (apostrophes and
  double hyphens differ). Console anchors such as `step-p1-2` are not
  produced.
- Translation `:::name[label]{#id k=v}` to MyST `:::{name} label` plus
  `:id:` and `:k:` option lines is a line-level rewrite, and colon-count
  nesting matches hex. The translated form fails with
  `Unknown directive type: 'choice' [myst.directive_unknown]`: Sphinx needs a
  directive per hex block (choice, option, callout, compare, matrix,
  interface-change, example).

## Leads

- A small Sphinx extension registering hex block names as admonition-style
  directives.
- A pre-build rewrite doing syntax translation and link fixing together.
