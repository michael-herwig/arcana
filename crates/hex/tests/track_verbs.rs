//! `hex track open|report|list`: the header block and its key order, every
//! legal transition and an illegal one per state, generation fencing, the
//! 30-minute `stale`, a malformed header, and the listing a compacted meta
//! reads.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::path::Path;

use common::loopfix::{GOAL, GOAL_SLUG, LoopFix, PLAN, Run};
use hex::rundir::RunDir;
use hex::track::report::ReadError;
use serde_json::Value;

const KEYS: [&str; 15] = [
    "Track",
    "Goal",
    "Plan",
    "Mode",
    "Branch",
    "Agent",
    "Generation",
    "State",
    "Width",
    "Workers live",
    "Last step",
    "Next action",
    "Waiting on",
    "Decisions",
    "Updated",
];

const STATES: [&str; 7] = [
    "planning", "running", "waiting", "parked", "blocked", "done", "failed",
];

/// An RFC 3339 UTC time `minutes` before now.
fn ago(minutes: i64) -> String {
    let second = jiff::Timestamp::now().as_second() - minutes * 60;
    jiff::Timestamp::from_second(second)
        .unwrap_or_else(|error| panic!("a time in range: {error}"))
        .to_string()
}

/// A well-formed report file of generation `generation` in `state`.
fn report_text(track: &str, state: &str, generation: u32, updated: &str) -> String {
    format!(
        "Track: {track}\nGoal: {GOAL}\nPlan: {PLAN}\nMode: /hex-execute\n\
         Branch: hex/g--{track}\nAgent: a1\nGeneration: {generation}\nState: {state}\n\
         Width: 2\nWorkers live: 0\nLast step: none\nNext action: none\nWaiting on: none\n\
         Decisions: none\nUpdated: {updated}\n---\nbody\n"
    )
}

fn json(run: &Run) -> &Value {
    run.json
        .as_ref()
        .unwrap_or_else(|| panic!("stdout is JSON: {:?} (stderr {:?})", run.stdout, run.stderr))
}

fn open(fix: &LoopFix, track: &str, mode: &str, agent: &str) -> Run {
    fix.run_json(&[
        "track", "open", GOAL_SLUG, track, "--mode", mode, "--plan", PLAN, "--branch", "b",
        "--agent", agent, "--width", "3",
    ])
}

fn report(fix: &LoopFix, track: &str, generation: &str, state: &str, more: &[&str]) -> Run {
    let mut args = vec![
        "track",
        "report",
        GOAL_SLUG,
        track,
        "--generation",
        generation,
        "--state",
        state,
    ];
    args.extend_from_slice(more);
    fix.run_json(&args)
}

fn file_of(fix: &LoopFix, track: &str) -> String {
    let bytes = RunDir::open(&fix.common_dir(), false)
        .unwrap_or_else(|error| panic!("the run directory exists: {error}"))
        .read(&["tracks", GOAL_SLUG], &format!("{track}.md"), 1 << 20)
        .unwrap_or_else(|error| panic!("the report reads: {error}"));
    String::from_utf8(bytes).unwrap_or_else(|error| panic!("UTF-8: {error}"))
}

fn field(text: &str, key: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{key}: ")))
        .unwrap_or_else(|| panic!("{key} is in the header of {text:?}"))
        .to_owned()
}

fn assert_refused(run: &Run, needle: &str) {
    assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
    let value = json(run);
    assert_eq!(value["ok"], false, "{value}");
    let error = value["error"].as_str().unwrap_or_default();
    assert!(error.contains(needle), "{error:?} names {needle:?}");
    assert!(
        value["fix"].as_str().is_some_and(|fix| !fix.is_empty()),
        "{value}"
    );
    let keys: Vec<&String> = value
        .as_object()
        .into_iter()
        .flat_map(|object| object.keys().take(2))
        .collect();
    assert_eq!(keys, ["ok", "command"]);
}

