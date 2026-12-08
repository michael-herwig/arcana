# ADR: Runtime floor for hex: a compiled Rust spine shipped as an ocx package

## Metadata

**Status:** Accepted (under the owner's ratification of `discussions/hex-web-console.md` of 2026-12-05, which settles the Rust spine, the ocx package name and the MCP artifact; the registry home `arcana/hex-cli`, the embedded-text rule and the guard hook's best-effort stance were decided by the unattended loop run and are flagged to the owner)
**Date:** 2026-12-05
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`../discussions/hex-web-console.md`](../discussions/hex-web-console.md) (Decisions: "Rust becomes the spine", Names, Packaging, Layout; tentative strangler, Python scope and milestone items) · [`../plans/plan_hex_web_console.md`](../plans/plan_hex_web_console.md) (tracks T1, T2, T8, T9) · [`../plans/plan_hex_web_console_m1_skeleton.md`](../plans/plan_hex_web_console_m1_skeleton.md) (C-006, C-007, C-008) · [`../research/adr0029-ocx-invocation.md`](../research/adr0029-ocx-invocation.md) · [`../research/hex-spine-port-inventory-2026-12.md`](../research/hex-spine-port-inventory-2026-12.md) · [`../research/discuss-hex-web-console-archaeology.md`](../research/discuss-hex-web-console-archaeology.md) · [`../research/discuss-hex-web-console-recon.md`](../research/discuss-hex-web-console-recon.md) · [`adr_0013_runtime_contracts.md`](adr_0013_runtime_contracts.md) · [`adr_0022_runtime_stance.md`](adr_0022_runtime_stance.md) · [`adr_0025_spine.md`](adr_0025_spine.md) · [`adr_0026_instruction_budgets_agents.md`](adr_0026_instruction_budgets_agents.md) · [`adr_0028_review_engine.md`](adr_0028_review_engine.md) · seams: adr_0030 (console), adr_0031 (attested consent), adr_0032 (decision queue), adr_0033 (`hex-gate` daemon)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified in the Rationale section below (it replaces `hex/DESIGN.md` § Runtime "No compiled binary ships" and the floor sentence, and `adr_0025` decisions 1, 2 and 11; it takes exceptions to `rust-quality` EXIT-03/04/08 and ux-cli UX-TEXT-05, C-2906 and C-2909)
**Domain Tags:** infrastructure | devops | integration | security (supply chain, permissions)
**Supersedes:** `adr_0025` decisions 1, 2 and 11 in part; `adr_0022` decision 1 and option (d) in part; `adr_0013` driver 3 in part
**Superseded By:** N/A

Tier xhigh. One-way door: high. The skill-to-binary call surface is an
external contract on every client grim installs to.

## Context

The spine is Python: `hex/hex-core/scripts/hex.py` (118 lines) plus
`hexlib/` (11,050 lines in 15 files), `hex-retro/scripts/retro.py` (2,025)
and `hex-guard/guard.py` (750) with `hexstate.py` (753, a byte copy of
`hexlib/state.py`). Total 14,696 lines. About 790 pytest tests in
`hex/tests/` drive it, mostly as a subprocess (discover result §1-§3).

Call sites, counted at HEAD on 2026-12-05 with
`git grep -nE 'hex\.py|retro\.py|guard\.py|hexstate\.py|hexlib/' -- hex ':!hex/tests' ':!hex/evals' ':!hex/hex-core/scripts' ':!hex/hex-retro/scripts' ':!hex/hex-guard/*.py'`:
261 lines in 54 files. The same pattern over `.claude/rules CLAUDE.md
taskfiles` adds 7 lines. Earlier counts (263, 257, 247) used other
patterns; this command is the one T8 re-runs.

The owner settled that Rust becomes the spine, skills call `hex`, Python
is retired and ocx becomes a hard dependency of the hex skills
(discussion, Decisions). The console (adr_0030) and the daemon (adr_0033)
need the same state readers in a long-lived process.

The current floor forbids this. `hex/DESIGN.md:80-82`: "No shipped file
requires a hook, a background process, a daemon or a named client
primitive (`adr_0013` floor, kept by `adr_0022`). No compiled binary
ships." Those rejections rested on named facts. `adr_0025` option (b):
"grim drops exec bits, so a binary does not run after install. It needs
per-OS builds, signing on macOS and an install and update path of its
own." `adr_0022` option (d): "grim drops exec bits, so a compiled binary
does not install as packed."

ocx answers each fact (research findings 1-4; grimoire's pipeline,
discover §5). It installs a package with its exec bit. cargo-dist builds
8 targets. `ocx package push --sign` signs keylessly through Sigstore.
`ocx package exec` auto-pulls on first use, so the install path is the
call itself. Proxy estimate with `rtk` as payload: 14-16 ms per warm call
against 206 ms for `python3 hex.py status --json`; `hex status` itself is
unmeasured until T1.

Offline behaviour, measured 2026-12-05 (ocx 0.6.8, this machine):
`ocx --offline package exec ocx.sh/rtk-ai/rtk:1.1.0 -- rtk --version`
exits 81 before the exact tag was ever resolved here. After one online
call it exits 0 offline, and 0 online with the network blocked
(`HTTPS_PROXY=http://127.0.0.1:9`). The orchestrator measured the same for
`rtk-ai/rtk:latest`. ocx prints its own failures with a capital `Error:`
prefix (the 81 above), so stderr text cannot tell hex from ocx.

The spine also reads shipped markdown at run time through `__file__`:
`models.md`, `workers.md`, `workers/*.md`, tier files, `goal-prompt.md`,
`drive.js` and the retro § Thresholds (`config.py:124-125,155,446,467`,
`brief.py:63-66`, `goal.py:508-509`, `retro.py:213`). A binary run through
ocx has no sibling skill directory, and `hex mcp` has none either.

## Decision Drivers

1. D1 Works on every client grim installs skills to, at both scopes, with
   no step beyond installing ocx once (weight 5).
2. D2 The binary a skill runs always matches that skill's text (weight 5).
3. D3 The exit-code and JSON contract carries over unchanged (weight 5).
4. D4 One permission rule covers every call, under `-p` and auto mode,
   and survives an upgrade (weight 4).
5. D5 A hook stays fail-open, inside its 10 s timeout, with no network
   pull inside it (weight 4).
6. D6 Python stays runnable until the last commit; each step has a
   rollback (weight 3).
7. D7 Supply chain: signed, pinned, verified before run (weight 4).

## Industry Context & Research

**Research artifact:** [`../research/adr0029-ocx-invocation.md`](../research/adr0029-ocx-invocation.md) (2026-12-05).
**Trending approaches:** a launcher runs a pinned tool on demand (`uvx
ruff@0.3.0`, `mise x`, `aqua exec`); MCP servers launch the same way.
**Key insight:** a cross-platform line pins by tag, since an ocx digest is
per platform (finding 2.3); skew precedent is a `contract` integer in
`version --json`, as ocx publishes (finding 6.6).

## Considered Options

Scores 1-5 per driver, weighted (5, 5, 5, 4, 4, 3, 4).

| Option | D1 | D2 | D3 | D4 | D5 | D6 | D7 | Weighted |
|---|---|---|---|---|---|---|---|---|
| (a) Full `ocx package exec` line, exact tag | 4 | 5 | 5 | 3 | 4 | 5 | 4 | 129 |
| (b) Bare `hex` on PATH via an ocx install | 3 | 3 | 5 | 4 | 5 | 5 | 3 | 122 |
| (c) Project `ocx.toml` + `ocx.lock`, `ocx exec` | 2 | 5 | 5 | 4 | 4 | 5 | 5 | 127 |
| (d) Thin Python shim that execs the binary | 2 | 4 | 5 | 4 | 3 | 5 | 4 | 114 |

