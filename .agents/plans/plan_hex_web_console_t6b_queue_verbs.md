# Plan: hex web console, track 6b: decision queue, ledger and track verbs in the hex binary

## Status

- State:   done
- Feature-branch: hex/hex-web-console
- Tier:    high
- Tier-grammar: 5
- Updated: 2026-12-05
- Next:     none
- Reviewed: 1eadcc4efaee76d5a032b1b307a2db714d6ca8eb
- Program: .agents/plans/plan_hex_web_console.md · Track: T6b

---

## Overview

**Status:** Approved
**Author:** /hex-plan (unattended loop run; the loop brief is the gate approval)
**Date:** 2026-12-05
**Issue/Ticket:** N/A
**Related PRD:** `.agents/discussions/hex-web-console.md` (`handed-off → loop`)
**Related ADR:** `.agents/adrs/adr_0032_loop_autonomy.md` (Accepted), consumed; release step R2. `adr_0029` (runtime, exit and JSON contract) governs every verb.
**Related Spec:** N/A
**Program:** `.agents/plans/plan_hex_web_console.md`, track T6b. Its sibling
is `.agents/plans/plan_hex_web_console_t6a_autonomy_text.md` (T6a, R1).

Classification: scope large (three verb families, changes to eight ported
families, a guard rule), reversibility one-way (medium): the queue record,
its run-file location and the track report are interfaces `adr_0030`,
`adr_0031` and `adr_0033` read. `adr_0032` decides every one of them; this
plan cuts the work and adds no decision of its kind. Research: skipped,
covered by `adr_0032`. Nothing ships: no skill, rule or hook calls these
verbs until T8 flips the call sites (R3).

**Executes after** track T2 (`plan_hex_web_console_t2_spine_port.md`)
has completed its § Integration and review: T2 at `State: review` or
later. Functionally T6b needs T2's contract wave (`cli.rs`, `envelope.rs`,
`proc.rs`, `fsutil.rs`, `py.rs`, the test kit's scenario model) and the
families it extends: T2P1 `kb`, T2P3 `config`, T2P8 `width`, T2P9
`worktree`, T2P10 `brief`/`next`, T2P11 `goal`, T2P12 `handoff`, T2P15
`guard` (T2P15 merged implies T2P13). T2P14 `retro` is not needed. It waits
for T2's integration step as well, because that step edits
`crates/hex/Cargo.toml` and asserts `Cargo.lock` unchanged since T2's
contract wave; two runs editing one crate's manifest on one branch is the
contention the commissioning run saw.

## Objective

Implement the verbs and behaviour of `adr_0032` § 5 and § 8 in `crates/hex`:
`hex queue add|list|show|classify|proceed|park|answer|apply|withdraw|check|ledger`,
`hex track open|report|list`, `hex statusline`; the spine-computed class
over declared scope, plan file sets and real diffs; the trailer-derived
ledger and the late-answer procedure; and the changes to `next`, `brief`,
`width`, `worktree commit`, `handoff`, `kb lint`, `goal`, `config` and
`guard`. Every `adr_0032` scenario whose test column names the testkit
passes as a binary test, and every T2 parity test stays green, with each
divergence the record causes declared and cited.

## Scope

### In Scope

- New modules `queue/` (store, fold, session, class, answer, ledger,
  check, one file per verb), `track/`, `statusline.rs`, `spend.rs`, and
  shared `rundir.rs`, `ulid.rs`, `glob.rs`.
- Changes in T2's families: `config` (v7 key `one-way-doors`), `width` and
  `next` (`--share`), `next` (withheld steps), `brief` (`Decided:`,
  `Stale:`), `worktree commit` (stamping, commit-time classify, widened
  trailer refusal), `handoff` (program unit), `kb lint` (track header),
  `goal` (`queue: 1`, door snapshot, pre-authorisation, needs items,
  status line, spend), `guard` (the queue rule).
- Test kit: a declared divergence may name a probe; binary-only tests
  through the fixture builders.

### Out of Scope

- Any edit under `hex/` other than `hex/tests/test_config.py`,
  `hex/tests/test_goal.py` and `hex/tests/test_worktree.py`, and there only
  where a repointed test pins a value this plan changes, through T2's
  `spine_expect`. No shipped Markdown: the text that calls these verbs is
  R3, track T8.
- A Python twin of any new verb or rule (`adr_0032` C-3240); `hex.py`,
  `hexlib/`, `guard.py` unchanged.
