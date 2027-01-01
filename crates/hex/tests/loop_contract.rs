//! Contract tests for the goal-loop CLI surface: `hex queue`, `hex track` and
//! `hex statusline` are registered, list themselves in `--help`, refuse an
//! invalid argv with exit 2 and an empty stdout, and, until their logic
//! lands, refuse with the not-implemented line. The last tests pin the
//! fixtures in `common::loopfix` the later loop tests build on.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use common::loopfix::{
    GOAL, GOAL_SLUG, LoopFix, PLAN, sample_answer, sample_event, sample_question,
};
use hex::queue::session;
use hex::queue::types::{Answer, Event, EventKind, MAX_RECORD_BYTES, Question};
use hex::rundir::RunDir;
use hex::ulid;
use serde_json::json;

/// Every new verb with the smallest argv that parses.
const VERBS: &[(&str, &[&str])] = &[
    ("queue add", &["queue", "add", "--file", "q.json"]),
    ("queue list", &["queue", "list"]),
    ("queue show", &["queue", "show", "dX"]),
    ("queue classify", &["queue", "classify", "--paths", "a"]),
    ("queue proceed", &["queue", "proceed", "dX"]),
    ("queue park", &["queue", "park", "dX"]),
    (
        "queue answer",
        &["queue", "answer", "dX", "--option", "a", "--quote", "q"],
    ),
    ("queue apply", &["queue", "apply", "dX"]),
    ("queue withdraw", &["queue", "withdraw", "dX"]),
    ("queue check", &["queue", "check", "--range", "a..b"]),
    ("queue ledger", &["queue", "ledger"]),
    (
        "track open",
        &[
            "track", "open", "g", "t", "--mode", "m", "--plan", "p", "--branch", "b", "--agent",
            "a", "--width", "1",
        ],
    ),
    (
        "track report",
        &[
            "track",
            "report",
            "g",
            "t",
            "--generation",
            "1",
            "--state",
            "running",
        ],
    ),
    ("track list", &["track", "list", "g"]),
    ("statusline", &["statusline"]),
];

