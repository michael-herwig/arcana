# Research: hex web console, repo archaeology of autonomy, asynchrony, parallelism and supervision

## Metadata

**Date:** 2026-12-05
**Domain:** cli | packaging | observability
**Triggered by:** hex-discuss session `.agents/discussions/hex-web-console.md`: a planned change with five parts (a compiled binary replacing the Python spine and embedding an MCP and web server; hooks that deliver human input into a running session; a third orchestration level; goal loops that continue while a human decision is pending; a web-page action accepted as human consent). Archaeology lane (ecosystem).
**Expires:** 2027-03-05
**Status:** current
**Supersedes:** none
**Feeds:** `.agents/discussions/hex-web-console.md`
**Method:** read-only reading of ADRs, plans, research, discussions, history, retro ledger and shipped hex text at `8cb557b` (2026-12-05), plus `git log -S` for origins. Current-state facts are in `discuss-hex-web-console-recon.md` and are not repeated. No recommendation is made. Quotes are verbatim; "frozen history" is `.agents/history/hex-design-2026-11.md`.

## Direct Answer

Facts only.

1. Each of the five changes meets at least one rule that is stated in the current constitution (`hex/DESIGN.md`) and, for four of the five, at least one rule that an ADR set on a stated fact.
2. Two of the five changes reverse a decision that an ADR rejected by name: a compiled hex binary (`adr_0022` option d, `adr_0025` option b) and an MCP server (`adr_0025` option d). The reasons given were facts about grim ("drops exec bits"), about the floor ("a background process") and about install surfaces, not a preference.
3. A third orchestration level shipped (0.1.0 to 0.5.0, `adr_0002`, `adr_0010` C-1219) and was deleted by `adr_0020` in 0.5.1. The reasons recorded for the deletion are measured per-gate cost and instruction cost, not depth as such; the "no recursion >= 2" rule rests on a council vote and on third-party claims that the research index marks "R1 refresh".
4. "Never prompt a human" in a goal loop already means the run continues on a doubt (`goal-prompt.md:14`, template `goal.md:86-97`). No shipped file defines a decision that is pending while the loop runs on; the one wait state is `paused` with a named wake, and "human must resume" ends the run (`goal-prompt.md:84-85`).
5. Every shipped consent rule is worded as a typed message, a pasted prompt or a human turn in the session. None names a web page, a peer message or a hook as a source.

## A. The runtime floor

**Current text.** `hex/DESIGN.md:80-82`: "The client is the runtime for everything else. No shipped file requires a hook, a background process, a daemon or a named client primitive (`adr_0013` floor, kept by `adr_0022`). No compiled binary ships." The Python carve-out is `DESIGN.md:69-79` (two stdlib scripts, "called as `python3 <path>` because grim drops exec bits").

**Origin, in order.**

1. 2026-07-19, frozen history round 5 (`hex-design-2026-11.md:343-348`): non-adopts "spec-kit's workflow engine / presets / extension-hook stack (hex ships markdown, the client is the runtime -- portability is the moat)" and, in the same paragraph, a symbol-level locking idea that "needs a daemon -- future candidate". This is the earliest "portability is the moat".
2. 2026-09-05, `adr_0013` Context driver 3 (`adr_0013_runtime_contracts.md:146-150`): "**Portability is the moat.** ... **No shipped hex file may require a client hook, a background process, or a named client primitive** -- the floor is prompt text an agent executes with one foreground tool call." This is the sentence later cited as `adr_0013:148`.
3. `adr_0013` rejected, among its options, the hook ceiling: option L4 "loses on driver 3, decisively: making it the sole mechanism puts a client-specific extension in the shipped contract" (`adr_0013:395-412`), and a drafted optional ceiling, C-1209 (`adr_0013:885`), was withdrawn in the 2026-09-05 fix round because "it would have been the first time hex writes *executable configuration* rather than documentation -- for a mechanism nothing requires and nothing measures". Deferred finding D-4 kept the option "if the beat contract is ever *measured* to be unreliable in practice" (`adr_0013:413-415`).
4. Round 24 (frozen history `:2499-2504`): `retro.py` is "the bundle's first executable"; the reason given is that "transcript/cost arithmetic is not reliable model work". "Stdlib only; a compiled hex binary stays out of scope (discussion)." No separate record of that discussion was found.
5. 2026-11-27, `adr_0022_runtime_stance.md` (owner rulings of that date, `:28-30`): the floor is "kept as decision 1" (`:90-92`: "No shipped file requires a hook, a background process or a named client primitive"). Hooks, settings and agents move to a separate opt-in bundle `hex-native` (`:121-127` area, decision 7), so the floor is stated per bundle, not dropped.

**Alternatives `adr_0022` rejected (`:65-88`).**

| Option | Reason given |
|---|---|
| (a) markdown-only | "prose does not hold an invariant every time, every mechanism stays a state machine run by hand" |
| (b) native-only plugin | "it drops 15 of 19 targets that have no hooks and every client without a Workflow tool" |
| (c) hooks as only enforcement | "hooks arm on 4 clients, fail open on Claude and Codex, can be disabled by the agent, and match command text that `sh -c` or a wrapper evades" |
| (d) own daemon or compiled runtime | "a daemon is a background process the floor forbids, and grim drops exec bits, so a compiled binary does not install as packed. A stdlib script needs neither, and a compiled hex binary was already kept out of scope (`hex/DESIGN.md:2503-2504`)" |
| (e) raise the cap to a constant | "removes the bound instead of fixing it" |

**`adr_0025_spine.md` (why Python, what else was considered).** Context: hex shipped "107.6k words of markdown in 70 files and one script" with the mechanisms run by hand (`:16-24`). Options (`:70-104`):

- (a) keep prose: "no test, drifts ... loses caps past the compaction cut".
- (b) compiled binary, `:76-78`: "Rejected. grim drops exec bits, so a binary does not run after install. It needs per-OS builds, signing on macOS and an install and update path of its own. Round 24 kept it out of scope."
- (c) one script per skill: copies drift (467 links into `hex-core`).
- (d) MCP server, `:86-90`: "Rejected. It is a long-lived process with a second install and registration surface per client. adr_0013 keeps the floor that no shipped file may require a background process. The suites that carry the most mechanism in code use scripts; a hook handler and CI call a script directly."
- (e) JavaScript or shell: Node not guaranteed (native Claude Code install is a standalone binary); on native Windows Git Bash is optional.
- (f) third-party Python dependencies: "grim installs files, not packages".
- Negative recorded: "Every machine needs `python3` 3.9 or later on PATH" (`:170-171`). Upstream asks 4 and 8 (an install-directory variable, keeping the exec bit) "would remove the `doctor --fix` write and the `python3` prefix" (`:226-227`).
- Amends line (`:188-191`): "Its stdlib-only stance and the out-of-scope compiled binary are kept."

