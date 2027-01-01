//! Contract tests for the assumption ledger and the late-answer verbs:
//! stamping and hold sets (`ledger::trailers_for`, `ledger::withheld`), the
//! derived rows of `hex queue ledger`, and `hex queue apply|withdraw`.
//!
//! The fixture builds git history with plain `git commit --trailer` calls, the
//! way `worktree commit` stamps a commit. Loop branches are named `hex/*`;
//! the plan's contract wave carries the feedback command a reversal runs.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fmt::Display;
use std::fs;

use common::loopfix::{GOAL_SLUG, LoopFix, PLAN, Run, sample_event, sample_question};
use common::witnessed::write_witnessed_answer;
use hex::queue::fold;
use hex::queue::ledger;
use hex::queue::store::{self, Stored};
use hex::queue::types::{Blocks, Class, EventKind, State};
use hex::ulid;
use serde_json::{Value, json};

static NULL: Value = Value::Null;

/// The fixture plan: four pipelines (P4 after P2 and P3, both after P1) and a
/// contract wave whose `Check:` command is the feedback of the step `wave`.
/// It has no `Repo` column, so `hex brief` accepts it.
fn plan_text(check: &str) -> String {
    let pipelines = [
        ("P1", 1, "—", "a/"),
        ("P2", 2, "P1", "b/"),
        ("P3", 2, "P1", "c/"),
        ("P4", 3, "P2, P3", "d/"),
    ];
    let rows = pipelines
        .iter()
        .map(|(id, wave, depends, files)| {
            format!("| {id} | [Covers C-001] | `{files}` | {wave} | {depends} | | pending |\n")
        })
        .collect::<Vec<String>>()
        .concat();
    let steps = pipelines
        .iter()
        .map(|(id, _, _, files)| format!("- [ ] **Step {id}.1:** work\n  - Files: `{files}`\n"))
        .collect::<Vec<String>>()
        .concat();
    format!(
        "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: /hex-execute plan.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|----------|-------|----------------|------|------------|-------|--------|\n{rows}\n### Contract wave\n\n- [ ] **Step W1:** stub\n  - Files: `wave.rs`\n\nCheck: `{check}`\n\n### Pipeline steps\n\n{steps}"
    )
}

fn must<T, E: Display>(result: Result<T, E>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("{what}: {error}"))
}

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

/// The sorted strings of a JSON array; empty for anything else.
fn strings(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = value.as_array().map_or_default(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    });
    out.sort();
    out
}

fn sorted(shas: &[&String]) -> Vec<String> {
    let mut out: Vec<String> = shas.iter().map(|sha| (*sha).clone()).collect();
    out.sort();
    out
}

/// Replaces the fixture plan with [`plan_text`] and pushes `main`.
fn use_plan(fix: &LoopFix, check: &str) {
    let path = fix.root().join(PLAN);
    must(fs::write(&path, plan_text(check)), "the plan is written");
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "--allow-empty", "-m", "chore: plan"]);
    fix.push("main");
}

/// Commits `text` to `path` on loop branch `branch` (created from `main` when
/// absent) with `trailers`, returns to `main` and returns the commit.
fn commit_on(fix: &LoopFix, branch: &str, path: &str, text: &str, trailers: &[String]) -> String {
    let known = fix.git(&["branch", "--list", branch]);
    if known.trim().is_empty() {
        fix.git(&["checkout", "-q", "-b", branch, "main"]);
    } else {
        fix.git(&["checkout", "-q", branch]);
    }
    let target = fix.root().join(path);
    if let Some(parent) = target.parent() {
        must(fs::create_dir_all(parent), "the directory is created");
    }
    must(fs::write(&target, text), "the file is written");
    fix.git(&["add", "-A"]);
    let message = format!("work in {path}");
    let mut args = vec!["commit", "-q", "-m", message.as_str()];
    for trailer in trailers {
        args.push("--trailer");
        args.push(trailer);
    }
    fix.git(&args);
    let sha = fix.git(&["rev-parse", "HEAD"]);
    fix.git(&["checkout", "-q", "main"]);
    sha
}

/// Reverts `sha` on `branch` with a new commit and returns to `main`.
fn revert_on(fix: &LoopFix, branch: &str, sha: &str) {
    fix.git(&["checkout", "-q", branch]);
    fix.git(&["revert", "--no-edit", sha]);
    fix.git(&["checkout", "-q", "main"]);
}

fn blocks(steps: &[&str]) -> Blocks {
    Blocks {
        steps: steps.iter().map(|step| (*step).to_owned()).collect(),
        ..Blocks::default()
    }
}

/// Reports a track with live workers on `branch`.
fn live_worker(fix: &LoopFix, track: &str, branch: &str) {
    let open = fix.run_json(&[
        "track",
        "open",
        GOAL_SLUG,
        track,
        "--mode",
        "/hex-execute",
        "--plan",
        PLAN,
        "--branch",
        branch,
        "--agent",
        "a1",
        "--width",
        "1",
    ]);
    assert_eq!(open.code, Some(0), "{}", open.stdout);
    let report = fix.run_json(&[
        "track",
        "report",
        GOAL_SLUG,
        track,
        "--generation",
        "1",
        "--state",
        "running",
        "--workers-live",
        "2",
        "--last-step",
        "P2.1 started",
        "--next-action",
        "finish P2.1",
    ]);
    assert_eq!(report.code, Some(0), "{}", report.stdout);
}

