# Research: nox version pins, launch mechanics and a design without pins

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** `plan0011-tooling.md` in part (its section 4, "Local-release-gate patterns": the gate it describes ran the real-binary contract suites; the release gate dropped that tier in `da5ee2c`)
**Feeds:** adr_0027 (nox launch and capability probes), ADR 0011 C-1020, C-1032, C-1037, C-1014, C-1009, C-1016, C-1040, plan_arcana_overhaul Phase 6 (nox) and package 0.5 (nox test fixes)
**Method:** 20 agents (one planner, ten research workers, one synthesiser, eight sceptics) read the nox source at `main` @ `da5ee2c`, ran read-only commands on one Linux machine, and fetched vendor docs, changelogs and release pages on 2026-11-27. Three plan critics and 37 premise sceptics later corrected some claims. "First-hand" means a research agent read the file or ran the command; nothing was re-run for this file. No model call was made.

## Scope

Four questions from the owner's 2026-11-27 ruling ("keep all four, not sure why to pin, native launch"): what the pin does and costs; how each adapter finds and starts its binary, and what ocx changes; the state of the four vendor CLIs; what can replace the pins. Vendor security analysis is in `nox-security-2026-11.md`; the market is in `nox-landscape-2026-11.md`.

## Direct answer

- The pin never blocks anything. `version_warning` warns on a mismatch and refuses nothing. Deleting it removes four constants, one report field and one of five warning sources.
- Native PATH launch is already the default code path. `launcher` is an optional override, and docs still tell users to wrap OpenCode in `ocx package exec`.
- The real coupling is argv, parsers, static capability sets and fixtures of mixed vintage. `derive_containment` checks that words are present, not that the vendor honours them.
- OpenCode 2.x breaks the adapter, and at `da5ee2c` the failure is mislabelled `ABSENT`, which the manual smoke run skips with exit 0. A no-pin design needs one reason the skip set cannot swallow (the plan calls it `INCOMPATIBLE`; `unsupported` already exists).
- Whether OpenCode 2.x honours the env deny map is unproven. This can leave nox with three working adapters on 2.x machines.
- Nothing detects vendor drift automatically since `da5ee2c`. Detection must move into probe and doctor.
- On the test machine PATH `opencode` is an ocx shell trampoline; the probe hash covers the script, not the binary.

## Findings

Labels: first-hand, sceptic-confirmed, single source, unverified. Dated 2026-11-27 unless stated.

### A. What the pin is and costs

1. **Warning only.** `version_warning` (`nox/src/nox/harness.py:2383-2404`) returns None when the version is unknown or equal, else one warning string. Docstring: "A warning and never a refusal ... refusing would make every upgrade an outage." Pins by exact string: claude 2.1.332 (`claude.py:101`), codex 0.166.0 (`codex.py:199`), copilot 1.0.91 (`copilot.py:95`), opencode 1.18.22 (`opencode.py:98`). No other code branches on the version. The only real version gates are git 2.32.0 (`workspace.py:56`) and Python 3.11 (`cli.py:50`). First-hand, two workers.
2. **Surface.** `Review.warnings` (C-1035). `verified_against` is a JSON schema field (`cli.py:470-471`, `outcome.py:273`, `api.py:369,536,1284,1422`); prose output omits it. First-hand.
3. **Rationale.** ADR 0011 C-1020 (`adr_0011_nox_multi_harness_adversary.md:1430-1436`): mismatch "warns at invocation ... and does not refuse". Motive at `:216-222`: "A design whose only containment is a flag string loses containment on a patch release." Plan decision D-o: pinning a version the plan cannot see "ships a lie in a security constant". No hidden rationale found. First-hand.
4. **Safety gates ignore the version.** C-1007 refuses when either containment axis is None; C-1025 derives the stamp from final argv and env; C-1040's Codex sandbox probe is keyed on realpath, content hash, platform, launcher, argv and env, "not the version string". First-hand.
5. **Churn.** `git log -G'^VERIFIED_AGAINST: Final'`: first pin `72af67e` (2026-09-04), then `8975f40`, `654491d` (09-06), `5c98de9` (09-23), `8dc0878`, `0248954` (10-04), `1bf958c` (11-27). Ten adapter moves: claude 4, copilot 4, codex 2, opencode 0. Only `5c98de9` changed behaviour: copilot `--effort` to `--reasoning-effort`, a spelling (the binary still accepts the old one). A re-pin touches 5 to 24 files (`1bf958c`: 15). On 2026-11-27 codex was pinned to 0.166.0 although 0.172.0 shipped 2026-11-24. First-hand.
6. **The label overstates.** Codex pin 0.166.0, but behavioural captures are 0.144.1; claude pin 2.1.332, review fixtures 2.1.259/2.1.260; copilot pin 1.0.91, most captures at 1.0.82 (`codex.py:199-210` and `copilot.py:115` say so). First-hand.