**(a) Full `ocx package exec ocx.sh/hex/core:<V> -- hex <verb>`, exact
tag, in one shared line.** Chosen. Needs no project file, lock or cwd
(finding 1.1). Stdout, stderr and exit pass through unchanged (finding
1.6). Costs: a long command; a version literal that releases stamp; an
allow rule that names the version (D4 = 3); a GHCR tag is mutable, so
the pin is weaker than a digest (D7 = 4). GUI-started clients may not see
`ocx` on PATH, as with any PATH tool (D1 = 4).

**(b) Bare `hex` on PATH, installed once.** Rejected. Fastest offline hook,
but PATH holds the user's version, not the skill's; `contract` detects
skew, yet embedded text (C-2903) means any other version runs other
rules. A repo-local `hex` earlier on PATH would win; it adds an install
step; GUI PATH visibility hits it as it hits (a).

**(c) Project `ocx.toml` + `ocx.lock`, `ocx exec hex -- hex`.** Close
second, rejected as default. Per-platform digests are the strongest pin,
but every consumer project must commit ocx files; a worktree without
`ocx.toml` exits 64, a stale lock 65 (finding 2.5, §3); `ocx exec`
writes a consent stamp (finding 1.8). A project may still add it.

**(d) `hex.py` as a shim that execs the binary.** Rejected baseline: it
keeps `python3` next to ocx, against the fixed input.

**(e) Floating tag (`:0`, `:0.7`).** Rejected by consequence of C-2903:
embedding forces the exact pin.

## Decision Outcome

**Chosen Option:** (a), with the contracts below. "Core verbs" means
every verb except `mcp`.

### Invocation and pin

1. **C-2901 Call form.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) Every skill, rule and worker runs the spine as
   `ocx package exec ocx.sh/hex/core:<V> -- hex <command> [args]`. One
   call per shell command: no `&&` chain, no variable prefix, no
   `--offline`, no `--format json`. Skill prose writes `hex <command>`;
   `protocol.md` § Calling the spine defines that shorthand. `ocx` is
   resolved through PATH; see C-2920.
2. **C-2902 Pin site.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) `<V>` is the exact `[workspace.package] version`
   in the root `Cargo.toml`, the one version site. The literal
   `ocx.sh/hex/core:` appears in these six shipped files only (the console hook's conditionally; § Amendment 2026-12-05):
   `hex/hex-core/references/protocol.md`, `hex/hex-state.md`,
   `hex/hex-guard/hook.toml`, `hex/hex-mcp.toml`, `hex/hex-console-hooks/hook.toml`,
   `hex/settings/hex-permissions.toml`. `task hex:pin` rewrites all six
   from the workspace version. A cargo test fails when any literal
   differs from it, or when any other tracked file under `hex/` contains
   `ocx.sh/hex/core:`. Between releases the workspace version stays at
   the last released version; the release-prep commit bumps it, runs
   `task hex:pin`, and bumps `nox/pyproject.toml`. The literal's integrity
   rests on grim's artifact integrity, an accepted dependency.
3. **C-2903 Lockstep and embedding.** The binary, the `hex` bundle and
   the train tag share one version. The binary embeds, at build time from
   the same tree, every shipped file the spine parses: `models.md`,
   `workers.md`, `workers/*.md`, tier files, `goal-prompt.md`, `drive.js`
   and `hex-retro/SKILL.md` § Thresholds. The markdown in `hex/` stays the
   one source. No verb reads an installed skill directory, so T2 tests
   pass no skill-root argument. Verbs that read the project tree (`kb
   lint`, `agents render --out`) still read it; that tree is data, not a
   skill directory.
4. **C-2918 Embedded text is inert at run time.** An edit to an installed
   skill copy changes nothing the spine computes. A `/hex-retro` edit to
   § Thresholds, or any source edit to the embedded files, takes effect
   with the next release. A fork that edits them builds its own binary.
   `hex doctor` states the embedded version. Chosen over "on-disk wins":
   the binary cannot find the installed copy portably, and an override
   would reopen the skew C-2903 closes.
5. **C-2904 Self-invocation.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) The binary prints its own invocation (goal
   paste, brief step commands, finalize hints, the allow rule) from a
   compiled constant: `ocx package exec ocx.sh/hex/core:` +
   `CARGO_PKG_VERSION` + ` -- hex`. `HEX_INVOCATION` replaces that prefix
   only in builds with `debug_assertions`; release builds ignore it.
   `doctor --fix` always writes the compiled constant, never the variable.
   No shipped text sets it.
6. **C-2905 Allow rule.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) The rule is exactly
   `Bash(ocx package exec ocx.sh/hex/core:<V> -- hex *)`. It covers every
   verb, including `doctor --fix`, `finalize git`, `mcp` and `guard`. It
   is not narrow by verb; it is narrow by package, version and the
   ` -- hex ` boundary. `finalize git` keeps its `GIT_ALLOWED` list, and
   refusal goldens freeze it. Two writers: the `hex-permissions` settings
   artifact (bundle `hex-native`) carries the rule, so `grim update` moves
   it with the skills; `hex doctor --fix` writes it into the project's
   `settings.local.json` for clients without that artifact. `doctor --fix`
   removes any rule it wrote earlier for `python3 <path>/hex.py` or an
   older `<V>`. `goal needs` lists the rule for the current `<V>`, so a
   loop cannot start without it. A run that meets a denied spine call
   halts with `Fix: run hex doctor --fix in an interactive session`.

### Version contract and caller discrimination

7. **C-2906 Exit and JSON contract, unchanged.** Exit 0 ok; 1 finding,
   halt, refused move; 2 usage error (one exception: `hex hook
   idle-wait`, see § Amendment 2026-12-05). With `--json`, exit 0 and 1 print
   exactly one JSON object carrying `ok` and `command`. Exit 2 prints
   nothing on stdout. Per-verb shapes are frozen by the goldens
   (decision 16). JSON compares as values with object key order kept
   (`serde_json` with `preserve_order`; removals use `shift_remove`).
   Whitespace and `\u` escaping are not part of it: the binary writes
   UTF-8 unescaped, Python's `ensure_ascii` output compares equal parsed.
   No verb emits a float or an integer beyond `i64`; a verb that would
   adds a golden for it first. Text-mode stdout is part of the contract,
   byte for byte, for the verbs C-2919 lists. Persisted files (goal
   session, review ledger, retro entries, `"v": 1`) keep their formats.
   Stderr text is not part of the contract.
   **Exception to `rust-quality` EXIT-03, EXIT-04 and EXIT-08** (usage
   error 64). The spine keeps 2 for usage. Every skill branches on 0/1/2
   today, and the contract carries over unchanged. A usage 64 would also
   collide with ocx's own usage exit 64, which breaks C-2908.
   **Known divergences from the Python spine**, each a testkit scenario
   that expects the binary's value: a bad `--root` exits 2 (usage, empty
   stdout), not Python's 1 with empty stdout (`hex.py:55`). T1 keeps 1
   for parity (plan_m1 C-003, S-002); the change to 2 lands in T2 with a
   golden note on that scenario. A panic exits
   101 with one `Error: internal error in hex <V>` line on stderr; a
   closed stdout pipe exits 141 with no output. The testkit keeps the
   full list, including Python `splitlines` on `\x1c`-`\x1e`, `\x85`,
   U+2028 and U+2029, Unicode `strip` and `\w`, and unsorted `os.walk`.
