# ADR: Loop autonomy: decision queue, assumption ledger, proceed except one-way doors, three orchestration levels and the wait contract

## Metadata

**Status:** Accepted (under the owner's ratification of `discussions/hex-web-console.md` of 2026-12-05 and the owner's choice "proceed except one-way doors"; the queue and track-report shapes, the default one-way-door list, the derived ledger and the rule that every decision counts as one-way until the Rust verbs ship were decided by the unattended loop run and are flagged to the owner)
**Date:** 2026-12-05
**Deciders:** Michael Herwig
**Issue/Ticket:** N/A
**Related:** [`hex-web-console.md`](../discussions/hex-web-console.md) (Decisions: autonomy policy, decision queue, guardrails, orchestration depth, acts that stay with the human) · [`plan_hex_web_console.md`](../plans/plan_hex_web_console.md) (track T6 is planned from this record) · [`discuss-hex-web-console-council.md`](../research/discuss-hex-web-console-council.md) · [`hex-nested-wait-2026-12.md`](../research/hex-nested-wait-2026-12.md) · [0029](adr_0029_rust_spine_runtime_floor.md) · [0030](adr_0030_hex_console.md) · [0020](adr_0020_fast_path.md) · [0018](adr_0018_goal_loop_prompt.md) · [0010](adr_0010_execution_performance.md) · seams: 0031 attested consent, 0033 `hex-gate` daemon (pending)
**Architectural Conventions:**
- [ ] Decision follows this project's stated architectural conventions
- [x] OR the deviation is justified: it amends `hex/DESIGN.md:60-61` (§ Shape, Workers) and adds one sentence to § Loop; see § Architectural deviations
**Domain Tags:** integration | security | devops
**Supersedes:** in part, for goal loops only: `adr_0010` C-914 (depth cap), `adr_0020`'s "Orchestrator two levels" NFR row, and `goal-prompt.md` rule 7's foreground sentence (`adr_0018`)
**Superseded By:** N/A

Tier xhigh. One-way door: medium. The queue record and its run-file
location are an interface that `adr_0030`, 0031 and 0033 read. The depth
rule is prompt text and reverts by an edit.

## Context

The owner settled three things (discussion, Requirements and Decisions). Loops run with
extensive parallelism and high autonomy from a high-level goal. "A lot is implemented with
sub-orchestrators." The autonomy policy is "Proceed except one-way doors": a loop proceeds
on its own recommendation, except for merge, publish, public API, schema and dependency
decisions, and the human reviews afterwards.

The council advised against this, unanimously. It wanted dependent work parked, no third
level, and a spend cap outside the model. Its premortem names four risks. A late "no"
costs a rebase of every descendant. "Independent" work can silently assume the undecided
answer. The single merge point becomes a bottleneck. Quota scales linearly with agents.
The owner chose throughput, so this record must answer all four.

Today: `hex/DESIGN.md:60-61` says "Two levels", while `goal-prompt.md` rule 1 puts a
meta-orchestrator over sub-orchestrators. Rule 7's "spawn workers in the foreground"
follows the 2026-09-06 incident, where a sub-orchestrator waited forever (archaeology
research). No decision queue exists. Spend is "not measured" (`hexlib/goal.py:26-27`).
`hexlib/handoff.py:92-96` reports `PLANS-AMBIGUOUS` for more than one open plan.

Evidence from the commissioning run: (1) every subagent ran in the background; a
sub-orchestrator that ended its turn while workers ran was reported completed, and each
idle stop notified upward; (2) worker notices did wake their sub-orchestrator; (3) the
goal carrier deferred its check by 30 minutes at a time; (4) every handoff said
`PLANS-AMBIGUOUS`; (5) the loop invented how nine tracks are planned and run; (6) parallel
`/hex-architect` and `/hex-plan` runs contended on `.agents/research/INDEX.md` and
`.agents/memory/hex.md`.

## Decision Drivers

- **Owner's policy (settled):** proceed except one-way doors.
- **Safety:** the spine computes the class from what a decision touches.
- **Bounded late "no":** freeze, revert local work, escalate pushed work.
- **Version independence:** spawn mode and notice routing vary by version.
- **Compaction and size:** a compacted meta recovers from files; reuse the DAG and trailers.
- **Constitution:** `hex/DESIGN.md` stays at or under 5,000 words.

## Industry Context & Research

**Research artifacts** (`.agents/research/`): `hex-nested-wait-2026-12.md`, the council,
`supervision-2026-11.md`, `parallelism-at-scale-2026-11.md`, archaeology, vendor (axis 1).

**Trending approaches:** vendors default an unanswered plan by timer (Jules) or policy
(Antigravity "Always Proceed"). No product presents a recommended default as a first-class
field. Claude Code treats a relayed approval as untrusted; a peer message never counts as
consent.

**Key insights (nested wait research):**

- The only version-independent wait contract is file-based. A notice is a hint; a file is
  the truth. `status=completed` with "waiting on its own background work" means parked,
  never done.
- Spawn mode is not selectable from a prompt; `CLAUDE_CODE_FORK_SUBAGENT=0` restores
  waiting but removes background Bash.
- Subagents have no timer but keep `SendMessage`, which resumes a child with full context.
  Depth cap 3, 20 concurrent subagents, 10-minute stall kill.

## Considered Options

| Policy option | Pros | Cons |
|---|---|---|
| **A. Park only** (council) | A "no" costs nothing; no ledger | Throughput falls with every question; overrides a settled human decision; still needs dependency honesty |
| A'. Council's narrow exception: proceed only where the spine proves the change disjoint, unpushed and local | Small blast radius | "Disjoint" is undecidable for shared names and schemas, so it reduces to A for most decisions |
| **B. Proceed except one-way doors, spine-classed** (owner) | Meets the policy; work rarely stops; class checked on real diffs | A late "no" reverts work; ledger, freeze, per-project rules |
| B'. B, but assumed ranges never merge until confirmed | No assumed work reaches the goal branch | Tracks that build on each other stall at merge until the human answers; throughput near A |
| **C. Proceed on everything**, review the pull request | Maximum throughput; smallest mechanism | Dependencies, schemas and publish decisions land unreviewed; contradicts the settled exceptions |

| Depth option | Pros | Cons |
|---|---|---|
| D2: the pasted session runs every track itself | No new level | Against the owner's settled "a lot with sub-orchestrators"; one context for nine tracks |
| **D3: meta, track orchestrators, leaf workers; no fourth** | Matches rule 1 and the harness depth | One more wait edge, which needs the wait contract |
| Dn: recursive coordinators (`adr_0002`, `adr_0013`) | Arbitrary decomposition | Deleted by `adr_0020` for gate and wait cost; unbounded resume walks |

| Wait option | Pros | Cons |
|---|---|---|
| W1: foreground spawns (rule 7) | Simple when it works | Not selectable from a prompt; the env var kills background Bash |
| W2: notices only | No files | Notices are misrouted, duplicated or interim on some versions |
| **W3: files are truth, notices hints, `SendMessage` resumes** | Holds on every version observed | One report file per track |
| W4: `SubagentStop` hook blocking while children run | Automatic | `background_tasks` is scoped to the parent session and misattributes siblings; cap unconfirmed |

Weighted matrix for the policy, scores 1 to 5, higher is better:

| Criterion | Weight | A | B | C |
|---|---|---|---|---|
| Throughput (settled: high autonomy) | 0.35 | 2 | 4 | 5 |
| Safety of irreversible acts | 0.25 | 5 | 4 | 1 |
| Cost of a late "no" | 0.15 | 5 | 3 | 1 |
| Mechanism size | 0.10 | 5 | 3 | 4 |
| Operability, version independence | 0.15 | 4 | 4 | 3 |
| **Total** | | **3.80** | **3.75** | **3.00** |

B scores 4 on safety: a same-uid agent can forge run files (§ Threat model). A leads by
0.05, the council's reading. The owner's settled instruction chooses B, not the matrix;
moving 0.02 of weight from mechanism size to throughput puts B ahead.

**Reversibility.** B becomes A by one rule (`queue add` parks all); D3 becomes D2 by text.

## Decision Outcome

**Chosen:** B, D3, W3, with the contracts below. Ids run C-3201 upward.

**Rationale.** B is the settled policy; C-3205 meets its risk, a wrong class. D3 is the
shape rule 1 describes. W3 is the only wait independent of notice routing.

### 1. Policy and the one-way-door class

**C-3201 Scope.** The queue serves a goal session in state `running` or `paused` whose
file carries `queue: 1` (C-3246). Outside a loop, a mode keeps its single gate and its
Open questions, and adds no record.

**C-3202 Two classes:** `two_way`, `one_way`; `consent` is always `one_way`; never an input.