fn release_worker(fix: &LoopFix, track: &str) {
    let report = fix.run_json(&[
        "track",
        "report",
        GOAL_SLUG,
        track,
        "--generation",
        "1",
        "--state",
        "done",
        "--workers-live",
        "0",
    ]);
    assert_eq!(report.code, Some(0), "{}", report.stdout);
}

/// A repository with one decision record on a running goal session.
struct Case {
    fix: LoopFix,
    id: String,
}

impl Case {
    fn new(class: Class, blocks: Blocks) -> Self {
        let fix = LoopFix::new();
        use_plan(&fix, "true");
        fix.session(&[("queue", json!(1))]);
        let mut question = sample_question(&ulid::record_id());
        question.class = class;
        question.blocks = blocks;
        fix.write_question(&question);
        Self {
            fix,
            id: question.id,
        }
    }

    fn two_way(blocks: Blocks) -> Self {
        Self::new(Class::TwoWay, blocks)
    }

    fn head(&self) -> String {
        self.fix.git(&["rev-parse", "HEAD"])
    }

    fn event(&self, kind: EventKind, data: Value) {
        self.fix.append_event(&sample_event(&self.id, kind, data));
    }

    /// The run proceeded on option `a` with commits counted from `base`.
    fn proceed(&self, base: &str) {
        self.event(
            EventKind::Proceeded,
            json!({"option": "a", "base_sha": base}),
        );
    }

    fn park(&self) {
        let base = self.head();
        self.event(EventKind::Parked, json!({"base_sha": base}));
    }

    fn answer(&self, option: &str) {
        write_witnessed_answer(&self.fix, &self.id, option);
    }

    fn freeze(&self) {
        self.event(EventKind::Frozen, json!({"steps": [], "commits": []}));
    }

    /// A commit on `branch` that stamps this record and names the wave step.
    fn trailer_commit(&self, branch: &str, path: &str) -> String {
        commit_on(
            &self.fix,
            branch,
            path,
            "work\n",
            &[
                format!("Hex-Assumes: {}", self.id),
                "Hex-Step: wave".to_owned(),
            ],
        )
    }

    /// `hex queue <verb> <id> <extra...> --json`.
    fn verb(&self, verb: &str, extra: &[&str]) -> Run {
        let mut args = vec!["queue", verb, self.id.as_str()];
        args.extend_from_slice(extra);
        self.fix.run_json(&args)
    }

    fn stored(&self, id: &str) -> Stored {
        let records = must(store::read_all(&self.fix.common_dir()), "the queue reads");
        records
            .into_iter()
            .find(|record| record.question.id == id)
            .unwrap_or_else(|| panic!("record {id} is in the queue"))
    }

    fn state_of(&self, id: &str) -> State {
        let records = must(store::read_all(&self.fix.common_dir()), "the queue reads");
        let views = must(fold::fold_all(&records, &fold::now()), "the queue folds");
        views
            .into_iter()
            .find(|view| view.question.id == id)
            .map_or_else(|| panic!("record {id} is in the queue"), |view| view.state)
    }

    fn state(&self) -> State {
        self.state_of(&self.id)
    }

    fn kinds(&self) -> Vec<EventKind> {
        self.stored(&self.id)
            .events
            .iter()
            .map(|event| event.kind)
            .collect()
    }

    fn event_data(&self, kind: EventKind) -> Option<Value> {
        self.stored(&self.id)
            .events
            .into_iter()
            .find(|event| event.kind == kind)
            .map(|event| event.data)
    }

    /// The records raised because of this one.
    fn children(&self) -> Vec<Stored> {
        must(store::read_all(&self.fix.common_dir()), "the queue reads")
            .into_iter()
            .filter(|record| record.question.caused_by.as_deref() == Some(self.id.as_str()))
            .collect()
    }
}

/// The `Hex-Assumes:` and `Hex-Decided:` lines for `step`, sorted.
fn trailers(case: &Case, step: &str) -> Result<Vec<String>, String> {
    ledger::trailers_for(case.fix.root(), &case.fix.common_dir(), step)
        .map(|mut lines| {
            lines.sort();
            lines
        })
        .map_err(|error| error.to_string())
}

/// `(step, decision)` pairs and track ids the open decisions withhold, sorted.
type Held = (Vec<(String, String)>, Vec<String>);

fn withheld(case: &Case) -> Result<Held, String> {
    let held = ledger::withheld(case.fix.root()).map_err(|error| error.to_string())?;
    let mut steps: Vec<(String, String)> = held
        .steps
        .into_iter()
        .map(|held| (held.step, held.decision))
        .collect();
    steps.sort();
    let mut tracks = held.tracks;
    tracks.sort();
    Ok((steps, tracks))
}

/// A record in state `state`, blocking `p/P2.1`.
fn in_state(state: State) -> Case {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    let base = case.head();
    match state {
        State::Parked => case.park(),
        State::Answered => {
            case.proceed(&base);
            case.answer("b");
        }
        State::Frozen => {
            case.proceed(&base);
            case.answer("b");
            case.freeze();
        }
        State::Applied => {
            case.proceed(&base);
            case.event(EventKind::Applied, json!({"outcome": "confirmed"}));
        }
        _ => case.proceed(&base),
    }
    assert_eq!(case.state(), state, "the fixture reaches the state");
    case
}

