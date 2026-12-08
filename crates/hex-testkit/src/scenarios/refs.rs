//! Backup refs and worktrees.

use super::{Scenario, commit, git, one};
use crate::fixture::Step;

fn make_ref(name: &str) -> Step {
    Step::Ref {
        name: format!("refs/heads/{name}"),
        target: "HEAD".to_owned(),
    }
}

fn base() -> Step {
    commit(&[("a.txt", "1\n")])
}

fn with_refs(name: &str, refs: &[&str]) -> Scenario {
    let mut steps = vec![base()];
    steps.extend(refs.iter().map(|r| make_ref(r)));
    one(name, git(steps))
}

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![
        with_refs("refs-armed", &["backup/main-pre-finalize"]),
        with_refs("refs-inert", &["backup/main-0123abcd"]),
        with_refs(
            "refs-armed-other-branch",
            &["backup/elsewhere-pre-finalize"],
        ),
        with_refs("refs-other-kind", &["backup/scratch", "backup/x-y-z"]),
        with_refs(
            "refs-mixed",
            &[
                "backup/main-pre-finalize",
                "backup/main-pre-finalize-abcd1",
                "backup/main-abcd",
                "backup/other-pre-finalize",
                "backup/old-0000000000",
                "backup/odd",
            ],
        ),
        with_refs(
            "refs-inert-boundaries",
            &[
                "backup/b-abc",
                "backup/b-abcd",
                "backup/b-ABCD",
                "backup/b-abcdefg",
                &format!("backup/long-{}", "a".repeat(64)),
                &format!("backup/toolong-{}", "a".repeat(65)),
            ],
        ),
        slash_branch(),
        worktrees(),
    ]
}

fn slash_branch() -> Scenario {
    one(
        "refs-slash-branch",
        git(vec![
            base(),
            Step::Branch {
                name: "hex/feature".to_owned(),
                at: None,
            },
            Step::Checkout {
                rev: "hex/feature".to_owned(),
            },
            make_ref("backup/hex/feature-pre-finalize"),
            make_ref("backup/feature-pre-finalize"),
        ]),
    )
}

fn worktrees() -> Scenario {
    let wt = |path: &str, branch: Option<&str>, lock: bool, prunable: bool| Step::Worktree {
        path: path.to_owned(),
        branch: branch.map(str::to_owned),
        lock,
        prunable,
    };
    one(
        "worktrees-states",
        git(vec![
            base(),
            wt("wt-branch", Some("feature-a"), false, false),
            wt("wt-detached", None, false, false),
            wt("wt-locked", Some("feature-locked"), true, false),
            wt("wt-prunable", Some("feature-gone"), false, true),
        ]),
    )
}
