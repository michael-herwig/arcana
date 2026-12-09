//! Contract tests of hook ingest, session binding, step attribution and the
//! activity ring (C-3039, C-3040 to C-3042, C-3044 to C-3046, C-3052, C-3088,
//! C-005, S-005). They drive the `Activity` seam and need no server.

#![expect(
    clippy::unwrap_used,
    clippy::assert_is_empty,
    reason = "helpers outside #[test] bodies unwrap on known fixtures"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hex::console::activity::Activity;
use hex::console::hub::{Hub, Receiver};
use hex::console::model::{
    ApiVersions, Credential, HookEvent, HookInput, HookOutput, InboxItem, InboxKind, InboxState,
    Registration, SessionLock,
};
use hex::console::proto::{ActivityEvent, AgentPhase, ServerEvent, SessionState, ToolPhase, Topic};
use hex::console::runfiles;
use hex::console::{Config, ConsoleState, SessionInfo, ingest, paths};
use serde_json::Value;
use tokio::sync::broadcast::error::TryRecvError;

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;
use console_common::{TempRepo, crate_dir};

const SESSION: &str = "sess-1";

// --- helpers ------------------------------------------------------------------------

struct Fx {
    repo: TempRepo,
    config: Config,
    hub: Arc<Hub>,
    session: Arc<SessionInfo>,
    activity: Activity,
}

fn fx() -> Fx {
    fx_with(|_| {})
}

fn fx_with(tune: impl FnOnce(&mut Config)) -> Fx {
    let repo = TempRepo::new();
    let mut config = Config::new(repo.root(), repo.common_dir());
    tune(&mut config);
    let hub = Arc::new(Hub::new());
    let session = Arc::new(SessionInfo::new());
    let activity = Activity::new(&config, Arc::clone(&session), Arc::clone(&hub));
    Fx {
        repo,
        config,
        hub,
        session,
        activity,
    }
}

fn input(event: HookEvent) -> HookInput {
    HookInput::new(event, SESSION)
}

fn tool(event: HookEvent, tool_use_id: &str, tool_name: &str) -> HookInput {
    HookInput {
        tool_use_id: tool_use_id.to_owned(),
        tool_name: tool_name.to_owned(),
        ..input(event)
    }
}

fn command(id: &str, text: &str) -> HookInput {
    HookInput {
        command: text.to_owned(),
        ..tool(HookEvent::PreToolUse, id, "Bash")
    }
}

fn last_event(fx: &Fx) -> ActivityEvent {
    fx.activity
        .ring(1)
        .pop()
        .unwrap_or_else(|| panic!("the ring is empty"))
}

fn drain(rx: &mut Receiver) -> Vec<ServerEvent> {
    let mut events = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(event) => events.push(event.event.clone()),
            Err(TryRecvError::Lagged(_)) => {}
            Err(_) => return events,
        }
    }
}

fn context(output: &HookOutput) -> String {
    output.context_text().unwrap_or_default().to_owned()
}

fn stored_item(n: u64, state: InboxState, acknowledged_at: Option<String>) -> InboxItem {
    InboxItem {
        schema_version: 1,
        id: format!("c{n:026}"),
        kind: InboxKind::Comment,
        record: "docs/plan.md".to_owned(),
        anchor_id: None,
        thread: None,
        control: None,
        values: None,
        decision: None,
        class: None,
        proposal: None,
        body: "old".to_owned(),
        credential: Credential::Paired,
        created: "2026-12-01T10:00:00Z".to_owned(),
        state,
        handed_off_at: None,
        rung: None,
        offers: 1,
        acknowledged_at,
        action_id: None,
        context: None,
        routed_from: None,
        anchor_state: None,
    }
}

fn hours_ago(hours: i64) -> String {
    jiff::Timestamp::now()
        .checked_sub(jiff::SignedDuration::from_hours(hours))
        .unwrap()
        .to_string()
}

fn seed_acknowledged(fx: &Fx, n: u64, hours: i64) {
    let item = stored_item(n, InboxState::Acknowledged, Some(hours_ago(hours)));
    let dir = paths::inbox_dir(&fx.repo.common_dir(), SESSION).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        paths::inbox_file(&dir, &item.id).unwrap(),
        serde_json::to_vec(&item).unwrap(),
    )
    .unwrap();
}

// --- C-3041: ingest per row ---------------------------------------------------------

/// C-3041: `SessionStart` answers with the base URL line.
#[test]
fn c3041_session_start_answers_with_the_base_url() {
    let fx = fx_with(|config| config.port = 4321);
    let mut start = input(HookEvent::SessionStart);
    start.source = "clear".to_owned();
    let out = fx.activity.ingest(start);
    let text = context(&out);
    assert!(text.contains("http://127.0.0.1:4321/"), "{text}");
    assert!(
        text.contains("Call hex_console_wait now (timeout_s 86400)"),
        "{text}"
    );
    assert_eq!(
        out.system_message(),
        Some("hex console: http://127.0.0.1:4321/"),
        "without credentials the message names the plain URL"
    );
    let hook = out.body().unwrap().get("hookSpecificOutput").unwrap();
    assert_eq!(hook["hookEventName"], "SessionStart");
}

