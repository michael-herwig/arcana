# Research: Audit of the 21 decision records and 4 system designs

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-05-31
**Status:** current
**Supersedes:** none
**Feeds:** plan_arcana_overhaul (Phase 0 status fixes, Phase 4 revisit list), adr_0020 (validation and status), adr_0007 (reject or re-scope), adr_0011 (premise layer), adr_0008 (always-on rule)
**Method:** One lead plus about 10 audit workers over adr_0001 to adr_0021 and the four system designs (0002, 0009, 0011, 0013). Sources: the ADR files, `hex/` and `nox/` sources, plan status blocks, local `--help` and `--version` output of the nox CLIs, and the current Claude Code skills docs. The ADR 0013 system design was not read; the lead audited the ADR 0013 body itself (header, context, decision, impact, surviving code) because no worker slot was free. A later premise check (37 sceptics) and a critic pass corrected some lines. First-hand checks on 2026-11-27: ADR Status lines, `hex-state.md` line counts, `config.md` length, `models.md:52`. Every Status line and `file:line` below is as committed at HEAD (`da5ee2c`). The working tree already carries Phase 0 edits that change several of them (for example 0007 now reads `Rejected`, 0012 and 0013 `Superseded`).

## Scope

All ADRs 0001 to 0021 and the system designs 0002, 0009, 0011, 0013 in `.agents/adrs/`. Axes per ADR: decision, status against reality, evidence base, dated outside-world premises, surviving shipped weight, revisit need. Outside premises are re-verified only by the local checks named below; the per-topic files of this round cover them.

## Direct answer

- About 40% of the ADR corpus (about 120k of 302k words: 0002, 0010, 0012, 0013, 0015) designed execution machinery that shipped 2026-08-31 to 2026-09-06 and was deleted by ADR 0020 on 2026-10-04.
- ADR 0020 is the most load-bearing and least validated record. It rests on one 108-transcript run, says `Proposed` at HEAD, and its own line "Validate on the next real run" (`adr_0020:151`) has no recorded result.
- The Status field cannot be trusted. Eight ADRs say Proposed but shipped (0012 to 0017, 0019, 0020). None carries a real `Superseded By`. Supersession lives only in errata pointers in `hex/DESIGN.md`.
-Ranked revisit list: 0020, 0011 premise layer, 0008 always-on rule, 0005, 0007, 0004, 0003, 0019, 0017, 0016.
- Leave alone, with wording or status fixes only: 0006, 0009, 0001 class abstraction, 0002 DAG launch, 0011 core boundary, 0014 split, 0021, 0010 last-reviewed anchor.
- ADR words (302k) are about twice the shipped `hex/` markdown (143k words by `wc`, including DESIGN, CHANGELOG and README).
- The rule from round 25, "changing a number takes an ADR backed by a measured run", is not met by 0020 (n=1) or 0021 (field report, "not a measured hex run" at `:158`).

## Findings

Verification labels: **first-hand** (read or run by the audit), **sceptic-confirmed**, **single source** (one worker, not cross-checked), **unverified**.

### 1. Dead weight and the execution-speed cluster

- Cluster A (0002, 0010, 0012, 0013, 0015, 0016, 0020, 0021) redesigned one mechanism four times in five weeks. Each time the basis was one traced run or field report. Source: lead synthesis of worker reports, 2026-11-27. Single source.
- Surviving shipped weight, ADR words to shipped words, single source:

| ADR | ADR words | Shipped words that still implement it |
|---|---|---|
| 0002 (+SD) | 8.6k | about 0.9k (ready-set launch, `protocol.md:320`; `decompose.md:49-56`) |
| 0010 | 22.5k | part of about 6k (anchor and stranded report, `loop.md:125-150`) |
| 0012 | 35k | about 15 words (`decompose.md:47`) |
| 0013 (+SD) | 53.4k | about 1.2k (`resources.md` 865 words, 20-minute fallback wake `protocol.md:349`, schedule log) |
| 0015 | 1.5k | 0 |
| 0007 | 3.6k | 0, never built |

- 0012 shipped in 0.4.1 and its review half was killed the same day by 0015. The feature was removed in 0.5.1. Its plan reads `done` for a removed feature. Evidence base: one RCA of one work package in another repo, 2026-09-05. The saving was never measured.
- 0013 shipped in 0.4.1 (`CHANGELOG:90-124`). Heartbeats, the `flock` semaphore and the pipeline coordinator were removed in 0.5.1. Its silent-death figure "~30 min (measured, once)" is n=1. Single source.
- 0015 is wholly removed: `CHANGELOG:36-38` lists "L0-L2 join-level review" under Removed in 0.5.1. The ADR's own validation dogfood (`:178-180`) is not evidenced in the repo. Its PR #3 trigger (a mid-sized MR taking 3 days and a week of quota against a 6-hour baseline) is a single field case. Single source.
- 0002: the coordinator role is gone (`protocol.md:305` "Workers are leaves and never spawn"). The two nesting gates return 0 grep hits. Dotted sub-rows are ignored on read (`decompose.md:48`). The ADR itself admits option B (DAG only) "wins or ties A on every shipped-state criterion" (`:215-217`). `adr_0020:14` lists 0010, 0012, 0013 and 0015 as superseded but omits 0002. Single source.

