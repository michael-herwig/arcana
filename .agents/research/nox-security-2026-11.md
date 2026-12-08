# Research: nox security, containment state of spawning a second AI harness against a working tree (2026-11)

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `nox-security.md` and `plan0011-domain.md` in part (both expire 2026-11-30; their section-level verdicts are in "Sceptic corrections")
**Feeds:** adr_0011 (premise layer), adr_0027 (nox launch and capability probes), plan_arcana_overhaul Phase 0.4 (adversary default), Phase 0.5 (nox test fixes), Phase 6 (nox hardening)
**Method:** Three research tracks, N (bridges, vendor CLI security), S1 (nox and git items only) and NX (pins, launch, capabilities; 20 agents). Per-claim sceptics checked the headline claims, then a 37-sceptic premise check and a 3-critic pass on the plan. Workers read primary pages, repository files and local `--help`/`--version`. No model call and no test run. Tags: *read* = a worker read the primary page or file; *sceptic-confirmed* = an independent sceptic re-read it; *single source*; *unverified*. Doc pages are mostly undated; where a version is cited it dates the page. Several N workers hit the concurrent-subagent limit and returned nothing, so Codex and Claude headless interfaces rest on the NX and S1 reads.

## Scope

What can go wrong when a tool spawns another vendor's agent CLI against a git tree, and what each layer contains: the vendor plugin, the CLI's own trust and sandbox, nox's copy, env scrub and git neutralisation, and git itself. Covers hex's adversary pointer, the four nox adapters (Claude Code, Codex, Copilot, OpenCode), credentials, git CVEs and git mechanics. Cross-model review quality is in `nox-landscape-2026-11.md`; hooks, forge tokens and publishing are in `security-2026-11.md`.

## Direct answer

1. No bridge found combines copy isolation, env scrub, per-turn timeouts and typed outcomes. The vendor Codex plugin runs in the user's tree with the full environment and no turn timeout, dormant since 2026-07-08. nox's containment (`workspace.py`, `config.py`) is the unique asset.
2. hex's adversary pointer `codex:rescue` can write: its subagent prompt adds `--write` (workspace-write, approval never). Read-only options are `/codex:adversarial-review` or nox.
3. nox's threat model is "hostile branch, trusted user config": `core.sshCommand`, `core.pager`, `include.path`, `credential.helper` are not neutralised and `GIT_CONFIG_GLOBAL` stays loaded.
4. nox's worktree shares the user's real `$GIT_DIR`. Only Codex write isolation is OS-enforced; Claude and Copilot rely on tool allowlists, OpenCode on an attested config. OpenCode 2.x containment is unproven.
5. Git CVE-2026-111760 (clone to code execution) is fixed in 2.56.1; the host has git 2.43.0, Ubuntu status "Needs evaluation". nox accepts any git at or above 2.32.0.
6. The version pin only warns and its churn bought no safety. The real risk is accepted-but-ignored flags and silent sandbox loss. Since `da5ee2c` nothing detects vendor drift.
7. The call-log leak is real (6 of 50 rows carry `stub-model-1`); the cause is not located.
8. No vendor ships a "safe for untrusted repo" mode; trust models moved fast.

## Findings

### A. The adversary and the bridges

- **Rescue is write-capable.** `plugins/codex/agents/codex-rescue.md` says "Default to a write-capable Codex run by adding `--write`"; `codex-companion.mjs`: `sandbox: request.write ? "workspace-write" : "read-only"`; `approvalPolicy ?? "never"` (`lib/codex.mjs`). `adversary.md` gives no read-only or sandbox instruction for the adversary; `hex.md:32` names `codex:rescue`. Source: openai/codex-plugin-cc main, read 2026-11-27; sceptic: partly (see corrections). Impact: an injected diff can edit the real checkout.
- **Review commands are restricted.** `/codex:review` hard-codes `sandbox: "read-only"` and `ephemeral: true` (`lib/codex.mjs` `runAppServerReview`); `/codex:adversarial-review` passes read-only. Read; sceptic-confirmed.
- **Rescue is a command driving a subagent, not a skill** (`commands/rescue.md`; Bash only). The 15-minute backstop in `adversary.md:117,133` covers a foreground subagent hex cannot kill. Read.
- **The plugin does not isolate or scrub.** It spawns `codex app-server` with `this.options.env ?? process.env` (`app-server.mjs:192`, deliberate since commit `dd335cb`), `cwd` = the working tree. No per-turn timeout; `status --wait` defaults to 240 s, the Stop hook to 900 s. Latest release v1.0.6 (2026-07-08), 35,487 stars. Read.
- **Bridge field.** Trail of Bits `second-opinion` runs `codex exec --sandbox read-only --ephemeral --output-schema` in-tree (600 s timeout): closest match to nox. PAL `clink` uses sandbox-bypass flags by default; `coder/agentapi` is archived. Read for these; metadata only for the rest.

