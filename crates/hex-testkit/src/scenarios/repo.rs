//! Repository shape: no git, a root below the top level, detached, bare, unborn.

use super::{Divergence, Invocation, Mode};
use super::{MEMORY, Scenario, commit, git, memory, one, plain, runs, symlink, write};
use crate::fixture::{FixtureSpec, RepoKind, Step};

const ACTIVE: &str = "# D\n\nState: active\n";

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![
        not_git(),
        below_toplevel(),
        below_toplevel_own_memory(),
        below_toplevel_no_memory(),
        detached(),
        bare(),
        unborn(),
        bad_root(),
    ]
}

fn not_git() -> Scenario {
    let pointers = "- Plans: `docs/plans/`\n- Forge: github";
    one(
        "repo-not-git",
        plain(vec![
            write(
                MEMORY,
                &memory(pointers, "- Active plan: `docs/plans/a.md`"),
            ),
            write("docs/plans/a.md", "# A\n\n## Status\n\n- State: planning\n"),
            write(".agents/discussions/a-active.md", ACTIVE),
            write(".agents/discussions/b-parked.md", "State: parked\n"),
            write(
                ".agents/goals/g.md",
                "Source: x\n\n## Definition of done\n\n- [x] a\n- [ ] b\n",
            ),
        ]),
    )
}

fn below_toplevel() -> Scenario {
    let spec = FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: Some("pkg/inner".to_owned()),
        steps: vec![
            commit(&[
                (MEMORY, &memory("- Discussions: `talk/`", "")),
                ("talk/a.md", ACTIVE),
                ("pkg/inner/keep.txt", "x\n"),
            ]),
            write("talk/b.md", ACTIVE),
        ],
    };
    runs("repo-below-toplevel", spec, &[("status", &[])])
}

fn below_toplevel_own_memory() -> Scenario {
    let spec = FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: Some("pkg".to_owned()),
        steps: vec![
            commit(&[
                ("pkg/.agents/memory/hex.md", &memory("", "")),
                ("pkg/.agents/discussions/a-clean.md", ACTIVE),
                ("pkg/.agents/discussions/b-dirty.md", ACTIVE),
                (".agents/discussions/top.md", ACTIVE),
            ]),
            write(
                "pkg/.agents/discussions/b-dirty.md",
                "State: active\nchanged\n",
            ),
            write("pkg/.agents/discussions/c-new.md", ACTIVE),
        ],
    };
    runs("repo-below-toplevel-own-memory", spec, &[("status", &[])])
}

fn below_toplevel_no_memory() -> Scenario {
    let spec = FixtureSpec {
        kind: RepoKind::Git,
        root_subdir: Some("pkg".to_owned()),
        steps: vec![commit(&[
            ("pkg/a.txt", "x\n"),
            (".agents/discussions/top.md", ACTIVE),
        ])],
    };
    runs("repo-below-toplevel-no-memory", spec, &[("status", &[])])
}

fn detached() -> Scenario {
    one(
        "repo-detached-head",
        git(vec![
            commit(&[("a.txt", "1\n")]),
            Step::Ref {
                name: "refs/heads/backup/main-pre-finalize".to_owned(),
                target: "HEAD".to_owned(),
            },
            Step::DetachHead,
        ]),
    )
}

fn bare() -> Scenario {
    let spec = FixtureSpec {
        kind: RepoKind::Bare,
        root_subdir: None,
        steps: vec![
            commit(&[("a.txt", "1\n")]),
            Step::Ref {
                name: "refs/heads/backup/main-pre-finalize".to_owned(),
                target: "HEAD".to_owned(),
            },
        ],
    };
    one("repo-bare", spec)
}

fn unborn() -> Scenario {
    one("repo-unborn-head", git(Vec::new()))
}

/// `--root` names a symlink to nothing: no directory, so the refusal comes
/// before any status is built. Python exits 1; the binary exits 2 with empty
/// stdout (a usage error), which is the declared divergence.
fn bad_root() -> Scenario {
    let divergence = Divergence::exit(
        2,
        "",
        "adr_0029 C-2906: a --root that is no directory is a usage error, exit 2 with empty stdout, where Python exits 1",
    );
    let invocations = [("json", Mode::Json), ("text", Mode::Text)]
        .into_iter()
        .map(|(suffix, mode)| {
            Invocation::new(
                &format!("bad-root-{suffix}"),
                &["--root", "{root}/dangling-root", "status"],
                mode,
            )
            .diverging(divergence.clone())
        })
        .collect();
    Scenario::new(
        "repo-dangling-root",
        git(vec![
            commit(&[("a.txt", "1\n")]),
            symlink("dangling-root", "no-such-dir"),
        ]),
        invocations,
    )
}
