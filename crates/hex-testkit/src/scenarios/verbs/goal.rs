//! The `goal` scenario catalogue: `render`, `start`, `check`, `pause`,
//! `resume` and `status`.
//!
//! The paste and the permissions of `render` are the binary's own; the
//! catalogue compares only what `render` refuses. Scenarios that write the
//! session or the goal file run one fixture per side and probe those files.
//! Minute stamps (`started`, `last_check.at`, `Checked:`) are masked. A forge
//! is a stub `gh` or `glab` first on `PATH` that answers `pr view` and `mr
//! view` from the fixture's own `HEAD`.
//!
//! Sessions the loop would have written are seeded as fixture content where
//! the scenario tests `check` or `status` alone; the two-way scenarios (C-2922)
//! instead start a session through a `setup` run of one implementation and
//! compare the other implementation reading it.

use serde_json::json;

use crate::fixture::{FixtureSpec, Step};
use crate::scenarios::{
    Divergence, Implementation, Invocation, MEMORY, Mask, Mode, Probe, ProbeDivergence, Scenario,
    commit, git, memory, plain, write,
};

const GOAL: &str = "goal.md";
const SESSION: &str = ".git/hex/goal-session.json";
const NEEDS: &str = ".git/hex/goal-needs.json";
const LOCAL: &str = ".claude/settings.local.json";
const SID: &str = "CLAUDE_CODE_SESSION_ID";
const CI_FILE: &str = ".github/workflows/ci.yml";
/// The Definition-of-done hash of [`DONE`] (and [`OPEN`]: ticks do not count) under `# Goal`.
const DOD_SHA: &str = "7857b85a28e189c1c16819ab684020807c75fca32245738b29886753ea276d47";
const MINUTE: &str = r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z";
const DONE: &[(bool, &str)] = &[(true, "first"), (true, "second")];
const OPEN: &[(bool, &str)] = &[(true, "first"), (false, "second")];

const J: Mode = Mode::Json;
const T: Mode = Mode::Text;

// --- documents and fixtures ----------------------------------------------------------

/// `adr_0037`: CI configuration is protected only when `Protected:` names it.
const CI_FREE: &str =
    "adr_0029 C-2919 as superseded by adr_0037: no CI path is protected by default";

/// A `start` that protects `own` only, where the oracle adds the existing CI configuration.
fn protecting(scenario: Scenario, own: &[&str]) -> Scenario {
    // The text line differs in its CI entries alone; JSON and the session probe compare the set.
    let line = r"(?m)^(?:permissions: [^\n]*\n)?protected: [^\n]*";
    let mut scenario = scenario;
    if let Some(start) = scenario.invocations.iter_mut().find(|inv| inv.mode == J) {
        *start = start.clone().diverging(Divergence::pointer(
            "/session/protected",
            json!(own),
            CI_FREE,
        ));
    }
    scenario.masks.insert(0, Mask::Regex(line.to_owned()));
    scenario
        .probe_divergences
        .push(ProbeDivergence::new("session", "/protected", CI_FREE));
    scenario
}

/// A goal file: `Source:` line, extra header lines, then the checklist.
fn doc(source: &str, headers: &[&str], boxes: &[(bool, &str)]) -> String {
    let head: String = headers.iter().map(|h| [h, "\n"].concat()).collect();
    let items: String = boxes
        .iter()
        .map(|(done, text)| ["- [", if *done { "x" } else { " " }, "] ", text, "\n"].concat())
        .collect();
    format!(
        "# Goal\n\nSource: {source} · Updated: 2026-12-01\n{head}\n## Definition of done\n\n{items}"
    )
}

fn done_doc() -> String {
    doc("plans/x.md", &[], DONE)
}

fn doc_with(headers: &[&str]) -> String {
    doc("plans/x.md", headers, DONE)
}

/// A repository whose first commit holds `files`, then `extra`.
fn repo(files: &[(&str, &str)], extra: Vec<Step>) -> FixtureSpec {
    let mut steps = vec![commit(files)];
    steps.extend(extra);
    git(steps)
}

/// A repository with the all-ticked goal file, then `extra`.
fn goal_repo(extra: Vec<Step>) -> FixtureSpec {
    repo(&[(GOAL, &done_doc())], extra)
}

/// A seeded v1 session file of the goal file `goal`.
fn seeded(state: &str, goal: &str, protected: &[&str], base: &str) -> Step {
    let list = protected
        .iter()
        .map(|p| format!("\"{p}\""))
        .collect::<Vec<_>>()
        .join(", ");
    write(
        SESSION,
        &format!(
            "{{\n  \"v\": 1,\n  \"session_id\": \"seed\",\n  \"goal_file\": \"{goal}\",\n  \"state\": \"{state}\",\n  \"protected\": [{list}],\n  \"base\": \"{base}\",\n  \"dod_sha\": \"{DOD_SHA}\",\n  \"started\": \"2026-12-01T10:00Z\"\n}}\n"
        ),
    )
}

fn running() -> Step {
    seeded("running", GOAL, &[], "HEAD")
}

fn stub(name: &str, script: &str) -> Step {
    Step::Stub {
        name: name.to_owned(),
        script: script.to_owned(),
    }
}

// --- invocations and scenarios -------------------------------------------------------

fn call(slug: &str, mode: Mode, args: &[&str]) -> Invocation {
    let full: Vec<&str> = ["--root", "{root}", "goal"]
        .into_iter()
        .chain(args.iter().copied())
        .collect();
    let suffix = if mode == Mode::Json { "json" } else { "text" };
    Invocation::new(&format!("{slug}-{suffix}"), &full, mode)
}

/// One call of `goal <verb> goal.md <rest>` in `mode`.
fn run(mode: Mode, slug: &str, verb: &str, rest: &[&str]) -> Invocation {
    let mut args = vec![verb, GOAL];
    args.extend_from_slice(rest);
    call(slug, mode, &args)
}

/// The same call in JSON and in text.
fn on(verb: &str, slug: &str, rest: &[&str]) -> Vec<Invocation> {
    vec![run(J, slug, verb, rest), run(T, slug, verb, rest)]
}

