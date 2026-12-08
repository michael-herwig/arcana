//! Contract tests of the WebSocket endpoint, driven against the built
//! `hex mcp` process with a blocking `tungstenite` client over the loopback
//! port: upgrade checks, subprotocol, `welcome`, the 5 s `hello`, snapshots,
//! `seq`, actions with acks, dedupe, read-only `policy`, the answer refusal,
//! limits and close codes.
//!
//! Contracts: C-3023, C-3030 to C-3036, C-3039 (WS rows), C-3056 (WS),
//! C-3087 (answer refusal).

#![expect(
    clippy::indexing_slicing,
    clippy::panic_in_result_fn,
    reason = "test helpers index frames they just read and panic on a refused setup"
)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, HandshakeError, Message, WebSocket};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{Server, TempRepo};

const GENERIC: &str = "docs/generic.md";
const PLAN: &str = ".agents/plans/plan_pipelines.md";

// --- harness ------------------------------------------------------------------------

struct Live {
    repo: TempRepo,
    server: Server,
}

fn live(flags: &[&str]) -> (Live, String) {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("console fixtures");
    let server = Server::start(&repo, flags).unwrap_or_else(|error| panic!("{error}"));
    let live = Live { repo, server };
    let cookie = login(&live);
    (live, cookie)
}

/// One raw GET; the status and the `Set-Cookie` pair when present.
fn raw_get(port: u16, target: &str) -> (u16, Option<String>) {
    let mut stream =
        TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let head =
        format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(head.as_bytes())
        .unwrap_or_else(|error| panic!("{error}"));
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    let status = text
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in {text:?}"));
    let cookie = text
        .lines()
        .find(|line| line.to_ascii_lowercase().starts_with("set-cookie:"))
        .and_then(|line| line.split_once(':'))
        .and_then(|(_, value)| value.trim().split(';').next())
        .map(str::to_owned);
    (status, cookie)
}

fn login(live: &Live) -> String {
    let url = live
        .server
        .first_hop_url()
        .unwrap_or_else(|error| panic!("{error}"));
    let target = url.strip_prefix(&live.server.base_url()).unwrap_or(&url);
    let (status, cookie) = raw_get(live.server.port(), target);
    assert_eq!(status, 303, "the first-hop exchange redirects");
    cookie.unwrap_or_else(|| panic!("the exchange sets a cookie"))
}

type Ws = WebSocket<TcpStream>;

/// What a test varies in an upgrade request.
struct Upgrade<'a> {
    cookie: Option<&'a str>,
    origin: Option<String>,
    host: Option<&'a str>,
    protocol: bool,
    fetch_site: Option<&'a str>,
}

impl<'a> Upgrade<'a> {
    fn good(live: &Live, cookie: &'a str) -> Self {
        Self {
            cookie: Some(cookie),
            origin: Some(format!("http://127.0.0.1:{}", live.server.port())),
            host: None,
            protocol: true,
            fetch_site: None,
        }
    }
}

/// The upgrade; `Err` is the refusal's status and body.
fn try_upgrade(live: &Live, up: &Upgrade<'_>) -> Result<(Ws, Option<String>), (u16, Vec<u8>)> {
    let port = live.server.port();
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut req = format!("ws://127.0.0.1:{port}/ws/v1")
        .into_client_request()
        .unwrap_or_else(|error| panic!("{error}"));
    let headers = req.headers_mut();
    let mut put = |name: &'static str, value: &str| {
        headers.insert(
            name,
            value.parse().unwrap_or_else(|error| panic!("{error}")),
        );
    };
    if let Some(cookie) = up.cookie {
        put("Cookie", cookie);
    }
    if let Some(origin) = &up.origin {
        put("Origin", origin);
    }
    if let Some(host) = up.host {
        put("Host", host);
    }
    if up.protocol {
        put("Sec-WebSocket-Protocol", "hex.console.v1");
    }
    if let Some(site) = up.fetch_site {
        put("Sec-Fetch-Site", site);
    }
    match tokio_tungstenite::tungstenite::client(req, stream) {
        Ok((socket, response)) => {
            let protocol = response
                .headers()
                .get("sec-websocket-protocol")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            Ok((socket, protocol))
        }
        Err(HandshakeError::Failure(WsError::Http(response))) => Err((
            response.status().as_u16(),
            response.body().clone().unwrap_or_default(),
        )),
        Err(other) => panic!("the upgrade failed without an HTTP answer: {other}"),
    }
}

