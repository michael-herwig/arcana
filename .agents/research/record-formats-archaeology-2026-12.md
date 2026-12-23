# Research: Repo history of record formats, templates and locations

## Metadata

**Date:** 2026-12-09
**Expires:** re-run when an ADR on record formats, templates or the config surface lands
**Status:** current
**Supersedes:** none
**Feeds:** .agents/discussions/pluggable-record-formats.md

## Scope

Read-only repo archaeology for the pluggable-record-formats discussion:
prior decisions, reversals and constitution constraints on record formats,
templates, locations and state vocabularies. Retro JSON was searched by
filename and keyword only.

## Direct Answer

No ADR, plan or discussion has decided user templates, status mapping or
non-Markdown records. The one prior touch, ADR 0005, refuses non-Markdown
destinations rather than adapting to them. "Markdown only, no engine" is
cited as a premise in several ADRs.

## Findings

- `.agents/adrs/adr_0003_configuration_customization_surface.md`: config is
  `hex.md › Preferences` plus forkable workflow files; Option E (overrides on
  shipped tier files) rejected (`:346`); no record-format or template field
  (`:47`, `:66`). Shipped as `hex/hex-core/references/config.md`. A forkable
  `schema.yaml` alternative from the OpenSpec comparison is at `:141`.
- `hex/hex-init/SKILL.md:121,151-154`: templates copied only when absent; a
  project's own templates are kept and documented. The `hex.md` Pointers row
  says "hex shipped templates are the format" (`.agents/memory/hex.md:6-16`).
- `.agents/adrs/adr_0005_archive_fold_back.md:255-262`: a parallel Markdown
  spec tree for an RST/Sphinx shop rejected (second source of truth). Lines
  `:666-672`: a non-fold-compatible destination (RST, AsciiDoc) halts the fold
  with `not folded — destination format not fold-compatible` (S-412, `:1251`).
- `.agents/research/plan-schema-evolution.md:11,80` and
  `.agents/adrs/adr_0004_cross_repo_federation.md:1364,1450`: the work
  package status vocabulary is held at four values, no schema-version marker.
- `.agents/adrs/adr_0024_records_regime.md:28-48`: pain from ADR Status drift
  (0012 to 0017 said Proposed while binding) and research with no lifecycle.
- "Markdown only, no engine" premise: `adr_0007:264`, `adr_0022:19`,
  `.agents/plans/plan_hex_loop.md:552`, `adr_0013:1257`.
- No revert found; `git log -S asciidoc` finds no support attempt.

## Constitution constraints (`hex/DESIGN.md`)

- `:39-48`: thin dispatchers; single-source contracts in
  `hex/hex-core/references/`.
- `:25`: at most 5,000 words. `:498-504,542`: instruction budgets via
  `hex kb lint --strict-budgets`; SKILL.md at most 500 lines and 5,000 tokens.
- `:206`: `State: handed-off → loop` is a fixed header. `:226`: plan State is
  `planning → plan-approved → executing → review → done`.
- `:32-39,145-156` ("destination is the user's choice") sits in tension with
  the fixed vocabularies and "shipped templates are the format".

## Retro

- `.agents/retro/ledger/hex-core-gate-evidence-home.json`: F-005, gate
  evidence has no agreed durable home (a location ambiguity). No template or
  format pain found.

## Leads

- `hex/hex-core/references/archive.md`: fold-compatibility grammar a format
  change must amend.
- `.agents/research/openspec-framework-analysis.md:786`: forkable schema
  precedent.
