//! Contract tests of the console core: the hub, the run files, the route
//! table, the error mapping, the hook output merge and the ingest glue. They
//! hold for every later pipeline and need no server.

use std::collections::BTreeMap;
use std::sync::Arc;

use hex::console::error::{Error, ErrorClass, MAX_TOOL_TEXT_BYTES};
use hex::console::hub::{Hub, SnapshotBody};
use hex::console::model::{HookEvent, HookOutput, Registration, SessionLock};
use hex::console::proto::{Notice, NoticeLevel, PlanStateData, RecordChanged, ServerEvent, Topic};
use hex::console::routes::{self, Route, RouteClass};
use hex::console::runfiles::{self, RunFileError};
use hex::console::{Config, ConsoleState, SessionInfo, ingest};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

// --- C-001: the wiring compiles ----------------------------------------------------

/// Every pipeline handle and the ingest glue exist with the signatures the
/// pipelines will fill in; this test only names them.
#[test]
fn the_wiring_compiles() {
    let state: fn(Config) -> ConsoleState = ConsoleState::new;
    let glue: fn(&ConsoleState, hex::console::model::HookInput) -> HookOutput = ingest;
    let router: fn(Arc<ConsoleState>) -> axum::Router = hex::console::http::router;
    std::hint::black_box((state, glue, router, SessionInfo::new()));
    let config = Config::new("/w", "/w/.git");
    assert_eq!(config.port, 0);
    assert!(!config.read_only);
}

// --- hub ---------------------------------------------------------------------------

fn changed(path: &str, rev: &str) -> ServerEvent {
    ServerEvent::RecordChanged(RecordChanged {
        path: path.to_owned(),
        rev: rev.to_owned(),
        order: Vec::new(),
        blocks: Vec::new(),
    })
}

fn notice() -> ServerEvent {
    ServerEvent::Notice(Notice {
        level: NoticeLevel::Info,
        message: "hi".to_owned(),
    })
}

#[test]
fn the_hub_fans_out_to_every_subscriber_of_a_key_only() {
    let hub = Hub::new();
    let mut a = hub.subscribe(Topic::Record, "a.md");
    let mut b = hub.subscribe(Topic::Record, "a.md");
    let mut other = hub.subscribe(Topic::Record, "b.md");
    hub.publish(Topic::Record, "a.md", changed("a.md", "r1"));
    for receiver in [&mut a, &mut b] {
        let got = receiver
            .try_recv()
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(got.rev.as_deref(), Some("r1"));
        assert_eq!(got.key, "a.md");
    }
    assert!(matches!(other.try_recv(), Err(TryRecvError::Empty)));
    assert_eq!(hub.subscribers(Topic::Record, "a.md"), 2);
}

#[test]
fn an_unkeyed_topic_ignores_the_key() {
    let hub = Hub::new();
    let mut inbox = hub.subscribe(Topic::Inbox, "");
    hub.publish(Topic::Inbox, "anything", notice());
    let got = inbox.try_recv().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(got.key, "");
}

#[test]
fn the_rev_follows_the_topic_rules() {
    let hub = Hub::new();
    assert_eq!(hub.rev(Topic::Record, "a.md"), None);
    hub.publish(Topic::Record, "a.md", changed("a.md", "r1"));
    assert_eq!(hub.rev(Topic::Record, "a.md").as_deref(), Some("r1"));
    hub.publish(Topic::Record, "a.md", changed("a.md", "r2"));
    assert_eq!(hub.rev(Topic::Record, "a.md").as_deref(), Some("r2"));
    hub.publish(
        Topic::Record,
        "a.md",
        ServerEvent::RecordRemoved(hex::console::proto::RecordRemoved {
            path: "a.md".to_owned(),
        }),
    );
    assert_eq!(hub.rev(Topic::Record, "a.md"), None);
    hub.publish(Topic::Inbox, "", notice());
    hub.publish(Topic::Inbox, "", notice());
    assert_eq!(hub.rev(Topic::Inbox, "").as_deref(), Some("2"));
    let plan = ServerEvent::PlanState(PlanStateData {
        path: "p.md".to_owned(),
        rev: "p1".to_owned(),
        pipelines: BTreeMap::new(),
        steps: BTreeMap::new(),
        critical_path: Vec::new(),
    });
    hub.publish(Topic::Plan, "p.md", plan);
    assert_eq!(hub.rev(Topic::Plan, "p.md").as_deref(), Some("p1"));
}

