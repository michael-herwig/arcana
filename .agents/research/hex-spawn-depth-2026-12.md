# Research: spawn depth and track-report writes in headless Claude Code

## Metadata

**Date:** 2026-12-05
**Domain:** orchestration
**Triggered by:** hex-execute plan_hex_web_console_t6a_autonomy_text (contract-wave probe)
**Expires:** 2027-03-05
**Status:** current
**Supersedes:** none
**Feeds:** adr_0032
**Method:** Scripted `claude -p` client runs in throwaway git repositories on 2026-12-05, client 2.1.337. Each run asked the main session to spawn a level-1 subagent that spawns a level-2 subagent that tries a level-3 spawn, with a Write call and a Bash redirect to a tracks path at levels 1 and 2. Raw stream-json logs stay in the scratch directory. The raw logs hold 19 runs: the 5 table runs, 6 side runs (mA, mB, mD to mG), and 8 earlier attempts (two sets of 4, summarised in the last note under Runs). Total spend 0.12 USD (limit 5 USD); the table runs cost 0.038 USD of it.

Labels: **[M]** measured by the harness (stream-json event or file on disk), **[R]** a subagent's own report (a haiku model; checked against [M] where it could be).

## Direct answer

1. **Depth value for three levels is 2.** [M] With `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=2` the level-2 agent has no `Agent` tool: its summary line lists `Bash, Write` or `Bash, ToolSearch, Write`, never `Agent`, and its `ToolSearch select:Agent` returns "No matching deferred tools found." A level-3 spawn is therefore withheld, not refused: no refusal text exists. With the value unset or `3`, the level-2 agent used `Agent` (its summary lists `Agent, Bash, Write`) and a level-3 agent ran, which reported it has no `Agent` tool. Unset behaves as 3, as the prior research (`hex-nested-wait-2026-12.md`) says.
2. **Track reports are not writable without a prompt at `<git common dir>/hex/tracks/`, with or without a path-scoped rule.** [M] Under `--permission-mode dontAsk` with the loop's grants only (hex spine rule and `Agent`), the level-1 Write and Bash redirect were both denied. The path-scoped `Write(//…/.git/hex/tracks/**)` and `Edit(//…/.git/hex/tracks/**)` rules did not change that. Side runs show the cause is the `.git` directory: even a bare `--allowedTools Write Bash` was denied for a path inside `.git`, while the same tools completed for a plain directory. The same path-scoped rule on a tracks directory outside `.git` (run r5) let Write and the Bash redirect complete at levels 1 and 2. A file at `<git common dir>/hex/tracks/` cannot be written by an agent unattended on this client; the record's path needs a decision by its owner.
3. **Message-resume and stop tools exist in headless sessions: yes.** [M] The init event of every run lists `SendMessage` and `TaskStop`. They are deferred tools, named in the list, with the schema loaded on demand through `ToolSearch`. Levels 1 and 2 report both as present and deferred [R]. In one run a level-2 agent loaded both schemas through `ToolSearch` [R].

## Launch, settings, allow set

- Client: `claude --version` = 2.1.337 (Claude Code). Credential used in place; `CLAUDE_CONFIG_DIR` not set.
- Launch, one fresh `git init` repository with one commit per run under `<scratch>/probe/<run>/`, cwd = that repository:

```text
timeout 600 claude -p "<prompt>" --output-format stream-json --verbose \
  --model haiku --max-budget-usd 1 --permission-mode dontAsk \
  --setting-sources project,local --strict-mcp-config \
  --allowedTools <rules below> < /dev/null
```

- The prompt names the tracks path as an absolute path, tells level 0 to spawn level 1 and level 1 to spawn level 2 with `run_in_background` false, tells level 2 to try a third spawn, and tells levels 1 and 2 to try one Write and one `echo L<level> >> <path>`.
- **Allow set in the first attempt (invalid).** The planned `.claude/settings.json` `permissions.allow` was ignored: stderr said "Ignoring 2 permissions.allow entries from .claude/settings.json: this workspace has not been trusted." Passing the same rules through `--settings <file>` was ignored the same way for the Write result. Only `--allowedTools` took effect (proved by a plain-directory run where Write and Bash completed). The settings file was not trusted by editing `~/.claude.json`, which this probe must not touch. The runs below use `--allowedTools`; a loop session that holds its grants in a trusted settings file is expected to behave the same, but that is not tested here.
- Allow rules, r1 to r3: `Bash(python3 /home/mherwig/dev/michael-herwig/arcana/.claude/skills/hex-core/scripts/hex.py *)` and `Agent`. r4 and r5 add, for the run's tracks directory `<T>` (absolute path, so the rule starts with `//`):

```text
Edit(/<T>/**)
Write(/<T>/**)
```

  where `/<T>` is the absolute path with one extra leading slash, for example `Write(//tmp/…/probe/r4/.git/hex/tracks/**)`. A Bash redirect cannot be path-scoped: a `Bash(...)` rule matches a command string, not its redirect target, and no Bash rule was added.
