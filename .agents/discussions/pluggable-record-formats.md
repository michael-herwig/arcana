# Discussion: Pluggable record formats, templates, locations and state mapping

State: active · Updated: 2026-12-09

## Intent

Owner's ask (2026-12-09): add configuration and a more sophisticated approach
so hex records (ADRs, discussions, plans, research and so forth) are not
limited to well-known-located Markdown. Support AsciiDoc, reStructuredText and
similar formats. Users can supply custom templates, custom locations, and
their own mapping from a record's status to hex state. It must work with the
hex console.

Outcome shape (intake slot 3): goal loop (`/hex-loop`).

## Requirements

- [tentative · human] Records may be authored in markup formats other than Markdown (AsciiDoc, reStructuredText named; "and so forth").
- [tentative · human] Users can supply custom templates per record kind.
- [tentative · human] Users can configure record locations.
- [tentative · human] Users can configure how a record's own status maps to hex state.
- [tentative · human] The hex console keeps working for these records.

## Decisions

- [tentative · agent] Split the work into three layers by cost: (1) locations and templates, (2) state mapping, (3) markup format. Layers 1 and 2 can ship without 3.
- [tentative · agent] Hex owns a format-neutral metadata contract (kind, state, ids, anchors). A format plugs in only "extract metadata, sections and anchors" and "render".
- [tentative · human] Record configuration lives in the `hex.md › Preferences` YAML block as a `records` key per kind (home, format, template, status). Answered in the console on 2026-12-09 (`#q-config-home`, option `preferences`).
- [tentative · human] Status mapping is two-way: several native values read as one hex state, and each hex state names one native value to write. An incomplete map is a lint error. Answered in the console on 2026-12-09 (`#q-state-map`, option `two-way`).
- [tentative · human] RST is the most important non-Markdown format and a real requirement. Answered in the console on 2026-12-09 (`#q-format-scope`, option `other`).

## Assumptions

- [tentative · recon] Markdown is assumed end to end. Five separate header parsers exist: `crates/hex/src/state/plans.rs`, `crates/hex/src/state/discussions.rs`, `crates/hex/src/kb/records.rs`, `crates/hex/src/console/records/detect.rs`, `crates/hex/src/console/render/derive/header.rs`. Unifying them is the first unit of work.
- [tentative · recon] Homes are configurable only through `hex.md › Pointers` (`crates/hex/src/state/homes.rs:271`). Home kinds are fields of the `Homes` struct. Scans and the console watcher accept `.md` only (`crates/hex/src/state/mod.rs:23-35`, `crates/hex/src/console/records/mod.rs:243`).
- [tentative · recon] The console renders with comrak plus `:::` record blocks. Anchor ids derive from Markdown headings and list items (`crates/hex/src/console/render/ids.rs`). Comment anchors use Markdown source offsets (`crates/hex/src/console/comments/mod.rs:724-757`).
- [tentative · recon] No config key exists for format, template path or state mapping. The only config surface is the `hex.md › Preferences` YAML block (ADR 0003, `hex/hex-core/references/config.md`).
- [tentative · recon] `.agents/adrs/adr_0005_archive_fold_back.md:666-672` halts a fold into an RST or AsciiDoc destination. A format change must amend that ADR.
- [tentative · recon] Only AsciiDoc has an actively maintained native Rust parser (`asciidoc-parser` 0.31.2, `acdc-parser` 0.11.0). RST and Org crates are stale and no MyST crate exists. No crate documents source spans or writing back.
- [tentative · recon] No surveyed ADR tool maps an arbitrary status vocabulary. Backstage `setAdrInfoParser` (title, status, date) is the closest adapter precedent.

- [tentative · recon] Hex Markdown records inside a Sphinx tree (Sphinx 9.2.0, myst-parser 5.2.0) render readably, but record blocks degrade silently (label, id and attributes lost), out-of-tree links and Mermaid fences fail `-W` (27 warnings over 4 records), and console anchors are not produced. Publishing in Sphinx needs a small Sphinx extension registering the hex blocks, plus link fixing.
## Open questions

- [open · human] Owner's note on format scope: "maybe we could just use markdown in rst? In that case we would just skip this for now". Is it enough for an RST team to keep hex records as Markdown inside its Sphinx tree (via `myst-parser`)? Or does the loop need a native RST adapter? The hands-on Sphinx check landed; see Assumptions and `.agents/research/record-formats-sphinx-myst-2026-12.md`.

::::choice[What does the RST requirement mean in practice?]{#q-rst-need}
:::option[Publish in Sphinx]{#o-rst-publish value=publish recommended=true effort=S door=two-way}
Recommended because the native RST parsers are stale, and Sphinx already reads Markdown through myst-parser, pending the running check.

- Effect: hex records stay Markdown and appear inside an RST team's Sphinx docs site.
- Pro: no new parser, the console keeps working unchanged.
- Con: the team's existing RST records stay invisible to hex.
- Cost: Sphinx config notes, plus perhaps a directive translation for record blocks.
:::
:::option[Read existing RST]{#o-rst-read value=read effort=L door=two-way}
Hex reads a team's existing `.rst` records, with status from the docinfo field list, and writes new ones in RST.

- Effect: hex manages the RST records a team already has.
- Pro: meets RST teams where their records are.
- Con: needs the format adapter seam plus an RST adapter on a stale parser or a docutils shell-out.
- Cost: seam, adapter, console rendering and comment anchors for RST.
:::
:::option[Both]{#o-rst-both value=both effort=L door=two-way}
Ship Sphinx publishing first, then native RST reading in the same goal loop.

- Effect: new records render in Sphinx now; existing RST records follow.
- Pro: early value with the full requirement still in scope.
- Con: the largest loop, with two delivery paths to verify.
- Cost: both of the above.
:::
::::

## Research

- `.agents/research/record-formats-recon-2026-12.md` — where hex assumes Markdown.
- `.agents/research/record-formats-prior-art-2026-12.md` — multi-format handling in ADR and docs tools.
- `.agents/research/record-formats-rust-parsers-2026-12.md` — Rust parser options per format.
- `.agents/research/record-formats-archaeology-2026-12.md` — this repo's prior decisions.
- `.agents/research/record-formats-sphinx-myst-2026-12.md` — hex Markdown records under Sphinx and myst-parser.
