//! Contract tests of the record store: type detection and serving, plan and
//! step state, the legacy `| WP |` adapter and the watcher. Each test names
//! the contract it covers.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hex::console::Config;
use hex::console::error::ErrorClass;
use hex::console::hub::{Hub, SnapshotBody};
use hex::console::model::{ActiveAgent, ActiveAgents, RecordType, WorkState};
use hex::console::proto::{PlanStateData, RecordChange, ServerEvent, Topic};
use hex::console::records::{Detected, RecordTouched, Records};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{TempRepo, block_on, fixture_dir, symlink};

const PLAN: &str = ".agents/plans/plan_pipelines.md";
const LEGACY: &str = ".agents/plans/plan_legacy_wp.md";

fn store(repo: &TempRepo) -> Records {
    let config = Config::new(repo.root(), repo.common_dir());
    Records::new(&config, Arc::new(Hub::new()))
}

fn store_with_hub(repo: &TempRepo) -> (Records, Arc<Hub>) {
    let hub = Arc::new(Hub::new());
    let config = Config::new(repo.root(), repo.common_dir());
    (Records::new(&config, Arc::clone(&hub)), hub)
}

fn fixture_repo() -> TempRepo {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("fixtures");
    repo
}

fn text(rel: &str) -> String {
    let path = fixture_dir().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut acc, byte| {
            write!(acc, "{byte:02x}").unwrap_or_else(|e| panic!("{e}"));
            acc
        })
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=hex-test",
            "-c",
            "user.email=hex@test.invalid",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap_or_else(|error| panic!("git {args:?}: {error}"));
    assert!(status.success(), "git {args:?}");
}

fn agents(step: &str) -> ActiveAgents {
    let mut by_step = BTreeMap::new();
    by_step.insert(
        step.to_owned(),
        ActiveAgent {
            agent_id: "a1".to_owned(),
            agent_type: "builder".to_owned(),
            tool_name: Some("Edit".to_owned()),
        },
    );
    ActiveAgents { by_step }
}

fn state(records: &Records, rel: &str, active: &ActiveAgents) -> PlanStateData {
    records
        .plan_state(rel, active)
        .unwrap_or_else(|error| panic!("{rel}: {error:?}"))
}

fn detected(record_type: RecordType, unexpected_location: bool, untyped: bool) -> Detected {
    Detected {
        record_type,
        unexpected_location,
        untyped,
    }
}

// --- C-3010: detection and serving ---------------------------------------------------

/// C-3010: a path in a type's home with that type's signature is that type.
#[test]
fn c3010_a_signature_in_its_home_wins() {
    let records = store(&fixture_repo());
    let cases = [
        (PLAN, RecordType::Plan),
        (LEGACY, RecordType::Plan),
        (".agents/plans/plan_no_tables.md", RecordType::Plan),
        (".agents/adrs/adr_0099_options.md", RecordType::Adr),
        (".agents/discussions/tagged.md", RecordType::Discussion),
        (".agents/goals/goal.md", RecordType::Goal),
        (".agents/research/research_expired.md", RecordType::Research),
        (".agents/specs/spec_console.md", RecordType::Spec),
    ];
    for (rel, want) in cases {
        let got = records.detect(rel, &text(rel));
        assert_eq!(got, detected(want, false, false), "{rel}");
    }
}

/// C-3010: a path in one home with another type's signature takes the other
/// type and is flagged "unexpected location".
#[test]
fn c3010_a_misplaced_signature_wins_and_is_flagged() {
    let records = store(&fixture_repo());
    let rel = ".agents/adrs/adr_0098_misplaced_plan.md";
    let got = records.detect(rel, &text(rel));
    assert_eq!(got, detected(RecordType::Plan, true, false));
}

/// C-3010: with no signature the record is generic and `untyped`, in a home
/// or outside one.
#[test]
fn c3010_no_signature_is_generic_untyped() {
    let records = store(&fixture_repo());
    let generic = records.detect("docs/generic.md", &text("docs/generic.md"));
    assert_eq!(generic, detected(RecordType::Generic, false, true));
    let in_home = records.detect(".agents/plans/notes.md", "# Just notes\n\nNothing typed.\n");
    assert_eq!(in_home.record_type, RecordType::Generic);
    assert!(in_home.untyped);
}

