//! The `plan` scenario catalogue: `lint`, `args`, `transition` and `commit`.
//! `transition` and `commit` write, so their scenarios run one fixture per
//! side and probe the plan file (and, for `commit`, the log).

use crate::fixture::{FixtureSpec, RepoKind, Step};
use crate::scenarios::verbs::calls;
use crate::scenarios::{Invocation, MEMORY, Mode, Probe, Scenario, commit, git, memory, write};

type Calls<'a> = &'a [(&'a str, &'a [&'a str])];

const PLAN: &str = ".agents/plans/p.md";
const COLS: &str = "| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n";
const CRIT: &str = "\n**Critical path:** P1 → P2\n";

/// One pipeline row of [`COLS`].
fn row(id: &str, files: &str, wave: &str, deps: &str, marks: &str, status: &str) -> String {
    format!("| {id} | C-001 | {files} | {wave} | {deps} | {marks} | {status} |\n")
}

/// A plan with a Status block, `table` and `tail`.
fn doc(state: &str, table: &str, tail: &str) -> String {
    format!(
        "# Plan\n\n## Status\n\n- State: {state}\n- Tier: high\n\n## Pipelines\n\n{table}{tail}"
    )
}

/// A plan with [`COLS`] and `rows`.
fn full(state: &str, rows: &[String], tail: &str) -> String {
    doc(state, &format!("{COLS}{}", rows.concat()), tail)
}

fn file(slug: &str, text: &str) -> (String, String) {
    (format!(".agents/plans/{slug}.md"), text.to_owned())
}

fn repo(files: &[(String, String)]) -> FixtureSpec {
    git(vec![Step::Commit {
        message: "chore: fixture".to_owned(),
        files: files.to_vec(),
    }])
}

fn one_plan(text: &str) -> FixtureSpec {
    repo(&[file("p", text)])
}

/// `argv` with `--root {root} plan` in front.
fn plan_argv<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    ["--root", "{root}", "plan"]
        .into_iter()
        .chain(rest.iter().copied())
        .collect()
}

/// One JSON and one text invocation per run of `plan <rest>`.
fn runs(name: &str, spec: FixtureSpec, list: &[(&str, &[&str])]) -> Scenario {
    let argvs: Vec<(&str, Vec<&str>)> = list.iter().map(|(s, r)| (*s, plan_argv(r))).collect();
    let borrowed: Vec<(&str, &[&str])> = argvs.iter().map(|(s, a)| (*s, a.as_slice())).collect();
    calls(name, spec, &borrowed)
}

/// A per-side scenario whose calls alternate JSON and text, so a call that
/// writes shows both its JSON result and its text line.
fn writes(name: &str, spec: FixtureSpec, list: &[(&str, &[&str])], probes: Vec<Probe>) -> Scenario {
    let invocations = list
        .iter()
        .enumerate()
        .map(|(i, (slug, rest))| {
            let (suffix, mode) = if i % 2 == 0 {
                ("json", Mode::Json)
            } else {
                ("text", Mode::Text)
            };
            Invocation::new(&format!("{slug}-{suffix}"), &plan_argv(rest), mode)
        })
        .collect();
    Scenario::new(name, spec, invocations)
        .per_side()
        .with_probes(probes)
}

/// Every `plan` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        lint(),
        args(),
        transition(),
        transition_files(),
        commit_scenarios(),
    ]
    .concat()
}

// --- lint ---------------------------------------------------------------------

