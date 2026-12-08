//! Contract tests for the goal-loop changes to `hex next`, `hex brief` and
//! `hex width`: steps a decision withholds, `--share`, and the `Decided:` and
//! `Stale:` lines of a released brief.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;

use common::loopfix::{LoopFix, PLAN, Run, sample_answer, sample_event, sample_question};
use hex::queue::types::{Blocks, Class, EventKind};
use hex::ulid;
use hex_testkit::scenarios::verbs::common::PipelineRow;
use serde_json::{Value, json};

static NULL: Value = Value::Null;

fn body(run: &Run) -> &Value {
    run.json.as_ref().unwrap_or(&NULL)
}

fn blocking(steps: &[&str], paths: &[&str]) -> Blocks {
    Blocks {
        steps: steps.iter().map(|s| (*s).to_owned()).collect(),
        paths: paths.iter().map(|p| (*p).to_owned()).collect(),
        ..Blocks::default()
    }
}

/// Raises a parked `one_way` record that replaces `supersedes`; returns its id.
fn raise_parked(fix: &LoopFix, blocks: Blocks, supersedes: Option<&str>) -> String {
    let mut question = sample_question(&ulid::record_id());
    question.class = Class::OneWay;
    question.class_reasons = vec!["dep.manifest".to_owned()];
    question.blocks = blocks;
    question.supersedes = supersedes.map(str::to_owned);
    fix.write_question(&question);
    let base = fix.git(&["rev-parse", "HEAD"]);
    fix.append_event(&sample_event(
        &question.id,
        EventKind::Parked,
        json!({"base_sha": base}),
    ));
    question.id
}

/// Raises a record that was answered `option` and applied, parked at `base`.
fn raise_applied(fix: &LoopFix, blocks: Blocks, option: &str, base: &str) -> String {
    let mut question = sample_question(&ulid::record_id());
    question.blocks = blocks;
    fix.write_question(&question);
    fix.append_event(&sample_event(
        &question.id,
        EventKind::Parked,
        json!({"base_sha": base}),
    ));
    fix.write_answer(&sample_answer(&question.id, option));
    fix.append_event(&sample_event(
        &question.id,
        EventKind::Applied,
        json!({"outcome": "chosen"}),
    ));
    question.id
}

fn ids(value: &Value, key: &str) -> Vec<String> {
    value["batch"].as_array().map_or_default(|batch| {
        batch
            .iter()
            .filter_map(|item| item[key].as_str())
            .map(str::to_owned)
            .collect()
    })
}

fn four_ready() -> LoopFix {
    LoopFix::with_rows(&[
        PipelineRow::new("P1", "a/"),
        PipelineRow::new("P2", "b/"),
        PipelineRow::new("P3", "c/"),
        PipelineRow::new("P4", "d/"),
    ])
}

