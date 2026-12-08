//! The `review` scenario catalogue: `anchor`, `partition`, `gates`, `dedup`, `add`,
//! `ledger` and `verdict`, with a text invocation next to every JSON one where the
//! text shape differs.
//!
//! Reads (`anchor`, `dedup`, refusals) share one fixture. Everything that writes a
//! ledger, a run directory or a plan runs one fixture per side and probes those files.
//! Gate scenarios build one branch per case on `main` and run the gate on `main..<case>`.
//! The two-way scenarios (C-2922) start a ledger with a setup run of one implementation
//! and compare the other implementation extending it. The text of a JSON parse error
//! and the work tree hash in a `--worktree` run directory name are masked.

use serde_json::{Map, Value, json};

use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::verbs::common::{PipelineRow, plan_text};
use crate::scenarios::{
    Implementation, Invocation, Mask, Mode, Probe, Scenario, commit, git, plain, write,
};

const J: Mode = Mode::Json;
const T: Mode = Mode::Text;

const LEDGER: &str = ".git/hex/review/ledger/k.json";
const LEDGERS: &str = ".git/hex/review/ledger";
const RUNS: &str = ".git/hex/review/runs";
const PLAN: &str = ".agents/plans/p.md";
/// The run directory of `base..HEAD` in [`run_repo`]: both SHAs are pinned by the fixture.
const RUN: &str = ".git/hex/review/runs/7051b3d4a3a7-d565a2a496a5";

const AWS: &str = concat!("AKIA", "QWERTYUIOPASDF12");
const GITHUB: &str = concat!("ghp_", "abcdefghij0123456789ABCDEFGHIJ012345");
const GITLAB: &str = concat!("glpat-", "abcdefghij0123456789ab");
const SLACK: &str = concat!("xoxb-", "1234567890-abcdef");
const GOOGLE: &str = concat!("AIza", "SyA1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q");
const STRIPE: &str = concat!("sk_live_", "abcdefghij123456");
const API_KEY: &str = concat!("sk-", "abcdefghijklmnopqrst1234");
const PEM_BEGIN: &str = concat!("-----BEGIN RSA ", "PRIVATE KEY-----");
const PASSWORD: &str = "Zq8Lw3Rt6Yp1Vn5Kd2Hs";

/// Fingerprints of the findings below (file, symbol, class, anchor).
const FPA: &str = "ee24f95cb6652299";
const FPB: &str = "3022920b3d6000a3";
const FPC: &str = "752c9fdaac7a9d46";
const FPD: &str = "5010114201d669e9";
const FPE: &str = "1886a493457e847c";
const FPG: &str = "e33ced239a8abce2";
const FPT: &str = "6b72aa3a0984468c";

const A_PY: &str = "import os\n\ndef alpha(x):\n    y = x + 1\n    return y\n\nclass Beta:\n    def gamma(self):\n        return 2\n";
const UTIL_JS: &str = "// util\nfunction helper(a) {\n  return a * 2;\n}\n";
const BROKEN_PY: &str = "def ok():\n    return 1\n\ndef broken(:\n    pass\n";

// --- invocations ------------------------------------------------------------------------

fn inv(mode: Mode, slug: &str, rest: &[&str]) -> Invocation {
    let argv: Vec<&str> = ["--root", "{root}", "review"]
        .into_iter()
        .chain(rest.iter().copied())
        .collect();
    let suffix = if mode == Mode::Json { "json" } else { "text" };
    Invocation::new(&format!("{slug}-{suffix}"), &argv, mode)
}

/// A JSON and a text call for each `(slug, argv after review)`.
fn pairs(list: &[(&str, &[&str])]) -> Vec<Invocation> {
    list.iter()
        .flat_map(|(slug, rest)| [inv(J, slug, rest), inv(T, slug, rest)])
        .collect()
}

/// One call in `mode` for each `(slug, argv after review)`.
fn only(mode: Mode, list: &[(&str, &[&str])]) -> Vec<Invocation> {
    list.iter()
        .map(|(slug, rest)| inv(mode, slug, rest))
        .collect()
}

/// Prefixes each invocation name with its position, so a sequence repeats a call.
fn numbered(invocations: Vec<Invocation>) -> Vec<Invocation> {
    invocations
        .into_iter()
        .enumerate()
        .map(|(i, mut call)| {
            call.name = format!("{i}-{}", call.name);
            call
        })
        .collect()
}

fn add(
    mode: Mode,
    slug: &str,
    key: &str,
    (call, round): (&str, &str),
    stdin: &str,
    extra: &[&str],
) -> Invocation {
    let mut args = vec![
        "add",
        "--ledger",
        key,
        "--call",
        call,
        "--round",
        round,
        "--findings",
        "-",
    ];
    args.extend_from_slice(extra);
    inv(mode, slug, &args).with_stdin(stdin)
}

fn verdict(mode: Mode, slug: &str, call: &str, round: &str, extra: &[&str]) -> Invocation {
    let mut args = vec!["verdict", "--ledger", "k", "--call", call, "--round", round];
    args.extend_from_slice(extra);
    inv(mode, slug, &args)
}

fn ledger(mode: Mode, slug: &str, extra: &[&str]) -> Invocation {
    let mut args = vec!["ledger", "--ledger", "k"];
    args.extend_from_slice(extra);
    inv(mode, slug, &args)
}

fn dedup(mode: Mode, slug: &str, stdin: &str, extra: &[&str]) -> Invocation {
    let mut args = vec!["dedup", "--findings", "-"];
    args.extend_from_slice(extra);
    inv(mode, slug, &args).with_stdin(stdin)
}

// --- scenarios, fixtures and findings ---------------------------------------------------

fn masks() -> Vec<Mask> {
    vec![
        Mask::Regex(r"-worktree-[0-9a-f]{8}".to_owned()),
        Mask::Regex(r"cannot read findings from [^\n]*".to_owned()),
    ]
}

/// A scenario that only reads: one shared fixture.
fn reading(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Scenario {
    Scenario::new(name, spec, numbered(invocations)).with_masks(masks())
}

/// A scenario that writes: one fixture per side and the given files probed.
fn writing(
    name: &str,
    spec: FixtureSpec,
    invocations: Vec<Invocation>,
    probes: Vec<Probe>,
) -> Scenario {
    reading(name, spec, invocations)
        .per_side()
        .with_probes(probes)
}

fn k_probe() -> Vec<Probe> {
    vec![Probe::json("ledger", LEDGER)]
}

fn repo(files: &[(&str, &str)], extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![commit(files)];
    steps.extend(extra);
    git(steps)
}

fn branch(name: &str, at: Option<&str>) -> Step {
    Step::Branch {
        name: name.to_owned(),
        at: at.map(str::to_owned),
    }
}

fn checkout(rev: &str) -> Step {
    Step::Checkout {
        rev: rev.to_owned(),
    }
}

/// Branch `name` from `main` with one commit of `files`, then back on `main`.
fn topic(name: &str, files: &[(&str, &str)]) -> Vec<Step> {
    vec![
        branch(name, None),
        checkout(name),
        commit(files),
        checkout("main"),
    ]
}

/// One gate case: a branch holding one commit of `files` on top of `main`.
struct Case {
    branch: String,
    files: Vec<(String, String)>,
}

fn case(branch: &str, path: &str, content: &str) -> Case {
    Case {
        branch: branch.to_owned(),
        files: vec![(path.to_owned(), content.to_owned())],
    }
}

fn topics(cases: &[Case]) -> Vec<Step> {
    cases
        .iter()
        .flat_map(|c| {
            let files: Vec<(&str, &str)> = c
                .files
                .iter()
                .map(|(p, t)| (p.as_str(), t.as_str()))
                .collect();
            topic(&c.branch, &files)
        })
        .collect()
}

/// A JSON call of `gates --base main --head <branch>` per case, a text call for the `text` ones.
fn gate_calls(cases: &[Case], text: &[&str]) -> Vec<Invocation> {
    cases
        .iter()
        .flat_map(|c| {
            let args = ["gates", "--base", "main", "--head", c.branch.as_str()];
            let mut calls = vec![inv(J, &c.branch, &args)];
            if text.contains(&c.branch.as_str()) {
                calls.push(inv(T, &c.branch, &args));
            }
            calls
        })
        .collect()
}

/// A gate scenario: `base` on `main`, `extra` steps, one branch per case.
fn gate_scenario(
    name: &str,
    base: &[(&str, &str)],
    extra: Vec<Step>,
    cases: &[Case],
    calls: Vec<Invocation>,
) -> Scenario {
    let mut steps = extra;
    steps.extend(topics(cases));
    writing(
        name,
        repo(base, steps),
        calls,
        vec![Probe::dir("runs", RUNS)],
    )
}

fn rec(
    file: &str,
    line: u32,
    class: &str,
    severity: Option<&str>,
    source: &str,
    summary: &str,
) -> Value {
    json!({
        "file": file, "line": line, "class": class, "severity": severity,
        "source": source, "summary": summary,
    })
}

fn with(mut value: Value, key: &str, field: Value) -> Value {
    if let Some(map) = value.as_object_mut() {
        map.insert(key.to_owned(), field);
    }
    value
}

/// `value` with an explicit symbol and anchor, so no head text is read for it.
fn pinned(value: Value, symbol: &str, anchor: &str) -> Value {
    with(
        with(value, "symbol", json!(symbol)),
        "anchor",
        json!(anchor),
    )
}

fn fa() -> Value {
    rec(
        "src/a.py",
        4,
        "correctness",
        Some("warn"),
        "finder",
        "y is computed twice",
    )
}

fn fb() -> Value {
    rec(
        "src/a.py",
        9,
        "test",
        Some("high"),
        "adversary",
        "gamma has no test",
    )
}

fn fc() -> Value {
    rec(
        "lib/util.js",
        3,
        "security",
        Some("block"),
        "seat:sec",
        "helper trusts its input",
    )
}

fn fd() -> Value {
    rec("src/a.py", 1, "quality", None, "finder", "unused import")
}

fn fe() -> Value {
    rec(
        "src/a.py",
        5,
        "quality",
        Some("suggest"),
        "finder",
        "name the result",
    )
}

fn fg() -> Value {
    rec(
        "src/a.py",
        4,
        "secret",
        Some("warn"),
        "gate",
        "A aws-access-key sits on an added line; remove it and rotate the credential.",
    )
}

fn ft() -> Value {
    rec(
        "src/a.py",
        5,
        "test",
        Some("suggest"),
        "gate",
        "A test was weakened.",
    )
}

fn arr(items: &[Value]) -> String {
    Value::Array(items.to_vec()).to_string()
}

fn gate_object(items: &[Value]) -> String {
    json!({"findings": items}).to_string()
}

/// `main` with a base commit, branch `base` there, then the two source files.
fn ledger_repo() -> FixtureSpec {
    repo(
        &[("README.md", "# r\n")],
        vec![
            branch("base", None),
            commit(&[("src/a.py", A_PY), ("lib/util.js", UTIL_JS)]),
        ],
    )
}

// --- anchor -----------------------------------------------------------------------------

/// `main` (c0, c1), `other` (c0, o), `feature` off `main` with two commits, checked out.
fn anchor_repo() -> FixtureSpec {
    git(vec![
        commit(&[("README.md", "# r\n")]),
        commit(&[("m1.txt", "m\n")]),
        branch("other", Some("main~1")),
        checkout("other"),
        commit(&[("o.txt", "o\n")]),
        checkout("main"),
        branch("feature", None),
        checkout("feature"),
        commit(&[("a.txt", "1\n2\n")]),
        commit(&[("b.txt", "x\n")]),
    ])
}

fn anchor_scenarios() -> Vec<Scenario> {
    vec![
        reading(
            "review-anchor-branch-kinds",
            anchor_repo(),
            pairs(&[
                ("default", &["anchor"]),
                ("base-main", &["anchor", "--base", "main"]),
                ("base-not-an-ancestor", &["anchor", "--base", "other"]),
                ("head-parent", &["anchor", "--head", "HEAD~1"]),
                ("head-main", &["anchor", "--head", "main"]),
                ("fallback-other", &["anchor", "--fallback", "other"]),
                ("fallback-parent", &["anchor", "--fallback", "HEAD~1"]),
                ("empty-range", &["anchor", "--base", "HEAD"]),
                ("fix-round", &["anchor", "--fix-round", "--base", "HEAD~1"]),
                (
                    "base-wins-over-anchor",
                    &["anchor", "--base", "main", "--anchor", "HEAD~1"],
                ),
            ]),
        ),
        reading(
            "review-anchor-anchors",
            anchor_repo(),
            pairs(&[
                ("valid", &["anchor", "--anchor", "HEAD~1"]),
                ("degenerate", &["anchor", "--anchor", "main"]),
                ("unreachable", &["anchor", "--anchor", "other"]),
                ("behind-fallback", &["anchor", "--anchor", "main~1"]),
                (
                    "ghost",
                    &[
                        "anchor",
                        "--anchor",
                        "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef",
                    ],
                ),
                ("flag-like", &["anchor", "--anchor=-bad..ref"]),
                (
                    "long-name",
                    &["anchor", "--anchor", "nosuch/branch/name-longer"],
                ),
                (
                    "valid-other-fallback",
                    &["anchor", "--anchor", "HEAD~1", "--fallback", "other"],
                ),
            ]),
        ),
        anchor_refusals(),
        anchor_not_a_repo(),
        reading(
            "review-anchor-detached-head",
            git(vec![
                commit(&[("README.md", "# r\n")]),
                commit(&[("a.txt", "1\n")]),
                Step::DetachHead,
            ]),
            pairs(&[
                ("default", &["anchor"]),
                ("head", &["anchor", "--head", "HEAD"]),
            ]),
        ),
        anchor_fix_round_ledger(),
        anchor_worktree(),
        anchor_worktree_total_cap(),
    ]
}

fn anchor_refusals() -> Scenario {
    let mut calls = pairs(&[
        ("refused-fix-round-no-base", &["anchor", "--fix-round"]),
        (
            "refused-fix-round-not-ancestor",
            &["anchor", "--fix-round", "--base", "other"],
        ),
        ("refused-base-unresolved", &["anchor", "--base", "nosuch"]),
        ("refused-base-flag-like", &["anchor", "--base=-x"]),
        ("refused-base-dotdot", &["anchor", "--base", "a..b"]),
        ("refused-head-unresolved", &["anchor", "--head", "nosuch"]),
        (
            "refused-fallback-unresolved",
            &["anchor", "--fallback", "nosuch"],
        ),
        (
            "refused-ledger-without-call",
            &["anchor", "--fix-round", "--base", "HEAD~1", "--ledger", "k"],
        ),
        (
            "refused-call-without-ledger",
            &["anchor", "--fix-round", "--base", "HEAD~1", "--call", "1"],
        ),
        (
            "refused-ledger-key",
            &[
                "anchor",
                "--fix-round",
                "--base",
                "HEAD~1",
                "--ledger",
                "a/../b",
                "--call",
                "1",
            ],
        ),
    ]);
    calls.extend(only(
        J,
        &[
            (
                "usage-exclusive",
                &["anchor", "--head", "HEAD", "--worktree"],
            ),
            ("usage-call-type", &["anchor", "--call", "x"]),
            ("usage-unknown-flag", &["anchor", "--nope"]),
            ("usage-unknown-verb", &["bogus"]),
        ],
    ));
    reading("review-anchor-refusals", anchor_repo(), calls)
}

/// Every verb in a directory that is no repository.
fn anchor_not_a_repo() -> Scenario {
    let mut calls = pairs(&[
        ("refused-anchor", &["anchor"]),
        ("refused-partition", &["partition", "--base", "main"]),
        ("refused-gates", &["gates", "--base", "main"]),
        ("refused-ledger", &["ledger"]),
        (
            "refused-verdict",
            &["verdict", "--call", "1", "--round", "1"],
        ),
    ]);
    calls.extend([
        dedup(J, "refused-dedup", "[]", &[]),
        dedup(T, "refused-dedup", "[]", &[]),
        add(J, "refused-add", "k", ("1", "1"), "[]", &[]),
        add(T, "refused-add", "k", ("1", "1"), "[]", &[]),
    ]);
    reading(
        "review-not-a-repo",
        plain(vec![write("a.txt", "x\n")]),
        calls,
    )
}

/// `feature` over `main` with commits of 1, 5 and 8 lines; `first` marks the first.
fn chain_repo() -> FixtureSpec {
    git(vec![
        commit(&[("README.md", "# r\n")]),
        branch("feature", None),
        checkout("feature"),
        commit(&[("a.txt", "1\n")]),
        branch("first", None),
        commit(&[("b.txt", "1\n2\n3\n4\n5\n")]),
        commit(&[("c.txt", "1\n2\n3\n4\n5\n6\n7\n8\n")]),
    ])
}

fn anchor_fix_round_ledger() -> Scenario {
    let fix = |k: &'static str, call: &'static str| -> Vec<&'static str> {
        vec![
            "anchor",
            "--fix-round",
            "--base",
            "HEAD~1",
            "--ledger",
            k,
            "--call",
            call,
        ]
    };
    let mut calls = vec![add(
        J,
        "record-round-1-first",
        "k",
        ("1", "1"),
        "[]",
        &["--base", "main", "--head", "first"],
    )];
    calls.extend([
        inv(
            J,
            "full-reread",
            &[
                "anchor",
                "--fix-round",
                "--base",
                "first",
                "--ledger",
                "k",
                "--call",
                "1",
            ],
        ),
        inv(
            T,
            "full-reread",
            &[
                "anchor",
                "--fix-round",
                "--base",
                "first",
                "--ledger",
                "k",
                "--call",
                "1",
            ],
        ),
        add(
            J,
            "record-round-1-head",
            "k",
            ("1", "1"),
            "[]",
            &["--base", "main", "--head", "HEAD"],
        ),
        inv(J, "delta-stands", &fix("k", "1")),
        inv(T, "delta-stands", &fix("k", "1")),
        inv(J, "no-round-1-for-call", &fix("k", "2")),
        inv(T, "no-round-1-for-call", &fix("k", "2")),
        inv(J, "no-ledger", &fix("fresh", "1")),
    ]);
    writing(
        "review-anchor-fix-round-ledger",
        chain_repo(),
        calls,
        k_probe(),
    )
}