### B. nox containment, read at `da5ee2c`

- **Git config keys.** nox forces three keys through `GIT_CONFIG_COUNT` (`config.py:1475-1479`): `core.hooksPath=/dev/null`, `core.fsmonitor=false`, `core.attributesFile=/dev/null`, plus `GIT_CONFIG_NOSYSTEM`, `GIT_ATTR_NOSYSTEM`. `GIT_CONFIG_GLOBAL`/`SYSTEM` are "deliberately not nulled" (`config.py:1484-1485`); HOME, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` are forwarded (not `XDG_STATE_HOME`). Read; sceptic-confirmed (premise check).

| Code-running key | nox state | Evidence |
|---|---|---|
| hooksPath, fsmonitor, attributesFile | pinned | `config.py:1476-1478`; `test_config.py:1690-1694,1837-1858` |
| diff.external, textconv | flags `--no-ext-diff --no-textconv` | `workspace.py:1718`; `test_workspace.py:1936-1957` |
| filter drivers | `.gitattributes` dropped | `workspace.py:91,105-109`; residual `$GIT_DIR/info/attributes` at `:1566-1567` |
| core.sshCommand, core.pager, include/includeIf, credential.helper, protocol.allow | not neutralised; inert only because nox runs no network git and no tty | no test found |

  Only user-authored config can set these; tree-supplied `.gitattributes` and `.gitmodules` are dropped (`workspace.py:63,92`). `core.alternateRefsCommand`, `gpg.program`, `uploadpack.packObjectsHook` also have no handling. Read.
- **Shared `$GIT_DIR`.** The ephemeral tree is `git worktree add --detach` (`workspace.py:1711`); "the worktree shares that $GIT_DIR" (`:1566-1567`). A harness able to write there could persist code-running config in the user's repo. Enforcement stamps: Codex `write_enforcement='os'` (`codex.py:1405`), Claude and Copilot `'harness'` (`claude.py:557-558`, `copilot.py:636-637`), OpenCode `'attested'` (`opencode.py:709-710`). Read tool sets: `READ_ONLY_TOOLS=('Read','Grep','Glob')` (`claude.py:156`). Inference from code, no reproduced exploit; whether the non-Codex harnesses protect `.git` is unverified.
- **Env.** `runner.py:647-660` spawns `shell=False`, `start_new_session=True`, `env=dict(inv.env)`. `minimal_env` (`config.py:1677-1749`) drops inherited `GIT_CONFIG_*`, keeps a 28-name ALLOWLIST (`:1195-1253`), drops DENY_PATTERNS (`:1316-1332`) and NEVER_FORWARD (`:1344-1373`, among them `SSH_AUTH_SOCK`, `NODE_OPTIONS`, `LD_PRELOAD`, `OPENCODE_CONFIG[_CONTENT]`). `harness.py:2220-2278` refuses undeclared launch env keys. Read.
- **Codex path is OS-enforced.** nox emits `-c sandbox_mode=read-only --sandbox read-only --ephemeral --strict-config --ignore-rules --ignore-user-config`, a live write probe and a containment digest (`codex.py:258-301,1292,1405`). All flags exist in 0.172.0. Read.
- **Call log.** `log.py:41,64-91` writes under `$XDG_STATE_HOME/nox`. `test_api.py` isolates via an `ambient` fixture (`:345-364`); `test_manual_smoke.py:62-71` does not set `XDG_STATE_HOME` (safe only because `run_cell` is patched). No autouse conftest exists. Static read found no leak; the real log shows 6 of 50 rows with `stub-model-1`, so some test or script writes it. Read plus a direct log check.
- **Git floor.** `GIT_FLOOR=(2,32,0)` (`workspace.py:55`, check at `:984`) is a feature floor. See D.

### C. Vendor CLI trust models

- **Claude `-p` skips the trust dialog.** In a never-trusted folder, `.claude/settings.json` hooks, the `env` block and `apiKeyHelper` are used, and `.mcp.json` servers connect "without asking". Mitigations: `--setting-sources user`, `--bare` (still applies the project `env` block), `--settings '{"disableAllHooks":true}'`. `--restricted` needs 2.1.248+, `--permission-prompts` 2.1.259+; fixes to `--restricted`/`--tools` landed in 2.1.290, 2.1.295, 2.1.316. Docs: `--bare` "will become the default for `-p` in a future release" and never reads OAuth. Since 2.1.302 `-p` starts in Manual mode. Read; floors and flip sceptic-confirmed; "gaps below 2.1.316" is an inference.
- **Codex.** 0.169.0 (2026-11-13): `codex exec` keeps project config and MCP servers disabled in untrusted directories; `--trust` cannot combine with `--ignore-user-config`. 0.150.0 dropped project `AGENTS.md` for untrusted projects. `approval_policy = "untrusted"` is retired. Sceptic-confirmed.
- **Linux sandbox needs bubblewrap.** Without `bwrap` Codex falls back to a bundled helper that needs unprivileged user namespaces and "surfaces a startup warning". Fail-closed is not documented. `bwrap` is absent on the dev machine. Sceptic: partly.
- **`-c` keys are ignored silently** unless `--strict-config` is set; a bogus value then fails at load, a model-free probe (`codex.py:110-116`). `codex sandbox` lacks `--strict-config`. Read.
- **Copilot** may run a newer cached CLI than the one launched; `--no-auto-update` or `COPILOT_AUTO_UPDATE=false` prevents it (sceptic-confirmed). nox emits neither. Since 1.0.110 JSON mode emits a `result` record on early failure. `--deny-tool` and `--disable-builtin-mcps` do less than their names say. Docs only.
- **OpenCode 2.x** (2.3.2 local, 2.4.2 latest 2026-11-26; 1.x line continues, 1.19.6 of 2026-11-17): `permission` is now an ordered `permissions` array (last match wins, no match asks; `bash` is `shell`, `task` is `subagent`); `external_directory` defaults to allow; `SECURITY.md` says permissions are "not a sandbox". `opencode run` joins a shared background service that may load config from its own env; `--standalone` gives a private server. The 2.3.2 binary still reads `OPENCODE_CONFIG_CONTENT`; the v2 docs do not list it. Whether 2.x honours the deny env is unproven. Sceptic-confirmed for the schema.
- **Advisories since 2026-08-31** (`gh api`; Codex fix versions not stated, fix PRs #22843, #22643, #22652 merged 2026-05-14/15):
  Codex CVE-2026-19590, -19592, -19593 (2026-09-01; Desktop, 19592 also CLI): `core.hooksPath` in preserved `.git/config`, a `core.fsmonitor` helper and an `attr.tree` filter ran outside the sandbox; CVE-2026-19591: PowerShell `--%` parser mismatch skipped approval. Claude Code CVE-2026-103435 (2026-10-05, fixed 2.1.129) and CVE-2026-88968 (2026-10-26, fixed 2.1.251): symlink and TOCTOU writes outside the workspace; CVE-2026-103012 (2026-09-29, fixed 2.1.260): a stored API key shadowed enterprise sign-in, so deny rules went unapplied. OpenCode GHSA-632h-h47v-g4x4 (2026-09-24, fixed 1.18.22): CSRF on `opencode serve` installs an npm package. Copilot CLI CVE-2026-45033 (fixed 1.0.43): fsmonitor via nested bare repo. Read; fix versions as listed by the advisories.
- **Injection research** (abstracts only, no success rates). GitInject (arXiv 2606.09935 v2, 2026-11-02): attacker config files from unmerged contributions were treated as operator instructions; at least one high-severity attack per provider (4 providers). Agent Data Injection (2607.05120) hits Claude Code, Codex, Gemini CLI. A Codex reviewer approving a backdoor via `AGENTS.override.md` is a secondary report of 2609.01222 (unverified).

### D. Git

- **CVE-2026-111760** (GHSA-vp2w-7xxj-jvxr, CVSS 8.3, published 2026-11-10): checkout can overwrite `.git` or a submodule gitfile, then code execution through hooks or fsmonitor. Fixed in 2.56.1 and backports 2.50.2, 2.51.3, 2.52.1, 2.53.1, 2.54.1, 2.55.1. Host: 1:2.43.0-1ubuntu7.4, Ubuntu noble "Needs evaluation" (2026-11-18). Sibling CVEs: 113408, 114466, 114467, 114469, 105437. Sceptic-confirmed. nox's `worktree add` from attacker-influenced trees is that surface; whether fetch plus checkout triggers it (not only clone) is not established.
- **Pinned lease is right.** Only `--force-with-lease=<ref>:<expect>` ignores the tracking ref; `--force-if-includes` is a documented no-op with it. `<expect>` goes through `repo_get_oid`, so validate it as 40 or 64 hex. Read (git-scm 2.56.0, `remote.c`).
- **Option injection.** Quoting stops shell metacharacters, not a leading `-` (`check-ref-format` allows `refs/heads/-x`). `hex/` has zero `--end-of-options`; the only use is `nox/workspace.py:842`. Read.
- **`--no-verify`** skips pre-commit and commit-msg, pre-merge-commit, pre-rebase, pre-push; not prepare-commit-msg, post-commit, post-checkout, post-merge, reference-transaction. Hex uses it on commits and merges, not on push (`finalize.md:261`). Read.
- **Worktrees share `config`, `hooks`, `info`** through `$GIT_COMMON_DIR`; `config.worktree` applies only with `extensions.worktreeConfig`. Hooks can be defined in config since 2.54 (parallel since 2.55). Disjoint file sets do not cover `.git/`. Read.
- Sideband terminal control sequences are "mostly disabled by default" since 2.55.0. CVE-2025-48384 (CISA KEV) is fixed in Ubuntu 7.3. Older CVEs per distro: not checked.

### E. Pins, launch and drift (NX)

- Native launch is already the default: probes use `cfg.launcher_for(BINARY) or Launcher(binary=BINARY)` (`claude.py:471`, `codex.py:1262`, `copilot.py:570`, `opencode.py:626`). `version_warning` (`harness.py:2383-2404`) warns only. Read; sceptic-confirmed.
- Churn: 6 re-pin commits, 10 adapter moves, 5 of 6 without a behaviour change; a re-pin touches 5 to 24 files. The codex pin 0.166.0 (`codex.py:199`) was set 2026-11-27, after 0.172.0 shipped on 2026-11-24. Read.
- Coupling is static: capability frozensets (`claude.py:491`, `copilot.py:585`, `opencode.py:659`), mixed-vintage fixtures; `derive_containment` (`harness.py:1927-1990`) checks that words exist, not that they are honoured. 13/13 Claude and 8/8 Codex emitted flags were found in live help, in under 1 s.
- OpenCode 2.3.2: `--pure`, `run --variant`, `providers list`, `agent list` are gone (variant is `-m provider/model#variant`); the error object is `{type,message}`, the adapter reads `error.name` (`opencode.py:389`). The failure is mislabelled ABSENT (`opencode.py:640-644`) and `manual_smoke.py:198` skips it with exit 0. Read; sceptic: partly.
- PATH `opencode` is a 221-byte ocx shell trampoline (`exec ocx --global exec -- opencode "$@"`); the C-1040 probe hash covers the script. ocx kept PPID, PGID and SID in one test (execve). Copilot is probably a shim too (inference).
- No drift detector since `da5ee2c`; ADR 0011 C-1020, C-1032, C-1037 still call the contract tier release-blocking. Docs still tell users to launch OpenCode through ocx with a pinned coordinate (`nox/README.md:77-87`, `nox-review/SKILL.md:95-103`, `tests/manual/README.md:25-33`, `manual_smoke.py:171`).
- Removing the `launcher` key drops the largest trust-gated execution selector (`config.py:139`; `TRUST_GATED_KEYS`); see `nox-pins-and-launch-2026-11.md` for the cost.

