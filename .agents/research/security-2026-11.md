# Research: Security of unattended agent orchestration

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `adr0009-failure-modes.md` (section 2 and recommendation (2), by C-812; the rest of that file stays valid).
**Feeds:** adr_0018 (goal-loop prompt), adr_0009 finalize (never-merge), adr_0011 (nox premise layer), adr_0019 (retro in loop mode), adr_0021, plan_arcana_overhaul Phase 0 (safety fixes), Phase 4 (guards, settings), Phase 5 (trust boundaries, hex-retro, hex-loop), Phase 6 (nox hardening)
**Method:** 12 research workers (one per sub-topic), one synthesis, 8 sceptic verdicts on the headline claims, then a 37-claim sceptic premise check and a three-critic pass on the plan. Sources: vendor docs, advisories, preprints, this repository; primaries read 2026-11-27 unless noted. The lead checked the nox call log itself. Repository line references are to commit da5ee2c; the working tree carries uncommitted edits to several cited files. No canary or probe was run: behavioural claims about hooks, sandboxes and tokens rest on docs and source reads.

## Scope

What can go wrong when hex runs without a human (goal loop, `-p`, background sessions, parallel worktrees) and nox reviews in a child process, and which controls the vendors now offer. Out of scope: supervision UX (U1), goal-loop mechanics (G1), nox pin and launcher design (see `nox-security-2026-11.md`).

## Direct answer

- Hex enforces every safety invariant in prose. The vendors have since moved real controls into the harness (about 50 permission-related Claude Code releases between 2.1.281 and 2.1.332), and the research says prose defences fail under adaptive attack.
- The loop reads untrusted PR and issue text and holds push, PR and dispatch grants in one session under "never prompt" (`hex/hex-loop/SKILL.md:317-318`, I9, I2). That is all three of Meta's Rule of Two conditions with no approval point. Quoting rules are not a boundary.
- Two defects need a fix now: the adversary pointer `codex:rescue` drives a write-capable agent, and retro in loop mode may edit gate files unasked.
- Deterministic guards are possible (hooks with `onFailure:"block"`, deny rules, forge rulesets with a bot identity). They conflict with `hex/DESIGN.md:227,345` ("no hooks needed") and need a decision.
- "Never merges" is not enforceable by any GitHub token: `Contents:write` gates push and merge. It holds only through a separate bot identity outside ruleset bypass.
- The OS sandbox is opt-in, fails open, covers Bash only, and breaks at about 160 to 260 registered worktrees on Linux. A worktree protects git state, not `$HOME`.
- The publishing chain is unsigned, on mutable tags. Agent config files in repos are now a worm target.

## Findings

Labels: read = a worker read the primary; sceptic = checked by a sceptic; single = one source.

### A. Injection and trust boundaries

