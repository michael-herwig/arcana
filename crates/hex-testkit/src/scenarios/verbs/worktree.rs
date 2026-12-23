//! The `worktree` scenario catalogue: `add`, `commit`, `merge-order` and
//! `reap`. Every verb writes branches, worktrees or a plan cell, so each
//! scenario runs one fixture per side and probes the refs, the plan file and
//! the worktrees directory. Calls alternate JSON and text per scenario so a
//! call that writes shows both its result and its line.

use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::verbs::common::{
    PipelineRow, WORKTREES_HOME, commit_files, plan_file, plan_text,
};
use crate::scenarios::{Invocation, Mode, Probe, Scenario, git};

const PLAN: &str = ".agents/plans/p.md";
const WT: &str = ".agents/worktrees";

/// One call: output mode, a slug for the invocation name, and the argv after `worktree`.
type Run<'a> = (Mode, &'a str, &'a [&'a str]);

const J: Mode = Mode::Json;
const T: Mode = Mode::Text;

fn scenario(name: &str, spec: FixtureSpec, runs: &[Run<'_>]) -> Scenario {
    let invocations = runs
        .iter()
        .enumerate()
        .map(|(i, (mode, slug, rest))| {
            let suffix = if *mode == Mode::Json { "json" } else { "text" };
            // The runner appends `--json` last, where a `--` would turn it into a path,
            // so the `--` before the paths of `commit` is dropped.
            let argv: Vec<&str> = ["--root", "{root}", "worktree"]
                .into_iter()
                .chain(rest.iter().copied().filter(|arg| *arg != "--"))
                .collect();
            Invocation::new(&format!("{i}-{slug}-{suffix}"), &argv, *mode)
        })
        .collect();
    Scenario::new(name, spec, invocations)
        .per_side()
        .with_probes(vec![
            Probe::refs("refs"),
            Probe::file("plan", PLAN),
            Probe::dir("worktrees", WT),
        ])
}

// --- fixture builders ---------------------------------------------------------

/// Plan `p` on `main`, then `extra` steps.
fn spec(plan: &str, extra: Vec<Vec<Step>>) -> FixtureSpec {
    let mut steps = vec![commit_files(&[plan_file("p", plan)])];
    steps.extend(extra.into_iter().flatten());
    git(steps)
}

/// The shared plan text without its `Repo` column: that column makes a plan federated, which `add` refuses.
fn plan(rows: &[PipelineRow], wave: &[&str]) -> String {
    plan_text("executing", rows, wave)
        .lines()
        .map(|line| {
            if line.starts_with('|') {
                let cells: Vec<&str> = line.split('|').collect();
                // cells: "", Pipeline, Repo, Scope, ..., ""; the third is `Repo`.
                let kept = cells.iter().enumerate().filter(|(i, _)| *i != 2);
                kept.map(|(_, cell)| *cell).collect::<Vec<_>>().join("|")
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn two_rows() -> Vec<PipelineRow> {
    vec![
        PipelineRow::new("P1", "a/"),
        PipelineRow::new("P2", "b/").after(2, "P1"),
    ]
}

fn step(step: Step) -> Vec<Step> {
    vec![step]
}

fn checkout(rev: &str) -> Vec<Step> {
    step(Step::Checkout {
        rev: rev.to_owned(),
    })
}

fn branch(name: &str, at: Option<&str>) -> Vec<Step> {
    step(Step::Branch {
        name: name.to_owned(),
        at: at.map(str::to_owned),
    })
}

/// A commit carrying `Hex-Step: <id>` of [`PLAN`] when given.
fn work(trailer: Option<&str>, files: &[(&str, &str)]) -> Step {
    let message = trailer.map_or_else(
        || "feat: work".to_owned(),
        |id| format!("feat: work\n\nHex-Step: {id}\nHex-Plan: {PLAN}"),
    );
    Step::Commit {
        message,
        files: files
            .iter()
            .map(|(p, c)| ((*p).to_owned(), (*c).to_owned()))
            .collect(),
    }
}

/// Branch `name` off the current branch with one commit on it; `back` is checked out afterwards.
fn branch_with(name: &str, trailer: Option<&str>, files: &[(&str, &str)], back: &str) -> Vec<Step> {
    [
        branch(name, None),
        checkout(name),
        step(work(trailer, files)),
        checkout(back),
    ]
    .concat()
}

/// `feat` checked out, so it is the feature branch of plan `p`.
fn on_feat() -> Vec<Step> {
    [branch("feat", None), checkout("feat")].concat()
}

/// A worktree `dir` below the worktrees home on `branch`, created at HEAD.
fn wt(dir: &str, branch: &str) -> Vec<Step> {
    step(Step::Worktree {
        path: format!("{WORKTREES_HOME}/{dir}"),
        branch: Some(branch.to_owned()),
        lock: false,
        prunable: false,
    })
}

fn in_wt(dir: &str, path: &str, content: &str) -> Step {
    Step::Write {
        path: format!("{WT}/{dir}/{path}"),
        content: content.to_owned(),
    }
}

/// Every `worktree` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        add_basic(),
        add_dependencies(),
        add_refusals(),
        commit_scenarios(),
        merge_order_scenarios(),
        reap_scenarios(),
        vec![another_plans_steps()],
    ]
    .concat()
}

// --- add ----------------------------------------------------------------------

fn add_basic() -> Vec<Scenario> {
    let p = plan(&two_rows(), &[]);
    let with_wave = plan(&two_rows(), &["Stubs"]);
    let failed = [
        PipelineRow::new("P1", "a/").with_status("failed"),
        PipelineRow::new("P2", "b/").after(2, "P1"),
    ];
    let wave_done = || branch_with("hex/p--wave", Some("wave"), &[("wave.rs", "x\n")], "main");
    vec![
        scenario(
            "worktree-add-created-unchanged",
            spec(&p, vec![]),
            &[
                (J, "p1", &["add", PLAN, "P1"]),
                (T, "p1-again", &["add", PLAN, "P1"]),
                (J, "unknown", &["add", PLAN, "P9"]),
                (T, "dep-open", &["add", PLAN, "P2"]),
                (J, "dep-open", &["add", PLAN, "P2"]),
            ],
        ),
        scenario(
            "worktree-add-failed-dependency",
            spec(&plan(&failed, &[]), vec![]),
            &[
                (J, "p2", &["add", PLAN, "P2"]),
                (T, "p2", &["add", PLAN, "P2"]),
            ],
        ),
        scenario(
            "worktree-add-wave-first",
            spec(&with_wave, vec![]),
            &[
                (T, "p1-early", &["add", PLAN, "P1"]),
                (J, "wave", &["add", PLAN, "wave"]),
                (T, "wave-again", &["add", PLAN, "wave"]),
                (J, "p1-wave-open", &["add", PLAN, "P1"]),
            ],
        ),
        scenario(
            "worktree-add-from-wave-tip",
            spec(&with_wave, vec![wave_done()]),
            &[
                (T, "p1", &["add", PLAN, "P1"]),
                (J, "p1-again", &["add", PLAN, "P1"]),
            ],
        ),
        scenario(
            "worktree-add-update-fast-forward",
            spec(
                &with_wave,
                vec![
                    wt("p1", "hex/p--p1"),
                    branch_with("hex/p--wave", Some("wave"), &[("wave.rs", "x\n")], "main"),
                ]
                .into_iter()
                .collect(),
            ),
            &[
                (T, "p1-update", &["add", PLAN, "P1"]),
                (J, "p1-again", &["add", PLAN, "P1"]),
            ],
        ),
        scenario(
            "worktree-add-feature-from-checkout",
            spec(&p, vec![on_feat()]),
            &[
                (J, "p1", &["add", PLAN, "P1"]),
                (T, "p1-again", &["add", PLAN, "P1"]),
            ],
        ),
    ]
}

/// Two dependencies with unrelated tips: the second is merged into the new worktree.
fn add_dependencies() -> Vec<Scenario> {
    let rows = vec![
        PipelineRow::new("P1", "a/"),
        PipelineRow::new("P2", "b/"),
        PipelineRow::new("P3", "c/").after(2, "P1, P2"),
    ];
    let p = plan(&rows, &[]);
    let diverged = |a: &str, b: &str| {
        vec![
            branch_with("hex/p--p1", Some("P1.1"), &[("a/x.rs", a)], "main"),
            branch_with("hex/p--p2", Some("P2.1"), &[("b/x.rs", b)], "main"),
        ]
    };
    let same_file = vec![
        branch_with(
            "hex/p--p1",
            Some("P1.1"),
            &[("shared.txt", "one\n")],
            "main",
        ),
        branch_with(
            "hex/p--p2",
            Some("P2.1"),
            &[("shared.txt", "two\n")],
            "main",
        ),
    ];
    let own_commits = [
        branch_with("tmp", None, &[("own.rs", "mine\n")], "main"),
        branch_with("hex/p--wave", Some("wave"), &[("wave.rs", "x\n")], "main"),
        wt("p1", "hex/p--p1"),
        step(Step::Ref {
            name: "refs/heads/hex/p--p1".to_owned(),
            target: "tmp".to_owned(),
        }),
    ];
    vec![
        scenario(
            "worktree-add-merges-two-dependencies",
            spec(&p, diverged("one\n", "two\n")),
            &[
                (T, "p3", &["add", PLAN, "P3"]),
                (J, "p3-again", &["add", PLAN, "P3"]),
            ],
        ),
        scenario(
            "worktree-add-merge-conflict",
            spec(&p, same_file),
            &[
                (J, "p3", &["add", PLAN, "P3"]),
                (T, "p3-again", &["add", PLAN, "P3"]),
            ],
        ),
        scenario(
            "worktree-add-own-commits-refused",
            spec(&plan(&two_rows(), &["Stubs"]), own_commits.to_vec()),
            &[
                (J, "p1", &["add", PLAN, "P1"]),
                (T, "p1", &["add", PLAN, "P1"]),
            ],
        ),
    ]
}

fn add_refusals() -> Vec<Scenario> {
    let p = plan(&two_rows(), &[]);
    let both: &[Run<'_>] = &[
        (J, "p1", &["add", PLAN, "P1"]),
        (T, "p1", &["add", PLAN, "P1"]),
    ];
    let recorded_main = p.replace("- Tier: high\n", "- Tier: high\n- Feature-branch: main\n");
    let recorded_pipeline = p.replace(
        "- Tier: high\n",
        "- Tier: high\n- Feature-branch: hex/p--p2\n",
    );
    vec![
        scenario(
            "worktree-add-branch-checked-out-elsewhere",
            spec(
                &p,
                vec![step(Step::Worktree {
                    path: "elsewhere".to_owned(),
                    branch: Some("hex/p--p1".to_owned()),
                    lock: false,
                    prunable: false,
                })],
            ),
            both,
        ),
        scenario(
            "worktree-add-path-not-registered",
            spec(&p, vec![step(in_wt("p--p1", "stray.txt", "x\n"))]),
            both,
        ),
        scenario(
            "worktree-add-wrong-branch",
            spec(&p, vec![wt("p--p1", "other")]),
            both,
        ),
        scenario(
            "worktree-add-prunable-entry",
            spec(
                &p,
                vec![step(Step::Worktree {
                    path: format!("{WORKTREES_HOME}/p1"),
                    branch: Some("hex/p--p1".to_owned()),
                    lock: false,
                    prunable: true,
                })],
            ),
            both,
        ),
        scenario(
            "worktree-add-recorded-feature-is-trunk",
            spec(&recorded_main, vec![]),
            both,
        ),
        scenario(
            "worktree-add-recorded-feature-is-pipeline",
            spec(&recorded_pipeline, vec![]),
            both,
        ),
        scenario(
            "worktree-add-plan-missing",
            spec(&p, vec![]),
            &[
                (J, "missing", &["add", ".agents/plans/none.md", "P1"]),
                (T, "missing", &["add", ".agents/plans/none.md", "P1"]),
            ],
        ),
    ]
}

// --- commit -------------------------------------------------------------------

const P1_DIR: &str = "{root}/.agents/worktrees/p1";

fn commit_fixture(text: &str, extra: Vec<Vec<Step>>) -> FixtureSpec {
    let mut steps = vec![Step::Commit {
        message: "chore: fixture".to_owned(),
        files: vec![
            plan_file("p", text),
            ("a/tracked.rs".to_owned(), "t\n".to_owned()),
        ],
    }];
    steps.extend(extra.into_iter().flatten());
    git(steps)
}

fn commit_scenarios() -> Vec<Scenario> {
    let p = plan(&two_rows(), &[]);
    let armed = step(Step::Ref {
        name: "refs/heads/backup/hex/p--p1-pre-finalize".to_owned(),
        target: "HEAD".to_owned(),
    });
    let p1 = || wt("p1", "hex/p--p1");
    let globs = plan(
        &[
            PipelineRow::new("P1", "lib/**"),
            PipelineRow::new("P2", "docs/*.md"),
        ],
        &[],
    );
    let wave = plan(&two_rows(), &["Stubs"]);
    vec![
        scenario(
            "worktree-commit-with-and-without-step",
            commit_fixture(
                &p,
                vec![
                    p1(),
                    step(in_wt("p1", "a/one.rs", "1\n")),
                    step(in_wt("p1", "a/two.rs", "2\n")),
                    step(in_wt("p1", "a/three.rs", "3\n")),
                ],
            ),
            &[
                (
                    J,
                    "step",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "feat: one",
                        "--step",
                        "P1.1",
                        "--",
                        "a/one.rs",
                    ],
                ),
                (
                    T,
                    "plain",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "feat: two",
                        "--",
                        "a/two.rs",
                    ],
                ),
                (
                    J,
                    "absolute",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "feat: three",
                        "--",
                        "{root}/.agents/worktrees/p1/a/three.rs",
                    ],
                ),
                (
                    T,
                    "again",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "feat: again",
                        "--step",
                        "P1.1",
                        "--",
                        "a/one.rs",
                    ],
                ),
            ],
        ),
        scenario(
            "worktree-commit-path-refusals",
            commit_fixture(
                &p,
                vec![
                    p1(),
                    step(in_wt("p1", "z.txt", "z\n")),
                    step(in_wt("p1", "a/ok.rs", "ok\n")),
                ],
            ),
            &[
                (
                    J,
                    "out-of-set",
                    &["commit", "--worktree", P1_DIR, "-m", "m", "--", "z.txt"],
                ),
                (
                    T,
                    "dotdot",
                    &["commit", "--worktree", P1_DIR, "-m", "m", "--", "../x"],
                ),
                (
                    J,
                    "absolute-outside",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "/etc/hostname",
                    ],
                ),
                (T, "no-paths", &["commit", "--worktree", P1_DIR, "-m", "m"]),
                (
                    J,
                    "empty-path",
                    &["commit", "--worktree", P1_DIR, "-m", "m", "--", ""],
                ),
                (
                    T,
                    "one-bad-of-two",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "a/ok.rs",
                        "z.txt",
                    ],
                ),
            ],
        ),
        scenario(
            "worktree-commit-message-and-step-refusals",
            commit_fixture(&p, vec![p1(), step(in_wt("p1", "a/ok.rs", "ok\n"))]),
            &[
                (
                    J,
                    "trailer-in-message",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "feat: x\nHex-Step: P1.1",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    T,
                    "unknown-step",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--step",
                        "P9.9",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    J,
                    "nothing-to-commit",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "a/tracked.rs",
                    ],
                ),
                (
                    T,
                    "missing-file",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "a/missing.rs",
                    ],
                ),
            ],
        ),
        scenario(
            "worktree-commit-not-a-pipeline-worktree",
            commit_fixture(
                &p,
                vec![
                    p1(),
                    wt("odd", "odd"),
                    wt("zz", "hex/zz--p1"),
                    wt("nine", "hex/p--p9"),
                    armed,
                    step(in_wt("p1", "a/ok.rs", "ok\n")),
                ],
            ),
            &[
                (
                    J,
                    "primary",
                    &[
                        "commit",
                        "--worktree",
                        "{root}",
                        "-m",
                        "m",
                        "--",
                        "a/tracked.rs",
                    ],
                ),
                (
                    T,
                    "unregistered",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/nowhere",
                        "-m",
                        "m",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    J,
                    "odd-branch",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/odd",
                        "-m",
                        "m",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    T,
                    "no-plan-for-slug",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/zz",
                        "-m",
                        "m",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    J,
                    "no-such-pipeline",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/nine",
                        "-m",
                        "m",
                        "--",
                        "a/ok.rs",
                    ],
                ),
                (
                    T,
                    "armed-finalize",
                    &["commit", "--worktree", P1_DIR, "-m", "m", "--", "a/ok.rs"],
                ),
            ],
        ),
        scenario(
            "worktree-commit-wave-step",
            commit_fixture(
                &wave,
                vec![
                    wt("wave", "hex/p--wave"),
                    step(in_wt("wave", "wave.rs", "w\n")),
                ],
            ),
            &[
                (
                    J,
                    "wave",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/wave",
                        "-m",
                        "feat: stubs",
                        "--step",
                        "wave",
                        "--",
                        "wave.rs",
                    ],
                ),
                (
                    T,
                    "step-of-another-chain",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/wave",
                        "-m",
                        "m",
                        "--step",
                        "P1.1",
                        "--",
                        "wave.rs",
                    ],
                ),
            ],
        ),
        scenario(
            "worktree-commit-declared-set-forms",
            commit_fixture(
                &globs,
                vec![
                    wt("p1", "hex/p--p1"),
                    wt("p2", "hex/p--p2"),
                    step(in_wt("p1", "lib/deep/x.rs", "x\n")),
                    step(in_wt("p1", "lib/y.rs", "y\n")),
                    step(in_wt("p2", "docs/a.md", "a\n")),
                    step(in_wt("p2", "docs/b.txt", "b\n")),
                ],
            ),
            &[
                (
                    J,
                    "prefix",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "lib/deep/x.rs",
                    ],
                ),
                (
                    T,
                    "dot-slash",
                    &[
                        "commit",
                        "--worktree",
                        P1_DIR,
                        "-m",
                        "m",
                        "--",
                        "./lib/y.rs",
                    ],
                ),
                (
                    J,
                    "glob",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/p2",
                        "-m",
                        "m",
                        "--",
                        "docs/a.md",
                    ],
                ),
                (
                    T,
                    "glob-miss",
                    &[
                        "commit",
                        "--worktree",
                        "{root}/.agents/worktrees/p2",
                        "-m",
                        "m",
                        "--",
                        "docs/b.txt",
                    ],
                ),
            ],
        ),
    ]
}