fn connect(live: &Live, cookie: &str) -> Ws {
    try_upgrade(live, &Upgrade::good(live, cookie))
        .unwrap_or_else(|(status, body)| {
            panic!(
                "upgrade refused {status}: {}",
                String::from_utf8_lossy(&body)
            )
        })
        .0
}

fn set_timeout(ws: &Ws, seconds: u64) {
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_secs(seconds)))
        .unwrap_or_else(|error| panic!("{error}"));
}

fn send(ws: &mut Ws, frame: &Value) {
    ws.send(Message::text(frame.to_string()))
        .unwrap_or_else(|error| panic!("{error}"));
}

fn hex_of(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn ulid(n: u32) -> String {
    format!("01JEB{n:021}")
}

fn action(id: &str, ty: &str, data: &Value) -> Value {
    json!({"schema_version": 1, "id": id, "type": ty, "data": data})
}

/// The next JSON text frame; panics when the socket closes or nothing arrives.
fn recv(ws: &mut Ws) -> Value {
    loop {
        match ws
            .read()
            .unwrap_or_else(|error| panic!("no frame in time: {error}"))
        {
            Message::Text(text) => {
                return serde_json::from_str(text.as_str())
                    .unwrap_or_else(|error| panic!("{error}: {text}"));
            }
            Message::Close(frame) => panic!("the socket closed: {frame:?}"),
            _ => {}
        }
    }
}

/// Reads until the socket closes and returns the close code, `None` for a close without one.
fn close_code(ws: &mut Ws) -> Option<u16> {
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

/// The `welcome` frame, then a `hello` with `subscriptions` and `pending`.
fn hello(ws: &mut Ws, subscriptions: &[Value], pending: &[String]) -> Value {
    let welcome = recv(ws);
    assert_eq!(welcome["type"], "welcome");
    send(
        ws,
        &action(
            &ulid(1),
            "hello",
            &json!({"subscriptions": subscriptions, "pending_actions": pending}),
        ),
    );
    welcome
}

/// Collects frames until `done` holds for one; returns every frame read, the last included.
fn collect_until(ws: &mut Ws, done: impl Fn(&Value) -> bool) -> Vec<Value> {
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

fn is_ack(frame: &Value, re: &str) -> bool {
    frame["type"] == "ack" && frame["re"] == re
}

fn is_snapshot(frame: &Value, topic: &str) -> bool {
    frame["type"] == "snapshot" && frame["data"]["topic"] == topic
}

/// Sends `frame` and returns the frames read through its ack; the ack is last.
fn act(ws: &mut Ws, frame: &Value) -> Vec<Value> {
    send(ws, frame);
    let id = frame["id"].as_str().unwrap_or_default().to_owned();
    collect_until(ws, |got| is_ack(got, &id))
}

fn ack_of(frames: &[Value]) -> &Value {
    frames.last().unwrap_or_else(|| panic!("no frames"))
}

fn error_class(ack: &Value) -> &str {
    ack["error"]["class"].as_str().unwrap_or_default()
}

// --- C-3030 upgrade ---------------------------------------------------------------------

/// C-3030: an upgrade with the cookie, `Origin` and the subprotocol succeeds and echoes the subprotocol.
#[test]
fn c3030_the_upgrade_echoes_the_subprotocol() {
    let (live, cookie) = live(&[]);
    let (_socket, protocol) = try_upgrade(&live, &Upgrade::good(&live, &cookie))
        .unwrap_or_else(|(status, _)| panic!("{status}"));
    assert_eq!(protocol.as_deref(), Some("hex.console.v1"));
}

/// C-3030, C-3081: no cookie is 401 `unauthorized`.
#[test]
fn c3030_an_upgrade_without_the_cookie_is_401() {
    let (live, cookie) = live(&[]);
    let mut up = Upgrade::good(&live, &cookie);
    up.cookie = None;
    let (status, body) = try_upgrade(&live, &up)
        .err()
        .unwrap_or_else(|| panic!("the upgrade succeeded"));
    assert_eq!(status, 401);
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("unauthorized"), "{text}");
}

/// C-3030, C-3082: the upgrade requires an `Origin` equal to `http://<Host>`.
#[test]
fn c3030_the_upgrade_checks_the_origin() {
    let (live, cookie) = live(&[]);
    let mut missing = Upgrade::good(&live, &cookie);
    missing.origin = None;
    let (status, _) = try_upgrade(&live, &missing)
        .err()
        .unwrap_or_else(|| panic!("the upgrade succeeded"));
    assert!(matches!(status, 400 | 403), "no Origin: {status}");
    let mut foreign = Upgrade::good(&live, &cookie);
    foreign.origin = Some("http://evil.example".to_owned());
    let (status, _) = try_upgrade(&live, &foreign)
        .err()
        .unwrap_or_else(|| panic!("the upgrade succeeded"));
    assert_eq!(status, 403);
}

/// C-3030, C-3082: a foreign `Host` and a cross-site fetch are 403.
#[test]
fn c3030_the_upgrade_checks_host_and_fetch_site() {
    let (live, cookie) = live(&[]);
    let mut host = Upgrade::good(&live, &cookie);
    host.host = Some("evil.example");
    host.origin = Some("http://evil.example".to_owned());
    assert_eq!(
        try_upgrade(&live, &host).err().map(|(status, _)| status),
        Some(403)
    );
    let mut site = Upgrade::good(&live, &cookie);
    site.fetch_site = Some("cross-site");
    assert_eq!(
        try_upgrade(&live, &site).err().map(|(status, _)| status),
        Some(403)
    );
}

/// C-3030: an upgrade without the `hex.console.v1` subprotocol is refused.
#[test]
fn c3030_the_subprotocol_is_required() {
    let (live, cookie) = live(&[]);
    let mut up = Upgrade::good(&live, &cookie);
    up.protocol = false;
    let (status, _) = try_upgrade(&live, &up)
        .err()
        .unwrap_or_else(|| panic!("the upgrade succeeded"));
    assert!((400..500).contains(&status), "{status}");
}

// --- C-3035 order, welcome, hello ---------------------------------------------------------

/// C-3035, C-3033, C-3031: the first frame is `welcome` with `seq` 1 and the server info.
#[test]
fn c3035_welcome_is_first_with_seq_1() {
    let (live, cookie) = live(&["--read-only"]);
    let mut ws = connect(&live, &cookie);
    let welcome = recv(&mut ws);
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(welcome["seq"], 1);
    assert_eq!(welcome["schema_version"], 1);
    let server = &welcome["data"]["server"];
    assert!(server["version"].is_string(), "{welcome}");
    assert!(
        server["session_id"].is_null(),
        "no hook call yet: {welcome}"
    );
    assert!(server["idle_rung"].is_string());
    assert_eq!(server["read_only"], true);
}

/// C-3030, C-3035: a client that sends no `hello` within 5 s is closed with 4002.
#[test]
fn c3030_no_hello_closes_with_4002() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    assert_eq!(recv(&mut ws)["type"], "welcome");
    set_timeout(&ws, 20);
    assert_eq!(close_code(&mut ws), Some(4002));
}

/// C-3035, C-3034: a `hello` with an unsupported `schema_version` is closed with 4009.
#[test]
fn c3035_an_unsupported_schema_version_closes_with_4009() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    assert_eq!(recv(&mut ws)["type"], "welcome");
    send(
        &mut ws,
        &json!({"schema_version": 2, "id": ulid(1), "type": "hello", "data": {"subscriptions": [], "pending_actions": []}}),
    );
    assert_eq!(close_code(&mut ws), Some(4009));
}

