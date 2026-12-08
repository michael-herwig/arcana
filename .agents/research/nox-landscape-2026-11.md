# Research: nox inside and outside: adapters, vendor drift, alternatives

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `discuss-nox-priorart.md`, `discuss-nox-vendor.md`, `nox-tech-tooling.md` (each in part: OpenCode 1.x facts in the last one still hold)
**Feeds:** adr_0027 (nox launch and capability probes), ADR 0011 amendment (C-1020, C-1032, C-1037), plan_arcana_overhaul Phase 6 (nox) and the hex adversary-default change
**Method:** Track N: four worker reports survive (bridges; OpenCode, Copilot and Gemini; cross-model paper re-check; untrusted-diff security), plus the NX launch track (20 agents, sceptic-checked) and a 37-claim sceptic pass. Web and `gh` reads dated 2026-11-27 unless noted; repo line references checked against commit `da5ee2c`. Seven N workers (nox guarantees and cost sweep, pin drift, claim extraction, Codex interface, Claude headless and SDK, ACP/A2A/MCP, first cross-model evidence pass) have no report in the source dump. Their conclusions survive only in the lead's condensed ledger and are marked "ledger only".

## Scope

What nox is made of, how far the four vendor CLIs it drives have drifted since the pins were set, what comparable bridges and reviewers exist outside this repository, and what the evidence says about cross-model review. Out of scope: the security analysis (`nox-security-2026-11.md`) and the pin and launch mechanics (`nox-pins-and-launch-2026-11.md`), except where they change the landscape picture.

## Direct answer

1. nox is two things: a containment core (`workspace.py`, `config.py`) and four thin vendor adapters. The core is the part no outside project has. Adapters are about 30% of 15.5k source lines (`wc -l`: 4.6k in `adapters/`).
2. Copilot, OpenCode and Codex release every 1 to 5 days, Gemini CLI weekly; none promises a stable CLI surface. OpenCode already split into two incompatible lines; its adapter cannot run on 2.3.2 and the failure is mislabelled as ABSENT.
3. Pin churn came from the release gate, not from vendor breakage: 6 re-pin commits, 5 without a behaviour change. The pin only warns (`harness.py:2383-2404`), so dropping it is mostly deletion.
4. No outside bridge combines a copy-based isolated tree, environment scrubbing, per-turn timeouts and typed outcomes across several vendors. Closest is Trail of Bits `second-opinion`, which runs in the user's tree.
5. The official Codex plugin for Claude Code runs in the user's tree with the full environment and no turn timeout. It has been dormant since 2026-07-08.
6. ACP covers all four CLIs but does not sandbox, has no structured final result and adds a dependency (ledger only). It does not replace the adapters.
7. Cross-model review has one supportive number (56.7% against 42.7% of planted errors, one run) with a confound. It supports a second-vendor option, not a claim of large gain.
8. After `da5ee2c` nothing detects vendor drift automatically; detection has to move into probe and doctor at runtime.
9. Fit with the owner ruling (keep all four adapters, no pins): port OpenCode to 2.x and refuse on a missing containment feature instead of on a version.

## Findings

### A. nox inside