const GIT_IGNORE: &str = "*.log\n";

/// A repository with tracked files, then an unstaged edit and untracked entries of every kind.
fn dirty_repo() -> FixtureSpec {
    repo(
        &[
            ("README.md", "# r\n"),
            ("src/a.py", "x = 1\n"),
            (".gitignore", GIT_IGNORE),
        ],
        vec![
            write("src/a.py", "x = 1\ny = 2\n"),
            write("src/new.py", "def fresh():\n    return 1\n"),
            write("notes.txt", "note\n"),
            write("big.dat", &"x".repeat((1 << 20) + 1)),
            write("skip.log", "ignored\n"),
            Step::Symlink {
                path: "link-out".to_owned(),
                target: "/etc/hostname".to_owned(),
            },
            Step::Symlink {
                path: "link-in".to_owned(),
                target: "src/a.py".to_owned(),
            },
        ],
    )
}

fn anchor_worktree() -> Scenario {
    reading(
        "review-anchor-worktree",
        dirty_repo(),
        pairs(&[
            ("worktree", &["anchor", "--base", "HEAD", "--worktree"]),
            ("worktree-default-base", &["anchor", "--worktree"]),
        ]),
    )
}

/// Nine files of exactly 1 MiB: eight fit the 8 MiB total, the ninth is over it.
fn anchor_worktree_total_cap() -> Scenario {
    let steps = (1..=9)
        .map(|i| write(&format!("f{i}.dat"), &"x".repeat(1 << 20)))
        .collect();
    reading(
        "review-anchor-worktree-total-cap",
        repo(&[("README.md", "# r\n")], steps),
        pairs(&[("total-cap", &["anchor", "--base", "HEAD", "--worktree"])]),
    )
}

// --- partition --------------------------------------------------------------------------

/// `main` is `base` plus one commit that adds sources, docs, a workflow and a password.
fn run_repo() -> FixtureSpec {
    repo(
        &[("README.md", "# r\n")],
        vec![
            branch("base", None),
            commit(&[
                ("README.md", "# r\nmore\n"),
                ("src/x.py", "def x():\n    return 1\n"),
                ("src/deep/y.py", "def y():\n    return 2\n"),
                ("docs/guide.md", "# guide\n"),
                ("tests/test_x.py", "def test_x():\n    assert 1 == 1\n"),
                (".github/workflows/ci.yml", "on: push\n"),
                (
                    "config/settings.py",
                    &format!("password = \"{PASSWORD}\"\n"),
                ),
            ]),
        ],
    )
}

fn run_probes() -> Vec<Probe> {
    let at = |p: &str| format!("{RUN}/{p}");
    vec![
        Probe::dir("run", RUN),
        Probe::dir("full", &at("full")),
        Probe::file("full-files", &at("full/files.txt")),
        Probe::file("full-patch", &at("full/diff.patch")),
        Probe::file("src-files", &at("src/files.txt")),
        Probe::file("src-patch", &at("src/diff.patch")),
        Probe::file("docs-files", &at("docs/files.txt")),
    ]
}

fn partition_scenarios() -> Vec<Scenario> {
    vec![
        writing(
            "review-partition-seats",
            run_repo(),
            pairs(&[
                (
                    "mixed-seats",
                    &[
                        "partition",
                        "--base",
                        "base",
                        "--seat",
                        "src=src/**",
                        "--seat",
                        "docs=docs/**,*.md",
                        "--seat",
                        "everything",
                    ],
                ),
                (
                    "no-seats",
                    &["partition", "--base", "base", "--head", "main"],
                ),
            ]),
            run_probes(),
        ),
        writing(
            "review-partition-unassigned-and-empty",
            run_repo(),
            pairs(&[
                (
                    "all-globbed",
                    &[
                        "partition",
                        "--base",
                        "base",
                        "--seat",
                        "top=*.md",
                        "--seat",
                        "py=src/**/x.py",
                        "--seat",
                        "nothing=zzz/**",
                    ],
                ),
                (
                    "seat-with-empty-glob-list",
                    &["partition", "--base", "base", "--seat", "blank=,"],
                ),
                (
                    "middle-star-star-matches-zero-dirs",
                    &["partition", "--base", "base", "--seat", "x=src/**/x.py"],
                ),
                (
                    "leading-star-star-matches-top-level",
                    &["partition", "--base", "base", "--seat", "top=**/*.md"],
                ),
            ]),
            run_probes(),
        ),
        partition_rerun(),
        partition_refusals(),
        partition_worktree(),
    ]
}

/// A re-partition drops the old seats and strays and keeps `gates.json` and dotfiles.
fn partition_rerun() -> Scenario {
    let strays = [
        write(&format!("{RUN}/stray.txt"), "stray\n"),
        write(&format!("{RUN}/.inflight"), "in flight\n"),
        write(&format!("{RUN}/oldseat/diff.patch"), "old\n"),
    ];
    let mut spec = run_repo();
    spec.steps.extend(strays);
    let mut calls = only(
        J,
        &[
            (
                "first-seat",
                &["partition", "--base", "base", "--seat", "old=src/**"],
            ),
            ("gates-blocked", &["gates", "--base", "base"]),
            (
                "second-seat",
                &["partition", "--base", "base", "--seat", "new=docs/**"],
            ),
        ],
    );
    calls.push(inv(
        T,
        "second-seat-again",
        &["partition", "--base", "base", "--seat", "new=docs/**"],
    ));
    let mut probes = run_probes();
    probes.push(Probe::json("gates", &format!("{RUN}/gates.json")));
    probes.push(Probe::file("inflight", &format!("{RUN}/.inflight")));
    writing("review-partition-rerun-keeps-gates", spec, calls, probes)
}

