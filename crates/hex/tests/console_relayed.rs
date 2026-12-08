//! The relayed console surface: the console router the gate nests behind its
//! own bearer check. It serves the views, files, assets and the socket with no
//! cookie, no `Origin` check and no link, renders the shell as a paired,
//! gate-fronted page and acks every input frame `policy`, while reads pass.
//! The loopback router and its socket keep their own behaviour.
//!
//! Contracts: C-3311 (session routes and credentials), C-3103 (credential of
//! an act), C-3056 (the `policy` answer to refused input).

#![expect(
    clippy::indexing_slicing,
    reason = "test helpers index frames they just read"
)]

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use axum::Router;
use axum::routing::get;
use hex::console::routes::Route;
use hex::console::{Config, ConsoleState, views};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Message, WebSocket};

#[expect(dead_code, reason = "each test file uses part of the shared helpers")]
mod console_common;

use console_common::{TempRepo, block_on, http_client};

type Ws = WebSocket<TcpStream>;

// --- harness ------------------------------------------------------------------------

struct Fixture {
    _repo: TempRepo,
    state: Arc<ConsoleState>,
}

fn fixture() -> Fixture {
    let repo = TempRepo::new();
    repo.copy_fixtures();
    repo.commit_all("console fixtures");
    let state = Arc::new(ConsoleState::new(Config::new(
        repo.root(),
        repo.common_dir(),
    )));
    Fixture { _repo: repo, state }
}

/// Serves `app` on a loopback port for the rest of the process.
fn serve(app: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|error| panic!("{error}"));
    listener
        .set_nonblocking(true)
        .unwrap_or_else(|error| panic!("{error}"));
    let addr = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("{error}"));
    thread::spawn(move || {
        block_on(async move {
            let listener = tokio::net::TcpListener::from_std(listener)
                .unwrap_or_else(|error| panic!("{error}"));
            let _ended = axum::serve(listener, app).await;
        });
    });
    addr
}

struct Reply {
    status: u16,
    headers: reqwest::header::HeaderMap,
    body: String,
}

fn get_path(addr: SocketAddr, path: &str) -> Reply {
    block_on(async {
        let reply = http_client()
            .get(format!("http://{addr}{path}"))
            .send()
            .await
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        let status = reply.status().as_u16();
        let headers = reply.headers().clone();
        let body = reply
            .text()
            .await
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        Reply {
            status,
            headers,
            body,
        }
    })
}

fn relayed_addr(fx: &Fixture) -> SocketAddr {
    serve(hex::console::http::relayed(Arc::clone(&fx.state)))
}

/// An upgrade with the subprotocol and nothing else: no cookie, no `Origin`.
fn connect(addr: SocketAddr) -> Ws {
    let stream = TcpStream::connect(addr).unwrap_or_else(|error| panic!("{error}"));
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap_or_else(|error| panic!("{error}"));
    let mut request = format!("ws://{addr}/ws/v1")
        .into_client_request()
        .unwrap_or_else(|error| panic!("{error}"));
    request.headers_mut().insert(
        "Sec-WebSocket-Protocol",
        "hex.console.v1"
            .parse()
            .unwrap_or_else(|error| panic!("{error}")),
    );
    tokio_tungstenite::tungstenite::client(request, stream)
        .unwrap_or_else(|error| panic!("the upgrade failed: {error}"))
        .0
}

fn send(ws: &mut Ws, frame: &Value) {
    ws.send(Message::text(frame.to_string()))
        .unwrap_or_else(|error| panic!("{error}"));
}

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

fn frame(id: &str, ty: &str, data: &Value) -> Value {
    json!({"schema_version": 1, "id": id, "type": ty, "data": data})
}

/// The `welcome`, then a `hello` that subscribes to the inbox and its snapshot.
fn open(ws: &mut Ws) {
    assert_eq!(recv(ws)["type"], "welcome");
    send(
        ws,
        &frame(
            "01JEB000000000000000000001",
            "hello",
            &json!({"subscriptions": [{"topic": "inbox"}], "pending_actions": []}),
        ),
    );
    let snapshot = recv(ws);
    assert_eq!(snapshot["type"], "snapshot", "{snapshot}");
    assert_eq!(snapshot["data"]["topic"], "inbox");
}

/// The frames read through the ack of `id`; the ack is last.
fn act(ws: &mut Ws, input: &Value) -> Value {
    send(ws, input);
    let id = input["id"].clone();
    loop {
        let got = recv(ws);
        if got["type"] == "ack" && got["re"] == id {
            return got;
        }
    }
}

fn press(id: &str) -> Value {
    frame(
        id,
        "press",
        &json!({"path": "hostile/hostile.md", "control": "approve"}),
    )
}

// --- views --------------------------------------------------------------------------