**C-3203 Default rule set** (path rules removed by [`adr_0037`](adr_0037_coarse_permissions.md)) (spine constant). Paths are normalised, realpath'd, and
case-folded on a case-insensitive filesystem. A rule matches a path on either side of a
rename or a delete.

| Rule | Matches |
|---|---|
| `act.push` | `git push`, a forge merge (`gh pr merge`, `glab mr merge`), a workflow dispatch |
| `act.release` | `git tag`, `gh release`, `cargo publish`, `npm publish`, `grim publish`, `grim release`, `ocx` push or index commands, `twine upload` |
| `dep.manifest` | `Cargo.toml`, `package.json`, `pyproject.toml`, `setup.py`, `go.mod`, `Gemfile`, `ocx.toml`, `grimoire.toml`, `requirements*.txt` |
| `dep.lock` | `*.lock`, `package-lock.json`, `pnpm-lock.yaml`, `go.sum` |
| `build.config` | `build.rs`, `.cargo/config.toml`, `.npmrc` |
| `ci.config` | every entry of `CI_PATHS` (`hexlib/goal.py:249`) |
| `gate.files` | `Taskfile.yml`, `taskfiles/`, `.pre-commit-config.yaml`, `.githooks/` |
| `agent.config` | `.claude/**`, `.mcp.json`, `CLAUDE.md`, `AGENTS.md`, `.agents/memory/hex.md` (§ Preferences hunks) |
| `iface.schema` | `*.proto`, `*.schema.json`, `openapi.*`, `migrations/` |
| `licence` | `LICENSE*`, `COPYING*`, `NOTICE*` |
| `goal.protected` | the goal session's protected set |
| `project` | each glob of the Preferences key `one-way-doors` (C-3204) |
| `uncertain` | empty `blocks.paths` and `acts`; a path outside the repository; a diff the spine cannot compute; a malformed `one-way-doors` glob; a snapshot error |

**C-3204 Project extension and pre-authorisation.** (amended by [`adr_0037`](adr_0037_coarse_permissions.md) C-3720) One key, `one-way-doors`, in the
`hex.md` Preferences block: repository globs for public interfaces, wire formats and
schemas. It only adds rules; config vocabulary goes to v7. `goal start` snapshots the rule
set into the goal session file (`doors` with its SHA-256); a mid-run Preferences edit
changes nothing. `goal needs` lists two kinds of items:

- One grant item per default rule, worded like "dependency manifests and lockfiles may
  change without a decision". Only a rule the human's pasted answer accepts lands in the
  session file as `preauthorised: [rule ids]`. The default is none. File content never
  widens it.
- With the key absent: "public-interface globs (Preferences `one-way-doors`): none
  declared". `goal start` then warns that public-API classing rests on that key.

**C-3205 Class computation.** (amended by [`adr_0037`](adr_0037_coarse_permissions.md) C-3723) The class is the maximum over three inputs: the declared
`blocks` and `acts`, the plan file sets of `blocks.steps`, and the real diffs. Declared
scope is a lower bound, never the only input. Sites: `queue add`; `worktree commit` on
every commit of a loop branch (C-3232); `queue check` on the full merge range (C-3245);
`queue classify` ad hoc. `one_way` is sticky: the fold takes the maximum class, ignores a
`proceeded` event after `one_way`, and ignores any `reclassified` event to `two_way`.

**C-3206 What proceeding means.**

| Class | Event at `queue add` | Steps | Merge |
|---|---|---|---|
| `two_way` | `proceeded` on the recommendation | released; commits carry `Hex-Assumes:` | allowed |
| `one_way` | `parked` | withheld (C-3237) | refused per C-3245 |

A run may park a `two_way` record by choice (`queue park`) and release it again (`queue
proceed`).

**C-3207 Acts that stay human.** This record changes none of them, and the queue never
answers them: merge or push to the trunk; release, publish and tag, apart from a grant
quoted in the paste; the grants; raising the spend cap, width or depth; edits to CI and
gate files. A one-way record decides a design question; it never grants such an act.

**C-3208 All parked.** No step is ready in any track, every live track is `parked` or
`blocked` on a human act (C-3277), and no worker is reported live. Then the meta runs
`goal pause --wake "decisions: <ids>; none: human must resume"` and prints the queue. No
session state is added.

**C-3209 Guard rule H** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3604, C-3606) (`hex guard`, 0029; `guard.py` holds rules A to G, and rule I is
0031 C-3121), in a hex project. Deny `Edit`, `Write`,
`MultiEdit`, `NotebookEdit` and Bash commands that name `<git common dir>/hex/queue/`.
Deny a Bash `queue answer` call whose envelope carries a non-empty `agent_id`. During a
running loop, deny edit tools on a `blocks.paths` match of a `parked` or `frozen` record;
read at most 256 records of 16 KiB.

**Threat model.** The agent runs as the same uid as the spine. File modes, hard links and
the guard stop other users, accidents and honest races. They do not stop a determined
same-uid agent, so unsigned queue files are advisory against an adversarial one. The
boundary is the human's own acts: merge, trunk push, a `signed` answer, and the review of
every `typed` one-way answer before merge (C-3225). An honest agent cannot downgrade a
class; a dishonest one is caught at the human's merge review.

### 2. Queue record and storage

**C-3210 Location.** `<git common dir>/hex/queue/<id>/`, one directory per record, shared
by every worktree and lost on a fresh clone. Dirs 0700, files 0600. Every file is
immutable: written to a temp file, published by hard link, never renamed over. Hardening
is C-3218.

| File | Written by | Holds |
|---|---|---|
| `question.json` | `queue add`, or the spine (C-3245) | the question, C-3211 |
| `answer.json` | the answer function, C-3220 | the one accepted answer |
| `events/<ulid>.json` | run verbs, the answer function | run events, C-3213 |

**C-3211 Question record** (`schema_version` 1). At most 16 KiB (component set II amendment).

| Field | Type | Notes |
|---|---|---|
| `schema_version` | int | 1 |
| `id` | string | `^d[0-9A-HJKMNP-TV-Z]{26}$` |
| `kind` | enum | `decision`, `consent` (`consent` content is 0031 C-3104: options exactly `a` "Approve" and `b` "Reject", written by the spine; class always `one_way`) |
| `artifact` | object or null | `consent` only (0031 C-3104): `{path, blob_sha}` for a repository file, or `{ref, version}` for an external artifact |
| `goal` | string | repo-relative goal file path |
| `raised_by` | string | `meta`, `track:<track id>` or `spine`; recorded, not enforced |
| `branch`, `worktree` | string | where it was raised |
| `created`, `expires_at` | string | RFC 3339 UTC; C-3215 |
| `question` | string | ≤ 2,000 characters |
| `options` | array | 2 to 6 of `{key: a..f, label ≤ 200, consequence ≤ 500}` |
| `recommended` | string | an option key |
| `rationale` | string | ≤ 2,000 characters |
| `blocks` | object | `steps` (≤ 64, `<plan-slug>/<step id>`), `tracks` (≤ 16), `paths` (≤ 64 globs), `symbols` (≤ 16 literals, 3 to 120 characters), `range` (`{base, head}`, spine-raised records only) |
| `acts` | array | ≤ 8 command lines the resolution would run |
| `supersedes`, `caused_by` | string or null | record ids |
| `class`, `class_reasons`, `doors_sha` | computed | C-3203 rule ids and the rule-set hash used |

**C-3212 Folded state.** Readers fold `question.json`, `answer.json` and the events in
ULID order. The first matching row wins:

| State | Condition | Terminal |
|---|---|---|
| `superseded` | another record names this id in `supersedes` | yes |
| `withdrawn` | a `withdrawn` event | yes |
| `applied` | an `applied` event; `outcome` `confirmed`, `chosen`, `reversed` or `kept` | yes |
| `frozen` | a `frozen` event | no |
| `answered` | a valid `answer.json` (C-3218) | no |
| `parked` | class `one_way`, or the last run event is `parked` | no |
| `assumed` | the last run event is `proceeded` and the class is `two_way` | no |

"Open" means `assumed` or `parked`. "Due" means `answered` or `frozen`. `overdue` is a
display flag, not a state (C-3215).

**C-3213 Event record** (`schema_version` 1): `{schema_version, decision, kind, at, by,
data}`. Kinds: `proceeded {option, base_sha}`, `parked {base_sha}`, `reclassified {from,
to, reasons, commit?}`, `frozen {steps, commits}`, `escalated {child}`, `reverted {commits,
revert_commits}`, `applied {outcome}`, `withdrawn`, `proposal {option, note, credential:
"link", origin}`. `by`: `meta`, `track:<id>`, `console`, `gate` or `spine`.

**C-3214 Idempotency.** Every verb is keyed by record id and event kind. A transition that
already holds exits 0 with `noop: true` and writes nothing. A transition the state forbids
exits 1 naming the state. The answer is first-writer-wins through the hard-link publish.