/// The call with a session id in its environment.
fn as_session(inv: Invocation, id: &str) -> Invocation {
    inv.with_env(SID, id)
}

fn start(mode: Mode, id: &str) -> Invocation {
    as_session(run(mode, "start", "start", &[]), id)
}

/// Prefixes each invocation name with its position, so a sequence repeats a call.
fn numbered(invocations: Vec<Invocation>) -> Vec<Invocation> {
    invocations
        .into_iter()
        .enumerate()
        .map(|(i, mut inv)| {
            inv.name = format!("{i}-{}", inv.name);
            inv
        })
        .collect()
}

fn masks() -> Vec<Mask> {
    vec![
        Mask::Regex(MINUTE.to_owned()),
        Mask::Regex(r"is not valid JSON: [^\n]*".to_owned()),
        // `goal start` frees no CI path any more, so it has nothing to report.
        Mask::OracleOnly("/unprotected".to_owned()),
    ]
}

/// A session dump of the binary holds the keys `goal start` adds (`adr_0032` C-3246, C-3204, C-3215),
/// which the oracle's lacks. The probe compares the file; in the stdout copy only those keys are
/// dropped from JSON, and in text exactly those keys are swallowed with the `started` line the
/// oracle also prints, up to the key or brace that follows them.
fn queue_session_masks() -> Vec<Mask> {
    let added = r#"(?:,\n  "queue": 1,\n  "doors_sha": "[^"]*",\n  "doors": (?:\[\]|\[.*?\n  \]),\n  "preauthorised": \[[^\]]*\](?:,\n  "(?:deadline|spend_cap)": "[^"]*")*(?:,\n  "permissions": \{.*?\n  \})?)?"#;
    let after = format!(
        r#"(?s)"started": "[^"]*"(?:,\n  "worktree": "[^"]*")?{added}(?:,\n  "(?:last_check|unprotected|wake)"|\n\}})"#
    );
    let keys = [
        "queue",
        "doors",
        "doors_sha",
        "preauthorised",
        "deadline",
        "spend_cap",
        "permissions",
        "worktree",
    ];
    // `goal start` prints the snapshot between two lines the oracle prints too.
    let line = r"(?m)^(?:permissions: [^\n]*\n)?protected: ";
    keys.map(|key| Mask::BinaryOnly(format!("/session/{key}")))
        .into_iter()
        .chain([
            Mask::BinaryOnly("/not_granted".to_owned()),
            Mask::Regex(after),
            Mask::Regex(line.to_owned()),
        ])
        .collect()
}

