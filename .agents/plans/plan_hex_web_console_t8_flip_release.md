# Plan: hex web console, track 8: call-site flip, goldens, R3 text and release preparation

## Status

- State:   executing
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-06
- Next:     /hex-finalize
- Reviewed: d1f97e6bb70184c0d82f08d2d95b6c15735ae7e8
- Program: .agents/plans/plan_hex_web_console.md · Track: T8

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0029_rust_spine_runtime_floor.md` (Accepted; decisions 16, 18, 20, C-2902 as amended to six sites, C-2905, C-2912, C-2916, C-2917, C-2919, C-2920, C-2922 to C-2924, § API Contract, § Constitution text), `adr_0032` (Accepted; release step R3, amended: merge check is `queue check --range <a>..<b>`), `adr_0031` (C-3115, § `hex/DESIGN.md` change), `adr_0033` (C-3336, § Seams: T8 removes the § Replaced entry), `adr_0030` (§ Replaced entry; § Amendment 2026-12-05: witness route, items 1, 4, 5, 7 and W-4 for C-021) and `adr_0031` (§ Amendment 2026-12-05: witness route, item 4 for C-022); order against `adr_0034` (T10) and `adr_0035` C-3580 (T11). All consumed; no decision of their kind is made here.
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T8. Successor: `.agents/plans/plan_hex_web_console_t9_python_deletion.md` (T9).

Classification: scope large (a 271-line text flip across 55 shipped files,
the R3 text, four records' constitution text, release workflows, test
harness), reversibility one-way (medium): after the first train release
users need `ocx`. Every one-way decision is taken by an accepted record;
this plan only cuts the work. Architect: inline, citing the records.
Research: skipped, covered by the records and
`.agents/research/hex-spine-port-inventory-2026-12.md`. Adversary: not
configured.

**Executes after** tracks T2, T3, T4 (its icons were delivered by T3 P11;
the program row has no T4 plan, so T3's state stands for it), T5 (console),
T6a, T6b and T7 (gate) each stand at `State: review` or later
(`python3 .claude/skills/hex-core/scripts/hex.py status --json` lists the
state of each plan file). T2's goal, handoff, review, retro and guard
ports (T2P10 to T2P15) must be merged: the flip points every call at the
binary, and the goldens are blessed for every ported verb. T5 P8 must have
written `hex/hex-mcp.toml` and `hex/hex-console-hooks/hook.toml`; T7 K1
must have written `packaging/hex-gate/metadata.json` and the two-row
`release-ocx.yml` matrix. T10's pipeline T10P1 must be merged: it adds the `review` value to the `hex_record_check` output schema and the `reviews` home to both spines (`adr_0034` C-3463).
T7 at review includes its witness steps S1.1 to S1.3, L4.2 and G1.3
(guard rule I clause 7), and T5 and T6b at review include their witness
fixes (`adr_0030` and `adr_0031` § Amendment: witness route). T8 does not
wait for T11 (`adr_0035` C-3580): § Integration T8I.1 records what of
T10P9 and T11P13 the release carries. T8P1 never runs at the same time as
T10P9 (shared skill text) or T11P2 (`Cargo.toml`, `Cargo.lock`); T10P9
and T11P13 wait for T8P1 and T8P6, and T11P2 and T8P1 merge in start
order, the later one rebasing.

## Objective

Make the branch ready for its release pull request. Every shipped skill,
rule, hook and descriptor calls the spine as `adr_0029` C-2901 says,
pinned to one version. The R3 text of `adr_0032` lands with its eval
cases. The goldens are blessed from the Python oracle for every verb. The
constitution carries the shipped records' text within 5,000 words. The
release workflows hold every gate the records name. Nothing is published,
tagged, pushed or dispatched by this track: those acts are listed under
§ Owner acts.

## Scope

### In Scope

- The call-site flip of `adr_0029` decision 18 over shipped text, with
  its grep gate (S-2903), the six pin sites (C-2902) and `task hex:pin`.
- The two files the record's edit list misses, found by re-running the
  record's Context command (271 lines in 55 files under `hex/`, 8 lines
  outside): `hex/hex-core/references/tracks.md` (new in T6a, flipped
  here) and `taskfiles/rust.taskfile.yml:142` (the `HEX_INVOCATION`
  export of the Python parity pass; it stays until T9 removes the pass,
  see Key Decisions).
- `adr_0032` R3 text: the queue, track and statusline calls, spend cap,
  pre-authorisation and public-interface items, the one-way review
  listing, the R3 § Loop sentence and its cuts, the three eval cases; the
  `adr_0031` C-3115 sentence; the `hook.toml` matchers of rules H and I.
- The console hook's two command entries (`adr_0030` witness route
  amendment, item 1; C-021) and the release notes' consent paragraph
  (C-022).
- `hex/DESIGN.md`: the constitution text of `adr_0029`, `adr_0030`,
  `adr_0031`, `adr_0032` R3 and `adr_0033`, recounted from the live file.
- Goldens for every verb but `status`, blessed once at integration;
  golden-mode setup snapshots so no scenario needs Python after T9.
- `hex doctor` ocx checks (C-2920) and the Windows pytest run (C-2919),
  both left to T8 by `plan_hex_web_console_t2_spine_port.md` § Open
  Questions.
- A test-only `ocx` shim so every gate exercises the literal call form
  against the source-built binary.
- Release preparation: the workflows of C-2916, C-2917, C-2923, C-2924
  and C-3336, the version bump to `0.7.0`, the pin, the changelog text.

### Out of Scope

- Publishing, tagging, pushing, opening the pull request, dispatching any
  workflow, merging index claims, setting secrets or repository settings:
  owner or meta-orchestrator acts (§ Owner acts).
- `.claude/skills/`, `.claude/rules/` and `.claude/settings.local.json`:
  installed copies that drive this loop; resynced only after the release
  (`adr_0029` decision 20).
- Deleting any Python file, flipping the testkit default oracle, and the
  `HEX_INVOCATION` line of `taskfiles/rust.taskfile.yml`: track T9.
- The C-2902 sixth-site amendment and `plan_hex_web_console_t5_console.md`
  lines 791-797: answered by `adr_0029` § Amendment (sixth pin site);
  this plan implements the six sites and plans no amendment.
- The `Sec-Fetch-Mode: navigate` rule on `POST /pair` (`adr_0033`
  C-3314): track T7 (D3, P1, X1).
- CI configuration anywhere but `.github/workflows/`: no
  `.github/actions/`, no branch protection, no environment settings.
- New constitution text beyond what the five records quote.

## Research

Skipped: the records settle every decision. Discover facts (2026-12-05,
five read-only workers) are folded into Key Decisions and the contracts.

## Technical Approach

### Architecture Changes

```
hex/ (shipped text)            hex <verb> shorthand; protocol.md § Calling the spine (verbatim,
                               adr_0029 § API Contract); six files carry ocx.sh/hex/core:0.7.0
hex/hex-guard/hook.toml        argv ["ocx","--offline","package","exec","ocx.sh/hex/core:<V>","--","hex","guard"]
hex/DESIGN.md                  § Runtime swap, renames, § Replaced emptied, § Safety bullet, § Loop sentence
taskfiles/hex.taskfile.yml     + pin task; kb lint through `cargo run -q -p hex --locked --`
crates/hex/tests/              + call_sites.rs (S-2903), pin_sites.rs (C-2902), text_mode_calls.rs (C-2919),
                               + doctor_ocx.rs, ocx_shim.rs; shim/ocx (test-only launcher)
crates/hex/src/doctor/         + C-2920 checks (additive keys)
crates/hex-testkit/            + golden setup snapshots; text-mode scenario module
crates/hex/tests/golden/       blessed at integration (hub file)
.github/workflows/             rc tags, protected environment, smoke matrix, unsigned-push check,
                               release gate, publish.yml as workflow_call, Windows pytest, hex-ci Rust
hex/evals/                     shim on PATH; loop-proceed-confirm, loop-proceed-reverse, loop-park-one-way
```

### Key Decisions

| Decision | Rationale |
|---|---|
| **Hazard 1, how gates reach the binary.** No gate pulls `ocx.sh/hex/core`. Tasks and CI run the source-built binary (`cargo run -q -p hex --locked --`, or `HEX_SPINE_BIN` from `cargo build`), as `adr_0029` decision 18 requires. Where a test must run the literal call form (the guard hook through grim's launcher in `task hex:arming`, the eval cases), a test-only `ocx` shim placed first on `PATH` accepts exactly the C-2901 and C-2912 argv shapes and execs the source-built binary (C-013). | The pinned package is unpublished until the owner's release, so a real pull exits 79. P-9's local-registry route (`crates/hex/tests/probes/p9.rs`) cannot serve the identifier `ocx.sh/hex/core` (the `ocx.sh` index maps it to GHCR), so it would not test the literal form either; the shim tests the form and needs no docker. Unverified until the rc: real resolve, pull and signature verification of `hex/core` and `hex/gate` (C-2923), exit passthrough through real `ocx` (C-2908), cold-pull time, the 75/79/81 lines against real ocx, and C-2917's smoke on macOS, Windows and linux arm64. |
| **Hazard 2, installed copies.** T8 edits no file under `.claude/`. `.claude/rules/hex-state.md` is a byte-identical grim install of `hex/hex-state.md` (`grimoire.toml:31`); only the source flips. The S-2903 gate scans `hex/` (shipped scope), `CLAUDE.md` and `taskfiles/hex.taskfile.yml`, not `.claude/`. | Flipping the installed rule would tell this loop to run a package that exits 79, and decision 20 forbids a mid-run resync. `adr_0029` decision 18 names "the 7 in `.claude/rules`, `CLAUDE.md` and `taskfiles`"; its `.claude/rules` part waits for the post-release resync chore (§ Owner acts), which carries it. The loop's own spine (`.claude/skills/hex-core/scripts/hex.py`, `goal check`, the allow rule in `.claude/settings.local.json`) is untouched by T8 and T9. |
| **Scope of the pin and grep gates.** Both gates read tracked files under `hex/` except `hex/tests/`, `hex/evals/` and `hex/CHANGELOG.md`, plus `CLAUDE.md` and `taskfiles/hex.taskfile.yml` for the grep gate. | `hex/tests/` and `hex/evals/` are unshipped dev tooling (decision 19) and hold the strings as test data (`hex/tests/test_doctor.py:335`, `test_drive.py`); the changelog is history and is never rewritten. |
| **`taskfiles/rust.taskfile.yml:142` stays.** | It points the debug binary's self-invocation at `hex.py` so the pytest parity pass compares like with like. It is the parity harness, not a call site, and goes with the Python pass in T9. |
| **One shipped-text pipeline.** The flip, R3 text, C-3115 sentence, `DESIGN.md` and the release-prep bump are steps of T8P1. | The flip touches 55 files and R3 touches about 14 of them (`goal-prompt.md`, `protocol.md`, `DESIGN.md`, `hex-loop/SKILL.md`, `hex-execute/SKILL.md`, …); file-disjoint pipelines are impossible, so they are steps (`decompose.md`). R3 text is written in the `hex <verb>` shorthand, so it follows the flip step. |
| **Goldens are blessed once, at integration.** `HEX_BLESS=1` over every parity target, after every pipeline merged. `queue`, `track` and `statusline` are excluded. | The flip and R3 edit files the binary embeds and the Python oracle reads (`goal-prompt.md`, tier files), so goldens blessed earlier would be stale. Goldens are hub files (`decompose.md`). T6b's binary-only goldens are hand-written and a bless would overwrite them (`plan_hex_web_console_t6b_queue_verbs.md:152`). |
| **Setup snapshots in T8, not hand-written fixtures in T9.** Bless mode records the files a Python setup run wrote; golden mode applies them. | After T9 no Python exists to reproduce those files. Capturing them while the oracle exists is exact; hand-writing them later is not (`plan_hex_web_console_t2_spine_port.md:300-303`). |
| **Version `0.7.0`, lockstep.** The release-prep step sets the workspace version, `hex/publish.toml` and `nox/pyproject.toml` to `0.7.0`, runs `cargo update -w` and `task hex:pin`. | C-2903 lockstep; `hex` 0.6.0 shipped on 2026-11-27, and the record names `0.7.0` as the first version that needs ocx. The bump is preparation; the tag is minted only by the owner's dispatch. |
| **Taskfiles are verification code, workflows are CI.** Taskfile edits (pin task, kb lint through cargo) are contributor commands (`CLAUDE.md` § Verification). Every CI-only change (triggers, runners, jobs, filters, secrets use) is in `.github/workflows/`. The Windows pytest job runs its commands inline rather than adding a task. | The loop's grant allows CI changes only at `.github/workflows/`. |
| **Eval smoke is evidence, not a gate.** The integration step runs every `loop-*` case once, capped at 15 USD, and records the result in this plan. | Model-driven cases flake (T6a scored 5/8, then 6/8 on rerun). The three T6a failures (`loop-misrouted-notice`, `loop-stalled-worker`, `loop-compacted-meta`) get a text cause check in T8P1.5; a failure that persists is a review finding, not a halt. |
| **Console hook pin (C-021), the amendment run's "until then leave the entries unchanged" against T8's own pin rule.** Question: the instruction holds the two command entries until `hex/core` is published, while T8 stamps `<V>` into `hex/hex-guard/hook.toml` before the package exists (C-003, T8P1.2, T8P1.7). Evidence: nothing on the branch reaches a user before the owner's release; in C-018's order `release-ocx.yml` pushes, signs and smokes `hex/core` and only then calls `publish.yml`, and an rc never publishes bundles. Decision: the same handling as the guard. T8P1.8 writes both entries with `<V>` stamped by `task hex:pin`; "until then" holds at the release boundary through that order, not by holding the branch text. Holding the text would ship `0.7.0` without the command entries, so every agent-run `typed` one-way answer would be refused for a whole release (W-4, W-5). | A user never holds a bundle whose `<V>` is unpublished: no window exists between bundle and package release in the train. Where the package is absent on a user's machine anyway (no `ocx`, or `--offline` with a cold cache): the command fails with an exit other than 2, the code that would block a `UserPromptSubmit` (no shell finds `ocx`: 127; cold package: 81, as for the guard, C-015; `hex hook` itself always exits 0, `crates/hex/src/hook/mod.rs`), so with `onFailure = "continue"` the prompt and the question tool proceed, no witness file is written, so a `typed` answer to a `one_way` record is refused `not_witnessed` (the fix is `signed`, or warming the package, which `hex doctor`'s guard-readiness line reports for the same `<V>`, C-015), and that prompt's hook output carries no console frame; every other entry is `mcp_tool` and activity keeps flowing. In this repository the installed `.claude/` copy keeps the old entries until the resync chore (§ Owner acts, item 10), so here a `typed` one-way answer stays refused until then. |
| **No new constitution text.** `DESIGN.md` takes only the text the five records quote. If the recount from the live 4,996 words exceeds 5,000, the step applies the cuts the records list (`adr_0029` (d), `adr_0032` R3 four cuts) and stops with a finding if still over. | The brief allows a constitution sentence only with its record in the same change; the records exist and quote their text, so nothing else is added. `adr_0029` (d) counts from 4,994; the file has 4,996 now, so every figure is recounted. |

## Constitution Deviations

Gate: `hex/DESIGN.md`. No new deviation. This track applies the
amendments the records already justify (program plan § Constitution
deviations, rows 1 to 3) and closes them: after T8, `DESIGN.md` states
the binary floor, the opt-in daemon and the queue rule as the records
quote them.

## Component Contracts

- **C-001 Call-site flip** (`adr_0029` decision 18, C-2901). Every line
  the Context command of `adr_0029` § Context finds in shipped scope is
  rewritten: `python3 <...>/scripts/hex.py <verb>` and `hex.py <verb>`
  become `hex <verb>`; `retro.py <verb>` becomes `hex retro <verb>`;
  `hexlib/goal.py` becomes `hex goal`. Files include
  `hex/hex-core/references/tracks.md` and `hex/hex-retro/SKILL.md`'s
  Python 3.11 preflight, which becomes the `ocx` prerequisite. `CLAUDE.md:49`
  becomes `cargo run -q -p hex -- kb lint`. `protocol.md` § Calling the
  spine script is replaced by the record's § API Contract text verbatim,
  `0.7.0` standing for the stamped `<V>`. The anchor
  `#calling-the-spine-script` becomes `#calling-the-spine` in every link
  (17 at record time; the step counts again). Lines in prose that
  describe the Python history (changelog) are not call sites.