### F. Credentials and terms

- `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` has no fixed list; since 2.1.251 it strips by name or value shape (before: only `ANTHROPIC_API_KEY`, `AWS_SECRET_ACCESS_KEY`). It keeps `GITHUB_TOKEN`, `GH_TOKEN`, and `GIT_CONFIG_COUNT/KEY_n/VALUE_n` "whatever it holds"; off by default. Read.
- Claude's sandbox is off by default, `failIfUnavailable` defaults to false, "There is no built-in credential deny list", reads include `~/.ssh` and `~/.aws/credentials`. Sceptic-confirmed.
- Claude keeps OAuth in `~/.claude/.credentials.json` (0600); Codex in plaintext `~/.codex/auth.json` unless a keyring store is set. Scope an API key to one invocation (OpenAI docs: ChatGPT-managed auth is "not for public or open-source repositories"). Read.
- Anthropic help article: the June 15, 2026 update "paused" the Agent SDK credit change; the Oct 7, 2026 update limits monthly API credits to a Console API key; plan sign-in "still draw[s] from your subscription limits". Consumer Terms (2025-10-08) unchanged. Re-check per release; secondary sources disagree on a 2026-05-13 reversal.

### G. Controls the sources imply (inference, not verified as a set)

Strip `.git/config`, hooks and project agent surfaces (`.claude/`, `.mcp.json`, `.codex/`, `.gemini/`, `opencode.json`, `AGENTS.md`) from the copy; null `GIT_CONFIG_GLOBAL`; add the missing keys to the override set; one short-lived key per run; refuse below known containment floors; warn on git below the patched line.