/// C-3010: the signatures hold at their boundaries: a plan's `State` must be
/// in the first 40 lines, a discussion's within 15, an ADR needs
/// `**Status:**` under `## Metadata`, a spec needs a `C-` or `S-` heading.
#[test]
fn c3010_signature_boundaries() {
    let records = store(&fixture_repo());
    let filler = |count: usize| "filler\n".repeat(count);
    let late_plan = format!(
        "# Plan: Late\n\n{}## Status\n\n- State: planning\n",
        filler(45)
    );
    assert!(records.detect(".agents/plans/late.md", &late_plan).untyped);
    let early_plan = format!(
        "# Plan: Early\n\n{}## Status\n\n- State: planning\n",
        filler(10)
    );
    assert_eq!(
        records
            .detect(".agents/plans/early.md", &early_plan)
            .record_type,
        RecordType::Plan
    );
    let late_discussion = format!("# Discussion: Late\n\n{}State: active\n", filler(20));
    assert!(
        records
            .detect(".agents/discussions/late.md", &late_discussion)
            .untyped
    );
    let status_elsewhere = "# ADR: X\n\n**Status:** Proposed\n";
    assert!(
        records
            .detect(".agents/adrs/adr_0001_x.md", status_elsewhere)
            .untyped
    );
    let spec = "# Spec\n\n### S-12 Scenario\n";
    assert_eq!(
        records.detect(".agents/specs/s.md", spec).record_type,
        RecordType::Spec
    );
    let not_spec = "# Spec\n\n### Contracts and S-12\n";
    assert!(records.detect(".agents/specs/n.md", not_spec).untyped);
}

/// C-3010: `view_model` reads the file: path, bytes and the SHA-256 of them
/// as `rev`, with the detected type.
#[test]
fn c3010_view_model_reads_the_record() {
    let repo = fixture_repo();
    let model = store(&repo)
        .view_model(PLAN)
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(model.path, PLAN);
    assert_eq!(model.source, text(PLAN));
    assert_eq!(model.rev, sha256(text(PLAN).as_bytes()));
    assert_eq!(model.detected, detected(RecordType::Plan, false, false));
}

/// C-3010: a missing record is `not_found`; a non-`.md` file, an escape from
/// the root and a symlink out of the root are `policy`.
#[test]
fn c3010_view_model_refusals() {
    let repo = fixture_repo();
    // Re-pointed at an absolute target so the escape does not depend on the fixture's relative link.
    let link = repo.root().join("paths/link-outside.md");
    fs::remove_file(&link).unwrap_or_else(|e| panic!("{e}"));
    symlink(Path::new("/etc/hostname"), &link);
    let records = store(&repo);
    let class = |rel: &str| {
        records
            .view_model(rel)
            .err()
            .unwrap_or_else(|| panic!("{rel} was served"))
            .class
    };
    assert_eq!(class("docs/missing.md"), ErrorClass::NotFound);
    assert_eq!(class("paths/notes.txt"), ErrorClass::Policy);
    assert_eq!(class("../outside.md"), ErrorClass::Policy);
    assert_eq!(class("paths/link-outside.md"), ErrorClass::Policy);
}

/// C-3089: the record read applies the policy of `/r/`: a git-ignored `.md`,
/// a link to an ignored file, a link to a servable record and a `.git.`
/// segment are refused, the plain record is served.
#[test]
fn c3089_view_model_applies_the_serving_policy() {
    let repo = fixture_repo();
    repo.write(".gitignore", "ignored.md\n.env\n");
    repo.write("ignored.md", "# ignored\n");
    repo.write(".env", "TOKEN=x\n");
    let link = |target: &str, name: &str| symlink(Path::new(target), &repo.root().join(name));
    link(".env", "leak.md");
    link("docs/missing.md", "dangling.md");
    let records = store(&repo);
    let class = |rel: &str| records.view_model(rel).err().map(|error| error.class);
    assert_eq!(class("ignored.md"), Some(ErrorClass::Policy));
    assert_eq!(class("paths/link-to-ok.md"), Some(ErrorClass::Policy));
    assert_eq!(class(".git./config.md"), Some(ErrorClass::InvalidInput));
    assert_eq!(class("leak.md"), Some(ErrorClass::Policy));
    assert_eq!(class("dangling.md"), Some(ErrorClass::Policy));
    assert_eq!(class("paths/ok.md"), None);
}

