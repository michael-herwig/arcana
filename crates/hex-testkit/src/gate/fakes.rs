//! Fakes for the two ends of the gate's control wire and the daemon's
//! in-memory handles: a session server that answers the identity challenge
//! with a chosen secret, a daemon that answers a signed `hello` and records
//! registrations, and plain models of the registry, the pairings and the
//! socket set.
//!
//! The models carry no `hex` trait: the kit may not depend on that
//! crate, so a test wraps a model in a newtype that implements the trait.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;

use super::GateKitError;
use super::forger::{Forger, hex_lower, now_secs};

/// The longest request body a fake reads.
const MAX_BODY: usize = 1 << 20;
/// How long a fake waits on a silent client.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One request a fake received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    /// The method, as sent.
    pub method: String,
    /// The path without its query.
    pub path: String,
    /// The query string without `?`, or empty.
    pub query: String,
    /// Header names in lower case, with their values, in arrival order.
    pub headers: Vec<(String, String)>,
    /// The body bytes.
    pub body: Vec<u8>,
}

impl Recorded {
    /// The value of header `name`, matched without regard to case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The token of an `Authorization: Bearer` header.
    #[must_use]
    pub fn bearer(&self) -> Option<&str> {
        self.header("authorization")?.strip_prefix("Bearer ")
    }

    /// The value of query parameter `name`.
    #[must_use]
    pub fn query_param(&self, name: &str) -> Option<&str> {
        self.query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    /// The body parsed as JSON.
    #[must_use]
    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// What a fake answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The status code.
    pub status: u16,
    /// The body bytes, sent as `application/json`.
    pub body: Vec<u8>,
}

impl Reply {
    /// `status` with the compact serialisation of `body`.
    #[must_use]
    pub fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            body: body.to_string().into_bytes(),
        }
    }

    /// `status` with an empty JSON object.
    #[must_use]
    pub fn status(status: u16) -> Self {
        Self::json(status, &json!({}))
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn read_request(stream: &TcpStream) -> std::io::Result<Recorded> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let target = parts.next().unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let (path, query) = (path.to_owned(), query.to_owned());
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
        }
    }
    let length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_BODY);
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Recorded {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn write_reply(mut stream: &TcpStream, reply: &Reply) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reason(reply.status),
        reply.body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&reply.body)?;
    stream.flush()
}

/// A loopback HTTP/1.1 server on an ephemeral port: one request per
/// connection, every request recorded before the handler answers it.
#[derive(Debug)]
struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    log: Arc<Mutex<Vec<Recorded>>>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Binds `127.0.0.1:0`, then asks `make` for the handler with the bound port.
    fn start<H>(make: impl FnOnce(u16) -> H) -> Result<Self, GateKitError>
    where
        H: Fn(&Recorded) -> Reply + Send + 'static,
    {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let handler = make(addr.port());
        let stop = Arc::new(AtomicBool::new(false));
        let log = Arc::new(Mutex::new(Vec::new()));
        let thread = {
            let (stop, log) = (Arc::clone(&stop), Arc::clone(&log));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    // A client that hangs up mid-request is the test's own doing.
                    if let Ok(request) = read_request(&stream) {
                        locked(&log).push(request.clone());
                        write_reply(&stream, &handler(&request)).ok();
                    }
                }
            })
        };
        Ok(Self {
            addr,
            stop,
            log,
            thread: Some(thread),
        })
    }

    fn port(&self) -> u16 {
        self.addr.port()
    }

    fn requests(&self) -> Vec<Recorded> {
        locked(&self.log).clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The accept loop only sees the flag when a connection wakes it.
        TcpStream::connect(self.addr).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

type Scripts = Arc<Mutex<HashMap<(String, String), Reply>>>;

fn scripted(scripts: &Scripts, request: &Recorded) -> Option<Reply> {
    locked(scripts)
        .get(&(request.method.clone(), request.path.clone()))
        .cloned()
}

fn not_found() -> Reply {
    Reply::json(404, &json!({"error": "not_found"}))
}

/// What a fake session server is, and the secret it proves it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSpec {
    /// The server's id.
    pub server_id: String,
    /// The server's ULID epoch.
    pub epoch: String,
    /// The secret the identity proof is keyed with, and the bearer token
    /// every other route requires when `enforce_bearer` is set. A fake
    /// responder holds a different one than the daemon registered.
    pub secret: String,
    /// Answer 401 to a route other than `identity` without `Bearer <secret>`.
    pub enforce_bearer: bool,
}