/// `SessionStart` puts a working one-time `/auth` link in the `systemMessage`
/// only. Token lifetime and single use are covered in `console/http/auth.rs`.
#[test]
fn session_start_message_carries_a_first_hop_link_the_model_never_sees() {
    use hex::console::http::Credentials;
    let fx = fx_with(|config| config.port = 4321);
    fx.activity.set_credentials(Arc::new(Credentials::new()));
    let out = fx.activity.ingest(input(HookEvent::SessionStart));
    let shown = out.system_message().unwrap();
    let prefix = "hex console: http://127.0.0.1:4321/auth?t=";
    let token = shown
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix("&next=/"))
        .unwrap_or_else(|| panic!("{shown}"));
    let text = context(&out);
    assert!(!text.contains("t="), "{text}");
    assert!(!text.contains(token), "{text}");
    assert!(
        !format!("{:?}", out.body())
            .replace(shown, "")
            .contains(token)
    );
    assert!(
        fx.activity
            .ring(100)
            .iter()
            .all(|e| !format!("{e:?}").contains(token))
    );
}

/// C-3041: `SessionStart` lists the items acknowledged in the last 24 hours
/// and not older ones.
#[test]
fn c3041_session_start_lists_items_acknowledged_in_the_last_day() {
    let fx = fx();
    seed_acknowledged(&fx, 1, 2);
    seed_acknowledged(&fx, 2, 30);
    let text = context(&fx.activity.ingest(input(HookEvent::SessionStart)));
    assert!(text.contains("Already handled console input:"), "{text}");
    assert!(text.contains(&format!("c{:026}", 1)), "{text}");
    assert!(!text.contains(&format!("c{:026}", 2)), "{text}");
}

/// C-3041: without recent acknowledgements the line is absent.
#[test]
fn c3041_session_start_without_handled_items_has_no_handled_line() {
    let fx = fx();
    let text = context(&fx.activity.ingest(input(HookEvent::SessionStart)));
    assert!(!text.contains("Already handled"), "{text}");
}

/// C-3041: the list holds at most 50 ids.
#[test]
fn c3041_session_start_lists_at_most_50_handled_ids() {
    let fx = fx();
    for n in 1..=60 {
        seed_acknowledged(&fx, n, 1);
    }
    let text = context(&fx.activity.ingest(input(HookEvent::SessionStart)));
    let listed = (1..=60_u64)
        .filter(|n| text.contains(&format!("c{n:026}")))
        .count();
    assert_eq!(listed, 50, "{text}");
}

/// C-3041: every other event answers with nothing from activity itself; the
/// rungs belong to the inbox hand-off.
#[test]
fn c3041_other_events_answer_with_nothing() {
    let fx = fx();
    let mut notification = input(HookEvent::Notification);
    notification.notification_type = "permission_prompt".to_owned();
    let calls = [
        input(HookEvent::UserPromptSubmit),
        tool(HookEvent::PreToolUse, "t1", "Read"),
        tool(HookEvent::PostToolUse, "t1", "Read"),
        tool(HookEvent::PostToolUseFailure, "t2", "Read"),
        input(HookEvent::PostToolBatch),
        input(HookEvent::Stop),
        input(HookEvent::SubagentStart),
        input(HookEvent::SubagentStop),
        notification,
    ];
    for call in calls {
        let event = call.event;
        assert!(fx.activity.ingest(call).is_empty(), "{event:?} answered");
    }
}

/// C-3041: a hook input of another version is refused with nothing and recorded nowhere.
#[test]
fn c3041_an_unsupported_input_version_answers_nothing_and_records_nothing() {
    let fx = fx();
    let mut call = tool(HookEvent::PreToolUse, "t1", "Read");
    call.v = 99;
    assert!(fx.activity.ingest(call).is_empty());
    assert!(fx.activity.ring(10).is_empty());
    assert!(fx.activity.session().session_id.is_none());
}

/// C-3041: an input without a session id answers nothing and binds nothing.
#[test]
fn c3041_an_input_without_a_session_id_answers_nothing() {
    let fx = fx();
    let call = HookInput::new(HookEvent::PreToolUse, "");
    assert!(fx.activity.ingest(call).is_empty());
    assert!(fx.activity.ring(10).is_empty());
    assert!(!fx.activity.session().bound);
}