**C-3215 Overdue.** `expires_at` = the earlier of `created` + 7 days and the `Deadline:`
snapshotted at `goal start`, frozen at `queue add`. Past it the record shows `overdue:
true` in `goal status`, `queue list` and the DONE block. Holds stay until applied. A late
answer applies at any time while the record is not terminal.

**C-3216 Who writes what.** Agents write only through spine verbs. Tracks may add, park
and proceed records they raised. Only the meta applies, withdraws, supersedes, and answers
on the human's typed words. `answer.json` and `proposal` events come only from the answer
function. `withdraw` and `supersedes` are refused while a record's ledger is non-empty or
it is `answered`, `frozen` or `applied`. A superseding record inherits the old one's
`blocks`.

**C-3217 Console frame fit.** `hex queue show <id> --json` prints the folded view: the
question fields, `state`, `overdue`, `answer?`, `proposals[]`, `events[]` and `ledger[]`,
with `schema_version` 1. That object is `adr_0030` C-3033's `decision` event, passed
through unchanged. Only `class` decides the ratify route of `adr_0030` C-3081 and C-3087.

**C-3218 Storage hardening.** The same rules hold for `hex/tracks/` and `hex/spend/`.

- Resolve the directory with `git rev-parse --git-common-dir` and require its owner to be
  the euid.
- Open every path component with `openat` and `O_NOFOLLOW`; create with `O_EXCL`; temp
  files `O_EXCL | O_NOFOLLOW`.
- `link()` failing with anything but `EEXIST` exits 1; never fall back to rename.
- On read, require a regular file, `st_nlink == 1`, owner == euid and mode
  0600. Reject an event ULID later than now + 60 s.
- Caps: 256 non-terminal records per common dir, 32 open records per raiser, 256 events
  per record. Track ids, goal slugs and session ids match `[A-Za-z0-9_-]{1,64}`.
- The fold re-validates answers. A `one_way` `answer.json` counts only with `credential:
  typed` and a quote, or `signed` with a `signature` whose envelope at
  `<git common dir>/hex/consent/<record_id>.json` verifies by `gate::verify` in `stored`
  mode (0033 C-3327) and hashes to `envelope_sha256`. Anything else is ignored with a
  `rejected_answer` note.
- Where mode bits are not enforced (Windows, drvfs), writes proceed and the JSON carries
  `degraded: "modes not enforced"`.

**C-3219 Echo limits.** Question, option, rationale and note text echo only as
`protocol.md` § Untrusted-text echoes allows. Spine-computed `class`, reasons, paths and
acts print before agent prose, which is labelled agent-written. A `Decided:` brief line
carries the id, the option key and a label of at most 120 characters, control-stripped,
marked as data.

### 3. Answers and credentials

**C-3220 One answer function.** `queue::answer(common_dir, id, input)` in the `crates/hex`
library. Callers: `hex queue answer` and the session server (`adr_0030` C-3087, 0031
C-3108); `hex-gate` never writes the queue. Input: `option`, `note?` (≤ 2,000),
`credential`, `quote?`, `signature?`, `origin {surface: cli | console | gate, server_id?,
epoch?}`; `epoch` is the server's ULID string (`adr_0030` C-3087). `signature` is
`{payload_type, kid, record_id, envelope_sha256}`; the envelope itself lives once in
`<git common dir>/hex/consent/<record_id>.json` (0031 C-3108), and the session server stores
it before it calls this function, so a `signed` `answer.json` never precedes its envelope.
It writes either
`answer.json` `{schema_version, decision, option, note, credential, quote?, corroborated?,
witnessed?, signature?, origin, answered_at}` or a `proposal` event, never both.
`decision.answer` is never exposed as an MCP tool the agent can call.

**C-3221 Credentials** (aligned with `adr_0030` C-3087).

| Credential | Source | `two_way` | `one_way` |
|---|---|---|---|
| `typed` | the CLI, always; the human typed it in the loop's main session | answer | answer, listed for review (C-3225) |
| `paired` | input relayed by `hex-gate` in a verified relay envelope (0031 C-3102) | answer | refused |
| `signed` | a consent envelope verified per 0031 C-3106 | answer | answer |
| `link` | console input with the session-port cookie only (`adr_0030` C-3063) | `proposal` event | refused |

`agent` is never a credential. The session-port cookie never yields `paired`. A `proposal` changes no state and commits nothing; the
console frame shows `proposal=true`.

**C-3222 Typed answers.** (amended by [`adr_0037`](adr_0037_coarse_permissions.md) C-3724) (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3605, C-3616) `hex queue answer <id> --option <key> --quote "<the human's
message>" [--note n]`. The CLI hardcodes `credential: typed` and has no `--credential`
flag; `paired`, `signed` and `link` come only from in-process callers. The quote is ≤ 500
characters and holds the id's last 6 characters and the option key or label. The run rules
allow the call only on a message the human typed in this session. Rule H denies it from a
subagent.

**Corroboration**, not proof: where the client exposes the main-session transcript (Claude
Code's session JSONL, format undocumented, best effort), the spine checks the quote
appears in a user-role message after `created`. The answer records `corroborated: true |
false`. That is never a refusal reason on its own.

**Turn witness.** (Fails closed: `adr_0031` § Amendment 2026-12-05: witness route, item 3, replaces this paragraph's "where … exists" and its last sentence; no witness file refuses `not_witnessed`.) For a `one_way` record, where the goal session's turn-witness file of
0031 C-3122 exists (the console hooks run, `adr_0030` C-3041), the function calls that
check: the quote must be a substring of a witnessed turn of the goal session after
`created`, else exit 1 `not_witnessed`. The answer records `witnessed: true`. Without the
file, the residual above holds: the spine cannot prove who typed.

**C-3223 Signed answers (seam).** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3605) The signed body is 0031 C-3105's consent body; its
`subject_sha256` is the SHA-256 of the exact `question.json` bytes, which hold `class`, so
the hash binds it. The envelope is DSSE, Ed25519 over PAE, `payloadType`
`application/vnd.hex.consent.v1+json`, `kid` per 0033 C-3322 (0031 C-3106, 0033 C-3325),
verified by `gate::verify` (0033 C-3327) against the trust file and the pin (0033 C-3342).
The function fails closed when the pin or the trust file is absent or the envelope does
not verify.

**C-3224 Credential availability.** `typed` works from R2 on. `paired` (0031 C-3102) and
`signed` (0031 C-3106) arrive with `hex-gate` (0033); `paired` answers `two_way` only.
Until then a `one_way` record is answered only by `typed`, and only with a witnessed turn (`adr_0031` witness route amendment, item 3). `typed` stays valid after 0033,
conditional on C-3222's turn witness and C-3225.

**C-3225 One-way review listing.** Every `typed` answer on a `one_way` record is listed
for the human:

- `goal status`: their count on the first line;
- the DONE block: id, option, quote at ≤ 120 characters;
- `/hex-finalize`: its gate disclosure and the pull-request body, under "One-way answers
  to review".

The human's merge is the boundary for these answers.

### 4. Assumption ledger and late answers

**C-3230 Stamping.** `worktree commit --step S` adds `Hex-Assumes: <id>` beside `Hex-Step:
S` when `S`, or a plan-DAG ancestor of `S`, is in the `blocks.steps` of an `assumed`
record. It adds `Hex-Decided: <id>` on the same terms for an `applied` record. A
hand-written `Hex-Assumes:` or `Hex-Decided:` is refused, as `Hex-Step:` is today. A step
withheld by C-3237 exits 1 naming the record.

**C-3231 Ledger rows are derived, never stored.** The ledger of a record holds the commits
since its `proceeded` `base_sha`, reachable from the goal branch or a track branch, that
match one test:

| `via` | Test | Role |
|---|---|---|
| `trailer` | carries `Hex-Assumes: <id>` | the revert set |
| `path` | touches a `blocks.paths` glob | flagged for review, never auto-reverted |
| `symbol` | `git log -G<escaped literal>` hits a `blocks.symbols` string | flagged for review, never auto-reverted |

Row: `{sha, branch, via, pushed, merged}`. `pushed` = reachable from a remote-tracking
ref; unknown (stale or missing refs) counts as pushed. `merged` = reachable from the
trunk. A branch is never discarded on `pushed` evidence alone.

**C-3232 Commit-time classify.** `worktree commit` classifies the real diff of every
commit on a loop branch. The commit succeeds and its JSON lists any `one_way` rules
matched. When the commit carries `Hex-Assumes: <id>`, that record gets `reclassified` to
`one_way` and is parked; its ledger commits stay, and `queue check` blocks their ranges
until applied. A failed event write never undoes the commit: the JSON keeps `ok: true` and `one_way` and adds `one_way_error`, a string naming the commit and the record left unparked, present only then.

**C-3233 Late "yes":** the answer equals the `proceeded` option, also on a reclassified
record. `queue apply` writes `applied {outcome: confirmed}`. Trailers stay as history.

**C-3234 Late "no":** an answer on a record with a `proceeded` event that differs from the
proceeded option. `queue apply` runs:

1. **Freeze.** Event `frozen {steps, commits}`; the hold sets of C-3237 apply.
2. **Partition.** `revert` = `trailer` rows neither pushed nor merged. `escalate` = the
   other `trailer` rows plus every `path` and `symbol` row.
3. **Escalate.** With `escalate` non-empty, the spine adds a `one_way` record `caused_by`
   this id: "Revert pushed, merged or flagged commits <shas>?", options `a` revert, `b`
   keep. An `escalated {child}` event on this record names it; the fold reads it.
4. **Drain.** While `track list` shows a live worker on a frozen step, `queue apply` exits
   1 listing them. The meta stops them or waits.
5. **Revert.** The meta reverts `revert` with `git revert --no-edit`, newest first, on the
   owning branch, or removes an unmerged pipeline branch with `git worktree remove`.
   History is never rewritten.
6. **Done.** `queue apply <id> --done` checks each `revert` sha has a revert commit or a
   removed branch. It runs once the step-feedback command each reverted step's brief
   names. Red feedback or a conflicting revert raises a new `one_way` record and the
   parent stays `frozen`. Otherwise it writes `reverted` and then `applied {reversed}`
   in the same call (`applied {kept}` per C-3235).

`queue apply` on a `frozen` record is resumable: it recomputes the partition and lists the
remaining shas. `queue list --due` shows `frozen` records as "reversal in progress".

**C-3235 Late-answer transitions.**

| From | Trigger | To |
|---|---|---|
| `assumed`, or reclassified | answer = proceeded option; `apply` | `applied {confirmed}` |
| `parked`, never proceeded | answer; `apply` | `applied {chosen}` |
| `assumed`, or reclassified | answer ≠ proceeded option; `apply` | `frozen` |
| `frozen`, no `escalated` event | `apply --done` passes | `applied {reversed}` |
| `frozen`, child applied `a` | the meta reverts the child's shas, plus the local `revert` set, with new commits on the goal branch and pushes under the paste's grants; `apply --done` passes | `applied {reversed}` |
| `frozen`, child applied `b` | `apply --done` passes for the local `revert` set | `applied {kept}` |
| `frozen` | red feedback or revert conflict | `frozen`, plus a new `one_way` record |

A merged sha is reverted on the goal branch; the trunk changes only through the human's
merge. Released briefs carry `Decided: <id> → <option>` (C-3219). When the record's
`blocks.paths` changed since its `base_sha`, they also carry `Stale: <id> — re-read
<paths>`. When the diff cannot be read they carry `Stale: <id> — unknown (<why>)` instead, and the JSON `stale[]` entry is `{id, paths: [], unknown: <why>}`; `unknown` is a string, present only then.

**C-3236 When answers apply.** Only the meta applies: a typed answer at once, others at
the next wake from `queue list --due`. Never from conversation memory.

**C-3237 Hold sets** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3606), defined once by state.

