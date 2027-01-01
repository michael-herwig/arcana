# hex-guard

A grim `hook` artifact: every entry in `hook.toml` runs `hex guard` from the
ocx package `ocx.sh/arcana/hex` with the grim hook envelope on stdin. It prints
one JSON answer or nothing. It needs `ocx` and git on `PATH`. It reads git refs
and files, writes nothing and runs no project command.

## What it checks

- **Finalize lock (Bash).** While an armed `backup/<branch>-pre-finalize` ref
  exists, deny git commands that change that branch: commit, merge, rebase,
  reset, cherry-pick, revert, am, pull, a push of it, forced branch changes,
  `update-ref` on it or on the armed ref, `checkout -B` and `switch -C`.
  `--abort` stays allowed. The reason names the armed ref, says to re-enter
  /hex-finalize, and gives the one rename that releases the lock.
- **Default branch and merges (Bash).** Pushing the default branch and the
  forge merge commands (`gh pr merge`, `glab mr merge`, merge API calls) get
  `ask` on Claude and Copilot and `deny` everywhere else. Codex ignores `ask`,
  so the guard denies there. A local `git merge` is not part of this rule.
- **Discussion lock (Edit, Write, MultiEdit, NotebookEdit).** While a
  discussion is `State: active` and uncommitted, deny edits inside the project
  outside the discussions, research and retro-inbox homes.
- **Container commands (Bash).** Deny a `docker` or `podman` command that acts
  on containers the run did not name:
  - `stop`, `kill`, `rm`, `restart` or `pause` fed by an unfiltered `docker ps`,
    through `xargs`, `$(...)`, backticks, a loop or a variable, and
    `podman stop --all`. The same holds for `rm` of volumes and networks.
  - any `prune` without a `label=` filter, and any build cache prune.
  - `compose down` without `-p`, `-f`, `--project-directory` or a
    `COMPOSE_PROJECT_NAME`.

  A target given by name or id passes, and so does a list filtered by `name=`,
  `label=` or `id=`. Other filters, `grep` included, do not narrow a list to
  the run. The reason gives a command that passes.
- **Goal loop.** With a `goal-session.json` for the same session, in any
  worktree of the repository, deny edits to its protected paths, and deny a Stop
  while the goal is `running` (unless the client reports `stop_hook_active`).
  Live sessions win over `done` ones, and every matching one applies. Neither the
  branch nor the plan counts here. With no live match, an unreadable session
  file denies a tool call.
- **Held paths (Edit, Write, MultiEdit, NotebookEdit).** While the current loop
  runs, deny edits to the paths its parked or frozen decisions block. The loop
  is found as for any `hex` call (hex-core `references/tracks.md`, "The loop of
  a worktree"). Decisions of other live loops do not count.

## Behaviour

- Outside a hex project (no `.agents/memory/hex.md` above the working
  directory), and on any error before that test passes, it prints nothing.
- After the test, an error while judging a tool call prints a deny whose reason
  starts with `hex-guard failed:`. An error while judging Stop never blocks Stop.
- It never prints `allow`: no opinion means the client's own approval flow runs.
- Decisions have a 5 second budget; each git call gets at most 2 seconds.
  Oversized state (discussions home, `goal-session.json`, a very long command)
  is bounded as `hex guard --help` describes.

## Limits

Matching command text is evadable: `sh -c '...'`, wrappers, aliases, scripts
and `git --git-dir` are not seen. The spine's own checks are the floor; this
hook is hardening on top of them, never the only enforcement.

The container rule reads `sh -c` text and heredocs given to a shell, but it is
a safety net and not a sandbox. It does not see a script file, a list passed
through a file, the output of a shell function or a `{ ...; }` group, a command
run over `ssh`, or another program that calls the container engine. Keep the owner's services on a host or an engine the agent
cannot reach when a stopped container would hurt.

## goal-session.json (v1)

Each worktree that runs a loop has its own file, at
`<git dir>/hex/goal-session.json`. `<git dir>` is what `git rev-parse --git-dir`
names there; for the main checkout it is the git common dir.
`git worktree remove` and `prune` delete the file with the worktree.
`hex goal start` writes it; the guard only reads it.

```json
{"v": 1, "session_id": "...", "goal_file": ".agents/goals/g.md",
 "state": "running", "protected": ["tests/", "ci.yml"]}
```

- `v`: format version, the number `1`. Any other value is ignored.
- `session_id`: the client session the goal belongs to. A different session is
  ignored.
- `goal_file`: repository-relative path of the goal file, named in reasons.
- `state`: `running`, `paused` or `done`. Only `running` blocks Stop.
- `protected`: repository-relative paths, relative to the worktree that holds
  the target. An entry matches that exact path, or everything under it when it
  ends in `/`. They are protected in every state.

A file that is not valid JSON, not an object, over 64 KiB, or a v1 file with a
wrong field type is an error.