impl SessionSpec {
    /// A spec that enforces its bearer token.
    #[must_use]
    pub fn new(server_id: &str, epoch: &str, secret: &str) -> Self {
        Self {
            server_id: server_id.to_owned(),
            epoch: epoch.to_owned(),
            secret: secret.to_owned(),
            enforce_bearer: true,
        }
    }
}

/// A session server's `/gate/v1`: it answers the identity challenge keyed
/// with its secret, records every call and answers the rest as scripted.
#[derive(Debug)]
pub struct FakeSession {
    server: Server,
    scripts: Scripts,
    spec: SessionSpec,
}

impl FakeSession {
    /// Starts the server on a free loopback port.
    ///
    /// # Errors
    /// [`GateKitError::Io`] when no port can be bound.
    pub fn start(spec: SessionSpec) -> Result<Self, GateKitError> {
        let scripts = Scripts::default();
        let server = Server::start({
            let (scripts, spec) = (Arc::clone(&scripts), spec.clone());
            move |port| move |request: &Recorded| session_reply(&spec, port, &scripts, request)
        })?;
        Ok(Self {
            server,
            scripts,
            spec,
        })
    }

    /// The loopback port the server listens on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.server.port()
    }

    /// The spec the server was started with.
    #[must_use]
    pub fn spec(&self) -> &SessionSpec {
        &self.spec
    }

    /// Answers `method` `path` (the full path, `/gate/v1/...`) with `reply`
    /// from now on.
    pub fn script(&self, method: &str, path: &str, reply: Reply) {
        locked(&self.scripts).insert((method.to_owned(), path.to_owned()), reply);
    }

    /// Every request received, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<Recorded> {
        self.server.requests()
    }

    /// The requests to `path`, in order.
    #[must_use]
    pub fn calls_to(&self, path: &str) -> Vec<Recorded> {
        self.requests()
            .into_iter()
            .filter(|request| request.path == path)
            .collect()
    }

    /// True when any request carried `secret` as its bearer token.
    #[must_use]
    pub fn saw_bearer(&self, secret: &str) -> bool {
        self.requests()
            .iter()
            .any(|request| request.bearer() == Some(secret))
    }

    /// The proof a session holding `secret` answers `challenge` with: the hex
    /// HMAC-SHA256 of `hex-gate.identity.v1`, the challenge, the server id,
    /// the epoch and the port, one per line. Empty if the key is rejected.
    #[must_use]
    pub fn identity_proof(
        secret: &str,
        challenge: &str,
        server_id: &str,
        epoch: &str,
        port: u16,
    ) -> String {
        let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()) else {
            return String::new();
        };
        mac.update(
            format!("hex-gate.identity.v1\n{challenge}\n{server_id}\n{epoch}\n{port}").as_bytes(),
        );
        hex_lower(mac.finalize().into_bytes().as_slice())
    }
}

fn session_reply(spec: &SessionSpec, port: u16, scripts: &Scripts, request: &Recorded) -> Reply {
    if request.method == "GET" && request.path == "/gate/v1/identity" {
        let Some(challenge) = request.query_param("challenge") else {
            return Reply::json(400, &json!({"error": "no_challenge"}));
        };
        let proof = FakeSession::identity_proof(
            &spec.secret,
            challenge,
            &spec.server_id,
            &spec.epoch,
            port,
        );
        return Reply::json(
            200,
            &json!({
                "schema_version": 1,
                "server_id": spec.server_id,
                "epoch": spec.epoch,
                "api": {"ws": 1, "hook": 1, "gate": 1},
                "proof": proof,
            }),
        );
    }
    if spec.enforce_bearer && request.bearer() != Some(spec.secret.as_str()) {
        return Reply::json(401, &json!({"error": "unauthorized"}));
    }
    scripted(scripts, request).unwrap_or_else(not_found)
}