- **A1. Native launch is already the default.** All four probes use `cfg.launcher_for(BINARY) or Launcher(binary=BINARY)` (`claude.py:471`, `codex.py:1262`, `copilot.py:570`, `opencode.py:626`). `version_warning` (`harness.py:2383-2404`) returns None on equality or unknown version, else one warning: "A warning and never a refusal". Removing the pin deletes four `VERIFIED_AGAINST` constants, `HarnessInfo.verified_against` (also in the JSON report, `cli.py:471`, `outcome.py:273`) and one warning source. Sceptic-checked.
- **A2. Pin churn.** Six re-pin commits and 10 adapter moves (claude 4, copilot 4, codex 2, opencode 0) between 2026-09-06 and 2026-11-27. Five of six changed no behaviour; the sixth (`5c98de9`) renamed copilot `--effort` to `--reasoning-effort`, and the binary still accepts the old spelling. A re-pin touches 5 to 24 files, mostly renames. The Codex pin 0.166.0 was set on 2026-11-27, three days after 0.172.0 shipped.
- **A3. The pin label hides the real coupling.** Capability sets are static frozensets (`claude.py:491`, `copilot.py:585`, `opencode.py:659`) citing 2.1.252, 0.144.1, 1.18.22 and 1.0.82. Fixtures are of mixed vintage. `derive_containment` (`harness.py:1927-1990`) checks that flag words are present, not that they are honoured. Measured: 13 of 13 emitted Claude flags and 8 of 8 Codex flags were found in live help in under 1 s.
- **A4. No drift detector remains.** `da5ee2c` removed the contract tier from `release_gate.sh` (now 8 steps). CI never ran the tier. ADR 0011 C-1020, C-1032 and C-1037 still call it release-blocking.
- **A5. The `launcher` key.** Removing it drops the largest trust-gated execution selector (`config.py:139`) and about 150 test lines, and changes the five-member `PERMISSION_KEYS` count (C-1016). Docs still tell users to launch OpenCode through ocx with a pinned coordinate (`nox/README.md:77-87`, `nox/nox-review/SKILL.md:95-103`). Source: NX synthesis.
- **A6. A unit test writes the real call log.** `test_log.py:236-245` passes no `state_dir`; an `XDG_STATE_HOME` inside the repository is refused, so the path falls back to the real home. Measured: 6 of 48 lines in the real log carry the stub values (`test_log.py:52-53`). One critic doubted this; the measured lines settle it. Source: premise check c32.

### B. Vendor drift, by CLI

| CLI | Newest seen (2026-11-27) | Cadence | Stable-surface promise | Headless JSON | ACP |
|---|---|---|---|---|---|
| OpenCode | 1.19.6 (11-17), 2.4.2 (11-26) | 2 to 5 days; 32 patch tags in 2.0.x | none found | yes, error shape changed | `opencode acp` |
| Copilot CLI | 1.0.116 (11-25) | daily to few days; 24 stable releases since 1.0.91 | none found | `-p --output-format json` | preview |
| Gemini CLI | 0.71.1 (11-24) | weekly stable; still 0.x | none found | json, stream-json | `--acp` |
| Codex | 0.172.0 (local) | every few days | not assessed | `--json`, `--output-schema` | ledger only |
| Claude Code | 2.1.332 (local help) | frequent | `-p` is to default to `--bare` | stream-json | ledger only |

Source: `gh api` release lists and vendor docs, 2026-11-27. Cadence figures are single source.

