# Research: field evidence from real hex runs (pains, baselines, retro ledger)

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-05-31
**Status:** current
**Supersedes:** `dogfood-benchmark-2026-09-06.md` (in part: its single 30m01s baseline is kept here as one of four n=1 baselines; its method notes stay in the old file)
**Feeds:** plan_arcana_overhaul Phase 4 (hex 1.0 scope, retro redesign), Phase 0 package 0.2 (research landing), adr_0021 (measured run), E4 evals and measurement track
**Method:** Track O4 of the 2026-11-27 research round (26 tracks). One lead agent plus 11 worker slots; 8 hit the 20-subagent concurrency limit and produced nothing, 3 launched, and only 1 (the retro-ledger sweep) has a result in the source dump. The lead's condensed ledger lives in the plan file; the one worker report that returned in full is the cross-project retro-ledger sweep (read-only, keyword matching). Baselines, issue state and expiry dates were re-read first-hand in this repository on 2026-11-27. The premise check (37 sceptics) and the critic pass (3 critics) contain no O4-specific verdict except the one noted under Sceptic corrections.

## Scope

What real hex runs on the owner's own projects show: where time and trust are lost, what the measured baselines are, what the retro loop did with it, and what stays open. Field evidence only. Design options and external prior art are in the other 2026-11 files.

Privacy note: the evidence comes from about ten private and public repositories. Projects are described by type, not by name.

## Direct answer

1. The dominant field pain is waiting: agents poll, sleep-loop or self-match on `pgrep -f`. It is 26 of 128 unfolded harness retro entries (20%) after 2026-10-04.
2. Gate cost stays out of proportion to change size. After the 0.5.1 overhaul the opposite complaint appears too: step briefs say "run only the narrowest test command", so inner checks miss lint failures that surface at the gate.
3. Over-escalation to Opus, the main cost driver in October, is largely fixed: 93% of about 190 logged spawns are Sonnet (single source). The adversary seat was available on only 63% of calls.
4. Every baseline is n=1 and none is measured since the 0.5.1 overhaul (2026-10-04). "Measured run" has no definition and no harness.
5. The retro loop captures well and converts poorly: 74 ledger rows across projects, 6 fixed, and, per the lead, no finding has ever removed a rule (not verified). 128 harness entries sit unfolded.
6. Keep: Sonnet-default pipelines with counted gates, dogfooding, lock-free retro capture, reliable goal-loop rendering.
7. The same harness friction recurs across projects (finalize pre-flight halt 2, shared `CARGO_TARGET_DIR`, rtk hook output rewriting, zsh refspec mangling). Fixes belong in the shared skills, not in project config.

## Findings