/// The daemon's control listener: it answers `hello` with a signed envelope,
/// requires the control token on every other route and records what the
/// sessions register.
#[derive(Debug)]
pub struct FakeDaemon {
    server: Server,
    scripts: Scripts,
    echo_nonce: Arc<AtomicBool>,
}

impl FakeDaemon {
    /// Starts the listener; `forger` signs the `hello` and `origin` names
    /// the gate origin in it.
    ///
    /// # Errors
    /// [`GateKitError::Io`] when no port can be bound.
    pub fn start(forger: &Forger, control_token: &str, origin: &str) -> Result<Self, GateKitError> {
        let scripts = Scripts::default();
        let echo_nonce = Arc::new(AtomicBool::new(true));
        let server = Server::start({
            let (scripts, echo, forger) = (
                Arc::clone(&scripts),
                Arc::clone(&echo_nonce),
                forger.clone(),
            );
            let (token, origin) = (control_token.to_owned(), origin.to_owned());
            move |port| {
                move |request: &Recorded| {
                    daemon_reply(&forger, &token, &origin, port, &echo, &scripts, request)
                }
            }
        })?;
        Ok(Self {
            server,
            scripts,
            echo_nonce,
        })
    }

    /// The loopback port the control listener is on.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.server.port()
    }

    /// Echo the caller's nonce in `hello` (the default) or answer a nonce of
    /// zeros: a replayed answer.
    pub fn set_echo_nonce(&self, echo: bool) {
        self.echo_nonce.store(echo, Ordering::SeqCst);
    }

    /// Answers `method` `path` (the full path) with `reply` from now on.
    pub fn script(&self, method: &str, path: &str, reply: Reply) {
        locked(&self.scripts).insert((method.to_owned(), path.to_owned()), reply);
    }

    /// Every request received, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<Recorded> {
        self.server.requests()
    }

    /// The bodies of the registrations that carried the control token.
    #[must_use]
    pub fn registrations(&self) -> Vec<Value> {
        self.requests()
            .iter()
            .filter(|request| request.method == "POST" && request.path == "/control/v1/register")
            .filter_map(Recorded::json)
            .collect()
    }
}

fn daemon_reply(
    forger: &Forger,
    token: &str,
    origin: &str,
    port: u16,
    echo_nonce: &AtomicBool,
    scripts: &Scripts,
    request: &Recorded,
) -> Reply {
    if request.method == "GET" && request.path == "/control/v1/hello" {
        let asked = request.query_param("nonce").unwrap_or_default();
        let nonce = if echo_nonce.load(Ordering::SeqCst) {
            asked.to_owned()
        } else {
            "0".repeat(32)
        };
        return Reply {
            status: 200,
            body: forger.hello(&nonce, origin, port, now_secs()),
        };
    }
    if request.bearer() != Some(token) {
        return Reply::json(401, &json!({"error": "unauthorized"}));
    }
    scripted(scripts, request).unwrap_or_else(|| match request.path.as_str() {
        "/control/v1/register" | "/control/v1/heartbeat" | "/control/v1/unregister" => {
            Reply::json(200, &json!({"schema_version": 1}))
        }
        _ => not_found(),
    })
}

/// The sessions the daemon knows, each with the summary it answers.
#[derive(Debug, Default)]
pub struct ScriptedRegistry {
    sessions: Mutex<BTreeMap<String, (u16, Value)>>,
}

