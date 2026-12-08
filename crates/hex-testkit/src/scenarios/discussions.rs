//! Discussion artifacts: State parsing and the git state that decides the edit lock.

use super::{Scenario, commit, git, one, write};
use crate::fixture::Step;

const H: &str = ".agents/discussions";

fn at(name: &str) -> String {
    format!("{H}/{name}")
}

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![
        states(),
        git_states(),
        ignored_file(),
        ignored_home(),
        renamed(),
        renamed_from_outside(),
    ]
}

fn states() -> Scenario {
    let late = |n: usize| format!("{}State: active\n", "# filler\n".repeat(n));
    let files: Vec<(&str, String)> = vec![
        (
            "a-handed-off.md",
            "# T\n\nState: handed-off → architect · Updated: 2026-11-01\n".to_owned(),
        ),
        ("b-parked.md", "State: parked\n".to_owned()),
        ("c-no-state.md", "# no state line\n".to_owned()),
        ("d-line15.md", late(14)),
        ("e-line16.md", late(15)),
        ("f-nbsp.md", "State: active&nbsp;Updated: x\n".to_owned()),
        (
            "g-double-space.md",
            "State: active  Updated: 2026\n".to_owned(),
        ),
        (
            "h-updated.md",
            "State: active Updated: 2026-01-01\n".to_owned(),
        ),
        ("i-plan.md", "State: handed-off → plan\n".to_owned()),
        ("j-blank.md", "State:   \n".to_owned()),
        ("k-indented.md", " State: active\n".to_owned()),
        ("l-lowercase.md", "state: active\n".to_owned()),
        (
            "m-first-wins.md",
            "State: parked\nState: active\n".to_owned(),
        ),
        ("n-active-word.md", "State: active (resumed)\n".to_owned()),
        ("o-activeish.md", "State: inactive\n".to_owned()),
        (
            "p-middot.md",
            "State: active · Updated: 2026-12-01\n".to_owned(),
        ),
        ("q-tight-middot.md", "State: active·Updated\n".to_owned()),
        ("r-trailing-space.md", "State: parked   \n".to_owned()),
        ("s-not-md.txt", "State: active\n".to_owned()),
    ];
    let paths: Vec<String> = files.iter().map(|(n, _)| at(n)).collect();
    let refs: Vec<(&str, &str)> = paths
        .iter()
        .zip(&files)
        .map(|(p, (_, c))| (p.as_str(), c.as_str()))
        .collect();
    one("discussions-states", git(vec![commit(&refs)]))
}

fn git_states() -> Scenario {
    one(
        "discussions-git-states",
        git(vec![
            commit(&[
                (&at("a-active-clean.md"), "State: active\n"),
                (&at("b-active-modified.md"), "State: active\n"),
                (&at("c-parked-modified.md"), "State: parked\n"),
                (&at("d-handed-clean.md"), "State: handed-off → plan\n"),
            ]),
            write(&at("b-active-modified.md"), "State: active\nedited\n"),
            write(&at("c-parked-modified.md"), "State: parked\nedited\n"),
            write(&at("e-active-untracked.md"), "State: active\n"),
            write(&at("f-parked-untracked.md"), "State: parked\n"),
            write(&at("g-nostate-untracked.md"), "# none\n"),
        ]),
    )
}

fn ignored_file() -> Scenario {
    one(
        "discussions-ignored-file",
        git(vec![
            commit(&[
                (".gitignore", "ignored-*.md\n"),
                (&at("a-clean.md"), "State: active\n"),
            ]),
            write(&at("ignored-active.md"), "State: active\n"),
            write(&at("ignored-parked.md"), "State: parked\n"),
        ]),
    )
}

fn ignored_home() -> Scenario {
    one(
        "discussions-ignored-home",
        git(vec![
            commit(&[(".gitignore", ".agents/discussions/\n")]),
            write(&at("a-active.md"), "State: active\n"),
            write(&at("b-parked.md"), "State: parked\n"),
        ]),
    )
}

fn renamed() -> Scenario {
    one(
        "discussions-renamed",
        git(vec![
            commit(&[
                (&at("old-name.md"), "State: active\n"),
                (&at("stay.md"), "State: active\n"),
            ]),
            Step::Rename {
                from: at("old-name.md"),
                to: at("new-name.md"),
            },
            write(&at("z-untracked.md"), "State: active\n"),
        ]),
    )
}

fn renamed_from_outside() -> Scenario {
    one(
        "discussions-renamed-from-outside",
        git(vec![
            commit(&[("notes/x.md", "State: active\n")]),
            Step::Rename {
                from: "notes/x.md".to_owned(),
                to: at("x.md"),
            },
        ]),
    )
}