Verification labels: **first-hand** (read in this repository today), **single source** (the lead's ledger or one worker, not reproduced), **unverified** (reported, not checked).

### F1. Pain ranking (single source: lead's ledger)

Ranked by the lead, highest first: (1) agents wait and poll; (2) gate cost out of proportion, and since the overhaul inner checks too narrow; (3) over-escalation, largely fixed; (4) finalize pre-flight halts misfire; (5) goal-loop contract (stop hook, pause, criteria budget); (6) adversary available 63% of calls; (7) state bookkeeping drifts; (8) shell and permission traps; (9) disk and RAM across worktrees; (10) sub-agent scratch writes refused; (11) discuss turns tentative remarks into decisions; (12) context bloat.

The ranking method is not recorded. Items 1, 2, 4, 5, 11 are supported by the cluster counts in F3; the rest rest on the lead's report alone.

### F2. Baselines (all n=1)

| Date | Run | Figure | Verification |
|---|---|---|---|
| 2026-09-05 | review-fix loop on a small change, tier high, 19 work packages, 16 at `panel`; WP-1 diff +78/-3 | 3h06 | first-hand: `rca-review-fix-loop-wall-clock.md` |
| 2026-09-06 | same class of change, +147/-3 over 2 files, tier low, 1 WP, `max-workers: 3`, `loop-rounds: 1`; execute plus review | 30m01s (6.2x faster); 26m47s of it is three worker turnarounds; serial round trips 7 to 4 | first-hand: `dogfood-benchmark-2026-09-06.md` |
| 2026-09-22 to 09-24 | goal-loop run on a Rust and Bazel repository | about 36 h wall, about 18 h leaf time in `task verify` (about 25 min each, serialized), about 11 h acceptance and Bazel, about 4 h lock waits, about 11 h model time | first-hand: `.agents/discussions/verification-levels.md:13-16` |
| 2026-10-03 to 10-04 | tier xhigh loop, 45 work packages, 28 of 40 in-repo done | about 28.5 h wall; 107 sub-agents (38 builders, 33 L1 reviews, 28 fix passes); 89 Opus, 18 Sonnet; 2.46 B cache-read tokens in sub-agents, 0.23 B in the main loop; about 700 builder Bash calls were sleep or poll loops; 21 merge verifies, about 5 h serialized | first-hand: `handover-ocx-interface-contract-loop.md` |

Caveats. The 09-06 run is a clone with a scoped proxy gate, not the full `task verify`; its diff is larger than the 09-05 reference (+147 vs +78), so the 6.2x ratio is approximate. The four runs differ in tier, repository and gate, so no trend line is valid. The plan ledger cites "28.5 h for 28 work packages with 107 sub-agents"; the handover note says 28 of 40 in-repo work packages. Use the handover wording.

No measured run exists after the 0.5.1 overhaul (2026-10-04). Single source for that absence: the lead's ledger. The old file's own successor target (adr_0021 measured run) is still open.

### F3. Retro ledger and inbox (worker: cross-project sweep, 5 projects, read-only)

Ledger rows across five projects: 126 (61 harness, 65 project). Of the 61 harness rows: 52 deferred, 5 fixed, 4 open. All 5 fixed rows come from one small project and were fixed 2026-09-26. Unfolded pending inbox entries: 267 across the five projects, of which 128 are harness-scope and dated after 2026-10-04.

Reconciliation with the lead's "74 ledger rows, 6 fixed": 61 harness rows plus this repository's 13 rows (12 deferred, 1 fixed) gives 74 and 6. This is an inference, not stated by either source. This repository's 13 rows (12 deferred, 1 fixed) were recounted first-hand in `.agents/retro/ledger/` on 2026-11-27.

Clusters among the 128 pending harness entries (keyword matching, first match wins; counts are rough):

| Cluster | Count | Dates |
|---|---|---|
| Waiting, polling, liveness (`pgrep -f` self-match 5, sleep-poll 5, async-Agent or foreground 6, `TaskStop` refused 4) | 26 | 11-05 to 11-26 |
| Gates, verification, review (narrow inner checks, probe vs reference, seat sprawl) | 18 | 11-07 to 11-26 |
| Loop and goal hook (stop hook, paste budget, branch binding) | 16 | 11-08 to 11-26 |
| Worktree and target isolation (shared `CARGO_TARGET_DIR`, scratchpad wipe, nested worktree) | 13 | 11-05 to 11-25 |
| Codex, nox and adversary unavailable | 10 | 11-05 to 11-26 |
| Discuss behaviour (tentative remarks turned into decisions, option dialogs) | 10 | 11-15 to 11-25 |
| finalize pre-flight halt 2 or 3 | 9 | 11-09 to 11-26 |
| Context and prompt budget (worker autocompact deaths 4, nested `CLAUDE.md` re-injection 2) | 3 | 11-19 to 11-22 |
| zsh and shell | 3 | 11-06 to 11-25 |
| rtk hook | 1 | 11-23 |
| Other | 19 | 11-08 to 11-26 |

Every cluster has entries after 2026-10-04, so none is a fixed class. Eight entries match "Write refused / return findings as text" (sub-agent scratch writes; issue 16 item P-8).

### F4. Harness findings that recur across projects (worker; ledger and inbox)

- Heavy gates in parallel OOM the host (3 projects, 2026-09-28, severity high; one open). A 31 GB WSL host OOM killed a whole session.
- finalize pre-flight halt 2 or 3 misfires on linked worktrees and tool-rewritten files: 3 ledger occurrences plus 10 pending, 3 projects; one project has a further occurrence on 2026-11-26. The sweep calls it the fourth but lists earlier dates 11-16, 11-23 (twice) and 11-25 (three times), which do not add up; treat the count as unreliable.
- Goal-loop stop hook misjudges DONE: 2 projects, 2 + 2 ledger plus 6 pending, 2026-10-21 to 11-26. Quote: "Five consecutive stop-hook rejections after DONE" (11-08).
- rtk hook rewrites grep, diff and ls output: 11 occurrences in 3 projects; one row open.
- Shared `CARGO_TARGET_DIR` poisons builds (2 projects, severity high). Flock fd leaked to daemons stalls builds 25 to 35 min (2 projects).
- zsh `$sha:refs/...` `:r` modifier mangles the finalize push refspec (3 projects, 2026-09-26 to 11-25).
- nox-review refuses a newer codex: 1 ledger row (high) plus 9 pending, 2 projects (2026-11-05 to 11-26). Entry 11-06: adapter pinned to 0.153.4, installed 0.166.0.
- Codex adversary usage limit or partial result: 2 projects (2026-10-22 to 11-13).
- Idle sub-orchestrator, stalled worker: about 10 occurrences, about 50 min idle in one case, one worker stalled over 1 hour; entry 11-07: "worker transcript unchanged for 20+ minutes with a pending tool_use".
- Entries worth quoting: workers wait with `until ! pgrep -f <cmd>` (11-07, repeated 11-19, 11-23, 11-25); step briefs say "run only the narrowest test command" so ten steps reached the gate with clippy failures (11-22); the "Deep verify passed" criterion is titled one way and evidenced another (11-23, high); nested lane worktrees re-inject the whole `CLAUDE.md` on first Read (11-19, high); a sub-orchestrator told to remove its temp dirs "cleared the whole session scratchpad" (11-25); an unquoted heredoc with backticks ran `git rebase` in the primary checkout (11-06, high); no prompt to read the satellite-repo CI after a push, so a type error stayed red through two fix passes (11-25, high).

Verification: single source (worker sweep, entries read, not independently re-read).

### F5. Cost data is almost absent

No harness row carries `cost_min`; only two project-scope rows do. Largest: slow builds, 355 occurrences at 11,221.6 host-wide tool-busy minutes; flock fd inheritance, 9 occurrences at 54 min. The inbox schema has no cost field, so "occurrences times cost" ranking is not possible for harness findings. Mined tool-error counts (shell read failures 519, spawn failures 81, rm denials 59) dominate raw rankings but are project scope, not hex defects.

Verification: single source (worker). Consequence for design: the retro schema needs a cost field before a cost-ranked backlog is possible.

### F6. Model mix and adversary availability

- 93% of about 190 logged spawns are Sonnet (single source: lead, spawn logs across projects). Contrast: the 10-03 run was 89 Opus of 107 (F2, first-hand). The brief justification "wire-format" or "exit-code semantics" for Opus is what the global routing policy now rules out.
- Adversary available on 63% of calls (single source: lead). Causes in F4: usage limits, pin-vs-installed codex mismatch, bubblewrap and AppArmor user-namespace restriction for `codex exec` read-only sandbox (entry 11-05).

### F7. Open items in this repository (first-hand, `gh issue` and file reads, 2026-11-27)

- Issue 16, "hex: harness frictions from a full /hex-loop run (retro P-1 to P-10)", open since 2026-10-23: P-4 (goal-loop criteria budget overflows the 4,000-character paste at about 40 requirements), P-7 (never busy-wait on background spawns; hex-core `workers.md` and hex-execute), P-8 (pass fix-pass findings inline) remain open per the lead. All ten boxes (P-1 to P-10) are unticked in the issue body today, so the issue does not itself say which of the other seven landed. The lead's note that P-7 is open "orchestrator-side" is not independently checked.
- Issues 10 (hook-based objective capture channel), 12 (byte digest for trusted cost), 13 (round-2 review Lows): open since 2026-09-23.
- `nox-security.md` and `plan0011-domain.md` both expire 2026-11-30 (`**Expires:**` lines 13 and 18).
- `.agents/plans/` holds 17 files; the lead counts five non-terminal ones and one stale active discussion (single source, not recounted).

### F8. Maintenance observations (single source: lead)

A re-pin every release; no end-to-end test of any skill; the `.claude/` resync is undocumented; changelog defects at `hex/CHANGELOG.md:123`, and `:82` against `:75`. First-hand look: line 75 says the `0.4.1` section is "the first release of nox", while line 82 introduces nox shipping as a new entry in that section. I did not confirm which statement is the defect. Retro loop stalls by design: "deferred" is the default sink with no owner, due date or age escalation (`hex-retro/SKILL.md:258-264,282-294`, the critic-corrected location; single source, lead).

### F9. Users and what to keep (single source: lead)

Users: the owner in about ten projects (Rust and Bazel heavy), Claude Code only, unattended loop runs; one external contributor on GitLab. Keep: pipelines with a Sonnet default and counted gates; dogfooding finds what text review misses; lock-free retro capture; reliable goal-loop rendering; external contributions land.

## Sceptic corrections

- **"nox tests appear to write the user's real call log"** (lead's maintenance line): the critic pass corrected it. `test_log.py:236-245` patches the state directory and is probably not the leak. Treat the claim as unverified.
- **Retro-row count:** the lead's "74 rows, 6 fixed" and the worker's "61 harness rows, 5 fixed" differ; they reconcile once this repository's 13 rows are added (F3). Neither source says so.
- **Corrected locations from the critic pass** relevant to the field evidence: the retro loop table and allow-list are at `hex-retro/SKILL.md:258-264,282-294`; the stale per-spawn effort claim is at `hex-init/SKILL.md:353`; the adversary default is at `config.md:489`, `hex-init/SKILL.md:541`, `.agents/memory/hex.md:32`.
- **Method gap:** 8 of 11 worker reports in the O4 source dump contain only "Concurrent subagent limit reached". The memory deep read, discussions and goals sweep, RCA read, GitHub read, git-log cadence, issue-16 comparison and spawn-log statistics never ran as workers. The lead's condensed figures (93%, 63%, pain ranking, maintenance list) therefore rest on the lead's own reads. The lead's final-report section in the dump is empty. I could not trace them further.

## Open items

1. Define "measured run" and build the harness for it; until then every baseline stays n=1 (feeds E4 and adr_0021).
2. Re-run a baseline on the post-0.5.1 hex, at least one small-change loop and one multi-package loop, with spawn-log and cost capture.
3. Add a cost field to the retro inbox schema (F5).
4. Fold the 128 unfolded harness entries; assign each ledger row an owner, due date and expiry (plan Retro section).
5. Re-check the 93% and 63% figures from raw spawn logs and adversary results; they are single source.
6. Resolve the changelog defect at `hex/CHANGELOG.md:123` and `:82` against `:75`.
7. Decide whether issue 16 items P-4, P-7, P-8 land in hex 1.0 (see the overhaul plan).
8. Read the grimoire `consumed/` entries (251, counted not read) and the 7 git-tracked "planted" entries that retro skips ([grimoire-rs/grimoire#284](https://github.com/grimoire-rs/grimoire/issues/284), cited by the worker; not opened here).
9. Which fixes shipped in the 0.5.1 "fast path" overhaul is inferred from the date only.

## Sources

Repository files (read first-hand):

- `.agents/research/rca-review-fix-loop-wall-clock.md` (2026-09-05)
- `.agents/research/dogfood-benchmark-2026-09-06.md` (2026-09-06; superseded in part)
- `.agents/research/handover-ocx-interface-contract-loop.md` (2026-10-03 to 10-04 run)
- `.agents/discussions/verification-levels.md:11-16`
- `.agents/research/nox-security.md:13`, `.agents/research/plan0011-domain.md:18`
- `hex/CHANGELOG.md:75,82,123`
- `.agents/plans/plan_arcana_overhaul.md`, Appendix B manifest row
- `.agents/retro/ledger/` (13 rows counted)
- GitHub issues 10, 12, 13, 16 in `michael-herwig/arcana` (state read 2026-11-27)

Session material (local, not in the repository; not linked for privacy):

- the overhaul plan file's "O4 field evidence" ledger, "Premise check" and "Critic pass" sections
- the O4 source dump: cross-project retro-ledger sweep (sections A to H), dated 2026-11-27; retro ledgers and inboxes of five projects, entries 2026-08-29 to 2026-11-27
- project retro reports dated 2026-09-26 to 2026-11-05 (as aggregated by the sweep)

Public URL: https://github.com/grimoire-rs/grimoire/issues/284