fn lint() -> Vec<Scenario> {
    let lint_all: &[&str] = &["lint"];
    let by_path: &[&str] = &["lint", PLAN];
    let clean = full(
        "executing",
        &[
            row("P1", "`a/`", "1", "—", "", "merged"),
            row("P2", "`b.rs`", "2", "P1", "hard", "pending"),
        ],
        CRIT,
    );
    let states = [
        file(
            "a-unknown",
            &full("frozen", &[row("P1", "`a`", "1", "—", "", "pending")], ""),
        ),
        file(
            "b-landing",
            &full("landing", &[row("P1", "`a`", "1", "—", "", "pending")], ""),
        ),
        file(
            "c-nostate",
            &format!(
                "# Plan\n\n{COLS}{}",
                row("P1", "`a`", "1", "—", "", "pending")
            ),
        ),
        file(
            "d-planning",
            &full("planning", &[row("P1", "`a`", "1", "—", "", "pending")], ""),
        ),
    ];
    let columns = "| Pipeline | Scope | Expected Files |\n|---|---|---|\n| P1 | s | `a` |\n\n| Pipeline | Depends on | Status | Extra |\n|---|---|---|---|\n| P2 | — | pending | x |\n";
    let legacy = "# Plan\n\n- State: executing\n\n| WP | Scope | Status |\n|---|---|---|\n| WP1 | a | pending |\n";
    let statuses = full(
        "executing",
        &[
            row("P1", "`a`", "1", "—", "", "Merged"),
            row("P2", "`b`", "1", "—", "", "queued"),
            row("P3", "`c`", "1", "—", "", ""),
            row("P4", "`d`", "1", "—", "hard, review", "active"),
            row("P5", "`e`", "1", "—", "hard/bogus", "failed"),
            row("P6", "`f`", "1", "—", "hard", "pending"),
        ],
        CRIT,
    );
    let disjoint = full(
        "executing",
        &[
            row("P1", "`a/`", "1", "—", "", "pending"),
            row("P2", "`a/b.rs`", "1", "—", "", "pending"),
            row("P3", "`./c/**`, `c/d`", "1", "—", "", "pending"),
            row("P4", "`c/*`", "1", "—", "", "pending"),
            row("P5", "`.`", "1", "—", "", "pending"),
            row("P6", "x.rs, y.rs<br>z.rs", "1", "—", "", "pending"),
            row(
                "P7",
                "`x.rs`, `y.rs`, `z.rs`, `w.rs`",
                "1",
                "—",
                "",
                "pending",
            ),
            row("P8", "`q.rs`", "1", "—", "", "pending"),
        ],
        CRIT,
    );
    let deps = full(
        "executing",
        &[
            row("P1", "`a`", "1", "—", "", "merged"),
            row("P2", "`b`", "2", "P1 (contract), P9", "", "pending"),
            row("P3", "`c`", "2", "P1 and P2 + none", "", "pending"),
            row("P4", "`d`", "1", "none", "", "pending"),
            row("P4", "`e`", "1", "-", "", "pending"),
            row("P5", "`f`", "1", "–", "", "pending"),
        ],
        CRIT,
    );
    let cycles = full(
        "executing",
        &[
            row("P1", "`a`", "1", "P2", "", "pending"),
            row("P2", "`b`", "1", "P1", "", "pending"),
            row("P3", "`c`", "1", "P3", "", "pending"),
            row("P4", "`d`", "1", "P5", "", "pending"),
            row("P5", "`e`", "1", "P6", "", "pending"),
            row("P6", "`f`", "1", "P4, P1", "", "pending"),
        ],
        CRIT,
    );
    let waves = full(
        "executing",
        &[
            row("P1", "`a`", "2", "—", "", "pending"),
            row("P2", "`b`", "wave 3", "P1", "", "pending"),
            row("P3", "`c`", "x", "P1", "", "pending"),
            row("P4", "`d`", "", "P2", "", "pending"),
            row("P5", "`e`", "4", "P4", "", "pending"),
        ],
        CRIT,
    );
    let criticals = [
        file(
            "a-none",
            &full(
                "executing",
                &[
                    row("P1", "`a`", "1", "—", "", "pending"),
                    row("P2", "`b`", "1", "—", "", "pending"),
                ],
                "",
            ),
        ),
        file(
            "b-one-pipeline",
            &full(
                "executing",
                &[row("P1", "`a`", "1", "—", "", "pending")],
                "",
            ),
        ),
        file(
            "c-bullet",
            &full(
                "executing",
                &[
                    row("P1", "`a`", "1", "—", "", "pending"),
                    row("P2", "`b`", "1", "—", "", "pending"),
                ],
                "\n- **Critical path (longest):** P1 -> P2\n",
            ),
        ),
        file(
            "d-in-prose",
            &full(
                "executing",
                &[
                    row("P1", "`a`", "1", "—", "", "pending"),
                    row("P2", "`b`", "1", "—", "", "pending"),
                ],
                "\nthe **Critical path:** is P1\n",
            ),
        ),
    ];
    let dotted = full(
        "executing",
        &[
            row("P1", "`a`", "1", "—", "", "pending"),
            row("P1.1", "`a`", "1", "—", "", "pending"),
            row("P1.2", "`a/x`", "1", "—", "", "bogus"),
            row("", "`z`", "1", "—", "", "pending"),
            row("P2", "`b`", "1", "—", "", "pending"),
        ],
        CRIT,
    );
    let federated_table = |state: &str, repo_b: &str, files_b: &str| {
        doc(
            state,
            &format!(
                "| Pipeline | Repo | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|---|\n| P1 | ocx | s | `a/` | 1 | — | | pending |\n| P2 | {repo_b} | s | `{files_b}` | 1 | — | | pending |\n| P3 | . | s | `a/` | 1 | — | | pending |\n| P4 |  | s | `a/` | 1 | — | | pending |\n"
            ),
            CRIT,
        )
    };
    let federation = "- Federation: `ocx` → `../ocx`";
    let memory_file = |bullets: &str| (MEMORY.to_owned(), memory(bullets, ""));
    let federated = repo(&[
        memory_file(federation),
        file("a-executing", &federated_table("executing", "grim", "a/")),
        file("b-same-repo", &federated_table("executing", "ocx", "a/b")),
        file("c-planning", &federated_table("planning", "grim", "b/")),
        file("d-landing", &federated_table("landing", "grim", "b/")),
    ]);
    let undeclared = repo(&[
        file("a-planning", &federated_table("planning", "grim", "b/")),
        file(
            "b-approved",
            &federated_table("plan-approved", "grim", "b/"),
        ),
        file("c-executing", &federated_table("executing", "grim", "b/")),
    ]);
    let many_hard = full(
        "executing",
        &(1..=8)
            .map(|n| {
                row(
                    &format!("P{n}"),
                    &format!("`f{n}`"),
                    "1",
                    "—",
                    if n <= 3 { "hard" } else { "" },
                    "pending",
                )
            })
            .collect::<Vec<_>>(),
        CRIT,
    );
    let scan = repo(&[
        file("a-plan", &clean),
        file("b-legacy", legacy),
        file("c-no-table-with-state", "- State: planning\n"),
        file("d-prose", "# Notes only\n"),
        ("docs/ignored.md".to_owned(), clean.clone()),
        (".agents/plans/e-not-md.txt".to_owned(), clean.clone()),
    ]);
    vec![
        runs(
            "plan-lint-clean",
            one_plan(&clean),
            &[
                ("all", lint_all),
                ("path", by_path),
                ("two", &["lint", PLAN, PLAN]),
            ],
        ),
        runs("plan-lint-state", repo(&states), &[("all", lint_all)]),
        runs(
            "plan-lint-columns",
            one_plan(&doc("executing", columns, "")),
            &[("path", by_path)],
        ),
        runs(
            "plan-lint-status-marks",
            one_plan(&statuses),
            &[("path", by_path)],
        ),
        runs(
            "plan-lint-hard-marks",
            one_plan(&many_hard),
            &[("path", by_path)],
        ),
        runs(
            "plan-lint-disjoint",
            one_plan(&disjoint),
            &[("path", by_path)],
        ),
        runs("plan-lint-deps", one_plan(&deps), &[("path", by_path)]),
        runs("plan-lint-cycle", one_plan(&cycles), &[("path", by_path)]),
        runs("plan-lint-wave", one_plan(&waves), &[("path", by_path)]),
        runs(
            "plan-lint-critical-path",
            repo(&criticals),
            &[("all", lint_all)],
        ),
        runs(
            "plan-lint-dotted-subrows",
            one_plan(&dotted),
            &[("path", by_path)],
        ),
        runs("plan-lint-federated", federated, &[("all", lint_all)]),
        runs(
            "plan-lint-repo-undeclared",
            undeclared,
            &[("all", lint_all)],
        ),
        runs(
            "plan-lint-legacy-table",
            one_plan(legacy),
            &[("path", by_path)],
        ),
        runs(
            "plan-lint-scan-and-missing",
            scan,
            &[
                ("all", lint_all),
                ("missing", &["lint", ".agents/plans/none.md"]),
                (
                    "bare-legacy",
                    &[
                        "lint",
                        ".agents/plans/b-legacy.md",
                        ".agents/plans/d-prose.md",
                    ],
                ),
            ],
        ),
        runs(
            "plan-lint-no-plans-home",
            git(vec![commit(&[("README.md", "x\n")])]),
            &[("all", lint_all)],
        ),
    ]
}