#[test]
fn a_slow_subscriber_lags_and_the_others_do_not() {
    let hub = Hub::with_capacity(2);
    let mut slow = hub.subscribe(Topic::Activity, "");
    for _ in 0..5 {
        hub.publish(Topic::Activity, "", notice());
    }
    match slow.try_recv() {
        Err(TryRecvError::Lagged(missed)) => assert!(missed >= 3, "missed {missed}"),
        other => panic!("expected Lagged, got {other:?}"),
    }
    let mut fresh = hub.subscribe(Topic::Activity, "");
    hub.publish(Topic::Activity, "", notice());
    assert!(fresh.try_recv().is_ok());
}

#[test]
fn a_topic_without_listeners_costs_only_a_revision() {
    let hub = Hub::new();
    hub.publish(Topic::Activity, "", notice());
    assert_eq!(hub.subscribers(Topic::Activity, ""), 0);
    assert_eq!(hub.rev(Topic::Activity, "").as_deref(), Some("1"));
}

#[test]
fn a_closed_hub_channel_ends_the_receiver() {
    let hub = Hub::new();
    let mut receiver = hub.subscribe(Topic::Session, "");
    drop(hub);
    console_common::block_on(async move {
        assert!(matches!(receiver.recv().await, Err(RecvError::Closed)));
    });
}

#[test]
fn snapshots_answer_unchanged_full_or_refetch() {
    let hub = Hub::new();
    assert_eq!(
        hub.snapshot(Topic::Record, "a.md", None)
            .err()
            .map(|error| error.class),
        Some(ErrorClass::Unavailable)
    );
    hub.register_snapshot(
        Topic::Record,
        Arc::new(|key| {
            let state = if key == "big.md" {
                json!({"text": "x".repeat(300 * 1024)})
            } else {
                json!({"text": "small"})
            };
            Ok(hex::console::hub::ProviderState {
                rev: Some("r9".to_owned()),
                state,
            })
        }),
    );
    let full = hub
        .snapshot(Topic::Record, "a.md", Some("old"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(full.body, SnapshotBody::Full(_)));
    let same = hub
        .snapshot(Topic::Record, "a.md", Some("r9"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(same.body, SnapshotBody::Unchanged);
    let big = hub
        .snapshot(Topic::Record, "big.md", None)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(big.body, SnapshotBody::Refetch);
}

// --- run files ---------------------------------------------------------------------

fn registration() -> Registration {
    serde_json::from_value(json!({
        "server_id": "s1", "epoch": "e1", "pid": 1, "ancestry": [], "port": 1234,
        "hook_secret": "x", "worktree": "/w", "common_dir": "/w/.git",
        "session_id": null, "started": "2026-12-05T00:00:00Z",
        "api": {"ws": 1, "hook": 1, "gate": 1}
    }))
    .unwrap_or_else(|error| panic!("a registration parses: {error}"))
}

#[test]
fn a_create_is_exclusive_and_writes_nothing_the_second_time() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let path = dir.path().join("run").join("lock.json");
    let first = SessionLock {
        schema_version: 1,
        server_id: "one".to_owned(),
    };
    runfiles::create_json(&path, &first).unwrap_or_else(|e| panic!("{e}"));
    let second = SessionLock {
        schema_version: 1,
        server_id: "two".to_owned(),
    };
    assert!(matches!(
        runfiles::create_json(&path, &second),
        Err(RunFileError::Exists(_))
    ));
    let back: SessionLock = runfiles::read_versioned(&path, 1).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.server_id, "one");
}

#[test]
fn a_replace_swaps_the_content_and_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let path = dir.path().join("reg.json");
    runfiles::replace_json(&path, &registration()).unwrap_or_else(|e| panic!("{e}"));
    let mut changed = registration();
    changed.port = 4321;
    runfiles::replace_json(&path, &changed).unwrap_or_else(|e| panic!("{e}"));
    let back: Registration = runfiles::read_versioned(&path, 1).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(back.port, 4321);
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap_or_else(|e| panic!("{e}"))
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    assert_eq!(names.len(), 1, "only the target remains: {names:?}");
}

#[cfg(unix)]
#[test]
fn files_are_private_and_dirs_are_0700() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let nested = dir.path().join("a").join("b");
    let path = nested.join("f.json");
    runfiles::create_excl(&path, b"{}\n").unwrap_or_else(|e| panic!("{e}"));
    let mode = |p: &std::path::Path| {
        std::fs::metadata(p)
            .unwrap_or_else(|e| panic!("{e}"))
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&path), 0o600);
    assert_eq!(mode(&nested), 0o700);
    assert!(runfiles::modes_enforced(dir.path()));
}

