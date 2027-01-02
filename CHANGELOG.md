# Changelog

All notable changes to this project will be documented in this file.

## [0.7.4] - 2027-01-02

### Breaking

- `goal start --json` has no `unprotected` key and `goal render --json` has no `notes` key any more.

### Added

- Each worktree can run its own goal loop. `goal start --rebind` moves a loop to the worktree it runs in, and `goal status` names the other live loops.
- `Depends on` takes `<plan-slug>/<pipeline id>`, a pipeline of another plan. `hex next` lists the pipeline under `waiting` until that work is in the feature branch. Until then its committed work is not ready to merge and a review approval keeps the plan in `review`; `hex brief` also refuses a pipeline branch that lacks the work.
- `hex mcp --port`, or `HEX_CONSOLE_PORT`, gives the console a fixed port for an SSH forward. A taken port falls back to a free one with a warning.
- `hex plan lint` warns when a step says it runs before a step above it.

### Changed

- The queue gates skip decisions of another live loop, and `hex queue list` counts them instead. A signed answer, and a typed answer to a one-way decision, is refused while no session holds its goal; start that goal again to answer, or repair the worktree it was moved from.
- A goal loop may change any file, CI, dependencies, build and agent config included; the pull request names those files. It stops only for merge, trunk push, release, publish, tag and a new repository, and for paths listed under `Protected:` or `one-way-doors`. Old goal files still load; a loop that already runs gets the new rules when `goal start` runs again, but CI paths it protected stay protected until a new goal session.
- An option picked in a question dialog counts as your answer, and an answer need not name the decision id. A typed answer is refused only when your turns were recorded and do not hold it.
- A finished goal session no longer sets the rules for new decisions.

### Fixed

- `hex hook` finds the project when a launcher changes the working directory. Before, typed prompts were dropped silently and answers were refused as `not_witnessed`.
- The console link of a choice is documented with its `x-` prefix, and workers get one temp directory per worktree.
- Console: the accept button reads "Accept (a)" and no longer overflows the option list, and the recommended mark follows the option title.
- The JSON errors of the gate commands carry `error.kind`, `error.context` and `exit_code` beside the older fields, and leave out unknown members instead of sending `null`.

## [0.7.3] - 2026-12-23

### Breaking

- `hex goal needs` is gone, and so are the `goal render` flags `--grant`, `--local-grant`, `--withhold`, `--issues`, `--unprotect` and `--stop`, and `goal start --unprotect`. The § Permissions section of the goal file replaces them. A goal file without that section allows local work only; copy the section from the goal template to allow more.

### Added

- `/hex-loop` ends in one short paste for the same session: no question, no settings change, no restart. A budget is opt-in.
- `hex retro import --from <checkout>` copies hex feedback from another checkout, and `/hex-retro` does it for each `Retro siblings` row.
- The guard denies container commands that hit the whole machine, and every worker brief carries the same rule.
- `/hex-architect` amends an accepted ADR without a full design run.
- In a goal loop, `/hex-finalize` takes its permitted acts from the approved goal file.
- `nox review --exclude-path` leaves paths out of a review.

### Changed

- `hex.md` holds active state only. Lessons move to `hex-archive.md`, and `/hex-init` shortens an oversized file once.
- A step commit names its plan in a `Hex-Plan:` trailer beside `Hex-Step:`. Pipeline worktrees are named after plan and pipeline; existing ones keep working.

### Fixed

- Finalize: works in any worktree that has the branch checked out, does not rebase when the target has not moved, accepts a recomposed series that waits for its push and a branch name reused after a rebase merge, resumes a published series after its backup ref is released, and reads forge rules for branch names with a slash.
- Plans: two plans on one branch no longer mix up their steps, pipelines ordered by `Depends on` may share files, and the lint reports steps that would run twice.
- Step commits: deletions, steps without files, several messages and plans outside the plans folder are accepted. `hex brief --retry` briefs a step again, and a plan in `planning` gets a preview and no worktree.
- Review: findings keep their identity across rounds, one cap counts all rounds, a gate finding cannot be dropped, and skipped tests are recognised per language.
- nox: a review that was shown nothing is never `ok`, files under `.claude/` are reviewed, `--path` is read from `--repo`, and a codex sandbox refusal names its cause and fix.
- `/hex-discuss` keeps a tentative remark tentative and settles open points before it restates.
- Console: owner questions go through the console when one is attached, and a wait that outlives its server ends cleanly.

