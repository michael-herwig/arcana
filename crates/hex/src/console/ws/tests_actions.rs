//! Client actions, limits and close codes against the same axum harness as
//! `tests.rs`: real stores under a temp directory, a blocking client.

use std::io::Read;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;

use super::actions::{self, sha256_hex};
use super::conn::Window;
use super::env::{Env, Slots};
use super::tests::{
    Fixture, Ws, action, blocking, close_code, connect, fixture, fixture_with, hello, recv, send,
    snapshot_of, try_connect, until,
};
use crate::console::comments::CommentMeta;
use crate::console::inbox::NewItem;
use crate::console::model::{Author, CommentCredential, Credential, InboxKind, Rung};
use crate::console::proto::{
    ClientAction, CommentCreate, Notice, NoticeLevel, ServerEvent, Topic, WS_PATH, limits,
};
use crate::console::render::{RenderCtx, render_record};

const RECORD: &str = "docs/a.md";
const TEXT: &str = "# Title\n\nThe quick brown fox jumps.\n";

fn hello_with(ws: &mut Ws, subscriptions: &Value, pending: &[&str]) {
    assert_eq!(recv(ws)["type"], "welcome");
    send(
        ws,
        &action(
            "h1",
            "hello",
            &json!({"subscriptions": subscriptions, "pending_actions": pending}),
        ),
    );
}

/// Reads until the ack of `re` and one frame of each type in `want` are in.
fn gather(ws: &mut Ws, re: &str, want: &[&str]) -> Vec<Value> {
    let mut seen: Vec<Value> = Vec::new();
    let mut acked = false;
    let mut missing: Vec<&str> = want.to_vec();
    while !acked || !missing.is_empty() {
        let frame = recv(ws);
        acked |= frame["type"] == "ack" && frame["re"] == re;
        if let Some(at) = missing.iter().position(|ty| frame["type"] == *ty) {
            missing.remove(at);
        }
        seen.push(frame);
    }
    seen
}

fn ack<'a>(frames: &'a [Value], re: &str) -> &'a Value {
    frames
        .iter()
        .find(|frame| frame["type"] == "ack" && frame["re"] == re)
        .expect("the ack")
}

fn class(ack: &Value) -> &str {
    ack["error"]["class"].as_str().unwrap_or_default()
}

fn count(frames: &[Value], ty: &str) -> usize {
    frames.iter().filter(|frame| frame["type"] == ty).count()
}

/// The `comment.create` data for the fox in the fixture record, written to disk.
fn comment_data(fx: &Fixture) -> Value {
    let path = fx.dir.path().join(RECORD);
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(&path, TEXT).expect("record");
    let block = render_record(TEXT, &RenderCtx::new(RECORD))
        .blocks
        .into_iter()
        .find(|block| block.text_nodes.concat().contains("quick brown fox"))
        .expect("the paragraph");
    let text = block.text_nodes.concat();
    let start = text.find("quick brown fox").expect("start");
    json!({
        "path": RECORD, "rev": sha256_hex(TEXT.as_bytes()),
        "proj_version": 1, "block": block.key, "exact": "quick brown fox",
        "prefix": "The ", "suffix": " jumps.", "start": start, "end": start + 15,
        "body": "Why a fox?"
    })
}

fn press(id: &str) -> Value {
    action(
        id,
        "press",
        &json!({"path": "docs/a.md", "control": "approve"}),
    )
}