impl ScriptedRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers `server_id` on `port` with the summary it answers.
    pub fn add(&self, server_id: &str, port: u16, summary: Value) {
        locked(&self.sessions).insert(server_id.to_owned(), (port, summary));
    }

    /// Drops `server_id`; true when it was registered.
    pub fn remove(&self, server_id: &str) -> bool {
        locked(&self.sessions).remove(server_id).is_some()
    }

    /// The port `server_id` registered.
    #[must_use]
    pub fn port_of(&self, server_id: &str) -> Option<u16> {
        locked(&self.sessions).get(server_id).map(|(port, _)| *port)
    }

    /// The summary `server_id` answers.
    #[must_use]
    pub fn summary(&self, server_id: &str) -> Option<Value> {
        locked(&self.sessions)
            .get(server_id)
            .map(|(_, summary)| summary.clone())
    }

    /// The registered ids, sorted.
    #[must_use]
    pub fn server_ids(&self) -> Vec<String> {
        locked(&self.sessions).keys().cloned().collect()
    }
}

/// The browsers paired with the daemon, by pairing id.
#[derive(Debug, Default)]
pub struct MemoryPairings {
    ids: Mutex<BTreeSet<String>>,
}

impl MemoryPairings {
    /// No pairing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `id`; true when it was new.
    pub fn add(&self, id: &str) -> bool {
        locked(&self.ids).insert(id.to_owned())
    }

    /// Removes `id`; true when it existed.
    pub fn remove(&self, id: &str) -> bool {
        locked(&self.ids).remove(id)
    }

    /// True while at least one pairing exists.
    #[must_use]
    pub fn paired(&self) -> bool {
        !locked(&self.ids).is_empty()
    }

    /// The pairing ids, sorted.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        locked(&self.ids).iter().cloned().collect()
    }
}

#[derive(Debug, Default)]
struct Sockets {
    next: u64,
    open: BTreeSet<u64>,
    closed: Vec<(u64, u16)>,
}

/// The open sockets of a relay or an overview stream, recording the close
/// code each one got.
#[derive(Debug, Default)]
pub struct SocketSet {
    inner: Mutex<Sockets>,
}

impl SocketSet {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens a socket and returns its id.
    pub fn open(&self) -> u64 {
        let mut sockets = locked(&self.inner);
        sockets.next += 1;
        let id = sockets.next;
        sockets.open.insert(id);
        id
    }

    /// Closes `id` with `code`; false when it was not open.
    pub fn close(&self, id: u64, code: u16) -> bool {
        let mut sockets = locked(&self.inner);
        let was_open = sockets.open.remove(&id);
        if was_open {
            sockets.closed.push((id, code));
        }
        was_open
    }

    /// Closes every open socket with `code`; returns how many.
    pub fn close_all(&self, code: u16) -> usize {
        let mut sockets = locked(&self.inner);
        let open: Vec<u64> = std::mem::take(&mut sockets.open).into_iter().collect();
        sockets.closed.extend(open.iter().map(|id| (*id, code)));
        open.len()
    }

    /// How many sockets are open.
    #[must_use]
    pub fn open_count(&self) -> usize {
        locked(&self.inner).open.len()
    }