/// C-3035, C-3031: one `snapshot` per subscription follows the `hello`, `seq` rising by 1 from 1.
#[test]
fn c3035_one_snapshot_per_subscription_with_consecutive_seq() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    let subs = [
        json!({"topic": "record", "key": GENERIC}),
        json!({"topic": "plan", "key": PLAN}),
        json!({"topic": "inbox"}),
        json!({"topic": "session"}),
    ];
    let welcome = hello(&mut ws, &subs, &[]);
    let mut seqs = vec![welcome["seq"].as_u64().unwrap_or_default()];
    let mut topics = Vec::new();
    while topics.len() < subs.len() {
        let frame = recv(&mut ws);
        seqs.push(frame["seq"].as_u64().unwrap_or_default());
        if frame["type"] == "snapshot" {
            let data = &frame["data"];
            assert!(data["seq_head"].is_u64(), "{frame}");
            assert!(
                data["state"].is_object() || data["state"].is_array() || data["refetch"] == true,
                "{frame}"
            );
            topics.push(data["topic"].as_str().unwrap_or_default().to_owned());
        }
    }
    topics.sort();
    assert_eq!(topics, ["inbox", "plan", "record", "session"]);
    for (index, seq) in seqs.iter().enumerate() {
        assert_eq!(*seq, index as u64 + 1, "gap-free seq: {seqs:?}");
    }
}

