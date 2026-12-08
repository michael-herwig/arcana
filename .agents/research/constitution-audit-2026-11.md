# Research: Audit of the hex constitution (hex/DESIGN.md, 26 rounds)

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-05-31
**Status:** current
**Supersedes:** none
**Feeds:** plan_arcana_overhaul Phase 2 (records regime: constitution rewrite, history freeze); the ADR set that records the overhaul (ADR status lint); adr_0020 status change
**Method:** 10 agents launched on track O2, 7 ran. Six auditors covered rounds 1-5, 6-8, 9-11, 12-14, 15-18 and 19-22. One cross-check worker covered silent overrides, numbers, ADRs and anchors. Three more (rounds 23-26, consumption sweep, amendment-pointer cross-check) hit the 20-agent concurrency limit and did not run. The lead condensed the findings into the plan ledger. This file rests on that ledger and on the one full cross-check report. The auditors' reports were not in the dump. Spot checks were read first-hand on 2026-11-27 and are marked. Repository facts are as of commit `da5ee2c` (HEAD). That day other agents were already editing ADR status lines and `hex-execute/SKILL.md` in the working tree, so a later read differs: `adr_0007` now reads Rejected, `adr_0010`, `0012`, `0013`, `0015` read Superseded, and `0014`, `0016`, `0017`, `0019`, `0020` read Accepted.

## Scope

`hex/DESIGN.md` is the binding constitution of the hex bundle. `CLAUDE.md` gates plans against its resolved decisions. It grew by one dated round per design change, 26 in all. This file answers: how much is live, where the amendment bar bent, where rounds contradict, which numbers govern behaviour, and how the ADRs and anchors hold up. It does not redesign the file; the plan's Phase 2 does.

## Direct answer

- The file is 2,741 lines and 25,900 words (read first-hand with `wc`). About 55% is history.
- About 66 live rules fit in about 3.5k words. A current-state file of 3.5k to 5k words plus the rounds frozen as history is the best of five consolidation options (B of A to E). The plan sets the cap at 5,000 words.
- Round 25 (2026-10-04, `L2559-2640`) and round 26 (`L2646`) are the live layer. Older rounds are partly or wholly overridden, some without a pointer.
- Eleven rounds or sections have a silent or partial override. Three of them have removed machinery and no pointer: rounds 8, 13, 19. Rounds 16 and 24 also lack a pointer, but 16's machinery is live and 24's is a dangling cite.
- At HEAD, eight ADRs say Proposed while their rounds bind (0012 to 0017, 0019, 0020). Four ADRs still say "Superseded By: N/A" although `adr_0020` supersedes them in part.
- The amendment bar was bent at least seven times. Twelve open contradictions are counted. Only five can be named from the evidence here.
- The file is not shipped to users, but gate readers load it whole: about 34k tokens each.
- All 20 cited ADR ids exist as files. No internal or cross-file anchor is broken.

## Findings

Verification labels: **first-hand** (read while writing), **cross-check** (one worker's full report, lines spot-checked), **ledger** (the lead's condensed claim; auditor report not available), **unverified**.

### F1. Size and liveness

| Claim | Source and date | Verification |
|---|---|---|
| 2,741 lines, 25.9k words | `hex/DESIGN.md`, 2026-11-27 | first-hand |
| About 66 live rules fit in about 3.5k words; about 55% is history | O2 ledger | ledger |
| Rounds 17 and 20 are dead. Rounds 12, 14, 15 and 18 are mostly dead. | O2 ledger | ledger; cross-check agrees that 12, 14, 15 and 18 are only partly covered by pointers |
| Consolidation option B: 3.5k to 5k words, rounds frozen verbatim as history. Gate reads drop about 85%. | O2 ledger; plan sets the cap at 5,000 words | ledger |
| One gate reader loads about 34k tokens; a plan-and-review cycle 70k to 140k. A cold 34k read costs about $0.14. | O2 ledger; Premise check | ledger |
| `hex-execute/SKILL.md:42` links `../DESIGN.md` at HEAD (the working tree has since replaced the link with plain text). The file is not part of an installed bundle, so the link is dead. | O2 ledger | first-hand for the link text; install layout from ledger |
| `hex-architect` never applies the gate. | O2 ledger | ledger |
| About 150 `DESIGN.md:NNN` citations exist (`.agents/adrs` 99, `.agents/plans` 37, `.agents/research` 14). The published changelog cites "round 26" about 12 times. | Critic pass, 2026-11-27 | ledger |

The plan keeps the old file whole as history, so no citation is rewritten.

### F2. Silent overrides (rounds that read as live)