## [0.7.2] - 2026-12-09

### Added

- markdown in messages, own comments read, full-width inbox cards, comment targets and favicon

### Chores

- bump the hex and nox versions to 0.7.2

### Documentation

- run grim init before a per-project grim add

### Fixed

- fire the console launch hook under grim and drop --offline from hook argv

### Other

- split tests into light, release, weekly and manual tiers

## [0.7.1] - 2026-12-09

### Added

- live session state, agent activity board, comment popover and inbox pane
- show the console link at session start and ask for the console wait
- records table, live widgets, unread inbox and theme pass
- background console wait, startup sign-in link and live records

### Chores

- refresh the installed grimoire artifacts to the 0.7.0 release
- bump the hex and nox versions to 0.7.1

### Documentation

- add the hex-time element contract

### Other

- resume an already-published release and ship a catalog README

### Tests

- raise the bundle budget to 64 KiB and drop the diagram frame bench

## [0.5.1] - 2026-10-04

### Added

- fast path — parallel pipelines, counted gates, no waiting
- planning reviews each decision once

### Chores

- bump train to 0.5.1, date hex changelog
- re-pin claude, copilot harness versions
- re-pin copilot to 1.0.91

### Tests

- count opencode denials in the first agent block

## [0.5.0] - 2026-09-23

### Added

- add finalize C-805a and the /hex-loop gate exemption
- add the goal-file template and goals-home audit items
- add the goal-file writer and goal-prompt printer
- add the → loop drain target
- name the branch in I9 and resolve deferred answers
- add retro skill and friction capture rule
- add retro checkpoints to hex-loop and hex-init

### Chores

- open 0.5.0 as the next train version
- run retro over the dogfood seed
- install hex-loop and hex-retro, update skills
- re-pin claude, codex, copilot harness versions
- bump publish manifests to 0.5.0, date hex changelog

### Documentation

- record the autonomous-goal-loop discussion and research
- propose adr_0018 goal-loop prompt
- document hex-loop in DESIGN, READMEs and changelog
- record plan_hex_loop with its dogfood evidence
- accept adr_0018 goal-loop prompt
- add discussion, research and goal file
- add ADR 0019, plan and design research
- register hex-retro, DESIGN round 24
- record finalize in plan status

### Fixed

- bind the named branch tighter

### Other

- announce nox to the public index alongside hex
- update skills

## [0.4.1] - 2026-09-06

### Added

- multi-harness adversarial review
- an adversary that ran and produced nothing is a skip, not a pass
- crescent badge logo
- per-WP effective tier, runtime contracts, instruction diet
- allow model invocation of /hex-finalize
- review by join level (adr_0015)
- parallel adversary, review checklist, reviewer config (adr_0016)
- five-tier grammar — inline low, xhigh, max (adr_0017)

### Changed

- shift tier files one step up (adr_0017 C-992, renames only)

### Chores

- sync the installed hex-discuss skill
- relock against grim 0.14.0
- repo-wide Task and gitleaks defaults
- pin the opencode CLI toolchain
- exclude agent worktrees from serena and VS Code indexing
- prepare 0.4.1

### Documentation

- design record, plan, research and swarm memory
- name the one routine eyJ false positive, and credential files under neutralized
- the Reviewed anchor reaches the tip
- review-fix wall-clock RCA, resource pitfalls, dogfood benchmark
- adr_0012, adr_0013, adr_0014 proposed, with plans and swarm memory
- adr_0016 and adr_0017 proposed; DESIGN rounds 21 and 22; changelog

### Fixed

- raise the opencode contract deadline to 600s, name its failures (E71)
- re-pin the claude adapter to 2.1.263
- re-pin the copilot adapter to 1.0.83
- the copilot contract tier reads tool-visibility at its 1.0.82 recording

### Other

- verify the signed release tag, then publish nox
- prepend changelog sections instead of regenerating
- SHA-pin actions/checkout to match publish.yml
- the opencode contract deadline was the bug, not the fixture (E71)
- drop the signed-tag release gate (E72)

## [0.1.1] - 2026-07-26

### Added

- publish under the michael-herwig/arcana namespace

## [0.1.0] - 2026-07-23

### Added

- initial hex skill

### Chores

- bootstrap arcana with logo assets and placeholder README