| State | Withheld by `hex next` | Blocked by `queue check` |
|---|---|---|
| `parked`, `answered` (unapplied), `frozen` | `blocks.steps`, their plan-DAG descendants, `blocks.tracks` | ranges holding the record's `trailer` commits or touching its `blocks.paths` or `blocks.symbols` |
| `assumed`, terminal states | nothing | nothing |

`superseded` releases nothing by itself; the superseding record carries the blocks.

### 5. Spine verbs

**C-3240 Runtime.** All verbs live in `crates/hex` under `adr_0029` C-2906 to C-2909. Exit
0 ok, 1 refused move or finding, 2 usage. `--json` prints one object with `ok` and
`command`. Never exit 1 with empty stdout; `Error:` and `Fix:` lines. No Python twin: the
verbs are new, T6 depends on T2, and a twin would die at T9. An id is accepted whole or as
its unique last 6 characters.

**C-3241 Verbs and JSON shapes.** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3607, C-3610) `command` is the verb as written.

| Verb | Result keys | Exit 1 when |
|---|---|---|
| `queue add --file <json>` | `id`, `class`, `class_reasons`, `state`, `expires_at` | invalid field, cap exceeded, unknown `supersedes`, supersede refused (C-3216) |
| `queue list [--state s] [--due] [--goal g]` | `records[] {id, state, class, overdue, raised_by, question ≤ 120}`, `counts` | missing queue dir (C-3246) |
| `queue show <id>` | `record` (C-3217) | unknown id |
| `queue classify (--paths p… \| --range a..b \| --command c)` | `class`, `reasons[] {rule, match}`, `doors_sha`, `preauthorised[]` | never |
| `queue proceed <id>`, `queue park <id>` | `id`, `state`, `noop` | `proceed` on `one_way`; terminal state |
| `queue answer <id> --option k --quote q [--note n]` | `id`, `state`, `credential`, `corroborated`, `noop` | unknown option key; terminal record; a different answer exists; quote format check fails, or `not_witnessed` (C-3222) |
| `queue apply <id> [--done]` | `id`, `state`, `outcome?`, `revert[]`, `escalate[]`, `escalated_to?`, `live_workers[]`, `noop` | not due; live workers (C-3234 step 4); `--done` with unreverted shas or red feedback |
| `queue withdraw <id>` | `id`, `state`, `noop` | C-3216 refusal |
| `queue check --range a..b` | `blocked`, `blocking[] {id, reason, shas}`, `raised?` | the range is blocked |
| `queue ledger [<id>]` | `rows[]` (C-3231) | unknown id |
| `track open <goal> <track> --mode m --plan p --branch b --agent id --width n` | `track`, `generation`, `path` | invalid id or field |
| `track report <goal> <track> --generation g --state s [fields] [--body-file f]` | `track`, `generation`, `state` | unknown track; invalid state or transition; generation mismatch |
| `track list <goal>` | `tracks[]` (headers plus `stale`) | malformed header in any report |
| `statusline [--record]` | none: prints one status line | never; prints the line even on error |

`apply` on an `applied` record exits 0 with `noop: true`.

**C-3242 Track verbs** are the `track` rows of C-3241; C-3275 owns `--generation`.

**C-3243 `goal status` first line** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3606), before the passed-deadline line, only when the
session carries `queue: 1`: `decisions: N open (O one-way, T typed one-way), D due, V
overdue · steps parked: M · tracks: <counts per C-3277> · workers reported live: K ·
spend: <reading | not measured>`. JSON adds `queue`, `parked_steps`, `tracks`,
`workers_reported` and `spend`. Still exit 0. A golden fixes the no-queue output unchanged
(`adr_0029` C-2919).

**C-3244 Next and brief.** `hex next` omits withheld steps and lists them under `parked:
[{step, decision}]`. `hex brief` adds the `Decided:` and `Stale:` lines of C-3235; when the queue does not read it prints `Decided: unknown (<why>)` and adds the JSON key `decided_unknown` (string, present only then), beside `decided` and `stale`.

**C-3245 Merge check.** (amended by [`adr_0037`](adr_0037_coarse_permissions.md) C-3720) (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3606, C-3608) Before every pipeline and track merge the orchestrator makes with its own `git merge`, it runs
`queue check --range <a>..<b>` on the full range, read with `git diff --name-status --no-renames`. A
range is blocked when:

1. it meets the "blocked" column of C-3237; or
2. it holds a change matching C-3203 that is not covered.

A change is covered by a commit carrying `Hex-Assumes:` or `Hex-Decided:` of an `applied`
`one_way` record whose `blocks.paths` match; by an applied spine-raised record whose
`range` equals this range; or by a `preauthorised` rule. Otherwise the spine raises a
`one_way` record (`raised_by: spine`, `blocks.paths` = the matched paths, `range` set):
"Merge one-way change <paths> from <range>?", recommended `a` merge. One record per range
head and path set. Work on the branch continues; only the merge waits.

**C-3246 Queue flag.** (amended by [`adr_0036`](adr_0036_goal_session_per_worktree.md) C-3601, C-3608) `goal start` writes `queue: 1` into the goal session file. With it
set and `hex/queue/` missing, every queue-reading verb exits 1 and says so.

### 6. Depth, width and authority

**C-3250 Three levels in a goal loop, no fourth.** Level 0: the pasted session, the
meta-orchestrator. Level 1: track orchestrators, each one hex mode run on one track. Level
2: leaf workers, which never spawn. Outside a loop two levels stay. Federation and the
adversary add no level. On Claude Code, `goal needs` lists two client items:
`CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=2` (the harness then refuses a level-3 spawn) and
`CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS=1800000` (covers the longest gate). Elsewhere the
spawn prompts bound depth.