#[test]
fn an_assumed_record_stamps_its_step_and_the_descendants() {
    let case = in_state(State::Assumed);
    let line = format!("Hex-Assumes: {}", case.id);
    assert_eq!(trailers(&case, "p/P2.1"), Ok(vec![line.clone()]));
    assert_eq!(trailers(&case, "p/P4.1"), Ok(vec![line]));
    assert_eq!(trailers(&case, "p/P3.1"), Ok(Vec::new()), "a sibling");
    assert_eq!(trailers(&case, "p/P1.1"), Ok(Vec::new()), "an ancestor");
}

#[test]
fn an_applied_record_stamps_hex_decided() {
    let case = in_state(State::Applied);
    assert_eq!(
        trailers(&case, "p/P2.1"),
        Ok(vec![format!("Hex-Decided: {}", case.id)])
    );
    assert_eq!(
        trailers(&case, "p/P4.1"),
        Ok(vec![format!("Hex-Decided: {}", case.id)])
    );
    assert_eq!(trailers(&case, "p/P3.1"), Ok(Vec::new()));
}

#[test]
fn assumed_and_applied_records_stamp_one_line_each() {
    let assumed = in_state(State::Assumed);
    let mut other = sample_question(&ulid::record_id());
    other.blocks = blocks(&["p/P2.1"]);
    assumed.fix.write_question(&other);
    assumed.fix.append_event(&sample_event(
        &other.id,
        EventKind::Proceeded,
        json!({"option": "a", "base_sha": assumed.head()}),
    ));
    assumed.fix.append_event(&sample_event(
        &other.id,
        EventKind::Applied,
        json!({"outcome": "confirmed"}),
    ));
    let mut expected = vec![
        format!("Hex-Assumes: {}", assumed.id),
        format!("Hex-Decided: {}", other.id),
    ];
    expected.sort();
    assert_eq!(trailers(&assumed, "p/P2.1"), Ok(expected));
}

#[test]
fn a_withheld_step_is_an_error_naming_the_record() {
    for state in [State::Parked, State::Answered, State::Frozen] {
        let case = in_state(state);
        for step in ["p/P2.1", "p/P4.1"] {
            let error = trailers(&case, step).expect_err("the step is withheld");
            assert!(
                error.contains(&case.id),
                "{state:?} {step}: the error names the record: {error}"
            );
        }
        assert_eq!(trailers(&case, "p/P3.1"), Ok(Vec::new()), "{state:?}");
    }
}

#[test]
fn withheld_lists_steps_descendants_and_tracks_of_open_decisions() {
    let case = Case::two_way(Blocks {
        tracks: vec!["t1".to_owned()],
        ..blocks(&["p/P2.1"])
    });
    case.park();
    let (steps, tracks) = withheld(&case).expect("the hold sets");
    assert_eq!(
        steps,
        vec![
            ("p/P2.1".to_owned(), case.id.clone()),
            ("p/P4.1".to_owned(), case.id.clone()),
        ]
    );
    assert_eq!(tracks, vec!["t1".to_owned()]);
}

#[test]
fn assumed_and_terminal_records_withhold_nothing() {
    for state in [State::Assumed, State::Applied] {
        let case = in_state(state);
        let held = withheld(&case).expect("the hold sets");
        assert_eq!(held, (Vec::new(), Vec::new()), "{state:?}");
    }
}

#[test]
fn answered_and_frozen_records_withhold_their_steps() {
    for state in [State::Answered, State::Frozen] {
        let case = in_state(state);
        let (steps, _) = withheld(&case).expect("the hold sets");
        let names: Vec<&str> = steps.iter().map(|(step, _)| step.as_str()).collect();
        assert_eq!(names, ["p/P2.1", "p/P4.1"], "{state:?}");
    }
}

#[test]
fn a_trailer_commit_is_a_trailer_row_with_its_branch() {
    let case = Case::two_way(Blocks::default());
    let before = case.trailer_commit("hex/x", "notes/before.txt");
    case.proceed(&before);
    let row = case.trailer_commit("hex/x", "notes/after.txt");
    commit_on(&case.fix, "hex/x", "notes/plain.txt", "plain\n", &[]);
    commit_on(
        &case.fix,
        "hex/x",
        "notes/other.txt",
        "other\n",
        &[format!("Hex-Assumes: {}", ulid::record_id())],
    );
    let run = case.verb("ledger", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let rows = body(&run)["rows"].as_array().expect("rows[]");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["sha"], json!(row));
    assert_eq!(rows[0]["branch"], json!("hex/x"));
    assert_eq!(rows[0]["via"], json!("trailer"));
    assert_eq!(rows[0]["pushed"], json!(false));
    assert_eq!(rows[0]["merged"], json!(false));
}

#[test]
fn a_pushed_branch_marks_its_rows_pushed() {
    let case = Case::two_way(Blocks::default());
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    let run = case.verb("ledger", &[]);
    assert_eq!(
        body(&run)["rows"][0]["pushed"],
        json!(true),
        "{}",
        run.stdout
    );
    assert_eq!(body(&run)["rows"][0]["merged"], json!(false));
}

