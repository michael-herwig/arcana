//! The `handoff` scenario catalogue: each token and its decision, every
//! `--mode` a shipped skill file passes (in JSON and text), armed and inert
//! refs, open goals and locking discussions, and the token precedence.

use super::calls;
use crate::fixture::Step;
use crate::scenarios::{MEMORY, Scenario, commit, git, memory, plain, write};

const HANDOFF: &[&str] = &["--root", "{root}", "handoff"];

/// The modes the shipped skill files pass, an empty mode (falsy in the
/// Python spine) and one with a space.
const MODES: [&str; 9] = [
    "execute",
    "hex-architect",
    "hex-discuss",
    "hex-finalize",
    "hex-init",
    "hex-loop",
    "hex-plan",
    "",
    "x y",
];

/// A plan in `state` with one pipeline row per Status cell.
fn plan(state: &str, statuses: &[&str]) -> String {
    let rows = statuses
        .iter()
        .enumerate()
        .map(|(i, s)| format!("| P{} | [Covers C-001] | `a/` | 1 | — | | {s} |\n", i + 1))
        .collect::<Vec<_>>()
        .concat();
    format!(
        "# Plan\n\n## Status\n\n- State: {state}\n- Tier: high\n- Next: /hex-execute p.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|---|---|---|---|---|---|---|\n{rows}"
    )
}

fn plan_at(slug: &str, state: &str, statuses: &[&str]) -> (String, String) {
    (format!(".agents/plans/{slug}.md"), plan(state, statuses))
}

fn commit_owned(files: &[(String, String)]) -> Step {
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    commit(&refs)
}

fn backup(name: &str) -> Step {
    Step::Ref {
        name: format!("refs/heads/backup/{name}"),
        target: "HEAD".to_owned(),
    }
}

/// `handoff` once without a mode, in JSON and text.
fn plain_run(name: &str, steps: Vec<Step>) -> Scenario {
    calls(name, git(steps), &[("handoff", HANDOFF)])
}

/// A scenario holding a plan file in `state`.
fn with_plan(name: &str, state: &str, statuses: &[&str]) -> Scenario {
    plain_run(name, vec![commit_owned(&[plan_at("p", state, statuses)])])
}

fn every_mode() -> Scenario {
    let argvs: Vec<Vec<&str>> = MODES
        .iter()
        .map(|m| vec!["--root", "{root}", "handoff", "--mode", *m])
        .collect();
    let slugs: Vec<String> = (0..MODES.len()).map(|i| format!("mode{i}")).collect();
    let mut runs: Vec<(&str, &[&str])> = vec![("none", HANDOFF)];
    runs.extend(
        slugs
            .iter()
            .map(String::as_str)
            .zip(argvs.iter().map(Vec::as_slice)),
    );
    calls(
        "handoff-modes-idle",
        git(vec![commit(&[("a.txt", "1\n")])]),
        &runs,
    )
}

fn mode_forms() -> Scenario {
    calls(
        "handoff-mode-forms",
        git(vec![commit_owned(&[plan_at("p", "review", &["merged"])])]),
        &[
            (
                "prefix",
                &["--root", "{root}", "handoff", "--mo", "hex-plan"],
            ),
            (
                "equals",
                &["--root", "{root}", "handoff", "--mode=hex-plan"],
            ),
            (
                "repeated",
                &["--root", "{root}", "handoff", "--mode", "a", "--mode", "b"],
            ),
            ("unknown-flag", &["--root", "{root}", "handoff", "--nope"]),
            ("missing-value", &["--root", "{root}", "handoff", "--mode"]),
        ],
    )
}

fn armed_scenarios() -> Vec<Scenario> {
    let base = || commit(&[("a.txt", "1\n")]);
    let armed_in_mode = calls(
        "handoff-armed-modes",
        git(vec![base(), backup("main-pre-finalize")]),
        &[
            ("plain", HANDOFF),
            (
                "mode",
                &["--root", "{root}", "handoff", "--mode", "hex-finalize"],
            ),
        ],
    );
    vec![
        armed_in_mode,
        plain_run(
            "handoff-armed-with-inert",
            vec![base(), backup("main-pre-finalize"), backup("main-abcd1234")],
        ),
        plain_run("handoff-inert-only", vec![base(), backup("main-abcd1234")]),
        plain_run(
            "handoff-armed-other-branch",
            vec![base(), backup("elsewhere-pre-finalize")],
        ),
        plain_run(
            "handoff-armed-slash-branch",
            vec![
                base(),
                Step::Branch {
                    name: "hex/feature".to_owned(),
                    at: None,
                },
                Step::Checkout {
                    rev: "hex/feature".to_owned(),
                },
                backup("hex/feature-pre-finalize"),
            ],
        ),
        plain_run(
            "handoff-armed-quoted-branch",
            vec![
                base(),
                Step::Branch {
                    name: "feat$x".to_owned(),
                    at: None,
                },
                Step::Checkout {
                    rev: "feat$x".to_owned(),
                },
                backup("feat$x-pre-finalize"),
            ],
        ),
        plain_run(
            "handoff-armed-detached",
            vec![base(), backup("main-pre-finalize"), Step::DetachHead],
        ),
    ]
}