### B. The coupling the pin hid

7. **Static capabilities.** `claude.py:491`, `copilot.py:585`, `opencode.py:659`, `codex.py:1287`; the `capability.py` evidence table cites 2.1.252, 0.144.1, 1.18.22, 1.0.82. `derive_containment` (`harness.py:1927-1990`) cannot know a binary honours a flag. First-hand.
8. **Probes are thin.** `probe_run` (`harness.py:1599-1666`, `PROBE_BUDGET_S = 60.0`): claude `--version` + `auth status`; codex `--version` + `login status`; copilot `--version`; opencode `--pure --version` + `--pure providers list`. They prove the binary runs, a version and auth, not flags. Codex alone raises `ABSENT` without the `codex-cli ` banner prefix; the others degrade to version None. First-hand.
9. **Accepted but ignored.** Codex `-c` with an unknown key is silent unless `--strict-config` is set; `codex sandbox` lacks `--strict-config` (`codex.py:110-116`; fixture 0.144.1, never re-recorded). OpenCode containment rides an env var no parser sees. Copilot `--deny-tool` left 17 of 17 tools offered and `--disable-builtin-mcps` left a user MCP server on (`fixtures/copilot/PROVENANCE.md:57-70`, 1.0.82). First-hand.
10. **Help matching proves presence only.** Claude help wraps long flags, and Copilot 1.0.88 dropped the `--effort` alias yet accepts it. Measured: 13 of 13 claude and 8 of 8 codex emitted flags found in live help in under 1 s. First-hand.
11. **Model tables rot faster than flags.** The Claude table (`adapters/claude.py:168-169`) is a generation behind (`claude-opus-5`, `claude-haiku-4-5`). No model id, such as Copilot's `gpt-5.6-luna`, can be checked without a model call. Single source.

### C. Launch mechanics

12. **Resolution.** `harness.py:1378` runs `shutil.which` on the minimal env's PATH, never `os.environ`; `:1385` returns the realpath, so symlinks are followed. `config.py:1591-1615` drops empty, relative and in-repo PATH entries. With a prefix, only its head is resolved. First-hand.
13. **Launcher sites.** `capability.py:168-201`, `config.py:125,139,955-958,1278`, `harness.py:743,1851-1854,2300-2325` (CG1 per-launch cache), `api.py:522`. `PERMISSION_KEYS` is "Fixed at exactly five members by C-1016". Launcher mentions in tests: `test_config.py` 47, `test_harness.py` 32, `test_adapter_opencode.py` 28, `test_api.py` 18, `test_capability.py` 14; about 150 lines over 9 unit and 2 contract files. First-hand.
14. **C-1009 was never mechanised.** nox spawns with `start_new_session=True`. The wrapper-escape check is left to the manual contract tier for OpenCode plus ocx (`opencode.py:41-46`, `contract/test_opencode.py:219,245`); `claude.py:442-448` declines it. A bare PATH binary removes the residual unless a trampoline forks. First-hand.
15. **ocx mentions.** Source: `config.py:564,1278`, `api.py:807,811`, `harness.py:1810,2307`, `adapters/opencode.py`. Docs: `nox/README.md:77-87`, `nox-review/SKILL.md:95-103`, `tests/manual/README.md:25-33`. Script: `scripts/manual_smoke.py:171-178` (`ocx package exec ocx.sh/anomalyco/opencode:1.18.22 -- opencode run --auto --model`). `tests/contract/conftest.py:334-341` assumes OpenCode "has no binary on PATH at all". No CI workflow mentions ocx. `test_skill_contract.py` has 7 launcher hits, not opened. First-hand.
16. **PATH `opencode` is a trampoline.** A 221-byte `/bin/sh` script that ends in `--global exec -- "${0##*/}" "$@"`. The 241 MB ELF sits later on PATH. nox picks the script, so the probe digest hashes the script. `ocx --global exec` also sets `OPENCODE_DISABLE_AUTOUPDATE=true` and can lazy-install a missing package. First-hand; layout high confidence.
17. **Probably execve.** With `sh` as target, `ocx --global exec` kept PPID, PGID and SID. One case only. Medium.
18. **ocx locks hold digests, not versions.** `ocx.toml` declares `opencode = "ocx.sh/anomalyco/opencode:latest"`. This repository's `ocx.lock` pins a digest absent from the local store while `ocx status` says `lock: current`. First-hand.
19. **Shim shape is no rule.** Copilot's npm install is probably a script shim too (inference), so "refuse non-binaries" is unsafe. Unverified.
20. **Copilot can swap its binary.** `--no-auto-update` makes it run the version bundled in the launched executable, not a newer downloaded one (help 1.0.91; release 1.0.85, 2026-09-16); env `COPILOT_AUTO_UPDATE=false`. Commit `0248954`: "auto-updated mid release gate". The adapter emits neither. Stability, not containment. Sceptic-confirmed (summariser quotes).