#[test]
fn the_window_admits_twenty_a_second() {
    let t0 = Instant::now();
    let mut window = Window::default();
    assert!((0..20).all(|_| window.admit(t0)));
    assert!(!window.admit(t0));
    assert!(!window.admit(t0 + Duration::from_millis(999)));
    assert!(window.admit(t0 + Duration::from_secs(1)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_creates_its_item_named_by_the_action_id_and_a_repeat_adds_none() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([{"topic": "inbox"}]));
        until(&mut ws, |f| snapshot_of(f, "inbox"));
        send(&mut ws, &press("p1"));
        let mut seen = gather(&mut ws, "p1", &["inbox.item"]);
        send(&mut ws, &press("p1"));
        seen.extend(gather(&mut ws, "p1", &[]));
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        seen.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        seen
    })
    .await;
    let item = frames
        .iter()
        .find(|f| f["type"] == "inbox.item")
        .expect("item");
    assert_eq!(item["data"]["id"], "p1");
    assert_eq!(item["data"]["kind"], "press");
    assert_eq!(item["data"]["state"], "pending");
    assert!(item["data"].get("body").is_none());
    let acks: Vec<_> = frames.iter().filter(|f| f["type"] == "ack").collect();
    assert_eq!(acks.len(), 2);
    assert!(
        acks.iter()
            .all(|a| a["ok"] == true && a["outcome"] == "applied")
    );
    assert_eq!(count(&frames, "inbox.item"), 1, "no second item");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_comment_writes_its_event_then_its_item_and_a_reply_adds_one_but_resolve_none() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    let state = fx.state.clone();
    let (first, reply, resolved) = blocking(move || {
        let mut ws = connect(addr);
        hello(
            &mut ws,
            &json!([{"topic": "comments", "key": RECORD}, {"topic": "inbox"}]),
        );
        until(&mut ws, |f| f["seq"] == 3);
        send(&mut ws, &action("01JEB0001", "comment.create", &data));
        let first = gather(&mut ws, "01JEB0001", &["comment", "inbox.item"]);
        let thread = first
            .iter()
            .find(|f| f["type"] == "comment")
            .expect("comment")["data"]["thread"]
            .as_str()
            .expect("thread")
            .to_owned();
        send(
            &mut ws,
            &action(
                "01JEB0002",
                "comment.reply",
                &json!({"thread": thread, "body": "and another"}),
            ),
        );
        let reply = gather(&mut ws, "01JEB0002", &["comment", "inbox.item"]);
        send(
            &mut ws,
            &action("01JEB0003", "thread.resolve", &json!({"thread": thread})),
        );
        let mut resolved = gather(&mut ws, "01JEB0003", &["thread.state"]);
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        resolved.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        (first, reply, resolved)
    })
    .await;
    assert_eq!(ack(&first, "01JEB0001")["outcome"], "applied");
    let at = |frames: &[Value], ty: &str| frames.iter().position(|f| f["type"] == ty);
    assert!(at(&first, "comment") < at(&first, "inbox.item") || at(&first, "inbox.item").is_none());
    let comment = &first[at(&first, "comment").expect("comment")];
    assert_eq!(comment["data"]["id"], "c01JEB0001");
    assert_eq!(comment["data"]["thread"], "t01JEB0001");
    assert_eq!(comment["data"]["anchor_state"], "anchored");
    let item = &first[at(&first, "inbox.item").expect("item")];
    assert_eq!(
        item["data"]["id"], "c01JEB0001",
        "the item shares the event's id"
    );
    assert_eq!(item["data"]["kind"], "comment");
    assert_eq!(item["data"]["thread"], "t01JEB0001");
    let reply_item = &reply[at(&reply, "inbox.item").expect("reply item")];
    assert_eq!(reply_item["data"]["kind"], "reply");
    let reply_event = &reply[at(&reply, "comment").expect("reply event")];
    assert_eq!(reply_event["data"]["anchor_state"], "anchored");
    let state_event = &resolved[at(&resolved, "thread.state").expect("thread.state")];
    assert_eq!(state_event["data"]["state"], "resolved");
    assert_eq!(
        count(&resolved, "inbox.item"),
        0,
        "resolving creates no item"
    );
    let thread = state.comments.thread("t01JEB0001").expect("thread");
    assert_eq!(thread.events.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reply_to_a_resolved_thread_is_a_conflict() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    let reply = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        send(&mut ws, &action("01JEB0001", "comment.create", &data));
        gather(&mut ws, "01JEB0001", &[]);
        send(
            &mut ws,
            &action(
                "01JEB0002",
                "thread.resolve",
                &json!({"thread": "t01JEB0001"}),
            ),
        );
        gather(&mut ws, "01JEB0002", &[]);
        send(
            &mut ws,
            &action(
                "01JEB0003",
                "comment.reply",
                &json!({"thread": "t01JEB0001", "body": "late"}),
            ),
        );
        gather(&mut ws, "01JEB0003", &[])
    })
    .await;
    let reply = ack(&reply, "01JEB0003");
    assert_eq!(
        (class(reply), reply["outcome"].as_str()),
        ("conflict", Some("not_applied"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stale_comment_is_a_conflict_that_writes_and_pushes_nothing() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let good = comment_data(&fx);
    let mut stale_rev = good.clone();
    stale_rev["rev"] = json!("not-the-rev");
    let mut moved = good;
    moved["exact"] = json!("slow brown fox");
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(
            &mut ws,
            &json!([{"topic": "comments", "key": RECORD}, {"topic": "inbox"}]),
        );
        until(&mut ws, |f| f["seq"] == 3);
        let mut seen = Vec::new();
        for (id, data) in [("c1", &stale_rev), ("c2", &moved)] {
            send(&mut ws, &action(id, "comment.create", data));
            seen.extend(gather(&mut ws, id, &[]));
        }
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        seen.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        seen
    })
    .await;
    for id in ["c1", "c2"] {
        let refused = ack(&frames, id);
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["outcome"], "not_applied");
        assert_eq!(class(refused), "conflict");
        assert_eq!(refused["error"]["retryable"], false);
    }
    assert_eq!(count(&frames, "comment") + count(&frames, "inbox.item"), 0);
    assert_eq!(fx.state.comments.threads(RECORD).expect("threads").len(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_comment_is_applied_with_one_event_and_one_item() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(
            &mut ws,
            &json!([{"topic": "comments", "key": RECORD}, {"topic": "inbox"}]),
        );
        until(&mut ws, |f| f["seq"] == 3);
        send(&mut ws, &action("01JEB0001", "comment.create", &data));
        let mut seen = gather(&mut ws, "01JEB0001", &["comment", "inbox.item"]);
        send(&mut ws, &action("01JEB0001", "comment.create", &data));
        seen.extend(gather(&mut ws, "01JEB0001", &[]));
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        seen.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        seen
    })
    .await;
    let acks: Vec<_> = frames.iter().filter(|f| f["type"] == "ack").collect();
    assert!(acks.iter().all(|a| a["outcome"] == "applied"));
    assert_eq!(
        (count(&frames, "comment"), count(&frames, "inbox.item")),
        (1, 1)
    );
    assert_eq!(
        fx.state.comments.threads(RECORD).expect("threads")[0]
            .events
            .len(),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn withdraw_applies_while_pending_and_conflicts_after_the_hand_off() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let state = fx.state.clone();
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([{"topic": "inbox"}]));
        until(&mut ws, |f| snapshot_of(f, "inbox"));
        let mut seen = Vec::new();
        for id in ["p1", "p2"] {
            send(&mut ws, &press(id));
            seen.extend(gather(&mut ws, id, &["inbox.item"]));
        }
        send(
            &mut ws,
            &action("w1", "inbox.withdraw", &json!({"id": "p1"})),
        );
        seen.extend(gather(&mut ws, "w1", &["inbox.item"]));
        assert!(
            state.inbox.hand_off(Rung::R1, "").is_some(),
            "p2 is handed off"
        );
        send(
            &mut ws,
            &action("w2", "inbox.withdraw", &json!({"id": "p2"})),
        );
        seen.extend(gather(&mut ws, "w2", &[]));
        seen
    })
    .await;
    assert_eq!(ack(&frames, "w1")["outcome"], "applied");
    assert!(
        frames
            .iter()
            .any(|f| f["type"] == "inbox.item" && f["data"]["state"] == "withdrawn")
    );
    let late = ack(&frames, "w2");
    assert_eq!(
        (class(late), late["outcome"].as_str()),
        ("conflict", Some("not_applied"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn reassign_to_another_session_needs_the_gate_and_a_session_name() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        send(&mut ws, &press("p1"));
        let mut seen = gather(&mut ws, "p1", &[]);
        send(
            &mut ws,
            &action(
                "r1",
                "inbox.reassign",
                &json!({"id": "p1", "session": "s2"}),
            ),
        );
        seen.extend(gather(&mut ws, "r1", &[]));
        send(
            &mut ws,
            &action("r2", "inbox.reassign", &json!({"id": "p1"})),
        );
        seen.extend(gather(&mut ws, "r2", &[]));
        seen
    })
    .await;
    // Another session takes an item only through the gate (`paired`), never over the socket.
    assert_eq!(
        (
            class(ack(&frames, "r1")),
            ack(&frames, "r1")["outcome"].as_str()
        ),
        ("policy", Some("not_applied"))
    );
    assert_eq!(class(ack(&frames, "r2")), "invalid_input");
}

