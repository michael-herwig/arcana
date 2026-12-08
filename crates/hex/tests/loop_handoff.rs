//! `hex handoff` counts a program plan and the open plans naming it as one
//! unit, and `hex kb lint` rejects a malformed track report header.

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod common;

use std::fs;

use common::loopfix::{GOAL, GOAL_SLUG, LoopFix, PLAN};
use serde_json::Value;

const PROGRAM: &str = ".agents/plans/program_a.md";
const OTHER_PROGRAM: &str = ".agents/plans/program_b.md";
const MEMORY: &str = ".agents/memory/hex.md";

fn put(fix: &LoopFix, path: &str, text: &str) {
    let target = fix.root().join(path);
    fs::write(&target, text).unwrap_or_else(|error| panic!("{path}: {error}"));
}

/// A program plan: no State, no Status block.
fn program(title: &str) -> String {
    format!(
        "# Program plan: {title}\n\n## Tracks\n\n| Track | Title | Depends on | Record consumed | Wave | Plan |\n|---|---|---|---|---|---|\n| T1 | one | | | 1 | to write |\n"
    )
}

/// A track plan of `program` in `state`.
fn track(program: &str, id: &str, state: &str) -> String {
    format!(
        "# Plan: track {id}\n\n## Status\n\n- State: {state}\n- Tier: high\n- Program: {program} · Track: {id}\n- Updated: 2026-12-01\n"
    )
}

/// A plan with no program in `state`.
fn plain(state: &str) -> String {
    format!("# Plan: plain\n\n## Status\n\n- State: {state}\n- Tier: high\n- Updated: 2026-12-01\n")
}

/// Closes the fixture's own plan so only the plans a test writes are open.
fn close_fixture_plan(fix: &LoopFix) {
    put(fix, PLAN, &plain("done"));
}

fn point_at(fix: &LoopFix, paths: &[&str]) {
    let bullets = paths
        .iter()
        .map(|path| format!("- Active plan: `{path}`"))
        .collect::<Vec<_>>()
        .join("\n");
    put(
        fix,
        MEMORY,
        &format!("# hex\n\n## Pointers\n\n\n## Memory\n\n{bullets}\n"),
    );
}

fn handoff(fix: &LoopFix) -> Value {
    let run = fix.run_json(&["handoff"]);
    assert_eq!(run.code, Some(0), "{}{}", run.stdout, run.stderr);
    run.json
        .unwrap_or_else(|| panic!("stdout is JSON: {:?}", run.stdout))
}

fn token(value: &Value) -> &str {
    value["token"].as_str().unwrap_or_default()
}

fn decision(value: &Value) -> &str {
    value["decision"].as_str().unwrap_or_default()
}

#[test]
fn an_active_program_with_three_open_track_plans_is_one_unit() {
    let fix = LoopFix::new();
    close_fixture_plan(&fix);
    put(&fix, PROGRAM, &program("a"));
    for (id, state) in [("T1", "executing"), ("T2", "planning"), ("T3", "review")] {
        put(
            &fix,
            &format!(".agents/plans/plan_a_{id}.md"),
            &track(PROGRAM, id, state),
        );
    }
    point_at(&fix, &[PROGRAM]);
    let value = handoff(&fix);
    assert_ne!(token(&value), "PLANS-AMBIGUOUS", "{value}");
    assert_eq!(value["evidence"]["plans_open"], 3);
}

#[test]
fn open_track_plans_of_one_program_are_one_unit_without_a_pointer() {
    let fix = LoopFix::new();
    close_fixture_plan(&fix);
    put(&fix, PROGRAM, &program("a"));
    for id in ["T1", "T2"] {
        put(
            &fix,
            &format!(".agents/plans/plan_a_{id}.md"),
            &track(PROGRAM, id, "executing"),
        );
    }
    assert_ne!(token(&handoff(&fix)), "PLANS-AMBIGUOUS");
}

