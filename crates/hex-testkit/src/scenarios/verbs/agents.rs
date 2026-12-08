//! The `agents` scenario catalogue: installed-definition status in the project
//! and the isolated home, and `agents render` with and without `--check`.

use super::calls;
use crate::fixture::Step;
use crate::scenarios::{
    Implementation, Invocation, Mode, Probe, Scenario, commit, git, symlink, write,
};

/// Where the isolated home sits next to the repository root in a fixture.
const HOME_AGENTS: &str = "{root}/../home/.claude/agents";

fn base() -> Step {
    commit(&[("a.txt", "1\n")])
}

/// A setup run of `agents render --out <out>` through the binary on both fixtures.
fn render_setup(name: &str, out: &str) -> Invocation {
    Invocation::new(
        name,
        &["--root", "{root}", "agents", "render", "--out", out],
        Mode::Json,
    )
    .as_setup(Implementation::Binary)
}

/// A JSON and a text `agents` status run after `setup`.
fn status_after(name: &str, steps: Vec<Step>, setup: Vec<Invocation>) -> Scenario {
    let mut invocations = setup;
    for (suffix, mode) in [("json", Mode::Json), ("text", Mode::Text)] {
        invocations.push(Invocation::new(
            &format!("status-{suffix}"),
            &["--root", "{root}", "agents"],
            mode,
        ));
    }
    Scenario::new(name, git(steps), invocations).per_side()
}

/// A JSON and a text run of `argv` named `<slug>-json` and `<slug>-text`.
fn both(slug: &str, argv: &[&str]) -> Vec<Invocation> {
    [("json", Mode::Json), ("text", Mode::Text)]
        .map(|(suffix, mode)| Invocation::new(&format!("{slug}-{suffix}"), argv, mode))
        .into()
}

fn render_argv(out: &str) -> [&str; 6] {
    ["--root", "{root}", "agents", "render", "--out", out]
}

fn check_argv(out: &str) -> [&str; 7] {
    [
        "--root", "{root}", "agents", "render", "--out", out, "--check",
    ]
}

fn stale(role: &str) -> Step {
    write(
        &format!(".claude/agents/hex-{role}.md"),
        "an old hand-edited definition\n",
    )
}

fn status_scenarios() -> Vec<Scenario> {
    let steps_mixed = vec![
        base(),
        stale("reviewer"),
        stale("builder"),
        stale("explorer"),
    ];
    vec![
        status_after("agents-none", vec![base()], vec![]),
        status_after(
            "agents-project-current",
            vec![base()],
            vec![render_setup("seed-project", "{root}/.claude/agents")],
        ),
        status_after(
            "agents-home-current",
            vec![base()],
            vec![render_setup("seed-home", HOME_AGENTS)],
        ),
        status_after(
            "agents-stale-project-only",
            vec![base(), stale("explorer")],
            vec![],
        ),
        // A stale project copy shadows a current home copy: the project is looked at first.
        status_after(
            "agents-stale-project-over-current-home",
            steps_mixed,
            vec![render_setup("seed-home", HOME_AGENTS)],
        ),
        // A dangling link is not a file, so the lookup falls through to the home.
        status_after(
            "agents-dangling-link-falls-to-home",
            vec![
                base(),
                symlink(".claude/agents/hex-explorer.md", "nowhere.md"),
            ],
            vec![render_setup("seed-home", HOME_AGENTS)],
        ),
        // A directory by the file's name is not a file either.
        status_after(
            "agents-directory-by-name",
            vec![base(), write(".claude/agents/hex-tester.md/keep", "x\n")],
            vec![],
        ),
        calls(
            "agents-json-flag-position",
            git(vec![base()]),
            &[
                ("flag-before", &["--root", "{root}", "agents", "--json"]),
                ("flag-plain", &["--root", "{root}", "agents"]),
            ],
        ),
    ]
}

