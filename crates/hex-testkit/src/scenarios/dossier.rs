//! `status --dossier`: argument shapes, every `not engaged` reason and the escapes.

use super::{Scenario, commit, git, runs, symlink, write};

pub(super) const HOME: &str = ".agents/discussions";

/// A discussion at the one State that engages the fast path.
pub(super) fn engaged(extra_header: &str, research: &str) -> String {
    format!(
        "# Dossier\n\nState: handed-off → architect · Updated: 2026-11-01\n{extra_header}\n## Research\n\n{research}\n"
    )
}

/// A discussion with `state` as its State value.
pub(super) fn with_state(state: &str) -> String {
    format!("# Dossier\n\nState: {state}\nUpdated: 2026-11-01\n\n## Notes\n\nbody\n")
}

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![args(), reasons(), escapes()]
}

fn args() -> Scenario {
    let ok = format!("{HOME}/ok.md");
    let spec = git(vec![commit(&[(&ok, &engaged("", ""))])]);
    runs(
        "dossier-args",
        spec,
        &[
            ("tier-without-dossier", &["--tier", "high"]),
            ("empty-path", &["--dossier", ""]),
            ("empty-path-with-tier", &["--dossier", "", "--tier", "high"]),
            ("engaged", &["--dossier", ".agents/discussions/ok.md"]),
            (
                "engaged-absolute",
                &["--dossier", "{root}/.agents/discussions/ok.md"],
            ),
            (
                "engaged-tier-auto",
                &["--dossier", ".agents/discussions/ok.md", "--tier", "auto"],
            ),
            (
                "bad-tier",
                &["--dossier", ".agents/discussions/ok.md", "--tier", "bogus"],
            ),
        ],
    )
}

fn reasons() -> Scenario {
    let files = [
        (".agents/discussions/ok.md", engaged("", "")),
        (".agents/plans/outside-home.md", engaged("", "")),
        (".agents/discussions-extra/lookalike.md", engaged("", "")),
        (
            ".agents/discussions/no-updated.md",
            "# x\n\nState: active\n".to_owned(),
        ),
        (
            ".agents/discussions/no-state.md",
            "# x\n\nUpdated: 2026-11-01\n".to_owned(),
        ),
        (
            ".agents/discussions/late.md",
            "# x\n\n## Notes\n\nState: handed-off → architect\nUpdated: 2026-11-01\n".to_owned(),
        ),
        (
            ".agents/discussions/lookalike.md",
            "# x\n\nState: active\nNotUpdated: 1\n".to_owned(),
        ),
        (
            ".agents/discussions/semi.md",
            "# x\n\nState: active;Updated: 1\n".to_owned(),
        ),
        (".agents/discussions/sub/inner.md", engaged("", "")),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
    let spec = git(vec![
        commit(&refs),
        symlink("dangling.md", "no-such-target.md"),
        write("../outside.md", &engaged("", "")),
    ]);
    runs(
        "dossier-reasons",
        spec,
        &[
            (
                "dotdot-in-home",
                &["--dossier", ".agents/discussions/../discussions/ok.md"],
            ),
            ("dot-slash", &["--dossier", "./.agents/discussions/ok.md"]),
            (
                "not-under-home",
                &["--dossier", ".agents/plans/outside-home.md"],
            ),
            (
                "not-under-home-dotdot",
                &["--dossier", ".agents/discussions/../plans/outside-home.md"],
            ),
            (
                "not-under-home-prefix",
                &["--dossier", ".agents/discussions-extra/lookalike.md"],
            ),
            (
                "not-under-home-absolute",
                &["--dossier", "{root}/../outside.md"],
            ),
            (
                "no-header-updated",
                &["--dossier", ".agents/discussions/no-updated.md"],
            ),
            (
                "no-header-state",
                &["--dossier", ".agents/discussions/no-state.md"],
            ),
            (
                "no-header-late",
                &["--dossier", ".agents/discussions/late.md"],
            ),
            (
                "no-header-lookalike",
                &["--dossier", ".agents/discussions/lookalike.md"],
            ),
            (
                "semicolon-updated",
                &["--dossier", ".agents/discussions/semi.md"],
            ),
            ("missing", &["--dossier", ".agents/discussions/missing.md"]),
            ("directory", &["--dossier", ".agents/discussions/sub"]),
            ("dangling-symlink", &["--dossier", "dangling.md"]),
            (
                "control-soh",
                &["--dossier", ".agents/discussions/ok.md\u{1}"],
            ),
            (
                "control-newline",
                &["--dossier", ".agents/discussions/ok.md\nFix: forged"],
            ),
            (
                "control-del",
                &["--dossier", ".agents/discussions/ok.\u{7f}md"],
            ),
            ("control-tab", &["--dossier", ".agents/discussions/\tok.md"]),
            (
                "non-ascii-missing",
                &["--dossier", ".agents/discussions/überprüfung.md"],
            ),
        ],
    )
}

fn escapes() -> Scenario {
    let spec = git(vec![
        commit(&[(".agents/discussions/ok.md", &engaged("", ""))]),
        write(".agents/plans/in-root.md", &engaged("", "")),
        write("../outside.md", &engaged("", "")),
        symlink(".agents/discussions/esc-root.md", "../../../outside.md"),
        symlink(".agents/discussions/esc-home.md", "../plans/in-root.md"),
        symlink(".agents/discussions/link-ok.md", "ok.md"),
    ]);
    runs(
        "dossier-escapes",
        spec,
        &[
            (
                "escapes-root",
                &["--dossier", ".agents/discussions/esc-root.md"],
            ),
            (
                "escapes-root-tier-low",
                &[
                    "--dossier",
                    ".agents/discussions/esc-root.md",
                    "--tier",
                    "low",
                ],
            ),
            (
                "escapes-home",
                &["--dossier", ".agents/discussions/esc-home.md"],
            ),
            (
                "escapes-home-tier-medium",
                &[
                    "--dossier",
                    ".agents/discussions/esc-home.md",
                    "--tier",
                    "medium",
                ],
            ),
            (
                "symlink-inside-home",
                &["--dossier", ".agents/discussions/link-ok.md"],
            ),
            (
                "symlink-inside-home-absolute",
                &["--dossier", "{root}/.agents/discussions/link-ok.md"],
            ),
        ],
    )
}
