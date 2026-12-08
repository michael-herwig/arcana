//! The socket handler against an axum router built here: a blocking
//! `tungstenite` client on the loopback port, the server on the test runtime.

use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::{State, WebSocketUpgrade};
use axum::routing::get;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

use super::env::Env;
use super::{accept, upgrade};
use crate::console::hub::ProviderState;
use crate::console::proto::{
    Notice, NoticeLevel, RecordRemoved, ServerEvent, Topic, WS_PATH, limits,
};
use crate::console::{Config, ConsoleState};

pub(super) type Ws = WebSocket<TcpStream>;

pub(super) struct Fixture {
    pub(super) state: Arc<ConsoleState>,
    pub(super) addr: SocketAddr,
    pub(super) env: Env,
    server: JoinHandle<()>,
    pub(super) dir: tempfile::TempDir,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// A server whose `hello` deadline is `hello_timeout`; `record` and `comments` answer from a test provider.
pub(super) async fn fixture(read_only: bool, hello_timeout: Duration) -> Fixture {
    let env = Env {
        hello_timeout,
        ..Env::new()
    };
    fixture_with(read_only, env).await
}

/// A server of `env`, with its preferences file in the fixture's directory.
pub(super) async fn fixture_with(read_only: bool, mut env: Env) -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    // The comment store reads a record only where git does not ignore it.
    assert_eq!(crate::git::run(dir.path(), &["init", "-q"]).code, 0);
    env.prefs = Some(dir.path().join("prefs").join("console-prefs.json"));
    let mut config = Config::new(dir.path(), dir.path());
    config.read_only = read_only;
    let state = Arc::new(ConsoleState::new(config));
    state.inbox.register_snapshot();
    for topic in [Topic::Record, Topic::Comments] {
        state.hub.register_snapshot(
            topic,
            Arc::new(move |key| {
                let state = if key == "docs/big.md" {
                    json!({ "text": "x".repeat(limits::MAX_SERVER_FRAME_BYTES + 1) })
                } else {
                    json!({ "path": key })
                };
                Ok(ProviderState {
                    rev: Some("r1".to_owned()),
                    state,
                })
            }),
        );
    }
    let handler_env = env.clone();
    let app = Router::new()
        .route(
            WS_PATH,
            get(
                move |State(state): State<Arc<ConsoleState>>, ws: WebSocketUpgrade| {
                    std::future::ready(accept(state, ws, &handler_env))
                },
            ),
        )
        .route("/ws/default", get(upgrade))
        .with_state(Arc::clone(&state));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        let _ended = axum::serve(listener, app).await;
    });
    Fixture {
        state,
        addr,
        env,
        server,
        dir,
    }
}

pub(super) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work)
        .await
        .expect("client thread")
}

/// What an upgrade came to.
pub(super) enum Attempt {
    /// The socket and the subprotocol the server echoed.
    Open(Box<Ws>, Option<String>),
    /// The refusal's status and body.
    Refused(u16, Vec<u8>),
}

impl Attempt {
    pub(super) fn open(self) -> (Ws, Option<String>) {
        match self {
            Self::Open(ws, protocol) => (*ws, protocol),
            Self::Refused(status, _) => panic!("upgrade refused: {status}"),
        }
    }

    pub(super) fn refused(self) -> (u16, Vec<u8>) {
        match self {
            Self::Open(..) => panic!("the upgrade succeeded"),
            Self::Refused(status, body) => (status, body),
        }
    }
}

pub(super) fn try_connect(addr: SocketAddr, path: &str, protocol: bool) -> Attempt {
    let stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("timeout");
    let mut request = format!("ws://{addr}{path}")
        .into_client_request()
        .expect("request");
    if protocol {
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            "hex.console.v1".parse().expect("header"),
        );
    }
    match tokio_tungstenite::tungstenite::client(request, stream) {
        Ok((socket, response)) => {
            let protocol = response
                .headers()
                .get("sec-websocket-protocol")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            Attempt::Open(Box::new(socket), protocol)
        }
        Err(HandshakeError::Failure(WsError::Http(response))) => Attempt::Refused(
            response.status().as_u16(),
            response.body().clone().unwrap_or_default(),
        ),
        Err(other) => panic!("no HTTP answer: {other}"),
    }
}