#[test]
fn a_pointer_at_a_track_plan_counts_as_its_program() {
    let fix = LoopFix::new();
    close_fixture_plan(&fix);
    put(&fix, PROGRAM, &program("a"));
    put(
        &fix,
        ".agents/plans/plan_a_T1.md",
        &track(PROGRAM, "T1", "executing"),
    );
    point_at(&fix, &[PROGRAM, ".agents/plans/plan_a_T1.md"]);
    assert_ne!(token(&handoff(&fix)), "PLANS-AMBIGUOUS");
}

#[test]
fn track_plans_of_two_programs_are_ambiguous_and_name_the_programs() {
    let fix = LoopFix::new();
    close_fixture_plan(&fix);
    put(&fix, PROGRAM, &program("a"));
    put(&fix, OTHER_PROGRAM, &program("b"));
    put(
        &fix,
        ".agents/plans/plan_a_T1.md",
        &track(PROGRAM, "T1", "executing"),
    );
    put(
        &fix,
        ".agents/plans/plan_a_T2.md",
        &track(PROGRAM, "T2", "executing"),
    );
    put(
        &fix,
        ".agents/plans/plan_b_T1.md",
        &track(OTHER_PROGRAM, "T1", "executing"),
    );
    let value = handoff(&fix);
    assert_eq!(token(&value), "PLANS-AMBIGUOUS");
    assert_eq!(
        decision(&value),
        format!("Name the active plan: {PROGRAM}, {OTHER_PROGRAM}.")
    );
}

#[test]
fn a_plan_without_a_program_counts_alone_beside_a_program() {
    let fix = LoopFix::new();
    put(&fix, PROGRAM, &program("a"));
    put(
        &fix,
        ".agents/plans/plan_a_T1.md",
        &track(PROGRAM, "T1", "executing"),
    );
    put(&fix, PLAN, &plain("executing"));
    assert_eq!(token(&handoff(&fix)), "PLANS-AMBIGUOUS");
}

#[test]
fn two_plans_without_a_program_stay_ambiguous() {
    let fix = LoopFix::new();
    put(&fix, ".agents/plans/q.md", &plain("planning"));
    let value = handoff(&fix);
    assert_eq!(token(&value), "PLANS-AMBIGUOUS");
    assert_eq!(
        decision(&value),
        "Name the active plan: .agents/plans/p.md, .agents/plans/q.md."
    );
}

fn lint(fix: &LoopFix) -> Value {
    let run = fix.run_json(&["kb", "lint"]);
    run.json
        .unwrap_or_else(|| panic!("stdout is JSON: {:?}{}", run.stdout, run.stderr))
}

fn track_errors(result: &Value) -> Vec<&Value> {
    let all = result["errors"].as_array().map_or(&[][..], Vec::as_slice);
    all.iter()
        .filter(|e| e["check"] == "track-header")
        .collect()
}

#[test]
fn kb_lint_reports_a_malformed_track_header_as_an_error() {
    let fix = LoopFix::new();
    fix.write_report(GOAL_SLUG, "T1", "not a report\n");
    let result = lint(&fix);
    let errors = track_errors(&result);
    assert_eq!(errors.len(), 1, "{result}");
    assert_eq!(result["ok"], false);
    assert_eq!(
        errors[0]["path"],
        format!("hex/tracks/{GOAL_SLUG}/T1.md").as_str()
    );
}

#[test]
fn kb_lint_accepts_a_well_formed_track_header_and_a_missing_directory() {
    let fix = LoopFix::new();
    assert_eq!(track_errors(&lint(&fix)).len(), 0);
    let text = format!(
        "Track: T1\nGoal: {GOAL}\nPlan: {PLAN}\nMode: /hex-execute\n\
         Branch: hex/g--T1\nAgent: a1\nGeneration: 1\nState: running\n\
         Width: 2\nWorkers live: 0\nLast step: none\nNext action: none\nWaiting on: none\n\
         Decisions: none\nUpdated: 2026-12-01T00:00:00Z\n---\nbody\n"
    );
    fix.write_report(GOAL_SLUG, "T1", &text);
    let result = lint(&fix);
    assert_eq!(track_errors(&result).len(), 0, "{result}");
}