// --- args ---------------------------------------------------------------------

fn args() -> Vec<Scenario> {
    let by_path: &[&str] = &["args", PLAN];
    let steps = "\n### Steps\n\n- [x] **Step P1.1:** first\n  - Files: `a/one.rs`, `a/two.rs`\n  - Covers: C-001, C-002 and C-003\n- [ ] **Step P1.2:** second\n  - Files: `a/three.rs`\n  - Covers: C-004\n    - Files: `deep.rs`\n- [ ] **Step P2.1** third\n  - Files: b.rs, c.rs\n- [X] **Step P2.1:** duplicate id is ignored\n- [ ] **Step P9.1:** belongs to no pipeline\n- [ ] **Step P3:** exact id\n";
    let graph = full(
        "executing",
        &[
            row("P1", "`a/`", "1", "—", "hard", "merged"),
            row("P2", "`b.rs`, `c.rs`", "2", "P1", "", "pending"),
            row("P3", "`d`", "2", "P1", "review", "pending"),
            row("P4", "`e`", "3", "P2, P3", "", "pending"),
            row("P5", "`f`", "1", "—", "", "failed"),
            row("P6", "`g`", "1", "—", "", "active"),
        ],
        &format!("\n**Critical path:** P1 → P3 -> P4 → P99{steps}"),
    );
    let nosteps = full(
        "plan-approved",
        &[
            row("P1", "`a`", "1", "—", "", "merged"),
            row("P2", "`b`", "5", "P1", "", "pending"),
        ],
        "",
    );
    let federated = doc(
        "executing",
        "| Pipeline | Repo | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|---|\n| P1 | ocx | C-001 `x` | `a` | 1 | — | | pending |\n| P2 | . | s | `b` | 1 | P1 | | pending |\n",
        "",
    );
    let mut all = vec![
        runs("plan-args-graph", one_plan(&graph), &[("path", by_path)]),
        runs(
            "plan-args-synthetic-steps",
            one_plan(&nosteps),
            &[("path", by_path)],
        ),
        runs(
            "plan-args-federated",
            one_plan(&federated),
            &[("path", by_path)],
        ),
    ];
    all.extend(args_edges(&graph, &nosteps));
    all
}

