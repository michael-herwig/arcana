//! Contract tests for `hex goal` in a queue loop: what `goal start` snapshots
//! into the session file, the door and client items of `goal needs`, the
//! decisions line of `goal status`, and the `spend` report of `goal status`
//! and `goal check`.
//!
//! Grant items of a default door rule carry the id `door:<rule>`, the id a
//! `--select` takes and a recorded answer turns into `preauthorised`. A goal
//! or session without `queue: 1` and without a spend cap keeps the output it
//! had before the queue existed, byte for byte.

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
    session::read(&fix.common_dir()).unwrap_or_else(|error| panic!("the session reads: {error}"))
}

fn needs(fix: &LoopFix, extra: &[&str]) -> Run {
    let mut args = vec!["goal", "needs", GOAL];
    args.extend_from_slice(extra);
    fix.run_json(&args)
}

fn status(fix: &LoopFix) -> Run {
    let run = fix.run_json(&["goal", "status", GOAL]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    run
}

fn check(fix: &LoopFix) -> Run {
    fix.run_json(&["goal", "check", GOAL])
}

/// The grant item `id` of a `goal needs` envelope.
fn grant<'a>(needs: &'a Value, id: &str) -> Option<&'a Value> {
    needs["grants"]
        .as_array()?
        .iter()
        .find(|item| item["id"] == json!(id))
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
    declare(&fix, &[("Preauthorised", "dep.lock")]);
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
fn preauthorised_is_the_rules_of_the_recorded_needs_answer() {
    let fix = LoopFix::new();
    let answered = needs(&fix, &["--select", "door:dep.lock", "--record"]);
    assert_eq!(
        answered.code,
        Some(0),
        "{} {}",
        answered.stdout,
        answered.stderr
    );
    start(&fix);
    assert_eq!(
        started_session(&fix).preauthorised,
        Some(vec!["dep.lock".to_owned()])
    );
}

#[test]
fn a_door_that_is_not_listed_cannot_be_selected() {
    let fix = LoopFix::new();
    let run = needs(&fix, &["--select", "door:no.such.rule", "--record"]);
    assert_ne!(run.code, Some(0), "{}", run.stdout);
}

#[test]
fn start_warns_when_the_project_declares_no_one_way_doors() {
    let fix = LoopFix::new();
    let run = fix.run(&["goal", "start", GOAL, "--session", SID]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let shown = format!("{}{}", run.stdout, run.stderr);
    assert!(shown.contains("one-way-doors"), "{shown}");

    let declared = LoopFix::new();
    preferences(&declared, "one-way-doors:\n  - api/**");
    let run = declared.run(&["goal", "start", GOAL, "--session", SID]);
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
fn needs_lists_one_grant_item_per_default_rule() {
    let fix = LoopFix::new();
    let run = needs(&fix, &[]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let rules = default_doors(&[]);
    let rules = rules.as_array().expect("the default doors are a list");
    assert_ne!(rules.len(), 0);
    for rule in rules {
        let id = format!("door:{}", rule["rule"].as_str().unwrap_or_default());
        let item = grant(body(&run), &id).unwrap_or_else(|| panic!("{id} is listed"));
        assert_eq!(item["group"], json!("grants"), "{id}");
        assert_eq!(item["ask"], json!(true), "{id}");
        assert_ne!(item["state"], json!("granted"), "{id}: the default is none");
        assert_ne!(item["label"], json!(""), "{id}");
    }
}

#[test]
fn needs_names_the_public_interface_globs_or_says_none_declared() {
    let none = LoopFix::new();
    let run = needs(&none, &[]);
    let label = |run: &Run| -> String {
        body(run)["grants"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["label"].as_str())
            .find(|label| label.contains("one-way-doors"))
            .unwrap_or_else(|| panic!("a public-interface item is listed: {}", run.stdout))
            .to_owned()
    };
    assert!(label(&run).contains("none declared"), "{}", label(&run));

    let some = LoopFix::new();
    preferences(&some, "one-way-doors:\n  - api/**");
    let run = needs(&some, &[]);
    let shown = label(&run);
    assert!(shown.contains("api/**"), "{shown}");
    assert!(!shown.contains("none declared"), "{shown}");
}

#[test]
fn needs_lists_the_two_client_items_of_a_three_level_loop() {
    let fix = LoopFix::new();
    let run = needs(&fix, &[]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let client = body(&run)["client"].as_array().expect("client[]");
    for setting in [
        "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH=2",
        "CLAUDE_ASYNC_AGENT_STALL_TIMEOUT_MS=1800000",
    ] {
        assert!(
            client.iter().any(|item| {
                ["label", "how"]
                    .iter()
                    .any(|key| item[*key].as_str().is_some_and(|t| t.contains(setting)))
            }),
            "a client item names {setting}: {}",
            run.stdout
        );
    }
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