/// C-3034: a `hello` that names the current `rev` gets `unchanged: true`, a stale one the full state.
#[test]
fn c3034_a_matching_rev_is_unchanged() {
    let (live, cookie) = live(&[]);
    let mut first = connect(&live, &cookie);
    hello(
        &mut first,
        &[json!({"topic": "record", "key": GENERIC})],
        &[],
    );
    let full = ack_snapshot(&mut first, "record");
    let rev = full["data"]["rev"]
        .as_str()
        .unwrap_or_else(|| panic!("{full}"))
        .to_owned();
    let bytes = fs::read(live.repo.root().join(GENERIC)).unwrap_or_default();
    let expected = hex_of(&Sha256::digest(&bytes));
    assert_eq!(
        rev, expected,
        "the record rev is the SHA-256 of its bytes (C-3032)"
    );

    let mut second = connect(&live, &cookie);
    hello(
        &mut second,
        &[json!({"topic": "record", "key": GENERIC, "rev": rev})],
        &[],
    );
    let same = ack_snapshot(&mut second, "record");
    assert_eq!(same["data"]["unchanged"], true, "{same}");
    assert!(same["data"]["state"].is_null());

    let mut third = connect(&live, &cookie);
    hello(
        &mut third,
        &[json!({"topic": "record", "key": GENERIC, "rev": "stale"})],
        &[],
    );
    let stale = ack_snapshot(&mut third, "record");
    assert!(stale["data"]["state"].is_object(), "{stale}");
}

fn ack_snapshot(ws: &mut Ws, topic: &str) -> Value {
    let frames = collect_until(ws, |got| is_snapshot(got, topic));
    frames.last().cloned().unwrap_or_default()
}

/// C-3034: `subscribe` answers one snapshot; both sides ignore unknown fields and types.
#[test]
fn c3034_subscribe_and_unknown_fields() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    assert_eq!(recv(&mut ws)["type"], "welcome");
    send(
        &mut ws,
        &json!({
            "schema_version": 1, "id": ulid(1), "type": "hello", "future": true,
            "data": {"subscriptions": [], "pending_actions": [], "extra": {"a": 1}}
        }),
    );
    send(
        &mut ws,
        &action(&ulid(2), "from.the.future", &json!({"x": 1})),
    );
    send(
        &mut ws,
        &json!({
            "schema_version": 1, "id": ulid(3), "type": "subscribe",
            "data": {"topic": "session", "ignored": "yes"}
        }),
    );
    let snapshot = ack_snapshot(&mut ws, "session");
    assert_eq!(
        snapshot["type"], "snapshot",
        "the connection survived the unknown action"
    );
}

// --- actions, acks, dedupe, C-3023 -----------------------------------------------------------

/// C-3034: a `press` creates its inbox item, named by the action id, and acks `applied`.
#[test]
fn c3034_press_creates_an_inbox_item_and_acks_applied() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[json!({"topic": "inbox"})], &[]);
    ack_snapshot(&mut ws, "inbox");
    let id = ulid(2);
    let frames = act(
        &mut ws,
        &action(
            &id,
            "press",
            &json!({"path": "hostile/hostile.md", "control": "approve"}),
        ),
    );
    let ack = ack_of(&frames);
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(ack["outcome"], "applied");
    assert_eq!(ack["schema_version"], 1);
    let mut item = frames
        .iter()
        .find(|frame| frame["type"] == "inbox.item")
        .cloned();
    if item.is_none() {
        item = Some(collect_until(&mut ws, |got| got["type"] == "inbox.item").remove(0));
    }
    let item = item.unwrap_or_default();
    assert_eq!(
        item["data"]["id"],
        id.as_str(),
        "the item is named by the action id"
    );
    assert_eq!(item["data"]["kind"], "press");
    assert_eq!(item["data"]["state"], "pending");
    assert!(
        item["data"].get("body").is_none(),
        "C-3033: the item without its body"
    );
}

