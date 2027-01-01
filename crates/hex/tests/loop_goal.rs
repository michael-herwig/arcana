//! Contract tests for `hex goal` in a queue loop: what `goal start` snapshots
//! into the session file, how `goal render` and `goal start` turn the goal
//! file's § Permissions into that snapshot, the decisions line of `goal
//! status`, and the `spend` report of `goal status` and `goal check`.
//!
//! A goal or session without `queue: 1` and without a spend cap keeps the
//! output it had before the queue existed, byte for byte.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;

use common::loopfix::{GOAL, GOAL_SLUG, LoopFix, PLAN, Run, sample_answer, sample_question};
use hex::queue::class::{default_doors, doors_sha};
use hex::queue::fold;
use hex::queue::session::{self, Session};
use hex::queue::types::{Blocks, Class};
use hex::rundir::RunDir;
use hex::ulid;
use serde_json::{Value, json};

/// The session id every fixture session and `goal start` run carries.
const SID: &str = "s-1";

/// A report time long past the 30-minute stale limit.
const LONG_AGO: &str = "2020-01-01T00:00:00Z";

fn body(run: &Run) -> &Value {
    run.json
        .as_ref()
        .unwrap_or_else(|| panic!("stdout is JSON: {:?} (stderr {:?})", run.stdout, run.stderr))
}

fn write(fix: &LoopFix, rel: &str, text: &str) {
    fs::write(fix.root().join(rel), text)
        .unwrap_or_else(|error| panic!("{rel} is written: {error}"));
}

/// Adds `headers` to the goal file and commits it, so `goal start` accepts it.
fn declare(fix: &LoopFix, headers: &[(&str, &str)]) {
    let path = fix.root().join(GOAL);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("the goal reads: {error}"));
    let lines = headers
        .iter()
        .map(|(name, value)| format!("\n{name}: {value}"))
        .collect::<Vec<String>>()
        .concat();
    let changed = text.replacen(
        "\n\n## Definition of done",
        &format!("{lines}\n\n## Definition of done"),
        1,
    );
    assert_ne!(text, changed, "the goal file has a Definition of done");
    write(fix, GOAL, &changed);
    fix.git(&["add", GOAL]);
    fix.git(&["commit", "-q", "-m", "chore: goal headers"]);
}

/// Replaces the project's Preferences block with `yaml`.
fn preferences(fix: &LoopFix, yaml: &str) {
    let text = format!("# hex\n\n## Preferences\n\n```yaml\n{yaml}\n```\n");
    write(fix, ".agents/memory/hex.md", &text);
}