#[tokio::test(flavor = "multi_thread")]
async fn read_only_refuses_every_input_with_policy_and_still_serves_reads() {
    let fx = fixture(true, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        let inputs = [
            action("a1", "comment.create", &data),
            action("a2", "comment.reply", &json!({"thread": "t1", "body": "x"})),
            action("a3", "thread.resolve", &json!({"thread": "t1"})),
            action("a4", "thread.reopen", &json!({"thread": "t1"})),
            press("a5"),
            action(
                "a6",
                "choose",
                &json!({"path": RECORD, "control": "c", "values": ["a"]}),
            ),
            action("a7", "inbox.withdraw", &json!({"id": "a5"})),
            action("a8", "inbox.reassign", &json!({"id": "a5", "session": "s"})),
            action("a9", "prefs.set", &json!({"theme": "dark"})),
        ];
        let mut seen = Vec::new();
        for frame in &inputs {
            send(&mut ws, frame);
            seen.extend(gather(&mut ws, frame["id"].as_str().expect("id"), &[]));
        }
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        seen.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        seen
    })
    .await;
    for n in 1..=9 {
        let refused = ack(&frames, &format!("a{n}"));
        assert_eq!(
            (class(refused), refused["outcome"].as_str(), &refused["ok"]),
            ("policy", Some("not_applied"), &json!(false)),
            "a{n}"
        );
    }
}

