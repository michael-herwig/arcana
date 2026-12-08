//! The `width` scenario catalogue: each `bound_by`, items from `--items` and
//! from `--plan`, the preference from the flag and from `hex.md`, the error
//! answers (exit 2) and `--kind free`. A build-bound answer reads the machine
//! (cores, `MemAvailable`, free disk); those facts are masked, and a per-worker
//! cost of `1e9` or `0.000001` pins the bound a scenario names, so the width
//! and `bound_by` stay exact on any host.

use super::calls;
use super::common::{PipelineRow, plan_file, plan_text};
use crate::fixture::FixtureSpec;
use crate::scenarios::{MEMORY, Mask, Scenario, commit, git};

/// A cost that makes its machine bound 1.
const HUGE: &str = "1000000000";
/// A cost that makes its machine bound far above any item count.
const TINY: &str = "0.000001";

/// A repository with one commit, no plan.
fn bare() -> FixtureSpec {
    git(vec![commit(&[("README.md", "fixture\n")])])
}

/// A repository whose `hex.md` carries `limits:` `yaml`.
fn with_limits(yaml: &str) -> FixtureSpec {
    let memory = format!(
        "# hex\n\n## Pointers\n\n- Plans: `.agents/plans/`\n\n## Preferences\n\n```yaml\n{yaml}\n```\n"
    );
    git(vec![commit(&[(MEMORY, memory.as_str())])])
}

/// A repository with plan `p`: P1 merged, P2 and P3 pending (ready after P1), P4 after both.
fn with_plan() -> FixtureSpec {
    let rows = vec![
        PipelineRow::new("P1", "a/").with_status("merged"),
        PipelineRow::new("P2", "b/").after(2, "P1"),
        PipelineRow::new("P3", "c/").after(2, "P1"),
        PipelineRow::new("P4", "d/").after(3, "P2, P3"),
    ];
    let (path, text) = plan_file("p", &plan_text("executing", &rows, &[]));
    git(vec![commit(&[(path.as_str(), text.as_str())])])
}

/// The machine facts of a build-bound answer: the figures, and the bounds they set.
fn machine() -> Vec<Mask> {
    let mut masks: Vec<Mask> = ["cores", "ram_gb", "disk_free_gb", "disk_path", "wsl"]
        .iter()
        .map(|key| Mask::Pointer(format!("/inputs/{key}")))
        .collect();
    masks.extend(
        ["cores", "ram", "disk"]
            .iter()
            .map(|key| Mask::Pointer(format!("/bounds/{key}"))),
    );
    masks.push(Mask::Regex(r"(cores|ram|disk) (\d+|-)".to_owned()));
    masks
}

/// One scenario: `list` is `(slug, argv after width)`, each run in JSON and in text.
fn scenario(name: &str, spec: FixtureSpec, masked: bool, list: &[(&str, &[&str])]) -> Scenario {
    let argvs: Vec<(&str, Vec<&str>)> = list
        .iter()
        .map(|(slug, rest)| {
            let argv = ["--root", "{root}", "width"]
                .into_iter()
                .chain(rest.iter().copied())
                .collect();
            (*slug, argv)
        })
        .collect();
    let borrowed: Vec<(&str, &[&str])> = argvs.iter().map(|(s, a)| (*s, a.as_slice())).collect();
    let made = calls(name, spec, &borrowed);
    if masked {
        made.with_masks(machine())
    } else {
        made
    }
}

/// Every `width` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        bounds(),
        free(),
        items_and_plan(),
        preference(),
        errors(),
        argparse(),
    ]
    .concat()
}

/// One build-bound scenario: `items`, the three costs (core, ram, disk) and extra flags.
fn bound_case(name: &str, items: &str, costs: [&str; 3], extra: &[&str]) -> Scenario {
    let argv: Vec<&str> = ["--items", items]
        .into_iter()
        .chain(extra.iter().copied())
        .chain([
            "--cores-per-worker",
            costs[0],
            "--ram-per-worker-gb",
            costs[1],
            "--disk-per-worker-gb",
            costs[2],
        ])
        .collect();
    scenario(name, bare(), true, &[("run", &argv)])
}

