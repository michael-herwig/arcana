# Research: Rust parsing options for AsciiDoc, RST, MyST and Org

## Metadata

**Date:** 2026-12-09
**Expires:** 2027-03-09
**Status:** current
**Supersedes:** none
**Feeds:** .agents/discussions/pluggable-record-formats.md

## Scope

Neutral ecosystem survey (no recommendation) for the pluggable-record-formats
discussion. Question: for one static Rust binary that reads metadata and
sections with stable anchors, renders HTML with those anchors, and lets an
agent edit the file, what routes exist per markup language. Footprint and
licence data for shelling out were not fetched; those lines are unverified
background.

## Direct Answer

Only AsciiDoc and CommonMark/GFM have an actively maintained native Rust
path. RST and Org crates exist but are stale. No MyST crate was found. Pandoc
and the reference toolchains cover every format at the cost of an external
install. No Rust parser crate found documents round-trip serialization back
to source, and the AsciiDoc READMEs say nothing on source spans or id
generation.

## Key findings

### Native crates

- AsciiDoc `asciidoc-parser` 0.31.2 (2026-09-13), 75,633 downloads, modelled
  on Asciidoctor, built-in HTML5 (unsanitized). Unsupported: non-`article`
  doctypes, setext headings, extensions, other back ends.
  [crates.io](https://crates.io/api/v1/crates/asciidoc-parser),
  [README](https://docs.rs/crate/asciidoc-parser/latest/source/README.md)
- AsciiDoc `acdc-parser` 0.11.0 (2026-10-10), 7,175 downloads, PEG parser
  after the draft AsciiDoc spec; diverges from Asciidoctor in places.
  [README](https://docs.rs/crate/acdc-parser/0.9.0/source/README.md)
- RST `rst_parser` 0.4.2 (2025-04-13), 132,492 downloads, pest-based,
  docutils-like tree; spec coverage undocumented.
  [docs](https://docs.rs/rst_parser). `parserst` 0.1.1: "correctness over
  full parity".
- Org `orgize` 0.9.0; 0.10 alphas stopped 2024-06-11 (older than 18 months).
  [crates.io](https://crates.io/api/v1/crates/orgize)
- MyST: no Rust implementation; reference is Python `myst-parser`.
- CommonMark/GFM `comrak` 1.4.0 (2026-12-09), 11.8M downloads.
  [crates.io](https://crates.io/api/v1/crates/comrak)

### Shell-out and interchange

- asciidoctor (Ruby or Node), docutils (Python), pandoc (Haskell, GPL): any
  of them breaks the single-static-binary property. Unverified background.
- `pandoc_ast` 0.8.6 (2024-01-03, older than 18 months) serializes pandoc
  JSON; pandoc `auto_identifiers` drive heading ids.
  [crates.io](https://crates.io/api/v1/crates/pandoc_ast),
  [manual](https://pandoc.org/MANUAL.html)

### Tree-sitter

- AsciiDoc community grammars only, one self-described incomplete; RST
  0.1.0 (2022, "under development"); Org 1.3.3 (2022); Markdown
  `tree-sitter-md` mature.
  [tree-sitter-asciidoc](https://lib.rs/crates/tree-sitter-asciidoc),
  [tree-sitter-rst](https://github.com/SilverRainZ/tree-sitter-rst)

### Metadata and default anchor ids

- AsciiDoc: header attributes (`:status:`); auto-id lowercase, `_` prefix,
  separators to `_`, numeric suffix; `idprefix`, `idseparator` configurable.
  [auto-ids](https://docs.asciidoctor.org/asciidoc/latest/sections/auto-ids/)
- RST: a leading field list becomes docinfo (Status is a registered field);
  reference names lowercased, whitespace normalized.
  [spec](https://docutils.sourceforge.io/docs/ref/rst/restructuredtext.html)
- MyST: YAML front matter; slugs only with `myst_heading_anchors`, GitHub
  style by default.
  [slugs](https://myst-parser.readthedocs.io/en/latest/apidocs/myst_parser/myst_parser.slugs.html)
- Org: `#+KEY:` lines and property drawers; `CUSTOM_ID` is the stable
  anchor. [manual](https://orgmode.org/manual/Internal-Links.html)

## Negative

- `asciidoc-parser` README silent on spans, ids and round-trip.
- Pandoc per-format id rules and shell-out footprint not fetched.
- `orgize` dates conflict between docs.rs and crates.io; crates.io trusted.

## Leads

- `asciidoc-parser` and `acdc-parser` rustdoc: span types and section-id
  generation. This decides whether console comments can anchor.
- docutils `nodes.make_id`: exact RST id algorithm.