fn partition_refusals() -> Scenario {
    let long = "a".repeat(42);
    let ok_long = "a".repeat(41);
    let mut calls = pairs(&[
        (
            "refused-seat-uppercase",
            &["partition", "--base", "base", "--seat", "Bad"],
        ),
        (
            "refused-seat-full",
            &["partition", "--base", "base", "--seat", "full"],
        ),
        (
            "refused-seat-leading-dash",
            &["partition", "--base", "base", "--seat=-x"],
        ),
        (
            "refused-seat-too-long",
            &["partition", "--base", "base", "--seat", &long],
        ),
        (
            "refused-seat-twice",
            &[
                "partition",
                "--base",
                "base",
                "--seat",
                "a",
                "--seat",
                "a=src/**",
            ],
        ),
        ("refused-base", &["partition", "--base", "nosuch"]),
        (
            "refused-head",
            &["partition", "--base", "base", "--head", "nosuch"],
        ),
        ("refused-base-flag-like", &["partition", "--base=-x"]),
    ]);
    calls.extend(only(
        J,
        &[
            (
                "seat-longest-name",
                &["partition", "--base", "base", "--seat", &ok_long],
            ),
            ("usage-no-base", &["partition"]),
            (
                "usage-exclusive",
                &[
                    "partition",
                    "--base",
                    "base",
                    "--head",
                    "HEAD",
                    "--worktree",
                ],
            ),
        ],
    ));
    writing(
        "review-partition-refusals",
        run_repo(),
        calls,
        vec![Probe::dir("runs", RUNS)],
    )
}

fn partition_worktree() -> Scenario {
    writing(
        "review-partition-worktree",
        dirty_repo(),
        pairs(&[(
            "worktree",
            &[
                "partition",
                "--base",
                "HEAD",
                "--worktree",
                "--seat",
                "code=src/**",
                "--seat",
                "text=*.txt",
                "--seat",
                "bigs=*.dat",
            ],
        )]),
        vec![Probe::dir("runs", RUNS)],
    )
}

// --- gates ------------------------------------------------------------------------------

fn secret_cases() -> Vec<Case> {
    let long = format!("x = '{} {AWS} {}'\n", "a".repeat(185), "b".repeat(20));
    let big: String = (1..=100)
        .map(|i| {
            if i == 70 {
                format!("leak = \"{AWS}\"\n")
            } else {
                format!("v{i} = {i}\n")
            }
        })
        .collect();
    let clean = [
        "token = \"changeme-token-1234567\"",
        "secret = \"${SECRET_FROM_VAULT_1}\"",
        "password = os.environ[\"DB_PASSWORD_PROD_1\"]",
        "api_key = \"short1\"",
        "credential = \"justlettersnodigitshere\"",
        "token = \"MY_TOKEN_ENV_NAME_1\"",
        "private_key = \"./keys/prod1.pem\"",
        "secret = \"https://example.com/hook1\"",
        "token = \"tokens.service.name2\"",
        "secret = \"abcd1234efgh5678ijkl\" or os.getenv(\"X\")",
    ]
    .join("\n");
    vec![
        case("blocked-aws", "config.py", &format!("KEY = \"{AWS}\"\n")),
        case("blocked-github", "ci.py", &format!("x = \"{GITHUB}\"\n")),
        case(
            "blocked-gitlab",
            "deploy.py",
            &format!("x = \"{GITLAB}\"\n"),
        ),
        case("blocked-slack", "chat.py", &format!("x = \"{SLACK}\"\n")),
        case("blocked-google", "maps.py", &format!("x = \"{GOOGLE}\"\n")),
        case("blocked-stripe", "pay.py", &format!("x = \"{STRIPE}\"\n")),
        case("blocked-api-key", "llm.py", &format!("x = \"{API_KEY}\"\n")),
        case(
            "blocked-pem",
            "key.pem",
            &format!("{PEM_BEGIN}\nMIIEowIBAAKCAQEA1\nabcd1234\n-----END RSA PRIVATE KEY-----\n"),
        ),
        case(
            "blocked-assign",
            "settings.py",
            &format!("password = \"{PASSWORD}\"\n"),
        ),
        case(
            "blocked-assign-colon",
            "conf.yaml",
            &format!("api_key: \"{PASSWORD}\"\n"),
        ),
        case(
            "blocked-assign-typed",
            "typed.py",
            &format!("token: str = \"{PASSWORD}\"\n"),
        ),
        case(
            "blocked-two-in-one-file",
            "both.py",
            &format!("a = \"{AWS}\"\nb = \"{GITHUB}\"\n"),
        ),
        case("blocked-long-line", "long.py", &long),
        case("blocked-big-hunk", "big.py", &big),
        case("clean-placeholders", "clean.py", &format!("{clean}\n")),
    ]
}

fn secrets_scenario() -> Scenario {
    let cases = secret_cases();
    let mut calls = gate_calls(
        &cases,
        &["blocked-aws", "blocked-pem", "clean-placeholders"],
    );
    // The aws case moved to `main` and back: the secret line is removed, never added.
    calls.push(inv(
        J,
        "clean-removed",
        &["gates", "--base", "blocked-aws", "--head", "main"],
    ));
    gate_scenario(
        "review-gates-secrets",
        &[
            ("README.md", "# r\n"),
            ("src/app.py", "def app():\n    return 1\n"),
        ],
        vec![],
        &cases,
        calls,
    )
}

const CALC_TEST: &str = "import unittest\nfrom unittest import mock\n\nimport calc\n\n\nclass CalcTest(unittest.TestCase):\n    def test_add(self):\n        self.assertEqual(calc.add(1, 2), 3)\n        self.assertEqual(calc.add(2, 2), 4)\n\n    def test_sub(self):\n        self.assertEqual(calc.sub(3, 1), 2)\n\n\ndef test_plain():\n    assert calc.add(1, 1) == 2\n    assert calc.add(0, 0) == 0\n";
const CALC_PATH: &str = "tests/test_calc.py";
const SUB_DEF: &str = "    def test_sub(self):";
const SUB_ASSERT: &str = "        self.assertEqual(calc.sub(3, 1), 2)\n";

/// `(branch, head text)` of `tests/test_calc.py` for each Python test-gate case.
fn python_test_heads() -> Vec<(&'static str, String)> {
    let edit = |from: &str, to: &str| CALC_TEST.replace(from, to);
    vec![
        ("removed", edit(&format!("\n{SUB_DEF}\n{SUB_ASSERT}"), "")),
        (
            "renamed-clean",
            edit("def test_sub(self)", "def test_subtract(self)"),
        ),
        (
            "fewer-assertions",
            edit("        self.assertEqual(calc.add(2, 2), 4)\n", ""),
        ),
        (
            "looser-call",
            edit(
                "self.assertEqual(calc.add(1, 2), 3)",
                "self.assertGreater(calc.add(1, 2), 0)",
            ),
        ),
        (
            "looser-assert",
            edit("assert calc.add(1, 1) == 2", "assert calc.add(1, 1)"),
        ),
        (
            "skip-decorator",
            edit(
                SUB_DEF,
                &format!("    @unittest.skip(\"later\")\n{SUB_DEF}"),
            ),
        ),
        (
            "skip-pytest-xfail",
            edit("def test_plain():", "@pytest.mark.xfail\ndef test_plain():")
                .replace("import unittest\n", "import pytest\nimport unittest\n"),
        ),
        (
            "skip-call",
            edit(
                SUB_ASSERT,
                &format!("        self.skipTest(\"later\")\n{SUB_ASSERT}"),
            ),
        ),
        (
            "expected-failure",
            edit(
                SUB_DEF,
                &format!("    @unittest.expectedFailure\n{SUB_DEF}"),
            ),
        ),
        (
            "mock-decorator",
            edit(
                SUB_DEF,
                "    @mock.patch(\"calc.add\")\n    def test_sub(self, _add):",
            ),
        ),
        (
            "mock-object",
            edit(
                SUB_ASSERT,
                "        with mock.patch.object(calc, \"sub\", return_value=2):\n            self.assertEqual(calc.sub(3, 1), 2)\n",
            ),
        ),
        (
            "mock-other-module-clean",
            edit(
                SUB_DEF,
                "    @mock.patch(\"os.getcwd\")\n    def test_sub(self, _cwd):",
            ),
        ),
        (
            "more-assertions-clean",
            edit(
                "        self.assertEqual(calc.add(2, 2), 4)\n",
                "        self.assertEqual(calc.add(2, 2), 4)\n        self.assertEqual(calc.add(3, 3), 6)\n",
            ),
        ),
        ("syntax-error", "def test_add(:\n    pass\n".to_owned()),
    ]
}

fn python_tests_scenario() -> Scenario {
    let cases: Vec<Case> = python_test_heads()
        .iter()
        .map(|(branch, text)| case(branch, CALC_PATH, text))
        .collect();
    let text = ["removed", "looser-call", "skip-decorator", "mock-decorator"];
    gate_scenario(
        "review-gates-tests-python",
        &[
            ("README.md", "# r\n"),
            (CALC_PATH, CALC_TEST),
            ("calc.py", "def add(a, b):\n    return a + b\n"),
        ],
        vec![],
        &cases,
        gate_calls(&cases, &text),
    )
}

const APP_TEST_JS: &str = "describe(\"app\", () => {\n  it(\"adds\", () => {\n    expect(add(1, 2)).toBe(3);\n    expect(add(2, 2)).toBe(4);\n  });\n});\n";
const CALC_TEST_GO: &str = "package pkg\n\nimport \"testing\"\n\nfunc TestAdd(t *testing.T) {\n\tif Add(1, 2) != 3 {\n\t\tt.Error(\"bad add\")\n\t}\n\tif Add(2, 2) != 4 {\n\t\tt.Error(\"bad add\")\n\t}\n}\n";
const CALC_TEST_JAVA: &str =
    "class CalcTest {\n  @Test\n  void adds() {\n    assertEquals(3, add(1, 2));\n  }\n}\n";
const CALC_RS: &str =
    "#[test]\nfn adds() {\n    assert!(add(1, 2) == 3);\n    assert!(add(2, 2) == 4);\n}\n";
const SPEC_JS: &str = "it('x', () => {\n  expect(1).toBe(1);\n});\n";

fn line_test_cases() -> Vec<Case> {
    let spec_skip = SPEC_JS.replace("it('x'", "it.skip('x'");
    let multi = Case {
        branch: "skip-in-every-test-dir".to_owned(),
        files: ["__tests__/b.js", "spec/c.js", "test/d.js", "lib/e.js"]
            .iter()
            .map(|p| ((*p).to_owned(), spec_skip.clone()))
            .collect(),
    };
    vec![
        case(
            "js-fewer-expects",
            "web/app.test.js",
            &APP_TEST_JS.replace("    expect(add(2, 2)).toBe(4);\n", ""),
        ),
        case(
            "js-skip",
            "web/app.test.js",
            &APP_TEST_JS.replace("it(\"adds\"", "it.skip(\"adds\""),
        ),
        case(
            "js-xit",
            "web/app.test.js",
            &APP_TEST_JS.replace("it(\"adds\"", "xit(\"adds\""),
        ),
        case(
            "js-balanced-clean",
            "web/app.test.js",
            &APP_TEST_JS.replace("toBe(4)", "toBe(5)"),
        ),
        case(
            "go-skip",
            "pkg/calc_test.go",
            &CALC_TEST_GO.replace("{\n\tif Add(1", "{\n\tt.Skip(\"later\")\n\tif Add(1"),
        ),
        case(
            "go-fewer-errors",
            "pkg/calc_test.go",
            &CALC_TEST_GO.replace("\tif Add(2, 2) != 4 {\n\t\tt.Error(\"bad add\")\n\t}\n", ""),
        ),
        case(
            "java-disabled",
            "src/CalcTest.java",
            &CALC_TEST_JAVA.replace("  @Test\n", "  @Test\n  @Disabled\n"),
        ),
        case(
            "java-assertequals-removed-clean",
            "src/CalcTest.java",
            &CALC_TEST_JAVA.replace("    assertEquals(3, add(1, 2));\n", ""),
        ),
        case(
            "rust-ignore",
            "tests/calc.rs",
            &CALC_RS.replace("#[test]\n", "#[test]\n#[ignore]\n"),
        ),
        case(
            "rust-fewer-asserts",
            "tests/calc.rs",
            &CALC_RS.replace("    assert!(add(2, 2) == 4);\n", ""),
        ),
        case("not-a-test-path-clean", "src/calc.py", "x = 1\n"),
        multi,
    ]
}