/// C-3034: a repeated action id is `applied` again with no second effect.
#[test]
fn c3034_a_repeated_action_id_has_no_second_effect() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[json!({"topic": "inbox"})], &[]);
    ack_snapshot(&mut ws, "inbox");
    let id = ulid(2);
    let press = action(
        &id,
        "press",
        &json!({"path": "hostile/hostile.md", "control": "approve"}),
    );
    let mut events = act(&mut ws, &press);
    assert_eq!(ack_of(&events)["outcome"], "applied");
    events.extend(act(&mut ws, &press));
    assert_eq!(
        ack_of(&events)["outcome"],
        "applied",
        "the repeat is applied too"
    );
    send(
        &mut ws,
        &action(&ulid(3), "subscribe", &json!({"topic": "session"})),
    );
    events.extend(collect_until(&mut ws, |got| is_snapshot(got, "session")));
    let created = events
        .iter()
        .filter(|frame| frame["type"] == "inbox.item")
        .count();
    assert_eq!(created, 1, "one item for one action id: {events:?}");
}

/// C-3034: `hello.pending_actions` gets one ack per id: `applied` for a known one, `not_applied` otherwise.
#[test]
fn c3034_pending_actions_get_one_ack_each() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[json!({"topic": "inbox"})], &[]);
    ack_snapshot(&mut ws, "inbox");
    let known = ulid(2);
    let frames = act(
        &mut ws,
        &action(
            &known,
            "press",
            &json!({"path": "hostile/hostile.md", "control": "approve"}),
        ),
    );
    assert_eq!(ack_of(&frames)["outcome"], "applied");

    let mut again = connect(&live, &cookie);
    let stranger = ulid(99);
    hello(&mut again, &[], &[known.clone(), stranger.clone()]);
    let mut outcomes = std::collections::BTreeMap::new();
    while outcomes.len() < 2 {
        let frame = recv(&mut again);
        if frame["type"] == "ack" {
            outcomes.insert(
                frame["re"].as_str().unwrap_or_default().to_owned(),
                frame["outcome"].as_str().unwrap_or_default().to_owned(),
            );
        }
    }
    assert_eq!(outcomes[&known], "applied");
    assert_eq!(outcomes[&stranger], "not_applied");
}

/// C-3034: a `comment.create` whose `rev` disagrees with the record acks `conflict`, not applied.
#[test]
fn c3034_a_stale_comment_anchor_is_a_conflict() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    let frames = act(
        &mut ws,
        &comment_create(&ulid(2), "not-the-rev", 1, "first note"),
    );
    let ack = ack_of(&frames);
    assert_eq!(ack["ok"], false);
    assert_eq!(ack["outcome"], "not_applied");
    assert_eq!(error_class(ack), "conflict");
    assert_eq!(ack["error"]["retryable"], false);
}

fn comment_create(id: &str, rev: &str, proj_version: u32, body: &str) -> Value {
    action(
        id,
        "comment.create",
        &json!({
            "path": GENERIC, "rev": rev, "proj_version": proj_version,
            "block": "a-generic-file", "exact": "generic", "prefix": "A ", "suffix": " file",
            "start": 2, "end": 9, "body": body
        }),
    )
}

fn record_rev(live: &Live, path: &str) -> String {
    let bytes = fs::read(live.repo.root().join(path)).unwrap_or_default();
    hex_of(&Sha256::digest(&bytes))
}

