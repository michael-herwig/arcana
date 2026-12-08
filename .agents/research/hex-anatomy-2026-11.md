# Research: anatomy of the shipped hex bundle at 0.6.0

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-05-31
**Status:** current
**Supersedes:** none
**Feeds:** adr_0025 (spine), adr_0026 (instruction budgets and agent definitions), plan_arcana_overhaul Phase 3 (finalize, init, plan, architect rewrite), Phase 5 (discuss, retro, loop, diet)
**Method:** Track O3 of the 26-track research round. A lead agent planned 12 workers; the shared 20-subagent cap refused 5, so 7 ran. The lead ran the churn, link and anchor, duplication, code-inventory, retro-ledger and core-section metrics itself with read-only shell. No sceptic pass targeted O3 as a whole; four O3 claims were checked in the 37-claim premise pass (c30, c31, c34, c35). A three-critic pass corrected some line references. The author re-read a few figures first-hand (marked per finding). Metrics were taken at commit `da5ee2c` (hex 0.6.0 train).

## Scope

What the hex bundle (`hex/`, 10 skills plus the `hex-state` rule) contains, how much instruction text a run loads, which mechanisms live in prose, where scar tissue and coupling sit, how much of the config surface is used, and where the churn is. Excluded: `hex/DESIGN.md`, `hex/CHANGELOG.md`, `hex/README.md` (see `constitution-audit-2026-11.md` and `adr-audit-2026-11.md`), and nox. This file describes; it makes no design decision.

## Direct answer

- hex ships 107.6k words of markdown in 70 files. The only deterministic code is `hex/hex-retro/scripts/retro.py` (1,712 lines, stdlib, 8 built-in selftest cases, no external test).
- Every other mechanism is prose the model runs by hand: state machines, halts, merge rules, federation, liveness, re-entry, forge handling.
- A typical mode run loads 14k to 26k words (about 19k to 36k tokens) before the project's `hex.md` (8.2k words). All figures are upper bounds: whole files, with no telemetry on whether the model reads by anchor.
- Scar tissue is dense: 874 "never" (8.1 per 1k words), 346 contract-id mentions (95 unique), Errors tables of 21 and 13 rows.
- In-repo hygiene is clean (1,169 relative links, 0 dead; 808 anchors, 0 unresolved) and verbatim duplication is low. Paraphrase duplication, hub coupling with back-edges and the missing dependency declaration are the real structure problems.
- The config surface is mostly unused: 21 key rows offered, 0 used as yaml in this repo. `hex.md` is 97.6% Memory against a "small by contract" rule.
- Churn concentrates in `protocol.md`, hex-execute, hex-init, hex-review. Round 26 (2026-11-26/27) is 23 commits, 13 or more of them fixes.
- Size: 61.5k words (08-01), 129.9k (10-01), 107.6k now. The fast-path cut shrank it; it is growing again.

## Findings

Labels: **read first-hand** (re-read for this document), **lead metric** (lead agent, read-only shell, not re-run), **worker** (single worker report), **sceptic-confirmed** (premise pass). Source version for all: the committed tree at `da5ee2c`. The working tree on 2026-11-27 already carries uncommitted edits under `hex/`, so line numbers and counts may have moved.

### 1. Instruction mass

Tokens are estimated as words x 1.35. Source: lead metric; the always-on rule `hex-state.md` (397 words) and project `hex.md` (8,168 words) are not in the table.