#[test]
fn unknown_pushed_state_counts_as_pushed() {
    let case = Case::two_way(Blocks::default());
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.git(&["remote", "remove", "origin"]);
    let run = case.verb("ledger", &[]);
    assert_eq!(
        body(&run)["rows"][0]["pushed"],
        json!(true),
        "{}",
        run.stdout
    );
}

#[test]
fn a_commit_reachable_from_the_trunk_is_merged() {
    let case = Case::two_way(Blocks::default());
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.git(&["merge", "-q", "--ff-only", "hex/x"]);
    let run = case.verb("ledger", &[]);
    assert_eq!(
        body(&run)["rows"][0]["merged"],
        json!(true),
        "{}",
        run.stdout
    );
    assert_eq!(body(&run)["rows"][0]["pushed"], json!(false));
}

#[test]
fn a_commit_touching_a_blocked_path_is_a_path_row() {
    let case = Case::two_way(Blocks {
        paths: vec!["src/**".to_owned()],
        ..Blocks::default()
    });
    case.proceed(&case.head());
    let hit = commit_on(&case.fix, "hex/x", "src/view.rs", "fn a() {}\n", &[]);
    commit_on(&case.fix, "hex/x", "docs/view.md", "text\n", &[]);
    let run = case.verb("ledger", &[]);
    let rows = body(&run)["rows"].as_array().expect("rows[]");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["sha"], json!(hit));
    assert_eq!(rows[0]["via"], json!("path"));
    assert_eq!(rows[0]["branch"], json!("hex/x"));
}

#[test]
fn a_symbol_matches_as_an_escaped_literal() {
    let case = Case::two_way(Blocks {
        symbols: vec!["view.render()".to_owned()],
        ..Blocks::default()
    });
    case.proceed(&case.head());
    let hit = commit_on(&case.fix, "hex/x", "lib/a.rs", "view.render();\n", &[]);
    commit_on(&case.fix, "hex/x", "lib/b.rs", "viewXrender();\n", &[]);
    let run = case.verb("ledger", &[]);
    let rows = body(&run)["rows"].as_array().expect("rows[]");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["sha"], json!(hit));
    assert_eq!(rows[0]["via"], json!("symbol"));
}

#[test]
fn a_trailer_commit_that_also_touches_a_path_is_one_trailer_row() {
    let case = Case::two_way(Blocks {
        paths: vec!["src/**".to_owned()],
        ..Blocks::default()
    });
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "src/view.rs");
    let run = case.verb("ledger", &[]);
    let rows = body(&run)["rows"].as_array().expect("rows[]");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["sha"], json!(sha));
    assert_eq!(rows[0]["via"], json!("trailer"));
}

#[test]
fn the_ledger_of_an_unknown_record_is_refused() {
    let case = Case::two_way(Blocks::default());
    let run = case.fix.run_json(&["queue", "ledger", &ulid::record_id()]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(body(&run)["ok"], json!(false));
}

#[test]
fn apply_without_an_answer_is_refused_as_not_due() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(case.state(), State::Assumed);
}

#[test]
fn a_late_yes_confirms_and_leaves_the_commits() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "notes/a.txt");
    case.answer("a");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("applied"));
    assert_eq!(body(&run)["outcome"], json!("confirmed"));
    assert_eq!(case.state(), State::Applied);
    assert_eq!(case.fix.git(&["rev-parse", "hex/x"]), sha);
}

#[test]
fn an_answer_on_a_parked_record_applies_as_chosen() {
    let case = Case::new(Class::OneWay, blocks(&["p/P2.1"]));
    case.park();
    case.answer("a");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("applied"));
    assert_eq!(body(&run)["outcome"], json!("chosen"));
}

/// The commits of a late "no" over every ledger kind.
struct Partition {
    case: Case,
    unpushed: String,
    pushed: String,
    merged: String,
    path: String,
    symbol: String,
}

fn partitioned() -> Partition {
    let case = Case::two_way(Blocks {
        paths: vec!["src/**".to_owned()],
        symbols: vec!["render_view".to_owned()],
        ..blocks(&["p/P2.1"])
    });
    case.proceed(&case.head());
    let unpushed = case.trailer_commit("hex/x", "notes/c1.txt");
    let pushed = case.trailer_commit("hex/y", "notes/c2.txt");
    case.fix.push("hex/y");
    let merged = case.trailer_commit("hex/z", "notes/c3.txt");
    let path = commit_on(&case.fix, "hex/w", "src/view.rs", "fn other() {}\n", &[]);
    let symbol = commit_on(
        &case.fix,
        "hex/v",
        "lib/draw.rs",
        "fn render_view() {}\n",
        &[],
    );
    case.fix.git(&["merge", "-q", "--ff-only", "hex/z"]);
    case.answer("b");
    Partition {
        case,
        unpushed,
        pushed,
        merged,
        path,
        symbol,
    }
}

#[test]
fn a_late_no_freezes_and_partitions_the_ledger() {
    let split = partitioned();
    let case = &split.case;
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("frozen"));
    assert_eq!(strings(&body(&run)["revert"]), vec![split.unpushed.clone()]);
    assert_eq!(
        strings(&body(&run)["escalate"]),
        sorted(&[&split.pushed, &split.merged, &split.path, &split.symbol])
    );
    assert_eq!(case.state(), State::Frozen);
    let frozen = case.event_data(EventKind::Frozen).expect("a frozen event");
    assert!(
        strings(&frozen["steps"]).contains(&"p/P2.1".to_owned()),
        "{frozen}"
    );
}