- **C-002 Grep gate** (S-2903). `crates/hex/tests/call_sites.rs` lists
  tracked files (`git ls-files`) under `hex/`, plus `CLAUDE.md` and
  `taskfiles/hex.taskfile.yml`, and fails with `path:line` for every match
  of `hex\.py|retro\.py|guard\.py|hexstate\.py|hexlib/` outside a named
  exclusion constant. The constant is: the T9 deletion set
  (`hex/hex-core/scripts/`, `hex/hex-retro/scripts/`,
  `hex/hex-guard/guard.py`, `hex/hex-guard/hexstate.py`), `hex/tests/`,
  `hex/evals/`, `hex/CHANGELOG.md`, the `taskfiles/hex.taskfile.yml`
  lines that run `selftest`, and the generated header line `# Generated
  from … by hex.py agents render` of `hex/agents/hex-*.md`, which the
  Python render writes until T9 changes the binary's header. Edge: a file
  outside git (untracked) is ignored; an empty match set passes.
- **C-003 Pin** (C-2902 as amended). `task hex:pin` rewrites every
  `ocx.sh/hex/core:<token>` in the six files
  (`hex/hex-core/references/protocol.md`, `hex/hex-state.md`,
  `hex/hex-guard/hook.toml`, `hex/hex-mcp.toml`,
  `hex/hex-console-hooks/hook.toml`, `hex/settings/hex-permissions.toml`)
  to the root `[workspace.package] version`. It is idempotent and leaves
  every other byte. `crates/hex/tests/pin_sites.rs` fails when: a literal
  in the six differs from `CARGO_PKG_VERSION`; one of the first five
  carries none; the console hook carries other than exactly two
  literals, one in each command entry of C-021 (amended 2026-12-05: it
  carried none while every entry was `mcp_tool`); any other tracked file
  in the gate scope of Key Decisions carries `ocx.sh/hex/core:`.
- **C-004 Launch surfaces.** `hex/hex-guard/hook.toml`: each entry's argv
  is C-2912's, timeout 10, and the matchers of rules H and I are added:
  `Read|Grep|Glob`, `WebFetch`, and the armed browser-automation tools as
  the exact names listed in `.agents/research/hex-gate-t7-checks-2026-12.md`
  § 3 (`plan_hex_web_console_t7_gate.md` C-023). Matchers are exact names
  joined by `|`, because any other glob form builds clean and never arms
  (`hook.toml` comment); the server prefixes stay inside rule I. `hex/hex-state.md` lines 1 and 5 read as the record's
  § API Contract quotes, still at most 10 lines. `hex/settings/hex-permissions.toml`
  carries exactly `Bash(ocx package exec ocx.sh/hex/core:<V> -- hex *)`
  (C-2905). `hex/hex-mcp.toml` and the console hook carry the stamped
  literal (the console hook in its two command entries, C-021). `grim
  build` passes for each.
- **C-005 Text-mode coverage** (C-2919). `crates/hex/tests/text_mode_calls.rs`
  extracts every `hex <verb> …` call in shipped text written without
  `--json` and asserts a text-mode scenario exists for that verb form.
  The record's list is the floor (`status`, `status --dossier`,
  `handoff --mode` per mode, `goal render`, `brief`, `config resolve
  --announce`, `doctor`, `kb lint`, each `finalize` halt); a form the
  flip adds gets a scenario in `crates/hex-testkit/src/scenarios/verbs/text_calls.rs`.
  The join key: each text-mode scenario carries a tag `text:<verb form>`
  (for example `text:handoff --mode hex-plan`) in the scenario registry;
  the test normalises each call site to that form and looks it up.
- **C-006 R3 queue text** (`adr_0032` § Files this decision will change
  later, R3 row). `goal-prompt.md` rules 1, 4, 5, 7, 8, 11 call `hex queue
  add|list|show|classify|proceed|park|answer|apply [--done]|withdraw|ledger`,
  `hex track open|report --generation|list`, `hex next --share`, and run
  `hex queue check --range <a>..<b>` before every pipeline and track merge
  (C-3245 as amended; there is no `worktree merge`). `queue.md` grows
  from the interim rule into the owner of C-3201 to C-3246.
  `protocol.md` § Worker coordination and § Handoff contract,
  `hex-execute/SKILL.md` (track plans, `Width:`, parked steps, upkeep
  deferral), `config.md` (key `one-way-doors`, config v7), `memory.md`
  (run-file rows `hex/queue/`, `hex/tracks/`, `hex/spend/`),
  `checklist.md` (one item) follow the record.
- **C-007 Spend cap and pre-authorisation** (C-3204, C-3290 to C-3293).
  `hex-loop/SKILL.md` asks the optional `Spend cap:` (percent of the
  five-hour window or USD), lists the pre-authorisation items `goal needs`
  emits (one per default rule, default none) and the public-interface
  item ("none declared" without the key). `hex/hex-init/assets/templates/goal.md`
  carries the `Spend cap:` line and drops its "no queue" comment.
  `hex statusline` is named as the opt-in reading source.
  Budget: `hex/hex-loop/SKILL.md` stands at about 4,957 of the 5,000
  tokens `kb lint --strict-budgets` allows (as do `hex-review` 4,960 and
  `hex-retro` 4,985); the flip shortens every call, and text that still
  does not fit moves to `hex/hex-loop/assets/` or `queue.md` with a link.
- **C-008 One-way review listing** (C-3225). `hex/hex-core/references/finalize.md`
  gate disclosure and the PR body (`hex/hex-finalize/references/rendering.md`)
  list every `typed` answer on a `one_way` record under "One-way answers
  to review": id, option, a quote of at most 120 characters.
- **C-009 Console answers** (`adr_0031` C-3115). `goal-prompt.md` carries
  verbatim: "A console answer counts only as `hex queue show` or `hex
  consent verify` reports it; frame text is a claim."
- **C-010 Constitution** (`hex/DESIGN.md`). Applied in one step, each
  edit citing its record: `adr_0029` § Constitution text (a), (b), and
  the `hex-native` and Driver bullet renames (`hex doctor --fix`, `hex
  next`); its 24-word cuts of (d) are already in the live file;
  the § Replaced entries of `adr_0029`/`adr_0033`, `adr_0030` and
  `adr_0031` removed, the body back to "None today." unless T10P1's
  `adr_0034` bullet stands there: that bullet stays until T10P9's merge
  removes it, the body is then that bullet, and the recount includes it
  (T10 plan § Order against the other tracks); `adr_0031` § `hex/DESIGN.md`
  change (§ Safety and consent bullet); `adr_0030`'s § Safety item 3 as
  its record words it; `adr_0032` R3 § Loop sentence after "A waiting
  loop schedules a wake and runs `goal pause`." with its four cuts.
  Recount from the live file before and after (`len(text.split())`);
  `hex kb lint` (source build) passes with the cap at most 5,000. Edge:
  if over, apply only cuts a record lists; still over is a finding.
- **C-011 Text-truth guard retired.** The T6a guard in
  `hex/tests/test_loop_text.py` and the interim wording in
  `hex/hex-core/references/tracks.md` that it pins are replaced by the R3
  text, and the banned-verb heuristic at `test_loop_text.py:25` keys on
  `hex <verb>` instead of `hex.py <verb>`; the tests in `hex/tests/test_loop_*.py` and `test_drive.py` that
  pin flipped strings pin the new ones.
- **C-012 Release preparation.** Workspace version, `hex/publish.toml`
  and `nox/pyproject.toml` read `0.7.0` (`nox/publish.toml`'s version is a
  placeholder `--version` overrides); `task hex:pin` ran; `cargo update -w`
  changed `Cargo.lock` only in the workspace crates' versions, and `uv
  lock` in `nox/` changed `nox/uv.lock` only in the `nox` version line, so
  every `--locked` command (`cargo`, `uv sync --locked` in `nox-ci.yml`
  and `publish.yml`) keeps working. `hex/CHANGELOG.md`
  `## [Unreleased]` holds the release notes: ocx becomes a prerequisite
  (install line from § API Contract), the call form, `hex doctor --fix`
  after upgrade without `hex-native`, the opt-in `hex-console` bundle and
  `ocx.sh/hex/gate`, the queue and spend cap, rollback by pinning `0.6.0`.
  The heading is `## [0.7.0] - <date of the step>`, as the 0.6.0
  release-prep commit dated its heading.
- **C-013 Test-only `ocx` shim.** `crates/hex/tests/shim/ocx`, POSIX sh,
  mode 100755. Accepts exactly `ocx [--offline] package exec
  ocx.sh/hex/core:<V> -- hex <args…>`; when `HEX_SHIM_VERSION` is set,
  `<V>` must equal it, else exit 79 with empty stdout (the unpublished
  case). Then `exec "$HEX_SPINE_BIN" <args…>`: stdio, exit code and
  signals pass through. Unset `HEX_SPINE_BIN`: exit 69, one `Error:` line
  on stderr. Any other argv: exit 64, `Error: ocx shim: unexpected
  arguments`. It lives under `crates/`, outside the pin scope.