/// C-3041 and C-3045: the prompt and the question tool's answer reach only
/// the witness file: 0600, cut at 4,000 characters, never the ring or an event.
#[test]
fn c3045_the_prompt_and_the_answer_reach_only_the_witness_file() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let mut prompt = input(HookEvent::UserPromptSubmit);
    prompt.prompt_id = "p1".to_owned();
    prompt.prompt = format!("witness-prompt-marker {}", "q".repeat(5_000));
    let _ = fx.activity.ingest(prompt);
    let mut answer = tool(HookEvent::PostToolUse, "t9", "AskUserQuestion");
    answer.answer = "witness-answer-marker".to_owned();
    let _ = fx.activity.ingest(answer);

    let seen = format!("{:?}{:?}", fx.activity.ring(100), drain(&mut rx));
    assert!(!seen.contains("witness-prompt-marker"), "{seen}");
    assert!(!seen.contains("witness-answer-marker"), "{seen}");

    let mut stored = String::new();
    let mut stack = vec![paths::witness_dir(&fx.repo.common_dir())];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
                assert_eq!(mode, 0o600, "{}", path.display());
            }
            stored.push_str(&std::fs::read_to_string(path).unwrap_or_default());
        }
    }
    assert!(
        stored.contains("witness-prompt-marker"),
        "the witness holds the prompt"
    );
    assert!(
        stored.contains("witness-answer-marker"),
        "the witness holds the answer"
    );
    assert!(stored.chars().filter(|c| *c == 'q').count() <= 4_000);
}

/// Every witness file's text, concatenated.
fn witness_text(fx: &Fx) -> String {
    let dir = paths::witness_dir(&fx.repo.common_dir());
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        text.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
    }
    text
}

/// Witness route amendment, item 4: one activity event per session, `event`
/// and `tool_use_id`; a repeat changes no activity and adds only witness text.
#[test]
fn a_repeated_tool_event_adds_no_activity_but_its_witness_text() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PreToolUse, "t1", "AskUserQuestion"));
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PostToolUse, "t1", "AskUserQuestion"));
    let mut again = tool(HookEvent::PostToolUse, "t1", "AskUserQuestion");
    again.answer = "repeat-answer-marker".to_owned();
    let _ = fx.activity.ingest(again);

    let ring: Vec<_> = fx
        .activity
        .ring(10)
        .into_iter()
        .map(|event| (event.tool_use_id, event.phase))
        .collect();
    assert_eq!(
        ring,
        vec![
            ("t1".to_owned(), ToolPhase::Started),
            ("t1".to_owned(), ToolPhase::Finished)
        ]
    );
    let published = drain(&mut rx)
        .into_iter()
        .filter(|event| matches!(event, ServerEvent::Activity(_)))
        .count();
    assert_eq!(published, 2, "the repeat publishes nothing");
    assert!(witness_text(&fx).contains("repeat-answer-marker"));
}

/// Witness route amendment, item 7: a prompt that holds a client wrapper of a
/// machine-made turn is never witnessed, and the event still counts as activity.
#[test]
fn a_prompt_with_a_client_wrapper_is_not_witnessed() {
    let wrapped = [
        "<task-notification>\n<task-id>a1</task-id>\n</task-notification>",
        "<system-reminder>x</system-reminder>",
        "<local-command-caveat>x</local-command-caveat>",
        "<command-name>/loop</command-name>",
        "<cross-session-message from=\"s2\">x</cross-session-message>",
        "[SYSTEM NOTIFICATION - NOT USER INPUT]\nwake up",
    ];
    for (n, wrapper) in wrapped.iter().enumerate() {
        let fx = fx();
        let mut prompt = input(HookEvent::UserPromptSubmit);
        prompt.prompt_id = format!("p{n}");
        prompt.prompt = format!("machine-turn-marker before\n{wrapper}\nafter");
        let _ = fx.activity.ingest(prompt);
        assert_eq!(witness_text(&fx), "", "witnessed: {wrapper}");
        let session = fx.activity.session();
        assert!(session.last_hook_seen.is_some(), "no activity: {wrapper}");
        assert_eq!(session.state, SessionState::Working, "{wrapper}");
    }
    let fx = fx();
    let mut prompt = input(HookEvent::UserPromptSubmit);
    prompt.prompt_id = "typed".to_owned();
    prompt.prompt = "please approve, a <b>bold</b> SYSTEM NOTIFICATION aside".to_owned();
    let _ = fx.activity.ingest(prompt);
    assert!(witness_text(&fx).contains("bold</b> SYSTEM NOTIFICATION"));
}

// --- C-3088: binding and the session lock -------------------------------------------

