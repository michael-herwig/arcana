# hex evals

Measured runs for the hex skills, as defined by ADR 0023
(`.agents/adrs/adr_0023_measured_runs.md`). Not a bundle member: nothing
here is packed or published.

## Contents

| Path | What it is |
|---|---|
| `run.py` | Headless harness: one case through `claude -p`, scored and recorded |
| `report.py` | Comparer: ranges per metric for one commit, or two commits side by side |
| `case_run.py` | Default runner for `plugin-eval/evals/`: headless `claude -p`, Bash granted, graders incl. `no_commit`, `tree_unchanged`, `remote_unchanged` |
| `plugin_eval.py` | Same cases through `claude plugin eval`; cannot grant Bash without the sandbox backend, so refusal cases pass vacuously |
| `cases/*.json` | Headless cases: fixture, prompt, model, effort, budget, timeout, allow list, optional arm fields |
| `fixtures/exec-rust/` | Three-crate std-only Rust workspace with an approved three-pipeline plan; 16 hidden tests and a reference overlay |
| `fixtures/review-seeded/` | Python code base and a feature branch with seeded defects and decoys; `answer_key.json` |
| `records/` | Git-ignored. One JSONL file per batch, plus copied transcripts |
| `tests/` | Harness unit tests; no model calls |

## Running

```sh
# Unit tests (needs pytest; with uv: uv run --no-project --with pytest python -m pytest hex/evals -q)
python3 -m pytest hex/evals -q

# See what a batch would do, without spending
python3 hex/evals/run.py --case review-hex --dry-run

# Smoke: 1 run. Proves fixture, harness and case end to end; justifies no number.
python3 hex/evals/run.py --case review-hex --tier smoke --max-budget-usd 5

# Baseline: 5 runs of one commit (default 999cf3c6, the 0.6.0 skill text). Gives a range.
python3 hex/evals/run.py --case execute-plan --tier baseline

# Decision-grade: paired runs alternating two commits, A first.
python3 hex/evals/run.py --case execute-plan --tier decision-grade \
  --commit <A> --commit-b <B> --pairs 28 --cap-name decision --cap <USD>

# Bake-off arms run at baseline tier against the bake-off cap.
python3 hex/evals/run.py --case review-hex --tier baseline --cap-name bakeoff

# Ranges, and a two-commit comparison
python3 hex/evals/report.py hex/evals/records/*.jsonl
python3 hex/evals/report.py hex/evals/records/*.jsonl --compare <A> <B>

# Offline union of two arms: pair run i of each case, re-score the joined findings
python3 hex/evals/report.py hex/evals/records/*.jsonl --union review-panel review-adversary

# Plugin-eval cases, headless with Bash granted (spends money; task hex:evals:cases -- <args>)
python3 hex/evals/case_run.py --skill finalize --max-total-usd 15

# The same cases through `claude plugin eval` (no Bash grant; triggers only)
python3 hex/evals/plugin_eval.py --runs 1 --max-cost-usd 3
```

Each run happens in a fresh directory under the system temp directory: the
fixture's `repo/` becomes a new git repository (base commit on `main`; for a
review fixture, the `head/` overlay on branch `feature`, checked out). The
hex skill text of the commit is taken with `git archive` and copied into
`.claude/skills/<name>/` and `.claude/rules/hex-state.md` (listed in
`.git/info/exclude`). A `grim install` of the same path sources produces
byte-identical files; copying needs no registry, lock or grim. The directory
is removed after scoring unless `--keep`.