8. **C-2907 Additive only.** A change to a verb adds keys, verbs or flags
   and never removes or retypes one. New verb: `hex version [--json]`
   prints `{"ok": true, "command": "version", "version": "<V>",
   "contract": 1}`. `contract` rises on any break of C-2906 shapes and
   never on an addition.
9. **C-2908 Telling hex from ocx**, by exit code and stdout, never by
   stderr text:

   | Invocation | Result is hex's | Result is ocx's (stdout empty) |
   |---|---|---|
   | core verb with `--json` | 0 or 1 with exactly one object; 2 with empty stdout; 101 (hex defect); 141 | 127, `cmd` 9009, PowerShell `CommandNotFoundException`: no `ocx`. 64-82: ocx could not fetch or start the spine. 1 with empty stdout: ocx internal failure |
   | core verb, text mode | 0 or 1 with at least one stdout line; 2; 101; 141 | as above |
   | `hex retro` | 0, 2, 3 (environment), with its own shapes | as above |
   | `hex guard` | 0 only, stdout empty or one decision object | any other exit; the client treats it as a hook failure |

   Hex never exits 1 with empty stdout; a testkit invariant runs every
   scenario in both modes and asserts it.
10. **C-2909 Messages.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) The spine's existing halts print `Error:` and
    `Fix:` lines (`hexlib/config.py:570,614`;
    `hex/hex-core/references/finalize.md:40`), and C-2906
    freezes text output. One shape per binary (ux-cli UX-TEXT-05) is kept
    with hex's spelling, `Error:` then `Fix:`, as a recorded exception to
    ux-cli's `error:`/`help:` spelling. The texts the agent reports for
    ocx results are verbatim in the `protocol.md` replacement (API
    Contract). The binary prints its own skew message on exit 2:

    ```text
    Error: unknown command 'decide' for hex <V> (contract 1)
    Fix: run `ocx package exec ocx.sh/hex/core:<V> -- hex --help` for the commands; if a hex skill named this command, run `grim update` so every hex skill pins one version
    ```

    A global and a project install at different versions resolve through
    the same exit-2 path.

### Strangler and retirement

11. **C-2910 Differential oracle.** Two harnesses, both from outside.
    The Rust testkit (`crates/hex-testkit`) runs each scenario through
    the binary and an oracle: `HEX_ORACLE=python` runs the source
    `hex/hex-core/scripts/hex.py`, never the installed copy;
    `HEX_ORACLE=golden` reads the goldens. The pytest suite repoints
    `hex_run` at the binary through `HEX_SPINE_BIN` for the verbs listed
    in `HEX_SPINE_VERBS` (plan_m1 C-007); each port widens that list.
    Tests that import `hexlib` in process stay Python-only and go with
    `hexlib` (T9). `hex.py` stays unchanged until the flip and gains no
    delegation shim. This refines the discussion's "`hex.py` delegates
    each ported verb": a delegating oracle would compare the binary with
    itself, the installed spine drives the running loop, and no release
    ships a mixed spine. snapbox and insta were considered for the
    comparison layer; the oracle is a live Python run, not a stored
    snapshot, so the testkit keeps its own JSON-pointer comparison.
12. **C-2921 Parsing and git fidelity.** The restricted YAML of
    `config.py` and the markdown readers are ported literally, line by
    line, never through a YAML or markdown crate (`serde_yaml` is
    archived; `serde_yml` carries RUSTSEC-2025-0068). A corpus
    differential runs `kb lint`, `plan lint` and `status --dossier`
    over every tracked `.md` under `.agents/` and `hex/`. Git runs as a
    subprocess with `-z` where it lists paths and `-c
    core.quotepath=off`. CI pins the git version the Python oracle runs
    against.
13. **Port order** (T2). Program plan T2 says "every remaining verb at
    parity, then `retro` and `guard`" and, in its track inputs, "`goal`
    and `handoff` last". Both hold with this order: `state` (T1, with
    `status`); `kb`, `agents`, `config` (without `resolve --announce`),
    `forge`, `plan`, `width`; `finalize`, `doctor`, `worktree`, `brief`
    (with `config resolve --announce`, which renders through
    `brief.announce`, `brief.py:39,50`), `next`; `goal`, `handoff`;
    `review`, which imports `goal` (`review.py:277`); then `retro` and
    `guard`. `goal` and `handoff` are the last spine verbs before
    `review`'s dependent port. The console (T5) waits for all of
    T2, so the discussion's "`status`, `plan args`, `next` first" needs no
    earlier slot. `selftest` and `retro selftest` are not ported: `cargo
    test` replaces them, and no skill calls them.
14. **C-2911 `hex retro`.** It keeps `retro.py`'s own shapes and exit
    codes (0 ok, 2 invalid input, 3 environment), not the envelope. Its
    callers are the retro skill and the rule; joining the envelope is a
    later additive record. Exit 1 lapses with `selftest`.
15. **C-2912 `hex guard`.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) It reads the hook envelope on stdin and
    prints `{"decision": "deny"|"ask", "reason"}` or nothing, as
    `guard.py` does (`adr_0022` decisions 3-5). It exits 0 on every path
    it controls and never 2, which Claude Code reads as a block. A panic
    is caught at the top: before the hex-project test it prints nothing;
    after it, a PreToolUse event gets a deny with the reason, as
    `adr_0022` decision 4 says, and Stop gets nothing. Hook argv:
    `["ocx", "--offline", "package", "exec", "ocx.sh/hex/core:<V>", "--",
    "hex", "guard"]`, timeout 10. `--offline` keeps every network call out
    of the hook. Measured (Context): the hook runs once the exact tag was
    resolved online on that machine and `OCX_HOME`. Until then (a cold
    machine, and after each version bump until the first spine call) ocx
    exits 81 at once and the guard is off. The guard is best-effort
    hardening, never a boundary (`adr_0022` decision 1). `guard` lands
    before `hexlib/` is deleted (T9).