/// The invalid-graph and path-resolution scenarios of `plan args`.
fn args_edges(graph: &str, nosteps: &str) -> Vec<Scenario> {
    let bad = [
        file(
            "a-cycle",
            &full(
                "executing",
                &[
                    row("P1", "`a`", "1", "P2", "", "pending"),
                    row("P2", "`b`", "1", "P1", "", "pending"),
                ],
                CRIT,
            ),
        ),
        file(
            "b-unknown",
            &full(
                "executing",
                &[row("P1", "`a`", "1", "P7", "", "pending")],
                "",
            ),
        ),
        file("c-no-table", "- State: executing\n\ntext\n"),
        file(
            "d-legacy",
            "- State: executing\n\n| WP | Status |\n|---|---|\n| WP1 | pending |\n",
        ),
        file(
            "e-duplicate",
            &full(
                "executing",
                &[
                    row("P1", "`a`", "1", "—", "", "pending"),
                    row("P1", "`b`", "1", "—", "", "pending"),
                ],
                "",
            ),
        ),
    ];
    vec![
        runs(
            "plan-args-invalid",
            repo(&bad),
            &[
                ("cycle", &["args", ".agents/plans/a-cycle.md"]),
                ("unknown", &["args", ".agents/plans/b-unknown.md"]),
                ("no-table", &["args", ".agents/plans/c-no-table.md"]),
                ("legacy", &["args", ".agents/plans/d-legacy.md"]),
                ("duplicate", &["args", ".agents/plans/e-duplicate.md"]),
                ("missing", &["args", ".agents/plans/none.md"]),
            ],
        ),
        {
            let mut sc = runs(
                "plan-args-path-forms",
                repo(&[
                    file("p", graph),
                    ("sub/q.md".to_owned(), nosteps.to_owned()),
                ]),
                &[
                    ("absolute", &["args", "{root}/.agents/plans/p.md"]),
                    ("root-relative", &["args", ".agents/plans/p.md"]),
                ],
            );
            let from_cwd = ["json", "text"].map(|suffix| {
                let mode = if suffix == "json" {
                    Mode::Json
                } else {
                    Mode::Text
                };
                Invocation::new(
                    &format!("cwd-relative-{suffix}"),
                    &plan_argv(&["args", "q.md"]),
                    mode,
                )
                .in_dir("sub")
            });
            sc.invocations.extend(from_cwd);
            sc
        },
    ]
}