### D. Vendor state

**OpenCode** (installed 2.3.2; latest 2.4.2, 2026-11-26; 1.x at 1.19.6, 2026-11-17).

21. **2.x removed what the adapter needs.** No `--pure`, no `run --variant` (now `-m provider/model#variant`), no `providers` or `agent` subcommands (there are `auth`, `models`, `debug config|paths|agents`); `--attach --port --dir --share --command --interactive` absent from `run --help`; error object `{type,message}` instead of `{name,data}`; `step_finish.part.cost` and `tokens` remain. Adapter dependency: `opencode.py:142,627-635,789-794`. Sceptic: partly (see corrections).
22. **Mislabelled failure.** At `da5ee2c` `opencode.py:641-644` raises `ABSENT` ("did not run through its launcher") when `providers list` exits non-zero; `manual_smoke.py:198` has `SKIP_REASONS={ABSENT,UNAUTHENTICATED}`, so the cell is skipped with exit 0. `--pure --version` still exits 0 because `--version` short-circuits. The closed reason table already has `unsupported` (`nox-review/SKILL.md:232-247`). An uncommitted working-tree edit, made after the research round, relabels this case `UNSUPPORTED`; this finding describes `da5ee2c`. First-hand.
23. **Permission schema.** Ordered `permissions` array; "last matching rule wins"; "If no rule matches, OpenCode uses `ask`"; `bash` is `shell`, `task` is `subagent`; `list` is not a documented action; `external_directory` allowed by default. nox's map is `{"permission":{"*":"deny","read":"allow","grep":"allow","glob":"allow","list":"allow"}}` (`opencode.py:259-281`). Sceptic-confirmed (negative reads via a summariser).
24. **Fail-open risk open.** The binary still reads `OPENCODE_CONFIG_CONTENT`, but v2 docs omit it from config precedence; the client talks to a shared background service whose own env feeds config (`--standalone` gives a private server). Unknown: whether a v1-shaped payload is honoured, ignored or rejected. Low to medium confidence; not run.
25. `.opencode/plugins/` still autoloads; no documented off switch. Medium.

**Codex** (installed 0.172.0; pin 0.166.0).

26. Exec flags are stable through 0.172. A bogus `-c sandbox_mode` with `--strict-config` should fail at load, giving a model-free proof; not re-run on 0.172.0.
27. **Trust.** 0.169.0 (2026-11-13): `codex exec` keeps project config and MCP disabled in untrusted directories; `--trust` cannot combine with `--ignore-user-config`. New `--trust`, `--remote`, `--remote-auth-token-env` cannot reach the child: all four `PASSTHROUGH_ALLOW` sets are empty (`harness.py:105-112`). Sceptic-confirmed.
28. **Sandbox.** Linux wants bubblewrap; `bwrap` is absent on the test machine. 0.169.0 to 0.171.0 rerouted `codex sandbox` through a shared manager and native permission profiles. `sandbox_probe` treats inconclusive as False and refuses (`codex.py:1360-1363`); expect a refusal here, not a false pass (unrun). Sceptic: partly.