fn start(fix: &LoopFix) -> Run {
    let run = fix.run_json(&["goal", "start", GOAL, "--session", SID]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    run
}

fn started_session(fix: &LoopFix) -> Session {
    session::current(fix.root(), None)
        .unwrap_or_else(|error| panic!("the session reads: {error}"))
        .unwrap_or_else(|| panic!("no live session"))
}

/// The default § Permissions of the goal template, with `allowed` lines added.
fn permissions(allowed: &[&str]) -> String {
    let template = include_str!("../../../hex/hex-init/assets/templates/goal.md");
    let (_, tail) = template
        .split_once("Allowed:\n")
        .unwrap_or_else(|| panic!("the template has a list of permissions"));
    let (default, _) = tail
        .split_once("\n## ")
        .unwrap_or_else(|| panic!("a section follows the permissions"));
    let mut lines: Vec<String> = allowed.iter().map(|line| format!("- {line}")).collect();
    lines.push(default.trim_start().to_owned());
    format!("Allowed:\n\n{}", lines.join("\n"))
}

/// Replaces the goal file's § Permissions with `text` and commits it.
fn permit(fix: &LoopFix, text: &str) {
    let path = fix.root().join(GOAL);
    let goal = fs::read_to_string(&path).unwrap_or_else(|error| panic!("the goal reads: {error}"));
    let head = goal
        .split_once("\n## Permissions")
        .map_or(goal.as_str(), |(head, _)| head);
    write(
        fix,
        GOAL,
        &format!("{}\n\n## Permissions\n\n{text}\n", head.trim_end()),
    );
    fix.git(&["add", GOAL]);
    fix.git(&["commit", "-q", "--allow-empty", "-m", "chore: permissions"]);
}

/// Commits a CI workflow, which every loop protects by default.
fn add_ci(fix: &LoopFix) {
    fs::create_dir_all(fix.root().join(".github/workflows"))
        .unwrap_or_else(|error| panic!("the CI directory is created: {error}"));
    write(fix, ".github/workflows/ci.yml", "on: push\n");
    fix.git(&["add", ".github"]);
    fix.git(&["commit", "-q", "-m", "ci: add"]);
}

fn render(fix: &LoopFix) -> Value {
    let run = fix.run_json(&["goal", "render", GOAL]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    body(&run).clone()
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is text in {value}"))
}

fn status(fix: &LoopFix) -> Run {
    let run = fix.run_json(&["goal", "status", GOAL]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    run
}

fn check(fix: &LoopFix) -> Run {
    fix.run_json(&["goal", "check", GOAL])
}

/// A time `minutes` before now as the stamp a spend file carries.
fn minutes_ago(minutes: i64) -> String {
    jiff::Timestamp::now()
        .checked_sub(jiff::SignedDuration::from_mins(minutes))
        .unwrap_or_else(|error| panic!("the time is in range: {error}"))
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

/// Writes the spend reading of session [`SID`] taken at `at`.
fn write_spend(fix: &LoopFix, five_hour_pct: Option<f64>, cost_usd: Option<f64>, at: &str) {
    let stored = json!({
        "schema_version": 1, "session_id": SID, "cost_usd": cost_usd,
        "five_hour_pct": five_hour_pct, "seven_day_pct": null, "resets_at": null, "at": at,
    });
    RunDir::open(&fix.common_dir(), true)
        .unwrap_or_else(|error| panic!("the run directory opens: {error}"))
        .replace(
            &["spend"],
            &format!("{SID}.json"),
            stored.to_string().as_bytes(),
        )
        .unwrap_or_else(|error| panic!("the spend file is written: {error}"));
}

fn report_text(track: &str, state: &str, live: u32, updated: &str) -> String {
    format!(
        "Track: {track}\nGoal: {GOAL}\nPlan: {PLAN}\nMode: /hex-execute\n\
         Branch: hex/g--{track}\nAgent: a1\nGeneration: 1\nState: {state}\n\
         Width: 2\nWorkers live: {live}\nLast step: none\nNext action: none\nWaiting on: none\n\
         Decisions: none\nUpdated: {updated}\n---\nbody\n"
    )
}

fn track(fix: &LoopFix, id: &str, state: &str, live: u32, updated: &str) {
    fix.write_report(GOAL_SLUG, id, &report_text(id, state, live, updated));
}

/// A record of [`GOAL`] with the class and the expiry of the arguments.
fn record(fix: &LoopFix, class: Class, expires_at: &str, blocks: Blocks) -> String {
    let id = ulid::record_id();
    let mut question = sample_question(&id);
    question.class = class;
    expires_at.clone_into(&mut question.expires_at);
    question.blocks = blocks;
    fix.write_question(&question);
    id
}

/// Replaces the plan with one that has a step per pipeline, so a decision
/// blocking `p/P2.1` withholds that step and its dependent `p/P4.1`.
fn plan_with_steps(fix: &LoopFix) {
    let rows = [
        ("P1", 1, "—", "a/"),
        ("P2", 2, "P1", "b/"),
        ("P3", 2, "P1", "c/"),
        ("P4", 3, "P2, P3", "d/"),
    ];
    let table = rows
        .iter()
        .map(|(id, wave, depends, files)| {
            format!("| {id} | [Covers C-001] | `{files}` | {wave} | {depends} | | pending |\n")
        })
        .collect::<Vec<String>>()
        .concat();
    let steps = rows
        .iter()
        .map(|(id, _, _, files)| format!("- [ ] **Step {id}.1:** work\n  - Files: `{files}`\n"))
        .collect::<Vec<String>>()
        .concat();
    let plan = format!(
        "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: /hex-execute plan.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|----------|-------|----------------|------|------------|-------|--------|\n{table}\n### Pipeline steps\n\n{steps}"
    );
    write(fix, PLAN, &plan);
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "--allow-empty", "-m", "chore: plan"]);
}

#[test]
fn start_writes_the_queue_keys_and_the_snapshots() {
    let fix = LoopFix::new();
    declare(
        &fix,
        &[("Deadline", "2099-01-01"), ("Spend cap", "80% five-hour")],
    );
    let run = start(&fix);
    assert_eq!(body(&run)["session"]["queue"], json!(1));
    let session = started_session(&fix);
    assert!(session.queue_on());
    assert_eq!(session.state.as_deref(), Some("running"));
    assert_eq!(session.session_id.as_deref(), Some(SID));
    assert_eq!(session.goal_file.as_deref(), Some(GOAL));
    assert_eq!(session.deadline.as_deref(), Some("2099-01-01"));
    assert_eq!(session.spend_cap.as_deref(), Some("80% five-hour"));
    let doors = default_doors(&[]);
    assert_eq!(session.doors_sha, Some(doors_sha(&doors)));
    assert_eq!(session.doors, Some(doors));
    assert!(
        fix.common_dir().join("hex/queue").is_dir(),
        "goal start creates the queue directory"
    );
}

#[test]
fn start_creates_a_queue_the_queue_verbs_read() {
    let fix = LoopFix::new();
    start(&fix);
    let run = fix.run_json(&["queue", "list"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    assert_eq!(body(&run)["records"], json!([]));
}

#[test]
fn a_goal_without_headers_snapshots_no_deadline_cap_or_preauthorisation() {
    let fix = LoopFix::new();
    // File content never widens the pre-authorisation.
    declare(&fix, &[("Preauthorised", "project")]);
    start(&fix);
    let session = started_session(&fix);
    assert!(session.queue_on());
    assert_eq!(session.deadline, None);
    assert_eq!(session.spend_cap, None);
    assert_eq!(session.preauthorised, Some(Vec::new()));
}

#[test]
fn the_door_snapshot_ignores_a_later_preferences_edit() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    start(&fix);
    let doors = default_doors(&["api/**".to_owned()]);
    let before = started_session(&fix);
    assert_eq!(before.doors_sha, Some(doors_sha(&doors)));
    assert_eq!(before.doors, Some(doors));

    preferences(&fix, "one-way-doors:\n  - other/**");
    assert_eq!(
        started_session(&fix),
        before,
        "the session file is not rewritten"
    );
    let old = fix.run_json(&["queue", "classify", "--paths", "api/v1/user.json"]);
    assert_eq!(old.code, Some(0), "{}", old.stderr);
    assert_eq!(body(&old)["class"], json!("one_way"));
    assert_eq!(body(&old)["doors_sha"], json!(before.doors_sha));
    let new = fix.run_json(&["queue", "classify", "--paths", "other/x.json"]);
    assert_eq!(body(&new)["class"], json!("two_way"));
}

#[test]
fn start_snapshots_the_permissions_the_render_showed() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    permit(&fix, &permissions(&["`project`: change the API"]));
    let shown = render(&fix);
    let line = text_of(&shown, "permissions");
    assert!(
        line.starts_with("permissions: force-push the goal branch"),
        "{line}"
    );
    assert!(
        line.contains(
            "changed from the default: `project`: change the API (all files of `project`)"
        )
    );
    assert!(line.contains("stops for you: merge, trunk push, release"));

    let run = start(&fix);
    assert_eq!(body(&run)["not_granted"], json!([]));
    assert_eq!(
        started_session(&fix).preauthorised,
        Some(vec!["project".to_owned()])
    );
    assert_eq!(
        body(&run)["session"]["permissions"]["allowed"]
            .as_array()
            .map(Vec::len),
        Some(5)
    );
}

#[test]
fn a_goal_file_with_retired_keys_still_starts_and_they_do_nothing() {
    let fix = LoopFix::new();
    add_ci(&fix);
    let allow = [
        "`dep.lock`: change lockfiles",
        "`ci.config`: change CI without a decision",
        "`.github/workflows/`: change the CI workflows",
    ];
    permit(&fix, &permissions(&allow));
    let shown = render(&fix);
    assert!(
        !text_of(&shown, "permissions").contains("all files of"),
        "{shown}"
    );
    let run = start(&fix);
    assert_eq!(body(&run)["not_granted"], json!([]));
    assert_eq!(body(&run)["session"]["protected"], json!([]));
    assert_eq!(started_session(&fix).preauthorised, Some(Vec::new()));
}

#[test]
fn a_protected_header_fences_ci() {
    let fix = LoopFix::new();
    add_ci(&fix);
    declare(&fix, &[("Protected", ".github/workflows/")]);
    let run = start(&fix);
    assert_eq!(
        body(&run)["session"]["protected"],
        json!([".github/workflows/"])
    );
    let found = fix.run_json(&["queue", "classify", "--paths", ".github/workflows/ci.yml"]);
    assert_eq!(body(&found)["class"], json!("one_way"), "{}", found.stdout);
}

#[test]
fn ordinary_files_need_no_decision_in_a_running_loop() {
    let fix = LoopFix::new();
    add_ci(&fix);
    start(&fix);
    let files = [
        ".github/workflows/ci.yml",
        "Cargo.lock",
        "Taskfile.yml",
        "CLAUDE.md",
        "build.rs",
    ];
    for file in files {
        let found = fix.run_json(&["queue", "classify", "--paths", file]);
        assert_eq!(body(&found)["class"], json!("two_way"), "{file}");
    }
    let edits: Vec<(&str, &str)> = files.iter().map(|file| (*file, "x\n")).collect();
    let branch = fix.branch("hex/edits", &edits);
    let range = format!("main..{branch}");
    let check = fix.run_json(&["queue", "check", "--range", &range]);
    assert_eq!(check.code, Some(0), "{} {}", check.stdout, check.stderr);
    assert_eq!(body(&check)["blocked"], json!(false));
}

#[test]
fn an_edit_after_the_render_grants_nothing() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    permit(&fix, &permissions(&[]));
    render(&fix);
    permit(&fix, &permissions(&["`project`: x", "`issues`: y"]));
    let run = start(&fix);
    assert_eq!(
        body(&run)["not_granted"],
        json!(["`project`: x", "`issues`: y"])
    );
    assert_eq!(started_session(&fix).preauthorised, Some(Vec::new()));

    let text = fix.run(&["goal", "start", GOAL, "--session", SID]);
    assert!(
        text.stdout.contains("not granted, because"),
        "{}",
        text.stdout
    );
}

#[test]
fn a_start_that_no_render_preceded_takes_the_shipped_set_only() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    permit(&fix, &permissions(&["`project`: x"]));
    let run = start(&fix);
    assert_eq!(body(&run)["not_granted"], json!(["`project`: x"]));
    assert_eq!(
        body(&run)["session"]["permissions"]["allowed"]
            .as_array()
            .map(Vec::len),
        Some(4)
    );
    assert_eq!(started_session(&fix).preauthorised, Some(Vec::new()));
}