| Mode | Up-front words | Typical total on demand |
|---|---|---|
| hex-execute | 17,665 (tiers deleted in [353f5da](https://github.com/michael-herwig/arcana/commit/353f5da)) | 18.9k with resources and builder; max about 26.5k |
| hex-review | 15,015 | 15.4k to 23.3k by tier (low to max) |
| hex-discuss | 13,716 | 15.3k typical, 19.8k max |
| hex-finalize | 10,630 (SKILL plus `finalize.md`, 28 links into it) | 14.1k typical, 29.2k bound |
| hex-init | 9,168 (SKILL plus `audit.md`) | about 18.4k |
| hex-loop | 6,743 | up to +25k if cited sections are read whole |
| hex-architect | 5,810 (the 1,250-word dossier block always loads) | 14.9k (low) to 25.3k (max) |
| hex-plan | 3,914 (explicit tier saves 811) | 14.4k (low) to 24.1k (max) |
| hex-retro | 3,810 | 9 core links not measured; `retro.py` runs as code |

- A review seat (one reviewer worker) costs about 1.7k words; the simulator seat about 2.4k. Whether spawn prompts inline the universal worker rules is unknown and would change this.
- `protocol.md` has no load-map rows for hex-discuss or hex-loop (`protocol.md:34-47`). Its largest section is the meta-plan gate (1,176 words), which every gated mode pays for. Lead metric.
- Context survival: after compaction only the first 5,000 tokens of an invoked skill are re-attached (source: E1 track, vendor docs). Five SKILL.md files exceed about 5k tokens (loop 6.7k, review 5.7k, init 5.4k, discuss 5.1k, architect 5.1k). Lead metric plus E1.

### 2. Mechanisms carried in prose

Source: lead metric and worker reports. Words are file-section sizes.

| Mechanism | Where | Words | Form |
|---|---|---|---|
| Spec fold-back and receipt | `archive.md` | 4,254 | prose, 5 shell lines; "hex has no parser" (`archive.md:20-23`) |
| hex-init audit | `audit.md` | 5,131 | 29 checks, 1 executable probe (`git check-ignore`, `audit.md:381-383`) |
| Memory, Pointers, Upkeep | `memory.md` 3,751 plus protocol Upkeep 673 | about 4.4k | prose; the Pointers row is one cell of about 330 words |
| Tier grammar and classification | `protocol.md` 472 plus 3 classify files (811 to 1,222) | about 3.5k | prose, 2 git commands |
| Federation | 5 files (`memory.md`, `worktree.md`, `federation.md`, review SKILL, finalize C-308) | about 3.5k | prose plus a 6-clause bash block |
| Review-Fix loop, convergence | `loop.md` | 2,161 | prose; caps of 3 review calls and 2 fix rounds |
| Adversary liveness | `adversary.md` | 1,923 | 3 observation classes, stall window, 15-minute backstop |
| Finalize re-entry (5 routes) | `finalize.md:460-575` | 1,126 | 38-line pseudocode |
| Goal-loop prompt I1 to I11 | `goal-prompt.md` 607 plus hex-loop SKILL 4,936 | about 5.5k | prose plus a python char-count one-liner |
| Retro inbox and ledger | `hex-state.md`, retro SKILL, `retro.py` | 3,512 words plus 1,712 lines | code (subcommands where, read, mine, fold, import, selftest) |

- `finalize.md` is 7,092 words (read first-hand). It has 6 halts, 5 re-entry routes, 2 ref states, 4 degrade rungs.
- Fenced shell is small: the largest block is the 38-line pseudocode; the rest are one-liners or commands the model assembles (`finalize.md:74-80`).
- The plan `State:` machine (`hex-init/assets/templates/plan.md:24`) is about 400 words spread over three SKILLs. `planning` is never written. Worker.
- The discussion `State:` has 7 values and an edit lock (`hex-discuss/SKILL.md:192-275`, `hex/hex-state.md:13-15`). The lock is prose; native on 4 clients only (`hex-discuss/references/reach.md:12-20`). Worker.
- Execute liveness (event-driven, fallback tick of at least 20 minutes, no polls) is about 50 words at `hex-execute/SKILL.md:249-250`. Worker. The harness stall kill for sub-agents is 10 minutes (P1 track), so the fallback is looser than the harness.

### 3. Scar tissue

Lead metric unless marked.

- 874 "never"; 346 contract-id mentions (95 unique). C-1407 is cited by `hex-loop/SKILL.md` and defined only in a plan. C-1444 is cited at `memory.md:89` and `protocol.md:503` and defined only in `plan_retro.md`.
- Hot-spots by file:
  - `finalize.md`: 57 never, 14 distinct C-ids.
  - `archive.md`: 96 C-id mentions (24 unique), the most per file; a halt list and "No tolerance band" (`archive.md:340-343`).
  - `config.md`: 51 never, 22 unique ids, 21 key rows, 10 merge rules, 7 checks.
  - `protocol.md`: 50 never, 20 unique ids, 188 inbound links.
  - hex-discuss SKILL: 57 never in 3,812 words (15 per 1k, the densest SKILL.md).
  - hex-loop SKILL: 21-row Errors table (a)-(u), 34 never.
  - hex-review SKILL: 564 lines, 16 C-id mentions, 7 flags; `--tier=max` is used but not listed.
  - `memory.md`: 35 never, a roughly 100-line federation halt, "Halt, never degrade" (:99).
- Retro ledger: 13 findings, 12 deferred and 1 fixed (`flock-fd-inheritance`, carried at `resources.md:33-39`). The other 12 have no carrying rule in archive, memory, worktree, resources or workers; the rest were not checked. The O4 track counts 74 ledger rows across projects, 6 fixed; the counts cover different ledgers.
- Vendor prompting guidance is split across per-model pages (E1 track, premise pass). The Fable 5 page says skills written for older models are "often too prescriptive". The Fable 5.2 page says "never" is treated as absolute, so each needs scope and a reason. See `authoring-guidance-2026-11.md`.

### 4. Style

Lead metric; the three line counts and the invocation flags re-read first-hand.

- Lines: review 564, init 549, architect 504 (over 500); loop 483, finalize 451, execute 256, core 58.
- Description length (characters): review 796, architect 569, init 482, plan 449, execute 423, discuss 407, core 292, retro 251, loop 232, finalize 219. Only discuss, finalize, loop and retro start with "Use when". The review description carries its write-surface contract; `DESIGN.md:693-696` says a description carries triggers only.
- Duplication: verbatim is low (the most repeated 80+ character lines are the untrusted-echo link, 10 times, and the `grim add hex-core` hint, 7 times). Paraphrase is real: plan and architect share about 40% by word sequence, with tier-max files at 78% and 85%; the release gate is carried on both sides of finalize SKILL and `finalize.md` (about 320 words each) although `finalize.md:9-11` claims "nothing this file owns is restated"; "workers never wait" appears in 4 places, the escalation chain in 3.
- Links: link depth is 1 to 2 hops, 3 to 4 for plan and architect at xhigh (SKILL, tier-xhigh, tier-high, core) and for execute (SKILL, loop, review SKILL, tier). `hex-execute/SKILL.md:42` links `../DESIGN.md`, which is in no skill package, so it is dead once installed. 41 `adr_00NN` references cannot be resolved by consumers.
- Contradictions and stale text:
  - `hex-finalize` and `hex-retro` set `claude.disable-model-invocation: "false"` (`SKILL.md:10`, read first-hand); the finalize body says explicit invocation only. Sceptic-confirmed (c31): the flag flipped from "true" to "false" in `ce5d0cb` (2026-09-06) with the stated intent of letting an agent run finalize when a human asks.
  - hex-discuss defines itself against classify, overlays and tier files that hex-execute no longer ships (`hex-discuss/SKILL.md:21-24`).
  - hex-init Step 4 1/2 says "vocabulary v4" and lists a `review` key; `config.md` is v5 and says `review` is gone (`config.md:55`).
  - `hex-init/assets/templates/plan.md:40` keeps an orphaned `**Status:** Draft|Approved|...` vocabulary. hex-architect's handoff advertises `Proposed | Accepted` but writes only `Proposed`.
  - `hex.toml` still says "four orchestrator skills" (read first-hand; the bundle has 10 skills).
    - `models.md:52` and `hex-init/SKILL.md:353-354` say the Agent tool has no per-spawn effort. Read first-hand; refuted by the vendor docs for Claude Code 2.1.292 and later (c30, see corrections). The working tree already rewrites both passages; `da5ee2c` still has the stale text.

### 5. Coupling

Lead metric.

- 501 `../hex-*` links, 467 of them into hex-core. Leaf-to-core links: review 116, plan 96, architect 73, finalize 45, init 39, execute 31, loop 23, discuss 23, retro 9.
- Core links back into leaves: `hex-init/references/audit.md` 5 times, hex-loop 2, hex-review 2, hex-retro 2, hex-plan 1. The graph is cyclic, not a clean hub. Leaf-to-leaf: loop to init templates 8, discuss to init 4, retro to loop 2, loop to retro 1, execute to review and finalize.
- `hex.toml` and `publish.toml` list members only. No skill declares hex-core or a sibling as a dependency, so a skill installed alone leaves every core link dead; the only fallback is a one-line install hint in 7 SKILL.md files, and no skill has a degraded mode. The overhaul plan proposes `grim.requires` on hex-core.
- hex-init does not provision the `hex-state` rule. The repo copy `.claude/rules/hex-state.md` matches the shipped rule; the user-level copy is older (c34, below).

### 6. Config surface, offered versus used

Lead metric; the spec-home and `.agents/goals` facts re-read first-hand.

- Offered: 21 key rows, 17 distinct leaves (vocabulary v5), merge rules of about 1,050 words, 7 validation checks (C-209).
- Used in this repo: 0 keys through a yaml block. Four groups appear as Preferences prose: models (in stale v4 names `fast-balanced`, `deep-reasoning`; `.agents/memory/hex.md:29-31` and :921), `adversary`, `max-workers`, `loop-rounds`.
- 13 Pointers row kinds are documented in `memory.md` and not in `config.md`: Build jobs, Hub files, Fresh gate, Full suite, Forge, Target branch, Scratch, Retro, Goals, Discussions, Federation, Federation lead, and the spec-ID marker.
- `hex.md` here is 943 lines at `da5ee2c` (the lead counted 944): Pointers 122 words, Preferences 55, Memory 7,969 (97.6%), against `memory.md:207` "Small by contract". It grew over 17 commits (+962/-19 lines) and reads as a plan-history ledger.
- Pointer drift: the Spec home points at `.agents/specs/`, which does not exist on disk (read first-hand). There is no `Goals:` or `Retro:` row although `.agents/goals/` and `.agents/retro/` exist. The row label is `Discussions home:`, not `Discussions:`. The spec-ID marker sits in Pointers, where hex-init says "never in Pointers".

### 7. Churn

Lead metric (git log over `hex/`).

- 57 commits touch `hex/`: Jul 3, Aug 8, Sep 20, Oct 3, Nov 23. No merge commits (squashed history). Types: 26 feat, 14 fix, 7 docs, 6 chore, 3 refactor, 1 release.
- Fix to feat by directory (a commit can touch several): hex-core 10:19, hex-loop 4:7, hex-retro 2:2, hex-finalize 2:6, hex-execute 2:11, hex-review 2:11, hex-init 2:18, hex-plan 1:12, hex-discuss 1:6, hex-architect 0:13.
- Churn above 3x current size: `decompose.md` 13.7x, `resources.md` 13.6x, hex-execute SKILL 7.5x, `protocol.md` 6.4x, `loop.md` 4.9x.
- Shipped markdown over time: 61.5k, 88.5k, 129.9k, 101.6k (11-01, after the fast-path cut), 107.6k. All hex markdown including DESIGN, CHANGELOG, README: 67k, 100k, 162k, 135k, 143k.

## Sceptic corrections

No sceptic reviewed the O3 inventory as a whole. These claims touching it were checked.

| Claim | Verdict | What is true |
|---|---|---|
| c34: the repo and user-level `hex-state.md` match | partly | Both copies load in this repo's sessions and they differ. The user-level copy lacks the "In a hex project" clause, the "Outside a hex project this paragraph does not apply" line, and the "missing inbox is created with its `.gitignore`" sentence in the Inbox line. |
| c31: finalize is explicit-invocation only | confirmed, with a caveat | The flag is `"false"` since `ce5d0cb` (2026-09-06); the commit message gives the intent of letting an agent run finalize on a human's request. The body text and `finalize.md` C-805 ("never model-invocable") still say otherwise. |
| c30: the Agent tool has no per-spawn effort | refuted | Since Claude Code 2.1.292 the Agent tool takes an `effort` parameter for non-fork sub-agents; it overrides the frontmatter, and `CLAUDE_CODE_EFFORT_LEVEL` wins over both. The text at `models.md:52` and `hex-init/SKILL.md:353-354` is stale. (Earlier notes cited 352; the critic pass corrected to 353.) |
| c35: `codex:rescue` is a documented adversary default | confirmed: example only, not a default | `config.md:489` and `hex-init/SKILL.md:541` use it in example blocks and `.agents/memory/hex.md:32` sets it for this repo. None calls it a default; `config.md:72` says an unset adversary falls back to the contract's per-tier default. The plugin's delegate command can write, so the example is unsafe to copy. |
| Location corrections from the critic pass | | Adversary example at `config.md:489`, `hex-init/SKILL.md:541`, `.agents/memory/hex.md:32`. Retro loop table and allow-list at `hex-retro/SKILL.md:258-264,282-294`. |


## Open items

- Whether the model reads core files whole or by anchor is unknown; all mass figures are upper bounds and no runtime token telemetry exists. The Phase 1 harness (plan_arcana_overhaul) is the place to measure it.
- `protocol`, `adversary`, `checklist`, `severity`, `models` were not deep-read (only headings, section word counts, a model-name grep). The `hex-retro` SKILL.md body was not deep-read and the `retro.py` selftest was not run. The lead's anchor checker approximates GitHub's slug rules.
- The ledger-to-rule mapping was not checked against loop, adversary, protocol and verify.
- Per-skill cards, the link matrix and per-file never/C-id tables were not written out; only totals survive. Re-derive from the tree if Phase 3 needs them.
- The `.agents/memory/hex.md` Pointer drift (spec home, Goals, Retro, label) is reported, not fixed here.

## Sources

- Source dump for track O3 (lead report and worker launch logs); not in the repository. Worker transcripts were not available as text.
- `.agents/plans/plan_arcana_overhaul.md`: Diagnosis, Decision records, Phase 3 and 5 critical files, Appendix B.
- The research session's plan file: "O3 shipped anatomy", "Premise check", "Critic pass".
- Repository files re-read on 2026-11-27: `hex/hex-retro/scripts/retro.py`, `finalize.md`, `hex/*/SKILL.md`, `models.md:52`, `hex-init/SKILL.md:350-354`, `hex/hex.toml`, `.agents/memory/hex.md`, the `.agents/` listing.
- Commit [353f5da](https://github.com/michael-herwig/arcana/commit/353f5da) (fast path).
- Vendor docs cited through other tracks: https://code.claude.com/docs/en/sub-agents (Agent tool `effort`, v2.1.292+).