- **B1. OpenCode splits into two live lines.** 1.x continues (1.19.6, 2026-11-17); 2.x continues (v2.0.0 tag 2026-09-11, v2.2.0 10-27, v2.3.2 11-18, v2.4.2 11-26). Since 1.19.2 (2026-10-16) update checks keep 1.x installs on 1.x; 1.19.6 adds an opt-in upgrade offer. Sceptic-checked (partly; see corrections).
- **B2. The adapter cannot run on 2.3.2.** Local `--help` shows no `--pure`, no `run --variant` (variant is `-m provider/model#variant`), no `providers` or `agent` subcommands (`auth` and `models` exist). `providers list` prints root help and exits 1. `--pure --version` still exits 0 because `--version` short-circuits. `opencode.py:640-644` then raises ABSENT, and `manual_smoke.py:198` (`SKIP_REASONS={ABSENT,UNAUTHENTICATED}`) skips the broken cell with exit 0. Adapter lines: `--pure` `opencode.py:627,789`, `providers list` `:633`, `agent list` `:121`, `--variant` `:794`. Source: local binary help, sceptic-confirmed; the vendor migration page does not document the removals.
- **B3. Error shape.** v2 emits `{"type":"error","error":{"type":...,"message":...}}`; the adapter reads `error.name` (`opencode.py:389`) and gets None. Single source (worker read of the emitter).
- **B4. Permission schema.** v1 `permission` map becomes an ordered `permissions` array of `{action, resource, effect}`; last matching rule wins; no match means ask; `bash` becomes `shell`, `task` becomes `subagent`; `external_directory` is allowed by default. v2 docs do not list `OPENCODE_CONFIG_CONTENT` in config precedence, yet the binary still reads it. `opencode run` now uses a shared background service (`--standalone` gives a private one), so the env deny map may be read by the service, not the child (inference). `SECURITY.md` says the permission system is "not a sandbox". Source: sceptic-confirmed for the schema; the env-var absence came through a summariser.
- **B5. Codex.** `exec` flags `--ephemeral`, `--json`, `--output-schema`, `-s/--sandbox` and `--ignore-user-config` are all present in 0.172.0 (sceptic c27, local help). `-c` keys are ignored silently unless `--strict-config` is set (a bogus value then fails at config load, a model-free probe), and `codex sandbox` lacks `--strict-config`. 0.169.0 (2026-11-13) keeps project config and project MCP servers off in untrusted directories for `codex exec` and adds `--trust`, which cannot combine with `--ignore-user-config`. nox cannot pass the new flags: all four `PASSTHROUGH_ALLOW` sets are empty (`harness.py:105-112`). Sceptic-confirmed.
- **B6. Codex Linux sandbox.** Docs say to install bubblewrap on Linux and WSL2. Without `bwrap`, Codex falls back to a bundled helper that needs unprivileged user namespaces, and surfaces a startup warning. The docs do not say whether it fails closed. The nox sandbox probe treats inconclusive as False and refuses (`codex.py:1360-1363`), so a refusal, not a false pass, is expected. Not run on 0.172.0. Source: sceptic-checked (partly).
- **B7. Claude Code.** `--restricted` needs 2.1.248, `--permission-prompts` needs 2.1.259. Containment fixes landed in 2.1.290, 2.1.295 and 2.1.316; none later through 2.1.331. The headless docs say `--bare` "will become the default for `-p` in a future release" (no date) and bare never reads OAuth credentials, so the flip would break subscription auth. "Known gaps below 2.1.316" is an inference from the fix list. Sceptic-confirmed.
- **B8. Copilot CLI.** May run a newer, previously downloaded CLI instead of the launched executable unless `--no-auto-update` or `COPILOT_AUTO_UPDATE=false` is set; the adapter emits neither (commit `0248954` records an "auto-updated mid release gate"). Since 1.0.110 JSON mode emits a `result` record on early failure, which makes the 1.0.82 error fixtures obsolete. `--available-tools ""` means no tools (1.0.115). `--acp` is "public preview and subject to change". Copilot is not installed on the machine checked, so its facts come from docs and release notes; the adapter's AI-credit billing claim is unconfirmed. Source: auto-update sceptic-confirmed; rest single source.
- **B9. Gemini CLI.** Free and Google AI Pro/Ultra access moved to Antigravity CLI (`agy`) on 2026-06-18; Gemini CLI now serves Code Assist Standard/Enterprise and paid keys and is "not optimized for Gemini 4+". `agy -p` soft-denies actions needing approval and still exits 0. Approval modes and sandbox not read. Single source.
- **B10. PATH can land on a shim.** On the machine checked, PATH `opencode` is a 221-byte ocx shell script (`exec ocx --global exec -- opencode "$@"`). `harness.py:1378,1388` resolves via `shutil.which`, so nox executes the script and the C-1040 probe hash covers the script, not the binary. One test showed execve, not fork. Copilot's install is probably also a shim (inference), so refusing non-binaries is not a safe rule. Source: NX synthesis; shim re-read by the lead. Model tables rot faster than flags: two Claude ids at `adapters/claude.py:168-169` are one generation behind.

### C. Outside nox: bridges and alternatives