// --- merge-order --------------------------------------------------------------

/// Chains in every state `merge-order` words: `wave` merged, `P1` merged by
/// its table row, `P2` and `P7` ready, `P3` failed, `P4` missing, `P5`
/// incomplete and, when `blocked`, `P6` blocked by a file outside its set.
fn order_spec(blocked: bool) -> FixtureSpec {
    let mut rows = vec![
        PipelineRow::new("P1", "a/").with_status("merged"),
        PipelineRow::new("P2", "b/"),
        PipelineRow::new("P4", "d/"),
        PipelineRow::new("P5", "e/"),
        PipelineRow::new("P7", "g/").after(2, "P2"),
    ];
    if blocked {
        rows.push(PipelineRow::new("P3", "c/").with_status("failed"));
        rows.push(PipelineRow::new("P6", "f/"));
    }
    let mut parts = vec![
        on_feat(),
        step(work(Some("wave"), &[("wave.rs", "w\n")])),
        branch("hex/p--wave", None),
        branch("hex/p--p5", None),
        branch_with("hex/p--p2", Some("P2.1"), &[("b/x.rs", "b\n")], "feat"),
        [
            branch("hex/p--p7", Some("hex/p--p2")),
            checkout("hex/p--p7"),
            step(work(Some("P7.1"), &[("g/x.rs", "g\n")])),
            checkout("feat"),
        ]
        .concat(),
    ];
    if blocked {
        parts.push(branch_with(
            "hex/p--p6",
            Some("P6.1"),
            &[("zzz.txt", "z\n"), ("f/ok.rs", "f\n")],
            "feat",
        ));
    }
    spec(&plan(&rows, &["Stubs"]), parts)
}