#[test]
fn a_parked_step_is_listed_and_an_independent_step_stays_ready() {
    let fix = LoopFix::new();
    let id = raise_parked(&fix, blocking(&["p/P2.1"], &["Cargo.toml"]), None);
    let run = fix.run_json(&["next", PLAN]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let res = body(&run);
    assert_eq!(ids(res, "id"), ["P3.1"], "{res}");
    assert_eq!(
        res["parked"],
        json!([
            {"step": "p/P2.1", "decision": id},
            {"step": "p/P4.1", "decision": id},
        ])
    );
    let text = fix.run(&["next", PLAN]);
    assert!(
        text.stdout
            .contains(&format!("parked: p/P2.1 (decision {id})")),
        "{}",
        text.stdout
    );
}

/// A record that names the plan by its file stem (`plan_t1`) instead of its
/// slug (`plan-t1`) still parks the step and what depends on it.
#[test]
fn a_parked_step_named_by_the_plan_file_stem_is_withheld() {
    let fix = LoopFix::new();
    let stem = ".agents/plans/plan_t1.md";
    fs::rename(fix.root().join(PLAN), fix.root().join(stem)).expect("the plan is renamed");
    let id = raise_parked(&fix, blocking(&["plan_t1/P2.1"], &[]), None);
    let run = fix.run_json(&["next", stem]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let res = body(&run);
    assert_eq!(ids(res, "id"), ["P3.1"], "{res}");
    assert_eq!(
        res["parked"],
        json!([
            {"step": "plan-t1/P2.1", "decision": id},
            {"step": "plan-t1/P4.1", "decision": id},
        ])
    );
}

#[test]
fn a_superseding_record_keeps_the_step_withheld() {
    let fix = LoopFix::new();
    let old = raise_parked(&fix, blocking(&["p/P2.1"], &[]), None);
    let new = raise_parked(&fix, blocking(&[], &[]), Some(&old));
    let run = fix.run_json(&["next", PLAN]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let res = body(&run);
    assert_eq!(ids(res, "id"), ["P3.1"], "{res}");
    assert_eq!(res["parked"][0], json!({"step": "p/P2.1", "decision": new}));
}

#[test]
fn an_applied_record_withholds_nothing_and_adds_no_parked_key() {
    let fix = LoopFix::new();
    let base = fix.git(&["rev-parse", "HEAD"]);
    // The batch is cut to the host's width, so compare with the batch before the record.
    let before = fix.run_json(&["next", PLAN]);
    raise_applied(&fix, blocking(&["p/P2.1"], &[]), "b", &base);
    let run = fix.run_json(&["next", PLAN]);
    let res = body(&run);
    assert_eq!(ids(res, "id"), ids(body(&before), "id"), "{res}");
    assert!(ids(res, "id").contains(&"P2.1".to_owned()), "{res}");
    assert!(res.get("parked").is_none(), "{res}");
}

#[test]
fn the_driver_args_drop_withheld_steps() {
    let fix = LoopFix::new();
    let id = raise_parked(&fix, blocking(&["p/P2.1"], &[]), None);
    let run = fix.run_json(&["next", PLAN, "--driver"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let res = body(&run);
    let chains: Vec<&str> = res["chains"]
        .as_array()
        .map_or_default(|c| c.iter().filter_map(|c| c["id"].as_str()).collect());
    assert_eq!(chains, ["P3"], "{res}");
    assert!(res["briefs"].get("P2.1").is_none(), "{res}");
    assert_eq!(res["parked"][0]["decision"], json!(id));
}

#[test]
fn share_cuts_the_batch_to_the_share() {
    let fix = four_ready();
    let plain = fix.run_json(&["next", PLAN]);
    let all = ids(body(&plain), "id").len();
    let shared = fix.run_json(&["next", PLAN, "--share", "2"]);
    assert_eq!(shared.code, Some(0), "{}", shared.stderr);
    let res = body(&shared);
    assert_eq!(ids(res, "id").len(), all.min(2), "{res}");
    assert!(res["width"]["width"].as_u64() <= Some(2), "{res}");
    assert!(res["width"]["bounds"]["share"] == json!(2), "{res}");
}

#[test]
fn width_takes_a_share_and_never_exceeds_it() {
    let fix = LoopFix::new();
    let run = fix.run_json(&["width", "--kind", "free", "--items", "4", "--share", "2"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let res = body(&run);
    assert_eq!(res["width"], json!(2));
    assert_eq!(res["bounds"]["share"], json!(2));
    assert_eq!(res["bound_by"], json!(["share"]));
    let roomy = fix.run_json(&["width", "--kind", "free", "--items", "1", "--share", "9"]);
    assert_eq!(body(&roomy)["width"], json!(1));
}

#[test]
fn a_zero_share_exits_two_with_empty_stdout() {
    let fix = LoopFix::new();
    for argv in [
        &["next", PLAN, "--share", "0"][..],
        &["next", PLAN, "--driver", "--share", "0"],
        &["width", "--kind", "free", "--items", "4", "--share", "0"],
    ] {
        let run = fix.run(argv);
        assert_eq!(run.code, Some(2), "{argv:?}: {}", run.stderr);
        assert_eq!(run.stdout, "", "{argv:?}");
    }
}

/// A repository whose plan has one pipeline and no `Repo` column, so that
/// `hex brief` prepares a worktree for it.
fn single_pipeline() -> LoopFix {
    let fix = LoopFix::new();
    let plan = "# Plan\n\n## Status\n\n- State: executing\n- Tier: high\n- Next: /hex-execute plan.md\n- Updated: 2026-12-01\n\n## Pipelines\n\n| Pipeline | Scope | Expected Files | Wave | Depends on | Marks | Status |\n|----------|-------|----------------|------|------------|-------|--------|\n| P1 | [Covers C-001] | `a/` | 1 | — | | pending |\n\n### Pipeline steps\n\n- [ ] **Step P1.1:** work\n  - Files: `a/`\n";
    fs::write(fix.root().join(PLAN), plan)
        .unwrap_or_else(|error| panic!("the plan is written: {error}"));
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "-m", "chore: plan"]);
    fix
}

/// The text of `hex brief` for `P1.1`, after `data/a.txt` changed on `main`.
fn brief_after_data_change(paths: &[&str]) -> (String, String, Run) {
    let fix = single_pipeline();
    let base = fix.git(&["rev-parse", "HEAD"]);
    let id = raise_applied(&fix, blocking(&["p/P1.1"], paths), "b", &base);
    let target = fix.root().join("data/a.txt");
    fs::create_dir_all(target.parent().unwrap_or(fix.root()))
        .unwrap_or_else(|error| panic!("the directory is created: {error}"));
    fs::write(&target, "changed\n").unwrap_or_else(|error| panic!("the file is written: {error}"));
    fix.git(&["add", "-A"]);
    fix.git(&["commit", "-q", "-m", "chore: change data"]);
    let run = fix.run_json(&["brief", PLAN, "P1.1"]);
    let text = body(&run)["text"].as_str().unwrap_or("").to_owned();
    (id, text, run)
}

#[test]
fn a_released_brief_names_the_decision_and_the_paths_that_changed() {
    let (id, text, run) = brief_after_data_change(&["data/*.txt", "docs/*.md"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    assert!(
        text.lines().any(|l| l == format!("Decided: {id} → b")),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l == format!("Stale: {id} — re-read data/a.txt")),
        "{text}"
    );
    assert_eq!(body(&run)["decided"][0]["option"], json!("b"));
    assert_eq!(body(&run)["stale"][0]["paths"], json!(["data/a.txt"]));
}

#[test]
fn a_brief_is_not_stale_when_the_blocked_paths_did_not_change() {
    let (id, text, _) = brief_after_data_change(&["docs/*.md"]);
    assert!(
        text.lines().any(|l| l == format!("Decided: {id} → b")),
        "{text}"
    );
    assert!(!text.contains("Stale:"), "{text}");
}

#[test]
fn a_brief_says_unknown_when_git_cannot_resolve_the_decision_base() {
    let fix = single_pipeline();
    let id = raise_applied(
        &fix,
        blocking(&["p/P1.1"], &["data/*.txt"]),
        "b",
        &"0".repeat(40),
    );
    let run = fix.run_json(&["brief", PLAN, "P1.1"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let res = body(&run);
    let text = res["text"].as_str().unwrap_or("");
    let prefix = format!("Stale: {id} — unknown (");
    assert!(text.lines().any(|l| l.starts_with(&prefix)), "{text}");
    assert_eq!(res["stale"][0]["id"], json!(id), "{res}");
    assert_eq!(res["stale"][0]["paths"], json!([]), "{res}");
    assert!(res["stale"][0]["unknown"].is_string(), "{res}");
}

#[test]
fn a_brief_without_queue_records_has_no_decision_lines() {
    let fix = single_pipeline();
    let run = fix.run_json(&["brief", PLAN, "P1.1"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let res = body(&run);
    assert!(!res["text"].as_str().unwrap_or("").contains("Decided:"));
    assert!(res.get("decided").is_none() && res.get("stale").is_none());
}

/// A queue that cannot be listed: `hex/queue` is a plain file.
fn with_unreadable_queue(fix: &LoopFix) {
    fix.session(&[("queue", json!(1))]);
    fs::write(fix.common_dir().join("hex/queue"), b"not a directory")
        .unwrap_or_else(|error| panic!("the queue file is written: {error}"));
}

#[test]
fn an_unreadable_queue_fails_next_with_error_and_fix() {
    let fix = LoopFix::new();
    with_unreadable_queue(&fix);
    for args in [&["next", PLAN][..], &["next", PLAN, "--driver"][..]] {
        let json = fix.run_json(args);
        assert_eq!(
            json.code,
            Some(1),
            "{args:?}: {}{}",
            json.stdout,
            json.stderr
        );
        let res = body(&json);
        assert_eq!(res["ok"], json!(false), "{res}");
        assert!(
            res["error"]
                .as_str()
                .is_some_and(|e| e.starts_with("the decision queue does not read")),
            "{res}"
        );
        assert!(res["fix"].as_str().is_some_and(|f| !f.is_empty()), "{res}");
        let text = fix.run(args);
        assert!(
            text.stdout.contains("Error: the decision queue"),
            "{}",
            text.stdout
        );
        assert!(text.stdout.contains("Fix: "), "{}", text.stdout);
    }
}

#[test]
fn an_unreadable_queue_shows_the_brief_decided_unknown() {
    let fix = single_pipeline();
    with_unreadable_queue(&fix);
    let run = fix.run_json(&["brief", PLAN, "P1.1"]);
    assert_eq!(run.code, Some(0), "{} {}", run.stdout, run.stderr);
    let res = body(&run);
    let text = res["text"].as_str().unwrap_or("");
    assert!(
        text.lines().any(|l| l.starts_with("Decided: unknown (")),
        "{text}"
    );
    assert!(res["decided_unknown"].is_string(), "{res}");
}