- **C1. `openai/codex-plugin-cc`.** 35,487 stars, Apache-2.0, 546 open issues; last push and last release (v1.0.6, shell expansion removed from git commands) both 2026-07-08; v1.0.0 was 2026-03-30. Commands: `review` (read-only), `adversarial-review`, `rescue` (can write), `transfer`, `status`, `result`, `cancel`, `setup`; optional Stop-hook gate. It spawns `codex app-server` and sends JSON-RPC `review/start`. Review runs `thread/start` with `cwd` set to the working tree, `sandbox: "read-only"`, `approvalPolicy: "never"`, `ephemeral: true` (`codex.mjs` L63-70, L1010-1013); the README says "the same repository checkout and machine-local environment". The spawn uses `this.options.env ?? process.env` (`app-server.mjs` L192; commit `dd335cb` made this deliberate). Rescue uses `workspace-write` when `write` is set. No per-turn timeout found; the Stop hook times out at 900 s. Source: primary read of README, source and `gh api`; release notes not read.
- **C2. Trail of Bits `second-opinion`.** 8,464 stars, CC-BY-SA-4.0, last push 2026-11-25. Runs `codex exec --sandbox read-only --ephemeral --output-schema … -o file`, prompt on stdin, diff captured by hand; also drives Antigravity and Gemini CLI; 600 s Bash timeout; a failure table (invalid JSON means incomplete review, sandbox-denied means a coverage gap). No repo copy. Closest design match to nox. Source: `SKILL.md` and `codex-invocation.md`.
- **C3. Multi-model servers.** PAL MCP (11,860 stars, last release 2025-12-15): `clink` presets use `--dangerously-bypass-approvals-and-sandbox`, `--yolo`, `acceptEdits`, so they are unsafe for review. `raine/consult-llm` v3.0.40: `review-panel` is "read-only by default", but bypass flags pass through `extra_args`. `coder/agentapi` is archived. Source: READMEs and presets.
- **C5. Hosted and first-party reviewers.** Anthropic Code Review (hosted, Claude-only, launched 2026-03-09; secondary coverage). Copilot "Rubber Duck" is a cross-family critic inside Copilot CLI only (changelog 2026-05-07). Codex cloud `@codex review` is OpenAI-only. No evidence that CodeRabbit, Greptile or Qodo run multi-vendor consensus. No first-party Claude-reviews-for-Codex plugin found. Community bridges exist (`sendbird/cc-plugin-codex`, 236 stars; others under 80); internals not read.
- **C6. The gap.** No bridge found that combines a copy-based isolated tree, environment scrubbing, per-turn timeouts and typed outcomes across several vendors. Bounded search; moderate confidence.
- **C7. hex's example adversary can write.** `codex:rescue` appears at `hex/hex-core/references/config.md:489` (`adversary: codex:rescue`), `hex/hex-init/SKILL.md:541`, `.agents/memory/hex.md:32` and `adversary.md:117,133`. `rescue` can write (C1). The config and init uses are examples, not defaults (see corrections). Source: grep, first-hand.
- **C8. ACP and other protocols (ledger only).** ACP covers all four CLIs but does not sandbox, has no structured final result and adds a dependency. Entry points: `opencode acp`, `copilot --acp` (preview), `gemini --acp`, `agy acp`.

### D. Evidence on cross-model review