// --- transition ---------------------------------------------------------------

type Moves<'a> = &'a [(&'static str, &'static str)];

fn t(slug: &'static str, to: &'static str) -> (&'static str, &'static str) {
    (slug, to)
}

fn plan_probes() -> Vec<Probe> {
    vec![
        Probe::file("plan", PLAN),
        Probe::dir("plans", ".agents/plans"),
    ]
}

/// A per-side scenario of `plan transition PLAN <to>` calls.
fn scenario(name: &str, spec: FixtureSpec, steps: Moves) -> Scenario {
    let owned: Vec<(&str, Vec<&str>)> = steps
        .iter()
        .map(|(slug, to)| (*slug, vec!["transition", PLAN, *to]))
        .collect();
    let borrowed: Vec<(&str, &[&str])> = owned.iter().map(|(s, a)| (*s, a.as_slice())).collect();
    writes(name, spec, &borrowed, plan_probes())
}

fn transition() -> Vec<Scenario> {
    let single = |state_line: &str| {
        one_plan(
            &doc("x", "", "")
                .replacen("- State: x", state_line, 1)
                .replace(
                    "## Pipelines\n\n",
                    &format!(
                        "## Pipelines\n\n{COLS}{}",
                        row("P1", "`a`", "1", "—", "", "pending")
                    ),
                ),
        )
    };
    let federated = |state: &str| {
        one_plan(&doc(
            state,
            "| Pipeline | Repo | Expected Files | Depends on | Status |\n|---|---|---|---|---|\n| P1 | ocx | `a` | — | merged |\n",
            "",
        ))
    };
    let chain = [
        t("approve", "plan-approved"),
        t("execute", "executing"),
        t("review", "review"),
        t("fix", "executing"),
        t("review-again", "review"),
        t("done", "done"),
        t("terminal", "planning"),
    ];
    let illegal = [
        t("skip", "executing"),
        t("bogus", "frozen"),
        t("same", "planning"),
        t("back", "done"),
        t("empty", ""),
        t("approve", "plan-approved"),
        t("backwards", "planning"),
        t("review-skip", "review"),
        t("landing", "landing"),
    ];
    let review = [t("landing", "landing"), t("done", "done")];
    let landing = [t("done", "done"), t("again", "done")];
    let federated_review = [
        t("done", "done"),
        t("landing", "landing"),
        t("finish", "done"),
    ];
    vec![
        scenario(
            "plan-transition-legal-chain",
            single("- State:   planning   <!-- planning → plan-approved -->"),
            &chain,
        ),
        scenario(
            "plan-transition-illegal",
            single("- State: planning"),
            &illegal,
        ),
        scenario(
            "plan-transition-review-plain",
            single("- State: review"),
            &review,
        ),
        scenario("plan-transition-landing", federated("landing"), &landing),
        scenario(
            "plan-transition-federated-review",
            federated("review"),
            &federated_review,
        ),
    ]
}