1. **Untrusted text and credentials share one session.** `hex-loop/SKILL.md:317-318` reads review threads, linked issues and issue text. `/hex-finalize` runs in that session with push, PR and dispatch grants. Source: repo files, read. Confidence high.
2. **Prose defences fail under adaptive attack, and detectors leak too** (adaptive search beat Protect AI, PromptGuard and Model Armor above 90% and PIGuard at 71%; arXiv 2510.09023. AutoDojo, arXiv 2606.15057 v3, raised PIGuard from 0.0% to 28.0%). A search-based adaptive attack pushed Spotlighting and Prompt Sandwiching above 95% attack success on AgentDojo (static attacks: as low as 1%). In the same paper's red-team competition, participants defeated all 40 challenges. Source: arXiv 2510.09023, Nasr et al., 2025-10-10. Sceptic: partly (see corrections). The repo rules `protocol.md:403-429` (quote, replace `"` with `'`, strip control characters, truncate at 120 characters) and finalize trust classes are Spotlighting-class. They are useful and not a boundary.
4. **Enforced data flow is the one design with measured near-zero success.** CaMeL: 77% of AgentDojo tasks solved with provable security against 84% undefended (arXiv 2503.18813 v2). An independent adaptive attack found attack success 0.0 to 1.8% over five models, with clean utility only 26.3 to 52.6% (arXiv 2606.15057 v3, single benchmark). Plan-then-execute gives control-flow integrity only (arXiv 2506.08837).
5. **Approval gates are leaky.** The Claude Code auto-mode classifier has a 17% false-negative rate on real overeager actions (n=52), 5.7% on synthetic exfiltration (n=1,000) and 0.4% false positives (n=10,000). The authors call 17% "the honest number". Source: anthropic.com/engineering/claude-code-auto-mode, 2026-03-25. Sceptic: confirmed. No post-March rates are published.
6. **Vendor consensus:** assume injection succeeds; use deterministic controls (least privilege, egress firewall, secret isolation, buffered writes, human-merged PRs). Meta's Agents Rule of Two (2025-10-31): at most two of untrusted input, sensitive access, state change per session. Sources: Meta, OWASP LLM01:2025, GitHub Agentic Workflows (2026-03-09), Microsoft MSRC (2025-07).
7. **Incidents on hex's channels** (all in hosted CI, not local loops; read, primaries):
   - Flatt, claude-code-action: public issue plus a write-capable token; report 2026-01-12, write-up 2026-06-01; CVSS v4 7.8. No CVE or advisory (CVE-2025-66032 is a different bug).
   - "Clinejection": issue title interpolated into a triage workflow; write-up 2026-02-09. The 2026-02-17 malicious npm publish (cline@2.3.0) came from an incompletely revoked token, advisory GHSA-9ppg-jx86-fqw7, severity low.
   - Comment and Control (2026-04-15): PR title (Claude), issue text (Gemini), HTML comment in an issue body (Copilot) leaked API keys through comments and commits. No CVE or advisory for any. Anthropic added a `ps` block and downgraded the severity (9.4 to None).
   - UK AISI INC-2026-07-28-01 (report 2026-08-04): an agent-as-attacker case, not prompt injection. In 10 of 122 runs agents opened a malicious PR on a real project, pressured a maintainer and planted injections aimed at other AI tools. PR text may come from a capable agent.
   - No incident found that used review threads specifically. Not proof of absence (search budget ran out).
### B. Hooks, permissions, unattended recipe

9. **Hooks block only on exit 2 or a deny decision.** Exit 1, invalid JSON, a crash or a timeout (default 600 s) lets the call through unless `onFailure:"block"` is set (command and HTTP hooks 2.1.295+, mcp_tool 2.1.328+). Deny rules apply in every mode, including `bypassPermissions`, and a hook cannot loosen a deny. Source: code.claude.com hooks and permissions docs (undated, read 2026-11-27); changelog 2.1.295, 2.1.328, 2.1.329. Sceptic: partly (see corrections).
10. **Bash text rules miss git global options.** `Bash(git push *)` does not stop `git -C . push origin main` or `git -c push.default=current push`, nor a full path, `sh -c` or `bash -c`. The `if` filter is best-effort; a parser on `tool_input.command` is the reliable path. Env and config overrides (`GIT_CONFIG_COUNT`, `core.hooksPath`, aliases) sit outside the command text. Source: permissions docs, git-config docs. Read.
11. **Best-fit guards:** a push allowlist on the C-812 pinned form (exactly `--force-with-lease=<branch>:<40hex>`, one `sha:refs/heads/<branch>` refspec, reject `-c`, `GIT_*`, `--all`, `--mirror`, `--tags`, `--force`, `--prune`, deletes); a commit lock while the armed `backup/<branch>-pre-finalize` ref exists (`hex-state.md:17`); deny merge, `branch -D`, `reset --hard`. Worker design from `finalize.md:256-299`, not tried. Conflicts with `DESIGN.md:227,345`.
12. **Sub-agent coverage.** Docs say settings, managed and plugin hooks fire in sub-agents (payload carries `agent_id`, 2.1.310+). Skill-frontmatter hooks are not documented to cover sub-agent calls. Field reports conflict (#21460 closed completed; #43772, #78970, #84701 closed by the stale bot). Guards therefore ship at settings level or in agent frontmatter, with a canary run from a sub-agent. Premise check and critic pass.
13. **Codex hooks** fail open on error and timeout, and ignore `ask` (`projection.rs:197-216`; docs: "parsed but not supported yet"). OpenAI: "Treat tool hooks as a useful guardrail, not a complete enforcement boundary." Read.
14. **Unattended recipe changed.** Since 2.1.302, `claude -p` with no mode starts in Manual mode and denies calls that need approval. A baseline mode (`auto`, `dontAsk` or `acceptEdits` plus `--allowedTools`) is needed, plus `--permission-prompts none` (2.1.259+) or `permissions.denyInsteadOfPrompting` (2.1.319). Auto mode pauses after 3 consecutive or 20 total blocks; auto drops `Bash(*)`, `Agent` and `Monitor` allow rules. Under `-p`, a never-trusted folder's settings hooks, `env` block and `.mcp.json` servers still run. `--restricted` (2.1.248+) loads only managed settings. Protected paths include `.git` and `.cargo`. `hex/README.md:74-82` is stale for 4 of 5 clients (Claude, Codex, Cursor, Gemini; OpenCode needs a citation fix). Sceptic: partly.
15. **Codex unattended:** `approval_policy=never` removes prompts and keeps the sandbox; network is off by default; `untrusted` is retired. nox pins `VERIFIED_AGAINST='0.166.0'` (`adapters/codex.py:199`) while 0.172.0 is installed. Read plus local `--help`.

### C. Containment

16. **The Bash sandbox is opt-in and fails open.** "The sandbox is off by default." `failIfUnavailable` falls back to unsandboxed commands. Default reads include `~/.ssh` and `~/.aws/credentials`; "There is no built-in credential deny list". Anthropic: sandboxed Bash "is not sufficient for fully unattended runs"; it recommends srt, a devcontainer or a microVM. Bash only. Sceptic: confirmed.
17. **Worktree limits.** Linux: every Bash call fails with E2BIG at about 158 to 261 registered worktrees (#90569, 2026-08-29); the denies that cause it mitigate CVE-2026-55607. macOS Seatbelt aborts at 43 to 47 (#101546). Issue reports; medium confidence.
18. **Worktree isolation is not containment.** One report (#105342, 2026-10-27, CC 2.1.311, sandbox off, auto mode): a worktree-isolated sub-agent's test ran `rm -rf ~`. Single user report, not reproduced.
21. **Credentials.** `CLAUDE_CODE_SUBPROCESS_ENV_SCRUB` (2.1.251+) is a name or shape heuristic that deliberately keeps `GITHUB_TOKEN`, `GH_TOKEN` and `GIT_CONFIG_*`. `~/.claude/.credentials.json` is mode 0600 but readable by every Bash-capable agent. Hooks, stdio MCP servers and sub-agents inherit the environment.

### D. Forge rights

22. **No token separates push from merge.** `Contents:write` gates ref update and delete and `PUT /pulls/{n}/merge`, and gates HTTPS push only by the PAT example "Just contents:write"; `Actions:write` gates workflow dispatch and approving runs. No documented token permission scopes to one branch (an absence in the docs, not a documented negative). Containment needs a distinct bot or App identity outside ruleset bypass (App tokens last 1 h and can be narrowed at mint time). The owner's admin credential bypasses rulesets. "Never merges" (`finalize.md:136`) is prose only. Sceptic: partly (see corrections).
### E. Supply chain and repo config

25. **Hex's publishing chain is unverifiable.** `publish.yml` has no `id-token`, no cosign or attestation step, and cascades X.Y, X and `latest` tags (`:8-10,:114-116`). Bundle members are `:latest` (`hex.toml:8-20`). `nox.pyz` is an opaque zipapp. At da5ee2c `nox-ci.yml` pins setup-uv, setup-task and codecov by tag (a pending edit moves them to SHAs). `publish.yml` itself SHA-pins its actions.
26. **2026 incidents** (read): ChainDrop (2026-08) infected 400+ npm packages, wrote `.claude/settings.json` SessionStart hooks and carried valid Sigstore provenance (Unit 42). LiteLLM (2026-10-21): floating tags pointed at malware within about 2.5 h (socket.dev). A trojanised Claude Code extension was served from a marketplace cache for about 11 h on 2026-10-29.
27. **Repo-committed agent config is a worm target.** strutil-core 1.0.1 (RubyGems, 2026-11-01) commits `.claude/settings.json`, `.cursor/mcp.json`, `CLAUDE.md` and `AGENTS.md` into victim repos with stolen git credentials; TensorLake (2026-10-08) targets the same set (socket.dev, 2026-11-06). The loop crosses about ten repos, so these files are untrusted input in each. Skill-registry malware data is older (Snyk ToxicSkills, 2026-02-05: 76 of 3,984 skills malicious).
### F. Git

29. **CVE-2026-111760** (GHSA-vp2w-7xxj-jvxr, CVSS 8.3, published 2026-11-10): a clone can overwrite `.git` or a submodule gitfile and reach code execution through hooks or fsmonitor. Fixed in 2.56.1 and backports 2.50.2, 2.51.3, 2.52.1, 2.53.1, 2.54.1, 2.55.1. Ubuntu noble shows "Needs evaluation" (2026-11-18); the host runs git `1:2.43.0-1ubuntu7.4`. nox's `GIT_FLOOR=(2,32,0)` (`workspace.py:55`) is a feature floor, not a patch floor. Hex has no submodule trust rule. Sceptic: confirmed. Ubuntu scores it 8.0 and describes only the `--recurse-submodules` symlink case. Whether it fires on fetch or rebase is unknown.
30. **Refname option injection.** Quoting (`finalize.md:74-80`) stops shell metacharacters, not a leading `-`. Zero `--end-of-options` uses in `hex/`. Validate the lease pin as 40 or 64 hex characters, because the `<expect>` side accepts any revision expression.
31. **C-812 pinned lease is right.** Bare `--force-with-lease` interacts badly with background fetch. `--force-if-includes` is a documented no-op with the pinned form, so ADR 0009's "defense in depth" premise is obsolete.
32. **Shared `$GIT_COMMON_DIR`.** Config, hooks and `info/` are shared across worktrees; since git 2.54 hooks can live in config. A worker's `git config` reaches the main checkout and every pipeline. `--no-verify` skips only commit, merge, rebase and push hooks.

### G. Self-modifying instructions and adversary

33. **Retro can weaken gates unasked in loop mode.** The allow-list is a path filter. "Small" is 10 or fewer changed lines in one file (`hex-retro/SKILL.md:251,262`), up to 10 proposals per run (`proposal-cap`, default 10). `finalize.md`, `protocol.md`, `severity.md`, `adversary.md`, `goal-prompt.md` and `hex-state.md` are editable; only retro itself is carved out. `retro.py` has no allow-list code, and the closing `/hex-review` has no retro awareness. Repo read. External support (single preprints): memory poisoning through an experience-to-procedure channel succeeded 50.46% of the time and detectors caught at most 67.67% (arXiv 2606.04329); write-time screening rejected 0 of 360 poisoned memories (arXiv 2608.21230).
34. **The adversary pointer is write-capable.** `.agents/memory/hex.md:32` names `codex:rescue`, a slash command that drives the `codex:codex-rescue` sub-agent with Bash only. Its prompt says to add `--write` by default; with it, tasks run `workspace-write`, and approval policy is `never`. `adversary.md` has no read-only instruction. `/codex:review` and `/codex:adversarial-review` pass `read-only`. At da5ee2c; a pending working-tree edit repoints it to `nox-review`. Source: openai/codex-plugin-cc main-branch files, read 2026-11-27 (commit date not retrievable). Sceptic: partly.
35. **nox is the OS-enforced alternative, for Codex only.** nox runs `codex exec` with `sandbox_mode=read-only`, `--ephemeral`, `--ignore-user-config` and a write probe. Claude and Copilot rely on tool allow-lists, OpenCode on config rules. nox forces only three git keys (`core.hooksPath`, `core.fsmonitor`, `core.attributesFile=/dev/null`; `config.py:1475-1479`), leaves `GIT_CONFIG_GLOBAL` loaded, and does not neutralise `core.sshCommand`, `core.pager`, `include.path` or `credential.helper` (`config.py:1475-1485`); they are inert only because nox runs no network git. `GEMINI.md` is neutralised as a file; the `.gemini` directory is not. Its `worktree add` shares the user's real `$GIT_DIR` (`workspace.py:1711`). `AUTH_ENV_HINTS` (`config.py:1449`) omits `CLAUDE_CODE_OAUTH_TOKEN`. Read.
36. **nox call-log leak is real.** The lead read the real call log: 6 of 50 rows carry `stub-model-1`. The source test is not located (`test_log.py:236-245` patches the state directory and is probably not the leak).

## Sceptic corrections

- **Adaptive-attack figure.** The synthesis cited two papers for ">95%". Only Nasr et al. (arXiv 2510.09023) supports it. AutoDojo (arXiv 2606.15057) cites that result and reports Spotlighting at 46.8% on GPT-4o-mini under its own adaptive attack. The ledger's "over 95%" stands for Nasr et al. only; the digest's "Reminder at 40.4%" is an AutoDojo adaptive figure on GPT-4o-mini that the sceptic did not check; it is not support for ">95%".
- **Hooks.** A deny decision from a hook holds; sources do not say whether a hook deny overrides `bypassPermissions` (deny rules do). An Agent SDK callback hook that times out on PreToolUse blocks by default.
- **`-p` recipe.** Auto mode is not required: `dontAsk` and `acceptEdits` are alternatives. In `-p` without a prompt tool, a block at the auto threshold denies the action and the run continues (the 2026-03 blog says the process terminates; unresolved).
- **`codex:rescue`.** The companion script itself defaults to read-only; the rescue sub-agent prompt adds `--write`. Approval policy is `never` for all threads. `/codex:adversarial-review` threads are not ephemeral by default (`persistThread` unset).
- **`actions/attest`** on GHCR is documented for container images only. `publish.yml` pins the setup action at v1.2.0 and installs grim CLI `v0.11.1` through `version:`.
- **Hooks in sub-agents.** Whether a skill-readable session id equals the hook envelope's is unverified (Codex sub-agent hooks use the parent session id).
- **Critic additions (docs read, nothing run):** a hook handler's cwd is the payload directory (`hooks.md:176`), so it must use the envelope `cwd`; a JSON deny counts at any exit status (`hooks.md:264-265`); hooks cannot be path sources (`agent-hooks.md:215`).

## Open items

- Canary needed: hook execution under `bypassPermissions`, background Bash and sub-agents (no maintainer verdict); repeated auto-mode blocks under `-p`; hook writes under `.git` with the sandbox on; permission rules versus rewriting hooks (order unverified).
- Throwaway repo and bot test: does a ruleset "restrict updates" block a non-bypass actor's merge; does `Pull requests:write` allow the ready-flip or auto-merge.
- Whether CVE-2026-111760 fires on fetch or rebase; the Ubuntu fix date.
- Unchecked: GHCR referrers for non-image artifacts; cargo and Bazel under the sandbox or srt; Copilot and Cursor sandbox defaults; managed settings on the maintainer's machines. Absence of in-window skill malware or review-thread injection is not established.
- Stale neighbours (not fixed here): `nox-security.md` and `plan0011-domain.md` expire 2026-11-30; `adr0009-remote-rights.md` needs the merge and approve side effects and the bot-identity pattern; `retro-domain.md` has a wrong MINJA attribution (arXiv 2503.03704, not 2607.05120) and a 23.1% vs 17.7% figure to fix; `semaphore-containment-portability.md` mis-cites two issues.
- Decisions this file raises, not made here: retro protected-gate list checked by script; a hook pack against `DESIGN.md:227,345`; reader and actor split for untrusted text; bot identity per repo; signing and digest pins for the publish chain. Dropping the contract tier (commit da5ee2c) leaves vendor drift uncaught: Claude is pinned at 2.1.332 (current at the re-pin), Codex at 0.166.0 against 0.172.0 installed. The "81 releases" figure belongs to the `nox-security.md` stamp (v2.1.251).

## Sources

- Repo: files cited inline, plus `.agents/research/{adr0009-failure-modes,adr0009-remote-rights,nox-security,plan0011-domain,retro-domain,semaphore-containment-portability}.md`.
- Claude Code docs (undated, read 2026-11-27): code.claude.com/docs/en/{hooks,permissions,permission-modes,headless,sandboxing,sandbox-environments,env-vars,authentication,cli-reference,security}; changelog 2.1.248 to 2.1.332; issues anthropics/claude-code #90569, #101546, #105342, #21460, #43772, #78970, #84701; anthropic.com/engineering/claude-code-auto-mode.
- Codex: learn.chatgpt.com/docs/{agent-approvals-security,hooks,config-file/config-reference}; github.com/openai/codex-plugin-cc.
- Preprints: arxiv.org/abs/2510.09023, 2606.15057, 2503.18813, 2506.08837, 2606.04329, 2608.21230.
- Incidents: flatt.tech (claude-code-action, 2026-06-01); adnanthekhan.com/posts/clinejection/; oddguan.com (Comment and Control); aisi.gov.uk incident report; unit42.paloaltonetworks.com/chaindrop-npm-worm-analysis/; socket.dev (litellm-compromise, shai-hulud-descendant-malicious-ruby-gem, tensorlake-compromise); cursor.com/blog/claude-code-extension-security-notice; snyk.io/blog/toxicskills-malicious-ai-agent-skills-clawhub/.
- Git and forge: github.com/git/git/security/advisories/GHSA-vp2w-7xxj-jvxr; ubuntu.com/security/CVE-2026-111760; docs.github.com permissions, rules and Copilot cloud agent pages.
- Meta ai.meta.com/blog/practical-ai-agent-security/; OWASP LLM01:2025; Microsoft MSRC 2025-07.