16. **C-2919 Goldens.** One placeholder set across this record and
    plan_m1 C-006: the fixture's temporary base directory (root, sibling
    worktrees, isolated home) becomes `<FIXTURE>`. From T2 the comparison
    also replaces the self-invocation with `<HEX>`: Python's
    `python3 <repo>/hex/hex-core/scripts/hex.py` and the binary's compiled
    or `HEX_INVOCATION` prefix. A verb that prints wall-clock time adds
    `<TS>`. Fixtures pin author, committer, dates and the default branch,
    so SHAs need no placeholder. The Python oracle writes goldens with
    `HEX_BLESS=1`, never the binary: T1 blesses the `status` goldens, T8
    blesses every other verb's. After T9 no oracle exists, so a golden
    changes only by a reviewed hand edit. Files:
    `crates/hex/tests/golden/<scenario>/<invocation>.json` (stdout JSON)
    or `.txt` (stdout bytes), each with a sibling `<invocation>.exit`
    holding the decimal exit code. Text-mode goldens exist for every verb
    a shipped file calls without `--json`: `status` (`hex-state` rule,
    `hex-execute/SKILL.md:92`), `status --dossier`
    (`hex-architect/tier-high.md:103`), `handoff --mode <mode>` for each
    mode (`hex-execute/SKILL.md:225`, `DESIGN.md:63`), `goal render`
    (`hex-loop/SKILL.md:121`), `brief`, `config resolve --announce`,
    `doctor`, `kb lint`, and every `finalize` halt with its `Fix:` lines.
    T8's flip checks each call site without `--json` against this list and
    extends it. Goldens and parity run on Linux; Windows runs the pytest
    suite against the binary. The binary canonicalises paths with
    `dunce::canonicalize` (no `\\?\` prefix) and the testkit canonicalises
    the fixture base, which also expands 8.3 temp names. Paths print with
    native separators, as Python's `str(Path)` does.
17. **C-2922 Two-way persisted files.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) Goldens cover both directions for
    the goal session JSON, the review ledger and a retro inbox entry: a
    file Python wrote is read by Rust, and a file Rust wrote is read by
    the Python oracle. This keeps rollback to a Python bundle safe on a
    repo the binary touched.
18. **Call-site flip** (T8). One commit rewrites every line the Context
    command finds, plus the 7 in `.claude/rules`, `CLAUDE.md` and
    `taskfiles`: `python3 <...>/scripts/hex.py <verb>` and `hex.py <verb>`
    become `hex <verb>`; `retro.py <verb>` becomes `hex retro <verb>`.
    The hook argv, the rule, `protocol.md`, `hex/DESIGN.md` and
    `hex/README.md` flip with it. The anchor `#calling-the-spine-script`
    becomes `#calling-the-spine` in its 17 links. After the flip the
    Context command finds 0 lines outside the files T9 deletes. CI runs
    the source-built binary (`cargo run -q -p hex --`), never the pinned
    one, so a branch tests its own embedded text.
19. **Python scope.** Deleted in T9: `hex.py`, `hexlib/`, `retro.py`,
    `guard.py`, `hexstate.py`. No shipped skill, rule or hook needs
    Python. Stays Python: `nox/` (its own bundle), and the unshipped dev
    tooling `hex/tests/` and `hex/evals/`, run through uv. The deletion is
    the last commit of the branch.
20. **No mid-run resync; dogfood cadence.** The running loop drives
    itself with the installed Python copy under `.claude/skills/hex-core/`.
    That copy is resynced by a deliberate chore only after the release
    publishes `ocx.sh/hex/core:<V>`; before that, the pin exits 79. After
    the flip, this repo's skills run the last released binary. Spine
    changes are tested through `cargo test`, the testkit and the pytest
    repoint, and reach this repo's own runs only with the next release.

### Stance: MCP, hooks, floor

21. **C-2913 MCP descriptor.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) `hex/hex-mcp.toml`, grim artifact
    `ghcr.io/michael-herwig/arcana/hex-mcp`:
    ```toml
    description = "Hex records, state and gates over MCP, served by the hex binary from the ocx package ocx.sh/hex/core."
    summary = "hex as an MCP server"
    repository = "https://github.com/michael-herwig/arcana"

    [server]
    transport = "stdio"
    command = "ocx"
    args = ["package", "exec", "ocx.sh/hex/core:<V>", "--", "hex", "mcp"]
    ```
    No `timeout`, unless the build lists `hex_console_wait`
    (§ Amendment 2026-12-05). In Claude Code it caps each tool call, not startup;
    startup follows the client's `MCP_TIMEOUT`, and `claude -p` drops a
    failed stdio server without a message. So `hex mcp` starts warm: it
    pins the same `<V>` as the skills, so any earlier spine call has
    resolved it, and the opt-in bundle's install text runs `hex doctor`
    once. `hex mcp` does no network or heavy work before `initialize`,
    reports `serverInfo.version` = `<V>`, and carries `contract` where
    adr_0030 puts server metadata. `hex mcp` without the console enabled
    opens no socket; the console's binding is adr_0030's seam. stdout in
    `mcp` and `guard` carries only protocol payload: `clippy::print_stdout`
    is denied in both modules. The descriptor ships in an opt-in bundle
    that adr_0030 and plan T5 name, never in `hex` or `hex-native`. No
    core skill requires the MCP server.
22. **Hooks and floor.** Hooks ship only in opt-in bundles, and every
    invariant a hook hardens keeps its spine check (`adr_0022` decision
    3). Core skills require the `hex` binary through ocx as one foreground
    call; no file in the `hex` bundle requires a hook, a background
    process, a daemon or a named client primitive.

### Workspace, platforms, release

23. **C-2914 Workspace.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) Root `Cargo.toml` workspace, `resolver = "3"`,
    `exclude = ["hex/evals"]` (its `exec-rust` fixture is a workspace of
    its own). `[workspace.package]`: `version` (the one site), `edition =
    "2024"`, `rust-version` equal to the toolchain, `license =
    "Apache-2.0"`. `rust-toolchain.toml` pins `channel = "1.100.1"`, the
    T1 pin. `[workspace.lints.rust] unsafe_code = "forbid"`. Crates:

    | Crate | Targets | Holds | Depends on |
    |---|---|---|---|
    | `crates/hex/` | lib `hex`, bin `hex` | lib: record and state readers, config, every verb's logic and JSON shapes, the embedded markdown; bin: CLI, `guard`, `mcp` with the session console | `hex-ui`; dev: `hex-testkit` |
    | `crates/hex-gate/` | bin `hex-gate` | the daemon (adr_0033) | the `hex` lib target, `hex-ui` |
    | `crates/hex-ui/` | lib | embedded components and themes (adr_0030) | no internal crate |
    | `crates/hex-testkit/` | lib, `publish = false`, excluded from dist | fixtures, oracles, comparison, scenarios | no internal crate; it runs binaries as subprocesses |

    The dependency graph has no cycle: `hex-testkit` never depends on
    `hex`. The state readers live in the `hex` lib target, which
    `hex-gate` shares; a separate spine crate would split one package
    with no second consumer of its boundary. No crate depends on
    `hex-gate`. Core verbs open no socket. musl builds of `hex` and
    `hex-gate` adopt `mimalloc` only if a T5 or T7 benchmark shows musl
    allocator contention.
24. **C-2915 Platforms.** cargo-dist's 8 targets (x86_64 and aarch64 ×
    apple-darwin, unknown-linux-gnu, unknown-linux-musl, pc-windows-msvc)
    map to 6 ocx platforms; linux/amd64 and linux/arm64 take the musl
    builds. A platform is "supported" only when C-2917's smoke job passes
    on a runner of it. Windows amd64: `windows-latest`. Windows arm64 and
    any platform without a runner are "published, untested". No Windows
    host exists on this machine, so CI is the Windows check. Claude Code
    on Windows without Git Bash runs hooks through another shell; whether
    a non-0, non-2 hook exit blocks there is unverified, so the guard is
    unsupported on Windows until the smoke job shows a failing hook does
    not block.