fn line_tests_scenario() -> Scenario {
    let cases = line_test_cases();
    let text = ["js-fewer-expects", "js-skip", "skip-in-every-test-dir"];
    let base = [
        ("README.md", "# r\n"),
        ("web/app.test.js", APP_TEST_JS),
        ("pkg/calc_test.go", CALC_TEST_GO),
        ("src/CalcTest.java", CALC_TEST_JAVA),
        ("tests/calc.rs", CALC_RS),
        ("src/calc.py", "assert 1 == 1\nassert 2 == 2\n"),
        ("__tests__/b.js", SPEC_JS),
        ("spec/c.js", SPEC_JS),
        ("test/d.js", SPEC_JS),
        ("lib/e.js", SPEC_JS),
    ];
    gate_scenario(
        "review-gates-tests-lines",
        &base,
        vec![],
        &cases,
        gate_calls(&cases, &text),
    )
}

/// Deleted and renamed test files: the deletion runs `main..bare`, a diff from the later commit to the earlier.
fn deleted_tests_scenario() -> Scenario {
    let old = "def test_old():\n    assert 1 == 1\n    assert 2 == 2\n    assert 3 == 3\n    assert 4 == 4\n";
    let mut steps = vec![branch("bare", None)];
    steps.push(commit(&[
        ("tests/test_old.py", old),
        ("web/app.test.js", APP_TEST_JS),
        ("src/old.py", "x = 1\n"),
    ]));
    steps.extend([
        branch("renamed", None),
        checkout("renamed"),
        Step::Rename {
            from: "tests/test_old.py".to_owned(),
            to: "tests/test_new.py".to_owned(),
        },
        commit(&[]),
        checkout("main"),
        branch("renamed-weaker", None),
        checkout("renamed-weaker"),
        Step::Rename {
            from: "tests/test_old.py".to_owned(),
            to: "tests/test_moved.py".to_owned(),
        },
        commit(&[(
            "tests/test_moved.py",
            "def test_old():\n    assert 1 == 1\n    assert 2 == 2\n    assert 3 == 3\n",
        )]),
        checkout("main"),
    ]);
    let mut calls = only(
        J,
        &[
            ("deleted", &["gates", "--base", "main", "--head", "bare"]),
            (
                "renamed-clean",
                &["gates", "--base", "main", "--head", "renamed"],
            ),
            (
                "renamed-and-weakened",
                &["gates", "--base", "main", "--head", "renamed-weaker"],
            ),
        ],
    );
    calls.push(inv(
        T,
        "deleted",
        &["gates", "--base", "main", "--head", "bare"],
    ));
    writing(
        "review-gates-tests-deleted-and-renamed",
        repo(&[("README.md", "# r\n")], steps),
        calls,
        vec![Probe::dir("runs", RUNS)],
    )
}

const REQUIREMENTS: &str = "requests==2.31.0\nflask==3.0.0\nnumpy>=1.20\nurllib3 @ git+https://github.com/urllib3/urllib3@0123456789abcdef0123456789abcdef01234567\n";
const CONSTRAINTS: &str = "pytest==8.0.0\n";
const PYPROJECT: &str = "[project]\ndependencies = [\n  \"click==8.1.7\",\n  \"rich>=13\",\n]\n\n[tool.poetry.dependencies]\npython = \"^3.9\"\nrequests = \"2.31.0\"\ndjango = \"==4.2.0\"\n";
const PACKAGE_JSON: &str = "{\n  \"dependencies\": {\n    \"left-pad\": \"1.3.0\",\n    \"lodash\": \"4.17.21\",\n    \"react\": \"^18.0.0\"\n  },\n  \"devDependencies\": {\n    \"jest\": \"29.7.0\"\n  }\n}\n";
const CARGO_TOML: &str = "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"=1.0.200\"\nanyhow = \"1\"\ntokio = { version = \"=1.38.0\", features = [\"rt\"] }\nfoo = { git = \"https://example.com/foo\", rev = \"0123456789abcdef0123456789abcdef01234567\" }\n\n[dependencies.rand]\nversion = \"=0.8.5\"\n";
const DEP_FILES: [(&str, &str); 5] = [
    ("requirements.txt", REQUIREMENTS),
    ("constraints-dev.txt", CONSTRAINTS),
    ("pyproject.toml", PYPROJECT),
    ("package.json", PACKAGE_JSON),
    ("Cargo.toml", CARGO_TOML),
];

/// `(branch, file, from, to)`: the head file is the base with `from` replaced by `to`.
const DEP_EDITS: [(&str, &str, &str, &str); 22] = [
    (
        "req-loosen",
        "requirements.txt",
        "requests==2.31.0",
        "requests>=2.31.0",
    ),
    ("req-unpin", "requirements.txt", "flask==3.0.0", "flask"),
    (
        "req-compatible",
        "requirements.txt",
        "requests==2.31.0",
        "requests~=2.31.0",
    ),
    (
        "req-wildcard",
        "requirements.txt",
        "requests==2.31.0",
        "requests==2.31.*",
    ),
    (
        "req-url-to-branch",
        "requirements.txt",
        "@0123456789abcdef0123456789abcdef01234567",
        "@main",
    ),
    (
        "req-url-other-commit-clean",
        "requirements.txt",
        "@0123456789abcdef0123456789abcdef01234567",
        "@fedcba9876543210fedcba9876543210fedcba98",
    ),
    (
        "req-repin-clean",
        "requirements.txt",
        "requests==2.31.0",
        "requests==2.32.0",
    ),
    (
        "req-new-entry-clean",
        "requirements.txt",
        "numpy>=1.20\n",
        "numpy>=1.20\npytest>=8\n",
    ),
    (
        "req-removed-clean",
        "requirements.txt",
        "flask==3.0.0\n",
        "",
    ),
    (
        "constraints-loosen",
        "constraints-dev.txt",
        "pytest==8.0.0",
        "pytest>=8.0.0",
    ),
    (
        "pyproject-loosen",
        "pyproject.toml",
        "click==8.1.7",
        "click>=8.1",
    ),
    (
        "poetry-caret",
        "pyproject.toml",
        "requests = \"2.31.0\"",
        "requests = \"^2.31\"",
    ),
    (
        "poetry-tilde",
        "pyproject.toml",
        "django = \"==4.2.0\"",
        "django = \"~4.2\"",
    ),
    (
        "package-caret",
        "package.json",
        "\"lodash\": \"4.17.21\"",
        "\"lodash\": \"^4.17.21\"",
    ),
    (
        "package-dev-caret",
        "package.json",
        "\"jest\": \"29.7.0\"",
        "\"jest\": \"^29.7.0\"",
    ),
    (
        "package-repin-clean",
        "package.json",
        "\"left-pad\": \"1.3.0\"",
        "\"left-pad\": \"1.3.1\"",
    ),
    (
        "cargo-bare",
        "Cargo.toml",
        "serde = \"=1.0.200\"",
        "serde = \"1.0.200\"",
    ),
    (
        "cargo-inline",
        "Cargo.toml",
        "version = \"=1.38.0\"",
        "version = \"1.38\"",
    ),
    (
        "cargo-table",
        "Cargo.toml",
        "version = \"=0.8.5\"",
        "version = \"0.8\"",
    ),
    (
        "cargo-git-rev-to-branch",
        "Cargo.toml",
        "rev = \"0123456789abcdef0123456789abcdef01234567\"",
        "branch = \"main\"",
    ),
    (
        "cargo-repin-clean",
        "Cargo.toml",
        "serde = \"=1.0.200\"",
        "serde = \"=1.0.201\"",
    ),
    (
        "cargo-unpinned-edit-clean",
        "Cargo.toml",
        "anyhow = \"1\"",
        "anyhow = \"2\"",
    ),
];

fn dependency_scenario() -> Scenario {
    let cases: Vec<Case> = DEP_EDITS
        .iter()
        .map(|(branch, file, from, to)| {
            let base = DEP_FILES
                .iter()
                .find(|(name, _)| name == file)
                .map_or("", |(_, text)| text);
            case(branch, file, &base.replace(from, to))
        })
        .collect();
    let mut base: Vec<(&str, &str)> = vec![("README.md", "# r\n")];
    base.extend(DEP_FILES);
    gate_scenario(
        "review-gates-dependencies",
        &base,
        vec![],
        &cases,
        gate_calls(&cases, &["req-loosen", "cargo-bare", "package-caret"]),
    )
}

const CONFIG_FILES: [&str; 13] = [
    ".claude/rules/x.md",
    "sub/AGENTS.md",
    "GEMINI.md",
    ".cursor/rules/a.mdc",
    ".cursorrules",
    ".gemini/settings.json",
    ".codex/config.toml",
    ".github/copilot-instructions.md",
    "grimoire.toml",
    ".mcp.json",
    "mcp.json",
    "plugin/hooks.json",
    ".claude-plugin/plugin.json",
];
const NOT_CONFIG: [&str; 5] = [
    ".github/workflows/ci.yml",
    "docs/.github/copilot-instructions.md",
    "notmcp.json",
    "src/claude.md",
    "docs/CLAUDE.md.bak",
];

fn config_scenario() -> Scenario {
    let all = Case {
        branch: "config-all".to_owned(),
        files: CONFIG_FILES
            .iter()
            .map(|p| ((*p).to_owned(), "x\n".to_owned()))
            .collect(),
    };
    let clean = Case {
        branch: "config-lookalikes-clean".to_owned(),
        files: NOT_CONFIG
            .iter()
            .map(|p| ((*p).to_owned(), "x\n".to_owned()))
            .collect(),
    };
    let cases = [
        all,
        case("config-modified", "CLAUDE.md", "# base\nmore\n"),
        clean,
    ];
    let mut steps = vec![
        branch("bare", None),
        commit(&[("CLAUDE.md", "# base\n"), ("docs/notes.md", "n\n")]),
    ];
    steps.extend(topics(&cases));
    steps.extend([
        branch("config-renamed", None),
        checkout("config-renamed"),
        Step::Rename {
            from: "CLAUDE.md".to_owned(),
            to: "docs/claude-notes.md".to_owned(),
        },
        commit(&[]),
        checkout("main"),
    ]);
    let mut calls = gate_calls(&cases, &["config-all", "config-modified"]);
    calls.extend(only(
        J,
        &[
            (
                "config-renamed",
                &["gates", "--base", "main", "--head", "config-renamed"],
            ),
            (
                "config-deleted",
                &["gates", "--base", "main", "--head", "bare"],
            ),
        ],
    ));
    writing(
        "review-gates-agent-config",
        repo(&[("README.md", "# r\n")], steps),
        calls,
        vec![Probe::dir("runs", RUNS)],
    )
}

/// An uncommitted work tree: a loosened pin, a weakened test, a secret and an agent file.
fn gates_worktree_scenario() -> Scenario {
    let weaker = CALC_TEST.replace("        self.assertEqual(calc.add(2, 2), 4)\n", "");
    let spec = repo(
        &[
            ("README.md", "# r\n"),
            (CALC_PATH, CALC_TEST),
            ("requirements.txt", REQUIREMENTS),
        ],
        vec![
            write(CALC_PATH, &weaker),
            write(
                "requirements.txt",
                &REQUIREMENTS.replace("flask==3.0.0", "flask"),
            ),
            write(
                "src/leak.py",
                &format!("def leak():\n    return \"{AWS}\"\n"),
            ),
            write("CLAUDE.md", "# agent\n"),
            write("big.dat", &"x".repeat((1 << 20) + 1)),
            Step::Symlink {
                path: "link-out".to_owned(),
                target: "/etc/hostname".to_owned(),
            },
        ],
    );
    writing(
        "review-gates-worktree",
        spec,
        pairs(&[(
            "blocked-worktree",
            &["gates", "--base", "HEAD", "--worktree"],
        )]),
        vec![Probe::dir("runs", RUNS)],
    )
}

fn gates_clean_worktree_scenario() -> Scenario {
    writing(
        "review-gates-worktree-clean",
        repo(&[("README.md", "# r\n")], vec![write("notes.txt", "n\n")]),
        pairs(&[("clean-worktree", &["gates", "--base", "HEAD", "--worktree"])]),
        vec![Probe::dir("runs", RUNS)],
    )
}