/// Raises a record of `class` in the fixture's queue and returns its id.
fn raise(fx: &Fixture, class: &str) -> String {
    let id = crate::ulid::record_id();
    let question = crate::queue::types::Question::decode(
        &serde_json::to_vec(&json!({
            "schema_version": 1, "id": id, "kind": "decision", "artifact": null,
            "goal": ".agents/goals/g.md", "raised_by": "meta", "branch": "main",
            "worktree": ".", "created": "2026-12-01T00:00:00Z",
            "expires_at": "2026-12-08T00:00:00Z", "question": "Which way?",
            "options": [
                {"key": "a", "label": "Left", "consequence": "left"},
                {"key": "b", "label": "Right", "consequence": "right"},
            ],
            "recommended": "a", "rationale": "cheaper", "blocks": {}, "acts": [],
            "supersedes": null, "caused_by": null, "class": class,
            "class_reasons": [], "doors_sha": null,
        }))
        .expect("json"),
    )
    .expect("a valid question");
    crate::queue::store::publish(
        fx.dir.path(),
        &id,
        "question.json",
        &question.encode().expect("encode"),
    )
    .expect("the question is published");
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_decision_answer_reaches_the_queue_as_a_link_proposal_or_a_refusal() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let two_way = raise(&fx, "two_way");
    let one_way = raise(&fx, "one_way");
    let addr = fx.addr;
    let sent = [
        ("d1", two_way.clone()),
        ("d2", one_way),
        ("d3", "d-nobody".to_owned()),
    ];
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        let mut seen = Vec::new();
        for (id, decision) in sent {
            let data = json!({"decision": decision, "option": "a", "note": "because"});
            send(&mut ws, &action(id, "decision.answer", &data));
            seen.extend(gather(&mut ws, id, &[]));
        }
        seen
    })
    .await;
    let proposed = ack(&frames, "d1");
    assert_eq!(proposed["ok"], true, "{proposed}");
    assert_eq!(proposed["data"]["proposal"], true);
    for id in ["d2", "d3"] {
        let refused = ack(&frames, id);
        assert_eq!(
            (class(refused), refused["outcome"].as_str()),
            ("policy", Some("not_applied")),
            "{id}"
        );
    }
    let items = fx
        .state
        .inbox
        .list(&crate::console::inbox::InboxFilter {
            state: None,
            limit: 10,
            cursor: None,
        })
        .expect("list")
        .items;
    let [item] = items.as_slice() else {
        panic!("one item for the proposal, got {items:?}");
    };
    assert_eq!(
        (
            item.id.as_str(),
            item.proposal,
            item.credential,
            item.decision.as_deref()
        ),
        ("d1", Some(true), Credential::Link, Some(two_way.as_str()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn hello_pending_actions_get_one_ack_each() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    let acks = blocking(move || {
        let mut first = connect(addr);
        hello(&mut first, &json!([]));
        for frame in [
            press("p1"),
            action("w1", "inbox.withdraw", &json!({"id": "p1"})),
            action("01JEB0001", "comment.create", &data),
            action(
                "01JEB0002",
                "thread.resolve",
                &json!({"thread": "t01JEB0001"}),
            ),
        ] {
            send(&mut first, &frame);
            gather(&mut first, frame["id"].as_str().expect("id"), &[]);
        }
        let mut again = connect(addr);
        hello_with(
            &mut again,
            &json!([]),
            &["p1", "w1", "01JEB0001", "01JEB0002", "nope"],
        );
        (0..5)
            .map(|_| {
                until(&mut again, |f| f["type"] == "ack")
                    .pop()
                    .expect("ack")
            })
            .collect::<Vec<_>>()
    })
    .await;
    let outcome = |re: &str| {
        acks.iter()
            .find(|a| a["re"] == re)
            .and_then(|a| a["outcome"].as_str())
            .map(str::to_owned)
    };
    for known in ["p1", "w1", "01JEB0001", "01JEB0002"] {
        assert_eq!(outcome(known).as_deref(), Some("applied"), "{known}");
    }
    assert_eq!(outcome("nope").as_deref(), Some("not_applied"));
}

#[tokio::test(flavor = "multi_thread")]
async fn prefs_set_writes_the_file_and_keeps_what_it_does_not_name() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        send(
            &mut ws,
            &action("f1", "prefs.set", &json!({"theme": "dark"})),
        );
        let mut seen = gather(&mut ws, "f1", &[]);
        send(
            &mut ws,
            &action("f2", "prefs.set", &json!({"shortcuts": false})),
        );
        seen.extend(gather(&mut ws, "f2", &[]));
        seen
    })
    .await;
    assert_eq!(ack(&frames, "f2")["outcome"], "applied");
    let stored: Value = serde_json::from_slice(
        &std::fs::read(fx.dir.path().join("prefs").join("console-prefs.json")).expect("file"),
    )
    .expect("json");
    assert_eq!(
        (&stored["theme"], &stored["shortcuts"]),
        (&json!("dark"), &json!(false))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn actions_over_twenty_a_second_are_rate_limited_with_a_retry_after() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let acks = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        for n in 0..40 {
            send(
                &mut ws,
                &action(&format!("f{n}"), "inbox.withdraw", &json!({"id": "none"})),
            );
        }
        (0..40)
            .map(|_| until(&mut ws, |f| f["type"] == "ack").pop().expect("ack"))
            .collect::<Vec<_>>()
    })
    .await;
    let limited: Vec<_> = acks.iter().filter(|a| class(a) == "rate_limited").collect();
    assert!(
        !limited.is_empty(),
        "40 actions in a burst exceed 20 per second"
    );
    assert!(
        acks.iter().any(|a| class(a) == "not_found"),
        "the first ones ran"
    );
    assert_eq!(limited[0]["error"]["retry_after_seconds"], 1);
    assert_eq!(limited[0]["error"]["retryable"], true);
    assert_eq!(limited[0]["outcome"], "not_applied");
}