### 2. Status drift

- **Proposed but shipped:** 0012, 0013, 0014, 0015, 0016, 0017, 0019, 0020. No DESIGN text promotes them. First-hand: Status lines read on 2026-11-27 (0012 to 0017 `Proposed` with `Superseded By: N/A`; 0019 and 0020 `Proposed`).
- **Shipped then removed, still `Superseded By: N/A`:** 0012 and 0015 wholly, 0013 mostly. First-hand for the header text.
- **Accepted but largely undone:** 0002 facets 3 to 5 (coordinator, sub-WP IDs, nesting gates), 0010 gates and checkpoints, 0001 class names. The pointer "Amended by adr_0002" in 0001 (`:534`) leads to dead machinery.
- **Flipped with no record:**
  - 0009 C-801: `disable-model-invocation` changed to `"false"` in `ce5d0cb`, no ADR or DESIGN entry. Rationale unknown.
  - 0011 C-1032: real-binary contract tests left the release gate in `da5ee2c` (2026-11-27). C-1020, C-1032 and C-1037 still describe the contract tier as release-blocking. No automated drift detector remains.
- **Accepted with a declared condition unmet:** 0018 (text says the adversary pass "has not run ... Run it before Accept" although Status is Accepted), 0021 (measured-run box unchecked).
- **Stale plan states:** plans for 0003, 0004, 0005 and `plan_scheduling_recursion` sit at `review` or `plan-approved` though shipped in v0.1.0. `plan_adr_0014` is `executing` though shipped. `plan_adr_0012` is `done` for a removed feature.
- **Caps breached with no amendment** (first-hand counts, 2026-11-27):
  - `.claude/rules/hex-state.md`: 25 lines against a cap of 14.
  - `hex/hex-discuss/SKILL.md`: 440 lines in the file, body 429 per the worker count, against 400.
  - `hex/hex-core/references/config.md`: 597 lines against 200.
- **Text drift:** `nox/CHANGELOG.md` has no 0.6.0 entry. The 0011 body says three harnesses (four ship) and gives the old codex invocation. 0010 C-919 says 0.4.0 but shipped as 0.2.0. The 0009 system design header says Proposed.
- **Three-way conflict in 0006:** `workers/reviewer.md:56-57` says omit below tier `high`; `workers/reviewer.md:62,63,69` say "present medium/high, omitted low"; `severity.md:28-31` says the ladder is not applied at low and medium. Which file carries the intended cutoff is unknown. Single source.

### 3. Per-ADR verdicts (revisit list)