## Sceptic corrections

- **Rescue default (partly).** The companion script defaults read-only; the rescue subagent prompt adds `--write`. `/codex:adversarial-review` threads are ephemeral only by default (`persistThread` unset); rescue tasks set `persistThread: true`.
- **nox-security.md incident rows.** Row 1 (claude-code-action): disclosed 2026-06-01, not 2026-01; no CVE or GHSA exists, and the CVE-2025-66032 the CSA note cites is a different bug (CLI blocklist bypass). Row 2 (Cline): the 2026-02-17 `cline@2.3.0` publish used an unrevoked token after rotation, benign payload, severity low (GHSA-9ppg-jx86-fqw7). Row 3 (Comment and Control): valid; primary is the researchers' post of 2026-04-15, no CVE for any of three vendors. Row 4 (UK AISI, 2026-07-28): agent-as-attacker, not prompt injection. Four incidents used channels the goal loop reads (issue and PR text); none a review thread.
- **nox-security.md section 3.** `OPENCODE_AUTH_JSON` is obsolete: nox's probe found it absent in 1.18.22; `OPENCODE_AUTH_CONTENT` carries the store (`config.py:1293-1298,1384-1391`). The sandbox sentence is partly stale (credentials `deny` unsets variables, sandboxed Bash only).
- **nox-security.md section 5.** "Truncate the diff with a marker" is superseded by refusal (`workspace.py:1721-1733`, C-1028); `NamedTemporaryFile` by a sibling `mkdtemp` (`workspace.py:1701`). Section 4's "Agent SDK credit covers `claude -p`" is obsolete.
- **nox-security.md section 2.** Claude part (written against 2.1.251, now 2.1.332): partly stale. OpenCode part: conclusions hold, mechanics are V1. Codex addendum: "no AGENTS.md off switch" is weakened by 0.150 and 0.169.
- **plan0011-domain.md section 2.** Core holds (three `sandbox_mode` values, `-s` on `exec` not `exec review`). Stale: the `exec review --output-schema` note; "a denied write shows as a failed item" (contradicted by `codex.py:71-79`); the `approval_policy` value list. Probed on 0.144.1.
- **OpenCode 2.x removals (partly).** The vendor docs and changelog never mention them; evidence is local `--help`. The premise check adds that 2.3.2 silently ignores `--pure` and prints root help with exit 1 for `providers list`; `--help`/`--version` short-circuit before unknown-flag checks.
- **OpenCode lines (partly).** "1.x stays on 1.x" dates from 1.19.2 (2026-10-16), not 1.19.3; 1.19.6 adds an opt-in 2.0 offer.
- **Pin count.** "Nine bumps in 82 days" and "6 re-pin commits, 10 adapter moves" count differently; the second is the commit-level read.
- **Neutralisation.** `core.attributesFile=/dev/null` is set through `GIT_CONFIG_COUNT`; `GEMINI.md` is neutralised as a file, the `.gemini` directory is not.
- **Test leak.** `test_log.py:236-245` patches the state directory and is probably not the leak (critic pass); one sceptic read it as the leak. S1's static read had doubted any leak until the real log was checked.
- **Git CVE** confirmed. GitHub (path overflow, non-recursive clones too) and Debian (recursive-clone gitfile symlink) describe different mechanisms; Ubuntu scores 8.0, GitHub 8.3.

