# ADR: nox: native launch and capability probes instead of version pins

## Metadata

**Status:** Accepted (owner rulings of 2026-11-27 and approval of plan_arcana_overhaul.md the same day); implemented on branch `overhaul/p6-nox`, pending the owner's manual contract-tier run
**Date:** 2026-11-27
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`plan_arcana_overhaul.md`](../plans/plan_arcana_overhaul.md) (nox, Phase 6, package 0.5) · sibling ADRs [0022](adr_0022_runtime_stance.md), [0023](adr_0023_measured_runs.md), [0024](adr_0024_records_regime.md), [0025](adr_0025_spine.md), [0026](adr_0026_instruction_budgets_agents.md) · [`adr_0011_nox_multi_harness_adversary.md`](adr_0011_nox_multi_harness_adversary.md) (amended) · [`nox-pins-and-launch-2026-11.md`](../research/nox-pins-and-launch-2026-11.md) · [`nox-landscape-2026-11.md`](../research/nox-landscape-2026-11.md)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified below (it replaces ADR 0011's pins and release-blocking contract tier on an owner ruling)
**Domain Tags:** security | integration | devops
**Supersedes:** `adr_0011` in part: C-1020 (pins and the version warning), C-1032 and C-1037 (the release-blocking contract tier), the `launcher` member of C-1016; amends C-1025, C-1031 and C-1040

## Context

nox runs four vendor CLIs (Claude Code, Codex, Copilot CLI, OpenCode) as
cross-model reviewers in a contained worktree. ADR 0011 pinned each adapter to
one version (C-1020) because "a design whose only containment is a flag string
loses containment on a patch release"
([`adr_0011:216-222`](adr_0011_nox_multi_harness_adversary.md)): a vendor can
drop a containment flag without notice. The pin was to make that drift
visible; the real-binary contract tier (C-1032, C-1037) was to catch it before
a release.

Evidence of 2026-11-27:

- The pin never blocks. `version_warning` (`nox/src/nox/harness.py:2383-2404`)
  only warns. Pins: claude 2.1.332, codex 0.166.0, copilot 1.0.91, opencode
  1.18.22 (`adapters/claude.py:101`, `codex.py:199`, `copilot.py:95`,
  `opencode.py:98`). No other code branches on the harness version.
- Churn without safety: 6 re-pin commits, 10 adapter moves, 5 of 6 commits
  without a behaviour change. A re-pin touches 5 to 24 files. Vendors release
  every one to three days with no compatibility promise.
- The real coupling is argv, parsers, static capability sets and fixtures of
  mixed vintage. `derive_containment` (`harness.py:1927-1990`) checks that
  words are present, not honoured. Codex ignores an unknown `-c` key unless
  `--strict-config` is set; OpenCode 2.3.2 ignores any unknown flag.
- OpenCode has two live lines, 1.19.6 (2026-11-17) and 2.4.2 (2026-11-26). 2.x
  dropped `--pure`, `--variant`, `providers list` and `agent list`, changed the
  error object, and changed the permission schema (ordered array, last match
  wins, no match means ask). The adapter cannot run on 2.3.2 and reports
  `ABSENT` (`adapters/opencode.py:640-644`), which
  `scripts/manual_smoke.py:198` skips with exit 0. `_reason_for`
  (`nox/src/nox/api.py:1433-1465`) has no "present but incompatible" row.
- Nothing detects drift since `da5ee2c` took the tier out of the release gate.
- Native launch is already the default path (`claude.py:471`,
  `codex.py:1262`, `copilot.py:570`, `opencode.py:626`). The `launcher` key is
  the largest trust-gated execution selector (`config.py:125,139`). Docs tell
  users to launch OpenCode through `ocx` with a pinned coordinate
  (`nox/README.md:77-87`, `nox-review/SKILL.md:95-103`). On the test machine
  PATH `opencode` is an ocx trampoline (`exec ocx --global exec -- opencode
  "$@"`), so the probe hash covers the script, not the binary.
- Copilot can swap in a downloaded binary without `--no-auto-update`. The
  Claude model table (`adapters/claude.py:168-169`) is a generation behind.
- `GIT_CONFIG_OVERRIDES` (`config.py:1475-1479`) holds three keys; global and
  system config are "deliberately not nulled"; `core.sshCommand`,
  `core.pager` and `credential.helper` are open.

Owner ruling: "keep all four why not sure why to pin, the native launch should
be used, users may install via ocx but not launch with it". Read as: no pins,
no launcher wrapper, PATH decides.

## Decision Drivers

- A dropped containment flag refuses the run (C-1007 stays).
- No maintenance step per vendor release.
- Four adapters, native launch (owner ruling).
- Drift is found without the owner and without a model call.
- "Present but incompatible" differs from "absent".

## Considered Options

- **(a) Keep exact pins.** Rejected. The pin only warns, so it never stopped
  a drifted run; 5 of 6 re-pins changed nothing; it cannot see a flag that a
  release lists but ignores.
- **(b) Version ranges.** Rejected. A range still keys on the version, not on
  the flag, so its bound moves at the vendors' cadence, and a release inside
  it can still drop or ignore a flag. Floors stay only for known containment
  fixes.
- **(c) Codex only.** Rejected by the ruling to keep all four. The cross-model
  evidence is one run (56.7% against 42.7% of planted errors, arXiv 2610.01471
  v2, abstract only); its gain from a second cross-model review was not
  significant.
- **(d) ACP as the transport.** Rejected. ACP covers all four CLIs but does
  not sandbox, has no structured final result and adds a dependency.
- **(e) A vendor bridge plugin.** Rejected. `openai/codex-plugin-cc` runs in
  the user's tree with the full environment and no per-turn timeout, its
  `rescue` can write, and it is dormant since 2026-07-08. No bridge combines a
  copied tree, environment scrubbing, timeouts and typed outcomes.
- **(f) Refuse shim launchers.** Rejected. An ocx trampoline is how an ocx
  user gets the tool on PATH, which the ruling allows, and Copilot's npm
  install is probably a script shim too.

## Decision

1. The four `VERIFIED_AGAINST` constants, `HarnessInfo.verified_against`, the
   `verified_against` field of the JSON report (`cli.py:471`,
   `outcome.py:273`, `api.py`), `version_warning` and the equality tests
   (constant against fixture against probe output) are deleted.
2. Each adapter declares, per spawned subcommand, the flags it needs, and marks
   each as containment or correctness. A probe matches them against that
   subcommand's live `--help`.
3. A missing containment flag refuses the run with a new public
   `FailureReason`, `INCOMPATIBLE`. It is never skipped and never reported as
   `ABSENT`. A missing correctness flag adds a warning.
4. Where a CLI ignores unknown input, a bogus-value probe shows that the flag
   is honoured, not only listed: Codex with `--strict-config`, OpenCode with
   `debug config`.
5. Version floors exist only for known containment fixes. No other version
   check exists.
6. The probe cache key is the resolved path, the file hash and the version
   string. The version string is in the key because a shim's hash does not
   change when the tool behind it does.
7. `nox doctor` prints the probe matrix without a model call. A weekly job in
   `.github/workflows/nox-ci.yml` runs it against the latest CLIs: the drift
   detector the pins used to be.
8. Checks that need a model call stay in the manual contract tier, run when
   nox changes. They do not block a release (owner ruling).
9. The `launcher` key and the instructions to launch through `ocx exec` with a
   pinned coordinate are removed. nox runs what PATH resolves and records the
   resolved path. An install through a shim is neither configured nor
   detected. A config that still has `launcher` fails with an error that
   carries the migration line.
10. OpenCode gains a 2.x profile (new permission schema, variant in the model
    string, new error object), chosen by probe. The 1.x profile stays while
    that line is live upstream. If 2.x cannot be shown to honour the env deny
    map, 2.x is refused as `INCOMPATIBLE` and reported to the owner.
11. The Copilot adapter passes `--no-auto-update`.
12. Model tables use vendor aliases where the CLI has them. The Codex effort
    fixture (0.144.1 vintage) is regenerated.
13. Git hardening adds `core.sshCommand`, `core.pager` and an empty
    `credential.helper` to the existing `GIT_CONFIG_COUNT` overrides. The
    global config stays loaded unless the reason recorded for C-1031 no longer
    holds: blanking it did not close the shared local-config vector and breaks
    credential helpers and git-lfs.
14. First, in Phase 0 package 0.5: an autouse fixture isolates the state
    directory, so no test writes `stub-model-1` rows into the real call log;
    an OpenCode probe failure is no longer reported as `ABSENT`, and
    `manual_smoke.py:198` stops skipping it. Containment code is not touched
    in 0.5.

## Consequences

**Good:**

- No re-pin per vendor release; refusal keys on the containment flag, not on
  a version label.
- OpenCode works on both live lines, or 2.x refuses by name.
- A model-free drift check runs every week.
- The trust surface shrinks: `PERMISSION_KEYS` loses `launcher`.
- Copilot keeps its binary; git closes three vectors.

**Bad:**

- Help matching proves presence only. A listed but ignored flag passes unless
  a bogus-value probe exists; only Codex and OpenCode have one.
- Two OpenCode profiles roughly double its tests under the 100% branch rule; a
  wrong profile choice could fail open, which is why the env deny map gates
  2.x.
- A trampoline that forks instead of exec'ing would leave the process group,
  undetected; one test saw ocx exec.

**For users** (plan, "Defaults that change"): no version warning; a missing
containment flag refuses with `INCOMPATIBLE`; a config with `launcher` gets an
error with the migration line; the JSON report loses `verified_against`;
OpenCode 2.x works and 1.x stays. `nox-review/SKILL.md:232-247` and hex's `adversary.md` name the new reason.

## Supersedes and amends

| Record | Fate |
|---|---|
| `adr_0011` C-1020 (`:1430-1445`) | Superseded: pins, the mismatch warning, the release-blocking CI job |
| `adr_0011` C-1032 (`:1600-1623`) | Release-blocking status superseded; its negative tests stay in the manual tier |
| C-1037 (`plan_adr_0011_nox_adversary.md:465`) | The tier's place in the release gate superseded |
| `adr_0011` C-1016 (`:1237ff`) | Amended: `launcher` leaves the permission set (four members) |
| `adr_0011` C-1025 (`:924ff`), C-1040 (plan `:468`) | Amended: the cache key carries the version string; the launcher-prefix factor goes |
| `adr_0011` C-1031 (`:1558-1590`) | Amended: three keys added; global config stays loaded |
| C-1041 (plan `:469`) | Unchanged: the git floor stays |

This is the plan's replaced rule "Exact pins and a release-blocking contract
tier". No `hex/DESIGN.md` rule is replaced. Its round 13 skip rule
(`hex/DESIGN.md:1011-1040`) is unchanged: `INCOMPATIBLE` is one more case of
an adversary that produced no review.

## Validation

Phase 6 exit: `task nox:verify` green; one manual contract-tier run
(Claude, Codex and OpenCode on this machine; Copilot marked unverified); the
OpenCode 2.x env deny map shown honoured, or 2.x refused as `INCOMPATIBLE`.
Unit tests then show: no match for `verified_against` under `nox/`; a
stubbed `--help` without a containment flag yields `INCOMPATIBLE`, without a
correctness flag a warning; a `launcher` config fails with the migration line;
`nox doctor` makes no model call.

## Open points

No plan spike (1 to 8) gates this ADR. Phase 6 settles:

1. OpenCode 2.x env deny map: `opencode debug config` with the env set, with
   and without `--standalone` (2.x uses a shared background service).
   Fallback: 2.x refused as `INCOMPATIBLE` and reported to the owner, leaving
   three working adapters on 2.x machines.
2. Codex on 0.172.0: does a bogus `sandbox_mode` under `--strict-config` still
   fail at load, and do the sandbox legs pass without `bwrap`? Fallback: the
   sandbox probe treats inconclusive as a refusal (`codex.py:1360-1363`).
3. Floor values. Candidates: Claude 2.1.316,
   2.1.248 (`--restricted`), 2.1.259 (`--permission-prompts`); Codex 0.169.0.
4. Copilot is not installed here; its help is unrecorded.
5. The other C-1025 digest factors stay.
6. The `.gemini` directory is not neutralised in the review worktree
   (`GEMINI.md` is). The plan puts it in Phase 6; no fix is decided here.

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-11-27 | lead, Phase 0 package 0.1 | Initial record from the approved plan |
| 2026-11-27 | lead, Phase 6 | Items 1-13 implemented; open point 1 settled (2.x honours the env deny map only under `--standalone`, which the 2.x profile requires and probes); open point 2 answered model-free for the config-load half; open point 6 closed (`.gemini` neutralised) |