fn merge_order_scenarios() -> Vec<Scenario> {
    let order: &[Run<'_>] = &[
        (J, "order", &["merge-order", PLAN]),
        (T, "order", &["merge-order", PLAN]),
    ];
    vec![
        scenario("worktree-merge-order-every-word", order_spec(true), order),
        scenario("worktree-merge-order-ready", order_spec(false), order),
        scenario(
            "worktree-merge-order-nothing-started",
            spec(&plan(&two_rows(), &["Stubs"]), vec![]),
            order,
        ),
        scenario(
            "worktree-merge-order-plan-missing",
            spec(&plan(&two_rows(), &[]), vec![]),
            &[
                (J, "missing", &["merge-order", ".agents/plans/none.md"]),
                (T, "missing", &["merge-order", ".agents/plans/none.md"]),
            ],
        ),
    ]
}

// --- reap ---------------------------------------------------------------------

/// One worktree per keep reason: `p2` not merged, `p3` dirty (six files, five
/// listed), `p4` merged but its step not done, `p5` merged with its directory gone.
fn reap_kept_spec() -> FixtureSpec {
    let rows = vec![
        PipelineRow::new("P2", "b/"),
        PipelineRow::new("P3", "c/"),
        PipelineRow::new("P4", "d/"),
        PipelineRow::new("P5", "e/"),
    ];
    let dirty: Vec<Step> = (1..=6)
        .map(|n| in_wt("p3", &format!("f{n}.txt"), "d\n"))
        .collect();
    spec(
        &plan(&rows, &[]),
        vec![
            on_feat(),
            step(work(Some("P3.1"), &[("c/x.rs", "c\n")])),
            step(work(Some("P5.1"), &[("e/x.rs", "e\n")])),
            branch_with("tmp", None, &[("ahead.rs", "x\n")], "feat"),
            wt("p2", "hex/p--p2"),
            wt("p3", "hex/p--p3"),
            wt("p4", "hex/p--p4"),
            step(Step::Worktree {
                path: format!("{WORKTREES_HOME}/p5"),
                branch: Some("hex/p--p5".to_owned()),
                lock: false,
                prunable: true,
            }),
            step(Step::Ref {
                name: "refs/heads/hex/p--p2".to_owned(),
                target: "tmp".to_owned(),
            }),
            dirty,
        ],
    )
}