/// Hand-written and odd plan files for `plan transition`.
fn transition_files() -> Vec<Scenario> {
    let crlf = repo(&[file(
        "p",
        "# Plan\r\n\r\n- State:\treview <!-- c -->\r\n- Tier: high\r\n",
    )]);
    let hand_edited = repo(&[file("p", "# Plan\n\n- State: wip\n")]);
    let comment_only = repo(&[file(
        "p",
        "# Plan\n\n- State:   executing   <!-- planning → plan-approved -->\n- Next: x\n",
    )]);
    let linked = git(vec![
        Step::Commit {
            message: "chore: fixture".to_owned(),
            files: vec![("docs/real.md".to_owned(), doc("planning", "", ""))],
        },
        Step::Symlink {
            path: PLAN.to_owned(),
            target: "../../docs/real.md".to_owned(),
        },
    ]);
    let mut symlink = scenario(
        "plan-transition-symlink",
        linked,
        &[t("approve", "plan-approved"), t("again", "plan-approved")],
    );
    symlink.probes = vec![
        Probe::file("real", "docs/real.md"),
        Probe::dir("plans", ".agents/plans"),
    ];
    let missing_state = repo(&[file("p", "# Plan\n\nno status\n")]);
    vec![
        scenario(
            "plan-transition-crlf-and-tab",
            crlf,
            &[t("exec", "executing"), t("noop", "executing")],
        ),
        scenario(
            "plan-transition-unknown-current",
            hand_edited,
            &[t("any", "planning"), t("bogus", "bogus")],
        ),
        scenario(
            "plan-transition-comment-kept",
            comment_only,
            &[t("review", "review"), t("again", "review")],
        ),
        symlink,
        scenario(
            "plan-transition-no-state-line",
            missing_state,
            &[t("approve", "plan-approved"), t("again", "plan-approved")],
        ),
        scenario(
            "plan-transition-missing-file",
            repo(&[file("other", "x\n")]),
            &[t("approve", "plan-approved"), t("again", "plan-approved")],
        ),
    ]
}

// --- commit -------------------------------------------------------------------

fn commit_probes() -> Vec<Probe> {
    vec![
        Probe::log("log"),
        Probe::file("plan", PLAN),
        Probe::file("memory", MEMORY),
    ]
}

/// Plan and `hex.md` committed on `main`, branch `branch` checked out, then `extra` steps.
fn on_branch(branch: &str, extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![
        commit(&[
            (PLAN, &doc("planning", "", "")),
            (MEMORY, &memory("", "- a\n")),
        ]),
        Step::Branch {
            name: branch.to_owned(),
            at: None,
        },
        Step::Checkout {
            rev: branch.to_owned(),
        },
    ];
    steps.extend(extra);
    git(steps)
}