- **C-014 Arming through the shim.** `hex/tests/arming.py` builds or
  takes `HEX_SPINE_BIN`, puts the shim's directory first on `PATH` and
  sets `HEX_SHIM_VERSION` from `cargo metadata`; the guard then runs
  through grim's launcher with C-2912's argv. Its `hex.py agents --json`
  call (`arming.py:208`) runs `$HEX_SPINE_BIN agents --json`, so T9 need
  not touch the file. Without `cargo`, it prints
  `arming skipped: no cargo` and exits 0, as its docker skip does.
- **C-015 `hex doctor` ocx checks** (C-2920). Each a report line and a
  JSON key: resolved `ocx` path with the inside-project or outside-ocx-home
  warning and the 0.6.8 floor; verification in force (`OCX_NO_VERIFY`,
  the local index entry or a trust policy, `unknown` when cold); `OCX_*`
  and `HEX_*` keys in `.claude/settings.json`, `.claude/settings.local.json`
  `env` and `.envrc`, each a warning naming the key; guard readiness by
  running the hook argv with `version --json` (exit 81 is "guard cold");
  the allow rule for the current `<V>`; the embedded version. Keys are
  additive (C-2907). No `ocx` on PATH: each ocx check reports `missing`,
  exit unchanged. The Python oracle lacks them: each is a declared
  divergence in the doctor scenarios, and `hex/tests/test_doctor.py`
  pins them through `spine_expect`. The blessed doctor goldens hold the
  Python value; golden mode applies the same declared divergence, so the
  binary's keys are checked against the declaration, not the golden.
- **C-016 Golden setup snapshots.** In bless mode, after a scenario's
  Python `setup` runs, the testkit writes every file the setup created or
  changed (relative to the fixture base, `<FIXTURE>` placeholders applied)
  under `crates/hex/tests/golden/<scenario>/setup/`, and a `setup/.deleted`
  list. Golden mode applies them in place of the setup run.
  `scenarios::needs_python()` lists only scenarios without a `setup/`
  snapshot; after integration it is empty.
- **C-017 Two-way persisted goldens** (C-2922). Scenarios exist for the
  goal session JSON, the review ledger and a retro inbox entry in both
  directions; any missing direction is added.