Round 25 added erratum pointers at the head or tail of some rounds. `L33` is the top one: capability-class names "below" give way to `light` / `standard` / `standard-high` / `deep` (first-hand). Coverage is uneven. Source: cross-check worker; placement and lines spot-checked.

Pointer present at the head: rounds 12, 14, 17, 18, 20, 21, 22. Pointer at the tail: round 15 (`L1378`) and round 16 (`L1520`).

| Round or section | Lines | Still reads as live, but removed or replaced | Pointer status |
|---|---|---|---|
| Worktrees | 149-208 | one worktree and branch per WP, serialized merge, WP table with `Review` and `Verify` columns, "~≤50 lines fold", locked "Plan visualization" (`L200-205`) | partial: `L209` names round 12 only, reaches round 25 through `L861`. `hex-plan/SKILL.md:269-279` now shows a pipeline table with "marks". |
| 8 | 515-607 | per-repo WP branches, `Expected Files`, global merge order | none |
| 12 | 859 | `Verify` / `Verify-default` family (`L885`, 930-975), `M = 3` trigger, depth-1 coordinator (`L979`) | `L861` covers per-merge and checkpoint only |
| 13 | 1009 | `Expected Files` against the landed-diff rule, per-WP review budget (`L1063-1072`) | none |
| 14 | 1097 | `Verify` cell as merge gate and loop-exit gate (`L1117-1131`), checkpoint trigger (ii), bisection over at most 3 merges (`L1166-1173`), coordinator join | `L1099` names only C-925 |
| 15 | 1296 | `L1317`, `L1325` lean on `adr_0013` heartbeats | tail pointer covers the class list, not the heartbeat reference |
| 16 | 1398 | pollable-background and foreground-blocking adversary modes (these are live, `adversary.md:60-62`) | none; clash with round 25, see F4 |
| 18 | 1807 | `limits.heavy` (`L1950`), checkpoint riders (`L1894-1904`), `blocked` slot counting (`L1845-1850`) | mostly covered by `L1809` |
| 19 | 1994 | section map, byte table with `coordinator` persona row, `/hex-execute` row opening four removed files (`L2069-2128`) | none; reads as a measurement snapshot but says so nowhere |
| 22 | 2292 | `L0` / `L1` (`L2314-2317`), `max` = five research axes plus Phase 8 simulator (`L2320-2326`) | `L2294` covers "hex-execute has no tiers" only |
| 23 | 2351 | `L2368` "four orchestrators" | `L2353` covers the issues grant only |
| 24 | 2536 | "heartbeat out-of-tree rule" cited as kept; the contract is gone | none; low impact |

Round 9 (`L763-768`) raised the rule-body cap to "≤14 physical lines". Round 25 (`L2494`) calls the growth "stated, bounded" and gives no new number. Rounds 6, 7, 10 and 11: no removed machinery found.

Counts from the cross-check: 11 rounds or sections with a silent or partial override, 3 of them with no pointer (8, 13, 19). The table lists 12 rows, and rows 16 and 24 also say "none"; the cross-check's own tally of 11 does not reconcile with its list. The ledger says "11 sections read as live with no pointer to their override". The cross-check is more exact; see Sceptic corrections.

### F3. The amendment bar was bent at least seven times

Source: O2 ledger (auditors of rounds 1 to 26). Verified: ledger, with one item first-hand.

1. Round 1 was edited in place.
2. Round 13 shipped before its record.
3. Round 15 shipped before its record.
4. Round 16 was an owner override without a measurement.
5. Round 26 waived the measured run.
6. `hex-state.md` has a body of 19 physical lines (first-hand, `.claude/rules/hex-state.md`, frontmatter excluded; 13 non-blank) against the 14-line cap of round 9 (`L767`, via `adr_0009`). The ledger said 18; see Sceptic corrections.
7. The "frozen v1" config vocabulary is at v5.

The plan agrees: one execution mechanism was redesigned four times in five weeks, every baseline is one run, and "measured run" has no definition.

### F4. Open contradictions (five named of twelve)

The ledger counts twelve and names five. Twelve is not reproducible here.

