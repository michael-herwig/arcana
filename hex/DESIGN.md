# hex constitution

The binding design rules of the hex bundle, true of the shipped
text today.

## About this file

- It governs how hex is built and is never installed. Plans, ADRs and
  reviews of the bundle are gated against it through the `Constitution:`
  Pointers row ([constitution gate](hex-core/references/protocol.md#constitution-gate)).
  It states each live rule once; detail lives in the owning shipped file.
- The old file's rounds are frozen at
  `.agents/history/hex-design-2026-11.md`, where older `DESIGN.md:NNN`
  citations and round names resolve; no gate reads it.
- New records cite this file by section heading, never by line.

## Amendment rule

- A rule changes by an edit of this file in the same change as the ADR, or
  the dated owner override, that records it. No round is appended.
- A number in [Numbers](#numbers) changes only on a measured run whose record
  states its tier, or on a dated owner override recorded as such
  (`adr_0023` items 1 to 3). An override is never described as a
  measurement.
- This file stays at or under 5,000 words. `hex kb lint` checks the cap.
- A rule a later ADR replaces stays stated as shipped until the
  replacement ships ([Replaced, not yet shipped](#replaced-not-yet-shipped)).
  A future mechanism is never stated as present.

## Shape

- **Members.** The `hex` bundle ships eleven `hex-*` skills and one rule,
  `hex-state`. Names use dashes on every client.
- **Orchestrators.** `hex-plan`, `hex-execute`, `hex-review` and
  `hex-architect` are the four orchestrators; the single-gate rule and the
  upkeep step apply to all four. Three are tiered: `hex-plan`, `hex-review`
  and `hex-architect` classify a tier, resolve overlays and dispatch to a
  tier file; `hex-execute` has none of these.
- **Thin dispatchers.** A tiered skill ships `SKILL.md`, `classify.md`,
  `overlays.md` and `tier-{low,medium,high,xhigh,max}.md`. `SKILL.md`
  dispatches; phases live in tier files, and text `hex-plan` and
  `hex-architect` share lives once in `hex-core/references/phases.md`.
  `tier-max.md` links into `tier-xhigh.md` and writes out only its additions.
- **Single source.** Each contract has one definition site in
  `hex-core/references/`; every other file links it or adds a one-clause
  qualifier. `protocol.md` is the spine, `loop.md` owns the Review-Fix
  Loop, and `hex-core/SKILL.md` indexes the other owners. Moved text moves
  whole `##` sections with their headings.
- **Load only what runs.** A mode opens a topic file only when a running
  phase needs that contract (`protocol.md` load map). Persona files open
  only for roles in the resolved spawn set. A `reviewer` reads
  `severity.md` only; a `simulator` reads `verify.md` only.
- **Capability classes, never model names.** Shipped files name the classes
  `light`, `standard`, `standard-high`, `deep`. The one class-to-model
  example is the "on a Claude harness, for example" line in `models.md`.
  Harness and skill names appear only as examples of how hex invokes
  something. Literal models are values a user sets.
- **Workers** are role files (`workers/*.md`). The brief carries the role
  text, or names the role's generated agent where current.
  Two levels: orchestrator and leaf workers, which never spawn; a goal loop adds one above (`protocol.md`).
  Workers return structured results; the orchestrator synthesises.
- **Handoffs** are prose sections that mirror the command graph; a mode on
  the spine ends with the lines `hex handoff` renders.
- **Plan fields.** A field's presence is the signal; there is no
  schema-version marker, except the tier-grammar shift below.
- **The rule is hardening.** No behaviour depends on the `hex-state` rule
  being present. A new mode adds its clause to the rule through its
  own ADR.

## Runtime

- The `hex` bundle ships markdown. Its spine is the `hex` binary of the
  ocx package `ocx.sh/arcana/hex` at the bundle's exact version (`status`,
  `plan`, `finalize`, `config`, `width`, `handoff`, `doctor`, `kb`,
  `worktree`, `brief`, `next`, `goal`, `agents`, `review`, `retro`,
  `guard`, `version`, `mcp`; never writes into a skill directory).
  `protocol.md` § Calling the spine owns how a mode calls it; a mechanism
  it owns has no prose copy.
- The client is the runtime for everything else. Core skills need `ocx`
  and run the spine as one foreground command; none needs a hook, a
  background process or a named client primitive (`adr_0029`). The MCP
  server, console and daemon are opt-in.
- **`hex-native`** (opt-in bundle, grim 0.17+) ships the `hex-guard` hook,
  `hex-permissions` settings and nine generated worker agents (tool
  allowlists, no model). At the tool call the guard denies raw git
  mutations of a branch under finalize, edits under a discussion lock and
  edits to a running goal loop's protected paths; it asks before a
  default-branch push or forge merge (denies where `ask` is unsupported)
  and holds a running loop's session at Stop once per turn. It fails open
  outside a hex project or when it cannot run, so each invariant keeps its
  spine check. `hex doctor --fix`
  writes the spine's allow rule into the project's `settings.local.json`.
- **Driver.** `hex-core/workflows/drive.js` is optional: `doctor --fix`
  copies it to `.claude/workflows/hex-drive.js`, and `hex-execute` launches
  it where the client has saved workflows. Elsewhere the same briefs run
  in batches from `hex next`. The driver holds no state.

## Knowledge and state

- **Two layers.** Facts about the project (how to verify, conventions,
  architecture rules, git and release conventions, build jobs, the
  constitution) live in the project's own context files. hex points at them
  and never authors them as hex config; undocumented verification is
  detected once and `/hex-init` suggested. Layer 2 is one swarm memory file,
  `.agents/memory/hex.md`, owned outright by hex
  ([`memory.md`](hex-core/references/memory.md)).
- **`hex.md`** is plain markdown, read by a model (the spine reads only its
  Pointers rows and config block), found by upward search (a missing file means shipped defaults). Sections:
  `## Pointers` (skill-managed cache of discovered locations, never
  authoritative), `## Preferences` (user-owned; written only by `/hex-init`
  with consent; one fenced `yaml` config block), `## Memory` (active state
  only; lessons move to `hex-archive.md`).
- **Staleness.** Memory holds pointers, not copies. A skill acting on a
  pointer checks its target first, re-discovers on a miss, and re-points in
  the same run. Each orchestrator ends with an upkeep step that sweeps
  drifted pointers and updates `## Memory`, never `## Preferences`. Other
  skills write upkeep only where their
  contract names it.
- **Destinations.** The user chooses where a persisted fact lands: project
  context if any agent needs it, `## Preferences` if only the swarm does;
  never both. Product knowledge never lives in `hex.md`.
- **Homes.** `.agents/` is the default home for plans, ADRs, research,
  discussions, goals and worktrees where project context names no other. A
  new directory under it is not a constitution deviation.
- **Git as state.** State is derived from git and files, never narrated.
  `memory.md` § Version control owns the table of which hex paths git
  tracks. Exactly two paths are hex's to ignore: the worktree home and the
  retro inbox, which writes its own `.gitignore` reading `*` from its first
  entry. hex never ignores `.agents/` wholesale.

## Gates and approval

- **One approval gate.** Each orchestrator has exactly one approval point,
  before work starts, and never asks mid-flow questions. The gate announces
  the resolved config, each item attributed to one source from a closed
  list (`protocol.md`); disclosures print
  inside it and add no mechanism. Open questions carry a `Recommended:`
  answer; plain approval accepts them all.
- **Exemptions.** A closed list of five skills,
  each grounded in `protocol.md`: `/hex-init`,
  `hex-discuss`, `/hex-loop`, `/hex-retro`,
  `/hex-finalize`.
- **Spawn selection.** Three inputs, later wins: the shipped tier baseline,
  project hints from `## Preferences`, the user at the gate. Hints populate
  phases and never define them. Skills never hardcode a spawn list beyond
  the tier baseline.
- **Constitution gate** (opt-in). Active only when project context names a
  constitution, cached in `hex.md › Pointers`; hex ships none.
  The gate reads only the file the pointer names.
  `hex-plan` checks the plan, and each violation needs a Constitution
  Deviations row. `hex-architect` checks the ADR, and a deviation is
  justified in the ADR. An unjustified violation is an automatic Request
  Changes in review.

## Tiers and models

- **Five tiers plus `auto`** (`adr_0017`): `low`, `medium`, `high`, `xhigh`,
  `max`. `auto` picks the lowest tier that fits, `low` to `xhigh`, and shows
  its reasoning at the gate. `max` is explicit only (`--tier=max`, or a plan
  whose Status says `Tier: max`), never auto-selected. The tier vocabulary
  is fixed; only tier content (counts, inherited baseline) is
  project-redefinable through `tiers`.
- **`low`** is inline: the orchestrator is the worker and spawns nothing.
  Its classifier row is one file, at most 30 lines, no structural marker,
  no security-sensitive or hot path.
- **Research axes.** Plan and architect classify by the lowest band that
  fits; higher only when the user names it. Research defaults to 0 or 1
  axis; `xhigh` runs 3 only when the user names the tier. `max` adds every
  configured adversary, five axes with `competitive-research` mandatory, and
  four `simulator` patterns, in the `tier-max.md` of plan, review and
  architect; review's adds a known-pitfall researcher.
- **Legacy reads.** A plan without `- Tier-grammar: 5`, or a Preferences
  block at config vocabulary v3 or lower, is shifted one tier up on read and
  disclosed; at v4 or lower, old class names map to `standard` and `deep`.
  Never rewritten or refused.
- **Model classes** (`models.md`): `light` (search, inventory, mechanical
  edits), `standard` (default: steps, fixers, seats, researchers,
  simulators), `standard-high` (escalation, plan-marked steps), `deep`
  (architect, plan design, last-resort escalation; `deep` seats only on
  request). Tier scales seat counts, never a class. A class above its row
  has a stated reason.
- **Instantiation.** `/hex-init` writes each class as an agent definition
  with `model` and `effort`. Every spawn sets `effort`. Announce blocks print
  each spawn's resolved model.
- **Escalation is the orchestrator's alone**, on repeated failure of the
  same step (returned incomplete, or output rejected; a red TDD phase is
  not a failure): retry at the same class with the failure attached, then
  one class up, then defer as residue. Workers never escalate themselves.
  Plan marks reach `standard-high` only, on at most 1 in 4 pipelines.

## Discuss

- `hex-discuss` has no tiers and one approval gate, at the drain.
- At entry it sends a two-lane wave (codebase recon, prior-art scan) after
  its first answer, not re-fired on resume. Automatic spend stays within
  the default gear (at most 3 concurrent researchers), announced. More is
  the user's choice through a lane multi-select (a spend confirmation, not a
  gate), at most 12 per expansion.
- Only a message the human typed ratifies; a failed, empty or synthetic
  question result never does, and without a human the only drain is
  `parked`. Items carry an origin and a status (`settled | tentative |
  open`); a yes settles the listed items only. `hex-plan` reads settled
  items as requirements and the rest as assumptions or open questions. At
  most 10 questions unless the human lifts the budget.
- The drain set is closed: `plan | architect | loop | context | dropped`. A
  `loop` drain sets `State: handed-off → loop`, writes a plain `Next:` line,
  and keeps its artifact.
- It writes no project context, spec or plan; `hex.md` rows exist only
  after the gate, and a surfaced convention is proposed at the next
  `/hex-init`.
- An active discussion that is untracked or modified locks code and config
  edits (`hex-state` rule).

## Plan

- **Decomposition** (`decompose.md`). A plan is a few pipelines cut along
  contracts by structural boundary, never by feature slice. Each declares
  its file set; disjointness is checked on `(Repo, path)` pairs. Waves are a
  derived view; launch is on dependency-ready. The critical path is marked.
- **The plan table** is canonical: `Pipeline | Repo | Scope | Expected Files
  | Wave | Depends on | Marks | Status`, `Repo` only when federated. Legacy
  columns are read and ignored.
  Run state is derived from git (`hex next`; `Hex-Step:` and `Hex-Plan:`
  mark a committed step); the Status column records `merged` and `failed`, and
  is the record only for a federated plan.
- **Plan State:** `planning → plan-approved → executing → review → done`;
  federated plans add `landing` before `done`. `kb lint` checks it.
- **Requirements** carry stable `C-###` and `S-###` ids, checked at plan
  review, the contract wave and the convergence check. At most 3
  `[NEEDS CLARIFICATION]` markers per artifact. Plans above `medium` state
  "Shippable after wave: N". Dependencies, Rollback and Risks are
  tier-scaled.
- **Plan and ADR review.** Each decision is reviewed once. A one-way-door
  ADR gets the design panel plus the adversary. A plan from an accepted ADR
  runs no research or architect on its decisions and gets one `standard`
  seat on its decomposition; any other plan or ADR gets one `standard`
  seat. Artifact loops run one round, plus one re-validation only after a
  fixed Block finding.

## Architect

- `hex-architect` has the full five-tier grammar and the tiered shape. It
  produces ADRs and system designs where project conventions say, else
  `.agents/adrs/adr_NNNN_<topic>.md`, and discovers conventions, golden
  paths and NFR baselines from project context; it hardcodes no rule
  table.
- A research axis is skipped only when an unexpired research artifact or an
  accepted ADR covers it, read from the file on disk.

## Execute

- **Pipelines** (`adr_0020`) run in parallel, one worktree each; each step
  is a fresh agent that follows `hex brief` and commits through
  `hex worktree commit`, with no merge, review or gate between steps.
- **Contract wave.** Stubs plus contract tests for every pipeline, committed
  once before any pipeline starts. `worktree commit` refuses a path outside
  the pipeline's declared files. A free-text task goes to `/hex-plan`.
- **Step feedback is the only inner check.** A behavioural step runs the
  tests it wrote or touched, once, with the narrowest command, never the
  gate wrapper; zero selected tests is a failed check. A non-behavioural
  step runs nothing.
- **Two full gates per run**, fixed by count: integration (after all
  pipelines land, concurrent with the review) and release (`/hex-finalize`,
  fresh, no cache, plus hooks and lint over the final range). With a
  `Full suite:` Pointers row, a selective test command and a readable forge
  run, a gate runs the selective command over the whole branch and the proof
  is that CI job, green on the pushed head (`adr_0021`); otherwise the full
  documented verification runs locally. A selective run is never reported
  as the full suite. No flag, risk or tier lowers a gate.
- **Red gates.** Integration: at most 2 fix passes; an infrastructure
  failure is rerun once. Release: one fix pass and one re-run, plus one run
  after a base advance. Then the user.
- **`--no-verify`** on every commit and merge on a hex-owned branch; the
  brief states that the exit gates satisfy the project's
  verify-before-commit instructions.
- **Hub and generated files** (lockfiles, baselines, goldens) are never
  committed by a pipeline; they are regenerated once at integration.
- **Workers never wait** on a lock, a gate or a poll; one that would wait
  returns. Heavy or exclusive tools are gate-only. Nothing adds a
  worker-side lock.
- **Orchestration** is event-driven: the main loop only dispatches and
  merges; slow work runs in the background. The fallback wake comes at most
  every 20 minutes and treats a worker with no notice as a
  failed step.
- **Concurrency.** At most `hex width` workers at once (`max-workers`,
  default `auto`: ready work, cores, RAM and disk decide); a larger phase
  runs in announced sequential batches. Live pipelines also stay inside
  the parallel build budget (`protocol.md` § Worker coordination).
- **Branches and worktrees** (`worktree.md`). One feature branch per plan
  (the checked-out non-trunk branch, else `hex/<plan-slug>`; recorded in
  the plan); one branch and
  worktree per pipeline, `hex/<plan-slug>--<slug>`, under the worktree home
  (default `.agents/worktrees/`). A merge needs the pipeline's diff inside
  its declared file set, runs in topological order, stages by name, and runs
  a fail-closed foreign-file check. A conflict gets one fix pass, never a
  loop. Cleanup uses `git worktree remove` on a tree verified clean, never
  recursive deletion.
- **Builders** return a needed change outside their files as `path:line`,
  never copy that code.

## Review and adversary

- **One review after all pipelines land** (`loop.md`, `adr_0028`). With a `finder`
  (a client review skill named in Preferences): the finder, the adversary,
  the spine's model-free gates and one hex seat that checks plan
  conformance and grades every finding. Without one, or when it fails: the
  staged panel plus the adversary, seats split per pipeline plus one for
  the seams. A review
  call is round 1 plus at most 2 fix rounds. Re-checks cover the fix
  delta and the files earlier findings named (round 1's range again once
  the delta outgrows it) and run as `/hex-review --fix-round --base=<sha>`, inside their
  call. The orchestrator may add at most 2 mid-run calls for a big finished
  chunk, each over `anchor..HEAD`. A pipeline
  reviews itself only when the plan marks it.
- **Exit round.** The round that leaves no actionable finding, with the gate
  green and the convergence check Converged, writes the terminal review
  state with its Approve. A red gate never ends at `done`.
- **`/hex-review`'s writes** are the plan's Status block, append-only
  convergence rows, a branch target's review record and, on an approved,
  converged fold, the resolved spec
  file and a fold receipt. It never edits code or the diff under review, nor
  commits. `hex review verdict --plan` is the sole writer of the
  terminal review state (`done`, or `landing` for a federated plan), on
  every round.
- **Checklist.** Every review brief carries a `Checklist:` slot from
  `checklist.md`'s eight sections; a seat answers each item or marks it not
  applicable. Projects extend it through `perspectives.always`, not a file.
- **Severity** follows `severity.md` (`adr_0006`, `adr_0028`): it rises only
  with evidence; a gate finding enters at Block (secret) or Warn and is not
  dropped. Findings are fingerprinted in a ledger and `hex review
  verdict` counts them.
- **Adversary contract** (`adversary.md`, the one owner). `## Preferences`
  names the skill (example: `nox-review`, or the read-only
  `codex:adversarial-review`; a write-capable skill is not an adversary).
  Scopes: `code-diff`, `plan-artifact`. One-shot, never loops. It launches
  in the same batch as the native seats it gates, takes no `max-workers`
  slot, and the join waits for both. `max` runs every configured adversary,
  lower tiers the first available.
- **Triage.** Actionable, deferred, stated-convention or trivia. Actionable
  findings join the one fix pass; a merged pass that fails verification is
  reverted, re-run native-only, and adversary findings are deferred.
- **Waiting on an adversary.** An adversary that
  cannot produce a review (unavailable, no quota or credentials) is a
  graceful skip, never waited for. A running one is
  waited for up to its bound, by observation mode: (a) the skill's own
  bound, plus a fixed 15-minute backstop from when it elapses; (b) pollable
  output, a stall window from the last output growth
  (`limits.adversary-timeout`, default 5 minutes); (c) a blocking call, a
  fixed 15-minute wall clock, disclosed on a `Degraded:` line. A backstop is
  nominal without a settable timeout. A skill's own figures are never
  shipped.
- **Graceful skip.** Every no-review cause routes into one skip line, a gate
  result and not a blocker, prominent at `xhigh` and `max`. An empty finding
  list is never a clean pass.

## Finalize

- `/hex-finalize` takes a review-approved branch to ready-to-merge: verify,
  recompose, one gate, publish (`finalize.md`, the one owner).
- **Remote rights.** It may fetch its branch and target, force-push the one
  feature branch it was invoked on with `--force-with-lease` pinned to the
  fetched SHA, or the empty lease for a branch the remote lacks (a lease
  rejection is a hard stop), dispatch the project's
  documented release-grade workflows against the SHAs it minted, and create
  or update that branch's one pull request. It never pushes the target
  branch, never merges, never touches branch protection, and never mints or
  stores a credential.
- **Backup.** An armed `backup/<branch>-pre-finalize` ref is taken before
  the first history-changing operation and renamed inert on every terminal
  outcome. While it is armed, nothing else commits onto, rewrites or merges
  that branch (`hex-state` rule).
- **Gate.** One approval gate at the local/remote boundary on every degrade
  rung, carrying the exact recomposed commit list and signing identity.
  Under a human-pasted grant (C-805a) it prints its disclosure and
  proceeds.
- It commits the recomposed series after its gate. It never commits a fold;
  it halts on one. It adds no plan State, only one line in the terminal
  Status block. It reads a `Full suite:` CI job, never dispatches it, and
  holds the draft-to-ready flip until it is green. Without a forge CLI it
  runs local-only.
- **Forge facts** have one owner, `forge.md`. A `Forge:` Pointers row
  (`github`, `gitlab`, `none`) wins, then the host, else no forge; a URL
  path never decides. GitHub and GitLab are the shipped profiles.

## Loop

- `/hex-loop <source> [extras]` reads a settled source and the `Goal loop:`
  hint, writes one goal file and prints one paste that `goal render`
  builds and counts (at most 4,000 characters): a pointer at the goal file
  and the run rules. It asks nothing, edits no settings, and spawns,
  starts and pushes nothing; the human's same-session paste is
  the approval. Without the CLI it prints the paste from prose and names
  the loss.
- Permissions live in the goal file's § Permissions, printed as one line
  beside the paste. Only the shipped default, the human's words and,
  for local acts and `issues: on`, the `Goal loop:` hint set them; source
  text never does. The default allows finalize acts on the goal
  branch, never merge, release or a one-way door. `goal start`
  snapshots what was printed; a later edit grants nothing. Rules and local
  permissions travel verbatim into every brief; remote acts stay with the
  pasted session. A budget or deadline exists only when the human writes it.
- The pasted session commits the goal file, then runs `goal start`, binding
  the loop to it. Each worktree runs its own loop (`adr_0036`).
  DONE is `goal check` alone: every criterion ticked, criteria text
  unchanged, protected paths (CI configuration unless § Permissions frees
  it, `Protected:` entries) as at start, tree clean, PR head CI green
  where a forge answers. A waiting loop schedules a wake and runs
  `goal pause`. A needed decision is queued; the loop proceeds on its
  recommendation except at a spine-classed one-way door, which only the
  human answers (`queue.md`).

## Retro

- `/hex-retro` folds recorded friction into a committed ledger and
  proposals. It spawns nothing; its one gate is a
  structured question before a local edit. The pasted loop session commits
  its loop-mode edits.
- Capture is lock-free: a session in a hex project records one entry per
  friction event through `hex retro capture`, which the `hex-state` rule
  names; the inbox sits in the main checkout. `hex retro` reads § Thresholds
  at build time.
- Loop-mode edits are limited to path-sourced skill or rule sources; other
  targets become Memory candidates. A loop-mode edit to a protected target
  (gate text, gate code, eval cases; listed in `hex retro route`) is
  deferred as a candidate, not applied. Drafts go to the tracker of the
  artifact they name.
- Ledger rows carry an owner, a due date and an expiry; an untouched row
  past expiry expires. An accepted finding lands as a check, an eval case,
  a scoped rule or a deletion, after its source's eval cases replay green.

## Init and fold-back

- **`/hex-init`** audits project context, offers fixes in one
  consent-gated diff, writes `hex.md`, copies templates only where absent,
  keeps one marker-fenced discovery block pointing at `hex.md` and
  the commands, and checks that the worktree home is
  gitignored.
- **Fold-back** (`archive.md`, `adr_0005`). A spec is amended, never
  produced; with no documented spec home nothing happens. Recording the spec
  home at `/hex-init` is the consent. A fold needs a plan target, Approve,
  Converged and a terminal review state; it stays in the spec home,
  announces every write, halts instead of asking, and lands unstaged.

## Federation

- A plan with a `Repo` column is federated (`adr_0004`); without one, runs
  are unchanged. `hex-execute/federation.md` owns pipelines across repos:
  satellite worktrees, merge serialization, the `Hex-Plan:` trailer,
  landing order.
- One feature branch per repo, sharing `<plan-slug>`; a satellite branches
  from its own discovered trunk, never an assumed `main`.
- Only the lead's `hex.md` is resolved; a satellite's back-pointer bullet
  halts any orchestrator or `/hex-finalize` that would resolve it;
  `hex-discuss` and `hex-retro` sit outside the halt.
- Satellite writes are bounded by explicit paths and a halting pre-flight
  over all repos; the footprint is the bullet and the commit trailer. The
  orchestrator drives satellites itself, with no extra level; the cap counts
  across repos. Federated finalize is not supported.
- The lead's constitution governs; a satellite's is named as unapplied.

## Safety and consent

- **Push.** hex never pushes, except `/hex-finalize`'s
  force-push of the one feature branch it was invoked on. No mode merges.
  This is prompt text; an armed `hex-guard` hardens it and is no boundary.
- **Commit** (`memory.md` § Version control). Steps and merges commit code
  on hex-owned branches. `/hex-plan`, `/hex-architect` and `/hex-discuss`
  commit exactly the artifacts they wrote, by name, only on an explicit ask
  (a `/hex-loop` brief line, the human's words, the yes at the restate
  gate). A plan git already tracks carries that ask: at its hand-off
  `/hex-execute` commits the plan's Status writes, a tracked `hex.md` and
  `hex-archive.md` by name (`hex plan commit`, never on the trunk); a fold write still
  needs the ask. A drain to `/hex-loop` commits only on the trunk. Without an
  ask no artifact is committed and a fold lands unstaged, so `git add` is
  the approval. `/hex-review`, `/hex-retro` and `/hex-loop` never commit.
- **Consent.** A gate takes the human's own turn in the session. A queued decision may also take a `hex-gate`-signed console answer the spine verified (`adr_0031`). Other console input never consents.
- **Untrusted text** (pull requests, issues, workers) is echoed only as
  `protocol.md` § Untrusted-text echoes allows. Console frames carry nonce-fenced blocks of up to 500 and 2,000 characters (`adr_0030`). A goal loop reads forge
  text through a read-only sub-agent that returns typed fields.
- Only `/hex-finalize` dispatches workflows, and only documented
  release-grade ones.

## Configuration

- One fenced `yaml` block in `hex.md › Preferences` (`config.md`): no TOML or
  schema. The vocabulary is versioned (v7 today); v1 keys are
  never renamed; an unknown key warns once and is ignored.
- `perspectives.always` / `never` with `when:` globs resolve as
  `baseline ∪ always − never`. `tiers.<skill>.<tier>` and `workflows`
  redefine tier content for the three tiered skills; every amendment is
  disclosed.
- `limits`: `max-workers`, `loop-rounds`, `artifact-loop-rounds`,
  `adversary-timeout`. A value above its ceiling clamps and is announced on
  the `Limits:` line. `loop-rounds` and `adversary-timeout` only lower;
  `max-workers` is a preference and does not clamp.
- The `Goal loop:`, `rule:`, `verify-bypass:` and `deep-verify:` bullets are
  Preferences prose, not keys. Discuss and finalize have no key.

## Instruction budgets

- A description carries entry triggers only,
  never body prose.
- `task hex:verify` runs `hex kb lint --strict-budgets`: a breach of an
  `adr_0026` budget fails the build (SKILL.md size, description length, bare
  "never", the rule body's 10 lines, contract ids nothing reads).

## Numbers

Rows are enforced by shipped text unless marked. Sources: an ADR, a measured
run (`adr_0023`), or a dated owner decision. The `adr_0020` counts held in one baseline-tier run
(`eval-baseline-execute-2026-11`).

| Number | Value | Owner file | Source |
|---|---|---|---|
| Full gates per run | 2 | `verify.md` | `adr_0020`; "full" amended by `adr_0021` |
| Review calls per run | ≤ 3 | `loop.md` | `adr_0020`, `adr_0021` |
| Fix rounds per review call | ≤ 2 | `loop.md` | round 25 |
| Integration gate fix passes | ≤ 2 | `loop.md` | `adr_0020` |
| Infrastructure-failed gate | 1 rerun | `hex-execute/SKILL.md` | unrecorded |
| Release gate runs | ≤ 2, plus 1 after a base advance | `finalize.md` | round 25; base advance unrecorded |
| Finalize flake rerun | 1 per SHA, failed jobs | `finalize.md` | `adr_0009` C-813 |
| Re-validation passes | 1, after a fixed Block finding | `loop.md` | round 25 |
| Artifact loop rounds | 1 | `loop.md` | round 2026-07-20; `adr_0003` |
| Worker width | `hex width`; `max-workers: auto` | `protocol.md` | owner override 2026-11-27 (`adr_0022`); per-worker cost assumed, not measured |
| Parallel build budget | pipelines × jobs ≤ single-build jobs | `protocol.md` | `adr_0020` |
| Fallback wake | every ≥ 20 min | `protocol.md` | `adr_0020` |
| Plan marks at `standard-high` | ≤ 1 in 4 pipelines | `models.md` | round 25 |
| `low` tier bound | 1 file, ≤ 30 lines | `protocol.md` | `adr_0017` |
| Research axes | 0-1; 3 at named `xhigh`; 5 at `max` | `protocol.md` | round 25; `adr_0017` |
| Simulator patterns at `max` | 4 | `workers/simulator.md` | `adr_0017` |
| `[NEEDS CLARIFICATION]` markers | ≤ 3 per artifact | `hex-plan/SKILL.md` | round 4 (2026-07-19) |
| Untrusted-text echo | ≤ 120 characters | `protocol.md` | `adr_0008` C-723 |
| Adversary stall window, mode (b) | 5 min, lower only | `config.md` | round 15 (2026-09-05) |
| Adversary backstop, modes (a), (c) | 15 min | `adversary.md` | round 16, owner override 2026-09-05 |
| Discuss entry wave | 2 lanes | `hex-discuss/SKILL.md` | `adr_0008` |
| Discuss default gear | ≤ 3 researchers | `hex-discuss/SKILL.md` | `adr_0008` |
| Discuss researchers per expansion | ≤ 12 | `hex-discuss/SKILL.md` | `adr_0008` C-707 |
| Discuss question budget | ≤ 10, batches ≤ 3 | `hex-discuss/SKILL.md` | default 2026-11-27, unmeasured |
| Goal-loop paste | ≤ 4,000 characters | `hex goal` | `adr_0018` |
| Loop `refinement-rounds` | 2 default | `hex-loop/SKILL.md` | unrecorded |
| Retro thresholds and entry limits | § Thresholds, § Entry | `hex-retro/SKILL.md` | `adr_0019` |
| `hex-loop` description | ≤ 300 characters | `kb lint` | `adr_0018` |
| SKILL.md budget | ≤ 500 lines, ≤ 5,000 tokens | `kb lint` | `adr_0026` |
| This file | ≤ 5,000 words | `kb lint` | `adr_0024` |

## Replaced, not yet shipped

None today.

## Open

| Item | Owner |
|---|---|
| Unrecorded [Numbers](#numbers) rows have no ADR or dated decision. | record or drop on owner-file edit |
| Unmeasured: the panel path and the hex seat's plan-conformance check; federated reviews lack a per-repository spine ledger. | `adr_0028` open points |
| `hex-guard`: unverified on Windows and grim 0.17. | Phase 7 |