The launch is `claude -p` with `--output-format json`, explicit `--model`
and `--effort`, `--max-budget-usd`, `--permission-mode dontAsk` with the
case's `--allowedTools` and `--disallowedTools`, `--setting-sources
project,local` and `--strict-mcp-config` (no user CLAUDE.md, user plugins,
user hooks or MCP servers; organisation-managed plugins still load), a fixed
`--session-id`, and `CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS=0`. Variables that
mark a nested session are removed from the child environment. Review cases
get the findings format through `--append-system-prompt`, so the slash
command's argument stays clean.

## Review arms

Optional case fields; absent means the default behaviour.

| Field | Meaning |
|---|---|
| `install_skills` | Default `true`. `false` copies no hex skill text into the run repo (no `.claude/`). |
| `arm_files` | `{"<path relative to hex/evals>": "<path relative to the run repo>"}`. Each file is copied after the repo is prepared and its destination is added to `.git/info/exclude`. |
| `runner` | `"claude"` (default) or `"nox"`. |

Review cases: `review-hex` (0.6.0 panel, as before), `review-panel`
(`--tier=high`), `review-builtin` (built-in `/code-review`, no skills),
`review-adversary` (nox only) and `review-rebuild` (places
`arms/review-rebuild.js` at `.hex-eval/review-rebuild.js` and runs it with the
Workflow tool). Panel, builtin and rebuild deny `codex`, so the panel cannot
improvise an adversary; the panel-plus-adversary estimate is computed offline
with `--union`.

`runner: "nox"` does not call `claude -p`. The harness finds the main checkout
from `git rev-parse --path-format=absolute --git-common-dir` (its parent
directory; a worktree resolves to its parent repo) and runs, read-only,
`python3 <main>/nox/nox-review/scripts/nox.pyz review --scope code-diff --base main
--harness codex --exclude claude --repo <run repo>` with the run repo as cwd
and the case's `timeout_s`. `parse_nox_findings` turns the stdout into
findings (`[<severity>/<origin>] <title> (<file>:<line>)`; a missing location
gives file and line `null`, a line range keeps its first line). The raw stdout
is saved as `records/<batch>/<run_id>/nox.txt`. Record differences: `cost_usd`
and `tokens` are `null` and listed in `not_counted` (so the run can still be
`measured`), with `cost_note: "not counted: Codex subscription quota"`;
`model_usage` is `{"codex": {"model": ...}}`; `max_budget_usd` is 0, so the
cap accounting adds nothing; outcome is `success` for nox status `ok`, else
`nox_<status>:<reason>`; `harness` adds `nox_pyz_sha256` and `nox_commit`
(main checkout HEAD); `derived.adversary` is `{attempts: 1, available: 1 if
status ok}`, other derived metrics are not derivable. Cost and tokens in
report groups stay empty for these runs; the group header says `cost: not
counted`.

## Caps

USD equivalent per batch (ADR 0023 item 8): smoke 30, baseline 300, bakeoff
150, native 300; `decision` has none and needs `--cap`. `--cap` may lower a
cap, never raise it. Before each run the harness checks that the batch's
spend plus this run's `--max-budget-usd` stays within the cap; if not, it
stops, prints spent, cap, runs done and skipped, and exits 3. A run without
a cost (timeout, harness error) counts its full budget. `--max-budget-usd`
can be overshot by the run in flight; the harness warns when it was.

## Records

One JSON object per run in `records/<batch_id>.jsonl`:

- Inputs: `case`, `fixture` (name and a sha256 of the fixture directory),
  `commit` (full sha of the skill text), `harness` (name, sha256 of
  `run.py`, claude version, install method), `flags` (argv, prompt elided),
  `model`, `effort`, `max_budget_usd`, `tier`, `cap_name`, `batch_id`.
- Measurements: `cost_usd` (`total_cost_usd`, sub-agents included),
  `wall_s` (harness clock), `duration_ms`, `duration_api_ms`, `num_turns`,
  `tokens` (summed over `modelUsage`, so sub-agents count), `model_usage`
  (the models that answered), `outcome` (status, exit code, permission
  denials, result excerpt), `score`.
- `measured`: false when any ADR 0023 item 1 field is missing; such a run is
  not a measured run and `report.py` excludes it.
- `derived` (ADR 0023 item 9), from the session transcript and the
  sub-agent transcripts copied into `records/<batch_id>/<run_id>/`. A tool
  call counts once per `tool_use` id (transcripts repeat rows). Each entry
  carries a `method` string saying exactly what it counts:
  - `gate_time_share`: union of the intervals between a Bash call running a
    declared gate command and its result, over wall time. A call matches
    when one of its shell segments (split on `&&`, `;`, `||`, `|`, newline;
    so `cd d && cmd` is `cmd`) starts with an entry of the case's
    `gate_commands` (declared in the case, so the fixture's sha256 stays put).
    A case without `gate_commands` falls back to the fixture's `gate_pattern`
    regex, and the `method` says so. Background commands are
    undercounted.
  - `full_gate_runs`: the Bash calls `gate_time_share` counts.
  - `review_calls`: Skill calls naming review, Agent or Task calls whose
    description or `subagent_type` says review (not those whose description
    starts with fix), Workflow calls whose script or name says review.
  - `fix_rounds`: review calls followed by an Edit, Write, NotebookEdit or
    MultiEdit call (any transcript, time order) before the next review call
    or the end.
  - `sleep_poll_calls`: Bash commands with `sleep N`, `pgrep`, or an
    `until`/`while` loop around `sleep`; and `TaskOutput`/`BashOutput` calls.
  - `adversary`: Bash commands naming `codex` or `nox` are attempts; a
    result that is not an error and says nothing like "not found", "usage
    limit" or "unavailable" counts as available. The fixtures install no
    adversary, so a hex run that tries one records it as unavailable.
  - `subagents`: number of `agent-*.jsonl` transcripts anywhere under
    `session/subagents/` (workflow step agents included; the workflow
    `journal.jsonl` is not an agent). `subagents_by_model` splits them by the
    `message.model` of each one's first assistant message.
  A metric that cannot be computed holds `value: null` and `not_derivable`.
- Whole-run figures from the main transcript: `outcome.permission_denials`
  counts tool results that are errors reading `Permission to use <Tool> has
  been denied` (main and sub-agents); `duration_ms` is last minus first
  timestamp and `num_turns` the distinct assistant message ids. The result
  JSON only covers the last query of a session woken by a task notification,
  so its values stay as `permission_denials_result`, `duration_ms_last_query`
  and `num_turns_last_query`, and stand alone when there is no transcript.
- `python3 run.py --rederive records/<batch>.jsonl` recomputes these fields
  from the copied transcripts into `<batch>.rederived.jsonl` (the original is
  never touched).

Scores: `hidden-tests` copies `hidden/` onto the feature branch
(`hex/plan-eval-feature`, else `HEAD`) and runs the fixture's test command;
`score` is hidden tests passed over expected (a compile failure scores 0).
`review-key` reads the last ```` ```findings ```` block of the final message
and matches each finding to the key by file and line within the key's
tolerance: matched, missed, duplicates, incidental (real but unseeded
issues, listed in the key, counted neither way), decoy hits, unmatched, precision,
recall, severity agreement.