25. **C-2916 Release.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) Copy grimoire's cargo-dist and `release-ocx`
    pipeline (plan_m1 C-008): `dist-workspace.toml` with
    `dispatch-releases = true`, `packaging/hex/metadata.json` (binary
    `hex`, PATH env), `.github/workflows/release-ocx.yml` with the
    composite action's steps inline, `post-announce-jobs =
    ["./release-ocx"]`. The release starts by `workflow_dispatch` of
    `release.yml` on main with input `tag: vX.Y.Z` (a human act). Logical
    name `ocx.sh/hex/core` (index entry, every call form); physical push
    path `ghcr.io/michael-herwig/arcana/hex-cli:<V>`, mapped by `ocx
    package announce hex/core`. `arcana/hex-core` is taken by the grim
    skill, and the repo's namespace rule allows no nested path under
    `arcana/`. The physical path of `ocx.sh/hex/gate` is adr_0033's.
    Signing identity:
    `https://github.com/michael-herwig/arcana/.github/workflows/release-ocx.yml@refs/heads/main`,
    issuer GitHub OIDC; the workflow refuses any other ref. Token scope:
    top-level `permissions: {}` in every release workflow; `id-token:
    write` and `packages: write` only on the sign-and-push job; every
    `uses:` pinned to a full SHA; the push job runs in a protected
    environment. `release-ocx` refuses to push a `<V>` that already exists
    at the physical path. One train tag `vX.Y.Z`, minted by the dispatched
    release. `publish.yml` drops its `push: tags` trigger. It becomes a
    `workflow_call` that `release-ocx` calls last, with inputs `version`
    and `dry-run` (`false` from the call). Its `workflow_dispatch` takes
    the same inputs, `dry-run` defaulting to `true`. `publish.yml` runs
    under its own workflow identity; it signs nothing with the
    `release-ocx` identity.
26. **C-2923 Verification in force.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) `package exec` verifies a signature
    only when the index lists `publishers` for the package or a
    `[[trust.policy]]` covers it. So the `hex/core` index claim declares
    `publishers` with the C-2916 identity and issuer. A T8 release check
    proves that an unsigned push under a covered scratch identifier makes
    `package exec` exit non-zero before the payload runs. The exact tag
    is not a digest pin: GHCR tags are mutable, and a warm machine keeps
    the tag-to-digest mapping it resolved first. The SBOM is published
    but is not part of "verified before run".
27. **C-2917 Order and smoke.** Grim artifacts that pin `<V>` publish
    only after these pass. All 6 platforms verify (`ocx package verify`).
    On each runner platform (linux amd64 and arm64, macOS amd64 and
    arm64, Windows amd64), a clean-`OCX_HOME` job installs the staged
    skill bundle and runs the C-2901 line on a fixture: `version --json`
    reports `<V>`, `status --json` exits 0 with one object, a usage error
    exits 2 with empty stdout, and stdout carries no ocx output. The
    Windows job also runs the hook argv and checks a missing `ocx` gives
    9009 under `cmd`. The macOS arm64 job runs `codesign -dv` on the
    binary (an ad-hoc signature suffices for a package-manager CLI; no
    notarisation) and runs it on a clean runner.
28. **C-2924 First release.** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.) The index claim comes first. In T8, a
    pre-release dispatch (`tag: vX.Y.Z-rc.1`) runs `release-ocx` directly
    with its `tag` input, which pushes, signs and announces `hex/core`.
    The loop's grant covers merging that index claim. The train release
    is dispatched only after the claim merged and the smoke job of C-2917
    passed for the rc. If the train's gate still fails after its tag was
    minted, the grim publish does not run; it is re-dispatched with
    `publish.yml` (`version: X.Y.Z`, `dry-run: false`) once the cause is
    fixed. A publish skips existing artifacts, so a re-run is safe.

### Operations: doctor and trust surface

29. **C-2920 `hex doctor` checks** (Amended 2026-12-08, adr_0033 § Amendment 2026-12-08: one CLI.), each a line in its report and a key in
    its JSON:
    - the resolved `ocx` path, with a warning when it lies inside the
      project or outside the ocx home (`$OCX_HOME`, default `~/.ocx`);
      ocx version against the floor 0.6.8;
    - verification in force: `OCX_NO_VERIFY` unset, and the `hex/core`
      index entry or a trust policy covering it. The entry is read from
      the local index, offline; a cold index reports `unknown`. `doctor`
      advises, and `--fix` never sets, `signatures = "required"` for
      `ocx.sh`, which makes a missing `publishers` claim fail closed: it
      changes the user's ocx config for every package. `OCX_NO_VERIFY` is
      documented for install, pull and index; its effect on `exec` is
      unconfirmed, so `doctor` warns on it either way;
    - `OCX_*` and `HEX_*` keys in the project's `.claude/settings.json`
      and `.claude/settings.local.json` `env`, and in `.envrc`, each a
      warning (`OCX_NO_VERIFY`, `OCX_INDEX`, `OCX_MIRRORS`,
      `OCX_DEFAULT_REGISTRY`, `OCX_HOME`, `OCX_CONFIG`, `OCX_NO_CONFIG`,
      `HEX_INVOCATION` named);
    - guard readiness: it runs the hook argv with `version --json` in
      place of `guard`; exit 81 reports "guard cold". Since `doctor` itself
      ran through the same tag, a cold result means the hook sees another
      `OCX_HOME` or user;
    - the allow rule for the current `<V>`, and the embedded version.
    `/hex-init` runs `hex doctor`, which warms the cache. A hook that
    fails shows the client's hook-failure notice; that notice is the only
    sign of a cold guard during a session.

**Rationale:** The deviation from "No compiled binary ships" is
justified because each fact it rested on is gone. grim dropping exec
bits no longer matters: ocx installs the binary with its bit (research
1.6, discover §5). Per-OS builds, signing, install and update come from
cargo-dist, `ocx package push --sign` and auto-pull on first exec
(research 1.4). macOS signing needs no notarisation for a binary a
package manager downloads; C-2917's `codesign -dv` run checks it. The
floor's purpose, one foreground call that works on every client, holds.
Option (a) wins over (c) on D1: hex installs into projects that track no
ocx files. It wins over (b) because only the exact tag keeps embedded
text, skill text and permission rule in step.

### Quantified Impact

| Metric | Before | After |
|---|---|---|
| Warm `status --json` | 206 ms | 14-16 ms estimated through ocx (`rtk` proxy; 3.4 ms bare) |
| Shipped Python | 14,696 lines | 0 |
| Prerequisite | `python3` 3.9+ (3.11+ for retro) | `ocx` 0.6.8+ |
| Allow rules | one absolute path per install root | one path-free string per version |

### Consequences

**Positive:**
- No interpreter prerequisite; native Windows needs no Python install.
- An estimated 14x faster call (proxy); the guard hook gains the same.
- One state reader serves spine, guard, console and daemon; the
  `hexstate.py` byte copy goes.
- Signed binaries with a declared publisher; the allow rule holds no
  path a checked-out pull request could match.

**Negative:**
- Every user installs ocx. First use, and the first call after each
  version bump, needs the network.
- The guard is off on a machine until one spine call resolved the tag.
- Every train release rebuilds 8 targets, also for a nox-only change.
- Five pin literals, plus a sixth while the console hook has a command entry (C-2902), must be stamped; a cargo test holds them.
- Embedded text is inert: run-time edits to installed copies and
  `/hex-retro` threshold edits wait for a release (C-2918).
- Dogfood lags: this repo's own runs use the last released binary
  (decision 20); source installs (`grimoire.toml` path entries) too.
- Exit 2 keeps no JSON error envelope and no `schema_version`, against
  ux-agent-interfaces UX-AGENT-04 and -09. Carried over unchanged by
  fixed input; a later record may add both additively.

**Risks:**
- Index claim not merged at first release: exit 79 for every user.
  Mitigation: C-2924 orders the claim first.
- A mutable tag repointed at GHCR reaches cold machines. Mitigation:
  C-2923 publisher check; C-2916 refuses to overwrite a `<V>`.