#[test]
fn an_escalated_child_takes_its_clock_from_the_parents_loop() {
    let split = partitioned();
    let case = &split.case;
    let deadline = |hours| {
        (jiff::Timestamp::now() + jiff::SignedDuration::from_hours(hours))
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
    };
    let (parents, callers) = (deadline(48), deadline(2));
    case.fix
        .session(&[("queue", json!(1)), ("deadline", json!(parents))]);
    // Applied from another live loop, in a linked worktree, with an earlier deadline.
    let tmp = must(tempfile::tempdir(), "a temp dir");
    let other = tmp.path().join("other");
    let text = other.to_str().expect("utf-8");
    case.fix
        .git(&["worktree", "add", "-q", "-b", "topic", text, "main"]);
    let hex = case.fix.common_dir().join("worktrees/other/hex");
    must(fs::create_dir_all(&hex), "the slot directory");
    let session = json!({
        "v": 1, "queue": 1, "state": "running", "session_id": "s-b",
        "goal_file": ".agents/goals/b.md", "protected": [], "deadline": callers,
    });
    must(
        fs::write(hex.join("goal-session.json"), session.to_string()),
        "the other session",
    );
    let run = case
        .fix
        .run_in(&other, &["queue", "apply", &case.id, "--json"]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    let child = &case.children()[0].question;
    assert_eq!(child.expires_at, parents);
}

#[test]
fn escalated_commits_raise_a_one_way_child_that_names_the_parent() {
    let split = partitioned();
    let case = &split.case;
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let children = case.children();
    assert_eq!(children.len(), 1, "{}", run.stdout);
    let child = &children[0];
    assert_eq!(child.question.class, Class::OneWay);
    let keys: Vec<&str> = child
        .question
        .options
        .iter()
        .map(|o| o.key.as_str())
        .collect();
    assert_eq!(keys, ["a", "b"], "revert, keep");
    assert!(
        child
            .question
            .question
            .starts_with("Revert pushed, merged or flagged commits"),
        "{}",
        child.question.question
    );
    for sha in [&split.pushed, &split.merged, &split.path, &split.symbol] {
        assert!(
            child
                .question
                .question
                .contains(sha.get(..7).unwrap_or(sha)),
            "{sha}"
        );
    }
    assert_eq!(body(&run)["escalated_to"], json!(child.question.id));
    assert_eq!(case.state_of(&child.question.id), State::Parked);
    assert_eq!(
        case.event_data(EventKind::Escalated),
        Some(json!({"child": child.question.id}))
    );
}

#[test]
fn a_late_no_on_local_commits_escalates_nothing() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "notes/a.txt");
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(strings(&body(&run)["revert"]), vec![sha]);
    assert!(body(&run)["escalate"].as_array().is_none_or(Vec::is_empty));
    assert!(body(&run).get("escalated_to").is_none_or(Value::is_null));
    assert_eq!(case.children().len(), 0);
    assert!(!case.kinds().contains(&EventKind::Escalated));
}

#[test]
fn a_pushed_commit_kept_by_the_child_ends_as_kept() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(strings(&body(&run)["escalate"]), vec![sha.clone()]);
    let child = case.children().remove(0).question.id;
    write_witnessed_answer(&case.fix, &child, "b");
    let kept = case.fix.run_json(&["queue", "apply", &child]);
    assert_eq!(kept.code, Some(0), "{}", kept.stdout);
    let done = case.verb("apply", &["--done"]);
    assert_eq!(done.code, Some(0), "{}", done.stdout);
    assert_eq!(body(&done)["state"], json!("applied"));
    assert_eq!(body(&done)["outcome"], json!("kept"));
    assert_eq!(case.fix.git(&["rev-parse", "hex/x"]), sha, "not reverted");
}

#[test]
fn a_pushed_commit_the_child_reverts_needs_its_revert_commit() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    let late = case.verb("apply", &[]);
    assert_eq!(late.code, Some(0), "{}", late.stdout);
    let child = case.children().remove(0).question.id;
    write_witnessed_answer(&case.fix, &child, "a");
    let applied = case.fix.run_json(&["queue", "apply", &child]);
    assert_eq!(applied.code, Some(0), "{}", applied.stdout);
    let early = case.verb("apply", &["--done"]);
    assert_eq!(early.code, Some(1), "{}", early.stdout);
    assert!(format!("{}{}", early.stdout, early.stderr).contains(&sha));
    assert_eq!(case.state(), State::Frozen);
    revert_on(&case.fix, "hex/x", &sha);
    let done = case.verb("apply", &["--done"]);
    assert_eq!(done.code, Some(0), "{}", done.stdout);
    assert_eq!(body(&done)["outcome"], json!("reversed"));
}