/// C-3023: a root comment writes its comment event, then its inbox item; a human reply
/// adds another item; resolving the thread adds none.
#[test]
fn c3023_comments_create_inbox_items_after_the_comment_event() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(
        &mut ws,
        &[
            json!({"topic": "comments", "key": GENERIC}),
            json!({"topic": "inbox"}),
        ],
        &[],
    );
    ack_snapshot(&mut ws, "comments");
    ack_snapshot(&mut ws, "inbox");
    let rev = record_rev(&live, GENERIC);
    let frames = act(&mut ws, &comment_create(&ulid(2), &rev, 1, "first note"));
    let ack = ack_of(&frames);
    assert_eq!(ack["ok"], true, "{ack}");
    let mut seen = frames;
    if !seen.iter().any(|frame| frame["type"] == "inbox.item") {
        seen.extend(collect_until(&mut ws, |got| got["type"] == "inbox.item"));
    }
    let comment_at = seen
        .iter()
        .position(|frame| frame["type"] == "comment")
        .unwrap_or_else(|| panic!("no comment event: {seen:?}"));
    let item_at = seen
        .iter()
        .position(|frame| frame["type"] == "inbox.item")
        .unwrap_or_else(|| panic!("no inbox item"));
    assert!(
        comment_at < item_at,
        "the comment is written before its item"
    );
    let thread = seen[comment_at]["data"]["thread"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(thread.starts_with('t'), "{thread}");
    assert_eq!(seen[item_at]["data"]["kind"], "comment");

    let reply = action(
        &ulid(3),
        "comment.reply",
        &json!({"thread": thread, "body": "and another"}),
    );
    let mut more = act(&mut ws, &reply);
    if !more.iter().any(|frame| frame["type"] == "inbox.item") {
        more.extend(collect_until(&mut ws, |got| got["type"] == "inbox.item"));
    }
    assert!(
        more.iter()
            .any(|frame| frame["type"] == "inbox.item" && frame["data"]["kind"] == "reply")
    );

    let resolve = action(&ulid(4), "thread.resolve", &json!({"thread": thread}));
    let mut after = act(&mut ws, &resolve);
    send(
        &mut ws,
        &action(&ulid(5), "subscribe", &json!({"topic": "session"})),
    );
    after.extend(collect_until(&mut ws, |got| is_snapshot(got, "session")));
    assert!(
        after
            .iter()
            .any(|frame| frame["type"] == "thread.state" && frame["data"]["state"] == "resolved")
    );
    assert!(
        !after.iter().any(|frame| frame["type"] == "inbox.item"),
        "resolving creates no item"
    );
}

/// C-3034, C-3056: `inbox.withdraw` on a pending item sets it `withdrawn`, and the item event follows.
#[test]
fn c3034_withdraw_applies_while_the_item_is_pending() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[json!({"topic": "inbox"})], &[]);
    ack_snapshot(&mut ws, "inbox");
    let item = ulid(2);
    act(
        &mut ws,
        &action(
            &item,
            "press",
            &json!({"path": "hostile/hostile.md", "control": "approve"}),
        ),
    );
    let frames = act(
        &mut ws,
        &action(&ulid(3), "inbox.withdraw", &json!({"id": item})),
    );
    assert_eq!(ack_of(&frames)["ok"], true, "{frames:?}");
    let mut seen = frames;
    if !seen
        .iter()
        .any(|frame| frame["type"] == "inbox.item" && frame["data"]["state"] == "withdrawn")
    {
        seen.extend(collect_until(&mut ws, |got| {
            got["type"] == "inbox.item" && got["data"]["state"] == "withdrawn"
        }));
    }
}

// --- C-3056 read-only, C-3087 answers ------------------------------------------------------------

/// C-3056: in read-only mode every input action acks `policy`, not applied; read actions still work.
#[test]
fn c3056_read_only_refuses_input_actions_with_policy() {
    let (live, cookie) = live(&["--read-only"]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[json!({"topic": "session"})], &[]);
    ack_snapshot(&mut ws, "session");
    let rev = record_rev(&live, GENERIC);
    let actions = [
        comment_create(&ulid(2), &rev, 1, "note"),
        action(
            &ulid(3),
            "comment.reply",
            &json!({"thread": "t00000000000000000000000000", "body": "x"}),
        ),
        action(
            &ulid(4),
            "thread.resolve",
            &json!({"thread": "t00000000000000000000000000"}),
        ),
        action(
            &ulid(5),
            "press",
            &json!({"path": "hostile/hostile.md", "control": "approve"}),
        ),
        action(
            &ulid(6),
            "choose",
            &json!({"path": "hostile/hostile.md", "control": "c", "values": ["a"]}),
        ),
        action(&ulid(7), "inbox.withdraw", &json!({"id": ulid(5)})),
        action(&ulid(8), "prefs.set", &json!({"theme": "dark"})),
    ];
    for frame in &actions {
        let ack = ack_of(&act(&mut ws, frame)).clone();
        assert_eq!(ack["ok"], false, "{frame}");
        assert_eq!(ack["outcome"], "not_applied");
        assert_eq!(error_class(&ack), "policy", "{frame}");
    }
    send(
        &mut ws,
        &action(&ulid(9), "subscribe", &json!({"topic": "inbox"})),
    );
    ack_snapshot(&mut ws, "inbox");
}