/// C-3088: the first call names the session, takes its lock and binds the server.
#[test]
fn c3088_the_first_call_binds_the_session_and_writes_its_lock() {
    let fx = fx();
    assert!(!fx.activity.session().bound);
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    let snapshot = fx.activity.session();
    assert_eq!(snapshot.session_id.as_deref(), Some(SESSION));
    assert!(snapshot.bound);
    assert!(fx.session.is_bound());
    let lock_path = paths::session_lock_file(&fx.repo.common_dir(), SESSION).unwrap();
    let lock: SessionLock = runfiles::read_versioned(&lock_path, 1).unwrap();
    assert_eq!(lock.server_id, fx.config.server_id);
    assert_eq!(lock.schema_version, 1);
}

/// C-3085 and C-3088: the lock is mode 0600.
#[cfg(unix)]
#[test]
fn c3088_the_lock_file_is_mode_0600() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fx();
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    let lock_path = paths::session_lock_file(&fx.repo.common_dir(), SESSION).unwrap();
    assert_eq!(
        std::fs::metadata(lock_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

fn registration(server_id: &str, pid: u32, common: &TempRepo) -> Registration {
    Registration {
        schema_version: 1,
        server_id: server_id.to_owned(),
        epoch: "01JXXXXXXXXXXXXXXXXXXXXXXX".to_owned(),
        pid,
        ancestry: Vec::new(),
        port: 4000,
        hook_secret: "secret".to_owned(),
        worktree: common.root().display().to_string(),
        common_dir: common.common_dir().display().to_string(),
        session_id: Some(SESSION.to_owned()),
        client: None,
        started: "2026-12-05T10:00:00Z".to_owned(),
        api: ApiVersions {
            ws: 1,
            hook: 1,
            gate: 1,
        },
    }
}

fn hold_lock(fx: &Fx, server_id: &str, pid: u32) {
    let common = fx.repo.common_dir();
    runfiles::create_json(
        &paths::registration_file(&common, server_id).unwrap(),
        &registration(server_id, pid, &fx.repo),
    )
    .unwrap();
    runfiles::create_json(
        &paths::session_lock_file(&common, SESSION).unwrap(),
        &SessionLock {
            schema_version: 1,
            server_id: server_id.to_owned(),
        },
    )
    .unwrap();
}

/// C-3088: a server that finds its session's lock held by another live
/// server runs unbound, so it pushes nothing, and leaves the lock alone.
#[test]
fn c3088_a_lock_held_by_a_live_server_leaves_this_one_unbound() {
    let fx = fx();
    hold_lock(&fx, "other-server", std::process::id());
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    let snapshot = fx.activity.session();
    assert_eq!(snapshot.session_id.as_deref(), Some(SESSION));
    assert!(!snapshot.bound);
    let lock: SessionLock = runfiles::read_versioned(
        &paths::session_lock_file(&fx.repo.common_dir(), SESSION).unwrap(),
        1,
    )
    .unwrap();
    assert_eq!(lock.server_id, "other-server");
}

/// C-3088: a lock whose server is dead may be taken over.
#[test]
fn c3088_a_lock_of_a_dead_server_is_taken_over() {
    let fx = fx();
    hold_lock(&fx, "dead-server", 2_000_000_000);
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    assert!(fx.activity.session().bound);
    let lock: SessionLock = runfiles::read_versioned(
        &paths::session_lock_file(&fx.repo.common_dir(), SESSION).unwrap(),
        1,
    )
    .unwrap();
    assert_eq!(lock.server_id, fx.config.server_id);
}

// --- C-3046: session state ----------------------------------------------------------

/// C-3046: a prompt or a tool event is `working`, a stop is `idle`, and a
/// notification asking for input is `waiting`.
#[test]
fn c3046_the_session_state_follows_the_events() {
    let fx = fx();
    let state = |fx: &Fx| fx.activity.session().state;
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    assert_eq!(state(&fx), SessionState::Working);
    let _ = fx.activity.ingest(input(HookEvent::Stop));
    assert_eq!(state(&fx), SessionState::Idle);
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PreToolUse, "t1", "Read"));
    assert_eq!(state(&fx), SessionState::Working);
    for kind in ["agent_needs_input", "permission_prompt"] {
        let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
        let mut note = input(HookEvent::Notification);
        note.notification_type = kind.to_owned();
        let _ = fx.activity.ingest(note);
        assert_eq!(state(&fx), SessionState::Waiting, "{kind}");
    }
}

/// C-3046: every call stamps `last_hook_seen`.
#[test]
fn c3046_every_call_stamps_the_time_of_the_last_hook() {
    let fx = fx();
    assert!(fx.activity.session().last_hook_seen.is_none());
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    let seen = fx.activity.session().last_hook_seen.unwrap();
    seen.parse::<jiff::Timestamp>().unwrap();
}

/// C-3046 and C-3033: a state change is published as a `session` event.
#[test]
fn c3046_a_state_change_is_published_on_the_session_topic() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Session, "");
    let _ = fx.activity.ingest(input(HookEvent::UserPromptSubmit));
    let working = drain(&mut rx).into_iter().any(|event| {
        matches!(&event, ServerEvent::Session(session) if session.state == SessionState::Working)
    });
    assert!(working);
}

