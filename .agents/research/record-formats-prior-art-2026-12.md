# Research: Multi-format record handling in ADR and docs-as-code tools

## Metadata

**Date:** 2026-12-09
**Expires:** 2027-06-09
**Status:** current
**Supersedes:** none
**Feeds:** .agents/discussions/pluggable-record-formats.md

## Scope

Neutral evidence survey (no recommendation), gathered for the
pluggable-record-formats discussion. Question: how tools that manage ADRs,
RFCs and specs support several markup formats, user templates, user locations
and a mapping from a record's own status to an internal state model. Several
findings rest on search snippets, not full-page reads. Crate maturity claims
are the authors' own.

## Direct Answer

No surveyed ADR tool is truly multi-format. Each picks one format and fixes
where status lives, and none maps an arbitrary status vocabulary to an
internal state model. The narrow multi-format cases are Structurizr (imports
Markdown and AsciiDoc), the Backstage ADR plugin (a custom-parser hook, for
Markdown layouts only) and adr-tools forks that add AsciiDoc templates.

Evidence per option:

- **Canonical format plus converters.** The adr-tools maintainer's suggested
  AsciiDoc route is a Pandoc conversion, which is one-way publishing. Pandoc
  and CommonMark ASTs drop source detail. No Markdown to AsciiDoc to Markdown
  round-trip test was found, so round-trip loss is an inference.
- **Per-format adapter.** Backstage `setAdrInfoParser` is the closest
  precedent: a pluggable parser returning title, status and date. Rust
  AsciiDoc parsers exist; Rust RST parsers are weak.
- **Metadata outside the body.** MADR moved status into YAML front matter and
  notes that not every parser reads it. Front matter is not native to
  AsciiDoc or RST. No sidecar-file precedent among ADR tools.
- **Native toolchain then annotate HTML.** Asciidoctor auto-ids derive from
  the title and change when it changes; explicit ids are the stable option.

## Key findings

- MADR: status field and YAML front matter decisions.
  [ADR 0008](https://adr.github.io/madr/decisions/0008-add-status-field.html),
  [ADR 0013](https://adr.github.io/madr/decisions/0013-use-yaml-front-matter-for-meta-data.html)
- log4brains: patched MADR 2.1.2 with a `draft` status; status in a body
  bullet, not front matter.
  [template](https://app.unpkg.com/@log4brains/init@1.1.0/files/assets/use-markdown-architectural-decision-records.md)
  (older than 18 months)
- Backstage ADR backend: parses MADR v2/v3 by default; other templates need
  `setAdrInfoParser`.
  [README](https://github.com/backstage/community-plugins/blob/master/workspaces/adr/plugins/adr-backend/README.md)
- Structurizr `!adrs`: imports Markdown and AsciiDoc, custom importer class,
  status Proposed / Accepted / Superseded.
  [DSL docs](https://docs.structurizr.com/dsl/adrs),
  [UI docs](https://docs.structurizr.com/ui/decisions/)
- adr-tools: Markdown only upstream, template edited with sed; AsciiDoc via
  Pandoc or forks. npm `adr` accepts `template.md` or `template.adoc`.
  [adr README](https://unpkg.com/adr@1.5.2/README.md)
- gwleclerc/adr (Go): `templates_dir` in `.adrrc.yml`.
  [pkg.go.dev](https://pkg.go.dev/github.com/gwleclerc/adr)
- Rust ADR tooling: `adrs-core` loads templates from a file; `adrscope`
  parses front matter status.
  [adrs-core](https://docs.rs/adrs-core/0.7.5/src/adrs_core/template.rs.html),
  [adrscope](https://docs.rs/crate/adrscope/0.3.0/source/src/domain/frontmatter.rs)
- Rust AsciiDoc: `asciidoc-parser` 0.29.11 claims 99.5% Asciidoctor coverage,
  1.0 planned; gaps: no UTF-16, `article` doctype only, no extensions.
  `acdc-parser` 0.9.0 also exists.
  [asciidoc-parser](https://docs.rs/crate/asciidoc-parser/0.29.11/source/README.md),
  [acdc-parser](https://docs.rs/acdc-parser/0.9.0/src/acdc_parser/model/section.rs.html)
- Rust RST: `rst_parser` 0.4.2 (pest), `parserst` 0.1.1 (zero stars).
  [rst_parser](https://docs.rs/rst_parser)
- Asciidoctor ids: auto-ids from title with `_` prefix; explicit ids stable;
  collisions unwarned.
  [auto-ids](https://docs.asciidoctor.org/asciidoc/latest/sections/auto-ids/)
- sphinx-needs 7.0 moved status constraints to schema enums;
  `sphinx-adr` has an `adr_statuses` setting.
  [changelog](https://sphinx-needs.readthedocs.io/en/7.0.0/changelog.html),
  [sphinx-adr](https://pypi.org/project/sphinx-adr/)

## Negative

- No documented round-trip test between formats.
- Not covered: docutils id rules, MyST, Docusaurus, Hugo/Jekyll, Quarto,
  Obsidian/Dendron, adr-manager, web annotation anchoring.
- Backstage status source (front matter or body) unverified.

## Leads

- Backstage ADR parser source: exactly what an adapter must return.
- W3C Web Annotation / Hypothesis selectors: comment anchors that survive
  re-rendering.
- Hands-on Pandoc round-trip diff on a sample record.