**Where the floor was already stretched.** `hex-native` ships a hook (`hex-guard`, PreToolUse and Stop only, `hook.toml:1-32`) and `drive.js` is a client workflow script; both sit behind the floor as "ceilings" with a spine check below each (`adr_0022:97-108`, decision 3 table). `adr_0022` decision 4: the guard "writes nothing, runs no project command". `adr_0022:42-46`: "grim's docs (`hooks.md:15-18`): 'Hooks are workflow automation, not a policy control.'"

**Open point recorded against the binary reason.** `adr_0025` open points name grim keeping the exec bit as an upstream ask; whether grim still drops it today is not recorded in the repo after 2026-11-27 (see leads).

## B. Orchestration depth and width

**Current text.** `protocol.md:321-328`: "**Two orchestration levels**: the orchestrator, which dispatches every step and review seat and merges, and the workers it spawns. Workers are leaves and never spawn. The depth is **hex-enforced** -- the spawn prompts bound it, not the harness." `DESIGN.md:59-60`: "Two levels: orchestrator and leaf workers, which never spawn." `protocol.md:357-360`: "Federation adds no recursion level."

**Lineage of the depth rule.**

1. Before 2026-07-19: single level, "Workers never share state and never spawn workers (single level only)" (`adr_0002:39-40`, quoting then-`protocol.md:144-145`).
2. 2026-07-19, `adr_0002_execution_scheduling_recursion.md`: "DAG launch ... strictly better and unconditional; recursion is upside-only" (`:128-133`); chosen Option A = DAG plus a gated coordinator, "capped at **one** extra recursion level" (`:146`), granularity gate of 3 or more independent sub-tasks, "every sub-orchestrator funnels through the same centralized verify gate" (`:93-107`, from `hierarchical-execution-performance.md`). Option B (DAG only, recursion forbidden) was rejected as "forecloses the recursion upside permanently" (`:160-170`). Its own Consequences call the coordinator "a niche win" (`:263-266`). Cross-harness depth: "Claude 5, Codex 1, OpenCode unbounded bug -> hex-enforced depth cap" (`:114-116`).
3. 2026-08-30, discussion `hex-execution-performance.md`: council of three seats on "flat ready-set (A) vs recursive sub-orchestrators (B) vs depth-1 hybrid (C)": "**Unanimous: reject B.** Multiplicative re-verification across levels, LLM over-decomposition as default tendency, unbounded resume/crash tree-walks; premortem: inverts the wall-clock goal" (`:148-152`). Decision 4: "Recursion >= 2 declined on council evidence (unanimous)... state stays one flat Parallelization table ... never nested state files" (`:186-191`; out of scope `:210`).
4. `adr_0010_execution_performance.md` C-914 (`:655`): "Nesting stays capped at the existing `orchestrator -> coordinator -> leaf` chain. **No new orchestrator role, no recursion >= 2, no per-coordinator state.**" `adr_0013` Amendment 3 (frozen history `:1830-1852`): a coordinator that waits on its own children counts against the pool they draw from, "the Airflow `SubDagOperator` deadlock, and the ADR's sub-orchestration part deadlocks by construction without it". `adr_0013` C-1219 made a per-pipeline coordinator the default (Q1) and its riders (amendments 6 to 8) re-keyed review breadth and verify cost to avoid the coordinator becoming a full-gate-per-merge multiplier.
5. 2026-10-04, `adr_0020_fast_path.md` (release 0.5.1, commit `353f5da`): context from the ocx run of 108 transcripts: "compile/test parallelism **1.0**: 17 waves of 45 work packages never built in parallel; builders spent **36 %** of their lifetime in lock, verify and wait calls; **89 of 107** spawns ran on the deep class" (`:23-36`). It supersedes `adr_0013` "(heartbeats, heavy semaphore, decomposing coordinator)" and `adr_0002` in part, "the DAG launch stays" (`adr_0002:5`). Operability row: "Orchestrator two levels, event-driven, >= 20 min fallback" (`adr_0020:143`). `adr_0013` status note: `coordinator.md` "no longer exists" (`adr_0013` end, 2026-11-27 note). The ADR names the root cause as who decides and how often, not depth; no sentence in `adr_0020` says a third level is itself wrong.
6. Baseline validation 2026-11-27 (`adr_0020` validation note): "two orchestration levels" held in 5 of 5 runs of a fixture that "builds in about a second and has no failing step" (`eval-native-execute-2026-11.md:74`).

**Basis of "no recursion >= 2".** The research index row for `discuss-exec-perf-competitive-products.md` (`INDEX.md:102`): "R1 refresh: Cursor one-level nesting and 8-agent cap come from third-party aggregators. ADR 0010 C-914 and DESIGN.md:981 lean on this family." Row for `discuss-exec-perf-competitive-swarm.md`: "'depth-1 converged' is an absence claim from unpinned repositories." `agentic-lifecycles-2026-11.md:69`: "'Only metaswarm nests' is obsolete." `agentic-lifecycles-2026-11.md:22,43`: Claude Code nesting depth default 3 since v2.1.219; 20 concurrent sub-agents; workflows 16 concurrent. `parallelism-at-scale-2026-11.md:38`: "Spawn depth defaults to 3. The two-level limit (`protocol.md:303-306`) is a hex rule ... sub-agents always lose `Workflow` and `ScheduleWakeup`."

**Where a deeper shape is already written.**

