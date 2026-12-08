# Research: a black-box review view for the hex console, the OCX precedent, prior art and a design (R-V1)

## Metadata

**Date:** 2026-12-05
**Domain:** web | process
**Triggered by:** owner request of 2026-12-05: plans, ADRs and merge requests should get an extra console view that shows the interface change (CLI, configuration, API) and how well it is tested, with example invocations, so a reviewer can judge from the outside; "look into OCX"
**Expires:** 2027-03-05, or when `adr_0034` is accepted, or when the console's directive set (`crates/hex-ui/components.toml`) changes shape
**Status:** current
**Supersedes:** none
**Feeds:** adr_0030, adr_0034 (future)

Sources are the sibling checkouts under `/home/mherwig/dev/ocx-sh/ocx` (read only, `gh` read only) and the web pages linked in the last section. Search terms were generic. No project detail left this machine.

## Direct Answer

The OCX example is not one tool. It is three things that work together, and the owner most likely means the first two.

1. A **reviewer-facing pull request body** with fixed sections ("Interface changes" or "Breaking changes", "How this was verified" or "Test plan", "Not verified", a finalize ledger). An agent writes it. Examples: [ocx#784](https://github.com/ocx-sh/ocx/pull/784), [ocx#820](https://github.com/ocx-sh/ocx/pull/820), [ocx#831](https://github.com/ocx-sh/ocx/pull/831).
2. The skill and script **`review-surface`** (`.claude/skills/review-surface/SKILL.md`, `.claude/scripts/review_surface.py`). It sorts a diff by contract tier (wire, CLI and exit, API, logic, doc, test, scaffold) and opens a local page. It is a reading order, never a verdict.
3. A **machine-interface contract** (`.claude/rules/subsystem-interface-contract.md`, `crates/ocx_schema/contract/`). Golden files, a baseline of the last release and a ledger of accepted breaks make the interface diff mechanical.

No OCX artifact shows "pseudo" invocations. OCX shows before and after in a table (#820) and lists changes in prose (#784). The "pseudo CLI invocation" idea is new here.

**Recommendation:** authored directives in a review brief (option b), emitted because skill text tells `/hex-plan`, `/hex-architect`, `/hex-review` and `/hex-finalize` to write them (option c), checked by an extension of the existing `hex lint` (a narrow use of option a), and sharpened, never required, by an optional per-project surface declaration (option d). Do not build a tool that computes the view from the diff. It cannot serve plans and ADRs, and it needs one extractor per language.

## Method

- Read the OCX skills, rules, scripts, taskfiles, workflows, issue templates and design records. Read 30 recent pull requests by title and five in full.
- Searched the web for each tool family in the task. Where a search did not confirm a claim, the last section says so.
- Read `adr_0030` (directive grammar C-3001, directive set C-3003, record views C-3010 to C-3017) and `components.toml`.
- Picked the worked example from real arcana history: commit `981bc91` (the `POST /pair` fetch-mode rule, `adr_0033` C-3314 and its gate plan).

## Findings

### 1. The OCX precedent

| Candidate | Path | What it is |
|---|---|---|
| `review-surface` skill | `.claude/skills/review-surface/SKILL.md` | "sorts each changed line into wire / CLI / API / logic / test / doc tiers, then opens a clickable local page with the real hunks. A reading order, never a verdict." |
| Its script and page | `.claude/scripts/review_surface.py` (604 lines), `review_surface_page.html` | Stdlib plus pygments. Writes `out/review-<slug>.html`. Nothing is uploaded. |
| Its design record | `.claude/artifacts/design_spec_review_surface.md` | Origin: the owner's complaint "the interface shows me all changes equally but not those I should focus on". Measured on ocx#227: 9,241 changed lines, 384 production logic lines (4.2%). |
| Interface contract rule | `.claude/rules/subsystem-interface-contract.md` | Style guide IC-01 to IC-22, a "change both in one commit" counterpart table, a semantic-break checklist. |
| Contract data | `crates/ocx_schema/contract/{baseline,ledger.toml,exemptions.toml}`, `taskfiles/contract.taskfile.yml` | The compat gate compares the current golden schemas with the last release's copy. Each break needs a ledger entry. |
| PR body convention | PRs #784, #820, #779, #819, #831; `.claude/rules/workflow-github.md` (template is only Summary and Test plan) | Sections written by the agent, grown beyond the template. |
| Finalize ledger | `.claude/skills/hex-finalize/SKILL.md` (marker-fenced `hex:finalize` block) | Verification result, dispatched runs, series, signing. |

**Which one is "the example".** The PR body convention, read together with `review-surface`. The owner's three wishes map like this: "focus on API" is the tier order of `review-surface`; "interface changes" is the "Interface changes" section of #784 and the Before/After table of #820; "confidence how something is tested" is "How this was verified", "Test plan" and "Not verified" in #784 and #831.

**`review-surface`, exactly.**

- Input: a PR number (fetched with the GitHub API), `--base <ref>` or `--diff-file`. Run from the repository root (it refuses elsewhere).
- Tiers, assigned per line, first match wins: T0 WIRE (serde attributes, wire files), T1 CLI and EXIT (`crates/ocx_cli/src/`, exit crates, `error.rs`), T2 API (`pub fn`, `pub struct`, `impl ... for`), T3 LOGIC (everything else under `src`), T4 DOC, T5 TEST, T6 SCAFFOLD. T4 to T6 are counted, not ranked.
- Page sections: a funnel (churn against production lines), "Biggest movers" (top production files by line count, shown above every tier), one section per tier with the real hunks, a Ledger of the counted tiers, a footer.
- Producer: a script, no model. Data comes from the diff and from a `#[cfg(test)]` region map read from the working tree.
- What makes it easy to consume: the page hides 95% of the diff and says so with numbers; hunks are clickable; it prints tier totals. What keeps it honest: T3 is never collapsed, "Biggest movers" sits above the tiers, and the skill says the page is "a reading order, not a list of things you may skip". The design record admits that tiers rank by declaration shape, not blast radius.
- Limits: the regexes are OCX's own (`crates/ocx_cli/src/`, `ocx_exit`). It is Rust only. It shows no example invocation and no test evidence.

**The PR body, exactly (#784, #820, #831).**

- #784: "What changes", "Interface changes" (a list: manifest version, command lookup rules, new flags, new error slugs with exit codes, env variable behaviour, on-disk layout, crates), "State", "How this was verified" (commands with counts: "11,507 passed, 14 skipped"; byte-identical manifest check; strengthened tests "run both ways: red on a planted defect, green on the real code"), "Known limits and follow-ups".
- #820: a Before and After table per variable, then "Breaking changes", "Open points for the owner", then the finalize "Quality ledger".
- #831: Summary, Breaking, Depends on, Test plan with ticked, counted results, and a **"Not verified"** section that names hosted registries, Windows and macOS (CI only), and one measurement taken on one host.
- Producer: the agent, with `/hex-finalize` writing only the marker-fenced ledger. Sources: the plan, the commit bodies, the test runs, CI logs.
- Why it is easy: the reader gets the interface change in the vocabulary of the user (flag names, exit codes, slugs), results as counts with a command, and a list of what was not checked. Weakness: it is prose, so nothing checks it. A claim like "11,507 passed" has no link to a run.

**The contract data.** The golden files make "what changed in the interface" a file diff: a report field, a flag or an error slug changes a committed golden, and the baseline comparison plus the ledger turn each change into an acknowledged break with a reason. This is the strongest precedent for option (d). It costs an owner one rotation task per release.

### 2. How other tools show a change from outside

| Tool | What the reviewer learns without reading code | Cost | Generalises? |
|---|---|---|---|
| [cargo-public-api](https://github.com/Enselic/cargo-public-items) `diff` | A list of added, changed and removed public items between two versions. It is made for humans. A non-empty diff is not a semver break. | One CLI, needs nightly rustdoc JSON. | Rust only. |
| [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) | Violations, each at a file and line. Aims for no false positives, but misses type-level breaks. | One CLI; needs the baseline version. | Rust only. |
| [API Extractor](https://api-extractor.com/pages/overview/demo_api_report/) | A checked-in `.api.md` report. The pull request must update it, CI fails if it is stale, so the report diff is the API diff. | A config per package plus a build step. | TypeScript only; the pattern (checked-in surface file, CI fails on drift) travels. |
| [go apidiff](https://go.googlesource.com/exp/+/master/apidiff/) | Incompatible against compatible changes per package. It approximates: it ignores five ways code can fail to compile. | Library plus a wrapper. | Go only. |
| [oasdiff](https://github.com/tufin/oasdiff) | Breaking changes between two OpenAPI files with severity levels (ERR, WARN, INFO); `--fail-on ERR` for CI. | Needs a maintained spec. | Any project with an OpenAPI file. |
| [buf breaking](https://buf.build/docs/breaking/) | Breaks by strictness category (FILE, PACKAGE, WIRE, WIRE_JSON). A changed meaning is not detected. | Needs a `.proto` module. | Protobuf only. |
| CLI help and output snapshots ([trycmd](https://docs.rs/trycmd/latest/src/trycmd/lib.rs.html), insta, OCX goldens) | The exact text a user sees, as a file diff. It is a black-box test and a review view in one. | Small, but each snapshot needs a review habit. | Any CLI, any language. |
| JSON Schema and config diff ([Sentry json-schema-diff](https://github.com/getsentry/json-schema-diff), OCX baseline) | Added, removed and changed fields. The Sentry tool flags breaking changes as advice only, and ignores some keywords. | Needs a schema. | Only where the config has a schema. |
| Release notes and migration guides (Conventional Commits; OCX makes the commit subject the changelog entry) | A user-facing sentence per change and a `!` for a break. | Needs commit discipline. | Any project that adopts the convention. |
| Patch coverage ([diff-cover](https://pypi.org/project/diff-cover/), [Codecov](https://docs.codecov.com/docs/coverage-percentages)) | The share of changed lines that any test ran. It says nothing about assertions. | A coverage run in CI. | Any language with a coverage format. |
| Mutation testing on the diff ([cargo-mutants `--in-diff`](https://mutants.rs/in-diff.html)) | Whether a test notices a change to the changed lines. A survived mutant is a concrete gap. The score definition varies between tools. | Slow; diff-limited runs miss some problems. | Per language; the idea is general. |
| PR walkthroughs ([CodeRabbit](https://docs.coderabbit.ai/pr-reviews/walkthroughs)) | A file summary, sequence diagrams, an effort score from 1 to 5, a merge risk, related issues. No section for tests. No section for interface changes. | A paid service; the text is model-written and unchecked. | Any repository, shallow. |
| [Graphite](https://graphite.com/docs/pr-page-overview) | A "Generate" button for the PR description. | A service. | Any repository. |
| Google CL description guidance ([eng-practices](https://google.github.io/eng-practices/review/developer)) | A one-line imperative summary, then the problem, why this fix, and detail. I found no "how to test" section in the guidance. | A habit. | Any project. |

What this shows:

1. Every precise tool is language or format specific. The general ones (PR descriptions, walkthroughs) are prose with no check.
2. The best pattern for review is the **checked-in surface file that CI keeps fresh** (API Extractor report, OCX golden, trycmd snapshot). The review view is then a file diff with no tool of ours.
3. Nothing in the survey ties an interface change to **how it was tested**. Patch coverage says a line ran. Mutation says a test noticed. Neither says "an acceptance test spawned the binary with this flag and asserted this exit code". That link is what the owner asks for, and it must be authored or declared.
4. Walkthrough tools show effort and risk scores. Do not copy that. A score invites trust that nothing earns. OCX's `review-surface` chose a reading order for the same reason.

### 3. Design for the hex console

#### 3.1 Decision: tool or something else

| Option | Plans and ADRs | Pull requests | Any project | Honest about testing | Verdict |
|---|---|---|---|---|---|
| (a) verb or MCP tool that computes the view from the diff | No diff exists, so it cannot. | Yes, per language. | No: one extractor per language. | Only line coverage. | Reject as the producer. Keep one narrow use: validation (below). |
| (b) directives an agent authors in a brief | Yes. | Yes. | Yes: Markdown. | Yes, if the grammar forces provenance. | **Adopt.** |
| (c) skill text that makes agents emit the brief | Yes. | Yes. | Yes. | Depends on (b). | **Adopt.** Without it (b) stays empty. |
| (d) per-project surface declaration | Names surfaces the plan must touch. | Drives extraction and an "unaccounted files" check. | Optional by design. | Finds the black-box test files of a surface. | **Adopt as optional.** |

Reasons, at most three:

1. Two of the three record kinds have no diff. A plan or an ADR says what the interface will become. Only an author can write that, so authored blocks are the only form that covers all three.
2. The authored form is project-neutral. The declaration only sharpens it, so a project with none still gets a working view.
3. Authored claims can be wrong. The answer is structure, not a tool: provenance fields, a lint that rejects a claim with no test name or command, a derived grid the author cannot edit, and a second agent (`/hex-review`) that re-checks. OCX's #820 shows the value of a human-readable table, and its own design record shows the danger of a score that looks authoritative.

The tool in option (a) survives in one place: `hex lint` (C-3005) grows review rules (3.6). It checks. It does not write.

#### 3.2 The view, by record kind

One view, one section list, three fillings. The section list:

| # | Section | Source |
|---|---|---|
| 0 | Header: title, kind, base and head (or plan state), the brief's commit, a **stale** pill when head moved | record |
| 1 | In one sentence: what changes for a user, plus pills `N interface changes`, `N breaking`, `N not verified` | authored sentence, counted pills |
| 2 | Interface changes, grouped by surface, each a card with before and after examples | `interface-change` blocks |
| 3 | Confidence: a grid, one row per interface change, one column per evidence level, best evidence per cell. An empty row says "no evidence in this brief" | derived from `evidence` blocks |
| 4 | Not verified | `not-verified` block, required |
| 5 | Reading order: links into the existing diff view, ordered by declared surface (wire, CLI, API, logic), with the OCX rule that nothing is hidden | declaration, else changed-file order |
| 6 | Unaccounted: changed files inside a declared surface that no block mentions | declaration only |

| Record kind | Where the blocks live | What each part means |
|---|---|---|
| Plan | `## Interface changes` inside the plan (new type `plan` section, no new file) | Examples are `pseudo`. Evidence has `source=planned` and names the test a step will write, with `step=` pointing at a pipeline step. The Confidence grid answers "which planned test covers each interface change". |
| ADR | `## Interface changes` under each option card; the chosen option's blocks are shown first | The reader compares what a user sees under each option. Examples are `pseudo`. Evidence is `planned` or `probe`. |
| Pull or merge request | A new record type `review` (`<reviews>/review_<branch>.md`, signature `## Review brief` with `- Base:` and `- Head:` in the first 40 lines) | Examples are `executed` wherever the artifact can run. Evidence is `ran` or `ci`. |

A block keeps its `#id` from plan to brief (`ic-pair-null-origin`). `/hex-execute` turns the `pseudo` example into an `executed` one and fills the evidence. The console can then show "planned, now run" for the same interface change.

The pull request body is a **projection** of the brief (section 1, a count line, section 4), written by `/hex-finalize` into its marker-fenced block. The brief is the source. This keeps the OCX habit of a readable body without a second copy to maintain.

#### 3.3 Directives

All four new directives are containers, so they sit on the certain part of C-3001. (`components.toml` records that leaves are fenced after probe P-10. A leaf version would only change the `form` column.) Attribute values follow C-3001: bare values use letters, digits and `. _ : / # -`; anything else is quoted. Four new rows for `components.toml` and C-3003:

| Directive | Form | Attributes | Element | Behaviour |
|---|---|---|---|---|
| `interface-change` | container | `#id` required; `surface` string required (a declared name, else free text); `kind` enum added, changed, removed, deprecated; `compat` enum compatible, breaking, unknown (default unknown); `ref` string (path or `path:line`) | `hex-interface-change` | A card. The label is the interface name. The body holds prose, a field table and `example` children. `compat=breaking` adds a pill. |
| `example` | container | `#id`; `mode` enum pseudo, executed (required); `side` enum before, after, only (default only); `form` enum cli, config, http, code (default cli); `exit` int; `at` string (commit, 7 to 40 hex); `ev` string (an `evidence` id) | `hex-example` | A code panel. `pseudo` shows a hatched frame and the pill "illustrative, not run". `executed` shows the pill "run at `<at>`, exit `<exit>`". |
| `evidence` | container | `#id` required; `level` enum none, static, unit, contract, black-box, real-env, probe (required); `source` enum ran, ci, cited, planned (required); `result` enum pass, fail, not-run, unknown (required); `covers` string (ids, space separated, quoted); `test` string; `cmd` string; `at` string; `run` string (a CI run URL); `step` step-ref | `hex-evidence` | A row. The Confidence grid reads these. `cited` and `planned` render muted: the console never draws them as a pass. |
| `not-verified` | container | `#id`; `covers` string | `hex-not-verified` | A warning panel. Required once per brief. |

Rules `hex lint` enforces (new findings in the C-3005 style, each a `hex-error` in place):

- `example mode=executed` requires `at`, `exit` and `ev`; `mode=pseudo` forbids all three.
- `evidence source=ran` requires `cmd`, `result` and `at`. `source=ci` requires `run` and `at`. `source=cited` requires `test`. `source=planned` requires `test` and `step` and `result=not-run`.
- `result=pass` with `source=cited` or `planned` is an error. A claim of a pass needs a test name or a command with a result.
- `covers` must name existing `interface-change` ids. An `interface-change` with no `evidence` covering it is allowed, and the grid shows it as "no evidence". It is not an error, because saying so is honest.
- A brief with no `not-verified` block is an error. An empty one is an error. "None found after checking X" is allowed.
- `level=black-box` or `real-env` with `source=cited` and no `test` is an error.

#### 3.4 Evidence model

Levels name how the test reaches the interface. They are kinds, not a ladder, and the grid never adds them into one score.

| Level | Meaning | Proves | Does not prove |
|---|---|---|---|
| `none` | No test found | Nothing. Say it. | |
| `static` | Compiler, type check, schema validation, lint | Shape is valid | Behaviour |
| `unit` | A test calls the code in process | A function behaves | That the interface a user touches behaves |
| `contract` | A committed golden (help text, JSON schema, API report) is compared with output | The interface text did not drift | That the behaviour behind it works |
| `black-box` | A test starts the built artifact (spawn the binary, send the request) and asserts output or exit code | The interface works as a user sees it, on this platform | Other platforms, real dependencies |
| `real-env` | The same, against a real external system (other OS, real registry, real browser) | Works in the target environment | Every version of it |
| `probe` | A throwaway program measured the claim before it was built | The idea holds | That the shipped code does the same |

Sources, and what each may claim:

| Source | Meaning | May claim |
|---|---|---|
| `ran` | The author ran `cmd` at `at` and saw `result` | `pass` or `fail` |
| `ci` | A CI run `run` at `at` reported it | `pass` or `fail` |
| `cited` | The author names an existing `test` but did not run it | `unknown` only |
| `planned` | A plan step will write the `test` | `not-run` only |

How an agent must not overstate:

1. No test name or command means no `evidence` block. The interface change then shows "no evidence" and counts into the pill `N not verified`.
2. `pass` needs `ran` or `ci`. The lint enforces it.
3. `at` older than the brief's head shows "run at an older commit".
4. `test` must exist. `hex lint --review` greps the named test in the tree at `at` and fails the block when the name is absent. (This is a name check, not a semantic one.)
5. Optional strength fields on a block, `patch-cov` and `mutants`, are plain strings copied from a tool's output ("88% of 41 changed lines", "9 of 11 killed"). The console prints them as text. It never ranks them.
6. A second reader re-checks. `/hex-review` re-runs any `ran` command that is in the project's `run_allow` list, in its own worktree, and writes the result into its verdict. A disagreement turns the block red.

#### 3.5 Pseudo against executed

- `mode=pseudo` is a statement of intent: this is how the interface will look. It may use placeholders (`<code>`). It never carries output.
- `mode=executed` is a transcript: the command, the real output (shortened with an explicit `[... N lines omitted]` line), the exit code and the commit. `ev` links it to the `evidence` block that holds the command and result.
- A pull request brief with a CLI or HTTP interface change and only `pseudo` examples gets the pill "no executed example", not an error.
- The console never runs an example. Example text is data written by an agent. Running it would be remote code execution by design. Only `hex review check` runs commands, only those whose prefix matches `run_allow` in the project's own declaration (3.7), and only in a worktree.

#### 3.6 What `hex lint` and a new `hex review check` do

- `hex lint` (existing) gains the rules of 3.3. It needs no declaration.
- `hex review check <brief>` (new, small) does three things. It checks that every `test` exists. With a declaration it lists unaccounted files. With `--run` it re-runs `ran` commands that match `run_allow` and compares the exit code. Output is one JSON document with `--json`, exit 0 clean, 1 findings, 2 usage, as for `hex lint`.

#### 3.7 What a project declares and where

Pointer: a `Surfaces:` line in `.agents/memory/hex.md` › Pointers, naming `.agents/surfaces.toml`. This follows how discussions, plans and specs are already found.

```toml
schema_version = 1

[[surface]]
name = "hex-cli"               # the id used in interface-change surface=
kind = "cli"                   # cli | config | http | api | wire | env | exit
paths = ["crates/hex/src/**"]  # changed files here belong to this surface
contract = ["crates/hex/tests/golden/**"]   # committed goldens; their diff is the interface diff
blackbox = ["crates/hex/tests/cli_contract.rs", "crates/hex/tests/status_parity.rs"]
run_allow = ["hex ", "cargo run -q -p hex -- "]   # prefixes a review check may run

[[surface]]
name = "gate-http"
kind = "http"
paths = ["crates/hex-gate/src/**"]
blackbox = ["crates/hex-gate/tests/**", "crates/hex-ui/e2e/gate/**"]
```

What the declaration buys: the "Unaccounted" section (changed files in `paths` that no block mentions), the reading order, a list of `blackbox` files shown beside each surface, and `run_allow` for re-runs. It is committed data, no code. A command in `run_allow` is the owner's own, like a Taskfile target.

#### 3.8 With no declaration

The view still works. Sections 0 to 4 come from the brief. The lint rules of 3.3 hold. The view adds a hint chip, "files that look like interface contracts changed", from a fixed name list (`openapi*`, `*.proto`, `*.schema.json`, `**/golden/**`, `**/snapshots/**`, `*.api.md`, a CLI help snapshot). It is a hint, never a claim. Sections 5 and 6 fall back to changed-file order and are labelled "no surface declaration". A project with no testable interface (a documentation repository) writes `not-verified` once and an empty Interface section: "no interface change".

#### 3.9 Who writes what

| Skill | Writes |
|---|---|
| `/hex-plan` | `## Interface changes` with `pseudo` examples and `planned` evidence tied to steps. Adds a step "write the black-box test" when an interface change has none. |
| `/hex-architect` | The same, once per option, so the owner compares what a user sees. |
| `/hex-execute` | Upgrades `pseudo` to `executed` for the steps it finished, with the real output and the command. |
| `/hex-review` | Creates or refreshes the review brief for a branch target. Re-runs allowed commands. Fails a brief whose lint fails. |
| `/hex-finalize` | Projects sections 1 and 4 into the pull request body block. Never invents evidence. |

Skill text must say one rule above all: write `unknown` and `not-verified` rather than a guess.

### 4. Worked example: a review brief for `981bc91`

Commit `981bc91` ("require Sec-Fetch-Mode navigate on null-origin POST /pair", base `0641ad8`) changed the rule in `adr_0033` C-3314 and the gate plan. The code (pipeline D3) is not written yet. So the brief shows three honest facts: the interface is decided, the measured basis is a probe, and the shipped test does not exist.

````markdown
# Review brief: POST /pair admits a null Origin only for a navigation

## Review brief

- Kind: pull-request (documentation change, code pending)
- Base: `0641ad8`
- Head: `981bc91`
- Surfaces declared: none

In one sentence: a web page can no longer submit a pairing code with a no-cors
`POST /pair`; only the `file://` pairing page, which navigates, still can.

## Interface changes

::::interface-change[POST /pair, null-origin admission]{#ic-pair-null-origin surface=gate-http kind=changed compat=breaking ref="adr_0033 C-3314"}
Who is affected: the daemon's own pairing page (no change), and any other page
that posted a null-origin `POST /pair` (now refused).

| Header | Before | After |
|---|---|---|
| `Origin` | `null` admitted | `null` admitted |
| `Sec-Fetch-Site` | `cross-site` or `none` | `cross-site` or `none` |
| `Sec-Fetch-Mode` | not checked | must be `navigate`; missing or other is refused |

:::example[Session page, no-cors submit]{#ex-pair-before mode=pseudo side=before form=http}
```http
POST /pair HTTP/1.1
Host: hex-gate.localhost:7741
Origin: null
Sec-Fetch-Site: cross-site
Sec-Fetch-Mode: no-cors
```
Answer: pairing proceeds if the code is right (the code is the only guard).
:::

:::example[Session page, no-cors submit]{#ex-pair-after mode=pseudo side=after form=http}
```http
POST /pair HTTP/1.1
Host: hex-gate.localhost:7741
Origin: null
Sec-Fetch-Site: cross-site
Sec-Fetch-Mode: no-cors
```
Answer: 403, error object per adr_0030 C-3073, no code consumed.
:::

:::example[File pairing page, navigation]{#ex-pair-nav mode=executed side=after form=http exit=0 at=549a7c0 ev=ev-probe-nav}
```text
probe case 2-file-page: POST /pair Origin=null Sec-Fetch-Site=cross-site Sec-Fetch-Mode=navigate
[chromium, firefox, webkit] -> arrived, inline script ran, no button needed
[... skeleton log, not the daemon]
```
:::
::::

## Confidence

:::evidence[Navigation arrives with mode navigate in three engines]{#ev-probe-nav level=probe source=ran result=pass covers=ic-pair-null-origin test="p-g1.json 2-file-page" cmd="playwright gate-probe pairing.probe.ts" at=549a7c0}
Measured on a skeleton, Linux only, WebKit with `?nocoop=1`.
:::

:::evidence[A no-cors session POST carries mode no-cors]{#ev-probe-nocors level=probe source=ran result=pass covers=ic-pair-null-origin test="p-g1.json 7-session-isolation" cmd="playwright gate-probe origins.probe.ts" at=549a7c0}
Not measured: a session-origin no-cors `POST /pair` itself. The ADR says so.
:::

:::evidence[Refuse null origin without navigate]{#ev-d3-nav level=black-box source=planned result=not-run covers=ic-pair-null-origin test="origin::pair_null_origin_without_navigate_refused" step=D3}
Pipeline D3, `crates/hex-gate/tests/origin.rs`. Status in the plan: pending.
:::

:::evidence[Session no-cors POST /pair refused]{#ev-d3-session level=black-box source=planned result=not-run covers=ic-pair-null-origin test="origin::session_origin_no_cors_pair_refused" step=D3}
Same pipeline. Not written.
:::

:::not-verified{#nv-1 covers=ic-pair-null-origin}
- No shipped code runs this rule: both D3 tests are planned, none exists.
- Safari, Windows, WSL2 and real openers were not run (adr_0033 probe amendment).
- On the Safari `localhost` branch a session origin is `cross-site`, so `Origin` and `Sec-Fetch-Site` alone cannot tell it from the file page. The rule rests on `Sec-Fetch-Mode`.
:::
````

What the console shows for this brief: one breaking card with a three-row header table and a before and after pair with the hatched "illustrative, not run" frame; a Confidence grid with one row whose `probe` cell is green ("pass, run at 549a7c0"), whose `black-box` cell is muted "planned, not run", and no `contract`, `unit` or `real-env` cell; the pill `1 not verified`; no Unaccounted section because no declaration exists. A reviewer who never opens the diff learns the rule, its effect, how it was measured and that the shipped test is missing.

## Open items and what is not verified

- **Not verified: the `fenced` form of a leaf directive.** `components.toml` says leaves are fenced after probe P-10, but I found no written example of the attribute syntax in a fenced block. That is why every new directive is a container. If the owner wants leaves, the ADR must fix the fenced attribute syntax first.
- **Not run: any of this design.** No directive, lint rule or `hex review check` exists. The lint rules of 3.3 are proposals. The worked example was not passed through `hex lint`; its directive attributes follow C-3001 by reading.
- **Search gaps.** I did not confirm how Reviewable presents a change, how Changesets generates migration guides, how Atlassian's JSON Schema validator or Optic work, or Google's guidance on a "how to test" line. The table marks only what a page confirmed.
- **OCX scope.** I read the `ocx` checkout in depth and only listed the other checkouts' review skills (`outside-pr-review` in `grimoire-rs` is a security scan, not an interface view). I did not read OCX's website sources for a diff component; none turned up by name.
- **OCX #784's claims.** The PR bodies are quoted as the agent wrote them. I did not check their numbers.
- **Agent-authored claims can still lie.** The design makes lying visible and costly (provenance, name check, re-run). It does not make it impossible. The owner should decide how much `/hex-review` re-running to pay for (decision for `adr_0034`).
- **Record type `review`.** It needs a home in `hex status --json` `homes` and a C-3010 row. A persisted brief is new: `/hex-review` today persists nothing.
- **Decisions for `adr_0034`:** the four directive rows; the `review` record type and its path; the lint rules; the `surfaces.toml` format and the `Surfaces:` pointer; whether `hex review check --run` ships in v1.

## Sources

- [cargo-public-items (cargo-public-api)](https://github.com/Enselic/cargo-public-items), [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks)
- [API Extractor report demo](https://api-extractor.com/pages/overview/demo_api_report/)
- [Go apidiff](https://go.googlesource.com/exp/+/master/apidiff/)
- [oasdiff](https://github.com/tufin/oasdiff), [buf breaking](https://buf.build/docs/breaking/)
- [trycmd](https://docs.rs/trycmd/latest/src/trycmd/lib.rs.html), [Sentry json-schema-diff](https://github.com/getsentry/json-schema-diff)
- [diff-cover](https://pypi.org/project/diff-cover/), [Codecov coverage percentages](https://docs.codecov.com/docs/coverage-percentages), [cargo-mutants in-diff](https://mutants.rs/in-diff.html)
- [CodeRabbit walkthroughs](https://docs.coderabbit.ai/pr-reviews/walkthroughs), [Graphite PR page](https://graphite.com/docs/pr-page-overview), [Google eng-practices](https://google.github.io/eng-practices/review/developer)
- OCX, read in the checkout: `.claude/skills/review-surface/SKILL.md`, `.claude/scripts/review_surface.py`, `.claude/artifacts/design_spec_review_surface.md`, `.claude/rules/subsystem-interface-contract.md`, `.claude/rules/workflow-github.md`, `taskfiles/contract.taskfile.yml`, and pull requests [#784](https://github.com/ocx-sh/ocx/pull/784), [#820](https://github.com/ocx-sh/ocx/pull/820), [#831](https://github.com/ocx-sh/ocx/pull/831)
- arcana: `adr_0030` (C-3001 to C-3017), `adr_0033` (C-3314 and the 2026-12-05 amendments), `crates/hex-ui/components.toml`, `plan_hex_web_console_t7_gate.md`, `hex-gate-probe-2026-12.md`