/// The `worktree` key (`adr_0036` C-3615) in a session the binary wrote as the setup of both
/// fixtures, which the recorded dump lacks.
fn worktree_masks() -> Vec<Mask> {
    vec![
        Mask::BinaryOnly("/session/worktree".to_owned()),
        Mask::Regex(r#""started": "[^"]*"(?:,\n  "worktree": "[^"]*")?"#.to_owned()),
    ]
}

/// The door snapshot of a session the binary started: the oracle's holds the retired built-in
/// rules, the binary's only the project's globs.
fn doors_masks() -> Vec<Mask> {
    let snapshot = r#"(?s)"doors_sha": "[^"]*",\s*"doors": (?:\[\]|\[.*?\n  \])"#;
    vec![
        Mask::Pointer("/session/doors".to_owned()),
        Mask::Pointer("/session/doors_sha".to_owned()),
        Mask::Regex(snapshot.to_owned()),
    ]
}

/// The pointers into the session file of a queue loop that the oracle's file lacks.
fn queue_session_divergences() -> Vec<ProbeDivergence> {
    [
        ("/queue", "adr_0032 C-3246: goal start sets the queue flag; the oracle's session has none"),
        ("/doors", "adr_0032 C-3204: goal start snapshots the door rules; the oracle's session has none"),
        ("/doors_sha", "adr_0032 C-3204: goal start hashes the door snapshot; the oracle's session has none"),
        ("/preauthorised", "adr_0032 C-3204: goal start snapshots the allowed door rules; the oracle's session has none"),
        ("/permissions", "adr_0032 C-3204: goal start snapshots the goal file's permissions; the oracle's session has none"),
        ("/worktree", "adr_0036 C-3615: goal start records the worktree; the oracle's session has none"),
    ]
    .map(|(pointer, reason)| ProbeDivergence::new("session", pointer, reason))
    .to_vec()
}

/// The snapshot in a session dump, with the key before it: the recorded queue sessions lack it.
const PERMISSIONS_AFTER_DOORS: &str =
    r#"(?s)"preauthorised": \[[^\]]*\](?:,\n  "permissions": \{.*?\n  \})?"#;

/// What a queue session's `goal status` and `goal check` print beyond the oracle's. The text
/// masks swallow only the decisions line (`adr_0032` C-3243) with the anchor the oracle also
/// prints first, and the `spend:` line (C-3292). The four JSON keys of C-3243 are binary-only.
fn queue_status_masks() -> Vec<Mask> {
    let first = r"\A(?:decisions: [^\n]*\n)?(?:\{\n|DEADLINE PASSED: |no goal session)";
    let spend = r"(?m)^spend: not measured(?: by the spine)?$";
    let keys = [
        "/queue",
        "/parked_steps",
        "/tracks",
        "/workers_reported",
        "/session/permissions",
    ];
    [first, PERMISSIONS_AFTER_DOORS, spend]
        .map(|mask| Mask::Regex(mask.to_owned()))
        .into_iter()
        .chain(keys.map(|key| Mask::BinaryOnly(key.to_owned())))
        .collect()
}

const SPEND_OBJECT: &str = "adr_0029 C-2919: a queue session reports spend as {cap, reading, reached, at} (adr_0032 C-3292, C-3243); the oracle prints the string";

/// Declares the `/spend` object on each JSON `status` and `check` that runs after a `goal start`
/// of the binary: a session the oracle started carries no queue keys, so reads before that stay compared.
fn spend_divergences(invocations: Vec<Invocation>) -> Vec<Invocation> {
    let object = json!({"cap": null, "reading": "not measured", "reached": false, "at": null});
    let mut queued = false;
    invocations
        .into_iter()
        .map(|inv| {
            queued |= started_by_binary(&inv);
            match inv.argv.get(3).map(String::as_str) {
                Some("status" | "check") if queued && inv.mode == J && inv.setup.is_none() => {
                    inv.diverging(Divergence::pointer("/spend", object.clone(), SPEND_OBJECT))
                }
                _ => inv,
            }
        })
        .collect()
}

/// True for a `goal start` the binary runs, alone or as the setup of both fixtures.
fn started_by_binary(inv: &Invocation) -> bool {
    inv.argv.get(3).map(String::as_str) == Some("start")
        && inv.setup != Some(Implementation::Python)
}

/// Scenarios whose `goal start` is refused leave no session file to compare.
const REFUSED_START: &[&str] = &[
    "goal-start-protected-refusals",
    "goal-start-uncommitted",
    "goal-start-modified",
    "goal-start-no-commits",
];

/// True when the binary itself writes a session in `name`: a `start` that is not an uncompared setup.
fn binary_starts(name: &str, invocations: &[Invocation]) -> bool {
    !REFUSED_START.contains(&name)
        && !name.starts_with("goal-session-")
        && invocations
            .iter()
            .any(|inv| inv.setup.is_none() && inv.argv.get(3).map(String::as_str) == Some("start"))
}

fn probes() -> Vec<Probe> {
    vec![
        Probe::json("session", SESSION),
        Probe::json("needs", NEEDS),
        Probe::file("goal", GOAL),
        Probe::file("settings", LOCAL),
    ]
}

/// A scenario that only reads: one shared fixture.
fn reading(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Scenario {
    Scenario::new(name, spec, numbered(invocations)).with_masks(masks())
}

/// A scenario that writes: one fixture per side, and the written files probed.
fn writing(name: &str, spec: FixtureSpec, invocations: Vec<Invocation>) -> Scenario {
    let queued = binary_starts(name, &invocations);
    let reports = invocations.iter().any(started_by_binary);
    let recorded = invocations
        .iter()
        .any(|inv| inv.setup.is_some() && started_by_binary(inv));
    let scenario = reading(name, spec, spend_divergences(invocations))
        .per_side()
        .with_probes(probes());
    let mut masks = masks();
    if queued {
        masks.extend(queue_session_masks());
    } else if recorded {
        masks.extend(doors_masks());
        masks.extend(worktree_masks());
    }
    if reports {
        masks.extend(queue_status_masks());
    }
    let scenario = scenario.with_masks(masks);
    if queued {
        scenario.with_probe_divergences(queue_session_divergences())
    } else if recorded {
        // The recorded session of the binary has every queue key but these.
        let mut keys = queue_session_divergences();
        keys.retain(|d| {
            ["/permissions", "/worktree", "/doors", "/doors_sha"].contains(&d.pointer.as_str())
        });
        scenario.with_probe_divergences(keys)
    } else {
        scenario
    }
}

// --- render ----------------------------------------------------------------------------

fn render_scenarios() -> Vec<Scenario> {
    vec![render_refusals(), render_goal_files(), usage_errors()]
}

fn render_refusals() -> Scenario {
    let refused: &[(&str, &[&str])] = &[
        ("branch-space", &["--branch", "bad branch"]),
        ("branch-dots", &["--branch", "a..b"]),
        ("branch-empty", &["--branch", ""]),
        ("branch-long", &["--branch", &"b".repeat(101)]),
        ("branch-lock", &["--branch", "a.lock"]),
        ("existing-pr-empty", &["--existing-pr", ""]),
        ("existing-pr-quote", &["--existing-pr", "a\"b"]),
        ("existing-pr-newline", &["--existing-pr", "a\nb"]),
    ];
    let invocations = refused
        .iter()
        .flat_map(|(slug, rest)| on("render", slug, rest))
        .collect();
    reading("goal-render-refusals", goal_repo(vec![]), invocations)
}

fn render_goal_files() -> Scenario {
    let files = [
        (GOAL, done_doc()),
        (
            "notes.md",
            "# Notes\n\n- [ ] not under the heading\n".to_owned(),
        ),
        (
            "empty-dod.md",
            "# Goal\n\n## Definition of done\n\nnone\n".to_owned(),
        ),
        ("we\"ird.md", done_doc()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
    let mut spec = repo(&files, vec![]);
    spec.steps.push(write("../outside.md", &done_doc()));
    let invocations = [
        ("missing", "nope.md"),
        ("no-heading", "notes.md"),
        ("no-boxes", "empty-dod.md"),
        ("directory", ".github"),
        ("quote-in-name", "we\"ird.md"),
        ("outside", "../outside.md"),
        ("absolute-outside", "/etc/hostname"),
    ]
    .into_iter()
    .flat_map(|(slug, path)| {
        vec![
            call(slug, J, &["render", path]),
            call(slug, T, &["render", path]),
        ]
    })
    .collect();
    reading("goal-render-goal-files", spec, invocations)
}

fn usage_errors() -> Scenario {
    let bad: &[(&str, &[&str])] = &[
        ("usage-carrier", &["render", GOAL, "--carrier", "bogus"]),
        ("usage-withhold", &["render", GOAL, "--withhold", "bogus"]),
        ("usage-limit", &["render", GOAL, "--limit", "abc"]),
        ("usage-no-goal", &["render"]),
        ("usage-flag", &["render", GOAL, "--nope"]),
        ("usage-verb", &["frob", GOAL]),
        ("usage-bare", &[]),
        ("usage-wake", &["pause", GOAL]),
        ("usage-select", &["needs", GOAL, "--select"]),
        ("usage-apply", &["needs", GOAL, "--apply"]),
        ("usage-status-two", &["status", GOAL, "other.md"]),
    ];
    let invocations = bad
        .iter()
        .flat_map(|(slug, args)| [call(slug, J, args), call(slug, T, args)])
        .collect();
    reading("goal-usage-errors", goal_repo(vec![]), invocations)
}

// --- start -----------------------------------------------------------------------------

fn start_scenarios() -> Vec<Scenario> {
    let mut out = start_sessions();
    out.extend(start_protected());
    out.extend(start_states());
    out
}

fn start_sessions() -> Vec<Scenario> {
    // A started session refuses a second start, so each mode of the flag gets its own fixture.
    let flag = [(J, "json"), (T, "text")].map(|(mode, suffix)| {
        writing(
            &format!("goal-start-session-flag-{suffix}"),
            goal_repo(vec![]),
            vec![as_session(
                run(mode, "flag", "start", &["--session", "flag-1"]),
                "from-env",
            )],
        )
    });
    let mut out = vec![writing(
        "goal-start-new",
        goal_repo(vec![]),
        vec![start(J, "s1"), start(T, "s1")],
    )];
    out.extend(flag);
    out.extend([(J, "json"), (T, "text")].map(|(mode, suffix)| {
        writing(
            &format!("goal-start-session-from-env-{suffix}"),
            goal_repo(vec![]),
            vec![start(mode, "env-1")],
        )
    }));
    out
}

fn start_protected() -> Vec<Scenario> {
    let guarded = [
        ("abs.md", "Protected: /etc/x"),
        ("dotdot.md", "Protected: a/../b"),
        ("quote.md", "Protected: a\"b"),
        ("drive.md", "Protected: C:x"),
    ];
    let texts: Vec<(&str, String)> = guarded.iter().map(|(p, h)| (*p, doc_with(&[h]))).collect();
    let files: Vec<(&str, &str)> = texts.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let refusals = guarded
        .iter()
        .flat_map(|(path, _)| {
            let slug = path.trim_end_matches(".md");
            [
                as_session(call(slug, J, &["start", path]), "s1"),
                as_session(call(slug, T, &["start", path]), "s1"),
            ]
        })
        .collect();
    let protected = doc_with(&[
        "Protected: src/, docs/spec.md `lib/` goal.md",
        "Protected: ignored",
    ]);
    let nested = doc_with(&["Protected: docs/ README.md"]);
    vec![
        protecting(
            writing(
                "goal-start-protected-set",
                repo(
                    &[
                        (GOAL, &protected),
                        (CI_FILE, "x\n"),
                        (".gitlab-ci.yml", "x\n"),
                        ("Jenkinsfile", "x\n"),
                        (".circleci/config.yml", "x\n"),
                    ],
                    vec![],
                ),
                vec![start(J, "s1"), start(T, "s1")],
            ),
            &["docs/spec.md", "lib/", "src/"],
        ),
        protecting(
            writing(
                "goal-start-protected-holds-the-goal-file",
                repo(&[("docs/goal.md", &nested), (CI_FILE, "x\n")], vec![]),
                vec![
                    as_session(call("start", J, &["start", "docs/goal.md"]), "s1"),
                    as_session(call("start", T, &["start", "docs/goal.md"]), "s1"),
                ],
            ),
            &["README.md"],
        ),
        writing(
            "goal-start-protected-refusals",
            repo(&files, vec![]),
            refusals,
        ),
    ]
}

fn start_states() -> Vec<Scenario> {
    vec![
        writing(
            "goal-start-uncommitted",
            git(vec![commit(&[("a.txt", "1\n")]), write(GOAL, &done_doc())]),
            vec![start(J, "s1"), start(T, "s1")],
        ),
        writing(
            "goal-start-modified",
            goal_repo(vec![write(GOAL, &doc_with(&["Budget: more"]))]),
            vec![start(J, "s1"), start(T, "s1")],
        ),
        writing(
            "goal-start-no-commits",
            git(vec![write(GOAL, &done_doc())]),
            vec![start(J, "s1"), start(T, "s1")],
        ),
        writing(
            "goal-start-rerun-keeps-the-loop",
            goal_repo(vec![]),
            vec![
                start(J, "s1"),
                run(J, "pause", "pause", &["--wake", "later"]),
                start(T, "s1"),
                start(J, "s1"),
            ],
        ),
        writing(
            "goal-start-other-session",
            goal_repo(vec![]),
            vec![
                start(J, "a"),
                start(J, "b"),
                start(T, "b"),
                as_session(run(J, "rebind", "start", &["--rebind"]), "b"),
                start(T, "a"),
                as_session(run(T, "rebind", "start", &["--rebind"]), "a"),
            ],
        ),
        writing(
            "goal-start-other-goal-file",
            repo(&[(GOAL, &done_doc()), ("other.md", &done_doc())], vec![]),
            vec![
                start(J, "a"),
                as_session(call("other", J, &["start", "other.md"]), "a"),
                as_session(call("other", T, &["start", "other.md", "--rebind"]), "b"),
            ],
        ),
        writing(
            "goal-start-over-a-done-session",
            goal_repo(vec![seeded("done", GOAL, &["src/"], "HEAD")]),
            vec![start(J, "new"), start(T, "new")],
        ),
        start_from_a_worktree(),
    ]
}

fn start_from_a_worktree() -> Scenario {
    let spec = goal_repo(vec![Step::Worktree {
        path: "wt".to_owned(),
        branch: Some("side".to_owned()),
        lock: false,
        prunable: false,
    }]);
    let at = |mode, slug: &str, verb: &str| {
        as_session(
            call(slug, mode, &["--root", "{root}/../wt", verb, GOAL]),
            "s1",
        )
        .in_dir("../wt")
    };
    // `call` puts `goal` before the args, so the root is spliced in by hand.
    let wt = |mode, slug: &str, verb: &str| {
        let mut inv = at(mode, slug, verb);
        inv.argv = ["--root", "{root}/../wt", "goal", verb, GOAL]
            .map(str::to_owned)
            .to_vec();
        inv
    };
    let mut scenario = writing(
        "goal-start-from-a-linked-worktree",
        spec,
        vec![
            wt(J, "start", "start"),
            wt(T, "status", "status"),
            wt(J, "status", "status"),
        ],
    );
    // `adr_0036` C-3601: the file is in the linked git directory; the recorded one was in the
    // common directory, so the probe reads the new place and the printed path is masked.
    for probe in &mut scenario.probes {
        if probe.name == "session" {
            *probe = Probe::json("session", ".git/worktrees/wt/hex/goal-session.json");
        }
    }
    scenario.masks.push(Mask::Regex(
        r"\.git/(?:worktrees/wt/)?hex/goal-session\.json".to_owned(),
    ));
    scenario
}

// --- check -----------------------------------------------------------------------------

fn check(mode: Mode) -> Invocation {
    run(mode, "check", "check", &[])
}

fn check_scenarios() -> Vec<Scenario> {
    let mut out = check_failures();
    out.extend(check_outcomes());
    out
}

fn check_failures() -> Vec<Scenario> {
    let many: Vec<(String, String)> = (1..=7)
        .map(|i| (format!("src/f{i}.txt"), "1\n".to_owned()))
        .collect();
    let changed: Vec<(String, String)> = many
        .iter()
        .map(|(p, _)| (p.clone(), "2\n".to_owned()))
        .collect();
    let both = |name: &str, spec: FixtureSpec| writing(name, spec, vec![check(J), check(T)]);
    let with_protected = |changed: Vec<(String, String)>, base: Vec<(String, String)>| {
        let mut steps = vec![Step::Commit {
            message: "chore: base".to_owned(),
            files: [vec![(GOAL.to_owned(), done_doc())], base].concat(),
        }];
        steps.push(Step::Commit {
            message: "chore: change".to_owned(),
            files: changed,
        });
        steps.push(seeded("running", GOAL, &["src/"], "HEAD~1"));
        git(steps)
    };
    let dirty: Vec<Step> = (1..=6)
        .map(|i| write(&format!("u{i}.txt"), "x\n"))
        .collect();
    vec![
        both("goal-check-no-session", goal_repo(vec![])),
        both(
            "goal-check-open-boxes",
            repo(&[(GOAL, &doc("plans/x.md", &[], OPEN))], vec![running()]),
        ),
        both(
            "goal-check-session-of-another-goal-file",
            goal_repo(vec![seeded("running", "other.md", &[], "HEAD")]),
        ),
        both(
            "goal-check-dod-changed",
            repo(
                &[(GOAL, &doc("plans/x.md", &[], &[(true, "changed")]))],
                vec![running()],
            ),
        ),
        both(
            "goal-check-protected-changed",
            with_protected(
                vec![("src/a.txt".to_owned(), "2\n".to_owned())],
                vec![("src/a.txt".to_owned(), "1\n".to_owned())],
            ),
        ),
        both("goal-check-protected-many", with_protected(changed, many)),
        both(
            "goal-check-untracked-file",
            goal_repo(vec![running(), write("u.txt", "x\n")]),
        ),
        both(
            "goal-check-many-dirty-files",
            goal_repo([vec![running()], dirty].concat()),
        ),
        both(
            "goal-check-goal-file-edited",
            goal_repo(vec![
                running(),
                write(GOAL, &format!("{}notes\n", done_doc())),
            ]),
        ),
        both(
            "goal-check-earlier-done-line-is-clean",
            goal_repo(vec![
                running(),
                write(
                    GOAL,
                    &format!(
                        "{}Checked: 2026-12-01T00:00Z DONE by hand (ci: unverified)\n",
                        done_doc()
                    ),
                ),
            ]),
        ),
    ]
}

fn check_outcomes() -> Vec<Scenario> {
    vec![
        writing(
            "goal-check-done",
            goal_repo(vec![]),
            vec![start(J, "s1"), check(J), check(T)],
        ),
        writing(
            "goal-check-done-block-only-item",
            repo(
                &[(
                    GOAL,
                    &doc(
                        "plans/x.md",
                        &[],
                        &[(true, "first"), (false, "evidence (DONE block only)")],
                    ),
                )],
                vec![],
            ),
            vec![start(T, "s1"), check(T), check(J)],
        ),
        writing(
            "goal-check-after-pause",
            goal_repo(vec![]),
            vec![
                start(J, "s1"),
                run(J, "pause", "pause", &["--wake", "w"]),
                check(T),
            ],
        ),
        limits(),
    ]
}

/// Budget and deadline lines of check and status, passed, parsed, unparsed and ahead.
fn limits() -> Scenario {
    let cases = [
        ("passed", "Deadline: 2026-01-01"),
        ("passed-time", "Deadline: 2026-01-01T00:00Z"),
        ("ahead", "Deadline: 2099-12-31"),
        ("ahead-time", "Deadline: 2099-12-31T23:59"),
        ("unparsed", "Deadline: soon"),
        ("bad-date", "Deadline: 2026-13-45"),
    ];
    let texts: Vec<(String, String)> = cases
        .iter()
        .map(|(slug, h)| {
            (
                format!("{slug}.md"),
                doc_with(&["Budget: 3 hours of work", h]),
            )
        })
        .collect();
    let files: Vec<(&str, &str)> = texts
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let invocations = texts
        .iter()
        .flat_map(|(path, _)| {
            let slug = path.trim_end_matches(".md");
            [
                call(slug, J, &["check", path]),
                call(slug, T, &["check", path]),
                call(&format!("{slug}-status"), J, &["status", path]),
                call(&format!("{slug}-status"), T, &["status", path]),
            ]
        })
        .collect();
    reading("goal-limits", repo(&files, vec![]), invocations)
}

// --- check against a forge ------------------------------------------------------------

const RUN_OK: &str = r#"{"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS"}"#;
const RUN_SKIPPED: &str =
    r#"{"__typename":"CheckRun","status":"COMPLETED","conclusion":"SKIPPED"}"#;
const RUN_NEUTRAL: &str =
    r#"{"__typename":"CheckRun","status":"COMPLETED","conclusion":"NEUTRAL"}"#;
const RUN_FAILED: &str = r#"{"__typename":"CheckRun","status":"COMPLETED","conclusion":"FAILURE"}"#;
const RUN_CANCELLED: &str =
    r#"{"__typename":"CheckRun","status":"COMPLETED","conclusion":"CANCELLED"}"#;
const RUN_BUSY: &str = r#"{"__typename":"CheckRun","status":"IN_PROGRESS","conclusion":null}"#;
const RUN_QUEUED: &str = r#"{"__typename":"CheckRun","status":"QUEUED","conclusion":null}"#;

fn status_context(state: &str) -> String {
    format!(r#"{{"__typename":"StatusContext","state":"{state}"}}"#)
}

/// A `gh` that answers `pr view` with `body` printed through `printf`, `head` being a shell word.
fn gh(head: &str, rollup: &str) -> Step {
    let body = format!(r#"{{"number":7,"headRefOid":"%s","statusCheckRollup":{rollup}}}"#);
    gh_raw(&format!("printf '{body}' \"{head}\"; exit 0"))
}

fn gh_raw(action: &str) -> Step {
    stub(
        "gh",
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n'pr view'*) {action} ;;\nesac\necho \"stub gh: $*\" >&2\nexit 1\n"
        ),
    )
}

fn glab(head: &str, pipeline: &str) -> Step {
    let body = format!(r#"{{"iid":7,"sha":"%s","head_pipeline":{pipeline}}}"#);
    stub(
        "glab",
        &format!(
            "#!/bin/sh\ncase \"$*\" in\n'mr view'*) printf '{body}' \"{head}\"; exit 0 ;;\nesac\necho \"stub glab: $*\" >&2\nexit 1\n"
        ),
    )
}

const HEAD: &str = "$(git rev-parse HEAD)";

fn rollup(items: &[&str]) -> String {
    format!("[{}]", items.join(","))
}

/// start, then check in JSON and text, with a forge pointer, a goal file source and headers.
fn ci(name: &str, forge: &str, source: &str, headers: &[&str], forge_stub: Step) -> Scenario {
    let text = doc(source, headers, DONE);
    let pointer = format!("- Forge: {forge}");
    let spec = repo(
        &[(GOAL, &text), (MEMORY, &memory(&pointer, ""))],
        vec![forge_stub],
    );
    writing(name, spec, vec![start(J, "s1"), check(J), check(T)])
}

fn gh_ci(name: &str, headers: &[&str], forge_stub: Step) -> Scenario {
    ci(name, "github", "plans/x.md", headers, forge_stub)
}

fn gl_ci(name: &str, headers: &[&str], forge_stub: Step) -> Scenario {
    ci(name, "gitlab", "plans/x.md", headers, forge_stub)
}

fn ci_scenarios() -> Vec<Scenario> {
    let mut out = ci_gh_rollups();
    out.extend(ci_gh_reads());
    out.extend(ci_gitlab());
    out
}

fn ci_gh_rollups() -> Vec<Scenario> {
    let pending = status_context("PENDING");
    let expected = status_context("EXPECTED");
    let failure = status_context("FAILURE");
    let success = status_context("SUCCESS");
    vec![
        gh_ci(
            "goal-ci-gh-green",
            &[],
            gh(HEAD, &rollup(&[RUN_OK, RUN_SKIPPED, RUN_NEUTRAL, &success])),
        ),
        gh_ci(
            "goal-ci-gh-running-check",
            &[],
            gh(HEAD, &rollup(&[RUN_OK, RUN_BUSY])),
        ),
        gh_ci(
            "goal-ci-gh-queued-check",
            &[],
            gh(HEAD, &rollup(&[RUN_QUEUED])),
        ),
        gh_ci(
            "goal-ci-gh-failed-beats-running",
            &[],
            gh(HEAD, &rollup(&[RUN_FAILED, RUN_BUSY])),
        ),
        gh_ci(
            "goal-ci-gh-cancelled-check",
            &[],
            gh(HEAD, &rollup(&[RUN_CANCELLED])),
        ),
        gh_ci(
            "goal-ci-gh-pending-status",
            &[],
            gh(HEAD, &rollup(&[&pending])),
        ),
        gh_ci(
            "goal-ci-gh-expected-status",
            &[],
            gh(HEAD, &rollup(&[&expected])),
        ),
        gh_ci(
            "goal-ci-gh-failed-status",
            &[],
            gh(HEAD, &rollup(&[&failure])),
        ),
        gh_ci(
            "goal-ci-gh-unknown-item",
            &[],
            gh(HEAD, &rollup(&[r#"{"__typename":"Mystery"}"#])),
        ),
        gh_ci("goal-ci-gh-empty-rollup", &[], gh(HEAD, "[]")),
        gh_ci("goal-ci-gh-null-rollup", &[], gh(HEAD, "null")),
    ]
}

fn ci_gh_reads() -> Vec<Scenario> {
    let url = "https://github.com/o/r/pull/7";
    vec![
        gh_ci(
            "goal-ci-gh-stale-head",
            &[],
            gh(
                "0123456789abcdef0123456789abcdef01234567",
                &rollup(&[RUN_OK]),
            ),
        ),
        gh_ci(
            "goal-ci-gh-no-head",
            &[],
            gh_raw(r#"printf '{"number":7,"statusCheckRollup":[]}'; exit 0"#),
        ),
        gh_ci(
            "goal-ci-gh-not-json",
            &[],
            gh_raw("printf 'garbage'; exit 0"),
        ),
        gh_ci(
            "goal-ci-gh-not-an-object",
            &[],
            gh_raw("printf '[]'; exit 0"),
        ),
        gh_ci("goal-ci-gh-no-pr-for-the-branch", &[], gh_raw("exit 1")),
        gh_ci(
            "goal-ci-gh-read-fails-for-the-named-pr",
            &["PR: 7"],
            gh_raw("exit 1"),
        ),
        gh_ci(
            "goal-ci-gh-pr-line-number",
            &["PR: 7"],
            gh(HEAD, &rollup(&[RUN_OK])),
        ),
        gh_ci(
            "goal-ci-gh-pr-line-hash",
            &["PR: #7"],
            gh(HEAD, &rollup(&[RUN_OK])),
        ),
        gh_ci(
            "goal-ci-gh-pr-line-url",
            &[&format!("PR: {url}")],
            gh(HEAD, &rollup(&[RUN_BUSY])),
        ),
        gh_ci(
            "goal-ci-gh-pr-line-garbage",
            &["PR: soon"],
            gh(HEAD, &rollup(&[RUN_OK])),
        ),
        ci(
            "goal-ci-gh-source-names-the-pr",
            "github",
            url,
            &[],
            gh(HEAD, &rollup(&[RUN_FAILED])),
        ),
        ci(
            "goal-ci-no-forge",
            "none",
            "plans/x.md",
            &["PR: 7"],
            gh(HEAD, &rollup(&[RUN_OK])),
        ),
    ]
}

fn ci_gitlab() -> Vec<Scenario> {
    let pipe = |status: &str| format!(r#"{{"status":"{status}"}}"#);
    let mut out = Vec::new();
    for (name, status) in [
        ("success", "success"),
        ("running", "running"),
        ("pending", "pending"),
        ("created", "created"),
        ("failed", "failed"),
        ("canceled", "canceled"),
    ] {
        out.push(gl_ci(
            &format!("goal-ci-gl-{name}"),
            &[],
            glab(HEAD, &pipe(status)),
        ));
    }
    out.extend([
        gl_ci("goal-ci-gl-no-pipeline", &[], glab(HEAD, "null")),
        gl_ci(
            "goal-ci-gl-stale-sha",
            &[],
            glab("0123456789abcdef", &pipe("success")),
        ),
        gl_ci(
            "goal-ci-gl-mr-line",
            &["PR: !7"],
            glab(HEAD, &pipe("success")),
        ),
        gl_ci(
            "goal-ci-gl-mr-line-number",
            &["PR: 7"],
            glab(HEAD, &pipe("running")),
        ),
        ci(
            "goal-ci-gl-source-names-the-mr",
            "gitlab",
            "https://gitlab.com/o/r/-/merge_requests/7",
            &[],
            glab(HEAD, &pipe("failed")),
        ),
        gl_ci(
            "goal-ci-gl-read-fails",
            &["PR: 7"],
            stub("glab", "#!/bin/sh\nexit 1\n"),
        ),
    ]);
    out
}

// --- pause, resume, status -------------------------------------------------------------

fn pause_resume_scenarios() -> Vec<Scenario> {
    let refused = |name: &str, spec: FixtureSpec| {
        writing(
            name,
            spec,
            [
                on("pause", "pause", &["--wake", "later"]),
                on("resume", "resume", &[]),
            ]
            .concat(),
        )
    };
    let wakes: Vec<Invocation> = [
        ("empty", ""),
        ("blank", "   "),
        ("control", "a\tb"),
        ("padded", "  later  "),
        ("none", "none: human must resume"),
    ]
    .into_iter()
    .flat_map(|(slug, wake)| on("pause", slug, &["--wake", wake]))
    .collect();
    vec![
        writing(
            "goal-pause-and-resume",
            goal_repo(vec![]),
            vec![
                start(J, "s1"),
                run(J, "pause", "pause", &["--wake", "CI to finish"]),
                run(T, "pause", "pause", &["--wake", "again"]),
                run(T, "resume", "resume", &[]),
                run(J, "resume", "resume", &[]),
            ],
        ),
        refused("goal-pause-resume-without-a-session", goal_repo(vec![])),
        refused(
            "goal-pause-resume-after-done",
            goal_repo(vec![seeded("done", GOAL, &[], "HEAD")]),
        ),
        refused(
            "goal-pause-resume-another-goal-file",
            goal_repo(vec![seeded("running", "other.md", &[], "HEAD")]),
        ),
        writing("goal-pause-wake-texts", goal_repo(vec![running()]), wakes),
    ]
}

fn status_scenarios() -> Vec<Scenario> {
    let past = doc_with(&["Budget: 2 days", "Deadline: 2026-01-01"]);
    let later = doc_with(&["Deadline: 2099-01-01"]);
    let odd = doc_with(&["Deadline: someday"]);
    let paused = "{\n  \"v\": 1,\n  \"session_id\": \"s\",\n  \"goal_file\": \"goal.md\",\n  \"state\": \"paused\",\n  \"protected\": [\".github/workflows/\"],\n  \"base\": \"HEAD\",\n  \"dod_sha\": \"x\",\n  \"started\": \"2026-12-01T10:00Z\",\n  \"wake\": \"CI\",\n  \"unprotected\": [\"Jenkinsfile\"],\n  \"last_check\": {\"at\": \"2026-12-01T11:00Z\", \"result\": \"NOT DONE\", \"failed\": [\"ticks\"], \"ci\": \"unverified\"}\n}\n";
    let status = |name: &str, spec: FixtureSpec| {
        reading(
            name,
            spec,
            [
                on("status", "named", &[]),
                vec![call("bare", J, &["status"]), call("bare", T, &["status"])],
            ]
            .concat(),
        )
    };
    vec![
        status("goal-status-no-session", goal_repo(vec![])),
        status("goal-status-running", goal_repo(vec![running()])),
        status(
            "goal-status-paused",
            goal_repo(vec![write(SESSION, paused)]),
        ),
        status(
            "goal-status-done",
            goal_repo(vec![seeded("done", GOAL, &[], "HEAD")]),
        ),
        status(
            "goal-status-deadline-passed",
            repo(&[(GOAL, &past)], vec![running()]),
        ),
        status(
            "goal-status-deadline-ahead",
            repo(&[(GOAL, &later)], vec![running()]),
        ),
        status(
            "goal-status-deadline-unparsed",
            repo(&[(GOAL, &odd)], vec![running()]),
        ),
        status(
            "goal-status-goal-file-gone",
            goal_repo(vec![seeded("running", "gone.md", &[], "HEAD")]),
        ),
        reading(
            "goal-status-bad-goal-argument",
            goal_repo(vec![running()]),
            vec![
                call("missing", J, &["status", "nope.md"]),
                call("missing", T, &["status", "nope.md"]),
            ],
        ),
        reading(
            "goal-status-outside-a-repository",
            plain(vec![write(GOAL, &done_doc())]),
            [on("status", "named", &[]), on("render", "render", &[])].concat(),
        ),
    ]
}

/// A session file of another `v`, not JSON or of the wrong shape: every verb that reads it refuses.
fn broken_sessions() -> Vec<Scenario> {
    let v1 = |tail: &str| {
        format!("{{\"v\": 1, \"session_id\": \"s\", \"goal_file\": \"goal.md\", {tail}}}")
    };
    let broken = [
        ("v2", "{\"v\": 2, \"session_id\": \"s\", \"goal_file\": \"goal.md\", \"state\": \"running\", \"protected\": [], \"base\": \"HEAD\", \"dod_sha\": \"x\"}".to_owned()),
        ("not-json", "{".to_owned()),
        ("not-an-object", "[]".to_owned()),
        ("wrong-state", v1("\"state\": \"weird\", \"protected\": [], \"base\": \"b\", \"dod_sha\": \"d\"")),
        ("protected-not-a-list", v1("\"state\": \"running\", \"protected\": \"src/\", \"base\": \"b\", \"dod_sha\": \"d\"")),
        ("missing-key", v1("\"state\": \"running\", \"protected\": [], \"base\": \"b\"")),
        ("v-string", "{\"v\": \"1\", \"session_id\": \"s\", \"goal_file\": \"goal.md\", \"state\": \"running\", \"protected\": [], \"base\": \"b\", \"dod_sha\": \"d\"}".to_owned()),
    ];
    broken
        .into_iter()
        .map(|(slug, content)| {
            let invocations = [
                on("status", "status", &[]),
                on("check", "check", &[]),
                on("pause", "pause", &["--wake", "w"]),
                vec![start(J, "s1"), start(T, "s1")],
            ]
            .concat();
            writing(
                &format!("goal-session-{slug}"),
                goal_repo(vec![write(SESSION, &content)]),
                invocations,
            )
        })
        .collect()
}

// --- two-way sessions (C-2922) --------------------------------------------------------

/// A session one implementation started is read by the other.
fn two_way(label: &str, started_by: Implementation) -> Vec<Scenario> {
    let setup = |inv: Invocation| inv.as_setup(started_by);
    vec![
        writing(
            &format!("goal-two-way-{label}-started-then-done"),
            goal_repo(vec![]),
            vec![
                setup(start(J, "s1")),
                run(J, "status", "status", &[]),
                run(T, "status", "status", &[]),
                run(J, "pause", "pause", &["--wake", "waiting for CI"]),
                run(T, "status-paused", "status", &[]),
                run(J, "resume", "resume", &[]),
                check(J),
                check(T),
            ],
        ),
        writing(
            &format!("goal-two-way-{label}-started-not-done"),
            repo(&[(GOAL, &doc("plans/x.md", &[], OPEN))], vec![]),
            vec![
                setup(start(J, "s1")),
                check(J),
                check(T),
                run(J, "status", "status", &[]),
            ],
        ),
        writing(
            &format!("goal-two-way-{label}-rebind"),
            goal_repo(vec![]),
            vec![
                setup(start(J, "a")),
                start(J, "b"),
                as_session(run(T, "rebind", "start", &["--rebind"]), "b"),
                run(J, "status", "status", &[]),
                start(T, "a"),
            ],
        ),
        writing(
            &format!("goal-two-way-{label}-paused"),
            goal_repo(vec![]),
            vec![
                setup(start(J, "s1")),
                setup(run(J, "pause", "pause", &["--wake", "later"])),
                run(T, "status", "status", &[]),
                start(J, "s1"),
                run(J, "status", "status", &[]),
            ],
        ),
    ]
}

/// Every `goal` scenario.
#[must_use]
pub fn all() -> Vec<Scenario> {
    [
        render_scenarios(),
        start_scenarios(),
        check_scenarios(),
        ci_scenarios(),
        pause_resume_scenarios(),
        status_scenarios(),
        broken_sessions(),
        two_way("python", Implementation::Python),
        two_way("binary", Implementation::Binary),
    ]
    .concat()
}

#[cfg(all(test, unix))]
mod tests {

    use super::*;

    #[test]
    fn every_probe_divergence_cites_the_queue_record() {
        let declared: Vec<_> = all()
            .iter()
            .flat_map(|s| s.probe_divergences.clone())
            .collect();
        assert!(declared.len() >= 4);
        // The `worktree` key is `adr_0036`'s, the protected set `adr_0037`'s; every other key is
        // the queue's.
        assert!(declared.iter().all(|d| {
            let record = match d.pointer.as_str() {
                "/worktree" => "adr_0036 C-3615",
                "/protected" => "adr_0037",
                _ => "adr_0032 C-32",
            };
            d.reason_is_valid() && d.reason.contains(record)
        }));
    }

    #[test]
    fn every_divergence_cites_the_decision_record() {
        let declared: Vec<_> = all()
            .iter()
            .flat_map(|s| s.invocations.iter().filter_map(|i| i.divergence.clone()))
            .collect();
        assert!(
            !declared
                .iter()
                .any(|d| matches!(d, Divergence::Exit { .. }))
        );
        assert!(declared.iter().all(Divergence::reason_is_valid));
    }

    #[test]
    fn every_spend_divergence_names_the_pointer_and_cites_the_queue_record() {
        let spend: Vec<_> = all()
            .iter()
            .flat_map(|s| s.invocations.iter().filter_map(|i| i.divergence.clone()))
            .filter_map(|d| match d {
                Divergence::Pointer {
                    pointer, reason, ..
                } => (pointer != "/session/protected").then_some((pointer, reason)),
                Divergence::Exit { .. } => None,
            })
            .collect();
        // Every JSON status or check after a binary start, in the scenarios that declare one.
        let expected: usize = all()
            .iter()
            .filter(|s| s.invocations.iter().any(|i| i.divergence.is_some()))
            .map(|s| {
                let mut queued = false;
                s.invocations
                    .iter()
                    .filter(|inv| {
                        queued |= started_by_binary(inv);
                        queued
                            && inv.mode == J
                            && inv.setup.is_none()
                            && matches!(
                                inv.argv.get(3).map(String::as_str),
                                Some("status" | "check")
                            )
                    })
                    .count()
            })
            .sum();
        assert_ne!(expected, 0);
        assert_eq!(spend.len(), expected);
        assert!(spend.iter().all(|(pointer, reason)| {
            pointer == "/spend" && reason.contains("adr_0032 C-3292") && reason.contains("C-3243")
        }));
    }
}
