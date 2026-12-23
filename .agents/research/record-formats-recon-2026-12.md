# Research: Where hex assumes Markdown records

## Metadata

**Date:** 2026-12-09
**Expires:** re-run when `crates/hex/src/state/`, `crates/hex/src/kb/` or `crates/hex/src/console/records/` change
**Status:** current
**Supersedes:** none
**Feeds:** .agents/discussions/pluggable-record-formats.md

## Scope

Read-only codebase recon for the pluggable-record-formats discussion: every
place hex assumes records are Markdown files at fixed or pointer-resolved
homes with fixed header syntax. Not opened: `handoff/*`, `gate/*`,
`worktree/planfile.rs` internals; skill prose counts are rough.

## Direct Answer

Markdown is assumed end to end, with no format seam. Homes are configurable
through `hex.md › Pointers` only. At least five independent header parsers
exist. The console is built on comrak's AST and Markdown source offsets.
No config key exists for format, template path or state mapping.

## Findings

### Homes and locations

- `crates/hex/src/state/homes.rs:12-22`: 9 default homes under `.agents/`.
  Overridable only by `hex.md › Pointers` rows (`apply`, `homes.rs:271`) and
  prose conventions (`CONVENTION_RE`, `homes.rs:26-29`). Out-of-project paths
  are refused (`homes.rs:83-94`).
- Home names are fields of the `Homes` struct: a new record kind is a code
  change.
- `crates/hex/src/state/mod.rs:23-35` `md_files`: non-recursive, `.md` only;
  used by `plans.rs:222`, `discussions.rs:141`, `goals.rs:33`.
- `crates/hex/src/console/records/detect.rs:34-60`: record type by home
  prefix; ADRs must start `adr_`, reviews `review_` and end `.md`.

### Header and state parsers (no shared parser)

- Plans, `crates/hex/src/state/plans.rs:18-19,42`: `^- (State|Tier|Next|Updated|Reviewed):` in the first 40 lines; terminal state `done` only.
- Discussions, `crates/hex/src/state/discussions.rs:14-17,124`: `^State:` cut at ` · `; lock also uses git dirty state (`:47-120`).
- Goals, `crates/hex/src/state/goals.rs:15`: `^Source:`, checkbox count under Definition of Done.
- `kb lint`, `crates/hex/src/kb/records.rs:36-47`: ADR `**Status:**` vocabulary, plan `- State:`, research fields `Date, Expires, Status, Supersedes, Feeds`, ADR number from `adr_(\d{4})`.
- Console detect, `crates/hex/src/console/records/detect.rs:12-19,65-130`: spec ids `^#{1,6}\s+(C|S)-[0-9]+`, `State:` regex, type by `## Metadata`, `## Status`, `## Definition of Done`, `## Black-box review` headings.
- Console header, `crates/hex/src/console/render/derive/header.rs:64-122`: Metadata field map (Status, Related, Supersedes, Amends, Superseded By), `One-way door:` line.
- Plan parse/write: `crates/hex/src/plan/parse.rs`, `graph.rs`, `write.rs`.
- MCP `hex_record_check` (`crates/hex/src/mcp/call.rs:324-345`) takes raw `markdown`, typed as `untitled.md`.

### Console rendering and comments

- comrak only (`crates/hex/src/console/render/mod.rs:25`), with
  `block_directive` for `:::name{attrs}` record blocks
  (`render/directive.rs:5,336,696-703`); syntax owned by
  `hex/hex-core/references/record-blocks.md`.
- Anchor ids (`render/ids.rs`): `pipe-<id>`, `step-p1-2`, `c-N`, `s-N`,
  `option-N`, else slug, all from Markdown headings and list items.
- `## Considered Options` drives choice rendering (`render/choice.rs:22,39`).
- Comments (`console/anchor/mod.rs`, `console/comments/mod.rs:724-757`):
  quote resolution by revision, exact text, then fuzzy; offsets are Markdown
  source positions; stable part list at `anchor/parts.rs:1224`.
- File watcher filters on `md` (`console/records/mod.rs:243`).

### Templates

- Seven templates in `hex/hex-init/assets/templates/` (adr, discussion, goal,
  plan, research, review, spec). `/hex-init` copies them only if absent; a
  project's own templates are kept and documented
  (`hex/hex-init/SKILL.md:121-154,257`).
- `crates/hex/src/embedded.rs:40,71` embeds the ADR template. No template
  path setting is read from config.

### Config surface

- `.agents/adrs/adr_0003_configuration_customization_surface.md`: Accepted,
  Option D (`:371`). Single config file `.agents/memory/hex.md`, a fenced
  `yaml` block under `## Preferences` (`hex/hex-core/references/config.md:14-19`).
- Reader `crates/hex/src/config/` (`block.rs`, `vocab.rs`, `resolved.rs`,
  `yaml.rs`); `hex config resolve` / `check` report value, source, line.
  Bad keys fall back to defaults.
- No key for markup format, template path or state mapping.

### Skill prose

- About 24 files under `hex/` name Status, Metadata or State header syntax;
  most in `hex/hex-discuss/SKILL.md` (8), `hex/hex-plan/SKILL.md` (3).
- `:::` record blocks taught in Markdown form across skills.
- Skills write `.agents/<home>/` paths and `.md` names by hand.

## Negative

- No shared header parser: plans, discussions, kb lint, console detect and
  console header are separate regex sets.
- No format abstraction in Rust; ADR 0003 does not mention multi-format.

## Leads

- `crates/hex/src/plan/write.rs` and `plan/parse.rs`: the write path, where a
  format change is hardest.
- `crates/hex/src/console/records/relations.rs`: cross-record link parsing.
- `crates/hex/src/console/diagram/reader/*`, `hex lint`: Markdown fence
  assumptions.
- `crates/hex/tests`, `evals/`: Markdown fixtures.