// --- C-3014, C-3015, C-3033: plan state -------------------------------------------

/// C-3033 `plan.state`, C-3015: a plan with pipelines reports each pipeline
/// and step, with the table's status for a pipeline and a ticked box as
/// `done`; the hash of the data is the `rev`.
#[test]
fn c3015_plan_state_reads_tables_and_ticked_boxes() {
    let repo = fixture_repo();
    let records = store(&repo);
    let data = state(&records, PLAN, &ActiveAgents::default());
    assert_eq!(data.path, PLAN);
    assert_ne!(data.rev, "");
    let pipelines: Vec<&str> = data.pipelines.keys().map(String::as_str).collect();
    assert_eq!(pipelines, ["P1", "P2", "P3"]);
    assert!(matches!(
        data.pipelines["P2"],
        WorkState::Merged | WorkState::Done
    ));
    assert_eq!(data.pipelines["P1"], WorkState::Pending);
    assert_eq!(data.steps["P2.1"].state, WorkState::Done);
    assert_eq!(data.steps["P1.1"].state, WorkState::Pending);
    assert_eq!(data.steps["P1.2"].state, WorkState::Pending);
}

/// C-3015: a step whose dependency is not done is `blocked`.
#[test]
fn c3015_a_step_behind_an_open_dependency_is_blocked() {
    let repo = fixture_repo();
    let records = store(&repo);
    let data = state(&records, PLAN, &ActiveAgents::default());
    assert_eq!(data.steps["P3.1"].state, WorkState::Blocked);
}

/// C-3015: an attributed agent between start and stop makes its step
/// `active` with the agent named; `done` outranks `active`.
#[test]
fn c3015_an_agent_makes_a_step_active_and_done_outranks_it() {
    let repo = fixture_repo();
    let records = store(&repo);
    let active = state(&records, PLAN, &agents("P1.2"));
    assert_eq!(active.steps["P1.2"].state, WorkState::Active);
    assert!(active.steps["P1.2"].agent.is_some());
    assert_eq!(active.steps["P1.1"].state, WorkState::Pending);
    let done = state(&records, PLAN, &agents("P2.1"));
    assert_eq!(done.steps["P2.1"].state, WorkState::Done);
}

/// The message `worktree commit --step` writes for a step of [`PLAN`].
fn step_commit(step: &str) -> String {
    format!("feat(render): parse the record\n\nHex-Step: {step}\nHex-Plan: {PLAN}")
}

/// C-3015: a `Hex-Step:` trailer with this plan's `Hex-Plan:` on the feature
/// branch makes its step `done`, and only that step.
#[test]
fn c3015_a_hex_step_trailer_marks_a_step_done() {
    let repo = fixture_repo();
    git(repo.root(), &["checkout", "-q", "-b", "hex/fixture"]);
    repo.commit_all(&step_commit("P1.1"));
    let data = state(&store(&repo), PLAN, &ActiveAgents::default());
    assert_eq!(data.steps["P1.1"].state, WorkState::Done);
    assert_eq!(data.steps["P1.2"].state, WorkState::Pending);
}

/// C-3033: the `rev` is stable for equal data and changes with the data.
#[test]
fn c3033_the_plan_state_rev_follows_the_data() {
    let repo = fixture_repo();
    let records = store(&repo);
    let a = state(&records, PLAN, &ActiveAgents::default());
    let b = state(&records, PLAN, &ActiveAgents::default());
    assert_eq!(a, b);
    let c = state(&records, PLAN, &agents("P1.1"));
    assert_ne!(a.rev, c.rev);
}