fn gates_refusals_scenario() -> Scenario {
    let mut calls = pairs(&[
        ("refused-base", &["gates", "--base", "nosuch"]),
        ("refused-base-flag-like", &["gates", "--base=-x"]),
        (
            "refused-head",
            &["gates", "--base", "base", "--head", "nosuch"],
        ),
    ]);
    calls.extend(only(
        J,
        &[
            ("usage-no-base", &["gates"]),
            (
                "usage-exclusive",
                &["gates", "--base", "base", "--head", "HEAD", "--worktree"],
            ),
        ],
    ));
    writing(
        "review-gates-refusals",
        run_repo(),
        calls,
        vec![Probe::dir("runs", RUNS)],
    )
}

fn gates_run_dir_scenario() -> Scenario {
    let mut probes = vec![Probe::dir("run", RUN)];
    probes.push(Probe::json("gates", &format!("{RUN}/gates.json")));
    writing(
        "review-gates-blocked-writes-gates-json",
        run_repo(),
        pairs(&[("blocked-secret", &["gates", "--base", "base"])]),
        probes,
    )
}

// --- dedup ------------------------------------------------------------------------------

/// `src/a.py` is shifted by two lines one commit back; `HEAD` holds the plain text.
fn dedup_repo() -> FixtureSpec {
    let shifted = format!("# header\n# header\n{A_PY}");
    repo(
        &[("README.md", "# r\n"), (".gitignore", "ignored.py\n")],
        vec![
            commit(&[
                ("src/a.py", &shifted),
                ("lib/util.js", UTIL_JS),
                ("src/broken.py", BROKEN_PY),
                ("findings.json", &arr(&[fa()])),
            ]),
            commit(&[("src/a.py", A_PY)]),
        ],
    )
}

/// A finding that carries its own symbol and anchor, so no head text is read.
fn pin(line: u32, anchor: &str, severity: Option<&str>, source: &str) -> Value {
    pinned(
        rec("src/a.py", line, "quality", severity, source, "pinned"),
        "s",
        anchor,
    )
}

fn dedup_merges() -> Scenario {
    let mut far = with(
        pinned(fa(), "alpha", "y = x + 1"),
        "severity",
        json!("block"),
    );
    far = with(with(far, "line", json!(40)), "source", json!("adversary"));
    far = with(far, "remediation", json!("fix it"));
    let ladder = arr(&[
        pin(1, "x = 1", None, "finder"),
        pin(2, "x = 1", Some("suggest"), "seat:docs"),
        pin(3, "x = 1", Some("high"), "adversary"),
        pin(4, "x = 1", Some("warn"), "finder"),
        pin(5, "x = 1", Some("block"), "gate"),
    ]);
    let proximity = arr(&[
        fa(),
        rec(
            "src/a.py",
            5,
            "correctness",
            Some("high"),
            "adversary",
            "y is reused",
        ),
    ]);
    let not_transitive = arr(&[
        pin(10, "a1", Some("warn"), "finder"),
        pin(13, "a2", Some("high"), "finder"),
        pin(16, "a3", Some("warn"), "finder"),
    ]);
    let line_zero = arr(&[
        pin(0, "a1", Some("warn"), "finder"),
        pin(0, "a2", Some("warn"), "finder"),
        pin(3, "a3", Some("warn"), "finder"),
        pin(3, "a4", Some("warn"), "finder"),
    ]);
    let fill = arr(&[
        pin(5, "z", Some("warn"), "finder"),
        with(
            with(
                pin(5, "z", Some("warn"), "adversary"),
                "remediation",
                json!("use y"),
            ),
            "evidence",
            json!("diff"),
        ),
    ]);
    let all_false = arr(&[
        with(
            pin(5, "z", Some("warn"), "finder"),
            "actionable",
            json!(false),
        ),
        with(
            pin(5, "z", Some("warn"), "adversary"),
            "actionable",
            json!(false),
        ),
    ]);
    let one_true = arr(&[
        with(
            pin(5, "z", Some("warn"), "finder"),
            "actionable",
            json!(false),
        ),
        pin(5, "z", Some("warn"), "adversary"),
    ]);
    let mut calls = vec![
        dedup(
            J,
            "equal-fingerprint",
            &arr(&[pinned(fa(), "alpha", "y = x + 1"), far.clone()]),
            &[],
        ),
        dedup(
            T,
            "equal-fingerprint",
            &arr(&[pinned(fa(), "alpha", "y = x + 1"), far]),
            &[],
        ),
        dedup(J, "proximity", &proximity, &[]),
        dedup(T, "proximity", &proximity, &[]),
        dedup(J, "not-transitive", &not_transitive, &[]),
        dedup(J, "line-zero-never-merges", &line_zero, &[]),
        dedup(J, "severity-ladder", &ladder, &[]),
        dedup(T, "severity-ladder", &ladder, &[]),
        dedup(J, "fills-empty-fields", &fill, &[]),
        dedup(J, "all-not-actionable", &all_false, &[]),
        dedup(J, "one-actionable", &one_true, &[]),
    ];
    calls.extend([
        dedup(J, "empty", "[]", &[]),
        dedup(T, "empty", "[]", &[]),
        dedup(J, "gates-object", &gate_object(&[fg()]), &[]),
    ]);
    reading("review-dedup-merges", dedup_repo(), calls)
}

fn dedup_inputs() -> Scenario {
    let grades = arr(&[
        pin(10, "g1", Some("critical"), "finder"),
        pin(20, "g2", Some("medium"), "finder"),
        pin(30, "g3", Some("accuracy"), "finder"),
        pin(40, "g4", Some("bogus"), "finder"),
        pin(50, "g5", Some("suggest"), "seat:docs"),
        with(pin(60, "g6", Some("warn"), "finder"), "source", Value::Null),
        with(
            pin(70, "g7", Some("warn"), "finder"),
            "class",
            json!("weird"),
        ),
        with(pin(80, "g8", Some("warn"), "finder"), "class", Value::Null),
    ]);
    let gates = arr(&[
        pinned(
            rec(
                "src/a.py",
                10,
                "secret",
                Some("suggest"),
                "gate",
                "floored to block",
            ),
            "s",
            "g1",
        ),
        pinned(
            rec("src/a.py", 20, "test", None, "gate", "floored to warn"),
            "s",
            "g2",
        ),
        with(
            pinned(
                rec("src/a.py", 30, "test", Some("high"), "gate", "kept high"),
                "s",
                "g3",
            ),
            "actionable",
            json!(false),
        ),
    ]);
    let secret = rec(
        "src/a.py",
        4,
        "correctness",
        Some("warn"),
        "finder",
        &format!("leaks {AWS} here"),
    );
    let redacted = arr(&[with(
        with(
            with(secret, "remediation", json!(format!("rotate {GITHUB}"))),
            "anchor",
            json!(format!("key = '{AWS}'")),
        ),
        "evidence",
        json!(format!("password = \"{PASSWORD}\"")),
    )]);
    let calls = vec![
        dedup(J, "grades-and-classes", &grades, &[]),
        dedup(J, "gate-floor", &gates, &[]),
        dedup(J, "redaction", &redacted, &[]),
        dedup(T, "redaction", &redacted, &[]),
        dedup(J, "rejected", &rejected_records(), &[]),
        dedup(T, "rejected", &rejected_records(), &[]),
    ];
    reading("review-dedup-inputs", dedup_repo(), calls)
}

fn rejected_records() -> String {
    arr(&[
        json!(7),
        json!("text"),
        Value::Null,
        json!([1]),
        with(fa(), "file", json!("/etc/passwd")),
        with(fa(), "file", json!("src/../x.py")),
        with(fa(), "file", json!("a\"b.py")),
        with(fa(), "file", json!("a\\b.py")),
        with(fa(), "file", json!("a\u{1}b.py")),
        with(fa(), "file", json!("C:/x.py")),
        with(fa(), "file", json!("")),
        json!({"line": 1, "summary": "no file"}),
        with(fa(), "line", json!(-1)),
        with(fa(), "line", json!("4")),
        with(fa(), "line", json!(true)),
        with(fa(), "line", json!(1.5)),
        with(fa(), "severity", json!("urgent")),
        with(fa(), "severity", json!(3)),
        with(fa(), "source", json!("robot")),
        with(fa(), "source", json!(1)),
        with(fa(), "summary", json!("   ")),
        with(fa(), "summary", json!(5)),
        json!({"file": "src/a.py", "line": 4}),
        with(fa(), "remediation", json!(5)),
        with(fa(), "anchor", json!(5)),
        with(fa(), "symbol", json!(5)),
        with(fa(), "evidence", json!(["x"])),
        with(fa(), "actionable", json!("yes")),
        with(fa(), "line", Value::Null),
        fa(),
    ])
}

/// Twelve findings on distinct classes, so none merges: the symbol and anchor each resolves to.
fn resolution_records() -> String {
    let classes = [
        "correctness",
        "security",
        "concurrency",
        "performance",
        "test",
        "spec",
        "docs",
        "quality",
        "dependency",
        "config",
        "secret",
        "weird",
    ];
    let places = [
        ("src/a.py", 4),
        ("src/a.py", 7),
        ("src/a.py", 9),
        ("src/a.py", 2),
        ("src/a.py", 99),
        ("src/a.py", 0),
        ("lib/util.js", 3),
        ("lib/util.js", 1),
        ("src/broken.py", 2),
        ("src/broken.py", 5),
        ("src/gone.py", 3),
        ("src/a.py", 3),
    ];
    let items: Vec<Value> = classes
        .iter()
        .zip(places)
        .map(|(class, (file, line))| rec(file, line, class, Some("warn"), "finder", "resolve"))
        .collect();
    arr(&items)
}

fn dedup_resolution() -> Scenario {
    let records = resolution_records();
    let calls = vec![
        dedup(J, "head", &records, &[]),
        dedup(T, "head", &records, &[]),
        dedup(J, "head-parent-shifted", &records, &["--head", "HEAD~1"]),
        dedup(J, "head-main", &records, &["--head", "main"]),
    ];
    reading("review-dedup-resolution", dedup_repo(), calls)
}

fn dedup_worktree() -> Scenario {
    let mut spec = dedup_repo();
    spec.steps.extend([
        write("src/a.py", "def alpha(x):\n    return x\n"),
        write("src/new.py", "def fresh():\n    pass\n"),
        write("ignored.py", "def hidden():\n    pass\n"),
    ]);
    let records = arr(&[
        rec(
            "src/a.py",
            2,
            "correctness",
            Some("warn"),
            "finder",
            "edited",
        ),
        rec(
            "src/new.py",
            2,
            "security",
            Some("warn"),
            "finder",
            "untracked",
        ),
        rec("ignored.py", 2, "test", Some("warn"), "finder", "ignored"),
        rec(
            "src/a.py",
            99,
            "docs",
            Some("warn"),
            "finder",
            "past the end",
        ),
    ]);
    let calls = vec![
        dedup(J, "worktree", &records, &["--worktree"]),
        dedup(T, "worktree", &records, &["--worktree"]),
        dedup(J, "committed-head", &records, &["--head", "HEAD"]),
    ];
    reading("review-dedup-worktree", spec, calls)
}

fn dedup_refusals() -> Scenario {
    let mut calls = Vec::new();
    for (slug, stdin) in [
        ("refused-empty-input", ""),
        ("refused-not-json", "{not json"),
        ("refused-number", "3"),
        ("refused-string", "\"x\""),
        ("refused-findings-not-a-list", "{\"findings\": 3}"),
        ("refused-object-without-findings", "{}"),
    ] {
        calls.push(dedup(J, slug, stdin, &[]));
        calls.push(dedup(T, slug, stdin, &[]));
    }
    calls.extend(pairs(&[
        (
            "refused-missing-file",
            &["dedup", "--findings", "nope.json"],
        ),
        ("file-input", &["dedup", "--findings", "findings.json"]),
    ]));
    calls.extend([
        dedup(J, "refused-head", "[]", &["--head", "nosuch"]),
        dedup(J, "refused-head-flag-like", "[]", &["--head=-x"]),
    ]);
    calls.extend(only(
        J,
        &[
            ("usage-no-findings", &["dedup"]),
            (
                "usage-exclusive",
                &["dedup", "--findings", "-", "--head", "HEAD", "--worktree"],
            ),
        ],
    ));
    reading("review-dedup-refusals", dedup_repo(), calls)
}

