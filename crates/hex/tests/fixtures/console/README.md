# Console fixtures

Root of a mini repository: the `.agents/` homes mirror hex homes.

| Path | Serves |
|---|---|
| `.agents/plans/plan_pipelines.md` | plan: pipelines P1-P3, steps P1.1/P1.2, DAG, C-/S-ids, clarification marker (C-3010, C-3012: `pipe-p1`, `step-p1-2`) |
| `.agents/plans/plan_legacy_wp.md` | legacy `\| WP \|` table (`pipe-wp-6`) |
| `.agents/plans/plan_no_tables.md` | plan with neither table |
| `.agents/plans/plan_largest_real.md` | size fixture: verbatim copy of the largest real plan; its HTML is held to 1.25 x the zstd-3 size of its Markdown |
| `.agents/plans/plan_reference_real.md` | size fixture: verbatim copy of `plan_adr_0013_runtime_contracts.md` (at most 120 KB of Markdown); its HTML is at most 100 KB and 1.25 x the zstd-3 size of its Markdown |
| `.agents/adrs/adr_0099_options.md` | ADR with options (`option-2`) and a `C-3022` heading link target |
| `.agents/adrs/adr_0098_misplaced_plan.md` | plan signature in the ADR home: "unexpected location" (C-3010) |
| `.agents/discussions/tagged.md` | discussion, tagged and untagged items |
| `.agents/goals/goal.md` | goal |
| `.agents/research/research_expired.md` | research, `Expires` in the past |
| `.agents/specs/spec_console.md` | spec (`C-`/`S-` headings) |
| `docs/generic.md` | generic file, pill `untyped` |
| `hostile/hostile.md` | raw HTML, `javascript:`/`http:` links, remote images, directive errors (C-3005, C-3084, C-3065) |
| `hostile/big.md` | 1.1 MiB oversize record (generated once by a scratch script, committed) |
| `paths/` | C-3089 cases: files and symlinks; `paths/cases.tsv` lists every request and its expected outcome |

Fenced directive attribute syntax in `hostile.md` (`` ```hex-<name> {#id key=value} ``) is assumed: the decided fenced form fixes only the fence name.

Built at test time (git cannot store them): a `.git/` directory with an `.md` file, a git-ignored `paths/ignored.md`, a FIFO `paths/fifo.md`, a device file, and any file whose name holds `:` or a backslash (Windows checkouts).