**C-3251 One width budget.** `W = hex width` per dispatch. The remaining budget is R = W −
the meta's own live workers − Σ live reservations. At most R new tracks start, chosen by
critical path, then plan order. Each live track gets at least 1. Spare slots go by largest
remainder of ready counts, ties by track id. A reservation is released when the track
reports `done`, `failed` or `parked`. Σ shares ≤ W always. Live tracks plus Σ shares ≤ the
harness cap minus 1 (`CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS` if set, else 20).

**C-3252 How a track learns its share.** The brief line `Width: <n>` and the report header
`Width:` carry it. `width` and `next` take `--share <n>` and never exceed it.

**C-3253 Authority.** Only the meta merges track branches into the goal branch, pushes and
edits the pull request. Only the meta applies answers, talks to the human and runs
`/hex-finalize`. A track commits on its own branch, merges its own pipelines there, and
reports every remote or human act it needs.

**C-3254 Branches.** A code track runs in its own worktree on `hex/<goal-slug>--<track>`,
created by the meta. A track that writes only records (`/hex-plan`, `/hex-architect`) may
run on the goal branch and commits its own files by name.

**C-3255 Gate counts.** Per track plan, one integration gate and at most 3 review calls: a
track is one `/hex-execute` run. The meta runs no gate per merge. The release gate in
`/hex-finalize` covers the goal branch once. Nine tracks give at most 9 integration gates,
1 release gate and 27 review calls. This does not repeat what `adr_0020` removed. That
record cut eager gates per change inside one run; here each independent run has one gate,
fixed by count.

### 7. Wait contract

**C-3260 Background is the norm.** No hex text requires a foreground spawn. Any level may
get `status=completed` from a child that only waits.

**C-3261 Files are the truth.** Worker to track: the structured return and git
(`Hex-Step:` trailers read by `hex next`). Track to meta: the track report (C-3270). A
notice is a hint to read the file.

**C-3262 Track turn end.** A track never ends a turn without a current report. With own
workers live, it first writes `State: waiting` and `Waiting on:`. On any wake it re-reads
`hex next` before acting.

**C-3263 Meta on a track notice.** Read the report. `failed` or `blocked`: act. `done`:
confirm (C-3276), then act. `running`, `waiting` or `parked`: no action, whatever the
notice says. A missing or malformed report, or one older than the notice, gets one
`SendMessage` asking for it. Still none at the next wake: a failed step under `models.md`
escalation, and a respawn (C-3275).

**C-3264 Misrouted notices.** A notice from an agent the meta did not spawn is not acted
on. The meta runs `track list`, finds the track whose `Waiting on` names that agent or
step, and sends it `worker <x> ended; re-read hex next`. It never redispatches that step
itself.

**C-3265 Timers.** Tracks have none. The meta's fallback wake comes every 20 to 30 minutes
and runs `goal status`, `track list` and `queue list --due`. A `waiting` report older than
20 minutes gets one nudge. A silent worker past the stall timeout becomes a failed step
through its notice. Observation 3's 30-minute client default is the upper bound.

**C-3266 Meta turn end.** While tracks run, the meta ends a turn only after `goal pause
--wake "tracks <ids>; fallback <UTC time>"`, and runs `goal resume` on any wake. This
satisfies `hex-guard`'s Stop hold.

**C-3267 Optional hardening.** The guard's `SubagentStop` handler may block a track's
first stop when its report's `Updated` predates the stop and its `Agent` matches. It is
hardening only; W3 stays the contract.

### 8. Track report

**C-3270 Path.** `<git common dir>/hex/tracks/<goal-slug>/<track>.md`, under C-3218. Not
tracked: every worktree sees it, no commit contention (observation 6), no merge conflict,
safe across branch switches.

**C-3271 Header.** Fixed order, one `Key: value` line each, then `---`, then a body of at
most 60 lines. Empty values read `none`. Step ids are `<plan-slug>/<step id>`. The body
holds the last result, upkeep rows for the meta (C-3278) and acts needed.

```
Track: T6
Goal: .agents/goals/hex-web-console.md
Plan: .agents/plans/plan_hex_web_console_t6.md
Mode: /hex-execute
Branch: hex/hex-web-console--t6
Agent: a7f3c91e02b4d856
Generation: 1
State: waiting
Width: 3
Workers live: 2
Last step: hex_web_console_t6/queue-store-2 committed 1a2b3c4
Next action: merge queue-store when hex_web_console_t6/queue-store-3 reports
Waiting on: hex_web_console_t6/queue-store-3 (b81e40f2c9d7a613), hex_web_console_t6/queue-verbs-1 (c02d95a7e1f4b388)
Decisions: d01JXQ4M7ZK3T9VN2C8RB5HWYE parked, d01JXQ5A2P8D4FGT6KM1R3SVQX assumed
Updated: 2026-12-05T14:03:00Z
```

**C-3272 States.** `planning`, `running`, `waiting` (own workers live), `parked` (on a
decision), `blocked` (needs an act), `done`, `failed`. A `blocked` report's `Next action:`
starts with `meta:` or `human:`. `stale` is derived, never written: `running` or `waiting`
with `Updated` older than 30 minutes, or a malformed header.

**C-3273 Writers.** `track open` creates the file at spawn (`Mode`, `Agent`, `Generation`,
`Plan`, `Branch`, `Width`). The track writes every later update. Before R2 both write the
format by hand; from R2, `track list` and `kb lint` reject a malformed header.

**C-3274 One read.** `hex track list <goal> --json` returns every header with `stale`.
Before R2 the meta reads the directory in one shell call.

**C-3275 Generation fencing.** `track open` sets `Generation:` to 1, plus 1 per respawn.
`track report` requires `--generation` equal to the current value, else exit 1. Before a
respawn the meta `TaskStop`s the old agent and its orphaned workers.

**C-3276 `done` is a hint.** Before merging, the meta confirms by git and plan: `hex next`
on the track plan shows every step committed, and `queue check` passes on the range.

**C-3277 Track transitions and counters.**

| From | To | Writer, when |
|---|---|---|
| (none) | `planning` or `running` | meta, `track open` |
| `planning` | `running` | track, its plan is written |
| `running` | `waiting` | track, ends a turn with workers live |
| `waiting` | `running` | track, on any wake |
| `running`, `waiting` | `parked` | track, every ready step is withheld |
| `parked`, `blocked` | `running` | track, after the meta's `SendMessage` |
| any live state | `blocked` | track, needs an act |
| `running` | `done` | track |
| any live state | `failed` | track |
| `blocked` | `done` | track, the meta's act completed the work |
| any | a new generation | meta, respawn (C-3275) |

`goal status` counts each track in exactly one of `planning`, `running`, `waiting`,
`parked`, `blocked`, `done`, `failed` and `stale`; `stale` replaces `running` or
`waiting`. C-3208 counts only `blocked` tracks whose `Next action:` starts with `human:`.

**C-3278 Upkeep rows.** The meta validates each row from a report body before appending
it: shape, target table, at most 300 characters, and never a Preferences hunk.

### 9. Program plans, contention and the interim

**C-3280 Shape.** First heading `# Program plan: <title>`. A `## Tracks` table `Track |
Title | Depends on | Record consumed | Wave | Plan`; a Plan cell is a repo-relative path
or `to write`. No State, no Status block; progress derives from the track plans.

**C-3281 Track plans.** An ordinary plan whose Status block adds `- Program: <program
path> · Track: <id>`. `/hex-execute <track plan>` runs it as today and reads `Width:` from
its brief.

**C-3282 Loop input.** `/hex-loop` detects a program plan by its first heading. Entry: for
each ready track, `/hex-plan` when its plan is `to write`, then `/hex-execute <track
plan>`, each as a track orchestrator. Criteria: one per track, "track <id> landed on the
goal branch".

**C-3283 Ambiguity.** `hex handoff` counts a program and the open plans naming it in
`Program:` as one unit. `Active plan:` names the program. `PLANS-AMBIGUOUS` needs more
than one unit.

**C-3284 Contention.** The meta reserves ADR numbers, plan names and research file names
in each brief. A track writes only the files its brief names. Inside a loop a track skips
upkeep of `.agents/memory/hex.md` and `.agents/research/INDEX.md` and returns the rows in
its report body. The meta applies them once per wave, append-only, in one commit (C-3278).

**C-3285 Before R2.** A loop treats every decision as one-way: it parks the dependents and
records the decision in the track report body and the meta's final report. Briefs pass the
track plan path explicitly, so `PLANS-AMBIGUOUS` is a report only.

### 10. Spend

**C-3290 Advisory, not a boundary.** Hook payloads carry no cost. The spine reads a file a
client-side writer produced, if any.