fn reap_scenarios() -> Vec<Scenario> {
    let with_plan: &[Run<'_>] = &[
        (J, "reap", &["reap", PLAN]),
        (T, "reap-again", &["reap", PLAN]),
    ];
    let removes = {
        let rows = vec![
            PipelineRow::new("P1", "a/"),
            PipelineRow::new("P2", "b/").after(2, "P1"),
        ];
        spec(
            &plan(&rows, &["Stubs"]),
            vec![
                on_feat(),
                step(work(Some("wave"), &[("wave.rs", "w\n")])),
                step(work(Some("P1.1"), &[("a/x.rs", "a\n")])),
                wt("wave", "hex/p--wave"),
                wt("p1", "hex/p--p1"),
            ],
        )
    };
    let kept = reap_kept_spec();
    let planless = {
        let rows = vec![PipelineRow::new("P1", "a/"), PipelineRow::new("P4", "d/")];
        // Recorded, so a `reap` without a plan finds the feature branch `feat`.
        let recorded =
            plan(&rows, &[]).replace("- Tier: high\n", "- Tier: high\n- Feature-branch: feat\n");
        spec(
            &recorded,
            vec![
                on_feat(),
                step(work(Some("P1.1"), &[("a/x.rs", "a\n")])),
                wt("p1", "hex/p--p1"),
                wt("p4", "hex/p--p4"),
                wt("qq", "hex/q--p1"),
                step(Step::Worktree {
                    path: "sibling".to_owned(),
                    branch: Some("hex/p--sib".to_owned()),
                    lock: false,
                    prunable: false,
                }),
            ],
        )
    };
    vec![
        scenario("worktree-reap-removes-and-marks", removes, with_plan),
        scenario("worktree-reap-kept-reasons", kept, with_plan),
        scenario(
            "worktree-reap-without-plan",
            planless.clone(),
            &[(J, "reap", &["reap"]), (T, "reap-again", &["reap"])],
        ),
        scenario(
            "worktree-reap-plan-scopes-the-slug",
            planless,
            &[(J, "reap", &["reap", PLAN]), (T, "reap-again", &["reap"])],
        ),
        scenario(
            "worktree-reap-nothing-to-do",
            spec(&plan(&two_rows(), &[]), vec![]),
            &[(J, "reap", &["reap", PLAN]), (T, "reap", &["reap"])],
        ),
        scenario(
            "worktree-reap-plan-missing",
            spec(&plan(&two_rows(), &[]), vec![]),
            &[
                (J, "missing", &["reap", ".agents/plans/none.md"]),
                (T, "missing", &["reap", ".agents/plans/none.md"]),
            ],
        ),
    ]
}