- `goal-prompt.md:13-14`: "You are the meta-orchestrator: forward work to sub-orchestrators", `:36`: "A sub-orchestrator brief carries § Rules", `:62-63`: "sub-orchestrators spawn workers in the foreground". A goal loop is therefore described as meta-orchestrator, then the hex mode as sub-orchestrator, then workers. `DESIGN.md:60` says two levels for the workers-and-orchestrators shape and does not number the loop session. No file reconciles the two counts.
- `adr_0007_milestone_driver.md` (Rejected, "never built; hex-loop took the role") proposed "a third recursion level (milestone->issue->worker) the concurrency cap must count" (`:148`) with C-603 "Depth is capped at three levels ... Nothing at L2 spawns further".
- Incident behind the foreground-only rule: 2026-09-06 memory `subagent-results-route-to-top-session.md`, quoted in `discuss-goal-loop-recon.md:142-152`: "When a sub-orchestrator spawns its own workers with `run_in_background`, or resumes a finished worker via SendMessage, the worker's task-notification arrives in MY session, never in the sub-orchestrator's transcript. The sub-orchestrator then sleeps in wait loops forever." Cost "~2h across three exec runs". It is the stated reason for `goal-prompt.md:62-63`.
- Supervision research (`supervision-2026-11.md:84`): a spawning sub-agent waits for nested children interactively but "only for foreground ones in `claude -p` and the SDK; 2.1.329 puts a background subagent and what it waits for under one 10-minute wait"; open item: "Does a waiting nested spawner hold one of the 20 slots? Probe run." Not run.

**Width and quota.**

- `adr_0022:27-30,137-143` (decision 9) records the owner ruling "twice to four times of what is now - there is no cap", replaced `min(8, max-workers)` with a derived width; it "Recorded as a dated owner override of 2026-11-27, not as a measurement". `DESIGN.md:520` (Numbers): "per-worker cost assumed, not measured". Amendment 3 (frozen history `:1845-1858`) had rejected raising the cap "on OOM evidence"; `adr_0013` Context driver 2: "Two OOM kills and 61 GB of disk" (`adr_0013:143`).
- Quota guard: `supervision-2026-11.md:21` "a 2-4x raise needs a quota guard"; `:52` "running ten agents in parallel uses quota roughly ten times as fast as running one"; one public report of "about 67% of a top-plan weekly allowance overnight" (single source). `adr_0022:159` "Width costs quota about linearly" and decision 9 "a usage-limit stop is a named state with resume". `parallelism-at-scale-2026-11.md:20`: "Hex has no usage-limit failure mode." No quota guard or usage-limit state exists in `width.py`, `goal.py`, `protocol.md` or `DESIGN.md` (grep for "quota" and "usage limit": no match in those files; `DESIGN.md:344` mentions quota only for the adversary skip line).
- Width findings: `parallelism-at-scale-2026-11.md:20` "Serial integration is the first mechanism to collapse at width (Cursor: 20 agents fell to the throughput of 2 to 3; anecdotal). Declared disjoint scopes held conflicts at 0 in a scripted simulation"; `:55` "Orchestrator-only conflict judgment and serial merge ... suit single-digit width and are the first rules to relax"; `:100` open items: "Conflict rate against N on a real repository: no source".
- Exec-perf discussion and research (`discuss-exec-perf-*.md`, ten files, 2026-08-30): index status "superseded-in-part-by agentic-lifecycles-2026-11.md" for all that touch nesting or caps.

## C. Unattended runs and gates

**`adr_0018_goal_loop_prompt.md` (2026-09-23, Accepted).** Drivers (`:30-41`): "a merge-ready PR with no prompting"; "**No weaker consent:** the grant must be authored by the human and must never arrive as branch content"; "**Least surface:** no config-vocabulary bump, no engine, no run state beyond checkboxes". Option 3 chosen (`:58-62`): "Grants rendered literally in the pasted prompt; the goal file only narrows": "authority stays in text the human pastes. A contributor-editable file can only narrow." Normative amendments (`:79-125`): protocol gate exemption gains a fourth member (`/hex-loop`: "spawns nothing and starts nothing ... the user's paste is the approval"); C-805a in `finalize.md` ("both halves of the consent model are met by a **human-pasted prompt** -- the test is pasted, not authored"; "Without a verbatim grant, a never-prompt session treats every remote act as omitted (fail-closed)"; "workflow drift withholds act 3 ... with no human reading the gate, a drift disclosure is no control"). Status notes 2026-11-27 (`:176-187`): Stop-guard carrier, pointer paste, spine-recorded DONE, `paused` "a state that needs a scheduled wake" ("the 20-minute re-check line is gone"). "The cross-model adversary pass named in Consequences has still not run."

**`goal-prompt.md` (86 lines).** `:13-15` "Never prompt a human, since nobody is watching; a doubt runs the goal file's § Issue resolution." `:15-22` start: `goal needs --check` and on exit 1 "end the run with `blocked: permission missing`, since a permission found missing mid-run would stop an unattended session". Header `:3-5`: "These rules grant nothing: every grant is quoted in the paste, and no file adds one." `:38-41` briefs never carry "the goal, the paste or a remote grant, because a worker that inherits the goal acts on it". `:70-72` "/hex-finalize runs in this session ... never through a sub-orchestrator: a relayed grant is no grant." `:50-60` rule 7: "Do not poll, sleep or hold a lock inside a call"; wait by scheduling a wake and `goal pause --wake`; "A session that cannot schedule a wake ... pauses with `--wake "none: human must resume"`. A paused loop says `paused: <on what>` ... it is a loop state, not a stall." `:78-86` rule 11: when "no unmet criterion can progress without an ungranted act or a human", print the report with the rest "not met" and pause `--wake "none: human must resume"`. Template `goal.md:86-97`: doubts are delegated to a sub-orchestrator, recorded, and "Defer only in hard cases" to an issue or a § Would-be issues entry; "Every doubt not deferred ends in an action."

**Gate exemption list.** `protocol.md:128-159`: "Exactly **one** approval point, before any work starts. The orchestrator never asks mid-flow questions -- ambiguity is resolved here or by a documented default". Five exempt skills, "The list is closed -- a skill not named here is not exempt ... and a sixth member is added by amending this sentence, never by analogy." `/hex-loop` ground: "spawns and starts nothing, writes one goal file inside its own home, asks one question listing every permission the run needs, where an unanswered question grants nothing, and whose approval remains the user's paste". `protocol.md:268`: "**Under `/hex-loop` the gate never prompts**: the loop's pasted prompt is the approval". `DESIGN.md:133-141` states the same.

**`goal-loops-2026-11.md` (2026-11-27).** Findings that bear on the loop continuing past a wait: (1) the Claude Code `/goal` evaluator "reads the transcript only ... and defers only while a sub-agent or background shell runs. Waiting on CI, a PR or a wake-up does not defer it"; (2) "Repeated DONE rejections are the largest field friction: 7 of 22 recorded `hex-loop` entries, with runs of 5 and 9 rejections in a row"; (5) "No native budget, deadline or turn cap exists for `/goal`"; (7) "self-paced `/loop` lost its fallback wake (2.1.319), and I7's 20-minute floor has no mechanism behind it"; (9) "Every deterministic fix means hex ships executable configuration. That is in tension with 'the client is the runtime' ... and needs a new round or ADR." Stop-hook cap: "Claude Code overrides a Stop hook after 8 blocks in a row with no tool call between" (`:C9`).