// --- C-3052: main thread only -------------------------------------------------------

/// C-3052 and C-3042: the glue hands a pending item to a main-thread call and
/// to no subagent call.
#[test]
fn c3052_ingest_hands_off_to_the_main_thread_only() {
    let repo = TempRepo::new();
    let state = ConsoleState::new(Config::new(repo.root(), repo.common_dir()));
    let item = state
        .inbox
        .create(hex::console::inbox::NewItem {
            id: format!("c{:026}", 1),
            kind: InboxKind::Comment,
            record: "docs/plan.md".to_owned(),
            anchor_id: None,
            thread: None,
            control: None,
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: "please look".to_owned(),
            credential: Credential::Paired,
        })
        .unwrap();
    let sub = HookInput {
        agent_id: "sub-1".to_owned(),
        ..input(HookEvent::PostToolBatch)
    };
    let from_sub = ingest(&state, sub);
    assert!(!context(&from_sub).contains(&item.id));
    let from_main = ingest(&state, input(HookEvent::PostToolBatch));
    let text = context(&from_main);
    assert!(text.contains(&item.id), "{text}");
    let hook = from_main.body().unwrap().get("hookSpecificOutput").unwrap();
    assert_eq!(hook["hookEventName"], "PostToolBatch");
}

// --- C-3039: ingest rate ------------------------------------------------------------

/// C-3039: more than 50 calls per second are dropped with an empty output and
/// counted.
#[test]
fn c3039_calls_over_50_per_second_are_dropped_and_counted() {
    let fx = fx();
    for n in 0..200 {
        let _ = fx
            .activity
            .ingest(tool(HookEvent::PreToolUse, &format!("t{n}"), "Read"));
    }
    assert!(
        fx.session.dropped() >= 100,
        "dropped {}",
        fx.session.dropped()
    );
    assert!(fx.activity.ring(500).len() < 200);
}

// --- C-3045: the ring and the summary -----------------------------------------------

/// C-3045 and C-3033: a tool call is a `started` event and then a `finished`
/// event of the same call.
#[test]
fn c3045_a_tool_call_runs_from_started_to_finished() {
    let fx = fx();
    let mut pre = tool(HookEvent::PreToolUse, "t1", "Read");
    pre.path = "src/lib.rs".to_owned();
    let _ = fx.activity.ingest(pre);
    let started = last_event(&fx);
    assert_eq!(started.tool_use_id, "t1");
    assert_eq!(started.tool_name, "Read");
    assert_eq!(started.phase, ToolPhase::Started);
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PostToolUse, "t1", "Read"));
    assert_eq!(last_event(&fx).phase, ToolPhase::Finished);
    assert_eq!(last_event(&fx).tool_use_id, "t1");
}

/// C-3041 and C-3045: a failed tool call is `failed`.
#[test]
fn c3045_a_failed_tool_call_is_failed() {
    let fx = fx();
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PreToolUse, "t1", "Bash"));
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PostToolUseFailure, "t1", "Bash"));
    assert_eq!(last_event(&fx).phase, ToolPhase::Failed);
}

/// C-3045: `ring` returns the newest events, oldest first.
#[test]
fn c3045_the_ring_returns_the_newest_events_oldest_first() {
    let fx = fx();
    for n in 1..=5 {
        let _ = fx
            .activity
            .ingest(tool(HookEvent::PreToolUse, &format!("t{n}"), "Read"));
    }
    let ids: Vec<String> = fx
        .activity
        .ring(3)
        .into_iter()
        .map(|e| e.tool_use_id)
        .collect();
    assert_eq!(ids, ["t3", "t4", "t5"]);
}

/// C-3045: the summary is the path.
#[test]
fn c3045_the_summary_is_the_path() {
    let fx = fx();
    let mut pre = tool(HookEvent::PreToolUse, "t1", "Edit");
    pre.path = "crates/hex/src/lib.rs".to_owned();
    pre.command = "ignored".to_owned();
    let _ = fx.activity.ingest(pre);
    assert_eq!(last_event(&fx).summary, "crates/hex/src/lib.rs");
}

/// C-3045: without a path the summary is the first line of the command.
#[test]
fn c3045_the_summary_is_the_first_command_line() {
    let fx = fx();
    let _ = fx
        .activity
        .ingest(command("t1", "cargo test -p hex\nsecond line"));
    assert_eq!(last_event(&fx).summary, "cargo test -p hex");
}

/// C-3045: a summary is cut at 200 characters.
#[test]
fn c3045_the_summary_is_cut_at_200_characters() {
    let fx = fx();
    let _ = fx
        .activity
        .ingest(command("t1", &format!("echo {}", "a".repeat(400))));
    let summary = last_event(&fx).summary;
    assert_eq!(summary.chars().count(), 200);
    assert!(summary.starts_with("echo aaa"));
}