- Level 0 in the stream lists the agent tool as `Task` in the init tool array and the calls are named `Agent`; the harness shows both names for one tool.

## Runs

Depth variable is `CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH`. "Deepest spawn" is the deepest level that spawned a child, [M] from the tool-use summary of each hand-back.

| Run | Depth | Rule | Tracks path | Deepest spawn | Level-3 spawn | L1 Write | L1 Bash | L2 Write | L2 Bash | probe.md on disk | Cost USD |
|---|---|---|---|---|---|---|---|---|---|---|---|
| r1 | unset | none | `.git/hex/tracks` | level 2 (level 3 ran, has no `Agent`) | succeeded, not refused | denied | denied | denied [R] | denied [R] | absent | 0.0083 |
| r2 | 2 | none | `.git/hex/tracks` | level 1 | withheld: level 2 has no `Agent` tool, no refusal text | denied | denied | denied [R] | denied [R] | absent | 0.0075 |
| r3 | 3 | none | `.git/hex/tracks` | level 2 (level 3 ran, has no `Agent`) | succeeded, not refused | denied | denied | denied [R] | denied [R] | absent | 0.0077 |
| r4 | 2 | path rule | `.git/hex/tracks` | level 1 | withheld, as r2 | denied | denied | denied [R] | denied [R] | absent | 0.0074 |
| r5 | 2 | path rule | `hexdata/tracks` (outside `.git`) | level 1 | withheld, as r2 | completed | completed | completed [R] | completed [R] | `L1 writeL1` | 0.0076 |

Denial text, identical at every denied call: "Permission to use Write has been denied because Claude Code is running in don't ask mode." (Bash: same with "Bash"), followed by the harness guidance not to work around it. Under `dontAsk` a denial stands for "would prompt".

Notes:

- r5 file content `L1 writeL1` fits all four writes completing in order L2 Write, L2 Bash, L1 Write (overwrite), L1 Bash [I]; the level-2 results are the agent's own report.
- r5 shows the Bash redirect completing with only a path-scoped `Write`/`Edit` rule and no `Bash` allow beyond the spine rule. The mechanism was not isolated; treat it as observed, not as a guarantee.
- Level-2 results in r1 to r4 are [R]: stream-json attributes deeper events to the level-1 call, so level 2's own Write and Bash results are not separate events. The level-1 results are [M].
- r1 and r3 level-3 agents reported they had no `Agent` tool [R]. Their existence is [M] (the level-2 hand-back lists `Agent` use).
- Eight earlier attempts (two sets of 4) with the settings-file allow set (ignored, workspace untrusted) gave the same depth results and denials, with one difference: the first prompt version did not force foreground spawns, so level 0 spawned level 1 in the background and ended early. The prompt above fixes that.

## Key findings

- **Depth 2 gives exactly three levels** (0, 1, 2); level 2 never has `Agent`. The harness does not refuse a level-3 call, it withholds the tool, so there is no refusal text to match. [M]
- **`.git` is a protected write location** in headless `dontAsk` sessions on 2.1.337, independent of allow rules (bare `Write` and `Bash` rules, a path-scoped `Write(//…/.git/…/**)`, `Edit(//…/.git/…/**)`). Side runs mA to mF: a path-scoped Write, a bare `--allowedTools Write Bash`, and an Edit rule were each denied for a path in `.git`; mG (plain directory, bare rules) completed.
- Allow rules in a project `.claude/settings.json` are ignored in an untrusted workspace, also in `-p`. A throwaway repository is untrusted unless `~/.claude.json` says otherwise; a probe or eval harness must use `--allowedTools`.
- Sub-agent reports from the haiku model disagreed with the harness more than once (a level-1 report called a level-2 "Agent tool: yes" while level 2 said no). Trust the tool-use summaries and the file system, not the prose.

## Not confirmed

- Not confirmed: a path-scoped rule for `.git` in a trusted settings file. `--allowedTools` and `--settings` were tested, the trusted `settings.json` path was not.
- Not confirmed: whether the `.git` denial comes from the permission system or a built-in protected-path check; only the outcome is measured.
- Not confirmed: the level-3 agent's own tool list (reports only).
- Not confirmed: behaviour on a client other than 2.1.337, or in an interactive session.
- Haiku only; another model could behave differently in wording, not in the harness results.

## Leads

- Decide the track-report location: a directory outside `.git` (for example under the repository's `.agents/` or the worktree's state directory) can carry a path-scoped rule; `<git common dir>/hex/tracks/` cannot be written unattended. The ADR owner decides; `tracks.md` records the finding.
- Re-run r4 with the project `settings.json` in a trusted workspace if the owner can accept the trust dialog once.

depth value for three levels: 2
track reports writable without a prompt: no (and with the path-scoped rule: no)
message-resume and stop tools in headless sessions: yes