    /// `(id, code)` of every socket closed, in order.
    #[must_use]
    pub fn closed(&self) -> Vec<(u64, u16)> {
        locked(&self.inner).closed.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::gate::TYPE_HELLO;

    /// One raw request; returns the status and the body text.
    fn http(
        port: u16,
        method: &str,
        target: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> (u16, String) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect");
        stream
            .set_read_timeout(Some(READ_TIMEOUT))
            .expect("timeout");
        let mut head = format!(
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (name, value) in headers {
            write!(head, "{name}: {value}\r\n").expect("string write");
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).expect("write head");
        stream.write_all(body.as_bytes()).expect("write body");
        let mut raw = String::new();
        stream.read_to_string(&mut raw).expect("read");
        let (head, body) = raw.split_once("\r\n\r\n").expect("separator");
        let status = head
            .split_whitespace()
            .nth(1)
            .expect("status")
            .parse()
            .expect("number");
        (status, body.to_owned())
    }

    fn session(secret: &str) -> FakeSession {
        FakeSession::start(SessionSpec::new("srv", "epoch", secret)).expect("session")
    }

    #[test]
    fn the_identity_proof_is_keyed_with_the_chosen_secret() {
        let (honest, fake) = (session("secret-a"), session("secret-b"));
        let challenge = "00112233445566778899aabbccddeeff";
        let ask = |s: &FakeSession| {
            let (status, body) = http(
                s.port(),
                "GET",
                &format!("/gate/v1/identity?challenge={challenge}"),
                &[],
                "",
            );
            assert_eq!(status, 200);
            serde_json::from_str::<Value>(&body).expect("json")
        };
        let answer = ask(&honest);
        assert_eq!(answer["server_id"], json!("srv"));
        assert_eq!(answer["api"], json!({"ws": 1, "hook": 1, "gate": 1}));
        let expected =
            FakeSession::identity_proof("secret-a", challenge, "srv", "epoch", honest.port());
        assert_eq!(answer["proof"], json!(expected));
        assert_eq!(expected.len(), 64);
        assert_ne!(ask(&fake)["proof"], answer["proof"]);
        let other_port =
            FakeSession::identity_proof("secret-a", challenge, "srv", "epoch", honest.port() + 1);
        assert_ne!(other_port, expected, "the port is part of the proof");
    }

    #[test]
    fn a_session_records_calls_enforces_its_bearer_and_answers_as_scripted() {
        let fake = session("secret-a");
        fake.script(
            "GET",
            "/gate/v1/summary",
            Reply::json(200, &json!({"total": 2})),
        );
        let get = |auth: Option<&str>| {
            let header = auth.map(|token| format!("Bearer {token}"));
            let headers: Vec<(&str, &str)> = header
                .iter()
                .map(|h| ("Authorization", h.as_str()))
                .collect();
            http(fake.port(), "GET", "/gate/v1/summary", &headers, "")
        };
        assert_eq!(get(None).0, 401);
        assert_eq!(get(Some("wrong")).0, 401);
        assert_eq!(get(Some("secret-a")), (200, "{\"total\":2}".to_owned()));
        assert_eq!(
            http(
                fake.port(),
                "GET",
                "/gate/v1/other",
                &[("Authorization", "Bearer secret-a")],
                ""
            )
            .0,
            404
        );
        let calls = fake.calls_to("/gate/v1/summary");
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].bearer(), Some("secret-a"));
        assert!(fake.saw_bearer("secret-a") && fake.saw_bearer("wrong"));
        assert!(!fake.saw_bearer("never-sent"));
    }

    #[test]
    fn a_session_keeps_the_post_body_as_sent() {
        let fake = session("s");
        fake.script("POST", "/gate/v1/input", Reply::status(200));
        let (status, _) = http(
            fake.port(),
            "POST",
            "/gate/v1/input?x=1",
            &[("Authorization", "Bearer s")],
            "{\"a\": 1}",
        );
        assert_eq!(status, 200);
        let call = &fake.requests()[0];
        assert_eq!((call.method.as_str(), call.query.as_str()), ("POST", "x=1"));
        assert_eq!(call.body, b"{\"a\": 1}");
        assert_eq!(call.query_param("x"), Some("1"));
    }

    #[test]
    fn a_dropped_server_stops_listening() {
        let fake = session("s");
        let port = fake.port();
        drop(fake);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    }

