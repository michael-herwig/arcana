//! The `goal` scenario catalogue: `render`, `needs`, `start`, `check`,
//! `pause`, `resume` and `status`.
//!
//! Stateless reads (`render`, `needs`, `status`) share one fixture; every
//! scenario that writes the session file, the needs answer, the goal file or
//! the settings runs one fixture per side and probes those files. Minute
//! stamps (`started`, `last_check.at`, `Checked:`) and the paste's character
//! count (the oracle counts its absolute rules path, the binary its
//! skill-relative one) are masked. A forge is a stub `gh` or `glab` first on
//! `PATH` that answers `pr view` and `mr view` from the fixture's own `HEAD`.
//!
//! Sessions the loop would have written are seeded as fixture content where
//! the scenario tests `check` or `status` alone; the two-way scenarios (C-2922)
//! instead start a session through a `setup` run of one implementation and
//! compare the other implementation reading it.
//!
//! `needs --apply allow-rule` writes the compiled invocation, which a debug
//! `HEX_INVOCATION` build does not read back as its allow rule, so that item
//! reads `missing` afterwards on the binary and `granted` on the oracle; those
//! runs declare the binary's whole answer.

use serde_json::{Value, json};

use crate::fixture::{FixtureSpec, Step};
use crate::oracle::BINARY_INVOCATION;
use crate::scenarios::{
    Divergence, Implementation, Invocation, MEMORY, Mask, Mode, Probe, ProbeDivergence, Scenario,
    commit, git, memory, plain, symlink, write,
};

const GOAL: &str = "goal.md";
const SESSION: &str = ".git/hex/goal-session.json";
const NEEDS: &str = ".git/hex/goal-needs.json";
const LOCAL: &str = ".claude/settings.local.json";
const SHARED: &str = ".claude/settings.json";
const HOME_SETTINGS: &str = "../home/.claude/settings.json";
const SID: &str = "CLAUDE_CODE_SESSION_ID";
const CI_FILE: &str = ".github/workflows/ci.yml";
const CI_DIR: &str = ".github/workflows/";
/// The Definition-of-done hash of [`DONE`] (and [`OPEN`]: ticks do not count) under `# Goal`.
const DOD_SHA: &str = "7857b85a28e189c1c16819ab684020807c75fca32245738b29886753ea276d47";
const MINUTE: &str = r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}Z";
const DONE: &[(bool, &str)] = &[(true, "first"), (true, "second")];
const OPEN: &[(bool, &str)] = &[(true, "first"), (false, "second")];

const J: Mode = Mode::Json;
const T: Mode = Mode::Text;

// --- documents and fixtures ----------------------------------------------------------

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

