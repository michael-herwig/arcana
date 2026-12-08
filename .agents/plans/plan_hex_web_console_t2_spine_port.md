# Plan: hex web console, track 2: the spine port

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-06
- Next:     none
- Reviewed: 78fd5c313b8aeba75c599d84be64e012daff76b3

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0029_rust_spine_runtime_floor.md` (Accepted), consumed; no decision of it is re-opened here
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T2

Classification: scope large (every spine verb, about 13,900 lines of
Python), reversibility two-way. Nothing ships: no skill, rule or hook calls
the binary, `hex.py`, `hexlib/`, `retro.py` and `guard.py` stay unchanged,
and the installed skills under `.claude/skills/` are not resynced. The
one-way doors (runtime floor, call form, exit and JSON contract, embedding,
crate boundaries, port order) are `adr_0029`'s; this plan cites them.
Research: skipped, covered by `.agents/research/hex-spine-port-inventory-2026-12.md`
and `adr_0029`. Discover's new facts are recorded under Key Decisions.

**Executes after** track T1 pipeline P2 (`crates/hex`: CLI surface and the
`status` port) has merged into `hex/hex-web-console`. At planning time P2
had landed its step P2.1 only. What this plan assumes from P2:

- `plan_m1` C-002, C-003 and C-004 hold: `hex status` at parity in JSON and
  text over the whole status catalogue, and `cli_contract.rs` green.
- `crates/hex/src/git.rs` holds the read-only git runner, and
  `crates/hex/src/state/` holds the `hexlib/state.py` readers. Their names
  and visibility are P2's; the contract wave widens visibility, it does not
  rename.
- `crates/hex-testkit/` is as P1 merged it (fixtures, Python and golden
  oracles, `<FIXTURE>` normalisation, `scenarios::all()` for `status`).

## Objective

Port every remaining verb of the Python spine into the `hex` binary at
parity with it, in the order `adr_0029` decision 13 fixes, then `hex retro`
(C-2911) and `hex guard` (C-2912). Parity means: for every testkit scenario,
the same exit code, the same JSON value with object key order kept, and the
same text-mode stdout bytes as the source Python, with only the
normalisations and known divergences `adr_0029` names; and the existing
pytest suite passes with its `hex_run` call sites repointed at the binary
for every ported verb (tests that import `hexlib` in process stay
Python-only, `adr_0029` decision 11). After this track a maintainer can run any spine verb through the
binary and get the Python spine's answer, while every skill still calls
Python.

## Scope

### In Scope

- Every verb of `hex/hex-core/scripts/hex.py` except `selftest`: `kb`,
  `agents`, `config`, `plan`, `width`, `finalize`, `doctor`, `worktree`,
  `brief`, `next`, `goal`, `handoff`, `review`; the library `forge`.
- `hex retro` (all verbs of `retro.py` except `selftest`) and `hex guard`.
- `hex version [--json]` (C-2907), the bad-`--root` exit 2, panic exit 101,
  closed-pipe exit 141 and the skew message (C-2906, C-2909).
- The self-invocation constant and `HEX_INVOCATION` (C-2904); the embedded
  shipped text (C-2903, C-2918).
- Test kit extensions for writing verbs, stdin verbs, stub executables,
  masks, `<HEX>` and `<TS>` (C-2919), known divergences (C-2906) and
  two-way persisted files (C-2922); the corpus differential (C-2921).
- `taskfiles/rust.taskfile.yml` `rust:parity` widening, and the
  `rust-ci.yml` path filters for the embedded and oracle files.
- Opt-in repoint switches in `hex/tests/test_retro.py` and
  `hex/tests/test_guard.py` for their subprocess runs, and in
  `hex/tests/test_doctor.py` for the one value C-2904 lets diverge.

### Out of Scope

- Any edit to `hex.py`, `hexlib/`, `retro.py`, `guard.py`, `hexstate.py`,
  a skill, a rule, `hook.toml` or a call site (tracks T8 and T9).
- Resyncing `.claude/skills/`; this run drives itself with the installed
  Python spine.
- Golden recording for any verb but `status` (T8 blesses them from the
  Python oracle, C-2919).
- `hex mcp` and the console (T5); `hex-ui`, `hex-gate` (T3, T7).
- The `hex doctor` ocx checks of C-2920 (ocx path, verification in force,
  `OCX_*`/`HEX_*` env keys, guard readiness through the hook argv). They
  probe the ocx installation that T8 creates; see Open Questions.
- Running the pytest suite against the binary on Windows in CI (C-2919's
  last clause); see Open Questions.
- Publishing, tagging, pushing, dispatching a workflow, CI files outside
  `.github/workflows/`.

## Research

**Research artifact:** `.agents/research/hex-spine-port-inventory-2026-12.md`

Verb table, module sizes, import graph, nondeterministic fields and
`hex_run` counts are there. Discover (four workers, 2026-12-05) added the
facts behind the Key Decisions below: `review gates` and `_symbol` parse
Python with `ast`; eleven regexes use lookaround (`kb` 5, `agents` 2,
`forge`, `review`, `state`, `retro` 1 each); several outputs print absolute
paths of shipped files; `test_retro.py` and `test_guard.py` cannot be
repointed through `hex_run`; the test kit runs both sides on one fixture,
which breaks for verbs that write.

## Technical Approach

### Architecture Changes

```
crates/hex/src/
├── cli.rs          every verb registered; dispatch only (contract wave)
├── envelope.rs     Outcome { result, lines, code }; emit; exits 101 and 141
├── invocation.rs   compiled self-invocation; HEX_INVOCATION in debug builds
├── embedded.rs     include_str! of every shipped file the spine parses
├── py.rs           Python-compatible text helpers (splitlines, strip, repr,
│                   shlex, fnmatchcase, quote, dates)
├── proc.rs         subprocess with deadline, env filter, stdin
├── fsutil.rs       durable atomic write, path containment
├── refs.rs         armed ref names, armed-for, trunk
├── report.rs       finding collector (kb.Report), plan states
├── version.rs      hex version
├── state/          P2's readers, visibility widened
└── kb/ agents/ config/ forge/ plan/ width/ finalize/ doctor/ worktree/
    brief/ goal/ handoff/ review/ retro/ guard/      one directory per family
crates/hex-testkit/src/scenarios/verbs/<family>.rs   one catalogue per family
crates/hex/tests/parity_<family>.rs                  one parity test per family
crates/hex/tests/corpus_parity.rs                    C-2921 corpus differential
crates/hex/tests/ported/<verb>                       empty marker: verb is repointed
```

Each family directory starts as a `mod.rs` holding its clap `Args` and a
`run` that returns the not-ported refusal. A pipeline owns its family
directory, its catalogue file and its marker files, and nothing else, so
pipelines never touch the same file.

### Key Decisions

| Decision | Rationale |
|---|---|
| One plan, one contract wave, fifteen pipelines in six waves. | `hex.py plan lint` has no size limit and checks disjointness, which holds. One contract wave registers every verb once; split plans would each re-edit `cli.rs`. |
| Pipeline dependencies are the real call graph plus the order-only edges of `adr_0029` decision 13. Call edges: `finalize` and `doctor` on `forge`; `doctor` and `width` on `config`; `width` and `worktree` on `plan`; `brief` on `agents`, `config`, `width`, `worktree`; `goal` on `doctor` and `forge`; `review` on `plan`, `worktree`, `brief`. Order-only edges: `goal` and `handoff` on `brief`; `review` on `goal`; `retro` and `guard` on `review`. | The record fixes the order, and this plan does not re-open it. Dropping the order-only edges would move `goal` and `handoff` to wave 3, `review` to 4, `retro` and `guard` to wave 1, and cut the critical path by two waves; that is a change to decision 13, deferred to the human. |
| The contract wave hoists the small helpers several modules share: `finalize.armed_ref`, `_armed_for`, `_trunk`; `doctor._atomic_write`, `goal._atomic`, `doctor._inside`; `kb.Report`, `kb.PLAN_STATES`; `goal._Refuse` as an error type; `shlex.quote`, `shlex.split`, `fnmatch.fnmatchcase`. | `plan` no longer waits for `kb` and `finalize`, `worktree` no longer waits for `finalize`, and `review` uses no `goal` internals. Each helper is under 30 lines. |
| The contract wave implements the shared infrastructure in full (output layer, invocation, embedding, `py.rs`, `proc.rs`, `fsutil.rs`, `refs.rs`, `report.rs`, test kit extensions, shared catalogue builders); only verb bodies are stubs. | Every pipeline consumes them; a stub would block every pipeline's parity step. |
| A pipeline whose module other modules call exports the called names as `pub(crate)` items in its family directory, named as the contract's "Library API" line says. A consumer only calls them and never edits the owner's directory. | Keeps pipelines file-disjoint; the depends-on edges guarantee the owner merged first. |
| `proc.rs` runs every subprocess (git, forge CLIs) with a deadline, an environment filter and optional stdin; on timeout it kills the child's process group on Unix (`rustix`) and the child elsewhere. Disk space comes from `fs4`. | `forge.run` (60 s), `worktree._git` (300 s) and `guard._git` (2 s, 5 s budget, `killpg`) need the same mechanism; `unsafe_code = "forbid"` rules out raw libc; `fs4` already depends on `rustix`. |
| A not-ported verb returns exit 2, empty stdout, and `Error: hex <verb> is not ported yet` on stderr. No `unimplemented!()`. | `rust-quality` LINT-05; no `#[expect]` is added against the suppression ceiling of 11. `--help` lists every verb from the contract wave on. |
| Writing verbs run each side on its own fixture built from the same spec; invocations of a scenario run in order on each side's fixture; probes compare files and refs afterwards. | Fixtures pin author, committer, dates and branch, so two builds give the same SHAs; one shared fixture would let the first side's write change the second side's input. |
| Python parsing in `review` (`ast` in the test gate and `_symbol`) uses `ruff_python_parser` and `ruff_python_ast`, pinned `=0.0.23`. Rejected: `tree-sitter-python` (a C build on eight targets; it recovers from syntax errors, where `ast.parse` raises and the gate returns no finding); a hand-written parser (no faithful syntax-error behaviour). | Pure Rust, published on crates.io (both updated 2026-11-19), MIT, and it raises where CPython raises. The cost is a 0.0.x crate Ruff calls internal: the exact pin and the test gate scenarios catch a breaking update. Two-way: the gate is one function. |
| Lookaround regexes are rewritten by hand with capture groups and explicit checks; no `fancy-regex`. | Eleven sites. A second regex engine in one graph is a DEP-04 hazard. Python `$` also matches before a trailing newline, and Rust `$` does not: each port checks it. |
| Output that names a shipped file the binary embeds prints its skill-relative path (`hex-core/references/workers/builder.md`, `hex-loop/assets/goal-prompt.md`, `hex-core/workflows/drive.js`). The test kit strips Python's `<repo>/hex/` prefix on the oracle side. | C-2903 removes every skill-directory lookup, so the binary has no absolute path to print. The installed skills keep these relative paths. T8 may reword the text when it flips call sites. |
| New dependencies, declared once in the contract wave: `jiff` (dates; `rust-cargo` record), `sha2` (drive.js hash, review fingerprints, retro digests), `toml` (retro reads `grimoire.lock`), `dunce` (C-2919), `rand` 0.10 (retro's 4-byte name suffix), `tempfile` as a normal dependency (atomic writes), `ruff_python_parser`, `ruff_python_ast`, `rustix` (Unix only: process groups), `fs4` (free disk space). Unused ones are listed in `[package.metadata.cargo-shear] ignored` until the integration step empties it. | `Cargo.lock` is written once by the contract wave, as in T1. Each crate is checked against the crates.io API (DEP-01) in that step. |
| The pytest repoint is driven by marker files: a pipeline adds `crates/hex/tests/ported/<verb>`; `rust:parity` sets `HEX_SPINE_VERBS` to the marker names, `HEX_INVOCATION` to `python3 <repo>/hex/hex-core/scripts/hex.py`, and runs every `parity_*` test. `task rust:parity:verb VERB=<v>` does the same for the markers plus `<v>`, and runs `parity_<family>`; every sweep step calls it. | Disjoint per pipeline; the debug-build override makes printed commands equal Python's in the pytest suite, as C-2904 intends. `config` is marked by the `brief` pipeline, since `config resolve --announce` lands there. |
| The repoint reaches `hex_run` call sites only. Tests that import `hexlib` in process, and direct `HEX_PY` subprocess calls (`test_kb.py:250,280`, `test_review.py:763`), stay Python-only (`adr_0029` decision 11); the test kit carries those verbs' parity. Where a pytest pins a value `adr_0029` lets the binary change (the written allow rule, the goal paste's rules path), the test reads the expected value through one `conftest.py` helper, `spine_expect(python_value, binary_value)`, which returns the binary's value when the verb is repointed. | No test is skipped or weakened (TEST-12), and the helper keeps `conftest.py` a contract-wave file. |