/// The first word of every line of a help screen.
fn listed(help: &str) -> Vec<&str> {
    help.lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

/// A verb name split into its command word and its subcommand.
fn words(name: &str) -> (&str, Option<&str>) {
    match name.split_once(' ') {
        Some((verb, sub)) => (verb, Some(sub)),
        None => (name, None),
    }
}

#[test]
fn every_new_verb_is_listed_in_its_help() {
    let fix = LoopFix::new();
    let top = fix.run(&["--help"]);
    assert_eq!(top.code, Some(0), "{}", top.stderr);
    for (name, _) in VERBS {
        let (verb, sub) = words(name);
        assert!(
            listed(&top.stdout).contains(&verb),
            "`hex --help` lists `{verb}`:\n{}",
            top.stdout
        );
        if let Some(sub) = sub {
            let help = fix.run(&[verb, "--help"]);
            assert_eq!(help.code, Some(0), "{verb}: {}", help.stderr);
            assert!(
                listed(&help.stdout).contains(&sub),
                "`hex {verb} --help` lists `{sub}`:\n{}",
                help.stdout
            );
        }
    }
}

#[test]
fn an_invalid_argv_exits_two_with_empty_stdout_for_every_new_verb() {
    let fix = LoopFix::new();
    for (name, _) in VERBS {
        let (verb, sub) = words(name);
        let argv: Vec<&str> = [Some(verb), sub, Some("--no-such-flag")]
            .into_iter()
            .flatten()
            .collect();
        let run = fix.run(&argv);
        assert_eq!(run.code, Some(2), "{name}: {}", run.stderr);
        assert_eq!(run.stdout, "", "{name}");
        assert!(!run.stderr.is_empty(), "{name} says why on stderr");
    }
}

#[test]
fn no_new_verb_answers_with_the_not_implemented_refusal() {
    let fix = LoopFix::new();
    for (name, argv) in VERBS {
        let run = fix.run(argv);
        assert!(
            !run.stderr.contains("is not implemented yet"),
            "{name}: {}",
            run.stderr
        );
    }
}

#[test]
fn the_fixture_has_a_hex_project_a_goal_a_plan_and_a_pushed_origin() {
    let fix = LoopFix::new();
    for rel in [".agents/memory/hex.md", GOAL, PLAN] {
        assert!(fix.root().join(rel).is_file(), "{rel} exists");
    }
    let plan = std::fs::read_to_string(fix.root().join(PLAN)).expect("the plan reads");
    for pipeline in ["P1", "P2", "P3", "P4"] {
        assert!(plan.contains(pipeline), "the plan has {pipeline}");
    }
    assert_ne!(fix.git(&["remote", "get-url", "origin"]), "");
    let head = fix.git(&["rev-parse", "main"]);
    assert_eq!(
        fix.git(&["ls-remote", "origin", "refs/heads/main"]),
        format!("{head}\trefs/heads/main")
    );
}

#[test]
fn a_session_with_queue_one_reads_back_with_every_queue_key() {
    let fix = LoopFix::new();
    fix.session(&[
        ("queue", json!(1)),
        ("doors", json!({"rules": []})),
        ("doors_sha", json!("f".repeat(64))),
        ("preauthorised", json!(["r1"])),
        ("deadline", json!("2026-12-31")),
        ("spend_cap", json!("5 USD")),
    ]);
    let read = session::current(fix.root(), None)
        .expect("the session reads")
        .expect("a live session");
    assert!(read.queue_on());
    assert_eq!(read.doors, Some(json!({"rules": []})));
    assert_eq!(read.doors_sha, Some("f".repeat(64)));
    assert_eq!(read.preauthorised, Some(vec!["r1".to_owned()]));
    assert_eq!(read.deadline.as_deref(), Some("2026-12-31"));
    assert_eq!(read.spend_cap.as_deref(), Some("5 USD"));
    assert_eq!(read.state.as_deref(), Some("running"));
    assert_eq!(read.goal_file.as_deref(), Some(GOAL));
}

#[test]
fn a_session_without_queue_reads_back_with_no_queue_keys() {
    let fix = LoopFix::new();
    fix.session(&[]);
    let read = session::current(fix.root(), None)
        .expect("the session reads")
        .expect("a live session");
    assert!(!read.queue_on());
    assert_eq!(read.queue, None);
    assert_eq!(read.doors_sha, None);
    assert_eq!(read.state.as_deref(), Some("running"));
}

#[test]
fn raw_records_read_back_through_the_run_dir_at_mode_0600() {
    let fix = LoopFix::new();
    let id = ulid::record_id();
    let question = sample_question(&id);
    fix.write_question(&question);
    let first = fix.append_event(&sample_event(
        &id,
        EventKind::Parked,
        json!({"base_sha": "a".repeat(40)}),
    ));
    let second = fix.append_event(&sample_event(&id, EventKind::Withdrawn, json!({})));
    let answer = sample_answer(&id, "b");
    fix.write_answer(&answer);

    let dir = RunDir::open(&fix.common_dir(), false).expect("the run dir opens");
    let record = &["queue", id.as_str()];
    let bytes = dir
        .read(record, "question.json", MAX_RECORD_BYTES)
        .expect("the question reads at mode 0600");
    assert_eq!(Question::decode(&bytes), Ok(question));
    let bytes = dir
        .read(record, "answer.json", MAX_RECORD_BYTES)
        .expect("the answer reads at mode 0600");
    assert_eq!(Answer::decode(&bytes), Ok(answer));
    assert_eq!(
        dir.list(&["queue", id.as_str(), "events"])
            .expect("the events list"),
        [format!("{first}.json"), format!("{second}.json")]
    );
    let bytes = dir
        .read(
            &["queue", id.as_str(), "events"],
            &format!("{first}.json"),
            MAX_RECORD_BYTES,
        )
        .expect("the event reads at mode 0600");
    assert_eq!(Event::decode(&bytes).map(|e| e.kind), Ok(EventKind::Parked));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let path = fix
            .common_dir()
            .join("hex/queue")
            .join(&id)
            .join("question.json");
        let mode = std::fs::metadata(&path).expect("the file exists").mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_raw_track_report_lands_under_the_goal_slug() {
    let fix = LoopFix::new();
    fix.write_report(GOAL_SLUG, "t1", "Track: t1\n---\nbody\n");
    let dir = RunDir::open(&fix.common_dir(), false).expect("the run dir opens");
    let bytes = dir
        .read(&["tracks", GOAL_SLUG], "t1.md", 4096)
        .expect("the report reads at mode 0600");
    assert_eq!(bytes, b"Track: t1\n---\nbody\n");
}

#[test]
fn a_track_branch_holds_one_commit_ahead_of_main_and_pushes_to_origin() {
    let fix = LoopFix::new();
    let main = fix.git(&["rev-parse", "main"]);
    let sha = fix.branch("track/t1", &[("src/t1.txt", "x\n")]);
    assert_ne!(sha, main);
    assert_eq!(fix.git(&["rev-parse", "track/t1"]), sha);
    assert_eq!(fix.git(&["rev-parse", "track/t1~1"]), main);
    assert_eq!(fix.git(&["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    fix.push("track/t1");
    assert_eq!(
        fix.git(&["ls-remote", "origin", "refs/heads/track/t1"]),
        format!("{sha}\trefs/heads/track/t1")
    );
}

#[test]
fn run_json_parses_stdout_and_keeps_stderr_apart() {
    let fix = LoopFix::new();
    let run = fix.run_json(&["version"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert_eq!(
        run.json.as_ref().and_then(|v| v.get("ok")),
        Some(&json!(true))
    );
    assert_eq!(run.stderr, "");
}