/// C-3016, C-3033: the critical path lists pipeline ids that exist and ends
/// at the last pipeline.
#[test]
fn c3033_the_critical_path_names_pipelines() {
    let repo = fixture_repo();
    let records = store(&repo);
    let data = state(&records, PLAN, &ActiveAgents::default());
    assert_ne!(data.critical_path.len(), 0);
    for id in &data.critical_path {
        assert!(data.pipelines.contains_key(id), "{id}");
    }
    assert_eq!(data.critical_path.last().map(String::as_str), Some("P3"));
}

/// C-3014: a legacy `| WP |` plan feeds the view-only adapter: one entry per
/// row, the `Status` column read, an unknown status shown as `info`.
#[test]
fn c3014_a_legacy_wp_table_is_read() {
    let repo = fixture_repo();
    let records = store(&repo);
    let data = state(&records, LEGACY, &ActiveAgents::default());
    assert_eq!(data.pipelines.len(), 3, "{:?}", data.pipelines);
    let merged = data
        .pipelines
        .values()
        .filter(|s| matches!(s, WorkState::Merged | WorkState::Done))
        .count();
    assert_eq!(merged, 2, "{:?}", data.pipelines);
    assert!(data.pipelines.values().any(|s| *s == WorkState::Pending));
}

/// C-3014: a legacy plan with an unknown status value shows `info`.
#[test]
fn c3014_an_unknown_legacy_status_is_info() {
    let repo = fixture_repo();
    let plan = text(LEGACY).replace("| pending |", "| in limbo |");
    repo.write(LEGACY, &plan);
    let data = state(&store(&repo), LEGACY, &ActiveAgents::default());
    assert!(
        data.pipelines.values().any(|s| *s == WorkState::Info),
        "{:?}",
        data.pipelines
    );
}

/// C-3014: a plan with neither table has no pipelines and no steps.
#[test]
fn c3014_a_plan_with_neither_table_is_empty() {
    let repo = fixture_repo();
    let records = store(&repo);
    let data = state(
        &records,
        ".agents/plans/plan_no_tables.md",
        &ActiveAgents::default(),
    );
    assert_eq!(data.pipelines, BTreeMap::new());
    assert_eq!(data.steps, BTreeMap::new());
    assert_eq!(data.critical_path, Vec::<String>::new());
}

/// C-3033: `plan_state` of a missing file is `not_found`, of a file that is
/// not a plan `invalid_input`.
#[test]
fn c3033_plan_state_refusals() {
    let repo = fixture_repo();
    let records = store(&repo);
    let none = ActiveAgents::default();
    let missing = records.plan_state(".agents/plans/missing.md", &none).err();
    assert_eq!(missing.map(|e| e.class), Some(ErrorClass::NotFound));
    let generic = records.plan_state("docs/generic.md", &none).err();
    assert_eq!(generic.map(|e| e.class), Some(ErrorClass::InvalidInput));
}

// --- C-3091: the watcher -------------------------------------------------------------

const WAIT: Duration = Duration::from_secs(20);

async fn next_touch(
    receiver: &mut tokio::sync::broadcast::Receiver<RecordTouched>,
    path: &str,
    rev: &str,
) -> Result<RecordTouched, String> {
    let wait = async {
        loop {
            match receiver.recv().await {
                Ok(touched) if touched.path == path && touched.rev == rev => return Ok(touched),
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(error) => return Err(error.to_string()),
            }
        }
    };
    tokio::time::timeout(WAIT, wait)
        .await
        .map_err(|_elapsed| format!("no event for {path} at {rev}"))?
}

/// C-3091, S-004: a change to a record under a watched home publishes a
/// `RecordTouched` with the repo-relative path and the SHA-256 of the new
/// bytes.
#[test]
fn c3091_a_change_in_a_home_is_published() {
    let repo = fixture_repo();
    let records = store(&repo);
    let token = CancellationToken::new();
    let received = block_on(async {
        let mut receiver = records.subscribe_touched();
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let changed = format!("{}\nAn added line.\n", text(PLAN));
        repo.write(PLAN, &changed);
        next_touch(&mut receiver, PLAN, &sha256(changed.as_bytes())).await
    });
    token.cancel();
    received.unwrap_or_else(|error| panic!("{error}"));
}

