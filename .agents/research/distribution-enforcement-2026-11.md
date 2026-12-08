# Research: distribution, versioning and enforcement of an agent skill suite

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-nox-bundle-priorart.md` (in part: its open lead on Codex's path-only trust key is answered below; its config-layer findings stand)
**Feeds:** adr_0008 (decision 7, C-730 revisit), a future ADR on hook provisioning, plan_arcana_overhaul (release and CI phases)
**Method:** Track E5. The lead planned 9 workers; 4 hit the concurrent-subagent limit and were not rerun, so the lead did the repo, CI and grim-docs work itself and read grim docs and source (no grim command beyond help, schema and context was run). The grim facts were then checked by the five-track grim pass (107 agents, sceptic-checked, local checkout at tag v0.17.0). The E5 claims went through the 37-sceptic premise check and a three-critic pass. This file's author re-read five repo facts first-hand on 2026-11-27 (marked "re-read").

## Scope

How the arcana bundles (hex, nox) reach users, how versions and release are controlled, and what can be enforced mechanically instead of by prose. Covers: grim 0.15 to 0.17 artifact kinds (`hook`, `settings`, `mod`, plugin export), Claude Code hooks and permissions, other clients' hooks, this repo's CI and release chain, the dogfood loop, signing and supply-chain incidents, and the wider skill-distribution ecosystem. Out of scope: skill content quality (authoring-guidance file), nox pin mechanics (nox pins file).

## Direct answer

1. The adr_0008 C-730 revisit trigger has fired. grim shipped `hook` (0.15.0, 2026-10-23), `settings` (0.16.0, 2026-11-17) and `mod` (0.17.0, 2026-11-24). All three are experimental.
2. The premise "enforcement would be Claude-only" is confirmed. Only Claude Code arms hooks at project scope. Codex, Copilot CLI and Qoder arm at global scope only. The other 15 targets decline.
3. Hooks are not a security boundary. grim says so itself, and a gatekeeper fails open on crash or timeout. A hook catches mistakes; it guarantees nothing.
4. Best hook candidate: a guard on commits while the `backup/<branch>-pre-finalize` ref is armed, because its state is a git ref. Text-match bans (`git add -A`, push) are evadable.
5. Guards must ship at settings level or in agent frontmatter, not in skill frontmatter. Skill-frontmatter hooks are not documented to cover sub-agent tool calls.
6. Plugin export drops rules, hooks and settings and renames slash commands to `/<plugin>:<skill>`. A plugin channel loses `hex-state`.
7. Biggest cheap gain is not enforcement: a `hex/` pull request runs no CI, and `publish.yml` pins grim v0.11.1 against local 0.16.1 and upstream 0.17.0.
8. Nothing in the chain is signed. grim verifies digests only. No mainstream client verifies OCI signatures.

## Findings

Labels: first-hand (lead or author read the source or docs), re-read (author re-checked the repo on 2026-11-27), sceptic-checked (premise check or grim pass), single source, unverified.

### A. grim kinds and what they can enforce

- **A1. `hook` kind.** Experimental since grim 0.15.0 (2026-10-23). Gates: `[options.experimental] hooks = true` (config only), workspace consent at `$GRIM_HOME/consent/<key>.json` (project scope, keyed by path, so each worktree consents separately; global scope always consented), client capability. 0.17.0 moved the consent record (breaking). Without a terminal nothing arms and the exit code is 0; CI uses `--trust-workspace`. Source: grimoire `CHANGELOG.md`, `hooks.md:15-18`, `hook-spec.md`. First-hand; grim pass sceptic-checked.
- **A2. Spec quote.** "Hooks are workflow automation, not a policy control... For enforcement, use your client's managed settings." (`hooks.md:15-18`). grim's threat model: "tamper-evidence, not tamper-resistance". First-hand.
- **A3. Contract.** The client runs `grim-hook <client> <event> <root>`. Canonical events: PreToolUse, PostToolUse, SessionStart, Stop. Tiers: mutator, gatekeeper, observer. Answers: `decision` allow, deny, ask or none, plus `reason`, `context`, `updated_input`. The matcher is an exact name or `A|B`; other globs build and never arm. Default timeout 30 s. Payload files arrive mode 0644, so `argv = ["python3", "${GRIM_HOOK_DIR}/x.py"]`. The handler's cwd is its payload directory (`hooks.md:176`), so it must read `cwd` from the stdin envelope. No variable names the workspace root. First-hand.
- **A4. Path sources never arm.** A hook cannot come from a local path (`agent-hooks.md:215`). The `grimoire.toml` dogfood loop cannot carry one; the loop is release, then `grim add`. First-hand; critic-added.
- **A5. Fail-open.** A gatekeeper that crashes, times out, prints non-JSON or cannot be spawned is withheld (launcher exit 1, never 2). Claude and Codex then proceed; Copilot denies. A JSON deny on stdout counts at any exit status (`hooks.md:264-265`), so a handler that catches every error and prints a deny closes all but timeout, missing interpreter and launcher faults. grim does not write Claude's `onFailure: "block"` (2.1.295, 2026-10-08). First-hand; grim pass.
- **A6. Tampering.** An agent can edit `.claude/settings.local.json`, set `disableAllHooks`, or delete `$GRIM_HOME/hooks/dispatch.json`. All fail open. First-hand.
- **A7. Not reachable through grim.** Context injection at SessionStart (only the observer tier is valid there and its output is dropped). Native-only events (UserPromptSubmit, PreCompact, SubagentStop) are skipped as "not dispatchable in v1". First-hand.
- **A8. Stop hooks.** A gatekeeper deny projects to `decision: "block"` on Claude (live-confirmed on 2.1.283) and Codex (source only). Copilot: code and docs disagree. Qoder has none. The handler must read `raw.stop_hook_active`; the client caps a block loop at 8. First-hand.
- **A9. `settings` kind (0.16.0, 2026-11-17).** For Claude: `permissions.allow|deny|ask`, `defaultMode`, sandbox lists, model. No `env`, no `hooks`. Project scope writes `.claude/settings.local.json` after consent; uninstall removes its own elements. Docs: "Delivered, not enforced". Deny rules are prefix matches and miss `git -C . push`. Source: `grim schema --kind settings`, `settings.md:7-12,397-417,908-912`. First-hand.
- **A10. Bundle compatibility.** An older grim refuses a whole bundle that has a settings or hook member (`stability.md`, 0.15.1 column: exit 65, nothing installed) and exits 78 on a lock that declares one. On 0.17 with the flags off, the members decline at exit 0 and the skills install. Critic-added, source read, nothing run.
- **A11. Plugin export.** `grim export plugin|marketplace` emits the Claude plugin format and the Agent Plugins format. Rules are omitted (`no-format-surface`), and so are hooks and settings (`commands.md:3403-3413,3432`). Exported skill names become `/<plugin>:<skill>`. grim builds versions as `base+contenthash`; for git sources Claude uses the SHA when `version` is unset. First-hand.

### B. Claude Code and other clients as enforcement surfaces

- **B1. PreToolUse deny.** A deny wins before permission rules and fires inside sub-agents when the hook lives in settings, managed policy or a plugin. Source: Claude Code hooks and permissions docs, read 2026-11-27. First-hand; premise check corrected the scope (see Sceptic corrections).
- **B2. Invariant-to-mechanism map.** Backup-ref commit guard: fits, state is a git ref. `git add -A` ban and push ban: text matches, evaded by `git -C`, `sh -c` or scripts. Edit freeze during a discussion: needs `Edit|Write|Bash` matchers that read the artifact's `State:` line. adr_0021 Option 3d ("staged by name, never push, on explicit ask") stays prose-only today. First-hand; medium-high confidence.
- **B3. Not documented.** Whether hooks fire for Workflow agents; behaviour under bypass or auto mode; whether Claude reads the main checkout's `settings.local.json` hooks from a linked worktree; whether a skill-readable session id equals the hook envelope's. Unverified.
- **B4. Permission rule limits.** A `*` before the subcommand draws a startup warning and matches any path. A Bash rule does not match `git -C . push`, a full path or `sh -c`. Critic-added.
- **B5. Codex.** Calls hooks "a guardrail, not a complete enforcement boundary". Trust is by hook hash (this answers the open lead in `discuss-nox-bundle-priorart.md` about path-only keys). A human `/hooks` approval is needed per command text. Codex ignores a hook's `ask` (`projection.rs:197-216`; docs: "parsed but not supported yet"). `ask` works on Claude and Copilot. grim pass and critic.
- **B6. Others.** Copilot `preToolUse` fails closed on any non-zero exit. Cursor blocks on exit 2. Gemini extension policies may deny but cannot allow; Gemini CLI is being superseded by Antigravity (secondary). Qoder never seen firing. Only admin files enforce reliably.

### C. This repo's CI, release and dogfood chain

- **C1. No CI on `hex/`.** `nox-ci.yml:8-20` triggers only on `nox/**`, `Taskfile.yml`, `taskfiles/**` and two workflow files (re-read). [PR #18](https://github.com/michael-herwig/arcana/pull/18) merged 2026-11-27 with 0 checks. The main ruleset holds only `deletion` and `non_fast_forward`; admins bypass; no checks required. The release gate runs `grim build` on `nox/nox-review` only (`release_gate.sh:81`, re-read). Hex is checked only by `task publish -- --dry-run` and the tag-time `grim publish`. Lead, primary.
- **C2. Pin drift.** `publish.yml:33-35` installs grim `v0.11.1` through `setup-grimoire` v1.2.0 (re-read). Local is 0.16.1; upstream 0.17.0 (2026-11-24). 0.16.0 and 0.17.0 add build refusals (a rule with a support directory; a skill root with `.claude-plugin`); hex hits neither. The canary comment at `publish.yml:104-110` is wrong. `publish.yml:140-145` treats exit 69 as announce-only, but 69 also means a registry failure mid-push (read `items[].status`). Both `publish.toml` files carry a hand-bumped `version`. grim pass.
- **C3. Release prerequisites.** Clean tree on `main`, task, uv, grim, python3, git-cliff. `git-cliff` is absent on the releasing machine (re-read). `changelog.py:19,35,63` replaces a rolling `## [Unreleased]` by design; the 2026-11-27 workaround renamed it in `hex/CHANGELOG.md` to `[0.6.0] - 2026-11-27` ([878cbfa](https://github.com/michael-herwig/arcana/commit/878cbfa)). The root `CHANGELOG.md` has no 0.6.0 section and the newest tag is v0.5.1 (re-read).
- **C4. `git add -A` hint.** `release.taskfile.yml:101` prints `git add -A && git commit ...` (re-read). It only prints a hint, but contradicts the stage-by-name rule at `hex-core/references/workers.md:41` (re-read).
- **C5. Contract tier.** Needed four vendor CLIs signed in. Dropped from the gate in [da5ee2c](https://github.com/michael-herwig/arcana/commit/da5ee2c) after the pin re-record in [1bf958c](https://github.com/michael-herwig/arcana/commit/1bf958c) (claude 2.1.289 to 2.1.332, codex 0.153.4 to 0.166.0). Lead, from git history.
- **C6. Dogfood drift.** The install record `.grimoire/state.json` is gitignored while the `.claude/skills` and `.claude/rules` copies are tracked (96 tracked `.claude` files, no `.gitattributes`, no `grim install --locked` in CI). Any other clone needs `--force`, as [d5d3636](https://github.com/michael-herwig/arcana/commit/d5d3636) did for 50+ files. Six SKILL.md diffs after resync come from grim's own rendering (`claude.disable-model-invocation` becomes native `disable-model-invocation`), so a naive `diff -r` gives false positives. `grim install --locked` checks `declaration_hash` only (`commands.md:34-56`); `git diff --exit-code` misses untracked files. The installed grim skills predate 0.15. Lead and grim pass.

### D. Signing, supply chain, ecosystem

- **D1. No signing.** grim verifies no signatures ("known, accepted gap", grimoire `adr_artifact_trust_model.md`, 2026-08-26); `grim publish --git` adds provenance annotations only. `publish.yml` has no `id-token` or `attestations` permission. `actions/attest` with `push-to-registry` and `gh attestation verify oci://...` are documented on GHCR for container images only (premise check). Claude marketplaces offer only `sha` and `sha256` pins. No mainstream client verifies OCI signatures.
- **D2. 2026 incidents.** All figures below are secondary or search summaries unless marked; confirm before quoting.
  - ClawHavoc on ClawHub: 341 of 2,857 skills malicious (2026-01/02, search summary).
  - Snyk ToxicSkills: 13.4% of 3,984 skills with a critical issue (2026-02-05, primary).
  - skills.sh typosquats: about 1.7M installs (2026-07/08, secondary).
  - Mini Shai-Hulud wrote a SessionStart hook into `.claude/settings.json` and carried forged SLSA provenance (2026-05-11, secondary).
  - A tampered Claude Code extension in a Cursor marketplace (2026-10-29, secondary).
  - Check Point: project-file CVEs that ran before the trust dialog (2026-02-25, primary).
  - Reading: shipping hooks raises the trust bar on consumers; provenance alone does not prove authorization.
- **D3. Convergence.** Agent Plugins 1.0 is consumed by Codex (rust-v0.146.0, 2026-07-29), Copilot, Cursor and VS Code; a 1.1 draft adds portable hooks. Anthropic is not a maintainer; whether Claude Code reads the format is unconfirmed. `.agents/skills` is the common path. No mainstream installer pulls from ghcr.io (single survey). Lockfile competitors: Vercel `skills` (skills-lock.json v2, v1.9.1, 2026-11-27) and Microsoft APM (`apm.lock.yaml`, `apm audit`, hidden-Unicode scan, v0.39.1, 2026-11-26). No dependency standard exists (Agent Skills issue #46 is open); that project adopted governance 2026-11-04.
- **D4. Claude plugin mechanics.** Auto-update is off for third-party marketplaces. Each contributor must run `claude plugin install ... --scope project`; `enabledPlugins` alone installs nothing. `engines` arrived in 2.1.323, `dependencies` exist, `optionalDependencies` came in 2.1.331. Every enabled plugin's descriptions cost context each turn; `claude plugin details` reports the cost. Claude plugins cannot carry rules, CLAUDE.md or permission fragments. Primary docs.
- **D5. CI practice elsewhere.** Of 10 surveyed skill repos, none checks cross-file anchors; none uses git-cliff; evals are never a pull-request gate; nobody lints hidden Unicode. The only body cap is a 20,000-byte limit on SKILL.md (superpowers). Spec limits: name at most 64 characters, description at most 1024. Tools: lychee `--include-fragments`, `claude plugin validate --strict --json`, skill-validator v1.8.0. A `grep -P` over U+E0000 to U+E007F plus the bidi controls would cover a Unicode lint. release-please keeps a hand-written heading above the first version heading (secondary read of source). Lead survey.

## Sceptic corrections

- Sub-agents always lose `Workflow` and `ScheduleWakeup`; cron tools only as background sub-agents. Forks keep the parent's tools.
- Hooks documented to fire inside sub-agents: settings, managed policy and plugin hooks only. Skill-frontmatter hooks register on invocation and are not documented to cover sub-agent calls. The lead's draft said "PreToolUse deny fires inside sub-agents" without that limit.
- `publish.yml` pins the setup action at v1.2.0 and grim CLI `v0.11.1` through its `version:` input. The two pins are separate.
- `actions/attest` on GHCR is documented for container images only; arcana publishes OCI artifacts that are not images, so it is untested for them.
- `release.taskfile.yml:101` only prints a hint; it does not run `git add -A`. (A critic corrected this; the author re-read the file.)
- `/ship` and `/steward` are bundled skills (2.1.330+); their no-merge block is not absolute (auto-merge, a user message in auto mode).
- Headless: `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0` removes the 10-minute cap; `-p` starts in Manual mode when nothing sets a mode; `claude -p` starts a workflow only with a `Workflow` or `Workflow(<name>)` allow rule. Workflow `agent()` has no `cwd` option; under `-p` an unapproved `git commit` is denied.
- Handler cwd is the payload directory, not the workspace; Claude's `cwd` follows `cd`. Claude's session id in the envelope is unverified (Codex sub-agent hooks use the parent session id).

## Open items

1. Test with a logging hook whether PreToolUse fires for Workflow agents, in a linked worktree, and under bypass and auto modes.
2. Whether Claude Code reads Agent Plugins manifests.
3. Whether ghcr.io supports the OCI referrers API (`GET /v2/<name>/referrers/<digest>`), and whether `actions/attest` works for non-image artifacts there.
4. Why the installed grim-essentials skills lack `hook-spec.md`, `mod-spec.md` and `hosting-a-marketplace.md` that the upstream catalog has (compare the bundle digest).
5. Claude Code CHANGELOG for 2026-07 to 2026-09-16 and any plugin-level `settings.json` are unread.
6. How hex's `/hex-*` cross-references and relative links behave after plugin renaming. Testable with `grim export plugin --project` into a scratch directory.
7. Hook writes under `.git` with the sandbox on; whether permission rules match before or after a rewriting hook; Copilot edit tool names against `Edit|Write`. Nobody verified these.
8. Decision, not research: whether to supersede C-730 now. The ranked options from this track: PR CI for `hex/` (run `grim build` per skill and the rule, pin grim to 0.16.1 or 0.17.0; high gain, low cost), link, anchor and hidden-Unicode lint (medium gain), an opt-in guard hook (medium cost; risks are format churn, false assurance, a higher trust bar), a settings package with deny rules (weak guarantee), build attestations (verifiable only by those who check), release hygiene (git-cliff or CI changelog, replace the `git add -A` hint, lock-hash drift check), a plugin channel via `grim export marketplace` (loses `hex-state` and plain slash names; two channels can drift in version).
9. Older files not in this row's supersession list but partly stale on this topic: `rule-artifacts-grim.md` (hook kind now released; gates are flag plus workspace consent, not per-registry `trust_hooks`; settings and mod kinds exist; rule support directories refused) and the distribution section of `swarm-customization-and-config.md` (still valid). Their refresh belongs to other manifest rows.

## Sources

Repo files (re-read 2026-11-27 unless noted):
- `.github/workflows/publish.yml` (lines 33-35, 104-110, 140-145)
- `.github/workflows/nox-ci.yml` (lines 8-20)
- `taskfiles/release.taskfile.yml` (line 101)
- `nox/scripts/release_gate.sh` (line 81)
- `hex/hex-core/references/workers.md` (line 41)
- `.agents/adrs/adr_0008_pre_plan_discussion_mode.md` (decision 7, C-730)
- `.agents/research/discuss-nox-bundle-priorart.md`, `.agents/research/rule-artifacts-grim.md`
- `.agents/plans/plan_arcana_overhaul.md` (Appendix B manifest)
- Commits: [da5ee2c](https://github.com/michael-herwig/arcana/commit/da5ee2c), [1bf958c](https://github.com/michael-herwig/arcana/commit/1bf958c), [878cbfa](https://github.com/michael-herwig/arcana/commit/878cbfa), [d5d3636](https://github.com/michael-herwig/arcana/commit/d5d3636); [PR #18](https://github.com/michael-herwig/arcana/pull/18)

Upstream (read by the lead and grim pass, 2026-11-27): grimoire repository at tag v0.17.0 (`CHANGELOG.md`, `hooks.md`, `settings.md`, `commands.md`, `stability.md`, `agent-hooks.md`, `projection.rs`, `adr_artifact_trust_model.md`, `hook-spec.md`); Claude Code, Codex, Copilot, Cursor and Gemini hooks and plugin documentation; GitHub `actions/attest` and `gh attestation verify` documentation; Agent Plugins 1.0 and 1.1 draft; Agent Skills issue #46; Vercel `skills`, Microsoft APM, lychee, skill-validator and release-please documentation; Snyk ToxicSkills (2026-02-05); Check Point project-file CVE write-up (2026-02-25).
