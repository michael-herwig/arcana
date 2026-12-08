# Research: grim 0.17.0 dependencies, bundles, versioning, publishing, CI and this repository's dogfood setup

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-nox-bundle-statemap.md` in part (adds: `grim status` writes since 0.15.1; its `grim status --format json` `items[].outputs[]` finding stays valid)
**Feeds:** adr_0008 (C-730 revisit trigger), adr_0011 (CI-pin residual), adr_0013, adr_0021 (verification checklist), plan_arcana_overhaul Phase 0 package 0.6 (CI and publishing), Phase 4 (guards, settings), Phase 7 (`requires`)
**Method:** Two grim tracks, GR3 (dependencies, bundles, versioning, lifecycle) and GR4 (publishing, CI, export, supply chain, repository audit). 12 research workers per track, one synthesis and 8 sceptic passes per track, all against a local checkout at tag v0.17.0 (2026-11-24). The lead then ran a 37-claim premise check and a critic pass over the plan. Repository facts are as committed at da5ee2c and were re-read first-hand when this file was written; later uncommitted work in the checkout is not covered. No web fetches in the grim tracks. Workers ran only read-only local commands (installed grim 0.16.1, for example `grim schema`); no grim command touched a registry.

## Scope

grim 0.17.0 (released 2026-11-24) as it bears on how arcana declares dependencies, builds bundles, versions releases, publishes in CI and consumes its own artifacts. Hooks, settings and mods: `grim-0.17-hooks-settings-mods-2026-11.md`. Kinds and client matrices: `grim-0.17-kinds-and-clients-2026-11.md`.

## Direct answer

- grim 0.16.0 (2026-11-17) gave artifacts a native way to declare dependencies. It is the official replacement for hex-core's 501 undeclared `../hex-core/...` links. It is blocked for arcana's own dogfood, because a relative `requires` is refused from a path source and arcana consumes all 10 hex skills as `./hex/...` path sources.
- Bundles are not pinned. `hex.toml` and `nox.toml` list members as `:latest`, and `publish.toml` sets no `pin = true`. Choose a `:0` float or `pin = true` before 1.0.
- `publish.yml` installs grim v0.11.1, six minors behind. Bump to v0.17.0 before any hook, settings, mod or agent packaging lands.
- `publish.yml:140-145` treats exit 69 as announce-only. Exit 69 also means the registry failed mid-push, so a false-green release is possible. Gate the soft path on `items[].status`.
- Nothing checks `hex/**` before a tag. There is no PR check, no `grim install --locked`, no committed `.gitattributes`. Commit `d5d3636` needed `grim update --force` to resync 50+ drifted files.
- `grim lock` keeps pins since 0.16.0. Only `grim update` moves them. grim verifies digests, never signatures.

## Findings

Labels: **read** = a worker or the lead read the source; **sceptic-confirmed** = an independent sceptic re-read it; **inferred** = from control flow or docs, not run.

### A. Dependencies

1. **Declaration lives in the artifact source, since 0.16.0.** Skill, rule and agent use frontmatter `metadata` keys `grim.requires.<table>.<name>`. Hook, MCP, settings and mod use `[requires.<table>]` (mod kind from 0.17.0). `publish.toml` cannot declare them; its `pin = true` only freezes existing declarations. A bundle TOML has no `requires` key, but its member tables are its dependencies, and `[bundles]` nests. Source: `artifacts.md:746-753`, `src/oci/requires_decl.rs:9-35`, `src/command/publish.rs:487-536`, v0.17.0. Sceptic: partly (see corrections). Read.
2. **Relative requires are refused from path sources.** `resolve_members` with no parent id returns "requires '…' is relative, which a path source cannot resolve; use an absolute reference" (the surfaced text carries the prefix "invalid bundle: "). Source: `src/resolve/graph.rs:637-647`, seed at `:1883`. Sceptic-confirmed and read by the lead. Path-sourced bundle members are refused too (`resolver.rs:1222`), so `hex.toml` cannot be consumed from source. arcana's `grimoire.toml:8-21` declares the hex skills and the `hex-state` rule as `./hex/...` paths (re-read).
3. **Claim grammar on a requires edge.** No tag or `latest` means any non-prerelease version. `2`, `2.1`, `2.1.3` are caret ranges; `0.6` admits >=0.6.0 <0.7.0; `0` admits any 0.x. `1.x`, `v2`, `stable` are literal tags. Two majors of one artifact exit 78; no satisfying release exits 79. hex is at 0.6.0, so `:1` would exit 79; use `:0` or `:0.6`. Source: `src/oci/version_claim.rs:72-205`, `concepts.md:313-321`, `exit_code.rs:46,49`. Sceptic-confirmed, not run.
4. **Version skew.** A consumer below 0.16 silently locks the artifact without its dependencies. The docs tell publishers to put the first dependency-bearing release under a new major (`publishing.md:1042-1060`, `upgrading.md:560-596`; behaviour observed on 0.15.1 by the docs, not re-run). In a 0.x train that rule cannot be followed cleanly. Bundle members on `:latest` cross majors on a bare `grim update`, so a new major does not shield bundle consumers.
5. **Older grim and hook or settings members.** An older grim refuses a whole bundle that has a settings or hook member (exit 65, nothing installed) and exits 78 on a lock that declares one (`stability.md`, 0.15.1 column). On 0.17 with the flags off, those members decline at exit 0 and the skills install. Critic pass, read.

### B. Bundles and versioning

6. **Bundle members are literal references.** A member tag claims no range. A floating member resolves when it first enters a consumer's lock and moves only on that consumer's `grim update`. `grim update <bundle>` keeps the pin of any member whose reference is unchanged. `pin = true` (publish.toml) or `grim release --pin` freezes member digests at release; `grim publish` has no `--pin` flag. Source: `artifacts.md:593-595`, `commands.md:1210-1230`, `release.rs:795-826`. Sceptic-confirmed.
7. **arcana's divergence.** `hex/hex.toml:8-20` lists every member as `./<name>:latest`; `nox/nox.toml:12` does the same; `hex/publish.toml` has no `pin = true` (re-read). Consequences from code: bundle `hex:0.6.0` names no member versions; a prerelease never moves `latest`, so an rc of the suite is not testable through the bundle; members cross majors on `grim update`. grim's own exemplar floats `:0` (`catalog/bundles/grim-essentials.toml:21-23`) and is published without `--pin`. "Prefer `:0`" is inferred from that exemplar.
8. **Release tags.** A stable X.Y.Z writes X.Y.Z first, then X.Y, X, `latest`. A prerelease writes its exact tag only. Non-semver tags write one literal tag. `+build` is dropped. `--cascade` needs full semver (exit 65 otherwise). Source: `release.rs:129-218`. Read.
9. **Floats never move down since 0.16.0.** A 2.3.7 backport after 2.9.0 moves `2.3` only. A post-push re-list since 0.17.0 repairs floats a concurrent lower release left behind (`floats_kept`, `floats_repaired`). Read.
10. **Re-release rules differ by command.** `grim release` refuses an existing exact tag on different content (exit 65 TagExists; `--force` moves it). `grim publish` skips an existing exact tag by default; `--force` is the opposite mode. Channel tags such as `canary` follow the same rule. Read.
11. **Git provenance is stamped by default since 0.14.0.** `org.opencontainers.image.revision` (repo HEAD, `-dirty` if tracked files differ) and `created` (commit date). The same version from a different commit has a different digest and `grim release` refuses it with 65; `grim publish` turns it into a silent no-op, so a content change without a version bump is not published. Source: `publishing.md:845-936`. Read.
12. **Deprecation is authored in source and never blocks.** Skills and agents: under `metadata:`; rules: top-level frontmatter; bundle, MCP and settings TOML: top level. Hook and mod cannot carry `deprecated` or `replaced-by`. A re-release without the keys clears the flag. grim has no yank, unpublish or delete verb. Source: `publishing.md:593-668`, `annotations.rs:96-110,897-995`. Read. `CLAUDE.md` is correct that deprecation lives in the artifact source. The old `ghcr.io/michael-herwig/hex*` repositories are documented as deprecated, but no authored `deprecated:` key exists in this tree. Registry not checked.

### C. Lock, update, status

13. **`grim lock` keeps pins since 0.16.0.** Exceptions: a local-path source re-packs; a pin that disagrees with a new dependency edge, or fails a new claim, is re-resolved; a tagless pin from a 0.15.1-or-older lock resolves once with a warning. `grim update` re-resolves the reference as declared. `:latest` can jump a major, `:1` moves to 1.x.y, `:1.1` stays until 1.1.1 exists. Source: `upgrading.md:758-768`, `commands.md:735-775`, `CHANGELOG.md:150`. Sceptic-confirmed (two tracks).
14. **`--locked` / `GRIM_LOCKED=1` (0.16.0).** Lock-writing commands (add, remove, uninstall, lock, update, declared export forms, TUI actions) refuse a stale lock with exit 65 (`stale-lock`) and a missing lock with 79 (`no-lock`). `install` already refused a stale lock. It checks `declaration_hash` only (`commands.md:34-56`), so `git diff --exit-code` alone misses untracked files. Read.
15. **`grim status` is not read-only.** It adopts an install record only when it can prove the files match the lock's rendered pin (`commands.md:1547-1580`, 0.15.1/0.16.0). `status --check` exits 0 whatever it finds (`team-ci.md:135-145`). None of status, update or install has `--dry-run`. A guard or CLI must not call `grim status` as a probe; a CI gate should use `GRIM_LOCKED=1 grim install`. Read.

### D. Install layout and this repository's dogfood

16. **Skills install verbatim as `<client skills root>/<binding name>`.** grim never rewrites or lints body links. Re-rendered: SKILL.md frontmatter when it carries vendor-namespaced keys (any `claude.*` key makes grim strip those keys for other clients, so `claude.disable-model-invocation` on hex-core and hex-init is lost there), and `name` on `--name` rename. Render layout is "not a contract" (`stability.md:632-652`). So the 501 sibling links hold today but are uncontracted; the suite must check link integrity itself and never hard-code `.claude/skills`. Untested: sibling links inside a plugin cache.
17. **Committed renders without safeguards.** The docs support committing rendered copies only if the render equals the locked pin, with `text eol=lf` for Windows checkouts and a CI `grim install` (`guides/shared-skills.md:144-157`). arcana tracks 96 `.claude` files (re-read), has no committed `.gitattributes` (re-read) and no `install`, `lock` or `--locked` step in CI or taskfiles. Commit `d5d3636` needed `grim update --force` for 50+ drifted files. 6 of 10 rendered SKILL.md files differ from source (hex-architect, hex-execute, hex-plan and hex-review are byte-identical; an earlier count of 7 contradicted its own list). Read.
18. **A stale hand-copied global rule.** The user-level copy of `hex-state.md` has no grim record (global state empty; the global grimoire.toml declares no rules). It lacks the "In a hex project" qualifier and the "Outside a hex project" line, so it tells every project to write retro entries. grim's shadow warning fires only from project to global and only when a record exists (`installer.rs:650-696`). No grim verb reports this copy; delete it or sync it by diff. Read by the lead.
19. **The three installed grim skills predate 0.15.** They say five kinds (now eight), teach rule support directories (removed 0.16.0, BREAKING), say "lock refreshes" and miss qoder, `requires` and export. Fix: grim 0.17.0, then `grim update` (`grim lock` will not move pins). Sceptic-confirmed (two workers diffed against upstream).

### E. Publishing and CI

20. **CI pins grim v0.11.1.** `publish.yml:33-35`: setup action pinned by SHA to v1.2.0 (latest is v1.3.0, 2026-07-26), `version: v0.11.1` (re-read). `publish.toml` is `deny_unknown_fields` (`publish.rs:548`), so an older grim exits 65 on newer tables. Minimums: `[hooks.*]` 0.15.0, `[settings.*]` 0.16.0, `[mods.*]` 0.17.0, `[metadata]` and `[support]` 0.14.0, per-entry `announce = false` 0.14.2. Sceptic-confirmed. grim moved six minors in 124 days (0.11.1 on 2026-07-23 to 0.17.0 on 2026-11-24). An older grim can silently drop `[[hook]]`/`[[mod]]` lock rows and dependencies on `lock`, `update` or `add` (`stability.md:946-1039`): pin one grim version across every machine and CI.
21. **Exit 69 is ambiguous.** grim publish exits 69 when the announce step (git, API, fork) fails after a successful push, and when the registry is unreachable mid-batch (`publish.rs:1310-1319,1375-1386`, `error.rs:381-387,584,616`). Announce misconfiguration exits 64. A fail-fast batch leaves earlier entries pushed and the failed row `status: "failed"`. `publish.yml:140-145` soft-warns on any 69 (re-read). Read items' `items[].status` before soft-passing. Sceptic: partly (announce-only is real, not the only meaning).
22. **No machine check on hex before a tag.** `nox-ci.yml` path filters exclude `hex/**`; grim-dependent tests are `skipif(grim missing)`; the dispatch dry-run builds no `nox.pyz`. The documented PR check: `on: pull_request` (never `pull_request_target`), no `paths:` filter, no registry secrets, `grim build` per artifact, `grim publish --dry-run` (`hosting-a-marketplace.md:723-745`, `publishing.md:1540`). grim's own `publish-catalog.yml:154-166` runs a dry run before the real push. A dry run makes no overwrite-guard read, so it cannot predict a tag-exists refusal. Inferred: hook, mod and settings content is validated at that entry's turn, so a bad hook could leave skills already pushed.
23. **Release-config drift in arcana.** Both `publish.toml` files carry `version = "0.6.0"` (re-read for hex), bumped by hand each release, while `release.taskfile.yml:3-7` says no version file exists. `publish.yml` passes `--version "$GITHUB_REF_NAME"`, which overrides it, so one `v*` tag releases hex and nox together. The canary comment (`publish.yml:104-110`) is wrong: since 0.9.0 a channel tag skip-exists and needs `--force`. `publish.yml:12-14` concurrency is per tag, while grim's docs ask for one release at a time per repository (`commands.md:4561`; tags have no compare-and-set). Read.
24. **Index announce.** Auto-merge needs five conditions, including an anonymous tag list (the GHCR package must be public) and namespace equal to the author login. One kind may claim a name per namespace. `announce = false` keeps members out of the index. arcana fans the root README out to every entry (`hex/publish.toml:17-20`); `hex.toml:2` is 1,045 characters against a "one line" rule; hex-core is announced. Source: `package-index.md:257-290,521-550`. None is a hard error.

### F. Export and supply chain

25. **Export carries skills, agents and MCP only.** Rules, hooks and settings are dropped for every client; agents survive only for claude, droid, junie and qoder; a mod is emitted for `claude` only. Source: `src/export/family.rs:162-205`, `commands.md:3398-3443`. Sceptic-confirmed. The plugin version is `<base>+<12-hex>`, a hash of the rendered tree, so a grim upgrade alone can move it. A plugin consumer loses the always-on `hex-state` rule and every guard.
26. **`.claude-plugin` refusal (0.17.0).** A skill whose root carries a `.claude-plugin` entry no longer builds, releases, publishes or installs (exit 65, reason `skill-plugin-manifest`) unless `.grimignore` lists it; `--force` does not lift it. Neither this nor the 0.16 support-directory refusal hits arcana today (workers found no such entry). Sceptic-confirmed.
27. **Supply chain: integrity, not authenticity.** `SECURITY.md:34-41`: SHA-256 against the locked digest; "There is no cosign, notation, or sigstore verification of registry content anywhere in the codebase." The committed lock is the only trust anchor. grim's own binary is signed from 0.16.1 (ocx Sigstore, SBOM, GitHub attestations); catalog artifacts are unsigned. Sceptic-confirmed.

## Sceptic corrections

| Claim as first stated | What is true | Source |
|---|---|---|
| Dependencies cannot be declared in bundle TOML | A bundle's member tables (including nested `[bundles]`) are its dependencies. Only publish.toml cannot declare them. | requires-in-source-only sceptic, `artifacts.md:600-607` |
| grim rewrites nothing in a skill / install layout is a contract | Only SKILL.md frontmatter (vendor keys) and `name` on rename are rewritten; layout is explicitly not a contract; some clients share `$HOME/.agents/skills`. | layout sceptic |
| `grim lock` keeps every pin | Exceptions: new claim the pin fails, local path sources, disagreement with a new dependency edge, tagless 0.15.1 pins. `status` writes only records it proves by render match. | lock sceptics, `commands.md:735-775` |
| Hooks arm on 4 of 18 clients | 19 matrix rows (`clients.md:51-71`); Claude arms at both scopes, Codex, Copilot and Qoder at global scope only (Qoder never seen firing); Windows only Claude. | hooks-reach sceptics; the 18 in the GR4 digest is a counting slip |
| Exit 69 means announce-only | It also means the registry failed mid-batch. Announce misconfiguration is 64. | exit-69 sceptic |
| "Pin setup-grimoire to v0.11.1" (`plan0011-tooling.md:131`) | The action has v1.x tags; `v0.11.1` is the separate `version:` input for the grim CLI. `publish.yml` pins the action at v1.2.0 and the CLI at v0.11.1. | premise check; GR4 |
| Hook half of `rule-artifacts-grim.md` still holds | Obsolete since 0.15.0; "two gates" is now three (flag, consent, capability), and support directories went in 0.16.0. Rule half holds (Antigravity and Qoder now accept rules). | GR3/GR4 re-verification |

## Open items

- Does an absolute `requires` plus a direct path declaration avoid any registry fetch in arcana's lock? Read `graph.rs` direct-wins handling or test in a throwaway project.
- Partial publish after a bad hook: inferred from control flow. Test with a 0.17.0 dry run of a deliberately broken hook.
- Does the committed render equal a fresh render now? Answer in a scratch clone with `grim install`.
- Registry state of the old `hex*` repositories and the `arcana/*` tags (read-only registry listing).
- Does `nox.pyz` (gitignored, inside the skill directory) get packed? Read the default ignore list at `artifacts.md:286-358`.
- Upgrading from 0.16.1 (local) and 0.11.1 (CI) to 0.17.0 asks hook consent again once per workspace.

## Sources

- grimoire repository at tag v0.17.0 (2026-11-24): https://github.com/grimoire-rs/grimoire/tree/v0.17.0: `CHANGELOG.md`, `SECURITY.md`, `src/` files named above, and `docs/src/content/docs/` pages named above
- https://github.com/grimoire-rs/setup-grimoire (tags v1.0.0 to v1.3.0)
- This repository: `.github/workflows/publish.yml`, `.github/workflows/nox-ci.yml`, `grimoire.toml`, `grimoire.lock`, `hex/hex.toml`, `hex/publish.toml`, `nox/nox.toml`, `nox/publish.toml`, `taskfiles/release.taskfile.yml`, `CLAUDE.md`, `.agents/research/rule-artifacts-grim.md`, `.agents/research/plan0011-tooling.md`, `.agents/research/discuss-nox-bundle-statemap.md`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B)
- Workflow evidence for tracks GR3 and GR4, the plan ledger "GR grim 0.17.0", the premise check and the critic pass (plan Appendix A)