/// Each `bound_by`, with the machine bounds a scenario does not name pushed out of the way.
fn bounds() -> Vec<Scenario> {
    vec![
        bound_case("width-bound-by-items", "3", [TINY, TINY, TINY], &[]),
        bound_case("width-bound-by-cores", "5", [HUGE, TINY, TINY], &[]),
        bound_case("width-bound-by-ram", "5", [TINY, HUGE, TINY], &[]),
        bound_case("width-bound-by-disk", "5", [TINY, TINY, HUGE], &[]),
        bound_case("width-bound-by-several", "5", [HUGE, HUGE, HUGE], &[]),
        bound_case(
            "width-preference-flag",
            "5",
            [TINY; 3],
            &["--preference", "2"],
        ),
        bound_case(
            "width-preference-padded",
            "5",
            [TINY; 3],
            &["--preference", "007"],
        ),
        bound_case(
            "width-preference-auto",
            "5",
            [TINY; 3],
            &["--preference", "auto"],
        ),
        scenario(
            "width-zero-items",
            bare(),
            true,
            &[("zero", &["--items", "0"])],
        ),
        costs_int_and_float(),
    ]
}

/// Default costs are the integers 2, 4, 10; a flag makes each a float. The default
/// costs leave the bounds, and so the width, to the host (free disk joins `bound_by`
/// on a small one), so those are masked too; the cost inputs stay compared.
fn costs_int_and_float() -> Scenario {
    let mut sc = scenario(
        "width-costs-int-and-float",
        bare(),
        true,
        &[
            ("default", &["--items", "2"]),
            (
                "float",
                &[
                    "--items",
                    "2",
                    "--cores-per-worker",
                    "2",
                    "--ram-per-worker-gb",
                    "4.5",
                    "--disk-per-worker-gb",
                    "1e1",
                ],
            ),
        ],
    );
    sc.masks.extend([
        Mask::Pointer("/width".to_owned()),
        Mask::Pointer("/bound_by".to_owned()),
        Mask::Regex(r"width: \d+".to_owned()),
        Mask::Regex(r"bound by: [^\n]*".to_owned()),
    ]);
    sc
}

/// `--kind free`: the machine bounds stay null.
fn free() -> Vec<Scenario> {
    vec![
        scenario(
            "width-free-items",
            bare(),
            false,
            &[
                ("items", &["--kind", "free", "--items", "4"]),
                (
                    "preference",
                    &["--kind", "free", "--items", "4", "--preference", "2"],
                ),
                ("zero", &["--kind", "free", "--items", "0"]),
                (
                    "one",
                    &["--kind", "free", "--items", "1", "--preference", "9"],
                ),
            ],
        ),
        scenario(
            "width-free-costs-unused",
            bare(),
            false,
            &[(
                "costs",
                &[
                    "--kind",
                    "free",
                    "--items",
                    "3",
                    "--cores-per-worker",
                    "8.5",
                ],
            )],
        ),
    ]
}

/// Items from the plan's ready pipelines, and the plans that cannot give them.
fn items_and_plan() -> Vec<Scenario> {
    vec![
        scenario(
            "width-plan-ready",
            with_plan(),
            false,
            &[
                ("free", &["--kind", "free", "--plan", ".agents/plans/p.md"]),
                (
                    "free-preference",
                    &[
                        "--kind",
                        "free",
                        "--plan",
                        ".agents/plans/p.md",
                        "--preference",
                        "1",
                    ],
                ),
                // `--items` wins over `--plan`.
                (
                    "items-win",
                    &[
                        "--kind",
                        "free",
                        "--items",
                        "7",
                        "--plan",
                        ".agents/plans/p.md",
                    ],
                ),
            ],
        ),
        scenario(
            "width-plan-build",
            with_plan(),
            true,
            &[(
                "build",
                &[
                    "--plan",
                    ".agents/plans/p.md",
                    "--cores-per-worker",
                    TINY,
                    "--ram-per-worker-gb",
                    TINY,
                    "--disk-per-worker-gb",
                    TINY,
                ],
            )],
        ),
        scenario(
            "width-plan-missing",
            bare(),
            false,
            &[
                (
                    "missing",
                    &["--kind", "free", "--plan", ".agents/plans/nope.md"],
                ),
                ("build", &["--plan", ".agents/plans/nope.md"]),
            ],
        ),
        scenario(
            "width-plan-invalid",
            git(vec![commit(&[(
                ".agents/plans/p.md",
                "# Plan\n\nno pipeline table here\n",
            )])]),
            false,
            &[(
                "invalid",
                &["--kind", "free", "--plan", ".agents/plans/p.md"],
            )],
        ),
    ]
}