1. **Adversary waits versus "never wait".** Round 16 keeps pollable and blocking adversary modes (`adversary.md:60-62`). Round 25 item 8 (`L2589`) says "Workers never wait on a lock, a gate or a poll". Item 7 (`L2588`) says "Codex unavailable: log a skip line, never wait". `adversary.md:157` reconciles them ("Never wait for [an unavailable adversary]"). `DESIGN.md` never says so. (cross-check, lines read first-hand)
2. **Three versus four orchestrators.** `L2368` says § Shared shape stays scoped to "the four orchestrators". `L2637` lists three: `hex-plan`, `hex-review`, `hex-architect`. `L33` covers it only indirectly. (first-hand)
3. **What `max` means.** Round 22 (`L2320-2326`): five research axes plus a Phase 8 simulator. Round 25 (`L2612`): "Research defaults to 0-1 axis; 3 axes only on request". (first-hand; hex-execute has no tiers per `L2294`)
4. **Federation under pipelines is undefined.** Single source (ledger).
5. **`adversary-timeout` can only lower.** Single source (ledger).

Two smaller mismatches: `protocol.md:349` says "at most every 20 minutes" while `L2596` says "at least 20 min" (same meaning, opposite wording). `L1534` says `protocol.md § Adversary contract`, but the target is `adversary.md#adversary-contract`.

### F5. Numbers that govern behaviour today

Source: cross-check worker (20 numbers: 7 superseded, 4 ambiguous) and the O2 ledger. Not re-run here.

**Live:**
- Two full gates per run (integration, release). At most 3 review calls per run, 2 fix rounds per call (`L2575`, `L2584-2585`, `L2619`; `loop.md:95`).
- Review seats run on `standard` at every tier.
- Concurrency cap `min(8, max-workers)` (`L1849`; `config.md:264`). `protocol.md:157` clamps spend to 8, while `L638`, `L831` and `L835` still say hard cap 12.
- Fallback tick at least 20 minutes (`L2596`).
- Adversary stall window 5 minutes in mode (b) (`L1453`; `config.md:76`). Fixed 15-minute backstop (`L1310`, `L1383`, `L1420`; `adversary.md:62`).
- `[NEEDS CLARIFICATION]` cap 3 (`L294`; `hex-plan/SKILL.md` "hard cap 3").
- `standard-high` on at most 1 in 4 pipelines (`L2609`).
- Research 0-1 axis, 3 on request (`L2612`).
- Discuss: three-concurrent default (`L839`). Artifact loops run one panel round (`L195`; `config.md:75`).
- hex-loop description at most 300 characters (`L2451`).

**Superseded (old text still in the file):**
- `loop-rounds` baseline 3 (`L421`, `L429`): now cap 2 (`L2575`, `L2584`).
- Checkpoint `M = 3` merges (`L891`, `L947`, `L1170`) and bisection at most 3 merges (`L1172`): replaced by `L2629-2632`.
- Adversary timeouts `semantic` 2 and `byte_activity` 5 (`L1190-1191`): replaced by `L1383` and `L1449-1454`. Only the mode-(b) 5 survives.
- `process_only` 20-minute wall clock (`L1288`, `L1312`).
- "~≤50 lines folds into sibling" (`L191`): replaced by `L2559-2563`.

**Ambiguous:**
- Rule body at most 14 lines (`L767`).
- Classifier bottom row at most 30 lines (`L2312`): the classifier is kept for plan, review and architect, removed for execute.
- Five research axes at `max` (`L2322`).
- The `blocked` / `blocked_on` slot recount (`L1845-1850`).

**Historical, not binding:** byte targets of at most 50% and 15% (`L2098-2100`; misses at `L2103`). The 1,500 tests, 30 minutes and 360 failures (`L2674-2675`) are evidence only.

### F6. ADR status hygiene

Status lines at HEAD for `adr_0007`, `0010`, `0012` to `0017`, `0019`, `0020` were re-read first-hand on 2026-11-27 and agree. The working tree now differs (see Method).

- All 20 cited ADR ids exist as files. `adr_0006` (Accepted) exists but is not cited.
- Accepted: 0001 to 0005, 0008 to 0011, 0018, 0021.
- Proposed: 0007, 0012 to 0017, 0019, 0020. The ledger's eight are the ones whose rounds bind (0012 to 0017, 0019, 0020). `adr_0007` also says Proposed and is not among them.
- `adr_0020` says it supersedes `adr_0010`, `adr_0012`, `adr_0013` and `adr_0015`, "each in part, execute-side only". All four still say "Superseded By: N/A". The ledger names 0010, 0013 and 0015. 0012 is the fourth. `adr_0015` is itself removed in round 25.
- Duplicate numbers: 0002, 0009, 0011 and 0013 each have a second `*_system_design.md` file with no Status line, so a bare `adr_0002` (`L523`) is ambiguous.
- The plan adds an ADR status lint (`kb lint`).

### F7. Anchors

Source: cross-check worker, using an approximate slug rule.