- A `worktree merge` verb. `adr_0032` C-3245 and R2 name it, but neither the
  Python spine nor T2 has one; pipeline merges are made by the
  orchestrator's own `git merge`. The merge check ships as `queue check
  --range`, which T8's text calls before every pipeline and track merge
  (§ Key Decisions).
- `paired` and `signed` credentials end to end (`adr_0031`, `adr_0033`,
  track T7). T6b ships the answer function's in-process seam: `paired`
  refused on `one_way`, `link` as a proposal, `signed` failing closed
  while the pin or the trust file is absent.
- The guard's optional `SubagentStop` hold (C-3267): hardening only, T8 or
  later.
- Eval cases (`loop-proceed-confirm`, `loop-proceed-reverse`,
  `loop-park-one-way`): they need the R3 text, track T8.
- Live hook use: the hook runs `guard.py` until T8 changes its argv, so the
  queue rule is enforced only from T8 on (§ Risks).
- New crates: none. `Cargo.lock` does not change.

## Research

Skipped: `adr_0032` (Accepted) settles every decision; `.agents/research/hex-nested-wait-2026-12.md`
backs the wait contract. Discover facts (2026-12-05) are in Key Decisions.

## Technical Approach

### Architecture Changes

```
crates/hex/src/
├── cli.rs            + Queue, Track, Statusline variants (contract wave)
├── rundir.rs         NEW: common dir, owner check, openat/O_NOFOLLOW, O_EXCL temp,
│                     hard-link publish, read checks, caps, id grammar, degraded flag
├── ulid.rs           NEW: monotonic ULID, Crockford base32, `d` record prefix
├── glob.rs           NEW: `**`, `*`, `?` path globs, case-folding option
├── queue/
│   ├── mod.rs        Args and dispatch to verbs/<verb>.rs (contract wave)
│   ├── types.rs      Question, Event, Answer, Class, State, Folded (contract wave)
│   ├── session.rs    typed reader of the session's queue keys (contract wave)
│   ├── store.rs      T6BQ1: publish, read, caps
│   ├── fold.rs       T6BQ1: folded state, overdue, supersede
│   ├── class.rs      T6BQ2: rule set, normalisation, classify, snapshot
│   ├── answer.rs     T6BQ3: the answer function, credentials, corroboration
│   ├── ledger.rs     T6BQ6: stamping, derivation, partition, transitions, hold sets
│   ├── check.rs      T6BQ6: range check, spine-raised records
│   └── verbs/        one file per verb: list, show, proceed, park (T6BQ1); classify (T6BQ2);
│                     answer (T6BQ3); add, apply, check, ledger, withdraw (T6BQ6)
├── track/            T6BQ4: report parse/render, open, report, list, fencing
├── statusline.rs     T6BQ5: stdin reader, status line, spend writer
├── spend.rs          T6BQ5: spend file reader, cap comparison
├── config/           T6BQ7: v7 key `one-way-doors`, `doors.rs` (`one_way_doors`)
├── worktree/         T6BQ8: trailers, commit classify
├── brief/ width/     T6BQ9: withheld steps, `--share`, Decided/Stale lines
├── goal/             T6BQ10: queue flag and dir, snapshots, needs items, status line, spend
├── handoff/ kb/      T6BQ11: program unit, track header lint
└── guard/            T6BQ12: rule H (guard/queue.rs)
crates/hex/tests/common/loopfix.rs   loop fixtures for binary-only tests (contract wave)
crates/hex/tests/loop_*.rs, queue_*.rs, track_verbs.rs, statusline.rs, config_doors.rs
```

### Key Decisions

| Decision | Rationale |
|---|---|
| T6b starts after T2's integration step, not after its contract wave. | T2's integration edits `crates/hex/Cargo.toml` and checks `Cargo.lock`; T6b edits eight of T2's family directories. Running both executions on one crate at once buys a few days and risks the commit and manifest contention the commissioning run recorded. T6a carries the program's progress meanwhile. |
| No new dependency. ULIDs use `rand` and `jiff`, path globs are a small matcher in `glob.rs`, file hardening uses `rustix` with its `fs` feature (already on in the graph through `fs4`). A step that needs a new crate returns `infeasible`. | `Cargo.lock` stays as T2 left it; `py::fnmatchcase` lets `*` cross `/` and has no `**`, which `.claude/**` needs; T5's `ulid` crate is a later track. |
| One file per queue verb under `queue/verbs/`, dispatched from `queue/mod.rs` in the contract wave; each pipeline owns the verbs it tests. `loopfix` writes raw records (0600, through `rundir` and `types`) without the binary. | T6BQ1 to T6BQ3 run in waves 1 and 2 and must reach their logic through the binary; a single `verbs.rs` owned by T6BQ6 would keep them red until wave 3. |
| The goal session's queue keys are read by one typed reader, `queue/session.rs`, in the contract wave; T6BQ10 only writes them. | T6BQ2 (snapshot), T6BQ6 (the flag refusal), T6BQ8 (loop-branch classify) and T6BQ12 (running loop) all read them; T2's session reader ignores unknown keys by design. |
| The merge check is `queue check --range a..b`; no `worktree merge` verb. | No such verb exists in Python or T2 (`worktree add|commit|merge-order|reap`). A merge verb would move merging from the orchestrator's text into the spine, a change `adr_0032` does not make. Erratum for the record's owner (Deferred findings). |
| The new guard rule is **rule H**, in `guard/queue.rs`, owned here, not by T2's guard port. | `guard.py` already defines rules A to G (G: evadable command text). The records settled the letters: `adr_0032:193` (C-3209) is rule H, `adr_0031:461` (C-3121) is rule I, and `adr_0033:868` (C-3337) extends rule I. T2P15 ports `guard.py` at parity and adds nothing; this rule has no Python twin (C-3240). |
| New verbs are proven by binary-only integration tests (`crates/hex/tests/*.rs` with the test kit's fixture builders and `loopfix`), not by `compare::check`. | `compare::check` asks the oracle for every invocation, and the Python spine has no `queue` verb. Hand-written goldens would be overwritten by T8's blessing. |
| `goal start` creates `<git common dir>/hex/queue/` (under `rundir`) when it writes `queue: 1`. `queue add` follows C-3246 like every reader: with the flag set and the directory missing it exits 1. | C-3246 names no creator; `goal start` is the one verb that sets the flag. `queue add` reads the store for caps and `supersedes` before it writes, so it is a queue-reading verb. |
| T2 parity holds with these declared divergences, each in its scenario citing the `adr_0032` id: `goal start` writes `queue`, `doors`, `doors_sha`, `preauthorised`, `deadline` into the session file and creates `hex/queue/` (C-3246, C-3204, C-3215); `goal needs` lists the grant and client items (C-3204, C-3250); `config resolve` reports `vocabulary.reader` 7 (C-3204, config v7); `width` and `next` accept `--share` (C-3252), an argv addition to T2's C-001 surface; `worktree commit` refuses a hand-written `Hex-Assumes:` or `Hex-Decided:` unconditionally (C-3230). Every other new output (`parked`, `Decided:`, `Stale:`, the commit's rule list, the status line, `spend`) appears only when queue records exist, the session carries `queue: 1`, or the goal declares `Spend cap:`. The test kit gains probe divergences for the session file. | The record's note "R2's new behaviour triggers only with `queue: 1` or `hex/tracks/`" does not hold for these five, which write, list, report or parse those items themselves. Python reads the extra session keys unharmed (`_read_session` ignores unknown keys, `goal.py:446-461`; `guard.py` rule F caps the file at 64 KiB), which T2's two-way session scenarios keep proving. |
| `queue apply --done` runs the step-feedback command that `hex brief` renders for each reverted step, through `proc.rs` with its deadline. | C-3234 step 6 names the brief's feedback command; the brief library (T2P10) already renders it. |

## Constitution Deviations

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| `hex/DESIGN.md` § Knowledge and state, "Git as state": queue, track and spend files are run files under the git common dir. | `adr_0032` § Architectural deviations 2; `memory.md` gains the rows at R1 (tracks, T6a) and R3 (queue, spend, T8). | Tracked files: contention on commits, merge conflicts across worktrees, observation 6 of the record. |

## Component Contracts

Every verb follows `adr_0029`: exit 0 ok, 1 refused move or finding, 2
usage; `--json` prints one object starting with `ok`, `command`; exit 1
never has empty stdout; `Error:` and `Fix:` lines. An id is accepted whole
or as its unique last 6 characters. The `adr_0032` contract named in each
row is normative; this plan restates only what a tester needs to find it.

- **C-001** CLI surface (contract wave). `hex queue
  add|list|show|classify|proceed|park|answer|apply|withdraw|check|ledger`,
  `hex track open|report|list`, `hex statusline [--record]` registered
  with the argv of `adr_0032` C-3241; `--help` lists them; an invalid argv
  exits 2 with empty stdout; until a pipeline lands, a verb returns exit 2
  and `Error: hex <verb> is not implemented yet`.
- **C-002** Run-file hardening (`rundir.rs`, contract wave), `adr_0032`
  C-3218: common dir from `git rev-parse --git-common-dir` owned by the
  euid; every component opened with `openat` and `O_NOFOLLOW`; creation
  `O_EXCL`; publish by `link()`, any error but `EEXIST` exits 1, never a
  rename; reads require a regular file, `st_nlink == 1`, owner == euid,
  mode 0600; dirs 0700; ids `[A-Za-z0-9_-]{1,64}`; on Windows or drvfs
  writes proceed and results carry `degraded: "modes not enforced"`.
- **C-003** Ids, globs, session keys (contract wave). `ulid::new()`
  monotonic within a process; record ids `^d[0-9A-HJKMNP-TV-Z]{26}$`; a
  ULID later than now + 60 s is rejected on read. `glob::matches(pattern,
  path, fold_case)` with `**`, `*` (no `/`), `?`, against normalised
  repo-relative paths. `queue::session::read(common_dir)` returns `queue`,
  `doors`, `doors_sha`, `preauthorised`, `deadline`, `spend_cap` and
  `state` of the goal session, absent keys as `None`.
- **C-004** Record types (`queue/types.rs`, contract wave): the
  `question.json`, event and `answer.json` shapes of `adr_0032` C-3211,
  C-3213, C-3220 with `schema_version` 1, field limits validated (16 KiB
  record, option count 2 to 6, keys `a..f`, text caps, `blocks` caps,
  `acts` ≤ 8); the `State` and `Class` enums; serde round trip with key
  order kept. Per the `adr_0032` component set II amendment (`adr_0034`
  C-3490): optional `source` (≤ 512, `<path>#x-<choice id>`),
  `source_rev` (40-hex or null) and per-option `value` (≤ 64), absent
  fields absent on output.
- **C-005** Store and fold (T6BQ1): `adr_0032` C-3210, C-3212 (first matching
  row wins), C-3214 (idempotent; `noop: true`; forbidden transition exits 1
  naming the state), C-3215 (`expires_at`, `overdue` flag), C-3216 (who
  writes), C-3217 (`queue show` folded view, the `decision` object of
  `adr_0030` C-3033), C-3219 (echo order and labels), caps of C-3218 (256
  non-terminal, 32 per raiser, 256 events); verbs `list`, `show`,
  `proceed`, `park`.
- **C-006** Class (T6BQ2): `adr_0032` C-3202 to C-3205: the default rule set
  as a constant, paths normalised and real-pathed and case-folded on a
  case-insensitive filesystem, both sides of a rename and a delete matched,
  `uncertain` on empty scope, outside paths, a failing diff, a malformed
  project glob or a snapshot error; the session snapshot (`doors`,
  SHA-256) wins over live Preferences; `preauthorised` rules reported;
  `one_way` sticky in the fold. `queue classify (--paths | --range |
  --command)` never exits 1.
- **C-007** Answers (T6BQ3): `adr_0032` C-3220 to C-3224. One function
  `queue::answer(common_dir, id, input)` writes `answer.json` or a
  `proposal` event, never both; first writer wins by hard link. CLI
  `queue answer <id> --option k --quote q [--note n]` hardcodes `typed`, has
  no `--credential`; the quote holds the id's last 6 characters and the
  option key or label, ≤ 500 characters; corroboration against the Claude
  Code session JSONL when readable, `corroborated: true|false`, never a
  refusal reason. Turn witness (C-3222, `adr_0031` C-3122): for a typed
  `one_way` answer, where the goal session's witness file exists the quote
  must be a substring of a witnessed turn after `created`, else exit 1
  `not_witnessed`, and the result key `witnessed: true` is recorded; with
  no file the check is skipped. In-process: `paired` answers `two_way`
  only, `link` writes a proposal on `two_way` and is refused on
  `one_way`, `signed` fails closed when the pin or the trust file is
  absent or the envelope does not verify (C-3223). `answer.json` stores
  `signature {payload_type, kid, record_id, envelope_sha256}`; the consent
  envelope is stored once under `hex/consent/` before `answer.json` is
  written (`adr_0031` C-3108). The fold ignores a `one_way` answer
  that is not `typed` with a quote nor verified `signed`, with a
  `rejected_answer` note.
- **C-008** Ledger (T6BQ6): `adr_0032` C-3230 (`ledger::trailers_for(step)`:
  the `Hex-Assumes:` and `Hex-Decided:` set for a step and its plan-DAG
  descendants; a step that a `parked`, `answered` or `frozen` record
  withholds is an error naming the record), C-3231 (rows derived from git:
  `trailer`, `path`, `symbol` with `git log -G<escaped literal>`; `pushed`
  from remote-tracking refs, unknown counts as pushed; `merged` from the
  trunk), C-3237 (hold sets: `ledger::withheld(root)`); verb `queue ledger`.
- **C-018** Late answers (T6BQ6): `adr_0032` C-3206, C-3233 to C-3236: late
  yes, late no with freeze, partition, escalate child record, drain
  refusal listing live workers from `track list`, `apply --done` checking
  revert commits or removed branches and running each reverted step's
  feedback command, resumable apply, the transition table, withdraw and
  supersede refusals (C-3216); verbs `queue apply`, `queue withdraw`.
- **C-019** Merge check and add (T6BQ6): `adr_0032` C-3245 (`queue check
  --range`, read with `--name-status --no-renames`; blocked by the hold
  sets or by an uncovered C-3203 change; coverage by an applied `one_way`
  record's trailer, by a spine-raised record of the same range, or by a
  `preauthorised` rule; else one spine-raised `one_way` record per range
  head and path set) and `queue add --file` (validation, class, initial
  `proceeded` or `parked` event, caps, `supersedes`, the C-3246 refusal).
  `queue add --source <path#x-id>` per `adr_0034` C-3490: `invalid_input`
  when the path is not a regular file under a home (symlink refused), the
  fragment names no `choice` or the choice has more than 6 options; keys
  `a..f` map to the choice's options in order, every `value` filled, a
  disagreeing given option refused; `source_rev` from `git log -1
  --format=%H -- <path>`, null when the file has uncommitted edits.
- **C-009** Track verbs (T6BQ4): `adr_0032` C-3270 to C-3277. Path
  `<git common dir>/hex/tracks/<goal-slug>/<track>.md` under C-002; header
  keys in the fixed order of C-3271 (the same block T6a's `tracks.md`
  carries), body ≤ 60 lines; `track open` writes `Mode`, `Agent`,
  `Generation` (1, +1 per reopen), `Plan`, `Branch`, `Width`; `track
  report` requires `--generation` equal to the file's, checks the
  transition table, updates `Updated`; `track list <goal> --json` returns
  every header plus derived `stale` (30 minutes, or malformed) and exits 1
  on a malformed header. Library: `track::read_all(common_dir, goal)` and
  the header parser.
- **C-010** Spend (T6BQ5): `adr_0032` C-3290, C-3291: `hex statusline` reads
  ≤ 64 KiB stdin JSON, strips control characters, prints one line, never
  fails; writes `<git common dir>/hex/spend/<session_id>.json` under C-002
  with `{schema_version, session_id, cost_usd, five_hour_pct,
  seven_day_pct, resets_at, at}`; `--record` writes without replacing the
  user's own line. `spend::reading(common_dir, session_id)` returns the
  reading and its age.
- **C-011** Config v7 (T6BQ7): `config resolve` and `config check` read the
  Preferences key `one-way-doors` (a list of repository globs) at
  vocabulary 7 and report `vocabulary.reader` 7; a malformed glob is a
  `config check` error and classes as `uncertain`;
  `config::doors::one_way_doors(root)` for T6BQ2 and T6BQ10.
- **C-012** Worktree hooks (T6BQ8): `worktree commit --step S` adds the
  `trailers_for(S)` set; a hand-written `Hex-Assumes:` or `Hex-Decided:`
  is refused as `Hex-Step:` is; a withheld step exits 1 naming the record;
  on a loop branch (a goal session with `queue: 1`) every commit's diff is
  classified, the JSON lists matched `one_way` rules, and a commit
  carrying `Hex-Assumes: <id>` reclassifies that record to `one_way`
  (`adr_0032` C-3232).
- **C-013** Next, brief, width (T6BQ9): `hex next` omits withheld steps and
  lists `parked: [{step, decision}]`; `next` and `width` take `--share <n>`
  and never exceed it; `hex brief` adds `Decided: <id> → <option>` and,
  when `blocks.paths` changed since `base_sha`, `Stale: <id> — re-read
  <paths>` (`adr_0032` C-3244, C-3252, C-3235).
- **C-014** Goal (T6BQ10): `goal start` writes `queue: 1`, creates
  `hex/queue/`, writes the door snapshot with its SHA-256, `preauthorised`
  from the recorded `goal needs` answer (default none), the `Deadline:`
  and `Spend cap:` snapshots; `goal needs` lists one grant item per
  default rule, the public-interface item (absent key: "none declared",
  and `goal start` warns), and on Claude Code the two client items of
  C-3250; `goal status` prints the C-3243 first line and JSON keys only
  with `queue: 1`; `goal status` and `goal check` report `spend {cap,
  reading, reached, at}` only when the goal declares `Spend cap:` or the
  session carries `queue: 1`, `not measured` for a reading older than 15
  minutes (C-3292, C-3293); without either, the output is byte-identical
  to before.
- **C-015** Handoff and kb (T6BQ11): `hex handoff` counts a program plan
  (first heading `# Program plan:`) and the open plans whose Status block
  names it in `Program:` as one unit; `Active plan:` naming the program
  counts as that unit; `PLANS-AMBIGUOUS` needs more than one unit
  (`adr_0032` C-3283). `kb lint` reports a malformed track header under
  the common dir's `hex/tracks/` as an error (C-3273).
- **C-016** Guard rule H (T6BQ12): in a hex project, deny `Edit`, `Write`,
  `MultiEdit`, `NotebookEdit` and Bash commands naming `<git common
  dir>/hex/queue/`; deny a Bash `queue answer` call whose envelope carries
  a non-empty `agent_id`; during a running loop, deny edit tools on a
  `blocks.paths` match of a `parked` or `frozen` record, reading at most
  256 records of 16 KiB; failure follows rule B (deny with reason on
  PreToolUse). The module comment lists H beside A to G.
- **C-017** Parity kept. Every T2 `parity_*` test, `corpus_parity` and
  the repointed pytest suite pass; the only divergences are those of Key
  Decisions, each in its scenario with a one-line reason citing the
  `adr_0032` id.

## User-Experience Scenarios

The `adr_0032` scenarios are this plan's acceptance rows, by their ids:
S-3201 to S-3206, S-3208 (the `track list` half), S-3211 to S-3226, and
S-3207's test-kit half (`goal status` counts 2 `parked` and 0 ready).
S-3209 and S-3210 are eval-only (T6a). Plus:

| ID | Action | Expected outcome | Error cases |
|---|---|---|---|
| S-001 | A maintainer runs `hex queue list --json` in a repo whose loop session has no `queue: 1`. | Exit 0, `records: []`. | With `queue: 1` and no `hex/queue/`: exit 1, `Error:` names the missing directory. |
| S-002 | Two processes answer one record at once. | Exactly one `answer.json`; the other exits 1 or `noop`. | |
| S-003 | `hex next --share 2` on a plan with four ready steps. | Two steps in the batch. | `--share 0` exits 2. |
| S-004 | A symlinked or hard-linked `question.json`, a foreign mode, a future ULID. | Each rejected on read; the record is skipped with a note. | |

## Parallelization

| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |
|----------|-------|----------------|------|------------|-------|--------|
| T6BQ1 | Covers C-005, S-3214, S-3217, S-3219 (fold half), S-004 (store, fold, list, show, proceed, park) | `crates/hex/src/queue/store.rs`, `crates/hex/src/queue/fold.rs`, `crates/hex/src/queue/verbs/list.rs`, `crates/hex/src/queue/verbs/show.rs`, `crates/hex/src/queue/verbs/proceed.rs`, `crates/hex/src/queue/verbs/park.rs`, `crates/hex/tests/queue_store.rs` | 1 | — | hard | merged |
| T6BQ4 | Covers C-009, S-3208, S-3225 (track verbs) | `crates/hex/src/track/`, `crates/hex/tests/track_verbs.rs` | 1 | — | | merged |
| T6BQ5 | Covers C-010 (statusline, spend reading) | `crates/hex/src/statusline.rs`, `crates/hex/src/spend.rs`, `crates/hex/tests/statusline.rs` | 1 | — | | merged |
| T6BQ7 | Covers C-011, C-017 (config v7) | `crates/hex/src/config/`, `crates/hex-testkit/src/scenarios/verbs/config.rs`, `hex/tests/test_config.py`, `crates/hex/tests/config_doors.rs` | 1 | — | | merged |
| T6BQ2 | Covers C-006, S-3206, S-3222 (class) | `crates/hex/src/queue/class.rs`, `crates/hex/src/queue/verbs/classify.rs`, `crates/hex/tests/queue_class.rs` | 2 | T6BQ7 | | merged |
| T6BQ3 | Covers C-007, S-3211, S-3212, S-3214, S-3223, S-002 (answers) | `crates/hex/src/queue/answer.rs`, `crates/hex/src/queue/verbs/answer.rs`, `crates/hex/tests/queue_answer.rs` | 2 | T6BQ1 | review | merged |
| T6BQ11 | Covers C-015, C-017, S-3215 (handoff, kb) | `crates/hex/src/handoff/`, `crates/hex/src/kb/`, `crates/hex-testkit/src/scenarios/verbs/handoff.rs`, `crates/hex-testkit/src/scenarios/verbs/kb.rs`, `crates/hex/tests/loop_handoff.rs` | 2 | T6BQ4 | | merged |
| T6BQ12 | Covers C-016, C-017, S-3213 (guard rule H) | `crates/hex/src/guard/`, `crates/hex/tests/loop_guard.rs` | 2 | T6BQ1 | review | merged |
| T6BQ6 | Covers C-008, C-018, C-019, S-3203, S-3204, S-3218, S-3220, S-3221, S-3226, S-001 (ledger, late answers, check, add) | `crates/hex/src/queue/ledger.rs`, `crates/hex/src/queue/check.rs`, `crates/hex/src/queue/verbs/add.rs`, `crates/hex/src/queue/verbs/apply.rs`, `crates/hex/src/queue/verbs/check.rs`, `crates/hex/src/queue/verbs/ledger.rs`, `crates/hex/src/queue/verbs/withdraw.rs`, `crates/hex/src/queue/source.rs`, `crates/hex/src/queue/mod.rs`, `crates/hex/tests/queue_ledger.rs`, `crates/hex/tests/queue_check.rs`, `crates/hex/tests/queue_source.rs` | 3 | T6BQ1, T6BQ2, T6BQ3, T6BQ4 | hard | merged |
| T6BQ8 | Covers C-012, C-017, S-3201, S-3202, S-3205 (worktree commit) | `crates/hex/src/worktree/`, `crates/hex-testkit/src/scenarios/verbs/worktree.rs`, `hex/tests/test_worktree.py`, `crates/hex/tests/loop_worktree.rs` | 4 | T6BQ6 | | merged |
| T6BQ9 | Covers C-013, C-017, S-3204, S-3219, S-003 (next, brief, width) | `crates/hex/src/brief/`, `crates/hex/src/width/`, `crates/hex-testkit/src/scenarios/verbs/brief.rs`, `crates/hex-testkit/src/scenarios/verbs/width.rs`, `crates/hex/tests/loop_next.rs` | 4 | T6BQ6 | | merged |
| T6BQ10 | Covers C-014, C-017, S-3207, S-3216, S-3224 (goal) | `crates/hex/src/goal/`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `hex/tests/test_goal.py`, `crates/hex/tests/loop_goal.rs` | 4 | T6BQ2, T6BQ4, T6BQ5, T6BQ6 | | merged |

The contract wave covers C-001 to C-004 and the test kit's probe
divergence; every pipeline consumes it.

```mermaid {title="T6b pipeline waves" desc="A contract wave comes first, then the queue store, track verbs, statusline and config pipelines run in parallel in wave 1, with later waves after."}
graph TD
    W0["Contract wave: verbs registered, rundir, ulid, glob, session reader, record types, loop fixtures, probe divergences"]
    subgraph W1["Wave 1 — parallel"]
        T6BQ1[T6BQ1 store, fold, list, show, proceed, park]
        T6BQ4[T6BQ4 track verbs]
        T6BQ5[T6BQ5 statusline and spend]
        T6BQ7[T6BQ7 config v7]
    end
    subgraph W2["Wave 2 — parallel"]
        T6BQ2[T6BQ2 class]
        T6BQ3[T6BQ3 answers]
        T6BQ11[T6BQ11 handoff and kb]
        T6BQ12[T6BQ12 guard rule H]
    end
    subgraph W3["Wave 3"]
        T6BQ6[T6BQ6 ledger, late answers, check, add]
    end
    subgraph W4["Wave 4 — parallel"]
        T6BQ8[T6BQ8 worktree commit]
        T6BQ9[T6BQ9 next, brief, width]
        T6BQ10[T6BQ10 goal]
    end
    W0 --> T6BQ1 & T6BQ4 & T6BQ5 & T6BQ7
    T6BQ7 --> T6BQ2
    T6BQ1 --> T6BQ3
    T6BQ4 --> T6BQ11
    T6BQ1 --> T6BQ12
    T6BQ1 --> T6BQ6
    T6BQ2 --> T6BQ6
    T6BQ3 --> T6BQ6
    T6BQ4 --> T6BQ6
    T6BQ6 --> T6BQ8
    T6BQ6 --> T6BQ9
    T6BQ6 --> T6BQ10
    T6BQ2 --> T6BQ10
    T6BQ4 --> T6BQ10
    T6BQ5 --> T6BQ10
```

**Critical path:** T6BQ1 → T6BQ3 → T6BQ6 → T6BQ10 (after the contract wave; T6BQ7 → T6BQ2 → T6BQ6 is as long)

**Shippable after wave:** 4 — the binary answers every `adr_0032` verb and
the extended spine verbs, proven by the binary tests and the T2 parity
suite with its declared divergences, while every skill still calls Python
and no loop sets `queue: 1`.

**Parallelization justification:** twelve file-disjoint pipelines. Wave 3
holds one because ledger, late answers, check and add share the record
lifecycle and the hold sets; splitting them would split one state machine
across pipelines.

## Implementation Steps

> **Contract-first TDD:** the contract wave commits the verb registry, the
> shared infrastructure in full, the record types and the loop fixtures.
> Inside each pipeline the first step writes its tests from the contracts
> and the `adr_0032` scenario rows (Specify), later steps implement.
> **Step feedback:** `cargo nextest run -p hex --test <the step's test
> file> --locked`; a step that edits a T2 family also runs
> `task rust:parity:verb VERB=<verb>`. Steps follow the installed
> `rust-quality`, `rust-cargo` and `code-docs` rules and the
> `ux-agent-interfaces` skill, with the exceptions `adr_0029` records.
> Comments cite no plan or step ids.

### Contract wave

Starts from the tree after T2's integration step; the first item records
T2's integration commit in the Execution Log.

- [x] **Registry and stubs:** `Queue`, `Track`, `Statusline` variants in
  `cli.rs` (and `main.rs` where T2 dispatches) with the full argv of
  C-3241; `queue/mod.rs` dispatching to one stub file per verb under
  `queue/verbs/`; `track/mod.rs` and `track/report.rs` (the header parser
  and `read_all` signatures), `statusline.rs`, `spend.rs`
  (`spend::reading` signature), `config/doors.rs` (`one_way_doors`
  signature), each returning the not-implemented refusal or error; the
  `fs` feature on `rustix` in `crates/hex/Cargo.toml`, `Cargo.lock`
  unchanged (`cargo metadata --locked`). Read T2's `cli_contract.rs`
  every-verb test and extend its verb list with the three new verbs.
  - Files: `crates/hex/src/cli.rs`, `crates/hex/src/main.rs`, `crates/hex/src/lib.rs`, `crates/hex/src/queue/mod.rs`, `crates/hex/src/queue/verbs/mod.rs`, `crates/hex/src/queue/verbs/list.rs`, `crates/hex/src/queue/verbs/show.rs`, `crates/hex/src/queue/verbs/proceed.rs`, `crates/hex/src/queue/verbs/park.rs`, `crates/hex/src/queue/verbs/classify.rs`, `crates/hex/src/queue/verbs/answer.rs`, `crates/hex/src/queue/verbs/add.rs`, `crates/hex/src/queue/verbs/apply.rs`, `crates/hex/src/queue/verbs/check.rs`, `crates/hex/src/queue/verbs/ledger.rs`, `crates/hex/src/queue/verbs/withdraw.rs`, `crates/hex/src/track/mod.rs`, `crates/hex/src/track/report.rs`, `crates/hex/src/statusline.rs`, `crates/hex/src/spend.rs`, `crates/hex/src/config/doors.rs`, `crates/hex/Cargo.toml`, `crates/hex/tests/cli_contract.rs`
  - Covers: C-001
- [x] **Run-file hardening:** `rundir.rs` in full with unit tests (a
  symlink component, `st_nlink` 2, mode 0644, a foreign owner where the
  test can arrange it, `EEXIST` on publish, the degraded flag under a cfg
  test).
  - Files: `crates/hex/src/rundir.rs`
  - Covers: C-002
- [x] **Ids, globs, types, session reader:** `ulid.rs`, `glob.rs`,
  `queue/types.rs`, `queue/session.rs` in full with unit tests (future
  ULID, `**` and case folding, every C-004 limit, serde round trip, absent
  session keys); empty `store.rs`, `fold.rs`, `class.rs`, `answer.rs`,
  `ledger.rs`, `check.rs` declaring the `pub(crate)` signatures the
  pipelines fill (`store::publish`, `store::read_all`, `fold::fold`,
  `class::classify`, `answer::answer`, `ledger::trailers_for`,
  `ledger::withheld`, `ledger::rows`, `check::check_range`), each
  returning the not-implemented error.
  - Files: `crates/hex/src/ulid.rs`, `crates/hex/src/glob.rs`, `crates/hex/src/queue/types.rs`, `crates/hex/src/queue/session.rs`, `crates/hex/src/queue/store.rs`, `crates/hex/src/queue/fold.rs`, `crates/hex/src/queue/class.rs`, `crates/hex/src/queue/answer.rs`, `crates/hex/src/queue/ledger.rs`, `crates/hex/src/queue/check.rs`
  - Covers: C-003, C-004
- [x] **Test kit and fixtures:** a `Divergence` may name a probe and a
  JSON pointer inside it (`compare.rs`, `scenarios/mod.rs`), pinned in
  `testkit_contract.rs`; `crates/hex/tests/common/loopfix.rs` builds a
  fixture repo with a bare `origin`, a goal file, a goal session with or
  without `queue: 1`, a plan with a pipeline DAG, track branches, writes
  raw records (0600, through `rundir` and `types`, no binary), and runs
  `hex` with `--json`. `crates/hex/tests/loop_contract.rs`: every new verb
  in `--help`, an invalid argv per verb exits 2 with empty stdout, the
  not-implemented refusal shape.
  - Files: `crates/hex-testkit/src/compare.rs`, `crates/hex-testkit/src/scenarios/mod.rs`, `crates/hex-testkit/tests/testkit_contract.rs`, `crates/hex/tests/common/loopfix.rs`, `crates/hex/tests/loop_contract.rs`
  - Covers: C-001, C-017

Check: `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`task rust:shear`, `task rust:suppressions`, `loop_contract`,
`cli_contract`, `testkit_contract`, and `task rust:parity` green.

### Pipeline steps

- [ ] **Step T6BQ1.1:** tests `queue_store.rs` from C-005 and S-3214 (event
  half), S-3217, S-3219 (fold half), S-004: publish and immutability,
  every fold row, idempotent and forbidden transitions, overdue at 8 days,
  supersede inheritance, caps, the `show` object, `list` filters.
  - Files: `crates/hex/tests/queue_store.rs`
  - Covers: C-005
- [ ] **Step T6BQ1.2:** implement `store.rs`, `fold.rs` and the `list`,
  `show`, `proceed`, `park` verb files until the tests pass; a test prints
  the release-build time of `fold` over 256 records (the integration step
  records it).
  - Files: `crates/hex/src/queue/store.rs`, `crates/hex/src/queue/fold.rs`, `crates/hex/src/queue/verbs/list.rs`, `crates/hex/src/queue/verbs/show.rs`, `crates/hex/src/queue/verbs/proceed.rs`, `crates/hex/src/queue/verbs/park.rs`
  - Covers: C-005, S-3214, S-3217, S-3219, S-004
- [ ] **Step T6BQ4.1:** tests and implementation of `track open|report|list`
  per C-009 (header order from `adr_0032` C-3271, every transition of
  C-3277 legal and one illegal per state, generation fencing S-3225,
  `stale` at 30 minutes, a malformed header exits 1, S-3208: `waiting`,
  `parked` and `done` reports listed with their states).
  - Files: `crates/hex/src/track/`, `crates/hex/tests/track_verbs.rs`
  - Covers: C-009, S-3208, S-3225
- [ ] **Step T6BQ5.1:** tests and implementation of `hex statusline` and
  `spend::reading` per C-010: oversized and control-character stdin, the
  written file under C-002, `--record`, a missing `session_id`, a reading
  15 minutes old reported stale.
  - Files: `crates/hex/src/statusline.rs`, `crates/hex/src/spend.rs`, `crates/hex/tests/statusline.rs`
  - Covers: C-010
- [ ] **Step T6BQ7.1:** tests and implementation of the v7 key per C-011 in
  `config resolve` and `config check`, `config::doors::one_way_doors`; declare
  the `/vocabulary/reader` divergence in every `config` scenario that
  prints it, citing `adr_0032` C-3204; route `hex/tests/test_config.py:809`
  (`reader == 6`) through `spine_expect`; sweep `config`. A `brief` or
  `goal` scenario that prints `vocabulary` is declared by T6BQ9 or T6BQ10 in
  its own catalogue, citing the same id.
  - Files: `crates/hex/src/config/`, `crates/hex-testkit/src/scenarios/verbs/config.rs`, `hex/tests/test_config.py`, `crates/hex/tests/config_doors.rs`
  - Covers: C-011, C-017
- [ ] **Step T6BQ2.1:** tests `queue_class.rs` from C-006: one case per rule
  of `adr_0032` C-3203, rename and delete (S-3222), `uncertain` (S-3206),
  snapshot over live Preferences, `preauthorised`, case folding; then
  implement `class.rs` and `verbs/classify.rs`.
  - Files: `crates/hex/src/queue/class.rs`, `crates/hex/src/queue/verbs/classify.rs`, `crates/hex/tests/queue_class.rs`
  - Covers: C-006, S-3206, S-3222
- [ ] **Step T6BQ3.1:** tests `queue_answer.rs` from C-007: typed quote check,
  replay (S-3214 answer half), `link` proposal (S-3211), `paired` on
  `one_way` refused (S-3212), `signed` without a pin or trust file or with
  an unverified envelope (S-3223), the fold's `rejected_answer`,
  corroboration true and false from a fixture JSONL, a typed `one_way`
  quote refused `not_witnessed` when the witness file exists without it,
  accepted with `witnessed: true` when present, and skipped with no file,
  `signature {payload_type, kid, record_id, envelope_sha256}` in
  `answer.json` with the consent envelope on disk before it, two
  processes racing (S-002); then implement `answer.rs` and
  `verbs/answer.rs`.
  - Files: `crates/hex/src/queue/answer.rs`, `crates/hex/src/queue/verbs/answer.rs`, `crates/hex/tests/queue_answer.rs`
  - Covers: C-007, S-3211, S-3212, S-3214, S-3223, S-002
- [ ] **Step T6BQ11.1:** tests and implementation of the program unit in
  `handoff` (S-3215; a plan without a program still counts alone) and the
  track header check in `kb lint`; sweeps for `handoff` and `kb`,
  declaring a divergence only where a T2 scenario holds a program plan or
  a `hex/tracks/` directory.
  - Files: `crates/hex/src/handoff/`, `crates/hex/src/kb/`, `crates/hex-testkit/src/scenarios/verbs/handoff.rs`, `crates/hex-testkit/src/scenarios/verbs/kb.rs`, `crates/hex/tests/loop_handoff.rs`
  - Covers: C-015, C-017, S-3215
- [ ] **Step T6BQ12.1:** tests and implementation of rule H per C-016 in
  `guard/queue.rs`, called from the Bash and edit decision paths: a hand
  edit of a queue file, a Bash redirect into `hex/queue/`, a subagent
  `queue answer` (S-3213), an edit on a parked record's path during a
  running loop (records written by `loopfix`), the 256-record bound, a
  corrupt record leading to the rule B deny; sweep `guard`.
  - Files: `crates/hex/src/guard/`, `crates/hex/tests/loop_guard.rs`
  - Covers: C-016, C-017, S-3213
- [ ] **Step T6BQ6.1:** tests `queue_ledger.rs` from C-008 and C-018:
  stamping set for a step and its descendants, a withheld step's error,
  the three row kinds, `pushed` unknown as pushed, late yes, late no with
  freeze, partition, escalate (S-3203), drain refusal with a live track
  worker, `--done` with an unreverted sha and with red feedback, resumable
  apply, withdraw with a ledger (S-3218).
  - Files: `crates/hex/tests/queue_ledger.rs`
  - Covers: C-008, C-018
- [ ] **Step T6BQ6.2:** tests `queue_check.rs` from C-019: hold sets
  (S-3220), an undeclared one-way change raising one spine record per
  range head and path set (S-3221), coverage by trailer, by range record
  and by `preauthorised` (S-3226), `queue add` on `Cargo.toml` parked
  (S-3204 class half), the missing-directory refusal (S-001).
  - Files: `crates/hex/tests/queue_check.rs`
  - Covers: C-019
- [ ] **Step T6BQ6.3:** implement `ledger.rs` derivation, stamping and hold
  sets, and `verbs/ledger.rs`, until the C-008 tests pass.
  - Files: `crates/hex/src/queue/ledger.rs`, `crates/hex/src/queue/verbs/ledger.rs`
  - Covers: C-008
- [ ] **Step T6BQ6.4:** implement the late-answer procedure in `ledger.rs`
  and `verbs/apply.rs`, `verbs/withdraw.rs`, until the C-018 tests pass.
  - Files: `crates/hex/src/queue/ledger.rs`, `crates/hex/src/queue/verbs/apply.rs`, `crates/hex/src/queue/verbs/withdraw.rs`
  - Covers: C-018, S-3203, S-3218
- [ ] **Step T6BQ6.5:** implement `check.rs`, `verbs/check.rs` and
  `verbs/add.rs`, until the C-019 tests pass.
  - Files: `crates/hex/src/queue/check.rs`, `crates/hex/src/queue/verbs/check.rs`, `crates/hex/src/queue/verbs/add.rs`
  - Covers: C-019, S-3204, S-3220, S-3221, S-3226, S-001
- [ ] **Step T6BQ6.6:** tests and implementation of `queue add --source`
  (C-019's `adr_0034` C-3490 half): a record with a `:::choice{#x}` of 3
  options fills keys and values and `source_rev`; uncommitted edits give
  null; a symlink, a path outside the homes, a missing choice, 7 options
  and a disagreeing option each `invalid_input`; `queue show` prints
  `source`, `source_rev` and the values. Reuse the console renderer's
  directive parsing rather than a second Markdown parser.
  - Files: `crates/hex/src/queue/source.rs`, `crates/hex/src/queue/mod.rs`, `crates/hex/src/queue/verbs/add.rs`, `crates/hex/tests/queue_source.rs`
  - Covers: C-019
- [ ] **Step T6BQ8.1:** tests `loop_worktree.rs`: S-3201 (an `assumed`
  record, a stamped commit, the typed answer equal to the recommendation,
  `applied {confirmed}`, no new commit), S-3202 (two unpushed trailer
  commits, another option, freeze, `queue check` refuses, reverts,
  `applied {reversed}`), S-3205 (a `Cargo.lock` diff reclassifies and
  parks), a hand-written `Hex-Assumes:` refused, a withheld step exiting
  1 naming the record.
  - Files: `crates/hex/tests/loop_worktree.rs`
  - Covers: C-012
- [ ] **Step T6BQ8.2:** implement stamping and the widened refusal in
  `worktree/`'s commit message builder.
  - Files: `crates/hex/src/worktree/`
  - Covers: C-012, S-3201, S-3202
- [ ] **Step T6BQ8.3:** implement commit-time classify and reclassification;
  sweep `worktree`, declaring the unconditional refusal's divergence where
  a scenario uses it, and in `hex/tests/test_worktree.py` through
  `spine_expect` only where a test pins a changed value.
  - Files: `crates/hex/src/worktree/`, `crates/hex-testkit/src/scenarios/verbs/worktree.rs`, `hex/tests/test_worktree.py`
  - Covers: C-012, C-017, S-3205
- [ ] **Step T6BQ9.1:** tests `loop_next.rs`: S-3204 (the parked step under
  `parked`, an independent step ready), S-3219 (withheld under the
  superseding record), S-003 (`--share`), `Decided:` and `Stale:` brief
  lines; then implement in `brief/` and `width/`; a side-effect-free
  brief function that renders a step's feedback command even when the
  step is committed, for `queue apply --done`; sweeps `next`, `brief`,
  `width`, declaring the `--share` argv addition where a scenario lists
  the argv surface.
  - Files: `crates/hex/src/brief/`, `crates/hex/src/width/`, `crates/hex-testkit/src/scenarios/verbs/brief.rs`, `crates/hex-testkit/src/scenarios/verbs/width.rs`, `crates/hex/tests/loop_next.rs`
  - Covers: C-013, C-017, S-3204, S-3219, S-003
- [ ] **Step T6BQ10.1:** tests `loop_goal.rs`: the C-3243 line and JSON keys
  with `queue: 1`, counts with two `parked` tracks and no ready step
  (S-3207), spend reached (S-3216) and stale (S-3224), the door snapshot
  ignoring a later Preferences edit, `preauthorised` from the recorded
  answer, the public-interface warning, the client items, `hex/queue/`
  created by `goal start`; the no-queue, no-cap `goal status` output
  unchanged against T2's golden.
  - Files: `crates/hex/tests/loop_goal.rs`
  - Covers: C-014
- [ ] **Step T6BQ10.2:** implement `goal start` and `goal needs` changes in
  `goal/`; declare the session-file probe and `needs` item divergences in
  the `goal` catalogue, each citing its `adr_0032` id; route any
  `test_goal.py` value pin through `spine_expect`; sweep `goal`,
  including the two-way session scenarios.
  - Files: `crates/hex/src/goal/`, `crates/hex-testkit/src/scenarios/verbs/goal.rs`, `hex/tests/test_goal.py`
  - Covers: C-014, C-017
- [ ] **Step T6BQ10.3:** implement the `goal status` first line and the
  `spend` keys of `goal status` and `goal check`; sweep `goal`.
  - Files: `crates/hex/src/goal/`
  - Covers: C-014, S-3207, S-3216, S-3224

### Integration and review

- [ ] All pipelines merged; `Cargo.lock` unchanged since T2;
  `grep -rn "is not implemented yet" crates/hex/src` finds nothing.
- [ ] Integration gate, concurrent with the review: `task rust:verify`
  (every `parity_*`, `corpus_parity`, the pytest suite against the
  binary), the `queue_*`, `track_verbs`, `statusline`, `config_doors`,
  `loop_*` tests, `task hex:verify`, `kb lint` clean. Record `queue list`
  and `queue show` wall time at 256 records in a release build in the
  Execution Log (target p95 ≤ 100 ms).
- [ ] `/hex-review` over the landed range, with the security focus on T6BQ3
  and T6BQ12 (`review` marks).
- [ ] Documentation: none in this track; T8 writes the shipped text.

## Dependencies

### Code Dependencies

None new. Uses T2's `rand`, `jiff`, `sha2`, `rustix` (feature `fs`),
`serde_json` with `preserve_order`, `tempfile`.

### Service Dependencies

| Service | Status | Notes |
|---|---|---|
| git | Available | fixtures, ledger derivation, ranges |
| python3 and pytest | Available | T2's parity oracle and the repointed suite |

## Rollback Plan

1. Each pipeline is one merge; reverting it returns its verbs to the
   not-implemented refusal, or a T2 family to its parity behaviour.
2. No skill, rule or hook calls the binary, so nothing a user runs moves.
3. Verify: `task rust:verify` and `task hex:verify` green.

## Risks

| Risk | Mitigation |
|---|---|
| The queue rule is not enforced while the hook still runs `guard.py` (until T8). | No loop sets `queue: 1` before T8 either: skills call the Python `goal start`, and T6a's text treats every decision as one-way. The rule and the queue go live together at T8. |
| Declared divergences hide a real parity break. | Each divergence names one JSON pointer or probe key and its `adr_0032` id; everything else in the scenario is still compared. |
| `openat` hardening is Unix-only; drvfs and Windows degrade. | `degraded` flag in results (C-002); the threat model already calls unsigned files advisory under one uid. |
| `git log -G` over large ranges is slow. | `adr_0032` leaves `check` and `ledger` latency unbounded; only `add`, `list`, `show` carry the 100 ms target. |
| The Claude Code session JSONL format changes. | Corroboration is best effort and never a refusal reason. |

## Open Questions

None. The record's open questions belong to T6a's probe and to the meta
(the `settled · human` reading, which this plan does not implement).

## Checklist

### Before Starting

- [ ] `adr_0032` Accepted
- [ ] T2 at `State: review` or later (its integration step committed)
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

## Notes

**Done criteria this track contributes to** (quoted from the goal file):

- "Loops run with extensive parallelism and high autonomy from a high-level
  goal; suite autonomy and async improve": `loop_worktree.rs` S-3201
  (proceed on a two-way recommendation, then confirm), `queue_check.rs`
  S-3204 (only the one-way door parks; independent work stays ready),
  `loop_next.rs` S-003 (width shares), `loop_goal.rs` S-3207. The live
  proof needs T8's text and its eval cases.
- "A lot is implemented with sub-orchestrators": `track_verbs.rs` (S-3208,
  S-3225: reports, states and generation fencing that let a meta run track
  orchestrators across compaction).

## Schedule log

## Execution Log

- 2026-12-05 — Run 1 (unattended `/hex-execute`, sub-orchestrator of the
  goal loop; the loop brief is the approval for every gate). Degraded
  runtime: no current `hex-drive` copy. T2 is at `State: executing` in its
  integration review-fix loop, every pipeline merged; its integration merge
  is `98b8578` (fix `ce50c19`). The brief starts T6b now; T2 fixes that
  touch the same families are merged keeping both sides.
- 2026-12-05 — Pipeline ids renamed `Q<n>` to `T6BQ<n>` everywhere
  (`b4a2431`): worktrees and branches take the pipeline id, not the plan
  slug. Wrapped `Files:` lines unwrapped (the spine reads only a step's
  first `Files:` line), as T2 did.
- 2026-12-05 — The spine reports this plan's contract wave as done (T1's
  `Hex-Step: wave` commit on the shared branch, the defect T2 logged). The
  wave runs by hand in `.agents/worktrees/t6b-wave` on `hex/t6b-wave`, three
  workers: (A) items 1 to 3 (`crates/hex/src`), (B) the test-kit probe
  divergence, in parallel with A, (C) `loopfix` and `loop_contract` after
  A. No pipeline step starts before the wave merges.
- 2026-12-05 — Decision: `ulid.rs` wraps the `ulid` crate's monotonic
  `Generator`, already in the graph (T5 added it), instead of hand-rolling
  ULIDs on `rand` and `jiff`. No new dependency either way; less code.
- 2026-12-05 — **Decision: where a sub-agent's track report and queued
  question are written.** Question: headless sessions are denied Write,
  Edit and shell redirects under `.git` even with a path-scoped rule
  (`.agents/research/hex-spawn-depth-2026-12.md`, r4 and side runs mA to
  mF), so a track orchestrator cannot write `<git common dir>/hex/` with
  its own tools. Research: the denial is on the agent's file tools and on
  redirect targets; a process the agent starts writes `.git` freely (every
  pipeline worker's `worktree commit` writes objects and refs in the
  common dir from the same kind of session). Decision: the location and
  the record contract stay as `adr_0032` C-3218 has them. The writer is
  always the `hex` binary, run as one plain Bash command whose argv does
  not name the run-file path (`track open|report`, `queue
  add|proceed|park|answer`, `statusline`). Agent-authored content enters
  by flag or by a file the agent writes outside `.git`: `queue add --file`
  and `track report --body-file` read any regular file the caller names
  (its scratch directory or worktree). No spool directory: a spool is a
  second record location that `queue check` and `track list` would have
  to collect and trust outside C-3218's hardening, and an unmerged
  worktree's spool would decide coverage. This is C-3216 ("agents write
  only through spine verbs") and what rule H enforces; only C-3273's
  "before R2 both write the format by hand" cannot hold unattended, so
  `adr_0032` gains one dated amendment line.
- 2026-12-05 — `adr_0034`'s amendment to `adr_0032` C-3211 landed (merge
  `f84a593`): `source`, `source_rev` and per-option `value`. Built in this
  track, not deferred: the fields and their validation join the contract
  wave's `types.rs` (C-004), `queue add` gains `--source` in the wave's
  argv, and the resolution is step T6BQ6.6 (new file `queue/source.rs`,
  test `queue_source.rs`) in the T6BQ6 chain. `queue show` passes the
  question fields through, so T6BQ1's `show` test covers them.
- 2026-12-05 — Contract wave merged as `ce22e48` (A `3721932`, B
  `369969b`, C `b131a11`). Wave decisions: the new modules are `pub mod`
  in `lib.rs` (integration tests reach `rundir` and `queue::types`; stubs
  raise no dead code without a suppression); `config::doors` stays
  `pub(crate)`, called from the `classify` stub; `rundir` adds `replace`
  (unlink then link) for track and spend files, and detects the degraded
  flag on write; `queue::session::read` also returns `session_id` and
  `goal_file`; the test kit's `ProbeDivergence` lives in
  `scenarios/model.rs` (file set amended) and refuses a stale pointer;
  `statusline` skips the `--root` check. Stub signatures are the wave's
  guesses: an owning pipeline may change them in its own files. Test
  files that share `tests/common/` put `#[expect(dead_code, reason =
  "each test file uses part of the shared helpers")]` on `mod common;`,
  the console tests' pattern: the suppressions gate counts `clippy::`
  lints only, so this adds nothing to it.
- 2026-12-05 — Wave Check: clippy `-D warnings` on `hex` and
  `hex-testkit` clean after the merge; `task rust:shear` green;
  `loop_contract` and `cli_contract` 34/34, `testkit_contract` 54/54.
  Red and not this plan's: `task rust:suppressions` 11 over the ceiling
  of 6 on the feature branch before the wave (all in
  `crates/hex/tests/probes/`); `console::views::tests::the_plan_view_adds_little_to_the_largest_plan`
  failed once under load in `--lib` (console track's test).
- 2026-12-05 — T6BQ4 merged as `913826a` (`76ace50`, fix `3a20ae0`):
  track verbs. Decisions: `Goal:` holds the goal file path
  (`<goals home>/<slug>.md`, C-3271's example) while the directory keys by
  slug; same-state reports are legal for live states (field updates);
  `blocked` needs a `meta:` or `human:` next action (C-3272);
  `parse_header` and `read_all` now return `Malformed` and `ReadError`
  errors. `loop_contract`'s not-yet list drops the track verbs
  (`track_verbs` 22/22 and `loop_contract` green on the feature branch).
- 2026-12-05 — T6BQ7 merged as `e855c57` (`1b4d834`): config v7
  `one-way-doors`. Decisions: the unknown-key message keeps Python's eight
  valid keys (no suggestion for the new key, parity kept); the JSON
  `/vocabulary/reader` divergence is declared per `resolve` scenario,
  the text run masks `reader v\d+`; `one_way_doors` returns
  `MalformedDoors`, bridged to the classify stub by a temporary
  `From` impl that T6BQ2 replaces. `config_doors` 7/7, `parity_config`
  2/2, `rust:parity:verb VERB=config` 1692 passed.
- 2026-12-05 — T6BQ1 merged as `9eafc15` (`f5afded`, `eb49976`): store,
  fold, list, show, proceed, park; `queue_store` 39/39. Release-build
  `fold_all` over 256 records: 2.76 ms. Decisions: the event cap lives in
  `store::append_event`; `read_queue` skips a refused record with a note
  (JSON `notes`); `fold_all` resolves supersede and inherited blocks
  (not `blocks.range`); a signed answer on a `one_way` record is
  rejected until an envelope verifier exists. Deferred to the review:
  caps are counted then published without a lock (a race can exceed a cap
  by one; marked `shortcut:` in `store.rs`).
- 2026-12-05 — T6BQ5 merged as `026a87c` (`39b5239`): `statusline` and
  `spend::reading` (`Result<Option<Reading>, RunDirError>`, stale at
  ≥ 900 s); `statusline` 15/15 plus 4 unit tests. Decisions: an oversize
  stdin is refused whole and the line still prints; a failed write appends
  `| not recorded`; `--record` prints nothing; `statusline` reads stdin
  through its own 64 KiB cap, not `Ctx::read_stdin` (uncapped).
- 2026-12-05 — T6BQ2 merged as `08a6dbf` (`0853577`): decision class;
  `queue_class` 21/21. `classify` returns `Classification` directly (it
  never fails); `uncertain` is class `one_way` with reason rule
  `uncertain` (S-3206). Decisions: a session `doors_sha` that does not
  match its snapshot is a snapshot error (`uncertain`), so `goal start`
  writes the snapshot through `class::default_doors` and `doors_sha`;
  `preauthorised` rules are reported, never lower the class; case folding
  follows `core.ignorecase`; `agent.config` matches all of `hex.md`
  (safe side). Deferred to the review: command matching misses option
  values after a wrapper (`sudo -u root cargo publish`) and `gh api`.
  The orchestrator dropped config's temporary classify bridge.
- 2026-12-05 — T6BQ3 merged as `49f4081` (`de786ae`): answers;
  `queue_answer` 22/22, the two-process race included. Decisions:
  `answer_with(common_dir, id, input, verify)` takes an envelope verifier,
  `answer()` passes one that always refuses (`signed` fails closed);
  `not_witnessed` is `reason` in the JSON. Finding for the record owner
  (deferred): the console writes the turn witness as one
  `<ulid>.json` per turn (`console/activity/witness.rs`), while
  `adr_0031` C-3122 describes `witness/<session_id>.jsonl`; the answer
  function reads the code's format through `console::paths::witness_dir`.
- 2026-12-05 — T2 finished (last commit `7973526`): its families and
  `cli.rs` no longer move. Foreign gate items, owner the console run:
  suppressions over the ceiling in `crates/hex/tests/probes/` and the
  console contract tests, `cargo fmt` on
  `crates/hex-ui/examples/gate_probe/`, console tests c3093, c3099,
  c3039.
- 2026-12-05 — T6BQ12 merged as `f749517` (`73900c7`): guard rule H in
  `guard/queue.rs`, after rules C to G; `loop_guard` 15/15,
  `parity_guard` 2/2, `rust:parity:verb VERB=guard` 1692 passed.
  Matches the resolved path and the literal `hex/queue` text; a 257th
  record, an unreadable record or session is the rule B deny. Deferred to
  the review: a dynamically built `queue answer` (`eval`) passes, within
  C-3209's advisory threat model.
- 2026-12-05 — T6BQ11 merged as `e627c31` (`a0ffe55`): program unit in
  `handoff`, track header errors in `kb lint`; `loop_handoff` 8/8,
  `parity_handoff` and `parity_kb` green, `rust:parity:verb` for both
  1692 passed. No scenario needed a divergence. Decision: a program with
  several open track plans and no pointer yields `IDLE` (no single
  lifecycle token applies).
- 2026-12-05 — T6BQ6.3 (`3b96ada`) and T6BQ6.4 (`6a5cb0a`) committed:
  ledger derivation, stamping and hold sets; late answers, apply and
  withdraw; `queue_ledger` 32/32. Decisions: a blocked step withholds
  itself, the later steps of its pipeline and every step of a dependent
  pipeline (a missing plan: itself only); `pushed` is true with no
  remote-tracking refs (unknown counts as pushed); a resumed apply reads
  the stored partition; a revert is a `This reverts commit <sha>` commit
  on a `hex/*` branch holding the sha, or a removed local branch.
  **Gap found, scope amended:** `apply --done` takes each reverted step's
  feedback command from the rendered brief, which refuses a committed
  step (no `Test:` line) and adds a worktree as a side effect. T6BQ9 owns
  `brief/` and runs after T6BQ6: its step now adds a side-effect-free
  feedback-command function; the switch in `queue/verbs/apply.rs` is an
  integration fix (pipeline file sets must stay disjoint).
- 2026-12-05 — T6BQ6 merged as `b002f17` (`0c48c2b`, `fb23e8b`, `3b96ada`,
  `6a5cb0a`, `538cc3a`, `18403d0`): ledger, late answers, `queue check
  --range`, `queue add --file` and `--source`; `queue_ledger` 32/32,
  `queue_check` 33/33, `queue_source` 12/12. Decisions: the check diffs
  `base...head` (merge base) with `--no-renames`; outside a `queue: 1`
  session it raises no record; a spine record holds at most 64 paths;
  `queue add` refuses `raised_by: spine`, a set `blocks.range` and
  computed fields (`deny_unknown_fields`); `--source` reads the choice
  with its own small reader over comrak's AST (the console's directive
  reader is `pub(super)`). The not-implemented plumbing is gone;
  `loop_contract` now asserts no new verb answers not-implemented. All
  twelve T6b test files and `loop_contract`/`cli_contract` green on the
  feature branch (260/260). Integration fixes noted: `store.rs`'s Fix
  line for a missing queue directory names `hex queue add`, which now
  refuses there; `check.rs` copies the commit and symbol-hit listing of
  `ledger.rs`; `queue show` text mode omits `source`.
- 2026-12-05 — T6BQ10.2 committed (`03d849f`): `goal start` writes
  `queue`, `doors`, `doors_sha`, `preauthorised`, `deadline`,
  `spend_cap` and creates `hex/queue/`; `goal needs` lists `door:<rule>`
  grants, the `one-way-doors` item and the two client items;
  `rust:parity:verb VERB=goal` 1692 passed. The test kit cannot declare an
  inserted array element, so the `needs` JSON `/grants` and `/client` are
  masked whole (the oracle's items still compare in text mode). Two
  defects found and decided: (1) `deadline` keeps the header text
  (`YYYY-MM-DD` or `YYYY-MM-DDTHH:MMZ`, the goal template's forms) while
  `queue/check.rs` parses only RFC 3339, so a date-only deadline does not
  bound `expires_at` (C-3215): T6BQ10.3 exposes `goal::file::deadline_at`
  for all three forms, and the integration fix switches `check.rs` to it
  with a red test in `queue_check`; (2) `goal needs` reads a malformed
  `one-way-doors` as none declared while `goal start` refuses it: fixed in
  T6BQ10.3 with a red test (C-3204: malformed is never silently none).
  The whole-array mask goes to the review to judge a narrower one.
- 2026-12-05 — T6BQ8 merged as `edd21b3` (`2ca25b8`, `da1bc84`,
  `567e3c6`): stamping, the widened trailer refusal, commit-time classify
  and reclassify; `loop_worktree` 16/16, `parity_worktree` 2/2,
  `rust:parity:verb VERB=worktree` 1692 passed. Commit JSON lists
  `one_way: [{rule, match}]` on a loop branch; a reclassify appends
  `reclassified {from, to, reasons, commit}` and `parked`. No scenario
  uses a hand-written ledger trailer, so no divergence was declared.
- 2026-12-05 — T6BQ9 merged as `995c3fa` (`304ea3d`): `next` withholds and
  lists `parked`, `--share` on `next` and `width`, `Decided:` and
  `Stale:` brief lines, `brief::step::feedback_command`; `loop_next`
  10/10, `rust:parity:verb` for next, brief and width 1692 passed each.
  The 14 `announce-*` brief scenarios declare `/config/vocabulary/reader`
  7 (C-3204, the config v7 change); no scenario lists the argv surface,
  so `--share` needed none. With every ready step parked `next` still
  reports `stranded` (the meta reads `parked`).
- 2026-12-05 — Integration fixes on the feature branch: `743e8e4` (`queue
  apply --done` takes each reverted step's feedback from
  `feedback_command`, no brief and no worktree side effect; the new test
  `red_feedback_runs_for_a_step_already_merged_into_the_feature_branch`
  is red without it), `b0e25ef` (the missing-queue refusal points at
  `goal start`).
- 2026-12-05 — Witness fail-closed (adr_0031 C-3122 as amended
  2026-12-05, relayed by the meta): `e0a7245`. A typed answer to a
  `one_way` record now refuses `not_witnessed` without a witness
  directory, without a file of the goal session, with an unparseable
  `created` or with no `session_id`. Tests: the skip test is inverted to
  `without_a_witness_file_for_the_goal_session_a_one_way_answer_is_refused`;
  added `without_a_witness_directory_a_one_way_answer_is_refused` and
  `a_goal_session_without_a_session_id_refuses_a_one_way_answer`, all
  three red before the fix. No other test, scenario or parity
  declaration relied on the skipped check (13 queue and loop targets,
  258 tests green; the Python oracle has no answer verb in the parity
  kit, so no divergence is declared). Scope stayed in
  `queue/answer.rs` and its tests. `f356955` adds the fourth case's test,
  `queue::answer::tests::an_unparseable_created_counts_as_no_match_even_beside_a_matching_turn`
  (a unit test: `created` is validated at the record, so the CLI cannot
  reach it), red with the parse branch replaced by `Timestamp::MIN`.
- 2026-12-05 — T6BQ10 merged: `dc46035` (worktree reaped). Its fix pass
  `bee57bb` keeps `goal status` deadline parsing to the template forms
  and declares the queue status and spend divergences (adr_0032 C-3243,
  C-3292); `ad83a76` adds `Mask::BinaryOnly` to the shared testkit
  (`compare.rs`, `scenarios/model.rs`), outside T6BQ10's file set.
  Accepted as an orchestrator decision: a pointer divergence declares one
  key, and a queue session's `goal status` adds four; the mask removes a
  key from the binary's JSON stdout only, never from a probe, and has a
  unit test. `hex/tests/test_goal.py` routes three pins through
  `spine_expect`. Worker gates: parity_goal and loop_goal 24/24, routed
  `hex/tests` pytest 1692 passed, 6 skipped.
- 2026-12-05 — Integration fixes: `4552a4c` (a decision's `expires_at`
  reads the goal deadline through `goal::deadline_at`, so a
  `YYYY-MM-DD` deadline now bounds it; test
  `a_goal_template_deadline_date_shortens_the_expiry_to_the_end_of_that_day`
  red before), `5446599` (`queue show` text prints `source: <path#x-id>
  at <rev>` and ` = <value>` per option; test
  `the_text_form_of_show_prints_the_source_its_revision_and_each_value`
  red before).
- 2026-12-05 — Review call 1, round 1 (high, range `119c064..7df91cd`):
  deviation, six grouped seats (spec+quality ×3 by area, security,
  performance, user-feedback) instead of one seat per perspective, to stay
  within three concurrent workers; gates green. Findings went into the
  ledger; the fix pass ran as five pipelines, merged `3a28aac` (B, write
  side), `ddd7e60` (A1, read side), `fef9697` (C1, guard, commit classify,
  testkit masks), `6798939` (C2, rundir, track, statusline tests),
  `f1f71fa` (A2, classifier wrappers, session reader). Merge mishap: a
  `git merge … | tail` pipe hid a failed C1 merge (another run's staged
  file) and the branch was deleted unmerged; recreated at `99b3cf1` and
  merged with the exit code checked; retro entry filed.
- 2026-12-05 — Ruling (a): `0a2183c` reads `goal-session.json` through
  `console::http::safe::open_regular` (no-follow, metadata from the open
  handle, read capped at 64 KiB + 1); a symlink in its place is refused,
  test `a_session_file_that_is_too_large_or_a_symlink_is_refused`, red with
  `File::open`. Ruling (b): the 0600 rule of C-3218 covers
  `hex/{queue,tracks,spend}` only; `goal start` writes the session through
  `fsutil::atomic_replace` (keeps the old mode) and the oracle's `_atomic`
  creates 0600 with mkstemp, so no divergence; the reader tolerates 0644 for
  parity. Ruling (c): `parity_guard` passed in a clean full run
  (2031 tests); its catalogue runs the guard's git calls inside a 5 s
  budget, a timing bound, not shared state (every scenario runs with a
  cleared env and a temp HOME), so it joins the `console-timing` serial
  group, `8e04ee6`. The fold now counts a typed one_way answer only with
  `witnessed: true`; `tests/common/loopfix.rs` sets it.
- 2026-12-05 — Parity fixes logged late: `d0f1eb6` (doctor reads each
  tiers/workflows skill's checks and tiers in one pass, as the oracle) and
  `e6d0e39` (one `json_dumps` in `py.rs`; DEL and floats match Python).
- 2026-12-06 — Review call 1, round 2 (fix delta `7df91cd..8e04ee6`, three
  seats: queue, security, loop families; gate green, `rust:verify` green):
  61 round-1 findings closed as fixed, `d9d06d5a` dropped (the `Exists` arm
  is reachable: replace unlinks then links), Needs Work on one high
  (`diff-tree` paths quoted without `-z`) and three warns. Fixes merged
  `150df5f` (guard fixtures without fsync, 24-37 s to 0.5 s per test;
  stale-unknown and goal-start queue-dir tests; generic `Unsafe` fix
  text), `629b888` (NUL-split commit diff, an unparseable plan behind an
  applied record covers only its own step, the escalation child keeps its
  parent's goal/branch/worktree, `as_str` text: `queue show` event kinds
  print lowercase), `737c63f` (`sudo -s/-i`, `doas -s`, `eval`, `su -c`,
  `flock -c`, `find -exec` re-segment; setsid, stdbuf, ionice, flock rows;
  source read through `open_regular`). Deferred with reasons: the
  self-asserted `witnessed` flag (the guard's queue deny is the boundary),
  guard read cost over terminal records (with terminal-record retention),
  the new binary-only JSON keys not yet in adr_0032 (an amendment is the
  architect's), and thirteen unaddressed round-1 suggests.
- 2026-12-06 — Review call 1, round 3 (`8e04ee6..737c63f`, one seat):
  Needs Work on one high, `scan`/`scan_line` recursion unbounded (a 95 KB
  `eval` chain overflows the stack, exit 134); round cap reached. Fixed
  test first in `76cfa41` (16-level bound, deeper is uncertain), merged
  `37c20a9`; reviewed as call 2. Stale `hex-ui` embed in the shared build
  cache made seven console view tests 500 in one gate run; `cargo clean -p
  hex-ui` cleared it (30/30), retro entry filed.
- 2026-12-06 — NFR: release build, 256 records, best of five: `queue list`
  27 ms, `queue list --json` 27 ms, `queue show` 31 ms.
- 2026-12-06 — Review call 2 (`737c63f..37c20a9`, then `..1eadcc4`): round
  1 Needs Work, two warns: the `find -exec` loop rescanned the words of
  the command it had scanned (12,000 `-exec` words took 28 s), and the
  nesting doc sat on the shells list. Fixed test first in `f306c36`
  (resume after the terminator; bound pinned at 16), merged `1eadcc4`;
  round 2 Approve, the carried round-3 high closed as fixed. Gates on
  `37c20a9`: `task rust:verify` green (nextest 2007 passed, parity
  pytest 1692 passed 6 skipped, suppressions 4 of 6); on `1eadcc4`: fmt,
  clippy, nextest 2041 of 2042 (the console NFR
  `nfr_the_largest_plan_renders_with_a_p95_of_50_ms` failed under a
  parallel `hex:verify` load, passes alone; console run's test). kb lint
  0 errors; Cargo.lock unchanged since `7df91cd`. `hex:verify` on
  `1eadcc4`: build, publish dry-run, selftests, links (0 errors) green;
  its spine pytest lost the ephemeral `uv run --with` interpreter mid-run
  twice (FileNotFoundError on the interpreter, also with a private
  `UV_CACHE_DIR`), so the same tests ran from a persistent venv: 1698
  passed, evals 225 passed; retro entry filed.