/// The preference from `hex.md`, and the flag over it.
fn preference() -> Vec<Scenario> {
    let free = ["--kind", "free", "--items", "6"];
    let flag = ["--kind", "free", "--items", "6", "--preference", "5"];
    vec![
        scenario(
            "width-preference-config",
            with_limits("limits:\n  max-workers: 2"),
            false,
            &[("config", &free), ("flag-over-config", &flag)],
        ),
        scenario(
            "width-preference-config-auto",
            with_limits("limits:\n  max-workers: auto"),
            false,
            &[("auto", &free)],
        ),
        // A value the reader rejects leaves the default standing.
        scenario(
            "width-preference-config-invalid",
            with_limits("limits:\n  max-workers: 0"),
            false,
            &[("invalid", &free)],
        ),
        scenario(
            "width-preference-default",
            bare(),
            false,
            &[("default", &free)],
        ),
    ]
}

/// Answers with `ok: false` and exit 2.
fn errors() -> Vec<Scenario> {
    vec![
        scenario(
            "width-error-no-items",
            bare(),
            false,
            &[("build", &[]), ("free", &["--kind", "free"])],
        ),
        scenario(
            "width-error-negative-items",
            bare(),
            false,
            &[("negative", &["--kind", "free", "--items", "-1"])],
        ),
        scenario(
            "width-error-preference",
            bare(),
            false,
            &[
                (
                    "word",
                    &["--kind", "free", "--items", "3", "--preference", "many"],
                ),
                (
                    "zero",
                    &["--kind", "free", "--items", "3", "--preference", "0"],
                ),
                (
                    "decimal",
                    &["--kind", "free", "--items", "3", "--preference", "1.5"],
                ),
                (
                    "negative",
                    &["--kind", "free", "--items", "3", "--preference", "-2"],
                ),
                (
                    "capital",
                    &["--kind", "free", "--items", "3", "--preference", "AUTO"],
                ),
                (
                    "empty",
                    &["--kind", "free", "--items", "3", "--preference", ""],
                ),
            ],
        ),
        scenario(
            "width-error-costs",
            bare(),
            false,
            &[
                (
                    "zero",
                    &["--kind", "free", "--items", "3", "--cores-per-worker", "0"],
                ),
                (
                    "negative",
                    &[
                        "--kind",
                        "free",
                        "--items",
                        "3",
                        "--ram-per-worker-gb",
                        "-1",
                    ],
                ),
                (
                    "nan",
                    &[
                        "--kind",
                        "free",
                        "--items",
                        "3",
                        "--disk-per-worker-gb",
                        "nan",
                    ],
                ),
                (
                    "inf",
                    &[
                        "--kind",
                        "free",
                        "--items",
                        "3",
                        "--cores-per-worker",
                        "inf",
                    ],
                ),
                // The costs are checked before the items.
                (
                    "before-items",
                    &["--kind", "free", "--cores-per-worker", "0"],
                ),
            ],
        ),
    ]
}

/// Abbreviated flags and argv argparse refuses (exit 2, empty stdout).
fn argparse() -> Vec<Scenario> {
    vec![
        scenario(
            "width-abbreviations",
            bare(),
            false,
            &[(
                "abbreviated",
                &["--kind", "free", "--it", "3", "--pref", "2"],
            )],
        ),
        scenario(
            "width-argparse-invalid",
            bare(),
            false,
            &[
                ("kind", &["--kind", "paint", "--items", "3"]),
                ("items", &["--kind", "free", "--items", "many"]),
                ("float-items", &["--kind", "free", "--items", "1.5"]),
                (
                    "cost",
                    &[
                        "--kind",
                        "free",
                        "--items",
                        "3",
                        "--cores-per-worker",
                        "lots",
                    ],
                ),
                (
                    "unknown-flag",
                    &["--kind", "free", "--items", "3", "--bogus"],
                ),
                ("missing-value", &["--kind", "free", "--items"]),
            ],
        ),
    ]
}