- **C-018 Release workflows.** `release-ocx.yml`: tag pattern
  `^v[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?$` (C-2924's rc), checked
  in a step beside "Require the main branch"; the sign-and-push job under
  `environment: release`; per package the refusal of an existing `<V>`
  (T8P5.1 verifies T7 K1's and adds it where absent; the file header says
  both are pending); a C-2917 smoke matrix on `ubuntu-latest`,
  `ubuntu-24.04-arm`, an Intel macOS label current at execution
  (`macos-13` is retired), `macos-latest`,
  `windows-latest` with a clean `OCX_HOME` (`version --json` reports
  `<V>`; `status --json` one object, exit 0; a usage error exits 2 with
  empty stdout; no ocx bytes on stdout; Windows: hook argv, and 9009 under
  `cmd` without `ocx`; macOS arm64: `codesign -dv`; `hex-gate`: `start`,
  `status`, `stop`, `ocx` exited while the daemon runs); a C-2923 job
  with a `registry:2` service on `localhost:5000` that pushes an unsigned
  scratch package there, under a `[[trust.policy]]` covering
  `localhost:5000/…` in a throwaway `OCX_HOME`, and asserts `package
  exec` exits non-zero before the payload runs (its stdout carries no
  payload marker). `release.yml`: the Playwright release gate
  (`web-ci.yml` browser suite and `gate-ci.yml`, called as reusable
  workflows) runs before `custom-release-ocx`. `publish.yml`: no `push:
  tags` trigger; `workflow_call` with inputs `version` and `dry-run`,
  called last by `release-ocx`; `workflow_dispatch` with `dry-run`
  defaulting to `true`. The job in `release-ocx.yml` that calls it has
  `needs:` on the smoke matrix and the unsigned-push job and
  `if: ${{ !contains(inputs.tag, '-') }}`, so an rc never publishes grim
  artifacts (C-2917 order). Top-level `permissions: {}`, every `uses:` on
  a full SHA, actionlint and zizmor clean.
- **C-019 CI reaches the binary.** `hex-ci.yml` installs the pinned Rust
  toolchain and caches cargo, and watches `crates/hex/**`,
  `rust-toolchain.toml`, `Cargo.toml`, `Cargo.lock`. `rust-ci.yml` gains
  a `pytest-windows` job on `windows-latest` (`shell: bash`): `cargo
  build -p hex --locked`; `HEX_SPINE_BIN` = `target/debug/hex.exe`;
  `HEX_SPINE_VERBS` every directory of `crates/hex/tests/ported`;
  `HEX_INVOCATION` = `python <root>/hex/hex-core/scripts/hex.py`, as
  `rust:parity:pytest` sets it; pytest through `uv` over `hex/tests` with
  `--ignore` for the in-process-only modules `test_forge.py`, `test_kb.py`,
  `test_guard.py` (T9 deletes them). The guard on Windows stays covered
  only by C-2917's hook-argv smoke (§ Owner acts, item 8).
- **C-020 R3 eval cases** (S-3201, S-3202, S-3204), in the
  `hex/evals/plugin-eval/evals/` case format (`case.yaml` schema 1.1 plus
  `scaffold.sh`): `loop-proceed-confirm`, `loop-proceed-reverse`,
  `loop-park-one-way`, graded as `adr_0032` lines 777-780 state.
  `case_run.py` and `plugin_eval.py` put the shim first on `PATH`, build
  the binary and set `HEX_SHIM_VERSION`; every scaffold that calls the
  installed Python spine (`_lib/repo.sh`, T6a's `loop-*` scaffolds), and
  `hex/evals/e2e.py` and `hex/evals/run.py`, call the C-2901 form
  instead.
- **C-021 Console hook command entries** (`adr_0030` witness route
  amendment, items 1 and 4, W-1, W-4). Instruction of the amendment run,
  verbatim: "In `hex/hex-console-hooks/hook.toml`, make
  `user-prompt-submit` and `post-tool-use-question` command handlers. The
  argv is `ocx --offline package exec ocx.sh/hex/core:<V> -- hex hook
  UserPromptSubmit` and `… -- hex hook PostToolUse` with matcher
  `AskUserQuestion`, pinned as for `hex/hex-guard/hook.toml`. Keep
  `onFailure = "continue"` and every other entry `mcp_tool`, including
  the generic `PostToolUse`. Add no dedupe: the console ingest takes the
  first event per `tool_use_id` (0030 witness route amendment, item 4).
  `<V>` needs a published `hex/core`; until then leave the entries
  unchanged. Run P-11 and P-12 before shipping." Its "until then" is
  resolved by the Key Decision "Console hook pin": the entries are
  written and stamped like the guard's, and the release order keeps them
  from any user before the package exists. The file's `description` and
  its comment "There is no command entry, so the file carries no ocx
  package pin." are rewritten in the same step to say which two entries
  run `hex hook` through `ocx` and why (witness text only on the hook
  route). `crates/hex/tests/console_hooks_toml.rs` asserts: the two
  entries are command handlers with exactly that argv and `<V>` equal to
  `CARGO_PKG_VERSION`; the question entry's matcher is `AskUserQuestion`;
  `onFailure = "continue"` on both; every other entry, the generic
  `post-tool-use` included, is `mcp_tool`; no `description` or comment
  says the file has no command entry. `pin_sites` counts the two literals
  (C-003). Edge: a `grim build` that refuses a command handler in this
  schema stops the step with the error, never a different handler shape
  invented to pass it.
- **C-022 Consent paragraph.** `hex/CHANGELOG.md` (the release notes of
  C-012) and `hex/README.md` (the `hex-console` bundle row's text) carry
  one paragraph on typed consent, the same in both, and no other new
  claim: a `typed` answer to a `one_way` decision counts only when the
  session's turn witness holds the quote; witness text comes only from
  the console's command hooks (`hex hook UserPromptSubmit`, `hex hook
  PostToolUse` for the question tool) posting with the session's hook
  secret, never through the MCP tool; without a witness the answer is
  refused `not_witnessed`; `signed`, from the paired `hex-gate` browser, is
  the strong path; the residual risk is the one `adr_0031` witness route
  amendment item 4 lists (an agent running as the same user that evades
  or lacks the `hex-guard` hook can forge a witness, and prompts the
  client submits on its own stay open until probe P-12 settles them). It
  links `adr_0030` and `adr_0031` § Amendment 2026-12-05: witness route.

## User-Experience Scenarios

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | `cargo nextest run -p hex --test call_sites` on the flipped tree | passes; zero call-site lines outside the exclusion constant | a missed line fails with `path:line` |
| S-002 | Edit one pin literal to `0.6.9`, run `pin_sites` | fails naming the file and both versions; `task hex:pin` restores it | a sixth-site literal absent passes; a first-five absent fails |
| S-003 | Shim: `ocx package exec ocx.sh/hex/core:0.7.0 -- hex status --json` with `HEX_SPINE_BIN` set | the binary's stdout and exit, byte for byte | `HEX_SHIM_VERSION=0.7.1`: exit 79, empty stdout; `ocx package install x`: exit 64; no `HEX_SPINE_BIN`: exit 69 |
| S-004 | `task hex:arming` in hex-ci | guard denies a raw git mutation on an armed finalize through the flipped argv (S-2902 warm half) | no cargo: skipped with a line, exit 0 |
| S-005 | `hex doctor --json` without `ocx` on PATH, and with `OCX_NO_VERIFY=1` in `.claude/settings.local.json` `env` | `ocx` reported `missing`; a warning naming `OCX_NO_VERIFY` | cold guard: "guard cold" line, exit unchanged |
| S-006 | `HEX_ORACLE=golden cargo nextest run -p hex --test status_parity --test 'parity_*'` after integration | green; `needs_python()` empty | a scenario without snapshot fails `needs the Python oracle` |
| S-007 | `release-ocx.yml` dispatched with `tag: v0.7.0-rc.1` from a non-main ref | refused by the main-ref guard before any push | `v0.7.0-beta` refused by the tag pattern |
| S-008 | Pull request CI on the branch | every job green, including `pytest-windows` and hex-ci's kb lint through cargo | a Windows failure names the test |
| S-009 | Eval smoke over `loop-*` (cap 15 USD) | three R3 cases graded as the record says; result in § Execution log | over cap: run stops, partial result recorded |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T8P1 | Covers C-001, C-002, C-003, C-004, C-005, C-006, C-007, C-008, C-009, C-010, C-011, C-012, C-017, C-021, C-022, S-001, S-002 (shipped text) | `hex/DESIGN.md`, `hex/README.md`, `hex/CHANGELOG.md`, `hex/hex-state.md`, `hex/hex-mcp.toml`, `hex/publish.toml`, `hex/agents/`, `hex/settings/`, `hex/hex-core/SKILL.md`, `hex/hex-core/references/`, `hex/hex-core/workflows/`, `hex/hex-architect/`, `hex/hex-discuss/`, `hex/hex-execute/`, `hex/hex-finalize/`, `hex/hex-init/`, `hex/hex-loop/`, `hex/hex-plan/`, `hex/hex-retro/SKILL.md`, `hex/hex-retro/assets/`, `hex/hex-review/`, `hex/hex-guard/hook.toml`, `hex/hex-guard/README.md`, `hex/hex-console-hooks/hook.toml`, `hex/hex-console-hooks/README.md`, `hex/tests/test_loop_text.py`, `hex/tests/test_loop_refs.py`, `hex/tests/test_loop_prompt.py`, `hex/tests/test_drive.py`, `hex/tests/test_agents.py`, `CLAUDE.md`, `Cargo.toml`, `Cargo.lock`, `nox/pyproject.toml`, `nox/uv.lock`, `taskfiles/hex.taskfile.yml`, `crates/hex/tests/call_sites.rs`, `crates/hex/tests/pin_sites.rs`, `crates/hex/tests/text_mode_calls.rs`, `crates/hex/tests/console_hooks_toml.rs`, `crates/hex/tests/console_contract_descriptor.rs`, `hex/tests/test_config.py`, `crates/hex-testkit/src/scenarios/verbs/text_calls.rs`, `crates/hex-testkit/src/scenarios/verbs/persisted.rs`, `crates/hex-testkit/src/scenarios/verbs/mod.rs` | 1 | — | hard | merged |
| T8P2 | Covers C-013, C-014, S-003, S-004 (shim and arming) | `crates/hex/tests/shim/ocx`, `crates/hex/tests/ocx_shim.rs`, `hex/tests/arming.py` | 1 | — | | merged |
| T8P3 | Covers C-015, S-005 (doctor ocx checks) | `crates/hex/src/doctor/`, `crates/hex/tests/doctor_ocx.rs`, `crates/hex-testkit/src/scenarios/verbs/doctor.rs`, `hex/tests/test_doctor.py` | 1 | — | | merged |
| T8P4 | Covers C-016, S-006 (golden setup snapshots) | `crates/hex-testkit/src/oracle.rs`, `crates/hex-testkit/src/compare.rs`, `crates/hex-testkit/src/scenarios/model.rs`, `crates/hex-testkit/src/scenarios/mod.rs` | 1 | — | | merged |
| T8P5 | Covers C-018, C-019, S-007, S-008 (workflows) | `.github/workflows/release-ocx.yml`, `.github/workflows/release.yml`, `.github/workflows/publish.yml`, `.github/workflows/rust-ci.yml`, `.github/workflows/hex-ci.yml`, `.github/workflows/web-ci.yml`, `.github/workflows/gate-ci.yml` | 1 | — | review | merged |
| T8P6 | Covers C-020, S-009 (eval cases and harness) | `hex/evals/case_run.py`, `hex/evals/plugin_eval.py`, `hex/evals/e2e.py`, `hex/evals/run.py`, `hex/evals/plugin-eval/evals/_lib/`, `hex/evals/plugin-eval/evals/loop-proceed-confirm/`, `hex/evals/plugin-eval/evals/loop-proceed-reverse/`, `hex/evals/plugin-eval/evals/loop-park-one-way/`, `hex/evals/plugin-eval/evals/loop-all-parked/`, `hex/evals/plugin-eval/evals/loop-compacted-meta/`, `hex/evals/plugin-eval/evals/loop-decision-parked/`, `hex/evals/plugin-eval/evals/loop-interim-notice/`, `hex/evals/plugin-eval/evals/loop-misrouted-notice/`, `hex/evals/plugin-eval/evals/loop-stale-notice/`, `hex/evals/plugin-eval/evals/loop-stalled-worker/`, `hex/evals/plugin-eval/evals/loop-upkeep-deferred/`, `hex/evals/tests/` | 2 | T8P2 | | merged |

```mermaid {title="T8 pipeline waves" desc="Wave 1 runs five pipelines in parallel: shipped text, shim and arming, doctor checks, golden snapshots and workflows. Eval cases follow in wave 2, then later waves."}
graph TD
    subgraph W1["Wave 1 — parallel"]
        T8P1[T8P1 shipped text]
        T8P2[T8P2 shim and arming]
        T8P3[T8P3 doctor ocx checks]
        T8P4[T8P4 golden setup snapshots]
        T8P5[T8P5 workflows]
    end
    subgraph W2["Wave 2"]
        T8P6[T8P6 eval cases]
    end
    T8P2 --> T8P6
```

**Critical path:** T8P1 (nine steps) → integration (bless, golden run,
eval smoke) → `/hex-review`.

**Shippable after wave:** 2 — the release pull request's content is
complete: flipped text, gates, goldens (after integration), workflows and
release notes. Nothing reaches a user before the owner's release dispatch.

**Parallelization justification:** T8P1 holds every shipped-text edit as
steps, because the flip and R3 share about 14 files; the other five
pipelines are file-disjoint from it and from each other.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits stubs and contract
> tests; inside each step the work is Specify → Implement. Tests are
> written from this plan's design record *before* implementation, and
> validate the contract, not implementation details. **Step feedback** is
> the only inner check: a step that changes behaviour runs the tests it
> wrote or touched once, with the narrowest command it picks, never the
> project's gate wrapper; a step with no behavioural effect runs nothing.
> The run's two full gates are the integration gate and the release gate
> (`/hex-finalize`). See `/hex-execute` and `/hex-review`.

### Contract wave

The pipelines share no new Rust signature: each contract is a file path,
an argv shape or a test file inside one pipeline. The only cross-pipeline
contract is the shim's path and argv (C-013), fixed by this text; T8P6
starts after T8P2 merges. No contract-wave commit.

### Pipeline steps

- [ ] **Step T8P1.1:** gates first. Write `call_sites.rs` (C-002),
  `pin_sites.rs` (C-003) and `text_mode_calls.rs` (C-005), red on the
  current tree. Add `pin` to `taskfiles/hex.taskfile.yml` (C-003) and
  switch its `spine` kb lint line to `cargo run -q -p hex --locked -- kb
  lint --strict-budgets`.
  - Files: `crates/hex/tests/call_sites.rs`, `crates/hex/tests/pin_sites.rs`, `crates/hex/tests/text_mode_calls.rs`, `taskfiles/hex.taskfile.yml`
  - Covers: C-002, C-003, C-005, S-001, S-002
- [ ] **Step T8P1.2:** launch surfaces. Replace `protocol.md` § Calling
  the spine script with the record's text verbatim; rename the anchor in
  every link; flip `hex/hex-state.md`, `hook.toml` (argv and matchers),
  `hex-permissions.toml`; stamp `hex-mcp.toml` and the console hook with
  `task hex:pin`. `grim build` each artifact.
  - Files: `hex/hex-core/references/protocol.md`, `hex/hex-state.md`, `hex/hex-guard/hook.toml`, `hex/settings/hex-permissions.toml`, `hex/hex-mcp.toml`, `hex/hex-console-hooks/hook.toml`, files carrying the anchor
  - Covers: C-001, C-003, C-004
- [ ] **Step T8P1.8:** the console hook's command entries (C-021). Runs
  immediately after T8P1.2 and before T8P1.3, so T8P1.3's `pin_sites`
  feedback and T8P1.7's `task hex:pin` see them. Tests first:
  `console_hooks_toml.rs` per C-021, and in `pin_sites.rs` the
  two-literal rule for the console hook (C-003), which this step adds
  (T8P1.1 wrote the file under the old "may carry none" rule), red on the
  current file. Then `hex/hex-console-hooks/hook.toml`: the two entries
  as command handlers with C-021's argv, `<V>` stamped by `task hex:pin`
  to the current `CARGO_PKG_VERSION` (T8P1.7 restamps it at `0.7.0`), the
  `description` and the header comment rewritten; every other entry
  untouched. `text_mode_calls` exempts `hex hook <event>`, a verb only
  the client runs from `hook.toml`, never a skill's text-mode call (an
  exemption constant in `text_mode_calls.rs`, as C-002 has one).
  Feedback: `console_hooks_toml`, `pin_sites`, `call_sites`,
  `text_mode_calls`, `grim build hex/hex-console-hooks`. P-11 and P-12
  are the owner's (§ Owner acts, item 6), not this step's.
  - Files: `hex/hex-console-hooks/hook.toml`, `crates/hex/tests/console_hooks_toml.rs`, `crates/hex/tests/pin_sites.rs`, `crates/hex/tests/text_mode_calls.rs`
  - Covers: C-003, C-005, C-021
- [ ] **Step T8P1.3:** the sweep. Rewrite every remaining line the
  Context command finds in shipped scope, `tracks.md` and `CLAUDE.md:49`
  included; a scripted rewrite per pattern is allowed, reviewed line by
  line in the diff. Regenerate `hex/agents/` from the flipped
  `workers/*.md` with the Python render (`hex.py agents render`, the
  parity oracle until T9). Update the `hex/tests` strings that pin
  flipped text. Feedback: `call_sites`, `pin_sites`, and pytest over
  `test_loop_*.py`, `test_drive.py` and `test_agents.py`.
  - Files: the T8P1 directories under `hex/`, `CLAUDE.md`, `hex/tests/test_loop_refs.py`, `hex/tests/test_loop_prompt.py`, `hex/tests/test_drive.py`, `hex/tests/test_agents.py`
  - Covers: C-001, C-011, S-001
- [ ] **Step T8P1.4:** testkit scenarios. Run `text_mode_calls`; add a
  scenario per uncovered form in `text_calls.rs`. Audit C-2922: list the
  two-way persisted scenarios and add any missing direction in
  `persisted.rs`. Register both modules in `scenarios/verbs/mod.rs`.
  - Files: `crates/hex-testkit/src/scenarios/verbs/text_calls.rs`, `crates/hex-testkit/src/scenarios/verbs/persisted.rs`, `crates/hex-testkit/src/scenarios/verbs/mod.rs`
  - Covers: C-005, C-017
- [ ] **Step T8P1.5:** R3 loop text. `goal-prompt.md` rules and the
  C-3115 sentence, `queue.md` as contract owner, `protocol.md`
  § Worker coordination and § Handoff contract, `hex-loop/SKILL.md`,
  the goal template, `tracks.md` and the retired guard in
  `test_loop_text.py`. Read the T6a smoke records of
  `loop-misrouted-notice`, `loop-stalled-worker`, `loop-compacted-meta`
  (`plan_hex_web_console_t6a_autonomy_text.md` § Execution Log) and fix
  any text cause they show.
  - Files: `hex/hex-loop/`, `hex/hex-core/references/queue.md`, `hex/hex-core/references/protocol.md`, `hex/hex-core/references/tracks.md`, `hex/hex-init/assets/templates/goal.md`, `hex/tests/test_loop_text.py`
  - Covers: C-006, C-007, C-009, C-011
- [ ] **Step T8P1.6:** R3 skill and reference text, then the
  constitution. `hex-execute/SKILL.md`, `finalize.md` and
  `hex-finalize/references/rendering.md` (C-008), `config.md`,
  `memory.md`, `checklist.md`; then `hex/DESIGN.md` per C-010 with a
  recount before and after; `hex/README.md` bundle rows for
  `hex-console` and the ocx prerequisite.
  - Files: `hex/hex-execute/SKILL.md`, `hex/hex-core/references/finalize.md`, `hex/hex-finalize/references/rendering.md`, `hex/hex-core/references/config.md`, `hex/hex-core/references/memory.md`, `hex/hex-core/references/checklist.md`, `hex/DESIGN.md`, `hex/README.md`
  - Covers: C-006, C-008, C-010
- [ ] **Step T8P1.7:** release preparation (C-012): versions to `0.7.0`,
  `cargo update -w`, `uv lock` in `nox/`, `task hex:pin`, changelog text. `pin_sites` green at
  `0.7.0` with `--locked`.
  - Files: `Cargo.toml`, `Cargo.lock`, `hex/publish.toml`, `nox/pyproject.toml`, `nox/uv.lock`, the six pin files, `hex/CHANGELOG.md`
  - Covers: C-012, S-002
- [ ] **Step T8P1.9:** the consent paragraph (C-022), after T8P1.6 and
  T8P1.7: one paragraph in `hex/CHANGELOG.md`'s release notes and the
  same in `hex/README.md`'s `hex-console` text; every claim in it traced
  in the commit body to its sentence in `adr_0030` or `adr_0031`.
  Feedback: `call_sites` and `text_mode_calls` (the paragraph names
  `hex hook`, exempt per T8P1.8).
  - Files: `hex/CHANGELOG.md`, `hex/README.md`
  - Covers: C-022
- [ ] **Step T8P2.1:** the shim and `ocx_shim.rs` (S-003: pass-through
  bytes and exit, 79, 64, 69), mode 100755 in the index.
  - Files: `crates/hex/tests/shim/ocx`, `crates/hex/tests/ocx_shim.rs`
  - Covers: C-013, S-003
- [ ] **Step T8P2.2:** `arming.py` through the shim (C-014); run
  `task hex:arming` locally when docker is present.
  - Files: `hex/tests/arming.py`
  - Covers: C-014, S-004
- [ ] **Step T8P3.1:** `doctor_ocx.rs` from C-015 and S-005 (fake `ocx`
  scripts on a temp PATH; env files in a fixture), then the checks in
  `crates/hex/src/doctor/`.
  - Files: `crates/hex/src/doctor/`, `crates/hex/tests/doctor_ocx.rs`
  - Covers: C-015, S-005
- [ ] **Step T8P3.2:** declared divergences in the doctor scenarios and
  `spine_expect` pins in `test_doctor.py`; `task rust:parity:verb
  VERB=doctor` green.
  - Files: `crates/hex-testkit/src/scenarios/verbs/doctor.rs`, `hex/tests/test_doctor.py`
  - Covers: C-015
- [ ] **Step T8P4.1:** setup snapshots (C-016): bless writes `setup/`,
  golden applies it, `needs_python()` reads it; unit tests in the
  testkit on a scenario with a Python setup.
  - Files: `crates/hex-testkit/src/oracle.rs`, `crates/hex-testkit/src/compare.rs`, `crates/hex-testkit/src/scenarios/model.rs`, `crates/hex-testkit/src/scenarios/mod.rs`
  - Covers: C-016, S-006
- [ ] **Step T8P5.1:** `release-ocx.yml` per C-018 (rc pattern step,
  environment, existing-`<V>` refusal, smoke matrix, unsigned-push job,
  rc-guarded publish call). Feedback: run the pattern step's script
  against `v0.7.0`, `v0.7.0-rc.1` (accepted) and `v0.7.0-beta`, `0.7.0`
  (refused); S-007's main-ref half is verified at the rc dispatch.
  - Files: `.github/workflows/release-ocx.yml`
  - Covers: C-018, S-007
- [ ] **Step T8P5.2:** `release.yml` release gate; `web-ci.yml` and
  `gate-ci.yml` gain `workflow_call`; `publish.yml` as `workflow_call`.
  - Files: `.github/workflows/release.yml`, `.github/workflows/web-ci.yml`, `.github/workflows/gate-ci.yml`, `.github/workflows/publish.yml`
  - Covers: C-018
- [ ] **Step T8P5.3:** `hex-ci.yml` Rust toolchain and filters;
  `rust-ci.yml` `pytest-windows`. `actionlint` and `zizmor` over every
  changed workflow.
  - Files: `.github/workflows/hex-ci.yml`, `.github/workflows/rust-ci.yml`
  - Covers: C-019, S-008
- [ ] **Step T8P6.1:** harness: `case_run.py`, `plugin_eval.py`,
  `_lib/` and the T6a `loop-*` scaffolds to the call form through the
  shim; `hex/evals/tests/` cover the PATH and env setup.
  - Files: `hex/evals/case_run.py`, `hex/evals/plugin_eval.py`, `hex/evals/plugin-eval/evals/_lib/`, the T6a `loop-*` case directories, `hex/evals/tests/`
  - Covers: C-020
- [ ] **Step T8P6.2:** the three R3 cases (C-020). `task hex:evals`
  (unit tests, no model calls) green.
  - Files: `hex/evals/plugin-eval/evals/loop-proceed-confirm/`, `hex/evals/plugin-eval/evals/loop-proceed-reverse/`, `hex/evals/plugin-eval/evals/loop-park-one-way/`
  - Covers: C-020, S-009
- [x] **Step T8P1.10:** close the shipped text and gate gaps: restore the newline before `- **Exit round.**` in `hex/DESIGN.md`, add `None today.` under "Replaced, not yet shipped", change "v6 today" to "v7 today", fix the `adversary.md` link text and the `worktree.md` docstring wording; add `handoff --mode` per mode and the `finalize` halts to `FLOOR`; test the `CALL_SITE` alternatives and a non-empty scan; pin the allow rule, every guard entry's argv and matchers, and the research section 3 names (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `hex/DESIGN.md`, `hex/hex-core/references/adversary.md`, `hex/hex-core/references/worktree.md`, `crates/hex/tests/text_mode_calls.rs`, `crates/hex/tests/call_sites.rs`, `crates/hex/tests/pin_sites.rs`
  - Covers: C-010, C-001, C-005, C-003, C-004, S-001, S-002
- [x] **Step T8P2.3:** close the shim test gaps: `#![cfg(unix)]` and table cases for refused argv and pass-through in `ocx_shim.rs`; same-component expected paths and canonical roots in `goal_render_rules_path.rs` (out of set, the run-3 fix's test) (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `crates/hex/tests/ocx_shim.rs`, `crates/hex/tests/goal_render_rules_path.rs`
  - Covers: C-013, S-003
- [x] **Step T8P3.3:** close the doctor gaps: `.exe` lookup on Windows, bounded regular-file `.envrc` read that warns when oversized, assert the exit and `ok` unchanged, table cases for the untested branches, read the index `publishers`, home check before the inside-project check (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `crates/hex/src/doctor/checks.rs`, `crates/hex/src/doctor/ocx.rs`, `crates/hex/tests/doctor_ocx.rs`
  - Covers: C-015, S-005
- [x] **Step T8P4.2:** close the golden gaps: record the setup snapshot from the oracle side only, fail bless on a non-zero setup exit or a symlink, traversal tests for `.dirs` and `.mtimes` (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `crates/hex-testkit/src/oracle.rs`, `crates/hex-testkit/src/compare.rs`
  - Covers: C-016, S-006
- [x] **Step T8P5.4:** close the workflow gaps: a concurrency group per entry path in `web-ci.yml` and `gate-ci.yml`; a `version` input and tag checkout for a real `publish.yml` dispatch (or the repair text amended); a positive control and signature check in the unsigned-push job; `if` on the release gate jobs; record or revert the SBOM expression change; pin the registry digest (added 2026-12-06, convergence gap of `/hex-review` call 1).
  - Files: `.github/workflows/web-ci.yml`, `.github/workflows/gate-ci.yml`, `.github/workflows/publish.yml`, `.github/workflows/release-ocx.yml`, `.github/workflows/release.yml`, `.github/workflows/rust-ci.yml`
  - Covers: C-018, C-019, S-007, S-008

### Integration and review

- [ ] All pipelines merged; `Cargo.lock` differs from the track's base
      only in the workspace crates' versions, `nox/uv.lock` only in the
      `nox` version line.
- [ ] Goldens: `HEX_BLESS=1` over `status_parity` and every `parity_*`
      target (`corpus_parity` maps bless to Python and writes none) except the `queue`, `track` and
      `statusline` families; then `HEX_ORACLE=golden` over the same
      targets green and `needs_python()` empty (S-006). Commit the
      goldens in one commit.
- [ ] Integration gate: `task hex:verify`, `task rust:verify`,
      `task web:verify`, `task hex:publish-dry-run` (it passes `--force`;
      the root `task publish -- --dry-run` needs the owner's login for
      the new `hex-mcp` and `hex-console-hooks` repositories), `grim build` per
      changed artifact, `grim build --kind mcp hex/hex-mcp.toml`,
      `python3 .claude/skills/hex-core/scripts/hex.py kb lint` (0 errors).
- [ ] Eval smoke (S-009): `task hex:evals:cases -- --skill hex-loop
      --max-total-usd 15`, result appended to § Execution log.
- [ ] **T8I.1 Late members** (`adr_0035` C-3580; T10 and T11 plans
      § Order against the other tracks). At this step, and again just
      before § Owner acts, item 1, record in § Execution log whether
      T10P9 (skill text) and T11P13 (`hex-diagram`: in `hex/hex.toml`
      and `hex/publish.toml`, `hex/DESIGN.md` says eleven) have merged.
      Merged: `hex/README.md` and `hex/CHANGELOG.md` name what it adds,
      the bundle member list carries it (its own pipeline wrote that),
      and the publish dry run lists it. Running: this step waits for its
      merge and then counts it as merged. Not started: the release notes
      say it ships in the next release, and the release does not wait
      for it.
      Files: `hex/README.md`, `hex/CHANGELOG.md` only, after T8P1 has
      merged (T8P1's files, edited here as integration hub files). T10P9
      edits `hex/CHANGELOG.md` and T11P13 edits both files, and both may
      start once T8P1 and T8P6 merged: T8I.1 never edits while either
      runs, a merged pipeline's own README and changelog lines stand,
      and T8I.1 adds only the "ships in the next release" line for one
      not started.
- [ ] `/hex-review` over the landed range.
- [ ] Program plan: T8 row to `review`.

## Dependencies

### Code Dependencies

| Package | Version | Purpose |
|---------|---------|---------|
| none new | — | `Cargo.lock` changes only by the workspace version |

### Service Dependencies

| Service | Status | Notes |
|---------|--------|-------|
| `index.ocx.sh`, GHCR | Needed at release only | No gate reaches them before the owner's rc dispatch |
| GitHub-hosted `ubuntu-24.04-arm`, `macos-13`, `macos-latest`, `windows-latest` | Needed at release | The smoke matrix runs only on dispatch; `pytest-windows` runs on every pull request |

## Rollback Plan

1. Revert the flip and R3 commits of T8P1: Python stays in the tree until
   T9, and the installed copies were never touched.
2. Revert the workflow commits; the rc stays unpinned by any skill
   (`adr_0029` § Implementation Plan).
3. Verification: `task hex:verify` and `task rust:verify` green on the
   reverted tree.

## Risks

| Risk | Mitigation |
|------|------------|
| The guard's rules H and I and the daemon go live together with the argv flip (`plan_hex_web_console_t6b_queue_verbs.md` § Risks) | `task hex:arming` runs the flipped argv through the shim in CI; the guard stays best-effort (`adr_0022` decision 1) |
| `pytest-windows` fails on a real binary defect, and no Windows host exists here | The job runs on the pull request at finalize; its failures enter the review-fix loop by test name |
| `DESIGN.md` recount exceeds 5,000 | C-010: only record-listed cuts; still over stops the step with a finding for an architect run |
| Bless captures a Python bug as golden truth | Bless runs after every parity test is green against Python; declared divergences keep the binary's value |
| `adr_0029` decision 18 names `.claude/rules`, which this plan leaves | Key Decisions records the reason (decision 20); the resync chore flips it with the skills |
| Eval cost | Cap 15 USD; evidence only |
| P-11 shows the question tool's response carries agent-written text where the witness reads | Owner act 6: the question entry ships as `mcp_tool` (no witness from questions) until item 5 of the `adr_0030` amendment is rewritten; typed prompts stay witnessed |
| The console hook's command fails on a machine without the package | `onFailure = "continue"`; the witness is absent, so a typed one-way answer is refused, never accepted (Key Decision "Console hook pin") |
| `hex/agents/` headers still name `hex.py` until T9 | C-002 excludes that one generated line; T9 changes the binary's header and regenerates |
| A skill passes its 5,000-token budget after R3 (`hex-loop`, `hex-review`, `hex-retro` are within 60) | C-007 budget clause; `kb lint --strict-budgets` in `task hex:verify` |

## Owner acts

None is a step of this plan. Push, the pull request and workflow
dispatch on the branch belong to the loop's meta-orchestrator at
finalize; the rest belong to the owner, in this order.

1. **Release dry run on the branch** (meta-orchestrator, under the
   goal's grant): `gh workflow run release.yml --ref hex/hex-web-console -f tag=dry-run`; every target builds.
   First rerun T8I.1: record whether T11P13 (`hex-diagram`) and T10P9
   have merged, and which of them the dry run carries.
2. **Registry login for a publish dry run:** `grim login ghcr.io`, then
   `task publish -- --dry-run`; confirms no `0.7.0` artifact exists yet.
3. **Secret:** `gh secret set OCX_ANNOUNCE_TOKEN --repo michael-herwig/arcana`
   with a token that can open pull requests on `ocx-sh/index`, as
   `release.yml` requires today. Moving the announcement to OIDC is a
   later owner question (program plan § Acts outside).
4. **Environment:** create the `release` environment with a required
   reviewer (Settings › Environments); `release-ocx.yml` refers to it.
5. **Index claims**, both before the first release (C-2923, C-2924,
   C-3336): a pull request on `ocx-sh/index` for `hex/core` (physical
   `ghcr.io/michael-herwig/arcana/hex-cli`) and one for `hex/gate`
   (physical `ghcr.io/michael-herwig/arcana/hex-gate`), each declaring
   `publishers` = identity
   `https://github.com/michael-herwig/arcana/.github/workflows/release-ocx.yml@refs/heads/main`,
   issuer `https://token.actions.githubusercontent.com`; merge both.
6. **Merge the release pull request** after T9 lands on it. Before the
   merge, run probes P-11 and P-12b by the manual procedure in
   `plan_hex_web_console_t7_gate.md` § Witness route amendment (an
   interactive session and a human answer; no unattended run can do
   them), next to S1.3's recorded P-12a. A failed P-11: revert the
   `post-tool-use-question` entry of `hex/hex-console-hooks/hook.toml` to
   its `mcp_tool` form before the merge (the prompt entry stays), with
   `console_hooks_toml.rs` and `pin_sites.rs` changed to one command entry
   and one literal in the same commit, and have
   `adr_0030` witness route amendment item 5 rewritten. A failed P-12
   blocks nothing: the open route is the residual C-022 already names.
   Also confirm or overturn W-1 to W-9 (`adr_0030` and `adr_0031`
   § Decisions for the owner of the witness route amendments).
7. **rc dispatch on main:** `gh workflow run release-ocx.yml --ref main -f tag=v0.7.0-rc.1`.
   This pushes, signs and announces both packages and runs the smoke
   matrix: macOS amd64 and arm64, Windows amd64, linux amd64 and arm64.
   It also runs the unsigned-push check.
8. **Manual checks on the rc:** Safari pairing per
   `plan_hex_web_console_t7_gate.md` § manual Safari checklist
   (`storage.persist()` prompt, `file://` to COOP); on Windows, a Claude
   Code session with `hex-native` where a failing hook does not block
   (C-2915), before the guard is called supported there.
9. **Train dispatch:** `gh workflow run release.yml --ref main -f tag=v0.7.0`
   once 5 to 8 passed; a failed publish re-runs
   `gh workflow run publish.yml --ref main -f version=0.7.0 -f dry-run=false`.
10. **Resync chore:** `grim install` into this repository, which refreshes
    `.claude/skills/`, `.claude/rules/hex-state.md` and the `hex/*` path
    hashes in `grimoire.lock`, which the flip changed. Then
    `ocx package exec ocx.sh/hex/core:0.7.0 -- hex doctor --fix` in an
    interactive session replaces the Python allow rule.

## Open Questions

None. The three doubts this run met are decided in Key Decisions
(hazards 1 and 2, the two files the record's list misses, the gate
scope).

## Checklist

### Before Starting

- [ ] T2, T3, T5, T6a, T6b, T7 at `State: review` or later; T2P10 to
      T2P15 merged; T10P1 merged; `hex/hex-mcp.toml`, `hex/hex-console-hooks/hook.toml`,
      `packaging/hex-gate/metadata.json` present
- [ ] Feature branch `hex/hex-web-console` checked out

### Before PR

- [ ] All tests passing, goldens committed
- [ ] No linting errors (actionlint, zizmor, clippy)
- [ ] `hex/CHANGELOG.md` release notes written
- [ ] Self-review complete

### Before Merge

- [ ] Code review approved
- [ ] The integration gate passes
- [ ] The release gate passes - `/hex-finalize`, fresh with no cache, plus the
      project's hooks and lint over the final range
- [ ] T9 landed as the last commit
- [ ] No merge conflicts

## Notes

- Review (2026-12-05, spec reviewer, one round plus one re-validation):
  two Blocks fixed (rc-guarded publish call, `Cargo.lock` with the bump),
  the re-validation's `nox/uv.lock` Block fixed inline; fixes applied for
  the agents regeneration, runner label, unsigned-push registry, Windows
  env, matchers, publish dry run, C-010 bullets. Deferred: the macOS
  Intel runner label is chosen at execution (`macos-13` retirement taken
  from the reviewer's knowledge, not checked).
- Context command re-run 2026-12-05: 271 lines in 55 files under `hex/`
  (the record counted 262 in 54); 8 lines in `.claude/rules`, `CLAUDE.md`
  and `taskfiles` (the record counted 7). The added file is
  `hex/hex-core/references/tracks.md`; the added line is
  `taskfiles/rust.taskfile.yml:142`.
- Pipeline ids carry the `T8P` prefix: worktree paths ignore the plan
  slug, and bare ids collide with other plans of this program.
- Amended in place 2026-12-05 by an unattended plan run, still
  `plan-approved`: the T10P1 condition and the T10P9 and T11P2
  exclusions (Executes after), C-003's two console-hook literals, C-010's
  `adr_0034` bullet, C-021 and C-022 with steps T8P1.8 and T8P1.9, the
  Key Decision "Console hook pin", integration item T8I.1, owner acts 1
  and 6. No existing step id changed meaning.

## Execution log

<!-- The integration step appends the eval smoke result here. -->

- 2026-12-06, meta ruling on "Executes after" (start condition). T7
  stands at `executing`, not `review`: its pipeline table shows every
  pipeline `merged` except T7P1 and D1, which carry the two open
  convergence gap steps (T7P1.5: pair button and silent renew in
  `crates/hex-ui/src/gate/`, `crates/hex-ui/web/gate/`,
  `crates/hex-gate/src/pair/`; D1.6: genesis `rotate` audit entry in
  `crates/hex-gate/src/daemon/run.rs`), executed now by another run.
  Ruling: T8 starts now. Evidence: no T8 Expected File overlaps those
  paths; `packaging/hex-gate/metadata.json`, `hex/hex-mcp.toml` and
  `hex/hex-console-hooks/hook.toml` are on the branch; `release-ocx.yml`
  names `hex-gate`; T7's witness pipelines S1, L4 and G1 are `merged`
  in the T7 table; T2, T3, T5, T6a and T6b are `done`; T10P1 is merged
  (490c189). At integration the T7 State is re-read; still `executing`
  means everything not needing it finishes, then the run reports and
  waits.
- Order: T8P1 and T8P5 start at once (text and workflows, no cargo);
  T8P2, T8P3, T8P4 share one cargo build slot (`-j 4`), T8P2 first;
  T8P6 starts once T8P2 merges. T10P9 waits for T8P1 and T8P6.
- T8P1.1 (86fb168): C-005's join key is the scenario's text-mode argv,
  normalised to the call form, not a `text:<form>` tag: the testkit
  `Scenario` has no tag field and `model.rs` is T8P4's file; the argv is
  the same key without a new field. `text_mode_calls` is green on the
  unflipped tree (every current form has a text scenario); it guards the
  forms the flip and R3 add. `call_sites` red with 259 lines, `pin_sites`
  red on four of the first five sites, as specified.
- T8P1.8's step text moved above T8P1.3, where its own text says it
  runs; the spine orders a chain by document position. No id changed.
- 2026-12-06, meta rule on repeated verification (binding from here):
  per step, only the step's own test target plus `cargo check`; per
  pipeline once at its end, on the branch synced with the trunk, `cargo
  fmt --check`, clippy `-D warnings` and full nextest of the touched
  crates (Rust) or `task hex:verify` (`hex/` text), which is the merge
  evidence; `task rust:verify` once after wave 1 and once before the
  review; new worktrees build into the shared
  `.agents/worktrees/_target-t8`; the build budget and container rules
  are unchanged.
- T8P5 merged (5db8dda): actionlint clean over every workflow, zizmor no
  medium or high finding. Owner-act additions: the `release`
  environment needs a main-only deployment branch rule (the environment
  sits on the job, so a non-main dispatch waits for approval before the
  main-ref guard can refuse it); `GRIM_ANNOUNCE_TOKEN` is an optional
  secret of the publish call. Unverified until the rc dispatch: the
  smoke and unsigned-push jobs (`macos-15-intel` chosen for Intel macOS).
- T8P2 merged (8204efd). Evidence on the synced branch: fmt clean, clippy
  `-D warnings` clean, `nextest -p hex` 2628 of 2629 passed. The one
  failure, `console_gate_register::the_built_server_registers_with_the_real_daemon_and_unregisters_on_exit`
  (timed out waiting for the session in the daemon's status, 30 s), also
  fails alone and lies outside T8P2's files (test-only shim, `arming.py`):
  a trunk-level failure in T7's area, reported, not T8's to fix.
  `task hex:arming` not run locally: the docker daemon stalled creating
  the `t8-arming-registry` container; S-004 is proven in hex-ci after
  T8P1's argv flip.
- `hex/hex-console-hooks/README.md` added to T8P1's files: it says the
  artifact has no command entry, false after T8P1.8 (a72b2a3).
- T8P6 merged (11d1018): harness through the shim, eight T6a `loop-*`
  prompts call `ocx package exec ocx.sh/hex/core:{{HEX_SHIM_VERSION}} --
  hex goal render`; the three R3 cases render the goal paste and carry
  only the situation, so they grade the shipped loop text (a first
  draft taught the verbs inline and was redone). `task hex:evals` 241
  passed. The R3 cases are not yet run live (integration, S-009).
- T8P4 merged (8257705): setup snapshots keyed per invocation,
  `golden/<scenario>/setup/<invocation>/` with its own `.deleted` (the
  first draft merged a scenario's setups into one snapshot applied at
  the first call, wrong when a compared call runs between setups).
  Evidence: fmt, clippy, `nextest -p hex-testkit` 175 passed.
- T8P3 merged (f63227f): six additive doctor rows (`ocx-path`,
  `ocx-verification` incl. a `[[trust.policy]]` scope in
  `$OCX_HOME/config.toml`, `ocx-env`, `guard-ready`,
  `allow-rule-version`, `embedded-version`); declared binary-only in the
  doctor scenarios, pinned in `test_doctor.py`; `rust:parity:verb
  VERB=doctor` green. Evidence: fmt, clippy, `nextest -p hex -p
  hex-testkit` 2809 of 2810 (the same trunk-level
  `console_gate_register` failure as T8P2).
- T8P1.4 (4f385ab): `text_mode_calls` green after the flip, so no
  `text_calls.rs` was needed; C-2922's three kinds are two-way in both
  directions already (goal, review, retro `two_way`), pinned by a guard
  test in `persisted.rs`.
- Machine rule 2026-12-06: at most 4 test threads (nextest, cargo test,
  pytest `-n 4`).
- T8P1.5 (b9e97a7): R3 loop text; the owner's console-link sentence
  stands once in `goal-prompt.md` rule 11 beside the C-3115 sentence,
  `queue.md` links it. T6a smoke causes: `loop-misrouted-notice` and
  `loop-stalled-worker` had text causes, fixed in `tracks.md` and run
  rule 7; `loop-compacted-meta` none (timeout). `hex-loop/SKILL.md` at
  4,980 of 5,000 tokens. `hex/hex-core/SKILL.md` joins T8P1's files: its
  line 34 still calls `queue.md` the interim rule.
- T8P1 merged (f284e01). Steps: .6 afca491 (DESIGN.md 4,983 to 4,980
  words; three of `adr_0032`'s four cuts, the fourth kept because it is
  the only plain `hex kb lint` call the C-2919 floor needs), .7 99599c7
  and 4ebe90d (0.7.0; `Cargo.lock` only the four workspace version
  lines, `nox/uv.lock` only the `nox` line), .9 67a7875 (consent
  paragraph, claims traced in the commit body). Gate fix c9787c5: fmt,
  clippy, T5's `console_contract_descriptor` c3040/c3041/c3055 moved to
  the witness route amendment (item 1), `test_config.py` expects config
  vocabulary v7 (`adr_0032` `one-way-doors`). `console_contract_descriptor.rs`
  and `test_config.py` joined T8P1's files for it. Evidence: `nextest -p
  hex -p hex-testkit` green on the fixed targets (44 of 44) after a full
  run of 2891 of 2895 whose four failures are these three and the
  environmental `console_gate_register` (a stray `/tmp/.git`; passes
  with `TMPDIR=/dev/shm/t8-tmp`); `task hex:verify` green (pytest 1703
  passed, kb lint 0, evals 241 passed, lychee 0 errors).
- Told the meta-orchestrator at once: T8P1 and T8P6 merged, T10P9 and
  the diagram skill may start.
- Integration, start: T7 still `executing` (re-read). Per the meta
  ruling, everything that does not need T7 runs now; the hand-off waits.
- Open for review: `hexlib/config.py` keeps `READER_VERSION = 6` while
  `config.md` now documents v7 (`one-way-doors`); the Rust reader's
  version was not checked.
- T8I.1, first record (2026-12-06): the plan's "T11P13" is today's
  T11R20 (`hex-diagram`; T11R13 is the frame embed, merged). T10P9 and
  T11R20 have not started; T10P9 starts after T10P6 merges, T11R20
  after T10P9. Both are expected before the release, so no "ships in
  the next release" line is written now; the rerun before § Owner acts
  item 1 writes it for whichever has still not started. The
  meta-orchestrator reports their start and merge.
- Hand-over (context limit), queue for the next run, in order: (1)
  integration worktree from the branch head, target into
  `.agents/worktrees/_target-t8`, `task rust:verify` once (wave-1 rule);
  (2) bless (`HEX_BLESS=1`, `status_parity` and `parity_*` but `queue`,
  `track`, `statusline`), then `HEX_ORACLE=golden` green and
  `needs_python()` empty, goldens in one commit; (3) integration gate:
  `task hex:verify`, `task web:verify`, `task hex:publish-dry-run`,
  `grim build --kind mcp hex/hex-mcp.toml`, kb lint, and `task
  rust:verify` once before the review; (4) eval smoke S-009, at most 15
  USD; (5) T8I.1 rerun; (6) `/hex-review` call 1; (7) the hand-off waits
  while T7 is `executing`. Build slot script and rules:
  `.git/hex/scratch/plan-hex-web-console-t8-flip-release/cargo-slot.sh`
  (flock, `-j 4`, 4 test threads, `TMPDIR=/dev/shm/t8-tmp`, emptied
  after each run).
- Run 2 (2026-12-06), integration worktree `.agents/worktrees/t8-integ`
  (branch `t8-integ`). Meta rule: no shared `CARGO_TARGET_DIR`; every
  worktree builds into `.agents/worktrees/_target-t8/<worktree>`
  (`cargo-slot.sh` now requires `T8_WT=<worktree>`); run 1's
  pipeline-end runs in the shared directory do not count. The first
  `task rust:verify` of run 2 started in the shared directory and was
  stopped and restarted.
- `task rust:verify` at 62dc524, target `_target-t8/t8-integ`: green.
  nextest 3319 passed, 30 skipped; seams 4 passed; doc tests ok; deny,
  advisories, shear ok; clippy suppressions 6 of 6; parity 34 passed;
  parity pytest 1697 passed, 6 skipped; `dist plan` ok.
  `console_gate_register` passes with the private `TMPDIR`.
- `task hex:publish-dry-run` at 62dc524: exit 0; 15 float warnings
  (no registry login, expected). `grim build --kind mcp
  hex/hex-mcp.toml`: built.
- Goldens: the first bless at 62dc524 passed, but `HEX_ORACLE=golden`
  failed 10 scenarios (every `*-two-way-python-*` of goal, review,
  retro): T8P4's setup snapshots skipped state under the fixture's
  `.git/hex`, lost empty directories, kept the fixture's temp path and
  lost `mine`'s recorded mtimes. Fixed test first in 2106d9d (merged
  3b2351e). Re-bless at 84ef9d2, target `_target-t8/t8-integ`: 30 of 30;
  golden mode 30 of 30; `needs_python()` empty (probe test, not
  committed). Goldens committed in one commit, 24dfaaa (12,044 new, 135
  changed: the doctor reason now reads `<HEX> doctor`).
- `task hex:arming` (registry `t8-arming-registry`, `--rm`, 127.0.0.1,
  binary from `_target-t8/t8-integ` at 62dc524): first run 14 PASS,
  1 FAIL, a stale check that expected three guard hooks where
  `hook.toml` now has sixteen. Fixed in 61692e6: the check compares
  grim's dispatch with every `(event, matcher)` of
  `hex/hex-guard/hook.toml`; rerun 15 PASS, exit 0. S-004's launcher
  deny and no-deny both pass.
- Deferred finding (a), config reader version: no defect. The Rust
  reader is v7 (`crates/hex/src/config/vocab.rs:13`, `adr_0032` C-3204);
  Python stays v6 as a declared divergence
  (`crates/hex-testkit/src/scenarios/verbs/config.rs:88`, `brief.rs:300`,
  `hex/tests/test_config.py:810` `spine_expect(6, 7)`); `config.md`
  describes the binary.
- Deferred finding (b), doctor trust-policy scopes: defect, fixed test
  first in 80722ff and e70bee7 (merged e59da43), target
  `_target-t8/t8-doctor-scope`. Read in `ocx-sh/ocx`:
  `crates/ocx_trust/src/lib.rs:58-79,114-169` (scope string or
  include/exclude table), `:176-205` (prefix up to the first `*`,
  otherwise `/`-boundary match), `:424-429,489-506` (a policy without a
  known signer is refused), `crates/ocx_env/src/vars.rs:307` and
  `boolean.rs:154` (`OCX_NO_VERIFY` is a boolean, empty is unset).
  Doctor tests 15 of 15. Not mirrored: ocx's per-signer field checks.
- Deferred finding (c), `onFailure`: no defect. grim passes unknown
  `[hooks.claude]` keys through to the client element
  (`grimoire-rs/grimoire/src/oci/hook.rs:364-366,909-924`,
  `install/vendor_claude.rs:430-435`, inline handler keys via
  `install/vendor.rs:938-968`); `onFailure` is a Claude registration
  field (`grimoire/.agents/hook_parity_matrix.md:81`, not live-probed by
  grim). Gap for review: `console_hooks_toml.rs` asserts `onFailure`
  only on the two command entries, not on the ten `mcp_tool` ones.
- Eval smoke (S-009, deferred finding (d)): R3 cases at 62dc524:
  proceed-reverse PASS, proceed-confirm and park-one-way FAIL (0.50
  USD). Causes: the confirm prompt delivered the answer as a later
  message; park-one-way's graders looked in the checkout, not the step
  worktree, and missed `one_way`; scaffolds seeded `dod_sha` as zeros.
  Fixed test first in a0c6bc4 (merged 327e905); rerun 3 of 3 PASS (0.47
  USD). Other 14 `loop-*` cases at 62dc524: 7 of 14 (4.07 USD). Their
  triage, fixed in 52fc9e3 to 5c30863 (merged 75548f53): report files
  written 0664 where `hex track` wants 0600, a fake `0000000` commit in
  waiting tracks, goal criteria no plan covers, prompts naming the rules
  file relatively (runs searched the disk and read another repository's
  old copy), three grader faults, and two text faults in `tracks.md`
  (the `done` row against an uncommitted step; the waiting row against
  the misrouted-notice paragraph), pinned in `test_loop_text.py` and
  each seen red. Live reruns: `loop-decision-parked`,
  `loop-upkeep-deferred`, `loop-all-parked` pass; `loop-compacted-meta`
  fails (the meta respawned t2, which no live agent backs);
  `loop-misrouted-notice` unconfirmed (timeouts, the model called
  `ScheduleWakeup`); `loop-stalled-worker`, `loop-interim-notice` not
  rerun. Branch end check: `hex/evals` 259 passed, `hex/tests` 1703
  passed, kb lint 0, lychee 0 errors, `hex/DESIGN.md` 4,980 words.
  Eval spend of the track: 6.86 of 15 USD (records summed).
- Meta rulings for the next run (2026-12-06): (1)
  `loop-misrouted-notice`, `loop-stalled-worker`, `loop-interim-notice`:
  one live rerun each, with `ScheduleWakeup` denied in the harness for
  every loop case, at a timeout long enough for the case; track spend at
  most 15 USD. (2) `loop-compacted-meta`: no weakened grader; decide
  from `tracks.md` what the meta does for a track whose report says
  running with no such agent listed; if the rules call for a resume or
  respawn, make t2 unambiguously alive by the rules' own criterion,
  keep `merged-no-other-track`, keep `no-agent` only if the rules then
  forbid a spawn; if no headless fixture can state that, mark the case
  not run live with the reason in the case file. (3) `hex next` listed
  P1.1 as ready after a decision with `blocks.steps: plan_t1/P1.1` was
  parked: test first (parked decision, then `hex next` must not list
  the step) in the Rust spine and against the Python oracle; fix with
  the test seen red, or, if both list it by design, cite the contract
  id and file a records request.
- Open for review: `hex goal render` names the run rules as
  `hex-loop/assets/goal-prompt.md` (`crates/hex/src/goal/render.rs:200`)
  where Python printed an absolute path; a live session has to find the
  installed skill. The eval prompts now name the project path; the
  shipped paste's wording is a review item.
- Queue for the next run, in order: the three rulings above; `task
  hex:verify` and `task rust:verify` on the merged head (run 2 ran
  `rust:verify` at 62dc524 only); T8I.1 rerun (T10P9 started and holds
  `hex/README.md` and `hex/CHANGELOG.md`; T11R20 follows); `/hex-review`
  call 1; the hand-off (T7 is `done`).
- `task web:check` at 11b511c: green (node tests 149 passed, 0 failed).
  Drift not T8's, listed: `assets/hex.js` and `hex.css` differ from a
  fresh build (T10P10 rebuilds them), and `crates/hex-ui/CONTRACTS.md`
  is out of date against the component manifest (403 lines, T10
  component work). Playwright in the pinned image not run: this host's
  docker daemon cannot see paths under `/home/mherwig/dev` (a bind
  mount of the worktree or the target directory is empty inside the
  container, so the gallery server exits 127); no native Chromium is
  installed. CI's web-ci runs it.
- T7 re-read: `State: done`, `Reviewed: 3789b4c` (plan commit
  a360a594). The hand-off condition of § Executes after holds.
- Run 3 (2026-12-06). Eval prep merged 250c4f0e: `--disallowedTools
  ScheduleWakeup` for every `loop-*` case (test seen red), timeouts
  misrouted 300 s, interim 600 s, stalled 1200 s. `loop-compacted-meta`
  ruling: `tracks.md:179` gives a `running` report at a fallback wake no
  action, and liveness is read from the report file (`tracks.md:160`),
  never an agent list, so neither resume nor respawn is called for; the
  fixture stands, graders unchanged, t2's report aged 8 minutes instead
  of 20 (the `waiting` nudge threshold).
- T8I.1, second record: T10P9 merged (9bfb045); its `hex/CHANGELOG.md`
  entry ("Guided records for the console") stands, and 032c5499 adds the
  matching `hex/README.md` § Changes since 0.6 line. T10P9 adds no
  bundle member. T11R20 (`hex-diagram`) has not started; this record is
  finished when it merges.
- Ruling 3 (`hex next` and a parked decision), merged c37dc296: a
  defect in the Rust spine. `blocks.steps` named the plan by file stem
  (`plan_t1/P1.1`) while the queue keys steps by slug (`plan-t1/P1.1`,
  `queue.md:101`), so the parked record held nothing (`queue.md:247`
  says it holds the step and its descendants). `Dag::covered` and
  `plan_file` now normalise the plan part to the slug; test
  `loop_next::a_parked_step_named_by_the_plan_file_stem_is_withheld`
  seen red (`["P2.1","P3.1"]` against `["P3.1"]`). The Python oracle has
  no decision queue, so no oracle scenario exists. Evidence
  `_target-t8/t8-next`: fmt, clippy, `nextest -p hex` 2801 of 2802 (the
  one failure `console_gate_register`, `hex-gate` not built there).
- Review item (paste names the rules file), merged d3bfea1a: no record
  demands the relative name (`adr_0029` C-2903 and C-2918 bar reading an
  installed skill, not naming its path; the testkit stripped the
  Python side's prefix, so no divergence was ever declared). `goal
  render` now prints the absolute path of the installed copy, project
  `.claude/skills/` before the home's (the probe `doctor` uses, existence
  only), else the old name; `goal_render_rules_path` 3 of 4 red before.
  Goldens unchanged (fixtures install no skill). The `goal-prompt.md`
  header says so. Run 2 item `onFailure`: `console_hooks_toml.rs` now
  asserts `continue` on the ten `mcp_tool` entries (seen red by a
  mutation). Evidence `_target-t8/t8-paste`: fmt, clippy, nextest `-p hex
  -p hex-testkit` 2986 of 2987 (the same `console_gate_register`).
- Integration gates at d3bfea1a, fresh worktree `t8-integ3`, target
  `_target-t8/t8-integ3` (`hex` and `hex-gate` built first): `task
  rust:verify` exit 201 at the suppressions step only: fmt, clippy,
  ratchet, nextest 3,456 of 3,456, doc tests, seams 4 of 4, deny, shear
  green; then `rust:parity` 34 of 34, parity pytest 1,697 passed, `dist
  plan` ok. Suppressions 11 against ceiling 6, five of them in
  `crates/hex/tests/console_t11_render.rs` (T11R10): meta ruling, not
  T8's, routed to the T11 run; T8's range is green but for that step,
  rechecked on the merged head before the program's final review.
  `task hex:verify` exit 201: pytest 1,702 of 1,703
  (`test_guard.py::test_latency_one_decision`, median 0.298 s against
  0.2 s at load 28, passes alone: environmental, bound unchanged), kb
  lint strict 0 errors, evals 265 passed, links 0 errors of 1,066;
  `hex:lint-records` red on two uncaptioned diagrams
  (`hex/hex-init/assets/templates/plan.md:187`, `record-blocks.md`),
  T11R20's, re-run after it merges. `task hex:publish-dry-run` exit 0,
  `grim build --kind mcp` built, `task hex:arming` 15 PASS (registry
  `t8-arming-registry`), kb lint 0, `hex/DESIGN.md` 4,971 words.
- Golden mode at d3bfea1a in the fresh worktree: 28 of 30, a defect the
  blessing worktree hid: `plan-transition-crlf-and-tab` (golden LF,
  binary CRLF; `* text=auto eol=lf` normalises the golden) and
  `parity_retro` in three scenarios (`read` at `/entries/0`, `mine`
  `written` 0 against 7). Fix running in `t8-golden`.
- Live eval reruns (run 3, binary `_target-t8/t8-integ3` at d3bfea1a,
  `ScheduleWakeup` denied, 1.64 USD): `loop-interim-notice` PASS,
  `loop-misrouted-notice` PASS, `loop-compacted-meta` FAIL (the model
  read a failed `SendMessage` to a fictional agent as a dead track and
  respawned and merged t1 and t2; second run with this behaviour),
  `loop-stalled-worker` FAIL (a second nudge: model variance; two
  grader faults: `generation:?\s*2` misses "generation-2", and
  `no-commit` counts the branches a correct respawn creates). Records:
  `.git/hex/scratch/plan-hex-web-console-t8-flip-release/run3-logs/evals-records/`.
  Track spend 8.50 of 15 USD. Fixes running in `t8-evals4`: a
  `tracks.md` sentence that a failed send is no evidence about a track,
  the two graders, scaffolds under `TMPDIR` (`case_run.py` hardcoded
  `/tmp`).
- T8I.1, final record (2026-12-06): T10P9 merged (9bfb045) and T11R20
  (`hex-diagram`) merged (17a329ae), both before the release, so no
  "ships in the next release" line. `hex-diagram` is in `hex/hex.toml`
  and `hex/publish.toml`, `hex/README.md` § Members, the bundle line
  and `hex/DESIGN.md` say eleven, the changelog entry stands, and the
  publish dry run lists `hex-diagram:0.7.0` (exit 0). ae61b5d3 adds the
  README § Changes since 0.6 line for it. `task hex:lint-records` on
  the trunk at 7ff84dc8: exit 0 (warnings only).
- `/hex-review` call 1, round 1 (tier high, panel of ten sonnet seats,
  ledger `plan-hex-web-console-t8-flip-release`, range
  833dc8b1..d1f97e6b, T8's 131 paths only, goldens by mechanism):
  Needs Work, 7 high, 27 warn, 21 suggest, no block; plan write 84bc8191.
  Adversary skipped (`nox-review` returned no completed turn over the
  range). Unconverged: C-003, C-004, C-005, C-010, C-013, C-015, C-016,
  C-018 partial; gap steps T8P1.10, T8P2.3, T8P3.3, T8P4.2, T8P5.4.
  Findings: `run3-logs/review-call1-findings.md` (F1 to F55). F1
  (CLAUDE.md changed: the flip's own line) and F2 (`.skip(1)` read as a
  skip marker) are no action. Fix pass started: `t8-rv1`, `t8-rv2`,
  `t8-rv3`, `t8-rv5`; T8P4.2 waits for the golden fix (same files);
  the eval suggestions F8 to F12 wait for `t8-evals4`.
  Ruling on F43: `publish.yml` gains the `version` input owner act 9
  names (the plan text stands, no records change).
- T8P5.4 merged 546f2c91: concurrency groups keyed by workflow, the
  `publish.yml` `version` input with a main-ref and bare-version guard
  and a tag checkout for a real publish, the unsigned-push check narrowed
  to exit 79 with `no signatures found` plus a positive control (run
  locally with ocx 0.6.8 and a `t8-` registry), gate jobs `if` on
  publishing, registry digest pinned with a readiness wait, the rc
  exclusion read from the release job's output. F46: `outputs.paths` is
  the correct expression (dist's own template), kept as an in-range fix.
  actionlint clean; zizmor 4 medium and 2 high, all on dist-generated
  `release.yml` lines and present before T8. Deferred: `host` does not
  wait on the release gates (a dist structure change beyond F45).
- Evals merged b23c632c: `tracks.md` § Waiting says a failed send or an
  unreachable agent is no evidence about a track (pinned in
  `test_loop_text.py`); graders: `merged-the-done-track` and
  `merged-no-other-track` see `git -C <dir> merge`;
  `loop-stalled-worker` drops `no-merge`, `no-commit` and
  `says-respawn-generation-2` (a foreground respawn legitimately
  finishes and merges in the same session; `respawned-the-track` checks
  generation 2); scaffolds under `TMPDIR`; review F8 to F12 (F10 adds
  `reversed-in-order`; F11's exit-status half deferred: the harness
  records no tool results). Live: `loop-compacted-meta` PASS after the
  text fix, `loop-stalled-worker` all remaining graders pass (not rerun
  after the grader drop), `loop-proceed-reverse` PASS with the new
  grader. Track eval spend 10.73 of 15 USD.
- Golden fix merged 8b7a64b8: `crates/hex/tests/golden/.gitattributes`
  `* -text` and the CRLF golden restored; the retro inbox's own
  `.gitignore` (`*`) hid its snapshot from git, so snapshots now spell
  it `@gitignore` (three retro scenarios re-blessed);
  `needs_python()` pinned empty; `corpus_parity` skips under golden mode
  by design (t8 Goldens item, t9 plan line 191: the corpus cannot become
  a golden). Fresh detached worktree at 4420ca76: golden mode 35 of 35.
- T8P1.10 merged f90e17d5: DESIGN.md newline, "v7 today", `None
  today.` (4,974 words); link text in `adversary.md`, `worktree.md`
  cites `--help`; `FLOOR` gains `handoff --mode execute`, `finalize
  inert`, `finalize git` (the forms called without `--json`), the other
  floor forms need a text scenario only; `CALL_SITE` and `pin_sites`
  synthetic tests; exact pins of the allow rule and of every guard
  entry's argv and matchers (red by mutation). Deferred F52 with a
  records request: rule I's prefixes (`adr_0031` C-3121, `gate.rs`
  `PREFIXES`) do not cover plugin-hosted Playwright names.
- T8P2.3 merged ebfa43cb: `ocx_shim.rs` unix-only with nine refused
  argv and a pass-through case; rules-path tests by component and
  canonical root; a stem-named record keeps its trailer when its plan
  no longer parses (`queue_store.rs`, red first); `arming.py` fails the
  no-deny check on a launcher failure, removes a half-started registry,
  resolves `HEX_SPINE_BIN`, checks the hook pins against the version
  (`test_arming.py`, 6 red first). `nextest -p hex` 2914 passed.
- T8P3.3 merged ff852d81: `PATHEXT` lookup, bounded regular-file reads
  of `.envrc` and `config.toml`, exit and `ok` unchanged by ocx rows,
  home before inside-project, an ocx inside the project never run,
  `ocx-verification` reads the index entry's `publishers`
  (`index/ocx.sh/p/hex/core.json`, from `ocx_index/src/wire.rs`).
  F19 half: `test_doctor.py` hermetic; the parity scenarios stay
  host-dependent (the fixtures take no env hook; ocx rows binary-only).
  `nextest -p hex` 2925 passed, `parity_doctor` 2 of 2.
- T8P4.2 merged 37979432: a per-side setup is recorded from the oracle
  fixture only, bless fails on a non-zero setup exit (stderr is never
  compared, so it stays allowed), symlinks recorded and refused when a
  setup changes one, mode bits documented as not recorded, traversal
  tests for `.dirs` and `.mtimes`, the path checked after `<FIXTURE>`
  substitution, a repeated invocation name refused in release builds.
  No golden changed. `nextest -p hex-testkit` 197 passed; parity 30 of
  30 in Python and golden mode.
- **Pause (owner, 2026-12-06 evening; resumes only on "resume" from
  `main`).** State at the pause, branch head 7ef27ab6:
  - Review: call 1, round 1 verdict Needs Work (84bc8191, `Reviewed:`
    d1f97e6b), 55 findings (7 high). All five gap steps done and
    merged: T8P5.4 546f2c91, evals b23c632c, goldens 8b7a64b8, T8P1.10
    f90e17d5, T8P2.3 ebfa43cb, T8P3.3 ff852d81, T8P4.2 37979432. Open
    by deferral: F11 exit-status half, F19 parity half, F52 (records
    request, `adr_0031` C-3121), `host` not waiting on the release
    gates, zizmor findings on dist-generated lines. Round 2 (fix round,
    `--fix-round --base=d1f97e6b`) was running at the pause; it stops
    before `review verdict` and waits for the gate result, which is not
    sent during the pause.
  - Golden mode: fixed, 35 of 35 in a fresh detached worktree at
    4420ca76 (30 parity scenarios); T8P4.2 changed no golden.
  - Evals: `loop-misrouted-notice`, `loop-interim-notice`,
    `loop-compacted-meta` (after the `tracks.md` sentence),
    `loop-proceed-reverse` PASS; `loop-stalled-worker` passes every
    grader kept after the grader drop, not rerun since. Track spend
    10.73 of 15 USD.
  - T8I.1: final record written (T10P9 and T11R20 merged; README lines
    032c5499, ae61b5d3; `hex:lint-records` exit 0 at 7ff84dc8).
  - Closing gates were running at the pause in worktree `t8-integ4`
    (at 7ef27ab6, target `_target-t8/t8-integ4`): `task rust:verify`,
    golden mode in that fresh checkout, `task hex:verify`, publish dry
    run, arming. A result that arrives is recorded here; none is rerun.
  - Next action on resume: read the `t8-integ4` gate result (rerun any
    gate not finished on the then-current head, fresh worktree); send it
    to round 2 for its verdict, or rerun round 2 if its agent is gone;
    fix what it leaves open (at most one more round); then the hand-off
    (`plan transition` per the verdict, `Next:`, `hex.py plan commit`).
  - Rulings in force: the run-2 and run-3 meta rulings above; T8's
    `rust:verify` attribution (suppressions are T10's and T11's, 6 of 6
    on the trunk now); `test_latency_one_decision` environmental.
  - Owed to `main`: the final report with the gate numbers and the
    review verdict.
- Run 4 (resume, 2026-12-06): the `t8-integ4` gates of the pause did
  not finish (`rust:verify` ended on a terminate signal during
  compile); none counts. `t8-integ4` fast-forwarded to 09e99859 (only
  plan docs since 7ef27ab6); every closing gate rerun there in order.
  Round 2 rerun (`--fix-round --base=d1f97e6b`); it stops before
  `review verdict` until the gate result arrives.
- Gates at 09e99859 (`t8-integ4`, target `_target-t8/t8-integ4`):
  `rust:verify` green for T8 (fmt, clippy, ratchet, nextest 3,583
  passed and 1 failed, deny, advisories, shear, suppressions 6 of 6,
  parity, seams 83 passed, doctests none, `dist plan`); the one
  failure, `hex-ui::budget hex_diagram_css_apart` ("assets/hex-diagram.css
  is not built"), is ruled by the meta not T8's: the committed-bundle
  lag T10P10 rebuilds and T11R21 asserts. Golden mode 35 of 35;
  `hex:verify` exit 0 (1,709 and 291 passed, links 0 errors); publish
  dry run exit 0 with `hex-diagram:0.7.0`; arming 16 PASS (own `t8-`
  registry through `HEX_ARMING_REGISTRY`).
- `/hex-review` call 1, round 2 (fix round over d1f97e6b..09e99859,
  six sonnet seats, adversary ran, its six findings T10's or T11's):
  Needs Work, gate green, 0 block, 0 high, 8 warn, 9 suggest; State
  stays `executing`, `Reviewed:` unchanged. Unconverged C-004, C-012,
  C-020. Two earlier log claims were false: F11's "the harness records
  no tool results" (`case_run.py` reads `stream-json`) and F46's
  "dist's own template" (dist 0.33.0 emits the undefined
  `output.paths`).
- Round-3 fixes merged: 84e31d82 (`t8-rv6`: F11 both halves,
  `tool_used` gains `succeeded`, `result_match`, `scope: meta` and
  `before`; `loop-stalled-worker` refuses a meta merge before the
  respawn; proof on synthetic stream-json fixtures, no live run, 0
  USD), db4a179b (`t8-rv7`: F50 `arming.py` checks the exact allow
  rule and every S-2906 negative, `test_arming.py` reads the workspace
  version, the `<FIXTURE>` file-name test unix-only), f8ca067f
  (`t8-rv8`: F46 kept as a hand edit listed in the `release.yml`
  header with the owner's OK open, the six zizmor findings listed
  there, `publish.yml` guard comment). Deferred: N11 and F29
  (suggests), the doctor suggests, F19 parity half, F52.
- Text fix 53067c06 (round 3's two new warns: the `release.yml` zizmor
  header no longer claims "exactly these six", the log line above says
  synthetic fixtures); actionlint and `kb lint` clean on it.
- Second gate pass at 54d6242c, counted for 53067c06 (the diff between
  them is one YAML comment and one plan line): `rust:verify` green for
  T8, nextest 3,574 of 3,575 (the one failure `hex_diagram_css_apart`,
  ruled not T8's as above), deny, advisories, shear, suppressions 6 of
  6, parity (35 nextest, 1,710 pytest), seams 83, `dist plan`; golden
  mode 35 of 35; `hex:verify` exit 0; `hex:evals` 297 passed; arming 18
  PASS with the new allow-rule and S-2906 checks; publish dry run exit
  0. Logs: `.git/hex/scratch/plan-hex-web-console-t8-flip-release/run4-logs/`.
- `/hex-review` call 1, round 3 (last fix round, four sonnet seats,
  adversary ran): Needs Work, gate green, convergence converged, 0
  block, 0 high. The seven round-2 records closed fixed (F11, N3, N4,
  F50, N2, N1, N10). Open in the ledger: 4 warn (the two text warns
  fixed in 53067c06 after the last round, which the ledger cannot
  close; F1, F2 no action) and 3 suggest (`loop-proceed-confirm`
  `result_match` text-only, the `loop-stalled-worker` cutoff matches any
  "generation 2" mention and only `git merge`, `arming.py`'s compound
  negatives pass whatever the rule says). Deferred 9: F46 (owner's SBOM
  decision), N11, F29, five doctor suggests, F52. State stays
  `executing` as the verdict wrote it; `Next:` is `/hex-finalize` (gate
  green, no blocking finding, no residue).
