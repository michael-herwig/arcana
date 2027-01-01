# arcana

Personal grimoire — AI skills, rules & agents, published with `grim`.

Product knowledge: [.agents/product.md](.agents/product.md) — what this
is, users, related repos, research keywords, comparable tools.

## Verification

Test tiers. **Light** (dev, pull request, push to main): fmt, clippy, unit
and integration tests on Linux, `task web:check`, browser specs in one
browser (`task web:test:container:light`, `task console:e2e:light`, the gate
suite in Chromium), no screenshot comparison. **Release**: the light tier,
plus `task nox:release-gate` (no harness). **Weekly** (Monday cron plus
`workflow_dispatch`: `weekly.yml`, `rust-ci.yml`, `diagram-ci.yml`): every
browser project, screenshot baselines, axe, the console timing and
eight-target size reports, the macOS and Windows Rust legs, the diagram fuzz
target and the advisory DB. **Manual only**: nox harness integration
(`nox doctor` against real CLIs via the `doctor` job in `nox-ci.yml`,
`task nox:test:contract`, `task nox:manual:matrix`); never scheduled, never
in a gate or a release.

Run `grim build <skill-dir>` for every changed skill/rule before considering
a change complete (validates + packs, no push; exit 65 on validation
failure).

Rust (`crates/`): `task rust:verify` (fmt, clippy, clippy ratchet, nextest,
deny, shear, suppressions ceiling, status parity, `dist plan`). Needs
cargo-nextest, cargo-deny, cargo-shear, dist, jq, and uv or pytest. The gate
tests refuse a temp dir inside a git work tree and fail when the disk is
busy: run them with `TMPDIR` set to a new directory under `/dev/shm`.

Web assets (`crates/hex-ui`): `task web:verify` (check, asset and
contract drift, every Playwright project in the pinned image: the weekly
tier; needs docker and a Rust toolchain); fast path `task web:check`, light
browser run `task web:test:container:light`.

Python (`nox/`): `task nox:verify`; selective:
`task nox:test -- <paths relative to nox/>` — the include runs with
`dir: ./nox`, so repo-root paths miss.

Hex bundle: `task hex:verify` (`grim build` per artifact, dry-run publish,
pytest against the binary, `kb lint`, link check; CI runs the
same task).

Full sweep: `task publish -- --dry-run` (all bundles), `task nox:verify` and
`task rust:verify`.

Build budget for parallel or unattended runs: one cargo command per track,
`CARGO_PROFILE_DEV_DEBUG=0` in worktrees, and a wait while `avg10` in
`/proc/pressure/io` is above 30. Check `df -h .` and `du -sh target` before a
long run, because `target/` of the main checkout alone reaches 80 GB.

Installed skills: `.claude/` holds tracked copies of `hex/`. After a change
under `hex/`, run `grim update <changed skills>` (`grim install` reports them
unchanged) and commit `.claude/` with `grimoire.lock` on its own.

Searches: exit 1 from `grep` means no match. Write `grep … || true` where no
match is a valid answer, so that it does not count as a failed call.

## Publishing

- **Namespace: every published artifact lives under
  `ghcr.io/michael-herwig/arcana/<name>`** — bundles and their member
  skills/rules/agents alike, flat under `arcana`. A new `publish.toml`
  sets `repository_prefix = "michael-herwig/arcana"`; docs and
  `grim add` snippets use the same path. The flat pre-0.1.1 repos
  (`ghcr.io/michael-herwig/hex*`) are deprecated, not deleted.
- `deprecated` / `replaced-by` are authored in the artifact source
  (SKILL.md `metadata:`, bundle TOML top level), never in `publish.toml` —
  a re-release without them clears the flag.

## Spec / plan / ADR conventions

- Plans live in `.agents/plans/`, ADRs in `.agents/adrs/`
  (MADR-based), research in `.agents/research/` (entry point
  `INDEX.md`; a refresh is a new dated file). Records cited by line are
  edited line-neutrally. `ocx package exec ocx.sh/arcana/hex:0.7.3 -- hex kb lint`
  checks ADR status, plan State, research headers and the index.
- Specs live in `.agents/specs/` — the fold-back target for
  `/hex-review`'s Fold-Back phase; ID marker is the shipped default (see
  `.agents/memory/hex.md` › Pointers).
- Formats follow the hex shipped templates
  (`hex/hex-init/assets/templates/`).

## Architecture rules

- `hex/DESIGN.md` is binding for the hex bundle: single-source contracts
  (link, never copy — `loop.md` owns the Review-Fix Loop), thin
  `SKILL.md` dispatchers + per-tier phase files, capability classes never
  literal model names in shipped files.
- Constitution: `hex/DESIGN.md`, current state, at most 5,000 words (plans
  and ADRs are gated against it). A rule changes with its ADR or dated owner
  override in the same change; no rounds are appended. Old
  `DESIGN.md:NNN` citations resolve in the frozen
  `.agents/history/hex-design-2026-11.md`, which no gate reads.

<!-- hex:start -->
Swarm memory: `.agents/memory/hex.md` (search upward; skill-managed).
Commands: `/hex-init`, `/hex-discuss`, `/hex-loop`, `/hex-plan`, `/hex-execute`, `/hex-review`, `/hex-architect`, `/hex-finalize`.
<!-- hex:end -->