- One internal link (`L2626` to `#contract-fix-round-2026-11-27-round-26`) resolves.
- All 18 cross-file `.md#anchor` links resolve. Every `hex-core/references/*.md` and `hex-loop/SKILL.md` target heading exists.
- Named `§` citations to `DESIGN.md` headings all match real headings.
- Not verified: `protocol.md § ...` citations inside round prose. Several may point at moved or removed sections.

### F8. Constitution lines found stale by other tracks

From other plan tracks (O1 to O4, M1, G1, S1, U1, Premise check). Not re-read here. The rewrite must map each one.

- `:344-346`, `:345`, `:2463`: "hex ships markdown, the client is the runtime", no hook stack. The plan adds scripts and settings-level guards. `:227` and `:345` also conflict with a guard that denies `merge`, `branch -D` and `reset --hard`.
- `:2499-2504`: "`retro.py` is the one executable". Replaced by plan decision 0025.
- `:1845-1858`: amendment 3, raising the cap rejected on OOM evidence. Argues for a derived cap.
- `:656` and ADR 0008: "a skill body is condensed first at compaction" is a stale rationale. The rule-over-skill choice holds.
- `:302` and round 5: the Spec Kit differentiation is stale. Spec Kit now has a gated workflow engine with fan-out.
- `:2378-2381` and `hex-loop/SKILL.md:358,385,392`: stale goal-client list. At least six more clients have goal commands. The re-verify rule has no owner.
- `:1115` with `hex/CHANGELOG.md:106`: vendor facts are hard-coded.

## Sceptic corrections

| Claim | What is true | Basis |
|---|---|---|
| "`hex-state.md` body 18 lines against a 14-line cap" (ledger) | The rule file in this repo has 19 physical body lines after the frontmatter (13 non-blank). The cross-check worker also said 19. Either count breaks the cap of 14. | first-hand count, 2026-11-27 |
| "11 sections read as live with no pointer to their override" (ledger) | 11 rounds or sections have a silent or partial override. Only 3 with removed machinery have no pointer (rounds 8, 13, 19). The rest have a pointer that is partial, tail-placed or transitive. Rounds 16 and 24 also have none. | cross-check |
| "0010, 0013, 0015 say Superseded By: N/A though 0020 supersedes them" (ledger) | `adr_0020` lists four: 0010, 0012, 0013, 0015, each in part and execute-side only. All four say N/A. | first-hand read of the `adr_0020` Supersedes line; N/A text first-hand for 0010, 0012, 0013, 0015 |
| "Eight ADRs say Proposed" (ledger) | Nine did at HEAD. `adr_0007` is the ninth and no round binds it. | first-hand |
| "Rounds 17 and 20 dead" (ledger) | Dead but covered: both carry head pointers. Coverage and liveness are separate. | cross-check |
| Round 25 pointers cover everything they override | True for capability-class names below `L33`. Not true for round 15's heartbeat reference or the `Verify` family in rounds 12 and 14. | cross-check |

No formal sceptic round was run on O2. The only independent check was the cross-check worker. Premise check (37 sceptics) and Critic pass applied to other tracks and added only the stale-line facts in F8.

## Open items

1. The auditors' per-round reports are not in the dump. A reader who needs the 26-round table must recover or re-run them.
2. Three workers (rounds 23-26, consumption sweep, amendment-pointer cross-check) did not run. Round 23 to 26 findings rest on the cross-check and ledger. Which rules each shipped file consumes is unmeasured.
3. Seven of the twelve contradictions are unnamed. The plan's Phase 2 gate needs the list.
4. `protocol.md § ...` citations in round prose were not checked.
5. The anchor check used an approximate slug rule. Re-run with a renderer before relying on "0 broken".
6. `adr_0007` was the one Proposed ADR outside the binding eight; the working tree now marks it Rejected.
7. The 14-line `hex-state.md` cap has no owner. Phase 2 must restate or drop it.
8. Phase 2 decides whether the history file keeps the `L2646` round 26 anchor. About 12 changelog cites depend on it.

## Sources

Files in this repository:
- `hex/DESIGN.md` (2,741 lines)
- `.agents/adrs/adr_0001` to `adr_0021`
- `.claude/rules/hex-state.md`
- `hex/hex-execute/SKILL.md:42`, `hex/hex-plan/SKILL.md:269-279`
- `hex/hex-core/references/adversary.md:60-62,157`, `config.md:55,75-76,264`, `protocol.md:157,317-331,349`, `loop.md:95`
- `.agents/plans/plan_arcana_overhaul.md` (Appendix B manifest row for this file: supersedes none)
- Plan ledger sections "O2 constitution", "Premise check" and "Critic pass" of the overhaul planning file kept outside the repository

Public URLs: none used for this track.