/// C-3091: a new file in a watched home is published too.
#[test]
fn c3091_a_new_record_is_published() {
    let repo = fixture_repo();
    let records = store(&repo);
    let token = CancellationToken::new();
    let rel = ".agents/discussions/created.md";
    let body = "# Discussion: Created\n\nState: active\n";
    let received = block_on(async {
        let mut receiver = records.subscribe_touched();
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        repo.write(rel, body);
        next_touch(&mut receiver, rel, &sha256(body.as_bytes())).await
    });
    token.cancel();
    received.unwrap_or_else(|error| panic!("{error}"));
}

/// C-3091, S-004: a removed record publishes `record.removed`, and the watch
/// survives: the file written again is published with its new bytes.
#[test]
fn c3091_the_watch_survives_a_removal() {
    let repo = fixture_repo();
    let (records, hub) = store_with_hub(&repo);
    let token = CancellationToken::new();
    let body = "# Plan: Reborn\n\n## Status\n\n- State: planning\n";
    let received = block_on(async {
        let mut receiver = records.subscribe_touched();
        let mut removed = hub.subscribe(Topic::Record, PLAN);
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        fs::remove_file(repo.root().join(PLAN)).unwrap_or_else(|e| panic!("{e}"));
        let event = tokio::time::timeout(WAIT, removed.recv())
            .await
            .map_err(|_elapsed| "no record.removed".to_owned())?
            .map_err(|e| e.to_string())?;
        assert!(matches!(event.event, ServerEvent::RecordRemoved(_)));
        repo.write(PLAN, body);
        next_touch(&mut receiver, PLAN, &sha256(body.as_bytes())).await
    });
    token.cancel();
    received.unwrap_or_else(|error| panic!("{error}"));
}

/// A created, a state-moving and a removed record each publish `records.changed` with the facts a row needs.
#[test]
fn the_records_topic_names_a_created_a_moved_and_a_removed_record() {
    let repo = fixture_repo();
    let (records, hub) = store_with_hub(&repo);
    let token = CancellationToken::new();
    let rel = ".agents/discussions/live.md";
    let result = block_on(async {
        let mut feed = hub.subscribe(Topic::Records, "");
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let mut next = async |want: &str| {
            loop {
                let event = tokio::time::timeout(WAIT, feed.recv())
                    .await
                    .map_err(|_elapsed| format!("no {want}"))?
                    .map_err(|e| e.to_string())?;
                if let ServerEvent::RecordsChanged(change) = &event.event
                    && change.path == rel
                {
                    return Ok::<_, String>(change.clone());
                }
            }
        };
        repo.write(rel, "# Discussion: Live\n\nState: active\n");
        let created = next("created").await?;
        repo.write(
            rel,
            "# Discussion: Live\n\nState: parked\n\n[NEEDS CLARIFICATION: x]\n",
        );
        let moved = next("changed").await?;
        fs::remove_file(repo.root().join(rel)).unwrap_or_else(|e| panic!("{e}"));
        let removed = next("removed").await?;
        Ok::<_, String>((created, moved, removed))
    });
    token.cancel();
    let (created, moved, removed) = result.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(created.change, RecordChange::Created);
    assert_eq!(
        (
            created.kind.as_str(),
            created.title.as_str(),
            created.state.as_str(),
            created.active
        ),
        ("discussion", "Discussion: Live", "active", true)
    );
    assert_eq!(moved.change, RecordChange::Changed);
    assert_eq!(
        (
            moved.prev_state.as_deref(),
            moved.state.as_str(),
            moved.open,
            moved.active
        ),
        (Some("active"), "parked", 1, false)
    );
    assert_eq!(removed.change, RecordChange::Removed);
    assert!(hub.rev(Topic::Records, "").is_some());
}

/// C-3091, S-004: change to event stays under 500 ms at the 95th percentile.
#[test]
fn c3091_s004_change_to_event_p95_is_under_500_ms() {
    let repo = fixture_repo();
    let records = store(&repo);
    let token = CancellationToken::new();
    let mut millis = block_on(async {
        let mut receiver = records.subscribe_touched();
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let mut millis = Vec::new();
        for round in 0..20 {
            let body = format!("{}\nRound {round}.\n", text(PLAN));
            let started = Instant::now();
            repo.write(PLAN, &body);
            next_touch(&mut receiver, PLAN, &sha256(body.as_bytes()))
                .await
                .unwrap_or_else(|error| panic!("{error}"));
            millis.push(started.elapsed().as_millis());
        }
        millis
    });
    token.cancel();
    millis.sort_unstable();
    assert!(millis[18] < 500, "p95 over 500 ms: {millis:?}");
}