fn discussion_scenarios() -> Vec<Scenario> {
    let d = |n: &str| format!(".agents/discussions/{n}.md");
    vec![
        plain_run(
            "handoff-discussion-untracked",
            vec![
                commit(&[("a.txt", "1\n")]),
                write(&d("one"), "State: active\n"),
            ],
        ),
        plain_run(
            "handoff-discussion-two-locking",
            vec![
                commit(&[("a.txt", "1\n")]),
                write(&d("one"), "State: active\n"),
                write(&d("two"), "State: active\n"),
            ],
        ),
        plain_run(
            "handoff-discussion-modified",
            vec![
                commit(&[(&d("one"), "State: active\n")]),
                write(&d("one"), "State: active\nedited\n"),
            ],
        ),
        plain_run(
            "handoff-discussion-committed-inert",
            vec![commit(&[(&d("one"), "State: active\n")])],
        ),
        plain_run(
            "handoff-discussion-parked",
            vec![
                commit(&[("a.txt", "1\n")]),
                write(&d("one"), "State: parked\n"),
            ],
        ),
    ]
}

fn plan_scenarios() -> Vec<Scenario> {
    let two = || {
        commit_owned(&[
            plan_at("a", "planning", &[]),
            plan_at("b", "executing", &["pending"]),
        ])
    };
    let pointers = |lines: &str| (MEMORY.to_owned(), memory("", lines));
    vec![
        with_plan("handoff-plan-planning", "planning", &[]),
        with_plan("handoff-plan-approved", "plan-approved", &["pending"]),
        with_plan(
            "handoff-plan-executing-counts",
            "executing",
            &[
                "merged", "pending", "pending", "failed", "Merged", "`failed`", "",
            ],
        ),
        with_plan(
            "handoff-plan-executing-clean",
            "executing",
            &["merged", "pending"],
        ),
        with_plan(
            "handoff-plan-executing-one-failed",
            "executing",
            &["failed"],
        ),
        with_plan("handoff-plan-review", "review", &["merged"]),
        with_plan("handoff-plan-landing", "landing", &["merged"]),
        with_plan("handoff-plan-done", "done", &["merged"]),
        with_plan("handoff-plan-unknown-state", "draft", &["pending"]),
        with_plan("handoff-plan-no-table", "planning", &[]),
        plain_run(
            "handoff-plan-no-state",
            vec![commit(&[(".agents/plans/p.md", "# Plan\n")])],
        ),
        plain_run("handoff-two-open-plans", vec![two()]),
        plain_run(
            "handoff-done-beside-open",
            vec![commit_owned(&[
                plan_at("a", "done", &["merged", "merged"]),
                plan_at("b", "review", &["merged"]),
            ])],
        ),
        plain_run(
            "handoff-two-active-pointers",
            vec![commit_owned(&[
                pointers(
                    "- Active plan: `.agents/plans/a.md`\n- Active plan: `.agents/plans/b.md`",
                ),
                plan_at("a", "planning", &[]),
            ])],
        ),
        plain_run(
            "handoff-one-active-pointer",
            vec![commit_owned(&[
                pointers("- Active plan: `.agents/plans/a.md`"),
                plan_at("a", "planning", &[]),
            ])],
        ),
        plain_run(
            "handoff-pointers-not-plans-ambiguous",
            vec![commit_owned(&[
                pointers("- Active plan: `x.md`\n- Active plan: `y.md`\n- Active plan:"),
                plan_at("a", "review", &[]),
            ])],
        ),
    ]
}

fn precedence_scenarios() -> Vec<Scenario> {
    let two_plans = || commit_owned(&[plan_at("a", "planning", &[]), plan_at("b", "review", &[])]);
    let lock = || write(".agents/discussions/one.md", "State: active\n");
    vec![
        plain_run(
            "handoff-armed-beats-locked-and-ambiguous",
            vec![two_plans(), lock(), backup("main-pre-finalize")],
        ),
        plain_run("handoff-locked-beats-ambiguous", vec![two_plans(), lock()]),
        plain_run(
            "handoff-locked-beats-single-plan",
            vec![commit_owned(&[plan_at("a", "review", &[])]), lock()],
        ),
    ]
}

fn evidence_scenarios() -> Vec<Scenario> {
    let goal = |slug: &str, boxes: &str| {
        (
            format!(".agents/goals/{slug}.md"),
            format!(
                "# G\n\nSource: plans/x.md · Updated: 2026-12-01\n\n## Definition of done\n\n{boxes}"
            ),
        )
    };
    vec![
        plain_run(
            "handoff-goals-open",
            vec![commit_owned(&[
                goal("a", "- [x] one\n- [ ] two\n"),
                goal("b", "- [x] one\n"),
                goal("c", "- [ ] one\n- [ ] two\n"),
                goal("d", ""),
            ])],
        ),
        plain_run(
            "handoff-worktrees-counted",
            vec![
                commit(&[("a.txt", "1\n")]),
                Step::Worktree {
                    path: "wt-a".to_owned(),
                    branch: Some("feature-a".to_owned()),
                    lock: false,
                    prunable: false,
                },
                Step::Worktree {
                    path: "wt-b".to_owned(),
                    branch: None,
                    lock: false,
                    prunable: false,
                },
            ],
        ),
        plain_run("handoff-no-commits", Vec::new()),
        plain_run(
            "handoff-memory-without-plans",
            vec![commit(&[(MEMORY, &memory("- Plans: `docs/plans/`", ""))])],
        ),
    ]
}

fn outside_git() -> Scenario {
    calls(
        "handoff-not-a-repository",
        plain(vec![write("a.txt", "1\n")]),
        &[
            ("handoff", HANDOFF),
            (
                "mode",
                &["--root", "{root}", "handoff", "--mode", "hex-plan"],
            ),
        ],
    )
}

/// Every `handoff` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    let mut out = vec![every_mode(), mode_forms(), outside_git()];
    out.extend(armed_scenarios());
    out.extend(discussion_scenarios());
    out.extend(plan_scenarios());
    out.extend(precedence_scenarios());
    out.extend(evidence_scenarios());
    out
}