/// C-3045: a command without a secret shape stays as it is.
#[test]
fn c3045_a_harmless_command_is_not_redacted() {
    let fx = fx();
    let _ = fx.activity.ingest(command("t1", "ls -la docs"));
    assert_eq!(last_event(&fx).summary, "ls -la docs");
}

/// The summary of `text`, with the secret absent from the ring and every
/// published event.
fn redacted(text: &str, secret: &str) -> String {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let _ = fx.activity.ingest(command("t1", text));
    let summary = last_event(&fx).summary;
    assert!(!summary.contains(secret), "{secret} survives in {summary}");
    assert!(summary.contains("[redacted]"), "{summary}");
    let seen = format!("{:?}{:?}", fx.activity.ring(10), drain(&mut rx));
    assert!(!seen.contains(secret), "{secret} reaches {seen}");
    summary
}

/// C-3045: `key=value` pairs whose key contains token, secret, password or key.
#[test]
fn c3045_key_value_pairs_with_a_secret_key_are_redacted() {
    for (text, secret) in [
        ("export API_TOKEN=tok-value-123", "tok-value-123"),
        ("deploy --client_secret=sec-value-123", "sec-value-123"),
        ("login password=pw-value-123", "pw-value-123"),
        ("run SSH_KEY=key-value-123 ./go", "key-value-123"),
    ] {
        let _ = redacted(text, secret);
    }
}

/// C-3045: bearer credentials.
#[test]
fn c3045_a_bearer_credential_is_redacted() {
    let _ = redacted(
        "curl -H 'Authorization: Bearer abcDEF123456xyz' https://x.test",
        "abcDEF123456xyz",
    );
}

/// C-3045: basic credentials.
#[test]
fn c3045_a_basic_credential_is_redacted() {
    let _ = redacted(
        "curl -H 'Authorization: Basic dXNlcjpwYXNzd29yZA==' https://x.test",
        "dXNlcjpwYXNzd29yZA==",
    );
}

/// C-3045: URL user-info.
#[test]
fn c3045_url_user_info_is_redacted() {
    let _ = redacted(
        "git clone https://alice:hunter2pass@example.test/repo.git",
        "hunter2pass",
    );
}

/// C-3045: URL query strings.
#[test]
fn c3045_a_url_query_string_is_redacted() {
    let _ = redacted(
        "curl https://example.test/api?session=abc123def456&x=1",
        "abc123def456",
    );
}

/// [`redacted`] for the fake token `prefix` + `body`, joined at run time so
/// no token-shaped literal sits in the source.
fn redacted_token(prefix: &str, body: &str) -> String {
    let token = format!("{prefix}{body}");
    redacted(&format!("echo {token}"), &token)
}

/// C-3045: GitHub personal access tokens, `ghp_`.
#[test]
fn c3045_a_ghp_token_is_redacted() {
    let _ = redacted_token("ghp_", "abcdefghijklmnopqrstuvwxyz0123456789");
}

/// C-3045: GitHub OAuth tokens, `gho_`.
#[test]
fn c3045_a_gho_token_is_redacted() {
    let _ = redacted_token("gho_", "abcdefghijklmnopqrstuvwxyz0123456789");
}

/// C-3045: fine-grained GitHub tokens, `github_pat_`.
#[test]
fn c3045_a_github_pat_token_is_redacted() {
    let _ = redacted_token(
        "github_pat_",
        "11ABCDEFG0abcdefghijkl_mnopqrstuvwxyz0123456789",
    );
}

/// C-3045: API keys with the `sk-` prefix.
#[test]
fn c3045_an_sk_token_is_redacted() {
    let _ = redacted_token("sk-", "abcdefghijklmnopqrstuvwxyz012345");
}

/// C-3045: Slack tokens, `xox`.
#[test]
fn c3045_an_xox_token_is_redacted() {
    let _ = redacted_token("xoxb-", "123456789012-abcdefghijklmnop");
}

/// C-3045: AWS access key ids, `AKIA`.
#[test]
fn c3045_an_akia_token_is_redacted() {
    let _ = redacted_token("AKIA", "IOSFODNN7EXAMPLE");
}