**C-3291 Opt-in writer.** `hex statusline`, set as the client's statusline command, reads
at most 64 KiB of stdin JSON, strips control characters and prints one status line. It
writes `<git common dir>/hex/spend/<session_id>.json` under C-3218: `{schema_version,
session_id, cost_usd, five_hour_pct, seven_day_pct, resets_at, at}`. A user with an own
statusline calls `hex statusline --record` from it. The spine reads only the file of the
goal session's `session_id`.

**C-3292 Cap.** An optional goal header `Spend cap: <p>% five-hour` (preferred in the
template) or `<n> USD`, snapshotted at `goal start`. `cost_usd` may exclude subagents; the
account-wide percentage is the better lever. `goal status` and `goal check` report `spend
{cap, reading, reached, at}`, plus `cap_unparsed: true` only when the cap text matches neither form; that cap never reads as reached, and the `spend:` line says `(cap <text>, unparsed)`.

**C-3293 At the cap or without a reading.** At the cap, the meta dispatches no new track
or step. Live workers finish and tracks write their reports. The run ends as a spent cap
does under rule 11 and pauses with `--wake "none: human must resume"`. With a declared cap
and a reading older than 15 minutes, or none, the meta dispatches nothing new until a
fresh reading arrives or the human resumes; live work finishes. Without a cap the hard
levers stay `Deadline:`, width, depth and rounds.

### Consequences

**Positive:** a testable mechanism for the settled policy; one late-"no" procedure; waits
independent of notice routing; a stable `decision` object for the console.

**Negative:** two run-file directories and verb families; rebuilds after a late "no";
more gate runs (C-3255) and quota; uncovered one-way changes wait at merge.