/// C-3033, C-3091: a change to a plan publishes `plan.state` to its
/// subscribers.
#[test]
fn c3033_a_plan_edit_publishes_plan_state() {
    let repo = fixture_repo();
    let (records, hub) = store_with_hub(&repo);
    let token = CancellationToken::new();
    let received = block_on(async {
        let mut plan = hub.subscribe(Topic::Plan, PLAN);
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        let ticked = text(PLAN).replace("- [ ] **Step P1.1:**", "- [x] **Step P1.1:**");
        assert_ne!(ticked, text(PLAN), "the fixture has no open P1.1 box");
        repo.write(PLAN, &ticked);
        tokio::time::timeout(WAIT, plan.recv()).await
    });
    token.cancel();
    let event = received
        .unwrap_or_else(|_| panic!("no plan.state"))
        .unwrap_or_else(|e| panic!("{e}"));
    let ServerEvent::PlanState(data) = &event.event else {
        panic!("{:?}", event.event);
    };
    assert_eq!(data.steps["P1.1"].state, WorkState::Done);
    assert_eq!(event.rev.as_deref(), Some(data.rev.as_str()));
}

/// C-3091: a commit with a `Hex-Step:` trailer moves HEAD and its ref, and
/// publishes `plan.state` with the step done.
#[test]
fn c3091_a_trailer_commit_publishes_plan_state() {
    let repo = fixture_repo();
    git(repo.root(), &["checkout", "-q", "-b", "hex/fixture"]);
    let (records, hub) = store_with_hub(&repo);
    let token = CancellationToken::new();
    let received = block_on(async {
        let mut plan = hub.subscribe(Topic::Plan, PLAN);
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        repo.commit_all(&step_commit("P1.1"));
        tokio::time::timeout(WAIT, plan.recv()).await
    });
    token.cancel();
    let event = received
        .unwrap_or_else(|_| panic!("no plan.state"))
        .unwrap_or_else(|e| panic!("{e}"));
    let ServerEvent::PlanState(data) = &event.event else {
        panic!("{:?}", event.event);
    };
    assert_eq!(data.steps["P1.1"].state, WorkState::Done);
}

/// C-3033: the plan topic's snapshot is the plan's live state, with its rev.
#[test]
fn c3033_the_plan_snapshot_provider_serves_the_state() {
    let repo = fixture_repo();
    let (records, hub) = store_with_hub(&repo);
    let answer = hub
        .snapshot(Topic::Plan, PLAN, None)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let expected = state(&records, PLAN, &ActiveAgents::default());
    assert_eq!(answer.rev.as_deref(), Some(expected.rev.as_str()));
    let SnapshotBody::Full(value) = answer.body else {
        panic!("{:?}", answer.body);
    };
    assert_eq!(value["path"], PLAN);
    let again = hub
        .snapshot(Topic::Plan, PLAN, Some(&expected.rev))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(again.body, SnapshotBody::Unchanged);
}

/// C-3091: after the token is cancelled the watch publishes nothing more.
#[test]
fn c3091_cancelling_the_token_stops_the_watch() {
    let repo = fixture_repo();
    let records = store(&repo);
    let token = CancellationToken::new();
    let late = "# Plan: Late\n\n## Status\n\n- State: planning\n";
    let seen = block_on(async {
        let mut receiver = records.subscribe_touched();
        let _watch = records
            .watch(token.clone())
            .unwrap_or_else(|e| panic!("{e:?}"));
        token.cancel();
        repo.write(PLAN, late);
        tokio::time::timeout(
            Duration::from_millis(1_500),
            next_touch(&mut receiver, PLAN, &sha256(late.as_bytes())),
        )
        .await
    });
    assert!(
        seen.is_err() || seen.is_ok_and(|inner| inner.is_err()),
        "an event after cancel"
    );
}