#[test]
fn open_writes_the_header_in_the_fixed_order() {
    let fix = LoopFix::new();
    let run = open(&fix, "T6", "/hex-execute", "a7f3c91e02b4d856");
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let value = json(&run);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "track open");
    assert_eq!(value["track"], "T6");
    assert_eq!(value["generation"], 1);
    let path = value["path"].as_str().expect("path");
    assert!(Path::new(path).ends_with("hex/tracks/g/T6.md"), "{path}");
    let keys: Vec<&String> = value.as_object().expect("object").keys().take(2).collect();
    assert_eq!(keys, ["ok", "command"]);

    let text = file_of(&fix, "T6");
    let lines: Vec<&str> = text.lines().collect();
    let order: Vec<&str> = lines
        .iter()
        .take(15)
        .map(|line| line.split(':').next().expect("a key"))
        .collect();
    assert_eq!(order, KEYS);
    assert_eq!(lines.get(15), Some(&"---"));
    assert_eq!(lines.len(), 16, "no body at open");
    for (key, want) in [
        ("Track", "T6"),
        ("Goal", GOAL),
        ("Plan", PLAN),
        ("Mode", "/hex-execute"),
        ("Branch", "b"),
        ("Agent", "a7f3c91e02b4d856"),
        ("Generation", "1"),
        ("State", "running"),
        ("Width", "3"),
        ("Workers live", "0"),
        ("Last step", "none"),
        ("Next action", "none"),
        ("Waiting on", "none"),
        ("Decisions", "none"),
    ] {
        assert_eq!(field(&text, key), want, "{key}");
    }
    let updated = field(&text, "Updated");
    assert!(updated.ends_with('Z') && updated.len() == 20, "{updated}");
}

#[test]
fn a_planning_mode_track_starts_in_planning() {
    let fix = LoopFix::new();
    assert_eq!(open(&fix, "T1", "/hex-plan", "a").code, Some(0));
    assert_eq!(field(&file_of(&fix, "T1"), "State"), "planning");
}

#[cfg(unix)]
#[test]
fn the_report_file_is_private() {
    use std::os::unix::fs::PermissionsExt;

    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let path = fix.common_dir().join("hex/tracks/g/T1.md");
    let mode = std::fs::metadata(path).expect("stat").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[cfg(unix)]
#[test]
fn a_loose_report_is_refused_with_a_fix_that_names_the_file_not_the_repository() {
    use std::os::unix::fs::PermissionsExt;

    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let path = fix.common_dir().join("hex/tracks/g/T1.md");
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).expect("chmod");
    for run in [
        report(&fix, "T1", "1", "waiting", &[]),
        open(&fix, "T1", "/hex-execute", "b"),
    ] {
        assert_refused(&run, "mode is not 0600");
        let fix_text = json(&run)["fix"].as_str().unwrap_or_default();
        assert!(
            fix_text.contains("regular file you own, mode 600"),
            "{fix_text:?}"
        );
        assert!(!fix_text.contains("--root"), "{fix_text:?}");
    }
}

#[test]
fn a_reopen_adds_one_generation_and_starts_a_clean_report() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "first");
    let body = fix.root().join("body.txt");
    std::fs::write(&body, "old body\n").expect("body");
    let with_body = report(
        &fix,
        "T1",
        "1",
        "waiting",
        &[
            "--workers-live",
            "2",
            "--body-file",
            body.to_str().expect("utf8"),
        ],
    );
    assert_eq!(with_body.code, Some(0), "{}", with_body.stdout);

    let second = open(&fix, "T1", "/hex-execute", "second");
    assert_eq!(second.code, Some(0), "{}{}", second.stdout, second.stderr);
    assert_eq!(json(&second)["generation"], 2);
    let text = file_of(&fix, "T1");
    assert_eq!(field(&text, "Generation"), "2");
    assert_eq!(field(&text, "Agent"), "second");
    assert_eq!(field(&text, "State"), "running");
    assert_eq!(field(&text, "Workers live"), "0");
    assert!(!text.contains("old body"), "the body starts over");

    assert_eq!(open(&fix, "T1", "/hex-execute", "third").code, Some(0));
    assert_eq!(field(&file_of(&fix, "T1"), "Generation"), "3");
}

#[test]
fn a_broken_report_reopens_from_its_generation_line_or_is_refused() {
    let fix = LoopFix::new();
    fix.write_report(
        GOAL_SLUG,
        "T1",
        "Track: T1\nGeneration: 4\nState: nonsense\n---\n",
    );
    let reopened = open(&fix, "T1", "/hex-execute", "a");
    assert_eq!(
        reopened.code,
        Some(0),
        "{}{}",
        reopened.stdout,
        reopened.stderr
    );
    assert_eq!(json(&reopened)["generation"], 5);

    fix.write_report(GOAL_SLUG, "T2", "not a report\n");
    assert_refused(&open(&fix, "T2", "/hex-execute", "a"), "malformed");
}