#[test]
fn a_newer_version_is_refused_and_left_untouched() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let path = dir.path().join("lock.json");
    let text = "{\"schema_version\": 9, \"server_id\": \"x\"}\n";
    std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
    let refused = runfiles::read_versioned::<SessionLock>(&path, 1);
    assert!(matches!(
        refused,
        Err(RunFileError::TooNew {
            found: 9,
            supported: 1,
            ..
        })
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), text);
}

#[test]
fn a_missing_or_corrupt_file_has_its_own_error() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("{e}"));
    let path = dir.path().join("nope.json");
    assert!(matches!(
        runfiles::read_versioned::<SessionLock>(&path, 1),
        Err(RunFileError::Missing(_))
    ));
    std::fs::write(&path, "not json").unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(
        runfiles::read_versioned::<SessionLock>(&path, 1),
        Err(RunFileError::Corrupt { .. })
    ));
    runfiles::remove(&path).unwrap_or_else(|e| panic!("{e}"));
    runfiles::remove(&path).unwrap_or_else(|e| panic!("a second remove is fine: {e}"));
}

// --- route table -------------------------------------------------------------------

#[test]
fn every_path_has_its_credential_class() {
    let table: &[(&str, RouteClass)] = &[
        ("/", RouteClass::Read),
        ("/auth", RouteClass::Auth),
        ("/r/docs/plans/p.md", RouteClass::Read),
        ("/r/docs/plans/p.md/dag", RouteClass::Read),
        ("/r/docs/plans/p.md/step/T1P1", RouteClass::Read),
        ("/r/docs/plans/p.md/threads", RouteClass::Read),
        ("/t/t01", RouteClass::Read),
        ("/inbox", RouteClass::Read),
        ("/inbox/c01", RouteClass::Read),
        ("/activity", RouteClass::Read),
        ("/gallery", RouteClass::Read),
        ("/f/img/a.png", RouteClass::Read),
        ("/assets/abc123/app.js", RouteClass::Asset),
        ("/d/0123456789abcdef/frame.html", RouteClass::Frame),
        ("/d/0123456789abcdef/mermaid.js", RouteClass::Frame),
        ("/d/0123456789abcdef/boot.js", RouteClass::Frame),
        ("/ws/v1", RouteClass::Input),
        ("/hook/v1/ingest", RouteClass::Hook),
        ("/gate/v1/envelope", RouteClass::Gate),
        ("/healthz", RouteClass::Read),
    ];
    for (path, class) in table {
        assert_eq!(routes::classify(path), Some(*class), "{path}");
    }
}

#[test]
fn unknown_paths_are_not_routes() {
    for path in [
        "/nope",
        "/r/readme.txt",
        "/r/a.md/unknown",
        "/hook/v1",
        "/gate/v1/",
        "/ws",
        "/t/",
        "/d",
        "/d/",
        "/d/0123456789abcdef",
        "/d/0123456789abcdef/other.js",
        "/d/0123456789abcdef/frame.html/x",
        "/d/0123456789abcdef/frame.html/",
        "/d/0123456789abcdef/../frame.html",
        "/d/0123456789abcdef%2fframe.html",
        "/d/0123456789abcdef//frame.html",
        "/d//frame.html",
        "/d/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.html",
        "no-slash",
        "",
    ] {
        assert!(routes::parse(path).is_none(), "{path} should not route");
    }
}

#[test]
fn a_record_path_ends_at_the_first_md_segment() {
    assert_eq!(
        routes::parse("/r/a/b.md/step/s1"),
        Some(Route::RecordStep {
            path: "a/b.md".to_owned(),
            step: "s1".to_owned()
        })
    );
}

#[test]
fn actions_map_to_their_class() {
    use hex::console::proto::{ClientAction, Press, Subscription};
    let subscribe = ClientAction::Subscribe(Subscription {
        topic: Topic::Inbox,
        key: None,
        rev: None,
    });
    assert_eq!(RouteClass::for_action(&subscribe, false), RouteClass::Read);
    let press = ClientAction::Press(Press {
        path: "p.md".to_owned(),
        control: "c".to_owned(),
    });
    assert_eq!(RouteClass::for_action(&press, false), RouteClass::Input);
    assert_eq!(
        RouteClass::for_action(&ClientAction::Unknown, false),
        RouteClass::Read
    );
}

#[test]
fn the_base_url_is_the_ipv4_loopback() {
    assert_eq!(routes::base_url(4321), "http://127.0.0.1:4321");
}

// --- errors ------------------------------------------------------------------------