    #[test]
    fn the_daemon_answers_a_signed_hello_with_the_nonce_it_was_given() {
        let forger = Forger::new("daemon");
        let daemon =
            FakeDaemon::start(&forger, "tok", "http://hex-gate.localhost:7741").expect("daemon");
        let nonce = "ab".repeat(16);
        let (status, body) = http(
            daemon.port(),
            "GET",
            &format!("/control/v1/hello?nonce={nonce}"),
            &[],
            "",
        );
        assert_eq!(status, 200);
        let wire: Value = serde_json::from_str(&body).expect("json");
        assert_eq!(wire["payloadType"], json!(TYPE_HELLO));
        let payload = wire["payload"].as_str().expect("payload");
        let bytes =
            base64::prelude::Engine::decode(&base64::prelude::BASE64_URL_SAFE_NO_PAD, payload)
                .expect("b64");
        let hello: Value = serde_json::from_slice(&bytes).expect("body");
        assert_eq!(hello["nonce"], json!(nonce));
        assert_eq!(hello["kid"], json!(forger.kid()));
        assert_eq!(hello["control_port"], json!(daemon.port()));
        daemon.set_echo_nonce(false);
        let (_, body) = http(
            daemon.port(),
            "GET",
            &format!("/control/v1/hello?nonce={nonce}"),
            &[],
            "",
        );
        assert!(body.contains("payload"));
        let wire: Value = serde_json::from_str(&body).expect("json");
        let bytes = base64::prelude::Engine::decode(
            &base64::prelude::BASE64_URL_SAFE_NO_PAD,
            wire["payload"].as_str().expect("payload"),
        )
        .expect("b64");
        let hello: Value = serde_json::from_slice(&bytes).expect("body");
        assert_ne!(hello["nonce"], json!(nonce));
    }

    #[test]
    fn the_daemon_records_registrations_that_carry_the_token() {
        let daemon = FakeDaemon::start(&Forger::new("d"), "tok", "http://o").expect("daemon");
        let body = json!({"server_id": "srv", "port": 4000}).to_string();
        let post = |path: &str, token: &str| {
            http(
                daemon.port(),
                "POST",
                path,
                &[("Authorization", &format!("Bearer {token}"))],
                &body,
            )
            .0
        };
        assert_eq!(post("/control/v1/register", "wrong"), 401);
        assert_eq!(post("/control/v1/register", "tok"), 200);
        assert_eq!(post("/control/v1/heartbeat", "tok"), 200);
        assert_eq!(post("/control/v1/nowhere", "tok"), 404);
        daemon.script(
            "POST",
            "/control/v1/unregister",
            Reply::json(409, &json!({"error": "conflict"})),
        );
        assert_eq!(post("/control/v1/unregister", "tok"), 409);
        let registered = daemon.registrations();
        assert_eq!(
            registered.len(),
            2,
            "the call with the wrong token is recorded but not counted"
        );
        assert_eq!(registered[1]["server_id"], json!("srv"));
        assert_eq!(daemon.requests().len(), 5);
    }

    #[test]
    fn the_registry_answers_what_it_was_scripted_with() {
        let registry = ScriptedRegistry::new();
        registry.add("b", 4002, json!({"total": 1}));
        registry.add("a", 4001, json!({"total": 0}));
        assert_eq!(registry.server_ids(), ["a", "b"]);
        assert_eq!(registry.port_of("b"), Some(4002));
        assert_eq!(registry.summary("a"), Some(json!({"total": 0})));
        assert!(registry.remove("a"));
        assert!(!registry.remove("a"));
        assert_eq!(registry.summary("a"), None);
    }

    #[test]
    fn pairings_are_paired_while_any_exists() {
        let pairings = MemoryPairings::new();
        assert!(!pairings.paired());
        assert!(pairings.add("p1"));
        assert!(!pairings.add("p1"));
        assert!(pairings.paired());
        assert!(pairings.remove("p1"));
        assert!(!pairings.paired());
        assert_eq!(pairings.ids(), Vec::<String>::new());
    }

    #[test]
    fn the_socket_set_records_each_close_code_once() {
        let sockets = SocketSet::new();
        let (a, b, c) = (sockets.open(), sockets.open(), sockets.open());
        assert_eq!(sockets.open_count(), 3);
        assert!(sockets.close(b, 4401));
        assert!(
            !sockets.close(b, 1000),
            "a closed socket keeps its first code"
        );
        assert_eq!(sockets.close_all(1001), 2);
        assert_eq!(sockets.closed(), [(b, 4401), (a, 1001), (c, 1001)]);
        assert_eq!(sockets.open_count(), 0);
    }
}