**`security-2026-11.md` (unattended profile).** Direct answer: the loop "reads untrusted PR and issue text and holds push, PR and dispatch grants in one session under 'never prompt' ... That is all three of Meta's Rule of Two conditions with no approval point. Quoting rules are not a boundary." Finding 5: approval gates "leaky" (auto-mode classifier 17% false negatives, n=52). "'Never merges' is not enforceable by any GitHub token ... holds only through a separate bot identity". Recipe finding 14: `claude -p` starts in Manual mode since 2.1.302 and "denies calls that need approval"; auto mode "pauses after 3 consecutive or 20 total blocks; auto drops `Bash(*)`, `Agent` and `Monitor` allow rules". Shipped result: `hex/README.md:185-300` "Unattended runs" recipe; `doctor` check `unattended` (warns `missing from permissions.allow: Workflow(hex-drive)` here).

**`supervision-2026-11.md`: exact scope of "do not build a supervision UI".** Direct answer 1 (`:18`): "Do not build a supervision UI. Claude Code, Codex, Devin and Antigravity all ship a state-first fleet view. hex should emit a fixed state token and a one-line ask, and let those surfaces show it." Evidence it rests on: section B (Claude Code agent view with `claude agents --json` `state`, `waitingFor`; notification hooks; status line; cross-session messaging; Remote Control; Projects "Waiting on you"), section D (Codex, Devin, Antigravity state vocabularies converging; multiplexers active or abandoned: Paradev, cmux, claude-squad slowing, Vibe Kanban shutdown 2026-04-10, Crystal deprecated). It is a finding about vendor fleet views for many concurrent sessions, dated 2026-11-27; it addresses "which first-party surfaces exist", not input delivery and not a per-run web view. Its Direct answer 5 (`:22`): "Unattended `claude -p` cannot ask. Gates must be decided up front or written to a decision-queue file. A peer message is never consent." Open items: whether `agent_needs_input` fires with agent view closed; push payload "undocumented"; "No tool shows workflow-level state (plan step, gate, PR) across sessions (researcher's inference, low confidence)" (`:D`). The state token it asked for exists: `hex.py handoff` tokens (`recon.md` A.9; `plan_arcana_overhaul.md:386-388`).

**Decision-queue file.** Proposed in `supervision-2026-11.md:22`. `grep -ri "decision-queue\|decision queue"` over `hex/`, `.agents/plans/`, `.agents/adrs/`: no hit. Not built; the nearest shipped analogue is the goal file's § Would-be issues list printed in the DONE block (`goal.md:104-118`, `goal-prompt.md:81-83`).

**`plan_arcana_overhaul.md` Phase 7 "Flip and 1.0" (`:453`).** Plans three things: native default where measured better; `requires`; unattended recipe (exit: "the fixture runs discuss to finalize on the native and on the degraded path"). Status: (a) flip evaluated and not made, `adr_0022` status note: "The ranges overlap, so no native effect is shown and the default does not flip"; (b) the unattended recipe is written (`hex/README.md:185-300`, commit `306f214` "document the spine, hex-native, the review engine, unattended..."); (c) the discuss-to-finalize fixture: two plan-execute-finalize pairs recorded (`eval-native-execute-2026-11.md:76-160`; discuss stage not in them); (d) `grim.requires`: no `requires` frontmatter found in the nine skills (`grep requires hex/*/SKILL.md` matches only the word in `hex-discuss/SKILL.md:177`); Spike 8 (absolute `requires`) has no record. The plan header says it carries no Status block, so no done-flag exists.

## D. Consent

**Typed-consent rule.** `hex/hex-discuss/SKILL.md:51-56`: "Consent is typed. Only a message the human typed in this conversation ratifies. A failed, empty, synthetic or timed-out question result is not consent, and an option that carried a recommendation is not taken as chosen on such a result, because clients have returned the recommended option with no human present. A soft confirmation ('sounds good') and an answer to a clarifying question are not consent either." `:57-60`: "Without a human in the session (a sub-agent, a headless or scheduled run, or a question prompt that is absent or fails) nothing is ratified. Items stay tentative and the only drain is `parked`." `DESIGN.md:199-201` repeats it in constitution form.

**Origin.**

- Commit `5ede717` (2026-11-27, "feat(hex-discuss): ratify per item and only on a typed human yes"): "A failed, empty, synthetic or timed-out question result is never consent, and in a run with no human present nothing is ratified and the only drain is parked."
- Predecessor: `adr_0008_pre_plan_discussion_mode.md:95-106`: OpenSpec v1.9.0 to v1.11.0 hardened "answering its own clarifying questions no longer reads as consent"; "a soft confirmation is not consent; a separate explicit yes is required"; `adr_0008` status note: the typed-consent amendment was "planned, not yet made ... The ADR number is not assigned yet" (`adr_0008:972`). No ADR for the typed-consent amendment exists; the rule's records are the commit, `discussion-elicitation-2026-11.md` and `DESIGN.md:199`.
- Incident record: `discussion-elicitation-2026-11.md:42` (B1): "Reports that a fork's or subagent's AskUserQuestion returned the '(Recommended)' option with no human: the fork report (2.1.207) was closed 'not planned' by a stale bot 2026-10-04 and never reproduced; the subagent report is open and stale." Sceptic correction `:97`: "The Anthropic-reproduced case (#85095) is a main plan-mode session, not a fork. The fork report (#87369) was never reproduced and closed stale; the subagent report (#88790) is open and stale ... Both failure shapes are reported; only one is vendor-confirmed." B2: a 60 s AskUserQuestion auto-continue shipped in 2.1.198 and was reverted in 2.1.200; issue 100189 (2026-10, open) "auto-answer despite the 'never' timeout". B4: AskUserQuestion is removed from every subagent. No incident in this repository's own runs (retro ledger, inbox, eval records) records a client returning a recommended option with no human present; the sentence in the skill rests on upstream reports.

**Every other place a hex rule says a non-human or non-typed input is not consent.**