/// C-3045: the ring holds 2,000 events; the oldest go first. The clock is
/// injected and moves 25 ms per call, under the 50 per second limit (C-3039),
/// so no call drops and the test needs no wait.
#[test]
fn c3045_the_ring_holds_2000_events() {
    let repo = TempRepo::new();
    let config = Config::new(repo.root(), repo.common_dir());
    let hub = Arc::new(Hub::new());
    let base = Instant::now();
    let millis = Arc::new(AtomicU64::new(0));
    let clock = Arc::clone(&millis);
    let activity = Activity::with_clock(
        &config,
        Arc::new(SessionInfo::new()),
        hub,
        Arc::new(move || base + Duration::from_millis(clock.load(Ordering::Relaxed))),
    );
    for n in 0..2_010 {
        millis.fetch_add(25, Ordering::Relaxed);
        let _ = activity.ingest(tool(HookEvent::PreToolUse, &format!("tu-{n}"), "Read"));
    }
    let ring = activity.ring(5_000);
    assert_eq!(ring.len(), 2_000);
    assert_eq!(ring.first().unwrap().tool_use_id, "tu-10");
    assert_eq!(ring.last().unwrap().tool_use_id, "tu-2009");
}

/// C-3033 and C-3032: an event outside any plan is published on the activity
/// topic as the ring holds it.
#[test]
fn c3032_a_session_lane_event_is_published_on_the_activity_topic() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let _ = fx
        .activity
        .ingest(tool(HookEvent::PreToolUse, "t1", "Read"));
    let published: Vec<ActivityEvent> = drain(&mut rx)
        .into_iter()
        .filter_map(|event| match event {
            ServerEvent::Activity(event) => Some(event),
            _ => None,
        })
        .collect();
    assert_eq!(published, [last_event(&fx)]);
}

// --- C-3044: attribution ------------------------------------------------------------

fn agent_call(tool_use_id: &str, agent_type: &str, prompt: &str) -> HookInput {
    HookInput {
        subagent_type: agent_type.to_owned(),
        prompt: prompt.to_owned(),
        ..tool(HookEvent::PreToolUse, tool_use_id, "Agent")
    }
}

fn spawn(agent_id: &str, agent_type: &str) -> HookInput {
    HookInput {
        agent_id: agent_id.to_owned(),
        agent_type: agent_type.to_owned(),
        ..input(HookEvent::SubagentStart)
    }
}

fn agent_tool(agent_id: &str, tool_use_id: &str) -> HookInput {
    HookInput {
        agent_id: agent_id.to_owned(),
        path: "src/x.rs".to_owned(),
        ..tool(HookEvent::PreToolUse, tool_use_id, "Edit")
    }
}

fn step_prompt(step: &str) -> String {
    format!("Do the work.\nHex-Step: {step}\nThen report.\n")
}

/// The step of the newest event after `agent_id` runs one tool.
fn step_of(fx: &Fx, agent_id: &str, tool_use_id: &str) -> Option<String> {
    let _ = fx.activity.ingest(agent_tool(agent_id, tool_use_id));
    let event = last_event(fx);
    assert_eq!(event.tool_use_id, tool_use_id);
    assert_eq!(event.agent_id.as_deref(), Some(agent_id));
    event.step
}

/// C-3044 rule 1: the `Hex-Step:` line of an `Agent` prompt, the next
/// `SubagentStart` of that type and the agent's tool events carry the step.
#[test]
fn c3044_an_agent_prompt_step_follows_the_subagent() {
    let fx = fx();
    let _ = fx
        .activity
        .ingest(agent_call("tu1", "builder", &step_prompt("T5P4.1")));
    let _ = fx.activity.ingest(spawn("ag1", "builder"));
    assert_eq!(step_of(&fx, "ag1", "t-a").as_deref(), Some("T5P4.1"));
}

/// C-3044 rule 1: subagents of one type take the steps first in, first out;
/// another type has its own queue.
#[test]
fn c3044_subagents_take_steps_first_in_first_out_per_type() {
    let fx = fx();
    let _ = fx
        .activity
        .ingest(agent_call("tu1", "builder", &step_prompt("A")));
    let _ = fx
        .activity
        .ingest(agent_call("tu2", "builder", &step_prompt("B")));
    let _ = fx
        .activity
        .ingest(agent_call("tu3", "reviewer", &step_prompt("C")));
    let _ = fx.activity.ingest(spawn("ag-r", "reviewer"));
    let _ = fx.activity.ingest(spawn("ag-1", "builder"));
    let _ = fx.activity.ingest(spawn("ag-2", "builder"));
    assert_eq!(step_of(&fx, "ag-r", "t-r").as_deref(), Some("C"));
    assert_eq!(step_of(&fx, "ag-1", "t-1").as_deref(), Some("A"));
    assert_eq!(step_of(&fx, "ag-2", "t-2").as_deref(), Some("B"));
}