- ocx is pre-1.0; its flags or exit codes may change. Mitigation: the
  `ocx` floor in `doctor`, and C-2917's smoke job per release.

**What changes for users:**
- Install ocx once with the one-liner, then `grim update`.
- With `hex-native`, the allow rule moves with `grim update`; without it,
  run `hex doctor --fix` after each upgrade.

## Non-Functional Requirements

| NFR | Coverage |
|---|---|
| Latency | Estimated 14-16 ms warm per call (`rtk` proxy, research 1.9) against 206 ms; `hex status` and the cold first pull are measured in T1 and T8. |
| Availability, offline | A tag resolved once runs offline and with the network blocked (Context). An outage of `index.ocx.sh` or GHCR blocks only cold calls and the first call after a version bump; such a call exits 75, retryable. |
| Air gap, mirrors | No supported air-gap or mirror path in this record. `OCX_MIRRORS` and digest pins exist in ocx; a later record may document them. |
| Sandbox | Claude Code sandbox mode may block the network and limit writes. A cold call then exits 75; `~/.ocx` must be writable. `hex doctor` reports both. |
| Security | Signed package with declared publishers (C-2923), exact tag, verification before run. Same-user threat model. Core verbs open no listener. Trust surface: `ocx` resolves through PATH (and the cwd under `cmd`), and repo-controlled env (`.claude/settings.json` `env`, `.envrc`) can set `OCX_*` or `HEX_INVOCATION`. `doctor` warns on both (C-2920); release builds ignore `HEX_INVOCATION` (C-2904). Residual risk: a process that controls the user's PATH or env already controls the user's shell. |
| Operability | One more prerequisite; fixed messages (C-2909, protocol text); `hex doctor` checks (C-2920). |
| Cost | CI minutes for 8 targets and 5 smoke runners per train release; GHCR storage. No user cost. |
| Portability | Clients without hooks or MCP get every core mechanism through the call form. |

## Scenarios

- **S-2901 Skew.** Given skills that name a verb the pinned binary lacks,
  when the lead runs it, then hex exits 2 with the C-2909 message, and
  `hex version --json` reports a `contract` the lead compares with 1.
- **S-2902 Cold hook.** Given an empty `OCX_HOME`, when the hook argv runs,
  then ocx exits 81 within 1 s, stdout is empty, and the tool call
  proceeds. Given a warm `OCX_HOME` and an armed finalize, the guard
  denies a raw git mutation.
- **S-2903 Flip grep gate.** Given the T8 tree, when the Context command
  runs, then it finds no line outside the files T9 deletes; after T9 it
  finds none.
- **S-2904 Offline warm call.** Given a tag resolved once, when the C-2901
  line runs with the network blocked, then it exits as hex does.
- **S-2905 No ocx.** Given no `ocx` on PATH, when the C-2901 line runs,
  then the shell exits 127 with empty stdout, and the agent reports the
  protocol's no-ocx lines.
- **S-2906 Allow-rule negatives.** Given the C-2905 rule on Claude Code,
  when the agent runs `<line> && rm x`, `<line> $(cmd)`, or
  `X=1 <line>`, then each needs a fresh approval. The same cases run on
  every client whose permission format the settings artifact renders.

## Technical Details

### Architecture

```mermaid {title="Call path of the hex spine" desc="A human uses an AI client; grim installs its files, and the client runs hex through ocx. The hex mcp server and the gate daemon are opt-in; all read the git repo."}
flowchart LR
  user([Human]) --> client[AI client: Claude Code, Codex, opencode, ...]
  grim[grim] -- installs skills, rule, hook, settings, MCP descriptor --> client
  client -- "one foreground shell call" --> ocx[ocx, via PATH]
  ocx -- "resolve + pull + verify, first call per version" --> reg[(index.ocx.sh / ghcr.io arcana/hex-cli)]
  ocx -- "exec, stdio + exit pass through" --> hex["hex binary: core verbs, guard"]
  client -. "opt-in hex-native hook: ocx --offline ... hex guard" .-> ocx
  client -. "opt-in console bundle, MCP stdio: hex mcp" .-> ocx
  ocx -.-> mcp["hex mcp: MCP server + session console (adr_0030)"]
  mcp -. "seam adr_0031 / adr_0032" .-> gate["hex-gate daemon (adr_0033, ocx.sh/hex/gate)"]
  hex --> repo[(git repo, .agents/, git common dir)]
  mcp --> repo
  gate --> repo
```

Containers: `hex` (crate `hex`) and `hex-gate` (crate `hex-gate`), both
over the `hex` lib target. Dotted edges are opt-in.

### API Contract

`protocol.md` § Calling the spine script is replaced, in T8, by this text
verbatim (`0.7.0` stands for the stamped `<V>`):

```markdown
## Calling the spine

The spine is the `hex` binary from the ocx package `ocx.sh/hex/core`. It
carries the state machines, checks, routes and renders a mode would
otherwise work out by hand; the mode keeps the judgement. In hex text,
`hex <command>` stands for this exact command:

`ocx package exec ocx.sh/hex/core:0.7.0 -- hex <command> ...`

- Run it exactly so, from anywhere in the project. Never swap in a `hex`
  found on PATH, and never add `--offline` or `--format json`: the
  version is pinned to these skills.
- Pass `--json` whenever the result is read: the command then prints
  exactly one JSON object carrying `ok` and `command`. Exit 0 is ok, 1 is
  a finding, a halt or a refused move (the object says which), 2 is a
  usage error with nothing on stdout. 101 is a defect in hex: report it.
- Any other result came from ocx, with nothing on stdout. Stop and report
  the matching two lines, with the exit code filled in. A mechanism the
  spine owns has no prose fallback.
  - 127, 9009 in `cmd`, or `CommandNotFoundException` in PowerShell:
    `Error: the hex spine needs ocx, and ocx is not on PATH (exit 127)`
    `Fix: install it with curl -fsSL https://setup.ocx.sh/sh | sh (PowerShell: irm https://setup.ocx.sh/pwsh | iex), then open a new shell`
  - 75: `Error: ocx could not reach the registry for ocx.sh/hex/core:0.7.0 (exit 75)`
    `Fix: run the same command again once the network is back`
  - 79: `Error: ocx.sh/hex/core:0.7.0 is not published (exit 79)`
    `Fix: run grim update so the hex skills pin a published version`
  - 81: `Error: ocx is offline and ocx.sh/hex/core:0.7.0 is not cached (exit 81)`
    `Fix: run the command once online, or unset OCX_OFFLINE`
  - 65: `Error: ocx.sh/hex/core:0.7.0 was withdrawn or its data is invalid (exit 65)`
    `Fix: run grim update to move to a current version`
  - 77: `Error: ocx did not accept the signature of ocx.sh/hex/core:0.7.0 (exit 77)`
    `Fix: do not retry; report it, since the package may not be the one hex publishes`
  - any other code from 64 to 82, or 1 with empty stdout:
    `Error: ocx could not start the hex spine (exit <code>)`
    `Fix: run ocx version and read the ocx message above`
- `hex retro` has its own codes: 0 ok, 2 invalid input, 3 an environment
  error it names on stderr. Exit 3 from `hex retro` is hex's, not ocx's.
- One call per shell invocation, with no `&&` chain and no variable
  prefix, because a permission rule matches one command at a time. A
  denied call means the rule is missing: run `hex doctor --fix` in an
  interactive session.