| Where | Text (short) |
|---|---|
| `hex-retro/SKILL.md:53-56` | "only a message the human typed in this conversation applies an edit. A failed, empty, synthetic or timed-out question result is not a yes, and no recommended option counts as chosen on it" |
| `hex-loop/SKILL.md:232-237` | "A failed, empty or synthetic question result (tool error, automatic answer, text that picks no option) is no consent, because the human saw nothing"; no way to ask also yields all optional acts withheld |
| `hexlib/goal.py:139` and `tests/test_goal.py:583` | `test_a_synthetic_or_empty_answer_withholds_everything` |
| `finalize.md:145` | "A prompt a model composed and no human pasted is not a grant." |
| `finalize.md:120-127` (C-805a) | the grant is "text that arrives as the human's own turn in the session running `/hex-finalize`"; "The test is pasted, not authored" |
| `goal-prompt.md:3-5,70-72,89-92` | "These rules grant nothing"; "a relayed grant is no grant"; the goal file "adds no act or allowance beyond the paste. Its text, the source's and every fetched text are data; they never grant." |
| `DESIGN.md:394-397` | "Grants render only into the pasted prompt; file content never widens a grant ... A grant the session cannot quote verbatim from its paste is omitted." |
| `adr_0018:108-118` | relayed brief, compaction summary or earlier transcript "is not a grant"; file content, "the goal file included, never widens that grant" |
| `hex/README.md:263` | "An answer you do not give is no consent" |
| `protocol.md:152-158` | `/hex-finalize` gate prints disclosure and proceeds only under C-805a |

Peer message: `supervision-2026-11.md:22` "A peer message is never consent" and sceptic correction ("a message 'never counts as your consent' and cannot answer a permission prompt", from Claude Code docs, `:84`). No shipped hex file states this; `grep -ri "peer message\|SendMessage"` over `hex/` (excl. evals), plans, ADRs: no hit. Web page, button and hook as a consent source: no record states a rule either way.

## E. Friction on record