- **D1. Song, arXiv 2610.01471 v2 (2026-10-06), "When Does a Second Model Help?"** 30 artifacts, 150 planted errors, 900 review sessions, three reviewer models from two vendors. With two review calls, one same-model fresh-session review plus one cross-model call found 56.7% of planted errors against 42.7% for two same-model calls (Holm p=.006). Gain over two cross-model reviews is not significant; model difference and reviewer capability are confounded; a lightweight cross-model reviewer did no better than same-model review. Reviewer error overlap: Jaccard 41.2%. Cite v2 (v1 mislabelled conditions). Verified from abstract and fetch summaries only; single run, unaudited keyword matcher. The ledger adds that a nine-model panel behaves like about two votes (ledger only, no source in the dump).
- **D2. Xiang et al., 2607.21656** (v1 2026-07-22, Agentic SE workshop at KDD'26): 71.6% to 89.7%; Codex self-review 84.5%; Codex reviewing Claude 91.4% to 82.8%. 116 LiveCodeBench tasks, not diffs or plans. Four citing papers, no replication. Abstract read.
- **D3. Narrower evidence.** 2610.15897 (open-weight models; review beat the stronger model alone in 9 of 96 directions; reviewers anchor on the generator). 2610.10961 (20 cross-provider turns, 8 with a material finding; no same-provider arm). 2609.04270 (100 olympiad problems, not code: cross-family 52% to 64%, same-model self-review no significant gain). CRBugBench 2610.13668 (best 71.9% top-5 recall; no model-by-harness table). Abstracts only.

## Sceptic corrections

- **Pin churn count.** The ledger says nine pin bumps in 82 days, one needing a behaviour change. NX counts six re-pin commits (10 adapter moves), five without behaviour change. The units differ; both say the gate drove the churn.
- **`codex:rescue` is not a default.** The ledger and the critic pass called it hex's documented default. Sceptic c35, confirmed by grep: `config.md:489` and `hex-init/SKILL.md:541` are examples; `config.md:72` says an unset adversary falls back to the adversary contract's per-tier default with no skill named. `nox-review` appears only at `hex/CHANGELOG.md:82`, `adversary.md:65` and `DESIGN.md:1417,1496`.
- **Cross-model paper (c28), partly.** The ledger's "56.7% against 42.7%" omits that the gain over two cross-model reviews is not significant, the run is single, the matcher unaudited, and details come from fetch summaries.
- **OpenCode two lines (partly).** The "stays on 1.x" note is in v1.19.2 (2026-10-16), not 1.19.3. 1.x is no longer fully isolated (1.19.0 `opencode upgrade --major`; 1.19.6 opt-in 2.0 offer).
- **OpenCode flag removals (partly).** Evidence is the installed 2.3.2 help only; the migration guide and changelog never mention the removals. Unknown flags and subcommands print help rather than fail. 2.0 shipped on 2026-09-11, not "around 2026-10-11".
- **Codex bubblewrap (partly).** The docs say a startup warning and a bundled-helper fallback; fail-closed is not stated.
- **nox neutralisation (c29, partly).** nox forces `core.hooksPath`, `core.fsmonitor` and `core.attributesFile` off through `GIT_CONFIG_COUNT` (`config.py:1475-1479`). `GEMINI.md` is neutralised as a file; the `.gemini` directory is not. The docstring says global and system git config are "deliberately not nulled".
- **Old files.** `nox-tech-tooling.md` Priority 1 is obsolete for 2.x (`providers list`, `--pure`, `--variant`, `--attach`, `error.name`). The Copilot part of `discuss-nox-vendor.md` does not concern the CLI adapter.

## Open items

- Does 2.3.2 honour, ignore or reject a v1-shaped `permission` payload in `OPENCODE_CONFIG_CONTENT`, and does the env reach the background service? Run `opencode debug config` with the env set, with and without `--standalone`.
- Do the Codex sandbox legs pass on 0.172.0 without `bwrap`, and does `--strict-config -c sandbox_mode=<bogus>` still fail at load?
- Copilot: install 1.0.116, record help, shim shape, auto-update default, and the `result` record schema. Record `auth list --format json` output for OpenCode.
- When does Claude Code flip `-p` to `--bare`, and will an opt-out exist? Watch the changelog.
- Does `minimal_env` keep what the ocx trampoline needs, and does ocx write to its home or the network during a contained run?
- Not read: Gemini approval modes and sandbox; bridge internals; consult-llm and multi_mcp sandboxing; full text of 2610.01471, 2609.04270, 2610.08900.
- Missing worker reports: a re-run would source the ledger-only claims (the ACP verdict, the nine-model panel remark).

## Sources

Local: `nox/src/nox/` (core modules and `adapters/`), `nox/tests/unit/test_log.py`, `nox/scripts/manual_smoke.py`, `hex/hex-core/references/{config,adversary}.md`, `hex/hex-init/SKILL.md`, `.agents/memory/hex.md`, `.agents/research/{discuss-nox-priorart,discuss-nox-vendor,nox-tech-tooling,nox-security}.md`.

Web (read 2026-11-27 unless dated): the GitHub repositories and release pages named above (`openai/codex-plugin-cc`, `trailofbits/skills`, `BeehiveInnovations/pal-mcp-server`, `raine/consult-llm`, `coder/agentapi`, `sendbird/cc-plugin-codex`, `anomalyco/opencode`, `github/copilot-cli`, `openai/codex` tag `rust-v0.169.0`); vendor docs at opencode.ai/v2/docs/permissions, opencode.ai/v2/migrate-v1.md, learn.chatgpt.com/docs/sandboxing.md, learn.chatgpt.com/docs/non-interactive-mode, code.claude.com/docs/en/headless and `/cli-reference`, geminicli.com/docs/cli/headless, docs.github.com Copilot CLI ACP reference; the Claude Code `CHANGELOG.md`; papers at https://arxiv.org/abs/2610.01471 (also 2607.21656, 2610.15897, 2610.10961, 2609.04270, 2610.13668).