#[test]
fn every_transition_of_the_table_is_legal_and_every_other_is_refused() {
    fn legal(from: &str, to: &str) -> bool {
        let live = ["planning", "running", "waiting", "parked", "blocked"];
        if from == to {
            return live.contains(&from);
        }
        matches!(
            (from, to),
            ("planning" | "waiting" | "parked" | "blocked", "running")
                | ("running", "waiting")
                | ("running" | "waiting", "parked")
                | ("running" | "blocked", "done")
        ) || (live.contains(&from) && matches!(to, "blocked" | "failed"))
    }

    let fix = LoopFix::new();
    let mut illegal_per_state = [0_usize; 7];
    for (index, from) in STATES.iter().enumerate() {
        for to in STATES {
            let before = report_text("t1", from, 1, &ago(1));
            fix.write_report(GOAL_SLUG, "t1", &before);
            let run = report(&fix, "t1", "1", to, &["--next-action", "meta: go"]);
            if legal(from, to) {
                assert_eq!(
                    run.code,
                    Some(0),
                    "{from} -> {to}: {}{}",
                    run.stdout,
                    run.stderr
                );
                let value = json(&run);
                assert_eq!(value["state"], to);
                assert_eq!(value["generation"], 1);
                assert_eq!(field(&file_of(&fix, "t1"), "State"), to, "{from} -> {to}");
            } else {
                assert_refused(&run, &format!("cannot go from {from} to {to}"));
                assert_eq!(file_of(&fix, "t1"), before, "{from} -> {to} left the file");
                if let Some(count) = illegal_per_state.get_mut(index) {
                    *count += 1;
                }
            }
        }
    }
    assert!(
        illegal_per_state.iter().all(|count| *count >= 1),
        "every state has an illegal target: {illegal_per_state:?}"
    );
}

#[test]
fn a_report_of_an_older_generation_is_refused_and_changes_nothing() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "first");
    open(&fix, "T1", "/hex-execute", "second");
    let before = file_of(&fix, "T1");

    let stale = report(&fix, "T1", "1", "waiting", &["--workers-live", "1"]);
    assert_refused(&stale, "generation 1 is not the current generation 2");
    assert_eq!(file_of(&fix, "T1"), before);

    let ahead = report(&fix, "T1", "3", "waiting", &[]);
    assert_refused(&ahead, "generation 3");
    assert_eq!(file_of(&fix, "T1"), before);

    let current = report(&fix, "T1", "2", "waiting", &["--workers-live", "1"]);
    assert_eq!(
        current.code,
        Some(0),
        "{}{}",
        current.stdout,
        current.stderr
    );
    assert_eq!(field(&file_of(&fix, "T1"), "State"), "waiting");
}

#[test]
fn a_report_updates_the_named_fields_and_keeps_the_rest() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a1");
    let opened = hex::track::parse_header(&file_of(&fix, "T1")).expect("header");
    let run = report(
        &fix,
        "T1",
        "1",
        "waiting",
        &[
            "--workers-live",
            "2",
            "--last-step",
            "p/s-2 committed abc1234",
            "--next-action",
            "merge s-2",
            "--waiting-on",
            "p/s-3 (b8)",
            "--decisions",
            "d1 parked",
        ],
    );
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let text = file_of(&fix, "T1");
    let header = hex::track::parse_header(&text).expect("header");
    assert_eq!(header.state, "waiting");
    assert_eq!(header.workers_live, 2);
    assert_eq!(header.last_step, "p/s-2 committed abc1234");
    assert_eq!(header.next_action, "merge s-2");
    assert_eq!(header.waiting_on, "p/s-3 (b8)");
    assert_eq!(header.decisions, "d1 parked");
    for (key, kept) in [
        ("Mode", &opened.mode),
        ("Plan", &opened.plan),
        ("Branch", &opened.branch),
        ("Agent", &opened.agent),
    ] {
        assert_eq!(&field(&text, key), kept, "{key}");
    }
    assert_eq!(header.width, opened.width);
    assert!(header.updated >= opened.updated);

    let again = report(&fix, "T1", "1", "running", &["--waiting-on", ""]);
    assert_eq!(again.code, Some(0), "{}{}", again.stdout, again.stderr);
    let header = hex::track::parse_header(&file_of(&fix, "T1")).expect("header");
    assert_eq!(header.waiting_on, "none", "an empty value reads none");
    assert_eq!(header.last_step, "p/s-2 committed abc1234", "kept");
    assert_eq!(header.workers_live, 2, "kept");
}