#[test]
fn apply_refuses_to_drain_while_a_track_worker_is_live() {
    let case = Case::two_way(Blocks {
        tracks: vec!["t1".to_owned()],
        ..blocks(&["p/P2.1"])
    });
    case.proceed(&case.head());
    let sha = case.trailer_commit("hex/x", "notes/a.txt");
    case.answer("b");
    live_worker(&case.fix, "t1", "hex/x");
    let refused = case.verb("apply", &[]);
    assert_eq!(refused.code, Some(1), "{}", refused.stdout);
    assert!(body(&refused)["live_workers"].to_string().contains("t1"));
    assert!(!case.kinds().contains(&EventKind::Applied));
    assert!(!case.kinds().contains(&EventKind::Reverted));
    release_worker(&case.fix, "t1");
    let resumed = case.verb("apply", &[]);
    assert_eq!(resumed.code, Some(0), "{}", resumed.stdout);
    assert_eq!(body(&resumed)["state"], json!("frozen"));
    assert_eq!(strings(&body(&resumed)["revert"]), vec![sha]);
}

/// A frozen record with two local trailer commits, `hex/x` and `hex/y`.
fn frozen_pair(check: &str) -> (Case, String, String) {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    use_plan(&case.fix, check);
    case.proceed(&case.head());
    let first = case.trailer_commit("hex/x", "notes/a.txt");
    let second = case.trailer_commit("hex/y", "notes/b.txt");
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(case.state(), State::Frozen);
    (case, first, second)
}

#[test]
fn apply_on_a_frozen_record_lists_the_remaining_shas() {
    let (case, first, second) = frozen_pair("true");
    let again = case.verb("apply", &[]);
    assert_eq!(again.code, Some(0), "{}", again.stdout);
    assert_eq!(strings(&body(&again)["revert"]), sorted(&[&first, &second]));
    revert_on(&case.fix, "hex/x", &first);
    let rest = case.verb("apply", &[]);
    assert_eq!(rest.code, Some(0), "{}", rest.stdout);
    assert_eq!(body(&rest)["state"], json!("frozen"));
    assert_eq!(strings(&body(&rest)["revert"]), vec![second]);
}

#[test]
fn done_with_an_unreverted_sha_is_refused_and_names_it() {
    let (case, first, second) = frozen_pair("true");
    revert_on(&case.fix, "hex/x", &first);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    let text = format!("{}{}", run.stdout, run.stderr);
    assert!(text.contains(&second), "{text}");
    assert!(!text.contains(&first), "{text}");
    assert_eq!(case.state(), State::Frozen);
}

#[test]
fn done_with_every_revert_and_green_feedback_applies_as_reversed() {
    let (case, first, second) = frozen_pair("true");
    revert_on(&case.fix, "hex/x", &first);
    revert_on(&case.fix, "hex/y", &second);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("applied"));
    assert_eq!(body(&run)["outcome"], json!("reversed"));
    let kinds = case.kinds();
    assert_eq!(
        kinds[kinds.len() - 3..],
        [EventKind::Frozen, EventKind::Reverted, EventKind::Applied][..]
    );
    let reverted = case.event_data(EventKind::Reverted).expect("reverted");
    assert_eq!(
        strings(&reverted["commits"]),
        sorted(&[&first, &second]),
        "{reverted}"
    );
    assert_eq!(
        reverted["revert_commits"].as_array().map(Vec::len),
        Some(2),
        "{reverted}"
    );
}

#[test]
fn a_removed_branch_counts_as_reverted() {
    let (case, first, second) = frozen_pair("true");
    revert_on(&case.fix, "hex/x", &first);
    case.fix.git(&["branch", "-D", "hex/y"]);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(0), "{} {second}", run.stdout);
    assert_eq!(body(&run)["outcome"], json!("reversed"));
}

#[test]
fn red_feedback_keeps_the_record_frozen_and_raises_a_one_way_record() {
    let (case, first, second) = frozen_pair("false");
    revert_on(&case.fix, "hex/x", &first);
    revert_on(&case.fix, "hex/y", &second);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(case.state(), State::Frozen);
    assert!(!case.kinds().contains(&EventKind::Applied));
    let children = case.children();
    assert_eq!(children.len(), 1, "one new record");
    assert_eq!(children[0].question.class, Class::OneWay);
}

#[test]
fn red_feedback_runs_for_a_step_already_merged_into_the_feature_branch() {
    let (case, first, second) = frozen_pair("false");
    revert_on(&case.fix, "hex/x", &first);
    revert_on(&case.fix, "hex/y", &second);
    // The step counts as committed once its trailer is reachable from the feature branch.
    let path = case.fix.root().join(PLAN);
    let text = must(fs::read_to_string(&path), "the plan reads");
    let text = text.replacen(
        "- State: executing\n",
        "- State: executing\n- Feature-branch: hex/feat\n",
        1,
    );
    must(fs::write(&path, text), "the plan is written");
    case.fix
        .git(&["commit", "-q", "-am", "chore: feature branch"]);
    case.fix.git(&["checkout", "-q", "-b", "hex/feat", "main"]);
    for branch in ["hex/x", "hex/y"] {
        case.fix
            .git(&["merge", "-q", "--no-ff", "--no-edit", branch]);
    }
    case.fix.git(&["checkout", "-q", "main"]);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(case.state(), State::Frozen);
    assert!(
        body(&run)
            .get("feedback_skipped")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty),
        "{}",
        run.stdout
    );
}

#[test]
fn withdraw_with_a_ledger_commit_is_refused() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    let run = case.verb("withdraw", &[]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert_eq!(case.state(), State::Assumed);
    assert!(!case.kinds().contains(&EventKind::Withdrawn));
}

