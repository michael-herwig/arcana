# ADR: Where a goal session is stored, so that each worktree can run its own goal loop

## Metadata

**Status:** Accepted
**Status note:** Decided by the unattended goal loop `.agents/goals/retro-2026-12-31.md` on finding P-2; the owner accepted it by merging pull request 35 on 2027-01-02. A cross-model review ran on 2027-01-01; its 7 findings changed C-3603 to C-3605 and C-3608 to C-3611 and added C-3613 to C-3616.
**Date:** 2027-01-01
**Deciders:** /hex-architect in the unattended loop run
**Tier:** high
**Conventions:** follows
**Domain Tags:** infrastructure | api | security
**Related:** [adr_0032](adr_0032_loop_autonomy.md) · [adr_0031](adr_0031_attested_consent.md) · [adr_0029](adr_0029_rust_spine_runtime_floor.md) · [retro report, P-2](../retro/reports/2026-12-31.md)
**Supersedes:** none in whole; amends `adr_0032` C-3209, C-3222, C-3223, C-3237, C-3241, C-3243, C-3245 and C-3246
**Superseded By:** N/A

One-way door: low

## Context

`hex goal start` refuses with "a live goal loop already runs <other goal
file>" in a worktree that runs no loop (retro report 2026-12-31, P-2). The
cause is one file for the whole repository,
`<git common dir>/hex/goal-session.json`
(`crates/hex/src/goal/session.rs`, `session_path`). The owner wants one goal
loop per worktree.

Facts that bind the design:

- A loop spans several worktrees. The meta works in one, each track in
  another on `hex/<goal-slug>--<track>`, each pipeline in a third.
- The guard reads the file through the common dir and keeps it only when its
  `session_id` equals the client's (`guard/locks.rs`, `goal`). Rule H reads
  the same file without that test (`guard/queue.rs`, `held`).
- `queue::session::read(common_dir)` has nine callers outside the guard:
  queue verbs, the classifier, the commit check, the answer function and the
  consent check. None of them knows which loop it serves.
- Every queue record names its `goal`. Track reports are stored by goal slug,
  spend readings and turn witnesses by client session id, printed
  permissions by goal file.
- `worktree add` writes the absolute plan path to `hex-plan` in the git
  directory of each pipeline worktree (`worktree/planfile.rs`).
- Measured with git 2.43.0: `git worktree remove` and `prune` delete extra
  files in a worktree's git directory; `move` keeps them.
- Today a done session still gives doors, pre-authorised rules and goal to new
  records: only rule H tests the state. C-3201 grants that to a live one only.

## Decision Drivers

- The guard never loses its own loop, from any worktree or directory of the repository.
- One live loop per worktree; a second one in the same worktree stays refused.
- A loop that runs during the upgrade goes on, and one loop alone behaves as before.
- One loop's decisions never hold, pass or answer another loop's work.
- Small change: use data that exists, add no registry and no clean-up job.

## Considered Options