#[test]
fn a_body_file_replaces_the_body_and_a_later_report_keeps_it() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let dir = tempfile::tempdir().expect("tempdir");
    let sixty = dir.path().join("sixty.md");
    std::fs::write(&sixty, "row\n".repeat(60)).expect("write");
    let run = report(
        &fix,
        "T1",
        "1",
        "running",
        &["--body-file", sixty.to_str().expect("utf8")],
    );
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let text = file_of(&fix, "T1");
    assert_eq!(
        text.split_once("---\n").expect("separator").1,
        "row\n".repeat(60)
    );

    let plain = report(&fix, "T1", "1", "running", &["--next-action", "go"]);
    assert_eq!(plain.code, Some(0));
    assert!(file_of(&fix, "T1").ends_with(&"row\n".repeat(60)));
}

#[test]
fn a_body_file_that_is_too_long_or_not_a_file_is_refused() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let before = file_of(&fix, "T1");
    let dir = tempfile::tempdir().expect("tempdir");
    let long = dir.path().join("long.md");
    std::fs::write(&long, "row\n".repeat(61)).expect("write");
    let binary = dir.path().join("binary.md");
    std::fs::write(&binary, [0xff, 0xfe, b'\n']).expect("write");
    let wide = dir.path().join("wide.md");
    std::fs::write(&wide, "x".repeat(90_001)).expect("write");
    let absent = dir.path().join("absent");
    for (path, needle) in [
        (long.as_path(), "61 lines"),
        (wide.as_path(), "larger than 90000 bytes"),
        (binary.as_path(), "not UTF-8"),
        (dir.path(), "not a regular file"),
        (absent.as_path(), "absent"),
    ] {
        let run = report(
            &fix,
            "T1",
            "1",
            "running",
            &["--body-file", path.to_str().expect("utf8")],
        );
        assert_refused(&run, needle);
        assert_eq!(file_of(&fix, "T1"), before);
    }
}

#[test]
fn a_value_that_could_forge_a_header_line_is_refused() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let before = file_of(&fix, "T1");
    let run = report(
        &fix,
        "T1",
        "1",
        "running",
        &["--next-action", "go\nState: done"],
    );
    assert_refused(&run, "line break");
    let long = "x".repeat(2001);
    assert_refused(
        &report(&fix, "T1", "1", "running", &["--decisions", &long]),
        "longer than 2000",
    );
    assert_eq!(file_of(&fix, "T1"), before);
    let bad_open = fix.run_json(&[
        "track", "open", GOAL_SLUG, "T2", "--mode", "m\nx", "--plan", "p", "--branch", "b",
        "--agent", "a", "--width", "1",
    ]);
    assert_refused(&bad_open, "--mode");
}

#[test]
fn an_unknown_track_a_bad_id_and_a_bad_state_exit_one() {
    let fix = LoopFix::new();
    assert_refused(
        &report(&fix, "T9", "1", "running", &[]),
        "no report for track T9",
    );
    open(&fix, "T1", "/hex-execute", "a");
    assert_refused(
        &report(&fix, "T9", "1", "running", &[]),
        "no report for track T9",
    );
    assert_refused(&report(&fix, "T1", "1", "stuck", &[]), "not a track state");
    assert_refused(&open(&fix, "../x", "/hex-execute", "a"), "not an id");
    assert_refused(&report(&fix, "a b", "1", "running", &[]), "not an id");
    let list = fix.run_json(&["track", "list", "no/slash"]);
    assert_refused(&list, "not an id");
}

#[test]
fn a_blocked_report_names_who_must_act() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    let before = file_of(&fix, "T1");
    assert_refused(&report(&fix, "T1", "1", "blocked", &[]), "Next action");
    assert_refused(
        &report(&fix, "T1", "1", "blocked", &["--next-action", "fix it"]),
        "Next action",
    );
    assert_eq!(file_of(&fix, "T1"), before, "a refusal leaves the file");

    let human = report(
        &fix,
        "T1",
        "1",
        "blocked",
        &["--next-action", "human: push"],
    );
    assert_eq!(human.code, Some(0), "{}{}", human.stdout, human.stderr);
    // The kept Next action satisfies a later blocked report.
    let again = report(&fix, "T1", "1", "blocked", &["--workers-live", "0"]);
    assert_eq!(again.code, Some(0), "{}{}", again.stdout, again.stderr);
    let meta = report(
        &fix,
        "T1",
        "1",
        "blocked",
        &["--next-action", "meta: re-plan p-1"],
    );
    assert_eq!(meta.code, Some(0), "{}{}", meta.stdout, meta.stderr);
}