- These skills speak spine contract 1. After an exit 2 on a command a
  skill named, run `hex version --json`. Another `contract` is reported as
  `Error: the hex skills speak spine contract 1, but ocx.sh/hex/core:0.7.0 speaks contract <N>`
  and `Fix: run grim update so every hex skill and the spine share one version`.
```

Rule `hex/hex-state.md`, line 1 and line 5 in T8 (line count unchanged,
cap 10):
`... run \`ocx package exec ocx.sh/hex/core:0.7.0 -- hex status\`; without \`ocx\`, read the discussions home ...`
and `\`ocx package exec ocx.sh/hex/core:0.7.0 -- hex retro capture --kind ...\``.

### Data Model

No new persisted format. Goal session JSON, review ledger (`adr_0028`)
and retro inbox entries keep `"v": 1` and their fields, read and written
both ways (C-2922). Goldens: `crates/hex/tests/golden/<scenario>/`
holds `<invocation>.json` or `<invocation>.txt`, plus `<invocation>.exit`
(C-2919).

## Implementation Plan

| Step | Ships to users | Rollback |
|---|---|---|
| M0 This record accepted; § Replaced entry applied to `hex/DESIGN.md` | nothing | revert the entry |
| T1 Workspace, crates `hex` and `hex-testkit`, `hex status` at parity (JSON and text), `status` goldens, pytest repoint, release dry-run | nothing | delete `crates/`; Python untouched |
| T2 Port verbs in decision 13's order, one commit each, both harnesses green; `guard` per C-2912; `hex version`; known-divergence scenarios | nothing | revert the verb's commit |
| T8 rc pre-release and index claim declaring `publishers` (C-2923, C-2924); unsigned-push check against a scratch id covered by a `[[trust.policy]]` in a throwaway `OCX_HOME`; goldens blessed for every other verb; call-site flip (decision 18); `hex/hex-mcp.toml`; `hex-permissions` rule; DESIGN text swap; release pull request | the rc only, to the index | revert the flip; Python still in the tree; the rc stays unpinned by any skill |
| T9 Python deletion, the last commit; default oracle `golden` | nothing until release | revert the deletion |
| Release dispatch on main (human act); gate and smoke (C-2917); grim publish | first train version after the flip; users need ocx from it | users pin the previous bundle version, which runs Python; persisted files stay readable (C-2922); or a revert train |
| Resync `.claude/skills/` by a chore commit | this repo only | revert the chore |

The first version that needs ocx is the first train release containing
T8, a minor bump (0.7.0 if 0.6.0 ships first). Every earlier bundle
version keeps running on Python.

## Constitution text

(a) Replacement for `hex/DESIGN.md` § Runtime bullets 1 and 2
(lines 72-82), applied in T8:

```markdown
- The `hex` bundle ships markdown. Its spine is the `hex` binary of the
  ocx package `ocx.sh/hex/core` at the bundle's exact version (`status`,
  `plan`, `finalize`, `config`, `width`, `handoff`, `doctor`, `kb`,
  `worktree`, `brief`, `next`, `goal`, `agents`, `review`, `retro`,
  `guard`, `version`, `mcp`; never writes into a skill directory).
  `protocol.md` § Calling the spine owns how a mode calls it; a mechanism
  it owns has no prose copy.
- The client is the runtime for everything else. Core skills need `ocx`
  and run the spine as one foreground command; none needs a hook, a
  background process or a named client primitive (`adr_0029`). The MCP
  server, console and daemon are opt-in.
```

In the `hex-native` bullet, "`hex.py doctor --fix`" becomes "`hex doctor
--fix`"; in the Driver bullet, "`hex.py next`" becomes "`hex next`". No
other clause there names Python or `guard.py`.

(b) Rename clause, applied in T8 to lines 25, 63, 223, 253-254, 285, 322,
330, 389, 416-421, 469, 482, 499, 520, 535: every `hex.py <verb>` becomes
`hex <verb>`; `retro.py` becomes `hex retro`; `hexlib/goal.py` becomes
`hex goal`; "§ Thresholds at run time" becomes "§ Thresholds at build
time" (C-2918).

(c) Entry for § Replaced, not yet shipped, applied now in place of "None
today." (31 words, no contract id, future tense):

```markdown
- `adr_0029`, `adr_0033`: `hex` (ocx package `ocx.sh/hex/core`) is to
  replace `hex.py`, `retro.py` and `guard.py`, so core skills need `ocx`; opt-in `ocx.sh/hex/gate` serves the console's paired origin.
  § Runtime stands until then.
