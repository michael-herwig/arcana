//! The glue that feeds activity's agents into the plan state.

use std::fs;
use std::path::Path;

use super::model::{HookEvent, HookInput, WorkState};
use super::proto::{PlanStateData, ServerEvent, Topic};
use super::{Config, ConsoleState, ingest};

const PLAN: &str = ".agents/plans/plan_pipelines.md";

fn state() -> (tempfile::TempDir, ConsoleState) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    // The record read asks git whether a file is ignored, so the root must be a repository.
    assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/console");
    let to = dir.path().join(PLAN);
    fs::create_dir_all(to.parent().expect("a parent")).expect("the plans home");
    fs::copy(from.join(PLAN), &to).expect("the fixture plan");
    let state = ConsoleState::new(Config::new(dir.path(), dir.path().join(".git")));
    (dir, state)
}

fn hook(event: HookEvent, fields: &[(&str, &str)]) -> HookInput {
    let mut input = HookInput::new(event, "s1");
    for (name, value) in fields {
        let slot = match *name {
            "tool_name" => &mut input.tool_name,
            "tool_use_id" => &mut input.tool_use_id,
            "subagent_type" => &mut input.subagent_type,
            "prompt" => &mut input.prompt,
            "agent_id" => &mut input.agent_id,
            "agent_type" => &mut input.agent_type,
            "command" => &mut input.command,
            other => panic!("unknown hook field {other}"),
        };
        (*value).clone_into(slot);
    }
    input
}

fn plan(state: &ConsoleState) -> PlanStateData {
    let answer = state
        .hub
        .snapshot(Topic::Plan, PLAN, None)
        .expect("the plan snapshot");
    match answer.body {
        super::hub::SnapshotBody::Full(value) => serde_json::from_value(value).expect("plan data"),
        other => panic!("no full snapshot: {other:?}"),
    }
}

#[test]
fn a_started_agent_makes_its_step_active_in_the_snapshot_and_the_topic() {
    let (_dir, state) = state();
    let mut listener = state.hub.subscribe(Topic::Plan, PLAN);
    assert_eq!(plan(&state).steps["P1.2"].state, WorkState::Pending);

    let _ = ingest(
        &state,
        hook(
            HookEvent::PreToolUse,
            &[
                ("tool_name", "Agent"),
                ("tool_use_id", "call1"),
                ("subagent_type", "builder"),
                ("prompt", "Do it.\nHex-Step: P1.2\n"),
            ],
        ),
    );
    let _ = ingest(
        &state,
        hook(
            HookEvent::SubagentStart,
            &[("agent_id", "a1"), ("agent_type", "builder")],
        ),
    );
    let _ = ingest(
        &state,
        hook(
            HookEvent::PreToolUse,
            &[
                ("agent_id", "a1"),
                ("agent_type", "builder"),
                ("tool_name", "Bash"),
                ("tool_use_id", "t1"),
                ("command", "cargo build"),
            ],
        ),
    );

    let step = &plan(&state).steps["P1.2"];
    assert_eq!(step.state, WorkState::Active);
    assert_eq!(step.agent.as_deref(), Some("a1"));
    let held = state.activity.active_agents().by_step["P1.2"].clone();
    assert_eq!(held.tool_name.as_deref(), Some("Bash"));

    let pushed = listener.try_recv().expect("a plan.state push");
    let ServerEvent::PlanState(data) = &pushed.event else {
        panic!("not a plan.state: {:?}", pushed.event);
    };
    assert_eq!(data.steps["P1.2"].state, WorkState::Active);
    assert_eq!(data.pipelines["P1"], WorkState::Active);
    assert!(
        listener.try_recv().is_err(),
        "a tool change alone pushes nothing"
    );

    let _ = ingest(
        &state,
        hook(
            HookEvent::SubagentStop,
            &[("agent_id", "a1"), ("agent_type", "builder")],
        ),
    );
    assert_eq!(plan(&state).steps["P1.2"].state, WorkState::Pending);
    let ServerEvent::PlanState(data) = &listener.try_recv().expect("the release").event else {
        panic!("not a plan.state");
    };
    assert_eq!(data.steps["P1.2"].agent, None);
}