#[test]
fn the_goal_header_is_the_goal_file_of_the_slug() {
    let fix = LoopFix::new();
    open(&fix, "T1", "/hex-execute", "a");
    assert_eq!(field(&file_of(&fix, "T1"), "Goal"), ".agents/goals/g.md");
    let value = json(&fix.run_json(&["track", "list", GOAL_SLUG])).clone();
    assert_eq!(value["tracks"][0]["goal"], ".agents/goals/g.md");
    assert!(fix.common_dir().join("hex/tracks/g/T1.md").is_file());
}

#[test]
fn a_report_over_a_malformed_file_is_refused_and_leaves_it() {
    let fix = LoopFix::new();
    fix.write_report(GOAL_SLUG, "T1", "Track: T1\n---\n");
    assert_refused(&report(&fix, "T1", "1", "running", &[]), "malformed");
    assert_eq!(file_of(&fix, "T1"), "Track: T1\n---\n");
}

#[test]
fn list_shows_waiting_parked_and_done_reports_with_their_states() {
    let fix = LoopFix::new();
    for (track, state) in [("t1", "waiting"), ("t2", "parked"), ("t3", "done")] {
        fix.write_report(GOAL_SLUG, track, &report_text(track, state, 1, &ago(2)));
    }
    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let value = json(&run);
    assert_eq!(value["ok"], true);
    assert_eq!(value["command"], "track list");
    assert_eq!(value["goal"], GOAL_SLUG);
    let tracks = value["tracks"].as_array().expect("tracks");
    let seen: Vec<(&str, &str, bool)> = tracks
        .iter()
        .map(|t| {
            (
                t["track"].as_str().expect("track"),
                t["state"].as_str().expect("state"),
                t["stale"].as_bool().expect("stale"),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("t1", "waiting", false),
            ("t2", "parked", false),
            ("t3", "done", false)
        ]
    );
    let first = tracks.first().expect("one");
    let keys: Vec<&String> = first.as_object().expect("object").keys().collect();
    assert_eq!(
        keys,
        [
            "track",
            "goal",
            "plan",
            "mode",
            "branch",
            "agent",
            "generation",
            "state",
            "width",
            "workers_live",
            "last_step",
            "next_action",
            "waiting_on",
            "decisions",
            "updated",
            "stale"
        ]
    );
    assert_eq!(first["generation"], 1);
    assert_eq!(first["width"], 2);

    let text = fix.run(&["track", "list", GOAL_SLUG]);
    assert_eq!(text.code, Some(0));
    for needle in ["t1  waiting", "t2  parked", "t3  done"] {
        assert!(text.stdout.contains(needle), "{needle} in {}", text.stdout);
    }
}

#[test]
fn stale_is_thirty_minutes_on_a_running_or_waiting_report() {
    let fix = LoopFix::new();
    for (track, state, minutes) in [
        ("t1", "running", 31),
        ("t2", "running", 29),
        ("t3", "waiting", 31),
        ("t4", "waiting", 29),
        ("t5", "parked", 600),
        ("t6", "done", 600),
        ("t7", "blocked", 600),
        ("t8", "failed", 600),
        ("t9", "planning", 600),
    ] {
        fix.write_report(
            GOAL_SLUG,
            track,
            &report_text(track, state, 1, &ago(minutes)),
        );
    }
    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let stale: Vec<(&str, bool)> = json(&run)["tracks"]
        .as_array()
        .expect("tracks")
        .iter()
        .map(|t| {
            (
                t["track"].as_str().expect("track"),
                t["stale"].as_bool().expect("stale"),
            )
        })
        .collect();
    assert_eq!(
        stale,
        [
            ("t1", true),
            ("t2", false),
            ("t3", true),
            ("t4", false),
            ("t5", false),
            ("t6", false),
            ("t7", false),
            ("t8", false),
            ("t9", false)
        ]
    );
    let text = fix.run(&["track", "list", GOAL_SLUG]);
    assert!(
        text.stdout.contains("t1  running (stale)"),
        "{}",
        text.stdout
    );
    assert!(
        !text.stdout.contains("t2  running (stale)"),
        "{}",
        text.stdout
    );
}

#[test]
fn a_malformed_header_exits_one_names_the_track_and_keeps_the_others_listed() {
    let fix = LoopFix::new();
    fix.write_report(GOAL_SLUG, "t1", &report_text("t1", "running", 1, &ago(1)));
    let broken = report_text("t2", "running", 1, &ago(1)).replace("Width: 2", "Width: wide");
    fix.write_report(GOAL_SLUG, "t2", &broken);
    let renamed = report_text("t3", "running", 1, &ago(1)).replace("Track: t3", "Track: other");
    fix.write_report(GOAL_SLUG, "t3", &renamed);
    let long = report_text("t4", "running", 1, &ago(1)) + &"row\n".repeat(61);
    fix.write_report(GOAL_SLUG, "t4", &long);
    let swapped =
        report_text("t5", "running", 1, &ago(1)).replace(&format!("Goal: {GOAL}\nPlan:"), "Plan:");
    fix.write_report(GOAL_SLUG, "t5", &swapped);

    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    assert_refused(
        &run,
        "4 of the reports of goal g are malformed: t2, t3, t4, t5",
    );
    let tracks = json(&run)["tracks"].as_array().expect("tracks");
    assert_eq!(tracks.len(), 5);
    assert_eq!(tracks.first().expect("t1")["state"], "running");
    for item in tracks.iter().skip(1) {
        assert_eq!(item["stale"], true, "{item}");
        assert!(
            item["malformed"]
                .as_str()
                .is_some_and(|why| !why.is_empty())
        );
    }

    let text = fix.run(&["track", "list", GOAL_SLUG]);
    assert_eq!(text.code, Some(1));
    assert!(
        text.stdout.contains("Error: 4 of the reports"),
        "{}",
        text.stdout
    );
    assert!(text.stdout.contains("Fix: "), "{}", text.stdout);
}

#[cfg(unix)]
#[test]
fn a_report_with_a_loose_mode_lists_as_malformed() {
    use std::os::unix::fs::PermissionsExt;

    let fix = LoopFix::new();
    open(&fix, "t1", "/hex-execute", "a");
    let path = fix.common_dir().join("hex/tracks/g/t1.md");
    std::fs::set_permissions(&path, PermissionsExt::from_mode(0o644)).expect("chmod");
    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    assert_refused(&run, "malformed");
    assert!(
        json(&run)["tracks"][0]["malformed"]
            .as_str()
            .is_some_and(|why| why.contains("0600")),
        "{}",
        run.stdout
    );
}

#[test]
fn a_goal_without_reports_lists_none() {
    let fix = LoopFix::new();
    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    assert_eq!(json(&run)["tracks"], Value::Array(Vec::new()));
    let text = fix.run(&["track", "list", GOAL_SLUG]);
    assert_eq!(text.stdout, "no tracks for goal g\n");
}

#[test]
fn reports_of_another_goal_are_not_listed() {
    let fix = LoopFix::new();
    fix.write_report("other", "t1", &report_text("t1", "running", 1, &ago(1)));
    fix.write_report(GOAL_SLUG, "t2", &report_text("t2", "running", 1, &ago(1)));
    let run = fix.run_json(&["track", "list", GOAL_SLUG]);
    let tracks = json(&run)["tracks"].as_array().expect("tracks");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks.first().expect("one")["track"], "t2");
}