## Open items

- Does OpenCode 2.3.2 honour, ignore or reject a v1-shaped `permission` env payload, and does it reach the background service? Run `opencode debug config` with the env set, with and without `--standalone`.
- Do the Codex sandbox legs pass on 0.172.0 without `bwrap`? Does `codex sandbox -- <cmd>` (`codex.py:227`) still work (help now shows an `uninstall` subcommand)? Does 0.172.0 pass `GIT_CONFIG_KEY_n` into model-run shells? The 0.172.0 release note says "Runtime sandbox integrity checks are paused"; meaning unchecked.
- Which test or script writes `stub-model-1` rows to the real log?
- Do Claude, Copilot and OpenCode make `$GIT_DIR` read-only to the harness? No test exists.
- Does fetch plus checkout trigger CVE-2026-111760? Which git version fixes land on noble?
- Gemini folder trust default: the trusted-folders page (2026-04-23) says off, the configuration reference says `security.folderTrust.enabled=true`. Unresolved; nox has no Gemini adapter.
- Copilot: current help, shim shape, auto-update default (CLI not installed). Claude `-p` to `--bare` flip: no date, no opt-out known.
- Not verified: Copilot edit tool names against `Edit|Write`; NVD entries.

## Sources

Repository (state at `da5ee2c`): `nox/src/nox/{config,workspace,runner,harness,log,api}.py`, `nox/src/nox/adapters/{claude,codex,copilot,opencode}.py`, `nox/tests/`, `nox/scripts/manual_smoke.py`, `hex/hex-core/references/{adversary,finalize,worktree,workers}.md`, `.agents/memory/hex.md`, `.agents/research/{nox-security,plan0011-domain}.md`, `.agents/adrs/adr_0011_system_design.md`.