/// A repository with the goal file, a workflow and a `Jenkinsfile`, and a context naming the workflow.
fn ci_repo(extra: Vec<Step>) -> FixtureSpec {
    let text = format!(
        "{}\n## Context\n\nThe release job in .github/workflows must change.\n",
        done_doc()
    );
    repo(
        &[
            (GOAL, &text),
            (CI_FILE, "on: push\n"),
            ("Jenkinsfile", "x\n"),
        ],
        extra,
    )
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

fn json_file(path: &str, value: &Value) -> Step {
    write(path, &value.to_string())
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

/// One `needs` item as the text prints it: the head line, then `how` and `risk`.
const ITEM: &str = r"- {id}[^\n]*\n    how: [^\n]*\n    risk: [^\n]*\n";

fn item(id: &str) -> String {
    ITEM.replace("{id}", id)
}

fn masks() -> Vec<Mask> {
    vec![
        Mask::Regex(MINUTE.to_owned()),
        Mask::Pointer("/chars".to_owned()),
        Mask::Regex(r"\d+/\d+ chars".to_owned()),
        Mask::Regex(r"paste is \d+/-?\d+ characters".to_owned()),
        Mask::Regex(r"is not valid JSON: [^\n]*".to_owned()),
    ]
    .into_iter()
    .chain(needs_item_masks())
    .collect()
}

/// The items only the binary lists (`adr_0032` C-3204 and C-3250): one grant per door rule and the
/// public-interface grant after the last grant, and the two client settings after the guard item.
/// The text masks swallow the anchor line the oracle also prints, so the oracle's own items stay
/// compared in text; in JSON only the binary's extra elements are dropped, by id prefix.
fn needs_item_masks() -> Vec<Mask> {
    let doors = format!("(?:{}|{})*client:\n", item("door:"), item("one-way-doors"));
    let guard =
        "risk: the Stop gate blocks the session from ending before `goal check` prints DONE\n";
    let only = |pointer: &str, prefixes: &[&str]| Mask::BinaryOnlyItems {
        pointer: pointer.to_owned(),
        id_prefixes: prefixes.iter().map(|p| (*p).to_owned()).collect(),
    };
    vec![
        only("/grants", &["door:", "one-way-doors"]),
        only("/client", &["env:"]),
        Mask::Regex(doors),
        Mask::Regex(format!("{guard}(?:{})*", item("env:"))),
    ]
}

/// A session dump of the binary holds the keys `goal start` adds (`adr_0032` C-3246, C-3204, C-3215),
/// which the oracle's lacks. The probe compares the file; in the stdout copy only those keys are
/// dropped from JSON, and in text exactly those keys are swallowed with the `started` line the
/// oracle also prints, up to the key or brace that follows them.
fn queue_session_masks() -> Vec<Mask> {
    let added = r#"(?:,\n  "queue": 1,\n  "doors_sha": "[^"]*",\n  "doors": \[.*?\n  \],\n  "preauthorised": \[[^\]]*\](?:,\n  "(?:deadline|spend_cap)": "[^"]*")*)?"#;
    let after =
        format!(r#"(?s)"started": "[^"]*"{added}(?:,\n  "(?:last_check|unprotected|wake)"|\n\}})"#);
    let keys = [
        "queue",
        "doors",
        "doors_sha",
        "preauthorised",
        "deadline",
        "spend_cap",
    ];
    keys.map(|key| Mask::BinaryOnly(format!("/session/{key}")))
        .into_iter()
        .chain([Mask::Regex(after)])
        .collect()
}

/// The pointers into the session file of a queue loop that the oracle's file lacks.
fn queue_session_divergences() -> Vec<ProbeDivergence> {
    [
        ("/queue", "adr_0032 C-3246: goal start sets the queue flag; the oracle's session has none"),
        ("/doors", "adr_0032 C-3204: goal start snapshots the door rules; the oracle's session has none"),
        ("/doors_sha", "adr_0032 C-3204: goal start hashes the door snapshot; the oracle's session has none"),
        ("/preauthorised", "adr_0032 C-3204: goal start snapshots the recorded pre-authorisation; the oracle's session has none"),
    ]
    .map(|(pointer, reason)| ProbeDivergence::new("session", pointer, reason))
    .to_vec()
}

/// What a queue session's `goal status` and `goal check` print beyond the oracle's. The text
/// masks swallow only the decisions line (`adr_0032` C-3243) with the anchor the oracle also
/// prints first, and the `spend:` line (C-3292). The four JSON keys of C-3243 are binary-only.
fn queue_status_masks() -> Vec<Mask> {
    let first = r"\A(?:decisions: [^\n]*\n)?(?:\{\n|DEADLINE PASSED: |no goal session)";
    let spend = r"(?m)^spend: not measured(?: by the spine)?$";
    let keys = ["/queue", "/parked_steps", "/tracks", "/workers_reported"];
    [Mask::Regex(first.to_owned()), Mask::Regex(spend.to_owned())]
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
    "goal-start-no-session-id",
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
    let scenario = reading(name, spec, spend_divergences(invocations))
        .per_side()
        .with_probes(probes());
    let mut masks = masks();
    if queued {
        masks.extend(queue_session_masks());
    }
    if reports {
        masks.extend(queue_status_masks());
    }
    let scenario = scenario.with_masks(masks);
    if queued {
        scenario.with_probe_divergences(queue_session_divergences())
    } else {
        scenario
    }
}

// --- render ----------------------------------------------------------------------------

const DISPATCH: &str = r#"{"roots": {"tok": {"hooks": [{"artifact": "hex-guard"}]}}}"#;
const GRIM_HOOK: &str = "./grim-hook claude PreToolUse tok";

/// A grim dispatcher hook whose command is `command`.
fn dispatcher(command: &str) -> Value {
    json!({"hooks": {"PreToolUse": [{
        "matcher": "Bash",
        "hooks": [{"type": "command", "command": command, "com.grimoire.managed": "hook-dispatcher"}]
    }]}})
}

fn armed() -> Vec<Step> {
    vec![
        json_file(LOCAL, &dispatcher(GRIM_HOOK)),
        write("dispatch.json", DISPATCH),
    ]
}

fn render(name: &str, spec: FixtureSpec, runs: &[(&str, &[&str])]) -> Scenario {
    let invocations = runs
        .iter()
        .flat_map(|(slug, rest)| on("render", slug, rest))
        .collect();
    reading(name, spec, invocations)
}

fn render_scenarios() -> Vec<Scenario> {
    let mut out = render_carriers();
    out.extend(render_flags());
    out.extend([
        render_refusals(),
        render_goal_files(),
        render_places(),
        usage_errors(),
    ]);
    out
}

fn render_carriers() -> Vec<Scenario> {
    vec![
        render(
            "goal-render-auto-not-armed",
            goal_repo(vec![]),
            &[("auto", &[])],
        ),
        render(
            "goal-render-auto-armed",
            goal_repo(armed()),
            &[("auto", &[])],
        ),
        render(
            "goal-render-auto-armed-in-the-home",
            goal_repo(vec![
                json_file(HOME_SETTINGS, &dispatcher(GRIM_HOOK)),
                write("dispatch.json", DISPATCH),
            ]),
            &[("auto", &[])],
        ),
        render(
            "goal-render-carriers",
            goal_repo(armed()),
            &[
                ("guard", &["--carrier", "guard"]),
                ("goal", &["--carrier", "goal"]),
                ("auto", &["--carrier", "auto"]),
            ],
        ),
        render(
            "goal-render-branch",
            goal_repo(vec![]),
            &[
                ("named", &["--branch", "feature/x_1.2"]),
                ("long-ok", &["--branch", &"b".repeat(100)]),
            ],
        ),
        render(
            "goal-render-branch-from-the-file-name",
            repo(&[("docs/My_Goal  Plan!x--y.md", &done_doc())], vec![]),
            &[("slug", &[])],
        )
        .with_goal("docs/My_Goal  Plan!x--y.md"),
    ]
}

fn render_flags() -> Vec<Scenario> {
    let url = "https://github.com/o/r/pull/3";
    vec![
        render(
            "goal-render-grants",
            goal_repo(vec![]),
            &[
                ("words", &["--grant", "CI changes ok."]),
                ("trimmed", &["--grant", "a ;, ", "--grant", "b."]),
                ("local", &["--local-grant", "say \"hi\""]),
                ("both", &["--grant", "mine", "--local-grant", "theirs"]),
            ],
        ),
        render(
            "goal-render-withhold",
            goal_repo(vec![]),
            &[
                ("force-push", &["--withhold", "force-push"]),
                ("pr", &["--withhold", "pr"]),
                ("ready", &["--withhold", "ready"]),
                ("dispatch", &["--withhold", "dispatch"]),
                (
                    "all",
                    &[
                        "--withhold",
                        "force-push",
                        "--withhold",
                        "pr",
                        "--withhold",
                        "ready",
                        "--withhold",
                        "dispatch",
                    ],
                ),
            ],
        ),
        render(
            "goal-render-issues-and-existing-pr",
            goal_repo(vec![]),
            &[
                ("issues", &["--issues"]),
                ("existing", &["--existing-pr", url]),
                (
                    "existing-no-pr-act",
                    &["--existing-pr", url, "--withhold", "pr"],
                ),
                (
                    "existing-branch",
                    &["--existing-pr", url, "--branch", "other"],
                ),
            ],
        ),
        render(
            "goal-render-unprotect-and-stop",
            goal_repo(vec![]),
            &[
                ("unprotect", &["--unprotect", CI_FILE]),
                (
                    "unprotect-two",
                    &["--unprotect", CI_FILE, "--unprotect", ".gitlab-ci.yml"],
                ),
                ("stop", &["--stop", "git push"]),
                ("stop-two", &["--stop", "a.", "--stop", "b;"]),
                (
                    "everything",
                    &[
                        "--unprotect",
                        CI_FILE,
                        "--stop",
                        "x",
                        "--issues",
                        "--grant",
                        "g",
                    ],
                ),
            ],
        ),
        render(
            "goal-render-limit",
            goal_repo(vec![]),
            &[
                ("over", &["--limit", "100"]),
                ("zero", &["--limit", "0"]),
                ("negative", &["--limit", "-1"]),
                ("roomy", &["--limit", "100000"]),
            ],
        ),
        render(
            "goal-render-repeated-flags-and-abbreviations",
            goal_repo(vec![]),
            &[
                (
                    "repeat-carrier",
                    &["--carrier", "guard", "--carrier", "goal"],
                ),
                ("abbreviated", &["--carr", "guard", "--with", "pr"]),
            ],
        ),
    ]
}

trait WithGoal {
    fn with_goal(self, path: &str) -> Self;
}

impl WithGoal for Scenario {
    /// Points every invocation at the goal file `path` instead of `goal.md`.
    fn with_goal(mut self, path: &str) -> Self {
        for inv in &mut self.invocations {
            for arg in &mut inv.argv {
                if arg == GOAL {
                    path.clone_into(arg);
                }
            }
        }
        self
    }
}

fn render_refusals() -> Scenario {
    let refused: &[(&str, &[&str])] = &[
        ("branch-space", &["--branch", "bad branch"]),
        ("branch-dots", &["--branch", "a..b"]),
        ("branch-empty", &["--branch", ""]),
        ("branch-long", &["--branch", &"b".repeat(101)]),
        ("branch-lock", &["--branch", "a.lock"]),
        ("grant-newline", &["--grant", "a\nb"]),
        ("local-grant-control", &["--local-grant", "a\tb"]),
        ("stop-control", &["--stop", "a\u{7f}b"]),
        ("unprotect-absolute", &["--unprotect", "/etc/x"]),
        ("unprotect-dotdot", &["--unprotect", "a/../b"]),
        ("unprotect-quote", &["--unprotect", "a\"b"]),
        ("unprotect-space", &["--unprotect", "a b"]),
        ("unprotect-empty", &["--unprotect", ""]),
        ("unprotect-drive", &["--unprotect", "C:x"]),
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
        ("Ünï.md", done_doc()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
    let mut spec = repo(&files, vec![symlink("link.md", GOAL)]);
    spec.steps.push(write("../outside.md", &done_doc()));
    let invocations = [
        ("missing", "nope.md"),
        ("no-heading", "notes.md"),
        ("no-boxes", "empty-dod.md"),
        ("directory", ".github"),
        ("quote-in-name", "we\"ird.md"),
        ("non-ascii", "Ünï.md"),
        ("symlink", "link.md"),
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

fn render_places() -> Scenario {
    let spec = repo(&[("docs/goal.md", &done_doc())], vec![]);
    let invocations = vec![
        call("subdir", J, &["render", "goal.md"]).in_dir("docs"),
        call("subdir", T, &["render", "goal.md"]).in_dir("docs"),
        call("from-the-top", J, &["render", "docs/goal.md"]),
        call("from-the-top", T, &["render", "docs/goal.md"]),
    ];
    reading("goal-render-places", spec, invocations)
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
    let long = "x".repeat(201);
    let no_id: Vec<Invocation> = [
        ("none", vec![]),
        ("empty", vec!["--session", ""]),
        ("long", vec!["--session", long.as_str()]),
        ("control", vec!["--session", "a\nb"]),
    ]
    .into_iter()
    .flat_map(|(slug, rest)| on("start", slug, &rest))
    .collect();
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
    let mut out = vec![
        writing(
            "goal-start-new",
            goal_repo(vec![]),
            vec![start(J, "s1"), start(T, "s1")],
        ),
        writing("goal-start-no-session-id", goal_repo(vec![]), no_id),
    ];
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
        writing(
            "goal-start-protected-holds-the-goal-file",
            repo(&[("docs/goal.md", &nested), (CI_FILE, "x\n")], vec![]),
            vec![
                as_session(call("start", J, &["start", "docs/goal.md"]), "s1"),
                as_session(call("start", T, &["start", "docs/goal.md"]), "s1"),
            ],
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
        writing(
            "goal-start-unprotect-recorded",
            ci_repo(vec![]),
            unprotect_flow(),
        ),
        start_from_a_worktree(),
    ]
}

fn unprotect_flow() -> Vec<Invocation> {
    let wf = ["--unprotect", CI_FILE];
    vec![
        as_session(run(J, "loose", "start", &wf), "s1"),
        run(
            J,
            "record",
            "needs",
            &["--record", "--select", "ci:.github/workflows/"],
        ),
        as_session(run(T, "accepted", "start", &wf), "s1"),
        as_session(
            run(J, "other-path", "start", &["--unprotect", ".gitlab-ci.yml"]),
            "s1",
        ),
        as_session(
            run(J, "not-ci", "start", &["--unprotect", "Jenkinsfile"]),
            "s1",
        ),
        start(J, "s1"),
        as_session(run(T, "again", "start", &wf), "s1"),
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
    writing(
        "goal-start-from-a-linked-worktree",
        spec,
        vec![
            wt(J, "start", "start"),
            wt(T, "status", "status"),
            wt(J, "status", "status"),
        ],
    )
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

// --- needs -----------------------------------------------------------------------------

/// The script path the allow rule in the recorded goldens names; the script is gone.
fn spine() -> String {
    "/legacy/hex-core/scripts/hex.py".to_owned()
}

fn py_rule() -> String {
    format!("Bash(python3 {} *)", spine())
}

fn bin_rule() -> String {
    format!("Bash({BINARY_INVOCATION} *)")
}

/// A settings file with `allow` rules and, when given, a default mode.
fn settings(allow: &[&str], mode: Option<Value>) -> Value {
    let mut permissions = serde_json::Map::new();
    permissions.insert("allow".to_owned(), json!(allow));
    if let Some(mode) = mode {
        permissions.insert("defaultMode".to_owned(), mode);
    }
    json!({"permissions": permissions})
}

fn needs_on(name: &str, spec: FixtureSpec, runs: &[(&str, &[&str])]) -> Scenario {
    let invocations = runs
        .iter()
        .flat_map(|(slug, rest)| on("needs", slug, rest))
        .collect();
    reading(name, spec, invocations)
}

/// One `needs` read per named fixture of settings steps.
fn needs_cases(cases: Vec<(&str, Vec<Step>)>) -> Vec<Scenario> {
    cases
        .into_iter()
        .map(|(name, steps)| {
            needs_on(
                &format!("goal-needs-settings-{name}"),
                goal_repo(steps),
                &[("needs", &[])],
            )
        })
        .collect()
}

fn needs_settings() -> Vec<Scenario> {
    let mut out = needs_rule_files();
    out.extend(needs_modes());
    out
}

fn needs_rule_files() -> Vec<Scenario> {
    let (py, bin) = (py_rule(), bin_rule());
    let granted = {
        let mut v = settings(
            &[
                &py,
                &bin,
                "Bash(git add *)",
                "Bash(git commit *)",
                "Workflow(hex-drive)",
            ],
            Some(json!("bypassPermissions")),
        );
        if let (Some(map), Some(hooks)) = (v.as_object_mut(), dispatcher(GRIM_HOOK).get("hooks")) {
            map.insert("hooks".to_owned(), hooks.clone());
        }
        v
    };
    needs_cases(vec![
        (
            "all-granted",
            vec![json_file(LOCAL, &granted), write("dispatch.json", DISPATCH)],
        ),
        (
            "wide-rules",
            vec![json_file(
                LOCAL,
                &settings(&["Bash(git *)", "Bash(python3 *)"], None),
            )],
        ),
        (
            "bare-bash-rule",
            vec![json_file(LOCAL, &settings(&["Bash"], None))],
        ),
        (
            "legacy-colon-rules",
            vec![json_file(
                LOCAL,
                &settings(&["Bash(git add:*)", "Bash(git commit:*)"], None),
            )],
        ),
        (
            "rules-in-three-files",
            vec![
                json_file(LOCAL, &settings(&[&py, &bin], None)),
                json_file(SHARED, &settings(&["Bash(git add *)"], None)),
                json_file(
                    HOME_SETTINGS,
                    &settings(
                        &["Bash(git commit *)", "Workflow(hex-drive)"],
                        Some(json!("auto")),
                    ),
                ),
            ],
        ),
    ])
}

fn needs_modes() -> Vec<Scenario> {
    needs_cases(vec![
        (
            "mode-default",
            vec![json_file(LOCAL, &settings(&[], Some(json!("default"))))],
        ),
        (
            "mode-plan-in-shared",
            vec![json_file(SHARED, &settings(&[], Some(json!("plan"))))],
        ),
        (
            "mode-accept-edits",
            vec![json_file(
                HOME_SETTINGS,
                &settings(&[], Some(json!("acceptEdits"))),
            )],
        ),
        (
            "mode-dont-ask",
            vec![json_file(LOCAL, &settings(&[], Some(json!("dontAsk"))))],
        ),
        (
            "mode-not-a-string",
            vec![
                json_file(LOCAL, &settings(&[], Some(json!(5)))),
                json_file(SHARED, &settings(&[], Some(json!("bypassPermissions")))),
            ],
        ),
        (
            "mode-unknown-word",
            vec![json_file(LOCAL, &settings(&[], Some(json!("whatever"))))],
        ),
        (
            "guard-armed-in-the-home",
            vec![
                json_file(HOME_SETTINGS, &dispatcher(GRIM_HOOK)),
                write("dispatch.json", DISPATCH),
            ],
        ),
        ("invalid-settings", vec![write(LOCAL, "{")]),
        ("settings-not-an-object", vec![write(LOCAL, "[]")]),
    ])
}

fn needs_flags() -> Vec<Scenario> {
    vec![
        needs_on("goal-needs-bare", goal_repo(vec![]), &[("needs", &[])]),
        needs_on(
            "goal-needs-ci-items",
            ci_repo(vec![]),
            &[
                ("default", &[]),
                ("ci-editable", &["--ci-editable"]),
                ("unprotected", &["--unprotect", CI_DIR]),
                ("unprotected-bare", &["--unprotect", ".github/workflows"]),
            ],
        ),
        needs_on(
            "goal-needs-render-flags",
            goal_repo(vec![]),
            &[
                ("withhold-pr", &["--withhold", "pr"]),
                (
                    "withhold-two",
                    &["--withhold", "force-push", "--withhold", "dispatch"],
                ),
                ("issues", &["--issues"]),
                ("words", &["--grant", "one", "--grant", "two"]),
                ("local", &["--local-grant", "mine"]),
            ],
        ),
        needs_on(
            "goal-needs-refusals",
            goal_repo(vec![]),
            &[
                ("grant-control", &["--grant", "a\nb"]),
                ("local-grant-control", &["--local-grant", "a\tb"]),
                ("unprotect-bad", &["--unprotect", "../x"]),
                ("unprotect-space", &["--unprotect", "a b"]),
            ],
        ),
        needs_on(
            "goal-needs-select",
            ci_repo(vec![json_file(
                SHARED,
                &settings(&[], Some(json!("default"))),
            )]),
            &[
                ("pr-and-issues", &["--select", "act:pr", "issues"]),
                (
                    "ci",
                    &["--select", "ci:.github/workflows/", "--grant", "mine"],
                ),
                ("client", &["--select", "allow-rule", "commit", "mode"]),
                (
                    "local",
                    &["--local-grant", "l", "--select", "local:1", "act:dispatch"],
                ),
                (
                    "words-not-offered",
                    &["--select", "words:1", "--grant", "w"],
                ),
                ("unknown-id", &["--select", "nope"]),
                ("withheld-act", &["--withhold", "pr", "--select", "act:pr"]),
                (
                    "everything",
                    &[
                        "--select",
                        "act:force-push",
                        "act:pr",
                        "act:ready",
                        "act:dispatch",
                        "issues",
                        "allow-rule",
                        "commit",
                        "driver",
                        "mode",
                    ],
                ),
            ],
        ),
        needs_on(
            "goal-needs-check-reads-the-settings",
            goal_repo(vec![]),
            &[("missing", &["--check"])],
        ),
    ]
}

fn needs_record_and_apply() -> Vec<Scenario> {
    // The python wildcard grants the allow rule on both sides, so the written file reads alike.
    let ready = settings(
        &[
            "Bash(python3 *)",
            "Bash(git add *)",
            "Bash(git commit *)",
            "Workflow(hex-drive)",
        ],
        None,
    );
    let apply = |name: &str, spec: FixtureSpec, ids: &[&str]| {
        let mut rest = vec!["--apply"];
        rest.extend_from_slice(ids);
        writing(
            name,
            spec,
            [on("needs", "apply", &rest), on("needs", "again", &rest)].concat(),
        )
    };
    let existing =
        json!({"env": {"A": "1"}, "permissions": {"allow": ["Bash(ls *)"], "deny": ["Read(x)"]}});
    let refused = |name: &str, step: Step| apply(name, goal_repo(vec![step]), &["commit"]);
    vec![
        writing(
            "goal-needs-record-and-check",
            ci_repo(vec![]),
            vec![
                run(J, "check-first", "needs", &["--check"]),
                run(J, "record-nothing", "needs", &["--record"]),
                run(T, "check-stops", "needs", &["--check"]),
                run(
                    J,
                    "record-select",
                    "needs",
                    &[
                        "--record",
                        "--select",
                        "allow-rule",
                        "ci:.github/workflows/",
                    ],
                ),
                run(J, "check-applied", "needs", &["--check"]),
                run(T, "check-applied", "needs", &["--check"]),
                run(
                    J,
                    "record-refused",
                    "needs",
                    &["--record", "--select", "nope"],
                ),
            ],
        ),
        writing(
            "goal-needs-check-passes-when-granted",
            goal_repo(vec![json_file(LOCAL, &ready)]),
            vec![
                run(J, "check", "needs", &["--check"]),
                run(T, "check", "needs", &["--check"]),
            ],
        ),
        apply(
            "goal-needs-apply-commit-and-driver",
            goal_repo(vec![]),
            &["commit", "driver"],
        ),
        apply(
            "goal-needs-apply-merges-into-the-file",
            goal_repo(vec![json_file(LOCAL, &existing)]),
            &["commit"],
        ),
        apply(
            "goal-needs-apply-unchanged",
            goal_repo(vec![json_file(LOCAL, &ready)]),
            &["allow-rule", "commit", "driver"],
        ),
        apply(
            "goal-needs-apply-not-appliable",
            goal_repo(vec![]),
            &["mode"],
        ),
        apply("goal-needs-apply-unknown-id", goal_repo(vec![]), &["nope"]),
        refused("goal-needs-apply-invalid-json", write(LOCAL, "{")),
        refused("goal-needs-apply-not-an-object", write(LOCAL, "[]")),
        refused(
            "goal-needs-apply-permissions-not-an-object",
            write(LOCAL, "{\"permissions\": 3}"),
        ),
        refused(
            "goal-needs-apply-allow-not-a-list",
            write(LOCAL, "{\"permissions\": {\"allow\": \"x\"}}"),
        ),
        refused(
            "goal-needs-apply-symlink-out-of-the-root",
            symlink(LOCAL, "../../outside.json"),
        ),
        needs_apply_allow_rule(),
    ]
}

// --- needs --apply allow-rule: the declared answer -----------------------------------

const AFTER_APPLY: &str = "adr_0029 C-2904: --apply writes the compiled invocation, which a debug HEX_INVOCATION build does not read back as its allow rule";
const SETTINGS_REL: &str = ".claude/settings.local.json";

/// One item of the `needs` list of a bare repository (no CI, no settings), the way the answer prints it.
struct Item {
    id: &'static str,
    group: &'static str,
    label: &'static str,
    state: &'static str,
    how: &'static str,
    risk: &'static str,
    ask: bool,
    recommended: bool,
    extra: Vec<(&'static str, Value)>,
}

impl Item {
    fn json(&self) -> Value {
        let mut map = serde_json::Map::new();
        for (k, v) in [
            ("id", json!(self.id)),
            ("group", json!(self.group)),
            ("label", json!(self.label)),
            ("state", json!(self.state)),
            ("how", json!(self.how)),
            ("risk", json!(self.risk)),
            ("ask", json!(self.ask)),
            ("recommended", json!(self.recommended)),
        ] {
            map.insert(k.to_owned(), v);
        }
        for (k, v) in &self.extra {
            map.insert((*k).to_owned(), v.clone());
        }
        Value::Object(map)
    }

    fn lines(&self) -> [String; 3] {
        [
            format!(
                "- {} [{}]{}: {}",
                self.id,
                self.state,
                if self.recommended { " recommended" } else { "" },
                self.label
            ),
            format!("    how: {}", self.how),
            format!("    risk: {}", self.risk),
        ]
    }
}

fn act(id: &'static str, label: &'static str, how: &'static str, risk: &'static str) -> Item {
    Item {
        id,
        group: "grants",
        label,
        state: "granted",
        how,
        risk,
        ask: true,
        recommended: true,
        extra: vec![],
    }
}

fn client(
    id: &'static str,
    label: &'static str,
    state: &'static str,
    how: &'static str,
    risk: &'static str,
    rules: &[&str],
    stop: Option<&'static str>,
) -> Item {
    let wanted = !rules.is_empty();
    Item {
        id,
        group: "client",
        label,
        state,
        how,
        risk,
        ask: wanted && state == "missing",
        recommended: wanted,
        extra: vec![("rules", json!(rules)), ("stop", json!(stop))],
    }
}

/// The items of `needs goal.md` on a bare repository, the allow-rule one in `allow` state.
fn bare_items(allow: &'static str) -> (Vec<Item>, Vec<Item>) {
    let grants = vec![
        act(
            "act:force-push",
            "Force-push with lease to the one feature branch.",
            "carried by the paste; withheld with render --withhold force-push",
            "rewrites the remote history of that one branch; the lease refuses a branch that moved",
        ),
        act(
            "act:pr",
            "Create or update the one pull request of that branch.",
            "carried by the paste; withheld with render --withhold pr",
            "publishes the branch for others to see",
        ),
        act(
            "act:ready",
            "Flip that pull request from draft to ready.",
            "carried by the paste; withheld with render --withhold ready",
            "asks reviewers in and starts the ready-only checks",
        ),
        act(
            "act:dispatch",
            "Dispatch the documented release-grade workflows.",
            "carried by the paste; withheld with render --withhold dispatch",
            "spends CI minutes on a deep verification run",
        ),
        Item {
            id: "issues",
            group: "grants",
            label: "Open issues on this repository for deferrals and follow-ups.",
            state: "withheld",
            how: "render --issues (the `issues: on` hint or your words)",
            risk: "creates public issues on this repository",
            ask: true,
            recommended: false,
            extra: vec![],
        },
    ];
    let mut allow_item = client(
        "allow-rule",
        "Run the hex spine script without a prompt.",
        allow,
        "add `Bash(<HEX> *)` to permissions.allow in .claude/settings.local.json",
        "lets the session run this one script; a wildcard before its path would also run a copy in a checked-out PR",
        &["Bash(<HEX> *)"],
        Some("running the hex spine"),
    );
    allow_item.ask = allow == "missing";
    let clients = vec![
        allow_item,
        client(
            "commit",
            "Stage and commit the goal file and each step without a prompt.",
            "missing",
            "add `Bash(git add *)` and `Bash(git commit *)` to permissions.allow in .claude/settings.local.json",
            "lets the session create commits in this repository, on the feature branch the paste names",
            &["Bash(git add *)", "Bash(git commit *)"],
            Some("git add and git commit"),
        ),
        client(
            "driver",
            "Run the hex-drive workflow without a prompt.",
            "missing",
            "add `Workflow(hex-drive)` to permissions.allow in .claude/settings.local.json",
            "lets the session start the shipped driver workflow",
            &["Workflow(hex-drive)"],
            Some("starting Workflow(hex-drive)"),
        ),
        client(
            "mode",
            "Start the session in an unattended permission mode.",
            "unknown",
            "start the client with its unattended mode (Claude Code: --permission-mode, or permissions.defaultMode in a settings file); it cannot be written from here",
            "every tool call outside the allow rules runs without a prompt in that mode",
            &[],
            Some("any tool call outside the allow rules"),
        ),
        client(
            "guard",
            "Keep the loop going with the Stop gate of hex-guard.",
            "unknown",
            "armed: the paste is a bare pointer; otherwise the paste is a /goal line judged on the transcript",
            "the Stop gate blocks the session from ending before `goal check` prints DONE",
            &[],
            None,
        ),
    ];
    (grants, clients)
}

/// What the binary prints for `needs goal.md --apply allow-rule` on the bare repository: the rule is
/// written, and the allow-rule item still reads `missing` because the written rule is the compiled one.
fn after_apply(mode: Mode) -> String {
    let (grants, clients) = bare_items("missing");
    if mode == Mode::Json {
        let items = |list: &[Item]| Value::Array(list.iter().map(Item::json).collect());
        let value = json!({
            "ok": true,
            "command": "goal needs",
            "goal_file": GOAL,
            "apply": {"written": [SETTINGS_REL], "unchanged": [], "rules": ["Bash(<HEX> *)"]},
            "grants": items(&grants),
            "client": items(&clients),
        });
        return value.to_string() + "\n";
    }
    let mut lines = Vec::new();
    for (group, list) in [("grants", &grants), ("client", &clients)] {
        lines.push(format!("{group}:"));
        lines.extend(list.iter().flat_map(Item::lines));
    }
    lines.push(format!("applied: {SETTINGS_REL}"));
    lines.join("\n") + "\n"
}

fn needs_apply_allow_rule() -> Scenario {
    let diverging = |mode| {
        run(
            mode,
            "apply-allow-rule",
            "needs",
            &["--apply", "allow-rule"],
        )
        .diverging(Divergence::exit(0, &after_apply(mode), AFTER_APPLY))
    };
    writing(
        "goal-needs-apply-allow-rule",
        goal_repo(vec![]),
        vec![run(T, "read", "needs", &[]), diverging(J)],
    )
}

fn needs_apply_allow_rule_text() -> Scenario {
    writing(
        "goal-needs-apply-allow-rule-text",
        goal_repo(vec![]),
        vec![
            run(J, "read", "needs", &[]),
            run(T, "apply-allow-rule", "needs", &["--apply", "allow-rule"])
                .diverging(Divergence::exit(0, &after_apply(T), AFTER_APPLY)),
        ],
    )
}

// --- two-way sessions (C-2922) --------------------------------------------------------

/// A session one implementation started is read by the other.
fn two_way(label: &str, started_by: Implementation) -> Vec<Scenario> {
    let setup = |inv: Invocation| inv.as_setup(started_by);
    let wf = ["--unprotect", CI_FILE];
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
        writing(
            &format!("goal-two-way-{label}-needs-answer"),
            ci_repo(vec![]),
            vec![
                setup(run(
                    J,
                    "record",
                    "needs",
                    &["--record", "--select", "ci:.github/workflows/"],
                )),
                run(J, "check", "needs", &["--check"]),
                as_session(run(T, "start", "start", &wf), "s1"),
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
        needs_flags(),
        needs_settings(),
        needs_record_and_apply(),
        vec![needs_apply_allow_rule_text()],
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
        assert!(
            declared
                .iter()
                .all(|d| d.reason_is_valid() && d.reason.contains("adr_0032 C-32"))
        );
    }

    #[test]
    fn every_divergence_cites_the_decision_record() {
        let declared: Vec<_> = all()
            .iter()
            .flat_map(|s| s.invocations.iter().filter_map(|i| i.divergence.clone()))
            .collect();
        let exits = declared
            .iter()
            .filter(|d| matches!(d, Divergence::Exit { .. }))
            .count();
        assert_eq!(exits, 2);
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
                } => Some((pointer, reason)),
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