fn dedup_scenarios() -> Vec<Scenario> {
    vec![
        dedup_merges(),
        dedup_inputs(),
        dedup_resolution(),
        dedup_worktree(),
        dedup_refusals(),
    ]
}

// --- add --------------------------------------------------------------------------------

fn five() -> String {
    arr(&[fa(), fb(), fc(), fd(), fe()])
}

fn add_lifecycle() -> Scenario {
    let calls = vec![
        add(J, "round-1", "k", ("1", "1"), &five(), &[]),
        add(T, "round-1-again", "k", ("1", "1"), &five(), &[]),
        add(
            J,
            "round-2-persistent",
            "k",
            ("1", "2"),
            &arr(&[fa(), fb()]),
            &[],
        ),
        add(
            J,
            "round-2-raised",
            "k",
            ("1", "2"),
            &arr(&[with(fa(), "severity", json!("high"))]),
            &[],
        ),
        add(
            J,
            "round-3-lowered",
            "k",
            ("1", "3"),
            &arr(&[with(fa(), "severity", json!("suggest"))]),
            &[],
        ),
        ledger(J, "ledger", &[]),
        ledger(T, "ledger", &[]),
    ];
    writing("review-add-lifecycle", ledger_repo(), calls, k_probe())
}

fn add_oscillation() -> Scenario {
    let calls = vec![
        add(J, "round-1", "k", ("1", "1"), &arr(&[fa(), fb()]), &[]),
        verdict(J, "round-2-closes-by-silence", "1", "2", &[]),
        add(J, "round-3-reopens", "k", ("1", "3"), &arr(&[fa()]), &[]),
        add(
            T,
            "round-3-reopens-again",
            "k",
            ("1", "3"),
            &arr(&[fa()]),
            &[],
        ),
        verdict(J, "round-3", "1", "3", &["--tier", "high"]),
        verdict(T, "round-3", "1", "3", &["--tier", "high"]),
        ledger(J, "ledger", &[]),
    ];
    writing("review-add-oscillation", ledger_repo(), calls, k_probe())
}

fn add_deferred_and_dropped() -> Scenario {
    let calls = vec![
        add(
            J,
            "round-1",
            "k",
            ("1", "1"),
            &arr(&[fa(), fb(), fe()]),
            &[],
        ),
        ledger(
            J,
            "defer-drop-grade",
            &[
                "--defer",
                FPA,
                "--drop",
                FPB,
                "--grade",
                &format!("{FPE}=warn"),
            ],
        ),
        add(
            J,
            "round-2-seen-again",
            "k",
            ("1", "2"),
            &arr(&[fa(), fb(), fe()]),
            &[],
        ),
        verdict(T, "round-2", "1", "2", &[]),
        ledger(T, "ledger", &[]),
    ];
    writing(
        "review-add-deferred-and-dropped",
        ledger_repo(),
        calls,
        k_probe(),
    )
}

fn add_caps() -> Scenario {
    let mut calls = vec![add(J, "call-3-round-3", "k", ("3", "3"), "[]", &[])];
    for (slug, call, round) in [
        ("refused-call-4", "4", "1"),
        ("refused-round-4", "1", "4"),
        ("refused-call-0", "0", "1"),
        ("refused-round-0", "1", "0"),
        ("refused-call-negative", "-1", "1"),
    ] {
        calls.push(add(J, slug, "k", (call, round), "[]", &[]));
        calls.push(add(T, slug, "k", (call, round), "[]", &[]));
    }
    writing(
        "review-add-caps",
        ledger_repo(),
        calls,
        vec![Probe::dir("ledgers", LEDGERS)],
    )
}

fn key_calls() -> Vec<Invocation> {
    let hundred = "k".repeat(100);
    let over = "k".repeat(101);
    let forty = "é".repeat(40);
    let forty_one = "é".repeat(41);
    let mut calls = vec![
        inv(
            J,
            "default-key-is-the-branch",
            &["add", "--call", "1", "--round", "1", "--findings", "-"],
        )
        .with_stdin("[]"),
        add(J, "slash-key", "feature/x", ("1", "1"), "[]", &[]),
        add(J, "percent-key", "50%", ("1", "1"), "[]", &[]),
        add(J, "non-ascii-key", "ключ", ("1", "1"), "[]", &[]),
        add(J, "hundred-characters", &hundred, ("1", "1"), "[]", &[]),
        add(J, "encoded-240-bytes", &forty, ("1", "1"), "[]", &[]),
    ];
    for (slug, key) in [
        ("refused-101-characters", over.as_str()),
        ("refused-encoded-over-240", forty_one.as_str()),
        ("refused-dotdot-component", "a/../b"),
        ("refused-dotdot", ".."),
        ("refused-empty", ""),
        ("refused-control-character", "a\u{1}b"),
    ] {
        calls.push(add(J, slug, key, ("1", "1"), "[]", &[]));
        calls.push(add(T, slug, key, ("1", "1"), "[]", &[]));
    }
    calls
}

fn add_keys() -> Vec<Scenario> {
    let mut detached = ledger_repo();
    detached.steps.push(Step::DetachHead);
    let detached_calls = vec![
        inv(
            J,
            "refused-add-without-key",
            &["add", "--call", "1", "--round", "1", "--findings", "-"],
        )
        .with_stdin("[]"),
        inv(J, "refused-ledger-without-key", &["ledger"]),
        inv(
            J,
            "refused-verdict-without-key",
            &["verdict", "--call", "1", "--round", "1"],
        ),
        add(J, "explicit-key", "k", ("1", "1"), "[]", &[]),
        add(T, "explicit-key-again", "k", ("1", "1"), "[]", &[]),
    ];
    vec![
        writing(
            "review-add-keys",
            ledger_repo(),
            key_calls(),
            vec![Probe::dir("ledgers", LEDGERS)],
        ),
        writing(
            "review-add-detached-head",
            detached,
            detached_calls,
            vec![Probe::dir("ledgers", LEDGERS)],
        ),
    ]
}

fn add_rejected_and_redaction() -> Scenario {
    let secret = with(
        with(
            with(
                rec(
                    "src/a.py",
                    4,
                    "security",
                    Some("block"),
                    "finder",
                    &format!("leaks {AWS} and {GITLAB}"),
                ),
                "remediation",
                json!(format!("rotate {GITHUB}")),
            ),
            "anchor",
            json!(format!("key = '{AWS}'")),
        ),
        "evidence",
        json!(format!("password = \"{PASSWORD}\"\nsecond line")),
    );
    let batch = arr(&[
        fa(),
        with(fb(), "file", json!("../x")),
        secret,
        json!(7),
        with(fe(), "line", json!(-3)),
    ]);
    let calls = vec![
        add(J, "mixed-batch", "k", ("1", "1"), &batch, &[]),
        add(T, "mixed-batch-again", "k", ("1", "1"), &batch, &[]),
        ledger(J, "ledger", &[]),
    ];
    writing(
        "review-add-rejected-and-redaction",
        ledger_repo(),
        calls,
        k_probe(),
    )
}

fn add_gate_batches() -> Scenario {
    let calls = vec![
        add(
            J,
            "round-1-gate-batch",
            "k",
            ("1", "1"),
            &gate_object(&[fg(), fa()]),
            &[],
        ),
        add(
            J,
            "round-2-plain-batch",
            "k",
            ("1", "2"),
            &arr(&[fa()]),
            &[],
        ),
        verdict(J, "round-2-gate-not-closed", "1", "2", &[]),
        add(
            T,
            "round-3-empty-gate-batch",
            "k",
            ("1", "3"),
            &gate_object(&[]),
            &[],
        ),
        verdict(J, "round-3-gate-closed", "1", "3", &["--tier", "high"]),
        ledger(T, "ledger", &[]),
    ];
    writing("review-add-gate-batches", ledger_repo(), calls, k_probe())
}

fn add_ranges() -> Scenario {
    let mut calls = vec![
        add(
            J,
            "base-and-head",
            "k",
            ("1", "1"),
            &arr(&[fa()]),
            &["--base", "base", "--head", "HEAD"],
        ),
        add(
            J,
            "base-and-worktree",
            "k",
            ("1", "1"),
            "[]",
            &["--base", "base", "--worktree"],
        ),
        add(
            J,
            "worktree-only",
            "k",
            ("1", "2"),
            &arr(&[fa()]),
            &["--worktree"],
        ),
        add(
            J,
            "head-parent",
            "k",
            ("1", "3"),
            &arr(&[fa()]),
            &["--head", "HEAD~1"],
        ),
    ];
    calls.extend([
        add(
            J,
            "refused-base",
            "k",
            ("1", "3"),
            "[]",
            &["--base", "nosuch"],
        ),
        add(
            J,
            "refused-head",
            "k",
            ("1", "3"),
            "[]",
            &["--head", "nosuch"],
        ),
        add(
            T,
            "refused-head",
            "k",
            ("1", "3"),
            "[]",
            &["--head", "nosuch"],
        ),
        ledger(J, "ledger", &[]),
    ]);
    calls.extend(only(
        J,
        &[
            ("usage-no-findings", &["add", "--call", "1", "--round", "1"]),
            ("usage-no-call", &["add", "--round", "1", "--findings", "-"]),
            (
                "usage-exclusive",
                &[
                    "add",
                    "--call",
                    "1",
                    "--round",
                    "1",
                    "--findings",
                    "-",
                    "--head",
                    "HEAD",
                    "--worktree",
                ],
            ),
        ],
    ));
    writing("review-add-ranges", ledger_repo(), calls, k_probe())
}

fn add_input_refusals() -> Scenario {
    let mut calls = Vec::new();
    for (slug, stdin) in [
        ("refused-empty-input", ""),
        ("refused-not-json", "[1,"),
        ("refused-number", "3"),
        ("refused-findings-not-a-list", "{\"findings\": \"x\"}"),
    ] {
        calls.push(add(J, slug, "k", ("1", "1"), stdin, &[]));
        calls.push(add(T, slug, "k", ("1", "1"), stdin, &[]));
    }
    calls.push(inv(
        J,
        "refused-missing-file",
        &[
            "add",
            "--ledger",
            "k",
            "--call",
            "1",
            "--round",
            "1",
            "--findings",
            "nope.json",
        ],
    ));
    writing(
        "review-add-input-refusals",
        ledger_repo(),
        calls,
        vec![Probe::dir("ledgers", LEDGERS)],
    )
}

/// A ledger that is not a v1 ledger: every verb that reads it refuses, `--reset` included.
fn add_unreadable_ledger() -> Scenario {
    let mut spec = ledger_repo();
    spec.steps.extend([
        write(LEDGER, "{\"v\": 2, \"findings\": {}, \"rounds\": []}"),
        write(&format!("{LEDGERS}/j.json"), "not json"),
    ]);
    let mut calls = vec![
        add(J, "refused-add-wrong-version", "k", ("1", "1"), "[]", &[]),
        add(T, "refused-add-wrong-version", "k", ("1", "1"), "[]", &[]),
        add(J, "refused-add-not-json", "j", ("1", "1"), "[]", &[]),
        ledger(J, "refused-ledger", &[]),
        ledger(T, "refused-ledger", &[]),
        ledger(J, "refused-reset", &["--reset"]),
        verdict(J, "refused-verdict", "1", "1", &[]),
    ];
    calls.push(inv(
        J,
        "refused-anchor",
        &[
            "anchor",
            "--fix-round",
            "--base",
            "HEAD~1",
            "--ledger",
            "j",
            "--call",
            "1",
        ],
    ));
    writing("review-add-unreadable-ledger", spec, calls, k_probe())
}

fn add_scenarios() -> Vec<Scenario> {
    let mut out = vec![
        add_lifecycle(),
        add_oscillation(),
        add_deferred_and_dropped(),
        add_caps(),
        add_rejected_and_redaction(),
        add_gate_batches(),
        add_ranges(),
        add_input_refusals(),
        add_unreadable_ledger(),
    ];
    out.extend(add_keys());
    out
}

