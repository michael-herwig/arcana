# ADR: Goal loops ask only for coarse acts, never for a file edit

## Metadata

**Status:** Accepted
**Status note:** The owner gave the direction on 2027-01-01: coarse permissions such as pushing to a repository or creating one, no question about editing a file or the CI. The handling of unrecorded answers was designed by the session and is for the owner to check in the pull request.
**Date:** 2027-01-02
**Deciders:** Michael Herwig
**Tier:** high
**Conventions:** follows
**Domain Tags:** security | api
**Related:** [adr_0031](adr_0031_attested_consent.md) · [adr_0032](adr_0032_loop_autonomy.md) · [adr_0036](adr_0036_goal_session_per_worktree.md)
**Supersedes:** none in whole; amends `adr_0032` C-3203, C-3204, C-3205, C-3222 and C-3245, and `adr_0031` C-3122
**Superseded By:** N/A

One-way door: low

## Context

The goal loop of 2026-12-31 stopped for hours on four edits: two Taskfiles, a
build script, one `CLAUDE.md` and the installed skill copies. The owner
answered twice. Both answers were refused: the first was a click in a dialog,
the second `not_witnessed`, because the prompt hook ran in another directory and
had never recorded a turn on that machine.

Two rules caused it. The spine classed whole file types as one-way doors, and a
typed answer failed closed when nothing had been recorded. Neither protected
anything: the edits sat on a branch whose pull request the owner reviews.

## Decision

**C-3720 No default path rules.** A goal loop may change any file. The rules
`dep.manifest`, `dep.lock`, `build.config`, `ci.config`, `gate.files`,
`agent.config`, `iface.schema` and `licence` are gone. Existing CI
configuration is not protected by default. Goal files that name a retired key
still load, and the key has no effect.

**C-3721 What still asks.** Merge, push to the trunk, release, publish, tag and
creating a repository, unless the goal file's § Permissions allows the act.
Paths the owner fences with `Protected:` or `one-way-doors`; both are empty by
default.

**C-3722 Visibility instead of a gate.** The pull request names each CI,
dependency, build, gate and agent-config file the series changes.

**C-3723 A design question is `two_way`.** A record without paths and acts
proceeds on its recommendation.

**C-3724 Typed answers.** A picked dialog option is the human's answer. The
quote need not name the record. An answer to a one-way record is refused
`not_witnessed` only when turns of the goal session were recorded between the
record's creation and the answer, and neither they nor the transcript hold the
quote. Without a recorded turn it counts, with `witnessed: false`, and is
listed for review. Later turns or swept witness files never change the verdict.

**C-3725 Hook directory.** `hex hook` looks for the session under its root,
then under the `cwd` of the payload.

## Considered Options

| Option | Result |
|---|---|
| Keep the rules, pre-authorise all of them in the goal template | The same effect with a longer permission list the owner must read |
| Fix only the prompt hook | The loop still stops for each Taskfile edit |
| **Coarse acts only** | Chosen |

## Consequences

- A loop can change the CI workflow that checks it, and the workflow runs from
  the branch before anyone reviews it. A workflow with release secrets belongs
  behind a protected environment of the forge.
- While recording is broken, an agent could record an answer the human never
  gave. The answer shows `witnessed: false` in the pull request, and it can
  never allow a merge or a release.
- A loop that already runs gets the new rules when `goal start` runs again. CI
  paths it already protected stay protected until a new goal session.

## Not changed

`/hex-retro` still defers its own edits to gate files. An active discussion
still locks edits. `signed`, `paired` and `link` answers work as before.