/// The limit counts what the client sends, not what the stores have finished:
/// with 50 ms per action the 60 frames are read in a few ms and 40 are
/// limited, and the acks still come back in the order of the actions.
#[tokio::test(flavor = "multi_thread")]
async fn a_burst_is_rate_limited_while_the_stores_are_slow() {
    let env = Env {
        slow_actions: Duration::from_millis(50),
        ..Env::new()
    };
    let fx = fixture_with(false, env).await;
    let addr = fx.addr;
    let acks = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        for n in 0..60 {
            send(
                &mut ws,
                &action(&format!("f{n}"), "prefs.set", &json!({"theme": "dark"})),
            );
        }
        (0..60)
            .map(|_| until(&mut ws, |f| f["type"] == "ack").pop().expect("ack"))
            .collect::<Vec<_>>()
    })
    .await;
    let order: Vec<_> = acks
        .iter()
        .map(|a| a["re"].as_str().unwrap_or_default())
        .collect();
    let sent: Vec<_> = (0..60).map(|n| format!("f{n}")).collect();
    assert_eq!(order, sent, "acks follow the order of the actions");
    let limited = acks.iter().filter(|a| class(a) == "rate_limited").count();
    assert!(limited >= 30, "{limited} of 60 were limited");
    assert_eq!(acks[0]["outcome"], "applied");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_frame_over_16_kib_closes_with_1009() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let code = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        let pad = "x".repeat(limits::MAX_CLIENT_FRAME_BYTES + 1024);
        send(
            &mut ws,
            &action("f1", "prefs.set", &json!({"theme": "dark", "pad": pad})),
        );
        close_code(&mut ws)
    })
    .await;
    assert_eq!(code, Some(1009));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_17th_socket_is_503_unavailable_and_a_closed_one_frees_its_slot() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let mut open = blocking(move || {
        (0..limits::MAX_WS_CONNECTIONS)
            .map(|_| {
                let mut ws = connect(addr);
                assert_eq!(recv(&mut ws)["type"], "welcome");
                ws
            })
            .collect::<Vec<_>>()
    })
    .await;
    let (status, body) = blocking(move || try_connect(addr, WS_PATH, true).refused()).await;
    assert_eq!(status, 503);
    let body: Value = serde_json::from_slice(&body).expect("json body");
    assert_eq!(body["error"]["class"], "unavailable");
    drop(open.pop());
    for _ in 0..100 {
        if fx.env.slots.open() < limits::MAX_WS_CONNECTIONS {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (_ws, protocol) = blocking(move || try_connect(addr, WS_PATH, true).open()).await;
    assert!(protocol.is_some());
}

#[test]
fn the_cap_counts_open_slots() {
    let slots = Slots::new(2);
    let (a, _b) = (slots.try_acquire(), slots.try_acquire());
    assert!(slots.try_acquire().is_none());
    drop(a);
    assert!(slots.try_acquire().is_some());
    assert_eq!(limits::MAX_WS_CONNECTIONS, 16);
}

fn quick_pings() -> Env {
    Env {
        ping_interval: Duration::from_millis(100),
        ..Env::new()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_idle_connection_that_answers_is_pinged_and_stays_open() {
    let fx = fixture_with(false, quick_pings()).await;
    let addr = fx.addr;
    let pings = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        let mut pings = 0;
        while pings < 5 {
            if let Message::Ping(_) = ws.read().expect("a frame") {
                pings += 1;
            }
        }
        pings
    })
    .await;
    assert_eq!(pings, 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_missed_pongs_close_with_1001() {
    let fx = fixture_with(false, quick_pings()).await;
    let addr = fx.addr;
    let mut ws = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        ws
    })
    .await;
    // The client reads nothing meanwhile, so no ping is answered.
    tokio::time::sleep(Duration::from_millis(700)).await;
    // Raw bytes: a client that reads would answer the pings into the closed socket.
    let bytes = blocking(move || {
        let mut bytes = Vec::new();
        let _eof = ws.get_mut().read_to_end(&mut bytes);
        bytes
    })
    .await;
    // A server close frame: opcode 0x88, any short length, status 1001.
    assert!(
        bytes
            .windows(4)
            .any(|w| w[0] == 0x88 && w[2] == 0x03 && w[3] == 0xE9),
        "no 1001 close in {bytes:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_closes_open_sockets_with_4010() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let mut ws = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        ws
    })
    .await;
    fx.env.shutdown.cancel();
    assert_eq!(blocking(move || close_code(&mut ws)).await, Some(4010));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_queue_over_4_mib_closes_with_4008() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let mut ws = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([{"topic": "session"}]));
        until(&mut ws, |f| snapshot_of(f, "session"));
        ws
    })
    .await;
    // The client reads nothing while the notices pile up past the kernel buffers.
    let message = "x".repeat(600 * 1024);
    for _ in 0..80 {
        let notice = ServerEvent::Notice(Notice {
            level: NoticeLevel::Info,
            message: message.clone(),
        });
        fx.state.hub.publish(Topic::Session, "", notice);
    }
    assert_eq!(blocking(move || close_code(&mut ws)).await, Some(4008));
}