#[test]
fn withdraw_with_an_empty_ledger_withdraws() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let run = case.verb("withdraw", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["state"], json!("withdrawn"));
    assert_eq!(case.state(), State::Withdrawn);
}

#[test]
fn withdraw_is_refused_on_answered_and_frozen_records() {
    for state in [State::Answered, State::Frozen] {
        let case = in_state(state);
        let run = case.verb("withdraw", &[]);
        assert_eq!(run.code, Some(1), "{state:?}: {}", run.stdout);
        assert_eq!(case.state(), state);
    }
}

/// Runs `queue add --file` on `input`, written under `scratch` outside the repository.
fn add_input(fix: &LoopFix, scratch: &tempfile::TempDir, input: &Value) -> Run {
    let file = scratch.path().join("q.json");
    must(fs::write(&file, input.to_string()), "the input is written");
    let path = file.to_string_lossy().into_owned();
    fix.run_json(&["queue", "add", "--file", &path])
}

#[test]
fn a_blocked_step_whose_plan_holds_a_manifest_makes_the_record_one_way() {
    let fix = LoopFix::new();
    use_plan(&fix, "true");
    let plan = fix.root().join(PLAN);
    let text = must(fs::read_to_string(&plan), "the plan reads");
    must(
        fs::write(&plan, text.replace("`b/`", "`Cargo.toml`")),
        "the plan is written",
    );
    fix.one_way_doors(&["Cargo.toml"]);
    fix.session(&[("queue", json!(1))]);
    // The queue directory exists once one record has been written.
    fix.write_question(&sample_question(&ulid::record_id()));
    let scratch = must(tempfile::tempdir(), "scratch");
    let mut input = json!({
        "raised_by": "meta",
        "question": "Which way?",
        "options": [
            {"key": "a", "label": "Left", "consequence": "Left wins"},
            {"key": "b", "label": "Right", "consequence": "Right wins"},
        ],
        "recommended": "a",
        "rationale": "Left is cheaper.",
        "blocks": {"paths": ["src/x.rs"]},
    });
    let without = add_input(&fix, &scratch, &input);
    assert_eq!(without.code, Some(0), "{}", without.stdout);
    assert_eq!(body(&without)["class"], json!("two_way"));
    input["blocks"]["steps"] = json!(["p/P2.1"]);
    let run = add_input(&fix, &scratch, &input);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["class"], json!("one_way"), "{}", run.stdout);
    assert!(
        strings(&body(&run)["class_reasons"]).contains(&"project".to_owned()),
        "{}",
        run.stdout
    );
}

#[test]
fn a_past_goal_deadline_bounds_the_child_of_an_escalation() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.fix.session(&[
        ("queue", json!(1)),
        ("deadline", json!("2000-01-01T00:00:00Z")),
    ]);
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let child = case.children().remove(0);
    assert_eq!(child.question.expires_at, "2000-01-01T00:00:00Z");
    let kinds: Vec<EventKind> = child.events.iter().map(|event| event.kind).collect();
    assert_eq!(kinds, [EventKind::Parked], "the first event is written");
}

#[test]
fn the_child_of_an_escalation_keeps_the_goal_branch_and_worktree_of_its_parent() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let parent = case.stored(&case.id).question;
    let child = case.children().remove(0).question;
    assert_eq!(child.goal, parent.goal);
    assert_eq!(child.branch, parent.branch);
    assert_eq!(child.worktree, parent.worktree);
}

#[test]
fn the_child_of_a_loop_that_was_replaced_still_names_its_goal() {
    let case = Case::two_way(Blocks {
        tracks: vec!["t1".to_owned()],
        ..blocks(&["p/P2.1"])
    });
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    live_worker(&case.fix, "t1", "hex/x");
    // The parent's loop is done and another goal runs in its checkout.
    case.fix.session(&[
        ("queue", json!(1)),
        ("goal_file", json!(".agents/goals/b.md")),
        ("deadline", json!("2000-01-01T00:00:00Z")),
    ]);
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(1), "{}{}", run.stdout, run.stderr);
    assert!(
        body(&run)["live_workers"].to_string().contains("t1"),
        "{}",
        run.stdout
    );
    let parent = case.stored(&case.id).question;
    let child = case.children().remove(0).question;
    assert_eq!(child.goal, parent.goal);
    // Not the other loop's deadline.
    assert!(child.expires_at > child.created, "{}", child.expires_at);
}

/// A record whose id `successor` names in `supersedes`.
fn superseded() -> Case {
    let case = in_state(State::Assumed);
    let mut next = sample_question(&ulid::record_id());
    next.supersedes = Some(case.id.clone());
    case.fix.write_question(&next);
    assert_eq!(case.state(), State::Superseded, "the fixture supersedes");
    case
}