/// Repositories whose plan and `hex.md` git does not track.
fn untracked_specs() -> (FixtureSpec, FixtureSpec) {
    let dirty_plan = || write(PLAN, &doc("executing", "", ""));
    let not_git = FixtureSpec {
        kind: RepoKind::NotGit,
        root_subdir: None,
        steps: vec![dirty_plan()],
    };
    let untracked = git(vec![
        commit(&[("README.md", "x\n")]),
        Step::Branch {
            name: "feat".to_owned(),
            at: None,
        },
        Step::Checkout {
            rev: "feat".to_owned(),
        },
        dirty_plan(),
        write(MEMORY, &memory("", "- a\n")),
    ]);
    (untracked, not_git)
}

fn commit_scenarios() -> Vec<Scenario> {
    let both: Calls = &[("plan", &["commit", PLAN]), ("again", &["commit", PLAN])];
    let refused: Calls = &[("plan", &["commit", PLAN]), ("memory", &["commit"])];
    let not_plan: Calls = &[
        ("missing", &["commit", ".agents/plans/none.md"]),
        ("not-a-plan", &["commit", MEMORY]),
        ("directory", &["commit", ".agents/plans"]),
    ];
    let (untracked, not_git) = untracked_specs();
    let dirty_plan = || write(PLAN, &doc("executing", "", ""));
    let armed = Step::Ref {
        name: "refs/heads/backup/feat-pre-finalize".to_owned(),
        target: "HEAD".to_owned(),
    };
    let to_main = Step::Checkout {
        rev: "main".to_owned(),
    };
    let both_dirty = |branch: &str| {
        on_branch(
            branch,
            vec![dirty_plan(), write(MEMORY, &memory("", "- a\n- b\n"))],
        )
    };
    vec![
        writes(
            "plan-commit-plan-and-memory",
            both_dirty("feat"),
            both,
            commit_probes(),
        ),
        writes(
            "plan-commit-memory-only",
            both_dirty("feat"),
            &[("memory", &["commit"]), ("again", &["commit"])],
            commit_probes(),
        ),
        writes(
            "plan-commit-plan-only-dirty",
            on_branch("feat", vec![dirty_plan()]),
            both,
            commit_probes(),
        ),
        writes(
            "plan-commit-nothing-to-commit",
            on_branch("feat", vec![]),
            both,
            commit_probes(),
        ),
        writes("plan-commit-untracked", untracked, both, commit_probes()),
        writes(
            "plan-commit-armed-finalize",
            on_branch("feat", vec![dirty_plan(), armed]),
            refused,
            vec![
                Probe::log("log"),
                Probe::file("plan", PLAN),
                Probe::refs("refs"),
            ],
        ),
        writes(
            "plan-commit-trunk-main",
            on_branch("feat", vec![to_main, dirty_plan()]),
            refused,
            commit_probes(),
        ),
        writes(
            "plan-commit-trunk-master",
            on_branch("master", vec![dirty_plan()]),
            refused,
            commit_probes(),
        ),
        writes(
            "plan-commit-detached-head",
            on_branch("feat", vec![Step::DetachHead, dirty_plan()]),
            refused,
            commit_probes(),
        ),
        writes(
            "plan-commit-not-a-plan",
            both_dirty("feat"),
            not_plan,
            commit_probes(),
        ),
        writes(
            "plan-commit-not-git",
            not_git,
            refused,
            vec![Probe::file("plan", PLAN)],
        ),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn catalogue_names_are_unique_and_the_write_scenarios_are_per_side() {
        let all = all();
        let mut names: Vec<_> = all.iter().map(|s| s.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for sc in &all {
            let writes =
                sc.name.starts_with("plan-transition") || sc.name.starts_with("plan-commit");
            assert_eq!(
                sc.isolation == crate::scenarios::Isolation::PerSide,
                writes,
                "{}",
                sc.name
            );
            assert!(!sc.probes.is_empty() || !writes, "{}", sc.name);
        }
    }
}