#[test]
fn error_classes_map_to_status_and_retry() {
    let table = [
        (ErrorClass::InvalidInput, 400, false),
        (ErrorClass::Unauthorized, 401, false),
        (ErrorClass::Policy, 403, false),
        (ErrorClass::NotFound, 404, false),
        (ErrorClass::Conflict, 409, false),
        (ErrorClass::RateLimited, 429, true),
        (ErrorClass::Internal, 500, false),
        (ErrorClass::Unavailable, 503, true),
        (ErrorClass::Timeout, 504, true),
    ];
    assert_eq!(table.len(), ErrorClass::ALL.len());
    for (class, status, retry) in table {
        assert_eq!(class.http_status(), status, "{class}");
        assert_eq!(class.retryable(), retry, "{class}");
    }
}

#[test]
fn tool_text_names_class_and_retry_and_is_bounded() {
    let text = Error::rate_limited("slow down", 1).tool_text();
    assert_eq!(text, "rate_limited (retryable): slow down");
    let long = Error::internal("x".repeat(MAX_TOOL_TEXT_BYTES * 2)).tool_text();
    assert!(long.len() <= MAX_TOOL_TEXT_BYTES);
    let body = serde_json::to_value(Error::not_found("gone").with_hint("list first").to_body())
        .unwrap_or(Value::Null);
    assert_eq!(body["error"]["class"], "not_found");
    assert_eq!(body["error"]["retryable"], false);
    assert_eq!(body["error"]["hint"], "list first");
    assert_eq!(body["schema_version"], 1);
}

// --- hook output -------------------------------------------------------------------

#[test]
fn merging_joins_context_and_keeps_the_first_decision() {
    let a = HookOutput::additional_context(HookEvent::Stop, "one");
    let b = HookOutput::additional_context(HookEvent::Stop, "two");
    assert_eq!(a.merge(b).context_text(), Some("one\ntwo"));
    let empty = HookOutput::empty();
    assert!(empty.is_empty());
    assert_eq!(empty.to_text(), "");
    let block = HookOutput::block("because");
    let kept = block.clone().merge(HookOutput::block("other"));
    assert_eq!(kept.body(), block.body());
    assert!(HookOutput::empty().merge(HookOutput::empty()).is_empty());
}

#[test]
fn retargeting_changes_only_the_event_name() {
    let out =
        HookOutput::additional_context(HookEvent::PostToolBatch, "x").retarget(HookEvent::Stop);
    assert_eq!(
        out.body()
            .and_then(|body| body["hookSpecificOutput"]["hookEventName"].as_str()),
        Some("Stop")
    );
    assert_eq!(out.context_text(), Some("x"));
    assert!(
        HookOutput::block("r")
            .retarget(HookEvent::Stop)
            .body()
            .is_some()
    );
}

#[test]
fn a_hook_input_parses_with_empty_strings_for_absent_fields() {
    let input: hex::console::model::HookInput = serde_json::from_value(json!({
        "v": 1, "event": "PostToolUse", "session_id": "s", "tool_name": "Bash"
    }))
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(input.is_main_thread());
    assert!(!input.stop_hook_active());
    assert_eq!(input.path, "");
}

#[test]
fn an_agent_comment_is_told_to_the_inbox_topic_and_a_human_one_is_not() {
    use hex::console::model::{Author, CommentCredential, CommentEvent, CommentKind};
    use hex::console::proto::CommentPush;
    let hub = Hub::new();
    let mut comments = hub.subscribe(Topic::Comments, "r.md");
    let mut inbox = hub.subscribe(Topic::Inbox, "");
    let push = |author: Author, id: &str| {
        ServerEvent::Comment(Box::new(CommentPush {
            event: CommentEvent {
                schema_version: 1,
                id: id.to_owned(),
                thread: "t1".to_owned(),
                kind: CommentKind::Reply,
                record: "r.md".to_owned(),
                anchor: None,
                body: "\n  first line\nsecond".to_owned(),
                author,
                credential: CommentCredential::Agent,
                worktree: String::new(),
                branch: String::new(),
                created: "2026-12-08T10:00:00Z".to_owned(),
                to: None,
            },
            anchor_state: None,
        }))
    };
    hub.publish(Topic::Comments, "r.md", push(Author::Human, "c1"));
    assert!(matches!(inbox.try_recv(), Err(TryRecvError::Empty)));
    hub.publish(Topic::Comments, "r.md", push(Author::Agent, "c2"));
    assert!(comments.try_recv().is_ok() && comments.try_recv().is_ok());
    let got = inbox.try_recv().unwrap_or_else(|error| panic!("{error}"));
    let ServerEvent::ThreadReply(reply) = &got.event else {
        panic!("{:?}", got.event);
    };
    assert_eq!(
        (
            reply.thread.as_str(),
            reply.id.as_str(),
            reply.excerpt.as_str()
        ),
        ("t1", "c2", "first line")
    );
}
