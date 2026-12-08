# Research: Phase 4 gate spikes (driver, guards, worktrees, rules, agents)

## Metadata

**Date:** 2026-11-27
**Expires:** 2027-02-28
**Status:** current
**Supersedes:** none
**Feeds:** adr_0022, adr_0025, adr_0026, Phase 4 of plan_arcana_overhaul
**Method:** five spikes, one worker each, real headless runs (`claude -p`, Sonnet) in throwaway projects; Claude Code 2.1.332, grim 0.16.1, git 2.43.0, Linux under WSL2; total spend about 6 USD

## Verdicts

| Spike | Question | Verdict |
|---|---|---|
| 1 | A saved workflow drives work unattended | Yes |
| 2 | A grim hook artifact carries the guards and a session-bound Stop gate on Claude Code | Yes, as a ceiling: it fails open |
| 3 | Workflow agents work in orchestrator-made worktrees | Yes with the sandbox off; with it on only through an excluded command |
| 4 | An exact-path allow rule covers the spine | Yes, one rule per install root |
| 5 | Agent definitions arrive through grim with their Claude keys | Yes |

## Facts the design uses

Driver (spike 1):

1. `Workflow(hex-drive)` alone launches the saved workflow `.claude/workflows/hex-drive.js` by name under `-p`. A permission mode without the rule is denied.
2. `-p` waits for the run and returns its result; the session gets one completion notice and does not poll. Runs longer than 37 s were not observed.
3. Workflow agents act under the session's rules. A chained command or a redirect fails the rule match, so each agent call is one plain command.
4. `args` arrive as an object and a schema-bound return comes back intact.
5. Resume by run id and a launch by `scriptPath` both need the bare `Workflow` rule. A fresh launch that re-derives finished steps from git needs neither.
6. Two agents committing in one checkout raced: one commit took both files.

Guards (spike 2):

7. `grim add` arms a project-scope hook; a plain `grim install` skips it without `--trust-workspace`. grim writes `.claude/settings.local.json` and a dispatch file under its home. `-p` loads it without a prompt.
8. A PreToolUse deny fires for the main agent, an Agent-tool sub-agent and a workflow agent.
9. `session_id` is the same for all three; `raw.agent_id` and `raw.agent_type` tell them apart. It equals `--session-id`, is visible to Bash as `CLAUDE_CODE_SESSION_ID` and to a skill as `${CLAUDE_SESSION_ID}`, survives `--resume` and changes on `--fork-session`.
10. `cwd` follows `cd`; in a session started in a linked worktree it is the worktree, and the main checkout's settings file still applies. The hook also fires for `git -C <worktree>` from the main checkout.
11. Hooks run in parallel: the guard sees the command before any rewriting hook, and a deny on the original wins.
12. Median cost of a guarded call: 21 ms (launcher about 1 ms, the rest Python start).
13. A handler that crashes, prints non-JSON or times out lets the call through. A handler that catches every error and prints a deny blocks.
14. A Stop deny continues the session with the reason shown; `raw.stop_hook_active` is true on the next stop; an always-deny gate ends after 8 blocks.

Worktrees (spike 3):

15. `Bash(git commit:*)` does not match `git -C <path> commit`. `Bash(git -C:*)` matches, and also matches a push. Write and Edit work on absolute paths in a worktree inside the project.
16. With the sandbox on, `.git/worktrees` is read-only: `git add`, `git commit` and `git worktree add` fail in a worktree. A command listed in `excludedCommands` runs outside the sandbox and works. This machine has no `bwrap`, so the sandbox cannot start here; without `failIfUnavailable` it silently runs unsandboxed.
17. `isolation: 'worktree'` bases the worktree on the remote default branch when a remote exists, so an unpushed commit is missing unless `worktree.baseRef` is `head`.
18. `EnterWorktree` with a path is refused from the repository root and for paths outside `.claude/worktrees/`.
19. 600 parallel commits across worktrees of one repository: 0 failures. Project hooks run in a worktree; `--no-verify` passes through.