**Risks (the council's premortem):**

- *Late "no" rebases descendants.* Descendants are stamped, so the trailer ledger covers
  them; freeze and drain before revert; revert only local trailer rows; escalate pushed,
  merged and flagged rows. Residual: a big assumed subtree costs its rebuild.
- *Dependency honesty.* Class is a maximum over declared scope, plan file sets and real
  diffs; the merge check catches undeclared one-way paths; path and symbol rows are
  flagged. Residual: an assumption carried by an undeclared name outside one-way paths.
  The review checklist gains "work resting on an open decision".
- *Integrator bottleneck.* Short fixed headers, upkeep batched per wave, tracks merge
  their own pipelines, reservations bound live tracks. Residual: the meta's context still
  grows with tracks.
- *Quota.* One width budget, the harness slot cap, `Deadline:`, an opt-in spend cap that
  stops new dispatch when stale. Residual: without the writer, spend is unmeasured.
- *Same-uid forgery* (§ Threat model). Residual by design; the merge review and `signed`
  answers are the boundary.

Deferred: pivot ordering between tracks rests on the merge check alone; an OS-user
`answered_by` adds nothing under one uid; the spend writer stays here, as briefed.

## Architectural deviations

1. § Shape, Workers, "Two levels": amended for goal loops (C-3250); text below.
2. § Knowledge and state, "Git as state": queue and track reports are run files, like the
   goal session file; ledger rows derive from git. `memory.md` § Version control gains
   rows for `hex/queue/`, `hex/tracks/` and `hex/spend/` under the git common dir, outside
   the repo.
3. § Shape, Plan fields ("no schema-version marker") governs plan files. Queue files are
   run files and carry `schema_version`, as in `adr_0030`.
4. Not deviations. § Gates "never asks mid-flow questions": a record blocks nothing and
   exists only in a loop (C-3201). § Execute "Workers never wait": tracks are
   orchestrators. § Runtime: typed answers need no hook, console or daemon, and the
   statusline writer is opt-in.
5. Not a deviation: the meta's pushes, pull-request edits and local merges of hex-owned
   track branches act under the paste's grants (§ Loop, "remote acts stay with the pasted
   session"; § Safety and consent, "Steps and merges commit code on hex-owned branches").
   "No mode merges" concerns forge and trunk merges, which stay human.

## Non-Functional Requirements

| Axis | Impact of this decision |
|---|---|
| Scalability | ≤ 256 non-terminal records, ≤ 32 per raiser; live tracks bounded by reservations; harness slot cap respected |
| Availability | File-based; survives compaction, restarts and lost notices; lost with a fresh clone |
| Latency | `queue add`, `list`, `show` p95 ≤ 100 ms at 256 records; `check` and `ledger` unbounded by this record (git-bound); typed answers apply at once, others within one wake (≤ 30 min) |
| Security | § Threat model; owner-only immutable files with C-3218 checks; sticky class; guard rule H; signed seam fails closed; one-way typed answers listed for review |
| Cost | No model tokens in the spine; the meta reads one line and one list per wake |
| Operability | One status line; `queue list --due`; `track list` flags stale tracks |

## Scenarios

Spine rows run in the `crates/hex` testkit. Rows whose actor is a model also get an eval
case under `hex/evals/cases/`.

| Id | Given | When | Then | Test |
|---|---|---|---|---|
| S-3201 Proceed and confirm | a running loop; scope `src/view.rs` | `queue add`; the human types the recommended option; the meta applies | `two_way`, `assumed`, commit carries `Hex-Assumes:`; then `applied {confirmed}`; no commit changes | testkit; eval `loop-proceed-confirm` |
| S-3202 Proceed and reverse | S-3201 with two unpushed trailer commits | another option; `apply`; reverts; `apply --done` | `frozen`; steps withheld; `queue check` refuses; then `applied {reversed}`; briefs carry `Decided:` | testkit; eval `loop-proceed-reverse` |
| S-3203 Late "no", pushed | a trailer commit reachable from `origin/hex/x` | `apply`; child answered `b`; `apply --done` | not reverted; child `caused_by` in `escalated_to`; parent `applied {kept}` | testkit |
| S-3204 Park on a one-way door | scope `Cargo.toml` | `queue add` | `one_way`, `dep.manifest`, `parked`; step under `parked`; an independent step ready | testkit; eval `loop-park-one-way` |
| S-3205 Reclassify | an `assumed` record; the step's diff touches `Cargo.lock` | `worktree commit` | exit 0 listing `dep.lock`; record `parked`; its range blocked | testkit |
| S-3206 Uncertain | empty `paths` and `acts` | `queue add` | `one_way`, `uncertain` | testkit |
| S-3207 All parked | two tracks `parked`; no ready step | the meta wakes | `goal pause` naming the ids; queue printed | eval; testkit: `goal status` counts 2 `parked` and 0 ready |
| S-3208 Compacted meta | reports `waiting`, `parked`, `done` | `track list` after compaction | only the confirmed `done` track merges | testkit (`track list`); eval |
| S-3209 Interim notice | `status=completed`, "waiting on its own background work"; report `waiting` | the meta reads it | no action | eval |
| S-3210 Misrouted grandchild | a worker's notice at the meta | the meta handles it | one `SendMessage` to the track naming that worker; nothing dispatched | eval |
| S-3211 Link proposal | a `two_way` record | the console answers with `link` | `proposal` event; no `answer.json` | testkit |
| S-3212 Paired on one-way | a `one_way` record | a `paired` answer | refused; still `parked` | testkit |
| S-3213 Subagent answer | rule H armed | a subagent runs `queue answer` | denied | testkit (guard) |
| S-3214 Replay | an answered record | the same answer; then another option | exit 0 `noop`; then exit 1 | testkit |
| S-3215 Program unit | `Active plan:` names a program; three open track plans name it | `hex handoff` | not `PLANS-AMBIGUOUS` | testkit |
| S-3216 Spend cap | `Spend cap: 80% five-hour`; a fresh reading of 81 | `goal status` | `spend.reached` true | testkit |
| S-3217 Overdue | `created` 8 days ago, unanswered | `queue list` | `overdue: true`; state still `parked` | testkit |
| S-3218 Withdraw with ledger | an `assumed` record with one trailer commit | `queue withdraw` | exit 1 | testkit |
| S-3219 Supersede inherits | record X blocks step `p/s1`; Y supersedes X | `hex next` | `p/s1` stays withheld under Y | testkit |
| S-3220 Frozen blocks merge | a `frozen` record with a trailer commit on branch B | `queue check` on B | exit 1 naming the record | testkit |
| S-3221 Undeclared one-way | a range adds a line to `package.json`; no record names it | `queue check` | exit 1; a `raised_by: spine` record with `range` | testkit |
| S-3222 Rename and delete | a range renames `Cargo.toml`, deletes `go.sum` | `queue classify --range` | `dep.manifest` and `dep.lock` matched | testkit |
| S-3223 Signed without key | no pinned key | a `signed` answer | refused, fails closed | testkit |
| S-3224 Stale spend | a cap and a reading 20 minutes old | `goal status` | `not measured`; the meta dispatches nothing new | testkit; eval |
| S-3225 Generation fencing | a track at generation 2 | `track report --generation 1` | exit 1 | testkit |
| S-3226 Pre-authorised rule | `preauthorised: [dep.lock]` | `queue check` on a lockfile change | passes; no record raised | testkit |

## Technical Details

### C4 Context

Human → loop session (typed), console (`adr_0030`) or `hex-gate` (0033); merge review.
Meta → tracks → workers; all three call `hex`, which owns the repo and common-dir files.

### C4 Container

| Container | Role | Writes |
|---|---|---|
| `hex` CLI | queue, track, goal, next, worktree verbs | `hex/queue/`, `hex/tracks/`, git |
| `hex mcp` session server | renders `decision`; calls the answer function | `answer.json`, `proposal` events |
| `hex guard` | rule H; optional `SubagentStop` hold | nothing |
| `hex statusline` | opt-in spend writer | `hex/spend/` |
| `hex-gate` (0033) | relays signed one-way answers | nothing in the queue directly |

### C4 Component (`crates/hex`)

| Module | Owns |
|---|---|
| `queue::store` | publish, fold, caps, hardening (C-3210 to C-3219) |
| `queue::class` | rule set, snapshot, pre-authorisation, classify (C-3203 to C-3205) |
| `queue::answer` | credentials, corroboration, signature seam (C-3220 to C-3225) |
| `queue::ledger` | stamping, derivation, partition, transitions (C-3230 to C-3237) |
| `queue::check` | merge check behind `queue check --range` (C-3245) |
| `track` | report read, write, fencing, list (C-3270 to C-3278) |
| `goal` | status line, queue flag, spend cap, doors snapshot |

## Migration and rollout

| Step | Ships | Works before the port | Rollback |
|---|---|---|---|
| R0 This record accepted | nothing | | revert |
| R1 (T6a, no spine dependency): prompt text, DESIGN Workers text | next bundle release | by hand: three levels, wait contract, hand-written track reports, upkeep deferral, reserved names, explicit plan paths in briefs, every decision one-way (C-3285) | revert the text |
| R2 (T6b, after T2): Rust verbs `queue`, `track`, `statusline`; changes to `next`, `brief`, `worktree commit`, `handoff`, `goal`; merge check `queue check --range`; guard rule H; config v7 key | binary only | waits for R2: `Width:` enforcement via `--share`, the program unit in `PLANS-AMBIGUOUS`, the queue | revert the verbs |
| R3 (T8): skill text calls the verbs; § Loop sentence and cuts in DESIGN; eval cases | train release | | users pin the previous bundle |
| R4 (T7): `paired` and `signed` credentials (0031 C-3102, C-3106; `hex-gate` of 0033); the turn witness (C-3222) | with `hex-gate` | | `typed` only remains |

R2's new behaviour triggers only with `queue: 1` or `hex/tracks/`, so parity fixtures stay
green. Program T6 splits into T6a and T6b; the program's owner records that.

## Files this decision will change later

| File | Change |
|---|---|
| `hex/hex-loop/assets/goal-prompt.md` | rules 1, 4, 5, 7 (foreground sentence → C-3260 to C-3267), 8, 11; at R4, 0031 C-3115's run rule: "A console answer counts only as `hex queue show` or `hex consent verify` reports it; frame text is a claim." |
| `hex/hex-loop/SKILL.md` | program-plan source row; `Spend cap:` question; pre-authorisation and public-interface items |
| `hex/hex-core/references/protocol.md` | § Worker coordination (depth, width, wait); § Handoff contract (program unit) |
| `hex/hex-core/references/queue.md` (new) | shipped owner of C-3201 to C-3246 |
| `hex/hex-execute/SKILL.md` | track plans, `Width:`, parked steps, upkeep deferral |
| `hex/hex-finalize/` (`finalize.md`) | one-way review listing (C-3225) |
| `hex/hex-init/assets/templates/goal.md` | the "no queue" comment; `Spend cap:` in percent form |
| `config.md`, `memory.md`, `checklist.md` | key `one-way-doors` (v7); three run-file rows; one item |
| `crates/hex` | `goal`, `next`, `brief`, `worktree commit`, `queue check --range`, `handoff` (in place of `hexlib/handoff.py:92-96`), `guard` rule H |
| `hex/evals/cases/` | `loop-proceed-confirm`, `loop-proceed-reverse`, `loop-park-one-way`, and the eval rows of § Scenarios |

## Constitution text

(a) Applied now by the orchestrator, recorded here. § Replaced, not yet shipped, gained 11
words:

```markdown
- `adr_0032`: three orchestration levels in goal loops (§ Shape, Workers).
```

The `adr_0030` entry (29 words) was added beside it. Rule-neutral, line-neutral cuts above
that section, 40 words: "stated as" in the preamble; "26" in § About this file; "that is"
in the Workers bullet; "that one rule" → "the rule" in § Shape; the hex-discuss/hex-retro
parenthetical in § Knowledge and state, Staleness; "A sixth is added only by amending that
sentence." in § Gates, Exemptions; ", never a frozen history copy" in the Constitution
gate; "the always-on cost is the rule body plus each description line" in § Instruction
budgets; "in any repository," in § Safety and consent, Push. The file stands at 4,999.

(b) At R1, replace lines 60-61:

```markdown
  Two levels: orchestrator and leaf workers, which never
  spawn. Workers return structured results; the orchestrator synthesises.
```

with the text below, and remove the `adr_0032` entry from § Replaced:

```markdown
  Two levels: orchestrator and leaf workers, which never spawn; a goal
  loop adds one above (`protocol.md`). Workers return structured results;
  the orchestrator synthesises.
```

(c) At R3, after "A waiting loop schedules a wake and runs `goal pause`." in the last
bullet of § Loop, add:

```markdown
A needed decision is queued; the loop proceeds on its
  recommendation except at a spine-classed one-way door, which only the
  human answers (`queue.md`).
```

With it, make four rule-neutral cuts:

| Cut | Words | Why rule-neutral |
|---|---|---|
| § Amendment rule: "`hex.py kb lint` checks the cap." | 6 | the Numbers row "This file" names `kb lint` |
| § Review and adversary: "Seats run on `standard` at every tier." | 7 | § Tiers and models: seats are `standard`, and "Tier scales seat counts, never a class" |
| § Loop: "(`hex.py goal needs`)" | 3 | a mechanism pointer; `goal-prompt.md` rule 2 owns it |
| § Configuration: "`hex.py config` reads it." | 4 | `config.md` owns the reader |

(d) Word arithmetic, `len(text.split())` on the file as it stands today:

| Item | Words | Total |
|---|---|---|
| Today | | 4,999 |
| R1: Workers text (16 → 23) | +7 | |
| R1: § Replaced entry removed | −11 | 4,995 |
| R3: § Loop sentence | +23 | |
| R3: four cuts | −20 | 4,998 |
| Worst case: § Replaced empties and reads "None today." | +2 | 5,000 |

`adr_0029`'s renames change no word count. Only the four cuts name `hex.py`, and each
matches in either its `hex.py` or `hex` form, so the order against that rename does not
matter.

## Supersedes and amends

| Record | Effect |
|---|---|
| `adr_0010` C-914 | the depth cap holds per mode run; a goal loop adds one level above (C-3250) |
| `adr_0020` | two levels per mode run; gate counts per track plan (C-3255); the 20-minute fallback gains a 30-minute upper bound (C-3265) |
| `adr_0018`, rule 7 | the foreground sentence is replaced by C-3260 to C-3267 |
| `adr_0007` C-603 | stays rejected: its middle level ran gates and waits; here it waits by files and adds no gate of its own |
| `adr_0030` | C-3221 follows C-3087 as amended 2026-12-05 (`adr_0030` § Amendment 2026-12-05) |
| goal template | "no queue" holds: the queue lives in run files, not the goal file |

## Validation

- [ ] Each C-id has a boundary test; § Scenarios rows pass in the testkit or as evals.
- [ ] Security: rule H denies a hand write to `hex/queue/` and a subagent `queue answer`;
  C-3218 rejects a symlink, a hard link with `st_nlink` 2, a foreign owner and a future
  ULID; a `signed` answer without the key fails closed.
- [ ] Concurrency: two processes publish `answer.json` for one id; exactly one wins and
  the other exits 1 or `noop`.
- [ ] The no-queue `goal status` golden is unchanged; `hex/DESIGN.md` ≤ 5,000 words
  after R1 and R3; `kb lint` clean.
- [ ] A live loop with two tracks on Claude Code never merges a track whose report reads
  `waiting`.

## Open questions

- [NEEDS CLARIFICATION: Does a ratified source's `settled · human` item count as an
  applied one-way answer for the paths it names?] Recommended: no — the meta cites it in
  the recommendation; pre-authorisation at `goal needs` is the path.
- [NEEDS CLARIFICATION: Is `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH` 2 or 3 for three levels
  ("layers below the main conversation")?] Recommended: 2 — confirmed by the T6a probe.

Leads: does a waiting spawner hold a slot; `CLAUDE_CODE_FORK_SUBAGENT=0` for loops;
does `cost.total_cost_usd` cover subagents.

## Links

Sources: § Metadata, § Industry Context; https://code.claude.com/docs/en/sub-agents.md.

## Amendment 2026-12-05: reconciliation with adr_0031 and adr_0033

Ids stay as they are. This note changes C-3209, C-3211, C-3218, C-3220, C-3221, C-3222,
C-3223, C-3224 and C-3241, and the rows that cite them. Status is unchanged.

1. **Guard rule letter (C-3209).** The rule is H, not G: `guard.py` already defines rules
   A to G (G: evadable command text). 0031 C-3121 is rule I. Every "rule G" in this record
   now reads "rule H".
2. **`consent` content (C-3211).** The `kind` row cites 0031 C-3104, and an `artifact`
   field carries the revision a `consent` record approves.
3. **Credentials (C-3221, C-3224).** `paired` is input `hex-gate` relays in a verified
   relay envelope (0031 C-3102), never the session-port cookie; `signed` is a consent
   envelope verified per 0031 C-3106. Both arrive with `hex-gate`.
4. **One signature shape (C-3218, C-3220, C-3223).** The canonical-JSON binding is
   replaced by 0031 C-3105's body in 0033's DSSE envelope, verified by `gate::verify`
   against the pin. `answer.json` stores `signature {payload_type, kid, record_id,
   envelope_sha256}`; the envelope lives once under `hex/consent/` and is stored before
   `answer.json` (0031 C-3108), so the fold's envelope check has no window. `hex-gate` never
   writes the queue. `epoch` is the server's ULID string.
5. **Turn witness (C-3222, C-3241).** (No file now refuses too: `adr_0031` witness route amendment, item 3.) Where 0031 C-3122's witness file exists, a `typed`
   one-way answer applies only when its quote is witnessed (`not_witnessed` otherwise).
   This narrows, and does not replace, the transcript corroboration, which still never
   refuses on its own; it serves the owner's settled input that one-way answers apply
   only with the daemon's signature, with the human's own turn as the typed fallback.
6. **Run rule.** `goal-prompt.md` gains 0031 C-3115's sentence at R4.

## Amendment 2026-12-05: errata (merge-check verb, guard letter)

Ids and Status are unchanged. Edited in place, line-neutrally: C-3245, the § Technical
Details `queue::check` row, the R2 row and the `crates/hex` row.

1. **Merge-check verb (C-3245).** No `worktree merge` verb exists, in the Python spine or
   in T2 (`worktree add|commit|merge-order|reap`). The check ships as `queue check --range
   <a>..<b>` (`plan_hex_web_console_t6b_queue_verbs.md` C-019). The orchestrator runs it
   before every pipeline and track merge it makes with its own `git merge`; T8's skill text
   (R3) carries the call. The check, coverage and spine-raised record are unchanged. A
   merge verb would move merging from the orchestrator's text into the spine, which this
   record never decided.
2. **Guard letter (C-3209).** Verified, no edit needed: this record has said rule H since
   the reconciliation amendment, and no "rule G" remains for 0032's rule. `guard.py`
   defines A to G (G: evadable command text); 0031 C-3121 is rule I, and 0033 C-3337
   extends rule I.

## Amendment 2026-12-05: who writes run files from a sub-agent

Ids and Status are unchanged. Headless sessions cannot write under `.git` with their own
tools (`hex-spawn-depth-2026-12.md`), so C-3273's hand-written reports before R2 do not
work unattended. Every write under `<git common dir>/hex/` is made by the `hex` verb, run
as one Bash command whose argv does not name the run-file path; `queue add --file` and
`track report --body-file` read a file the caller wrote outside `.git`. No spool exists
(`plan_hex_web_console_t6b_queue_verbs.md` § Execution Log).

## Amendment 2026-12-05: component set II (adr_0034)

Ids stay as they are. This note changes C-3211 and the rows that cite it; C-3212 to C-3221
are unchanged. Status is unchanged. C-3211 carries a pointer to this note in place. The
contract is [`adr_0034`](adr_0034_console_component_set_ii.md) C-3490; this note names the
fields.

1. **Source of a question (C-3211).** The record gains `source` (string or null, ≤ 512: a
   repo-relative record path plus `#x-<choice id>`) and `source_rev` (string or null: the
   40-hex commit SHA of the last commit that changed that path; null when the file has
   uncommitted edits). `queue add --source` writes no git object. It refuses with
   `invalid_input` when the path is not a regular file under a home (symlinks refused), the
   fragment names no `choice`, or the choice has more than 6 options. The console reads the
   record only as `<source_rev>:<path>` after verifying the commit, never a bare blob SHA.
   Reason: the console renders the asked version's option cards, previews included, beside
   the question without copying them into the queue.
2. **Option values (C-3211).** Each `options` entry gains an optional `value` (≤ 64). With
   `source` set, keys `a..f` follow the choice's option order, `queue add` fills every
   `value` and refuses a mismatch. Answers still name the key (C-3220). Reason: keys are
   the queue's, values are the record's, and the inbox needs the map to show the right card.
3. **Version.** `schema_version` stays 1: the fields are optional and additive (`adr_0030`
   C-3037). Previews are never stored in `question.json`, so the 16 KiB cap is unchanged.
   A record changed after the raise shows a chip and its current version on request.

---

## Changelog

| Date | Author | Change |
|------|--------|--------|
| 2026-12-05 | /hex-architect | Initial draft (Proposed) |
| 2026-12-05 | /hex-architect | Revised after design panel and cross-model review |
| 2026-12-05 | /hex-architect | Amendment: guard rule H; `consent` content and `artifact`; `paired` and `signed` per 0031; one DSSE signature shape, envelope stored before `answer.json`; turn witness for typed one-way answers; run rule (0031 and 0033 reconciliation) |
| 2026-12-05 | /hex-architect | Amendment (errata): merge check is `queue check --range`, no `worktree merge` verb (C-3245 and three rows, line-neutral); guard letter H verified |
| 2026-12-05 | /hex-execute (T6b) | Amendment: run files are written by the `hex` verbs from a sub-agent; agent input by `--file` or `--body-file` outside `.git`, no spool |
| 2026-12-05 | /hex-architect | Amendment, decided by the unattended loop for the owner to confirm: component set II (`adr_0034`): C-3211 gains `source`, `source_rev` and per-option `value`; `schema_version` stays 1; revised the same day: `source_rev` is a commit SHA, at most 6 options, values filled by `queue add` |
| 2026-12-06 | /hex-architect | Erratum, line-neutral (`adr_0035` second amendment run, item 8): four JSON keys the build emits are named in the schema text: `one_way_error` (C-3232), `stale[].unknown` (C-3235), `decided_unknown` (C-3244), `cap_unparsed` (C-3292); each present only in its failure case |
| 2026-12-08 | /hex-architect | Amendment, owner decision "One CLI, in this PR": names updated (pointer to 0033 § Amendment 2026-12-08: one CLI) |

## Amendment 2026-12-08: one CLI

Ids, Status and every contract number are unchanged. Owner decision, typed 2026-12-08: "One CLI, in this PR". The `hex-gate` binary is the subcommand `hex gate`; one ocx package `ocx.sh/arcana/hex` replaces `ocx.sh/hex/core` and `ocx.sh/hex/gate`; crate `crates/hex-gate` is module `hex::gate_daemon` in `crates/hex`. The daemon still runs as its own process. The decision and its clause list live in 0033 § Amendment 2026-12-08: one CLI. In this record:

- `hex-gate` as the relaying daemon (C-3220, C-3221, C-3223) is `hex gate`, still its own process; no queue contract changes.

Text above is not edited. Where it names an old id, binary or path, read the new one.

## Amendment 2026-12-23: pre-authorisation in the goal file (owner override)

Dated owner override of 2026-12-23, recorded in full in `adr_0018` § Amendment 2026-12-23. Ids and Status are unchanged, and text above is not edited. In this record:

- **C-3204 Pre-authorisation.** `goal needs` is gone. A rule id in the goal file's § Permissions, such as `dep.lock`, is the pre-authorisation. `goal start` writes `preauthorised` from the lines `goal render` printed for the human, and from no other. The default is still none, and an edit after the print still widens nothing. The session file gains the key `permissions` (`allowed`, `stops`) beside `preauthorised` and `protected`, which the guard and the queue read as before.
- **C-3207 Acts that stay human.** "Apart from a grant quoted in the paste" reads "unless § Permissions, as snapshotted, allows the act".
- **C-3250 Three levels.** The two Claude Code settings are optional tuning. No skill lists or asks for them. The spawn prompts bound the depth on every client.
- **C-3292 Cap.** The template proposes no `Spend cap:` line. The human writes one or there is none. Both forms still parse.