pub(super) fn connect(addr: SocketAddr) -> Ws {
    try_connect(addr, WS_PATH, true).open().0
}

pub(super) fn send(ws: &mut Ws, frame: &Value) {
    ws.send(Message::text(frame.to_string())).expect("send");
}

pub(super) fn recv(ws: &mut Ws) -> Value {
    loop {
        match ws.read().expect("a frame in time") {
            Message::Text(text) => return serde_json::from_str(text.as_str()).expect("json"),
            Message::Close(frame) => panic!("the socket closed: {frame:?}"),
            _ => {}
        }
    }
}

pub(super) fn close_code(ws: &mut Ws) -> Option<u16> {
    loop {
        match ws.read() {
            Ok(Message::Close(frame)) => return frame.map(|frame| u16::from(frame.code)),
            Ok(_) => {}
            Err(WsError::ConnectionClosed | WsError::AlreadyClosed | WsError::Protocol(_)) => {
                return None;
            }
            Err(error) => panic!("no close in time: {error}"),
        }
    }
}

pub(super) fn action(id: &str, ty: &str, data: &Value) -> Value {
    json!({"schema_version": 1, "id": id, "type": ty, "data": data})
}

pub(super) fn hello(ws: &mut Ws, subscriptions: &Value) -> Value {
    let welcome = recv(ws);
    assert_eq!(welcome["type"], "welcome");
    send(
        ws,
        &action(
            "h1",
            "hello",
            &json!({"subscriptions": subscriptions, "pending_actions": []}),
        ),
    );
    welcome
}

pub(super) fn until(ws: &mut Ws, done: impl Fn(&Value) -> bool) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let frame = recv(ws);
        let stop = done(&frame);
        seen.push(frame);
        if stop {
            return seen;
        }
    }
}

pub(super) fn snapshot_of(frame: &Value, topic: &str) -> bool {
    frame["type"] == "snapshot" && frame["data"]["topic"] == topic
}