/// Waits up to `limit` for `done`, polling on the test runtime.
async fn within(limit: Duration, done: impl Fn() -> bool) -> bool {
    let end = tokio::time::Instant::now() + limit;
    while !done() {
        if tokio::time::Instant::now() >= end {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

#[tokio::test(flavor = "multi_thread")]
async fn a_peer_that_stops_reading_is_dropped_when_a_write_stalls() {
    let env = Env {
        ping_interval: Duration::from_millis(1500),
        ..Env::new()
    };
    let fx = fixture_with(false, env).await;
    let addr = fx.addr;
    // Held open and never read again: the socket stays up, only its reading stops.
    let idle = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([{"topic": "session"}]));
        until(&mut ws, |f| snapshot_of(f, "session"));
        ws
    })
    .await;
    // Paced so the connection drains each event: the write blocks on full kernel buffers, not on the 4 MiB queue.
    let message = "x".repeat(30 * 1024);
    for _ in 0..300 {
        let notice = ServerEvent::Notice(Notice {
            level: NoticeLevel::Info,
            message: message.clone(),
        });
        fx.state.hub.publish(Topic::Session, "", notice);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let slots = fx.env.slots.clone();
    assert!(
        within(Duration::from_secs(10), || slots.open() == 0).await,
        "a stalled write held its slot"
    );
    drop(idle);
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_subscribes_leave_no_hub_channel_and_are_limited() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    fx.state.hub.register_snapshot(
        Topic::Record,
        std::sync::Arc::new(|_| Err(crate::console::error::Error::not_found("no such record"))),
    );
    let before = fx.state.hub.channels();
    let addr = fx.addr;
    let acks = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        for n in 0..20 {
            let key = format!("docs/missing-{n}.md");
            send(
                &mut ws,
                &action(
                    &format!("m{n}"),
                    "subscribe",
                    &json!({"topic": "record", "key": key}),
                ),
            );
        }
        let mut acks = Vec::new();
        while acks.len() < 20 {
            let frame = recv(&mut ws);
            if frame["type"] == "ack" {
                acks.push(frame);
            }
        }
        acks
    })
    .await;
    let classes: Vec<_> = acks.iter().map(class).collect();
    assert_eq!(classes[..16], ["not_found"; 16], "{classes:?}");
    assert_eq!(classes[16..], ["rate_limited"; 4], "{classes:?}");
    assert_eq!(
        fx.state.hub.channels(),
        before,
        "an abandoned key left its channel in the hub"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_channel_is_freed_when_its_last_listener_unsubscribes_or_leaves() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let before = fx.state.hub.channels();
    let addr = fx.addr;
    let subs = json!([{"topic": "record", "key": RECORD}]);
    let (mut first, second) = blocking(move || {
        let open = || {
            let mut ws = connect(addr);
            hello(&mut ws, &subs);
            until(&mut ws, |f| snapshot_of(f, "record"));
            ws
        };
        (open(), open())
    })
    .await;
    let hub = fx.state.hub.clone();
    assert_eq!(hub.subscribers(Topic::Record, RECORD), 2);
    let unsubscribe = action(
        "u1",
        "unsubscribe",
        &json!({"topic": "record", "key": RECORD}),
    );
    first = blocking(move || {
        send(&mut first, &unsubscribe);
        first
    })
    .await;
    assert!(
        within(Duration::from_secs(5), || hub
            .subscribers(Topic::Record, RECORD)
            == 1)
        .await
    );
    drop(first);
    drop(second);
    assert!(
        within(Duration::from_secs(5), || hub.channels() == before).await,
        "closed connections left their channels in the hub"
    );
}

