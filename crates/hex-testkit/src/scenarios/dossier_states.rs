//! `status --dossier`: state refusals and their fixes, the tier floor, the
//! 120-character echo bound and the ratified fields.

use super::dossier::{engaged, with_state};
use super::{FixtureSpec, Scenario, commit, git, runs};

fn path(name: &str) -> String {
    format!(".agents/discussions/{name}.md")
}

pub(super) fn scenarios() -> Vec<Scenario> {
    vec![states(), tiers(), echo(), ratified()]
}

fn build(files: &[(String, String)]) -> FixtureSpec {
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    git(vec![commit(&refs)])
}

fn states() -> Scenario {
    let cases: [(&str, &str); 14] = [
        ("ok", "handed-off → architect"),
        ("ok-middot", "handed-off → architect · note"),
        ("ok-nbsp", "handed-off → architect&nbsp;note"),
        ("plan", "handed-off → plan"),
        ("loop", "handed-off → loop"),
        ("context", "handed-off → context"),
        ("dropped", "handed-off → dropped"),
        ("active", "active"),
        ("parked", "parked"),
        ("parked-was", "parked (was handed-off → architect)"),
        ("other", "banana"),
        ("ascii-arrow", "handed-off -> architect"),
        ("capitalised", "Handed-off → architect"),
        ("trailing-text", "handed-off → architect and more"),
    ];
    let files: Vec<(String, String)> = cases
        .iter()
        .map(|(slug, state)| (path(slug), with_state(state)))
        .collect();
    let slugs: Vec<&str> = cases.iter().map(|(slug, _)| *slug).collect();
    let paths: Vec<String> = slugs.iter().map(|s| path(s)).collect();
    let args: Vec<[&str; 2]> = paths.iter().map(|p| ["--dossier", p.as_str()]).collect();
    let args: Vec<(&str, &[&str])> = slugs
        .iter()
        .zip(&args)
        .map(|(s, a)| (*s, a.as_slice()))
        .collect();
    runs("dossier-states", build(&files), &args)
}

fn tiers() -> Scenario {
    let files = [
        (path("ok"), engaged("", "")),
        (path("plan"), with_state("handed-off → plan")),
    ];
    let ok = ".agents/discussions/ok.md";
    let plan = ".agents/discussions/plan.md";
    runs(
        "dossier-tiers",
        build(&files),
        &[
            ("low", &["--dossier", ok, "--tier", "low"]),
            ("medium", &["--dossier", ok, "--tier", "medium"]),
            ("high", &["--dossier", ok, "--tier", "high"]),
            ("xhigh", &["--dossier", ok, "--tier", "xhigh"]),
            ("max", &["--dossier", ok, "--tier", "max"]),
            ("auto", &["--dossier", ok, "--tier", "auto"]),
            ("low-wrong-state", &["--dossier", plan, "--tier", "low"]),
            (
                "medium-wrong-state",
                &["--dossier", plan, "--tier", "medium"],
            ),
        ],
    )
}

fn echo() -> Scenario {
    let files = [
        (path("long-121"), with_state(&"x".repeat(121))),
        (path("exact-120"), with_state(&"x".repeat(120))),
        (path("multibyte-125"), with_state(&"é".repeat(125))),
        (path("quotes"), with_state("say \"hi\" and \"bye\"")),
        (path("control"), with_state("bell\u{7}esc\u{1b}[0mend")),
        (
            path("control-then-long"),
            with_state(&format!("\u{7}{}", "y".repeat(119))),
        ),
        (path("nbsp-cut"), with_state("odd&nbsp;value · more")),
    ];
    let slugs = [
        "long-121",
        "exact-120",
        "multibyte-125",
        "quotes",
        "control",
        "control-then-long",
        "nbsp-cut",
    ];
    let paths: Vec<String> = slugs.iter().map(|s| path(s)).collect();
    let args: Vec<[&str; 2]> = paths.iter().map(|p| ["--dossier", p.as_str()]).collect();
    let runs_arg: Vec<(&str, &[&str])> = slugs
        .iter()
        .zip(&args)
        .map(|(s, a)| (*s, a.as_slice()))
        .collect();
    runs("dossier-echo", build(&files), &runs_arg)
}

fn ratified() -> Scenario {
    let cases = [
        ("ok", "Ratified: 2026-11-02 → architect"),
        ("ok-leap", "Ratified: 2024-02-29 → architect"),
        ("ok-no-spaces", "Ratified:2026-11-02→architect"),
        ("missing", ""),
        ("malformed-no-arrow", "Ratified: 2026-11-02"),
        (
            "malformed-extra-word",
            "Ratified: 2026-11-02 → architect now",
        ),
        ("malformed-ascii-arrow", "Ratified: 2026-11-02 -> architect"),
        ("bad-date-month", "Ratified: 2026-13-45 → architect"),
        ("bad-date-shape", "Ratified: 26-1-1 → architect"),
        ("bad-date-year-zero", "Ratified: 0000-01-01 → architect"),
        ("bad-date-not-leap", "Ratified: 2025-02-29 → architect"),
        ("wrong-target", "Ratified: 2026-11-02 → plan"),
        (
            "first-line-wins",
            "Ratified: broken\nRatified: 2026-11-02 → architect",
        ),
        ("indented", " Ratified: 2026-11-02 → architect"),
    ];
    let files: Vec<(String, String)> = cases
        .iter()
        .map(|(s, r)| (path(s), engaged(r, "")))
        .collect();
    let mut all = files;
    all.push((
        path("below-heading"),
        "# D\n\nState: handed-off → architect\nUpdated: 2026-11-01\n\n## Notes\n\nRatified: 2026-11-02 → architect\n".to_owned(),
    ));
    let slugs: Vec<&str> = cases
        .iter()
        .map(|(s, _)| *s)
        .chain(["below-heading"])
        .collect();
    let paths: Vec<String> = slugs.iter().map(|s| path(s)).collect();
    let args: Vec<[&str; 2]> = paths.iter().map(|p| ["--dossier", p.as_str()]).collect();
    let runs_arg: Vec<(&str, &[&str])> = slugs
        .iter()
        .zip(&args)
        .map(|(s, a)| (*s, a.as_slice()))
        .collect();
    runs("dossier-ratified", build(&all), &runs_arg)
}