/// `agents render` writing the nine files.
fn render_scenarios() -> Vec<Scenario> {
    let probes = vec![
        Probe::dir("out-dir", "out"),
        Probe::dir("nested-dir", "deep/er/out"),
        Probe::dir("relative-dir", "o/x"),
        Probe::dir("out2-dir", "out2"),
    ];
    let mut invocations = both("render", &render_argv("{root}/out"));
    invocations.extend(both("render-nested", &render_argv("{root}/deep/er/out")));
    invocations.extend(both("render-relative", &render_argv("./o//x/")));
    invocations.extend(both(
        "render-json-before",
        &[
            "--root",
            "{root}",
            "agents",
            "--json",
            "render",
            "--out",
            "{root}/out2",
        ],
    ));
    vec![
        Scenario::new("agents-render", git(vec![base()]), invocations)
            .per_side()
            .with_probes(probes),
        Scenario::new(
            "agents-render-over-existing",
            git(vec![
                base(),
                write("out/hex-explorer.md", "stale\n"),
                write("out/hex-unrelated.md", "kept\n"),
            ]),
            both("render", &render_argv("{root}/out")),
        )
        .per_side()
        .with_probes(vec![
            Probe::dir("out-dir", "out"),
            Probe::file("out-unrelated", "out/hex-unrelated.md"),
        ]),
    ]
}

/// `agents render --check`: clean, missing, differing, extra.
fn check_scenarios() -> Vec<Scenario> {
    let mut clean = vec![render_setup("seed", "{root}/chk")];
    clean.extend(both("check", &check_argv("{root}/chk")));
    let mut extra = vec![render_setup("seed", "{root}/chk")];
    extra.extend(both("check", &check_argv("{root}/chk")));
    let mut abbreviated = both(
        "check-abbreviated",
        &[
            "--root",
            "{root}",
            "agents",
            "render",
            "--out",
            "{root}/chk",
            "--ch",
        ],
    );
    abbreviated.extend(both(
        "check-json-before",
        &[
            "--root",
            "{root}",
            "agents",
            "--json",
            "render",
            "--out",
            "{root}/chk",
            "--check",
        ],
    ));
    vec![
        Scenario::new(
            "agents-check-missing-dir",
            git(vec![base()]),
            both("check", &check_argv("{root}/chk")),
        )
        .per_side()
        .with_probes(vec![Probe::dir("chk-dir", "chk")]),
        Scenario::new("agents-check-clean", git(vec![base()]), clean).per_side(),
        Scenario::new(
            "agents-check-differs-and-missing",
            git(vec![base(), write("chk/hex-explorer.md", "stale\n")]),
            both("check", &check_argv("{root}/chk")),
        )
        .per_side()
        .with_probes(vec![Probe::file("chk-explorer", "chk/hex-explorer.md")]),
        // Only hex-*.md names count as extra; a directory of that name does too.
        Scenario::new(
            "agents-check-extra",
            git(vec![
                base(),
                write("chk/hex-zzz.md", "x\n"),
                write("chk/hex-sub.md/keep", "x\n"),
                write("chk/hex-notes.txt", "x\n"),
                write("chk/other.md", "x\n"),
            ]),
            extra,
        )
        .per_side(),
        Scenario::new(
            "agents-check-writes-nothing",
            git(vec![base(), write("chk/hex-explorer.md", "stale\n")]),
            both("check", &check_argv("{root}/chk")),
        )
        .per_side()
        .with_probes(vec![Probe::dir("chk-dir", "chk")]),
        Scenario::new("agents-check-flag-forms", git(vec![base()]), abbreviated).per_side(),
    ]
}

/// Argparse-invalid argv: exit 2 with empty stdout on both sides.
fn usage_scenarios() -> Vec<Scenario> {
    vec![calls(
        "agents-usage-errors",
        git(vec![base()]),
        &[
            (
                "render-without-out",
                &["--root", "{root}", "agents", "render"],
            ),
            (
                "unknown-subcommand",
                &["--root", "{root}", "agents", "bogus"],
            ),
            (
                "unknown-flag",
                &[
                    "--root", "{root}", "agents", "render", "--out", "{root}/o", "--bogus",
                ],
            ),
            (
                "out-without-value",
                &["--root", "{root}", "agents", "render", "--out"],
            ),
        ],
    )]
}

/// Every `agents` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        status_scenarios(),
        render_scenarios(),
        check_scenarios(),
        usage_scenarios(),
    ]
    .concat()
}