## Constitution Deviations

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| `hex/DESIGN.md:72-82` ("two stdlib Python scripts"; "No compiled binary ships"). This track grows the compiled `hex` binary to every verb. | `adr_0029` (Accepted) amends both lines; `hex/DESIGN.md` § Replaced, not yet shipped names it. Nothing ships in this track: no skill calls the binary and nothing is published. | Waiting for T8: the flip needs every verb at parity first, which is this track. |

## Component Contracts

Every verb contract below means, unless it says otherwise: for every
scenario of the family's catalogue, the binary's exit code equals the
Python spine's, its JSON equals the Python JSON as a value with object key
order kept, and its text-mode stdout equals the Python stdout byte for
byte, after the normalisations of C-007 and the divergences a scenario
declares. Each verb's argv surface (positionals, flags, defaults, choices,
required flags, `REMAINDER`) equals its argparse definition, and a bad
argv exits 2 with empty stdout. The Python module is the specification;
its docstring is normative where it has one (`review.py:1-282`,
`retro.py:1-160`, `guard.py:1-120`).

- **C-001** CLI surface. `hex [--root DIR] <verb> ...` registers `status`,
  `kb`, `agents`, `config`, `plan`, `width`, `finalize`, `doctor`,
  `worktree`, `brief`, `next`, `goal`, `handoff`, `review`, `retro`,
  `guard`, `version`, each with its subcommands; `--help` lists them all.
  `selftest` is not a verb. An unknown verb exits 2 with empty stdout and
  the C-2909 two lines on stderr:
  `Error: unknown command '<verb>' for hex <V> (contract 1)` and
  `Fix: run \`<INVOCATION> --help\` for the commands; if a hex skill named this command, run \`grim update\` so every hex skill pins one version`.
  A `--root` naming a missing directory exits 2 with empty stdout (C-2906;
  the status scenario for it declares the divergence from Python's 1).
  A panic exits 101 with one stderr line `Error: internal error in hex <V>`
  and nothing more on stdout than was already written. A closed stdout
  exits 141 with no further output. `hex retro` resolves its location from
  `--root` when given, else from the working directory, and never fails
  for want of a hex project. A verb runs as `run(ctx, args) -> Outcome`,
  where `ctx` carries the `--root` value as given, the resolved project
  root (computed on first use) and stdin.
- **C-002** Output layer. `Outcome::Envelope { result, lines, code }`: with
  `--json` stdout is exactly one object whose first keys are `ok`,
  `command`, two-space indented; without, one line per entry of `lines`.
  The exit code is `code` when the verb sets one, else 0 when `ok` is true
  and 1 otherwise. A verb-set code of 2 prints its body when the Python
  verb does (`width`'s failure object); argparse usage errors print
  nothing on stdout. `Outcome::Raw { stdout, code }` prints `stdout`
  verbatim: `retro` (its own JSON shapes, no envelope) and `guard` (its
  decision object or nothing) return it. Exit 0 and 1 always print at
  least one stdout line or one object for every verb except `guard`: a
  testkit invariant runs every scenario in both modes and fails on exit 1
  with empty stdout (C-2908).
- **C-003** Version and invocation. `hex version --json` prints
  `{"ok": true, "command": "version", "version": "<V>", "contract": 1}`,
  text mode `hex <V> (contract 1)`. `invocation::prefix()` is
  `ocx package exec ocx.sh/hex/core:<CARGO_PKG_VERSION> -- hex`; in builds
  with `debug_assertions` a non-empty `HEX_INVOCATION` replaces it, and
  release builds ignore the variable (a unit test per cfg). Every printed
  self-invocation (goal paste, brief commands, finalize and doctor hints,
  the allow rule, `next --driver`'s `spine`) uses it; `doctor --fix`
  always writes the compiled constant.
- **C-004** Embedded shipped text (C-2903, C-2918). `embedded.rs` holds,
  through `include_str!` from the same tree: `hex-core/references/models.md`,
  `workers.md`, `workers/*.md`, the tier files of `hex-plan`, `hex-review`
  and `hex-architect`, `hex-loop/assets/goal-prompt.md`,
  `hex-core/workflows/drive.js` and `hex-retro/SKILL.md`. No verb reads a
  skill directory. Output that names one of these files prints its
  skill-relative path: the `goal render` paste (`hex-loop/assets/goal-prompt.md`,
  `goal.py:509`), the brief role pointer (`hex-core/references/workers/builder.md`,
  `brief.py:375`), the driver `source` of `brief` and `doctor`
  (`hex-core/workflows/drive.js`, `brief.py:87`). A probe for one of them
  (`doctor.driver_source().is_file()`, `goal.py:827`) answers true. A
  unit test fails when a listed file is missing from the tree or when
  `embedded.rs` lists a path the tree lacks.
- **C-005** Python-compatible helpers (`py.rs`), each with a table test of
  inputs and the Python results recorded in the test: `splitlines`
  (`\r\n`, `\r`, `\n`, `\x0b`, `\x0c`, `\x1c`-`\x1e`, `\x85`, U+2028,
  U+2029), `strip` with Python's Unicode whitespace set, `repr` of a
  string (`%r`), `shlex.quote`, `shlex.split` (POSIX mode, its error on an
  open quote), `fnmatch.fnmatchcase` (`*` crossing `/`, `[!..]`, `[]..]`),
  `urllib.parse.quote(s, safe="")`, `repr` of a float (`4.0`, not `4`),
  today's local date and the UTC `%Y-%m-%dT%H:%M:%SZ` stamp. Helpers P2
  already ported move here unchanged in behaviour.
  `proc.rs`: `run(argv, cwd, env_filter, stdin, deadline) -> Ran { code,
  stdout, stderr, present, timed_out }`, never panicking on a missing or
  non-executable program; a test kills a sleeping child at its deadline.
- **C-006** Shared helpers. `refs::armed_ref(branch)`,
  `refs::armed_for(root, branch)`, `refs::trunk(root, remote)` as
  `finalize.py:207,286-300`; `fsutil::atomic_write(path, bytes)` (temp file
  in the target's parent, sync, rename, mode 0644 on Unix; STATE-1) and
  `fsutil::atomic_replace(path, bytes)` keeping the old file's mode as
  `goal._atomic`; `fsutil::inside(root, target)` with real paths;
  `report::Report` and `report::PLAN_STATES` as `kb.py:29,64-77`;
  `report::Refusal { error, fix }` rendering `Error:`/`Fix:` lines. Every
  `state.<name>` a ported module calls is `pub(crate)` where P2 put it:
  `find_memory`, `homes`, `pointers`, `toplevel`, `is_git`,
  `current_branch`, `backup_refs`, `worktrees`, `discussions`,
  `plan_status`, `pipeline_table`, `rel`, `bounded`, `section`, `get`,
  `MEMORY`, `TICK_RE` under `crate::state` (including
  `state/dossier.rs`), `state.git` as `crate::git`, `state.status` as
  `crate::status::status`. Any of them P2 did not need is ported there in
  the contract wave, literally. The contract wave first records P2's merge
  SHA and the actual paths in the Execution Log.
- **C-007** Test kit extensions, each pinned by `testkit_contract.rs`:
  - `Scenario.isolation`: `Shared` (today) or `PerSide`, which builds one
    fixture per side from the same spec. Invocations run in order on each
    side's fixture.
  - `Invocation.setup`: a call that runs on both sides through the named
    implementation and is not compared (Python writes, binary reads, and
    the reverse, for C-2922).
  - `Scenario.probes` after the last invocation: a file's bytes, a JSON
    file as a value, `git for-each-ref`, `git log --format=%H %s`, a
    directory listing; compared after normalisation.
  - `Invocation.stdin`, `Invocation.env` (added to the fixture
    environment), and `Invocation.program`: `Spine` runs `hex.py`,
    `Retro` runs `hex/hex-retro/scripts/retro.py`, `Guard` runs
    `hex/hex-guard/guard.py`; the binary side runs `hex`, `hex retro`,
    `hex guard`.
  - `Step::Stub { name, script }` writes an executable into a fixture `bin`
    directory placed first on `PATH` for both sides (forge CLIs).
  - Normalisation, in this order, both sides: `<FIXTURE>` (unchanged);
    `<HEX>` replacing, on the oracle side, `python3 <repo>/hex/hex-core/scripts/hex.py`,
    then the bare script path, then `python3 hex.py`, then a `hex.py` token
    bounded by start, space or backtick, and on the binary side
    `invocation::prefix()`; the skill root (the oracle's `<repo>/hex/`
    prefix removed); `<TS>` for UTC stamps when the scenario opts in;
    per-scenario masks (JSON pointers or text regexes replaced by
    `<MASKED>` on both sides) for machine facts such as cores, RAM, disk
    and the git version.
  - `Invocation.divergence`: a JSON pointer with the binary's expected
    value, or the expected binary exit code and stdout, each with a
    one-line reason citing the `adr_0029` decision; the oracle's value at
    that place is replaced before comparing.
  - `scenarios::verbs::<family>::all()` per family and a builder
    `calls(name, spec, &[(slug, argv)])` that yields JSON and text
    invocations for any verb; `scenarios::all()` stays the status
    catalogue.
  - `scenarios::verbs::common`: shared fixture builders several families
    use: a plan with a Status block and a pipeline table, sibling pipeline
    worktrees, a fixture-local bare remote as `origin`, stub `gh` and
    `glab` scripts answering by a scenario-given table (PR view, checks,
    permissions, CI states), a goal file with a Definition of done.
  - `Oracle::Golden` ignores `setup` runs and reads probes from
    `<scenario>/<probe>.txt`; scenarios that need Python for a setup run
    are listed by `scenarios::needs_python()` and fail in golden mode with
    `scenario <name> needs the Python oracle` until T9 replaces their setup
    with fixture content.
- **C-008** Parity wiring. `crates/hex/tests/parity_<family>.rs` for the
  fourteen families with a CLI: each asserts that every scenario passes
  `check`, and that its catalogue is not empty once any of the family's
  verbs has a `ported/` marker (so the workspace stays green between
  merges; the integration gate requires every marker). `corpus_parity.rs` (C-2921) runs
  `kb lint`, `plan lint` and `status --dossier <file>` over every tracked
  `.md` under `.agents/` and `hex/` against the Python oracle. `rust:parity`
  runs every `status_parity` and `parity_*` test, then
  `pytest hex/tests` with `HEX_SPINE_BIN`, `HEX_SPINE_VERBS` from
  `crates/hex/tests/ported/` and `HEX_INVOCATION` as Key Decisions says;
  `rust:parity:verb VERB=<v>` adds `<v>` to the list and runs only
  `parity_<family>` before the suite. `conftest.py` gains
  `spine_expect(python_value, binary_value)` (Key Decisions), pinned by
  `test_spine_repoint.py`.
  `rust-ci.yml` path filters add the embedded files, `hex/hex-retro/**`,
  `hex/hex-guard/**`, `hex/hex-loop/assets/**` and
  `taskfiles/rust.taskfile.yml`.
- **C-009** `kb lint [--strict-budgets]`, `kb index [--check]`
  (`hex.py:69-96`, `kb.py`). Catalogue: each `check` id of `kb.py` firing
  and clean, ADR status values, plan State absent and present, research
  headers and expiry (dates far from today on both sides of any
  comparison), the index rows and `--check` mismatch, budgets with and
  without `--strict-budgets`, contract-id readers, the DESIGN word count;
  text mode for `kb lint` (a C-2919 text golden verb).
- **C-010** `agents`, `agents render --out DIR [--check]`. Catalogue: no
  agents installed, some current, some stale, project and home locations
  (the isolated home), render writing nine files (probe: the directory),
  `--check` clean, missing, differing and extra. Library API (for P10):
  `role_block`, `agent_type`, `status`, `ROLES`, `WORKERS`.
- **C-011** `config resolve`, `config check` (`config.py`), without
  `--announce`. The restricted YAML reader is ported line by line, never
  through a YAML crate (C-2921). `difflib.get_close_matches` is ported for
  the near-miss suggestion with Python's ratio and cutoff 0.6. Catalogue:
  no `hex.md`, every key of vocabularies v1 to v6 with each source, each
  `config-*` error and warning id, unparseable globs, unknown role, skill,
  tier and phase, workflow forks present and missing, near-miss keys.
  `--announce` dispatches to `crate::brief` from the contract wave on.
  Library API (for P7, P8, P10): `resolve`, `classes`, `md`.
- **C-012** `forge` (library, `forge.py`): `run`, `remote_host`,
  `remote_repo`, `detect`, `probe`, `command`, `ACTS`, `pr_for`,
  `own_dispatch_runs`, `full_suite_run`, `required_checks`,
  `merge_strategy`, `protection`, `can_merge`. Rust shapes:
  `run(argv, cwd, timeout) -> Ran` through `proc.rs`, codes 127 (not
  found, `present: false`), 126 (not executable, `present: false`), 124
  (timed out, `present: true`) as `forge.py:111-124`;
  `detect(root, homes) -> Detected { forge, host, repo, source }`;
  `pr_for(root, &Detected, branch) -> Option<Map>`;
  `can_merge(root, &Detected) -> Map` with `value` and `detail`. `run`
  sets `GH_PROMPT_DISABLED` and `NO_COLOR` and bounds each call by its
  timeout (ASYNC-04).
  Pinned by Rust tests ported case by case from `hex/tests/test_forge.py`
  with stub `gh` and `glab` scripts; its CLI behaviour is proven through
  `finalize`, `doctor` and `goal`.
- **C-013** `plan lint [PLANS...]`, `plan args PLAN`, `plan transition PLAN
  STATE`, `plan commit [PLAN]` (`plan.py`). Catalogue: every lint check id
  (`plan-state`, `plan-columns`, `plan-status`, `plan-marks`,
  `plan-disjoint`, `plan-deps`, `plan-cycle`, `plan-wave`,
  `plan-critical-path`, `plan-repo`), dotted sub-rows, federated plans;
  `args` waves, chains, critical path, ready set and an invalid graph;
  every legal and illegal transition (`PerSide`, probe: the plan file);
  `commit` of plan and `hex.md`, nothing to commit, untracked, armed
  finalize, a commit on the trunk refused (`PerSide`, probes: log and
  file). Library API (for P8, P9, P13): `args`, `review_write`,
  `read`, `clean`, `write_atomic` (the plan's own `.name.tmp` then
  rename, `plan.py:383-397`), `resolve`, `ID_RE`, `file_tokens`, each
  with a unit test.
- **C-014** `width [--kind --items --plan --preference --cores-per-worker
  --ram-per-worker-gb --disk-per-worker-gb]` (`width.py`). Resource reads
  match Python's sources (`/proc/meminfo`, affinity, disk usage, WSL
  probes) and are masked in scenarios. Catalogue: each `bound_by`, items
  from `--items` and from `--plan`, preference from flag and from config,
  a bad `--preference` exiting 2 with the Python's JSON, `--kind free`.
  `inputs` carries floats (`ram_gb`, `disk_free_gb`, the per-worker
  values), which C-2906 asks a golden for before T8; text mode prints
  them with Python's float `repr`. Library API (for P10): `width`,
  `cores`.
- **C-015** `finalize preflight|arm|inert|route|recompose|verify-series|forge|git`
  (`finalize.py`). `GIT_ALLOWED` is frozen; `git` passes through only its
  subcommands and refuses an unsafe refspec with exit 2. Each write runs
  `PerSide` with probes for refs and log; `<git-common-dir>/hex/finalize.log`
  is probed with `<TS>`. Network calls run against a fixture-local bare
  remote; forge reads run against stub CLIs. Every halt has a text-mode
  invocation (C-2919 text goldens) whose `Fix:` hint names `<HEX>`.
- **C-016** `doctor [--fix]` (`doctor.py`), without the C-2920 checks. The
  13 check ids (`sandbox`, `git-version`, `forge-merge`, `allow-rule`,
  `unattended`, `ignore-local`, `ignore-versioned`, `pointers`, `driver`,
  `rewrite-hook`, `guard`, `finder`, `adversary`) and their statuses
  match. Library API (for P11): `settings_files`, `guard_probe`
  (`_guard`), `allow` (`_allow`), `allow_rule`, `driver_source`. The allow rule is
  `Bash(<INVOCATION> *)`; `--fix` writes the compiled constant (divergence
  under a debug `HEX_INVOCATION`, declared in its scenario) and removes an
  allow rule an earlier fix wrote for `python3 <path>/hex.py` or another
  `<V>` (C-2905; a binary-only scenario with the expected result).
  `hex-drive.js` is written from the embedded `drive.js` and compared by
  sha256. Machine facts (git version, `bwrap`, platform) are masked.
  Text mode is a C-2919 text golden verb.
- **C-017** `worktree add PLAN PIPELINE`, `worktree commit --worktree -m
  [--step] PATHS`, `worktree merge-order PLAN`, `worktree reap [PLAN]`
  (`worktree.py`), and the library functions `graph`, `chain_state`,
  `done_steps`. Git runs with `worktree.py`'s environment filter and
  timeout. Catalogue (`PerSide`, probes for branches, worktree list,
  plan file and log): first add, add with dependency merges and the retry,
  update, unchanged; commit with and without `--step`, out-of-set paths
  refused; merge-order words (failed, merged, missing, incomplete, ready,
  blocked) and out-of-set files; reap remove, keep with each reason, mark.
  Library API (for P10, P13): `graph`, `chain_state`, `done_steps`, `add`,
  `WAVE`.
- **C-018** `brief PLAN STEP`, `next PLAN [--driver]` and
  `config resolve --announce [--plan PLAN]` (`brief.py`). Brief text uses
  the embedded worker roles and the skill-relative path of `builder.md`;
  step commands carry `<INVOCATION>`. Catalogue: first step creating the
  worktree (`PerSide`), a later step, a contract-wave step, a step already
  committed, each refusal; `next` batch, stranded, complete, a bad graph,
  `--driver` in both modes; announce with and without `hex.md`, with a
  plan, federated. Text mode for `brief` and the announce block (C-2919).
  Library API (for P13): `scan` (`brief._scan`).
- **C-019** `handoff [--mode MODE]` (`handoff.py`). Catalogue: each token
  and decision, every mode a shipped file passes (text mode each, C-2919),
  armed and inert refs, open goals, locking discussions.
- **C-020** `goal render|start|check|pause|resume|status|needs`
  (`goal.py`). `goal-session.json` and `goal-needs.json` keep `"v": 1`
  and their keys. The paste names `<INVOCATION>` and the skill-relative
  `hex-loop/assets/goal-prompt.md`, and is checked against the embedded
  file's presence. `needs --apply` writes the compiled allow rule, as
  `doctor --fix` does (C-2904); under a debug `HEX_INVOCATION` that is a
  declared divergence. `hex/tests/test_goal.py` pins the paste's rules
  path (`:110`) and the applied rule (`:529`, `:634`) through
  `spine_expect`. Catalogue: render for each carrier and refusal (limit,
  missing grants), start with and without a session id (`env`), `--rebind`,
  check DONE and NOT DONE with stub `gh` CI states, pause and resume, status
  past the deadline (`<TS>`), needs with `--record`, `--apply` and
  `--check`. Two-way (C-2922): a session Python started is read by
  `hex goal status` and `hex goal check`, and a session `hex goal start`
  wrote is read by `hex.py goal status`, through `setup` runs.
- **C-021** `review anchor|partition|gates|dedup|add|ledger|verdict`
  (`review.py`, `adr_0028`). The ledger keeps `"v": 1`, its keys and
  `gate_rounds`; run directories keep their names. Python `ast` use goes
  through `ruff_python_parser` (Key Decisions). `verdict` exits 0 on every
  verdict; `gates` writes `gates.json` even when blocked. Catalogue: each
  verb's refusals; anchor kinds and fallbacks; partition seats; each gate
  firing and clean (secret shapes, a removed test, fewer and looser
  assertions, an added skip marker, a new mock of the tested module, a
  file that does not parse, dependency pins, agent config); dedup merges;
  add rounds, persistence, oscillation, caps; ledger grade, defer, drop,
  reset; each verdict, `--plan` (probe: the plan). Two-way (C-2922): a
  ledger written by `hex.py review add` is extended by `hex review add`,
  and the reverse.
- **C-022** `hex retro where|read|capture|mine|fold|import|route`
  (`retro.py`, C-2911). Own JSON shapes, exit 0, 2 (invalid input) and
  3 (environment); exit 1 never occurs. Thresholds come from the embedded
  `hex-retro/SKILL.md` § Thresholds; a missing threshold is a build-time
  test failure, not a run-time exit 3. Entry file names keep
  `<YYYYMMDDTHHMMSSZ>-<8 hex>.json`; scenarios normalise the stamp and the
  suffix. Catalogue: each verb's success and every exit 2 and 3 path,
  `mine` over fixture transcripts (`env` sets `CLAUDE_CONFIG_DIR`), `fold`
  decisions file validation and moves (`PerSide`, probes: inbox and
  ledger), `import` all-or-nothing, `route` modes. Two-way (C-2922): an
  entry `retro.py capture` wrote is read by `hex retro read`, and the
  reverse.
- **C-023** `hex guard` (C-2912, `adr_0022`). Reads grim's hook envelope on
  stdin; prints `{"decision": "deny"|"ask", "reason"}` or nothing; exits 0
  on every path it controls. A panic is caught: before the hex-project test
  it prints nothing; after it, PreToolUse gets a deny naming the failure and
  Stop gets nothing. `clippy::print_stdout` is denied in the module. Git
  runs with `guard.py`'s environment scrub, a 2 s per-call timeout and a
  5 s total budget; input bounds as `guard.py:561-626`. Catalogue
  (`program: Guard`, `stdin`): rules A, C, D, E, F and G of `guard.py`'s
  docstring, each denying, asking and passing, for `claude`, `copilot` and
  another client; oversized commands and `hex.md`; a non-hex directory.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | A maintainer runs any ported verb, `hex <verb> ... --json`, in a fixture repository. | The same JSON value in the same key order and the same exit code as `python3 hex/hex-core/scripts/hex.py <verb> ... --json`. | An argparse-invalid argv exits 2 with empty stdout on both. |
| S-002 | A maintainer runs a text-mode verb a skill calls without `--json` (`status`, `handoff --mode`, `goal render`, `brief`, `config resolve --announce`, `doctor`, `kb lint`, a `finalize` halt). | The same stdout bytes as the Python spine, with the self-invocation shown as `<HEX>` after normalisation. | A halt prints its `Error:` and `Fix:` lines and exits 1 on both. |
| S-003 | A maintainer runs `task rust:parity`. | Every `parity_*` test and the pytest suite with every marked verb repointed pass. | A divergence fails with scenario, argv, JSON pointer and both values; a missing `python3` fails, never skips. |
| S-004 | A skill names a verb the binary lacks (`hex decide`). | Exit 2, empty stdout, the C-2909 two lines on stderr. `hex version --json` reports `contract` 1. | `hex --root /no/such status` exits 2 with empty stdout. |
| S-005 | The hook runs `hex guard` with a PreToolUse envelope for `git commit` on a branch with an armed finalize ref. | One deny object on stdout, exit 0, as `guard.py`. | A malformed envelope prints nothing and exits 0; a panic after the hex test prints a deny. |
| S-006 | An agent runs `hex retro capture ...` and then `retro.py read`. | `retro.py` reads the entry the binary wrote, and `hex retro read` reads one `retro.py` wrote. | A missing `--what` exits 2 with the Python's JSON error. |
| S-007 | A goal loop started by `hex.py goal start` is checked by `hex goal check`. | The binary reads the Python session file and answers as `hex.py goal check` does. | A session file with another `v` is refused by both. |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T2P1 | Covers C-009, S-001, S-002 (`kb`) | `crates/hex/src/kb/`, `crates/hex-testkit/src/scenarios/verbs/kb.rs`, `crates/hex/tests/ported/kb` | 1 | — | | merged |
| T2P2 | Covers C-010, S-001 (`agents`) | `crates/hex/src/agents/`, `crates/hex-testkit/src/scenarios/verbs/agents.rs`, `crates/hex/tests/ported/agents` | 1 | — | | merged |
| T2P3 | Covers C-011, S-001 (`config resolve`, `config check`) | `crates/hex/src/config/`, `crates/hex-testkit/src/scenarios/verbs/config.rs` | 1 | — | hard | merged |
| T2P4 | Covers C-012 (`forge` library) | `crates/hex/src/forge/` | 1 | — | | merged |
| T2P5 | Covers C-013, S-001 (`plan`) | `crates/hex/src/plan/`, `crates/hex-testkit/src/scenarios/verbs/plan.rs`, `crates/hex/tests/ported/plan` | 1 | — | | merged |
| T2P6 | Covers C-015, S-001, S-002 (`finalize`) | `crates/hex/src/finalize/`, `crates/hex-testkit/src/scenarios/verbs/finalize.rs`, `crates/hex/tests/ported/finalize` | 2 | T2P4 | | merged |
| T2P7 | Covers C-016, S-001, S-002 (`doctor`) | `crates/hex/src/doctor/`, `crates/hex-testkit/src/scenarios/verbs/doctor.rs`, `crates/hex/tests/ported/doctor`, `hex/tests/test_doctor.py` | 2 | T2P3, T2P4 | | merged |
| T2P8 | Covers C-014, S-001 (`width`) | `crates/hex/src/width/`, `crates/hex-testkit/src/scenarios/verbs/width.rs`, `crates/hex/tests/ported/width` | 2 | T2P3, T2P5 | | merged |
| T2P9 | Covers C-017, S-001 (`worktree`) | `crates/hex/src/worktree/`, `crates/hex-testkit/src/scenarios/verbs/worktree.rs`, `crates/hex/tests/ported/worktree` | 2 | T2P5 | | merged |
| T2P10 | Covers C-018, S-001, S-002 (`brief`, `next`, `config resolve --announce`) | `crates/hex/src/brief/`, `crates/hex-testkit/src/scenarios/verbs/brief.rs`, `crates/hex/tests/ported/brief`, `crates/hex/tests/ported/next`, `crates/hex/tests/ported/config` | 3 | T2P2, T2P3, T2P8, T2P9 | | merged |
| T2P11 | Covers C-020, S-001, S-002, S-007 (`goal`) | `crates/hex/src/goal/`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `crates/hex/tests/ported/goal`, `hex/tests/test_goal.py` | 4 | T2P4, T2P7, T2P10 | | merged |
| T2P12 | Covers C-019, S-001, S-002 (`handoff`) | `crates/hex/src/handoff/`, `crates/hex-testkit/src/scenarios/verbs/handoff.rs`, `crates/hex/tests/ported/handoff` | 4 | T2P10 | | merged |
| T2P13 | Covers C-021, S-001 (`review`) | `crates/hex/src/review/`, `crates/hex-testkit/src/scenarios/verbs/review.rs`, `crates/hex/tests/ported/review` | 5 | T2P5, T2P9, T2P10, T2P11 | hard | merged |
| T2P14 | Covers C-022, S-006 (`hex retro`) | `crates/hex/src/retro/`, `crates/hex-testkit/src/scenarios/verbs/retro.rs`, `crates/hex/tests/ported/retro`, `hex/tests/test_retro.py` | 6 | T2P13 | | merged |
| T2P15 | Covers C-023, S-005 (`hex guard`) | `crates/hex/src/guard/`, `crates/hex/src/git.rs`, `crates/hex-testkit/src/scenarios/verbs/guard.rs`, `crates/hex/tests/ported/guard`, `hex/tests/test_guard.py` | 6 | T2P13 | review | merged |

The contract wave covers C-001 to C-008, S-003 and S-004; every pipeline
consumes it.

```mermaid {title="T2 pipeline waves" desc="A contract wave comes first, then the spine verb ports (kb, agents, config, forge, plan) in wave 1 and finalize, doctor, width and worktree in wave 2, with later pipelines after."}
graph TD
    W0["Contract wave: verb registry, shared infrastructure, test kit extensions, contract tests"]
    subgraph W1["Wave 1 — parallel"]
        T2P1[T2P1 kb]
        T2P2[T2P2 agents]
        T2P3[T2P3 config]
        T2P4[T2P4 forge]
        T2P5[T2P5 plan]
    end
    subgraph W2["Wave 2 — parallel"]
        T2P6[T2P6 finalize]
        T2P7[T2P7 doctor]
        T2P8[T2P8 width]
        T2P9[T2P9 worktree]
    end
    subgraph W3["Wave 3"]
        T2P10[T2P10 brief, next, announce]
    end
    subgraph W4["Wave 4 — parallel"]
        T2P11[T2P11 goal]
        T2P12[T2P12 handoff]
    end
    subgraph W5["Wave 5"]
        T2P13[T2P13 review]
    end
    subgraph W6["Wave 6 — parallel"]
        T2P14[T2P14 retro]
        T2P15[T2P15 guard]
    end
    W0 --> T2P1 & T2P2 & T2P3 & T2P4 & T2P5
    T2P4 --> T2P6
    T2P3 --> T2P7
    T2P4 --> T2P7
    T2P3 --> T2P8
    T2P5 --> T2P8
    T2P5 --> T2P9
    T2P2 --> T2P10
    T2P3 --> T2P10
    T2P8 --> T2P10
    T2P9 --> T2P10
    T2P4 --> T2P11
    T2P7 --> T2P11
    T2P10 --> T2P11
    T2P10 --> T2P12
    T2P5 --> T2P13
    T2P9 --> T2P13
    T2P10 --> T2P13
    T2P11 --> T2P13
    T2P13 --> T2P14
    T2P13 --> T2P15
```

**Critical path:** T2P5 → T2P9 → T2P10 → T2P11 → T2P13 → T2P14 (after the contract wave; `review` and `retro` are the two largest modules)

**Shippable after wave:** 6 — the binary answers every spine verb, `hex
retro` and `hex guard` at parity, proven by the test kit and the repointed
pytest suite, while every skill still calls Python. Earlier waves leave
verbs that return the not-ported refusal; no user runs the binary before
T8, so nothing ships before wave 6 either.

**Parallelization justification:** fifteen file-disjoint pipelines; the
waves are narrower than file-disjointness allows only where `adr_0029`
decision 13 or a real call orders them (`brief` calls `worktree`, `width`,
`agents` and `config`; `review` calls `brief`, `plan` and `worktree`).
Waves 3 and 5 hold one pipeline each for that reason.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits the verb registry, the
> shared infrastructure, the test kit extensions and the contract tests;
> inside each step the work is Specify → Implement. A pipeline's first step
> writes its scenario catalogue from the Python module, branch by branch,
> and runs it once against the Python oracle; later steps implement until
> the parity test passes. **Step feedback** is the only inner check: a step
> runs the tests it wrote or touched once, with the narrowest command
> (`cargo nextest run -p hex --test parity_<family> --locked`). Steps
> follow the installed `rust-quality`, `rust-cargo` and `code-docs` rules
> and the `ux-cli` and `ux-agent-interfaces` skills, with the exceptions
> `adr_0029` records (exit 2 for usage, `Error:`/`Fix:` spelling, no JSON
> error envelope on exit 2). A divergence found in the Python spine is not
> fixed there: the binary matches it, and the step's result names it.

### Contract wave

Starts from the tree where track T1's P2 merged: the first item records
P2's merge SHA and the real paths of the state readers in the Execution
Log.

- [x] **Verb registry and stubs:** every verb of C-001 registered, each
  family a directory whose `mod.rs` holds the clap `Args` (the full argv
  surface from its argparse definition) and `pub(crate) fn run(ctx, args)
  -> Outcome` returning the not-ported refusal; `config::run` dispatches
  `--announce` to `brief::announce_cli`, a stub in `brief/mod.rs`; the
  dependencies of Key Decisions declared (each checked against the
  crates.io API, DEP-01), the not-yet-used ones in
  `[package.metadata.cargo-shear] ignored`.
  - Files: `crates/hex/src/cli.rs`, `crates/hex/src/main.rs`, `crates/hex/src/lib.rs`, `crates/hex/src/kb/mod.rs`, `crates/hex/src/agents/mod.rs`, `crates/hex/src/config/mod.rs`, `crates/hex/src/forge/mod.rs`, `crates/hex/src/plan/mod.rs`, `crates/hex/src/width/mod.rs`, `crates/hex/src/finalize/mod.rs`, `crates/hex/src/doctor/mod.rs`, `crates/hex/src/worktree/mod.rs`, `crates/hex/src/brief/mod.rs`, `crates/hex/src/goal/mod.rs`, `crates/hex/src/handoff/mod.rs`, `crates/hex/src/review/mod.rs`, `crates/hex/src/retro/mod.rs`, `crates/hex/src/guard/mod.rs`, `crates/hex/src/version.rs`, `crates/hex/Cargo.toml`, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `clippy-warn-baseline.json`
  - Covers: C-001, C-003
- [x] **Output layer, invocation and embedding:** implemented with unit
  tests.
  - Files: `crates/hex/src/envelope.rs`, `crates/hex/src/invocation.rs`, `crates/hex/src/embedded.rs`
  - Covers: C-002, C-003, C-004
- [x] **Python-compatible helpers and the subprocess runner:** implemented
  with their ground-truth tables.
  - Files: `crates/hex/src/py.rs`, `crates/hex/src/proc.rs`, `crates/hex/src/pycompat.rs`
  - Covers: C-005
- [x] **Shared helpers and the state API:** implemented with unit tests;
  state visibility widened, missing readers ported literally.
  - Files: `crates/hex/src/fsutil.rs`, `crates/hex/src/refs.rs`, `crates/hex/src/report.rs`, `crates/hex/src/state/mod.rs`, `crates/hex/src/state/memory.rs`, `crates/hex/src/state/homes.rs`, `crates/hex/src/state/plans.rs`, `crates/hex/src/state/discussions.rs`, `crates/hex/src/state/goals.rs`, `crates/hex/src/state/worktrees.rs`, `crates/hex/src/state/dossier.rs`, `crates/hex/src/git.rs`, `crates/hex/src/status.rs`, `crates/hex/src/state/`
  - Covers: C-006
- [x] **Test kit scenario model:** `PerSide` isolation, ordered and
  `setup` invocations, probes, `stdin`, `env`, `program`, `Step::Stub`.
  - Files: `crates/hex-testkit/src/lib.rs`, `crates/hex-testkit/src/fixture.rs`, `crates/hex-testkit/src/oracle.rs`, `crates/hex-testkit/src/scenarios/mod.rs`
  - Covers: C-007
- [x] **Test kit comparison and catalogues:** normalisation (`<HEX>`, skill
  root, `<TS>`, masks), divergences, golden handling of setup runs and
  probes, the `calls` builder, `verbs::common`, the family catalogue
  modules as empty stubs, and the bad-`--root` divergence on the status
  scenario (exit 2, `adr_0029` C-2906).
  - Files: `crates/hex-testkit/src/compare.rs`, `crates/hex-testkit/src/scenarios/repo.rs`, `crates/hex-testkit/src/scenarios/verbs/mod.rs`, `crates/hex-testkit/src/scenarios/verbs/common.rs`, `crates/hex-testkit/src/scenarios/verbs/kb.rs`, `crates/hex-testkit/src/scenarios/verbs/agents.rs`, `crates/hex-testkit/src/scenarios/verbs/config.rs`, `crates/hex-testkit/src/scenarios/verbs/plan.rs`, `crates/hex-testkit/src/scenarios/verbs/width.rs`, `crates/hex-testkit/src/scenarios/verbs/finalize.rs`, `crates/hex-testkit/src/scenarios/verbs/doctor.rs`, `crates/hex-testkit/src/scenarios/verbs/worktree.rs`, `crates/hex-testkit/src/scenarios/verbs/brief.rs`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `crates/hex-testkit/src/scenarios/verbs/handoff.rs`, `crates/hex-testkit/src/scenarios/verbs/review.rs`, `crates/hex-testkit/src/scenarios/verbs/retro.rs`, `crates/hex-testkit/src/scenarios/verbs/guard.rs`, `crates/hex-testkit/src/scenarios/`, `crates/hex-testkit/Cargo.toml`
  - Covers: C-007
- [x] **Contract tests and wiring:** written from C-001 to C-008, not from
  the stubs.
  - Files: `crates/hex/tests/cli_contract.rs`, `crates/hex/tests/corpus_parity.rs`, `crates/hex/tests/parity_kb.rs`, `crates/hex/tests/parity_agents.rs`, `crates/hex/tests/parity_config.rs`, `crates/hex/tests/parity_plan.rs`, `crates/hex/tests/parity_width.rs`, `crates/hex/tests/parity_finalize.rs`, `crates/hex/tests/parity_doctor.rs`, `crates/hex/tests/parity_worktree.rs`, `crates/hex/tests/parity_brief.rs`, `crates/hex/tests/parity_goal.rs`, `crates/hex/tests/parity_handoff.rs`, `crates/hex/tests/parity_review.rs`, `crates/hex/tests/parity_retro.rs`, `crates/hex/tests/parity_guard.rs`, `crates/hex/tests/ported/status`, `crates/hex-testkit/tests/testkit_contract.rs`, `hex/tests/conftest.py`, `hex/tests/test_spine_repoint.py`, `taskfiles/rust.taskfile.yml`, `.github/workflows/rust-ci.yml`
  - Covers: C-001 (every verb in `--help`; an argparse-invalid argv per
    verb exits 2 with empty stdout; unknown verb and the C-2909 lines; bad
    `--root` 2; `selftest` unknown; 101 through a test-only panic seam
    compiled under `debug_assertions`; 141 with a closed pipe), C-002
    (envelope order, explicit codes, `Raw`, the exit-1-never-empty
    invariant), C-003, C-004, C-007, C-008 (`spine_expect`,
    `rust:parity:verb`), S-003, S-004. `cli_contract.rs`'s P2 test that
    `--help` omits unported verbs is replaced by the every-verb test.

Check: `cargo check --workspace --all-targets --locked`,
`cargo clippy --workspace --all-targets --locked -- -D warnings`,
`task rust:shear` and `task rust:suppressions` pass; the unit tests of the
shared infrastructure, `testkit_contract.rs`, `status_parity`,
`test_spine_repoint.py` and every `parity_*` test (vacuous while no
family marker exists) pass.

### Pipeline steps

A **sweep** is `task rust:parity:verb VERB=<v>` (C-008): the family's
`parity_<family>` test, then the pytest suite with every marked verb and
`<v>` repointed and `HEX_INVOCATION` set. A pipeline's last step runs its
sweep and adds its marker files.

- [ ] **Step T2P1.1:** `kb` catalogue per C-009, from `kb.py` and
  `hex.py:69-96` branch by branch; run once against the Python oracle.
  - Files: `crates/hex-testkit/src/scenarios/verbs/kb.rs`
  - Covers: C-009
- [ ] **Step T2P1.2:** Port `kb lint` and `kb index` (ADR, plan, research and
  index checks, budgets, contract-id readers, DESIGN words); the five
  lookaround regexes rewritten by hand. Sweep `kb`, plus the `kb lint`
  half of `corpus_parity`; add the marker.
  - Files: `crates/hex/src/kb/`, `crates/hex/tests/ported/kb`
  - Covers: C-009, S-001, S-002
- [ ] **Step T2P2.1:** `agents` catalogue per C-010; port `agents` and
  `agents render` from the embedded worker files, with the Library API;
  sweep `agents` and add the marker.
  - Files: `crates/hex-testkit/src/scenarios/verbs/agents.rs`, `crates/hex/src/agents/`, `crates/hex/tests/ported/agents`
  - Covers: C-010, S-001
- [ ] **Step T2P3.1:** `config` catalogue per C-011, from `config.py`
  branch by branch.
  - Files: `crates/hex-testkit/src/scenarios/verbs/config.rs`
  - Covers: C-011
- [ ] **Step T2P3.2:** Port the restricted YAML reader and the vocabulary
  (keys, versions, sources, line numbers), line by line from `config.py`.
  - Files: `crates/hex/src/config/`
  - Covers: C-011
- [ ] **Step T2P3.3:** Port `resolve` (classes from the embedded `models.md`,
  roles from `workers.md`, tier files), the announcements and warnings it
  carries, and its text lines.
  - Files: `crates/hex/src/config/`
  - Covers: C-011, S-001
- [ ] **Step T2P3.4:** Port `check`, every error and warning id, and
  `get_close_matches`. Run `parity_config`, then `test_config.py` with
  `config` repointed, deselecting by node id the tests whose `hex_run`
  argv carries `--announce` (listed in the step result). No marker: P10
  adds it.
  - Files: `crates/hex/src/config/`
  - Covers: C-011, S-001
- [ ] **Step T2P4.1:** Port `forge` with Rust tests ported case by case from
  `hex/tests/test_forge.py`, using stub `gh`/`glab` scripts in a temporary
  `bin` directory.
  - Files: `crates/hex/src/forge/`
  - Covers: C-012
- [ ] **Step T2P5.1:** `plan` catalogue per C-013 (`PerSide` for
  `transition` and `commit`).
  - Files: `crates/hex-testkit/src/scenarios/verbs/plan.rs`
  - Covers: C-013
- [ ] **Step T2P5.2:** Port `plan lint` and `plan args` (the graph, waves,
  chains, critical path, ready set) and the Library API readers.
  - Files: `crates/hex/src/plan/`
  - Covers: C-013
- [ ] **Step T2P5.3:** Port `plan transition`, `plan commit`, `write_atomic`
  and `review_write`. Sweep `plan`, plus the `plan lint` half of
  `corpus_parity`; add the marker.
  - Files: `crates/hex/src/plan/`, `crates/hex/tests/ported/plan`
  - Covers: C-013, S-001
- [ ] **Step T2P6.1:** `finalize` catalogue per C-015, with a bare remote
  and stub forge CLIs from `verbs::common`; a text invocation for every
  halt.
  - Files: `crates/hex-testkit/src/scenarios/verbs/finalize.rs`
  - Covers: C-015
- [ ] **Step T2P6.2:** Port `preflight`, `route`, `verify-series`, `forge`
  (the read side, the halt table and the rungs).
  - Files: `crates/hex/src/finalize/`
  - Covers: C-015
- [ ] **Step T2P6.3:** Port `arm`, `inert`, `recompose`, `git` with
  `GIT_ALLOWED`, the refspec check and `finalize.log`. Sweep `finalize`;
  add the marker.
  - Files: `crates/hex/src/finalize/`, `crates/hex/tests/ported/finalize`
  - Covers: C-015, S-001, S-002
- [ ] **Step T2P7.1:** `doctor` catalogue per C-016, including the
  binary-only rule-replacement scenario.
  - Files: `crates/hex-testkit/src/scenarios/verbs/doctor.rs`
  - Covers: C-016
- [ ] **Step T2P7.2:** Port `doctor` and `--fix` (settings files, allow rule
  per C-2905, drive.js from the embedded copy, guard probe, symlink-escape
  refusal) with the Library API. Sweep `doctor`; a test in
  `test_doctor.py` that pins the written rule reads its expected value
  through `spine_expect`, and nothing else in that file changes. Add the
  marker.
  - Files: `crates/hex/src/doctor/`, `hex/tests/test_doctor.py`, `crates/hex/tests/ported/doctor`
  - Covers: C-016, S-001, S-002
- [ ] **Step T2P8.1:** `width` catalogue per C-014 with masks; port `width`
  with the Library API; sweep `width` and add the marker.
  - Files: `crates/hex-testkit/src/scenarios/verbs/width.rs`, `crates/hex/src/width/`, `crates/hex/tests/ported/width`
  - Covers: C-014, S-001
- [ ] **Step T2P9.1:** `worktree` catalogue per C-017 (`PerSide`, probes).
  - Files: `crates/hex-testkit/src/scenarios/verbs/worktree.rs`
  - Covers: C-017
- [ ] **Step T2P9.2:** Port the plan step parser, `graph`, `done_steps`,
  `chain_state`, `merge-order`.
  - Files: `crates/hex/src/worktree/`
  - Covers: C-017
- [ ] **Step T2P9.3:** Port `add` (feature branch, dependency merges, the
  retry, the plan's Feature-branch line), `commit` (the `Hex-Step:`
  trailer) and `reap`. Sweep `worktree`; add the marker.
  - Files: `crates/hex/src/worktree/`, `crates/hex/tests/ported/worktree`
  - Covers: C-017, S-001
- [ ] **Step T2P10.1:** `brief` catalogue per C-018, including `next`,
  `--driver` and the announce block.
  - Files: `crates/hex-testkit/src/scenarios/verbs/brief.rs`
  - Covers: C-018
- [ ] **Step T2P10.2:** Port `brief` (preconditions, worktree preparation,
  scratch directory, test and commit commands, role text) and `next`
  with `--driver`.
  - Files: `crates/hex/src/brief/`
  - Covers: C-018
- [ ] **Step T2P10.3:** Port `announce`, `announce_cli` and `scan`. Sweep
  `brief`, then with `next` and `config` also repointed; add the three
  markers.
  - Files: `crates/hex/src/brief/`, `crates/hex/tests/ported/brief`, `crates/hex/tests/ported/next`, `crates/hex/tests/ported/config`
  - Covers: C-018, S-001, S-002
- [ ] **Step T2P11.1:** `goal` catalogue per C-020, including the two-way
  session scenarios through `setup` runs and stub `gh` CI states.
  - Files: `crates/hex-testkit/src/scenarios/verbs/goal.rs`
  - Covers: C-020, S-007
- [ ] **Step T2P11.2:** Port `render` and `needs` (grants, carriers, the
  paste with `<INVOCATION>`, settings `--apply`).
  - Files: `crates/hex/src/goal/`
  - Covers: C-020
- [ ] **Step T2P11.3:** Port `start`, `check`, `pause`, `resume`, `status`
  and the session file. Sweep `goal`; the three pins of `test_goal.py`
  that C-020 names read their expected values through `spine_expect`, and
  nothing else in that file changes. Add the marker.
  - Files: `crates/hex/src/goal/`, `hex/tests/test_goal.py`, `crates/hex/tests/ported/goal`
  - Covers: C-020, S-001, S-002, S-007
- [ ] **Step T2P12.1:** `handoff` catalogue per C-019 with a text
  invocation per mode; port `handoff`; sweep `handoff` and add the marker.
  - Files: `crates/hex-testkit/src/scenarios/verbs/handoff.rs`, `crates/hex/src/handoff/`, `crates/hex/tests/ported/handoff`
  - Covers: C-019, S-001, S-002
- [ ] **Step T2P13.1:** `review` catalogue per C-021, from the module
  docstring and each verb's branches; the two-way ledger scenarios.
  - Files: `crates/hex-testkit/src/scenarios/verbs/review.rs`
  - Covers: C-021
- [ ] **Step T2P13.2:** Port identity and git plumbing, `Range`, diff
  loading and untracked caps (`review.py:336-695`).
  - Files: `crates/hex/src/review/`
  - Covers: C-021
- [ ] **Step T2P13.3:** Port secret shapes and redaction
  (`review.py:696-769`), `anchor` and `partition`.
  - Files: `crates/hex/src/review/`
  - Covers: C-021
- [ ] **Step T2P13.4:** Port findings, `dedup`, the ledger, `add` and
  `ledger` (`review.py:770-1036`, `1686-1772`).
  - Files: `crates/hex/src/review/`
  - Covers: C-021
- [ ] **Step T2P13.5:** Port the Python test gate and `_symbol` through
  `ruff_python_parser` (`review.py:1280-1437`, `770-794`).
  - Files: `crates/hex/src/review/`
  - Covers: C-021
- [ ] **Step T2P13.6:** Port the other gates (secret, line rules, dependency
  pins, agent config) and `gates` (`review.py:1237-1279`, `1438-1685`).
  - Files: `crates/hex/src/review/`
  - Covers: C-021
- [ ] **Step T2P13.7:** Port `verdict` with `--plan`. Sweep `review`; add
  the marker.
  - Files: `crates/hex/src/review/`, `crates/hex/tests/ported/review`
  - Covers: C-021, S-001
- [ ] **Step T2P14.1:** `retro` catalogue per C-022 (`program: Retro`,
  normalised entry names, two-way entries).
  - Files: `crates/hex-testkit/src/scenarios/verbs/retro.rs`
  - Covers: C-022, S-006
- [ ] **Step T2P14.2:** Port paths, inbox, entries, thresholds from the
  embedded `SKILL.md`, `where`, `read`, `capture` (`retro.py:183-523`).
  - Files: `crates/hex/src/retro/`
  - Covers: C-022
- [ ] **Step T2P14.3:** Port `import` and `route` (`retro.py:1015-1135`).
  - Files: `crates/hex/src/retro/`
  - Covers: C-022
- [ ] **Step T2P14.4:** Port `mine` and `fold` (`retro.py:524-1014`). Run
  `parity_retro`; give `test_retro.py`'s `Sandbox` an opt-in that runs
  `HEX_SPINE_BIN retro <verb>` when `retro` is in `HEX_SPINE_VERBS`, and
  sweep `retro` with it on; add the marker.
  - Files: `crates/hex/src/retro/`, `hex/tests/test_retro.py`, `crates/hex/tests/ported/retro`
  - Covers: C-022, S-006
- [ ] **Step T2P15.1:** `guard` catalogue per C-023 (`program: Guard`,
  `stdin`).
  - Files: `crates/hex-testkit/src/scenarios/verbs/guard.rs`
  - Covers: C-023
- [ ] **Step T2P15.2:** Port the envelope reader, shell segmenting, the
  time-bounded git runner and the panic catch, over `crate::state`
  (`guard.py:134-269`, `699-748`).
  - Files: `crates/hex/src/guard/`
  - Covers: C-023, S-005
- [ ] **Step T2P15.3:** Port rules A to G (`guard.py:270-698`). Run
  `parity_guard`; the two subprocess tests of `test_guard.py` run
  `HEX_SPINE_BIN guard` when `guard` is in `HEX_SPINE_VERBS`; sweep
  `guard` and add the marker.
  - Files: `crates/hex/src/guard/`, `crates/hex/src/git.rs`, `hex/tests/test_guard.py`, `crates/hex/tests/ported/guard`
  - Covers: C-023, S-005

### Integration and review

- [x] All pipelines merged; `Cargo.lock` unchanged since the contract wave;
  `[package.metadata.cargo-shear] ignored` emptied in
  `crates/hex/Cargo.toml` and `task rust:shear` green.
- [x] `HEX_SPINE_VERBS` equals every verb: no not-ported refusal remains
  (`grep -rn "is not ported yet" crates/hex/src` finds nothing).
- [x] Integration gate, concurrent with the review: `task rust:verify`
  (every `parity_*`, `corpus_parity`, the full pytest suite against the
  binary), `task hex:verify`, `task publish -- --dry-run`; `kb lint` clean.
- [x] `/hex-review` over the landed range.
- [x] Documentation updates: none; no published page or skill text changes
  in this track.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---|---|---|
| jiff | 1.x | local date and UTC stamps (`kb`, `finalize`, `goal`, `retro`) |
| sha2 | current stable | `drive.js` hash, review fingerprints, retro digests |
| toml | current stable | retro reads `grimoire.lock` |
| dunce | current stable | canonical paths without `\\?\` (C-2919) |
| rand | 0.10 | retro's 4-byte entry suffix |
| tempfile | current stable, now a normal dependency | atomic writes |
| ruff_python_parser, ruff_python_ast | `=0.0.23` | `review` Python test gate and `_symbol` |

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| python3 and pytest | Available | the oracle and the repointed suite |
| git | Available | fixtures and every git-reading verb |

## Rollback Plan

1. Every pipeline is one merge; revert it, and its verb returns the
   not-ported refusal. The contract wave reverts last.
2. No skill, rule, hook or installed copy changes, so nothing else moves.
3. Verify: `task rust:verify` and `task hex:verify` green on the reverted
   tree.

## Risks

| Risk | Mitigation |
|---|---|
| Python and Rust text semantics differ (`splitlines`, `strip`, `\w`, `$` before a trailing newline, `%r`). | C-005 helpers with Python ground-truth tables; each lookaround and `$` site checked by its pipeline. |
| `ruff_python_parser` is a 0.0.x internal crate whose AST changes between releases. | Exact pin; the gate scenarios fail on a breaking change; the gate is one function to swap. |
| Writing verbs compared on separate fixtures hide a difference in what each side wrote. | Probes compare files, refs and log after every `PerSide` scenario. |
| Machine facts (cores, RAM, disk, git version, `~/.claude`) make parity flaky. | Masks in scenarios; the isolated home from `plan_m1` C-005. |
| `date.today()` and UTC stamps cross midnight between the two runs. | `<TS>` normalisation; dates in scenarios far from today. |
| The test gate scenarios depend on what CPython's `ast` accepts on the machine's Python. | Scenarios use syntax valid on Python 3.9 and later; the unparseable case uses a plain syntax error. |
| A pipeline needs a shared file the contract wave owns. | The step returns `infeasible` naming the file; the orchestrator amends the contract wave in an Execution Log entry, never in a pipeline. |

## Open Questions

- [NEEDS CLARIFICATION: `adr_0029` assigns the C-2920 `doctor` checks
  and the Windows pytest run of C-2919 to no track step.]
  Recommended: T8 — both probe the ocx installation and the released
  binary that T8 creates; this plan keeps `doctor` at Python parity and
  leaves Windows CI alone.

## Checklist

### Before Starting

- [ ] Spec/ADR approved (`adr_0029` Accepted)
- [ ] Track T1 pipeline P2 merged into `hex/hex-web-console`
- [ ] Feature branch resolved (`hex/hex-web-console`)

### Before PR

- [ ] All tests passing
- [ ] No linting errors
- [ ] Documentation updated
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] No merge conflicts

## Execution Log

- 2026-12-05 — Run start (unattended, degraded runtime: no current
  `hex-drive` copy). Track T1 pipeline P2 merged as `20e8446` (fix pass
  `aba8a10`); T1 done at `Reviewed: 0a09037`.
- 2026-12-05 — Pipeline ids renamed `P<n>` to `T2P<n>` in the table, the
  step lines, the mermaid graph and the critical path (prose keeps `P<n>`;
  read it as `T2P<n>`, except where it names track T1's P2). Reason: the
  spine puts worktrees at `.agents/worktrees/<pipeline slug>`, and the T3
  component run holds `p<n>` there on the same feature branch.
- 2026-12-05 — Wrapped `Files:` lines unwrapped (the spine reads only the
  first line of a step's `Files:` list): T2P2.1, T2P7.2, T2P10.3 and the
  contract-wave items.
- 2026-12-05 — Spine defect worked around: T1's contract-wave commit
  `4c10eed` carries `Hex-Step: wave` on the shared feature branch, so
  `next` and `brief` report this plan's wave as done. The wave is run from
  a brief rendered by the spine's own `_render`, in
  `.agents/worktrees/wave` on `hex/plan-hex-web-console-t2-spine-port--wave`,
  and no pipeline step starts before the wave merges. Retro entry filed.
- 2026-12-05 — The contract wave runs as three workers in its one
  worktree: (A) `crates/hex/` infrastructure and stubs (items 1 to 4),
  (B) the test kit (items 5 and 6) in parallel with A, (C) contract tests
  and wiring (item 7) after both.
- 2026-12-05 — Contract-wave file set amended: `crates/hex/src/pycompat.rs`
  (T1's helper module, which C-005 moves into `py.rs`), all of
  `crates/hex/src/state/`, all of `crates/hex-testkit/src/scenarios/`,
  `crates/hex-testkit/Cargo.toml`, `deny.toml` and
  `clippy-warn-baseline.json`.
- 2026-12-05 — T1 carry-forwards decided, parity first: refusal text
  filters control characters exactly as the Python verb does and no more
  (hardening is T8's, when call sites flip); `core.fsmonitor=false` only
  where the Python passes it (`guard`); Windows home paths go through
  `dunce` (C-2919), proven by CI later, no local host; home names stay
  strings keyed as the Python JSON keys them, no typed enum (a JSON key
  change would break parity); the `adr_0029` carry-forwards stay as the
  record's dated amendment states them.
- 2026-12-05 — Contract wave merged as `e4ae022` (A `7b5ea9d`, B
  `efa786d`, C `165b0a5`). State readers keep T1's paths, none renamed:
  `state::memory::{find_memory, section, pointers, MEMORY}`,
  `state::homes::{homes, TICK_RE}` (now `pub(crate)`, the dossier copy
  removed), `state::plans::{plan_status, pipeline_table}`,
  `state::discussions`, `state::worktrees::{backup_refs, worktrees}`,
  `state::goals`, `state::dossier` (`bounded` widened), `crate::git::{run,
  run_with, toplevel, current_branch, is_git}`, `crate::py::rel`,
  `crate::status::status`; `pycompat.rs` became `py.rs`. Python's
  `state.get` named in C-006 is a local dict in `config.py`, not a reader.
  Wave decisions: `Outcome::Refused { stderr, code }` carries the
  not-ported refusal; a debug-only `HEX_TEST_PANIC` seam proves exit 101;
  bad `--root` exits 2 for every verb but `retro`, `guard` and `version`;
  the test kit's binary side runs with `HEX_INVOCATION=hex-testkit-invocation`
  and both sides normalise to `<HEX>`; `HEX_SPINE_VERBS` is comma separated;
  `spine_expect` follows the verb of the test's last `hex_run`;
  `corpus_parity` runs on a fixture copy of the tracked records, each half
  gated on its verb's marker. `lib.rs` carries a crate-level
  `#![expect(dead_code)]` until the integration step. The lock was
  regenerated at the merge from the feature side plus the wave's
  dependencies (a root `Cargo.toml` conflict with `rust-embed` and `zstd`
  of the T3 run, both kept).
- 2026-12-05 — Wave Check: `cargo check` and `clippy -D warnings` green,
  223 nextest tests green, `rust:parity` Rust half 34/34, pytest with
  `status` repointed 1646 passed and 1 timing failure under load
  (`test_guard.py::test_latency_one_decision`, passes alone). Red and not
  this plan's: `task rust:shear` (`comrak`, a probe-run dev dependency) and
  `task rust:suppressions` (16 on the feature branch before this wave, the
  10 over the ceiling of 6 all in `crates/hex/tests/probes/`).
- 2026-12-05 — The wave merge commit `e4ae022` also carries files another
  run had staged in the shared index during conflict resolution
  (`.agents/memory/hex.md`, the T7 plans, a research note and the research
  index). Not reverted: the branch moves under concurrent runs, and the
  content is what that run staged. Merges after this one check the index
  before committing. Retro entry filed.
- 2026-12-05 — Waves 1 and 2 (but T2P7) merged: T2P4 `916ca5c`, T2P1
  `f984cb2`, T2P2 `3a0adac`, T2P5 `d4d904f`, T2P3 `6a59709`, T2P9
  `5c0bedc`, T2P6 `1b0744a`, T2P8 `ce66393`. Chains merge as they
  complete rather than all at once at the end, so each later worktree
  starts from merged producers.
- 2026-12-05 — `test_spine_repoint.py`'s python-value case cleared
  `HEX_SPINE_VERBS` itself (`8053518`): it sampled `kb`, which the `kb`
  sweep repoints (contract-wave file, amended here).
- 2026-12-05 — C-2908 over Python parity for a failing text-mode
  `finalize git`: Python inherits git's stdio and exits 1 with empty
  stdout; the binary adds one line, `Error: git <sub> exited <code>`,
  declared as a divergence on four catalogue invocations.
- 2026-12-05 — `agents render --out <file>`: Python raises a traceback
  (exit 1, empty stdout); the binary exits 1 with an `Error:` line on
  stderr and empty stdout. Not in the catalogue; deferred to review.
- 2026-12-05 — Width bound by disk (about 20 GB free on the machine), so
  wave 2 onwards runs two workers at once.
- 2026-12-05 — T2P9.3 ran `parity_worktree` but not the sweep; the
  orchestrator ran `task rust:parity:verb VERB=worktree` on the feature
  branch: 1698 pytest passed. T2P8.1's sweep reported 118 failures in
  `test_review.py` and `test_spine_repoint.py` under machine load; a rerun
  of both files with `width` repointed passed 209 of 209, so the failures
  were transient.
- 2026-12-05 — `config-limits-big-integer` holds at parity: `Int` keeps
  arbitrary precision; JSON numbers above u64 round to f64 on both sides
  when parsed as values. `test_config.py` with `config` repointed: 148 of
  148 (no `--announce` test to deselect).
- 2026-12-05 — T2P7 merged as `16df004`, T2P10 as `42df416`. Doctor's
  catalogue dropped the drive.js content probe (the oracle side
  normalises the bare `hex.py` inside drive.js to `<HEX>`, so identical
  bytes never compare equal); the `driver` check's sha256 still covers
  the copy. `announce` ports its own `driver_status` from the embedded
  drive.js; deduplication with `doctor::fix::driver_source` is left to
  the review.
- 2026-12-05 — Orchestrator fixes `a3874ee`, found by the contract test
  over the merged catalogues: (1) argparse lets a repeated flag or option
  replace the earlier one, clap refused it: `cli.rs` sets
  `args_override_self` on every command; (2) `config-usage-errors` gained
  JSON invocations; (3) `finalize git` JSON calls put `--json` before the
  git arguments (the runner's trailing flag would reach git), so JSON
  mode is compared for the first time; (4) `testkit_contract`'s both-modes
  check accepts a `<stem>-json`/`<stem>-text` scenario pair, since a
  writing call runs once per fixture, and an argv `--json` as JSON mode.
- 2026-12-05 — Orchestrator fixes after the T2P11.1 report: `cfec5c3`
  lists the Python-setup scenarios (`needs_python()` equals the
  scenarios that need Python) instead of forbidding them, and leaves the
  both-modes check to `testkit_contract`; `6e8941a` splits the doctor
  hook and guard tables rather than suppressing `too_many_lines`.
- 2026-12-05 — T2P12 merged as `083f470`. Mid-run `task rust:parity` on
  the feature branch: 34 of 34 Rust parity tests, then 1698 pytest passed
  with every verb ported so far repointed.
- 2026-12-05 — T2P11.3 decisions: the binary's `Checked:` line keeps
  `DONE by <invocation::prefix()> goal check (ci: …)`; the catalogue
  seeds the earlier done line by hand (`DONE by hand`), with no `hex.py`
  token for the oracle normaliser to rewrite; `test_goal.py` reads two
  more values through `spine_expect` beyond C-020's three, namely the
  `Checked:` suffix and the allow-rule state after `--apply` (the binary
  replaces the rule per C-2905). A stale `hexlib/__pycache__` in the
  worktree broke `test_kb`; sweeps run with `PYTHONDONTWRITEBYTECODE=1`.
- 2026-12-05 — T2P11 merged as `f5a7e34` after T2P11.3 split two long
  goal functions (`b7d5aa8`). `testkit_contract` then failed on two goal
  start scenarios with one mode only; `6e10ffa` splits each into a
  `-json`/`-text` pair (a started session refuses a second start).
  `parity_goal` 2 of 2 on the feature branch. T2P13.1's catalogue
  (`c1cdf56`, 60 scenarios) ran green against the oracle.
- 2026-12-05 — T2P13.2 (`354a822`) stops at `review.py:678`; the secret
  shapes (679-695) moved to T2P13.3, whose title names them. `review/gitio.rs`
  keeps its own `dumps` beside `goal/file.rs`'s private one; hoisting both
  is left to the review. `git::run` decodes lossily with universal
  newlines where Python's `_git` keeps CR in non-UTF-8 output: a gap only
  for non-UTF-8 git output carrying CR.
- 2026-12-05 — T2P13.3 (`57ca381`): `ASSIGN_RE`'s `(?P=q)` backreference
  is written as a two-quote alternation (the regex crate has none; both
  engines are leftmost-first), and `\s` gains `\x1c-\x1f` to match
  Python's white space. A scratch parity run matched 11 of 13 anchor and
  partition scenarios; the other two need `add` and `gates` for setup.
- 2026-12-05 — T2P13.4 (`f51525c`) ports findings, `dedup`, `add` and
  `ledger`, with `_symbol` behind a seam (`review/symbol.rs`) that T2P13.5
  fills. Fixes to earlier review files found by parity: `put` writes
  through a short temp name, because `fsutil::atomic_replace` appends to
  the target name and passed NAME_MAX on a 240-character ledger key;
  `dumps` escapes DEL as `ensure_ascii` does; `--head ""` means HEAD.
  serde_json refuses NaN, Infinity and integers beyond u64 in findings
  input where Python accepts them: deferred to the review.
- 2026-12-05 — T2P13.5 (`fe3578b`): `_symbol` and the Python test gate
  parse through `ruff_python_parser`. Any ruff parse error or a NUL byte
  counts as `SyntaxError`; ruff's version-gated `unsupported_syntax_errors`
  are ignored (the oracle runs 3.14). Lines come from byte offsets, so no
  `ruff_text_size` dependency. Left gaps, none in the catalogue: the
  import map is built in source order where `ast.walk` is breadth-first
  (differs only when one name is imported from two origins), and deep
  nesting has no `RecursionError`.
- 2026-12-05 — T2P13.6 (`72a07ea`): `gates` and the secret, agent-config
  and dependency-pin gates; parity 36 of 60, every failure a `verdict`
  call. A `package.json` holding `NaN` yields no pins (serde_json).
- 2026-12-05 — Suppressions gate (`35aead7`): the port's seven
  suppressions that a split or a helper removes are gone (four
  `case_sensitive_file_extension_comparisons` through `py::endswith`,
  three `too_many_lines` split). Four stay, each justified at its site:
  `struct_excessive_bools` twice (the spine's JSON carries those flags),
  `cast_precision_loss` in `width` (counts stay below 2^53), `expect_used`
  in `py.rs` (a literal pattern). The other suppressions over the ceiling
  are the console and probe runs'.
- 2026-12-05 — T2P13 merged as `8a366a0`; `parity_review` covers all 60
  scenarios and `test_review.py` passes with `review` repointed. The
  sweep found one gap: Python's `json` reads a lone surrogate escape into
  a `str`, serde_json refuses the document. `82b8529` rewrites each
  unpaired surrogate escape to `\u001a` before parsing findings and
  ledgers: a `file` holding it is still rejected; other text echoes
  without it where Python echoes `?`, and a rewritten ledger stores
  `\u001a` where Python keeps `\ud800`. Not in the catalogue.
- 2026-12-05 — T2P15.2 (`cdda871`): guard's envelope reader, segmenting,
  bounded git runner and panic catch. `guard.py` swaps `hexstate.git` for
  its bounded runner, so the state readers it calls run bounded too; the
  Rust state readers call `crate::git::run`. T2P15.3's Files gain
  `crates/hex/src/git.rs` for a scoped runner override that guard
  installs, rather than a second copy of the readers.
- 2026-12-05 — T2P14.2 (`51ef16c`) and T2P14.3 (`2496b11`): retro paths,
  inbox, thresholds from the embedded `SKILL.md`, `where`, `read`,
  `capture`, `import` and `route`; scratch parity 29 of 30 and 16 of 16
  (the miss is a `mine` call). Left gaps, none in the catalogue: NaN,
  Infinity and lone surrogates in input JSON read as bad JSON; nesting
  past 128 levels is a RecursionError where Python allows about 1000; a
  directory named `*.json` in the ledger crashes Python's `import` and is
  skipped by the binary.
- 2026-12-05 — T2P15 merged as `8e08381` (`820d56b`): rules C to G;
  `git.rs` gains a thread-local runner override that guard's `Session`
  installs for one decision, so the state readers run bounded as under
  `hexstate.git = _git`. `parity_guard` green; the sweep with `guard`
  repointed passed 1698. Goal-file JSON faults print Python's
  `JSONDecodeError` text for the two shapes the catalogue covers; other
  shapes keep serde's wording (not in the catalogue).
- 2026-12-05 — T2P14 merged as `fe4ee5c` (`cbc0091`, `3ee1053`): `mine`,
  `fold`, the marker and `Sandbox.run`'s binary opt-in; `parity_retro`
  green. The repointed `test_retro.py` had 7 Python-only failures,
  settled: (1) `hex retro` renders clap's usage error as one `Error:`
  line, the spelling C-2909 keeps and retro.py prints, so the unknown
  subcommand test passes and the capture pin stays unconditional;
  (2) `test_thresholds_unusable_exits_3_before_touching_repo` (5 cases)
  skips when repointed: the binary reads its embedded `SKILL.md`
  thresholds (C-2903) and `retro::thresholds`' unit test fails the build
  on a missing name; (3) `test_selftest_passes` skips when repointed:
  `selftest` checks retro.py itself and is not a ported verb. Repointed:
  124 passed, 6 skipped; Python: 130 passed.
- 2026-12-05 — Integration (`cfe2969`, `ce50c19`): `#![expect(dead_code)]`
  gone from `lib.rs` with the dead helpers it hid; `Outcome::defect` (exit
  2, one `Error:`/`Fix:` pair) replaces the not-ported refusal on branches
  dispatch rules out; the port's `cargo-shear` ignores emptied (the
  console's `rust-embed` stays); `Cargo.lock` unchanged by the port since
  the contract wave. All 16 verbs carry a `tests/ported` marker.
- 2026-12-05 — Review call 1, tier high, panel path: seven grouped seats
  (text, ops, flow, review, retro, guard, seams) in place of a pair per
  pipeline, so 15 pipelines fit the width of 8; no finder or adversary is
  configured; the review range carries other tracks' commits, so gate
  findings were filtered to this plan's file sets. Round 1: 32 seat and 13
  gate findings in scope; deferred: the two `test_retro.py` skip markers
  (decided in the T2P14 entry), `test_kb` not routed through `hex_run`, no
  oracle timeout, duplicated parity files and truthy helpers, and the
  `config/tree.rs` order-sensitive map equality (suggest).
- 2026-12-05 — Fix pass (one, six standard fixers): `781d06c` guard
  (a pipe held past the drain deadline is a timeout, so guard denies; lone
  surrogates and NaN/Infinity parse as Python reads them), `525bbab` one
  `py::json_dumps` (DEL as `\u007f`, Python float repr), `34581df` config
  findings in source order, `413177d` Python's `\w`/`\b` in the secret
  and test-gate patterns and runtime-built secret fixtures, `5769073`
  retro full casefold, durable `publish`, streamed transcripts and a
  masked fold clock, `ab4b257` dotfile plans, `//` normpath, affinity
  cores, PurePath parent, `v` 1.0/true, short temp names, local dossier
  date, argparse-shaped retro usage errors; `c154740`, `7973526`.
- 2026-12-05 — Round 2 (re-check of the fix delta) deferred, each a
  decided divergence: `-0.0` read as line 0 and a parsed `-0` re-dumped
  as `-0.0` (serde_json reads both as the float -0.0; the spine never
  writes `-0`); `hex retro` names only clap's first unknown argument and
  words an empty or dash-led value differently (C-2909's one `Error:`
  line, exit 2 and empty stdout hold); guard still allows an envelope
  with a number past f64 range or nesting past 128 levels (the harness
  never sends one); `review/symbol.rs` and `review/deps.rs` keep Rust's
  `\w`. Verdict: Needs Work on the gate only, convergence converged.
- 2026-12-05 — Gate at `7973526`: build, clippy, ratchet, deny, shear,
  dist plan green; `rust:parity` 34/34 and pytest with every verb on the
  binary 1692 passed, 6 skipped; `hex:verify` and `kb lint` clean;
  nextest 1652/1654. Red outside this plan: `console_contract_views`
  c3099 and `console_contract_ws` c3039 (console track), suppressions 11
  of 6 (the port holds 4: two `struct_excessive_bools`, width's
  `cast_precision_loss`, `py.rs`'s `expect_used`; the probe run holds 7),
  `cargo fmt` on `crates/hex-ui/examples/gate_probe`; `task publish --
  --dry-run` stopped on ghcr auth for `hex-architect-worker`.
- 2026-12-06 — Closing gate at `78fd5c3`, in a throwaway worktree with
  its own target, `-j 4`, each stage run on its own: fmt, clippy,
  ratchet, deny, advisories, shear, dist plan green; nextest 2008 of
  2008 (13 skipped), doctests green; suppressions 4 of 6; `rust:parity`
  Rust half 33 of 34 under load (1-minute load about 51), 34 of 34 on a
  rerun at load 4; pytest with every verb on the binary 1692 passed, 6
  skipped; `hex:verify` stages green (`grim build`, the dry-run publish,
  retro and spine selftests, spine pytest 1698 passed, evals 225, `kb
  lint --strict-budgets`, lychee 0 errors); `kb lint` 0 errors, 0
  warnings. The two pytest suites ran from a persistent virtual
  environment, not uv's throwaway Python. `task publish -- --dry-run`
  not run: it stops on registry authentication on this machine; the
  dry run inside `hex:verify` covers the bundle.
- 2026-12-06 — The red under load: `parity_guard` scenario
  `guard-d-default-branch-and-merge` (rule D, the `D_MATCH` commands on
  branch `feat`, envelope client `claude`), first differing field
  `/decision`: oracle `deny`, binary `ask`. Rule D answers `ask` for the
  clients `claude` and `copilot`, so `ask` is the rule's answer and the
  oracle's `deny` is its failure path; the harness names no case, so the
  command is not known. Reproduced with a `git` that sleeps 3 s on
  `git push origin main`: guard.py and `hex guard` both answer
  `{"decision": "deny", "reason": "hex-guard failed: git for-each-ref
  timed out"}` (each git call 2 s, `GIT_TIMEOUT`, inside the 5 s
  `BUDGET` of `guard.py` and `crates/hex/src/guard/bounded.rs`). The
  test harness has no bound of its own. Time running out turns a
  `PreToolUse` rule answer into `deny` on both guards, never into `ask`;
  on Stop a failure gives no decision on both, by design. One path gives
  no decision on `PreToolUse`: the budget bounds only git calls, so a
  process slower than the hook's own 10 s `timeout` in
  `hex/hex-guard/hook.toml` (interpreter start, file reads under load)
  is cut off by the client, and the client's handling of a timed-out
  hook decides. Guard code unchanged; the item goes to the gate track.
- 2026-12-06 — Review call 1, round 3 (gate re-check over
  `7973526..78fd5c3`): no finding open, gate green, convergence
  converged. Verdict recorded by `review verdict --plan`.