fn fill_inbox(fx: &Fixture) {
    for n in 0..200 {
        fx.state
            .inbox
            .create(NewItem {
                id: format!("fill{n}"),
                kind: InboxKind::Press,
                record: RECORD.to_owned(),
                anchor_id: None,
                thread: None,
                control: Some("approve".to_owned()),
                values: None,
                decision: None,
                class: None,
                proposal: None,
                body: "approve".to_owned(),
                credential: Credential::Link,
            })
            .expect("a pending item");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_comment_over_the_inbox_cap_is_refused_before_it_is_written() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let data = comment_data(&fx);
    fill_inbox(&fx);
    let frames = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([{"topic": "comments", "key": RECORD}]));
        until(&mut ws, |f| snapshot_of(f, "comments"));
        send(&mut ws, &action("01JEB0200", "comment.create", &data));
        let mut seen = gather(&mut ws, "01JEB0200", &[]);
        send(
            &mut ws,
            &action("s1", "subscribe", &json!({"topic": "session"})),
        );
        seen.extend(until(&mut ws, |f| snapshot_of(f, "session")));
        seen
    })
    .await;
    let refused = ack(&frames, "01JEB0200");
    assert_eq!(
        (class(refused), refused["outcome"].as_str()),
        ("rate_limited", Some("not_applied"))
    );
    assert_eq!(count(&frames, "comment"), 0, "nothing was published");
    assert!(
        fx.state
            .comments
            .threads(RECORD)
            .expect("threads")
            .is_empty(),
        "the refused comment was stored"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stored_comment_without_its_item_is_not_reported_applied() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let create: CommentCreate = serde_json::from_value(comment_data(&fx)).expect("create");
    let meta = CommentMeta {
        action_id: "c01JEB0300".to_owned(),
        author: Author::Human,
        credential: CommentCredential::Link,
        branch: String::new(),
    };
    fx.state.comments.create(&meta, &create).expect("the event");
    let ids = ["01JEB0300".to_owned()];
    let outcome = |fx: &Fixture| {
        let acks = actions::pending(&fx.state, &ids);
        serde_json::to_value(&acks[0]).expect("ack")["outcome"].clone()
    };
    assert_eq!(outcome(&fx), "not_applied");
    fx.state
        .inbox
        .create(NewItem {
            id: "c01JEB0300".to_owned(),
            kind: InboxKind::Comment,
            record: RECORD.to_owned(),
            anchor_id: None,
            thread: Some("t01JEB0300".to_owned()),
            control: None,
            values: None,
            decision: None,
            class: None,
            proposal: None,
            body: "Why a fox?".to_owned(),
            credential: Credential::Link,
        })
        .expect("the item");
    assert_eq!(outcome(&fx), "applied");
}

#[tokio::test(flavor = "multi_thread")]
async fn racing_resends_of_one_comment_publish_it_once() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let create: CommentCreate = serde_json::from_value(comment_data(&fx)).expect("create");
    let mut events = fx.state.hub.subscribe(Topic::Comments, RECORD);
    let state = fx.state.clone();
    blocking(move || {
        let gate = std::sync::Arc::new(std::sync::Barrier::new(8));
        let runs: Vec<_> = (0..8)
            .map(|_| {
                let (state, gate, create) = (state.clone(), gate.clone(), create.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    actions::run(
                        &state,
                        None,
                        "01JEB0400",
                        ClientAction::CommentCreate(create),
                    )
                })
            })
            .collect();
        for run in runs {
            let ack = run.join().expect("the run");
            assert!(ack.ok, "{ack:?}");
        }
    })
    .await;
    let mut published = 0;
    while events.try_recv().is_ok() {
        published += 1;
    }
    assert_eq!(published, 1, "one write, one publish");
}