**Claude** (installed 2.1.332; help matches fixture `help-2.1.332.txt` byte for byte).

29. `--restricted` needs 2.1.248, `--permission-prompts` 2.1.259. Containment fixes in 2.1.290, 2.1.295 and 2.1.316; none later through 2.1.331. A floor of 2.1.316 is defensible. Sceptic-confirmed.
30. Docs: `--bare` "will become the default for `-p` in a future release"; bare "never reads OAuth credentials or the system keychain". No date. A flip would break subscription auth and not show in `--help`. Sceptic-confirmed. `-p` starts in Manual mode when nothing sets a mode.

**Copilot** (not installed; latest 1.0.116, 2026-11-25). Since 1.0.110 JSON mode emits a `result` record on early failure, so 1.0.82 error fixtures are obsolete; since 1.0.115 an empty `--available-tools` means no tools. Docs only. Single source.

### E. Tests, gates, docs

31. **Unit tier.** 20+ assertions equate constant, fixture and probe output (for example `test_adapter_claude.py:171-172,556`); all are mechanical deletions or one-line rewrites. About 50 fixture-loader literals in four files. `verified_against` also appears in `test_outcome.py`, `test_cli.py`, `test_log.py`, `test_api.py`. First-hand.
32. **Contract tier.** Four live equality asserts fail by design today for codex and opencode (`test_codex.py:150-154`, `test_opencode.py:200-204`, `test_claude.py:202-208`, `test_copilot.py:205-216`); `test_copilot.py:252-262` compares live help to a recording byte for byte. First-hand.
33. **Gate.** `da5ee2c` removed `contract_tier` from `release_gate.sh` (8 steps; `test_release_gate.py` asserts it absent). CI never ran it. C-1020 (`:1438-1445`), C-1032 (`:1620-1623`) and C-1037 still call it release-blocking and are stale. First-hand.
34. **Readers of the pin and launcher:** `api.py` (launcher 474-596; `_absent_detail` 802-833; `_reason_for` 1433-1465), `nox/__init__.py:55,82` (public `FailureReason`), `nox-review/SKILL.md:232-247` (closed reason table), `scripts/manual_smoke.py:171,198`, `tests/manual/README.md:25-33`, `tests/unit/stubs.py:58,66`. First-hand (critic pass).

### F. Options without pins

Estimates are the synthesiser's; none was built or measured.

| Option | Core | Cost and risk |
|---|---|---|
| A. Help-probe gate | Per-subcommand token lists; missing containment token refuses (`INCOMPATIBLE`), missing correctness token warns; keep the C-1040 probe; version-less fixtures plus a PROVENANCE manifest | about 1 s per probe, about 50 loader sites; accepted-but-ignored flags still pass |
| B. A plus dialects and floors | Per-feature argv, deny-map schema and preflight (OpenCode 1.x or 2.x); minimum versions only for known containment fixes | about twice the OpenCode tests under the 100% branch rule; floors are small pins; a wrong dialect guess can fail open |
| C. Doctor plus behaviour self-test | Model-free `nox doctor`; one paid check per new realpath and hash, cached | a paid turn per upgrade, new state; a model can echo instead of executing; hash misleads behind shims |

Cross-cutting: delete the `launcher` key (smaller trust surface, about 150 test lines) or keep it as an escape hatch. `plan_arcana_overhaul` takes A with floors for known fixes, a model-free doctor with a weekly CI run, a cache key of path, file hash and version, an OpenCode 2.x profile chosen by probe (1.x kept while live), `INCOMPATIBLE` if 2.x cannot be shown to honour the env deny map, and removal of `launcher` with a migration error. That is the plan's decision, not a finding.

## Sceptic corrections