// --- ledger -----------------------------------------------------------------------------

fn ledger_edit() -> Scenario {
    let calls = vec![
        add(J, "round-1", "k", ("1", "1"), &five(), &[]),
        ledger(
            J,
            "grade",
            &[
                "--grade",
                &format!("{FPA}=high"),
                "--grade",
                &format!("{FPB}=suggest"),
            ],
        ),
        ledger(T, "ledger", &[]),
        ledger(J, "defer", &["--defer", FPD]),
        ledger(J, "drop", &["--drop", FPE]),
        ledger(
            J,
            "lower-a-non-gate-grade",
            &["--grade", &format!("{FPC}=warn")],
        ),
        add(
            J,
            "round-2-cannot-raise-a-graded-finding",
            "k",
            ("1", "2"),
            &arr(&[with(fa(), "severity", json!("block"))]),
            &[],
        ),
        ledger(J, "reset-ignores-the-edits", &["--reset", "--defer", FPA]),
        ledger(T, "after-reset", &[]),
    ];
    writing(
        "review-ledger-edit-and-reset",
        ledger_repo(),
        calls,
        k_probe(),
    )
}

fn ledger_gate_floor() -> Scenario {
    let calls = vec![
        add(
            J,
            "round-1",
            "k",
            ("1", "1"),
            &gate_object(&[fg(), ft()]),
            &[],
        ),
        ledger(
            J,
            "grade-below-the-floor",
            &[
                "--grade",
                &format!("{FPG}=suggest"),
                "--grade",
                &format!("{FPT}=suggest"),
            ],
        ),
        ledger(J, "refused-drop-a-gate-finding", &["--drop", FPG]),
        ledger(T, "refused-drop-a-gate-finding", &["--drop", FPG]),
        ledger(J, "defer-a-gate-finding", &["--defer", FPG]),
        add(
            J,
            "round-2-seen-again",
            "k",
            ("1", "2"),
            &gate_object(&[fg()]),
            &[],
        ),
        ledger(T, "ledger", &[]),
    ];
    writing("review-ledger-gate-floor", ledger_repo(), calls, k_probe())
}

fn ledger_refusals() -> Scenario {
    let unknown = "0000000000000000";
    let mut calls = vec![add(J, "round-1", "k", ("1", "1"), &arr(&[fa()]), &[])];
    for (slug, rest) in [
        (
            "refused-severity",
            vec!["--grade", "ee24f95cb6652299=bogus"],
        ),
        ("refused-grade-without-equals", vec!["--grade", FPA]),
        ("refused-unknown-grade", vec!["--grade", "nope=high"]),
        ("refused-unknown-defer", vec!["--defer", unknown]),
        ("refused-unknown-drop", vec!["--drop", unknown]),
        ("refused-odd-characters", vec!["--defer", "a\u{1}b/x\"y"]),
        (
            "refused-good-and-unknown",
            vec!["--defer", FPA, "--defer", unknown],
        ),
    ] {
        calls.push(ledger(J, slug, &rest));
        calls.push(ledger(T, slug, &rest));
    }
    calls.extend([
        ledger(J, "still-open", &[]),
        inv(J, "refused-key", &["ledger", "--ledger", "../x"]),
        inv(
            J,
            "missing-ledger-is-empty",
            &["ledger", "--ledger", "nokey"],
        ),
        inv(
            T,
            "missing-ledger-is-empty",
            &["ledger", "--ledger", "nokey"],
        ),
    ]);
    writing("review-ledger-refusals", ledger_repo(), calls, k_probe())
}

fn ledger_scenarios() -> Vec<Scenario> {
    vec![ledger_edit(), ledger_gate_floor(), ledger_refusals()]
}

// --- verdict ----------------------------------------------------------------------------

type Seed = (String, Value);

/// A ledger record as `add` writes it, with the given place, grade, status and last round.
fn seed(
    fp: &str,
    place: (&str, u32),
    severity: Option<&str>,
    status: &str,
    last: (u32, u32),
    sources: &[&str],
    actionable: bool,
) -> Seed {
    let record = json!({
        "file": place.0, "line": place.1, "class": "correctness", "severity": severity,
        "source": sources.first().copied(), "summary": format!("finding {fp}"),
        "remediation": "", "anchor": "", "symbol": "", "evidence": "",
        "actionable": actionable, "fingerprint": fp, "sources": sources,
        "status": status, "first_round": [1, 1], "last_round": [last.0, last.1],
        "persistent": false, "reopened": 0, "seen": 1, "graded": false,
    });
    (fp.to_owned(), record)
}

fn ledger_doc(findings: Vec<Seed>, rounds: &Value, gate_rounds: Option<Value>) -> String {
    let map: Map<String, Value> = findings.into_iter().collect();
    let mut doc = json!({"v": 1, "key": "k", "findings": map, "rounds": rounds});
    if let (Some(rounds), Some(object)) = (gate_rounds, doc.as_object_mut()) {
        object.insert("gate_rounds".to_owned(), rounds);
    }
    doc.to_string()
}

fn seeded_repo(doc: &str) -> FixtureSpec {
    let mut spec = ledger_repo();
    spec.steps.push(write(LEDGER, doc));
    spec
}

/// An open finding of call 1, round 1, from the finder.
fn open(n: &str, place: (&str, u32), severity: Option<&str>) -> Seed {
    seed(
        &format!("00000000000000{n}"),
        place,
        severity,
        "open",
        (1, 1),
        &["finder"],
        true,
    )
}

/// `seed` with one record field replaced.
fn amend(seed: Seed, key: &str, field: Value) -> Seed {
    (seed.0, with(seed.1, key, field))
}

fn matrix_seeds() -> Vec<Seed> {
    let status = |n, place, sev, state: &str| amend(open(n, place, sev), "status", json!(state));
    vec![
        open("a1", ("src/a.py", 4), Some("block")),
        amend(
            open("a2", ("src/a.py", 9), Some("high")),
            "sources",
            json!(["adversary"]),
        ),
        amend(
            open("a3", ("lib/util.js", 3), Some("warn")),
            "sources",
            json!(["finder", "adversary"]),
        ),
        open("a4", ("src/a.py", 1), None),
        open("a5", ("src/a.py", 5), Some("suggest")),
        amend(
            open("a6", ("src/a.py", 6), Some("warn")),
            "actionable",
            json!(false),
        ),
        status("a7", ("src/a.py", 2), Some("high"), "deferred"),
        status("a8", ("src/a.py", 3), Some("block"), "dropped"),
        amend(
            status("a9", ("lib/util.js", 2), Some("high"), "oscillating"),
            "last_round",
            json!([1, 3]),
        ),
        status("b0", ("lib/util.js", 1), Some("block"), "fixed"),
        amend(
            open("c1", ("src/a.py", 8), Some("high")),
            "last_round",
            json!([2, 1]),
        ),
    ]
}

fn matrix_calls() -> Vec<Invocation> {
    let runs = [
        "--finder",
        "codex:adversarial-review=ran",
        "--finder",
        "x=skipped:no key",
        "--adversary",
        "a=ran",
        "--adversary",
        "b=skipped:timeout",
        "--adversary",
        "c=skipped:a=b",
    ];
    let every = [
        "--gate",
        "red",
        "--convergence",
        "unconverged",
        "--sources-completed",
        "0",
    ];
    vec![
        verdict(J, "call-1", "1", "1", &[]),
        verdict(T, "call-1", "1", "1", &[]),
        verdict(T, "call-1-tier-high", "1", "1", &["--tier", "high"]),
        verdict(J, "call-1-tier-low", "1", "1", &["--tier", "low"]),
        verdict(T, "call-1-tier-max", "1", "1", &["--tier", "max"]),
        verdict(J, "call-2", "2", "1", &[]),
        verdict(T, "call-2", "2", "1", &[]),
        verdict(J, "call-3-clean", "3", "1", &[]),
        verdict(T, "call-3-clean", "3", "1", &[]),
        verdict(J, "gate-red", "3", "1", &["--gate", "red"]),
        verdict(T, "gate-green", "3", "1", &["--gate", "green"]),
        verdict(
            J,
            "unconverged",
            "3",
            "1",
            &["--convergence", "unconverged"],
        ),
        verdict(T, "converged", "3", "1", &["--convergence", "converged"]),
        verdict(
            J,
            "no-source-completed",
            "3",
            "1",
            &["--sources-completed", "0"],
        ),
        verdict(
            T,
            "no-source-completed",
            "3",
            "1",
            &["--sources-completed", "0"],
        ),
        verdict(T, "two-sources", "3", "1", &["--sources-completed", "2"]),
        verdict(J, "every-reason", "2", "1", &every),
        verdict(J, "runs", "3", "1", &runs),
        verdict(T, "runs", "3", "1", &runs),
        verdict(J, "far-call-and-round", "9", "9", &[]),
    ]
}