```

In T8 the entry is removed and the body returns to "None today."

(d) Word arithmetic, counted as `len(text.split())`:

| Item | Now | After T8 |
|---|---|---|
| File total today | 4,994 | |
| Runtime bullet 1 | 73 | 65 (−8) |
| Runtime bullet 2 | 34 | 42 (+8) |
| `hex-native` and Driver renames | 106 + 36 | 106 + 36 (0) |
| Rename clause (b): 3 × `retro.py`, 1 × `hexlib/goal.py` | | +4 |
| § Replaced body | "None today." 2 → entry 31 (+29) | entry removed, "None today." (0 net against today) |
| **Total** | **5,023: 23 words over; cut 23 now** | **4,998** |

Applied with (c), rule-neutral and line-neutral above § Replaced, 24
words: the stale "Last amended" date in the preamble; "verbatim",
"dated" and the "round 26" example in § About this file; the adversary
skip sentence in § Review and adversary, restated as the graceful skip
it already was; the marker literals in the `/hex-init` bullet. The file
stood at 4,999 after the change. Those cuts stay in T8, which leaves 4,974.

## Supersedes and amends

- `adr_0013` driver 3 (`:146-150`): "no shipped hex file may require a
  client hook, a background process" now reads "no file in the core `hex`
  bundle". Kept: one foreground call; no named client primitive.
- `adr_0022` decision 1: the floor sentence is replaced by decision 22.
  Kept: every invariant has a spine check. Option (d): its compiled-runtime
  rejection lapses; the daemon is opt-in under adr_0033. Decision 2's
  Spine row becomes "`hex` binary via ocx" and the Guards row's argv
  changes; decision 8's "Semantics stay in Python" reads "in the spine".
  Decisions 3-7 and 9 stay.
- `adr_0025`: decisions 1, 2 and 11 are replaced by C-2901 to C-2904.
  Decision 12's rule form changes to C-2905; its no-wildcard-before-path
  reason is met by having no path. Decisions 3-10 and 13-16 stay. Option
  (b)'s rejection lapses; option (d) stays rejected for core skills. Open
  ask 4 is answered by the `hex-permissions` rule; ask 8 lapses. The
  negatives "python3 3.9+", "the exact-path rule cannot ship in a
  settings artifact" and "the guard vendors a copy" lapse.
- `adr_0026`: the 10-line rule cap, `agents render` and `kb lint
  --strict-budgets` stay; they run as `hex` verbs from a source build in CI.
- `adr_0028`: the review verbs and ledger shape stay binding; the goldens
  freeze them.
- plan_m1 C-006: its "replaces … with `<FIXTURE>`, and nothing else"
  widens from T2 by `<HEX>` and `<TS>`; `Oracle::Golden` also reads the
  `<invocation>.exit` sidecar (C-2919).
- plan_m1 C-003 and S-002: a bad `--root` exits 1 in T1 and 2 from T2
  (C-2906).
- `protocol.md` § Calling the spine script: replaced (API Contract).
- `hex/hex-state.md`: two command lines reworded, still ≤ 10 lines.
- `hex/hex-guard/hook.toml`: argv per C-2912; `guard.py` and
  `hexstate.py` deleted.
- `hex/settings/hex-permissions.toml`: gains the C-2905 allow rule.
- `hex doctor`: path-free allow rule; the C-2920 checks; `drive.js`
  written from the embedded copy and checked by hash.

## Validation

- `cargo test` holds the pin and the no-other-literal gate (C-2902) and
  the embedded-text build (C-2903).
- Testkit parity green with `HEX_ORACLE=python` and the pytest suite
  green with every verb in `HEX_SPINE_VERBS` before T8; Rust against
  goldens (`HEX_ORACLE=golden`) after T9.
- The C-2908 invariant: no scenario exits 1 with empty stdout, in both
  modes. A golden with non-alphabetical keys proves key order (C-2906).
- Known-divergence scenarios (C-2906) and the corpus differential
  (C-2921) green.
- Two-way persisted-file goldens (C-2922) green.
- S-2901 to S-2906 automated; S-2906 per client that renders the rule.
- On an empty `OCX_HOME`, stdout of `hex version --json` and of `hex mcp`
  through ocx carries only payload; `clippy::print_stdout` denied in
  `mcp` and `guard`; `hex mcp` without the console opens no socket.
- `grim build --kind mcp hex/hex-mcp.toml` passes; `task hex:verify` and
  `task publish -- --dry-run` green; release dry-run builds all 8 targets.
- C-2917 smoke on every runner platform before a platform is called
  supported; C-2923 unsigned-push check before the first train release.
- `hex/DESIGN.md` stays ≤ 5,000 words; `kb lint` clean.

## Open points

- Unmeasured: cold pull time, a two-process cold race, Windows exit
  forwarding and PATH visibility for GUI clients (research, negative).
  C-2917's smoke jobs measure the first three.
- Rejected from review: `doctor` comparing the MCP server's version
  (`doctor` cannot read each client's MCP configuration portably; the
  stamped `<V>` and `serverInfo.version` cover it), and a guard that
  fails open on a panic (C-2912 keeps `adr_0022` decision 4).

## Amendment 2026-12-05: reconciliation with adr_0030

Ids stay as they are. This note changes C-2906 and C-2913 and leaves
C-2912 as it stands.

1. **Descriptor timeout (C-2913).** The `timeout` field is set by the
   build, not by the project. The descriptor is one literal per release
   (grim templates nothing), so a per-project field cannot exist, and a
   fixed field in every build would lift the ceiling of every console
   tool for a rung that is not built. Rule: a release whose `hex mcp`
   lists `hex_console_wait` (adr_0030 C-3055, rung I2 chosen by probe)
   ships `timeout` in milliseconds equal to that tool's maximum
   `timeout_s` times 1,000 plus 60,000. With adr_0030's range of 1 to
   86,400 s that is `timeout = 86460000`. A release without I2 ships no
   `timeout`, as before. adr_0030 owns the range; a testkit check fails
   when the field is present without the tool, absent with it, or below
   the formula. Other console tools keep their own deadlines (adr_0030
   C-3073), so the raised cap bounds only a hung process. On OpenCode
   the field is a startup and tool-fetch timeout (grim `mcp-spec.md`),
   where a large value only delays reporting a failed start.
2. **Hook exit 2 (C-2906).** `hex hook idle-wait`, run by the `Stop`
   entry registered with `asyncRewake` (adr_0030 C-3043, C-3055 I1),
   exits 2 to wake the idle session, which is that hook's documented
   signal. It is the only spine command whose exit 2 is not a usage
   error. Every other `hex hook <event>` path exits 0 (adr_0030 C-3043).
   The hook commands are read by the client, not by a skill, so C-2908's
   caller discrimination does not apply to them.
   **C-2912 is unchanged:** `hex guard` never exits 2, because on
   `PreToolUse` exit 2 blocks the tool call.

## Amendment 2026-12-05: sixth pin site and the § Replaced quote

Ids and Status are unchanged. C-2902 and § Constitution text (c) are
edited in place, line-neutrally.

1. **Sixth pin site (C-2902).** The console hook artifact
   `hex/hex-console-hooks/hook.toml` (`plan_hex_web_console_t5_console.md`
   C-008, step P8.2) joins the five files as the sixth site allowed to
   carry `ocx.sh/hex/core:<V>`. It carries the literal only while it
   holds a command entry (`hex hook <event>`: rung I1's `asyncRewake`
   `Stop` entry, or the P-7 fallback to command handlers); with schema 2
   `mcp_tool` handlers alone it carries none. The other five always do.
   So: `task hex:pin` rewrites every literal in the six files; the cargo
   test fails when a literal in them differs from the workspace version,
   when one of the five lacks it, or when any other tracked file under
   `hex/` contains `ocx.sh/hex/core:`. Whichever track first builds the
   pin task or the test (T2 or T8) includes the sixth file; the console
   plan's open question on it is answered here. Chosen over a second
   launch mechanism for the hook: the literal is the same pinned launch
   form, and one more pin site costs less.
2. **§ Replaced quote ((c)).** `hex/DESIGN.md` § Replaced no longer
   carries the quoted entry. adr_0033's reconciliation replaced it with a
   joint `adr_0029`, `adr_0033` entry, also 31 words by `split()`; (c)
   now quotes that entry as `hex/DESIGN.md` carries it, so the 31-word
   figure in (c) and (d) still holds. T8 still removes the entry
   (adr_0033 § Seams).

## Errata 2026-12-05

- Decision 18 names `.claude/rules` among the call sites T8 flips. T8
  flips only that rule's source `hex/hex-state.md`; the installed copy under
  `.claude/rules` flips with the post-release resync, because decision 20
  forbids a mid-run resync
  (`plan_hex_web_console_t8_flip_release.md`, hazard 2).

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | Michael Herwig | Initial record (Proposed) |
| 2026-12-05 | Michael Herwig | Aligned with `plan_hex_web_console.md` T1-T9: EXIT-08 exception, physical push path `arcana/hex-cli`, no delegation, text-mode parity, crates and goldens as T1 builds them |
| 2026-12-05 | Michael Herwig | Review round 1 fix pass: offline measurement, verification in force, discrimination table, goldens and placeholders, MCP descriptor, allow rule in settings, doctor checks, release order and smoke, scenarios; marker settled by measurement |
| 2026-12-05 | Michael Herwig | Re-validation fixes: bad `--root` timing, `review` after `goal`, `config resolve --announce` with `brief`, `.exit` sidecar amends plan_m1 C-006, T8 publishers and trust policy, retro exit 3 and ocx 77 lines, offline index check, `signatures` advice |
| 2026-12-05 | Michael Herwig | Amendment: descriptor `timeout` set only in a build that lists `hex_console_wait` (C-2913); `hex hook idle-wait` exit 2 as the one exception to C-2906; C-2912 unchanged (adr_0030 reconciliation) |
| 2026-12-05 | /hex-architect | Amendment: `hex/hex-console-hooks/hook.toml` is the sixth C-2902 pin site, carrying the literal only with a command entry; (c) quotes the joint `adr_0029`, `adr_0033` § Replaced entry as `hex/DESIGN.md` carries it |
| 2026-12-05 | /hex-architect | Errata: decision 18's `.claude/rules` call sites flip with the post-release resync, not in T8 (decision 20; T8 plan hazard 2) |