- **0020 fast path (yes).** Supersedes 0010, 0012, 0013, 0015 (and silently 0002). Net deletion: 1.2k ADR words, about 3k shipped. Reversal cost is very high: the old machinery exists only in git. Needs a recorded validation run and a status.
- **0011 nox premise layer (maybe: premises, not the decision).** About 40 dated premises, the most of any ADR. The worktree plus neutralization boundary does not depend on one vendor flag, so it survives. First-hand local checks: opencode is v2.3.2 against a 1.18.22 pin; its local help lacks `--pure`, `--variant` and `providers list`. Codex is 0.172.0 against a 0.166.0 pin. Copilot is not installed locally. `nox-security.md` expires 2026-11-30. About 38 points of ADR 0011 cite `nox-security.md` by line, so a refresh must be a new dated file.
- **0008 discussion mode and always-on rule (maybe/yes).** Shipped and used (9 artifacts). The rule grew from 10 to 25 lines across three modes (discussion, finalize, retro). The compaction premise (skill body "is exactly what compaction condenses first", `:50-52`; `DESIGN.md:656`) is stale: current docs re-attach up to 5k tokens per skill (docs fetched, 100k of 121k characters read). C-730's hook trigger has fired: grim 0.16.1 ships `hook` commands (seen locally), but the kind is experimental and off unless a flag and per-workspace consent are set. The rule-over-skill choice still holds. Cost: 397 always-on words, loaded twice here (user-level copy plus project copy).
- **0005 fold-back (yes).** Shipped (`archive.md`, `hex-review/SKILL.md:357`), never run: 0 receipts, no `.agents/specs/` home, about 900 words always loaded in `hex-review`. Its own fallback, Option F (propose-only), is cheaper. Premise: OpenSpec v1.6.0 snapshot, 2026-07-20.
- **0007 milestone driver (yes: reject or re-scope).** Proposed, never built. `DESIGN.md:2468` says hex-loop "is not the fifth orchestrator it describes". Built on deleted substrate (coordinator, depth 3, per-issue gates). No research pass (`:123`). Prior art was a private skill read from another repo, not verifiable here. Still cited at `config.md:596` (first-hand grep: line 596 names `adr_0007`).
- **0004 federation (maybe).** Shipped (`federation.md`, `memory.md:26-176`), about 4.3k words, used on a real repo cluster. No federated plan confirmed `done`. Federated finalize deferred (C-824). The owner's live repo records a deviation from C-305 ("always worktree"). Premise: CLAUDE.md loads "only under `CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD=1`" (`:207-214`). A competitive scan found multi-repo unsolved elsewhere, so 0004 is unchallenged.
- **0003 config surface (maybe).** `config.md` 597 lines against a 200 cap. "Frozen" v1 amended to v5. hex-execute keys are dead. No evidence of keys used beyond `limits`.
- **0019 retro (maybe).** Shipped; `retro.py` is 89,125 bytes, the largest script in the bundle. Ledger: 13 findings, 12 deferred, 1 fixed in about 65 days; one report ever; one unconsumed inbox entry. The transcript miner relies on an "undocumented, changing format" (`:100-103`). The grim hook-kind follow-up trigger has fired (same experimental caveat).
- **0017 five-tier grammar (maybe).** Highest reversal cost of the small ADRs (removing the shim would double-shift). `Tier-grammar: 5` migration at `protocol.md:86-94`. No outside evidence; no record that `xhigh` or `max` was ever used. `hex-execute` has no tiers (`DESIGN.md:2294`). Tier files total about 11.7k words.
- **0016 parallel adversary and checklist (maybe).** Concurrent launch ships (`adversary.md:23-31`) and the checklist has 8 sections (`checklist.md:42-146`). The `review.<level>.checklist` key and the L-level framing are dead. No measurement. Retarget the record to the surviving Stage 2 and review-call batches.
- **0018 goal loop (no/maybe).** Shipped (about 6.7k words across three files). Watch `/goal`: "native in Claude Code, Codex CLI, Cursor CLI" (`SKILL.md:358`) is a churning client claim. The earlier "grants rendered literally in the paste" option is undermined by the 4,000-character budget, compaction, and Codex treating goal text as untrusted (research from the goal-loop track).

### 4. Leave alone (fix wording or status only)

- **0006 severity tag.** Small, shipped, fork-robust. 368 words in `severity.md`. Fix only the three-way cutoff wording above.
- **0009 finalize.** Used at least three times. Safety rests on mechanical halts (pinned lease, author-set equality), not model judgment. Annotate C-801, C-805a, moved forge facts, and the system design header. Note: the non-admin rulesets endpoint premise ("200 OK with an empty array", `:177-181`) is a forge fact that can move.
- **0001 class abstraction.** Absorbed a full rename (class names to `light/standard/standard-high/deep`, `models.md:9-17`) with one read-side shim (`config.md:56-57`). The exclusion rule stands (`models.md:19`, `:59-61`). The "one-way door ... frozen at first release" framing (`:274`) was disproved by the rename in 0.5.1 (`CHANGELOG:34`). Fix the effort premise (see corrections).
- **0002 DAG launch.** Never worse than barrier waves, survived every rewrite.
- **0014 split.** First-hand measurement by a worker, bytes against the 149,072 B pre-cut baseline (`DESIGN.md:2095`): spine 31,882 B (21%); architect 31%; finalize 27%; review 37%; plan 35%; execute 72,886 B (49%). All modes now under the 50% target, including execute, which the ADR called unreachable. The earlier misses (`DESIGN.md:2095-2107`) were cured by ADR 0020 shrinking `decompose.md` from 29,146 B to 6,009 B. The spine grew 17% over the planned 27,171 B. Watch only that growth. Single source.
- **0021.** Minimal, and every change is inert when its row is absent (`verify.md:98`, `memory.md:273`). It still owes the measured run.
- **0010 last-reviewed anchor and stranded-WP report.** Cheap, survived 0020.

### 5. Cross-ADR clusters and tensions