fn verdict_matrix() -> Scenario {
    let doc = ledger_doc(matrix_seeds(), &json!([]), None);
    let tail = ["verdict", "--call", "1", "--round", "1"];
    let with_tail = |extra: &[&'static str]| -> Vec<&'static str> {
        tail.iter().chain(extra).copied().collect()
    };
    let mut calls = matrix_calls();
    calls.extend(only(
        J,
        &[
            ("usage-tier", &with_tail(&["--tier", "bogus"])),
            ("usage-gate", &with_tail(&["--gate", "blue"])),
            (
                "usage-adversary-without-equals",
                &with_tail(&["--adversary", "nodash"]),
            ),
            (
                "usage-adversary-bad-state",
                &with_tail(&["--adversary", "a=maybe"]),
            ),
            ("usage-finder-empty-name", &with_tail(&["--finder", "=ran"])),
            ("usage-no-call", &["verdict", "--round", "1"]),
            (
                "refused-key",
                &["verdict", "--ledger", "../x", "--call", "1", "--round", "1"],
            ),
        ],
    ));
    writing("review-verdict-matrix", seeded_repo(&doc), calls, k_probe())
}

fn verdict_approvals() -> Scenario {
    let seeds = vec![
        open("a5", ("src/a.py", 5), Some("suggest")),
        amend(
            open("a7", ("src/a.py", 2), Some("high")),
            "status",
            json!("deferred"),
        ),
        amend(
            open("a8", ("src/a.py", 3), Some("block")),
            "status",
            json!("dropped"),
        ),
        amend(
            open("a6", ("src/a.py", 6), Some("block")),
            "actionable",
            json!(false),
        ),
        amend(
            open("b0", ("lib/util.js", 1), Some("block")),
            "status",
            json!("fixed"),
        ),
    ];
    let doc = ledger_doc(seeds, &json!([]), None);
    let calls = vec![
        verdict(J, "approve-with-a-suggest", "1", "1", &[]),
        verdict(T, "approve-with-a-suggest", "1", "1", &["--tier", "xhigh"]),
        verdict(
            T,
            "approve-without-a-ledger",
            "1",
            "1",
            &["--ledger", "none"],
        ),
    ];
    writing(
        "review-verdict-approvals",
        seeded_repo(&doc),
        calls,
        k_probe(),
    )
}

fn fix_seeds() -> Vec<Seed> {
    let state = |seed: Seed, status: &str| amend(seed, "status", json!(status));
    vec![
        open("a1", ("src/a.py", 4), Some("warn")),
        open("a2", ("src/a.py", 9), Some("high")),
        amend(
            open("a3", ("src/a.py", 5), Some("block")),
            "sources",
            json!(["gate"]),
        ),
        amend(
            open("a4", ("lib/util.js", 3), Some("warn")),
            "last_round",
            json!([1, 2]),
        ),
        state(open("a5", ("lib/util.js", 2), Some("high")), "oscillating"),
        state(open("a6", ("lib/util.js", 1), Some("high")), "deferred"),
        amend(
            open("c1", ("src/a.py", 8), Some("high")),
            "last_round",
            json!([2, 1]),
        ),
    ]
}

fn verdict_fix_rounds() -> Vec<Scenario> {
    let plain = ledger_doc(fix_seeds(), &json!([]), None);
    let gated = ledger_doc(fix_seeds(), &json!([]), Some(json!([[1, 2]])));
    let calls = || {
        vec![
            verdict(J, "round-2-closes-by-silence", "1", "2", &[]),
            verdict(T, "round-2-again-closes-nothing", "1", "2", &[]),
            verdict(J, "round-3", "1", "3", &["--tier", "high"]),
            verdict(J, "other-call-untouched", "2", "1", &[]),
        ]
    };
    vec![
        writing(
            "review-verdict-fix-round",
            seeded_repo(&plain),
            calls(),
            k_probe(),
        ),
        writing(
            "review-verdict-fix-round-with-gate-round",
            seeded_repo(&gated),
            calls(),
            k_probe(),
        ),
    ]
}

// --- verdict --plan ---------------------------------------------------------------------

fn merged_rows() -> Vec<PipelineRow> {
    vec![
        PipelineRow::new("P1", "a/").with_status("merged"),
        PipelineRow::new("P2", "b/")
            .after(2, "P1")
            .with_status("merged"),
    ]
}

fn stranded_rows() -> Vec<PipelineRow> {
    vec![
        PipelineRow::new("P1", "a/").with_status("failed"),
        PipelineRow::new("P2", "b/").after(2, "P1"),
    ]
}

/// The shared plan text without its `Repo` column: that column makes a plan federated.
fn plain_plan(state: &str, rows: &[PipelineRow]) -> String {
    let text: Vec<String> = plan_text(state, rows, &[])
        .lines()
        .map(|line| {
            if line.starts_with('|') {
                let cells: Vec<&str> = line.split('|').collect();
                let kept = cells.iter().enumerate().filter(|(i, _)| *i != 2);
                kept.map(|(_, cell)| *cell).collect::<Vec<_>>().join("|")
            } else {
                line.to_owned()
            }
        })
        .collect();
    text.join("\n") + "\n"
}

fn plan_repo(plan: &str, ledger_text: Option<&str>) -> FixtureSpec {
    let mut spec = repo(&[("README.md", "# r\n"), (PLAN, plan)], vec![]);
    if let Some(doc) = ledger_text {
        spec.steps.push(write(LEDGER, doc));
    }
    spec
}

fn plan_probes() -> Vec<Probe> {
    vec![Probe::file("plan", PLAN), Probe::json("ledger", LEDGER)]
}

fn one_finding(sev: &str, last: (u32, u32)) -> Vec<Seed> {
    vec![amend(
        open("a1", ("src/a.py", 4), Some(sev)),
        "last_round",
        json!([last.0, last.1]),
    )]
}

fn plan_call(mode: Mode, slug: &str, round: &str, plan: &str) -> Invocation {
    verdict(mode, slug, "1", round, &["--plan", plan])
}

fn verdict_plan_scenarios() -> Vec<Scenario> {
    let heads = json!([
        {"call": 1, "round": 1, "base_sha": "0000000000000000000000000000000000000000",
         "head_sha": "1111111111111111111111111111111111111111", "lines": 3},
        {"call": 1, "round": 2, "base_sha": "0000000000000000000000000000000000000000",
         "head_sha": "2222222222222222222222222222222222222222", "lines": 1},
    ]);
    let warn1 = ledger_doc(one_finding("warn", (1, 1)), &heads, None);
    let warn2 = ledger_doc(one_finding("warn", (1, 2)), &heads, None);
    let block1 = ledger_doc(one_finding("block", (1, 1)), &heads, None);
    let executing = plain_plan("executing", &merged_rows());
    let scenario = |name: &str, plan: &str, doc: Option<&str>, calls: Vec<Invocation>| {
        writing(name, plan_repo(plan, doc), calls, plan_probes())
    };
    vec![
        scenario(
            "review-verdict-plan-approve-done",
            &executing,
            None,
            vec![
                plan_call(J, "approve", "1", PLAN),
                plan_call(T, "second-verdict-finds-the-plan-done", "1", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-approve-from-review",
            &plain_plan("review", &merged_rows()),
            None,
            vec![
                plan_call(J, "approve", "1", PLAN),
                plan_call(T, "approve-again", "1", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-approve-landing",
            &plan_text("executing", &merged_rows(), &[]),
            None,
            vec![
                plan_call(J, "approve", "1", PLAN),
                plan_call(T, "again", "1", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-approve-stranded",
            &plain_plan("executing", &stranded_rows()),
            None,
            vec![
                plan_call(J, "stranded", "1", PLAN),
                plan_call(T, "stranded-again", "1", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-needs-work",
            &executing,
            Some(&warn1),
            vec![
                plan_call(J, "round-1", "1", PLAN),
                plan_call(T, "round-2-approves-and-reviews", "2", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-fix-round-needs-work",
            &executing,
            Some(&warn2),
            vec![
                plan_call(J, "round-2", "2", PLAN),
                plan_call(T, "round-2-again", "2", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-request-changes",
            &executing,
            Some(&block1),
            vec![
                plan_call(J, "round-1", "1", PLAN),
                plan_call(T, "round-1-again", "1", PLAN),
            ],
        ),
        scenario(
            "review-verdict-plan-no-write",
            &plain_plan("done", &merged_rows()),
            None,
            vec![
                plan_call(J, "state-done", "1", PLAN),
                plan_call(T, "state-done", "1", PLAN),
                plan_call(J, "missing-file", "1", ".agents/plans/none.md"),
                plan_call(T, "missing-file", "1", ".agents/plans/none.md"),
            ],
        ),
    ]
}

fn verdict_scenarios() -> Vec<Scenario> {
    let mut out = vec![verdict_matrix(), verdict_approvals()];
    out.extend(verdict_fix_rounds());
    out.extend(verdict_plan_scenarios());
    out
}

// --- two-way ledgers (C-2922) -----------------------------------------------------------

/// A ledger one implementation started is extended and read by the other.
fn two_way(label: &str, started_by: Implementation) -> Vec<Scenario> {
    vec![
        two_way_extend(label, started_by),
        two_way_gate_rounds(label, started_by),
        two_way_grades(label, started_by),
    ]
}

fn two_way_extend(label: &str, started_by: Implementation) -> Scenario {
    let fix_round = [
        "anchor",
        "--fix-round",
        "--base",
        "HEAD~1",
        "--ledger",
        "k",
        "--call",
        "1",
    ];
    let first = add(
        J,
        "round-1",
        "k",
        ("1", "1"),
        &arr(&[fa(), fb(), fc()]),
        &["--base", "base", "--head", "HEAD"],
    );
    writing(
        &format!("review-two-way-{label}-extend"),
        ledger_repo(),
        vec![
            first.as_setup(started_by),
            add(J, "round-2-persistent", "k", ("1", "2"), &arr(&[fa()]), &[]),
            ledger(J, "ledger", &[]),
            ledger(T, "ledger", &[]),
            inv(J, "fix-round-reads-the-recorded-range", &fix_round),
            verdict(J, "round-2", "1", "2", &[]),
            add(
                J,
                "round-3-oscillating",
                "k",
                ("1", "3"),
                &arr(&[fb()]),
                &[],
            ),
            ledger(J, "defer", &["--defer", FPA]),
            verdict(T, "round-3", "1", "3", &["--tier", "high"]),
        ],
        k_probe(),
    )
}

fn two_way_gate_rounds(label: &str, started_by: Implementation) -> Scenario {
    let first = add(
        J,
        "round-1",
        "k",
        ("1", "1"),
        &gate_object(&[fg(), fa()]),
        &[],
    );
    writing(
        &format!("review-two-way-{label}-gate-rounds"),
        ledger_repo(),
        vec![
            first.as_setup(started_by),
            add(
                J,
                "round-2-empty-gate-batch",
                "k",
                ("1", "2"),
                &gate_object(&[]),
                &[],
            ),
            verdict(J, "round-2-closes-the-gate-finding", "1", "2", &[]),
            ledger(T, "ledger", &[]),
        ],
        k_probe(),
    )
}

fn two_way_grades(label: &str, started_by: Implementation) -> Scenario {
    let first = add(J, "round-1", "k", ("1", "1"), &five(), &[]);
    let edit = ledger(
        J,
        "grade-defer-drop",
        &[
            "--grade",
            &format!("{FPA}=high"),
            "--defer",
            FPB,
            "--drop",
            FPE,
        ],
    );
    let raise = arr(&[with(fa(), "severity", json!("block"))]);
    writing(
        &format!("review-two-way-{label}-grades"),
        ledger_repo(),
        vec![
            first.as_setup(started_by),
            edit.as_setup(started_by),
            add(J, "round-2-graded-stays", "k", ("1", "2"), &raise, &[]),
            verdict(J, "round-2", "1", "2", &[]),
            ledger(T, "ledger", &[]),
        ],
        k_probe(),
    )
}

/// Every `review` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        anchor_scenarios(),
        partition_scenarios(),
        gate_scenarios(),
        dedup_scenarios(),
        add_scenarios(),
        ledger_scenarios(),
        verdict_scenarios(),
        two_way("python", Implementation::Python),
        two_way("binary", Implementation::Binary),
    ]
    .concat()
}

fn gate_scenarios() -> Vec<Scenario> {
    vec![
        secrets_scenario(),
        python_tests_scenario(),
        line_tests_scenario(),
        deleted_tests_scenario(),
        dependency_scenario(),
        config_scenario(),
        gates_worktree_scenario(),
        gates_clean_worktree_scenario(),
        gates_refusals_scenario(),
        gates_run_dir_scenario(),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::Fixture;

    /// The run directory the partition probes read is named by the two commits of [`run_repo`].
    #[test]
    fn the_run_directory_constant_names_the_run_repo_commits() {
        let fixture = Fixture::build(&run_repo()).expect("fixture");
        let base = fixture.git(&["rev-parse", "base"]).expect("base");
        let head = fixture.git(&["rev-parse", "main"]).expect("main");
        let twelve = |sha: &str| sha.chars().take(12).collect::<String>();
        let want = format!("{RUNS}/{}-{}", twelve(&base), twelve(&head));
        assert_eq!(RUN, want);
    }

    /// The shape the contract test pins for every catalogue, checked on this one alone.
    #[test]
    fn every_scenario_has_a_slug_name_and_a_compared_call_in_each_mode() {
        let mut seen = BTreeSet::new();
        for sc in all() {
            assert!(seen.insert(sc.name.clone()), "duplicate `{}`", sc.name);
            let slug = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            };
            assert!(slug(&sc.name), "`{}` is not a slug", sc.name);
            let mut names = BTreeSet::new();
            for call in &sc.invocations {
                assert!(slug(&call.name), "{}/{}", sc.name, call.name);
                assert!(names.insert(call.name.clone()), "{}/{}", sc.name, call.name);
            }
            for mode in [Mode::Json, Mode::Text] {
                let compared = |i: &&Invocation| i.setup.is_none() && i.mode == mode;
                assert!(
                    sc.invocations.iter().any(|i| compared(&i)),
                    "{} has no compared {mode:?} invocation",
                    sc.name
                );
            }
        }
    }

    /// A gate case whose edit found nothing to replace would commit an unchanged file.
    #[test]
    fn every_gate_case_changes_its_file() {
        for (branch, text) in python_test_heads() {
            assert_ne!(text, CALC_TEST, "{branch}");
        }
        for (branch, file, from, to) in DEP_EDITS {
            let base = DEP_FILES.iter().find(|(name, _)| *name == file);
            let text = base.map_or("", |(_, text)| text);
            assert!(text.contains(from), "{branch}: `{from}` is not in {file}");
            assert_ne!(from, to, "{branch}");
        }
        for case in line_test_cases() {
            assert!(!case.files.is_empty(), "{}", case.branch);
        }
    }

    #[test]
    fn the_fingerprint_constants_are_distinct_hex() {
        let all = [FPA, FPB, FPC, FPD, FPE, FPG, FPT];
        let unique: BTreeSet<_> = all.iter().collect();
        assert_eq!(unique.len(), all.len());
        assert!(
            all.iter()
                .all(|fp| fp.len() == 16 && fp.bytes().all(|b| b.is_ascii_hexdigit()))
        );
    }
}