Bridges: https://github.com/openai/codex-plugin-cc ; https://github.com/trailofbits/skills ; https://github.com/BeehiveInnovations/pal-mcp-server ; https://github.com/coder/agentapi

Vendor docs: https://code.claude.com/docs/en/ (permissions, headless, cli-reference, sandboxing, env-vars, authentication) ; https://learn.chatgpt.com/docs/ (non-interactive-mode, sandboxing, config-file/config-reference) ; https://github.com/openai/codex/releases/tag/rust-v0.169.0 ; https://opencode.ai/v2/docs/permissions ; https://github.com/anomalyco/opencode/releases ; https://github.com/github/copilot-cli/releases ; https://geminicli.com/docs/cli/trusted-folders/

Advisories and git: https://github.com/git/git/security/advisories/GHSA-vp2w-7xxj-jvxr ; https://ubuntu.com/security/CVE-2026-111760 ; https://git-scm.com/docs/ (git-push, githooks, git-check-ref-format, git-worktree) ; https://github.com/anthropics/claude-code/security/advisories ; GHSA-433v-pqvh-w4gj, GHSA-2frj-4qr5-m2rf, GHSA-26wp-42v3-96xp, GHSA-hcf6-9q9g-xx3c, GHSA-5j29-h97v-84ch, GHSA-5xjx-9qx6-jcrv, GHSA-gfvf-j8jh-jxxw, GHSA-632h-h47v-g4x4

Incidents: https://adnanthekhan.com/posts/clinejection/ ; https://www.aisi.gov.uk/blog/incident-report-unsanctioned-agent-behaviour-during-cyber-testing

Papers: arXiv 2606.09935, 2607.05120, 2609.01222. Evidence base: the research round's ledger and per-track dumps (N, S1, NX), kept outside the repository.