Rules (spike 4):

20. `Bash(python3 <abs>/hex.py *)` and the `:*` form both match. A relative rule matches only a relative command. A wildcard glued to the path matches a copy anywhere.
21. An env prefix defeats the rule. A read-only tail (`| head`, `&& echo`) passes; a redirect to a file is denied.
22. The rule is matched against the command AFTER a rewriting PreToolUse hook. A machine with such a hook needs rules for the rewritten form.
23. Under `-p`, allow rules in the project's `settings.json` are ignored in a folder the user has not trusted; the same rule in `settings.local.json` applies.
24. `Workflow(hex-drive)` validates. An unknown allow rule is accepted silently.

Agents (spike 5):

25. grim 0.16.1 renders an agent from a path source to `.claude/agents/<name>.md` with `effort`, `maxTurns`, `omitClaudeMd` and a tools list in native form.
26. `omitClaudeMd` removes `CLAUDE.md` and rule text from the agent's context; the agent can still read the files if it has Read. The tools limit holds even when the parent allows more.
27. A per-spawn `model` and `effort` override the definition. A workflow `agent({agentType})` uses the same definition.
28. Claude Code does not load `CLAUDE.md` or rules from a folder laid out like a session scratchpad, so an eval must not run from one.

## Consequences

- Step agents commit through the spine (`hex.py worktree commit`), not through raw git: one exact-path rule covers it, no git rule is needed, and a rewriting hook does not touch it (facts 15, 20, 22).
- `hex.py doctor` writes its rules to `settings.local.json`, reports a rewriting hook, and reports the sandbox state with the excluded-command line it needs (facts 16, 22, 23).
- The Stop gate binds to `CLAUDE_CODE_SESSION_ID`, allows once `stop_hook_active` is true, and never blocks on its own error (facts 9, 13, 14).
- The guard catches its own errors and prints a deny after its hex-project test has passed; before that it allows (fact 13).
- hex keeps its own worktrees (facts 17, 18).

## Limits

One machine, one client version, Sonnet only. Not observed: a workflow run longer than ten minutes, interactive trust dialogs, the sandbox with a system `bwrap`, Windows, Codex or Copilot hooks, grim 0.17.0.

## Spikes 6 and 8 (added 2026-11-27)

Spike 8, `grim.requires` beside path sources, grim 0.16.1, a scratch
`GRIM_HOME` and a local `registry:2`; one worker, commands run:

- An absolute requirement works from a path source:
  `grim.requires.skills.<name>: "<registry>/<repo>/<name>:<tag>"` in the
  frontmatter `metadata`. A relative one (`./core:0`) builds, then is
  refused at lock time from a path source (exit 65, "use an absolute
  reference"); from a registry source it resolves.
- When the project also declares the required skill as a path source, the
  path copy wins: the lock records the `requires` edge, fetches no second
  copy and never contacts the registry. Nothing checks that the path copy
  satisfies the claimed tag.
- A registry consumer that adds only the dependent skill gets the required
  one pulled in, both pinned by digest in `grimoire.lock`.
- Tags: a bare `:0` is a caret claim and resolved to 0.2.0 with 0.1.0 also
  published; `:0.1` resolved to 0.1.0; `^0.1` builds and then fails to
  resolve (exit 79).
- From the grim docs only: a grim without `requires` support refuses the
  artifact (exit 65, `unsupported-artifact-feature`).
- Not tested: an older grim, bundles, `grim update`, ghcr.

Consequence for hex: `requires` on `hex-core` can ship beside this
repository's path sources, as an absolute reference with a bare major tag,
and only in the release that publishes that tag. It raises the grim floor
of the `hex` bundle to 0.16.

Spike 6, `python3` for hooks on a Windows host: not run. The development
machine has no Windows host. The guard stays documented for Linux and
macOS; a Windows run needs a CI job on a pushed branch.