#[test]
fn a_running_loop_widens_only_through_a_new_paste() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    permit(&fix, &permissions(&["`issues`: x"]));
    render(&fix);
    start(&fix);
    permit(&fix, &permissions(&["`issues`: x", "`project`: y"]));
    let shown = render(&fix);
    assert!(
        text_of(&shown, "paste").contains(&format!("goal start {GOAL} --renew")),
        "{shown}"
    );

    // Printed, not pasted: a resumed session keeps the old snapshot.
    let run = fix.run_json(&["goal", "start", GOAL, "--session", "s-2", "--rebind"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    assert_eq!(body(&run)["not_granted"], json!(["`project`: y"]));
    assert_eq!(started_session(&fix).preauthorised, Some(Vec::new()));

    let run = fix.run_json(&["goal", "start", GOAL, "--session", "s-2", "--renew"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    assert_eq!(
        started_session(&fix).preauthorised,
        Some(vec!["project".to_owned()])
    );
}

#[test]
fn a_print_of_another_goal_file_changes_nothing_here() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - api/**");
    permit(&fix, &permissions(&["`project`: x"]));
    render(&fix);
    let other = ".agents/goals/other.md";
    let text = fs::read_to_string(fix.root().join(GOAL))
        .unwrap_or_else(|error| panic!("the goal reads: {error}"));
    write(&fix, other, &text.replace("`project`", "`issues`"));
    fix.git(&["add", other]);
    fix.git(&["commit", "-q", "-m", "chore: other goal"]);
    let run = fix.run_json(&["goal", "render", other]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let run = start(&fix);
    assert_eq!(body(&run)["not_granted"], json!([]));
    assert_eq!(
        started_session(&fix).preauthorised,
        Some(vec!["project".to_owned()])
    );
}

#[test]
fn a_goal_without_a_permissions_section_allows_local_work_only() {
    let fix = LoopFix::new();
    let shown = render(&fix);
    assert!(
        text_of(&shown, "permissions").starts_with("permissions: local work only"),
        "{shown}"
    );
    let run = start(&fix);
    assert_eq!(body(&run)["session"]["permissions"]["allowed"], json!([]));
}

#[test]
fn render_refuses_a_permission_the_owner_could_misread_and_records_nothing() {
    let fix = LoopFix::new();
    for (line, named) in [
        ("`merge`: merge the pull request", "`merge`"),
        ("push anywhere", "push anywhere"),
        ("`src/`: change src", "`src/`"),
        ("`.github/workflows/ci.yml`: change one file", "ci.yml"),
        ("`pr`: open\u{202e} it", "invisible character"),
    ] {
        permit(&fix, &permissions(&[line]));
        let run = fix.run_json(&["goal", "render", GOAL]);
        assert_eq!(run.code, Some(1), "{line}: {}", run.stdout);
        assert!(
            text_of(body(&run), "error").contains(named),
            "{}",
            run.stdout
        );
        assert_ne!(text_of(body(&run), "fix"), "");
    }
    permit(&fix, "Everything is allowed.");
    let run = fix.run_json(&["goal", "render", GOAL]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert!(!fix.common_dir().join("hex/goal-printed.json").exists());
}

#[test]
fn the_paste_approves_the_permissions_without_listing_them() {
    let fix = LoopFix::new();
    permit(&fix, &permissions(&["`dep.lock`: change lockfiles"]));
    let shown = render(&fix);
    let paste = text_of(&shown, "paste");
    assert!(paste.contains("I approve the permissions that command prints"));
    assert!(!paste.contains("dep.lock"), "{paste}");
    assert!(paste.chars().count() < 1000, "{paste}");
}

#[test]
fn start_without_a_session_id_names_the_session_that_runs_it() {
    let fix = LoopFix::new();
    let run = fix.run_json(&["goal", "start", GOAL]);
    assert_eq!(run.code, Some(1), "{} {}", run.stdout, run.stderr);
    assert!(text_of(body(&run), "error").contains("client session"));
    let hint = text_of(body(&run), "fix");
    assert!(hint.contains("paste the prompt"), "{hint}");
    assert!(!hint.contains("--session"), "{hint}");
}

#[test]
fn start_does_not_ask_for_one_way_doors() {
    let fix = LoopFix::new();
    let run = fix.run(&["goal", "start", GOAL, "--session", SID]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let shown = format!("{}{}", run.stdout, run.stderr);
    assert!(!shown.contains("one-way-doors"), "{shown}");
}

#[test]
fn start_refuses_a_malformed_one_way_doors_key_and_writes_nothing() {
    let fix = LoopFix::new();
    preferences(&fix, "one-way-doors:\n  - '../x'");
    let run = fix.run_json(&["goal", "start", GOAL, "--session", SID]);
    assert_eq!(run.code, Some(1), "{} {}", run.stdout, run.stderr);
    let out = body(&run);
    assert_eq!(out["ok"], json!(false), "{out}");
    assert!(
        out["error"]
            .as_str()
            .is_some_and(|e| e.contains("one-way-doors")),
        "{out}"
    );
    assert!(out["fix"].as_str().is_some_and(|f| !f.is_empty()), "{out}");
    let common = fix.common_dir();
    assert!(!common.join("hex/goal-session.json").exists(), "no session");
    assert!(!common.join("hex/queue").exists(), "no queue directory");
}

#[test]
fn start_refuses_when_the_queue_directory_cannot_be_created() {
    let fix = LoopFix::new();
    let common = fix.common_dir();
    RunDir::open(&common, true).unwrap_or_else(|error| panic!("the run directory opens: {error}"));
    fs::write(common.join("hex/queue"), b"not a directory")
        .unwrap_or_else(|error| panic!("the queue file is written: {error}"));
    let run = fix.run_json(&["goal", "start", GOAL, "--session", SID]);
    assert_eq!(run.code, Some(1), "{} {}", run.stdout, run.stderr);
    let out = body(&run);
    assert_eq!(out["ok"], json!(false), "{out}");
    assert!(
        out["error"]
            .as_str()
            .is_some_and(|e| e.contains("cannot create the queue directory")),
        "{out}"
    );
    assert!(out["fix"].as_str().is_some_and(|f| !f.is_empty()), "{out}");
    assert!(!common.join("hex/goal-session.json").exists(), "no session");
}

#[test]
fn status_without_queue_or_cap_is_unchanged() {
    let fix = LoopFix::new();
    fix.session(&[]);
    // A reading alone turns nothing on.
    write_spend(&fix, Some(99.0), None, &minutes_ago(1));
    let base = fix.git(&["rev-parse", "HEAD"]);
    let session = json!({
        "v": 1, "session_id": SID, "goal_file": GOAL, "state": "running",
        "protected": [], "base": base, "dod_sha": "0".repeat(64),
    });

    let json_run = status(&fix);
    assert_eq!(
        *body(&json_run),
        json!({
            "ok": true, "command": "goal status", "session": session,
            "budget": null, "deadline": null, "deadline_passed": false,
            "spend": "not measured",
        })
    );
    let text = fix.run(&["goal", "status", GOAL]);
    let expected = format!(
        "{{\n  \"v\": 1,\n  \"session_id\": \"{SID}\",\n  \"goal_file\": \"{GOAL}\",\n  \"state\": \"running\",\n  \"protected\": [],\n  \"base\": \"{base}\",\n  \"dod_sha\": \"{}\"\n}}\nbudget: none\ndeadline: none\nspend: not measured by the spine\n",
        "0".repeat(64)
    );
    assert_eq!(text.stdout, expected);
}

#[test]
fn check_without_queue_or_cap_keeps_its_spend_text() {
    let fix = LoopFix::new();
    fix.session(&[]);
    write_spend(&fix, Some(99.0), None, &minutes_ago(1));
    let run = check(&fix);
    assert_eq!(body(&run)["spend"], json!("not measured"));
    let text = fix.run(&["goal", "check", GOAL]);
    assert!(
        text.stdout
            .lines()
            .any(|l| l == "spend: not measured by the spine"),
        "{}",
        text.stdout
    );
}

/// A queue session with a fresh track, two parked tracks, an open
/// two-way record, an open one-way record that blocks a step, an answered
/// record and an overdue record.
fn queue_loop() -> (LoopFix, String) {
    let fix = LoopFix::new();
    plan_with_steps(&fix);
    fix.session(&[("queue", json!(1))]);
    track(&fix, "t1", "running", 3, &fold::now());
    track(&fix, "t2", "parked", 0, &fold::now());
    track(&fix, "t3", "parked", 0, &fold::now());
    track(&fix, "t4", "running", 0, LONG_AGO);
    let far = "2099-01-01T00:00:00Z";
    record(&fix, Class::TwoWay, far, Blocks::default());
    let steps = Blocks {
        steps: vec!["p/P2.1".to_owned()],
        ..Blocks::default()
    };
    let one_way = record(&fix, Class::OneWay, far, steps);
    let answered = record(&fix, Class::TwoWay, far, Blocks::default());
    fix.write_answer(&sample_answer(&answered, "b"));
    record(
        &fix,
        Class::TwoWay,
        "2020-01-01T00:00:00Z",
        Blocks::default(),
    );
    (fix, one_way)
}

#[test]
fn status_with_queue_one_leads_with_the_decisions_line() {
    let (fix, _) = queue_loop();
    let run = fix.run(&["goal", "status", GOAL]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let first = run.stdout.lines().next().unwrap_or_default();
    let head = "decisions: 3 open (1 one-way, 0 typed one-way), 1 due, 1 overdue · steps parked: 2 · tracks: ";
    let tail = " · workers reported live: 3 · spend: not measured";
    let tracks = first
        .strip_prefix(head)
        .and_then(|rest| rest.strip_suffix(tail))
        .unwrap_or_else(|| panic!("the first line is the decisions line: {first:?}"));
    for part in ["1 running", "2 parked", "1 stale"] {
        assert!(tracks.contains(part), "{part} in {tracks:?}");
    }
}

#[test]
fn the_decisions_line_precedes_the_passed_deadline_line() {
    let (fix, _) = queue_loop();
    declare(&fix, &[("Deadline", "2020-01-01")]);
    let run = fix.run(&["goal", "status", GOAL]);
    let lines: Vec<&str> = run.stdout.lines().collect();
    assert!(lines[0].starts_with("decisions: "), "{}", run.stdout);
    assert_eq!(lines[1], "DEADLINE PASSED: 2020-01-01");
}

#[test]
fn status_with_queue_one_adds_the_json_keys() {
    let (fix, one_way) = queue_loop();
    let run = status(&fix);
    let out = body(&run);
    assert_eq!(out["ok"], json!(true));
    assert_eq!(
        out["queue"],
        json!({"open": 3, "one_way": 1, "typed_one_way": 0, "due": 1, "overdue": 1})
    );
    assert_eq!(
        out["parked_steps"],
        json!([
            {"step": "p/P2.1", "decision": one_way},
            {"step": "p/P4.1", "decision": one_way},
        ])
    );
    assert_eq!(
        out["tracks"],
        json!({
            "planning": 0, "running": 1, "waiting": 0, "parked": 2,
            "blocked": 0, "done": 0, "failed": 0, "stale": 1,
        })
    );
    assert_eq!(out["workers_reported"], json!(3));
    assert_eq!(out["spend"]["reading"], json!("not measured"));
    assert_eq!(out["spend"]["reached"], json!(false));
    assert_eq!(out["spend"]["cap"], Value::Null);
    // The keys the goal family already printed stay.
    for key in ["session", "budget", "deadline", "deadline_passed"] {
        assert!(out.get(key).is_some(), "{key} stays");
    }
}

#[test]
fn two_parked_tracks_and_no_ready_step_count_as_parked() {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1))]);
    track(&fix, "t1", "parked", 0, &fold::now());
    track(&fix, "t2", "parked", 0, &fold::now());
    // A record makes the queue directory exist.
    record(
        &fix,
        Class::OneWay,
        "2099-01-01T00:00:00Z",
        Blocks::default(),
    );
    let run = status(&fix);
    let out = body(&run);
    assert_eq!(out["tracks"]["parked"], json!(2));
    assert_eq!(out["tracks"]["running"], json!(0));
    assert_eq!(out["tracks"]["stale"], json!(0));
    assert_eq!(out["workers_reported"], json!(0));
    assert_eq!(out["parked_steps"], json!([]));
}

#[test]
fn a_reading_at_the_cap_is_reached() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "80% five-hour")]);
    fix.session(&[]);
    let at = minutes_ago(1);
    write_spend(&fix, Some(81.0), None, &at);
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["cap"], json!("80% five-hour"));
        assert_eq!(spend["reading"].as_f64(), Some(81.0), "{spend}");
        assert_eq!(spend["reached"], json!(true));
        assert_eq!(spend["at"], json!(at));
    }
}

#[test]
fn a_reading_below_the_cap_is_not_reached() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "80% five-hour")]);
    fix.session(&[]);
    write_spend(&fix, Some(79.0), None, &minutes_ago(1));
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["reading"].as_f64(), Some(79.0), "{spend}");
        assert_eq!(spend["reached"], json!(false));
    }
}

#[test]
fn a_dollar_cap_reads_the_cost() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "5 USD")]);
    fix.session(&[]);
    write_spend(&fix, Some(10.0), Some(5.5), &minutes_ago(1));
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["cap"], json!("5 USD"));
        assert_eq!(spend["reading"].as_f64(), Some(5.5), "{spend}");
        assert_eq!(spend["reached"], json!(true));
    }
}

#[test]
fn a_reading_older_than_fifteen_minutes_is_not_measured() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "80% five-hour")]);
    fix.session(&[]);
    write_spend(&fix, Some(95.0), None, &minutes_ago(20));
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["cap"], json!("80% five-hour"));
        assert_eq!(spend["reading"], json!("not measured"), "{spend}");
        assert_eq!(spend["reached"], json!(false));
    }
}

#[test]
fn a_cap_without_a_reading_is_not_measured() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "80% five-hour")]);
    fix.session(&[]);
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["reading"], json!("not measured"), "{spend}");
        assert_eq!(spend["reached"], json!(false));
    }
}

#[test]
fn a_cap_that_does_not_parse_is_reported_as_unparsed() {
    let fix = LoopFix::new();
    declare(&fix, &[("Spend cap", "plenty")]);
    fix.session(&[]);
    write_spend(&fix, Some(99.0), Some(99.0), &minutes_ago(1));
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["cap"], json!("plenty"));
        assert_eq!(spend["cap_unparsed"], json!(true), "{spend}");
        assert_eq!(spend["reached"], json!(false));
    }
    for verb in ["status", "check"] {
        let text = fix.run(&["goal", verb, GOAL]);
        assert!(
            text.stdout
                .lines()
                .any(|l| l.contains("spend: not measured (cap plenty, unparsed)")),
            "{}",
            text.stdout
        );
    }
}

#[test]
fn a_queue_session_reports_the_cap_it_snapshotted() {
    let fix = LoopFix::new();
    fix.session(&[("queue", json!(1)), ("spend_cap", json!("80% five-hour"))]);
    record(
        &fix,
        Class::TwoWay,
        "2099-01-01T00:00:00Z",
        Blocks::default(),
    );
    write_spend(&fix, Some(81.0), None, &minutes_ago(1));
    for run in [status(&fix), check(&fix)] {
        let spend = &body(&run)["spend"];
        assert_eq!(spend["cap"], json!("80% five-hour"));
        assert_eq!(spend["reached"], json!(true));
    }
}