/// A view through the relayed router is the gate-fronted, paired shell and
/// sets no cookie.
#[test]
fn a_relayed_view_is_the_paired_gate_shell_and_sets_no_cookie() {
    let fx = fixture();
    let addr = relayed_addr(&fx);
    for path in ["/inbox", "/", "/r/paths/ok.md"] {
        let reply = get_path(addr, path);
        assert_eq!(reply.status, 200, "{path}");
        assert!(reply.body.contains("data-hex-gate=\"1\""), "{path}");
        assert!(
            reply.body.contains("data-hex-credential=\"paired\""),
            "{path}"
        );
        assert!(
            !reply.body.contains("data-hex-credential=\"link\""),
            "{path}"
        );
        assert!(!reply.headers.contains_key("set-cookie"), "{path}");
    }
}

/// The loopback shell stays the link shell with no gate marker.
#[test]
fn the_loopback_shell_is_unchanged() {
    let fx = fixture();
    let page = views::page(Route::Inbox, &fx.state).unwrap_or_else(|error| panic!("{error}"));
    assert!(page.0.contains("data-hex-credential=\"link\""));
    assert!(!page.0.contains("data-hex-gate"));
    assert!(!page.0.contains("data-hex-credential=\"paired\""));
}

/// Routes the relayed surface does not own answer 404: the link exchange,
/// the hook and the gate's own routes never run behind a bearer.
#[test]
fn routes_outside_the_surface_are_not_found() {
    let fx = fixture();
    let addr = relayed_addr(&fx);
    for path in [
        "/auth?t=x",
        "/hook/v1/ingest",
        "/gate/v1/healthz",
        "/healthz",
    ] {
        assert_eq!(get_path(addr, path).status, 404, "{path}");
    }
}

// --- files and assets ---------------------------------------------------------------

/// A file and an image resolve as on the loopback router, with the same
/// traversal refusals.
#[test]
fn relayed_files_and_images_keep_the_path_refusals() {
    let fx = fixture();
    let addr = relayed_addr(&fx);
    let image = get_path(addr, "/f/paths/pic.svg");
    assert_eq!(image.status, 200);
    assert_eq!(
        image
            .headers
            .get("content-type")
            .map(reqwest::header::HeaderValue::as_bytes),
        Some(&b"image/svg+xml"[..])
    );
    assert_eq!(
        image
            .headers
            .get("content-security-policy")
            .map(reqwest::header::HeaderValue::as_bytes),
        Some(&b"sandbox"[..])
    );
    for path in [
        "/f/paths/notes.txt",
        "/f/paths/link-pic.svg",
        "/r/paths/%2e%2e/ok.md",
        "/r/paths/link-outside.md",
        "/r/paths/notes.txt",
    ] {
        let status = get_path(addr, path).status;
        assert!(matches!(status, 400 | 403 | 404), "{path}: {status}");
    }
    assert_eq!(get_path(addr, "/r/paths/missing.md").status, 404);
}

/// A hashed asset is served with no credential.
#[test]
fn a_relayed_asset_is_served() {
    let fx = fixture();
    let addr = relayed_addr(&fx);
    let page = get_path(addr, "/inbox").body;
    let src = page
        .split("src=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no script in {page}"))
        .to_owned();
    let reply = get_path(addr, &src);
    assert_eq!(reply.status, 200, "{src}");
}

// --- socket -------------------------------------------------------------------------

/// A relayed socket needs no cookie and no `Origin`; a read is answered and an
/// input frame is acked `policy`, not applied, with no effect on the stores.
#[test]
fn a_relayed_socket_answers_reads_and_refuses_input_with_policy() {
    let fx = fixture();
    let addr = relayed_addr(&fx);
    let mut ws = connect(addr);
    open(&mut ws);
    let ack = act(&mut ws, &press("01JEB000000000000000000002"));
    assert_eq!(ack["ok"], false, "{ack}");
    assert_eq!(ack["outcome"], "not_applied");
    assert_eq!(ack["error"]["class"], "policy");
    send(
        &mut ws,
        &frame(
            "01JEB000000000000000000003",
            "subscribe",
            &json!({"topic": "comments", "key": "docs/generic.md"}),
        ),
    );
    let snapshot = recv(&mut ws);
    assert_eq!(snapshot["type"], "snapshot", "{snapshot}");
    assert_eq!(snapshot["data"]["topic"], "comments");
}

/// The loopback socket still applies the same input.
#[test]
fn the_loopback_socket_still_applies_input() {
    let fx = fixture();
    let app = Router::new()
        .route("/ws/v1", get(hex::console::ws::upgrade))
        .with_state(Arc::clone(&fx.state));
    let mut ws = connect(serve(app));
    open(&mut ws);
    let ack = act(&mut ws, &press("01JEB000000000000000000002"));
    assert_eq!(ack["ok"], true, "{ack}");
    assert_eq!(ack["outcome"], "applied");
}