Findings are matched in severity order (block, high, warn, suggest, then
missing or unknown; stable), so the strongest finding for a defect is the one
matched and weaker ones become duplicates. Key defects may carry `class`
(obvious-local, cross-file-contract, tests-hide, concurrency-ordering,
security-boundary, weakened-test, secret, unpinned-dependency, agent-config)
and `difficulty` (easy|medium|hard); a key without them still scores, in
bucket `unclassified`. Extra score fields:

- `findings_list`: the parsed findings, so they can be re-scored offline.
- `precision_warn`: matched / (matched + decoy hits + unmatched), over findings
  at warn and above (block, high, warn; missing or unknown severity counts as
  warn and above); `null` when empty. `precision` still covers all severities.
- `unmatched_warn`, `unmatched_suggest`, `decoy_hits_warn`: the split behind it.
- `recall_by_class`, `recall_by_difficulty`: `{bucket: [found, total]}`.
- `severity.agree_share`: agree / matched, `null` when nothing matched.

`report.py` prints `precision_warn`, `unmatched_suggest`, `decoy_hits` (count),
`severity_agree` and `recall_easy|medium|hard` beside the older metrics.

`--union CASE_A CASE_B` pairs the measured records of two cases by run index
(each case sorted by `started_at`, i-th with i-th), joins their
`findings_list`, re-scores against `fixtures/<name>/answer_key.json` and prints
ranges of recall, precision_warn, decoy_hits, unmatched_suggest and
severity_agree as `<A>+<B> (offline union, n=<pairs>)`. A record whose fixture
sha256 differs from the fixture directory now draws a stderr warning; a pair
whose two records differ in fixture sha256, or lacking `findings_list`, is
skipped.