/// C-3087: before the decision queue exists, `decision.answer` acks `policy` for every decision.
#[test]
fn c3087_decision_answers_are_refused_with_policy() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    for (n, decision) in (2_u32..).zip(["d-two-way", "d-one-way"]) {
        let frame = action(
            &ulid(n),
            "decision.answer",
            &json!({"decision": decision, "option": "a", "note": "because"}),
        );
        let ack = ack_of(&act(&mut ws, &frame)).clone();
        assert_eq!(ack["ok"], false, "{decision}");
        assert_eq!(ack["outcome"], "not_applied");
        assert_eq!(error_class(&ack), "policy", "{decision}");
    }
}

// --- C-3039 limits and close codes ------------------------------------------------------------

/// C-3039: more than 20 actions per second on one connection ack `rate_limited`, `retry_after_seconds` 1.
#[test]
fn c3039_actions_over_20_per_second_are_rate_limited() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    let total: u32 = 60;
    for n in 0..total {
        send(
            &mut ws,
            &action(&ulid(100 + n), "prefs.set", &json!({"theme": "dark"})),
        );
    }
    let mut limited = None;
    let mut acks = 0;
    while acks < total {
        let frame = recv(&mut ws);
        if frame["type"] == "ack" {
            acks += 1;
            if error_class(&frame) == "rate_limited" && limited.is_none() {
                limited = Some(frame);
            }
        }
    }
    let ack = limited.unwrap_or_else(|| panic!("no ack was rate limited in {total} actions"));
    assert_eq!(ack["error"]["retry_after_seconds"], 1);
    assert_eq!(ack["error"]["retryable"], true);
    assert_eq!(ack["outcome"], "not_applied");
}

/// C-3039: a client frame over 16 KiB closes the socket with 1009.
#[test]
fn c3039_an_oversized_client_frame_closes_with_1009() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    let padding = "x".repeat(17 * 1024);
    send(
        &mut ws,
        &action(
            &ulid(2),
            "prefs.set",
            &json!({"theme": "dark", "pad": padding}),
        ),
    );
    assert_eq!(close_code(&mut ws), Some(1009));
}

/// C-3039: the 17th WebSocket connection is refused 503 `unavailable` at the upgrade.
#[test]
fn c3039_the_17th_socket_is_503() {
    let (live, cookie) = live(&[]);
    let mut open = Vec::new();
    for _ in 0..16 {
        let mut ws = connect(&live, &cookie);
        assert_eq!(recv(&mut ws)["type"], "welcome");
        open.push(ws);
    }
    let (status, body) = try_upgrade(&live, &Upgrade::good(&live, &cookie))
        .err()
        .unwrap_or_else(|| panic!("a 17th socket was accepted"));
    assert_eq!(status, 503);
    assert!(String::from_utf8_lossy(&body).contains("unavailable"));
}

/// C-3039: the server pings an idle connection every 20 s.
#[test]
fn c3039_an_idle_connection_is_pinged() {
    let (live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    set_timeout(&ws, 40);
    loop {
        match ws
            .read()
            .unwrap_or_else(|error| panic!("no ping within 40 s: {error}"))
        {
            Message::Ping(_) => break,
            Message::Close(frame) => panic!("closed instead of pinging: {frame:?}"),
            _ => {}
        }
    }
}

/// C-3035, C-3091: a server that shuts down closes its sockets with 4010.
#[test]
fn c3035_shutdown_closes_sockets_with_4010() {
    let (mut live, cookie) = live(&[]);
    let mut ws = connect(&live, &cookie);
    hello(&mut ws, &[], &[]);
    set_timeout(&ws, 10);
    live.server.close_stdin();
    assert_eq!(close_code(&mut ws), Some(4010));
}