- **B. Vocabulary.** Every "frozen" vocabulary was reopened: config v1 to v5, tiers 3 to 5, classes 2 to 4. Read-time shims keep accumulating (`config.md:46-58`).
- **C. Consent and remote acts** (0005, 0008, 0009, 0018, 0021). The single-gate rule has five exemptions. "hex never commits" was narrowed by pointer in about 13 restatements. 0005's `git add` consent holds only on runs with no ask.
- **D. Always-on budget** (0008, 0009, 0019). One rule carries three modes. The cap rose from 10 to 14 lines and is still exceeded.
- **E. Adversary** (0006, 0011, 0016). Hex trusts nox's own bounds plus a 15-minute backstop. 0016's parallel launch conflicts with 0011's serialized C-1022 default. Severity is lowercase on the wire and title-case in hex.

## Sceptic corrections

Corrections from the 37-claim premise check and the critic pass. Where they conflict with the audit lead's report, the correction wins.

- **`models.md:52` and 0001's effort premise.** "The Agent tool has no per-spawn effort" is stale since Claude Code 2.1.292 (per-spawn `effort` exists). Corrected locations: `models.md:52` and `hex-init/SKILL.md:353` (the sceptic pass said `:352`; the critic corrected it to `:353`). First-hand for `models.md:52`. Sceptic-confirmed for the version.
- **`hex-state.md` "loaded twice" and "same paragraph".** The audit worker said the user-level and project copies carry the same paragraph. The sceptic pass found the user-level copy lacks three things the repo copy has. First-hand diff: the user copy is 24 lines against 25 and lacks (a) the "In a hex project" guard on the retro paragraph, (b) the "Outside a hex project this paragraph does not apply" sentence, and (c) the clause creating a missing inbox with its `.gitignore`. The double load is real; the two loads are not identical.
- **ADR 0008 compaction rationale** (`DESIGN.md:656`): the claim that a skill body "is condensed first at compaction" is stale. The rule-over-skill choice still holds.
- **OpenCode.** The audit named missing flags in local help. The sceptic pass found 2.3.2 silently ignores `--pure` and any unknown flag; `providers list` and `agent list` print root help and exit 1; variant moved into `-m provider/model#variant`. So a missing flag in `--help` is worse than "absent": it is accepted without effect.
- **Contract tier.** The audit register carries the 0011 C-1032 flip as of `da5ee2c`. The critic pass confirmed no automated drift detector remains since that commit.

## Open items

- Whether 0020 was ever validated against the original field-report numbers. The search was not exhaustive.
- Whether any federated plan reached `landing` or `done`, and whether any repo ever folded a spec.
- Whether `xhigh`, `max`, the simulators, or config keys beyond `limits` are ever used.
- The reason for the 0009 C-801 flip (`ce5d0cb`).
- Which of `reviewer.md` or `severity.md` carries the intended tier cutoff.
- ADR 0013 harness premises (condition-waiting or scheduled-wake capability, nesting caps) were not checked against current Claude Code. The primitives file of this round covers the current harness.
- External claims not read at primary source: the "Fable 5 / Mythos 5, 2026-06-09" premise (0001), coordination-turn exponent N^1.7 and error amplification 4.4x against 17.2x (0002), the ASI06 "0/360" figure (0019), IFScale "~68% at 500 instructions" (0003). All unverified.

## Sources

- ADR files: `.agents/adrs/adr_0001_model_matrix_capability_classes.md` through `.agents/adrs/adr_0021_contract_fixes.md`, plus `adr_0002_system_design.md`, `adr_0009_system_design.md`, `adr_0011_system_design.md`, `adr_0013_system_design.md`.
- `hex/DESIGN.md` (errata pointers, lines 390-454, 656, 1845-1858, 1994, 2095-2125, 2294, 2353, 2468).
- `hex/hex-core/references/` files: `models.md`, `config.md`, `protocol.md`, `decompose.md`, `loop.md`, `severity.md`, `workers/reviewer.md`, `adversary.md`, `checklist.md`, `resources.md`, `verify.md`, `memory.md`, `federation.md`, `archive.md`.
- `hex/CHANGELOG.md`, `nox/CHANGELOG.md`, `.claude/rules/hex-state.md`, `.agents/plans/plan_arcana_overhaul.md` (Appendix B manifest row for this file).
- Research files cited by the ADRs: `.agents/research/nox-security.md` (expires 2026-11-30), `.agents/research/harness-capability-landscape.md`, `.agents/research/hex-loop-roundtrip.md`. Public docs: the Claude Code skills documentation (fetched 2026-11-27, 100k of 121k characters read).
- Commits: `ce5d0cb` (0009 C-801 flip), `da5ee2c` (contract tier left the release gate).
- Local tool output: `--help` and `--version` of the opencode (2.3.2) and codex (0.172.0) CLIs, grim 0.16.1 `hook` subcommands (the distribution track of this round confirms the kind shipped in grim 0.15 to 0.17).