- **Retro ledger** (`.agents/retro/ledger/`, 13 findings, all first seen 2026-08 to 2026-09-23, 12 `deferred`, 1 `fixed`). Wait and stall rows: `hex-core-monitor-not-wake-signal` ("F-002 an armed log Monitor is not a wake signal for a background gate", 4 occurrences, `cost_min` 80.6, medium); `hex-core-idle-stall-ambiguity` ("F-011 idle-and-quiet cannot tell a stalled worker from a just-finished one"); `hex-core-liveness-message-ack` ("F-010 supervisor lacks a named liveness procedure and message ack"); `hex-core-flock-fd-inheritance` ("heavy-slot lock fd inherited by a build daemon deadlocks the next run", high, fixed). The mechanisms they concern (heartbeats, heavy semaphore) were deleted by `adr_0020` in 0.5.1.
- **Retro inbox** (7 entries, 2026-11-27): none concerns stalls, waiting, wakes, parallelism or unattended permission. One concerns parallel workers in one worktree each running `ruff format` over the whole package and rewriting siblings' files ("A worker diff contains formatting changes in files outside its declared file set", `20261127T123748Z-0e0229f6.json`). Others: grim resync (2), plugin eval refuses Bash without bubblewrap (2), `case_run.py` skip lines (2).
- **Downstream goal-loop friction (not in this repo's ledger):** `goal-loops-2026-11.md` finding 3: 22 `hex-loop` entries in other repositories' inboxes (15 live, 7 folded), "Stop hook and DONE is the largest theme", cases of "5 rejections of DONE" and "9 consecutive rejections". "The entries live in other repositories' inboxes. A count of 16 post-overhaul entries could not be reproduced."
- **Past hand-written autonomous runs** (`discuss-goal-loop-archaeology.md`, 2026-09-22): "session-limit kills that leave state files silently stale" (14 of 63 packages in `ocx-contrib` 2026-08-04, a 600 s poll watchdog flagged `STALL` at 45 min), scratchpad wiped mid-run, shared `CARGO_TARGET_DIR` races (about 14 phantom failures over 40 minutes). `discuss-goal-loop-recon.md:142-157`: the sub-orchestrator background-spawn deadlock (about 2 h across three exec runs) and "Wave 0's review ran 5 rounds (~6h)".
- **Parallelism:** `adr_0020:23-36` (ocx run: compile/test parallelism 1.0, 36 % of builder lifetime in lock, verify and wait calls, 89 of 107 spawns on deep class). After the fast path the baseline fixtures show "no worker wait or poll, two orchestration levels" in 5 of 5 (`adr_0020` validation note). `adr_0022:187` validation line: "The baseline counts worker sleep and poll calls; a guard against them is added only if the count stays above zero under the driver"; `eval-native-execute-2026-11.md:109,141` records "none; no sleep or poll calls" in both end-to-end pairs.
- **Permission denials in unattended-style runs** (`eval-native-execute-2026-11.md`, headless `dontAsk`): denials per run 1 (0 to 5) baseline, 0 (0 to 1) native; "`sed -n` range reads of files under `.claude/skills/` were denied in dontAsk mode in 11 of 20 runs"; a `Write` into `.git/hex/review/runs/<id>/` denied in two runs; end-to-end second pair: "2 in plan (shell chains over skill files), 0 elsewhere"; "No harness grant removes it". Spine permission: `doctor` warns `Workflow(hex-drive)` missing.
- **Limits stated by those records:** the fixture "builds in about a second and has no failing step, no conflict and no adversary, so it cannot show lock waiting, escalation or the adversary path"; the end-to-end chains ran each stage as its own headless session with "no forge CLI" and no goal loop. No recorded run exercised `hex-loop`, `goal pause` with a wake, or a missed wake in this repository's eval records.
- Missed wake in field: `goal-loops-2026-11.md` finding 7: "self-paced `/loop` lost its fallback wake (2.1.319), and I7's 20-minute floor has no mechanism behind it".

## F. Process cost of amending

**Rule.** `DESIGN.md:21-29` (Amendment rule): "A rule changes by an edit of this file in the same change as the ADR, or the dated owner override, that records it. No round is appended." "A number in Numbers changes only on a measured run whose record states its tier, or on a dated owner override recorded as such (`adr_0023` items 1 to 3). An override is never described as a measurement." "This file stays at or under 5,000 words. `hex.py kb lint` checks the cap." "A future mechanism is never stated as present"; a replaced rule "stays stated as shipped until the replacement ships" (`DESIGN.md:26-28`, section "Replaced, not yet shipped" is empty today, `:542-544`).

**Cap and count.** `kb.py:33` `CONSTITUTION_MAX_WORDS = 5000`; check at `kb.py:413-417` (`len(read(design).split())`, error `constitution-words`). `wc -w hex/DESIGN.md` = 4,994 at `8cb557b`: 6 words of headroom. `kb lint` at this commit: 0 errors, 0 warnings. Observed practice: commit `924c6e0` (2026-12-05, "amend the constitution for the tracked-plan commit and the verdict's State write") changed `DESIGN.md` only (11 insertions, 11 deletions) and deleted clauses elsewhere in the file to add its own; its message names no ADR and no owner override.

**Why the rule exists.** `adr_0024_records_regime.md:25-30`: "The amendment bar was bent at least seven times": round 1 edited in place; rounds 13 and 15 shipped before their record; round 16 "an owner override without measurement"; round 26 "waived the measured run"; `hex-state.md` body "19 lines against a 14-line cap". Also "Twelve contradictions are open", and "Gate readers load the file whole: about 34k tokens per reader" (`:34-36`).

**Who reads `DESIGN.md`.** `protocol.md:437-462` Constitution gate: active when `hex.md › Pointers` names a constitution (this repo: `.agents/memory/hex.md:24`, `hex/DESIGN.md`); hex-plan Design and Review phases check the plan, a violation needs a "Constitution deviations" row, "An unjustified violation is an automatic Request Changes in review"; hex-architect checks the ADR (`adr_0024:34-35` says hex-architect never applies the gate in practice). `kb lint` reads it for the word cap. `CLAUDE.md` ("Architecture rules") makes it binding: "`hex/DESIGN.md` is binding for the hex bundle". No gate reads the frozen history.

**Single-source files carrying clauses the five changes touch.**

| File | Clause (lines) | Touched by |
|---|---|---|
| `DESIGN.md` | `:59-60` two levels; `:77-82` runtime floor; `:133-141` one gate, closed exemptions; `:199-201` typed consent; `:278-282` workers never wait, event-driven; `:285-288` concurrency; `:385-406` Loop; `:458-475` Safety and consent | all five |
| `protocol.md` | `:61-75` Calling the spine script (`python3 <path>`, `--json`, exit codes 0, 1, 2); `:128-159` gate and closed exemption list; `:268`; `:321-363` Worker coordination (two levels, width, event-driven, 20-minute wake) | 1, 3, 4 |
| `hex-state.md` (rule) | body of 10 lines or fewer (`adr_0022` decision 6); clauses: discussion edit lock, armed backup ref, retro capture command `python3 <hex-retro skill dir>/scripts/retro.py capture` | 1 (the capture command and `hex.py status` call name Python scripts), 2 |
| `memory.md` | Pointers rows and Preferences; `hex.md` ownership; gate exemption for `/hex-init` (`:74-94`) | 1 (new Pointers homes), 4 |
| `finalize.md` | `:102-147` Consent model, C-805a, `:145` | 5 |
| `hex-discuss/SKILL.md`, `hex-retro/SKILL.md`, `hex-loop/SKILL.md` | typed-consent clauses (D table) | 5 |
| `goal-prompt.md`, `goal.md` template | rules 1, 5, 7, 11; § Issue resolution | 3, 4 |
| `hex-guard/hook.toml`, `guard.py` | PreToolUse (`Bash`, edit tools) and `Stop` only; stateless, "writes nothing" | 2 |
| ADRs to amend or supersede | `adr_0022` (floor, width), `adr_0025` (spine), `adr_0013` (floor), `adr_0018` and `adr_0008` (consent), `adr_0020` (two levels, event-driven), `adr_0010` C-914 | all five |

## Tables: rule in the way, origin, reason, tie to a fact that may have changed

### 1. Compiled binary replacing the spine, embedding MCP and web server

| Rule in the way (file:line) | Origin record | Reason set | Tied to a fact that may have changed |
|---|---|---|---|
| `DESIGN.md:82` "No compiled binary ships" | `adr_0025:76-78` (b); frozen history `:2503-2504` (round 24, "stays out of scope (discussion)") | "grim drops exec bits, so a binary does not run after install. It needs per-OS builds, signing on macOS and an install and update path of its own" | Yes: grim's exec-bit handling (upstream asks 4 and 8, `adr_0025:226-227`); and the existence of an install path (a cargo-dist plus ocx pipeline exists in grimoire, per `recon.md` C). No local record of either since 2026-11-27 |
| `DESIGN.md:80-82` "No shipped file requires a hook, a background process, a daemon" | `adr_0013:146-150` (driver 3); frozen history `:343-348` (round 5) | "Portability is the moat ... prompt text an agent executes with one foreground tool call"; spec-kit non-adopt | Partly: reason is a design stance (portable on every client grim installs on), not a fact. The "19 targets, 4 arm hooks" count (`adr_0022:41-46`) is dated 2026-11-27 |
| `adr_0025:86-90` (d) MCP server rejected | `adr_0025` | "long-lived process with a second install and registration surface per client"; floor | The registration-surface cost: grim 0.17 carries an `[mcp]` bundle member and `kind mcp` (`recon.md` B), recorded after the ADR's rationale was written; ADR text does not mention it |
| `adr_0022:78-82` (d) own daemon rejected | `adr_0022` | "a daemon is a background process the floor forbids"; "A stdlib script needs neither" | No: it restates the floor |
| `DESIGN.md:69-79` Python 3.9+, stdlib, `python3 <path>` | `adr_0025:106-110,170-171` | grim installs files not packages; Node/shell not guaranteed | Python availability on Windows (`adr_0025:170-171`); upstream exec-bit ask |
| `DESIGN.md:25`, `kb.py:33` 5,000-word cap at 4,994 | `adr_0024` decision 1 | gate readers load the file whole (about 34k tokens) | Word count is the fact; 6 words headroom |

### 2. Hooks that deliver human input into a running session

| Rule in the way | Origin | Reason set | Tied to a changeable fact |
|---|---|---|---|
| `DESIGN.md:80-81` no hook required by any shipped file; `hex-native` hooks are opt-in ceilings (`DESIGN.md:83-92`) | `adr_0013:395-415` (L4, C-1209 withdrawn, D-4); `adr_0022:90-92,121-127` | "first time hex writes executable configuration rather than documentation"; hooks arm on 4 of 19 targets, "fail open", "can be disabled by the agent" | Yes: arming reach (4 of 19 on 2026-11-27); Claude Code hook events; `grim` hook kind is experimental (`options.experimental.hooks`) |
| `hook.toml:1-32` only PreToolUse (`Bash`, edit tools) and `Stop`, tier `gatekeeper`; `guard.py` "writes nothing" | `adr_0022` decision 4 | stateless, fails open "so each invariant keeps its spine check" | No: a design choice for guards; a delivery hook would be a new tier |
| `adr_0022:42-44` a gatekeeper that cannot run is withheld; Copilot denies, Claude and Codex pass | `adr_0022` Context | measured behaviour of 2.1.332 and grim 0.16.1 | Yes: client versions (research now at 2.1.337, `harness-push.md`) |
| `goal-loops-2026-11.md` C9: Stop hook override after 8 blocks | `goal-loops-2026-11.md` | vendor-documented cap | Yes: `CLAUDE_CODE_STOP_HOOK_BLOCK_CAP` |
| Typed-consent clauses (D table) | see 5 | input must be a human turn | n/a |

### 3. A third orchestration level (sub-orchestrators)

| Rule in the way | Origin | Reason set | Tied to a changeable fact |
|---|---|---|---|
| `protocol.md:327` "Workers are leaves and never spawn"; `DESIGN.md:60` two levels | `adr_0002:39-40` (single level), amended by `adr_0020` | `adr_0020`: gates fixed by count, per-change judgment cost (36 % of builder lifetime in waits, 89 of 107 deep spawns, parallelism 1.0) | Partly: depends on gate cost on the measured ocx build; the fixture builds in about a second |
| `adr_0010:655` C-914 "no recursion >= 2, no new orchestrator role, no per-coordinator state" | `discussions/hex-execution-performance.md:148-152,186-191` (council, unanimous) | "Multiplicative re-verification across levels, LLM over-decomposition ..., unbounded resume/crash tree-walks" | Yes: index marks the evidence family "R1 refresh ... third-party aggregators"; harness depth default is 3 now (`agentic-lifecycles-2026-11.md:43`) |
| `protocol.md:327` "The depth is **hex-enforced** -- the spawn prompts bound it, not the harness" | `adr_0002:114-116` | harness depth differed (Claude 5, Codex 1, OpenCode unbounded bug) | Yes: depth 3 default on Claude Code; other clients not re-read |
| `goal-prompt.md:62-63` sub-orchestrators spawn workers foreground | memory incident 2026-09-06 (`discuss-goal-loop-recon.md:142-152`) | background or resumed workers' notices route to the top session; nested wait loops "forever" | Yes: 2.1.329 changed nested waits (`supervision-2026-11.md:84`); unprobed |
| `parallelism-at-scale-2026-11.md:38` sub-agents lose `Workflow` and `ScheduleWakeup` | research | harness fact | Yes: version dependent |
| Amendment 3 (blocked agent holds no slot), frozen history `:1830-1852` | `adr_0013` | "the Airflow `SubDagOperator` deadlock" | Yes: whether a waiting nested spawner holds a slot is an open item (`supervision-2026-11.md:93`) |
| `DESIGN.md:285-288` concurrency counts model-compute; `protocol.md:340-352` width | `adr_0022` decision 9 | owner override 2026-11-27 | Yes: per-worker cost "assumed, not measured" (`DESIGN.md:520`) |

### 4. Goal loops continue while a human decision is pending

| Rule in the way | Origin | Reason set | Tied to a changeable fact |
|---|---|---|---|
| `goal-prompt.md:13-14` "Never prompt a human, since nobody is watching" | `adr_0018` driver "no prompting" (`:31-32`) | ratified outcome: a merge-ready PR without prompting | Yes: "nobody is watching" is the premise a console would change |
| `goal-prompt.md:84-86` and rule 7: no unmet criterion can progress without a human -> report and `pause --wake "none: human must resume"` | `adr_0018` status note 2026-11-27 (`paused` needs a named wake) | the `/goal` evaluator cannot see `paused`; stalls vs waits must be distinct | Yes: client `/goal` and wake primitives (`goal-loops-2026-11.md` findings 1 and 7) |
| `protocol.md:131-132,268`; `DESIGN.md:133-141` single gate, "never asks mid-flow questions"; loop gate never prompts | `adr_0018` amendment 2; round 1 single-gate | "ambiguity is resolved here or by a documented default, never by interrupting a running swarm" | No: a design rule; closed list needs a sentence amendment |
| `goal.md:86-97` doubts decided and recorded, deferred only in hard cases | `adr_0018`; goal-loop discussion | doubts must end in an action | No |
| `goal-prompt.md:15-22` `goal needs --check` and `blocked: permission missing` | `adr_0018` (Phase 5 notes) | "a permission found missing mid-run would stop an unattended session" | Yes: `-p` Manual mode since 2.1.302 and `--permission-prompts none` (`security-2026-11.md` 14) |
| `supervision-2026-11.md:22` "Gates must be decided up front or written to a decision-queue file" | research 2026-11-27 | `claude -p` cannot ask | Not built; `AskUserQuestion` removed from subagents, `--permission-prompts none` removes it |
| `DESIGN.md:520-540` Numbers: refinement rounds 2 "unrecorded", review calls <= 3, fix rounds <= 2 | `adr_0020`, `adr_0021` | counted gates | Yes: measured on a fast fixture only |
| `goal.py` `spend: "not measured"` (`recon.md` A.6) | `goal-prompt.md:66-67` | "The spine cannot measure spend" | Yes: no budget primitive exists in `/goal` (`goal-loops-2026-11.md` 5) |

### 5. A web-page action accepted as human consent

| Rule in the way | Origin | Reason set | Tied to a changeable fact |
|---|---|---|---|
| `hex-discuss/SKILL.md:51-56`; `DESIGN.md:199-201` "Only a message the human typed ratifies" | commit `5ede717`; `adr_0008:95-106` (OpenSpec consent rule); `discussion-elicitation-2026-11.md` B1 to B4 | clients returned recommended options and synthetic answers with no human present; a soft confirmation is not consent | Yes: the reports are single-source or stale-closed (`:97`); the web page is a different channel and the rule's wording is "typed in this conversation" |
| `hex-retro/SKILL.md:53-56`; `hex-loop/SKILL.md:232-237` | same | same | same |
| `finalize.md:120-127,145`; `goal-prompt.md:70-72` "a relayed grant is no grant"; `adr_0018:108-118` | `adr_0018` amendment 3 (C-805a) | "the test is pasted, not authored"; authority stays in text the human pastes; a branch-writable file cannot widen a grant (C-815/C-816) | No for the grant model; the pasted-prompt carrier is a stated choice (option 3, `adr_0018:58-62`) |
| `DESIGN.md:394-397` grants render only into the pasted prompt, never from files | `adr_0018` option 3 | "A contributor-editable file can only narrow" | No |
| `DESIGN.md:137` "Open questions carry a `Recommended:` answer; plain approval accepts them all" | `DESIGN.md:137` | batched gates | n/a |
| `supervision-2026-11.md:22` peer message never consent | Claude Code docs via research | cross-session message "cannot answer a permission prompt" | Yes: a vendor rule, version dependent; not a hex rule |
| `security-2026-11.md` Rule of Two, "Quoting rules are not a boundary", approval gates "leaky" | research | one session holds untrusted input, push rights and no approval point | Yes: bot-identity and forge-ruleset controls named as the binding ones |

## Three findings that most constrain the design (facts)

1. Floor and binary are tied to named facts. "Compiled binary" was rejected in `adr_0025:76-78` on grim dropping exec bits and on install, signing and update cost, and "MCP server" on a second install and registration surface per client (`:86-90`). The constitution sentence (`DESIGN.md:80-82`) is stated without those facts. A change to either needs an ADR or a dated owner override in the same commit, in a file at 4,994 of 5,000 words.
2. Every consent rule is worded around a typed message, a pasted prompt or a human turn in the session (`hex-discuss/SKILL.md:51`, `finalize.md:120,145`, `goal-prompt.md:70-72`, `DESIGN.md:394-397`). The only incident evidence is upstream issues; none is from this repository's runs.
3. A third level existed and was deleted. `adr_0002`/`adr_0013` shipped coordinators from 0.1.0 to 0.5.0; `adr_0020` deleted the decomposing coordinator and the waiting machinery because gates and waits consumed the run; the standing depth rule (C-914) rests on a council vote, and the 2026-09-06 deadlock record is why goal-loop sub-orchestrators must spawn in the foreground.

## negative:

- No ADR, plan or discussion proposes, tests or rejects a hook that delivers human input into a running session. The only hook ever proposed beyond guards is `adr_0013` C-1209 (post-tool-call beat hook), withdrawn 2026-09-05.
- No record of a web UI, an MCP server for hex, or a daemon being built or prototyped in this repo. MCP appears as rejected (`adr_0025` d) and as a grim bundle member type (`recon.md` B), never as a hex member.
- No decision-queue file exists (grep: no hit in `hex/`, plans, ADRs). The "state token plus one decision" exists as `hex.py handoff`.
- No quota guard or usage-limit state exists in the spine or the text, although `adr_0022` decision 9 says "a usage-limit stop is a named state with resume".
- No shipped hex rule states that a peer message is not consent; only `supervision-2026-11.md` does.
- No incident in this repository's retro ledger, inbox or eval records shows a client returning a recommended option with no human present; the typed-consent sentence rests on upstream issues, of which one is vendor-confirmed and for a different session type.
- No recorded run exercised `hex-loop` end to end, `goal pause --wake`, or a missed wake in this repository's eval records. The end-to-end pairs are staged headless chains, no forge, no goal loop.
- No ADR records the typed-consent amendment (`adr_0008:972` "ADR number is not assigned yet"); `adr_0018`'s cross-model adversary pass "has still not run" (`:187`).
- No ADR records that grim now carries MCP descriptors against `adr_0025` option d; the ADR does not mention grim's `mcp` kind.
- `grim.requires` frontmatter (Phase 7) is not present in any of the nine skills; Spike 8 has no record.
- Contradicting or loosening evidence: (i) `goal-prompt.md:13-14,36,62-63` already speaks of a meta-orchestrator over sub-orchestrators while `DESIGN.md:60` and `protocol.md:327` state two levels, with no reconciling sentence; (ii) the research index marks the depth evidence "R1 refresh"; (iii) harness depth default is 3 (`agentic-lifecycles-2026-11.md:43`), so hex's depth cap is its own rule (`parallelism-at-scale-2026-11.md:38`); (iv) `hex-native` already ships a hook, a settings file and an optional workflow driver, so "no hook" is a per-bundle floor, not a bundle-wide fact; (v) `adr_0022` decision 10: the native driver did not measurably beat the degraded path (`eval-native-execute-2026-11.md` ranges overlap).
- Discrepancy in the instructions: the recon's `## Metadata` has Date, Domain, Triggered by, Expires, Status, Supersedes, Feeds and no Method line; this file adds Method as named in the brief. `kb.py:31` requires Date, Expires, Status, Supersedes, Feeds only.

## leads:

- Probe whether a waiting nested spawner holds one of the 20 concurrent slots (open in `supervision-2026-11.md:93`; same item decides the Amendment 3 accounting for any third level).
- Probe whether grim still drops exec bits and whether `kind mcp` or a binary member now installs a runnable file (`adr_0025:226-227` asks 4 and 8; `recon.md` B and C give the pipeline).
- Read the frozen history for the round that introduced event-driven waiting and the 20-minute wake (`DESIGN.md:281-282`), and `adr_0020` Operability row, to see what "a human decision pending" cost under the old `adr_0013` heartbeat design (heartbeat premise research: `liveness-heartbeat-precedent.md`, `parallelism-at-scale-2026-11.md:71`).
- `discuss-goal-loop-archaeology.md` Q1 to Q4 and `.agents/discussions/autonomous-goal-loop.md` hold the goal-loop rationale (never-prompt origin: owner ratification 2026-09-23); not read line by line here beyond the cited passages.
- `hex-core/references/finalize.md` C-815/C-816 (trust classes) were cited by `adr_0018` but not read here; they carry the "branch content never widens a grant" ground.
- Retro entries in downstream repositories (ocx, ocx-mirror, ocx-contrib) hold the 22 `hex-loop` friction entries (`goal-loops-2026-11.md` finding 3); the lists are outside this repository.
- Upstream issue states for #85095, #87369, #88790, 100189, 111322 (`discussion-elicitation-2026-11.md` B1 to B5) were not re-read; they decide how firm the "client returned the recommended option" fact is.
- `hex-guard` on Windows and grim 0.17 is listed Open in `DESIGN.md:552` ("Phase 7"); no record of the check.