| Claim as first written | Verdict | What is true |
|---|---|---|
| OpenCode 2.x has no `--pure`, `--variant`, `providers`, `agent` | partly | Evidence is the 2.3.2 binary's own help only; `migrate-v1.md` and the changelog never mention the removals. Premise check: 2.3.2 silently ignores `--pure` and any unknown flag; `providers list` and `agent list` print root help and exit 1. The worker's inferred parse rejection was not observed; a non-help rejection was never run. |
| 1.x stays on 1.x from 1.19.3 | partly | The note is in 1.19.2 (2026-10-16): "1.x installs are never offered a 2.x build as a regular update." 1.19.0 added `opencode upgrade --major`; 1.19.6 adds an opt-in offer to move to 2.0. The 2.0 release date is unverified (digest: "around 2026-10-11"). |
| Missing `bwrap` only gives a warning | partly | Docs: Codex "falls back to a bundled helper, but that helper requires support for unprivileged user namespace creation" and "surfaces a startup warning when bwrap is missing". Fail-closed versus unsandboxed is not stated. Untested; page undated. |
| "Nine pin bumps in 82 days" | recounted | 6 re-pin commits, 10 adapter moves, 84 days counted from the first pin; 5 of 6 changed no behaviour. |
| Versions below 2.1.316 have "known gaps" | partly | The fixes are in the changelog; "gaps" is an inference. |
| `--bare` default for `-p` | confirmed, undated | "in a future release"; no version. |
| Codex `--trust` with `--ignore-user-config` | confirmed | The rule is in the docs, not the release notes. |
| Two Claude ids "one generation behind" | relocated | `nox/src` has no `claude-sonnet-4-5`; the table is at `adapters/claude.py:168-169`. |
| `nox-tech-tooling.md` Priority 1 | partly stale | Valid for OpenCode 1.x; obsolete on 2.x (`providers list`, `--pure`, `--variant`, `--attach`, `error.name`, tool names). |
| `plan0011-domain.md` section 2 | partly stale | The `exec review --output-schema` note is wrong; "a denied write shows as a failed item" is contradicted by `codex.py:71-79`. Section 5 (arXiv:2607.21656) concerns model pairing, not CLI pinning; single run. |

## Open items

1. Does OpenCode 2.3.2 honour, ignore or reject a v1-shaped `permission` payload in `OPENCODE_CONFIG_CONTENT`, and does the env reach the background service? Run `opencode debug config` and `debug agents` with the env set, with and without `--standalone`. Gates the plan's "honoured or refused" decision.
2. Does a non-help invocation with `--pure` exit non-zero on 2.x (`opencode --pure debug paths`)?
3. Does `--strict-config -c sandbox_mode=<bogus>` still refuse at load on 0.172.0, and do the codex sandbox legs pass without `bwrap`? Manual contract tier.
4. Does `minimal_env` keep what the trampoline needs, and does ocx write to its home or the network in a contained run? strace or an fs snapshot around one probe.
5. Does `ocx package exec <coordinate>` execve like `ocx --global exec`? Only the latter, with `sh`, was tested.
6. Copilot: install 1.0.116 and record help, shim shape, auto-update default and the `result` record. `opencode auth list --format json` needs one recording.
7. When does Claude flip `-p` to `--bare`, and will there be an opt-out?
8. What does `test_skill_contract.py` assert about launcher text? Does anything outside `nox/` read `verified_against`? The grep covered `nox/` only.
9. Unverified by anyone: Copilot edit-tool names against `Edit|Write`; `hex/DESIGN.md` for nox premises.

## Sources

Repository at `da5ee2c`: `nox/` source, tests, scripts and docs; ADR 0011; `plan_adr_0011_nox_adversary.md`; `plan_arcana_overhaul.md`; the four older research files named above.

Fetched 2026-11-27 (most undated): https://opencode.ai/v2/docs/permissions, https://opencode.ai/v2/docs/config, https://opencode.ai/v2/docs/plugins, https://opencode.ai/v2/migrate-v1.md, https://opencode.ai/changelog, https://github.com/anomalyco/opencode/releases, https://github.com/openai/codex/releases/tag/rust-v0.169.0, https://learn.chatgpt.com/docs/sandboxing.md, https://learn.chatgpt.com/docs/non-interactive-mode.md, https://code.claude.com/docs/en/cli-reference, https://code.claude.com/docs/en/headless, https://raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md, https://platform.claude.com/docs/en/about-claude/models/overview, https://github.com/github/copilot-cli/releases, https://raw.githubusercontent.com/github/docs/main/content/copilot/reference/copilot-cli-reference/cli-command-reference.md, https://arxiv.org/abs/2607.21656.

Local observation: one Linux machine, 2026-11-27: claude 2.1.332, codex-cli 0.172.0, opencode v2.3.2 (ocx-managed), no copilot, no `bwrap`.
