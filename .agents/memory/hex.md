# hex — swarm memory

Maintained by the hex skills. Small by contract: pointers, preferences
and active state, not copies. Finished work leaves; its lessons are in
`.agents/memory/hex-archive.md`. Team-shared — commit it.

## Pointers

- Verification: `CLAUDE.md` › "Verification" — `grim build <skill-dir>`
  per changed skill; Python under `nox/` is `task nox:verify` (selective:
  `task nox:test -- <nox-relative paths>`); full sweep
  `task publish -- --dry-run` **and** `task nox:verify`; Rust
  (`crates/`) is `task rust:verify`, parity `task rust:parity`.
- Plan / ADR conventions: `CLAUDE.md` › "Spec / plan / ADR conventions" —
  plans `.agents/plans/`, ADRs `.agents/adrs/` (MADR),
  research `.agents/research/`; hex shipped templates are the
  format.
- Spec home: `.agents/specs/` — ID marker: default (shipped
  `^#{1,6}\s+(C|S)-[0-9]+\b`; no override in Preferences).
- Product knowledge: `.agents/product.md` (indexed from `CLAUDE.md`).
- Key rules: `CLAUDE.md` › "Architecture rules" → `hex/DESIGN.md`
  (binding for the hex bundle).
- Worktrees: default `.agents/worktrees/` (gitignored).
- Discussions home: `.agents/discussions/` (default convention,
  adr_0008 artifact class; owner `/hex-discuss`).
- Constitution: `hex/DESIGN.md` (plans and ADRs gated against it; never
  the frozen copy under `.agents/history/`).

## Preferences

- Models (instantiated for this harness): light → Haiku, standard →
  Sonnet, standard-high → Sonnet at high effort, deep → Opus. The hex
  matrix takes precedence over global
  CLAUDE.md model routing for hex spawns.
- Cross-model adversary: `nox-review` skill (read-only; fires on
  one-way-door/security signals or `--adversary`).
- Limits: max-workers 8, loop rounds 1 (per-run `--loop-rounds`
  overrides).
- Goal loop:
  - issues: on

## Memory

- Active plan: `.agents/plans/plan_hex_web_console_t8_flip_release.md`
  (State: executing; next `/hex-finalize`).
- Active plan: `.agents/plans/plan_hex_web_console_t10_component_set_ii.md`
  (State: review).
- Active plan: `.agents/plans/plan_hex_web_console_t11_diagrams.md`
  (State: review).
- Program plans, not `/hex-execute` targets:
  `.agents/plans/plan_hex_web_console.md` (tracks T1 to T11) and
  `.agents/plans/plan_arcana_overhaul.md` (the lead runs it phase by phase).
- Candidates for the next `/hex-init`, research axes for `Preferences`:
  agent-orchestration competitive landscape; security and compliance;
  Claude Code hooks documentation (handler types, `asyncRewake`); browser
  storage and cookie scoping; process isolation for untrusted parsers.