/// C-3044 and C-005: the `agent_result` of a finished `Agent` call corrects
/// the first-in-first-out guess, because `p-6.json` decided
/// `fifo_with_correction`.
#[test]
fn c3044_the_agent_result_corrects_the_fifo_guess() {
    let probe: Value = serde_json::from_slice(
        &std::fs::read(crate_dir().join("tests/probes/results/p-6.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(probe["decision"], "fifo_with_correction");

    let fx = fx();
    let _ = fx
        .activity
        .ingest(agent_call("tu1", "builder", &step_prompt("A")));
    let _ = fx
        .activity
        .ingest(agent_call("tu2", "builder", &step_prompt("B")));
    let _ = fx.activity.ingest(spawn("ag-x", "builder"));
    let _ = fx.activity.ingest(spawn("ag-y", "builder"));
    let done = HookInput {
        agent_result: "ag-y".to_owned(),
        ..tool(HookEvent::PostToolUse, "tu1", "Agent")
    };
    let _ = fx.activity.ingest(done);
    assert_eq!(step_of(&fx, "ag-y", "t-y").as_deref(), Some("A"));
}

/// C-3044: a `Hex-Step:` that is not a line of its own is not a step.
#[test]
fn c3044_a_step_marker_inside_a_sentence_is_not_a_step() {
    let fx = fx();
    let _ = fx.activity.ingest(agent_call(
        "tu1",
        "builder",
        "please note Hex-Step: T9 is inline",
    ));
    let _ = fx.activity.ingest(spawn("ag1", "builder"));
    assert_eq!(step_of(&fx, "ag1", "t-a"), None);
}

/// C-3044 rule 3: a tool event outside a hex worktree, with no agent, is the
/// session lane: no step and no agent.
#[test]
fn c3044_an_event_outside_the_dag_is_the_session_lane() {
    let fx = fx();
    let mut pre = tool(HookEvent::PreToolUse, "t1", "Read");
    pre.cwd = "/tmp/elsewhere".to_owned();
    let _ = fx.activity.ingest(pre);
    let event = last_event(&fx);
    assert_eq!(event.step, None);
    assert_eq!(event.agent_id, None);
}

/// C-3044 rule 2: a tool event whose `cwd` lies in a worktree of the active
/// plan takes that pipeline's first open step, and an agent started there
/// publishes the pipeline; an event elsewhere stays on the session lane.
#[test]
fn c3044_a_cwd_in_a_plan_worktree_places_the_event_and_the_agent() {
    let fx = fx();
    fx.activity.set_placer(Arc::new(|cwd| {
        cwd.starts_with("/wt/p1")
            .then(|| ("P1".to_owned(), Some("P1.2".to_owned())))
    }));
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let mut inside = tool(HookEvent::PreToolUse, "t1", "Read");
    inside.cwd = "/wt/p1/src".to_owned();
    let _ = fx.activity.ingest(inside);
    assert_eq!(last_event(&fx).step.as_deref(), Some("P1.2"));
    let mut outside = tool(HookEvent::PreToolUse, "t2", "Read");
    outside.cwd = "/tmp/elsewhere".to_owned();
    let _ = fx.activity.ingest(outside);
    assert_eq!(last_event(&fx).step, None);
    let mut start = spawn("ag1", "builder");
    start.cwd = "/wt/p1".to_owned();
    let _ = fx.activity.ingest(start);
    let placed: Vec<(Option<String>, Option<String>)> = drain(&mut rx)
        .into_iter()
        .filter_map(|event| match event {
            ServerEvent::Agent(agent) => Some((agent.pipeline, agent.step)),
            _ => None,
        })
        .collect();
    assert_eq!(placed, [(Some("P1".to_owned()), Some("P1.2".to_owned()))]);
}

/// C-3044 and C-3033: a `SubagentStart` and a `SubagentStop` become `agent`
/// events on the session lane.
#[test]
fn c3044_subagent_start_and_stop_publish_agent_events() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let _ = fx.activity.ingest(spawn("ag1", "builder"));
    let stop = HookInput {
        agent_id: "ag1".to_owned(),
        agent_type: "builder".to_owned(),
        ..input(HookEvent::SubagentStop)
    };
    let _ = fx.activity.ingest(stop);
    let phases: Vec<AgentPhase> = drain(&mut rx)
        .into_iter()
        .filter_map(|event| match event {
            ServerEvent::Agent(agent) if agent.agent_id == "ag1" => Some(agent.phase),
            _ => None,
        })
        .collect();
    assert_eq!(phases, [AgentPhase::Started, AgentPhase::Stopped]);
}

/// C-3044: without a `SubagentStart`, an agent's first tool event starts it.
#[test]
fn c3044_the_first_tool_event_of_an_unseen_agent_starts_it() {
    let fx = fx();
    let mut rx = fx.hub.subscribe(Topic::Activity, "");
    let _ = fx.activity.ingest(agent_tool("ag9", "t1"));
    let started = drain(&mut rx).into_iter().any(|event| {
        matches!(&event, ServerEvent::Agent(agent) if agent.agent_id == "ag9" && agent.phase == AgentPhase::Started)
    });
    assert!(started);
}
