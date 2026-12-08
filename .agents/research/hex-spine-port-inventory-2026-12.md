# Research: hex spine port inventory and release pipeline to copy

## Metadata

**Date:** 2026-12-05
**Domain:** cli | packaging | testing
**Triggered by:** `/hex-plan` Discover for `.agents/discussions/hex-web-console.md`: the Rust port of the Python spine and the release pipeline copied from `grimoire-rs/grimoire`.
**Expires:** 2027-03-05, or earlier when `hex/hex-core/scripts/hexlib/` changes shape
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/plans/plan_hex_web_console.md`, `.agents/plans/plan_hex_web_console_m1_skeleton.md`, `adr_0029` (runtime floor)

## Direct Answer

Facts only. Repo read at `ca9fe6b`; the sibling repository read from its
working tree at `/home/mherwig/dev/grimoire-rs/grimoire`.

- The spine is one dispatcher (`hex/hex-core/scripts/hex.py:44-118`) over
  14 hexlib modules. Each `register(sub)` sets `func(args, root) -> (result,
  lines, code)`; JSON goes through one `emit` (`hex.py:56-61`).
- `status` lives in `hexlib/state.py` (753 lines), imports nothing from
  hexlib and runs read-only git. It is the right first verb.
- No golden or snapshot mechanism exists. No fixture repository is checked
  in; `hex/tests/conftest.py:112` builds a git repository in `tmp_path`.
- The release pipeline to copy is cargo-dist 0.33.0 plus a `release-ocx`
  workflow and a composite action. The composite action sits under
  `.github/actions/`, which this loop may not create, so its steps move
  inline into the workflow.

## Spine verbs and modules

Module line counts: state 753, plan 766, finalize 1259, config 1406,
width 213, handoff 136, doctor 594, worktree 980, brief 597, goal 1067,
agents 217, review 1974, kb 543, forge 544 (no CLI).

| Verb | Module | Class |
|---|---|---|
| `status [--dossier P --tier T]` | state | read; read-only git |
| `plan lint`, `plan args` | plan | read |
| `plan transition`, `plan commit` | plan | write (plan file; git commit) |
| `next [--driver]` | brief | read |
| `brief PLAN STEP` | brief | write only through `worktree.add` |
| `config resolve`, `config check` | config | read |
| `width` | width | read; probes `/proc/meminfo`, disk, WSL |
| `handoff [--mode]` | handoff | read; wraps `state.status` |
| `kb lint`, `kb index` | kb (inline in `hex.py:69-79`) | read; uses `date.today()` |
| `agents`, `agents render` | agents | read; `render` writes nine files |
| `doctor [--fix]` | doctor | read; `--fix` writes settings and `hex-drive.js` |
| `finalize preflight/route/verify-series/forge` | finalize | read (`preflight` fetches) |
| `finalize arm/inert/recompose/git` | finalize | write (refs, rebase, log) |
| `worktree add/commit/reap`, `merge-order` | worktree | write; `merge-order` reads |
| `goal render/status/needs/start/pause/resume/check` | goal | mixed; session file under the git common dir |
| `review anchor/dedup/partition/gates/add/ledger/verdict` | review | mixed; runs and ledger under the git common dir |
| `selftest` | every module | read |

Import graph (`from hexlib import`): `state`, `agents`, `config` are leaves
apart from the lazy `config` to `brief` import at `config.py:1364`. `kb`,
`forge` and `handoff` import `state`; `plan` imports `kb` and `state` (lazy
`finalize`); `finalize` imports `forge` and `state`; `doctor` imports
`config`, `forge`, `state`; `width` imports `config`, `state`, `plan`;
`worktree` imports `finalize`, `state`, `plan`; `goal` imports `doctor`,
`forge`, `state`; `brief` imports `agents`, `config`, `state`, `worktree`,
`width`; `review` imports `brief`, `goal`, `state`, `worktree`, `plan`.

Port order that follows the graph: state; kb, agents, config (without
`announce`), forge, handoff, plan, width; finalize, doctor, worktree, brief;
goal and review last.

Four modules find sibling skill directories through `__file__`
(`config.py:124-125`, `brief.py:63`, `agents.py:38`, `doctor.py:137,145`).
A binary installed through ocx has no such path; the port needs another way
to locate the installed skills.

## Output contract and nondeterminism

- Envelope: with `--json`, one object with `ok` and `command`; exit 0 ok,
  1 finding or refusal, 2 usage (`hex-core/references/protocol.md:72-75`).
  The `--root` error goes through `sys.exit("Error: ...")` and exits 1
  (`hex.py:41`).
- Serialisation is `json.dumps(result, indent=2)`: insertion order,
  ASCII-escaped non-ASCII.
- Fields that vary by machine or run: `status.root` and worktree paths;
  review run directory names (a hash of the work tree path); git SHAs;
  `date.today()` in `state.py:526` and `kb.py:424`; `width` resources;
  `~/.claude` probes in `agents.py:118`, `brief.py:84`, `doctor.py:174,353`;
  `$CLAUDE_CODE_SESSION_ID`; forge CLIs on `PATH`; the `drive.js` sha256.
- The `goal render` paste embeds the absolute path of `hex.py`; its text
  changes when the call form changes.

## Tests

- `hex/tests/`: 18 pytest files, about 880 tests, 10,598 lines; run by
  `task hex:spine` (`taskfiles/hex.taskfile.yml:46-60`).
- Subprocess calls go through the `hex_run` fixture
  (`conftest.py:166-176`): review 437, goal 150, finalize 40, width 13,
  plan 12, state 6, fewer elsewhere. These can be pointed at another
  executable. `test_kb`, `test_forge`, `test_guard`, `test_retro` and
  `test_drive` import modules directly and cannot.
- `isolated_env` pins `HOME`, the git config and a `PATH` of git and
  python3; `FakeForge` stubs `gh` and `glab`.

## Retro and guard

- `hex/hex-retro/scripts/retro.py`: 2,025 lines, Python 3.11+, no hexlib
  import, verbs `where read capture mine fold import route selftest`,
  always-JSON output without the `ok`/`command` envelope.
- `hex/hex-guard/guard.py`: 750 lines, reads grim's hook envelope on stdin.
  `hexstate.py` is a byte copy of `hexlib/state.py`; `test_guard.py`
  fails when they differ. `hook.toml` runs `python3 ${GRIM_HOOK_DIR}/guard.py`
  on PreToolUse (`Bash`; `Edit|Write|MultiEdit|NotebookEdit`) and Stop,
  timeout 10.

## Call sites

`hex.py` appears on 222 lines in about 50 files under `hex/` (README 23,
hex-execute 19, hex-review 17, DESIGN.md 16, hex-finalize 14, hex-plan 11,
hex-init 11, hex-architect 10). `retro.py` on 28 lines, `guard.py` on 7.
`hex/hex-core/workflows/drive.js` consumes `hex.py next --driver --json`
and calls no spine itself. Outside `hex/`, `.claude/rules/hex-state.md:10`
calls `hex.py status` without `--json`, so text output is a contract too.

## Release pipeline in grimoire

- Workspace: `resolver = "3"`, edition 2024, `[profile.dist]` inherits
  release with `lto = "thin"`, `strip = "symbols"`; toolchain 1.95.0 there.
  This machine has rustc and cargo 1.100.1.
- `dist-workspace.toml`: cargo-dist 0.33.0, `ci = "github"`,
  `dispatch-releases = true`, `pr-run-mode = "skip"`, installers shell and
  powershell, `cargo-auditable`, `cargo-cyclonedx`, `github-attestations`
  on, runner `aarch64-apple-darwin = "macos-15"`,
  `post-announce-jobs = ["./release-ocx", "./publish-catalog"]`.
- Targets: `aarch64-apple-darwin`, `x86_64-apple-darwin`,
  `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu`,
  `aarch64-unknown-linux-musl`, `x86_64-unknown-linux-musl`,
  `aarch64-pc-windows-msvc`, `x86_64-pc-windows-msvc`.
- `release.yml` is generated by dist: `workflow_dispatch`, input `tag`,
  default `dry-run`. A dry run builds every target and publishes nothing.
- `release-ocx.yml`: `workflow_call` (input `plan`) and `workflow_dispatch`
  (input `tag`); refuses refs other than `refs/heads/main`; permissions
  `contents: read`, `packages: write`, `id-token: write`; secrets
  `GITHUB_TOKEN` and `OCX_ANNOUNCE_TOKEN`.
- `.github/actions/release-ocx/action.yml`: pins ocx 0.6.8 through
  `ocx-sh/setup-ocx` v1.4.1 and cargo-cyclonedx 0.5.5; constants
  `PACKAGE`, `PUSH_REPOSITORY`, `SIGNING_IDENTITY` (the workflow path at
  `refs/heads/main`), `OIDC_ISSUER`; maps musl archives to `linux/*`,
  darwin and windows archives to their platforms; the binary name `grim`
  is hard-coded; announces to `ocx-sh/index`. It has no dry-run mode.
- `packaging/grim/metadata.json`: `{"type":"bundle","version":1,"env":[{"key":"PATH","type":"path","value":"${installPath}/bin","required":true,"visibility":"public"}],"binaries":["grim"]}`.
- Task targets: `rust:format:check`, `rust:clippy:check`
  (`--workspace --locked --all-targets -- -D warnings`), `rust:test:unit`
  (`cargo nextest run --workspace --locked`), deny through cargo-deny.

## Sources

- `hex/hex-core/scripts/hex.py`, `hex/hex-core/scripts/hexlib/*.py`,
  `hex/tests/conftest.py`, `hex/hex-guard/`, `hex/hex-retro/scripts/retro.py`
- `/home/mherwig/dev/grimoire-rs/grimoire`: `Cargo.toml`,
  `dist-workspace.toml`, `.github/workflows/release.yml`,
  `.github/workflows/release-ocx.yml`, `.github/actions/release-ocx/action.yml`,
  `packaging/grim/metadata.json`, `taskfiles/rust.taskfile.yml`