// --- done-step detection --------------------------------------------------------

/// A `wave` commit of plan `q` on plan `p`'s feature branch leaves `p`'s own
/// wave open: `add P1` is refused and `merge-order` calls the wave missing.
fn another_plans_steps() -> Scenario {
    let own = plan(&two_rows(), &["Stubs"]);
    let sibling = plan(&two_rows(), &["Other stubs"]);
    let steps = vec![
        commit_files(&[plan_file("p", &own), plan_file("q", &sibling)]),
        // `main` is the trunk, so plan `p`'s feature branch is `hex/p`.
        Step::Branch {
            name: "hex/p".to_owned(),
            at: None,
        },
        Step::Checkout {
            rev: "hex/p".to_owned(),
        },
        Step::Commit {
            message: "feat: work\n\nHex-Step: wave\nHex-Plan: .agents/plans/q.md".to_owned(),
            files: vec![("q/wave.rs".to_owned(), "from plan q\n".to_owned())],
        },
        Step::Checkout {
            rev: "main".to_owned(),
        },
    ];
    scenario(
        "worktree-done-steps-follow-the-plan",
        git(steps),
        &[
            (T, "order-before", &["merge-order", PLAN]),
            (J, "add-p1", &["add", PLAN, "P1"]),
            (T, "add-p1-again", &["add", PLAN, "P1"]),
            (J, "order-after", &["merge-order", PLAN]),
        ],
    )
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::scenarios::Isolation;

    #[test]
    fn names_are_unique_and_every_scenario_is_per_side_with_probes() {
        let all = all();
        let mut names: Vec<_> = all.iter().map(|s| s.name.clone()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for sc in &all {
            assert_eq!(sc.isolation, Isolation::PerSide, "{}", sc.name);
            assert!(sc.name.starts_with("worktree-"), "{}", sc.name);
            assert!(!sc.probes.is_empty(), "{}", sc.name);
        }
    }
}