::::choice[Where does a goal session live, and how is it found?]{#decision}

:::option[Own git directory, found by a resolver]{#o1 value=o1 recommended=true effort=M door=two-way}
Each worktree keeps its own file and one resolver reads all, because this keeps the main checkout's path and lets git clean up.

- Effect: each worktree can run a loop; the main checkout sees no change.
- Pro: one file per worktree makes the rule structural, and git deletes the file with the worktree.
- Con: a reader in a track or pipeline worktree needs the resolver.
- Cost: one resolver of about 120 lines and edits at the call sites.

```tree
.git/
  hex/
    goal-session.json
    queue/
  worktrees/
    feature-b/
      hex-plan
      hex/
        goal-session.json
```
:::

:::option[Own git directory, no resolver]{#o2 value=o2 effort=S door=two-way}
Each reader looks only in the git directory of its own worktree.

- Effect: each worktree can run a loop, and tracks run without one.
- Pro: one changed line.
- Con: the guard, the classifier and the trailers lose the loop in every track and pipeline worktree.
- Cost: an hour, and a hole in the guard.

```tree
.git/
  worktrees/
    feature-b/
      hex/
        goal-session.json
```
:::

:::option[One common directory, one file per goal]{#o3 value=o3 effort=L door=one-way}
All sessions live in the common directory under their goal slug, with the worktree as a new field.

- Effect: each worktree can run a loop; every session file moves.
- Pro: a reader that knows the goal opens one file.
- Con: a second record of the worktree that can go stale, a migration for every loop, and an older guard that sees none of them.
- Cost: option o1 plus a migration, a clean-up and new fixtures.

```tree
.git/
  hex/
    goals/
      goal-a.json
      goal-b.json
```
:::

:::option[One common directory, one file per client session]{#o4 value=o4 effort=L door=one-way}
All sessions live in the common directory under the id of their client session.

- Effect: each client session can run a loop; every session file moves.
- Pro: the guard opens one file by name.
- Con: a rebind renames the file, a client id may not be a file name, and a reader without an id still needs a resolver.
- Cost: option o1 plus a migration, a clean-up and new fixtures.

```tree
.git/
  hex/
    goal-sessions/
      3a5e1545.json
      7b21c0de.json
```
:::

::::

:::matrix[Session storage, weighted]{#decision-matrix for=decision}
| Criterion | Weight | o1 | o2 | o3 | o4 |
|---|---|---|---|---|---|
| The guard keeps its loop everywhere | 0.30 | 5 | 1 | 5 | 5 |
| One loop per worktree | 0.20 | 5 | 5 | 4 | 3 |
| Upgrade and mixed versions | 0.20 | 4 | 4 | 2 | 2 |
| Size of the change | 0.15 | 3 | 5 | 2 | 2 |
| Clean-up after a removed worktree | 0.15 | 5 | 5 | 2 | 2 |
:::

## Decision Outcome

**Chosen Option:** o1

**Rationale:** o1 scores 4.50, against 3.60 for o2, 3.30 for o3 and 3.10 for
o4. Only o1 meets the first driver without a migration. The git directory of
the main checkout is the common dir, so its session keeps its path and its
format. o2 fails the first driver. o3 and o4 keep the guard, but each needs a
resolver too, and adds a migration and a clean-up that git does for o1.

The queue stays one shared directory. Records carry `goal`, so a reader can
leave out another live loop's records. A split queue would need the resolver
for every write, and would lose the open decisions with the worktree.

### Consequences

**Positive:**
- Two worktrees can each run a loop.
- With one live loop in the main checkout, path and verbs stay as they are; the session gains one key.
- A decision of one loop no longer blocks edits or merges of another live loop.

**Negative:**
- A reader opens every session file: one directory read, and up to two small reads per worktree.
- The queue limits stay limits for the whole repository, and an unreadable record stops the gates of every loop.
- A later loop can no longer answer a record that an ended loop left. This changes one loop alone too (C-3605).
- After DONE no record can be raised, and the classifier reads the live project rules. This is the defect of today, corrected.

**Risks:**
- An older guard sees only the main checkout's file, so it does not protect a loop in a linked worktree. Mitigation: the hook and the binary carry the same pinned version in one release; `goal check` still fails on a changed protected path.
- A worktree that no rule of C-3603 ties to a loop gets no session. Mitigation: `worktree commit` then uses the session of the checkout that runs it (`--root`), which only adds classification; and `queue check`, run in the loop's worktree before each merge, classifies the range again.
- An older binary does not take the lock of C-3613. Mitigation: two live sessions of one goal prove no answer, and the guard applies both.

**Confirmation:** the scenarios below pass, and the recorded goldens stay unchanged; the testkit's list of binary-only keys grows by `worktree`, and its probe of a start from a linked worktree reads the file at the new path against the same golden.
Reversibility: two-way. The only format change is a key that older readers ignore, and no file moves by itself. After a revert, loops in linked worktrees must be started again.

## Sub-choices

| Axis | Chosen | Alternatives | Why |
|---|---|---|---|
| First key of the resolver | client session id | the worktree first | a worker's shell may start in another worktree than its loop |
| Two live loops in one client session | refused | allowed | the Stop hold and the edit rule serve one loop per client session |
| Same goal file in two worktrees | refused while live | allowed | records, tracks and prints are keyed by the goal |
| Move to another worktree | `--rebind` | automatic | a worker that runs `goal start` by mistake must not move the loop |
| Worktree that no rule ties to a loop | no session | the only live loop | an unrelated worktree must not take another loop's doors |
| Printed permissions | stay in the common dir | per worktree | the human may print in one worktree and run in another |
| How a loop moves | one rename | write, then remove | no moment with two files, so nothing to reconcile |
| Lock file | `RunDir` with `File::try_lock` | `paths::open_append` | that one refuses where mode bits are not kept; run files only degrade there |

## Architectural deviations

N/A

## Interface changes

::::interface-change[Session file of a linked worktree]{#ic-goal-session-slot surface=cli kind=changed compat=compatible option=o1}
The file name stays. Its directory changes for a linked worktree only, and every new session gains the key `worktree`.

:::example[Start in a linked worktree, before]{shape=cli mode=pseudo side=before}
```pseudo
$ hex goal start .agents/goals/b.md      (worktree feature-b)
Error: a live goal loop already runs .agents/goals/a.md
```
:::

:::example[Start in a linked worktree, after]{shape=cli mode=pseudo side=after}
```pseudo
$ hex goal start .agents/goals/b.md      (worktree feature-b)
started: .agents/goals/b.md (base 1a2b3c4d5e6f)
session file: /repo/.git/worktrees/feature-b/hex/goal-session.json
```
:::
::::

::::interface-change[Decisions of other live loops]{#ic-queue-list-scope surface=cli kind=changed compat=compatible option=o1}
`queue list` leaves out the decisions of other live loops and counts them.

:::example[List in one of two loops]{shape=cli mode=pseudo side=after}
```pseudo
$ hex queue list --due
no decisions
note: 2 decisions of other live goal loops are not shown; name one with --goal
```
:::
::::

:::not-verified{#nv-1}
- The examples are sketches. No code exists yet.
- The deletion of extra files by git was measured with git 2.43.0 on Linux only.
:::

## Non-Functional Requirements

| Axis | Impact of this decision |
|---|---|
| Scalability | Cost grows with the number of worktrees, not with the number of finished loops |
| Availability | An unreadable session file stops its own worktree, and elsewhere only readers that find no session |
| Latency | The guard keeps its one git call when the client id matches; without any session file it reads one directory |
| Security | The guard matches by client session id in every worktree; only the session of a record's own goal can prove an answer |
| Cost | not affected |
| Operability | `goal status` names the other live loops; git removes a session with its worktree |

## Contracts

### 1. Storage

**C-3601 Slot.** A goal session lives at `<git dir>/hex/goal-session.json`,
where `<git dir>` is the absolute `git rev-parse --git-dir` of the worktree
that runs the loop. For the main checkout this is the path used until now. The
format stays `v: 1` plus the key of C-3615. `hex/queue/`, `hex/tracks/`,
`hex/spend/`, `hex/console/`, `hex/consent/` and `hex/goal-printed.json` stay
in the common dir.

**C-3602 `slots(common_dir) -> Vec<Slot>`** in `queue::session`. It returns
each session file that exists: first the main checkout's, then
`worktrees/*/hex/goal-session.json` by name. A `Slot` holds the path, the
worktree and `Result<Session, SessionError>`. A linked slot whose `gitdir`
target is gone is orphaned (a relative target resolves against the slot's git
directory): every lookup treats it as ended, except rule F, which still matches
it by client id, and the lookups made in that worktree itself, because one moved
with plain `mv` still works. A deny that rests on an orphaned slot names the
worktree and the way out: `git worktree prune` (after an unlock) or `git worktree repair <path>`.
An answer that needs a proof asks for the repair. Each file is read under the present rules: no symlink, a regular
file, at most 64 KiB. An error names the file's path.

### 2. Finding a session

Live means state `running` or `paused`.

**C-3603 `current(root, client) -> Result<Option<Session>, SessionError>`**
returns a live session only. The first match wins:
1. the one live session whose `session_id` is `client`;
2. by place, in at most four worktrees from `root` on: its own live session;
   else the live session whose goal slug `<g>` is the longest that fits its
   branch, `hex/<g>--*`; else repeat in the worktree that holds the plan its
   `hex-plan` names;
3. none.

After rule 1, an unreadable own slot is an error. Any other unreadable file is
an error only when the answer would be none. `client` is
`CLAUDE_CODE_SESSION_ID` in the CLI, the envelope's id in the guard, the bound
id in the console. `<g>` is the goal file's stem, as for track reports.

**C-3604 Guard.** Rule F reads `slots` and takes each live session whose
`session_id` is the client's, else a done one; with two, it denies what either
denies. It uses neither the branch nor the plan note. If none matches it reads
`slots` once more, because a move may have passed it. If no
live one matches and a file is unreadable, a tool call fails closed, even when
a done one matches; an error never blocks Stop. Rule H calls `current(ctx.root, envelope id)` and then C-3606. The
protected set applies in every worktree and every state, as now.

**C-3605 `of_goal(common_dir, goal) -> Option<Session>`.** It returns the one
live session whose `goal_file` equals `goal`; else the one done session with
it; else `None`. Two at one stage give `None`. There is no fallback to another
goal's session. The answer function, the queue reader's proof and `consent
verify` bind an answer to the `session_id` of `of_goal(record.goal)`, and
`None` refuses a `one_way` answer and every signed one.

**C-3616 Orphaned record.** A record is orphaned when `of_goal` is `None`. The
refusal of an answer names the goal and this fix: "start <goal> again and
answer there, or run `hex queue withdraw <id>`". When an orphaned slot holds the
goal, it first offers `git worktree repair` for a moved worktree. The human withdraws it, or a
meta does on the human's word; a track never does. `withdraw` keeps its rule:
parked or assumed, and no commit rests on the record. With such commits the
way is to start the goal again. `queue check` still classifies the change, so
a withdrawal releases no one-way commit.

### 3. Queue

**C-3606 Scope of the shared queue.** With a current session, a gate leaves
out each record whose `goal` is the goal file of another live session. Records
of finished or removed loops stay in, as now. Without a current session it
leaves out nothing. The filter runs after the fold. It applies in `next`,
`brief`, `worktree commit` stamping and refusal, `queue check`, `goal status`,
rule H, and the console gate's list of open decisions. Verbs that name an id
(`show`, `answer`, `apply`, `park`, `proceed`, `withdraw`, `ledger <id>`) see
every record. An unreadable record still stops every gate.

**C-3607 `queue list`.** Without `--goal` it applies C-3606, and when it left
out n > 0 matching records it adds the key `other_goals: n` and a note line.
With `--goal` it lists that goal's records from any worktree.

**C-3608 New records.** `queue add`, a record raised by `queue check` and
`worktree commit` classification take goal, deadline, doors, protected set and
pre-authorised rules from `current`, so from a live session only. So does the
refusal of a missing queue directory (C-3246). Without a live session `queue
add` refuses, `queue check` only reads the holds, `worktree commit` does not
classify, and `queue classify` uses the live project rules, as now without a
session file. Trailers come from the records alone and stay. A done session serves
`goal status`, `goal check`, rule F and the proof of its own records.

### 4. Goal verbs

**C-3609 `goal start`** writes only the slot of its own worktree, under C-3613.
It refuses:
- another live goal in this slot, with the present message;
- a live session of this goal in another slot, unless `--rebind`; the message
  names that worktree;
- another goal file with the same slug, live in any slot;
- a live loop of another goal with the same session id in any slot;
- another goal in any worktree while a live keyless session exists (C-3615).

An unreadable file in another slot refuses too and names the path.

**C-3613 One lock.** `start`, `pause`, `resume` and the write of `goal check`
hold an exclusive lock on `<common dir>/hex/goal-session.lock` from the read
of the slots to the last write. `RunDir` gets `lock(name)`, which uses
`File::try_lock` as `gate_daemon/daemon/run.rs` does; no helper for a
repository lock exists. It retries for 5 s, then refuses. The file is never
deleted. `goal check` asks the forge before it takes the lock, then reads the
session again and refuses when it is gone or its id, goal, `started` or state
changed, before it writes anything. It judges the checkout it runs in, so it
refuses in a worktree that is not the session's own, a keyless session excepted. Readers take no lock: each write is one atomic replace.

**C-3614 Move.** `--rebind` of a loop in another slot runs under the lock. It
reads the source's bytes, runs every check, reads the source again and refuses
when the bytes differ. Then it renames the source to its own slot and replaces
that file with the new session, which keeps `base`, `dod_sha`, `started`, the
protected set and the approved permissions. Interrupted before the rename, the
loop is still in the old slot; after it, in the new slot with its old id, and
the same command finishes the work. A move never leaves two files. Two live
files of one goal can come only from an older binary or by hand: C-3605 then
proves nothing, and `start --rebind` keeps the own one and removes the other.

**C-3610 `goal check`, `pause`, `resume`, `render`** use the slot that names
the goal file: the own live one, else the one live one elsewhere, else the own
done one. They write the file they read, under C-3613. **`goal status [<goal>]`** reports that session, else `current`, else
the own done one.
When other loops are live it adds the key `other_loops` with
`{goal_file, worktree, state}` and one line each.

### 5. Upgrade

**C-3615 Key `worktree`.** `goal start` adds `worktree`, the absolute path of
its worktree, to every session it writes. It marks a session whose slot is its
worktree; the slot, not the path, says where the loop runs, so a `git worktree
move` does no harm. `is_session`, rule F and `queue::session` ignore unknown
keys, in 0.7.3 too. A live session without the key is an older binary's and
may run in any worktree. Until it ends or is rebound, it refuses a start of
another goal everywhere, as today. The recorded goldens do not change: the
testkit declares `worktree` binary-only, as it does `permissions`.

**C-3611 Older files and binaries.** No migration runs. An older binary's file
is the main checkout's slot. If its loop runs in a linked worktree, goal verbs
that name the goal file find it by C-3610, its client finds it by C-3603 rule
1, and `goal start --rebind` in that worktree moves it. An older binary does
not see a linked slot, and never writes or deletes one. Its `goal start` drops
the key, so the rule of C-3615 then applies again.

**C-3612 Removed worktree.** `git worktree remove` and `git worktree prune`
delete the slot. A directory deleted by hand ends the loop at once by C-3602.
The records stay in the shared queue, hold as records of a finished loop do,
and are withdrawn by id.

## Scenarios

| ID | Given | When | Then | Contracts | Test |
|---|---|---|---|---|---|
| S-3601 | goal A live in the main checkout | `goal start` B in a linked worktree with another id | both live; B's file is in the linked git dir; A's is unchanged | C-3601, C-3609 | `two_worktrees_each_run_a_loop` |
| S-3602 | A live in a worktree | `goal start` B in the same worktree | refused with the present message | C-3609 | `a_second_goal_in_one_worktree_is_refused` |
| S-3603 | A live | `goal start` A elsewhere, then with `--rebind` | refused, then moved; one file left | C-3609 | `rebind_moves_a_loop_between_worktrees` |
| S-3604 | A live under id s | `goal start` B elsewhere under id s | refused | C-3609 | `one_client_session_runs_one_loop` |
| S-3605 | loop in a linked worktree | its client edits a protected file in a track, a pipeline and the main checkout | denied each time; Stop denied while running | C-3604 | `the_guard_finds_its_loop_from_every_worktree` |
| S-3606 | two loops | each client edits a path only the other protects | no opinion from rules F and H | C-3604, C-3606 | `a_loop_is_not_bound_by_another` |
| S-3607 | no client id | `current` in the loop, track and pipeline-of-track worktree | the loop's session | C-3603 | `place_resolves_track_and_pipeline` |
| S-3608 | A live in the main checkout, no client id | `current` in an unrelated worktree; then in the main checkout | none; then A | C-3603 | `an_unrelated_worktree_has_no_session` |
| S-3609 | a corrupt file in another slot | guard call with and without a match; `current` likewise | a live match works; none, or only a done one, fails closed | C-3602 to C-3604 | `a_corrupt_slot_fails_closed_without_a_match` |
| S-3610 | A holds `src/**`, B live | B runs `next`, `worktree commit`, `queue check`, `goal status` | A's record neither holds, covers nor counts | C-3606 | `another_live_loops_decision_does_not_hold` |
| S-3611 | A finished with a parked record | B runs `queue check` | held, as now | C-3606 | `a_finished_loops_decision_still_holds` |
| S-3612 | both loops have a due record | `queue list --due`, then `--goal` A, in B | B's only with `other_goals: 1`; then A's | C-3607 | `queue_list_scopes_to_its_loop` |
| S-3613 | one-way record of A | the human answers in A's session, in B's session | accepted; refused | C-3605 | `an_answer_binds_to_its_records_goal` |
| S-3614 | 0.7.3 file of a live loop | every goal verb in the main checkout; then a loop of a linked worktree with `--rebind` | read and written in place; then moved | C-3611 | `an_old_session_file_goes_on` |
| S-3615 | live loop in a linked worktree | `git worktree remove`; `rm -r` without prune; `git worktree move`; plain `mv` | gone; ignored; still found; rules F and H still hold | C-3602, C-3612 | `a_removed_worktree_ends_its_loop` |
| S-3616 | A and B live | `goal status` in A and in an unrelated worktree | A plus B as other loop; "no goal session" plus both | C-3610 | `status_names_the_other_loops` |
| S-3617 | A live only in a linked worktree | `current` in the main checkout without an id, with another id, with A's id | none; none; A | C-3603 | `placement_and_client_id_differ_in_the_main_checkout` |
| S-3618 | A's worktree is removed, B live | answer A's record in B's session; withdraw it; start A again and answer there | refused with the fix; withdrawn; accepted | C-3605, C-3616 | `an_orphaned_record_is_not_answered_by_another_loop` |
| S-3619 | one loop H alone, a parked record of ended goal G | answer it in H's session | refused with the fix | C-3605, C-3616 | `a_later_loop_does_not_answer_an_ended_loops_record` |
| S-3620 | no session | at the same moment: one goal from two worktrees; two goals from one worktree; two goals under one id | one start wins each time | C-3609, C-3613 | `concurrent_starts_let_one_win` |
| S-3621 | `goal check` waits for the forge | the loop is rebound or paused meanwhile | both: refused, nothing written | C-3613 | `check_does_not_overwrite_a_newer_session` |
| S-3622 | `--rebind` stopped before, then after the rename | read the slots; run the command again | one live file each time; the move completes | C-3614 | `an_interrupted_rebind_is_finished_by_a_second_run` |
| S-3623 | the source changes between the two reads | `--rebind` | refused; both slots unchanged | C-3614 | `rebind_refuses_a_changed_source` |
| S-3624 | a live keyless session in the main slot | start of another goal in its worktree, a third one and the main checkout; again once it is done | refused everywhere; then allowed | C-3615 | `a_keyless_session_refuses_every_other_goal` |
| S-3625 | a done session with pre-authorised rules | `queue add`, `queue classify`, `worktree commit`, `goal status` | refused; live project rules; commit not classified; status shows it | C-3603, C-3608 | `a_done_session_sets_no_policy` |
| S-3626 | live goals `a` and `a--b` | `current` on `hex/a--b--t1` and on `hex/a--t1`, no client id | `a--b`; `a` | C-3603 | `the_longest_goal_slug_wins` |

## Validation

- [ ] The tests of the Scenarios table pass on Linux; the Windows leg runs them weekly.
- [ ] `task rust:verify` passes, with the recorded goldens unchanged.
- [ ] `task hex:verify` passes after the text changes in `hex/`.

## Open questions

None.

## Links

- [Queue contract](../../hex/hex-core/references/queue.md)
- [Track contract](../../hex/hex-core/references/tracks.md)
- [Guard contract](../../hex/hex-guard/README.md)

## Changelog

| Date | Author | Change |
|---|---|---|
| 2027-01-01 | /hex-architect | Initial record, decided in the unattended loop run and flagged to the owner |
| 2027-01-01 | /hex-architect | Cross-model review, 7 findings: exact goal match, lock, move by rename, key `worktree`, live policy, longest slug, S-3608 split |