#[tokio::test(flavor = "multi_thread")]
async fn the_upgrade_echoes_the_subprotocol_and_welcome_comes_first() {
    let fx = fixture(true, limits::HELLO_TIMEOUT).await;
    fx.state.session.set_session("s-1", true);
    let addr = fx.addr;
    let (protocol, welcome) = blocking(move || {
        let (mut ws, protocol) = try_connect(addr, WS_PATH, true).open();
        (protocol, recv(&mut ws))
    })
    .await;
    assert_eq!(protocol.as_deref(), Some("hex.console.v1"));
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(welcome["seq"], 1);
    assert_eq!(welcome["schema_version"], 1);
    let server = &welcome["data"]["server"];
    assert_eq!(server["session_id"], "s-1");
    assert_eq!(server["read_only"], true);
    assert!(
        server["version"].is_string() && server["idle_rung"].is_string(),
        "{welcome}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_upgrade_without_the_subprotocol_is_400_invalid_input() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let (status, body) = blocking(move || try_connect(addr, WS_PATH, false).refused()).await;
    assert_eq!(status, 400);
    let body: Value = serde_json::from_slice(&body).expect("json body");
    assert_eq!(body["error"]["class"], "invalid_input");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_public_upgrade_handler_serves_the_same_welcome() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let welcome = blocking(move || {
        let (mut ws, _) = try_connect(addr, "/ws/default", true).open();
        recv(&mut ws)
    })
    .await;
    assert_eq!(welcome["type"], "welcome");
}

#[tokio::test(flavor = "multi_thread")]
async fn no_hello_in_time_closes_with_4002() {
    let fx = fixture(false, Duration::from_millis(200)).await;
    let addr = fx.addr;
    let code = blocking(move || {
        let mut ws = connect(addr);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        close_code(&mut ws)
    })
    .await;
    assert_eq!(code, Some(4002));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_frame_that_is_not_hello_closes_with_4002() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let code = blocking(move || {
        let mut ws = connect(addr);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        send(
            &mut ws,
            &action("a1", "subscribe", &json!({"topic": "session"})),
        );
        close_code(&mut ws)
    })
    .await;
    assert_eq!(code, Some(4002));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unsupported_schema_version_closes_with_4009() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let code = blocking(move || {
        let mut ws = connect(addr);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        send(
            &mut ws,
            &json!({"schema_version": 2, "id": "h1", "type": "hello", "data": {"subscriptions": []}}),
        );
        close_code(&mut ws)
    })
    .await;
    assert_eq!(code, Some(4009));
}

/// Dropping the socket right after the close frame resets the connection, and
/// `WebKit` reports that as a failed socket: the server holds it until the peer's close.
#[tokio::test(flavor = "multi_thread")]
async fn the_server_waits_for_the_peers_close_frame() {
    use std::io::{ErrorKind, Read as _, Write as _};
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let (open_meanwhile, ended) = blocking(move || {
        let mut ws = connect(addr);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        send(
            &mut ws,
            &json!({"schema_version": 2, "id": "h1", "type": "hello", "data": {"subscriptions": []}}),
        );
        // Raw bytes: the client library would answer the close frame on its own.
        let stream = ws.get_mut();
        let mut head = [0_u8; 2];
        stream.read_exact(&mut head).expect("the close frame header");
        assert_eq!(head[0], 0x88, "a close frame");
        let mut payload = vec![0_u8; usize::from(head[1])];
        stream.read_exact(&mut payload).expect("the close payload");
        stream
            .set_read_timeout(Some(Duration::from_millis(300)))
            .expect("timeout");
        let open_meanwhile = matches!(
            stream.read(&mut [0_u8; 16]),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
        );
        // The client's close frame: masked with a zero key, status 1000.
        stream
            .write_all(&[0x88, 0x82, 0, 0, 0, 0, 0x03, 0xE8])
            .expect("the reply");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("timeout");
        let ended = matches!(stream.read(&mut [0_u8; 16]), Ok(0));
        (open_meanwhile, ended)
    })
    .await;
    assert!(
        open_meanwhile,
        "the server dropped the socket before the peer's close"
    );
    assert!(
        ended,
        "the server did not end the connection after the peer's close"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn one_snapshot_per_subscription_with_consecutive_seq() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let frames = blocking(move || {
        let mut ws = connect(addr);
        let subs = json!([
            {"topic": "record", "key": "docs/a.md"},
            {"topic": "comments", "key": "docs/a.md"},
            {"topic": "inbox"},
            {"topic": "session"},
        ]);
        let welcome = hello(&mut ws, &subs);
        let mut frames = vec![welcome];
        frames.extend((0..4).map(|_| recv(&mut ws)));
        frames
    })
    .await;
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame["seq"], index as u64 + 1, "gap-free seq: {frames:?}");
        if index > 0 {
            assert_eq!(frame["type"], "snapshot");
            assert_eq!(frame["data"]["seq_head"], index as u64, "{frame}");
        }
    }
    let mut topics: Vec<_> = frames[1..]
        .iter()
        .map(|f| f["data"]["topic"].as_str().expect("topic"))
        .collect();
    topics.sort_unstable();
    assert_eq!(topics, ["comments", "inbox", "record", "session"]);
    let record = &frames[1];
    assert_eq!(record["data"]["key"], "docs/a.md");
    assert_eq!(record["data"]["rev"], "r1");
    assert_eq!(record["data"]["state"]["path"], "docs/a.md");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_matching_rev_is_unchanged_a_stale_one_full_and_a_big_state_refetch() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let snaps = blocking(move || {
        let subs = |key: &str, rev: &str| json!([{"topic": "record", "key": key, "rev": rev}]);
        let mut out = Vec::new();
        for (key, rev) in [
            ("docs/a.md", "r1"),
            ("docs/a.md", "stale"),
            ("docs/big.md", "stale"),
        ] {
            let mut ws = connect(addr);
            hello(&mut ws, &subs(key, rev));
            out.push(
                until(&mut ws, |f| snapshot_of(f, "record"))
                    .pop()
                    .expect("snapshot"),
            );
        }
        out
    })
    .await;
    assert_eq!(snaps[0]["data"]["unchanged"], true);
    assert!(snaps[0]["data"]["state"].is_null(), "{}", snaps[0]);
    assert!(snaps[1]["data"]["state"].is_object() && snaps[1]["data"]["unchanged"].is_null());
    assert_eq!(snaps[2]["data"]["refetch"], true);
    assert!(
        snaps[2]["data"]["state"].is_null(),
        "no state in a refetch snapshot"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_fields_and_action_types_are_ignored_and_subscribe_answers_a_snapshot() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let snapshot = blocking(move || {
        let mut ws = connect(addr);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        send(
            &mut ws,
            &json!({
                "schema_version": 1, "id": "h1", "type": "hello", "future": true,
                "data": {"subscriptions": [], "pending_actions": [], "extra": {"a": 1}}
            }),
        );
        send(&mut ws, &action("a2", "from.the.future", &json!({"x": 1})));
        send(
            &mut ws,
            &json!({"schema_version": 1, "id": "a3", "type": "subscribe",
                "data": {"topic": "session", "ignored": "yes"}}),
        );
        until(&mut ws, |f| snapshot_of(f, "session"))
            .pop()
            .expect("snapshot")
    })
    .await;
    assert_eq!(
        snapshot["seq"], 2,
        "the unknown action took no seq: {snapshot}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyed_topic_without_a_key_and_a_plan_that_is_missing_are_acked_not_applied() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let acks = blocking(move || {
        let mut ws = connect(addr);
        hello(&mut ws, &json!([]));
        send(
            &mut ws,
            &action("k1", "subscribe", &json!({"topic": "record"})),
        );
        send(
            &mut ws,
            &action("k2", "subscribe", &json!({"topic": "plan", "key": "p.md"})),
        );
        let mut acks = Vec::new();
        while acks.len() < 2 {
            let frame = recv(&mut ws);
            if frame["type"] == "ack" {
                acks.push(frame);
            }
        }
        acks
    })
    .await;
    assert_eq!(
        (acks[0]["re"].as_str(), acks[0]["error"]["class"].as_str()),
        (Some("k1"), Some("invalid_input"))
    );
    assert_eq!(
        (acks[1]["re"].as_str(), acks[1]["error"]["class"].as_str()),
        (Some("k2"), Some("not_found"))
    );
    assert!(
        acks.iter()
            .all(|ack| ack["ok"] == false && ack["outcome"] == "not_applied")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn live_events_follow_the_snapshot_with_the_next_seq_until_unsubscribe() {
    let fx = fixture(false, limits::HELLO_TIMEOUT).await;
    let addr = fx.addr;
    let state = Arc::clone(&fx.state);
    let (live, rest) = blocking(move || {
        let mut ws = connect(addr);
        hello(
            &mut ws,
            &json!([{"topic": "record", "key": "docs/a.md"}, {"topic": "session"}]),
        );
        let head = until(&mut ws, |f| f["seq"] == 3)
            .pop()
            .expect("two snapshots");
        let removed = |path: &str| {
            ServerEvent::RecordRemoved(RecordRemoved {
                path: path.to_owned(),
            })
        };
        state
            .hub
            .publish(Topic::Record, "docs/a.md", removed("docs/a.md"));
        let live = until(&mut ws, |f| f["type"] == "record.removed")
            .pop()
            .expect("event");
        assert_eq!(head["seq"], 3);

        send(
            &mut ws,
            &action(
                "u1",
                "unsubscribe",
                &json!({"topic": "record", "key": "docs/a.md"}),
            ),
        );
        send(
            &mut ws,
            &action("u2", "subscribe", &json!({"topic": "inbox"})),
        );
        let mut rest = until(&mut ws, |f| snapshot_of(f, "inbox"));
        state
            .hub
            .publish(Topic::Record, "docs/a.md", removed("after-unsubscribe"));
        let notice = ServerEvent::Notice(Notice {
            level: NoticeLevel::Info,
            message: "marker".to_owned(),
        });
        state.hub.publish(Topic::Session, "", notice);
        rest.extend(until(&mut ws, |f| f["type"] == "notice"));
        send(
            &mut ws,
            &action("u3", "subscribe", &json!({"topic": "activity"})),
        );
        rest.extend(until(&mut ws, |f| snapshot_of(f, "activity")));
        (live, rest)
    })
    .await;
    assert_eq!(live["seq"], 4);
    assert_eq!(live["data"]["path"], "docs/a.md");
    assert!(
        !rest
            .iter()
            .any(|f| f["data"]["path"] == "after-unsubscribe"),
        "an unsubscribed topic stays silent: {rest:?}"
    );
    let seqs: Vec<_> = rest
        .iter()
        .map(|f| f["seq"].as_u64().expect("seq"))
        .collect();
    assert!(
        seqs.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "gap-free: {seqs:?}"
    );
}