#[test]
fn read_all_returns_the_headers_and_names_the_first_malformed_track() {
    let fix = LoopFix::new();
    let common = fix.common_dir();
    let none = hex::track::read_all(&common, GOAL_SLUG).expect("an absent directory holds none");
    assert_eq!(none.len(), 0);
    fix.write_report(GOAL_SLUG, "t2", &report_text("t2", "waiting", 3, &ago(1)));
    fix.write_report(GOAL_SLUG, "t1", &report_text("t1", "done", 1, &ago(1)));
    let headers = hex::track::read_all(&common, GOAL_SLUG).expect("headers");
    let seen: Vec<(&str, &str, u32)> = headers
        .iter()
        .map(|h| (h.track.as_str(), h.state.as_str(), h.generation))
        .collect();
    assert_eq!(seen, [("t1", "done", 1), ("t2", "waiting", 3)]);

    fix.write_report(GOAL_SLUG, "t3", "junk\n");
    match hex::track::read_all(&common, GOAL_SLUG) {
        Err(ReadError::Malformed { track, .. }) => assert_eq!(track, "t3"),
        other => panic!("a malformed report is named: {other:?}"),
    }
    assert!(matches!(
        hex::track::read_all(&common, "a/b"),
        Err(ReadError::Run(_))
    ));
}