fn withdrawn() -> Case {
    let case = in_state(State::Assumed);
    let run = case.verb("withdraw", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    case
}

#[test]
fn apply_on_an_applied_record_is_a_noop_that_exits_zero() {
    let case = in_state(State::Applied);
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert_eq!(body(&run)["noop"], json!(true));
    assert_eq!(body(&run)["outcome"], json!("confirmed"));
    assert_eq!(case.state(), State::Applied);
}

#[test]
fn apply_is_refused_on_withdrawn_and_superseded_records() {
    for (name, case) in [("withdrawn", withdrawn()), ("superseded", superseded())] {
        let run = case.verb("apply", &[]);
        assert_eq!(run.code, Some(1), "{name}: {}", run.stdout);
        assert!(!case.kinds().contains(&EventKind::Applied), "{name}");
    }
}

#[test]
fn apply_done_on_a_record_that_is_not_frozen_is_refused() {
    let case = in_state(State::Answered);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert!(run.stdout.contains("not frozen"), "{}", run.stdout);
    assert_eq!(case.state(), State::Answered);
}

#[test]
fn apply_done_waits_for_a_child_decision_that_is_not_applied_yet() {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    case.trailer_commit("hex/x", "notes/a.txt");
    case.fix.push("hex/x");
    case.answer("b");
    let late = case.verb("apply", &[]);
    assert_eq!(late.code, Some(0), "{}", late.stdout);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(1), "{}", run.stdout);
    assert!(run.stdout.contains("not applied yet"), "{}", run.stdout);
    assert_eq!(case.state(), State::Frozen);
}

/// Reverts the two commits of a frozen pair whose steps are `nope`.
fn frozen_unknown_step() -> Case {
    let case = Case::two_way(blocks(&["p/P2.1"]));
    case.proceed(&case.head());
    let sha = commit_on(
        &case.fix,
        "hex/x",
        "notes/a.txt",
        "work\n",
        &[
            format!("Hex-Assumes: {}", case.id),
            "Hex-Step: nope".to_owned(),
        ],
    );
    case.answer("b");
    let run = case.verb("apply", &[]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    revert_on(&case.fix, "hex/x", &sha);
    case
}

#[test]
fn a_step_without_a_feedback_command_is_listed_as_skipped() {
    let case = frozen_unknown_step();
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    let skipped = &body(&run)["feedback_skipped"];
    assert_eq!(skipped[0]["step"], json!("nope"), "{}", run.stdout);
    assert_eq!(body(&run)["outcome"], json!("reversed"));
}

#[test]
fn text_output_prints_each_skipped_feedback() {
    let case = frozen_unknown_step();
    let run = case.fix.run(&["queue", "apply", &case.id, "--done"]);
    assert_eq!(run.code, Some(0), "{}", run.stdout);
    assert!(
        run.stdout
            .contains("feedback skipped for nope: no feedback command"),
        "{}",
        run.stdout
    );
}

/// A frozen decision that blocks the plans `p` (green feedback) and `q` (red feedback), whose
/// reverted commit finished the step both hold and carries the trailers `plan` adds.
fn two_blocked_plans(plan: &[String]) -> Case {
    let case = Case::two_way(blocks(&["p/P2.1", "q/P2.1"]));
    must(
        fs::write(
            case.fix.root().join(".agents/plans/q.md"),
            plan_text("false"),
        ),
        "the second plan is written",
    );
    case.fix.git(&["add", "-A"]);
    case.fix.git(&["commit", "-q", "-m", "chore: second plan"]);
    case.fix.push("main");
    case.proceed(&case.head());
    let mut trailers = vec![
        format!("Hex-Assumes: {}", case.id),
        "Hex-Step: wave".to_owned(),
    ];
    trailers.extend_from_slice(plan);
    let sha = commit_on(&case.fix, "hex/x", "notes/a.txt", "work\n", &trailers);
    case.answer("b");
    let late = case.verb("apply", &[]);
    assert_eq!(late.code, Some(0), "{}", late.stdout);
    revert_on(&case.fix, "hex/x", &sha);
    case
}

#[test]
fn a_bare_step_in_two_blocked_plans_is_skipped_naming_both() {
    let case = two_blocked_plans(&[]);
    let run = case.verb("apply", &["--done"]);
    assert_eq!(run.code, Some(0), "no feedback ran: {}", run.stdout);
    let why = body(&run)["feedback_skipped"][0]["why"]
        .as_str()
        .unwrap_or_default();
    assert!(why.contains('p') && why.contains('q'), "{why}");
    assert_eq!(body(&run)["feedback_skipped"][0]["step"], json!("wave"));
}

#[test]
fn a_step_whose_commit_names_its_plan_runs_that_plans_feedback() {
    for (plan, code) in [("p", 0), ("q", 1)] {
        let case = two_blocked_plans(&[format!("Hex-Plan: .agents/plans/{plan}.md")]);
        let run = case.verb("apply", &["--done"]);
        assert_eq!(run.code, Some(code), "{plan}: {}", run.stdout);
        assert!(
            !run.stdout.contains("more than one"),
            "{plan}: {}",
            run.stdout
        );
    }
}

#[test]
fn withdraw_is_idempotent_on_withdrawn_and_refused_on_applied_and_superseded() {
    let again = withdrawn().verb("withdraw", &[]);
    assert_eq!(again.code, Some(0), "{}", again.stdout);
    assert_eq!(body(&again)["noop"], json!(true));
    for (name, case) in [
        ("applied", in_state(State::Applied)),
        ("superseded", superseded()),
    ] {
        let run = case.verb("withdraw", &[]);
        assert_eq!(run.code, Some(1), "{name}: {}", run.stdout);
        assert!(!case.kinds().contains(&EventKind::Withdrawn), "{name}");
    }
}
